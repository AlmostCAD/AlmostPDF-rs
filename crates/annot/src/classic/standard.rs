//! The standard markups both programs make (shapes, lines, clouds, ink, text markups, notes, measurements, counts,
//! text boxes, callouts, stamps, signatures, Replace Text, links and redaction marks) kept as the classic AlmostPDF's
//! own.
//!
//! The classic draws these from its JSON (its `appearance.js`), so the JSON alone has to say everything it draws:
//! where the markup is, its look and, for a measurement, its scale. A markup made here gets that JSON when it is made
//! ([`adopt`]); after every change here the JSON is written again from the annotation ([`resync`]), keeping what only
//! the classic knows (its id, its replies and status, a cloud's arc) and taking `/M` as its `modified`, so the classic
//! reads it back as its own, changed as it was changed here. Each field is read the way the classic's writer wrote
//! it: a markup the classic wrote gives back its own JSON (the tests check this against annotations its writer made).

use pdfcraft_cos::{Dict, Document, Object, PdfString};
use serde_json::{Map, Value, json};

use super::{KEY, TYPES, hex, iso_of, text_of};
use crate::types::{FLAG_LOCKED, Meta, Shape};

/// The classic types kept here. Any other classic type is left as the classic wrote it. (The classic's own stamps,
/// Replace Text and dimensions are drawn here from their JSON: `classic::shop`.)
const KEPT: [&str; 24] = [
    "rect",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "cloud",
    "pen",
    "highlighter",
    "texthl",
    "strikeout",
    "underline",
    "squiggly",
    "note",
    "m-length",
    "m-polylength",
    "m-area",
    "m-count",
    "text",
    "callout",
    "stamp",
    "image",
    "link",
    "redact",
    "replace",
];

/// The classic's cloud arc when nothing says another.
const ARC: f64 = 18.0;

fn r3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Values given by reference are followed when there is a document to follow them in.
fn get(doc: Option<&Document>, d: &Dict, k: &[u8]) -> Option<Object> {
    let o = d.get(k)?;
    Some(match doc {
        Some(doc) => (*doc.resolve(o)).clone(),
        None => o.clone(),
    })
}

fn nums(doc: Option<&Document>, o: &Object) -> Option<Vec<f64>> {
    o.as_array()?
        .iter()
        .map(|v| match doc {
            Some(doc) => doc.resolve(v).as_f64(),
            None => v.as_f64(),
        })
        .map(|v| v.filter(|v| v.is_finite()))
        .collect()
}

fn nums_at(doc: Option<&Document>, d: &Dict, k: &[u8]) -> Option<Vec<f64>> {
    nums(doc, &get(doc, d, k)?)
}

fn text_at(doc: Option<&Document>, d: &Dict, k: &[u8]) -> Option<String> {
    get(doc, d, k).as_ref().and_then(text_of)
}

fn name_at(doc: Option<&Document>, d: &Dict, k: &[u8]) -> Option<String> {
    get(doc, d, k).and_then(|o| o.as_name().map(|n| String::from_utf8_lossy(n).into_owned()))
}

/// The classic type a standard annotation is, as the classic's writer marks each one (`SUBTYPE_OF`, `/IT`, `/BE`).
fn type_of(doc: Option<&Document>, d: &Dict) -> Option<&'static str> {
    let it = name_at(doc, d, b"IT").unwrap_or_default();
    let measured = d.get(b"Measure").is_some();
    Some(match d.name(b"Subtype")? {
        b"Square" => "rect",
        b"Circle" => "ellipse",
        b"Line" if measured && it == "LineDimension" => "m-length",
        b"Line" => "line",
        b"PolyLine" if measured && it == "PolyLineDimension" => "m-polylength",
        b"PolyLine" => "polyline",
        b"Polygon" if measured && it == "PolygonDimension" => "m-area",
        b"Polygon" if get(doc, d, b"BE").and_then(|b| b.as_dict().and_then(|b| b.name(b"S").map(|s| s == b"C"))).unwrap_or(false) => "cloud",
        b"Polygon" => "polygon",
        b"Ink" if it == "PCCountMarks" => "m-count",
        b"Ink" if it == "FreehandHighlight" => "highlighter",
        // a signature drawn by hand is the classic's picture, not a pen markup
        b"Ink" if text_at(doc, d, b"Subj").as_deref() == Some("Signature") => "image",
        b"Ink" => "pen",
        b"Highlight" => "texthl",
        b"StrikeOut" if it != "StrikeOutTextEdit" => "strikeout",
        b"Underline" => "underline",
        b"Squiggly" => "squiggly",
        b"Text" => "note",
        b"StrikeOut" if it == "StrikeOutTextEdit" => "replace",
        b"FreeText" if it == "FreeTextCallout" || d.get(b"CL").is_some() => "callout",
        b"FreeText" => "text",
        b"Stamp" => review::stamp_type(doc, d)?,
        b"Link" => "link",
        b"Redact" => "redact",
        _ => return None,
    })
}

/// Two classic types the same annotation can be (the classic's highlighter is ink like its pen).
fn same_kind(had: &str, now: &str) -> bool {
    // (a count of the classic is ink to anyone else)
    had == now || matches!((had, now), ("pen" | "m-count", "highlighter") | ("highlighter" | "m-count", "pen"))
}

/// The classic's line heads from `/LE` (`LE_TO_HEAD` in its `geom.js`).
fn head(le: &[u8]) -> &'static str {
    match le {
        b"OpenArrow" | b"ROpenArrow" => "open",
        b"ClosedArrow" | b"RClosedArrow" => "closed",
        b"Circle" => "dot",
        b"Square" => "square",
        b"Slash" | b"Butt" => "slash",
        b"Diamond" => "diamond",
        _ => "none",
    }
}

/// Real inches per unit of a number format's unit (the classic's `IN_PER_UNIT`).
fn inches_per(unit: &str) -> Option<f64> {
    let u = unit.trim().to_ascii_lowercase().replace('.', "");
    let u = u.strip_suffix('s').filter(|s| !s.is_empty() && *s != "in").unwrap_or(&u).to_owned();
    Some(match u.as_str() {
        "in" | "inch" | "inche" | "\"" => 1.0,
        "ft" | "feet" | "foot" | "'" => 12.0,
        "yd" | "yard" => 36.0,
        "mi" | "mile" => 63360.0,
        "mm" | "millimeter" | "millimetre" => 1.0 / 25.4,
        "cm" | "centimeter" | "centimetre" => 1.0 / 2.54,
        "m" | "meter" | "metre" => 1.0 / 0.0254,
        "km" => 1000.0 / 0.0254,
        "pt" | "point" => 1.0 / 72.0,
        _ => return None,
    })
}

/// A measurement's scale as the classic keeps it, `{ ratio (real inches per point), label, units, precision }`, from
/// the annotation's `/Measure`: the first distance format converts points to its unit.
fn scale_of(doc: Option<&Document>, d: &Dict) -> Option<Value> {
    let m = get(doc, d, b"Measure")?;
    let m = m.as_dict()?;
    let fmts = match doc {
        Some(doc) => (*doc.resolve(m.get(b"X")?)).clone(),
        None => m.get(b"X")?.clone(),
    };
    let fmt = |o: &Object| -> Option<(String, f64, f64)> {
        let o = match doc {
            Some(doc) => (*doc.resolve(o)).clone(),
            None => o.clone(),
        };
        let f = o.as_dict()?;
        // a decimal format's D is a power of ten, a fraction's the denominator (ISO 32000-2 Table 267)
        let fraction = f.name(b"F") == Some(b"F");
        let d = f.get(b"D").and_then(Object::as_f64).filter(|d| d.is_finite() && *d >= 1.0).unwrap_or(0.0);
        Some((f.get(b"U").and_then(text_of).unwrap_or_default(), f.get(b"C").and_then(Object::as_f64)?, if fraction { d } else { -d }))
    };
    let list: Vec<(String, f64, f64)> = fmts.as_array()?.iter().filter_map(fmt).collect();
    let (u0, c0, _) = list.first()?;
    let ratio = c0 * inches_per(u0)?;
    if !(ratio.is_finite() && ratio > 0.0) {
        return None;
    }
    let (units, precision) = units_of(&list);
    Some(json!({ "ratio": ratio, "label": m.get(b"R").and_then(text_of).unwrap_or_default(), "units": units, "precision": precision }))
}

/// The classic's units and precision for a chain of number formats `(unit, factor, D)`: D positive for a fraction's
/// denominator, negative for a decimal format's power of ten.
fn units_of(list: &[(String, f64, f64)]) -> (&'static str, f64) {
    let unit = |u: &str| inches_per(u).map(f64::to_bits);
    let u0 = list.first().map_or("", |l| l.0.as_str());
    let feet = unit(u0) == unit("ft");
    let then_inches = list.get(1).is_some_and(|(u, _, _)| unit(u) == unit("in"));
    let last = list.last().map_or(0.0, |l| l.2);
    let fraction = if last >= 1.0 { last } else { 16.0 };
    let decimals = |or: f64| if last <= -1.0 { (-last).log10().round() } else { or };
    if feet && then_inches {
        ("ft-in", fraction)
    } else if feet {
        ("ft", decimals(2.0))
    } else if unit(u0) == unit("in") {
        ("in", fraction)
    } else {
        (["mm", "cm", "m"].into_iter().find(|m| unit(u0) == unit(m)).unwrap_or("mm"), decimals(0.0))
    }
}

/// Points of a flat number list, rounded as the classic writes them.
fn flat(v: &[f64]) -> Value {
    json!(v.iter().map(|x| r3(*x)).collect::<Vec<_>>())
}

/// What every kept markup says of its look and its maker: colour, opacity, width, dash, lock, author, subject.
/// Returns the fields and the line's width and opacity.
fn common(doc: Option<&Document>, d: &Dict, kind: &str) -> (Map<String, Value>, f64, f64) {
    let mut j = Map::new();
    let color = nums_at(doc, d, b"C").and_then(|c| <[f64; 3]>::try_from(c).ok()).unwrap_or([0.0; 3]);
    j.insert("color".into(), json!(hex(color)));
    let opacity = get(doc, d, b"CA").and_then(|o| o.as_f64()).filter(|v| v.is_finite()).map_or(1.0, |v| v.clamp(0.0, 1.0));
    j.insert("opacity".into(), json!(r3(opacity)));
    let bs = get(doc, d, b"BS");
    let bs = bs.as_ref().and_then(Object::as_dict);
    let width = bs.and_then(|b| b.get(b"W")).and_then(Object::as_f64).or_else(|| nums_at(doc, d, b"Border").and_then(|b| b.get(2).copied()));
    let width = width.filter(|w| w.is_finite()).unwrap_or(1.0).max(0.0);
    // (a note, the text markups and a stamp drawn here have no line width in the classic)
    if !matches!(kind, "note" | "texthl" | "strikeout" | "underline" | "squiggly" | "replace" | "stamp") {
        j.insert("width".into(), json!(r3(width)));
    }
    let dash = bs.filter(|b| b.name(b"S") == Some(b"D")).and_then(|b| b.get(b"D")).and_then(|o| nums(None, o)).filter(|v| !v.is_empty());
    j.insert("dash".into(), dash.map_or(Value::Null, |v| flat(&v)));
    let flags = get(doc, d, b"F").and_then(|o| o.as_int()).unwrap_or(0);
    j.insert("locked".into(), json!(flags & FLAG_LOCKED != 0));
    for (key, field) in [(&b"T"[..], "author"), (b"Subj", "subject")] {
        if let Some(t) = text_at(doc, d, key) {
            j.insert(field.into(), json!(t));
        }
    }
    (j, width, opacity)
}

/// A rectangle's or ellipse's box: where its line runs (`/RD` says how far in from `/Rect`, else half the width).
fn inner_box(doc: Option<&Document>, d: &Dict, width: f64) -> Option<Value> {
    let r = nums_at(doc, d, b"Rect").and_then(|r| <[f64; 4]>::try_from(r).ok()).map(super::super::create::normalize)?;
    let rd = nums_at(doc, d, b"RD").filter(|v| v.len() == 4 && v.iter().all(|x| *x >= 0.0)).unwrap_or_else(|| vec![width / 2.0; 4]);
    let inner = [r[0] + rd[0], r[1] + rd[1], r[2] - rd[2], r[3] - rd[3]];
    (inner[2] >= inner[0] && inner[3] >= inner[1]).then(|| flat(&inner))
}

/// A line's or polyline's points, from `/L` or `/Vertices`.
fn line_points(doc: Option<&Document>, d: &Dict) -> Option<Value> {
    let line = d.name(b"Subtype") == Some(b"Line");
    let mut pts = nums_at(doc, d, if line { b"L" } else { b"Vertices" }).filter(|p| p.len() >= 4 && p.len().is_multiple_of(2))?;
    if line {
        pts.truncate(4);
    }
    Some(flat(&pts))
}

/// A line's two heads, from `/LE`.
fn heads(doc: Option<&Document>, d: &Dict) -> [&'static str; 2] {
    let le = get(doc, d, b"LE");
    let names: Vec<Vec<u8>> =
        le.as_ref().and_then(Object::as_array).map_or_else(Vec::new, |a| a.iter().filter_map(|o| o.as_name().map(<[u8]>::to_vec)).collect());
    [0, 1].map(|i| head(names.get(i).map_or(&b""[..], Vec::as_slice)))
}

/// Ink's strokes, as the classic's `paths`.
fn ink_paths(doc: Option<&Document>, d: &Dict) -> Option<Value> {
    let ink = get(doc, d, b"InkList")?;
    let stroke = |p: &Object| match doc {
        Some(doc) => nums(Some(doc), &doc.resolve(p)),
        None => nums(None, p),
    };
    let paths: Vec<Value> = ink.as_array()?.iter().filter_map(stroke).filter(|p| p.len() >= 2).map(|p| flat(&p)).collect();
    (!paths.is_empty()).then(|| json!(paths))
}

/// A text markup's quadrilaterals, eight numbers each.
fn quads(doc: Option<&Document>, d: &Dict) -> Option<Value> {
    let q = nums_at(doc, d, b"QuadPoints").filter(|q| !q.is_empty() && q.len().is_multiple_of(8))?;
    Some(json!(q.chunks(8).map(flat).collect::<Vec<_>>()))
}

/// A count's marks, symbol and size, from what this program keeps of it.
fn count_fields(doc: Option<&Document>, d: &Dict, j: &mut Map<String, Value>) -> Option<()> {
    let pts = nums_at(doc, d, b"PCCountPoints").filter(|p| !p.is_empty() && p.len().is_multiple_of(2))?;
    j.insert("pts".into(), flat(&pts));
    let symbol =
        name_at(doc, d, b"PCCountSymbol").map(|s| s.to_ascii_lowercase()).filter(|s| ["circle", "square", "check", "cross"].contains(&s.as_str()));
    j.insert("symbol".into(), json!(symbol.unwrap_or_else(|| "circle".into())));
    let size = get(doc, d, b"PCCountSize").and_then(|o| o.as_f64()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(10.0);
    j.insert("size".into(), json!(r3(size)));
    // the marks' outline is this program's own; the classic draws its count with its own width
    j.insert("width".into(), json!(1));
    Some(())
}

/// A fill and its opacity: `/IC`, and `/ca` where it is set, else what the JSON kept (the classic writes its fill's
/// opacity only there), else the line's.
fn fill_fields(doc: Option<&Document>, d: &Dict, opacity: f64, was: &Map<String, Value>, j: &mut Map<String, Value>) {
    let fill = nums_at(doc, d, b"IC").and_then(|c| <[f64; 3]>::try_from(c).ok()).map_or(Value::Null, |c| json!(hex(c)));
    j.insert("fill".into(), fill);
    let set = get(doc, d, b"ca").and_then(|o| o.as_f64()).filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
    // the fill's own opacity the classic kept, while the line's is the one it had: a line made lighter or darker here
    // with no fill opacity of its own takes the fill along, as it is drawn here
    let line_was = was.get("opacity").and_then(Value::as_f64).filter(|v| v.is_finite());
    let kept =
        was.get("fillOpacity").and_then(Value::as_f64).filter(|v| v.is_finite()).filter(|_| line_was.is_none_or(|o| (o - opacity).abs() < 1e-3));
    j.insert("fillOpacity".into(), json!(r3(set.or(kept).unwrap_or(opacity))));
}

/// The JSON fields the annotation says, for the classic type `kind`. `None` when the annotation lacks what the
/// classic needs to draw it.
fn fields(doc: Option<&Document>, d: &Dict, kind: &str, was: &Map<String, Value>) -> Option<Map<String, Value>> {
    let (mut j, width, opacity) = common(doc, d, kind);
    let contents = json!(text_at(doc, d, b"Contents").unwrap_or_default());
    match kind {
        "rect" | "ellipse" => {
            j.insert("rect".into(), inner_box(doc, d, width)?);
            fill_fields(doc, d, opacity, was, &mut j);
        }
        "line" | "polyline" => {
            j.insert("pts".into(), line_points(doc, d)?);
            let [h0, h1] = heads(doc, d);
            j.insert("head0".into(), json!(h0));
            j.insert("head1".into(), json!(h1));
        }
        "m-length" | "m-polylength" => {
            j.insert("pts".into(), line_points(doc, d)?);
            j.insert("scale".into(), scale_of(doc, d)?);
        }
        "polygon" | "cloud" | "m-area" => {
            let pts = nums_at(doc, d, b"Vertices").filter(|p| p.len() >= 6 && p.len().is_multiple_of(2))?;
            j.insert("pts".into(), flat(&pts));
            fill_fields(doc, d, opacity, was, &mut j);
            if kind == "m-area" {
                j.insert("scale".into(), scale_of(doc, d)?);
            }
            if kind == "cloud" {
                let arc = was.get("arc").and_then(Value::as_f64).filter(|a| a.is_finite() && *a > 0.0).unwrap_or(ARC);
                j.insert("arc".into(), json!(arc));
            }
        }
        "pen" | "highlighter" => {
            j.insert("paths".into(), ink_paths(doc, d)?);
        }
        "texthl" | "strikeout" | "underline" | "squiggly" => {
            j.insert("quads".into(), quads(doc, d)?);
        }
        "note" => {
            let r = nums_at(doc, d, b"Rect").and_then(|r| <[f64; 4]>::try_from(r).ok()).map(super::super::create::normalize)?;
            j.insert("at".into(), flat(&[r[0], r[3]]));
            j.insert("text".into(), contents.clone());
        }
        "m-count" => count_fields(doc, d, &mut j)?,
        "text" | "callout" => review::free_text_fields(doc, d, kind, was, &mut j)?,
        "stamp" => review::stamp_fields(doc, d, was, &mut j)?,
        "image" => review::image_fields(doc, d, was, &mut j)?,
        "link" => review::link_fields(doc, d, was, &mut j)?,
        "redact" => review::redact_fields(doc, d, &mut j)?,
        "replace" => {
            j.insert("quads".into(), quads(doc, d)?);
            j.insert("text".into(), json!(was.get("text").and_then(Value::as_str).unwrap_or_default()));
        }
        _ => return None,
    }
    // the words of a shape are its comment; a measurement's and a count's are their reading, a note's, a text box's
    // and a callout's their text (their comment is kept), a Replace Text's its new words
    if !kind.starts_with("m-") && !matches!(kind, "note" | "text" | "callout" | "replace") {
        j.insert("comment".into(), contents);
    }
    Some(j)
}

/// The JSON in `d` whatever its `modified` (a markup of the classic changed since, or one of ours), and its type.
fn any_json(doc: Option<&Document>, d: &Dict) -> Option<Map<String, Value>> {
    let raw = text_at(doc, d, KEY)?;
    let Ok(Value::Object(j)) = serde_json::from_str::<Value>(&raw) else { return None };
    j.get("id")?.as_str()?;
    Some(j)
}

/// The JSON written again for `d`, or `None` when `d` is not a markup kept here. `doc` follows values by reference.
fn rebuilt(doc: Option<&Document>, d: &Dict) -> Option<Map<String, Value>> {
    // a markup of the classic drawn here from its JSON keeps it in step itself (`classic::sync`)
    if super::drawn_kind(d).is_some() {
        return None;
    }
    let was = any_json(doc, d)?;
    let had = was.get("type").and_then(Value::as_str).unwrap_or_default();
    if !KEPT.contains(&had) {
        return None;
    }
    let now = type_of(doc, d)?;
    let kind = if same_kind(had, now) { had } else { now };
    if !TYPES.contains(&kind) {
        return None;
    }
    let mut j = was.clone();
    // what another type kept no longer applies (a line that became a measurement has no heads)
    if kind != had {
        for k in ["head0", "head1", "scale", "arc", "fill", "fillOpacity", "rect", "pts", "paths", "quads", "at", "comment", "text", "leader"] {
            j.remove(k);
        }
    }
    j.insert("type".into(), json!(kind));
    for (k, v) in fields(doc, d, kind, &was)? {
        j.insert(k, v);
    }
    // the classic reads a markup back only when its modified names the same second as /M: none, none of its own
    let iso = text_at(doc, d, b"M").and_then(|m| iso_of(&m))?;
    j.insert("modified".into(), json!(iso));
    if j.get("created").and_then(Value::as_str).is_none_or(|c| super::utc_second(c).is_none()) {
        let c = text_at(doc, d, b"CreationDate").and_then(|c| iso_of(&c)).or_else(|| j.get("modified").and_then(Value::as_str).map(str::to_owned));
        j.insert("created".into(), json!(c));
    }
    Some(j)
}

/// A markup made here (of the shapes the classic draws from its JSON) gets the classic's JSON for its kind, so the classic opens it as its own. Its fields are filled
/// in by [`resync`] once the annotation is complete (a measurement gets its scale after it is made).
pub(crate) fn adopt(d: &mut Dict, shape: &Shape, meta: &Meta) {
    let kept = matches!(
        shape,
        Shape::Rectangle { .. }
            | Shape::Oval { .. }
            | Shape::Line { .. }
            | Shape::PolyLine { .. }
            | Shape::Polygon { .. }
            | Shape::Ink { .. }
            | Shape::FreehandHighlight { .. }
            | Shape::TextMarkup { .. }
            | Shape::Note { .. }
            | Shape::TextBox { .. }
            | Shape::Typewriter { .. }
            | Shape::Callout { .. }
            | Shape::Stamp { .. }
            | Shape::Redact { .. }
    );
    // (undated, the classic could never read it back: see `rebuilt`)
    let Some(kind) = type_of(None, d).filter(|_| kept && meta.date.is_some()) else { return };
    let id = format!("m{}", if meta.id.is_empty() { "1".into() } else { meta.id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "") });
    let date = meta.date.as_deref().and_then(iso_of).map_or(Value::Null, Value::from);
    let j = json!({ "id": id, "type": kind, "created": date, "modified": date });
    d.set(KEY.to_vec(), PdfString::text(&j.to_string()));
    // (a markup the classic could not draw from what it says is left foreign to it, not given half a JSON)
    match rebuilt(None, d) {
        Some(j) => d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string())),
        None => {
            d.remove(KEY);
        }
    }
}

/// [`resync`] for a dictionary whose values are direct (an edit in progress).
pub(crate) fn resync_dict(d: &mut Dict) {
    if let Some(j) = rebuilt(None, d) {
        d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string()));
    }
}

/// After a change to the annotation `r`: the classic's JSON of a markup kept here is written again from it.
pub(crate) fn resync(doc: &mut Document, r: pdfcraft_cos::ObjRef) {
    // a Replace Text's words are its caret's
    replace_partner_changed(doc, r);
    let d = crate::lookup::annot_dict(doc, r);
    let Some(j) = rebuilt(Some(doc), &d) else { return };
    let text = Value::Object(j).to_string();
    if text_at(Some(doc), &d, KEY).as_deref() == Some(text.as_str()) {
        return;
    }
    let mut d = d;
    d.set(KEY.to_vec(), PdfString::text(&text));
    doc.set(r, Object::Dict(d));
}

mod review;
mod signature;

pub(crate) use review::{adopt_link, adopt_replace, own_free_text, replace_partner_changed};
pub(crate) use signature::adopt_signature;

#[cfg(test)]
mod review_fixtures;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod tests;
