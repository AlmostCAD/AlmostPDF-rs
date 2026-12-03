//! The markups both AlmostPDFs draw the same way (Cloud+, revision delta, the shop's symbols), scale zones and
//! re-measuring. Places are display points from the top-left of the page as shown, as in every comment tool.

use pdfcraft_engine::classic::{self, NewClassic, NewKind};
use pdfcraft_engine::{Edit, measure};
use pdfcraft_render::PageInfo;
use serde_json::{Value, json};

use super::comments::{DEFAULT_AUTHOR, parse_color, rect_to_user, to_user};
use super::error::{Result, ToolError, failed};
use super::json::Args;
use super::{Automation, view_rect};

/// A revision delta's size in points (the classic's).
const DELTA: [f64; 2] = [23.0, 20.0];

impl Automation {
    /// Real inches a point of page `page` stands for at user-space point `at`, where the page has a scale there.
    fn inches_per_point_at(&self, a: &Args, page: usize, at: [f64; 2]) -> Result<Option<f64>> {
        Ok(self.doc(a)?.page_scale_at(page, at).map_err(failed)?.as_ref().and_then(measure::zones::inches_per_point))
    }

    /// `comment_add` for a Cloud+, a revision delta, a symbol, one of the shop's stamps or a dimension.
    pub(crate) fn classic_add(&mut self, a: &Args, page: usize, info: &PageInfo, kind: &str) -> Result<Value> {
        let contents = a.opt_str("contents")?.map(str::to_owned);
        let at = a.nums::<2>("at")?;
        let rect = a.nums::<4>("rect")?;
        let centred = |size: [f64; 2], at: [f64; 2]| {
            rect_to_user(info, [at[0] - size[0] / 2.0, at[1] - size[1] / 2.0, at[0] + size[0] / 2.0, at[1] + size[1] / 2.0])
        };
        let new_kind = match kind {
            "cloudplus" => {
                let wrong = || ToolError::InvalidArgs("cloudplus needs `points`: 3 or more [x, y] round what it marks".into());
                let pts = a.get("points").and_then(Value::as_array).ok_or_else(wrong)?;
                let points = pts
                    .iter()
                    .map(|p| match p.as_array().map(|p| p.iter().map(Value::as_f64).collect::<Vec<_>>()).as_deref() {
                        Some([Some(x), Some(y)]) => Ok(to_user(info, *x, *y)),
                        _ => Err(wrong()),
                    })
                    .collect::<Result<Vec<_>>>()?;
                if points.len() < 3 {
                    return Err(wrong());
                }
                let text_box = rect.ok_or_else(|| ToolError::InvalidArgs("cloudplus needs `rect`: its text box, beside the cloud".into()))?;
                let text = contents
                    .filter(|t| !t.trim().is_empty())
                    .ok_or_else(|| ToolError::InvalidArgs("cloudplus needs `contents`: its words".into()))?;
                NewKind::CloudPlus { points, text_box: rect_to_user(info, text_box), text, font_size: a.opt_num("font_size")?.unwrap_or(12.0) }
            }
            "delta" => {
                let text = contents
                    .filter(|t| !t.trim().is_empty())
                    .ok_or_else(|| ToolError::InvalidArgs("delta needs `contents`: the revision number".into()))?;
                let rect = match (rect, at) {
                    (Some(r), _) => rect_to_user(info, r),
                    (None, Some(at)) => centred(DELTA, at),
                    (None, None) => return Err(ToolError::InvalidArgs("delta needs `at` (its middle) or `rect`".into())),
                };
                NewKind::Delta { rect, text }
            }
            "shop_stamp" => {
                let ids = || classic::shop_stamps().iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(", ");
                let id = a.str("stamp").map_err(|_| ToolError::InvalidArgs(format!("shop_stamp needs `stamp`: one of {}", ids())))?;
                let s =
                    classic::shop_stamp(id).ok_or_else(|| ToolError::InvalidArgs(format!("there is no shop stamp {id:?}: use one of {}", ids())))?;
                // the person's name in capitals and today's date (M/D/YYYY), as the classic's Stamp tool writes them
                let name = a.opt_str("name")?.or(a.opt_str("author")?).unwrap_or(DEFAULT_AUTHOR);
                let (y, m, d) = self.session.today();
                let sub = s.sub_line(name, &format!("{m}/{d}/{y}"));
                let rect = match (rect, at) {
                    (Some(r), _) => rect_to_user(info, r),
                    (None, Some(at)) => centred(s.size(!sub.is_empty()), at),
                    (None, None) => return Err(ToolError::InvalidArgs("shop_stamp needs `at` (its middle) or `rect`".into())),
                };
                NewKind::Stamp { rect, id: s.id.clone(), sub }
            }
            "dimension" => {
                let from = a.need::<2>("from", "a dimension (its first point)")?;
                let to = a.need::<2>("to", "a dimension (its second point)")?;
                let (from, to) = (to_user(info, from[0], from[1]), to_user(info, to[0], to[1]));
                let l = (to[0] - from[0]).hypot(to[1] - from[1]);
                if l < 1.0 {
                    return Err(ToolError::InvalidArgs("a dimension needs two points apart".into()));
                }
                // where the dimension line goes: a point it passes through (its distance to the left of from-to)
                let offset = at.map_or(18.0, |p| {
                    let p = to_user(info, p[0], p[1]);
                    ((p[0] - from[0]) * -(to[1] - from[1]) + (p[1] - from[1]) * (to[0] - from[0])) / l
                });
                // its length at the scale where it starts (a zone's, the page's), paper inches without one
                let scale = self.doc(a)?.page_scale_at(page, from).map_err(failed)?.as_ref().and_then(measure::zones::classic_scale);
                NewKind::Dimension { from, to, offset, scale }
            }
            _ => {
                let id = a.str("symbol").map_err(|_| ToolError::InvalidArgs("symbol needs `symbol`: a symbol id from symbol_list".into()))?;
                let def = classic::symbol(id).ok_or_else(|| failed(format!("there is no symbol {id:?} (see symbol_list)")))?;
                let rect = match (rect, at) {
                    (Some(r), _) => rect_to_user(info, r),
                    (None, Some(at)) => {
                        // its real size at the scale where it goes, on a page with one; else its paper size
                        let user = to_user(info, at[0], at[1]);
                        let size = def.size_on_page(self.inches_per_point_at(a, page, user)?);
                        centred(size, at)
                    }
                    (None, None) => return Err(ToolError::InvalidArgs("symbol needs `at` (its middle) or `rect`".into())),
                };
                NewKind::Symbol { rect, id: def.id.clone(), text: contents }
            }
        };
        let fill = match a.opt_str("fill")? {
            None => None,
            Some("none") => Some(None),
            Some(c) => Some(Some(parse_color(c)?)),
        };
        let new = NewClassic {
            page,
            kind: new_kind,
            color: a.opt_str("color")?.map(parse_color).transpose()?,
            fill,
            width: a.opt_num("width")?,
            author: a.opt_str("author")?.unwrap_or(DEFAULT_AUTHOR).to_owned(),
        };
        let before: Vec<Option<String>> = self.doc(a)?.info.annotations.iter().map(|c| c.name.clone()).collect();
        let mut out = self.apply(a, Edit::AddClassicMarkup(new))?;
        let doc = self.doc(a)?;
        let added = doc.info.annotations.iter().find(|c| c.page == page && c.subtype != "Popup" && !before.contains(&c.name));
        out["comment"] = json!({
            "id": added.and_then(|c| c.name.clone()),
            "page": page + 1,
            "index": added.map(|c| c.index + 1),
            "kind": kind,
            "rect": added.map(|c| view_rect(&doc.info, c.page, c.rect)),
        });
        Ok(out)
    }

    /// `symbol_list`: the shop's symbols, with the size each takes on `page` at `at` when given.
    pub(crate) fn symbol_list(&self, a: &Args) -> Result<Value> {
        let place = match a.opt_int("page")? {
            Some(_) => {
                let page = self.page(a)?;
                let info = self.doc(a)?.info.pages[page].clone();
                let at = a.nums::<2>("at")?.unwrap_or([f64::from(info.width) / 2.0, f64::from(info.height) / 2.0]);
                Some(self.inches_per_point_at(a, page, to_user(&info, at[0], at[1]))?)
            }
            None => None,
        };
        let rows: Vec<Value> = classic::symbols()
            .iter()
            .map(|s| {
                let mut v = json!({ "id": s.id, "name": s.name, "text": s.text, "real_in": s.real, "paper_in": s.paper });
                if let Some(per) = place {
                    v["size_pt"] = json!(s.size_on_page(per));
                    v["to_scale"] = json!(per.is_some() && s.real.is_some());
                }
                v
            })
            .collect();
        Ok(json!({ "count": rows.len(), "symbols": rows }))
    }

    fn zone_json(&self, a: &Args, page: usize, v: &measure::zones::Viewport) -> Result<Value> {
        let doc = self.doc(a)?;
        let b = v.bbox.map(|x| x as f32);
        Ok(json!({
            "zone": v.index + 1,
            "name": v.name,
            "rect": view_rect(&doc.info, page, b),
            "scale": v.scale.as_ref().map(|s| s.ratio.clone()),
            "whole_page": v.whole_page,
        }))
    }

    /// `measure_zones`: a page's scale and its scale zones.
    pub(crate) fn measurement_zones(&self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let all = self.doc(a)?.page_viewports(page).map_err(failed)?;
        let own = all.iter().rev().find(|v| v.whole_page && v.scale.is_some());
        let zones: Vec<Value> =
            all.iter().filter(|v| !v.whole_page && v.scale.is_some()).map(|v| self.zone_json(a, page, v)).collect::<Result<_>>()?;
        Ok(json!({ "page": page + 1, "scale": own.and_then(|v| v.scale.as_ref().map(|s| s.ratio.clone())), "zones": zones }))
    }

    /// `measure_zone_remove`: takes a scale zone off its page (by `zone`, its number from measure_zones, or `name`).
    pub(crate) fn measurement_zone_remove(&mut self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let all = self.doc(a)?.page_viewports(page).map_err(failed)?;
        let zones: Vec<&measure::zones::Viewport> = all.iter().filter(|v| !v.whole_page && v.scale.is_some()).collect();
        let wanted = match (a.opt_int("zone")?, a.opt_str("name")?) {
            (Some(n), _) => zones.iter().find(|z| i64::try_from(z.index).ok().map(|i| i + 1) == Some(n)),
            (None, Some(name)) => {
                let named: Vec<_> = zones.iter().filter(|z| z.name.eq_ignore_ascii_case(name.trim())).collect();
                if named.len() > 1 {
                    return Err(failed(format!(
                        "page {} has {} zones named {name:?}: pass zone (its number from measure_zones)",
                        page + 1,
                        named.len()
                    )));
                }
                named.into_iter().next()
            }
            (None, None) => return Err(ToolError::InvalidArgs("measure_zone_remove needs zone (from measure_zones) or name".into())),
        };
        let Some(zone) = wanted.copied().cloned() else {
            let list: Vec<String> = zones.iter().map(|z| format!("{} {:?}", z.index + 1, z.name)).collect();
            return Err(failed(format!(
                "page {} has no such scale zone{}",
                page + 1,
                if list.is_empty() { " (it has none)".to_owned() } else { format!(" (its zones: {})", list.join(", ")) }
            )));
        };
        let described = self.zone_json(a, page, &zone)?;
        let mut out = self.apply(a, Edit::RemoveScaleZone { page, index: zone.index })?;
        out["removed"] = described;
        out["note"] = json!("The measurements made in the zone keep its scale (measure_remeasure takes them to the scale now there).");
        Ok(out)
    }

    /// `measure_remeasure`: re-measures a page's measurements at the scale now where each starts.
    pub(crate) fn measurement_remeasure(&mut self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let within = match a.nums::<4>("rect")? {
            Some(r) => {
                let info = self.doc(a)?.info.pages[page].clone();
                Some(rect_to_user(&info, r))
            }
            None => None,
        };
        let before = self.doc(a)?.measurements().map_err(failed)?;
        let mut out = self.apply(a, Edit::Remeasure { page, within, must_change: true })?;
        let after = self.doc(a)?.measurements().map_err(failed)?;
        let changed: Vec<Value> = after
            .measurements
            .iter()
            .filter(|m| m.page == page)
            .filter_map(|m| {
                let was = before.measurements.iter().find(|b| b.page == m.page && b.index == m.index)?;
                (was.scale != m.scale)
                    .then(|| json!({ "index": m.index + 1, "was": was.reading.label, "now": m.reading.label, "scale": m.scale.ratio }))
            })
            .collect();
        out["remeasured"] = json!(changed.len());
        out["measurements"] = json!(changed);
        Ok(out)
    }
}
