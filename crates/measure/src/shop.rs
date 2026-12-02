//! Feet and inches as a duct shop writes them: lengths to a chosen fraction of an inch
//! (`12'-3 5/16"`), areas in square feet, typed lengths and drawing scales, and the list of
//! drawing scales a shop picks from. Real-world lengths here are inches.
//!
//! The rules follow the classic program's `units.js` (`formatLength`, `parseLength`,
//! `parseScaleText`, `scaleLabel`), which the tests below mirror.

/// The fractions of an inch a length can be written to, from half an inch to 1/64".
pub const DENOMINATORS: [u32; 6] = [2, 4, 8, 16, 32, 64];
/// The shop's fraction: sixteenths of an inch.
pub const DEFAULT_DENOMINATOR: u32 = 16;
const MM_PER_IN: f64 = 25.4;

/// The fraction a length is written to: 0 is the default 1/16, anything else is kept within 1 to 64.
pub fn clamp_denominator(d: u32) -> u32 {
    if d == 0 { DEFAULT_DENOMINATOR } else { d.min(64) }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// JavaScript's `Math.round`: halves go up.
fn round_half_up(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `n/den` reduced ("8/16" is "1/2"); nothing for 0.
fn fraction_text(n: u64, den: u64) -> String {
    if n == 0 {
        return String::new();
    }
    let g = gcd(n, den);
    format!("{}/{}", n / g, den / g)
}

/// `inches` rounded to the nearest `den`th, as whole inches and a numerator below `den`.
fn split_fraction(inches: f64, den: u32) -> (f64, u64) {
    let den = f64::from(den);
    let total = round_half_up(inches.abs() * den);
    let whole = (total / den).floor();
    // The remainder of a count that large and inexact is still a whole number below `den`.
    let num = (total - whole * den).clamp(0.0, den - 1.0);
    (whole, num as u64)
}

/// Inches as the shop writes a length: `18'-6 1/2"`, `0'-3/4"`, `12'-0"`. Rounds to the nearest
/// `denominator`th of an inch (a value just under the next foot carries into it); a negative
/// length keeps its minus sign even when it rounds to nothing, as the classic's does. Not a
/// number: an em dash.
pub fn format_feet_inches(inches: f64, denominator: u32) -> String {
    if !inches.is_finite() {
        return "—".into();
    }
    let den = clamp_denominator(denominator);
    let neg = if inches < 0.0 { "-" } else { "" };
    let (whole, num) = split_fraction(inches, den);
    let feet = (whole / 12.0).floor();
    let rest = whole - feet * 12.0;
    let f = fraction_text(num, u64::from(den));
    let inch_part = if rest > 0.0 || f.is_empty() { if f.is_empty() { format!("{rest:.0}") } else { format!("{rest:.0} {f}") } } else { f };
    format!("{neg}{feet:.0}'-{inch_part}\"")
}

/// Inches alone, to a fraction: `6 1/2"`, `1/4"`, `222 1/2"`. Not a number: an em dash.
pub fn format_inches(inches: f64, denominator: u32) -> String {
    if !inches.is_finite() {
        return "—".into();
    }
    let den = clamp_denominator(denominator);
    let neg = if inches < 0.0 { "-" } else { "" };
    let (whole, num) = split_fraction(inches, den);
    let f = fraction_text(num, u64::from(den));
    let text = match (whole > 0.0, f.is_empty()) {
        (_, true) => format!("{whole:.0}"),
        (false, false) => f,
        (true, false) => format!("{whole:.0} {f}"),
    };
    format!("{neg}{text}\"")
}

/// An area in square inches as square feet with two decimals: `125.50 sq ft`.
pub fn format_area_sq_ft(sq_in: f64) -> String {
    if !sq_in.is_finite() {
        return "—".into();
    }
    format_sq_ft(sq_in.abs() / 144.0)
}

/// Square feet with two decimals: `125.50 sq ft`.
pub fn format_sq_ft(sq_ft: f64) -> String {
    format!("{sq_ft:.2} sq ft")
}

/// Whether a unit label names feet.
pub fn is_feet(unit: &str) -> bool {
    matches!(unit.trim().to_lowercase().trim_end_matches('.'), "ft" | "'" | "′" | "foot" | "feet")
}
/// Whether a unit label names inches.
pub fn is_inches(unit: &str) -> bool {
    matches!(unit.trim().to_lowercase().trim_end_matches('.'), "in" | "\"" | "″" | "inch" | "inches")
}
/// Whether a unit label names square feet.
pub fn is_square_feet(unit: &str) -> bool {
    matches!(unit.trim().to_lowercase().replace('.', "").as_str(), "sq ft" | "sqft" | "sf" | "ft²" | "ft^2" | "square feet" | "square foot")
}

// ───────────────────────────── typed lengths ─────────────────────────────

/// What a bare number (no mark, no unit) is: the unit a person means by `246.5`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultUnit {
    Inches,
    Feet,
    Millimetres,
    Centimetres,
    Metres,
}
impl DefaultUnit {
    fn inches(self) -> f64 {
        match self {
            Self::Inches => 1.0,
            Self::Feet => 12.0,
            Self::Millimetres => 1.0 / MM_PER_IN,
            Self::Centimetres => 10.0 / MM_PER_IN,
            Self::Metres => 1000.0 / MM_PER_IN,
        }
    }
}

/// `\d+(\.\d*)?|\.\d+`
fn number(s: &str) -> Option<f64> {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let ok = match s.split_once('.') {
        None => digits(s),
        Some((whole, frac)) => (digits(whole) && (frac.is_empty() || digits(frac))) || (whole.is_empty() && digits(frac)),
    };
    if ok { s.parse().ok() } else { None }
}
fn whole_number(s: &str) -> Option<f64> {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) { s.parse().ok() } else { None }
}

/// `6 1/2`, `6-1/2`, `1/2` or `6.5` as a number.
fn mixed_value(text: &str) -> Option<f64> {
    let t = text.trim();
    let Some((left, right)) = t.split_once('/') else { return number(t) };
    let den = whole_number(right.trim_start())?;
    let left = left.trim_end();
    if let Some(num) = whole_number(left) {
        return (den > 0.0).then_some(num / den);
    }
    // NUM, a dash or a space between, then the numerator: the numerator is the last run of digits.
    let cut = left.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (head, num) = left.split_at(cut);
    let num = whole_number(num)?;
    let stripped = head.trim_end();
    let spaced = stripped.len() != head.len();
    let base = match stripped.strip_suffix('-') {
        Some(b) => b.trim_end(),
        None if spaced => stripped,
        None => return None,
    };
    (den > 0.0).then(|| number(base).map(|b| b + num / den)).flatten()
}

/// Typed text as inches: `18'-6 1/2"`, `18' 6"`, `18'6`, `18'`, `6 1/2"`, `6.5`, `.5"`, `1/2`,
/// `18.5ft`, `300mm`, `30 cm`, `1.2m`. A bare number is in `default` units. `None` when the
/// text is not a length.
pub fn parse_length(text: &str, default: DefaultUnit) -> Option<f64> {
    let normal: String = text.trim().to_lowercase().replace(['″', '”'], "\"").replace(['′', '’'], "'");
    let mut s = normal.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return None;
    }
    let mut sign = 1.0;
    if let Some(rest) = s.strip_prefix('-') {
        sign = -1.0;
        s = rest.trim().to_string();
    }
    // A number and a named unit.
    for (name, per) in [
        ("mm", 1.0 / MM_PER_IN),
        ("cm", 10.0 / MM_PER_IN),
        ("m", 1000.0 / MM_PER_IN),
        ("feet", 12.0),
        ("foot", 12.0),
        ("ft", 12.0),
        ("inches", 1.0),
        ("inch", 1.0),
        ("in", 1.0),
        ("yd", 36.0),
    ] {
        if let Some(head) = s.strip_suffix(name)
            && let Some(v) = mixed_value(head)
        {
            return Some(sign * v * per);
        }
    }
    // Feet and inches: 18'-6 1/2"   18' 6"   18'6   18'
    if let Some((feet, rest)) = s.split_once('\'')
        && let Some(ft) = number(feet.trim_end())
    {
        let rest = rest.trim();
        if rest.is_empty() {
            return Some(sign * ft * 12.0);
        }
        let rest = rest.strip_prefix('-').map_or(rest, str::trim_start);
        let rest = rest.strip_suffix('"').map_or(rest, str::trim_end);
        return mixed_value(rest).map(|inch| sign * (ft * 12.0 + inch));
    }
    // Inches with their mark: 6 1/2"
    if let Some(head) = s.strip_suffix('"') {
        return mixed_value(head).map(|v| sign * v);
    }
    mixed_value(&s).map(|v| sign * v * default.inches())
}

// ───────────────────────────── drawing scales ─────────────────────────────

/// A scale typed as text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScaleText {
    /// `NTS`, `Not to scale`, `None`: no scale.
    NotToScale,
    /// `paper_in` of paper stand for `real_in` of the real thing. `metric` is a plain `1:50`
    /// ratio, which a shop reads in metres.
    Ratio { paper_in: f64, real_in: f64, metric: bool },
}

/// `1/4" = 1'-0"`, `1/4"=1'`, `3/16" = 1'-0"`, `1" = 20'`, `1" = 20'-0"`, `1 1/2" = 1'-0"`, `1:50`,
/// `Full size`. The paper side is inches and the real side feet unless a mark or unit says
/// otherwise. `None` for text that is not a scale.
pub fn parse_scale_text(text: &str) -> Option<ScaleText> {
    let s = text.replace(['″', '”'], "\"").replace(['′', '’'], "'");
    let s = s.trim();
    let lower = s.to_lowercase();
    let squeezed = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if squeezed.replace('.', "") == "nts" || squeezed == "not to scale" || squeezed == "none" {
        return Some(ScaleText::NotToScale);
    }
    if squeezed == "full" || squeezed == "full size" {
        return Some(ScaleText::Ratio { paper_in: 1.0, real_in: 1.0, metric: false });
    }
    if let Some((one, n)) = s.split_once(':')
        && one.trim() == "1"
    {
        // 1:50 and 1:12.5, a number that starts and ends in a digit.
        let n = n.trim();
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        let plain = digits(n) || n.split_once('.').is_some_and(|(whole, frac)| digits(whole) && digits(frac));
        return plain.then(|| n.parse::<f64>().ok()).flatten().filter(|n| *n > 0.0).map(|n| ScaleText::Ratio {
            paper_in: 1.0,
            real_in: n,
            metric: true,
        });
    }
    let (paper, real) = s.split_once('=')?;
    let paper = parse_length(paper, DefaultUnit::Inches)?;
    let real = parse_length(real, DefaultUnit::Feet)?;
    (paper > 0.0 && real > 0.0 && paper.is_finite() && real.is_finite()).then_some(ScaleText::Ratio { paper_in: paper, real_in: real, metric: false })
}

/// `n` as the 1:N of a ratio scale, at most six decimals and no trailing zeros: `1:50`, `1:12.5`.
pub fn ratio_label(n: f64) -> String {
    let rounded = (n * 1e6).round() / 1e6;
    format!("1:{rounded}")
}

/// The label of `paper_in` = `real_in`: `1/4" = 1'-0"`, `1" = 20'-0"`, `Full size (1:1)`, and a
/// metric ratio as `1:50`.
pub fn scale_label(paper_in: f64, real_in: f64, metric: bool) -> String {
    let r = real_in / paper_in;
    if metric {
        return ratio_label(r);
    }
    if (r - 1.0).abs() < 1e-9 {
        return "Full size (1:1)".into();
    }
    let real = if real_in >= 12.0 { format_feet_inches(real_in, 16) } else { format_inches(real_in, 16) };
    format!("{} = {real}", format_inches(paper_in, 64))
}

/// The label of a scale found by calibration: the two lengths as measured.
pub fn calibrated_label(paper_in: f64, real_in: f64) -> String {
    format!("Calibrated: {} = {}", format_inches(paper_in, 32), format_feet_inches(real_in, 16))
}

// ───────────────────────────── the scales a shop picks from ─────────────────────────────

/// One scale of the list: `paper_in` of paper stand for `real_in`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub paper_in: f64,
    pub real_in: f64,
    /// The label when it is not the one [`scale_label`] writes.
    pub label: Option<&'static str>,
}
impl Preset {
    const fn of(paper_in: f64, real_in: f64) -> Self {
        Self { paper_in, real_in, label: None }
    }
    const fn named(paper_in: f64, real_in: f64, label: &'static str) -> Self {
        Self { paper_in, real_in, label: Some(label) }
    }
}

/// A named group of scales. `metric` ones are plain 1:N ratios shown in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresetGroup {
    pub name: &'static str,
    pub metric: bool,
    pub presets: &'static [Preset],
}
impl PresetGroup {
    /// What the picker shows for `preset`: `1/4" = 1'-0"`, `Full size (1:1)`, `1:50`.
    pub fn label_of(&self, preset: &Preset) -> String {
        preset.label.map_or_else(|| scale_label(preset.paper_in, preset.real_in, self.metric), str::to_string)
    }
}

/// The classic program's list, as it ships: architectural (12), engineering (7), shop (4) and
/// metric (9) scales.
pub const GROUPS: [PresetGroup; 4] = [
    PresetGroup {
        name: "Architectural",
        metric: false,
        presets: &[
            Preset::of(0.0625, 12.0),
            Preset::of(0.09375, 12.0),
            Preset::of(0.125, 12.0),
            Preset::of(0.1875, 12.0),
            Preset::of(0.25, 12.0),
            Preset::of(0.375, 12.0),
            Preset::of(0.5, 12.0),
            Preset::of(0.75, 12.0),
            Preset::of(1.0, 12.0),
            Preset::of(1.5, 12.0),
            Preset::of(3.0, 12.0),
            Preset::of(6.0, 12.0),
        ],
    },
    PresetGroup {
        name: "Engineering",
        metric: false,
        presets: &[
            Preset::of(1.0, 120.0),
            Preset::of(1.0, 240.0),
            Preset::of(1.0, 360.0),
            Preset::of(1.0, 480.0),
            Preset::of(1.0, 600.0),
            Preset::of(1.0, 720.0),
            Preset::of(1.0, 1200.0),
        ],
    },
    PresetGroup {
        name: "Shop",
        metric: false,
        presets: &[
            Preset::named(1.0, 1.0, "Full size (1:1)"),
            Preset::named(1.0, 2.0, "Half size (1:2)"),
            Preset::named(1.0, 4.0, "1:4"),
            Preset::named(1.0, 8.0, "1:8"),
        ],
    },
    PresetGroup {
        name: "Metric",
        metric: true,
        presets: &[
            Preset::of(1.0, 1.0),
            Preset::of(1.0, 5.0),
            Preset::of(1.0, 10.0),
            Preset::of(1.0, 20.0),
            Preset::of(1.0, 25.0),
            Preset::of(1.0, 50.0),
            Preset::of(1.0, 100.0),
            Preset::of(1.0, 200.0),
            Preset::of(1.0, 500.0),
        ],
    },
];

/// The group and scale whose label is `label`.
pub fn find_preset(label: &str) -> Option<(&'static PresetGroup, &'static Preset)> {
    GROUPS.iter().find_map(|g| g.presets.iter().find(|p| g.label_of(p) == label).map(|p| (g, p)))
}

/// The label of the listed scale that `paper_in` = `real_in` is, to within a ten-thousandth of
/// the ratio (a calibration is never exact), when there is one.
pub fn preset_label(paper_in: f64, real_in: f64, metric: bool) -> Option<String> {
    let r = real_in / paper_in;
    GROUPS
        .iter()
        .filter(|g| g.metric == metric)
        .find_map(|g| g.presets.iter().find(|p| ((p.real_in / p.paper_in) - r).abs() <= 1e-4 * r).map(|p| g.label_of(p)))
}

/// `1-5, 8` in a document of `count` pages as zero-based page numbers, in order and without
/// repeats. `None` for text that names no page or a page the document lacks.
pub fn parse_pages(text: &str, count: usize) -> Option<Vec<usize>> {
    let mut out: Vec<usize> = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?),
            None => {
                let n = part.parse::<usize>().ok()?;
                (n, n)
            }
        };
        if from == 0 || to < from || to > count {
            return None;
        }
        for page in from - 1..to {
            if !out.contains(&page) {
                out.push(page);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }
    fn len(text: &str) -> f64 {
        parse_length(text, DefaultUnit::Inches).unwrap_or(f64::NAN)
    }

    /// The classic's `formatLength` cases for feet and inches.
    #[test]
    fn feet_and_inches_are_written_as_the_shop_writes_them() {
        assert_eq!(format_feet_inches(222.5, 16), "18'-6 1/2\"");
        assert_eq!(format_feet_inches(144.0, 16), "12'-0\"");
        assert_eq!(format_feet_inches(0.75, 16), "0'-3/4\"");
        assert_eq!(format_feet_inches(147.3125, 16), "12'-3 5/16\"");
        assert_eq!(format_feet_inches(7.5, 16), "0'-7 1/2\"");
        assert_eq!(format_feet_inches(36.0, 16), "3'-0\"");
        assert_eq!(format_feet_inches(0.0, 16), "0'-0\"");
        assert_eq!(format_feet_inches(1.0 / 16.0, 16), "0'-1/16\"");
    }

    /// A length just under a foot rounds up into it, however the rounding falls.
    #[test]
    fn rounding_up_carries_into_the_next_foot() {
        assert_eq!(format_feet_inches(11.99, 16), "1'-0\"");
        // 11 15/16" plus a half of a sixteenth is a half way: it rounds up, as the classic's does.
        assert_eq!(format_feet_inches(11.0 + 15.0 / 16.0 + 1.0 / 32.0, 16), "1'-0\"");
        assert_eq!(format_feet_inches(11.0 + 15.0 / 16.0 + 1.0 / 64.0, 16), "0'-11 15/16\"");
        // Halves round up whichever fraction is chosen.
        assert_eq!(format_feet_inches(0.25 + 1.0 / 32.0, 16), "0'-5/16\"");
        assert_eq!(format_feet_inches(2.5, 2), "0'-2 1/2\"");
        assert_eq!(format_feet_inches(2.25, 2), "0'-2 1/2\"");
        assert_eq!(format_feet_inches(2.24, 2), "0'-2\"");
    }

    /// Every fraction the picker offers reduces to its lowest terms.
    #[test]
    fn every_offered_fraction_reduces() {
        for den in DENOMINATORS {
            assert_eq!(format_feet_inches(3.5, den), "0'-3 1/2\"", "1/{den}");
        }
        assert_eq!(format_feet_inches(3.0 + 1.0 / 64.0, 64), "0'-3 1/64\"");
        assert_eq!(format_feet_inches(3.0 + 1.0 / 64.0, 16), "0'-3\"");
        // Half a step rounds up.
        assert_eq!(format_feet_inches(3.0 + 1.0 / 64.0, 32), "0'-3 1/32\"");
        assert_eq!(format_feet_inches(3.0 + 3.0 / 64.0, 64), "0'-3 3/64\"");
        assert_eq!(format_feet_inches(3.0 + 6.0 / 64.0, 64), "0'-3 3/32\"");
        // 0 means the default, and a number past 64 is held to it.
        assert_eq!(format_feet_inches(1.0 / 16.0, 0), "0'-1/16\"");
        assert_eq!(format_feet_inches(1.0 / 128.0, 1000), "0'-1/64\"");
        assert_eq!(DENOMINATORS, [2, 4, 8, 16, 32, 64]);
    }

    /// Negative and zero lengths as the classic writes them: the sign stays even when the length
    /// rounds to nothing, and zero has none.
    #[test]
    fn negative_and_zero_lengths_follow_the_classic() {
        assert_eq!(format_feet_inches(-222.5, 16), "-18'-6 1/2\"");
        assert_eq!(format_feet_inches(-0.001, 16), "-0'-0\"");
        assert_eq!(format_feet_inches(-0.0, 16), "0'-0\"");
        assert_eq!(format_feet_inches(f64::NAN, 16), "—");
        assert_eq!(format_feet_inches(f64::INFINITY, 16), "—");
        assert_eq!(format_inches(f64::NAN, 16), "—");
    }

    #[test]
    fn inches_alone_and_square_feet() {
        assert_eq!(format_inches(6.5, 16), "6 1/2\"");
        assert_eq!(format_inches(0.25, 64), "1/4\"");
        assert_eq!(format_inches(222.5, 16), "222 1/2\"");
        assert_eq!(format_inches(-3.0, 16), "-3\"");
        assert_eq!(format_inches(0.0, 16), "0\"");
        assert_eq!(format_area_sq_ft(144.0 * 125.5), "125.50 sq ft");
        assert_eq!(format_area_sq_ft(-144.0), "1.00 sq ft", "an area has no sign");
        assert_eq!(format_sq_ft(0.0), "0.00 sq ft");
    }

    /// The classic's `parseLength` forms.
    #[test]
    fn typed_lengths_read_as_the_classic_reads_them() {
        near(len("18'-6 1/2\""), 222.5);
        near(len("18' 6\""), 222.0);
        near(len("18'6"), 222.0);
        near(len("18'"), 216.0);
        near(len("20'-6 1/2\""), 246.5);
        near(len("20' 6.5\""), 246.5);
        near(len("6 1/2\""), 6.5);
        near(len("6-1/2\""), 6.5);
        near(len("1/2"), 0.5);
        near(len(".5\""), 0.5);
        near(len("246.5"), 246.5);
        near(len("254mm"), 10.0);
        near(len("6100mm"), 6100.0 / 25.4);
        near(len("1.5 ft"), 18.0);
        near(len("30 cm"), 30.0 / 2.54);
        near(len("1.2m"), 1200.0 / 25.4);
        near(len("2 yd"), 72.0);
        near(len("18.5ft"), 222.0);
        near(len("5 inches"), 5.0);
        near(len("-3'-0\""), -36.0);
        near(len("  18'  -  6 \" "), 222.0);
        near(len("18′-6″"), 222.0);
        near(parse_length("10", DefaultUnit::Feet).unwrap_or(f64::NAN), 120.0);
        near(parse_length("246.5", DefaultUnit::Feet).unwrap_or(f64::NAN), 246.5 * 12.0);
        near(parse_length("300", DefaultUnit::Millimetres).unwrap_or(f64::NAN), 300.0 / 25.4);
        near(parse_length("1.2", DefaultUnit::Metres).unwrap_or(f64::NAN), 1200.0 / 25.4);
    }

    #[test]
    fn text_that_is_not_a_length_is_refused() {
        for bad in ["abc", "", "   ", "18'-", "18'\"", "1/0", "6 1/0\"", "--5", "'", "1.2.3", "6 1/2 1/2\"", "ft", "12 parsecs", "1/", "/2"] {
            assert_eq!(parse_length(bad, DefaultUnit::Inches), None, "{bad:?}");
        }
    }

    /// The classic's `parseScaleText` cases, and the shop's other ways to write a scale.
    #[test]
    fn typed_scales_read_as_the_classic_reads_them() {
        let ratio = |paper_in: f64, real_in: f64, metric: bool| Some(ScaleText::Ratio { paper_in, real_in, metric });
        assert_eq!(parse_scale_text("1/4\" = 1'-0\""), ratio(0.25, 12.0, false));
        assert_eq!(parse_scale_text("1/4\"=1'-0\""), ratio(0.25, 12.0, false));
        assert_eq!(parse_scale_text("1/8\"=1'"), ratio(0.125, 12.0, false));
        assert_eq!(parse_scale_text("3/16\" = 1'-0\""), ratio(0.1875, 12.0, false));
        assert_eq!(parse_scale_text("1\" = 20'"), ratio(1.0, 240.0, false));
        assert_eq!(parse_scale_text("1\" = 20'-0\""), ratio(1.0, 240.0, false));
        assert_eq!(parse_scale_text("1 1/2\" = 1'-0\""), ratio(1.5, 12.0, false));
        assert_eq!(parse_scale_text("1:50"), ratio(1.0, 50.0, true));
        assert_eq!(parse_scale_text(" 1 : 100 "), ratio(1.0, 100.0, true));
        assert_eq!(parse_scale_text("1:12.5"), ratio(1.0, 12.5, true));
        assert_eq!(parse_scale_text("Full size"), ratio(1.0, 1.0, false));
        assert_eq!(parse_scale_text("FULL"), ratio(1.0, 1.0, false));
        assert_eq!(parse_scale_text("1/4″ = 1′-0″"), ratio(0.25, 12.0, false));
        assert_eq!(parse_scale_text("NTS"), Some(ScaleText::NotToScale));
        assert_eq!(parse_scale_text("Not to scale"), Some(ScaleText::NotToScale));
        assert_eq!(parse_scale_text("none"), Some(ScaleText::NotToScale));
        // A real side with no mark is feet; a paper side with none is inches.
        assert_eq!(parse_scale_text("1/4 = 1"), ratio(0.25, 12.0, false));
        for bad in ["", "abc", "1:", "1:0x", "2:1", "= 1'", "1/4\" =", "0\" = 1'", "1/4\" = 0'", "1:50.", "1:.5", "1:-5", "1:0"] {
            assert_eq!(parse_scale_text(bad), None, "{bad:?}");
        }
    }

    /// The classic's `scaleLabel`.
    #[test]
    fn scale_labels_are_written_as_the_shop_writes_them() {
        assert_eq!(scale_label(0.25, 12.0, false), "1/4\" = 1'-0\"");
        assert_eq!(scale_label(0.09375, 12.0, false), "3/32\" = 1'-0\"");
        assert_eq!(scale_label(1.5, 12.0, false), "1 1/2\" = 1'-0\"");
        assert_eq!(scale_label(1.0, 240.0, false), "1\" = 20'-0\"");
        assert_eq!(scale_label(1.0, 1.0, false), "Full size (1:1)");
        assert_eq!(scale_label(1.0, 4.0, false), "1\" = 4\"");
        assert_eq!(scale_label(1.0, 50.0, true), "1:50");
        assert_eq!(scale_label(1.0, 12.5, true), "1:12.5");
        assert_eq!(ratio_label(2.5), "1:2.5");
        assert_eq!(ratio_label(333.333_333_333), "1:333.333333");
        assert_eq!(calibrated_label(3.0 + 1.0 / 32.0, 144.0), "Calibrated: 3 1/32\" = 12'-0\"");
    }

    /// The list is the classic's: 12, 7, 4 and 9 scales, in the labels a shop reads.
    #[test]
    fn the_scale_list_is_the_classics() {
        assert_eq!(
            GROUPS.iter().map(|g| (g.name, g.presets.len())).collect::<Vec<_>>(),
            [("Architectural", 12), ("Engineering", 7), ("Shop", 4), ("Metric", 9)]
        );
        let labels = |g: usize| GROUPS[g].presets.iter().map(|p| GROUPS[g].label_of(p)).collect::<Vec<_>>();
        assert_eq!(
            labels(0),
            [
                "1/16\" = 1'-0\"",
                "3/32\" = 1'-0\"",
                "1/8\" = 1'-0\"",
                "3/16\" = 1'-0\"",
                "1/4\" = 1'-0\"",
                "3/8\" = 1'-0\"",
                "1/2\" = 1'-0\"",
                "3/4\" = 1'-0\"",
                "1\" = 1'-0\"",
                "1 1/2\" = 1'-0\"",
                "3\" = 1'-0\"",
                "6\" = 1'-0\""
            ]
        );
        assert_eq!(
            labels(1),
            ["1\" = 10'-0\"", "1\" = 20'-0\"", "1\" = 30'-0\"", "1\" = 40'-0\"", "1\" = 50'-0\"", "1\" = 60'-0\"", "1\" = 100'-0\""]
        );
        assert_eq!(labels(2), ["Full size (1:1)", "Half size (1:2)", "1:4", "1:8"]);
        assert_eq!(labels(3), ["1:1", "1:5", "1:10", "1:20", "1:25", "1:50", "1:100", "1:200", "1:500"]);
        // Every label reads back as the scale it names, and finds itself.
        for g in GROUPS {
            for p in g.presets {
                let label = g.label_of(p);
                let (found, same) = find_preset(&label).expect("a listed label finds its scale");
                assert_eq!((found.name, same), (g.name, p), "{label}");
                if g.name != "Shop" {
                    let Some(ScaleText::Ratio { paper_in, real_in, metric }) = parse_scale_text(&label) else { panic!("{label}") };
                    assert_eq!(metric, g.metric, "{label}");
                    near(real_in / paper_in, p.real_in / p.paper_in);
                }
            }
        }
        assert_eq!(find_preset("1/7\" = 1'-0\""), None);
    }

    /// A scale found by measuring is named by the listed scale it equals.
    #[test]
    fn a_calibrated_scale_shows_the_listed_label_it_equals() {
        assert_eq!(preset_label(0.25, 12.0, false).as_deref(), Some("1/4\" = 1'-0\""));
        assert_eq!(preset_label(2.0, 24.0, false).as_deref(), Some("1\" = 1'-0\""));
        assert_eq!(preset_label(1.0, 240.0, false).as_deref(), Some("1\" = 20'-0\""));
        // The same ratio is two listed scales: the architectural one is first.
        assert_eq!(preset_label(1.0, 8.0, false).as_deref(), Some("1 1/2\" = 1'-0\""));
        assert_eq!(preset_label(1.0, 1.0, false).as_deref(), Some("Full size (1:1)"));
        assert_eq!(preset_label(1.0, 50.0, true).as_deref(), Some("1:50"));
        assert_eq!(preset_label(0.3, 12.0, false), None);
        assert_eq!(preset_label(0.25001, 12.0, false).as_deref(), Some("1/4\" = 1'-0\""));
        assert_eq!(preset_label(0.26, 12.0, false), None);
    }

    #[test]
    fn page_lists_read_ranges_and_single_pages() {
        assert_eq!(parse_pages("1-3, 5", 6), Some(vec![0, 1, 2, 4]));
        assert_eq!(parse_pages("2", 2), Some(vec![1]));
        assert_eq!(parse_pages("3, 1, 3", 4), Some(vec![2, 0]));
        for bad in ["", "0", "7", "3-1", "a", "1-", "1--2", ",", " "] {
            assert_eq!(parse_pages(bad, 6), None, "{bad:?}");
        }
    }
}
