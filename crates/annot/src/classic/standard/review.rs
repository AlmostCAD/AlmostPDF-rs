//! Text boxes, callouts, stamps, signatures, links, redaction marks and Replace Text kept as the classic's own.
//!
//! A text box here keeps its text colour in `/DA` and its background in `/C`; the classic keeps its border in `/C`
//! and its background in `/IC`. So a text box or callout the classic wrote is made this program's own before it is
//! first changed here ([`own_free_text`]): its JSON still says the same, and from then on this program draws it and
//! its JSON is written again from it like any other.

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use serde_json::{Map, Value, json};

use super::{KEY, any_json, flat, get, hex, name_at, nums_at, r3, rebuilt, text_at};
use crate::create::{normalize, num_array, rgb};
use crate::types::{Meta, StampKind};

/// The classic type of a `/Stamp`: its picture (a signature), or a stamp drawn here. Other stamps (marks, custom
/// pictures) and the classic's own stamps (drawn here from their JSON) are not kept here.
pub(super) fn stamp_type(doc: Option<&Document>, d: &Dict) -> Option<&'static str> {
    let name = name_at(doc, d, b"Name").unwrap_or_default();
    if name == "JDImage" || name == "PCTypedSignature" {
        return Some("image");
    }
    if d.get(b"PCStamp").is_some() {
        return Some("stamp");
    }
    let picture = matches!(get(doc, d, b"PCPictureImage"), Some(Object::Bool(true)));
    (picture && matches!(name.as_str(), "PCCustomSignature" | "PCCustomInitials")).then_some("image")
}

fn rect_at(doc: Option<&Document>, d: &Dict) -> Option<[f64; 4]> {
    nums_at(doc, d, b"Rect").and_then(|r| <[f64; 4]>::try_from(r).ok()).map(normalize)
}

fn int_at(doc: Option<&Document>, d: &Dict, k: &[u8]) -> Option<i64> {
    get(doc, d, k).and_then(|o| o.as_int().or_else(|| o.as_f64().map(|v| v.round() as i64)))
}

/// A text box or callout drawn here: the classic's text, its look and its box (and a callout's leader).
pub(super) fn free_text_fields(doc: Option<&Document>, d: &Dict, kind: &str, was: &Map<String, Value>, j: &mut Map<String, Value>) -> Option<()> {
    // one the classic drew, not yet this program's own, keeps the JSON it has
    get(doc, d, b"RC")?;
    let mut direct = d.clone();
    if let Some(da) = get(doc, d, b"DA") {
        direct.set(b"DA".to_vec(), da);
    }
    let (text_color, size) = crate::appearance::parse_da(&direct);
    let border = crate::appearance::da_border(&direct).unwrap_or(text_color);
    j.insert("color".into(), json!(hex(border)));
    j.insert("fontColor".into(), json!(hex(text_color)));
    j.insert("fontSize".into(), json!(r3(size)));
    let fill = nums_at(doc, d, b"C").and_then(|c| <[f64; 3]>::try_from(c).ok());
    j.insert("fill".into(), fill.map_or(Value::Null, |c| json!(hex(c))));
    let line = j.get("opacity").and_then(Value::as_f64).unwrap_or(1.0);
    let fo = get(doc, d, b"ca").and_then(|o| o.as_f64()).filter(|v| v.is_finite()).map_or(line, |v| v.clamp(0.0, 1.0));
    j.insert("fillOpacity".into(), json!(r3(fo)));
    let align = match int_at(doc, d, b"Q") {
        Some(1) => "center",
        Some(2) => "right",
        _ => "left",
    };
    j.insert("align".into(), json!(align));
    let rot = int_at(doc, d, b"PCTextRotate").map_or(0, |t| t.rem_euclid(360));
    j.insert("rot".into(), json!(if matches!(rot, 90 | 180 | 270) { rot } else { 0 }));
    let r = rect_at(doc, d)?;
    let rd = nums_at(doc, d, b"RD").filter(|v| v.len() == 4 && v.iter().all(|x| *x >= 0.0)).unwrap_or_else(|| vec![0.0; 4]);
    let inner = [r[0] + rd[0], r[1] + rd[1], r[2] - rd[2], r[3] - rd[3]];
    if !(inner[2] > inner[0] && inner[3] > inner[1]) {
        return None;
    }
    j.insert("rect".into(), flat(&inner));
    j.insert("text".into(), json!(text_at(doc, d, b"Contents").unwrap_or_default()));
    j.insert("comment".into(), json!(was.get("comment").and_then(Value::as_str).unwrap_or_default()));
    if kind == "callout" {
        let cl = nums_at(doc, d, b"CL").filter(|c| c.len() >= 4)?;
        j.insert("leader".into(), flat(&cl[..4]));
    }
    Some(())
}

/// A stamp drawn here: its box, its words and second line, as the classic's stamp.
pub(super) fn stamp_fields(doc: Option<&Document>, d: &Dict, was: &Map<String, Value>, j: &mut Map<String, Value>) -> Option<()> {
    let r = rect_at(doc, d)?;
    j.insert("rect".into(), flat(&r));
    let name = name_at(doc, d, b"Name").unwrap_or_default();
    let words = StampKind::from_name(name.as_bytes()).map(|k| k.label().to_owned());
    let words = words.or_else(|| was.get("text").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
    j.insert("text".into(), json!(words));
    j.insert("stampId".into(), json!(name));
    j.insert("sub".into(), json!(text_at(doc, d, b"PCByLine").unwrap_or_default()));
    let rot = int_at(doc, d, b"PCStampRotate").map_or(0, |t| t.rem_euclid(360));
    j.insert("rot".into(), json!(if matches!(rot, 90 | 180 | 270) { rot } else { 0 }));
    Some(())
}

/// A signature: its box, and the picture the classic draws (kept with the annotation, `/JDPDF_Asset`).
pub(super) fn image_fields(doc: Option<&Document>, d: &Dict, was: &Map<String, Value>, j: &mut Map<String, Value>) -> Option<()> {
    let asset = was.get("assetId").and_then(Value::as_str).filter(|a| !a.is_empty())?;
    j.insert("assetId".into(), json!(asset));
    j.insert("rect".into(), flat(&rect_at(doc, d)?));
    j.insert("rot".into(), json!(was.get("rot").and_then(Value::as_f64).unwrap_or(0.0)));
    Some(())
}

/// A link: its box, where it goes (a web address; a page is read from `/Dest` by the classic itself), its look.
pub(super) fn link_fields(doc: Option<&Document>, d: &Dict, was: &Map<String, Value>, j: &mut Map<String, Value>) -> Option<()> {
    let action = get(doc, d, b"A").and_then(|a| a.as_dict().cloned());
    let target = match (&action, d.get(b"Dest")) {
        (_, Some(_)) => json!({}),
        (Some(a), None) if a.name(b"S") == Some(b"URI") => {
            let uri = a.get(b"URI").and_then(|o| o.as_string()).map(|s| String::from_utf8_lossy(&s.bytes).into_owned())?;
            json!({ "url": uri })
        }
        // a file the classic linked (its own words for it are kept); any other action the classic cannot follow
        (Some(a), None) if matches!(a.name(b"S"), Some(b"Launch" | b"GoToR")) => was.get("target").filter(|t| t.get("url").is_some())?.clone(),
        _ => return None,
    };
    j.insert("target".into(), target);
    let w = j.get("width").and_then(Value::as_f64).unwrap_or(1.0);
    let r = rect_at(doc, d)?;
    let label = was.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    // the classic's box is inside /Rect by half the line (and, with a label, under its tag)
    let (x0, y0) = (r[0] + w / 2.0, r[1] + w / 2.0);
    let kept = super::super::rect_in(was, "rect").filter(|_| !label.trim().is_empty());
    let (bw, bh) = kept.map_or((r[2] - r[0] - w, r[3] - r[1] - w), |k| (k[2] - k[0], k[3] - k[1]));
    if !(bw > 0.0 && bh > 0.0) {
        return None;
    }
    j.insert("rect".into(), flat(&[x0, y0, x0 + bw, y0 + bh]));
    j.insert("text".into(), json!(label));
    j.insert("fontSize".into(), json!(was.get("fontSize").and_then(Value::as_f64).unwrap_or(8.0)));
    j.insert("rot".into(), json!(was.get("rot").and_then(Value::as_f64).unwrap_or(0.0)));
    Some(())
}

/// A redaction mark over one box (the classic marks one box at a time): the box and the fill it is applied with.
pub(super) fn redact_fields(doc: Option<&Document>, d: &Dict, j: &mut Map<String, Value>) -> Option<()> {
    let r = match nums_at(doc, d, b"QuadPoints") {
        Some(q) if q.len() == 8 => {
            let xs = [q[0], q[2], q[4], q[6]];
            let ys = [q[1], q[3], q[5], q[7]];
            let min = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
            let max = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
            [min(xs), min(ys), max(xs), max(ys)]
        }
        // several boxes (a mark over text on several lines) would be applied by the classic as the one round them all
        Some(_) => return None,
        None => rect_at(doc, d)?,
    };
    if !(r[2] > r[0] && r[3] > r[1]) {
        return None;
    }
    j.insert("rect".into(), flat(&r));
    let fill = nums_at(doc, d, b"IC").and_then(|c| <[f64; 3]>::try_from(c).ok()).unwrap_or([0.0; 3]);
    j.insert("redactFill".into(), json!(hex(fill)));
    Some(())
}

/// A Replace Text made here: its strikeout carries the classic's `replace` with the caret's words.
pub(crate) fn adopt_replace(doc: &mut Document, strike: ObjRef, words: &str) {
    let mut d = crate::lookup::annot_dict(doc, strike);
    let Some(mut j) = any_json(Some(doc), &d) else { return };
    j.insert("type".into(), json!("replace"));
    j.insert("text".into(), json!(words));
    d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string()));
    doc.set(strike, Object::Dict(d));
    super::resync(doc, strike);
}

/// After a change to the caret `r` of a Replace Text made here: its strikeout's JSON takes the caret's words.
pub(crate) fn replace_partner_changed(doc: &mut Document, r: ObjRef) {
    let caret = crate::lookup::annot_dict(doc, r);
    if caret.name(b"Subtype") != Some(b"Caret") {
        return;
    }
    let words = text_at(Some(doc), &caret, b"Contents").unwrap_or_default();
    let Some(page) = caret.reference(b"P") else { return };
    let strikes: Vec<ObjRef> = crate::lookup::annots(doc, page)
        .iter()
        .filter_map(Object::as_ref)
        .filter(|s| {
            let sd = crate::lookup::annot_dict(doc, *s);
            sd.reference(b"IRT") == Some(r) && sd.name(b"IT") == Some(b"StrikeOutTextEdit")
        })
        .collect();
    for s in strikes {
        let d = crate::lookup::annot_dict(doc, s);
        let Some(j) = any_json(Some(doc), &d) else { continue };
        if j.get("text").and_then(Value::as_str) != Some(words.as_str()) {
            adopt_replace(doc, s, &words);
        }
    }
}

/// A link made or changed here (`page`, `index`) dated `meta`: the classic's JSON for it, so the classic opens it as
/// its own link and one of its own stays its own.
pub(crate) fn adopt_link(doc: &mut Document, page: usize, index: usize, meta: &Meta) {
    let Some(date) = meta.date.as_deref() else { return };
    let Ok(p) = crate::lookup::page_ref(doc, page) else { return };
    let Some(r) = crate::lookup::annots(doc, p).get(index).and_then(Object::as_ref) else { return };
    let mut d = crate::lookup::annot_dict(doc, r);
    if d.name(b"Subtype") != Some(b"Link") {
        return;
    }
    d.set(b"M".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
    if any_json(Some(doc), &d).is_none() {
        let iso = super::super::iso_of(date).map_or(Value::Null, Value::from);
        let id = format!("m{}", if meta.id.is_empty() { "1".into() } else { meta.id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "") });
        if d.get(b"NM").is_none() {
            d.set(b"NM".to_vec(), PdfString::text(&id));
        }
        d.set(KEY.to_vec(), PdfString::text(&json!({ "id": id, "type": "link", "created": iso, "modified": iso, "subject": "Link" }).to_string()));
    }
    match rebuilt(Some(doc), &d) {
        Some(j) => d.set(KEY.to_vec(), PdfString::text(&Value::Object(j).to_string())),
        None => {
            d.remove(KEY);
        }
    }
    doc.set(r, Object::Dict(d));
}

/// A text box or callout the classic wrote, made this program's own before this program first changes it: its
/// background moves to `/C`, its border colour into `/DA`, its fill's opacity to `/ca`, its turn to
/// `/PCTextRotate`, and it gets the rich text this program keeps. `None` when `r` is not one.
pub(crate) fn own_free_text(doc: &Document, r: ObjRef) -> Option<Dict> {
    let mut d = crate::lookup::annot_dict(doc, r);
    if d.name(b"Subtype") != Some(b"FreeText") || d.get(b"RC").is_some() {
        return None;
    }
    let j = super::super::json_of(doc, &d)?;
    let kind = j.get("type").and_then(Value::as_str)?;
    if !matches!(kind, "text" | "callout") {
        return None;
    }
    let color = |k: &str| j.get(k).and_then(Value::as_str).and_then(super::super::rgb_of);
    let border = color("color").unwrap_or([0.0; 3]);
    let words = color("fontColor").unwrap_or(border);
    let size = j.get("fontSize").and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(12.0);
    d.set(b"DA".to_vec(), crate::modify::free_text_da(words, (border != words).then_some(border), size));
    match color("fill") {
        Some(f) => d.set(b"C".to_vec(), rgb(f)),
        None => {
            d.remove(b"C");
        }
    }
    d.remove(b"IC");
    let line = j.get("opacity").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
    let fill = j.get("fillOpacity").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0);
    crate::modify::set_part_keys(&mut d, crate::appearance::PartOpacity { line, fill, text: line });
    let rot = j.get("rot").and_then(Value::as_f64).map_or(0, |v| (v.round() as i64).rem_euclid(360));
    d.remove(b"Rotate");
    if kind == "text" && matches!(rot, 90 | 180 | 270) {
        d.set(b"PCTextRotate".to_vec(), Object::Int(rot));
    }
    if kind == "callout"
        && let Some(cl) = d.get(b"CL").and_then(Object::as_array).map(|a| a.iter().filter_map(Object::as_f64).collect::<Vec<_>>())
        && cl.len() == 4
    {
        // the classic's leader with no knee: its end stands for the knee
        d.set(b"CL".to_vec(), num_array(&[cl[0], cl[1], cl[2], cl[3], cl[2], cl[3]]));
    }
    crate::modify::rich_text(&mut d);
    Some(d)
}
