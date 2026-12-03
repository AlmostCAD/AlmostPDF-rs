//! Markups the classic AlmostPDF reads back as its own.
//!
//! The classic AlmostPDF (the JavaScript program) writes every markup as one standard annotation that other PDF
//! programs show, with the markup as JSON in `/JDPDF` and `/M` equal to the JSON's `modified` (to the second). It
//! reads an annotation back as its own, editable, only when both are there and agree; anything else is foreign to
//! it (shown, deletable, not editable). Replies and review statuses it writes ride along as text annotations marked
//! `/JDPDF_Reply`, rebuilt from the markup's JSON on every save; a status it has no standard state for (Question,
//! Open) lives only in the JSON.
//!
//! This module keeps that contract for the markups both programs draw the same way:
//!
//! - Cloud+ (`cloudplus`): a cloud round what it marks and its words in a box beside it, with an arrow from the box
//!   to the cloud; a `/Polygon` with a cloudy border.
//! - Revision delta (`delta`): the numbered triangle; a `/Polygon`.
//! - Symbol (`symbol`): a duct shop symbol from the shop's table (`data/duct-symbols.json`), drawn into its box and
//!   placed at its real size on a page with a scale; a `/Stamp` named by the symbol's id.
//!
//! Each is drawn from its JSON ([`build`]), exactly as the classic draws it (its `appearance.js`), so a markup made
//! here opens editable there and one made there is drawn, moved, restyled and retyped here. Every edit keeps the
//! JSON in step with the annotation ([`sync`]): its `modified` follows `/M`. Review statuses are kept in the JSON of
//! any classic markup ([`set_status`]).

mod csv;
pub(crate) mod shop;
pub(crate) mod standard;

pub use csv::{COLUMNS as CSV_COLUMNS, markups_csv};
pub use shop::{ShopStamp, dimension_text, format_length, shop_stamp, shop_stamps};

use std::sync::OnceLock;

use pdfcraft_cos::{Dict, Document, Object, PdfString, Stream};
use pdfcraft_fonts::{Std14, literal, win_ansi};
use serde_json::{Map, Value, json};

use crate::create::{normalize, num_array, rgb};
use crate::lookup::{annots, change_annots, page_ref};
use crate::types::{FLAG_LOCKED, FLAG_PRINT, Meta, Rgb};
use crate::{AnnotError, n};

/// The key holding a classic markup's JSON.
pub const KEY: &[u8] = b"JDPDF";
/// The key on the reply notes the classic rebuilds from its markups on every save.
pub const REPLY_KEY: &[u8] = b"JDPDF_Reply";
/// The key holding a page's sheet title (the classic's).
pub const TITLE_KEY: &[u8] = b"JDPDF_Title";

/// The markup types the classic reads back (`SUBTYPE_OF` in its `appearance.js`).
const TYPES: [&str; 30] = [
    "pen",
    "highlighter",
    "texthl",
    "line",
    "polyline",
    "rect",
    "ellipse",
    "polygon",
    "cloud",
    "text",
    "callout",
    "stamp",
    "image",
    "note",
    "m-length",
    "m-polylength",
    "m-area",
    "m-count",
    "cloudplus",
    "arc",
    "dimension",
    "strikeout",
    "replace",
    "delta",
    "link",
    "symbol",
    "redact",
    "underline",
    "squiggly",
    "qr",
];

/// The classic markups drawn here from their JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    CloudPlus,
    Delta,
    Symbol,
    /// A stamp of the classic (the shop's, with the person's name and the date).
    Stamp,
    /// Replace Text as the classic writes it: one strikeout drawn with its caret and the new words.
    Replace,
    /// A dimension: the length between two points, on a line set off from them.
    Dimension,
}

impl Kind {
    /// The classic's name for the type.
    pub fn name(self) -> &'static str {
        match self {
            Kind::CloudPlus => "cloudplus",
            Kind::Delta => "delta",
            Kind::Symbol => "symbol",
            Kind::Stamp => "stamp",
            Kind::Replace => "replace",
            Kind::Dimension => "dimension",
        }
    }

    fn of(name: &str) -> Option<Self> {
        [Kind::CloudPlus, Kind::Delta, Kind::Symbol, Kind::Stamp, Kind::Replace, Kind::Dimension].into_iter().find(|k| k.name() == name)
    }

    /// The kind of classic markup `d` is drawn here as, from its JSON's type: a stamp drawn here (`/PCStamp`) and a
    /// Replace Text made here (a strikeout grouped with its caret, `/IT /StrikeOutTextEdit`) carry the classic's JSON
    /// but are this program's own drawings.
    fn of_annot(d: &Dict, j: &Map<String, Value>) -> Option<Self> {
        let k = Kind::of(j.get("type")?.as_str()?)?;
        let own_stamp = k == Kind::Stamp && d.get(b"PCStamp").is_some();
        let own_replace = k == Kind::Replace && d.name(b"IT") == Some(b"StrikeOutTextEdit");
        (!own_stamp && !own_replace).then_some(k)
    }
}

// ───────────────────────────── dates ─────────────────────────────

/// The UTC second a date names, as 14 digits (`YYYYMMDDHHmmSS`): a PDF date (`D:20261130120000Z`, the offset `Z`,
/// `+00'00'` or none) or an ISO date (`2026-11-30T12:00:00.000Z`). `None` for anything else, or another offset: both
/// programs write their dates in UTC, so a date in another zone was written by neither.
pub fn utc_second(s: &str) -> Option<String> {
    let s = s.trim();
    let iso = s.len() >= 19 && s.as_bytes().get(4) == Some(&b'-');
    let (digits, rest): (String, &str) = if iso {
        let head = s.get(..19)?;
        let d: String = head.chars().filter(char::is_ascii_digit).collect();
        if d.len() != 14 {
            return None;
        }
        let rest = s.get(19..)?;
        // fractions of a second are below the second the dates are compared to
        let rest = rest.strip_prefix('.').map_or(rest, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
        (d, rest)
    } else {
        let s = s.strip_prefix("D:").unwrap_or(s);
        let d: String = s.chars().take_while(char::is_ascii_digit).take(14).collect();
        if d.len() < 4 {
            return None;
        }
        let rest = s.get(d.len()..)?;
        // a date may stop after any part; the parts left out are the first of their kind
        let full = format!("{d}{}", &"0101000000"[(d.len() - 4).min(10)..]);
        (full, rest)
    };
    let zero = matches!(rest, "" | "Z" | "z" | "Z00'00'" | "Z00'00" | "+00'00'" | "-00'00'" | "+00'00" | "+0000" | "+00:00" | "-00:00");
    (zero && digits.len() == 14).then_some(digits)
}

/// A PDF date as the classic writes `modified`: `2026-11-30T12:00:00.000Z`. `None` when it is not a UTC date.
pub fn iso_of(pdf_date: &str) -> Option<String> {
    let d = utc_second(pdf_date)?;
    Some(format!("{}-{}-{}T{}:{}:{}.000Z", &d[0..4], &d[4..6], &d[6..8], &d[8..10], &d[10..12], &d[12..14]))
}

// ───────────────────────────── reading ─────────────────────────────

fn text_of(o: &Object) -> Option<String> {
    o.as_string().map(PdfString::to_text)
}

/// The markup JSON in `d` as the classic reads it: a JSON object with a string `id`, a type it knows and a
/// `modified` that names the same second as `/M`. `None` when the classic would take the annotation as foreign.
/// `doc` follows the values given by reference.
pub fn json_of(doc: &Document, d: &Dict) -> Option<Map<String, Value>> {
    let raw = text_of(&doc.resolve(d.get(KEY)?))?;
    let m = d.get(b"M").and_then(|o| text_of(&doc.resolve(o)));
    checked(&raw, m.as_deref())
}

/// [`json_of`] for a dictionary whose values are direct.
pub(crate) fn json_in(d: &Dict) -> Option<Map<String, Value>> {
    let raw = d.get(KEY).and_then(text_of)?;
    let m = d.get(b"M").and_then(text_of);
    checked(&raw, m.as_deref())
}

fn checked(raw: &str, m: Option<&str>) -> Option<Map<String, Value>> {
    let Value::Object(json) = serde_json::from_str::<Value>(raw).ok()? else { return None };
    json.get("id")?.as_str()?;
    let kind = json.get("type")?.as_str()?;
    if !TYPES.contains(&kind) {
        return None;
    }
    let want = utc_second(json.get("modified")?.as_str()?)?;
    (utc_second(m?)? == want).then_some(json)
}

/// The classic markup `d` is, and that is drawn here from its JSON.
pub fn drawn_kind(d: &Dict) -> Option<Kind> {
    json_in(d).and_then(|j| Kind::of_annot(d, &j))
}

/// What a classic markup says of itself, for the comment lists.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassicMarkup {
    /// The classic's type: `cloudplus`, `delta`, `symbol`, `rect`, `m-length` …
    pub kind: String,
    /// The review status kept in the JSON (`Open`, `Question`, `Accepted`, `Rejected`, `Completed`), when set.
    pub status: Option<String>,
    /// A symbol's id from the shop's table.
    pub symbol: Option<String>,
    /// A Cloud+'s text box (user space).
    pub text_box: Option<[f64; 4]>,
    /// A stamp's id (the shop's `approved-noted` …).
    pub stamp: Option<String>,
}

/// What the classic markup `d` says of itself; `None` when the classic would take it as foreign.
pub fn classic_markup(doc: &Document, d: &Dict) -> Option<ClassicMarkup> {
    let j = json_of(doc, d)?;
    let s = |k: &str| j.get(k).and_then(Value::as_str).map(str::to_owned);
    let kind = s("type")?;
    let text_box = (kind == "cloudplus").then(|| rect_in(&j, "rect")).flatten();
    let stamp = (kind == "stamp").then(|| s("stampId")).flatten();
    Some(ClassicMarkup { status: s("status"), symbol: (kind == "symbol").then(|| s("symbolId")).flatten(), text_box, stamp, kind })
}

// ───────────────────────────── the shop's symbols ─────────────────────────────

/// A symbol of the shop's table, drawn in a unit box (0 to 1, y up).
#[derive(Clone, Debug, PartialEq)]
pub struct SymbolDef {
    pub id: String,
    pub name: String,
    pub subject: String,
    /// Its real size in inches (width, height), placed at that size on a page with a scale; `None` for one always
    /// drawn at its paper size (a tag, a thermostat).
    pub real: Option<[f64; 2]>,
    /// Its size on the sheet in inches, on a page with no scale.
    pub paper: [f64; 2],
    /// The words drawn in it (FD, SMD …), when it has some.
    pub text: String,
    draw: Vec<Value>,
}

/// The shop's symbols (dampers, diffusers, grilles …), from `data/duct-symbols.json`.
pub fn symbols() -> &'static [SymbolDef] {
    static TABLE: OnceLock<Vec<SymbolDef>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let Ok(Value::Object(file)) = serde_json::from_str::<Value>(include_str!("../data/duct-symbols.json")) else { return Vec::new() };
        let pair = |v: Option<&Value>| -> Option<[f64; 2]> {
            let a = v?.as_array()?;
            match a.as_slice() {
                [w, h] => Some([w.as_f64()?, h.as_f64()?]),
                _ => None,
            }
        };
        file.get("symbols")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|s| {
                        let str_of = |k: &str| s.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
                        Some(SymbolDef {
                            id: s.get("id")?.as_str()?.to_owned(),
                            name: str_of("name"),
                            subject: str_of("subject"),
                            real: pair(s.get("real")),
                            paper: pair(s.get("paper"))?,
                            text: str_of("text"),
                            draw: s.get("draw")?.as_array()?.clone(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The symbol of the table with this id.
pub fn symbol(id: &str) -> Option<&'static SymbolDef> {
    symbols().iter().find(|s| s.id == id)
}

impl SymbolDef {
    /// Its size on the page in points: its real size at `inches_per_point` (real inches one point of the page
    /// stands for, at the page's scale), else its paper size; never less than 4 by 2 points.
    pub fn size_on_page(&self, inches_per_point: Option<f64>) -> [f64; 2] {
        let [w, h] = match (self.real, inches_per_point.filter(|r| r.is_finite() && *r > 0.0)) {
            (Some([w, h]), Some(r)) => [w / r, h / r],
            _ => [self.paper[0] * 72.0, self.paper[1] * 72.0],
        };
        [w.max(4.0), h.max(2.0)]
    }
}

// ───────────────────────────── making one ─────────────────────────────

/// A new classic markup's own part.
#[derive(Clone, Debug, PartialEq)]
pub enum NewKind {
    /// The cloud round `points` (user space, 3 or more) and `text` in `text_box` beside it.
    CloudPlus { points: Vec<[f64; 2]>, text_box: [f64; 4], text: String, font_size: f64 },
    /// The triangle in `rect` with the revision number `text`.
    Delta { rect: [f64; 4], text: String },
    /// The symbol `id` of the table in `rect`; `text` in place of the symbol's own words.
    Symbol { rect: [f64; 4], id: String, text: Option<String> },
    /// The shop's stamp `id` in `rect`, its second line `sub` (the person's name and the date, the date, or none).
    Stamp { rect: [f64; 4], id: String, sub: String },
    /// A dimension from `from` to `to`, its line `offset` points to the left of from-to; `scale` the page's scale
    /// there as the classic keeps it (`{ ratio, label, units, precision }`), `None` for paper inches.
    Dimension { from: [f64; 2], to: [f64; 2], offset: f64, scale: Option<Value> },
}

/// A classic markup to add.
#[derive(Clone, Debug, PartialEq)]
pub struct NewClassic {
    /// 0-based page index.
    pub page: usize,
    pub kind: NewKind,
    /// The line (and the words') colour; `None` for the classic's red.
    pub color: Option<Rgb>,
    /// The fill: `None` for the kind's own (none for Cloud+, white for a delta or a symbol), `Some(None)` for none.
    pub fill: Option<Option<Rgb>>,
    /// The line width in points; `None` for the kind's own.
    pub width: Option<f64>,
    pub author: String,
}

/// The classic's red.
const RED: &str = "#e0201b";
/// The classic's measuring blue (its lengths and dimensions).
const BLUE: &str = "#1f6fb5";

/// `#rrggbb` of a colour.
pub fn hex(c: Rgb) -> String {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

/// A colour from `#rgb` or `#rrggbb`.
fn rgb_of(s: &str) -> Option<Rgb> {
    let h = s.trim().strip_prefix('#').unwrap_or(s.trim());
    let h: String = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        6 => h.to_owned(),
        _ => return None,
    };
    let channel = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|v| f64::from(v) / 255.0);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Add a classic markup to its page, drawn as the classic draws it, with the JSON the classic reads it back from.
/// Returns its index in the page's `/Annots`.
pub fn add_classic(doc: &mut Document, new: &NewClassic, meta: &Meta) -> Result<usize, AnnotError> {
    let page = page_ref(doc, new.page)?;
    let turn = pdfcraft_model::pages(doc).get(new.page).map_or(0, |p| p.rotation(doc)).rem_euclid(360);
    let date = meta.date.clone().unwrap_or_else(|| "D:19700101000000Z".into());
    let iso = iso_of(&date).unwrap_or_else(|| "1970-01-01T00:00:00.000Z".into());
    let id = format!("m{}", if meta.id.is_empty() { "1".into() } else { meta.id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "") });
    let mut j = Map::new();
    j.insert("id".into(), json!(id));
    own_json(new, &mut j, turn)?;
    j.insert("author".into(), json!(new.author));
    j.insert("comment".into(), json!(""));
    j.insert("created".into(), json!(iso));
    j.insert("modified".into(), json!(iso));
    j.insert("locked".into(), json!(false));
    let spec = spec_of(&j).ok_or_else(|| AnnotError::Invalid("the markup could not be drawn".into()))?;
    let mut d = Dict::new();
    d.set(b"Type".to_vec(), Object::name("Annot"));
    d.set(b"Subtype".to_vec(), Object::name(spec.subtype));
    d.set(b"Rect".to_vec(), num_array(&spec.rect));
    d.set(b"NM".to_vec(), PdfString::text(&id));
    if !new.author.is_empty() {
        d.set(b"T".to_vec(), PdfString::text(&new.author));
    }
    if let Some(s) = j.get("subject").and_then(Value::as_str) {
        d.set(b"Subj".to_vec(), PdfString::text(s));
    }
    d.set(b"Contents".to_vec(), PdfString::text(&spec.contents));
    d.set(b"M".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
    d.set(b"CreationDate".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
    d.set(b"F".to_vec(), Object::Int(FLAG_PRINT));
    d.set(b"P".to_vec(), Object::Ref(page));
    write_look(&mut d, &j);
    for (k, v) in spec.keys {
        d.set(k.as_bytes().to_vec(), v);
    }
    d.set(KEY.to_vec(), PdfString::text(&Value::Object(j.clone()).to_string()));
    let ap = doc.add(Object::Stream(spec.form));
    let mut apd = Dict::new();
    apd.set(b"N".to_vec(), Object::Ref(ap));
    d.set(b"AP".to_vec(), Object::Dict(apd));
    let r = doc.add(Object::Dict(d));
    let mut list = annots(doc, page);
    let index = list.len();
    list.push(Object::Ref(r));
    change_annots(doc, page, list)?;
    Ok(index)
}

/// The part of a new markup's JSON its kind gives, as the classic's tools give it (their default looks).
fn own_json(new: &NewClassic, j: &mut Map<String, Value>, turn: i64) -> Result<(), AnnotError> {
    let bad = |what: &str| AnnotError::Invalid(what.into());
    let ok_rect = |r: [f64; 4]| -> Result<[f64; 4], AnnotError> {
        let r = normalize(r);
        if !r.iter().all(|v| v.is_finite() && v.abs() < 1e7) || r[2] - r[0] < 1.0 || r[3] - r[1] < 1.0 {
            return Err(bad("invalid rectangle (too small)"));
        }
        Ok(r)
    };
    if let Some(w) = new.width
        && !(w.is_finite() && (0.0..=100.0).contains(&w))
    {
        return Err(bad("invalid line width"));
    }
    let color = new.color.map_or_else(|| RED.to_owned(), hex);
    let fill = |own: Option<&str>| -> Value {
        match new.fill {
            None => own.map_or(Value::Null, |f| json!(f)),
            Some(None) => Value::Null,
            Some(Some(c)) => json!(hex(c)),
        }
    };
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    match &new.kind {
        NewKind::CloudPlus { points, text_box, text, font_size } => {
            if points.len() < 3 || points.len() > 2000 || !points.iter().flatten().all(|v| v.is_finite() && v.abs() < 1e7) {
                return Err(bad("a Cloud+ needs 3 or more points round what it marks"));
            }
            let tb = ok_rect(*text_box)?;
            if inside_polygon(points, (tb[0] + tb[2]) / 2.0, (tb[1] + tb[3]) / 2.0) {
                return Err(bad("the Cloud+ text box is inside the cloud: put it beside the cloud"));
            }
            if text.trim().is_empty() {
                return Err(bad("a Cloud+ needs its words"));
            }
            let size = if font_size.is_finite() && *font_size > 0.0 { font_size.clamp(4.0, 144.0) } else { 12.0 };
            j.insert("type".into(), json!("cloudplus"));
            j.insert("color".into(), json!(color));
            j.insert("width".into(), json!(new.width.unwrap_or(1.5)));
            j.insert("arc".into(), json!(18));
            j.insert("fill".into(), fill(None));
            j.insert("fillOpacity".into(), json!(0.15));
            j.insert("fontColor".into(), json!(color));
            j.insert("fontSize".into(), json!(size));
            j.insert("align".into(), json!("left"));
            j.insert("boxFill".into(), json!("#ffffff"));
            j.insert("pts".into(), json!(points.iter().flat_map(|p| [r3(p[0]), r3(p[1])]).collect::<Vec<_>>()));
            j.insert("rect".into(), json!(tb.map(r3)));
            j.insert("text".into(), json!(text));
            j.insert("rot".into(), json!(turn));
            j.insert("subject".into(), json!("Cloud+"));
        }
        NewKind::Delta { rect, text } => {
            let rect = ok_rect(*rect)?;
            if text.trim().is_empty() {
                return Err(bad("a revision delta needs its revision number"));
            }
            j.insert("type".into(), json!("delta"));
            j.insert("color".into(), json!(color));
            j.insert("width".into(), json!(new.width.unwrap_or(1.5)));
            j.insert("fill".into(), fill(Some("#ffffff")));
            j.insert("fillOpacity".into(), json!(1));
            j.insert("text".into(), json!(text.trim()));
            j.insert("subject".into(), json!(format!("Revision {}", text.trim())));
            j.insert("rect".into(), json!(rect.map(r3)));
            j.insert("rot".into(), json!(turn));
        }
        NewKind::Symbol { rect, id: symbol_id, text } => {
            let rect = ok_rect(*rect)?;
            let def = symbol(symbol_id).ok_or_else(|| bad(&format!("there is no symbol {symbol_id:?}")))?;
            j.insert("type".into(), json!("symbol"));
            j.insert("color".into(), json!(color));
            j.insert("width".into(), json!(new.width.unwrap_or(1.0)));
            j.insert("fill".into(), fill(Some("#ffffff")));
            j.insert("fillOpacity".into(), json!(1));
            j.insert("symbolId".into(), json!(def.id));
            j.insert("text".into(), json!(text.clone().unwrap_or_else(|| def.text.clone())));
            j.insert("subject".into(), json!(if def.subject.is_empty() { def.name.clone() } else { def.subject.clone() }));
            j.insert("rect".into(), json!(rect.map(r3)));
            j.insert("rot".into(), json!(turn));
        }
        NewKind::Stamp { rect, id: stamp_id, sub } => {
            let rect = ok_rect(*rect)?;
            let s = shop_stamp(stamp_id).ok_or_else(|| bad(&format!("there is no shop stamp {stamp_id:?}")))?;
            j.insert("type".into(), json!("stamp"));
            j.insert("opacity".into(), json!(1));
            j.insert("stampId".into(), json!(s.id));
            j.insert("text".into(), json!(s.text));
            j.insert("sub".into(), json!(sub.trim()));
            j.insert("color".into(), json!(new.color.map_or_else(|| s.color.clone(), hex)));
            if let Some(w) = new.width {
                j.insert("width".into(), json!(w));
            }
            if let Some(Some(f)) = new.fill {
                j.insert("fill".into(), json!(hex(f)));
            }
            j.insert("rect".into(), json!(rect.map(r3)));
            j.insert("rot".into(), json!(turn));
            j.insert("subject".into(), json!("Stamp"));
        }
        NewKind::Dimension { from, to, offset, scale } => {
            if !from.iter().chain(to).chain([offset]).all(|v| v.is_finite() && v.abs() < 1e7) || (to[0] - from[0]).hypot(to[1] - from[1]) < 1.0 {
                return Err(bad("a dimension needs two points apart"));
            }
            j.insert("type".into(), json!("dimension"));
            j.insert("color".into(), json!(new.color.map_or_else(|| BLUE.to_owned(), hex)));
            j.insert("width".into(), json!(new.width.unwrap_or(0.75)));
            j.insert("fontSize".into(), json!(10));
            j.insert("ends".into(), json!("arrow"));
            j.insert("pts".into(), json!([from[0], from[1], to[0], to[1]].map(r3)));
            j.insert("offset".into(), json!(r3(*offset)));
            j.insert("scale".into(), scale.clone().unwrap_or(Value::Null));
            j.insert("text".into(), json!(""));
            j.insert("rot".into(), json!(turn));
            j.insert("subject".into(), json!("Dimension"));
        }
    }
    Ok(())
}

/// `/C`, `/IC`, `/CA` and `/BS` of a markup from its JSON, as the classic writes them.
fn write_look(d: &mut Dict, j: &Map<String, Value>) {
    d.set(b"C".to_vec(), rgb(color_in(j, "color").unwrap_or([0.0; 3])));
    match j.get("fill").and_then(Value::as_str).and_then(rgb_of) {
        Some(f) => d.set(b"IC".to_vec(), rgb(f)),
        None => {
            d.remove(b"IC");
        }
    }
    d.set(b"CA".to_vec(), Object::Real(opacity_in(j)));
    let mut bs = Dict::new();
    bs.set(b"Type".to_vec(), Object::name("Border"));
    bs.set(b"W".to_vec(), Object::Real(num_in(j, "width").unwrap_or(1.0).max(0.0)));
    bs.set(b"S".to_vec(), Object::name("S"));
    d.set(b"BS".to_vec(), Object::Dict(bs));
}

// ───────────────────────────── keeping the JSON in step ─────────────────────────────

fn nums_of(o: &Object) -> Option<Vec<f64>> {
    o.as_array()?.iter().map(Object::as_f64).collect()
}

/// After an edit of `d` (one of the markups drawn here, whose JSON `before` the classic read back before the edit):
/// the JSON takes what the edit changed in the annotation (its words, colours, width, opacity, lock, place and
/// points) and the annotation's `/M` as its `modified`, so the classic still reads it as its own.
pub(crate) fn sync(d: &mut Dict, mut j: Map<String, Value>) {
    let Some(kind) = j.get("type").and_then(Value::as_str).and_then(Kind::of) else { return };
    sync_words(d, &mut j, kind);
    sync_look(d, &mut j);
    sync_place(d, &mut j, kind);
    if kind == Kind::Dimension {
        // a dimension that shows its length shows the new one
        d.set(b"Contents".to_vec(), PdfString::text(&dimension_text(&j)));
    }
    if let Some(iso) = d.get(b"M").and_then(text_of).and_then(|m| iso_of(&m)) {
        j.insert("modified".into(), json!(iso));
    }
    d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string()));
}

/// The words a markup shows, from `/Contents` (a symbol's `/Contents` is its name when it shows its own words).
fn sync_words(d: &Dict, j: &mut Map<String, Value>, kind: Kind) {
    let Some(text) = d.get(b"Contents").and_then(text_of) else { return };
    let own = match kind {
        Kind::Symbol => {
            let def = symbol(j.get("symbolId").and_then(Value::as_str).unwrap_or_default());
            let shown = j.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned);
            shown.or_else(|| def.map(|s| s.name.clone())).unwrap_or_default()
        }
        // a stamp's words are its own: its /Contents is its comment
        Kind::Stamp => {
            j.insert("comment".into(), json!(text));
            return;
        }
        // a dimension shows its length until it is given words of its own
        Kind::Dimension => dimension_text(j),
        _ => j.get("text").and_then(Value::as_str).unwrap_or_default().to_owned(),
    };
    if text == own {
        return;
    }
    if kind == Kind::Delta {
        j.insert("subject".into(), json!(format!("Revision {}", text.trim())));
    }
    j.insert("text".into(), json!(text));
}

/// Colours, width, opacity and the lock.
fn sync_look(d: &Dict, j: &mut Map<String, Value>) {
    if let Some(c) = d.get(b"C").and_then(nums_of).and_then(|v| <[f64; 3]>::try_from(v).ok()) {
        let now = hex(c);
        let was = j.get("color").and_then(Value::as_str).map(str::to_ascii_lowercase);
        if was.as_deref() != Some(now.as_str()) {
            // the words follow the line's colour when they had it
            let words = j.get("fontColor").and_then(Value::as_str).map(str::to_ascii_lowercase);
            if words.is_some() && words == was {
                j.insert("fontColor".into(), json!(now));
            }
            j.insert("color".into(), json!(now));
        }
    }
    let fill = d.get(b"IC").and_then(nums_of).and_then(|v| <[f64; 3]>::try_from(v).ok());
    j.insert("fill".into(), fill.map_or(Value::Null, |f| json!(hex(f))));
    if let Some(w) = d.get(b"BS").and_then(Object::as_dict).and_then(|bs| bs.get(b"W")).and_then(Object::as_f64).filter(|w| w.is_finite()) {
        j.insert("width".into(), json!(w));
    }
    if let Some(ca) = d.get(b"CA").and_then(Object::as_f64).filter(|v| v.is_finite()) {
        j.insert("opacity".into(), json!(ca.clamp(0.0, 1.0)));
    }
    let flags = d.get(b"F").and_then(Object::as_int).unwrap_or(0);
    j.insert("locked".into(), json!(flags & FLAG_LOCKED != 0));
}

/// Where it is: a Cloud+'s points (its text box goes along when the whole of it moved), a delta's or symbol's box.
fn sync_place(d: &Dict, j: &mut Map<String, Value>, kind: Kind) {
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    if kind == Kind::Replace {
        if let Some(q) = d.get(b"QuadPoints").and_then(nums_of).filter(|q| !q.is_empty() && q.len().is_multiple_of(8)) {
            j.insert("quads".into(), json!(q.chunks(8).map(|c| c.iter().map(|v| r3(*v)).collect::<Vec<_>>()).collect::<Vec<_>>()));
        }
        return;
    }
    if kind == Kind::Dimension {
        if let Some(l) = d.get(b"L").and_then(nums_of).filter(|l| l.len() == 4) {
            j.insert("pts".into(), json!(l.iter().map(|v| r3(*v)).collect::<Vec<_>>()));
        }
        if let Some(ll) = d.get(b"LL").and_then(Object::as_f64).filter(|v| v.is_finite()) {
            j.insert("offset".into(), json!(r3(-ll)));
        }
        return;
    }
    if kind != Kind::CloudPlus {
        if let Some(rect) = d.get(b"Rect").and_then(nums_of).and_then(|v| <[f64; 4]>::try_from(v).ok()) {
            j.insert("rect".into(), json!(normalize(rect).map(r3)));
        }
        return;
    }
    let was = pts_in(j).unwrap_or_default();
    let Some(now) = d.get(b"Vertices").and_then(nums_of).filter(|v| v.len() >= 6 && v.len().is_multiple_of(2)) else { return };
    if now == was {
        return;
    }
    if let Some((dx, dy)) = moved_by(&was, &now)
        && let Some(tb) = rect_in(j, "rect")
    {
        j.insert("rect".into(), json!([tb[0] + dx, tb[1] + dy, tb[2] + dx, tb[3] + dy].map(r3)));
    }
    j.insert("pts".into(), json!(now.iter().map(|v| r3(*v)).collect::<Vec<_>>()));
}

/// How far `now` lies from `was` when every point moved the same way (the whole was moved, not reshaped).
fn moved_by(was: &[f64], now: &[f64]) -> Option<(f64, f64)> {
    let (dx, dy) = (now.first()? - was.first()?, now.get(1)? - was.get(1)?);
    let same =
        now.len() == was.len() && now.chunks(2).zip(was.chunks(2)).all(|(a, b)| (a[0] - b[0] - dx).abs() < 1e-3 && (a[1] - b[1] - dy).abs() < 1e-3);
    same.then_some((dx, dy))
}

/// After a link (`page`, `index`) is made or changed here, dated `meta`: it carries the classic's JSON, so the classic
/// opens it as its own link (a web address, or a page by `/Dest`), and one of the classic's own stays its own.
pub fn date_link(doc: &mut Document, page: usize, index: usize, meta: &Meta) {
    standard::adopt_link(doc, page, index, meta);
}

/// The classic's name for a review state, as its markup JSON keeps it.
pub fn status_name(state: crate::ReviewState) -> &'static str {
    match state {
        crate::ReviewState::None => "Open",
        crate::ReviewState::Question => "Question",
        crate::ReviewState::Accepted => "Accepted",
        crate::ReviewState::Rejected | crate::ReviewState::Cancelled => "Rejected",
        crate::ReviewState::Completed => "Completed",
    }
}

/// A review status set on the classic markup `d` by `author`: kept in its JSON (`status`, `statusBy`,
/// `statusDate`), its `modified` unchanged, so the classic shows it. `false` when `d` is not a classic markup.
pub(crate) fn set_status(doc: &Document, d: &mut Dict, state: crate::ReviewState, author: &str, meta: &Meta) -> bool {
    let Some(mut j) = json_of(doc, d) else { return false };
    j.insert("status".into(), json!(status_name(state)));
    j.insert("statusBy".into(), json!(author));
    if let Some(iso) = meta.date.as_deref().and_then(iso_of) {
        j.insert("statusDate".into(), json!(iso));
    }
    d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string()));
    true
}

// ───────────────────────────── drawing ─────────────────────────────

fn num_in(j: &Map<String, Value>, k: &str) -> Option<f64> {
    j.get(k).and_then(Value::as_f64).filter(|v| v.is_finite())
}

fn color_in(j: &Map<String, Value>, k: &str) -> Option<Rgb> {
    j.get(k).and_then(Value::as_str).and_then(rgb_of)
}

fn rect_in(j: &Map<String, Value>, k: &str) -> Option<[f64; 4]> {
    let v: Vec<f64> = j.get(k)?.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
    let r = <[f64; 4]>::try_from(v).ok()?;
    r.iter().all(|v| v.is_finite()).then(|| normalize(r))
}

fn pts_in(j: &Map<String, Value>) -> Option<Vec<f64>> {
    let v: Vec<f64> = j.get("pts")?.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
    (v.len() >= 6 && v.len().is_multiple_of(2) && v.iter().all(|x| x.is_finite())).then_some(v)
}

fn opacity_in(j: &Map<String, Value>) -> f64 {
    num_in(j, "opacity").unwrap_or(1.0).clamp(0.0, 1.0)
}

/// The appearance of a markup drawn here, from its JSON (`None` when it can't be drawn).
pub(crate) fn build(d: &Dict) -> Option<Stream> {
    let j = json_in(d)?;
    Kind::of_annot(d, &j)?;
    Some(spec_of(&j)?.form)
}

/// The `/Rect` a markup drawn here takes with its appearance.
pub(crate) fn rect_of(d: &Dict) -> Option<[f64; 4]> {
    let j = json_in(d)?;
    Kind::of_annot(d, &j)?;
    Some(spec_of(&j)?.rect)
}

/// What the classic's `buildSpec` gives for a markup: its subtype, `/Rect`, the keys of its own, `/Contents` and
/// the appearance.
struct Spec {
    subtype: &'static str,
    rect: [f64; 4],
    keys: Vec<(&'static str, Object)>,
    contents: String,
    form: Stream,
}

fn spec_of(j: &Map<String, Value>) -> Option<Spec> {
    match Kind::of(j.get("type")?.as_str()?)? {
        Kind::CloudPlus => cloud_plus(j),
        Kind::Delta => delta(j),
        Kind::Symbol => symbol_spec(j),
        Kind::Stamp => shop::stamp_spec(j),
        Kind::Replace => shop::replace_spec(j),
        Kind::Dimension => shop::dimension_spec(j),
    }
}

type Matrix = [f64; 6];

fn mul(m1: Matrix, m2: Matrix) -> Matrix {
    let [a1, b1, c1, d1, e1, f1] = m1;
    let [a2, b2, c2, d2, e2, f2] = m2;
    [a1 * a2 + b1 * c2, a1 * b2 + b1 * d2, c1 * a2 + d1 * c2, c1 * b2 + d1 * d2, e1 * a2 + f1 * c2 + e2, e1 * b2 + f1 * d2 + f2]
}

fn invert(m: Matrix) -> Option<Matrix> {
    let [a, b, c, d, e, f] = m;
    let det = a * d - b * c;
    (det != 0.0).then(|| [d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det])
}

fn apply(m: Matrix, x: f64, y: f64) -> [f64; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}

fn rotation(deg: f64) -> Matrix {
    let r = deg.to_radians();
    let round12 = |v: f64| (v * 1e12).round() / 1e12;
    let (c, s) = (round12(r.cos()), round12(r.sin()));
    [c, s, -s, c, 0.0, 0.0]
}

/// A page rotation as 0, 90, 180 or 270.
fn norm_rot(r: f64) -> f64 {
    ((((r / 90.0).round() * 90.0) % 360.0) + 360.0) % 360.0
}

/// The frame rotated text and symbols are drawn in, upright on screen: `rect` on the page, `rot` the page's turn.
/// `bx` is the unrotated frame (same centre, sides swapped for 90 and 270), `matrix` maps it onto the page and
/// `bbox` is `annot_rect` in the frame.
struct Frame {
    bx: [f64; 4],
    matrix: Option<Matrix>,
    bbox: [f64; 4],
}

fn rot_frame(rect: [f64; 4], rot: f64, annot_rect: [f64; 4]) -> Frame {
    let r = norm_rot(rot);
    if r == 0.0 {
        return Frame { bx: rect, matrix: None, bbox: annot_rect };
    }
    let (cx, cy) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    let (sw, sh) = if r % 180.0 != 0.0 { (h, w) } else { (w, h) };
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let bx = [cx - sw / 2.0, cy - sh / 2.0, cx + sw / 2.0, cy + sh / 2.0].map(r3);
    let matrix = mul(mul([1.0, 0.0, 0.0, 1.0, -cx, -cy], rotation(r)), [1.0, 0.0, 0.0, 1.0, cx, cy]);
    let inv = invert(matrix);
    let corners = [[annot_rect[0], annot_rect[1]], [annot_rect[2], annot_rect[1]], [annot_rect[2], annot_rect[3]], [annot_rect[0], annot_rect[3]]];
    let cs: Vec<[f64; 2]> = corners.iter().map(|c| inv.map_or(*c, |m| apply(m, c[0], c[1]))).collect();
    let fold = |i: usize, f: fn(f64, f64) -> f64, start: f64| cs.iter().map(|c| c[i]).fold(start, f);
    let bbox = [
        fold(0, f64::min, f64::INFINITY),
        fold(1, f64::min, f64::INFINITY),
        fold(0, f64::max, f64::NEG_INFINITY),
        fold(1, f64::max, f64::NEG_INFINITY),
    ];
    Frame { bx, matrix: Some(matrix), bbox }
}

fn bbox_of(pts: &[f64]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in pts.chunks(2) {
        if let [x, y] = p {
            b = [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)];
        }
    }
    if b.iter().all(|v| v.is_finite()) { b } else { [0.0; 4] }
}

fn inflate(b: [f64; 4], d: f64) -> [f64; 4] {
    [b[0] - d, b[1] - d, b[2] + d, b[3] + d]
}

/// Even-odd point in polygon.
fn inside_polygon(pts: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut inside = false;
    let n = pts.len();
    for i in 0..n {
        let ([xi, yi], [xj, yj]) = (pts[i], pts[(i + n - 1) % n]);
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
    }
    inside
}

/// A content stream and its resources, built as the classic's `Form` builds them.
struct Form {
    ops: Vec<String>,
    gs: Vec<(String, f64, f64)>,
    fonts: (bool, bool),
}

impl Form {
    fn new() -> Self {
        Form { ops: Vec::new(), gs: Vec::new(), fonts: (false, false) }
    }

    fn raw(&mut self, s: impl Into<String>) -> &mut Self {
        self.ops.push(s.into());
        self
    }

    fn op(&mut self, nums: &[f64], op: &str) -> &mut Self {
        let mut s: Vec<String> = nums.iter().map(|v| n(*v)).collect();
        s.push(op.to_owned());
        self.raw(s.join(" "))
    }

    fn alpha(&mut self, ca_stroke: f64, ca_fill: f64) {
        let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
        let key = format!("{}|{}|", r3(ca_stroke), r3(ca_fill));
        let i = match self.gs.iter().position(|g| g.0 == key) {
            Some(i) => i,
            None => {
                self.gs.push((key, r3(ca_stroke), r3(ca_fill)));
                self.gs.len() - 1
            }
        };
        self.raw(format!("/GS{i} gs"));
    }

    fn stroke_rgb(&mut self, c: Rgb) -> &mut Self {
        self.op(&c, "RG")
    }

    fn fill_rgb(&mut self, c: Rgb) -> &mut Self {
        self.op(&c, "rg")
    }

    fn m(&mut self, x: f64, y: f64) -> &mut Self {
        self.op(&[x, y], "m")
    }

    fn l(&mut self, x: f64, y: f64) -> &mut Self {
        self.op(&[x, y], "l")
    }

    fn re(&mut self, x: f64, y: f64, w: f64, h: f64) -> &mut Self {
        self.op(&[x, y, w, h], "re")
    }

    fn path(&mut self, pts: &[f64], closed: bool) -> &mut Self {
        for (i, p) in pts.chunks(2).enumerate() {
            if let [x, y] = p {
                if i == 0 {
                    self.m(*x, *y);
                } else {
                    self.l(*x, *y);
                }
            }
        }
        if closed {
            self.raw("h");
        }
        self
    }

    fn ellipse(&mut self, r: [f64; 4]) -> &mut Self {
        const KAPPA: f64 = 0.552_284_749_8;
        let [x0, y0, x1, y1] = r;
        let (cx, cy, rx, ry) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        self.m(cx + rx, cy);
        self.op(&[cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry], "c");
        self.op(&[cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy], "c");
        self.op(&[cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry], "c");
        self.op(&[cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy], "c");
        self.raw("h")
    }

    /// Stroke colour and width (round caps and joins for `round`), as the classic's `setStroke`.
    fn stroke(&mut self, color: Rgb, width: f64, round: bool) {
        self.stroke_rgb(color).op(&[width.max(0.0)], "w");
        if round {
            self.raw("1 J").raw("1 j");
        }
    }

    /// Text in Helvetica (`bold`: Helvetica-Bold) at `size`, at `x`, `y`.
    fn text(&mut self, bold: bool, size: f64, x: f64, y: f64, s: &str) {
        if bold {
            self.fonts.1 = true;
        } else {
            self.fonts.0 = true;
        }
        let _ = s;
        // the run itself is written as WinAnsi bytes by `finish`, in the order the runs were drawn
        self.raw("BT").raw(format!("/{} {} Tf", if bold { "HelvB" } else { "Helv" }, n(size))).op(&[1.0, 0.0, 0.0, 1.0, x, y], "Tm");
        self.ops.push("\u{0}".to_owned());
        self.raw("Tj").raw("ET");
    }

    /// Text in Helvetica (`bold`: Helvetica-Bold) at `size`, placed by the text matrix `m`.
    fn text_m(&mut self, bold: bool, size: f64, m: Matrix, s: &str) {
        if bold {
            self.fonts.1 = true;
        } else {
            self.fonts.0 = true;
        }
        let _ = s;
        self.raw("BT").raw(format!("/{} {} Tf", if bold { "HelvB" } else { "Helv" }, n(size))).op(&m, "Tm");
        self.ops.push("\u{0}".to_owned());
        self.raw("Tj").raw("ET");
    }

    fn finish(self, bbox: [f64; 4], matrix: Option<Matrix>, text: &[&str]) -> Stream {
        let mut res = Dict::new();
        if !self.gs.is_empty() {
            let mut ext = Dict::new();
            for (i, (_, ca, ca_fill)) in self.gs.iter().enumerate() {
                let mut g = Dict::new();
                g.set(b"Type".to_vec(), Object::name("ExtGState"));
                g.set(b"CA".to_vec(), Object::Real(*ca));
                g.set(b"ca".to_vec(), Object::Real(*ca_fill));
                ext.set(format!("GS{i}").into_bytes(), Object::Dict(g));
            }
            res.set(b"ExtGState".to_vec(), Object::Dict(ext));
        }
        if self.fonts.0 || self.fonts.1 {
            let mut fonts = Dict::new();
            for (name, face, used) in [("Helv", Std14::Helvetica, self.fonts.0), ("HelvB", Std14::HelveticaBold, self.fonts.1)] {
                if used {
                    let mut f = Dict::new();
                    f.set(b"Type".to_vec(), Object::name("Font"));
                    f.set(b"Subtype".to_vec(), Object::name("Type1"));
                    f.set(b"BaseFont".to_vec(), Object::name(face.base_font()));
                    f.set(b"Encoding".to_vec(), Object::name("WinAnsiEncoding"));
                    fonts.set(name.as_bytes().to_vec(), Object::Dict(f));
                }
            }
            res.set(b"Font".to_vec(), Object::Dict(fonts));
        }
        // The text runs are written as WinAnsi bytes; each was kept as a marked placeholder above.
        let mut texts = text.iter();
        let mut content: Vec<u8> = Vec::new();
        for op in &self.ops {
            if op == "\u{0}" {
                if let Some(t) = texts.next() {
                    content.extend(literal(&win_ansi(t)));
                }
            } else {
                content.extend_from_slice(op.as_bytes());
            }
            content.push(b'\n');
        }
        let mut d = Dict::new();
        d.set(b"Type".to_vec(), Object::name("XObject"));
        d.set(b"Subtype".to_vec(), Object::name("Form"));
        d.set(b"FormType".to_vec(), Object::Int(1));
        d.set(b"BBox".to_vec(), num_array(&bbox.map(|v| (v * 1000.0).round() / 1000.0)));
        if let Some(m) = matrix {
            d.set(b"Matrix".to_vec(), num_array(&m.map(|v| (v * 1000.0).round() / 1000.0)));
        }
        d.set(b"Resources".to_vec(), Object::Dict(res));
        Stream::flate(d, &content)
    }
}

/// Text runs drawn by a form, in the order they are drawn (see [`Form::finish`]).
type Runs = Vec<String>;

fn width_of(face: Std14, s: &str, size: f64) -> f64 {
    face.text_width(s, size)
}

/// Word-wraps `text` to `max_w` at `size` in Helvetica, as the classic's `wrapLines`.
fn wrap_lines(text: &str, size: f64, max_w: f64) -> Vec<String> {
    let width = |s: &str| width_of(Std14::Helvetica, s, size);
    let mut out = Vec::new();
    for para in text.split("\r\n").flat_map(|p| p.split(['\r', '\n'])) {
        let mut line = String::new();
        for word in para.split(' ') {
            let cand = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if width(&cand) <= max_w {
                line = cand;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            let mut rest: Vec<char> = word.chars().collect();
            while rest.len() > 1 && width(&rest.iter().collect::<String>()) > max_w {
                let mut k = rest.len() - 1;
                while k > 1 && width(&rest[..k].iter().collect::<String>()) > max_w {
                    k -= 1;
                }
                out.push(rest[..k].iter().collect());
                rest = rest[k..].to_vec();
            }
            line = rest.into_iter().collect();
        }
        out.push(line);
    }
    out
}

/// Largest size (at most `max_size`) at which `text` fits `max_w` in Helvetica-Bold.
fn fit_size(text: &str, max_w: f64, max_size: f64) -> f64 {
    let w1 = width_of(Std14::HelveticaBold, text, 1.0);
    if w1 > 0.0 { max_size.min(max_w / w1) } else { max_size }
}

/// Wrapped words inside `bx` (frame space), clipped to it, as the classic's `drawText`.
fn draw_text(f: &mut Form, runs: &mut Runs, j: &Map<String, Value>, bx: [f64; 4], text: &str, extra_pad: f64, opacity: f64) {
    let fs = num_in(j, "fontSize").unwrap_or(12.0).max(1.0);
    let pad = 2.0 + extra_pad;
    let max_w = (bx[2] - bx[0] - 2.0 * pad).max(1.0);
    let lines = wrap_lines(text, fs, max_w);
    let align = j.get("align").and_then(Value::as_str).unwrap_or("left");
    let color = color_in(j, "fontColor").or_else(|| color_in(j, "color")).unwrap_or([0.0; 3]);
    f.raw("q");
    f.alpha(opacity, opacity);
    f.re(bx[0], bx[1], bx[2] - bx[0], bx[3] - bx[1]).raw("W").raw("n");
    f.fill_rgb(color);
    for (i, ln) in lines.iter().enumerate() {
        let w = width_of(Std14::Helvetica, ln, fs);
        let x = match align {
            "center" => (bx[0] + bx[2]) / 2.0 - w / 2.0,
            "right" => bx[2] - pad - w,
            _ => bx[0] + pad,
        };
        let y = bx[3] - pad - fs * 0.8 - i as f64 * fs * 1.2;
        f.text(false, fs, x, y, ln);
        runs.push(ln.clone());
    }
    f.raw("Q");
}

/// Background and border of a text box (frame space), as the classic's `drawBox`.
fn draw_box(f: &mut Form, fill: Option<Rgb>, color: Rgb, bw: f64, opacity: f64, fill_opacity: f64, bx: [f64; 4]) {
    if fill.is_none() && bw <= 0.0 {
        return;
    }
    f.raw("q");
    f.alpha(opacity, fill_opacity);
    if let Some(c) = fill {
        f.fill_rgb(c).re(bx[0], bx[1], bx[2] - bx[0], bx[3] - bx[1]).raw("f");
    }
    if bw > 0.0 {
        f.stroke(color, bw, false);
        f.re(bx[0] + bw / 2.0, bx[1] + bw / 2.0, bx[2] - bx[0] - bw, bx[3] - bx[1] - bw).raw("S");
    }
    f.raw("Q");
}

/// Length of an arrowhead for a line `lw` wide.
fn head_size(lw: f64) -> f64 {
    (lw * 6.0).max(6.0)
}

/// A closed arrowhead at (`tx`, `ty`) coming from (`fx`, `fy`).
fn closed_head(tx: f64, ty: f64, fx: f64, fy: f64, size: f64) -> [f64; 6] {
    let a = (ty - fy).atan2(tx - fx);
    let (ux, uy) = (a.cos(), a.sin());
    let (px, py) = (-uy, ux);
    let (l, w) = (size, size * 0.45);
    [tx, ty, tx - ux * l + px * w, ty - uy * l + py * w, tx - ux * l - px * w, ty - uy * l - py * w]
}

// ── clouds ──

/// Each scallop is a 160 degree arc.
const SWEEP: f64 = 160.0 * std::f64::consts::PI / 180.0;

fn signed_area(pts: &[f64]) -> f64 {
    let n = pts.len();
    let mut a = 0.0;
    for i in (0..n).step_by(2) {
        let j = (i + 2) % n;
        a += pts[i] * pts[j + 1] - pts[j] * pts[i + 1];
    }
    a / 2.0
}

/// The scallops of a closed outline as cubic Béziers `[x0, y0, c1x, c1y, c2x, c2y, x1, y1]`, `arc` the chord each
/// aims for, as the classic's `cloudCurves`.
fn cloud_curves(pts: &[f64], arc: f64) -> Vec<[f64; 8]> {
    let n = pts.len() / 2;
    if n < 2 {
        return Vec::new();
    }
    let ccw = signed_area(pts) >= 0.0;
    let mut out = Vec::new();
    for i in 0..n {
        let (ax, ay) = (pts[2 * i], pts[2 * i + 1]);
        let (bx, by) = (pts[2 * ((i + 1) % n)], pts[2 * ((i + 1) % n) + 1]);
        let len = (bx - ax).hypot(by - ay);
        if len < 1e-6 {
            continue;
        }
        let k = (len / arc.max(2.0)).round().max(1.0) as usize;
        for s in 0..k {
            let (t0, t1) = (s as f64 / k as f64, (s + 1) as f64 / k as f64);
            out.extend(scallop(ax + (bx - ax) * t0, ay + (by - ay) * t0, ax + (bx - ax) * t1, ay + (by - ay) * t1, ccw));
        }
    }
    out
}

fn scallop(x0: f64, y0: f64, x1: f64, y1: f64, ccw: bool) -> Vec<[f64; 8]> {
    use std::f64::consts::PI;
    let c = (x1 - x0).hypot(y1 - y0);
    let r = c / 2.0 / (SWEEP / 2.0).sin();
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (ux, uy) = ((x1 - x0) / c, (y1 - y0) / c);
    let (nx, ny) = if ccw { (uy, -ux) } else { (-uy, ux) };
    let h = r * (SWEEP / 2.0).cos();
    let (cx, cy) = (mx - nx * h, my - ny * h);
    let a0 = (y0 - cy).atan2(x0 - cx);
    let a1 = (y1 - cy).atan2(x1 - cx);
    let mut sweep = a1 - a0;
    let mid_a = ny.atan2(nx);
    let norm = |a: f64| a.sin().atan2(a.cos());
    if sweep <= 0.0 {
        sweep += 2.0 * PI;
    }
    if norm(norm(a0 + sweep / 2.0) - mid_a).abs() > 1e-6 {
        sweep -= 2.0 * PI;
    }
    let pieces = ((sweep.abs() / (PI / 2.0)).ceil() as usize).max(1);
    let d = sweep / pieces as f64;
    let k = 4.0 / 3.0 * (d / 4.0).tan();
    (0..pieces)
        .map(|i| {
            let s = a0 + d * i as f64;
            let e = s + d;
            let (sx, sy) = (cx + r * s.cos(), cy + r * s.sin());
            let last = i == pieces - 1;
            let (ex, ey) = if last { (x1, y1) } else { (cx + r * e.cos(), cy + r * e.sin()) };
            [
                if i == 0 { x0 } else { sx },
                if i == 0 { y0 } else { sy },
                sx - k * r * s.sin(),
                sy + k * r * s.cos(),
                ex + k * r * e.sin(),
                ey - k * r * e.cos(),
                ex,
                ey,
            ]
        })
        .collect()
}

/// How far the scallops reach past the outline.
fn cloud_bulge(arc: f64) -> f64 {
    let r = arc / 2.0 / (SWEEP / 2.0).sin();
    r * (1.0 + (std::f64::consts::PI - SWEEP / 2.0).cos()) + 1.0
}

/// The point of a closed outline nearest (`x`, `y`).
fn nearest_on_polygon(pts: &[f64], x: f64, y: f64) -> [f64; 2] {
    let n = pts.len() / 2;
    let mut best = [x, y];
    let mut bd = f64::INFINITY;
    for i in 0..n {
        let (ax, ay) = (pts[2 * i], pts[2 * i + 1]);
        let (bx, by) = (pts[2 * ((i + 1) % n)], pts[2 * ((i + 1) % n) + 1]);
        let (dx, dy) = (bx - ax, by - ay);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let (px, py) = (ax + t * dx, ay + t * dy);
        let d = (x - px).hypot(y - py);
        if d < bd {
            bd = d;
            best = [px, py];
        }
    }
    best
}

/// The middle of the box's side nearest (`x`, `y`).
fn nearest_edge_mid(b: [f64; 4], x: f64, y: f64) -> [f64; 2] {
    let mids = [[(b[0] + b[2]) / 2.0, b[1]], [(b[0] + b[2]) / 2.0, b[3]], [b[0], (b[1] + b[3]) / 2.0], [b[2], (b[1] + b[3]) / 2.0]];
    let mut best = mids[0];
    for p in mids {
        if (x - p[0]).hypot(y - p[1]) < (x - best[0]).hypot(y - best[1]) {
            best = p;
        }
    }
    best
}

/// A Cloud+'s arrow: from the middle of the text box's side facing the cloud (`end`) to the cloud (`tip`), stopped
/// on the scallops.
fn cloud_plus_leader(pts: &[f64], tb: [f64; 4], arc: f64) -> ([f64; 2], [f64; 2]) {
    let tip0 = nearest_on_polygon(pts, (tb[0] + tb[2]) / 2.0, (tb[1] + tb[3]) / 2.0);
    let end = nearest_edge_mid(tb, tip0[0], tip0[1]);
    let bulge = cloud_bulge(arc);
    let l = (end[0] - tip0[0]).hypot(end[1] - tip0[1]);
    let tip = if l > bulge * 1.5 { [tip0[0] + (end[0] - tip0[0]) / l * bulge, tip0[1] + (end[1] - tip0[1]) / l * bulge] } else { tip0 };
    (tip, end)
}

fn cloud_plus(j: &Map<String, Value>) -> Option<Spec> {
    let pts = pts_in(j)?;
    let tb = rect_in(j, "rect")?;
    let text = j.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    let color = color_in(j, "color").unwrap_or([0.0; 3]);
    let w = num_in(j, "width").unwrap_or(1.0).max(0.0);
    let lw = if w > 0.0 { w } else { 1.0 };
    let arc = num_in(j, "arc").unwrap_or(18.0);
    let opacity = opacity_in(j);
    let fill_opacity = num_in(j, "fillOpacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let fill = color_in(j, "fill");
    let curves = cloud_curves(&pts, arc);
    let bulge = cloud_bulge(arc);
    let (tip, end) = cloud_plus_leader(&pts, tb, arc);
    let hs = head_size(lw);
    let mut all = pts.clone();
    all.extend(tb);
    all.extend(tip);
    all.extend(end);
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let rect = inflate(bbox_of(&all), lw / 2.0 + bulge.max(hs)).map(r3);
    let mut f = Form::new();
    let mut runs = Runs::new();
    // the cloud
    f.alpha(opacity, fill_opacity);
    f.stroke(color, w, true);
    if let Some(c) = fill {
        f.fill_rgb(c);
    }
    if let Some(first) = curves.first() {
        f.m(first[0], first[1]);
        for c in &curves {
            f.op(&c[2..8], "c");
        }
        f.raw("h");
    }
    f.raw(match (fill.is_some(), w > 0.0) {
        (true, true) => "B",
        (true, false) => "f",
        (false, true) => "S",
        (false, false) => "n",
    });
    // the arrow, its head on the cloud
    f.raw("q");
    f.alpha(opacity, opacity);
    f.stroke(color, lw, true);
    f.m(end[0], end[1]).l(tip[0], tip[1]).raw("S");
    let head = closed_head(tip[0], tip[1], end[0], end[1], hs);
    f.raw("q").raw("[] 0 d");
    f.fill_rgb(color).path(&head, true).raw("B");
    f.raw("Q").raw("Q");
    // the text box, upright on screen
    let fr = rot_frame(tb.map(r3), num_in(j, "rot").unwrap_or(0.0), tb);
    let box_fill = match j.get("boxFill") {
        None => Some([1.0; 3]),
        Some(v) => v.as_str().and_then(rgb_of),
    };
    f.raw("q");
    if let Some(m) = fr.matrix {
        f.op(&m.map(r3), "cm");
    }
    draw_box(&mut f, box_fill, color, lw, opacity, 1.0, fr.bx);
    draw_text(&mut f, &mut runs, j, fr.bx, &text, lw, opacity);
    f.raw("Q");
    let refs: Vec<&str> = runs.iter().map(String::as_str).collect();
    let form = f.finish(rect, None, &refs);
    let mut be = Dict::new();
    be.set(b"S".to_vec(), Object::name("C"));
    be.set(b"I".to_vec(), Object::Int(1));
    Some(Spec {
        subtype: "Polygon",
        rect,
        keys: vec![("Vertices", num_array(&pts.iter().map(|v| r3(*v)).collect::<Vec<_>>())), ("BE", Object::Dict(be))],
        contents: text,
        form,
    })
}

fn delta(j: &Map<String, Value>) -> Option<Spec> {
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let rect = rect_in(j, "rect")?.map(r3);
    let fr = rot_frame(rect, num_in(j, "rot").unwrap_or(0.0), rect);
    let [x0, y0, x1, y1] = fr.bx;
    let (w, h) = (x1 - x0, y1 - y0);
    let lw = num_in(j, "width").filter(|w| *w > 0.0).unwrap_or(1.5);
    let color = color_in(j, "color").unwrap_or([0.0; 3]);
    let opacity = opacity_in(j);
    let fill_opacity = num_in(j, "fillOpacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let tri = [x0 + lw, y0 + lw * 0.6, x1 - lw, y0 + lw * 0.6, (x0 + x1) / 2.0, y1 - lw];
    let mut f = Form::new();
    let mut runs = Runs::new();
    f.raw("q");
    f.alpha(opacity, fill_opacity);
    f.stroke(color, lw, true);
    // always filled (white unless set), so the number reads over the drawing
    f.fill_rgb(color_in(j, "fill").unwrap_or([1.0; 3]));
    f.path(&tri, true).raw("B");
    f.raw("Q");
    let text = j.get("text").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
    if !text.is_empty() {
        let fs = fit_size(&text, w * 0.48, h * 0.42).max(1.0);
        let tw = width_of(Std14::HelveticaBold, &text, fs);
        f.raw("q");
        f.alpha(opacity, opacity);
        f.fill_rgb(color_in(j, "fontColor").unwrap_or(color));
        f.text(true, fs, (x0 + x1) / 2.0 - tw / 2.0, y0 + h / 3.0 - fs * 0.36 + lw * 0.3, &text);
        runs.push(text.clone());
        f.raw("Q");
    }
    let verts: Vec<f64> = match fr.matrix {
        Some(m) => tri.chunks(2).flat_map(|p| apply(m, p[0], p[1])).collect(),
        None => tri.to_vec(),
    };
    let refs: Vec<&str> = runs.iter().map(String::as_str).collect();
    let form = f.finish(fr.bbox, fr.matrix, &refs);
    Some(Spec {
        subtype: "Polygon",
        rect,
        keys: vec![("Vertices", num_array(&verts.iter().map(|v| r3(*v)).collect::<Vec<_>>()))],
        contents: j.get("text").and_then(Value::as_str).unwrap_or_default().to_owned(),
        form,
    })
}

fn symbol_spec(j: &Map<String, Value>) -> Option<Spec> {
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let rect = rect_in(j, "rect")?.map(r3);
    let rot = num_in(j, "rot").unwrap_or(0.0);
    let fr = rot_frame(rect, rot, rect);
    let id = j.get("symbolId").and_then(Value::as_str).unwrap_or_default();
    let def = symbol(id);
    let [x0, y0, x1, y1] = fr.bx;
    let (w, h) = (x1 - x0, y1 - y0);
    let p = |u: f64, v: f64| [x0 + u * w, y0 + v * h];
    let lw = num_in(j, "width").filter(|w| *w > 0.0).unwrap_or(1.0);
    let color = color_in(j, "color").unwrap_or([0.0; 3]);
    let opacity = opacity_in(j);
    let fill_opacity = num_in(j, "fillOpacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let mut f = Form::new();
    let mut runs = Runs::new();
    f.raw("q");
    f.alpha(opacity, fill_opacity);
    f.stroke(color, lw, true);
    f.fill_rgb(color_in(j, "fill").unwrap_or([1.0; 3]));
    let fallback = vec![json!(["rect", 0, 0, 1, 1])];
    let draw = def.map_or(&fallback, |d| &d.draw);
    let mut text_at: Option<(f64, f64, f64)> = None;
    for prim in draw {
        let Some(a) = prim.as_array() else { continue };
        let num = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(0.0);
        let filled = a.last().and_then(Value::as_str) == Some("fill");
        let paint = |f: &mut Form, filled: bool| {
            f.raw(if filled { "B" } else { "S" });
        };
        match a.first().and_then(Value::as_str) {
            Some("rect") => {
                let (pa, pb) = (p(num(1), num(2)), p(num(3), num(4)));
                f.re(pa[0], pa[1], pb[0] - pa[0], pb[1] - pa[1]);
                paint(&mut f, filled);
            }
            Some("line") => {
                let (pa, pb) = (p(num(1), num(2)), p(num(3), num(4)));
                f.m(pa[0], pa[1]).l(pb[0], pb[1]).raw("S");
            }
            Some("poly") => {
                let list: Vec<f64> = a.get(1).and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
                let closed = a.get(2).and_then(Value::as_bool) == Some(true);
                let pts: Vec<f64> = list.chunks(2).filter(|c| c.len() == 2).flat_map(|c| p(c[0], c[1])).collect();
                f.path(&pts, closed);
                paint(&mut f, filled && closed);
            }
            Some("circle") => {
                let c = p(num(1), num(2));
                let r = num(3) * w.min(h);
                f.ellipse([c[0] - r, c[1] - r, c[0] + r, c[1] + r]);
                paint(&mut f, filled);
            }
            Some("text") => text_at = Some((num(1), num(2), num(3))),
            _ => {}
        }
    }
    f.raw("Q");
    let words =
        j.get("text").and_then(Value::as_str).map(str::to_owned).or_else(|| def.map(|d| d.text.clone())).unwrap_or_default().trim().to_owned();
    if !words.is_empty()
        && let Some((u, v, height)) = text_at
    {
        let [cx, cy] = p(u, v);
        let fs = fit_size(&words, w * 0.84, h * height).max(1.0);
        let tw = width_of(Std14::HelveticaBold, &words, fs);
        f.raw("q");
        f.alpha(opacity, opacity);
        f.fill_rgb(color_in(j, "fontColor").unwrap_or(color));
        f.text(true, fs, cx - tw / 2.0, cy - fs * 0.36, &words);
        runs.push(words.clone());
        f.raw("Q");
    }
    let refs: Vec<&str> = runs.iter().map(String::as_str).collect();
    let form = f.finish(fr.bbox, fr.matrix, &refs);
    let mut keys = vec![("Name", Object::name(if id.is_empty() { "Symbol" } else { id }))];
    let turn = norm_rot(rot);
    if turn != 0.0 {
        keys.push(("Rotate", Object::Int(turn as i64)));
    }
    let shown = j.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_owned);
    Some(Spec { subtype: "Stamp", rect, keys, contents: shown.or_else(|| def.map(|d| d.name.clone())).unwrap_or_default(), form })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_name_the_same_second_however_they_are_written() {
        assert_eq!(utc_second("D:20261130120005Z"), utc_second("2026-11-30T12:00:05.123Z"));
        assert_eq!(utc_second("D:20261130120005"), utc_second("D:20261130120005+00'00'"));
        assert_ne!(utc_second("D:20261130120005Z"), utc_second("D:20261130120006Z"));
        // a date in another zone was written by neither program
        assert_eq!(utc_second("D:20261130120005+05'00'"), None);
        assert_eq!(iso_of("D:20261130120005Z").as_deref(), Some("2026-11-30T12:00:05.000Z"));
        // a date cut short stands for the first moment of what it names
        assert_eq!(utc_second("D:2026"), utc_second("2026-01-01T00:00:00Z"));
    }

    #[test]
    fn the_classic_reads_back_only_json_whose_modified_matches_m() {
        let json = r#"{"id":"m1","type":"delta","modified":"2026-11-30T12:00:05.000Z","rect":[0,0,23,20]}"#;
        let mut d = Dict::new();
        d.set(KEY.to_vec(), PdfString::text(json));
        d.set(b"M".to_vec(), PdfString::literal(b"D:20261130120005Z".to_vec()));
        assert_eq!(drawn_kind(&d), Some(Kind::Delta));
        d.set(b"M".to_vec(), PdfString::literal(b"D:20261130120009Z".to_vec()));
        assert_eq!(drawn_kind(&d), None, "an edit by another program leaves /M ahead of the JSON");
        d.set(b"M".to_vec(), PdfString::literal(b"D:20261130120005Z".to_vec()));
        d.set(KEY.to_vec(), PdfString::text(&json.replace("delta", "teapot")));
        assert_eq!(drawn_kind(&d), None, "a type the classic does not know");
    }

    #[test]
    fn scallops_bulge_outward_whichever_way_the_outline_runs() {
        let square = [0.0, 0.0, 100.0, 0.0, 100.0, 100.0, 0.0, 100.0];
        let reversed = [0.0, 100.0, 100.0, 100.0, 100.0, 0.0, 0.0, 0.0];
        for pts in [square, reversed] {
            let curves = cloud_curves(&pts, 18.0);
            let b = bbox_of(&curves.iter().flat_map(|c| [c[2], c[3], c[4], c[5]]).collect::<Vec<_>>());
            assert!(b[0] < 0.0 && b[1] < 0.0 && b[2] > 100.0 && b[3] > 100.0, "control points reach outside the square: {b:?}");
            assert!(b[0] > -cloud_bulge(18.0) * 2.0, "but not far outside");
        }
    }

    #[test]
    fn a_cloud_plus_arrow_runs_from_its_box_to_the_cloud() {
        let pts = [0.0, 0.0, 100.0, 0.0, 100.0, 100.0, 0.0, 100.0];
        let tb = [200.0, 40.0, 300.0, 60.0];
        let (tip, end) = cloud_plus_leader(&pts, tb, 18.0);
        assert_eq!(end, [200.0, 50.0], "the middle of the side facing the cloud");
        assert!(tip[0] > 100.0 && tip[0] < 200.0 && (tip[1] - 50.0).abs() < 1e-9, "stopped on the scallops, short of the outline");
    }

    #[test]
    fn a_symbol_is_its_real_size_at_the_page_scale_and_its_paper_size_without_one() {
        let fd = symbol("fire-damper").expect("the shop's fire damper");
        // 1/4" = 1'-0": a point of paper is 2/3 of a real inch, so 12 real inches are 18 points.
        let [w, h] = fd.size_on_page(Some(48.0 / 72.0));
        assert!((w - 18.0).abs() < 1e-9 && (h - 18.0).abs() < 1e-9);
        let [pw, _] = fd.size_on_page(None);
        assert!((pw - fd.paper[0] * 72.0).abs() < 1e-9);
        // a tag has no real size: paper size at any scale
        let tag = symbol("duct-size-tag").expect("the shop's duct size tag");
        assert_eq!(tag.size_on_page(Some(0.5)), tag.size_on_page(None));
        assert!(symbols().len() >= 10, "the whole table is read");
    }

    #[test]
    fn rotated_frames_swap_their_sides_about_the_same_centre() {
        let fr = rot_frame([0.0, 0.0, 40.0, 20.0], 90.0, [0.0, 0.0, 40.0, 20.0]);
        let [x0, y0, x1, y1] = fr.bx;
        assert!(((x1 - x0) - 20.0).abs() < 1e-9 && ((y1 - y0) - 40.0).abs() < 1e-9);
        assert!(((x0 + x1) / 2.0 - 20.0).abs() < 1e-9 && ((y0 + y1) / 2.0 - 10.0).abs() < 1e-9);
        let m = fr.matrix.expect("a turned frame has a matrix");
        let back = apply(m, fr.bx[0], fr.bx[1]);
        assert!(back.iter().all(|v| v.is_finite()));
    }

    // ── round trips through the document ──

    use std::sync::Arc;

    use pdfcraft_cos::{Document, ObjRef, SaveOptions, write_incremental};

    use crate::lookup::{annot_dict, page_refs};

    /// One page, 612 x 792, turned by `rotate`, with `annots` as its annotations.
    fn page_with(rotate: i64, annots: &[String]) -> Document {
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate {rotate} /Annots [{}] >>",
                (0..annots.len()).map(|i| format!("{} 0 R", i + 4)).collect::<Vec<_>>().join(" ")
            ),
        ];
        objs.extend(annots.iter().cloned());
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        Document::open(Arc::new(out)).expect("opens")
    }

    fn reopen(doc: &Document) -> Document {
        Document::open(Arc::new(write_incremental(doc, &SaveOptions::default()).expect("writes"))).expect("reopens")
    }

    fn at(date: &str) -> Meta {
        Meta { date: Some(date.into()), id: "a1b2".into() }
    }

    fn annot_at(doc: &Document, index: usize) -> (ObjRef, Dict) {
        let p = page_refs(doc).expect("pages")[0];
        let r = annots(doc, p)[index].as_ref().expect("an indirect annotation");
        (r, annot_dict(doc, r))
    }

    fn ap(doc: &Document, d: &Dict) -> String {
        let n = d.get(b"AP").and_then(Object::as_dict).and_then(|a| a.reference(b"N")).expect("an appearance");
        let obj = doc.get(n);
        let Object::Stream(s) = &*obj else { panic!("not a stream") };
        String::from_utf8_lossy(&s.decoded().expect("decodes")).into_owned()
    }

    fn nums(d: &Dict, k: &[u8]) -> Vec<f64> {
        d.get(k).and_then(nums_of).expect("numbers")
    }

    fn cloud_plus(doc: &mut Document) -> usize {
        let new = NewClassic {
            page: 0,
            kind: NewKind::CloudPlus {
                points: vec![[100.0, 100.0], [200.0, 100.0], [200.0, 200.0], [100.0, 200.0]],
                text_box: [260.0, 140.0, 420.0, 160.0],
                text: "SEE REVISED LAYOUT".into(),
                font_size: 12.0,
            },
            color: None,
            fill: None,
            width: None,
            author: "Estimator".into(),
        };
        add_classic(doc, &new, &at("D:20261130120000Z")).expect("added")
    }

    #[test]
    fn a_cloud_plus_made_here_is_the_classics_own_with_its_box_beside_the_cloud() {
        let mut doc = page_with(0, &[]);
        let i = cloud_plus(&mut doc);
        let doc = reopen(&doc);
        let (_, d) = annot_at(&doc, i);
        let j = json_of(&doc, &d).expect("the classic reads it back as its own");
        assert_eq!(j.get("type").and_then(Value::as_str), Some("cloudplus"));
        assert_eq!(d.name(b"Subtype"), Some(&b"Polygon"[..]), "other programs see a polygon with a cloudy border");
        assert!(d.get(b"BE").is_some());
        let rect = nums(&d, b"Rect");
        assert!(rect[0] < 100.0 && rect[1] < 100.0 && rect[2] > 420.0 && rect[3] > 200.0, "the cloud and its box are inside {rect:?}");
        let drawn = ap(&doc, &d);
        assert!(drawn.contains("(SEE REVISED LAYOUT)") && drawn.contains(" c\n"), "its words and its scallops are drawn");
        assert_eq!(d.get(b"Contents").and_then(text_of).as_deref(), Some("SEE REVISED LAYOUT"));
    }

    #[test]
    fn a_text_box_inside_the_cloud_is_refused() {
        let mut doc = page_with(0, &[]);
        let new = NewClassic {
            page: 0,
            kind: NewKind::CloudPlus {
                points: vec![[100.0, 100.0], [300.0, 100.0], [300.0, 300.0], [100.0, 300.0]],
                text_box: [150.0, 150.0, 250.0, 170.0],
                text: "X".into(),
                font_size: 12.0,
            },
            color: None,
            fill: None,
            width: None,
            author: String::new(),
        };
        assert!(add_classic(&mut doc, &new, &at("D:20261130120000Z")).is_err());
    }

    #[test]
    fn moving_a_cloud_plus_takes_its_box_along_and_keeps_it_the_classics() {
        let mut doc = page_with(0, &[]);
        let i = cloud_plus(&mut doc);
        let before = json_of(&doc, &annot_at(&doc, i).1).expect("ours");
        crate::move_annotation(&mut doc, 0, i, 30.0, -10.0, &at("D:20261130120500Z")).expect("moved");
        let doc = reopen(&doc);
        let (_, d) = annot_at(&doc, i);
        let after = json_of(&doc, &d).expect("still the classic's own after the move: its modified follows /M");
        let (b, a) = (rect_in(&before, "rect").expect("box"), rect_in(&after, "rect").expect("box"));
        assert!((a[0] - b[0] - 30.0).abs() < 1e-6 && (a[1] - b[1] + 10.0).abs() < 1e-6, "the text box moved with the cloud");
        let (pb, pa) = (pts_in(&before).expect("pts"), pts_in(&after).expect("pts"));
        assert!(pa.iter().zip(&pb).step_by(2).all(|(x1, x0)| (x1 - x0 - 30.0).abs() < 1e-6));
    }

    #[test]
    fn retyping_a_delta_redraws_its_number_and_its_subject() {
        let mut doc = page_with(0, &[]);
        let new = NewClassic {
            page: 0,
            kind: NewKind::Delta { rect: [50.0, 50.0, 73.0, 70.0], text: "2".into() },
            color: None,
            fill: None,
            width: None,
            author: String::new(),
        };
        let i = add_classic(&mut doc, &new, &at("D:20261130120000Z")).expect("added");
        let first = ap(&doc, &annot_at(&doc, i).1);
        crate::set_contents(&mut doc, 0, i, "3", &at("D:20261130120100Z")).expect("retyped");
        let (_, d) = annot_at(&doc, i);
        let j = json_of(&doc, &d).expect("still the classic's own");
        assert_eq!(j.get("text").and_then(Value::as_str), Some("3"));
        assert_eq!(j.get("subject").and_then(Value::as_str), Some("Revision 3"));
        let now = ap(&doc, &d);
        assert!(first.contains("(2)") && now.contains("(3)") && !now.contains("(2)"), "the triangle shows the new number");
    }

    #[test]
    fn a_question_on_a_classic_markup_is_kept_where_the_classic_reads_it() {
        let mut doc = page_with(0, &[]);
        let i = cloud_plus(&mut doc);
        let reply = crate::set_review_state(&mut doc, 0, i, crate::ReviewState::Question, "Checker", &at("D:20261130130000Z")).expect("set");
        let doc = reopen(&doc);
        let (r, d) = annot_at(&doc, i);
        let j = json_of(&doc, &d).expect("a status leaves the markup the classic's own");
        assert_eq!(j.get("status").and_then(Value::as_str), Some("Question"));
        assert_eq!(j.get("statusBy").and_then(Value::as_str), Some("Checker"));
        let (_, rd) = annot_at(&doc, reply);
        assert!(rd.get(REPLY_KEY).is_some(), "a note the classic rebuilds from its JSON");
        assert_eq!(rd.reference(b"IRT"), Some(r), "answering the markup itself");
        let listed = crate::summaries(&doc).into_iter().find(|s| s.index == i).expect("listed");
        assert_eq!(listed.classic_status.as_deref(), Some("Question"));
        assert_eq!(listed.classic_kind.as_deref(), Some("cloudplus"));
    }

    #[test]
    fn a_question_on_another_programs_markup_is_a_state_reply_only() {
        let mut doc = page_with(0, &["<< /Type /Annot /Subtype /Square /Rect [10 10 50 50] /C [1 0 0] >>".into()]);
        let reply = crate::set_review_state(&mut doc, 0, 0, crate::ReviewState::Question, "Checker", &at("D:20261130130000Z")).expect("set");
        let (_, rd) = annot_at(&doc, reply);
        assert_eq!(rd.get(b"State").and_then(text_of).as_deref(), Some("Question"));
        assert!(rd.get(REPLY_KEY).is_none());
        assert!(json_of(&doc, &annot_at(&doc, 0).1).is_none());
    }

    #[test]
    fn the_classics_own_symbol_on_a_turned_page_is_drawn_upright_in_its_box() {
        // As the classic writes a fire damper on a page turned a quarter: its JSON, no appearance yet.
        let json = r##"{"id":"m9","type":"symbol","color":"#e0201b","width":1,"fill":"#ffffff","fillOpacity":1,"symbolId":"fire-damper","text":"FD","rect":[100,100,130,140],"rot":90,"modified":"2026-11-30T12:00:00.000Z"}"##;
        let hex: String = std::iter::once("FEFF".to_owned()).chain(json.encode_utf16().map(|u| format!("{u:04X}"))).collect();
        let mut doc = page_with(
            90,
            &[format!("<< /Type /Annot /Subtype /Stamp /Rect [100 100 130 140] /Name /fire-damper /M (D:20261130120000Z) /JDPDF <{hex}> >>")],
        );
        let (r, d) = annot_at(&doc, 0);
        assert_eq!(drawn_kind(&d), Some(Kind::Symbol));
        crate::set_appearance(&mut doc, r).expect("drawn here");
        let (_, d) = annot_at(&doc, 0);
        assert_eq!(nums(&d, b"Rect"), vec![100.0, 100.0, 130.0, 140.0], "its box stays the classic's");
        let n = d.get(b"AP").and_then(Object::as_dict).and_then(|a| a.reference(b"N")).expect("an appearance");
        let obj = doc.get(n);
        let Object::Stream(s) = &*obj else { panic!("not a stream") };
        assert!(s.dict.get(b"Matrix").is_some(), "turned upright for the page");
        assert!(ap(&doc, &d).contains("(FD)"));
    }
}
