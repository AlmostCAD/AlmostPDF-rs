//! The automation tools on the open documents: `tool.list`, `tool.call` and `doc.export`.
//!
//! The tools are the ones `pdfcraft-cli run` and the MCP server run on files (`crates/automation`),
//! run here on the app's own session, so an agent driving the app (a host page through
//! `window.pdfcraft.request`, or the loopback channel) reads, marks up, measures and reorganizes
//! the documents the person sees, and every change is a step of the same undo list Edit ▸ Undo
//! takes back. What the tools do not do here:
//! - touch files: they get no read or write access (`AutomationRoots::no_access`), so a tool that
//!   names a path is refused. The app opens and saves files itself; `doc.export` hands back the
//!   bytes of a copy (the whole PDF, flattened or not, some of its pages, its comments as FDF, its
//!   measurements as CSV or as the takeoff file) for the host to write.
//! - save over the person's file unless the host says the person confirmed it: `doc_save` needs
//!   `confirmed_by_person: true`, and then runs the app's own Save (the host writes the file on the
//!   web); it never saves to another path.
//! - throw work away: `doc_close` with `discard_changes` is refused.
//! - change a document while a dialog is open over the window.
//!
//! - `tool.list {}`: `{tools: [{name, title, description, input_schema, read_only, destructive}]}`.
//! - `tool.call {name, args?, show?, confirmed_by_person?}`: `{tool, content: [{type: "json", value} |
//!   {type: "png", base64, width, height}], changed, opened, closed}`: the tool's result as it
//!   returns it, and the documents (ids) whose file the call changed, that it opened as new tabs
//!   and that it closed. `show: true` brings the tab of `args.doc` to the front first. A tool's
//!   refusal is the request's error, and changes nothing.
//! - `doc.export {doc, format, pages?, flatten?}`: `{format, name, mime, bytes, base64}`; format
//!   `pdf` (`flatten`: comments burnt into the pages), `extract` (`pages`, 1-based), `fdf`,
//!   `measurements_csv` or `takeoff` (JSON). The document itself is not changed.

use std::sync::Arc;

use base64::Engine as _;
use pdfcraft_automation::file_access::AutomationRoots;
use pdfcraft_automation::{Automation, Content, ToolDef};
use pdfcraft_engine::{DocId, Edit, Session};
use serde_json::{Map, Value, json};

use crate::PdfCraftApp;

/// Tools `tool.call` does not run, and why: they open, write or rename files, or work on files
/// rather than on the documents open in the app.
const NOT_HERE: &[(&str, &str)] = &[
    ("doc_open", "opens a file: the app opens files itself (ui.open, or the host's own open)"),
    ("doc_rename", "renames the person's file on disk"),
    ("doc_batch", "processes files and folders on disk"),
    ("doc_bates_multi", "numbers files on disk"),
    ("doc_combine", "combines files from disk"),
    ("doc_create_multiple", "converts files from disk"),
    ("doc_split", "writes files on disk"),
    ("ocr_recognize_files", "reads files from disk"),
];

/// The methods of this module; `None` for any other.
pub(super) fn handle(app: &mut PdfCraftApp, ctx: &egui::Context, method: &str, p: &Value) -> Option<Result<Value, String>> {
    match method {
        "tool.list" => Some(only(p, method, &[]).map(|()| list())),
        "tool.call" => Some(call(app, ctx, p)),
        "doc.export" => Some(export(app, p)),
        _ => None,
    }
}

fn only(p: &Value, method: &str, allowed: &[&str]) -> Result<(), String> {
    if p.is_null() {
        return Ok(());
    }
    let object = p.as_object().ok_or_else(|| format!("{method}: params must be an object"))?;
    match object.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => {
            Err(format!("{method}: unknown parameter {key:?} ({})", if allowed.is_empty() { "it takes none".into() } else { allowed.join(", ") }))
        }
        None => Ok(()),
    }
}

fn not_here(name: &str) -> Option<&'static str> {
    NOT_HERE.iter().find(|(n, _)| *n == name).map(|(_, why)| *why)
}

/// `tool.list`: the tools `tool.call` runs, with their schemas.
fn list() -> Value {
    let tools: Vec<Value> = pdfcraft_automation::tools()
        .iter()
        .filter(|t| not_here(t.name).is_none())
        .map(|t: &ToolDef| {
            let mut description = t.description.to_string();
            if t.name == "doc_save" {
                description.push_str(" Here: only in place, with the app's own Save, and only with confirmed_by_person: true in the tool.call.");
            }
            json!({ "name": t.name, "title": t.title, "description": description, "input_schema": t.input_schema, "read_only": t.read_only, "destructive": t.destructive })
        })
        .collect();
    json!({ "tools": tools })
}

/// The document a tool's `doc` argument names, when it is a whole number.
fn doc_arg(args: &Map<String, Value>) -> Option<DocId> {
    args.get("doc").and_then(Value::as_u64).map(DocId)
}

/// `tool.call`: one tool on the open documents.
fn call(app: &mut PdfCraftApp, ctx: &egui::Context, p: &Value) -> Result<Value, String> {
    only(p, "tool.call", &["name", "args", "show", "confirmed_by_person"])?;
    let name = p.get("name").and_then(Value::as_str).ok_or("tool.call: missing string parameter name (tool.list lists the tools)")?;
    let def = pdfcraft_automation::tools()
        .into_iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("unknown tool {name:?} (tool.list lists the tools)"))?;
    if let Some(why) = not_here(name) {
        return Err(format!("{name} does not run on the app's open documents: it {why}."));
    }
    let args = match p.get("args") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return Err("tool.call: args must be an object".into()),
    };
    let flag = |key: &str| -> Result<bool, String> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("tool.call: {key} must be true or false")),
        }
    };
    let (show, confirmed) = (flag("show")?, flag("confirmed_by_person")?);
    if !def.read_only && app.modal_open() {
        return Err("A dialog is open in AlmostPDF: it has to be answered or closed before a document can change.".into());
    }
    if name == "doc_close" && args.get("discard_changes").and_then(Value::as_bool) == Some(true) {
        return Err("Closing with discard_changes throws the person's unsaved work away: tool.call does not. The person saves or discards it.".into());
    }
    if show
        && let Some(id) = doc_arg(&args)
        && let Some(i) = app.views.iter().position(|v| v.id == id)
    {
        app.active = Some(i);
    }
    if name == "doc_save" {
        return save(app, ctx, &args, confirmed);
    }
    run(app, ctx, name, &Value::Object(args))
}

/// `doc_save`: the app's own Save of the document, once the person said so.
fn save(app: &mut PdfCraftApp, ctx: &egui::Context, args: &Map<String, Value>, confirmed: bool) -> Result<Value, String> {
    if !confirmed {
        return Err("Saving writes over the person's own file: that is the person's decision. Refused unless confirmed_by_person: true because the person said to save it now.".into());
    }
    if let Some(key) = args.keys().find(|k| k.as_str() != "doc") {
        return Err(format!(
            "doc_save here saves the document in place with the app's own Save and takes only doc, not {key} (doc.export gives the bytes of a copy)."
        ));
    }
    let id = doc_arg(args).ok_or("doc_save needs doc: a document id from doc_list")?;
    let i = app.views.iter().position(|v| v.id == id).ok_or_else(|| format!("no open document with id {} (see doc_list)", id.0))?;
    let doc = app.session.get(id).ok_or_else(|| format!("no open document with id {} (see doc_list)", id.0))?;
    let (name, dirty) = (doc.name.clone(), doc.dirty);
    if !dirty {
        return Ok(json!({ "doc": id.0, "name": name, "saving": false, "note": "it has no unsaved changes" }));
    }
    app.active = Some(i);
    let ran = app.execute(ctx, "file.save");
    Ok(json!({ "doc": id.0, "name": name, "saving": ran }))
}

/// Runs the tool on the app's session and brings the tabs up to date with what it did.
fn run(app: &mut PdfCraftApp, ctx: &egui::Context, name: &str, args: &Value) -> Result<Value, String> {
    let before: Vec<(DocId, Arc<Vec<u8>>)> = app.session.docs().iter().map(|d| (d.id, d.bytes.clone())).collect();
    let tools = app.tools.get_or_insert_with(|| Box::new(Automation::new().with_automation_roots(Some(AutomationRoots::no_access()))));
    let result = tools.call_on(&mut app.session, name, args);
    let (changed, opened, closed) = sync_views(app, ctx, &before);
    let content: Vec<Value> = result
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|c| match c {
            Content::Json(value) => json!({ "type": "json", "value": value }),
            Content::Png { data, width, height } => {
                json!({ "type": "png", "base64": base64::engine::general_purpose::STANDARD.encode(data), "width": width, "height": height })
            }
        })
        .collect();
    let ids = |v: Vec<DocId>| v.into_iter().map(|d| d.0).collect::<Vec<_>>();
    Ok(json!({ "tool": name, "content": content, "changed": ids(changed), "opened": ids(opened), "closed": ids(closed) }))
}

/// After a tool: the tabs of documents whose file changed are told so (pages, comments and the
/// page store are read again), a document the tool opened gets a tab, and the tab of one it
/// closed goes. Returns those documents.
fn sync_views(app: &mut PdfCraftApp, ctx: &egui::Context, before: &[(DocId, Arc<Vec<u8>>)]) -> (Vec<DocId>, Vec<DocId>, Vec<DocId>) {
    let mut changed = Vec::new();
    for (id, bytes) in before {
        if let Some(doc) = app.session.get(*id)
            && !Arc::ptr_eq(bytes, &doc.bytes)
        {
            changed.push(*id);
        }
    }
    for view in app.views.iter_mut() {
        if changed.contains(&view.id)
            && let Some(doc) = app.session.get(view.id)
        {
            view.document_changed(ctx, &doc.info);
        }
    }
    let closed: Vec<DocId> = before.iter().map(|(id, _)| *id).filter(|id| app.session.get(*id).is_none()).collect();
    while let Some(i) = app.views.iter().position(|v| closed.contains(&v.id)) {
        app.close_tab(i);
    }
    let opened: Vec<DocId> = app.session.docs().iter().map(|d| d.id).filter(|id| !before.iter().any(|(b, _)| b == id)).collect();
    for id in &opened {
        if app.views.iter().any(|v| v.id == *id) {
            continue;
        }
        app.session.set_reading_colors(*id, app.reading_colors);
        if let Some(doc) = app.session.get(*id) {
            let mut view = crate::DocView::new(*id, &doc.info, app.view_defaults, app.highlight_fields);
            if app.full_screen() {
                view.enter_full_screen(app.full_screen_fill);
            }
            app.views.push(view);
            app.active = Some(app.views.len() - 1);
        }
    }
    (changed, opened, closed)
}

/// `doc.export`: the bytes of a copy of a document, for the host to write.
fn export(app: &PdfCraftApp, p: &Value) -> Result<Value, String> {
    only(p, "doc.export", &["doc", "format", "pages", "flatten"])?;
    let id = p.get("doc").and_then(Value::as_u64).map(DocId).ok_or("doc.export needs doc: a document id from doc_list")?;
    let doc = app.session.get(id).ok_or_else(|| format!("no open document with id {} (see doc_list)", id.0))?;
    let format = p.get("format").and_then(Value::as_str).ok_or("doc.export needs format: pdf, extract, fdf, measurements_csv or takeoff")?;
    let flatten = match p.get("flatten") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) if format == "pdf" => *b,
        Some(_) => return Err("flatten is true or false, and only for format pdf".into()),
    };
    if p.get("pages").is_some_and(|v| !v.is_null()) && format != "extract" {
        return Err("pages is only for format extract".into());
    }
    let (bytes, mime): (Vec<u8>, &str) = match format {
        "pdf" if flatten => (flattened(&doc.name, doc.bytes.clone())?, "application/pdf"),
        "pdf" => (doc.bytes.as_ref().clone(), "application/pdf"),
        "extract" => {
            let count = doc.info.pages.len();
            let list =
                p.get("pages").and_then(Value::as_array).filter(|l| !l.is_empty()).ok_or("format extract needs pages: 1-based page numbers")?;
            let pages = list
                .iter()
                .map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| (1..=count).contains(n)).map(|n| n - 1))
                .collect::<Option<Vec<usize>>>()
                .ok_or_else(|| format!("pages must be page numbers from 1 to {count}"))?;
            (app.session.extract(id, &pages).map_err(|e| e.to_string())?.as_ref().clone(), "application/pdf")
        }
        "fdf" => (app.session.export_data(id, pdfcraft_engine::DataFormat::Fdf, true, false).map_err(|e| e.to_string())?, "application/vnd.fdf"),
        "measurements_csv" => (pdfcraft_engine::measure::csv_listing(&doc.measurements()?).into_bytes(), "text/csv"),
        "takeoff" => (doc.takeoff_json()?.0.into_bytes(), "application/json"),
        other => return Err(format!("unknown format {other:?} (pdf, extract, fdf, measurements_csv, takeoff)")),
    };
    Ok(
        json!({ "format": format, "name": doc.name, "mime": mime, "bytes": bytes.len(), "base64": base64::engine::general_purpose::STANDARD.encode(&bytes) }),
    )
}

/// The document's file with its comments burnt into the pages, made in a session of its own so
/// the open document and its undo list are not touched.
fn flattened(name: &str, bytes: Arc<Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut scratch = Session::new();
    let id = scratch.open_new(name, bytes).map_err(|e| e.to_string())?;
    scratch.apply(id, Edit::Flatten { comments: true, fields: false }).map_err(|e| e.to_string())?;
    scratch.get(id).map(|d| d.bytes.as_ref().clone()).ok_or_else(|| "the flattened copy could not be made".into())
}
