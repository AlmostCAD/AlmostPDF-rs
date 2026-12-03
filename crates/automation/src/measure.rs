//! Measurement tools share the engine's PDF user-space geometry and scale semantics.
use crate::{Args, Automation, Result, ToolError, failed};
use pdfcraft_engine::{
    Edit,
    measure::{
        self, Kind, NewMeasurement, PageUnit, Scale,
        count::{self, NewCountMarks, Symbol},
        shop::{self, DefaultUnit, ScaleText},
        takeoff,
    },
};
use serde_json::{Value, json};

impl Automation {
    fn measurement_points(&self, a: &Args) -> Result<(usize, Vec<measure::Point>)> {
        let page = self.page(a)?;
        let arr = a.get("points").and_then(Value::as_array).ok_or_else(|| ToolError::InvalidArgs("points must be arrays of [x,y]".into()))?;
        if arr.len() > measure::MAX_POINTS {
            return Err(ToolError::InvalidArgs("at most 2048 measurement vertices are allowed".into()));
        }
        let mut points = Vec::new();
        for p in arr {
            let pair = p.as_array().filter(|p| p.len() == 2).ok_or_else(|| failed("each measurement point needs two coordinates"))?;
            let x = pair.first().and_then(Value::as_f64).ok_or_else(|| failed("invalid x coordinate"))?;
            let y = pair.get(1).and_then(Value::as_f64).ok_or_else(|| failed("invalid y coordinate"))?;
            if !x.is_finite() || !y.is_finite() || x.abs() > 1e9 || y.abs() > 1e9 {
                return Err(failed("measurement coordinates must be finite and within 1e9 points"));
            }
            points.push(self.doc(a)?.measurement_to_user(page, [x, y]).map_err(failed)?);
        }
        Ok((page, points))
    }
    pub(crate) fn measurement_add(&mut self, a: &Args, kind: Kind) -> Result<Value> {
        let (page, points) = self.measurement_points(a)?;
        let at = points.first().copied().ok_or_else(|| failed("measurement needs points"))?;
        let scale = self.doc(a)?.measurement_scale(page, at).map_err(failed)?;
        let edit = Edit::AddMeasurement(NewMeasurement {
            page,
            kind,
            points,
            scale,
            style: measure::classic_style(kind, a.opt_str("color")?.map(super::comments::parse_color).transpose()?),
            label: a.opt_str("label")?.unwrap_or("").into(),
            author: a.opt_str("author")?.unwrap_or(super::comments::DEFAULT_AUTHOR).into(),
            subject: a.opt_str("subject")?.unwrap_or("").into(),
        });
        self.apply(a, edit)
    }
    /// One count of `points` (all its marks as one annotation, one undo step).
    pub(crate) fn count_add(&mut self, a: &Args) -> Result<Value> {
        let (page, points) = self.measurement_points(a)?;
        let symbol = match a.opt_str("symbol")? {
            Some(s) => Symbol::from_name(s).ok_or_else(|| failed("symbol must be circle, square, check or cross"))?,
            None => Symbol::Circle,
        };
        let edit = Edit::AddCountMarks(NewCountMarks {
            page,
            points,
            after: None,
            subject: a.opt_str("subject")?.unwrap_or("").into(),
            symbol,
            color: a.opt_str("color")?.map(super::comments::parse_color).transpose()?.unwrap_or(count::DEFAULT_COLOR),
            size: a.opt_num("size")?.unwrap_or(count::DEFAULT_SIZE),
            author: a.opt_str("author")?.unwrap_or(super::comments::DEFAULT_AUTHOR).into(),
        });
        self.apply(a, edit)
    }
    /// The saved counts, and the takeoff totals by type and subject.
    pub(crate) fn count_list(&self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let all = doc.measurements().map_err(failed)?;
        let only = a.opt_int("page")?.map(|n| usize::try_from(n.max(1).saturating_sub(1)).unwrap_or(usize::MAX));
        let counts: Vec<Value> = all
            .counts
            .iter()
            .filter(|c| only.is_none_or(|p| c.page == p))
            .map(|c| -> Result<Value> {
                let mut v = json!(c);
                v["page"] = json!(c.page + 1);
                v["index"] = json!(c.index + 1);
                v["points"] = json!(c.points.iter().map(|p| doc.measurement_to_view(c.page, *p).map_err(failed)).collect::<Result<Vec<_>>>()?);
                v["marks"] = json!(c.points.len());
                Ok(v)
            })
            .collect::<Result<_>>()?;
        let totals: Vec<Value> = takeoff::totals(&all, only)
            .iter()
            .map(|t| {
                let subject = if t.subject.is_empty() { t.kind.default_subject() } else { &t.subject };
                json!({"type":t.kind.name(),"subject":subject,"items":t.items,"display":t.display,"perimeter":t.perimeter_display,"count":t.count})
            })
            .collect();
        Ok(json!({"count":counts.len(),"counts":counts,"totals":totals,"truncated":all.truncated}))
    }
    /// The takeoff, as the classic's `jdpdf-takeoff` JSON.
    pub(crate) fn takeoff_export(&self, a: &Args) -> Result<Value> {
        let (json_text, listing) = self.doc(a)?.takeoff_json().map_err(failed)?;
        let target = self.resolve(a.str("out")?, true)?;
        crate::write_atomic(&target, json_text.as_bytes())?;
        Ok(
            json!({"path":target,"items":listing.measurements.len() + listing.counts.len(),"unsupported":listing.unsupported.len(),"truncated":listing.truncated}),
        )
    }
    pub(crate) fn measurement_info(&self, a: &Args) -> Result<Value> {
        let (page, points) = self.measurement_points(a)?;
        let kind = Kind::from_name(a.opt_str("type")?.unwrap_or("distance")).ok_or_else(|| failed("type must be distance, perimeter or area"))?;
        let at = points.first().copied().ok_or_else(|| failed("measurement needs points"))?;
        let scale = self.doc(a)?.measurement_scale(page, at).map_err(failed)?;
        let reading = measure::reading(kind, &points, &scale).map_err(failed)?;
        Ok(json!({"reading":reading,"scale":scale}))
    }
    pub(crate) fn measurement_list(&self, a: &Args) -> Result<Value> {
        let doc = self.doc(a)?;
        let all = doc.measurements().map_err(failed)?;
        let only = a.opt_int("page")?.map(|n| usize::try_from(n.max(1).saturating_sub(1)).unwrap_or(usize::MAX));
        let measurements: Vec<Value> = all
            .measurements
            .iter()
            .filter(|m| only.is_none_or(|p| m.page == p))
            .map(|m| -> Result<Value> {
                let mut v = json!(m);
                v["page"] = json!(m.page + 1);
                v["index"] = json!(m.index + 1);
                let points = m.points.iter().map(|p| doc.measurement_to_view(m.page, *p).map_err(failed)).collect::<Result<Vec<_>>>()?;
                v["points"] = json!(points);
                Ok(v)
            })
            .collect::<Result<_>>()?;
        let unsupported: Vec<Value> = all
            .unsupported
            .iter()
            .filter(|u| only.is_none_or(|p| u.page == p))
            .map(|u| json!({"page":u.page.saturating_add(1),"index":u.index.saturating_add(1),"reason":u.reason}))
            .collect();
        Ok(json!({"count":measurements.len(),"measurements":measurements,"unsupported":unsupported,"truncated":all.truncated}))
    }
    pub(crate) fn measurement_scale(&mut self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let info = self.doc(a)?.info.pages.get(page).ok_or_else(|| failed("no such page"))?.clone();
        let precision = u8::try_from(a.opt_int("precision")?.unwrap_or(2)).map_err(|_| failed("precision must be between 0 and 6"))?;
        let unit = a.opt_str("unit")?.unwrap_or("in");
        if ["points", "units_per_point", "page_distance", "scale"].iter().filter(|k| a.get(k).is_some()).count() > 1 {
            return Err(failed("pass one of a scale, calibration points, units_per_point or page_distance"));
        }
        if a.get("page_unit").is_some() && a.get("page_distance").is_none() {
            return Err(failed("page_unit is the unit of page_distance; pass page_distance too"));
        }
        // Feet and inches, as the shop writes them: the unit "ft-in", a `scale` text, or a distance typed as text.
        let fraction = u32::try_from(a.opt_int("fraction")?.unwrap_or(16)).ok().filter(|d| (1..=64).contains(d));
        let fraction = fraction.ok_or_else(|| failed("fraction must be between 1 and 64 (2, 4, 8, 16, 32 or 64 are the usual ones)"))?;
        let distance_text = a.get("distance").and_then(Value::as_str);
        let ftin = unit == "ft-in" || distance_text.is_some();
        // A bare number is in `unit`; in feet and inches that is feet.
        let default_unit = match unit {
            "ft" | "ft-in" => DefaultUnit::Feet,
            "mm" => DefaultUnit::Millimetres,
            "cm" => DefaultUnit::Centimetres,
            "m" => DefaultUnit::Metres,
            _ => DefaultUnit::Inches,
        };
        let real_inches = |a: &Args| -> Result<f64> {
            match distance_text {
                Some(t) => shop::parse_length(t, default_unit)
                    .filter(|v| *v > 0.0)
                    .ok_or_else(|| failed("distance is not a length, e.g. 12'-0\" or 20'-6 1/2\"")),
                None => {
                    let n = a.opt_num("distance")?.ok_or_else(|| failed("a real-world distance is needed"))?;
                    Ok(n * if unit == "ft-in" { 12.0 } else { 1.0 })
                }
            }
        };
        let scale = if let Some(text) = a.opt_str("scale")? {
            // The shop's text: 1/4" = 1'-0", 1" = 20', 1 1/2" = 1'-0", Full size, 1:50.
            let from = self.doc(a)?.measurement_to_user(page, [0.0, 0.0]).map_err(failed)?;
            let to = self.doc(a)?.measurement_to_user(page, [1.0, 0.0]).map_err(failed)?;
            match shop::parse_scale_text(text) {
                Some(ScaleText::Ratio { real_in, metric: true, .. }) => Scale::metric(from, to, real_in, precision).map_err(failed)?,
                Some(ScaleText::Ratio { paper_in, real_in, metric: false }) => {
                    Scale::architectural(from, to, paper_in, real_in, fraction).map_err(failed)?
                }
                _ => return Err(failed("scale must read like 1/4\" = 1'-0\", 1\" = 20', 1 1/2\" = 1'-0\", Full size or 1:50")),
            }
        } else if a.get("points").is_some() {
            let (_, points) = self.measurement_points(a)?;
            let [from, to] = points.as_slice() else {
                return Err(failed("scale calibration needs exactly two points"));
            };
            if ftin {
                // The two points are this far apart on the paper, in inches.
                let doc = self.doc(a)?;
                let (v1, v2) = (doc.measurement_to_view(page, *from).map_err(failed)?, doc.measurement_to_view(page, *to).map_err(failed)?);
                Scale::calibrated(*from, *to, measure::distance(v1, v2) / 72.0, real_inches(a)?, fraction).map_err(failed)?
            } else {
                let length = a.opt_num("distance")?.ok_or_else(|| failed("calibration needs a real-world distance"))?;
                Scale::calibrate(*from, *to, length, unit, precision).map_err(failed)?
            }
        } else if let Some(page_distance) = a.opt_num("page_distance")? {
            // A ratio, "page_distance page_unit on the page = distance unit"; the page unit
            // defaults to the real-world one, as "1:50" means 1 mm = 50 mm.
            let page_unit = match a.opt_str("page_unit")? {
                Some(u) => PageUnit::from_label(u).ok_or_else(|| failed("page_unit must be pt, in, mm or cm"))?,
                None if ftin => PageUnit::In,
                None => PageUnit::from_label(unit).ok_or_else(|| failed("pass page_unit (pt, in, mm or cm) when unit is not one of them"))?,
            };
            let from = self.doc(a)?.measurement_to_user(page, [0.0, 0.0]).map_err(failed)?;
            let to = self.doc(a)?.measurement_to_user(page, [1.0, 0.0]).map_err(failed)?;
            if ftin {
                Scale::architectural(from, to, page_distance * page_unit.points() / 72.0, real_inches(a)?, fraction).map_err(failed)?
            } else {
                let length = a.opt_num("distance")?.ok_or_else(|| failed("a scale ratio needs the real-world distance"))?;
                Scale::ratio(from, to, page_distance, page_unit, length, unit, precision).map_err(failed)?
            }
        } else if let Some(factor) = a.opt_num("units_per_point")? {
            if unit == "ft-in" {
                return Err(failed(
                    "units_per_point needs a unit such as ft or in; feet and inches take a scale text or a distance typed as feet and inches",
                ));
            }
            {
                let from = self.doc(a)?.measurement_to_user(page, [0.0, 0.0]).map_err(failed)?;
                let to = self.doc(a)?.measurement_to_user(page, [1.0, 0.0]).map_err(failed)?;
                Scale::calibrate(from, to, factor, unit, precision).map_err(failed)?
            }
        } else {
            let at = a.nums::<2>("at")?.unwrap_or([0.0, 0.0]);
            let [x, y] = self.doc(a)?.measurement_to_user(page, at).map_err(failed)?;
            return Ok(json!({"scale":self.doc(a)?.measurement_scale(page,[x,y]).map_err(failed)?}));
        };
        let rect = a.nums::<4>("rect")?.unwrap_or([0.0, 0.0, f64::from(info.width), f64::from(info.height)]);
        if rect.iter().any(|v| v.abs() > 1e9) {
            return Err(failed("viewport coordinates must be within 1e9 points"));
        }
        let from = self.doc(a)?.measurement_to_user(page, [rect[0], rect[1]]).map_err(failed)?;
        let to = self.doc(a)?.measurement_to_user(page, [rect[2], rect[3]]).map_err(failed)?;
        let bbox = [from[0].min(to[0]), from[1].min(to[1]), from[0].max(to[0]), from[1].max(to[1])];
        let set = Edit::SetMeasurementScale { page, bbox, name: a.opt_str("name")?.unwrap_or("Drawing scale").into(), scale: scale.clone() };
        // With rescale, the measurements already there take the new scale in the same undo step: those in the zone
        // just set, or for the page's own scale those outside its zones. Without it each keeps its own.
        let rescale = a.opt_bool("rescale")?.unwrap_or(false);
        let zone =
            a.get("rect").is_some() && (rect[2] - rect[0]).abs() * (rect[3] - rect[1]).abs() < 0.9 * f64::from(info.width) * f64::from(info.height);
        let before = if rescale { Some(self.doc(a)?.measurements().map_err(failed)?) } else { None };
        let edit = if rescale {
            Edit::Batch {
                label: pdfcraft_engine::REMEASURE_BATCH.into(),
                edits: vec![set, Edit::Remeasure { page, within: zone.then_some(bbox), must_change: false }],
            }
        } else {
            set
        };
        let mut out = self.apply(a, edit)?;
        out["scale"] = json!(scale);
        out["rescaled"] = json!(rescale);
        if let Some(before) = before {
            let after = self.doc(a)?.measurements().map_err(failed)?;
            let n = after
                .measurements
                .iter()
                .filter(|m| before.measurements.iter().any(|b| b.page == m.page && b.index == m.index && b.scale != m.scale))
                .count();
            out["remeasured"] = json!(n);
        }
        Ok(out)
    }
    pub(crate) fn measurement_snap(&self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let at = a.nums::<2>("at")?.ok_or_else(|| failed("snapping needs at"))?;
        let [x, y] = self.doc(a)?.measurement_to_user(page, at).map_err(failed)?;
        let geometry = self.doc(a)?.measurement_paths(page).map_err(failed)?;
        let options = measure::snap::SnapOptions {
            endpoints: a.opt_bool("endpoints")?.unwrap_or(true),
            midpoints: a.opt_bool("midpoints")?.unwrap_or(true),
            intersections: a.opt_bool("intersections")?.unwrap_or(true),
            paths: a.opt_bool("paths")?.unwrap_or(true),
        };
        let tolerance = a.opt_num("tolerance")?.unwrap_or(6.0);
        let adjacent = self.doc(a)?.measurement_to_user(page, [at[0] + tolerance, at[1]]).map_err(failed)?;
        let tolerance = measure::distance([x, y], adjacent);
        let intersection_limited = options.intersections && geometry.intersection_limited([x, y], tolerance);
        let hit = geometry.snap([x, y], tolerance, options).map_err(failed)?;
        let snap = hit
            .map(|s| -> Result<Value> {
                let point = self.doc(a)?.measurement_to_view(page, s.point).map_err(failed)?;
                Ok(json!({"point":point,"kind":s.kind,"distance":measure::distance(at,point)}))
            })
            .transpose()?;
        Ok(json!({"snap":snap,"truncated":geometry.truncated,"intersection_limited":intersection_limited,"segments":geometry.segment_count()}))
    }
    pub(crate) fn measurement_export(&self, a: &Args) -> Result<Value> {
        let all = self.doc(a)?.measurements().map_err(failed)?;
        let csv = measure::csv_listing(&all);
        let target = self.resolve(a.str("out")?, true)?;
        crate::write_atomic(&target, csv.as_bytes())?;
        Ok(json!({"path":target,"count":all.measurements.len() + all.counts.len(),"unsupported":all.unsupported.len(),"truncated":all.truncated}))
    }

    /// `comment_export_csv`: every markup in the classic AlmostPDF's Export Markups (CSV) columns.
    pub(crate) fn markups_export(&self, a: &Args) -> Result<Value> {
        let (csv, count) = self.doc(a)?.markups_csv().map_err(failed)?;
        let target = self.resolve(a.str("out")?, true)?;
        crate::write_atomic(&target, csv.as_bytes())?;
        Ok(json!({ "path": target, "count": count }))
    }
}
