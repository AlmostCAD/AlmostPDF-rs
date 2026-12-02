//! Sheet Numbers & Titles: read the sheet number and title at one place on every page, and use them as page labels,
//! bookmarks and the pages' order.

use pdfcraft_engine::{Edit, SeenBox, SheetOptions, SheetRow, sheet_numbers};
use serde_json::json;

use super::error::{Result, ToolError, failed};
use super::json::Args;
use super::{Automation, Value};

impl Automation {
    /// The box a tool argument names, as it is seen on the page `on` (1-based) the boxes were drawn on.
    fn sheet_box(&self, a: &Args, key: &str, on: usize) -> Result<Option<SeenBox>> {
        let Some(rect) = a.nums::<4>(key)? else { return Ok(None) };
        let info = self.doc(a)?.info.pages.get(on).ok_or_else(|| ToolError::InvalidArgs(format!("page {} is out of range", on.saturating_add(1))))?;
        Ok(Some(SeenBox::new(rect.map(|v| v as f32), info.width, info.height)))
    }

    /// What every page's title block says: the rows, and which pages gave a sheet number.
    fn sheets_read(&mut self, a: &Args) -> Result<Vec<SheetRow>> {
        let on = match a.opt_int("page")? {
            Some(p) if p >= 1 => usize::try_from(p - 1).unwrap_or(usize::MAX),
            Some(p) => return Err(ToolError::InvalidArgs(format!("page {p} is out of range"))),
            None => 0,
        };
        let number = self.sheet_box(a, "number_box", on)?.ok_or_else(|| Args::missing("number_box"))?;
        let title = self.sheet_box(a, "title_box", on)?;
        let doc = self.doc_to_copy(a)?;
        let (id, sizes): (_, Vec<(f32, f32)>) = (doc.id, doc.info.pages.iter().map(|p| (p.width, p.height)).collect());
        let pages: Vec<usize> = (0..sizes.len()).collect();
        let texts = self.page_texts(id, &pages)?;
        // Without a title box a page keeps the title it has (as the classic's window keeps it).
        let kept: Vec<String> = self.doc(a)?.info.sheet_titles.clone();
        Ok(texts
            .iter()
            .zip(&sizes)
            .enumerate()
            .map(|(page, (text, (w, h)))| {
                let (number, read) = sheet_numbers::read_page(text, *w, *h, &number, title.as_ref());
                let title = if read.is_empty() { kept.get(page).cloned().unwrap_or_default() } else { read };
                SheetRow { page, number, title }
            })
            .collect())
    }

    fn sheet_json(rows: &[SheetRow]) -> Value {
        json!(
            rows.iter()
                .map(|r| json!({ "page": r.page + 1, "sheet_number": r.number, "title": r.title, "read": !r.number.is_empty() }))
                .collect::<Vec<_>>()
        )
    }

    /// `sheet_numbers_read`: what each page's title block says, changing nothing.
    pub(crate) fn sheet_numbers_read(&mut self, a: &Args) -> Result<Value> {
        let rows = self.sheets_read(a)?;
        Ok(json!({ "pages": Self::sheet_json(&rows), "pages_with_a_sheet_number": rows.iter().filter(|r| !r.number.is_empty()).count() }))
    }

    /// `sheet_numbers`: read the title blocks, take the typed changes, and apply the sheet numbers as one undo step.
    pub(crate) fn sheet_numbers(&mut self, a: &Args) -> Result<Value> {
        let mut rows = self.sheets_read(a)?;
        // Typed changes: a page whose number was empty can be given one, a wrong one corrected.
        if let Some(changes) = a.get("sheets") {
            let list = changes.as_array().ok_or_else(|| ToolError::InvalidArgs("sheets must be an array of {page, sheet_number?, title?}".into()))?;
            for change in list {
                let page = change.get("page").and_then(Value::as_u64).filter(|p| *p >= 1).and_then(|p| usize::try_from(p - 1).ok());
                let row = page.and_then(|p| rows.get_mut(p)).ok_or_else(|| ToolError::InvalidArgs("sheets: page is out of range".into()))?;
                if let Some(n) = change.get("sheet_number").and_then(Value::as_str) {
                    row.number = n.to_owned();
                }
                if let Some(t) = change.get("title").and_then(Value::as_str) {
                    row.title = t.to_owned();
                }
            }
        }
        let options = SheetOptions {
            labels: a.opt_bool("labels")?.unwrap_or(true),
            bookmarks: a.opt_bool("bookmarks")?.unwrap_or(false),
            sort: a.opt_bool("sort")?.unwrap_or(false),
        };
        let numbered = rows.iter().filter(|r| !r.number.is_empty()).count();
        if numbered == 0 {
            return Err(failed("no sheet number was read on any page: nothing was changed (see sheet_numbers_read)"));
        }
        let mut out = self.apply(a, Edit::SheetNumbers { sheets: rows.clone(), options })?;
        let mut notice = format!("Sheet numbers on {numbered} pages");
        if options.sort {
            notice.push_str(" — pages sorted");
        }
        if options.bookmarks {
            notice.push_str(" — a bookmark per sheet");
        }
        out["pages"] = Self::sheet_json(&rows);
        out["applied"] =
            json!({ "pages_with_a_sheet_number": numbered, "labels": options.labels, "bookmarks": options.bookmarks, "sorted": options.sort });
        out["notice"] = json!(notice);
        out["labels"] = json!(self.doc(a)?.info.pages.iter().map(|p| p.label.clone()).collect::<Vec<_>>());
        Ok(out)
    }

    /// `sheet_set`: one page's sheet number (its page label) and sheet title, as one undo step. A number another page
    /// carries is refused.
    pub(crate) fn sheet_set(&mut self, a: &Args) -> Result<Value> {
        let page = self.page(a)?;
        let number = a.opt_str("sheet_number")?.map(str::trim);
        let title = a.opt_str("title")?.map(str::trim);
        if number.is_none() && title.is_none() {
            return Err(ToolError::InvalidArgs("sheet_set needs sheet_number and/or title (\"\" takes one off)".into()));
        }
        if let Some(n) = number.filter(|n| !n.is_empty()) {
            let n = sheet_numbers::clean_number(n);
            let info = &self.doc(a)?.info;
            if let Some(twin) =
                info.pages.iter().enumerate().find(|(i, p)| *i != page && p.label.eq_ignore_ascii_case(&n) && p.label != (i + 1).to_string())
            {
                return Err(failed(format!("page {} carries the sheet number {n} already", twin.0 + 1)));
            }
        }
        let mut out = self.apply(a, Edit::SetSheet { page, number: number.map(str::to_owned), title: title.map(str::to_owned) })?;
        let info = &self.doc(a)?.info;
        out["page"] = json!(page + 1);
        out["label"] = json!(info.pages.get(page).map(|p| p.label.clone()));
        out["title"] = json!(info.sheet_titles.get(page).filter(|t| !t.is_empty()));
        Ok(out)
    }
}
