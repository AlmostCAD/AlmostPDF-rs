//! The classic AlmostPDF's stamps (the shop's: APPROVED AS NOTED, REVISE & RESUBMIT, FIELD VERIFY … with the
//! person's name and the date), its Replace Text and its dimensions, drawn from their JSON exactly as the classic
//! draws them (its `appearance.js` `buildStamp`, `buildStrike` and `buildDimension`), and the classic's way of
//! writing a length (its `core/units.js` `formatLength`).

use std::sync::OnceLock;

use pdfcraft_cos::Object;
use pdfcraft_fonts::Std14;
use serde_json::{Map, Value};

use super::{Form, Runs, Spec, bbox_of, color_in, inflate, norm_rot, num_in, opacity_in, rect_in, rot_frame, width_of};
use crate::create::num_array;

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

// ───────────────────────────── the shop's stamps ─────────────────────────────

/// A stamp of the shop's table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopStamp {
    /// The classic's id (`approved-noted` …), the stamp's `/Name`.
    pub id: String,
    /// Its words (APPROVED AS NOTED …).
    pub text: String,
    /// Its border and words colour, `#rrggbb`.
    pub color: String,
    /// What its second line says: `name+date` (the person's name and the date), `date`, or nothing.
    pub sub: String,
}

impl ShopStamp {
    /// Whether it carries the person's name: an approval or a review answer, placed by the person only.
    pub fn takes_name(&self) -> bool {
        self.sub == "name+date"
    }

    /// Its second line for `name` on `date` (the classic's `M/D/YYYY`), as the classic's Stamp tool writes it.
    pub fn sub_line(&self, name: &str, date: &str) -> String {
        match self.sub.as_str() {
            "name+date" => format!("{}  {date}", name.to_uppercase()),
            "date" => date.to_owned(),
            _ => String::new(),
        }
    }

    /// Its size in points, as the classic's Stamp tool places it with a click.
    pub fn size(&self, with_sub: bool) -> [f64; 2] {
        [(self.text.chars().count() as f64 * 10.5 + 24.0).max(110.0), if with_sub { 46.0 } else { 32.0 }]
    }
}

/// The shop's stamps, from `data/shop-stamps.json` (the classic's own table).
pub fn shop_stamps() -> &'static [ShopStamp] {
    static TABLE: OnceLock<Vec<ShopStamp>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let Ok(file) = serde_json::from_str::<Value>(include_str!("../../data/shop-stamps.json")) else { return Vec::new() };
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        file.get("stamps")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter(|v| v.get("id").is_some())
                    .map(|v| ShopStamp { id: s(v, "id"), text: s(v, "text"), color: s(v, "color"), sub: s(v, "sub") })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The shop's stamp with this id.
pub fn shop_stamp(id: &str) -> Option<&'static ShopStamp> {
    shop_stamps().iter().find(|s| s.id == id)
}

// ───────────────────────────── lengths ─────────────────────────────

/// `n/den` reduced: 8/16 is 1/2; empty for 0.
fn frac_text(n: u64, den: u64) -> String {
    if n == 0 {
        return String::new();
    }
    let (mut a, mut b) = (n, den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    format!("{}/{}", n / a, den / a)
}

/// Inches to the nearest 1/`den`: whole inches and the sixteenths (or `den`ths) left.
fn split(inches: f64, den: u64) -> (u64, u64) {
    let total = (inches.abs() * den as f64).round() as u64;
    (total / den, total % den)
}

/// A real length (inches) in the classic's words: `18'-6 1/2"`, `222 1/2"`, `18.54'`, `5652 mm`.
pub fn format_length(inches: f64, units: &str, precision: f64) -> String {
    if !inches.is_finite() {
        return "\u{2014}".into();
    }
    let neg = if inches < 0.0 { "-" } else { "" };
    let v = inches.abs();
    let den = (if precision.is_finite() { precision.round() } else { 16.0 }).clamp(1.0, 64.0) as u64;
    let dec = (if precision.is_finite() { precision.round() } else { 2.0 }).clamp(0.0, 6.0) as usize;
    match units {
        "ft-in" => {
            let (mut whole, num) = split(v, den);
            let feet = whole / 12;
            whole -= feet * 12;
            let f = frac_text(num, den);
            let inch = if whole > 0 || f.is_empty() { if f.is_empty() { whole.to_string() } else { format!("{whole} {f}") } } else { f };
            format!("{neg}{feet}'-{inch}\"")
        }
        "in" => {
            let (whole, num) = split(v, den);
            let f = frac_text(num, den);
            let t = if whole == 0 && !f.is_empty() {
                f
            } else if f.is_empty() {
                whole.to_string()
            } else {
                format!("{whole} {f}")
            };
            format!("{neg}{t}\"")
        }
        "ft" => format!("{neg}{:.dec$}'", v / 12.0),
        "yd" => format!("{neg}{:.dec$} yd", v / 36.0),
        "mm" => format!("{neg}{:.dec$} mm", v * 25.4),
        "cm" => format!("{neg}{:.dec$} cm", v * 2.54),
        "m" => format!("{neg}{:.dec$} m", v * 0.0254),
        _ => format!("{neg}{:.dec$}\"", v),
    }
}

// ───────────────────────────── stamps ─────────────────────────────

/// A box with round corners, as the classic's `roundRectPath`.
fn round_rect(f: &mut Form, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) {
    const KAPPA: f64 = 0.552_284_749_8;
    let rr = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let k = rr * (1.0 - KAPPA);
    f.m(x0 + rr, y0).l(x1 - rr, y0);
    f.op(&[x1 - k, y0, x1, y0 + k, x1, y0 + rr], "c");
    f.l(x1, y1 - rr);
    f.op(&[x1, y1 - k, x1 - k, y1, x1 - rr, y1], "c");
    f.l(x0 + rr, y1);
    f.op(&[x0 + k, y1, x0, y1 - k, x0, y1 - rr], "c");
    f.l(x0, y0 + rr);
    f.op(&[x0, y0 + k, x0 + k, y0, x0 + rr, y0], "c");
    f.raw("h");
}

/// Largest size (at most `max_size`) at which `text` fits `max_w` in `face`.
fn fit(face: Std14, text: &str, max_w: f64, max_size: f64) -> f64 {
    let w1 = width_of(face, text, 1.0);
    if w1 > 0.0 { max_size.min(max_w / w1) } else { max_size }
}

/// Words on one line: line breaks become spaces.
fn one_line(s: &str) -> String {
    s.split(['\r', '\n']).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A stamp of the classic: a double border with round corners, its words and its second line fitted inside, upright
/// on screen.
pub(super) fn stamp_spec(j: &Map<String, Value>) -> Option<Spec> {
    let rect = rect_in(j, "rect")?.map(r3);
    let rot = num_in(j, "rot").unwrap_or(0.0);
    let fr = rot_frame(rect, rot, rect);
    let [x0, y0, x1, y1] = fr.bx;
    let (w, h) = (x1 - x0, y1 - y0);
    let bw = num_in(j, "width").filter(|w| *w > 0.0).unwrap_or(2.0);
    let color = color_in(j, "color").unwrap_or([0.0; 3]);
    let opacity = opacity_in(j);
    let fill_opacity = num_in(j, "fillOpacity").unwrap_or(1.0).clamp(0.0, 1.0);
    let r1 = w.min(h) * 0.14;
    let (o1, o2) = (bw / 2.0, bw / 2.0 + bw * 2.2);
    let mut f = Form::new();
    let mut runs = Runs::new();
    f.raw("q");
    f.alpha(opacity, fill_opacity);
    // (the classic strokes with the markup's own width, 1 when it has none, and spaces the borders by `bw`)
    f.stroke(color, num_in(j, "width").unwrap_or(1.0).max(0.0), false);
    match color_in(j, "fill") {
        Some(fill) => {
            f.fill_rgb(fill);
            round_rect(&mut f, x0 + o1, y0 + o1, x1 - o1, y1 - o1, r1);
            f.raw("B");
        }
        None => {
            round_rect(&mut f, x0 + o1, y0 + o1, x1 - o1, y1 - o1, r1);
            f.raw("S");
        }
    }
    round_rect(&mut f, x0 + o2, y0 + o2, x1 - o2, y1 - o2, (r1 - (o2 - o1)).max(0.0));
    f.raw("S").raw("Q");
    let inset = o2 + bw / 2.0 + w.min(h) * 0.05 + 1.0;
    let (aw, ah) = ((w - 2.0 * inset).max(1.0), (h - 2.0 * inset).max(1.0));
    let main = one_line(j.get("text").and_then(Value::as_str).unwrap_or_default());
    let sub = one_line(j.get("sub").and_then(Value::as_str).unwrap_or_default());
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let has_sub = !sub.is_empty();
    let fs_main = fit(Std14::HelveticaBold, &main, aw, ah * if has_sub { 0.55 } else { 0.72 }).max(1.0);
    let fs_sub = if has_sub { fit(Std14::Helvetica, &sub, aw, fs_main * 0.45).min(fs_main * 0.45).max(1.0) } else { 0.0 };
    let (cap_m, cap_s) = (fs_main * 0.72, fs_sub * 0.72);
    let gap = if has_sub { fs_main * 0.28 } else { 0.0 };
    let total = cap_m + if has_sub { gap + cap_s } else { 0.0 };
    let base_main = cy + total / 2.0 - cap_m;
    let base_sub = base_main - gap - cap_s;
    f.raw("q");
    f.alpha(opacity, opacity);
    f.fill_rgb(color);
    if !main.is_empty() {
        let tw = width_of(Std14::HelveticaBold, &main, fs_main);
        f.text(true, fs_main, cx - tw / 2.0, base_main, &main);
        runs.push(main);
    }
    if has_sub {
        let tw = width_of(Std14::Helvetica, &sub, fs_sub);
        f.text(false, fs_sub, cx - tw / 2.0, base_sub, &sub);
        runs.push(sub);
    }
    f.raw("Q");
    let refs: Vec<&str> = runs.iter().map(String::as_str).collect();
    let form = f.finish(fr.bbox, fr.matrix, &refs);
    let id = j.get("stampId").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("Draft");
    let mut keys = vec![("Name", Object::name(id))];
    let turn = norm_rot(rot);
    if turn != 0.0 {
        keys.push(("Rotate", Object::Int(turn as i64)));
    }
    let comment = j.get("comment").and_then(Value::as_str).unwrap_or_default().to_owned();
    Some(Spec { subtype: "Stamp", rect, keys, contents: comment, form })
}

// ───────────────────────────── Replace Text ─────────────────────────────

/// A text quad (TL, TR, BL, BR): its corners, middle line, height, direction `u` and "up" `v`, as `quadInfo`.
struct Quad {
    tl: [f64; 2],
    br: [f64; 2],
    h: f64,
    ml: [f64; 2],
    mr: [f64; 2],
    u: [f64; 2],
    v: [f64; 2],
}

fn quad_info(q: &[f64]) -> Quad {
    let [tlx, tly, trx, try_, blx, bly, brx, bry] = [q[0], q[1], q[2], q[3], q[4], q[5], q[6], q[7]];
    let l = match (trx - tlx).hypot(try_ - tly) {
        x if x > 0.0 => x,
        _ => 1.0,
    };
    let h = match (tlx - blx).hypot(tly - bly) {
        x if x > 0.0 => x,
        _ => 1.0,
    };
    Quad {
        tl: [tlx, tly],
        br: [brx, bry],
        h,
        ml: [(tlx + blx) / 2.0, (tly + bly) / 2.0],
        mr: [(trx + brx) / 2.0, (try_ + bry) / 2.0],
        u: [(trx - tlx) / l, (try_ - tly) / l],
        v: [(tlx - blx) / h, (tly - bly) / h],
    }
}

/// The quads of a Replace Text, eight numbers each.
fn quads_in(j: &Map<String, Value>) -> Vec<Vec<f64>> {
    let Some(list) = j.get("quads").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|q| q.as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>())
        .filter(|q| q.len() >= 8 && q.iter().all(|v| v.is_finite()))
        .collect()
}

/// Replace Text: a line through each piece of text, a caret under the end of the last and the new text above the
/// first.
pub(super) fn replace_spec(j: &Map<String, Value>) -> Option<Spec> {
    let quads = quads_in(j);
    if quads.is_empty() {
        return None;
    }
    let color = color_in(j, "color").unwrap_or([0.0; 3]);
    let opacity = opacity_in(j);
    let mut f = Form::new();
    let mut runs = Runs::new();
    let mut all: Vec<f64> = quads.iter().flat_map(|q| q[..8].to_vec()).collect();
    f.alpha(opacity, opacity);
    f.stroke_rgb(color).raw("0 J").raw("1 j");
    for q in &quads {
        let qi = quad_info(q);
        f.op(&[(qi.h * 0.08).clamp(0.5, 3.0)], "w");
        f.m(qi.ml[0], qi.ml[1]).l(qi.mr[0], qi.mr[1]).raw("S");
    }
    let raw = j.get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let last = quad_info(quads.last()?);
    let cs = (last.h * 0.5).max(3.0);
    let ([ux, uy], [vx, vy], p) = (last.u, last.v, last.br);
    let c0 = [p[0] - ux * cs * 0.55 - vx * cs, p[1] - uy * cs * 0.55 - vy * cs];
    let c2 = [p[0] + ux * cs * 0.55 - vx * cs, p[1] + uy * cs * 0.55 - vy * cs];
    f.op(&[(last.h * 0.07).max(0.6)], "w");
    f.m(c0[0], c0[1]).l(p[0], p[1]).l(c2[0], c2[1]).raw("S");
    all.extend(c0);
    all.extend(c2);
    if !text.is_empty() {
        let first = quad_info(&quads[0]);
        let fs = (first.h * 0.8).clamp(4.0, 36.0);
        let ([fx, fy], [gx, gy]) = (first.u, first.v);
        let (x0, y0) = (first.tl[0] + gx * fs * 0.3, first.tl[1] + gy * fs * 0.3);
        let tw = width_of(Std14::Helvetica, &text, fs);
        f.fill_rgb(color_in(j, "fontColor").unwrap_or(color));
        f.text_m(false, fs, [fx, fy, gx, gy, x0, y0], &text);
        runs.push(text);
        for [u, v] in [[0.0, -fs * 0.25], [tw, -fs * 0.25], [tw, fs * 0.9], [0.0, fs * 0.9]] {
            all.extend([x0 + fx * u + gx * v, y0 + fy * u + gy * v]);
        }
    }
    let rect = inflate(bbox_of(&all), 1.0).map(r3);
    let refs: Vec<&str> = runs.iter().map(String::as_str).collect();
    let form = f.finish(rect, None, &refs);
    let flat: Vec<f64> = quads.iter().flat_map(|q| q[..8].iter().map(|v| r3(*v)).collect::<Vec<_>>()).collect();
    Some(Spec { subtype: "StrikeOut", rect, keys: vec![("QuadPoints", num_array(&flat))], contents: raw, form })
}

// ───────────────────────────── dimensions ─────────────────────────────

/// A dimension's geometry: the measured points, the direction `u` and left normal `n` of a to b, the offset (+ =
/// left), its side and the dimension line's ends.
struct Dim {
    a: [f64; 2],
    b: [f64; 2],
    u: [f64; 2],
    n: [f64; 2],
    off: f64,
    s: f64,
    len: f64,
    da: [f64; 2],
    db: [f64; 2],
}

fn dim_geometry(j: &Map<String, Value>) -> Option<Dim> {
    let pts: Vec<f64> = j.get("pts")?.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
    let [ax, ay, bx, by] = <[f64; 4]>::try_from(pts.get(..4)?).ok()?;
    if ![ax, ay, bx, by].iter().all(|v| v.is_finite()) {
        return None;
    }
    let len = (bx - ax).hypot(by - ay);
    let l = if len > 0.0 { len } else { 1.0 };
    let (ux, uy) = ((bx - ax) / l, (by - ay) / l);
    let off = num_in(j, "offset").unwrap_or(18.0);
    Some(Dim {
        a: [ax, ay],
        b: [bx, by],
        u: [ux, uy],
        n: [-uy, ux],
        off,
        s: if off < 0.0 { -1.0 } else { 1.0 },
        len,
        da: [ax - uy * off, ay + ux * off],
        db: [bx - uy * off, by + ux * off],
    })
}

/// What a dimension says: its own words, else its length at the scale it was drawn with (paper inches without one).
pub fn dimension_text(j: &Map<String, Value>) -> String {
    let own = j.get("text").and_then(Value::as_str).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    if !own.is_empty() {
        return own;
    }
    let Some(g) = dim_geometry(j) else { return String::new() };
    let scale = j.get("scale").filter(|s| s.get("ratio").and_then(Value::as_f64).is_some_and(|r| r.is_finite() && r > 0.0));
    match scale {
        Some(s) => {
            let ratio = s.get("ratio").and_then(Value::as_f64).unwrap_or(1.0 / 72.0);
            let units = s.get("units").and_then(Value::as_str).unwrap_or("ft-in");
            let precision = s.get("precision").and_then(Value::as_f64).unwrap_or(16.0);
            format_length(g.len * ratio, units, precision)
        }
        None => format_length(g.len / 72.0, "in", 16.0),
    }
}

/// A closed arrowhead, a dot or a slash at `t` coming from `from`, as the classic's `headShape` and `drawHead`.
fn dim_head(f: &mut Form, kind: &str, t: [f64; 2], from: [f64; 2], size: f64, color: [f64; 3]) {
    let a = (t[1] - from[1]).atan2(t[0] - from[0]);
    let (ux, uy) = (a.cos(), a.sin());
    let (px, py) = (-uy, ux);
    let (l, w) = (size, size * 0.45);
    f.raw("q").raw("[] 0 d");
    match kind {
        "dot" => {
            let r = l * 0.3;
            f.fill_rgb(color);
            f.ellipse([t[0] - r, t[1] - r, t[0] + r, t[1] + r]).raw("B");
        }
        "slash" => {
            let (c, s) = (std::f64::consts::FRAC_PI_4.cos(), std::f64::consts::FRAC_PI_4.sin());
            let (dx, dy) = ((ux * c - uy * s) * l * 0.5, (ux * s + uy * c) * l * 0.5);
            f.m(t[0] - dx, t[1] - dy).l(t[0] + dx, t[1] + dy).raw("S");
        }
        _ => {
            let pts = [t[0], t[1], t[0] - ux * l + px * w, t[1] - uy * l + py * w, t[0] - ux * l - px * w, t[1] - uy * l - py * w];
            f.fill_rgb(color);
            f.path(&pts, true).raw("B");
        }
    }
    f.raw("Q");
}

/// A dimension: extension lines, the dimension line with its ends and its length along it, readable on screen.
pub(super) fn dimension_spec(j: &Map<String, Value>) -> Option<Spec> {
    let g = dim_geometry(j)?;
    let lw = num_in(j, "width").filter(|w| *w > 0.0).unwrap_or(0.75);
    let (gap, ext) = (2.0, 4.0);
    let fs = num_in(j, "fontSize").unwrap_or(10.0).max(1.0);
    let text = dimension_text(j);
    let hs = super::head_size(lw) * 0.8;
    let ends = j.get("ends").and_then(Value::as_str).filter(|e| matches!(*e, "tick" | "dot")).unwrap_or("arrow");
    let color = color_in(j, "color").unwrap_or([0.0; 3]);
    let opacity = opacity_in(j);
    let mut f = Form::new();
    let mut runs = Runs::new();
    let mut all = vec![g.a[0], g.a[1], g.b[0], g.b[1], g.da[0], g.da[1], g.db[0], g.db[1]];
    f.alpha(opacity, opacity);
    f.stroke(color, lw, true);
    if g.off.abs() > gap {
        for p in [g.a, g.b] {
            let (x1, y1) = (p[0] + g.n[0] * (g.off + g.s * ext), p[1] + g.n[1] * (g.off + g.s * ext));
            f.m(p[0] + g.n[0] * g.s * gap, p[1] + g.n[1] * g.s * gap).l(x1, y1).raw("S");
            all.extend([x1, y1]);
        }
    }
    f.m(g.da[0], g.da[1]).l(g.db[0], g.db[1]).raw("S");
    let head = match ends {
        "arrow" => "closed",
        "dot" => "dot",
        _ => "slash",
    };
    f.raw("q");
    if ends == "tick" {
        f.op(&[lw * 1.8], "w");
    }
    dim_head(&mut f, head, g.da, g.db, hs, color);
    dim_head(&mut f, head, g.db, g.da, hs, color);
    f.raw("Q");
    // the words along the line, readable on screen (the page may be turned), on the offset side
    let mut ta = g.u[1].atan2(g.u[0]);
    let sa = ta - norm_rot(num_in(j, "rot").unwrap_or(0.0)).to_radians();
    if sa.cos() < -1e-9 || (sa.cos().abs() <= 1e-9 && sa.sin() < 0.0) {
        ta += std::f64::consts::PI;
    }
    let (ca, sn) = (ta.cos(), ta.sin());
    let tw = width_of(Std14::Helvetica, &text, fs);
    let up = g.n[0] * g.s * -sn + g.n[1] * g.s * ca >= 0.0;
    let lift = if up { 2.5 } else { -(fs * 0.72 + 2.5) };
    let (mx, my) = ((g.da[0] + g.db[0]) / 2.0 - sn * lift, (g.da[1] + g.db[1]) / 2.0 + ca * lift);
    let (x0, y0) = (mx - ca * tw / 2.0, my - sn * tw / 2.0);
    if !text.is_empty() {
        f.raw("q");
        f.alpha(opacity, opacity);
        f.fill_rgb(color_in(j, "fontColor").unwrap_or(color));
        f.text_m(false, fs, [ca, sn, -sn, ca, x0, y0], &text);
        runs.push(text.clone());
        f.raw("Q");
        for [u, v] in [[0.0, -fs * 0.25], [tw, -fs * 0.25], [tw, fs * 0.9], [0.0, fs * 0.9]] {
            all.extend([x0 + ca * u - sn * v, y0 + sn * u + ca * v]);
        }
    }
    let rect = inflate(bbox_of(&all), lw / 2.0 + hs).map(r3);
    let refs: Vec<&str> = runs.iter().map(String::as_str).collect();
    let form = f.finish(rect, None, &refs);
    let le = match ends {
        "dot" => "Circle",
        "tick" => "Slash",
        _ => "ClosedArrow",
    };
    let keys = vec![
        ("L", num_array(&[g.a[0], g.a[1], g.b[0], g.b[1]].map(r3))),
        ("LL", Object::Real(r3(-g.off))),
        ("LLE", Object::Real(ext)),
        ("LLO", Object::Real(gap)),
        ("Cap", Object::Bool(true)),
        ("CP", Object::name("Top")),
        ("LE", Object::Array(vec![Object::name(le), Object::name(le)])),
    ];
    Some(Spec { subtype: "Line", rect, keys, contents: text, form })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_as_the_classic_writes_them() {
        assert_eq!(format_length(240.0, "ft-in", 16.0), "20'-0\"");
        assert_eq!(format_length(222.5, "ft-in", 16.0), "18'-6 1/2\"");
        assert_eq!(format_length(0.75, "ft-in", 16.0), "0'-3/4\"");
        assert_eq!(format_length(222.5, "in", 16.0), "222 1/2\"");
        assert_eq!(format_length(222.5, "ft", 2.0), "18.54'");
    }

    #[test]
    fn the_shop_stamps_are_the_classics_table() {
        let noted = shop_stamp("approved-noted").expect("APPROVED AS NOTED");
        assert_eq!(noted.text, "APPROVED AS NOTED");
        assert!(noted.takes_name());
        assert_eq!(noted.sub_line("Estimator", "11/30/2026"), "ESTIMATOR  11/30/2026");
        assert!(!shop_stamp("field-verify").expect("FIELD VERIFY").takes_name());
        assert!(shop_stamp("revise").is_some_and(|s| s.text == "REVISE & RESUBMIT"));
        let [w, h] = noted.size(true);
        assert!(w > 110.0 && h > noted.size(false)[1], "a longer stamp is wider, and one with a second line taller");
    }
}
