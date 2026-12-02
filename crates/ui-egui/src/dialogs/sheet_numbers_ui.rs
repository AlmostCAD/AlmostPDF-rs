//! Pages ▸ Sheet numbers and titles: a drawing set's title block carries each sheet's number and title in the same
//! place. The window asks for a box dragged on one page round the number (and round the title); the text in that
//! spot is read on every page, shown in a table to correct, and put on the pages as labels, bookmarks and their order.
//!
//! The window is not modal, so the page stays in view and takes the drag: while a box is being picked the Crop
//! tool's drag is lent to the window ([`PageSession::sheet_pick`](crate::canvas::PageSession)). The window belongs to
//! one document as it was when the window opened: any edit of it closes the window.

use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Props as _, Scroll, Show as _, ShowContainer as _, clicked};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, HeldAnswer, HeldOk, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::form::{Field, FieldGroup};
use craft::ui::layout_components::Stack;
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::memory::{SaveKey, saved_value, set_saved_value};
use craft::ui::runtime::overlay::CloseReason;
use craft::ui::text::TextField;
use egui::{Context, Ui};
use pdfcraft_engine::{DocId, Edit, SeenBox, SheetOptions, SheetRow, sheet_numbers};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::{PdfCraftApp, QuickTool, i18n};

/// Where the two boxes are kept for the next time the window opens (the app's settings file).
const SAVED: SaveKey = SaveKey::new("pdfcraft.sheet_numbers");

/// Which box is being picked on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    Number,
    Title,
}

/// The two boxes as they are kept: each is [x0, y0, x1, y1, page width, page height], or empty when not set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct SavedBoxes {
    number: Vec<f32>,
    title: Vec<f32>,
}

fn pack(b: Option<SeenBox>) -> Vec<f32> {
    b.map(|b| vec![b.rect[0], b.rect[1], b.rect[2], b.rect[3], b.width, b.height]).unwrap_or_default()
}

fn unpack(v: &[f32]) -> Option<SeenBox> {
    match *v {
        [a, b, c, d, w, h] if [a, b, c, d, w, h].iter().all(|n| n.is_finite()) && w > 0.0 && h > 0.0 => Some(SeenBox::new([a, b, c, d], w, h)),
        _ => None,
    }
}

/// What one page's row says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowDraft {
    pub number: String,
    pub title: String,
    /// The text of the page has been read (or could not be).
    pub done: bool,
    /// A sheet number was read on the page, as opposed to typed.
    pub read: bool,
}

/// What the window holds.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetsDraft {
    pub doc: DocId,
    generation: u64,
    pub number: Option<SeenBox>,
    pub title: Option<SeenBox>,
    /// The page each box was picked on, 0-based, for the notes under the buttons.
    number_page: Option<usize>,
    title_page: Option<usize>,
    pub rows: Vec<RowDraft>,
    /// What the pages carry already (their sheet numbers and titles): the rows start from it, and a page where
    /// nothing is read keeps it.
    base: Vec<RowDraft>,
    pub options: SheetOptions,
    picking: Option<Pick>,
}

impl Default for SheetsDraft {
    fn default() -> Self {
        SheetsDraft {
            doc: DocId(0),
            generation: 0,
            number: None,
            title: None,
            number_page: None,
            title_page: None,
            rows: Vec::new(),
            base: Vec::new(),
            options: SheetOptions::default(),
            picking: None,
        }
    }
}

impl SheetsDraft {
    /// Reads every page again: the rows start empty and the pages' text fills them as it arrives.
    fn restart(&mut self) {
        let count = self.rows.len();
        self.rows = (0..count).map(|i| self.base.get(i).cloned().unwrap_or_default()).collect();
        // With no number box there is nothing to read.
        if self.number.is_none() {
            for r in &mut self.rows {
                r.done = true;
            }
        }
    }

    fn reading(&self) -> bool {
        self.number.is_some() && self.rows.iter().any(|r| !r.done)
    }

    fn pages_read(&self) -> usize {
        self.rows.iter().filter(|r| r.done).count()
    }

    /// The pages with a sheet number, read or typed.
    pub fn numbered(&self) -> usize {
        self.rows.iter().filter(|r| !r.number.trim().is_empty()).count()
    }

    fn sheets(&self) -> Vec<SheetRow> {
        self.rows.iter().enumerate().map(|(page, r)| SheetRow { page, number: r.number.clone(), title: r.title.clone() }).collect()
    }
}

/// The window, held as an open dialog of `app.dialogs`.
pub struct SheetNumbersDialog {
    draft: SheetsDraft,
    held: HeldAnswer<SheetsDraft>,
}

impl StackDialog for SheetNumbersDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        dialog_id("sheet-numbers")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let measuring = craft::ui::runtime::measure::active(ui.ctx());
        let finish = self.held.is_accepted();
        let SheetNumbersDialog { draft, held } = self;
        let waiting = held.is_waiting();
        let refusal = held.refusal().map(|(reason, _)| reason.clone());
        let can_apply = draft.numbered() > 0;
        let shown = FormDialog::new(tl!("Sheet numbers and titles").to_owned(), Bind::bound(&mut *draft))
            .ok_label(tl!("Apply").to_owned())
            .enter_confirms(false)
            .accept_stays_open(true)
            .ok_enabled(!waiting && can_apply)
            .shaped(|dialog| dialog.modeless())
            .show(ui, |ui, cx, values| {
                // A measuring run closes nothing: the real run of the pass makes the close.
                if finish && !measuring {
                    cx.request_close_as(CloseReason::Activated);
                }
                body(ui, values, refusal.as_ref());
                true
            });
        if shown.picked == Some(0) && !waiting && draft.numbered() > 0 {
            held.file(draft.clone());
        }
        match shown.closed {
            Some(CloseReason::Activated) if finish => Some(held.finish().map_or(DialogResult::Cancel, |_| DialogResult::Ok(()))),
            Some(_) => Some(DialogResult::Cancel),
            None => None,
        }
    }

    fn held_state(&self) -> Option<HeldOk> {
        self.held.state()
    }

    fn confirm(&mut self, _: &Context) -> Option<()> {
        if self.held.is_accepted() {
            return self.held.finish().map(|_| ());
        }
        if !self.held.is_waiting() && self.draft.numbered() > 0 {
            let draft = self.draft.clone();
            self.held.file(draft);
        }
        None
    }

    /// The boxes, what was read and typed on every page, the options and how far the reading has come.
    fn json_fields(&self) -> Option<Json> {
        let d = &self.draft;
        let rect = |b: &Option<SeenBox>| b.map(|b| json!({ "rect": b.rect, "page_width": b.width, "page_height": b.height }));
        Some(json!({
            "number_box": rect(&d.number),
            "title_box": rect(&d.title),
            "picking": d.picking.map(|p| if p == Pick::Number { "number" } else { "title" }),
            "pages_read": d.pages_read(),
            "pages": d.rows.iter().enumerate().map(|(i, r)| json!({ "page": i + 1, "sheet_number": r.number, "title": r.title, "read": r.read })).collect::<Vec<_>>(),
            "labels": d.options.labels,
            "bookmarks": d.options.bookmarks,
            "sort": d.options.sort,
        }))
    }
}

/// The window's controls.
fn body(ui: &mut Ui, d: &mut SheetsDraft, refusal: Option<&Label>) {
    Stack::new().show(ui, |ui, _| {
        Text::new(tl!("Drag a box around the sheet number on one title block, and AlmostPDF reads that spot on every page. Do the same for the sheet title if you want it.").to_owned()).show(ui);
        // One group, so the two boxes' captions take one width and their buttons line up.
        FieldGroup::new(tl!("Boxes").to_owned()).show(ui, |ui, _| {
            pick_box(ui, d, Pick::Number);
            pick_box(ui, d, Pick::Title);
        });
        if d.picking.is_some() {
            Notice::new(Tone::Info, tl!("Drag a box on the page.").to_owned()).layout(NoticeLayout::Inline).show(ui);
        }
        if d.number.is_some() {
            let note = if d.reading() {
                i18n::fmt(tl!("Reading page {n} of {total}…"), &[("n", &(d.pages_read() + 1).min(d.rows.len()).to_string()), ("total", &d.rows.len().to_string())])
            } else {
                let n = d.numbered();
                i18n::trn(i18n::current(), n as u64, "Sheet numbers on {n} page", "Sheet numbers on {n} pages")
            };
            Text::new(note).show(ui);
            table(ui, d);
        }
        FieldGroup::new(tl!("Use them for").to_owned()).show(ui, |ui, _| {
            Checkbox::new(Bind::bound(&mut d.options.labels)).label(tl!("Page labels (the page list and Go To show M-101, not 1)")).show(ui);
            Checkbox::new(Bind::bound(&mut d.options.bookmarks)).label(tl!("A bookmark per sheet")).show(ui);
            Checkbox::new(Bind::bound(&mut d.options.sort)).label(tl!("Sort the pages by sheet number")).show(ui);
        });
        if d.options.bookmarks {
            Text::new(tl!("The document's bookmarks are replaced by one bookmark per sheet.").to_owned()).shade(Shade::Muted).show(ui);
        }
        if let Some(reason) = refusal {
            Notice::new(Tone::Bad, reason.clone()).layout(NoticeLayout::Inline).show(ui);
        }
    });
}

/// One box's note and its buttons.
fn pick_box(ui: &mut Ui, d: &mut SheetsDraft, which: Pick) {
    let (title, set, page) = match which {
        Pick::Number => (tl!("Sheet number"), d.number.is_some(), d.number_page),
        Pick::Title => (tl!("Sheet title (optional)"), d.title.is_some(), d.title_page),
    };
    let status = match (set, page) {
        (true, Some(p)) => i18n::fmt(tl!("Box set on page {n}"), &[("n", &(p + 1).to_string())]),
        (true, None) => tl!("Box set").to_owned(),
        _ => tl!("No box yet").to_owned(),
    };
    // The box's name is the caption beside its note and buttons: a group's name alone is not shown.
    Field::new(title.to_owned()).show(ui, |ui, _| {
        Stack::new().show(ui, |ui, _| {
            Text::new(status.clone()).show(ui);
            let picking = d.picking == Some(which);
            let label = match (picking, set) {
                (true, _) => tl!("Stop picking"),
                (false, true) => tl!("Pick the box again"),
                (false, false) => tl!("Pick the box on the page"),
            };
            if clicked(&Button::new(label.to_owned()).show(ui)) {
                d.picking = if picking { None } else { Some(which) };
            }
            if set && which == Pick::Title && clicked(&Button::new(tl!("Clear the title box").to_owned()).show(ui)) {
                d.title = None;
                d.title_page = None;
                d.restart();
            }
        })
    });
}

/// One row per page: its number and what was read, both to correct.
fn table(ui: &mut Ui, d: &mut SheetsDraft) {
    Stack::new().scroll(Scroll::vertical()).show(ui, |ui, _| {
        // One group, so every row's label takes the widest label's width and the fields line up.
        FieldGroup::new(tl!("Sheets").to_owned()).show(ui, |ui, _| {
            for (i, row) in d.rows.iter_mut().enumerate() {
                let page = (i + 1).to_string();
                let number = i18n::fmt(tl!("Page {n} sheet number"), &[("n", &page)]);
                let title = i18n::fmt(tl!("Page {n} title"), &[("n", &page)]);
                Field::new(number.clone()).id_salt(("sheet number", i)).show(ui, |ui, _| {
                    TextField::new(number.clone(), Bind::bound(&mut row.number)).show(ui);
                });
                Field::new(title.clone()).id_salt(("sheet title", i)).show(ui, |ui, _| {
                    TextField::new(title.clone(), Bind::bound(&mut row.title)).show(ui);
                });
                if row.done && row.number.trim().is_empty() {
                    Text::new(tl!("No sheet number read here — type one, or leave it empty to keep the page number").to_owned())
                        .shade(Shade::Muted)
                        .show(ui);
                }
            }
        });
    });
}

impl PdfCraftApp {
    /// Opens Pages ▸ Sheet numbers and titles over the active document, with the boxes of the last time.
    pub fn open_sheet_numbers(&mut self, ctx: &Context) {
        let Some((i, id)) = self.active_ids() else { return };
        let Some((count, generation)) = self.session.get(id).map(|d| (d.info.pages.len(), d.edit_generation())) else { return };
        // The sheet numbers and titles the pages carry already.
        let base: Vec<RowDraft> = self
            .session
            .get(id)
            .map(|d| {
                d.info
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| RowDraft {
                        number: if p.label == (i + 1).to_string() { String::new() } else { p.label.clone() },
                        title: d.info.sheet_titles.get(i).cloned().unwrap_or_default(),
                        ..RowDraft::default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let saved = saved_value::<SavedBoxes>(ctx, &SAVED);
        let mut draft = SheetsDraft {
            doc: id,
            generation,
            number: unpack(&saved.number),
            title: unpack(&saved.title).filter(|_| unpack(&saved.number).is_some()),
            rows: vec![RowDraft::default(); count],
            base,
            ..SheetsDraft::default()
        };
        draft.restart();
        // The page takes the drag; the Organize grid has no page to drag on.
        self.views[i].organize = false;
        crate::dialogs::host::open(self, SheetNumbersDialog { draft, held: HeldAnswer::new() });
    }

    /// Sets a box as a drag on `page` (0-based) would: `rect` in points from the page's top-left (tests and automation).
    pub fn set_sheet_box(&mut self, ctx: &Context, title: bool, page: usize, rect: [f32; 4]) -> bool {
        let Some(doc) = self.dialogs.get::<SheetNumbersDialog>().map(|d| d.draft.doc) else { return false };
        let Some(info) = self.session.get(doc).and_then(|d| d.info.pages.get(page)) else { return false };
        let seen = SeenBox::new(rect, info.width, info.height);
        let Some(dialog) = self.dialogs.get_mut::<SheetNumbersDialog>() else { return false };
        let d = &mut dialog.draft;
        if title {
            (d.title, d.title_page) = (Some(seen), Some(page));
        } else {
            (d.number, d.number_page) = (Some(seen), Some(page));
        }
        d.picking = None;
        d.restart();
        set_saved_value(ctx, &SAVED, SavedBoxes { number: pack(d.number), title: pack(d.title) });
        true
    }
}

/// Stops lending the drag and the text layers when the window is not there, closes the window when its document is
/// no longer what it was opened on, takes a picked box, reads the pages whose text has arrived and applies the sheet
/// numbers when asked to; once per pass from the dialogs' results.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &Context) {
    let Some(dialog) = app.dialogs.get::<SheetNumbersDialog>() else {
        for v in &mut app.views {
            v.session.sheet_pick = None;
            v.session.sheet_picked = None;
            v.session.sheet_wanted = false;
        }
        return;
    };
    let (doc, generation) = (dialog.draft.doc, dialog.draft.generation);
    let view = app.views.iter().position(|v| v.id == doc);
    let belongs = view.is_some()
        && app.active_ids().map(|(_, id)| id) == Some(doc)
        && app.session.get(doc).is_some_and(|d| d.edit_generation() == generation && d.allows_modification());
    let Some(view) = view.filter(|_| belongs) else {
        app.dialogs.cancel::<SheetNumbersDialog>(ctx);
        return;
    };

    // The drag: lent while a box is being picked, and given back when the tool is changed under it.
    let picking = app.dialogs.get::<SheetNumbersDialog>().and_then(|d| d.draft.picking);
    match picking {
        Some(which) => {
            let armed = app.views[view].session.sheet_pick;
            if armed.is_some() && app.quick_tool != QuickTool::Crop {
                app.views[view].session.sheet_pick = None;
                if let Some(d) = app.dialogs.get_mut::<SheetNumbersDialog>() {
                    d.draft.picking = None;
                }
            } else if armed != Some(which) {
                app.views[view].session.sheet_pick = Some(which);
                app.quick_tool = QuickTool::Crop;
                match which {
                    Pick::Number => app.notify_tr("Drag a box around the sheet number on a page"),
                    Pick::Title => app.notify_tr("Drag a box around the sheet title on a page"),
                }
            }
        }
        None => {
            // Picking stopped from the window: the Crop tool it lent goes back to Select.
            if app.views[view].session.sheet_pick.take().is_some() && app.quick_tool == QuickTool::Crop {
                app.quick_tool = QuickTool::Select;
            }
        }
    }
    if let Some((which, page, rect)) = app.views[view].session.sheet_picked.take() {
        app.set_sheet_box(ctx, which == Pick::Title, page, rect);
        // The box is set: the drag goes back to selecting, not cropping.
        if app.quick_tool == QuickTool::Crop {
            app.quick_tool = QuickTool::Select;
        }
    }

    // Reading: every page's text is asked for while some page waits, and each page is read once its text is here.
    let Some(dialog) = app.dialogs.get_mut::<SheetNumbersDialog>() else { return };
    let d = &mut dialog.draft;
    let session = &mut app.views[view].session;
    session.sheet_wanted = d.reading();
    if let Some(number) = d.number.filter(|_| d.reading()) {
        let title = d.title;
        let pages: Vec<(f32, f32)> = app.session.get(doc).map(|x| x.info.pages.iter().map(|p| (p.width, p.height)).collect()).unwrap_or_default();
        for (page, row) in d.rows.iter_mut().enumerate().filter(|(_, r)| !r.done) {
            let (Some(&(w, h)), failed) = (pages.get(page), session.text_failed.contains(&page)) else { continue };
            if let Some(text) = session.texts.get(&page) {
                let (read_number, read_title) = sheet_numbers::read_page(text, w, h, &number, title.as_ref());
                row.read = !read_number.is_empty();
                // A page where nothing is read keeps what it carries.
                if !read_number.is_empty() {
                    row.number = read_number;
                }
                if !read_title.is_empty() {
                    row.title = read_title;
                }
                row.done = true;
            } else if failed {
                row.done = true;
            }
        }
        session.sheet_wanted = d.reading();
    }

    // Apply.
    let Some(dialog) = app.dialogs.get_mut::<SheetNumbersDialog>() else { return };
    let Some(draft) = dialog.held.take() else { return };
    let numbered = draft.numbered();
    let options = draft.options;
    let applied = app.apply_edit(ctx, Edit::SheetNumbers { sheets: draft.sheets(), options });
    if applied {
        set_saved_value(ctx, &SAVED, SavedBoxes { number: pack(draft.number), title: pack(draft.title) });
        let mut notice = i18n::trn(i18n::current(), numbered as u64, "Sheet numbers on {n} page", "Sheet numbers on {n} pages");
        if options.sort {
            notice.push_str(&format!(" — {}", tl!("pages sorted")));
        }
        if options.bookmarks {
            notice.push_str(&format!(" — {}", tl!("a bookmark per sheet")));
        }
        app.notify(notice);
    }
    if let Some(dialog) = app.dialogs.get_mut::<SheetNumbersDialog>() {
        dialog.held.answer(if applied { Ok(()) } else { Err(tl!("The sheet numbers could not be applied.").to_owned().into()) });
    }
}
