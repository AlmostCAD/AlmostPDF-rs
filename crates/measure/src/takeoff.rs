//! The takeoff: measurements and counts totalled by type and subject, written as the CSV and as
//! the classic AlmostPDF's `jdpdf-takeoff` version 1 JSON (same field names and units: real
//! inches and square inches), which the shop's other tools read.
use super::shop;
use super::{Kind, Listing, Measurement, Scale, count::Count};
use serde::{Serialize, Serializer};

/// What a row of the takeoff is, named as the classic names the types (`m-length` …).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemType {
    /// A distance.
    Length,
    /// A perimeter (connected lines).
    Polylength,
    Area,
    Count,
}
impl ItemType {
    /// The takeoff JSON's `type`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Polylength => "polylength",
            Self::Area => "area",
            Self::Count => "count",
        }
    }
    /// The subject a row has when it was given none, as the classic labels its tools.
    pub fn default_subject(self) -> &'static str {
        match self {
            Self::Length => "Length",
            Self::Polylength => "Polylength",
            Self::Area => "Area",
            Self::Count => "Count",
        }
    }
    fn of(kind: Kind) -> Self {
        match kind {
            Kind::Distance => Self::Length,
            Kind::Perimeter => Self::Polylength,
            Kind::Area => Self::Area,
        }
    }
}

/// Real inches in one `unit` (`ft`, `mm`, `m` …), when the unit is one of the usual.
pub fn inches_per_unit(unit: &str) -> Option<f64> {
    let u = unit.trim().to_lowercase();
    match u.trim_end_matches('.') {
        "in" | "inch" | "inches" | "\"" | "″" => Some(1.0),
        "ft" | "foot" | "feet" | "'" | "′" => Some(12.0),
        "yd" | "yard" | "yards" => Some(36.0),
        "mm" | "millimetre" | "millimeter" => Some(1.0 / 25.4),
        "cm" | "centimetre" | "centimeter" => Some(1.0 / 2.54),
        "m" | "metre" | "meter" | "metres" | "meters" => Some(1.0 / 0.0254),
        _ => None,
    }
}
/// Square inches in one `area_unit` (`sq ft`, `m^2`), else in a square of `unit`.
fn sq_inches_per_unit(area_unit: &str, unit: &str) -> Option<f64> {
    if shop::is_square_feet(area_unit) {
        return Some(144.0);
    }
    let a = area_unit.trim().to_lowercase();
    let base = a.strip_prefix("sq ").or_else(|| a.strip_suffix("^2")).or_else(|| a.strip_suffix('²'));
    base.and_then(|b| inches_per_unit(b.trim())).or_else(|| inches_per_unit(unit)).map(|u| u * u)
}

/// One row of the takeoff: a measurement or a count with everything the exports say about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub page: usize,
    pub index: usize,
    pub kind: ItemType,
    pub id: String,
    /// As saved; empty for the type's own name.
    pub subject: String,
    pub comment: String,
    pub length_in: Option<f64>,
    pub area_sq_in: Option<f64>,
    pub perimeter_in: Option<f64>,
    pub count: Option<usize>,
    /// The value as the program shows it: `12'-3 5/16"`, `50.00 sq ft`, `3`.
    pub display: String,
    /// The CSV's Type: `distance`, `perimeter`, `area` or `count`.
    pub csv_type: &'static str,
    /// The CSV's Value and Unit, in the scale's own unit.
    pub value: f64,
    pub unit: String,
    pub label: String,
    pub scale: Option<ScaleOut>,
    /// The scale as the file names it (`1/4" = 1'-0"`), empty for a count.
    pub scale_label: String,
    pub points: Vec<f64>,
    pub author: String,
    pub modified: String,
    pub color: Option<[f64; 3]>,
    /// For totals: the length (or perimeter) and area in the scale's own units, and how they show.
    own: Own,
}
#[derive(Clone, Debug, PartialEq, Default)]
struct Own {
    length: f64,
    area: f64,
    unit: String,
    area_unit: String,
    precision: usize,
    denominator: Option<u32>,
}

/// The scale as the takeoff JSON says it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ScaleOut {
    pub label: String,
    #[serde(rename = "inchesPerPoint")]
    pub inches_per_point: f64,
    pub units: String,
}
fn scale_out(scale: &Scale) -> Option<ScaleOut> {
    let per = inches_per_unit(&scale.unit)?;
    let units = if scale.shop_denominator().is_some() { "ft-in".to_string() } else { scale.unit.clone() };
    Some(ScaleOut { label: scale.ratio.clone(), inches_per_point: scale.x * per, units })
}

fn measured(m: &Measurement) -> Item {
    let (kind, r, s) = (ItemType::of(m.reading.kind), &m.reading, &m.scale);
    let length_in = inches_per_unit(&s.unit).map(|u| r.length * u);
    let area_sq_in = (r.kind == Kind::Area).then(|| sq_inches_per_unit(&s.area_unit, &s.unit).map(|u| r.area * u)).flatten();
    let area = kind == ItemType::Area;
    Item {
        page: m.page,
        index: m.index,
        kind,
        id: m.id.clone(),
        subject: m.subject.clone(),
        comment: m.label.clone(),
        length_in: if area { None } else { length_in },
        area_sq_in,
        perimeter_in: if area { length_in } else { None },
        count: None,
        display: r.label.clone(),
        csv_type: r.kind.name(),
        value: r.value,
        unit: r.unit.clone(),
        label: m.label.clone(),
        scale: scale_out(s),
        scale_label: s.ratio.clone(),
        points: m.points.iter().flatten().copied().collect(),
        author: m.author.clone(),
        modified: m.modified.clone(),
        color: None,
        own: Own {
            length: r.length,
            area: r.area,
            unit: s.unit.clone(),
            area_unit: s.area_unit.clone(),
            precision: usize::from(s.precision),
            denominator: s.shop_denominator(),
        },
    }
}
fn counted(c: &Count) -> Item {
    Item {
        page: c.page,
        index: c.index,
        kind: ItemType::Count,
        id: c.id.clone(),
        subject: c.subject.clone(),
        comment: c.comment.clone(),
        length_in: None,
        area_sq_in: None,
        perimeter_in: None,
        count: Some(c.points.len()),
        display: c.points.len().to_string(),
        csv_type: "count",
        value: c.points.len() as f64,
        unit: "ea".into(),
        label: c.comment.clone(),
        scale: None,
        scale_label: String::new(),
        points: c.points.iter().flatten().copied().collect(),
        author: c.author.clone(),
        modified: c.modified.clone(),
        color: Some(c.color),
        own: Own::default(),
    }
}

/// Every measurement and count of a listing in page order, then in the order the page holds them.
pub fn items(listing: &Listing) -> Vec<Item> {
    let mut all: Vec<Item> = listing.measurements.iter().map(measured).chain(listing.counts.iter().map(counted)).collect();
    all.sort_by_key(|i| (i.page, i.index));
    all
}

/// All measurements of one type and subject, summed.
#[derive(Clone, Debug, PartialEq)]
pub struct Total {
    pub kind: ItemType,
    /// As saved; empty for the type's own name ([`ItemType::default_subject`]).
    pub subject: String,
    pub items: usize,
    pub length_in: Option<f64>,
    pub area_sq_in: Option<f64>,
    pub perimeter_in: Option<f64>,
    pub count: Option<usize>,
    /// The sum as the program shows it: lengths in feet and inches, areas in square feet,
    /// counts `12 ea` (other scales as they are written).
    pub display: String,
    /// An area's perimeter, shown the same way.
    pub perimeter_display: Option<String>,
    pub color: Option<[f64; 3]>,
    /// Page and position in the page's annotations of every row it adds up, in page order.
    pub members: Vec<(usize, usize)>,
}

fn sum(values: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut total = 0.0;
    let mut any = false;
    for v in values {
        total += v?;
        any = true;
    }
    any.then_some(total)
}

/// A length summed over `rows`, written in feet and inches when any row has a feet-and-inches
/// scale, else in the rows' common unit, else in feet and inches again.
fn show_length(rows: &[&Item], inches: Option<f64>, pick: fn(&Own) -> f64) -> String {
    let first = rows.first().map(|r| &r.own);
    if let Some(den) = rows.iter().find_map(|r| r.own.denominator) {
        return shop::format_feet_inches(inches.unwrap_or(0.0), den);
    }
    let same_unit = rows.iter().all(|r| Some(&r.own.unit) == first.map(|f| &f.unit));
    match (first, inches) {
        (Some(f), _) if same_unit => format!("{:.p$} {}", rows.iter().map(|r| pick(&r.own)).sum::<f64>(), f.unit, p = f.precision),
        (_, Some(i)) => shop::format_feet_inches(i, 16),
        _ => String::new(),
    }
}
fn show_area(rows: &[&Item], sq_in: Option<f64>) -> String {
    let first = rows.first().map(|r| &r.own);
    if rows.iter().any(|r| r.own.denominator.is_some()) || first.is_none() {
        return shop::format_area_sq_ft(sq_in.unwrap_or(0.0));
    }
    let same_unit = rows.iter().all(|r| Some(&r.own.area_unit) == first.map(|f| &f.area_unit));
    match (first, sq_in) {
        (Some(f), _) if same_unit => format!("{:.p$} {}", rows.iter().map(|r| r.own.area).sum::<f64>(), f.area_unit, p = f.precision),
        (_, Some(i)) => shop::format_area_sq_ft(i),
        _ => String::new(),
    }
}

fn total_of(kind: ItemType, subject: &str, rows: &[&Item]) -> Total {
    let length_in = if matches!(kind, ItemType::Length | ItemType::Polylength) { sum(rows.iter().map(|r| r.length_in)) } else { None };
    let area_sq_in = if kind == ItemType::Area { sum(rows.iter().map(|r| r.area_sq_in)) } else { None };
    let perimeter_in = if kind == ItemType::Area { sum(rows.iter().map(|r| r.perimeter_in)) } else { None };
    let count = (kind == ItemType::Count).then(|| rows.iter().filter_map(|r| r.count).sum());
    let (display, perimeter_display) = match kind {
        ItemType::Count => (format!("{} ea", count.unwrap_or(0)), None),
        ItemType::Area => (show_area(rows, area_sq_in), Some(show_length(rows, perimeter_in, |o| o.length))),
        _ => (show_length(rows, length_in, |o| o.length), None),
    };
    Total {
        kind,
        subject: subject.into(),
        items: rows.len(),
        length_in,
        area_sq_in,
        perimeter_in,
        count,
        display,
        perimeter_display,
        color: rows.iter().find_map(|r| r.color),
        members: rows.iter().map(|r| (r.page, r.index)).collect(),
    }
}

/// The totals by type and subject, in the order each first appears; of one page when `page` is
/// given. Counts add the marks of their counts (`12 ea`).
pub fn totals(listing: &Listing, page: Option<usize>) -> Vec<Total> {
    let all = items(listing);
    let mut groups: Vec<(ItemType, &str, Vec<&Item>)> = Vec::new();
    for item in all.iter().filter(|i| page.is_none_or(|p| i.page == p)) {
        match groups.iter_mut().find(|(k, s, _)| *k == item.kind && *s == item.subject) {
            Some((_, _, rows)) => rows.push(item),
            None => groups.push((item.kind, &item.subject, vec![item])),
        }
    }
    groups.iter().map(|(k, s, rows)| total_of(*k, s, rows)).collect()
}

/// A number the way the classic's JSON writes it: `120`, not `120.0`.
struct Num(f64);
impl Serialize for Num {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0.fract() == 0.0 && self.0.abs() < 1e15 { s.serialize_i64(self.0 as i64) } else { s.serialize_f64(self.0) }
    }
}
fn num(v: Option<f64>) -> Option<Num> {
    v.map(Num)
}

#[derive(Serialize)]
struct JsonItem {
    id: String,
    page: usize,
    #[serde(rename = "pageLabel")]
    page_label: Option<String>,
    #[serde(rename = "type")]
    kind: &'static str,
    subject: String,
    comment: String,
    #[serde(rename = "lengthIn")]
    length_in: Option<Num>,
    #[serde(rename = "areaSqIn")]
    area_sq_in: Option<Num>,
    #[serde(rename = "perimeterIn")]
    perimeter_in: Option<Num>,
    count: Option<usize>,
    display: String,
    scale: Option<ScaleOut>,
    points: Vec<Num>,
    author: String,
    modified: String,
}
#[derive(Serialize)]
struct JsonTotal {
    subject: String,
    #[serde(rename = "type")]
    kind: &'static str,
    items: usize,
    #[serde(rename = "lengthIn")]
    length_in: Option<Num>,
    #[serde(rename = "areaSqIn")]
    area_sq_in: Option<Num>,
    #[serde(rename = "perimeterIn")]
    perimeter_in: Option<Num>,
    count: Option<usize>,
}
#[derive(Serialize)]
struct JsonTakeoff<'a> {
    format: &'static str,
    version: u32,
    file: &'a str,
    exported: &'a str,
    units: &'static str,
    items: Vec<JsonItem>,
    totals: Vec<JsonTotal>,
}

/// What the takeoff file says about where it came from.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// The PDF's file name.
    pub file: &'a str,
    /// When it is exported, as `2026-11-27T12:00:00.000Z`.
    pub exported: &'a str,
    /// The pages' labels (`M-101`), by page; empty, or empty text, for a page without one.
    pub page_labels: &'a [String],
}

/// The takeoff as the classic's `jdpdf-takeoff` version 1 JSON, indented by one space: every
/// item (page from 1, `pageLabel` or null, real inches and square inches, the points in PDF user
/// space) and the totals by type and subject. A value the type has no meaning for is null, as is a
/// total of zero. `type` is `length`, `polylength`, `area` or `count`; the program's Distance and
/// Perimeter are `length` and `polylength`.
pub fn takeoff_json(listing: &Listing, source: &Source<'_>) -> String {
    let all = items(listing);
    let json_items = all
        .iter()
        .map(|i| JsonItem {
            id: i.id.clone(),
            page: i.page.saturating_add(1),
            page_label: source.page_labels.get(i.page).filter(|l| !l.is_empty()).cloned(),
            kind: i.kind.name(),
            subject: i.subject.clone(),
            comment: i.comment.clone(),
            length_in: num(i.length_in),
            area_sq_in: num(i.area_sq_in),
            perimeter_in: num(i.perimeter_in),
            count: i.count,
            display: i.display.clone(),
            scale: i.scale.clone(),
            points: i.points.iter().copied().map(Num).collect(),
            author: i.author.clone(),
            modified: i.modified.clone(),
        })
        .collect();
    let nonzero = |v: Option<f64>| v.filter(|v| *v != 0.0).map(Num);
    let json_totals = totals(listing, None)
        .into_iter()
        .map(|t| JsonTotal {
            subject: if t.subject.is_empty() { t.kind.default_subject().into() } else { t.subject.clone() },
            kind: t.kind.name(),
            items: t.items,
            length_in: nonzero(t.length_in),
            area_sq_in: nonzero(t.area_sq_in),
            perimeter_in: nonzero(t.perimeter_in),
            count: t.count.filter(|c| *c != 0),
        })
        .collect();
    let doc = JsonTakeoff {
        format: "jdpdf-takeoff",
        version: 1,
        file: source.file,
        exported: source.exported,
        units: "inches",
        items: json_items,
        totals: json_totals,
    };
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut out, formatter);
    if doc.serialize(&mut ser).is_err() {
        return String::new();
    }
    String::from_utf8(out).unwrap_or_default()
}

const CSV_HEAD: &str = "Page,Index,Type,Value,Unit,Label,Author,Scale,Subject,Display,Length (in),Area (sq in),Perimeter (in),Count\r\n";

/// The saved measurements as spreadsheet-safe CSV, as [`csv_items`].
pub fn csv(measurements: &[Measurement]) -> String {
    csv_items(&measurements.iter().map(measured).collect::<Vec<_>>())
}
/// The measurements and counts as spreadsheet-safe CSV, one row each: `Page`, `Index`, `Type`
/// (distance, perimeter, area or count), `Value` and `Unit` in the scale's own unit (`ea` for a
/// count), `Label`, `Author`, `Scale`, `Subject`, `Display` (`12'-3 5/16"`, `50.00 sq ft`, `3`),
/// then the real `Length (in)`, `Area (sq in)`, `Perimeter (in)` and `Count`.
pub fn csv_listing(listing: &Listing) -> String {
    csv_items(&items(listing))
}
fn csv_items(rows: &[Item]) -> String {
    // Prefix spreadsheet formula triggers; quoting alone does not prevent evaluation.
    let field = |s: &str| {
        let prefix = if s.trim_start().starts_with(['=', '+', '-', '@']) || s.starts_with(['\t', '\r']) { "'" } else { "" };
        format!("\"{prefix}{}\"", s.replace('"', "\"\""))
    };
    let cell = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
    let mut out = CSV_HEAD.to_string();
    for i in rows {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{}\r\n",
            i.page.saturating_add(1),
            i.index.saturating_add(1),
            i.csv_type,
            i.value,
            field(&i.unit),
            field(&i.label),
            field(&i.author),
            field(&i.scale_label),
            field(&i.subject),
            field(&i.display),
            cell(i.length_in),
            cell(i.area_sq_in),
            cell(i.perimeter_in),
            i.count.map(|c| c.to_string()).unwrap_or_default(),
        ));
    }
    out
}
