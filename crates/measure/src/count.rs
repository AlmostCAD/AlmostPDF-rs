//! Count marks: the takeoff's "how many of these" (a diffuser, a damper, a fitting), saved in
//! the PDF so other PDF programs show them.
//!
//! # Saved format
//!
//! One count is ONE standard annotation: `/Subtype /Ink` (ISO 32000-2 §12.5.6.13). `/InkList`
//! holds one small stroke shape per mark, centred on the mark's point:
//! a circle (one stroke, a 16-sided curve), a square (four strokes), a check (two strokes) or a
//! cross (two strokes). Any PDF program draws and moves them as ink, and the normal appearance
//! stream is drawn from them.
//!
//! The annotation is recognised as a count by these entries:
//!
//! * `/IT /PCCountMarks` (a second-class name, Annex E: the prefix names this program's
//!   family). `/IT` is the annotation's intent; viewers that do not know it show plain ink.
//! * `/Subj` is the count's subject (`SD-1`): counts of one subject are totalled together.
//! * `/PCCountSymbol` (`/Circle`, `/Square`, `/Check`, `/Cross`) and `/PCCountSize` (the mark's
//!   width in points).
//! * `/PCCountPoints` holds the marks' centres as `[x0 y0 x1 y1 …]` in user space, kept exactly.
//!   Marks are read back from the strokes (so a count another program moved still reads where it
//!   is); the exact centres are used only while they agree with the strokes.
//! * `/Contents` is the number of marks, as text, which other programs show as the comment.
//! * `/C` is the colour, `/T` the author.
//!
//! The classic AlmostPDF writes its counts as `/Subtype /Ink` with the markup as JSON in `/JDPDF`
//! (`"type":"m-count"`, `"pts"`, `"subject"`, `"symbol"`, `"size"`, `"color"`); those are read as
//! counts too ([`Count::classic`]) and are never rewritten.
use super::{Point, Result, annot, check_points, invalid, nums, page, text};
use pdfcraft_annot::{Meta, NewAnnotation, Shape, Style};
use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use serde::Serialize;

/// The `/IT` of a count's annotation.
pub const INTENT: &str = "PCCountMarks";
/// Most marks one count holds (bounds a listing, as [`crate::MAX_POINTS`] does a measurement).
pub const MAX_MARKS: usize = 4096;
/// Smallest and largest mark size, in points.
pub const SIZES: std::ops::RangeInclusive<f64> = 2.0..=100.0;
pub const DEFAULT_SIZE: f64 = 10.0;
/// The colour of a new count (magenta, the classic's).
pub const DEFAULT_COLOR: [f64; 3] = [0.816, 0.125, 0.565];
/// Width of the mark's outline, in points.
const STROKE: f64 = 1.5;
/// Where the exact centres in `/PCCountPoints` still stand for the strokes, in points.
const AGREE: f64 = 0.01;
/// The longest subject, author or comment, in bytes.
const MAX_TEXT: usize = 512;

/// The shape of a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Symbol {
    Circle,
    Square,
    Check,
    Cross,
}
impl Symbol {
    pub const ALL: [Symbol; 4] = [Self::Circle, Self::Square, Self::Check, Self::Cross];
    pub fn name(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Square => "square",
            Self::Check => "check",
            Self::Cross => "cross",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|symbol| symbol.name().eq_ignore_ascii_case(s.trim()))
    }
    /// The name written to `/PCCountSymbol`.
    fn pdf_name(self) -> &'static str {
        match self {
            Self::Circle => "Circle",
            Self::Square => "Square",
            Self::Check => "Check",
            Self::Cross => "Cross",
        }
    }
    /// Strokes one mark of this shape takes in `/InkList`.
    fn strokes(self) -> usize {
        match self {
            Self::Circle => 1,
            Self::Square => 4,
            Self::Check | Self::Cross => 2,
        }
    }
}

/// One count read from a file: all its marks, on one page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Count {
    pub page: usize,
    /// Position in the page's `/Annots`.
    pub index: usize,
    pub id: String,
    pub author: String,
    pub subject: String,
    pub comment: String,
    pub symbol: Symbol,
    pub color: [f64; 3],
    /// Width of one mark, in points.
    pub size: f64,
    /// The marks' centres in PDF user space.
    pub points: Vec<Point>,
    /// When it was last changed, `2026-11-27T12:00:00.000Z` (empty when the file has no date).
    pub modified: String,
    /// Written by the classic AlmostPDF (read, never rewritten).
    pub classic: bool,
}

/// Marks to put on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct NewCountMarks {
    pub page: usize,
    pub points: Vec<Point>,
    /// The last mark of the count these continue, when they continue one: they are added to the
    /// page's last count if that has this subject and look and ends at this point (a click after a
    /// click), and start a new count otherwise (after an undo, or another count was made).
    pub after: Option<Point>,
    pub subject: String,
    pub symbol: Symbol,
    pub color: [f64; 3],
    pub size: f64,
    pub author: String,
}
impl NewCountMarks {
    /// One mark of the default look, as a click makes it.
    pub fn one(page: usize, point: Point, subject: &str) -> Self {
        Self {
            page,
            points: vec![point],
            after: None,
            subject: subject.into(),
            symbol: Symbol::Circle,
            color: DEFAULT_COLOR,
            size: DEFAULT_SIZE,
            author: String::new(),
        }
    }
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The strokes that draw one mark of `symbol` centred on `at`. Two-point strokes are drawn
/// straight; a longer one is drawn as a smooth curve (the annotation drawing's rule), so only the
/// circle is longer. Every shape is symmetric about `at` in its bounding box, which is how the
/// centres are read back from the strokes.
fn mark(symbol: Symbol, at: Point, size: f64) -> Vec<Vec<Point>> {
    let [x, y] = at;
    let r = size / 2.0;
    let p = |dx: f64, dy: f64| [r3(x + dx * r), r3(y + dy * r)];
    match symbol {
        Symbol::Circle => {
            let steps = 16;
            vec![(0..=steps).map(|i| (f64::from(i) / f64::from(steps)) * std::f64::consts::TAU).map(|a| p(a.cos(), a.sin())).collect()]
        }
        Symbol::Square => vec![
            vec![p(-1.0, -1.0), p(1.0, -1.0)],
            vec![p(1.0, -1.0), p(1.0, 1.0)],
            vec![p(1.0, 1.0), p(-1.0, 1.0)],
            vec![p(-1.0, 1.0), p(-1.0, -1.0)],
        ],
        Symbol::Check => vec![vec![p(-0.7, 0.1), p(-0.25, -0.5)], vec![p(-0.25, -0.5), p(0.7, 0.5)]],
        Symbol::Cross => vec![vec![p(-0.7, -0.7), p(0.7, 0.7)], vec![p(-0.7, 0.7), p(0.7, -0.7)]],
    }
}

fn all_strokes(points: &[Point], symbol: Symbol, size: f64) -> Vec<Vec<Point>> {
    points.iter().flat_map(|p| mark(symbol, *p, size)).collect()
}

fn flat(strokes: &[Vec<Point>]) -> Vec<Vec<f64>> {
    strokes.iter().map(|s| s.iter().flatten().copied().collect()).collect()
}

fn bounds(strokes: &[Vec<Point>]) -> Option<[f64; 4]> {
    strokes.iter().flatten().fold(None, |b: Option<[f64; 4]>, p| match b {
        None => Some([p[0], p[1], p[0], p[1]]),
        Some(b) => Some([b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]),
    })
}

/// Writes everything a count's annotation says besides its ink colour and border (the annotation
/// layer wrote those): the strokes, the exact centres, the look, the subject and the number.
fn write(d: &mut Dict, points: &[Point], new: &NewCountMarks) {
    let strokes = all_strokes(points, new.symbol, new.size);
    let list = flat(&strokes).into_iter().map(|s| nums(s.into_iter().map(r3))).collect();
    d.set(b"InkList".to_vec(), Object::Array(list));
    d.set(b"IT".to_vec(), Object::name(INTENT));
    d.set(b"Subj".to_vec(), PdfString::text(&new.subject));
    d.set(b"PCCountSymbol".to_vec(), Object::name(new.symbol.pdf_name()));
    d.set(b"PCCountSize".to_vec(), Object::Real(new.size));
    d.set(b"PCCountPoints".to_vec(), nums(points.iter().flatten().copied()));
    d.set(b"Contents".to_vec(), PdfString::text(&points.len().to_string()));
    if let Some(b) = bounds(&strokes) {
        let pad = STROKE / 2.0 + 1.0;
        d.set(b"Rect".to_vec(), nums([b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]));
    }
}

fn validate(new: &NewCountMarks) -> Result<()> {
    if new.points.is_empty() || new.points.len() > MAX_MARKS {
        return Err(invalid("a count needs between 1 and 4096 marks"));
    }
    check_points(&new.points)?;
    if !new.size.is_finite() || !SIZES.contains(&new.size) {
        return Err(invalid("a count mark must be between 2 and 100 points wide"));
    }
    if new.color.iter().any(|c| !c.is_finite()) {
        return Err(invalid("invalid count colour"));
    }
    if new.subject.len() > MAX_TEXT || new.author.len() > MAX_TEXT {
        return Err(invalid("count subject and author must be at most 512 bytes"));
    }
    Ok(())
}

/// Puts marks on a page and returns the position of their annotation in the page's `/Annots`.
/// The marks join the page's last count when `new.after` says they continue it; otherwise they
/// make a new count. Either is one change, so one undo step.
pub fn add_marks(doc: &mut Document, new: &NewCountMarks, meta: &Meta) -> Result<usize> {
    validate(new)?;
    if let Some((index, mut count)) = new.after.and_then(|after| continued(doc, new, after)) {
        if count.points.len().saturating_add(new.points.len()) > MAX_MARKS {
            return Err(invalid("a count holds at most 4096 marks; press Enter to start another"));
        }
        count.points.extend(new.points.iter().copied());
        let (r, mut d) = annot(doc, new.page, index)?;
        write(&mut d, &count.points, new);
        if let Some(date) = &meta.date {
            d.set(b"M".to_vec(), PdfString::literal(date.as_bytes().to_vec()));
        }
        redraw(doc, r, d)?;
        return Ok(index);
    }
    let strokes = all_strokes(&new.points, new.symbol, new.size);
    let style = Style { color: new.color, width: STROKE, ..Style::default() };
    let index = pdfcraft_annot::add_annotation(
        doc,
        &NewAnnotation { page: new.page, shape: Shape::Ink { strokes }, style, contents: new.points.len().to_string(), author: new.author.clone() },
        meta,
    )?;
    let (r, mut d) = annot(doc, new.page, index)?;
    write(&mut d, &new.points, new);
    redraw(doc, r, d)?;
    Ok(index)
}

fn redraw(doc: &mut Document, r: ObjRef, d: Dict) -> Result<()> {
    doc.update_dict(r, |target| *target = d).map_err(|e| invalid(&e.to_string()))?;
    pdfcraft_annot::set_appearance(doc, r)?;
    Ok(())
}

/// The page's last count, when `new` continues it from `after`.
fn continued(doc: &Document, new: &NewCountMarks, after: Point) -> Option<(usize, Count)> {
    let p = page(doc, new.page).ok()?;
    let list = doc.resolve(p.dict.get(b"Annots")?);
    let arr = list.as_array()?;
    let (index, count) = arr.iter().enumerate().rev().find_map(|(index, o)| {
        let o = doc.resolve(o);
        read_ours(doc, o.as_dict()?, new.page, index).map(|c| (index, c))
    })?;
    let same_look =
        count.symbol == new.symbol && (count.size - new.size).abs() < 1e-6 && count.color.iter().zip(new.color).all(|(a, b)| (a - b).abs() < 1e-3);
    let ends_there = count.points.last().is_some_and(|last| crate::distance(*last, after) < 1e-6);
    (count.subject == new.subject && same_look && ends_there).then_some((index, count))
}

/// The count an annotation dictionary is, written by this program or by the classic AlmostPDF.
pub(crate) fn read(doc: &Document, d: &Dict, page: usize, index: usize) -> Option<Count> {
    if d.name(b"Subtype") != Some(b"Ink") {
        return None;
    }
    if d.name(b"IT") == Some(INTENT.as_bytes()) { read_ours(doc, d, page, index) } else { read_classic(doc, d, page, index) }
}

fn numbers(doc: &Document, o: &Object) -> Option<Vec<f64>> {
    doc.resolve(o).as_array()?.iter().map(|n| doc.resolve(n).as_f64().filter(|v| v.is_finite())).collect()
}
fn pairs(v: &[f64]) -> Option<Vec<Point>> {
    v.len().is_multiple_of(2).then(|| v.as_chunks::<2>().0.to_vec())
}

/// The centre of each mark, from the strokes: every `per` strokes are one mark.
fn centres(doc: &Document, d: &Dict, per: usize) -> Option<Vec<Point>> {
    let list = doc.resolve(d.get(b"InkList")?);
    let arr = list.as_array()?;
    if arr.is_empty() || arr.len() % per != 0 || arr.len() / per > MAX_MARKS {
        return None;
    }
    let strokes: Vec<Vec<Point>> = arr.iter().map(|s| numbers(doc, s).and_then(|v| pairs(&v))).collect::<Option<_>>()?;
    strokes.chunks(per).map(|group| bounds(group).map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])).collect()
}

fn read_ours(doc: &Document, d: &Dict, page: usize, index: usize) -> Option<Count> {
    let symbol = d.name(b"PCCountSymbol").and_then(|n| std::str::from_utf8(n).ok()).and_then(Symbol::from_name).unwrap_or(Symbol::Circle);
    let drawn = centres(doc, d, symbol.strokes());
    let stored = d.get(b"PCCountPoints").and_then(|o| numbers(doc, o)).and_then(|v| pairs(&v)).filter(|p| p.len() <= MAX_MARKS);
    let points = match (drawn, stored) {
        (Some(drawn), Some(stored)) if drawn.len() == stored.len() && drawn.iter().zip(&stored).all(|(a, b)| crate::distance(*a, *b) < AGREE) => {
            stored
        }
        (Some(drawn), _) => drawn,
        (None, Some(stored)) => stored,
        (None, None) => return None,
    };
    if points.is_empty() || check_points(&points).is_err() {
        return None;
    }
    let size = d.get(b"PCCountSize").and_then(|o| doc.resolve(o).as_f64()).filter(|s| SIZES.contains(s)).unwrap_or(DEFAULT_SIZE);
    let color = d.get(b"C").and_then(|o| numbers(doc, o)).and_then(|c| <[f64; 3]>::try_from(c).ok()).unwrap_or(DEFAULT_COLOR);
    Some(Count {
        page,
        index,
        id: text(doc, d, b"NM"),
        author: text(doc, d, b"T"),
        subject: text(doc, d, b"Subj"),
        comment: String::new(),
        symbol,
        color,
        size,
        points,
        modified: iso_date(&text(doc, d, b"M")),
        classic: false,
    })
}

/// A count of the classic AlmostPDF: its `/JDPDF` markup JSON, `"type":"m-count"`.
fn read_classic(doc: &Document, d: &Dict, page: usize, index: usize) -> Option<Count> {
    let json = doc.resolve(d.get(b"JDPDF")?).as_string()?.to_text();
    if !json.contains("m-count") {
        return None;
    }
    let m: serde_json::Value = serde_json::from_str(&json).ok()?;
    if m.get("type")?.as_str()? != "m-count" {
        return None;
    }
    let pts: Vec<f64> = m.get("pts")?.as_array()?.iter().map(|v| v.as_f64().filter(|n| n.is_finite())).collect::<Option<_>>()?;
    let points = pairs(&pts).filter(|p| !p.is_empty() && p.len() <= MAX_MARKS)?;
    check_points(&points).ok()?;
    let str_of = |key: &str| m.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let subject = m.get("subject").and_then(|v| v.as_str()).map_or_else(|| text(doc, d, b"Subj"), str::to_string);
    let color = m.get("color").and_then(|v| v.as_str()).and_then(hex_color).unwrap_or(DEFAULT_COLOR);
    let size = m.get("size").and_then(serde_json::Value::as_f64).filter(|s| SIZES.contains(s)).unwrap_or(DEFAULT_SIZE);
    let symbol = m.get("symbol").and_then(|v| v.as_str()).and_then(Symbol::from_name).unwrap_or(Symbol::Circle);
    let id = Some(str_of("id")).filter(|s| !s.is_empty()).unwrap_or_else(|| text(doc, d, b"NM"));
    Some(Count {
        page,
        index,
        id,
        author: str_of("author"),
        subject,
        comment: str_of("comment"),
        symbol,
        color,
        size,
        points,
        modified: Some(str_of("modified")).filter(|s| !s.is_empty()).unwrap_or_else(|| iso_date(&text(doc, d, b"M"))),
        classic: true,
    })
}

/// `#d02090` as red, green and blue between 0 and 1.
pub fn hex_color(s: &str) -> Option<[f64; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|v| f64::from(v) / 255.0);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// A PDF date (`D:20261127120000Z`) as `2026-11-27T12:00:00.000Z`; the zone is taken as written
/// (shops date their files in UTC). Empty for anything that is not a date.
pub(crate) fn iso_date(s: &str) -> String {
    let digits: String = s.trim().trim_start_matches("D:").chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 4 {
        return String::new();
    }
    let part = |from: usize, len: usize, default: &str| digits.get(from..from + len).unwrap_or(default).to_string();
    format!("{}-{}-{}T{}:{}:{}.000Z", part(0, 4, "0000"), part(4, 2, "01"), part(6, 2, "01"), part(8, 2, "00"), part(10, 2, "00"), part(12, 2, "00"))
}
