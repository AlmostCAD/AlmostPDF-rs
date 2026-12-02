//! Scale zones and re-measuring.
//!
//! A page's scale and its scale zones are viewports (`/VP`, ISO 32000-2 §12.9): one over the whole page is the
//! page's scale, a smaller one a zone (a detail or an enlarged plan drawn at another scale), as the classic
//! AlmostPDF reads them (a viewport over at least 90% of the page is the page's own). A measurement keeps the scale
//! it was measured at ([`crate::Measurement::scale`]) until it is re-measured ([`remeasure`]) at the scale now in
//! force where it starts.
//!
//! The classic AlmostPDF keeps a page's scale and zones as JSON in `/JDPDF_Scale` too, and reads that before the
//! viewports: a page that has it gets it written again from the viewports whenever they change
//! ([`sync_classic_page`]), and a classic measurement re-measured here gets its JSON's scale ([`classic_scale`]).

use pdfcraft_cos::{Document, Object, PdfString};
use serde_json::{Value, json};

use crate::{Meta, Point, Result, Scale, invalid, page, reading};

/// A viewport over at least this share of the page is the page's own scale, not a zone.
const WHOLE_PAGE: f64 = 0.9;

/// One of a page's viewports.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewport {
    /// Its place in the page's `/VP`.
    pub index: usize,
    pub name: String,
    /// User space [x0, y0, x1, y1].
    pub bbox: [f64; 4],
    /// Its scale, `None` when it has none this reads (another program's kind of viewport).
    pub scale: Option<Scale>,
    /// Over (nearly) the whole page: the page's own scale rather than a zone.
    pub whole_page: bool,
}

/// The viewports of page `page_index`, in their order (the last that holds a point gives its scale there).
pub fn viewports(doc: &Document, page_index: usize) -> Result<Vec<Viewport>> {
    let p = page(doc, page_index)?;
    let crop = p.crop(doc);
    let page_area = ((crop[2] - crop[0]) * (crop[3] - crop[1])).abs();
    let classic_page = p.dict.contains(b"JDPDF_Scale");
    let Some(vp) = p.dict.get(b"VP") else { return Ok(Vec::new()) };
    let vp = doc.resolve(vp);
    let list = vp.as_array().ok_or_else(|| invalid("invalid page viewports"))?;
    let mut out = Vec::new();
    for (index, v) in list.iter().enumerate().take(crate::MAX_VIEWPORTS) {
        let o = doc.resolve(v);
        let Some(d) = o.as_dict() else { continue };
        let b: Option<Vec<f64>> = d
            .get(b"BBox")
            .and_then(|b| doc.resolve(b).as_array().map(|a| a.iter().map(|x| doc.resolve(x).as_f64()).collect::<Option<Vec<f64>>>()))
            .flatten();
        let Some([x0, y0, x1, y1]) = b.and_then(|b| <[f64; 4]>::try_from(b).ok()).filter(|b| b.iter().all(|v| v.is_finite())) else { continue };
        let bbox = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
        let name = d.get(b"Name").and_then(|n| doc.resolve(n).as_string().map(PdfString::to_text)).unwrap_or_default();
        let classic = classic_page || name == "AlmostPDF";
        let scale = d.get(b"Measure").and_then(|m| Scale::read_written_by(doc, m, classic).ok());
        let area = (bbox[2] - bbox[0]) * (bbox[3] - bbox[1]);
        out.push(Viewport { index, name, bbox, scale, whole_page: page_area <= 0.0 || area >= WHOLE_PAGE * page_area });
    }
    Ok(out)
}

/// The zones of page `page_index`: its viewports smaller than the page that carry a scale.
pub fn zones(doc: &Document, page_index: usize) -> Result<Vec<Viewport>> {
    Ok(viewports(doc, page_index)?.into_iter().filter(|v| !v.whole_page && v.scale.is_some()).collect())
}

/// The scale of the viewport that holds `at` (the last one, ISO 32000-2 §12.9), `None` where no viewport does (the
/// page has no scale there).
pub fn viewport_scale_at(doc: &Document, page_index: usize, at: Point) -> Result<Option<Scale>> {
    crate::check_points(&[at])?;
    Ok(viewports(doc, page_index)?
        .into_iter()
        .rev()
        .find(|v| at[0] >= v.bbox[0] && at[0] <= v.bbox[2] && at[1] >= v.bbox[1] && at[1] <= v.bbox[3])
        .and_then(|v| v.scale))
}

/// Takes viewport `index` off page `page_index` (its `/VP` entry). The measurements made with its scale keep it.
pub fn remove_viewport(doc: &mut Document, page_index: usize, index: usize) -> Result<Viewport> {
    let gone = viewports(doc, page_index)?.into_iter().find(|v| v.index == index).ok_or_else(|| invalid("the page has no such viewport"))?;
    let p = page(doc, page_index)?;
    let vp = p.dict.get(b"VP").cloned().ok_or_else(|| invalid("the page has no viewports"))?;
    let mut list = doc.resolve(&vp).as_array().cloned().ok_or_else(|| invalid("invalid page viewports"))?;
    if index >= list.len() {
        return Err(invalid("the page has no such viewport"));
    }
    list.remove(index);
    match vp.as_ref() {
        // a shared /VP array stays shared
        Some(r) => doc.set(r, Object::Array(list)),
        None => doc
            .update_dict(p.obj, |d| {
                if list.is_empty() {
                    d.remove(b"VP");
                } else {
                    d.set(b"VP".to_vec(), Object::Array(list));
                }
            })
            .map_err(|e| invalid(&e.to_string()))?,
    }
    sync_classic_page(doc, page_index)?;
    Ok(gone)
}

/// Real inches one user-space unit stands for at `scale`, when its unit is one of the usual.
pub fn inches_per_point(scale: &Scale) -> Option<f64> {
    let per = crate::takeoff::inches_per_unit(&scale.unit)? * scale.x;
    (per.is_finite() && per > 0.0).then_some(per)
}

/// `scale` as the classic AlmostPDF keeps one: `{ ratio (real inches per point), label, units, precision }`.
pub fn classic_scale(scale: &Scale) -> Option<Value> {
    let ratio = inches_per_point(scale)?;
    let (units, precision) = match scale.shop_denominator() {
        Some(den) => ("ft-in", u64::from(den)),
        None => match scale.unit.trim().to_lowercase().as_str() {
            "in" | "inch" | "inches" => ("in", 16),
            "ft" | "foot" | "feet" => ("ft", u64::from(scale.precision)),
            "mm" => ("mm", u64::from(scale.precision)),
            "cm" => ("cm", u64::from(scale.precision)),
            "m" => ("m", u64::from(scale.precision)),
            _ => return None,
        },
    };
    Some(json!({ "ratio": ratio, "label": scale.ratio, "units": units, "precision": precision }))
}

/// Page `page_index`'s `/JDPDF_Scale`, where it has one, written again from its viewports: the last one over the
/// whole page is its scale and the smaller ones its zones. Removed when no viewport with a scale is left.
pub fn sync_classic_page(doc: &mut Document, page_index: usize) -> Result<()> {
    let p = page(doc, page_index)?;
    if !p.dict.contains(b"JDPDF_Scale") {
        return Ok(());
    }
    let all = viewports(doc, page_index)?;
    let own = all.iter().rev().filter(|v| v.whole_page).find_map(|v| v.scale.as_ref().and_then(classic_scale));
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let zones: Vec<Value> = all
        .iter()
        .filter(|v| !v.whole_page)
        .filter_map(|v| {
            let scale = classic_scale(v.scale.as_ref()?)?;
            let name = if v.name.is_empty() { format!("Zone {}", v.index + 1) } else { v.name.clone() };
            Some(json!({ "id": format!("z{}", v.index + 1), "name": name, "box": v.bbox.map(r3), "scale": scale }))
        })
        .collect();
    let value = match (own, zones.is_empty()) {
        (None, true) => None,
        (Some(mut s), _) => {
            if !zones.is_empty() {
                s["zones"] = json!(zones);
            }
            Some(s)
        }
        (None, false) => {
            let first = &zones[0]["scale"];
            Some(json!({ "ratio": 0, "label": "", "units": first["units"], "precision": first["precision"], "zones": zones }))
        }
    };
    doc.update_dict(p.obj, |d| match value {
        Some(v) => d.set(b"JDPDF_Scale".to_vec(), PdfString::text(&v.to_string())),
        None => {
            d.remove(b"JDPDF_Scale");
        }
    })
    .map_err(|e| invalid(&e.to_string()))
}

/// Whether `at` lies in `b` ([x0, y0, x1, y1]).
fn holds(b: [f64; 4], at: Point) -> bool {
    at[0] >= b[0] && at[0] <= b[2] && at[1] >= b[1] && at[1] <= b[3]
}

/// Re-measures the measurements of page `page_index` at the scale now in force where each starts: those that start
/// in `within` (user space; a zone just set), or, without it, those that start outside every zone (the page's own
/// scale just set). One that has that scale already is left alone. Returns the (page, index) of each re-measured.
pub fn remeasure(doc: &mut Document, page_index: usize, within: Option<[f64; 4]>, meta: &Meta) -> Result<Vec<(usize, usize)>> {
    let zones = zones(doc, page_index)?;
    let listing = crate::list(doc);
    let mut done = Vec::new();
    for m in listing.measurements.iter().filter(|m| m.page == page_index) {
        let Some(&start) = m.points.first() else { continue };
        let take = match within {
            Some(b) => holds(b, start),
            None => !zones.iter().any(|z| holds(z.bbox, start)),
        };
        if !take {
            continue;
        }
        let Some(scale) = viewport_scale_at(doc, page_index, start)? else { continue };
        if scale == m.scale {
            continue;
        }
        let now = reading(m.reading.kind, &m.points, &scale)?;
        let (r, mut d) = crate::annot(doc, page_index, m.index)?;
        d.set(b"Measure".to_vec(), Object::Dict(scale.dictionary()?));
        d.set(b"PCMeasureValue".to_vec(), PdfString::text(&now.label));
        let contents = d.get(b"Contents").and_then(|c| doc.resolve(c).as_string().map(PdfString::to_text)).unwrap_or_default();
        if contents.is_empty() || contents == m.reading.label {
            d.set(b"Contents".to_vec(), PdfString::text(&now.label));
        }
        // a measurement of the classic AlmostPDF takes the scale in its JSON too, which it measures with
        let classic = pdfcraft_annot::classic::json_of(doc, &d);
        if let Some(date) = &meta.date {
            d.set(b"M".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
        }
        if let (Some(mut j), Some(cs)) = (classic, classic_scale(&scale)) {
            j.insert("scale".into(), cs);
            if let Some(iso) = d.get(b"M").and_then(|m| m.as_string()).and_then(|m| pdfcraft_annot::classic::iso_of(&m.to_text())) {
                j.insert("modified".into(), json!(iso));
            }
            d.set(pdfcraft_annot::classic::KEY.to_vec(), PdfString::text(&Value::Object(j).to_string()));
        }
        doc.update_dict(r, |target| *target = d).map_err(|e| invalid(&e.to_string()))?;
        pdfcraft_annot::set_appearance(doc, r)?;
        done.push((page_index, m.index));
    }
    Ok(done)
}
