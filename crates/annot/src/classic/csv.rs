//! Export Markups (CSV): every markup of a file, one row each, in the classic AlmostPDF's columns (its
//! `ui/panels.js` `csvText`): Page, Page label, Type, Subject, Comment, Text, Author, Created, Modified, Value,
//! Length, Length unit, Area, Area unit, Count, Scale, Color. A markup the classic reads as its own is written from
//! its JSON, as the classic writes it; any other comment from the annotation.

use pdfcraft_cos::{Dict, Document, Object};
use serde_json::{Map, Value};

use super::{format_length, hex, iso_of, json_of, text_of};

/// The classic's columns.
pub const COLUMNS: [&str; 17] = [
    "Page",
    "Page label",
    "Type",
    "Subject",
    "Comment",
    "Text",
    "Author",
    "Created",
    "Modified",
    "Value",
    "Length",
    "Length unit",
    "Area",
    "Area unit",
    "Count",
    "Scale",
    "Color",
];

/// The classic's name for each of its types (its `TOOL_LABELS`); any other type is named by itself.
fn label(kind: &str) -> &str {
    match kind {
        "pen" => "Pen",
        "highlighter" => "Highlighter",
        "texthl" => "Highlight Text",
        "line" => "Line",
        "polyline" => "Polyline",
        "rect" => "Rectangle",
        "ellipse" => "Ellipse",
        "polygon" => "Polygon",
        "cloud" => "Cloud",
        "text" => "Text Box",
        "callout" => "Callout",
        "note" => "Note",
        "stamp" => "Stamp",
        "image" => "Signature",
        "m-length" => "Length",
        "m-polylength" => "Polylength",
        "m-area" => "Area",
        "m-count" => "Count",
        "cloudplus" => "Cloud+",
        "arc" => "Arc",
        "dimension" => "Dimension",
        "strikeout" => "Strikeout",
        "replace" => "Replace Text",
        "delta" => "Revision Delta",
        "link" => "Link",
        "symbol" => "Symbol",
        "underline" => "Underline",
        "squiggly" => "Squiggly",
        "qr" => "QR Code",
        other => other,
    }
}

/// The name of another program's comment, by its kind.
fn subtype_label(subtype: &str) -> &str {
    match subtype {
        "Square" => "Rectangle",
        "Circle" => "Ellipse",
        "Ink" => "Pen",
        "FreeText" => "Text Box",
        "Text" => "Note",
        "PolyLine" => "Polyline",
        "Highlight" => "Highlight Text",
        "StrikeOut" => "Strikeout",
        "Redact" => "Redaction",
        "FileAttachment" => "Attachment",
        "Caret" => "Inserted Text",
        other => other,
    }
}

/// A cell: quoted where it holds a comma, a quote or a line break; one that a spreadsheet would take as a formula
/// starts with an apostrophe.
fn cell(v: &str) -> String {
    let formula = v.starts_with(['=', '+', '@', '\t', '\r']) || (v.starts_with('-') && !v[1..].starts_with(|c: char| c.is_ascii_digit() || c == '.'));
    let v = if formula { format!("'{v}") } else { v.to_owned() };
    if v.contains([',', '"', '\r', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v }
}

/// A number as the classic's CSV writes one: to four decimals, no trailing zeros.
fn num(v: f64) -> String {
    let r = (v * 10000.0).round() / 10000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{r}")
}

fn pts(j: &Map<String, Value>) -> Vec<f64> {
    j.get("pts").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}

fn polyline_length(p: &[f64]) -> f64 {
    p.chunks(2).collect::<Vec<_>>().windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

fn polygon_area(p: &[f64]) -> f64 {
    let v: Vec<&[f64]> = p.chunks(2).filter(|c| c.len() == 2).collect();
    let n = v.len();
    ((0..n).map(|i| v[i][0] * v[(i + 1) % n][1] - v[(i + 1) % n][0] * v[i][1]).sum::<f64>() / 2.0).abs()
}

/// Real inches of one unit (the classic's `IN_PER`).
fn inches_of(units: &str) -> f64 {
    match units {
        "ft-in" | "ft" => 12.0,
        "mm" => 1.0 / 25.4,
        "cm" => 10.0 / 25.4,
        "m" => 1000.0 / 25.4,
        "yd" => 36.0,
        _ => 1.0,
    }
}

/// The classic's unit labels: feet and inches are `ft`, their area `sf`.
fn unit_label(units: &str, area: bool) -> String {
    let base = if units == "ft-in" { "ft" } else { units };
    match (area, base) {
        (false, b) => b.to_owned(),
        (true, "ft") => "sf".into(),
        (true, b) => format!("{b}\u{b2}"),
    }
}

/// An area (square inches) in the classic's words.
fn area_text(sq_in: f64, units: &str) -> String {
    match units {
        "ft-in" | "ft" => format!("{:.2} sf", sq_in / 144.0),
        "in" => format!("{sq_in:.1} sq in"),
        "yd" => format!("{:.2} sq yd", sq_in / 1296.0),
        u => format!("{:.*} {u}\u{b2}", if u == "m" { 2 } else { 0 }, sq_in / inches_of(u).powi(2)),
    }
}

/// A measurement's value as the classic shows it, and its quantities: (value, length, area, count, units).
fn measured(j: &Map<String, Value>, kind: &str) -> (String, Option<f64>, Option<f64>, Option<usize>, String) {
    let none = (String::new(), None, None, None, String::new());
    let Some(scale) = j.get("scale").filter(|s| s.is_object()) else { return none };
    let ratio = scale.get("ratio").and_then(Value::as_f64).filter(|r| r.is_finite() && *r > 0.0);
    let units = scale.get("units").and_then(Value::as_str).unwrap_or("in").to_owned();
    let precision = scale.get("precision").and_then(Value::as_f64).unwrap_or(16.0);
    let p = pts(j);
    match (kind, ratio) {
        ("m-length" | "m-polylength", Some(r)) => {
            let inches = polyline_length(&p) * r;
            (format_length(inches, &units, precision), Some(inches / inches_of(&units)), None, None, units)
        }
        ("m-area", Some(r)) => {
            let sq = polygon_area(&p) * r * r;
            (area_text(sq, &units), None, Some(sq / inches_of(&units).powi(2)), None, units)
        }
        ("m-count", _) => {
            let n = p.len() / 2;
            (n.to_string(), None, None, Some(n), units)
        }
        _ => none,
    }
}

/// The row of one markup: from the classic's JSON when it is the classic's own, else from the annotation.
fn row(doc: &Document, d: &Dict, page: usize, page_label: &str) -> Vec<String> {
    let text = |k: &[u8]| d.get(k).map(|o| doc.resolve(o)).and_then(|o| text_of(&o)).unwrap_or_default();
    let date = |k: &[u8]| {
        let t = text(k);
        iso_of(&t).unwrap_or(t)
    };
    let p = (page + 1).to_string();
    let Some(j) = json_of(doc, d) else {
        let subtype = String::from_utf8_lossy(d.name(b"Subtype").unwrap_or_default()).into_owned();
        let color = d.get(b"C").map(|o| doc.resolve(o)).and_then(|o| o.as_array().map(|a| a.iter().filter_map(Object::as_f64).collect::<Vec<_>>()));
        let color = color.and_then(|c| <[f64; 3]>::try_from(c).ok()).map(hex).unwrap_or_default();
        let shown = if matches!(subtype.as_str(), "FreeText" | "Text" | "Caret") { text(b"Contents") } else { String::new() };
        let mut out = vec![p, page_label.to_owned(), subtype_label(&subtype).to_owned(), text(b"Subj"), text(b"Contents"), shown.clone()];
        out.extend([text(b"T"), date(b"CreationDate"), date(b"M"), shown]);
        out.extend(std::iter::repeat_n(String::new(), 6));
        out.push(color);
        return out;
    };
    let s = |k: &str| j.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let kind = s("type");
    let value = if kind.starts_with("m-") {
        measured(&j, &kind).0
    } else if matches!(kind.as_str(), "text" | "callout" | "note" | "stamp") {
        s("text")
    } else {
        String::new()
    };
    let (_, length, area, count, units) = measured(&j, &kind);
    let scale = j.get("scale").and_then(|v| v.get("label")).and_then(Value::as_str).unwrap_or_default().to_owned();
    vec![
        p,
        page_label.to_owned(),
        label(&kind).to_owned(),
        s("subject"),
        s("comment"),
        if kind.starts_with("m-") { String::new() } else { value.clone() },
        s("author"),
        s("created"),
        s("modified"),
        value,
        length.map(num).unwrap_or_default(),
        if length.is_some() { unit_label(&units, false) } else { String::new() },
        area.map(num).unwrap_or_default(),
        if area.is_some() { unit_label(&units, true) } else { String::new() },
        count.map(|c| c.to_string()).unwrap_or_default(),
        scale,
        s("color"),
    ]
}

/// Whether the annotation `d` is a markup of its own in the list: not a pop-up, link, form field, reply or status,
/// and of a Replace Text group the member the classic keeps it in.
fn listed(doc: &Document, d: &Dict, page_annots: &[Dict]) -> bool {
    let subtype = d.name(b"Subtype").unwrap_or_default();
    if matches!(subtype, b"Popup" | b"Link" | b"Widget") || d.get(super::REPLY_KEY).is_some() {
        return json_of(doc, d).is_some() && subtype == b"Link";
    }
    let grouped = d.name(b"RT") == Some(b"Group");
    if d.get(b"IRT").is_some() && !grouped {
        return false;
    }
    if json_of(doc, d).is_some() {
        return true;
    }
    if grouped {
        return false;
    }
    // the caret of a Replace Text whose strikeout the classic reads as its own is listed as that one
    let me = page_annots.iter().position(|a| a == d);
    !(d.name(b"Subtype") == Some(b"Caret")
        && page_annots.iter().enumerate().any(|(i, a)| {
            Some(i) != me
                && a.name(b"IT") == Some(b"StrikeOutTextEdit")
                && json_of(doc, a).is_some()
                && a.get(b"IRT").is_some_and(|r| doc.resolve(r).as_dict() == Some(d))
        }))
}

/// Every markup of `doc` as the classic's Export Markups (CSV) writes it: its header and one row each, lines ending
/// `\r\n`, and how many markups. `labels` are the pages' labels (empty where a page has none).
pub fn markups_csv(doc: &Document, labels: &[String]) -> (String, usize) {
    let mut lines = vec![COLUMNS.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",")];
    let pages = crate::lookup::page_refs(doc).unwrap_or_default();
    let mut n = 0;
    for (page, p) in pages.into_iter().enumerate() {
        let dicts: Vec<Dict> = crate::lookup::annots(doc, p).iter().filter_map(|o| doc.resolve(o).as_dict().cloned()).collect();
        let label = labels.get(page).map(String::as_str).unwrap_or_default();
        for d in &dicts {
            if listed(doc, d, &dicts) {
                lines.push(row(doc, d, page, label).iter().map(|c| cell(c)).collect::<Vec<_>>().join(","));
                n += 1;
            }
        }
    }
    (lines.join("\r\n"), n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_quoted_and_kept_from_spreadsheet_formulas() {
        assert_eq!(cell("12x10, SA"), "\"12x10, SA\"");
        assert_eq!(cell("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(cell("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(cell("-3.5"), "-3.5");
        assert_eq!(num(20.0), "20");
        assert_eq!(unit_label("ft-in", true), "sf");
    }
}
