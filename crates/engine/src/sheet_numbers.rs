//! Sheet Numbers & Titles: a drawing set carries each sheet's number (M-101) and title in a title block at the
//! same place on every sheet. The user marks that place on one page; this reads the text there on every page,
//! cleans it up, and puts the numbers on the pages as page labels, as bookmarks and as the pages' order.
//!
//! Boxes are in view space: points from the page's top-left, y down, after `/Rotate` (the space of
//! [`PageText`]). The box is kept as it was seen on its page ([`SeenBox`]); on another page it is the same spot,
//! or, on a page of another size, the spot at the same distance from the nearest edges.

use std::cmp::Ordering;

use pdfcraft_cos::Document;
use pdfcraft_organize::{LabelRange, LabelStyle, OutlineNode};
use pdfcraft_render::PageText;

use crate::EditError;

/// Pages whose size differs by no more than this many points are the same size.
const SAME_SIZE: f32 = 2.0;
/// How far past its box a glyph's centre may lie and still be read (points).
const SLACK: f32 = 0.5;
/// The longest sheet number and sheet title kept, in characters.
const MAX_NUMBER: usize = 40;
const MAX_TITLE: usize = 200;

/// A box picked on a page, as the page is seen: `rect` is [x0, y0, x1, y1] in points from the page's top-left, with
/// that page's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenBox {
    pub rect: [f32; 4],
    pub width: f32,
    pub height: f32,
}

impl SeenBox {
    /// The box `rect` (corners in either order) picked on a page `width` by `height` points.
    pub fn new(rect: [f32; 4], width: f32, height: f32) -> Self {
        let [a, b, c, d] = rect;
        Self { rect: [a.min(c), b.min(d), a.max(c), b.max(d)], width, height }
    }

    /// The same spot on a page `width` by `height` points. A page of the same size takes it as it is; on another size it
    /// keeps its distance from the nearest edges (title blocks sit in a corner).
    pub fn on_page(&self, width: f32, height: f32) -> [f32; 4] {
        let [mut x0, mut y0, mut x1, mut y1] = self.rect;
        if (width - self.width).abs() > SAME_SIZE || (height - self.height).abs() > SAME_SIZE {
            if (x0 + x1) / 2.0 > self.width / 2.0 {
                x0 += width - self.width;
                x1 += width - self.width;
            }
            if (y0 + y1) / 2.0 > self.height / 2.0 {
                y0 += height - self.height;
                y1 += height - self.height;
            }
        }
        [x0, y0, x1, y1]
    }
}

/// The text of `text` inside `rect` (view space): the glyphs whose centre lies in it, line by line, with every run of
/// white space one space.
pub fn text_in_box(text: &PageText, rect: [f32; 4]) -> String {
    let [x0, y0, x1, y1] = rect;
    let mut glyphs = text.glyphs_in([x0 - SLACK, y0 - SLACK, x1 + SLACK, y1 + SLACK]);
    // Lines are in reading order; a stable sort keeps the glyphs of a line as the page lists them.
    glyphs.sort_by_key(|i| text.line_of.get(*i).copied().unwrap_or(0));
    let mut out = String::new();
    let mut previous: Option<usize> = None;
    for i in glyphs {
        let Some(glyph) = text.glyphs.get(i) else { continue };
        if let Some(p) = previous {
            let new_line = text.line_of.get(i) != text.line_of.get(p);
            if new_line || text.space_before.get(i).copied().unwrap_or(false) {
                out.push(' ');
            }
        }
        out.push_str(&glyph.text);
        previous = Some(i);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `s` without `word` at its start (ASCII case-insensitive), when it starts with it.
fn after_word<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let head = s.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &s[word.len()..])
}

/// [`after_word`] where the word must end at a word boundary (`\b`).
fn after_whole_word<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    after_word(s, word).filter(|rest| !rest.chars().next().is_some_and(word_char))
}

/// The first of `words` that `s` starts with, and what follows it.
fn after_any<'a>(s: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|w| after_word(s, w))
}

/// `s` without a leading `.` after a word, if any.
fn skip_dot(s: &str) -> &str {
    s.strip_prefix('.').unwrap_or(s)
}

/// What follows a "Sheet No." label: the optional "No."/"Number"/"#" word, then one separator.
fn after_number_label(s: &str) -> Option<&str> {
    let s = after_any(s, &["sheet", "drawing", "dwg", "page"])?.trim_start();
    let s = if let Some(rest) = after_whole_word(s, "no") {
        skip_dot(rest)
    } else if let Some(rest) = after_word(s, "number") {
        rest
    } else if let Some(rest) = after_whole_word(s, "num") {
        skip_dot(rest)
    } else if let Some(rest) = s.strip_prefix('#') {
        rest
    } else {
        s
    };
    let s = s.trim_start();
    let s = s.strip_prefix([':', '.', '#', '-']).unwrap_or(s);
    Some(s.trim_start())
}

/// What follows a "Sheet Title" label: an optional "Sheet"/"Drawing"/"Dwg", then "Title" or "Name", then one separator.
fn after_title_label(s: &str) -> Option<&str> {
    fn named(s: &str) -> Option<&str> {
        let rest = after_whole_word(s, "title").or_else(|| after_whole_word(s, "name"))?.trim_start();
        let rest = rest.strip_prefix([':', '.', '-']).unwrap_or(rest);
        Some(rest.trim_start())
    }
    after_any(s, &["sheet", "drawing", "dwg"]).and_then(|rest| named(rest.trim_start())).or_else(|| named(s))
}

fn clip(s: &str, most: usize) -> String {
    s.chars().take(most).collect()
}

/// A sheet number as read: without a "SHEET NO." label in front, at most 40 characters.
pub fn clean_number(read: &str) -> String {
    let t = read.trim();
    let rest = after_number_label(t).map_or(t, str::trim);
    clip(if rest.is_empty() { t } else { rest }, MAX_NUMBER)
}

/// A sheet title as read: without a "SHEET TITLE" label in front, at most 200 characters.
pub fn clean_title(read: &str) -> String {
    let t = read.trim();
    let rest = after_title_label(t).map_or(t, str::trim);
    clip(if rest.is_empty() { t } else { rest }, MAX_TITLE)
}

/// Natural order of sheet numbers ("M-2" before "M-10", letters without regard to case), a page with no number last.
pub fn sheet_order(a: &str, b: &str) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => natural(a, b),
    }
}

fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (x, y) = (run(&mut a), run(&mut b));
                match x.len().cmp(&y.len()).then_with(|| x.cmp(&y)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) => {
                a.next();
                b.next();
                let (x, y) = (x.to_lowercase().next().unwrap_or(x), y.to_lowercase().next().unwrap_or(y));
                match x.cmp(&y) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
        }
    }
}

/// What one page's title block says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetRow {
    /// The page, 0-based, as the document has them now.
    pub page: usize,
    /// The sheet number, empty when none was read or typed.
    pub number: String,
    /// The sheet title, empty when none.
    pub title: String,
}

/// What the sheet numbers are used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetOptions {
    /// Page labels: the page list and Go To show the sheet number.
    pub labels: bool,
    /// One bookmark per sheet, in place of the document's bookmarks.
    pub bookmarks: bool,
    /// The pages in order of their sheet numbers.
    pub sort: bool,
}

impl Default for SheetOptions {
    fn default() -> Self {
        Self { labels: true, bookmarks: false, sort: false }
    }
}

/// The sheet number and title read on one page of `width` by `height` points, from `text`.
pub fn read_page(text: &PageText, width: f32, height: f32, number: &SeenBox, title: Option<&SeenBox>) -> (String, String) {
    let number = clean_number(&text_in_box(text, number.on_page(width, height)));
    let title = title.map(|b| clean_title(&text_in_box(text, b.on_page(width, height)))).unwrap_or_default();
    (number, title)
}

/// Puts `rows` on the pages: sorts the pages by sheet number, labels each page with its sheet number and makes one
/// bookmark per sheet, as `options` ask. A page with no row, or no sheet number, keeps its own label. All of it or
/// none of it: an error leaves the document as it was (the caller edits a copy).
pub(crate) fn apply(doc: &mut Document, rows: &[SheetRow], options: SheetOptions) -> Result<(), EditError> {
    let pages = pdfcraft_organize::page_labels(doc)?;
    let count = pages.len();
    let mut numbers = vec![String::new(); count];
    let mut titles = vec![String::new(); count];
    for row in rows {
        let (Some(number), Some(title)) = (numbers.get_mut(row.page), titles.get_mut(row.page)) else {
            return Err(pdfcraft_organize::OrganizeError::NoSuchPage(row.page).into());
        };
        *number = clean_number(&row.number);
        *title = clean_title(&row.title);
    }
    // The titles go on the pages themselves (`/JDPDF_Title`, where the classic AlmostPDF keeps them), so they move
    // with their pages when the pages are sorted.
    for row in rows {
        set_title(doc, row.page, &titles[row.page])?;
    }
    // The pages, in the order they will have: where each comes from.
    let mut order: Vec<usize> = (0..count).collect();
    if options.sort {
        order.sort_by(|a, b| sheet_order(&numbers[*a], &numbers[*b]));
        if order.iter().enumerate().any(|(to, from)| to != *from) {
            pdfcraft_organize::reorder_pages(doc, &order)?;
        }
    }
    if options.labels && numbers.iter().any(|n| !n.is_empty()) {
        let literal: Vec<String> = order
            .iter()
            .enumerate()
            .map(|(to, from)| {
                if numbers[*from].is_empty() {
                    pages.get(*from).cloned().unwrap_or_else(|| to.saturating_add(1).to_string())
                } else {
                    numbers[*from].clone()
                }
            })
            .collect();
        pdfcraft_organize::set_page_label_ranges(doc, &label_ranges(&literal))?;
    }
    if options.bookmarks {
        let nodes: Vec<OutlineNode> = order
            .iter()
            .enumerate()
            .filter_map(|(to, from)| {
                let title = [numbers[*from].as_str(), titles[*from].as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
                (!title.is_empty()).then(|| OutlineNode {
                    title,
                    page: Some(to),
                    view: None,
                    color: None,
                    italic: false,
                    bold: false,
                    open: false,
                    children: Vec::new(),
                })
            })
            .collect();
        if !nodes.is_empty() {
            pdfcraft_organize::import_outline(doc, &[], 0, &nodes, true)?;
        }
    }
    Ok(())
}

/// Puts `title` on page `page` (0-based) as its sheet title, or takes the title off when it is empty.
fn set_title(doc: &mut Document, page: usize, title: &str) -> Result<(), EditError> {
    let obj = pdfcraft_model::pages(doc).get(page).map(|p| p.obj).ok_or(pdfcraft_organize::OrganizeError::NoSuchPage(page))?;
    let title = clip(title.trim(), MAX_TITLE);
    doc.update_dict(obj, |d| {
        if title.is_empty() {
            d.remove(pdfcraft_annot::classic::TITLE_KEY);
        } else {
            d.set(pdfcraft_annot::classic::TITLE_KEY.to_vec(), pdfcraft_cos::PdfString::text(&title));
        }
    })
    .map_err(pdfcraft_annot::AnnotError::from)?;
    Ok(())
}

/// One page's sheet number and title, as Pages ▸ Sheet numbers and titles or automation set them: `number` becomes
/// the page's label ("" gives it back its page number), `title` its sheet title ("" takes it off); `None` leaves
/// that one alone. All of it or none of it (the caller edits a copy).
pub(crate) fn set_sheet(doc: &mut Document, page: usize, number: Option<&str>, title: Option<&str>) -> Result<(), EditError> {
    let labels = pdfcraft_organize::page_labels(doc)?;
    if page >= labels.len() {
        return Err(pdfcraft_organize::OrganizeError::NoSuchPage(page).into());
    }
    if let Some(number) = number {
        let number = clean_number(number);
        let mut literal = labels;
        literal[page] = if number.is_empty() { page.saturating_add(1).to_string() } else { number };
        pdfcraft_organize::set_page_label_ranges(doc, &label_ranges(&literal))?;
    }
    if let Some(title) = title {
        set_title(doc, page, &clean_title(title))?;
    }
    Ok(())
}

/// The sheet title kept on page `page` (0-based): `/JDPDF_Title`, empty when it has none.
pub fn sheet_title(doc: &Document, page: usize) -> String {
    pdfcraft_model::pages(doc)
        .get(page)
        .and_then(|p| p.dict.get(pdfcraft_annot::classic::TITLE_KEY).and_then(|t| doc.resolve(t).as_string().map(pdfcraft_cos::PdfString::to_text)))
        .unwrap_or_default()
}

/// The label ranges that give page `k` the label `labels[k]`: one range for each run of pages whose label is their own
/// page number, one for each other page.
fn label_ranges(labels: &[String]) -> Vec<LabelRange> {
    let mut ranges: Vec<LabelRange> = Vec::new();
    for (k, label) in labels.iter().enumerate() {
        let own = k.saturating_add(1);
        if *label == own.to_string() {
            if ranges.last().is_some_and(|r| r.style == LabelStyle::Decimal && r.prefix.is_empty()) {
                continue;
            }
            ranges.push(LabelRange { start: k, style: LabelStyle::Decimal, prefix: String::new(), first: u32::try_from(own).unwrap_or(u32::MAX) });
        } else {
            ranges.push(LabelRange { start: k, style: LabelStyle::None, prefix: label.clone(), first: 1 });
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_follows_the_corner_it_sits_in_on_a_page_of_another_size() {
        // A title block 60 x 20 points in the bottom right corner of a 792 x 612 sheet, 30 points in from each edge.
        let seen = SeenBox::new([702.0, 562.0, 762.0, 582.0], 792.0, 612.0);
        assert_eq!(seen.on_page(792.0, 612.0), seen.rect, "a page of the same size takes the box as it is");
        assert_eq!(seen.on_page(793.0, 611.0), seen.rect, "a point or so either way is the same size");
        let [x0, y0, x1, y1] = seen.on_page(1224.0, 792.0);
        assert!((1224.0 - x1 - 30.0).abs() < 0.01 && (792.0 - y1 - 30.0).abs() < 0.01, "the same distance from the edges it is near");
        assert!((x1 - x0 - 60.0).abs() < 0.01 && (y1 - y0 - 20.0).abs() < 0.01, "and the same size");
    }

    #[test]
    fn a_box_in_the_top_left_corner_stays_there_and_corners_are_told_apart_by_the_centre() {
        let top_left = SeenBox::new([20.0, 20.0, 80.0, 40.0], 792.0, 612.0);
        assert_eq!(top_left.on_page(1224.0, 792.0), top_left.rect);
        // Corners given in the other order are the same box.
        assert_eq!(SeenBox::new([80.0, 40.0, 20.0, 20.0], 792.0, 612.0), top_left);
        // Only the axis that differs moves a box that is right of centre but above it.
        let top_right = SeenBox::new([700.0, 20.0, 760.0, 40.0], 792.0, 612.0);
        let [x0, y0, ..] = top_right.on_page(1000.0, 612.0);
        assert!(x0 > 700.0 && (y0 - 20.0).abs() < 0.01);
    }

    #[test]
    fn a_label_in_front_of_the_sheet_number_is_dropped() {
        for (read, number) in [
            ("M-101", "M-101"),
            ("  M-101  ", "M-101"),
            ("SHEET NO. M-101", "M-101"),
            ("Sheet No: M-101", "M-101"),
            ("SHEET NUMBER M-101", "M-101"),
            ("Drawing # M-101", "M-101"),
            ("DWG NUM. M-101", "M-101"),
            ("sheet M-101", "M-101"),
            ("PAGE 3", "3"),
        ] {
            assert_eq!(clean_number(read), number, "{read:?}");
        }
        // A label alone has nothing after it: what was read stays.
        assert_eq!(clean_number("SHEET NO."), "SHEET NO.");
        // "NO" followed by a letter is not the word "No.".
        assert_eq!(clean_number("PAGE NOTES"), "NOTES");
        assert_eq!(clean_number(&"9".repeat(60)).chars().count(), 40);
    }

    #[test]
    fn a_label_in_front_of_the_sheet_title_is_dropped() {
        for (read, title) in [
            ("FIRST FLOOR DUCTWORK PLAN", "FIRST FLOOR DUCTWORK PLAN"),
            ("SHEET TITLE: FIRST FLOOR DUCTWORK PLAN", "FIRST FLOOR DUCTWORK PLAN"),
            ("Drawing Name - Roof Plan", "Roof Plan"),
            ("TITLE ROOF PLAN", "ROOF PLAN"),
            ("Names of the sheets", "Names of the sheets"),
        ] {
            assert_eq!(clean_title(read), title, "{read:?}");
        }
        assert_eq!(clean_title("SHEET TITLE"), "SHEET TITLE");
        assert_eq!(clean_title(&"x".repeat(300)).chars().count(), 200);
    }

    #[test]
    fn sheet_numbers_sort_by_their_numbers_and_pages_without_one_come_last() {
        let mut numbers = ["M-10", "", "m-2", "M-1", "A-100", ""];
        numbers.sort_by(|a, b| sheet_order(a, b));
        assert_eq!(numbers, ["A-100", "M-1", "m-2", "M-10", "", ""]);
        assert_eq!(sheet_order("M-002", "M-2"), Ordering::Equal);
    }

    #[test]
    fn pages_that_keep_their_page_number_share_one_label_range() {
        let labels: Vec<String> = ["1", "M-101", "M-102", "4", "5"].map(String::from).to_vec();
        let ranges = label_ranges(&labels);
        assert_eq!(ranges.iter().map(|r| r.start).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(ranges[3], LabelRange { start: 3, style: LabelStyle::Decimal, prefix: String::new(), first: 4 });
    }
}
