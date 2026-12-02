//! Sheet Numbers & Titles: the sheet number and title read at the same place of a drawing set's title blocks, on
//! sheets of different sizes, and used as labels, bookmarks and the order of the pages.

use pdfcraft_automation::{Automation, Content};
use serde_json::{Value, json};

fn call(a: &mut Automation, tool: &str, args: Value) -> Result<Value, String> {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => Ok(v),
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => Err(e.to_string()),
    }
}

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    let shown = args.to_string();
    call(a, tool, args).unwrap_or_else(|e| panic!("{tool} {shown}: {e}"))
}

/// A three page set of Demo Shop sheets of three sizes. Each has its number 160 points in from the right edge and 40
/// up from the bottom, and its title 250 in and 20 up, whatever the size of the sheet.
fn set(numbers: [&str; 3]) -> Vec<u8> {
    let sizes = [(612, 792), (792, 612), (1224, 792)];
    let mut objs = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string()];
    let kids: Vec<String> = (0..3).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count 3 >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    for (i, (w, h)) in sizes.iter().enumerate() {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>",
            5 + 2 * i
        ));
        let body = format!(
            "BT /F1 8 Tf 40 {} Td (Demo Shop) Tj ET\nBT /F1 14 Tf {} 40 Td (SHEET NO. {}) Tj ET\nBT /F1 10 Tf {} 20 Td (FIRST FLOOR PLAN {}) Tj ET\n",
            h - 40,
            w - 160,
            numbers[i],
            w - 250,
            i + 1
        );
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

fn open(numbers: [&str; 3], name: &str) -> (Automation, u64, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("pdfcraft-sheet-numbers-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("set.pdf"), set(numbers)).unwrap();
    let mut a = Automation::new().with_root(&dir).unwrap();
    let doc = ok(&mut a, "doc_open", json!({ "path": "set.pdf" }))["doc"].as_u64().unwrap();
    (a, doc, dir)
}

/// The boxes, as dragged on page 1 (612 x 792): round the number and round the title.
fn boxes(doc: u64) -> Value {
    json!({ "doc": doc, "number_box": [440, 734, 600, 758], "title_box": [360, 760, 600, 786], "page": 1 })
}

#[test]
fn the_number_and_title_are_read_at_the_same_spot_on_sheets_of_other_sizes() {
    let (mut a, doc, dir) = open(["M-101", "M-102", "M-103"], "read");
    let read = ok(&mut a, "sheet_numbers_read", boxes(doc));
    let pages = read["pages"].as_array().unwrap();
    let numbers: Vec<&str> = pages.iter().map(|p| p["sheet_number"].as_str().unwrap()).collect();
    assert_eq!(numbers, ["M-101", "M-102", "M-103"], "the label in front is dropped on every size: {read}");
    let titles: Vec<&str> = pages.iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["FIRST FLOOR PLAN 1", "FIRST FLOOR PLAN 2", "FIRST FLOOR PLAN 3"]);
    // Reading changes nothing: there is nothing to undo.
    assert!(ok(&mut a, "doc_info", json!({ "doc": doc }))["undo"].is_null());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn applying_sheet_numbers_labels_sorts_and_bookmarks_the_pages_in_one_step() {
    let (mut a, doc, dir) = open(["M-103", "M-101", "M-102"], "apply");
    let mut args = boxes(doc);
    args["sort"] = json!(true);
    args["bookmarks"] = json!(true);
    let done = ok(&mut a, "sheet_numbers", args);
    assert_eq!(done["labels"], json!(["M-101", "M-102", "M-103"]), "{done}");
    assert_eq!(done["notice"], "Sheet numbers on 3 pages — pages sorted — a bookmark per sheet");
    let marks = ok(&mut a, "bookmark_list", json!({ "doc": doc }));
    assert_eq!(marks["bookmarks"].as_array().unwrap().len(), 3, "{marks}");
    // The undo is one step, back to the page numbers and the order the set had.
    ok(&mut a, "edit_undo", json!({ "doc": doc }));
    let again = ok(&mut a, "sheet_numbers_read", boxes(doc));
    assert_eq!(again["pages"][0]["sheet_number"], "M-103", "the pages are back in their order: {again}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_with_no_number_keeps_its_label_and_a_typed_number_fills_it() {
    let (mut a, doc, dir) = open(["M-101", "M-102", "M-103"], "typed");
    // The box misses the third page's number: an empty spot on page 3 is "nothing read here".
    let mut args = boxes(doc);
    args["number_box"] = json!([440, 734, 600, 740]);
    assert!(call(&mut a, "sheet_numbers", args).is_err(), "no page gave a number: nothing is changed");
    let mut args = boxes(doc);
    args["sheets"] = json!([{ "page": 3, "sheet_number": "M-200" }]);
    args["number_box"] = json!([440, 734, 600, 758]);
    let done = ok(&mut a, "sheet_numbers", args);
    assert_eq!(done["labels"][2], "M-200", "{done}");
    let _ = std::fs::remove_dir_all(&dir);
}
