//! The automation tools on the app's open documents through the control channel (`tool.list`,
//! `tool.call`, `doc.export`): what a host page's AI control does with the open drawing set. Each
//! change shows in the app's tab and is a step of the document's own undo list.

use egui_kittest::Harness;
use pdfcraft_render::PageRenderer;
use pdfcraft_ui_egui::PdfCraftApp;
use serde_json::{Value, json};

use crate::control::{ControlClient, call, new_app, ok};

/// A made-up two-sheet set, 612 x 792 points: each sheet has its number in the title block at the
/// bottom right (M-101, M-102) and a line of plan text near the top.
fn drawing_set() -> Vec<u8> {
    let n = 2;
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 612 792] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        let body = format!("BT /F1 14 Tf 72 700 Td (SUPPLY DUCT RUN {}) Tj ET BT /F1 12 Tf 520 40 Td (M-10{}) Tj ET", i + 1, i + 1);
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn harness() -> (Harness<'static, PdfCraftApp>, ControlClient, u64) {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.attach_control(craft::automation::ControlChannel::new(rx), None);
        app.open_bytes(&egui::Context::default(), "Sample Set.pdf", None, drawing_set()).unwrap();
        app
    });
    h.run_steps(4);
    let doc = ok(&mut h, &tx, "ui.state", json!({}))["documents"][0]["doc"].as_u64().expect("the set is open");
    (h, tx, doc)
}

/// The JSON a tool returned (its first JSON part), and the call's whole answer.
fn tool(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient, name: &str, args: Value) -> (Value, Value) {
    let answer = ok(h, c, "tool.call", json!({ "name": name, "args": args }));
    let value = answer["content"].as_array().and_then(|parts| parts.iter().find(|p| p["type"] == "json")).map(|p| p["value"].clone());
    (value.unwrap_or(Value::Null), answer)
}

fn comments(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient, doc: u64) -> usize {
    tool(h, c, "comment_list", json!({ "doc": doc })).0["count"].as_u64().expect("comment_list counts") as usize
}

fn measurements(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient, doc: u64) -> Vec<Value> {
    tool(h, c, "measure_list", json!({ "doc": doc })).0["measurements"].as_array().cloned().unwrap_or_default()
}

fn labels(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient, doc: u64) -> Vec<String> {
    let info = tool(h, c, "doc_info", json!({ "doc": doc })).0;
    info["pages"].as_array().expect("doc_info lists pages").iter().map(|p| p["label"].as_str().unwrap_or_default().to_string()).collect()
}

fn dirty(h: &mut Harness<'static, PdfCraftApp>, c: &ControlClient) -> bool {
    ok(h, c, "ui.state", json!({}))["documents"][0]["dirty"] == true
}

fn inside_page(r: &Value) -> bool {
    let v: Vec<f64> = r.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    v.len() == 4 && v[0] >= 0.0 && v[1] >= 0.0 && v[2] <= 612.0 && v[3] <= 792.0 && v[0] < v[2] && v[1] < v[3]
}

#[test]
fn tool_list_offers_the_tools_for_open_documents_only() {
    let (mut h, c, _) = harness();
    let listed = ok(&mut h, &c, "tool.list", json!({}));
    let names: Vec<&str> = listed["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    for wanted in ["text_find", "text_lines", "comment_add", "measure_distance", "sheet_numbers", "edit_undo", "doc_save"] {
        assert!(names.contains(&wanted), "{wanted} is listed");
    }
    assert!(!names.contains(&"doc_open"), "a tool that opens files from disk is not offered");
    let find = listed["tools"].as_array().unwrap().iter().find(|t| t["name"] == "text_find").unwrap();
    assert!(find["input_schema"]["properties"]["query"].is_object(), "each tool comes with its schema");
    let refused = call(&mut h, &c, "tool.call", json!({ "name": "doc_open", "args": { "path": "/tmp/x.pdf" } }));
    assert!(refused.is_err_and(|e| e.contains("does not run")));
}

#[test]
fn find_and_text_read_the_open_document() {
    let (mut h, c, doc) = harness();
    let (found, answer) = tool(&mut h, &c, "text_find", json!({ "doc": doc, "query": "supply duct" }));
    let matches = found["matches"].as_array().expect("matches");
    assert_eq!(matches.len(), 2, "one hit on each sheet: {found}");
    assert!(matches.iter().all(|m| m["rects"].as_array().is_some_and(|r| !r.is_empty() && r.iter().all(inside_page))));
    assert!(answer["changed"].as_array().unwrap().is_empty(), "reading changes nothing");
    let (lines, _) = tool(&mut h, &c, "text_lines", json!({ "doc": doc, "page": 2 }));
    let line =
        lines["lines"].as_array().unwrap().iter().find(|l| l["text"].as_str().is_some_and(|t| t.contains("RUN 2"))).expect("page 2's own line");
    assert!(inside_page(&line["rect"]));
    // The title block's number is lower on the page than the plan text (y goes down).
    let number = lines["lines"].as_array().unwrap().iter().find(|l| l["text"] == "M-102").expect("the sheet number is a line");
    assert!(number["rect"][1].as_f64() > line["rect"][3].as_f64());
    assert!(!dirty(&mut h, &c));
}

#[test]
fn a_markup_is_one_step_of_the_documents_undo_list() {
    let (mut h, c, doc) = harness();
    assert_eq!(comments(&mut h, &c, doc), 0);
    let (added, answer) = tool(
        &mut h,
        &c,
        "comment_add",
        json!({ "doc": doc, "page": 1, "type": "cloud", "points": [[60, 60], [300, 60], [300, 200], [60, 200]], "color": "red" }),
    );
    assert!(added["comment"]["index"].as_u64().is_some(), "the new markup is named: {added}");
    assert_eq!(answer["changed"], json!([doc]));
    assert_eq!(comments(&mut h, &c, doc), 1);
    assert!(dirty(&mut h, &c), "the tab shows the unsaved change");
    // The app's own Undo takes the tool's change back: one list.
    ok(&mut h, &c, "ui.command", json!({ "id": "edit.undo" }));
    h.run_steps(2);
    assert_eq!(comments(&mut h, &c, doc), 0);
    ok(&mut h, &c, "ui.command", json!({ "id": "edit.redo" }));
    h.run_steps(2);
    assert_eq!(comments(&mut h, &c, doc), 1);
    // And the tool's undo takes it back as well.
    let (undone, _) = tool(&mut h, &c, "edit_undo", json!({ "doc": doc }));
    assert!(undone["undone"].is_string());
    assert_eq!(comments(&mut h, &c, doc), 0);
}

#[test]
fn a_measurement_takes_the_scale_set_on_the_page() {
    let (mut h, c, doc) = harness();
    tool(&mut h, &c, "measure_scale", json!({ "doc": doc, "page": 1, "scale": "1/4\" = 1'-0\"" }));
    // One inch on the paper and two inches on the paper, at the same scale.
    tool(&mut h, &c, "measure_distance", json!({ "doc": doc, "page": 1, "points": [[72, 300], [144, 300]] }));
    tool(&mut h, &c, "measure_distance", json!({ "doc": doc, "page": 1, "points": [[72, 400], [216, 400]] }));
    let listed = measurements(&mut h, &c, doc);
    assert_eq!(listed.len(), 2, "{listed:?}");
    let value = |m: &Value| m["value"].as_f64().or_else(|| m["reading"]["value"].as_f64()).unwrap_or_else(|| panic!("a reading: {m}"));
    let (short, long) = (value(&listed[0]), value(&listed[1]));
    assert!(short > 0.0 && long > short * 1.9 && long < short * 2.1, "twice the paper is twice the length: {short} {long}");
    // Each was its own undo step.
    tool(&mut h, &c, "edit_undo", json!({ "doc": doc }));
    assert_eq!(measurements(&mut h, &c, doc).len(), 1);
    // The scale is page 1's own: page 2 reads another (or none).
    let (scaled, _) = tool(&mut h, &c, "measure_scale", json!({ "doc": doc, "page": 1, "at": [100, 100] }));
    let other = call(&mut h, &c, "tool.call", json!({ "name": "measure_scale", "args": { "doc": doc, "page": 2, "at": [100, 100] } }));
    if let Ok(other) = other {
        assert_ne!(other["content"][0]["value"]["scale"], scaled["scale"], "page 1's scale is its own: {scaled}");
    }
}

#[test]
fn sheet_numbers_label_the_pages_and_undo_restores_them() {
    let (mut h, c, doc) = harness();
    let before = labels(&mut h, &c, doc);
    assert!(before.iter().all(|l| !l.starts_with("M-")));
    let (read, answer) = tool(&mut h, &c, "sheet_numbers", json!({ "doc": doc, "number_box": [505, 735, 605, 765] }));
    assert_eq!(answer["changed"], json!([doc]), "{read}");
    assert_eq!(labels(&mut h, &c, doc), ["M-101", "M-102"]);
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["pages"], 2);
    tool(&mut h, &c, "edit_undo", json!({ "doc": doc }));
    assert_eq!(labels(&mut h, &c, doc), before);
}

#[test]
fn page_changes_reach_the_tab() {
    let (mut h, c, doc) = harness();
    tool(&mut h, &c, "page_insert_blank", json!({ "doc": doc, "at": 3 }));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["pages"], 3, "the tab has the new page");
    h.run_steps(2);
    tool(&mut h, &c, "page_delete", json!({ "doc": doc, "pages": [3] }));
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["documents"][0]["pages"], 2);
}

#[test]
fn save_waits_for_the_persons_word_and_work_is_not_thrown_away() {
    let (mut h, c, doc) = harness();
    tool(&mut h, &c, "comment_add", json!({ "doc": doc, "page": 1, "type": "note", "at": [100, 100], "contents": "Check" }));
    let refused = call(&mut h, &c, "tool.call", json!({ "name": "doc_save", "args": { "doc": doc } }));
    assert!(refused.is_err_and(|e| e.contains("confirmed_by_person")));
    let elsewhere = call(
        &mut h,
        &c,
        "tool.call",
        json!({ "name": "doc_save", "args": { "doc": doc, "path": "/tmp/elsewhere.pdf" }, "confirmed_by_person": true }),
    );
    assert!(elsewhere.is_err(), "saving to another path is not this tool's here");
    let discard = call(&mut h, &c, "tool.call", json!({ "name": "doc_close", "args": { "doc": doc, "discard_changes": true } }));
    assert!(discard.is_err());
    assert!(dirty(&mut h, &c), "the work is still there, unsaved");
    // A tool that writes a file has no file access through the channel.
    let wrote = call(&mut h, &c, "tool.call", json!({ "name": "measure_export", "args": { "doc": doc, "out": "/tmp/m.csv" } }));
    assert!(wrote.is_err_and(|e| e.contains("not granted")));
    assert!(!std::path::Path::new("/tmp/m.csv").exists());
}

#[test]
fn export_hands_back_copies_and_leaves_the_document_as_it_is() {
    let (mut h, c, doc) = harness();
    tool(&mut h, &c, "comment_add", json!({ "doc": doc, "page": 1, "type": "rectangle", "rect": [60, 60, 200, 120] }));
    let bytes = |v: &Value| {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.decode(v["base64"].as_str().unwrap()).unwrap()
    };
    let pages_of = |b: Vec<u8>| PageRenderer::new(std::sync::Arc::new(b), Default::default()).page_count();
    let copy = ok(&mut h, &c, "doc.export", json!({ "doc": doc, "format": "pdf" }));
    let whole = bytes(&copy);
    assert!(whole.starts_with(b"%PDF"));
    assert_eq!(pages_of(whole), 2);
    let extract = ok(&mut h, &c, "doc.export", json!({ "doc": doc, "format": "extract", "pages": [2] }));
    assert_eq!(pages_of(bytes(&extract)), 1);
    let flat = ok(&mut h, &c, "doc.export", json!({ "doc": doc, "format": "pdf", "flatten": true }));
    let flat_doc = std::sync::Arc::new(bytes(&flat));
    let mut session = pdfcraft_engine::Session::new();
    let id = session.open_new("flat.pdf", flat_doc).unwrap();
    assert!(session.get(id).unwrap().info.annotations.is_empty(), "the copy's markups are burnt in");
    let fdf = ok(&mut h, &c, "doc.export", json!({ "doc": doc, "format": "fdf" }));
    assert!(bytes(&fdf).starts_with(b"%FDF"));
    // The open document still has its markup and its unsaved change.
    assert_eq!(comments(&mut h, &c, doc), 1);
    assert!(dirty(&mut h, &c));
}
