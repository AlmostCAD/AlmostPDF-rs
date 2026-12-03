//! Measure objects: page-space clicks, live readings and persistent drawing scales.
use crate::{LeftPanel, PdfCraftApp, QuickTool, comments::PageMap};
use craft::behavior::{CancelReason, ColumnKey, ColumnWidth, Cursor, CursorIcon, DisplayOrder, ItemSource, Selection, geometry::turn_to_45, kurbo};
use craft::host::{
    Host, PickRequest, Picked, Wake, WriteIntent,
    queue::{JobQueue, Priority, QueueOptions},
};
use craft::theme::variant::Tone;
use craft::ui::{
    buttons::Button,
    canvas::{CanvasTool, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer},
    choice::{Checkbox, Segmented},
    contract::{Bind, CollectionEvent, ColumnSpec, Entry, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _},
    form::{Field, SliderField},
    list::{List, ListRow},
    notices::Notice,
    pickers::Select,
    primitives::{Draw, PaintShape, StrokeWidth, TextRun, glyph},
    runtime::env::UnitKind,
    table::Table,
    text::{NumberField, TextField},
};
use pdfcraft_engine::classic::{NewClassic, NewKind};
use pdfcraft_engine::{
    Document, Edit,
    measure::{
        self, Kind, NewMeasurement, PageUnit, Point, Reading, Scale,
        count::{self, NewCountMarks, Symbol},
        takeoff::{ItemType, Total},
    },
};
// PLAN: assumed `pdfcraft_render::DocInfo` as the type of `Document::info` (pdf-canvas-w9 passes `cx.info`)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Distance,
    Perimeter,
    Area,
    /// Count marks: every click drops one.
    Count,
    Calibrate,
    /// Cloud+: click round what it marks (close on the first point, Enter or double-click), then click where its
    /// words go.
    CloudPlus,
    /// A revision delta: every click drops one with the panel's revision number.
    Delta,
    /// A shop symbol: every click drops the panel's symbol, at its real size on a page with a scale.
    Symbol,
    /// A dimension, as the classic AlmostPDF draws one: click the two points, then where the dimension line goes; it
    /// shows the length between them at the page's scale.
    Dimension,
}
impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Self::Distance => "distance",
            Self::Perimeter => "perimeter",
            Self::Area => "area",
            Self::Count => "count",
            Self::Calibrate => "calibrate",
            Self::CloudPlus => "cloudplus",
            Self::Delta => "delta",
            Self::Symbol => "symbol",
            Self::Dimension => "dimension",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "distance" => Some(Self::Distance),
            "perimeter" => Some(Self::Perimeter),
            "area" => Some(Self::Area),
            "count" => Some(Self::Count),
            "calibrate" => Some(Self::Calibrate),
            "cloudplus" => Some(Self::CloudPlus),
            "delta" => Some(Self::Delta),
            "symbol" => Some(Self::Symbol),
            "dimension" => Some(Self::Dimension),
            _ => None,
        }
    }
    /// A tool of the shop markups (drawn as the classic AlmostPDF draws them), not a measurement.
    fn marks(self) -> bool {
        matches!(self, Self::CloudPlus | Self::Delta | Self::Symbol | Self::Dimension)
    }
    fn kind(self) -> Kind {
        match self {
            Self::Area => Kind::Area,
            Self::Perimeter => Kind::Perimeter,
            _ => Kind::Distance,
        }
    }
}
/// The snapping geometry of one page read by a queued job: (page, edit generation, geometry or why not).
type PathsRead = (usize, u64, Result<measure::snap::Geometry, String>);

pub struct MeasureView {
    pub points: Vec<Point>,
    pub page: Option<usize>,
    pub tool: Option<Tool>,
    pub reading: Option<Reading>,
    pub scale: Option<Scale>,
    pub error: Option<String>,
    pub snaps: measure::snap::SnapOptions,
    pub snap_enabled: bool,
    pub sensitivity: f64,
    /// The page side of the drawing scale, in its page unit ([`page_unit_of`]).
    pub drawing_points: f64,
    pub real_distance: f64,
    pub unit: String,
    /// The unit picked for the page side of the scale; `None` follows `unit`.
    pub page_unit: Option<PageUnit>,
    /// The drawing scale field, as typed: `1/4" = 1'-0"`, `1:50`, `Full size`.
    pub ratio_text: String,
    /// Lengths show in feet and inches (the shop's scales) rather than in one decimal `unit`; the
    /// scale is then the page length (inches of paper) and the typed `real_text`.
    pub ftin: bool,
    /// The fraction of an inch (2 to 64) feet-and-inches lengths are written to.
    pub denominator: u32,
    /// The real distance as typed, in feet and inches, while `ftin`.
    pub real_text: String,
    /// The scale was found by calibrating, not picked or typed.
    pub calibrated: bool,
    /// Which pages Apply scale gives the scale to.
    pub scope: Scope,
    /// The pages of [`Scope::Range`], as typed: "1-5, 8".
    pub range_text: String,
    /// The "1:N" field was edited and not yet applied.
    ratio_dirty: bool,
    pub precision: u8,
    pub name: String,
    pub whole_page: bool,
    /// Apply scale re-measures the measurements already there at the new scale (otherwise each keeps its own).
    pub rescale: bool,
    pub rect: [f64; 4],
    pub label: String,
    seeded_page: Option<usize>,
    /// Snapping geometry (or why it failed) per (page, edit generation): extraction is not
    /// repeated on every hover frame.
    paths: Option<PathsRead>,
    /// The queue that reads snapping geometry away from the window: a heavy drawing takes
    /// seconds, which would freeze it. The tool builds it from the host on first use.
    reads: Option<JobQueue<(), PathsRead>>,
    /// The (page, edit generation) whose snapping geometry `reads` is reading.
    pending_read: Option<(usize, u64)>,
    /// What the next measurement and the next count are totalled as (`24x12 SA`, `SD-1`).
    pub subject: String,
    pub count_symbol: Symbol,
    /// Index into [`COUNT_COLORS`].
    pub count_color: usize,
    /// Width of a count mark, in points.
    pub count_size: f64,
    /// The count in progress: its page, its last mark and the look and subject it was started with.
    count_last: Option<(usize, Point, String)>,
    /// Marks in the count in progress.
    pub count_n: usize,
    /// The totals table adds up all pages rather than the page shown.
    pub totals_all: bool,
    /// The totals for (edit generation, all pages, page).
    totals: Option<((u64, bool, usize), Vec<Total>)>,
    /// Saved measurements per edit generation, for the panel.
    listing: Option<(u64, Result<measure::Listing, String>)>,
    /// Cloud+'s words, the revision number of a delta and the symbol placed.
    pub cloud_text: String,
    pub delta_text: String,
    pub symbol_id: String,
    /// The Cloud+ in progress is closed: the next click places its words.
    pub cloud_closed: bool,
}
impl Default for MeasureView {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            page: None,
            tool: None,
            reading: None,
            scale: None,
            error: None,
            snaps: Default::default(),
            snap_enabled: true,
            sensitivity: 6.0,
            drawing_points: 1.0,
            real_distance: 1.0,
            unit: "in".into(),
            page_unit: None,
            ratio_text: String::new(),
            ftin: false,
            denominator: measure::shop::DEFAULT_DENOMINATOR,
            real_text: "1'-0\"".into(),
            calibrated: false,
            scope: Scope::Page,
            range_text: String::new(),
            ratio_dirty: false,
            precision: 2,
            name: "Drawing scale".into(),
            whole_page: true,
            rescale: false,
            rect: [0.0, 0.0, 100.0, 100.0],
            label: String::new(),
            seeded_page: None,
            paths: None,
            reads: None,
            pending_read: None,
            subject: String::new(),
            count_symbol: Symbol::Circle,
            count_color: 0,
            count_size: count::DEFAULT_SIZE,
            count_last: None,
            count_n: 0,
            totals_all: true,
            totals: None,
            listing: None,
            cloud_text: String::new(),
            delta_text: "1".into(),
            symbol_id: pdfcraft_engine::classic::symbols().first().map(|s| s.id.clone()).unwrap_or_default(),
            cloud_closed: false,
        }
    }
}
/// The unit of the page side of a drawing scale: the one picked, else the real-world unit when it
/// is pt, in, mm or cm (a plan at 1:50 in millimetres is 1 mm = 50 mm), else the display unit.
pub(crate) fn page_unit_of(picked: Option<PageUnit>, unit: &str, display: crate::units::Unit) -> PageUnit {
    picked.or_else(|| PageUnit::from_label(unit)).or_else(|| PageUnit::from_label(display.label())).unwrap_or(PageUnit::Pt)
}
/// The pages Apply scale gives the scale to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The page being viewed.
    #[default]
    Page,
    /// Every page.
    All,
    /// The pages typed in `range_text`.
    Range,
}
/// A scale picked from the list or typed, which applies at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Chosen {
    /// 1:N, shown in metres.
    Ratio(f64),
    /// `paper_in` of paper stand for `real_in` of the real thing, shown in feet and inches.
    Shop { paper_in: f64, real_in: f64 },
    /// The scale fields as they are (the precision changed).
    Fields,
}
/// The scale typed: `1/4" = 1'-0"`, `1" = 20'`, `Full size`, `1:50`, or a bare ratio such as `1/200`.
/// `None` for anything else, including "not to scale".
pub(crate) fn parse_scale(text: &str) -> Option<Chosen> {
    use measure::shop::ScaleText;
    match measure::shop::parse_scale_text(text) {
        Some(ScaleText::Ratio { real_in, metric: true, .. }) => RATIO_RANGE.contains(&real_in).then_some(Chosen::Ratio(real_in)),
        Some(ScaleText::Ratio { paper_in, real_in, metric: false }) => Some(Chosen::Shop { paper_in, real_in }),
        Some(ScaleText::NotToScale) => None,
        None => parse_ratio(text).map(Chosen::Ratio),
    }
}
/// "1:200", "1/200", "1 : 200" or a bare "200" (a comma works as the decimal mark), as the N of 1:N.
/// `None` for anything else, for zero, negative or absurd values.
pub(crate) fn parse_ratio(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let n = match text.split_once([':', '/']) {
        Some((one, n)) => n.trim().parse::<f64>().ok()? / one.trim().parse::<f64>().ok()?,
        None => text.parse::<f64>().ok()?,
    };
    RATIO_RANGE.contains(&n).then_some(n)
}
/// The N of 1:N this panel accepts. The lower bound keeps the real distance (N / 1000 m) within the
/// minimum of its field.
const RATIO_RANGE: std::ops::RangeInclusive<f64> = 1e-3..=1e9;
/// "1:200", or "1:2.5" for a ratio that isn't a whole number: the number as it is, so the field shows exactly what applies.
pub(crate) fn format_ratio(n: f64) -> String {
    format!("1:{n}")
}
/// The N of 1:N the scale fields stand for, when they are a plain drawing scale (real distance in m or mm).
fn ratio_of_fields(state: &MeasureView, display: crate::units::Unit) -> Option<f64> {
    let real_mm = match state.unit.trim() {
        "m" => state.real_distance * 1000.0,
        "mm" => state.real_distance,
        _ => return None,
    };
    let paper_mm = state.drawing_points * page_unit_of(state.page_unit, &state.unit, display).points() * 25.4 / 72.0;
    let n = real_mm / paper_mm;
    // Float noise from the unit conversions is rounded away; anything that isn't a clean ratio isn't one.
    let clean = (n * 1e6).round() / 1e6;
    (RATIO_RANGE.contains(&clean) && (clean - n).abs() <= 1e-9 * n).then_some(clean)
}
/// Make the "1:N" field and the common scale picked in its list say what the scale fields now hold: the ratio, or nothing.
fn sync_ratio_text(state: &mut MeasureView, display: crate::units::Unit) {
    state.ratio_text = if state.ftin { ftin_text(state, display) } else { ratio_of_fields(state, display).map(format_ratio).unwrap_or_default() };
    state.ratio_dirty = false;
}
/// What the scale fields hold, to notice a hand edit.
fn scale_fields(state: &MeasureView) -> (f64, f64, String, Option<PageUnit>, String) {
    (state.drawing_points, state.real_distance, state.unit.clone(), state.page_unit, state.real_text.clone())
}
/// The inches of paper the page length field holds.
fn paper_inches(state: &MeasureView, display: crate::units::Unit) -> f64 {
    state.drawing_points * page_unit_of(state.page_unit, &state.unit, display).points() / 72.0
}
/// The real distance as typed (feet and inches, a bare number being feet), in inches.
fn real_inches(state: &MeasureView) -> Option<f64> {
    measure::shop::parse_length(&state.real_text, measure::shop::DefaultUnit::Feet).filter(|v| v.is_finite() && *v > 0.0)
}
/// What a feet-and-inches scale is called: the listed scale it equals, else "Calibrated: …" or the two lengths.
fn shop_label(paper_in: f64, real_in: f64, calibrated: bool) -> String {
    measure::shop::preset_label(paper_in, real_in, false).unwrap_or_else(|| {
        if calibrated { measure::shop::calibrated_label(paper_in, real_in) } else { measure::shop::scale_label(paper_in, real_in, false) }
    })
}
/// The label of the feet-and-inches scale the fields hold, or nothing when they are not one.
fn ftin_text(state: &MeasureView, display: crate::units::Unit) -> String {
    let paper = paper_inches(state, display);
    match real_inches(state) {
        Some(real) if paper > 0.0 => shop_label(paper, real, state.calibrated),
        _ => String::new(),
    }
}
/// Fill the scale fields for `paper_in` of paper = `real_in` of the real thing, shown in feet and
/// inches. Returns `false`, changing nothing, when either is not a usable length.
pub(crate) fn set_shop(state: &mut MeasureView, paper_in: f64, real_in: f64) -> bool {
    let usable = |v: f64| v.is_finite() && (1e-6..=1e9).contains(&v);
    if !usable(paper_in) || !usable(real_in) {
        return false;
    }
    state.ftin = true;
    state.calibrated = false;
    state.unit = "ft".into();
    state.page_unit = Some(PageUnit::In);
    state.drawing_points = paper_in;
    state.real_text = measure::shop::format_feet_inches(real_in, 64);
    state.ratio_text = shop_label(paper_in, real_in, false);
    true
}
/// Apply a picked or typed scale to the fields. Whether it was usable.
fn fill_from(state: &mut MeasureView, chosen: Chosen) -> bool {
    match chosen {
        Chosen::Ratio(n) => set_ratio(state, n),
        Chosen::Shop { paper_in, real_in } => set_shop(state, paper_in, real_in),
        Chosen::Fields => true,
    }
}
/// Show lengths in feet and inches (`true`) or in one decimal unit, keeping the scale the fields hold.
fn show_in_feet_inches(state: &mut MeasureView, on: bool) {
    if on == state.ftin {
        return;
    }
    if on {
        // The real distance in its unit, as text a length parser reads.
        if let Some(real) = measure::shop::parse_length(&format!("{} {}", state.real_distance, state.unit.trim()), measure::shop::DefaultUnit::Inches)
        {
            state.real_text = measure::shop::format_feet_inches(real, 64);
        }
    } else if let Some(real) = real_inches(state) {
        state.unit = "ft".into();
        state.real_distance = (real / 12.0).clamp(0.000001, 1e9);
        state.precision = 2;
    }
    state.ftin = on;
}
/// The scale the fields hold, for a page whose display point runs from user-space `a` to `b`.
fn build_scale(state: &MeasureView, display: crate::units::Unit, a: Point, b: Point) -> Result<Scale, String> {
    if state.ftin {
        let paper_in = paper_inches(state, display);
        let real_in = real_inches(state).ok_or_else(|| tl!("Enter the real distance in feet and inches, such as 12'-0\".").to_string())?;
        let mut scale = Scale::architectural(a, b, paper_in, real_in, state.denominator).map_err(|e| e.to_string())?;
        if state.calibrated && measure::shop::preset_label(paper_in, real_in, false).is_none() {
            scale.ratio = measure::shop::calibrated_label(paper_in, real_in);
        }
        return Ok(scale);
    }
    let page_unit = page_unit_of(state.page_unit, &state.unit, display);
    let mut scale =
        Scale::ratio(a, b, state.drawing_points, page_unit, state.real_distance, &state.unit, state.precision).map_err(|e| e.to_string())?;
    // A plan in metres at 1:N is labelled as one.
    if state.unit.trim() == "m"
        && let Some(n) = ratio_of_fields(state, display)
    {
        scale.ratio = measure::shop::ratio_label(n);
    }
    Ok(scale)
}
/// The edit that gives `page` the scale in the fields, over the whole page or the typed rectangle.
fn scale_edit(doc: &Document, state: &MeasureView, display: crate::units::Unit, page: usize, whole: bool) -> Result<Edit, String> {
    let info = doc.info.pages.get(page).cloned().ok_or_else(|| tl!("This page doesn't exist.").to_string())?;
    let a = doc.measurement_to_user(page, [0.0, 0.0])?;
    let b = doc.measurement_to_user(page, [1.0, 0.0])?;
    let scale = build_scale(state, display, a, b)?;
    let [x, y, w, h] = if whole { [0.0, 0.0, f64::from(info.width), f64::from(info.height)] } else { state.rect };
    let p = info.view_to_user(x as f32, y as f32);
    let q = info.view_to_user((x + w) as f32, (y + h) as f32);
    Ok(Edit::SetMeasurementScale {
        page,
        bbox: [f64::from(p[0].min(q[0])), f64::from(p[1].min(q[1])), f64::from(p[0].max(q[0])), f64::from(p[1].max(q[1]))],
        name: state.name.clone(),
        scale,
    })
}
/// Fill the scale fields for 1:N: 1 mm on the page is N mm, shown in metres. Returns `false`, changing nothing, when `n` is not a usable ratio.
pub(crate) fn set_ratio(state: &mut MeasureView, n: f64) -> bool {
    if !RATIO_RANGE.contains(&n) {
        return false;
    }
    state.ftin = false;
    state.calibrated = false;
    state.unit = "m".into();
    state.page_unit = Some(PageUnit::Mm);
    state.drawing_points = 1.0;
    state.real_distance = n / 1000.0;
    state.ratio_text = format_ratio(n);
    true
}
impl MeasureView {
    pub fn cancel(&mut self) {
        self.points.clear();
        self.page = None;
        self.reading = None;
        self.scale = None;
        self.cloud_closed = false;
        self.finish_count();
    }
    /// Ends the count in progress: the next click starts a new one.
    pub fn finish_count(&mut self) {
        self.count_last = None;
        self.count_n = 0;
    }
}
/// The colours a count can take, by name.
pub(crate) const COUNT_COLORS: [(&str, [f64; 3]); 6] = [
    ("Magenta", count::DEFAULT_COLOR),
    ("Blue", [0.122, 0.435, 0.71]),
    ("Green", [0.122, 0.541, 0.231]),
    ("Orange", [0.941, 0.541, 0.141]),
    ("Purple", [0.357, 0.247, 0.659]),
    ("Red", [0.878, 0.125, 0.106]),
];
/// Snaps `point` to the page's drawn geometry (endpoints, midpoints, intersections, paths),
/// recording in `state` why it couldn't when the content is too complex or unreadable.
fn snap_to_content(
    state: &mut MeasureView,
    doc: &Document,
    page: usize,
    view_xy: [f32; 2],
    pixels_per_unit: f32,
    point: Point,
) -> Option<(Point, measure::snap::SnapKind)> {
    let reading = tl!("Reading the drawing for snapping…");
    if !load_paths(state, doc, page) {
        state.error = Some(reading.into());
        return None;
    }
    if state.error.as_deref() == Some(reading) {
        state.error = None;
    }
    if let Some((_, _, Err(e))) = &state.paths {
        state.error = Some(e.clone());
    }
    if let Some((_, _, Ok(paths))) = &state.paths {
        if paths.truncated {
            state.error = Some(tl!("This drawing exceeds the snapping limit; only the first paths are used.").into());
        } else if paths.unreadable > 0 {
            state.error = Some(tl!("Some page content couldn't be read; snapping uses the rest.").into());
        }
        let tolerance = doc
            .measurement_to_user(page, [f64::from(view_xy[0]) + state.sensitivity / f64::from(pixels_per_unit), f64::from(view_xy[1])])
            .map(|p| measure::distance(point, p))
            .unwrap_or(state.sensitivity / f64::from(pixels_per_unit));
        if state.snaps.intersections && paths.intersection_limited(point, tolerance) {
            state.error = Some(tl!("This area has too many overlapping paths; intersection snapping is limited.").into());
        }
        if let Ok(Some(hit)) = paths.snap(point, tolerance, state.snaps) {
            return Some((hit.point, hit.kind));
        }
    }
    None
}

/// A file smaller than this may have its snapping geometry read on the spot.
const SNAP_SMALL_FILE: usize = 8 * 1024 * 1024;

/// Whether the snapping geometry of `page` as it is now is at hand, starting (on the queue) or
/// collecting the read when it isn't.
fn load_paths(state: &mut MeasureView, doc: &Document, page: usize) -> bool {
    let generation = doc.edit_generation();
    let current = |p: usize, g: u64| p == page && g == generation;
    if state.paths.as_ref().is_some_and(|(p, g, _)| current(*p, *g)) {
        return true;
    }
    // One read at a time, each being a whole page: one of another page or edit is let finish, and
    // its answer dropped.
    if state.pending_read.is_some() {
        let Some(done) = state.reads.as_ref().and_then(|queue| queue.try_recv()) else { return false };
        let (read_page, read_generation, answer) = done.result;
        state.pending_read = None;
        if current(read_page, read_generation) {
            state.paths = Some((read_page, read_generation, answer));
            return true;
        }
    }
    start_read(state, doc, page, generation)
}

/// What the window itself reads of `page`: a small file's page, if it is within what a frame can
/// afford. A small file can still hold millions of segments.
fn read_on_the_spot(doc: &Document, page: usize) -> Option<Result<measure::snap::Geometry, String>> {
    if doc.bytes.len() >= SNAP_SMALL_FILE {
        return None;
    }
    let read = doc.measurement_paths_within(page, measure::snap::Limits::WITHIN_A_FRAME);
    (!read.as_ref().is_ok_and(|g| g.truncated)).then_some(read)
}

/// Read `page`'s geometry, on the queue unless it is little. Whether it is at hand already.
fn start_read(state: &mut MeasureView, doc: &Document, page: usize, generation: u64) -> bool {
    if let Some(read) = read_on_the_spot(doc, page) {
        state.paths = Some((page, generation, read));
        return true;
    }
    let Some(queue) = state.reads.as_ref() else {
        state.paths = Some((page, generation, Err("the snapping read has no queue".into())));
        return true;
    };
    let job = doc.measurement_paths_job(page);
    queue.submit((), Priority::VISIBLE, move |_cancel| {
        // The queue delivers nothing for a panicked job, so the guard reports the stop.
        let read = pdfcraft_engine::guard(job).unwrap_or_else(|_| Err("the snapping read stopped unexpectedly".into()));
        (page, generation, read)
    });
    // Without lanes (the web) the owner runs the job.
    #[cfg(target_arch = "wasm32")]
    queue.run_inline(1);
    state.pending_read = Some((page, generation));
    false
}

/// Whether a click may place a point: with snapping on, not while the drawing is being read, as
/// the point would land unsnapped.
fn takes_clicks(state: &MeasureView) -> bool {
    !state.snap_enabled || state.pending_read.is_none()
}

/// The Measure tools on a page: a click places a vertex, Enter or a double click finishes a
/// perimeter or area, Shift turns the next vertex onto a 45-degree ray.
pub(crate) struct MeasureTool<'a> {
    view: &'a mut MeasureView,
    doc: &'a Document,
    pages: &'a PageMap<'a>,
    tool: Tool,
    units: crate::units::Unit,
    author: String,
    /// The pointer's page, point (user space) and snap kind of the last hover or press.
    hover: Option<(usize, Point, Option<measure::snap::SnapKind>)>,
    edit: Option<Edit>,
}

impl<'a> MeasureTool<'a> {
    /// The tool for `tool` over `view`. A different tool than the last drops the measurement in
    /// progress. `host` and `wake` build the snapping read queue on first use.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        view: &'a mut MeasureView,
        doc: &'a Document,
        pages: &'a PageMap<'a>,
        tool: Tool,
        units: crate::units::Unit,
        author: &str,
        host: &Host,
        wake: Wake,
    ) -> Self {
        if view.tool != Some(tool) {
            view.cancel();
            view.tool = Some(tool);
        }
        view.reads
            .get_or_insert_with(|| JobQueue::new(host.jobs_shared().clone(), wake, QueueOptions { name: "measure-snap", ..QueueOptions::default() }));
        Self { view, doc, pages, tool, units, author: author.into(), hover: None, edit: None }
    }

    /// The measurement the tool finished this pass, for the page body to apply.
    pub(crate) fn take_edit(&mut self) -> Option<Edit> {
        self.edit.take()
    }

    /// The page, user-space point and snap kind under `pos`, snapped to the drawing and turned
    /// onto a 45-degree ray from the last vertex while Shift is held.
    fn locate(&mut self, pos: egui::Pos2, cx: &ToolContext<'_>) -> Option<(usize, Point, Option<measure::snap::SnapKind>)> {
        let space = cx.space()?;
        let screen = kurbo::Point::new(f64::from(pos.x), f64::from(pos.y));
        let page = self.pages.page_at(screen)?;
        let displayed = self.pages.to_page(page, screen)?;
        let mut point = self.pages.to_user(page, displayed);
        let mut snap = None;
        if self.view.snap_enabled {
            let [vx, vy] = self.doc.measurement_to_view(page, point).ok()?;
            if let Some((snapped, kind)) =
                snap_to_content(self.view, self.doc, page, [vx as f32, vy as f32], (space.view.zoom as f32).max(1e-6), point)
            {
                point = snapped;
                snap = Some(kind);
            }
        }
        if cx.mods.shift
            && self.view.page == Some(page)
            && let Some(last) = self.view.points.last()
        {
            let turned = turn_to_45(kurbo::Point::new(last[0], last[1]), kurbo::Point::new(point[0], point[1]));
            point = [turned.x, turned.y];
        }
        Some((page, point, snap))
    }

    /// The vertices placed, and the pointer's point as the next one when `with_hover`.
    fn vertices(&self, with_hover: bool) -> Vec<Point> {
        let mut points = self.view.points.clone();
        if with_hover
            && let Some((page, p, _)) = self.hover
            && self.view.page == Some(page)
            && points.last().is_none_or(|last| measure::distance(*last, p) > 1e-6)
        {
            points.push(p);
        }
        points
    }

    /// The live reading of the vertices with the pointer's point as the next one.
    fn refresh_reading(&mut self) {
        if self.tool.marks() || self.view.page.is_none() || self.view.points.is_empty() {
            return;
        }
        let points = self.vertices(true);
        if let Some(scale) = &self.view.scale {
            match measure::reading(self.tool.kind(), &points, scale) {
                Ok(reading) => self.view.reading = Some(reading),
                Err(e) => self.view.error = Some(e.to_string()),
            }
        }
    }

    /// A click of the Count tool: a mark that continues the count in progress on this page, or the
    /// first of a new count. Each click is one edit, so one undo step.
    fn count_click(&mut self, page: usize, point: Point) {
        let v = &mut *self.view;
        let key = format!("{}|{}|{}|{}", v.subject.trim(), v.count_symbol.name(), v.count_size, v.count_color);
        let after = v.count_last.as_ref().filter(|(p, _, k)| *p == page && *k == key).map(|(_, last, _)| *last);
        v.count_n = if after.is_some() { v.count_n.saturating_add(1) } else { 1 };
        v.count_last = Some((page, point, key));
        let color = COUNT_COLORS.get(v.count_color).map_or(count::DEFAULT_COLOR, |c| c.1);
        self.edit = Some(Edit::AddCountMarks(NewCountMarks {
            page,
            points: vec![point],
            after,
            subject: v.subject.trim().into(),
            symbol: v.count_symbol,
            color,
            size: v.count_size,
            author: self.author.clone(),
        }));
    }

    fn finish(&mut self, page: usize) {
        finish(self.view, &mut self.edit, self.doc, page, self.tool, &self.author, self.units);
    }

    /// A box `size` (width, height as displayed, points) centred at user-space `at` on `page`, in user space.
    fn box_at(&self, page: usize, at: Point, size: [f64; 2]) -> [f64; 4] {
        let turned = self.doc.info.pages.get(page).is_some_and(|p| p.rotation % 180 == 90);
        let [w, h] = if turned { [size[1], size[0]] } else { size };
        [at[0] - w / 2.0, at[1] - h / 2.0, at[0] + w / 2.0, at[1] + h / 2.0]
    }

    /// A click of the Delta or Symbol tool: one delta or symbol there, one undo step.
    fn drop_mark(&mut self, page: usize, at: Point) {
        let kind = if self.tool == Tool::Delta {
            let text = self.view.delta_text.trim().to_owned();
            if text.is_empty() {
                self.view.error = Some(tl!("Type the revision number in the panel first.").into());
                return;
            }
            NewKind::Delta { rect: self.box_at(page, at, [23.0, 20.0]), text }
        } else {
            let Some(def) = pdfcraft_engine::classic::symbol(&self.view.symbol_id) else {
                self.view.error = Some(tl!("Pick a symbol in the panel first.").into());
                return;
            };
            // its real size at the scale where it goes, on a page with one; else its paper size
            let per = self.doc.page_scale_at(page, at).ok().flatten().as_ref().and_then(measure::zones::inches_per_point);
            NewKind::Symbol { rect: self.box_at(page, at, def.size_on_page(per)), id: def.id.clone(), text: None }
        };
        self.view.error = None;
        self.edit = Some(Edit::AddClassicMarkup(NewClassic { page, kind, color: None, fill: None, width: None, author: self.author.clone() }));
    }

    /// A click of the Dimension tool: its first point, its second, then where its line goes (one undo step).
    fn dimension_click(&mut self, page: usize, at: Point) {
        if self.view.page != Some(page) {
            self.view.cancel();
            self.view.page = Some(page);
        }
        let [a, b] = match self.view.points.as_slice() {
            [a, b] => [*a, *b],
            _ => {
                if self.view.points.last().is_none_or(|last| measure::distance(*last, at) > 1e-6) {
                    self.view.points.push(at);
                }
                self.view.error = None;
                return;
            }
        };
        let l = measure::distance(a, b);
        if l < 1.0 {
            self.view.cancel();
            self.view.error = Some(tl!("A dimension needs two points apart.").into());
            return;
        }
        // where the line goes: its distance to the left of a-b; its length at the scale where it starts
        let offset = ((at[0] - a[0]) * -(b[1] - a[1]) + (at[1] - a[1]) * (b[0] - a[0])) / l;
        let scale = self.doc.page_scale_at(page, a).ok().flatten().as_ref().and_then(measure::zones::classic_scale);
        self.view.cancel();
        self.edit = Some(Edit::AddClassicMarkup(NewClassic {
            page,
            kind: NewKind::Dimension { from: a, to: b, offset, scale },
            color: None,
            fill: None,
            width: None,
            author: self.author.clone(),
        }));
    }

    /// The click that places a closed Cloud+'s words: the text box centred there, sized to the words.
    fn place_cloud_text(&mut self, page: usize, at: Point) {
        let text = self.view.cloud_text.trim().to_owned();
        if text.is_empty() {
            self.view.error = Some(tl!("Type the Cloud+ words in the panel first.").into());
            return;
        }
        let longest = text.lines().map(|l| pdfcraft_engine::annot_text::text_width(l, 12.0)).fold(0.0, f64::max);
        let w = (longest + 12.0).clamp(72.0, 288.0);
        let lines = pdfcraft_engine::annot_text::wrap(&text, 12.0, w - 7.0).len().max(1);
        let size = [w, lines as f64 * 14.4 + 8.0];
        let text_box = self.box_at(page, at, size);
        let points = std::mem::take(&mut self.view.points);
        self.view.cancel();
        self.edit = Some(Edit::AddClassicMarkup(NewClassic {
            page,
            kind: NewKind::CloudPlus { points, text_box, text, font_size: 12.0 },
            color: None,
            fill: None,
            width: None,
            author: self.author.clone(),
        }));
    }
}

impl MeasureTool<'_> {
    /// The Count tool's pointer: the snap it would take and how many marks the count has.
    fn paint_count(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        let (Some(style), Some((page, point, snap))) = (cx.style(), self.hover) else { return };
        let Some(at) = self.pages.to_screen(page, self.pages.to_doc(page, point)) else { return };
        let accent = style.color(style.tokens.color.accent.solid);
        let good = style.color(style.tokens.color.status.good.solid);
        if snap.is_some() {
            draw.stroke(&PaintShape::Circle(at, cx.slop), StrokeWidth::Thin, good);
        }
        draw.fill(&glyph::dot(at, draw.width(StrokeWidth::Heavy)), accent);
        let rect = egui::Rect::from_min_size(at + egui::vec2(cx.slop, cx.slop), egui::vec2((cx.rect.right() - at.x).max(0.0), cx.slop * 2.0));
        let text = crate::i18n::fmt(tl!("Count: {n}"), &[("n", &self.view.count_n.to_string())]);
        draw.text(rect, &TextRun::new(text).color(accent));
    }
}

impl CanvasTool for MeasureTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) -> ToolAction {
        if !self.doc.allows_annotation() {
            return ToolAction::Ignored;
        }
        let Some((page, point, snap)) = self.locate(pointer.pos, cx) else { return ToolAction::Done };
        self.hover = Some((page, point, snap));
        if !takes_clicks(self.view) {
            return ToolAction::Done;
        }
        if self.tool == Tool::Count {
            self.count_click(page, point);
            return ToolAction::Done;
        }
        if matches!(self.tool, Tool::Delta | Tool::Symbol) {
            self.drop_mark(page, point);
            return ToolAction::Done;
        }
        if self.tool == Tool::Dimension {
            self.dimension_click(page, point);
            return ToolAction::Done;
        }
        if self.tool == Tool::CloudPlus && self.view.cloud_closed {
            if self.view.page == Some(page) {
                self.place_cloud_text(page, point);
            }
            return ToolAction::Done;
        }
        if self.view.page != Some(page) {
            self.view.cancel();
            self.view.page = Some(page);
        }
        if self.view.points.is_empty() {
            match self.doc.measurement_scale_or(page, point, self.units.per_point(), self.units.label()) {
                Ok(scale) => {
                    self.view.scale = Some(scale);
                    self.view.error = None;
                }
                Err(e) => {
                    self.view.error = Some(e);
                    return ToolAction::Done;
                }
            }
        }
        // A press within the click distance of the first vertex closes an area.
        let closes = matches!(self.tool, Tool::Area | Tool::CloudPlus)
            && self.view.points.len() >= 3
            && self
                .view
                .points
                .first()
                .and_then(|first| self.pages.to_screen(page, self.pages.to_doc(page, *first)))
                .is_some_and(|first| first.distance(pointer.pos) <= cx.slop);
        let repeats = self.view.points.last().is_some_and(|last| measure::distance(*last, point) < 1e-6);
        if !closes && !repeats && self.view.points.len() < measure::MAX_POINTS {
            self.view.points.push(point);
        }
        let finishes = closes || matches!(self.tool, Tool::Distance | Tool::Calibrate) && self.view.points.len() == 2;
        if finishes || pointer.clicks == 2 && matches!(self.tool, Tool::Perimeter | Tool::Area | Tool::CloudPlus) && !self.view.points.is_empty() {
            self.finish(page);
        }
        self.refresh_reading();
        ToolAction::Done
    }

    fn drag(&mut self, _pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {}

    fn release(&mut self, _pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {}

    fn hover(&mut self, pointer: &ToolPointer, cx: &mut ToolContext<'_>) {
        self.hover = self.locate(pointer.pos, cx);
        self.refresh_reading();
    }

    fn cancel(&mut self, _reason: CancelReason, _cx: &mut ToolContext<'_>) {
        self.view.cancel();
        self.hover = None;
    }

    fn claims(&self) -> ToolClaims {
        // Backspace removes a vertex only while there is one; otherwise it stays the app's.
        if self.view.points.is_empty() { ToolClaims::NONE } else { ToolClaims::NONE.deletes() }
    }

    fn key(&mut self, key: &ToolKey, _cx: &mut ToolContext<'_>) -> bool {
        if self.tool == Tool::Count {
            return match key {
                ToolKey::Submit | ToolKey::Cancel => {
                    self.view.finish_count();
                    true
                }
                _ => false,
            };
        }
        match key {
            ToolKey::Submit => match self.view.page {
                Some(page) if matches!(self.tool, Tool::Perimeter | Tool::Area | Tool::CloudPlus) && !self.view.points.is_empty() => {
                    self.finish(page);
                    true
                }
                _ => false,
            },
            ToolKey::Delete { forward: false, .. } => {
                let popped = self.view.points.pop().is_some();
                self.refresh_reading();
                popped
            }
            ToolKey::Cancel => {
                self.view.cancel();
                self.hover = None;
                true
            }
            _ => false,
        }
    }

    fn paint(&self, draw: &Draw<'_>, cx: &ToolContext<'_>) {
        if self.tool == Tool::Count {
            return self.paint_count(draw, cx);
        }
        let (Some(style), Some(page)) = (cx.style(), self.view.page) else { return };
        if self.view.points.is_empty() {
            return;
        }
        let accent = style.color(style.tokens.color.accent.solid);
        let good = style.color(style.tokens.color.status.good.solid);
        let screen = |p: Point| self.pages.to_screen(page, self.pages.to_doc(page, p));
        let positions: Vec<egui::Pos2> = self.vertices(cx.pointer.is_some()).iter().filter_map(|&p| screen(p)).collect();
        draw.stroke(&PaintShape::Path(positions.clone()), StrokeWidth::Medium, accent);
        if matches!(self.tool, Tool::Area | Tool::CloudPlus)
            && let (Some(a), Some(b)) = (positions.first(), positions.last())
        {
            draw.stroke(&PaintShape::Path(vec![*b, *a]), StrokeWidth::Medium, accent);
        }
        let side = draw.width(StrokeWidth::Heavy);
        for &p in &positions {
            draw.fill(&glyph::dot(p, side), accent);
        }
        let Some((hover_page, hover_point, snap)) = self.hover.filter(|(p, ..)| *p == page) else { return };
        let _ = hover_page;
        let Some(at) = screen(hover_point) else { return };
        let label = |text: String, at: egui::Pos2, color| {
            let rect = egui::Rect::from_min_size(at, egui::vec2((cx.rect.right() - at.x).max(0.0), cx.slop * 2.0));
            draw.text(rect, &TextRun::new(text).color(color));
        };
        if let Some(kind) = snap {
            draw.stroke(&PaintShape::Circle(at, cx.slop), StrokeWidth::Thin, good);
            let name = tl!(match kind {
                measure::snap::SnapKind::Endpoint => "Endpoint",
                measure::snap::SnapKind::Midpoint => "Midpoint",
                measure::snap::SnapKind::Intersection => "Intersection",
                measure::snap::SnapKind::Path => "Path",
            });
            label(name.to_string(), at + egui::vec2(cx.slop, -cx.slop * 3.0), good);
        }
        if let Some(reading) = &self.view.reading {
            label(reading.label.clone(), at + egui::vec2(cx.slop, cx.slop), accent);
        }
    }

    fn cursor(&self, _cx: &ToolContext<'_>) -> Cursor {
        Cursor::System(CursorIcon::Crosshair)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Measure panel's Apply scale and Export commands")
    }
}

fn finish(state: &mut MeasureView, pending: &mut Option<Edit>, doc: &Document, page: usize, tool: Tool, author: &str, units: crate::units::Unit) {
    if tool == Tool::Calibrate {
        if let [a, b] = state.points.as_slice() {
            let a = doc.measurement_to_view(page, *a);
            let b = doc.measurement_to_view(page, *b);
            if let (Ok(a), Ok(b)) = (a, b) {
                state.drawing_points = measure::distance(a, b) / page_unit_of(state.page_unit, &state.unit, units).points();
                state.calibrated = true;
            }
        }
        state.cancel();
        return;
    }
    if tool == Tool::CloudPlus {
        // The cloud is closed: the next click places its words.
        if state.points.len() >= 3 {
            state.cloud_closed = true;
            state.error = None;
        } else {
            state.error = Some(crate::i18n::fmt(tl!("A Cloud+ needs at least {n} points round what it marks."), &[("n", "3")]));
        }
        return;
    }
    let minimum = if tool == Tool::Area { 3 } else { 2 };
    if state.points.len() < minimum {
        state.error = Some(crate::i18n::fmt(tl!("This measurement needs at least {n} points."), &[("n", &minimum.to_string())]));
        return;
    }
    if let Some(scale) = state.scale.clone() {
        *pending = Some(Edit::AddMeasurement(NewMeasurement {
            page,
            kind: tool.kind(),
            points: state.points.clone(),
            scale,
            style: measure::classic_style(tool.kind(), None),
            label: state.label.clone(),
            author: author.into(),
            subject: state.subject.trim().into(),
        }));
        state.cancel();
    }
}

/// The unit select's entry for a page unit.
fn unit_kind(unit: PageUnit) -> UnitKind {
    match unit {
        PageUnit::Pt => UnitKind::Points,
        PageUnit::In => UnitKind::Inches,
        PageUnit::Mm => UnitKind::Millimetres,
        PageUnit::Cm => UnitKind::Centimetres,
    }
}

/// The page unit a unit select entry stands for.
fn page_unit_of_kind(kind: UnitKind) -> Option<PageUnit> {
    PageUnit::ALL.into_iter().find(|u| unit_kind(*u) == kind)
}

/// The drawing scale fields: typed text, the list of the shop's scales, feet-and-inches or decimal
/// display, the precision, page length and real distance. A scale typed or picked, or a change of
/// display or precision, is returned to be applied at once.
fn scale_section(ui: &mut egui::Ui, state: &mut MeasureView, units: crate::units::Unit) -> Option<Chosen> {
    // A typed scale fills the fields below and applies at once, as does picking a common scale.
    let mut chosen: Option<Chosen> = None;
    let fields = scale_fields(state);
    let before = state.ratio_text.clone();
    let ratio_text = &mut state.ratio_text;
    let typed = Field::new(tl!("Drawing scale"))
        .id_salt("measure-ratio")
        .show(ui, |ui, _| TextField::new(tl!("Scale"), Bind::bound(ratio_text)).placeholder("1/4\" = 1'-0\"").submits().show(ui));
    state.ratio_dirty |= state.ratio_text != before;
    if typed.inner.as_ref().is_some_and(|t| t.submitted || t.response.lost_focus()) && std::mem::take(&mut state.ratio_dirty) {
        match parse_scale(&state.ratio_text) {
            Some(c) => chosen = Some(c),
            None => state.error = Some(tl!("Enter a scale such as 1/4\" = 1'-0\" or 1:50.").into()),
        }
    }
    // The shop's scales, grouped: architectural first.
    let mut presets: Vec<Entry<String>> = Vec::new();
    for group in measure::shop::GROUPS {
        presets.push(Entry::heading(match group.name {
            "Architectural" => tl!("Architectural"),
            "Engineering" => tl!("Engineering"),
            "Shop" => tl!("Shop"),
            _ => tl!("Metric"),
        }));
        for preset in group.presets {
            let label = group.label_of(preset);
            presets.push(Entry::new(label.clone(), label));
        }
    }
    let common = Field::new(tl!("Common scales"))
        .id_salt("measure-common")
        .show(ui, |ui, _| Select::new(tl!("Common scales"), Bind::given(state.ratio_text.clone()), &presets).show(ui));
    if let Some(text) = common.inner.as_ref().and_then(|c| c.value())
        && *text != state.ratio_text
        && let Some((group, preset)) = measure::shop::find_preset(text)
    {
        chosen = Some(if group.metric { Chosen::Ratio(preset.real_in) } else { Chosen::Shop { paper_in: preset.paper_in, real_in: preset.real_in } });
    }
    // Feet and inches to a fraction of an inch, or one decimal unit.
    let modes = [Entry::new(true, tl!("Feet and inches")), Entry::new(false, tl!("Decimal units"))];
    let mode = Field::new(tl!("Show lengths in"))
        .id_salt("measure-show-in")
        .show(ui, |ui, _| Select::new(tl!("Show lengths in"), Bind::given(state.ftin), &modes).show(ui));
    if let Some(on) = mode.inner.as_ref().and_then(|m| m.value()).copied()
        && on != state.ftin
    {
        show_in_feet_inches(state, on);
        chosen = Some(Chosen::Fields);
    }
    if state.ftin {
        let steps: Vec<Entry<u32>> = measure::shop::DENOMINATORS.iter().map(|&d| Entry::new(d, format!("1/{d}\""))).collect();
        let precision = Field::new(tl!("Precision"))
            .id_salt("measure-fraction")
            .show(ui, |ui, _| Select::new(tl!("Precision"), Bind::given(state.denominator), &steps).show(ui));
        if let Some(d) = precision.inner.as_ref().and_then(|p| p.value()).copied()
            && d != state.denominator
        {
            state.denominator = d;
            chosen = Some(Chosen::Fields);
        }
    }
    let page_unit = page_unit_of(state.page_unit, &state.unit, units);
    let unit_entries: Vec<Entry<UnitKind>> = PageUnit::ALL.iter().map(|&u| Entry::new(unit_kind(u), u.label())).collect();
    let mut drawing = Some(state.drawing_points);
    let mut picked_unit = unit_kind(page_unit);
    // The length and its unit on rows of their own: a row of both is wider than a narrow panel.
    Field::new(tl!("Page length")).id_salt("measure-page-length").show(ui, |ui, _| {
        NumberField::new(tl!("Page length"), Bind::bound(&mut drawing)).range(0.000001..=1e9).show(ui);
    });
    let unit = Field::new(tl!("Page unit"))
        .id_salt("measure-page-unit")
        .show(ui, |ui, _| Select::new(tl!("Page unit"), Bind::given(picked_unit), &unit_entries).show(ui));
    if let Some(picked) = unit.inner.as_ref().and_then(|c| c.value()).copied() {
        picked_unit = picked;
    }
    state.drawing_points = drawing.unwrap_or(state.drawing_points);
    if picked_unit != unit_kind(page_unit) {
        state.page_unit = page_unit_of_kind(picked_unit);
    }
    if state.ftin {
        // Feet and inches as the shop writes them; a bare number is feet.
        Field::new(tl!("Real distance")).id_salt("measure-real").show(ui, |ui, _| {
            TextField::new(tl!("Real distance"), Bind::bound(&mut state.real_text)).placeholder("12'-0\"").show(ui);
        });
    } else {
        let mut real = Some(state.real_distance);
        Field::new(tl!("Real distance")).id_salt("measure-real").show(ui, |ui, _| {
            NumberField::new(tl!("Real distance"), Bind::bound(&mut real)).range(0.000001..=1e9).show(ui);
        });
        state.real_distance = real.unwrap_or(state.real_distance);
        Field::new(tl!("Unit")).id_salt("measure-unit").show(ui, |ui, _| {
            TextField::new(tl!("Unit"), Bind::bound(&mut state.unit)).show(ui);
        });
        let mut precision = Some(f64::from(state.precision));
        Field::new(tl!("Decimals")).id_salt("measure-decimals").show(ui, |ui, _| {
            NumberField::new(tl!("Decimals"), Bind::bound(&mut precision)).range(0.0..=6.0).step(1.0).show(ui);
        });
        state.precision = precision.map_or(state.precision, |p| p.round().clamp(0.0, 6.0) as u8);
    }
    // A hand edit of the fields leaves the scale field showing the old scale: say the new one.
    if scale_fields(state) != fields {
        sync_ratio_text(state, units);
    }
    chosen
}

/// Which pages Apply scale gives the scale to, and where on the page.
fn scope_section(ui: &mut egui::Ui, state: &mut MeasureView) {
    let scopes = [Entry::new(Scope::Page, tl!("This page")), Entry::new(Scope::All, tl!("All pages")), Entry::new(Scope::Range, tl!("Page range"))];
    let scope = Field::new(tl!("Apply to"))
        .id_salt("measure-scope")
        .show(ui, |ui, _| Select::new(tl!("Apply to"), Bind::given(state.scope), &scopes).show(ui));
    if let Some(picked) = scope.inner.as_ref().and_then(|c| c.value()).copied() {
        state.scope = picked;
    }
    if state.scope == Scope::Range {
        Field::new(tl!("Pages")).id_salt("measure-pages").show(ui, |ui, _| {
            TextField::new(tl!("Pages"), Bind::bound(&mut state.range_text)).placeholder("1-5, 8").show(ui);
        });
    }
    if state.scope == Scope::Page {
        Checkbox::new(Bind::bound(&mut state.whole_page)).label(tl!("Entire page")).show(ui);
    }
    let rescale_label = if state.scope == Scope::Page && !state.whole_page {
        tl!("Re-measure the measurements already in the zone")
    } else {
        tl!("Re-measure the measurements already on these pages")
    };
    Checkbox::new(Bind::bound(&mut state.rescale)).label(rescale_label).show(ui);
    if state.scope == Scope::Page && !state.whole_page {
        Notice::new(Tone::Neutral, tl!("Viewport rectangle in page points (x, y, width, height)")).show(ui);
        for (i, name) in [tl!("X"), tl!("Y"), tl!("Width"), tl!("Height")].into_iter().enumerate() {
            if let Some(v) = state.rect.get_mut(i) {
                let mut value = Some(*v);
                NumberField::new(name, Bind::bound(&mut value)).range(0.0..=1e9).show(ui);
                *v = value.unwrap_or(*v);
            }
        }
    }
}

/// The edit that gives the scale in the fields to the pages the scope names: one edit for a page,
/// one undoable batch for several.
fn scale_edits(doc: &Document, state: &MeasureView, units: crate::units::Unit, page: usize) -> Result<Edit, String> {
    let count = doc.info.pages.len();
    let pages = match state.scope {
        Scope::Page => Some(vec![page]),
        Scope::All => Some((0..count).collect()),
        Scope::Range => measure::shop::parse_pages(&state.range_text, count),
    };
    let pages = pages.ok_or_else(|| tl!("Enter pages such as 1-5, 8.").to_string())?;
    let whole = state.whole_page || state.scope != Scope::Page;
    let mut edits = Vec::new();
    for &p in &pages {
        let set = scale_edit(doc, state, units, p, whole)?;
        // Re-measured in the same step: in the zone just set, or for a page's own scale outside its zones.
        let within = match (&set, whole) {
            (Edit::SetMeasurementScale { bbox, .. }, false) => Some(*bbox),
            _ => None,
        };
        edits.push(set);
        if state.rescale {
            edits.push(Edit::Remeasure { page: p, within, must_change: false });
        }
    }
    match edits.pop() {
        Some(only) if edits.is_empty() => Ok(only),
        Some(last) => {
            edits.push(last);
            let label = if state.rescale { pdfcraft_engine::REMEASURE_BATCH } else { tl!("Set measurement scale") };
            Ok(Edit::Batch { label: label.to_string(), edits })
        }
        None => Err(tl!("Enter pages such as 1-5, 8.").to_string()),
    }
}

/// The page's scale zones, each with Remove, and Re-measure for the page's measurements: what the panel offers on
/// the scales already set. The edit a button asks for.
fn zones_section(ui: &mut egui::Ui, doc: &Document, page: usize) -> Option<Edit> {
    let zones: Vec<_> = doc.page_viewports(page).unwrap_or_default().into_iter().filter(|v| !v.whole_page && v.scale.is_some()).collect();
    let mut edit = None;
    if !zones.is_empty() {
        Notice::new(Tone::Neutral, crate::i18n::fmt(tl!("Scale zones on this page: {n}"), &[("n", &zones.len().to_string())])).show(ui);
    }
    for z in &zones {
        let name = if z.name.is_empty() { (z.index + 1).to_string() } else { z.name.clone() };
        let scale = z.scale.as_ref().map(|s| s.ratio.clone()).unwrap_or_default();
        craft::ui::display::Text::new(crate::i18n::fmt(tl!("{name}: {scale}"), &[("name", &name), ("scale", &scale)])).show(ui);
        let label = crate::i18n::fmt(tl!("Remove zone {name}"), &[("name", &name)]);
        if Button::new(label).enabled(doc.allows_annotation()).show(ui).clicked() {
            edit = Some(Edit::RemoveScaleZone { page, index: z.index });
        }
    }
    if Button::new(tl!("Re-measure this page at its scales")).enabled(doc.allows_annotation()).show(ui).clicked() {
        edit = Some(Edit::Remeasure { page, within: None, must_change: true });
    }
    edit
}

/// Draw the measurement panel: tool selection, scale calibration, snapping and the current reading.
pub(crate) fn panel(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    // The panel scrolls on its own: the totals and the saved measurements sit below the scale fields.
    egui::ScrollArea::vertical().id_salt("measure-panel").auto_shrink([false, false]).show(ui, |ui| panel_body(app, ui));
}

fn panel_body(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let Some((index, id)) = app.active_ids() else {
        Notice::new(Tone::Info, tl!("Open a PDF to measure it.")).show(ui);
        return;
    };
    let current = match app.quick_tool {
        QuickTool::Measure(t) => Some(t),
        _ => None,
    };
    let mut tool = None;
    let tools = [
        Entry::new(Tool::Distance, tl!("Distance")),
        Entry::new(Tool::Perimeter, tl!("Perimeter")),
        Entry::new(Tool::Area, tl!("Area")),
        Entry::new(Tool::Count, tl!("Count")),
        // The shop markups, drawn as the classic AlmostPDF draws them.
        Entry::new(Tool::CloudPlus, tl!("Cloud+")),
        Entry::new(Tool::Delta, tl!("Delta")),
        Entry::new(Tool::Symbol, tl!("Symbol")),
        Entry::new(Tool::Dimension, tl!("Dimension")),
    ];
    // Rows of two: a row of all four is wider than the panel.
    let mut picked_tool = None;
    for (row, entries) in tools.chunks(2).enumerate() {
        let picked = ui
            .push_id(("measure-tools", row), |ui| Segmented::new(tl!("Measure"), Bind::given(current.unwrap_or(Tool::Distance)), entries).show(ui))
            .inner;
        picked_tool = picked_tool.or(picked.value().copied());
    }
    if let Some(t) = picked_tool
        && Some(t) != current
    {
        tool = Some(t);
    }
    let Some(doc) = app.session.get(id) else { return };
    let units = app.units;
    let page = app.views[index].current();
    let state = &mut app.views[index].session.measure;
    if state.listing.as_ref().is_none_or(|(g, _)| *g != doc.edit_generation()) {
        state.listing = Some((doc.edit_generation(), doc.measurements()));
    }
    if state.seeded_page != Some(page) {
        state.seeded_page = Some(page);
        // One page unit (the one the scale's unit gives, an inch for feet and inches) and what it measures.
        if let Ok(a) = doc.measurement_to_user(page, [0.0, 0.0])
            && let Ok(scale) = doc.measurement_scale_or(page, a, units.per_point(), units.label())
        {
            let shop = scale.shop_denominator();
            let one = if shop.is_some() { PageUnit::In } else { page_unit_of(None, &scale.unit, units) };
            if let Ok(b) = doc.measurement_to_user(page, [one.points(), 0.0])
                && let Ok(reading) = measure::reading(Kind::Distance, &[a, b], &scale)
            {
                state.drawing_points = 1.0;
                state.calibrated = false;
                if let Some(den) = shop {
                    // A feet-and-inches scale: one inch of paper is this many inches in the world.
                    state.ftin = true;
                    state.denominator = den;
                    state.page_unit = Some(PageUnit::In);
                    state.unit = "ft".into();
                    state.real_text = measure::shop::format_feet_inches(reading.value * 12.0, 64);
                } else {
                    state.ftin = false;
                    state.real_distance = reading.value;
                    state.unit = scale.unit;
                    state.page_unit = None;
                    state.precision = scale.precision;
                }
            }
        }
        sync_ratio_text(state, units);
        // The scale as the file names it, "Calibrated: …" and all.
        if state.ftin
            && let Ok(a) = doc.measurement_to_user(page, [0.0, 0.0])
            && let Ok(scale) = doc.measurement_scale_or(page, a, units.per_point(), units.label())
            && !scale.ratio.is_empty()
        {
            state.ratio_text = scale.ratio;
        }
    }
    if let Some(t) = current.filter(|t| t.marks()) {
        shop_marks_section(ui, state, t);
    } else {
        hint_section(ui, state, current == Some(Tool::Count));
    }
    Field::new(tl!("Subject")).id_salt("measure-subject").show(ui, |ui, _| {
        TextField::new(tl!("Subject"), Bind::bound(&mut state.subject)).placeholder("SD-1").show(ui);
    });
    if current == Some(Tool::Count) {
        count_look(ui, state);
    }
    Field::new(tl!("Label")).id_salt("measure-label").show(ui, |ui, _| {
        TextField::new(tl!("Label"), Bind::bound(&mut state.label)).show(ui);
    });
    Checkbox::new(Bind::bound(&mut state.snap_enabled)).label(tl!("Snap to drawing")).show(ui);
    if state.snap_enabled {
        Checkbox::new(Bind::bound(&mut state.snaps.endpoints)).label(tl!("Endpoints")).show(ui);
        Checkbox::new(Bind::bound(&mut state.snaps.midpoints)).label(tl!("Midpoints")).show(ui);
        Checkbox::new(Bind::bound(&mut state.snaps.intersections)).label(tl!("Intersections")).show(ui);
        Checkbox::new(Bind::bound(&mut state.snaps.paths)).label(tl!("Paths")).show(ui);
        SliderField::new(tl!("Sensitivity"), Bind::bound(&mut state.sensitivity), 1.0..=20.0).show(ui);
    }
    let mut chosen = scale_section(ui, state, units);
    if Button::new(tl!("Calibrate from two points")).show(ui).clicked() {
        tool = Some(Tool::Calibrate);
    }
    scope_section(ui, state);
    Field::new(tl!("Viewport")).id_salt("measure-viewport").show(ui, |ui, _| {
        TextField::new(tl!("Viewport"), Bind::bound(&mut state.name)).show(ui);
    });
    let apply = Button::new(tl!("Apply scale")).enabled(doc.allows_annotation()).show(ui).clicked();
    let zone_edit = zones_section(ui, doc, page);
    if let Some(error) = &state.error {
        Notice::new(Tone::Bad, error.clone()).show(ui);
    }
    let totals_pick = totals_section(ui, state, doc.edit_generation(), page);
    let mut select = None;
    match state.listing.as_ref().map(|(_, l)| l) {
        None => {}
        Some(Ok(listing)) => {
            Notice::new(Tone::Neutral, crate::i18n::fmt(tl!("Saved measurements: {n}"), &[("n", &listing.measurements.len().to_string())])).show(ui);
            if !listing.unsupported.is_empty() {
                let reasons: Vec<String> = listing
                    .unsupported
                    .iter()
                    .map(|u| {
                        crate::i18n::fmt(tl!("Page {page}: {reason}"), &[("page", &u.page.saturating_add(1).to_string()), ("reason", &u.reason)])
                    })
                    .collect();
                Notice::new(Tone::Warn, crate::i18n::fmt(tl!("Unsupported measurements: {n}"), &[("n", &listing.unsupported.len().to_string())]))
                    .lines(reasons)
                    .show(ui);
            }
            if !listing.measurements.is_empty() {
                let source = MeasurementRows(listing.measurements.len());
                let mut selection = Selection::default();
                let out = List::new(tl!("Saved measurements")).select(SelectMode::Single).selection(Bind::bound(&mut selection)).show_items(
                    ui,
                    &source,
                    &mut |&at, icx| {
                        let text = listing
                            .measurements
                            .get(at)
                            .map(|m| {
                                // An area shows its perimeter too: 50.00 sq ft (30'-0")
                                let reading = match m.reading.kind {
                                    Kind::Area => format!("{} ({})", m.reading.label, m.reading.length_label),
                                    _ => m.reading.label.clone(),
                                };
                                crate::i18n::fmt(
                                    tl!("Page {page}: {reading} {label}"),
                                    &[("page", &m.page.saturating_add(1).to_string()), ("reading", &reading), ("label", &m.label)],
                                )
                            })
                            .unwrap_or_default();
                        ListRow::new(text).striped(icx.at % 2 == 1)
                    },
                );
                // Only the pass's own pick selects; a drained event list is empty on a second pass.
                if out.events.iter().any(|e| !matches!(e, CollectionEvent::Column(_)))
                    && let Some(m) = selection.lead.and_then(|at| listing.measurements.get(at))
                {
                    select = Some((m.page, m.index, m.reading.clone(), m.scale.clone()));
                }
            }
        }
        Some(Err(e)) => {
            Notice::new(Tone::Bad, e.clone()).show(ui);
        }
    }
    let export = Button::new(tl!("Export measurements as CSV")).show(ui).clicked();
    let export_takeoff = Button::new(tl!("Export Takeoff…")).show(ui).clicked();
    // every markup, as the classic AlmostPDF's Export Markups (CSV) writes them
    let export_markups = Button::new(tl!("Export markups (CSV)…")).show(ui).clicked();
    if let Some(c) = chosen {
        if fill_from(state, c) {
            state.error = None;
        } else {
            chosen = None;
            state.error = Some(tl!("Enter a scale such as 1/4\" = 1'-0\" or 1:50.").into());
        }
    }
    // Apply scale, or a scale typed or picked: the fields are applied to the document at once.
    if (apply || chosen.is_some()) && doc.allows_annotation() {
        match scale_edits(doc, state, units, page) {
            Ok(edit) => app.views[index].session.pending_edit = Some(edit),
            Err(e) => state.error = Some(e),
        }
    }
    if let Some(edit) = zone_edit {
        app.views[index].session.pending_edit = Some(edit);
    }
    if let Some(members) = totals_pick
        && let Some(&(first, _)) = members.first()
    {
        app.views[index].go_to_page(first);
        app.views[index].session.comments.select_keys(&members);
        app.quick_tool = QuickTool::Select;
    }
    if let Some((page, annotation, reading, scale)) = select {
        app.views[index].go_to_page(page);
        app.views[index].session.comments.select_only((page, annotation));
        app.views[index].session.measure.reading = Some(reading);
        app.views[index].session.measure.scale = Some(scale);
        app.quick_tool = QuickTool::Select;
    }
    if let Some(tool) = tool {
        app.views[index].session.measure.cancel();
        app.quick_tool = QuickTool::Measure(tool);
    }
    if export {
        export_csv(app);
    }
    if export_takeoff {
        export_takeoff_file(app);
    }
    if export_markups {
        export_markups_csv(app);
    }
}

/// The shop markups' fields: Cloud+'s words, a delta's revision number, the symbol to place.
fn shop_marks_section(ui: &mut egui::Ui, state: &mut MeasureView, tool: Tool) {
    match tool {
        Tool::CloudPlus => {
            let hint = if state.cloud_closed {
                tl!("Click beside the cloud where its words go.")
            } else {
                tl!(
                    "Click round what the cloud marks; click the first point, press Enter or double-click to close it, then click where its words go."
                )
            };
            Notice::new(Tone::Neutral, hint).show(ui);
            Field::new(tl!("Cloud+ words")).id_salt("shop-cloud-text").show(ui, |ui, _| {
                TextField::new(tl!("Cloud+ words"), Bind::bound(&mut state.cloud_text)).show(ui);
            });
        }
        Tool::Dimension => {
            let hint = match state.points.len() {
                0 => tl!("Click the first point of the dimension."),
                1 => tl!("Click the second point."),
                _ => tl!("Click where the dimension line goes."),
            };
            Notice::new(Tone::Neutral, hint).lines([tl!("It shows the length at the page's scale, in feet and inches on a shop scale.")]).show(ui);
        }
        Tool::Delta => {
            Notice::new(Tone::Neutral, tl!("Click where each revision delta goes.")).show(ui);
            Field::new(tl!("Revision")).id_salt("shop-delta-text").show(ui, |ui, _| {
                TextField::new(tl!("Revision"), Bind::bound(&mut state.delta_text)).show(ui);
            });
        }
        _ => {
            Notice::new(Tone::Neutral, tl!("Click where each symbol goes: at its real size on a page with a scale, else at its size on the sheet."))
                .show(ui);
            let entries: Vec<Entry<String>> =
                pdfcraft_engine::classic::symbols().iter().map(|s| Entry::new(s.id.clone(), tl!(s.name.as_str()).to_string())).collect();
            let picked = Field::new(tl!("Symbol"))
                .id_salt("shop-symbol")
                .show(ui, |ui, _| Select::new(tl!("Symbol"), Bind::given(state.symbol_id.clone()), &entries).show(ui));
            if let Some(id) = picked.inner.as_ref().and_then(|c| c.value()).cloned() {
                state.symbol_id = id;
            }
        }
    }
}

/// What the panel says about the tool: how to use it and the reading or count in progress.
fn hint_section(ui: &mut egui::Ui, state: &MeasureView, counting: bool) {
    if counting {
        Notice::new(Tone::Neutral, tl!("Click each item to count it"))
            .lines([tl!("Enter or Escape finishes the count; the next click starts a new one")])
            .show(ui);
        Notice::new(Tone::Info, crate::i18n::fmt(tl!("Count: {n}"), &[("n", &state.count_n.to_string())])).show(ui);
    } else {
        Notice::new(
            Tone::Neutral,
            tl!("Click vertices. Enter or double-click finishes a perimeter or area. Click the first point to close an area."),
        )
        .lines([tl!("Shift constrains to 45 degrees. Backspace removes a vertex. Escape cancels.")])
        .show(ui);
    }
    if counting {
        return;
    }
    if let Some(reading) = &state.reading {
        let shop = state.scale.as_ref().and_then(Scale::shop_denominator);
        let delta = |v: f64| match shop {
            Some(den) => measure::shop::format_feet_inches(v * 12.0, den),
            None => format!("{v:.3}"),
        };
        let mut lines =
            vec![format!("X: {}   Y: {}", delta(reading.delta_x), delta(reading.delta_y)), format!("{}: {:.2}°", tl!("Angle"), reading.angle)];
        if reading.kind == Kind::Area {
            lines.push(format!("{}: {}", tl!("Perimeter"), reading.length_label));
        }
        if let Some(scale) = &state.scale {
            lines.push(scale.ratio.clone());
        }
        Notice::new(Tone::Neutral, reading.label.clone()).lines(lines).show(ui);
    } else {
        Notice::new(Tone::Neutral, tl!("Click the first point to begin.")).show(ui);
    }
}

const T_SUBJECT: ColumnKey = ColumnKey::new("total-subject");
const T_TOTAL: ColumnKey = ColumnKey::new("total-total");

/// What the totals table calls a type of row.
fn type_name(kind: ItemType) -> &'static str {
    match kind {
        ItemType::Length => tl!("Distance"),
        ItemType::Polylength => tl!("Perimeter"),
        ItemType::Area => tl!("Area"),
        ItemType::Count => tl!("Count"),
    }
}

/// The look of the next count: symbol, color and size of its marks.
fn count_look(ui: &mut egui::Ui, state: &mut MeasureView) {
    let symbols = [
        Entry::new(Symbol::Circle, tl!("Circle")),
        Entry::new(Symbol::Square, tl!("Square")),
        Entry::new(Symbol::Check, tl!("Check")),
        Entry::new(Symbol::Cross, tl!("Cross")),
    ];
    let symbol = Field::new(tl!("Symbol"))
        .id_salt("measure-symbol")
        .show(ui, |ui, _| Select::new(tl!("Symbol"), Bind::given(state.count_symbol), &symbols).show(ui));
    if let Some(picked) = symbol.inner.as_ref().and_then(|c| c.value()).copied() {
        state.count_symbol = picked;
    }
    let colors = [
        Entry::new(0, tl!("Magenta")),
        Entry::new(1, tl!("Blue")),
        Entry::new(2, tl!("Green")),
        Entry::new(3, tl!("Orange")),
        Entry::new(4, tl!("Purple")),
        Entry::new(5, tl!("Red")),
    ];
    let color = Field::new(tl!("Color"))
        .id_salt("measure-color")
        .show(ui, |ui, _| Select::new(tl!("Color"), Bind::given(state.count_color), &colors).show(ui));
    if let Some(picked) = color.inner.as_ref().and_then(|c| c.value()).copied() {
        state.count_color = picked;
    }
    let mut size = Some(state.count_size);
    // In a labeled field, as the symbol and color are: alone, the number showed with no name beside it.
    Field::new(tl!("Size")).id_salt("measure-size").show(ui, |ui, _| {
        NumberField::new(tl!("Size"), Bind::bound(&mut size)).range(*count::SIZES.start()..=*count::SIZES.end()).show(ui);
    });
    state.count_size = size.unwrap_or(state.count_size);
}

/// The totals by type and subject, of the page shown or of all pages. Returns the rows (page and
/// annotation) of the total picked, to be selected on the page.
fn totals_section(ui: &mut egui::Ui, state: &mut MeasureView, generation: u64, page: usize) -> Option<Vec<(usize, usize)>> {
    let Some((_, Ok(listing))) = state.listing.as_ref() else { return None };
    if listing.measurements.is_empty() && listing.counts.is_empty() {
        return None;
    }
    let scopes = [Entry::new(true, tl!("All pages")), Entry::new(false, tl!("This page"))];
    let scope = Field::new(tl!("Totals"))
        .id_salt("measure-totals-scope")
        .show(ui, |ui, _| Select::new(tl!("Totals"), Bind::given(state.totals_all), &scopes).show(ui));
    if let Some(picked) = scope.inner.as_ref().and_then(|c| c.value()).copied() {
        state.totals_all = picked;
    }
    let key = (generation, state.totals_all, if state.totals_all { 0 } else { page });
    if state.totals.as_ref().is_none_or(|(k, _)| *k != key) {
        let rows = measure::takeoff::totals(listing, (!state.totals_all).then_some(page));
        state.totals = Some((key, rows));
    }
    let rows = state.totals.as_ref().map(|(_, rows)| rows.as_slice())?;
    if rows.is_empty() {
        Notice::new(Tone::Neutral, tl!("Nothing measured on this page")).show(ui);
        return None;
    }
    // Two columns that fit the panel: the type and subject (with how many measurements make it up), and the total
    // right-aligned, an area's perimeter on a line under it (on one line it ran past the panel's edge).
    let columns = vec![
        // Shares of the panel, not the total's measured width: measured, the column came out narrower than a total
        // ("50.00 s…") once a row had a second line.
        ColumnSpec::new(T_SUBJECT, tl!("Subject"), ColumnWidth::fill(1.2)),
        ColumnSpec::new(T_TOTAL, tl!("Total"), ColumnWidth::fill(1.0)).numeric(),
    ];
    let mut selection = Selection::default();
    let out = Table::<usize>::new(tl!("Totals"), columns)
        .select(SelectMode::Single)
        .selection(Bind::bound(&mut selection))
        .natural_height(true)
        .show_items(ui, &MeasurementRows(rows.len()), &mut |&at, icx| {
            let Some(t) = rows.get(at) else { return ListRow::new("") };
            let (name, total, perimeter) = total_row(t);
            let row = ListRow::new(name).cells(icx.cells()).striped(icx.row.striped).cell(T_TOTAL, total);
            match perimeter {
                Some(p) => row.detail(p),
                None => row,
            }
        });
    // Only the pass's own pick selects; a drained event list is empty on a second pass.
    if out.events.iter().any(|e| !matches!(e, CollectionEvent::Column(_))) {
        return selection.lead.and_then(|at| rows.get(at)).map(|t| t.members.clone());
    }
    None
}
/// A totals row: the type and subject, with how many measurements make it up ("Distance SD-1 ×3"), the total, and
/// an area's perimeter for the line under the name ("Perimeter 30'-0\""; beside the area it ran past the panel's edge,
/// and in the narrow total column it wrapped the area itself). A count's total already counts its marks ("4 ea"), so
/// its row has no "×N": "×1" beside it read as one mark.
fn total_row(t: &Total) -> (String, String, Option<String>) {
    let name = if t.subject.is_empty() { type_name(t.kind).to_string() } else { format!("{} {}", type_name(t.kind), t.subject) };
    let name = if t.kind == ItemType::Count { name } else { format!("{name} \u{d7}{}", t.items) };
    let perimeter = t.perimeter_display.as_ref().map(|p| format!("{} {p}", tl!("Perimeter")));
    (name, t.display.clone(), perimeter)
}
/// The saved measurements as the list's item source, keyed by position.
struct MeasurementRows(usize);

impl DisplayOrder<usize> for MeasurementRows {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }
}

impl ItemSource<usize> for MeasurementRows {}

pub(crate) fn command(app: &mut PdfCraftApp, id: &str) {
    app.left = LeftPanel::Tool("measure");
    app.set_left_open(true);
    if let Some((index, _)) = app.active_ids()
        && let Some(tool) = id.strip_prefix("measure.").and_then(Tool::from_name)
    {
        app.views[index].session.measure.cancel();
        app.quick_tool = QuickTool::Measure(tool);
    }
    match id {
        "measure.export" => export_csv(app),
        "measure.export_takeoff" => export_takeoff_file(app),
        _ => {}
    }
}
fn export_csv(app: &mut PdfCraftApp) {
    let Some((_, id)) = app.active_ids() else { return };
    let result = app.session.get(id).ok_or_else(|| "no such document".to_string()).and_then(|d| d.measurements());
    export_text(app, result.map(|listing| (measure::csv_listing(&listing), listing.unsupported.len())), Export::Measurements);
}
/// Export markups (CSV): every markup in the classic AlmostPDF's columns.
pub(crate) fn export_markups_csv(app: &mut PdfCraftApp) {
    let Some((_, id)) = app.active_ids() else { return };
    let result = app.session.get(id).ok_or_else(|| "no such document".to_string()).and_then(|d| d.markups_csv());
    export_text(app, result.map(|(csv, _)| (csv, 0)), Export::Markups);
}
/// What a text export writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Export {
    Measurements,
    Takeoff,
    Markups,
}
/// Writes the takeoff as the classic's `jdpdf-takeoff` JSON.
fn export_takeoff_file(app: &mut PdfCraftApp) {
    let Some((_, id)) = app.active_ids() else { return };
    let result = app.session.get(id).ok_or_else(|| "no such document".to_string()).and_then(|d| d.takeoff_json());
    export_text(app, result.map(|(json, listing)| (json, listing.unsupported.len())), Export::Takeoff);
}
/// Asks where to save `built` (the file's text and how many measurements it leaves out) and writes
/// it: the takeoff JSON, or else the CSV.
fn export_text(app: &mut PdfCraftApp, built: Result<(String, usize), String>, what: Export) {
    let (saved, downloaded) = match what {
        Export::Measurements => (tl!("Saved measurements."), tl!("Downloaded measurements.")),
        Export::Takeoff => (tl!("Saved takeoff."), tl!("Downloaded takeoff.")),
        Export::Markups => (tl!("Saved markups."), tl!("Downloaded markups.")),
    };
    match built {
        Err(e) => app.notify(&e),
        Ok((csv, unsupported)) => {
            if unsupported > 0 {
                app.notify(crate::i18n::fmt(tl!("{n} measurements use an unsupported format and are left out."), &[("n", &unsupported.to_string())]));
            }
            let request = match what {
                Export::Takeoff => PickRequest::save("takeoff").file_name("takeoff.json").filter("JSON", &["json"]),
                Export::Measurements => PickRequest::save("measurements").file_name("measurements.csv").filter("CSV", &["csv"]),
                Export::Markups => PickRequest::save("markups").file_name("markups.csv").filter("CSV", &["csv"]),
            };
            // The browser takes the bytes with the request (a save picker, or a download), as every web save does.
            if app.host.files().browser_saves() {
                app.save_bytes_through_host(request, csv.into_bytes(), move |app, picked| match picked {
                    Picked::Paths(_) => app.notify(saved),
                    Picked::Downloaded(_) => app.notify(downloaded),
                    Picked::Failed(e) => app.notify(e),
                    _ => {}
                });
                return;
            }
            app.pick_file(request, None, move |app: &mut PdfCraftApp, _: &egui::Context, picked: Picked| {
                let Some(path) = picked.first_path() else { return };
                // A browser answers with a name, not a path to write: the files service hands the bytes over as a download.
                let written = match picked {
                    Picked::Paths(_) => craft::atomic::atomic_write(&path, csv.as_bytes()).map(|()| saved).map_err(|e| e.to_string()),
                    _ => app.host.files().write(&path, csv.as_bytes(), WriteIntent::SaveAs).map(|_| downloaded).map_err(|e| e.to_string()),
                };
                match written {
                    Ok(done) => app.notify(done),
                    Err(e) => app.notify(e),
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::host::{Jobs, ManualJobs};
    use std::sync::Arc;

    /// A snapping read queue that runs a job only when the test says so.
    fn manual_reads() -> JobQueue<(), PathsRead> {
        let jobs: Arc<dyn Jobs> = Arc::new(ManualJobs::new());
        JobQueue::new(jobs, Wake::none(), QueueOptions { lanes: 0, name: "measure-snap", ..QueueOptions::default() })
    }

    /// The N of every metric scale the picker offers.
    fn metric_ratios() -> impl Iterator<Item = f64> {
        measure::shop::GROUPS.iter().filter(|g| g.metric).flat_map(|g| g.presets.iter().map(|p| p.real_in))
    }

    /// What Apply scale builds from the panel's fields, then a distance read with it.
    fn measured(state: &MeasureView, from: Point, to: Point) -> f64 {
        let page_unit = page_unit_of(state.page_unit, &state.unit, crate::units::Unit::Points);
        let scale = Scale::ratio([0.0, 0.0], [1.0, 0.0], state.drawing_points, page_unit, state.real_distance, &state.unit, 4).expect("scale");
        measure::reading(Kind::Distance, &[from, to], &scale).expect("reading").value
    }

    /// A one-page PDF of `lines` short lines, written out uncompressed.
    fn lined_pdf(lines: usize) -> Vec<u8> {
        padded_lined_pdf(lines, 0)
    }

    /// [`lined_pdf`], with `padding` more bytes in the file that aren't on the page.
    fn padded_lined_pdf(lines: usize, padding: usize) -> Vec<u8> {
        let content = "10 10 m 200 200 l S\n".repeat(lines);
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut pdf = b"%PDF-1.7\n".to_vec();
        pdf.extend_from_slice(format!("%{}\n", "x".repeat(padding)).as_bytes());
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
        pdf
    }

    /// A big file's geometry is read on the queue, which the window doesn't wait for; a small
    /// file's is there at once.
    #[test]
    fn only_a_small_file_is_read_for_snapping_on_the_window_thread() {
        let mut session = pdfcraft_engine::Session::new();

        let small = session.open_new("small.pdf", Arc::new(lined_pdf(10))).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        assert!(load_paths(&mut state, session.get(small).unwrap(), 0), "there at once");
        assert!(state.pending_read.is_none());

        // However little is on its page.
        let big = padded_lined_pdf(10, SNAP_SMALL_FILE);
        assert!(big.len() >= SNAP_SMALL_FILE);
        let big = session.open_new("big.pdf", Arc::new(big)).unwrap();
        let doc = session.get(big).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        assert!(!load_paths(&mut state, doc, 0), "started, and not waited for");
        assert_eq!(state.pending_read.map(|(p, _)| p), Some(0));
        assert_eq!(state.reads.as_ref().map(|q| q.run_inline(1)), Some(1));
        assert!(load_paths(&mut state, doc, 0));
        assert!(state.pending_read.is_none());
        let geometry = state.paths.as_ref().and_then(|(_, _, g)| g.as_ref().ok()).expect("read");
        assert!(geometry.segment_count() > 0);
    }

    /// A small file can hold more than a frame can read: it goes to the queue, and comes whole.
    #[test]
    fn a_small_file_past_a_frames_limits_is_read_on_a_thread() {
        let lines = measure::snap::Limits::WITHIN_A_FRAME.segments + 1;
        let pdf = lined_pdf(lines);
        assert!(pdf.len() < SNAP_SMALL_FILE);
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("small.pdf", Arc::new(pdf)).unwrap();
        let doc = session.get(id).unwrap();
        let mut state = MeasureView { reads: Some(manual_reads()), ..MeasureView::default() };
        assert!(!load_paths(&mut state, doc, 0), "not read on the window's thread");
        assert_eq!(state.reads.as_ref().map(|q| q.run_inline(1)), Some(1));
        assert!(load_paths(&mut state, doc, 0));
        let geometry = state.paths.as_ref().and_then(|(_, _, g)| g.as_ref().ok()).expect("read");
        assert_eq!(geometry.segment_count(), lines);
        assert!(!geometry.truncated);
    }

    /// A read of another page is let finish before the next starts, and only then is it dropped.
    #[test]
    fn only_one_snapping_read_runs_at_a_time() {
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("big.pdf", Arc::new(lined_pdf(SNAP_SMALL_FILE / 20 + 1))).unwrap();
        let doc = session.get(id).unwrap();
        let reads = manual_reads();
        reads.submit((), Priority::VISIBLE, |_| (9, 9, Ok(measure::snap::Geometry::default())));
        let mut state = MeasureView { reads: Some(reads), pending_read: Some((9, 9)), ..MeasureView::default() };
        assert!(!load_paths(&mut state, doc, 0));
        assert_eq!(state.pending_read.map(|(p, _)| p), Some(9), "waits for it");
        assert_eq!(state.reads.as_ref().map(|q| q.run_inline(1)), Some(1));
        assert!(!load_paths(&mut state, doc, 0));
        assert_eq!(state.pending_read.map(|(p, _)| p), Some(0), "then reads this page");
        assert!(state.paths.is_none(), "the other page's answer is dropped");
    }

    #[test]
    fn the_reading_message_goes_when_the_drawing_is_read() {
        let mut session = pdfcraft_engine::Session::new();
        let id = session.open_new("small.pdf", Arc::new(lined_pdf(10))).unwrap();
        let doc = session.get(id).unwrap();
        let mut state = MeasureView { error: Some(tl!("Reading the drawing for snapping…").into()), ..MeasureView::default() };
        let _ = snap_to_content(&mut state, doc, 0, [5.0, 5.0], 1.0, [5.0, 5.0]);
        assert_eq!(state.error, None);
    }

    #[test]
    fn clicks_wait_for_the_drawing_only_with_snapping_on() {
        let mut state = MeasureView { pending_read: Some((0, 0)), ..MeasureView::default() };
        assert!(!takes_clicks(&state));
        state.snap_enabled = false;
        assert!(takes_clicks(&state));
        state.snap_enabled = true;
        state.pending_read = None;
        assert!(takes_clicks(&state));
    }

    #[test]
    fn typed_ratios_are_read_leniently() {
        assert_eq!(parse_ratio("1:200"), Some(200.0));
        assert_eq!(parse_ratio(" 1 : 50 "), Some(50.0));
        assert_eq!(parse_ratio("1/20"), Some(20.0));
        assert_eq!(parse_ratio("250"), Some(250.0));
        assert_eq!(parse_ratio("1:2,5"), Some(2.5));
        assert_eq!(parse_ratio("2:1"), Some(0.5));
        assert_eq!(parse_ratio("1:0.001"), Some(1e-3));
    }

    #[test]
    fn invalid_ratios_are_refused() {
        for bad in [
            "", " ", ":", "1:", ":50", "1:0", "0", "-5", "1:-5", "0:5", "abc", "1:abc", "1:50:2", "1:inf", "NaN", "1e12", "1:1e12", "1:0.0001",
            "1:1e-6",
        ] {
            assert_eq!(parse_ratio(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ratios_are_written_as_people_say_them() {
        // Nothing is rounded away: the field reads the ratio that applies.
        for n in metric_ratios().chain([2.5, 0.5, 1.234, 0.001, 333.333333]) {
            assert_eq!(parse_ratio(&format_ratio(n)), Some(n), "1:{n}");
        }
    }

    #[test]
    fn every_offered_ratio_reads_paper_length_times_n_in_metres_whatever_the_unit_was() {
        for unit in ["mm", "cm", "m", "km", "in", "ft"] {
            for n in metric_ratios() {
                let mut state = MeasureView { unit: unit.into(), ..Default::default() };
                assert!(set_ratio(&mut state, n));
                assert_eq!(state.unit, "m");
                // 72 pt is one inch of paper: 25.4 mm x N, shown in metres.
                let v = measured(&state, [0.0, 0.0], [0.0, 72.0]);
                let expected = 25.4 * n / 1000.0;
                assert!((v - expected).abs() < 1e-9 * expected.max(1.0), "1:{n} in {unit} gave {v}, wanted {expected}");
            }
        }
    }

    #[test]
    fn the_smallest_ratio_keeps_the_real_distance_within_its_field() {
        let mut state = MeasureView::default();
        assert!(set_ratio(&mut state, parse_ratio("1:0.001").expect("ratio")));
        // The real-distance field accepts 0.000001 and no less.
        assert!(state.real_distance >= 0.000001, "{}", state.real_distance);
        assert!(!set_ratio(&mut state, 1e-4));
    }

    #[test]
    fn the_ratio_field_follows_the_scale_fields() {
        let display = crate::units::Unit::Points;
        let mut state = MeasureView::default();
        for n in [50.0, 2.5, 1.234, 0.001, 1e9] {
            assert!(set_ratio(&mut state, n));
            sync_ratio_text(&mut state, display);
            assert_eq!(state.ratio_text, format_ratio(n), "1:{n}");
        }
        // A hand edit that is still a drawing scale reads as its ratio, in another page unit too.
        assert!(set_ratio(&mut state, 50.0));
        state.page_unit = Some(PageUnit::Cm);
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "1:5");
        state.page_unit = Some(PageUnit::Mm);
        state.real_distance = 0.1;
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "1:100");
        // One that isn't (another unit, or no ratio at all) empties it.
        state.unit = "ft".into();
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "");
        state.unit = "m".into();
        state.real_distance = 0.1 / 3.0;
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "");
        state.drawing_points = 0.0;
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "");
    }

    #[test]
    fn typed_scales_are_the_shops_or_a_ratio() {
        assert_eq!(parse_scale("1/4\" = 1'-0\""), Some(Chosen::Shop { paper_in: 0.25, real_in: 12.0 }));
        assert_eq!(parse_scale("1\" = 20'"), Some(Chosen::Shop { paper_in: 1.0, real_in: 240.0 }));
        assert_eq!(parse_scale("Full size"), Some(Chosen::Shop { paper_in: 1.0, real_in: 1.0 }));
        assert_eq!(parse_scale("1:50"), Some(Chosen::Ratio(50.0)));
        assert_eq!(parse_scale("1/200"), Some(Chosen::Ratio(200.0)));
        for bad in ["", "NTS", "abc", "1:0", "1:1e12"] {
            assert_eq!(parse_scale(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_shop_scale_reads_in_feet_and_inches_at_the_chosen_fraction() {
        let display = crate::units::Unit::Points;
        let mut state = MeasureView::default();
        assert!(fill_from(&mut state, Chosen::Shop { paper_in: 0.25, real_in: 12.0 }));
        assert!(state.ftin);
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "1/4\" = 1'-0\"");
        let line = [[0.0, 0.0], [180.0, 0.0]];
        let read = |state: &MeasureView| {
            let scale = build_scale(state, display, [0.0, 0.0], [1.0, 0.0]).expect("scale");
            (scale.ratio.clone(), measure::reading(Kind::Distance, &line, &scale).expect("reading").label)
        };
        assert_eq!(read(&state), ("1/4\" = 1'-0\"".to_string(), "10'-0\"".to_string()));
        // A real distance typed in feet and inches changes the scale; so does the page length.
        state.real_text = "6'-0\"".into();
        assert_eq!(read(&state).1, "60'-0\"");
        state.real_text = "1'-0\"".into();
        state.denominator = 2;
        let scale = build_scale(&state, display, [0.0, 0.0], [1.0, 0.0]).expect("scale");
        assert_eq!(scale.shop_denominator(), Some(2));
        // Picking a decimal ratio leaves feet and inches; a typed bad distance is refused with a message.
        state.real_text = "twelve".into();
        assert!(build_scale(&state, display, [0.0, 0.0], [1.0, 0.0]).is_err());
        assert!(set_ratio(&mut state, 50.0));
        assert!(!state.ftin);
    }

    /// Calibrate fills the page length; the real distance typed as feet and inches then sets the
    /// scale, named as the listed one it equals when it equals one.
    #[test]
    fn a_calibrated_scale_is_named_as_the_listed_scale_it_equals() {
        let display = crate::units::Unit::Points;
        // Two points 3 in apart on the page.
        let mut state = MeasureView { ftin: true, calibrated: true, page_unit: Some(PageUnit::In), drawing_points: 3.0, ..MeasureView::default() };
        state.real_text = "12'-0\"".into();
        sync_ratio_text(&mut state, display);
        assert_eq!(state.ratio_text, "1/4\" = 1'-0\"");
        assert_eq!(build_scale(&state, display, [0.0, 0.0], [1.0, 0.0]).expect("scale").ratio, "1/4\" = 1'-0\"");
        state.real_text = "11'-0\"".into();
        assert_eq!(build_scale(&state, display, [0.0, 0.0], [1.0, 0.0]).expect("scale").ratio, "Calibrated: 3\" = 11'-0\"");
    }

    #[test]
    fn the_scale_list_is_offered_as_the_shop_has_it() {
        let labels: Vec<String> = measure::shop::GROUPS.iter().flat_map(|g| g.presets.iter().map(|p| g.label_of(p))).collect();
        assert_eq!(labels.len(), 12 + 7 + 4 + 9);
        assert_eq!(labels.first().map(String::as_str), Some("1/16\" = 1'-0\""));
        for label in ["1/4\" = 1'-0\"", "1\" = 20'-0\"", "Full size (1:1)", "1:50"] {
            assert!(labels.iter().any(|l| l == label), "{label}");
        }
    }

    /// A totals row of a count names no "×N" (its total already counts the marks); the others say how many
    /// measurements they add up, and an area's perimeter goes on a line under its area, so neither runs past the panel.
    #[test]
    fn a_totals_row_names_its_measurements_and_wraps_the_perimeter() {
        let total = |kind, subject: &str, items, display: &str, perimeter: Option<&str>| Total {
            kind,
            subject: subject.into(),
            items,
            length_in: None,
            area_sq_in: None,
            perimeter_in: None,
            count: None,
            display: display.into(),
            perimeter_display: perimeter.map(Into::into),
            color: None,
            members: Vec::new(),
        };
        let (name, text, under) = total_row(&total(ItemType::Count, "SD-1", 1, "4 ea", None));
        assert!(name.contains("SD-1") && !name.contains('\u{d7}') && under.is_none(), "{name}");
        assert_eq!(text, "4 ea");
        let (name, _, _) = total_row(&total(ItemType::Length, "SD-1", 3, "10'-0\"", None));
        assert!(name.contains("SD-1") && name.contains('\u{d7}') && name.ends_with('3'), "{name}");
        let (_, text, under) = total_row(&total(ItemType::Area, "", 1, "50.00 sq ft", Some("30'-0\"")));
        assert!(!text.contains("30'-0") && under.is_some_and(|u| u.contains("30'-0")), "{text:?}");
    }
}
