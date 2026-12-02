//! Pages ▸ Sheet numbers and titles: the boxes set, the pages read, the table corrected and the labels applied.

use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

/// Three Demo Shop sheets of three sizes; the third has no sheet number. Number 160 points in from the right edge and
/// 40 up from the bottom, title 250 in and 20 up, whatever the size.
fn set() -> Vec<u8> {
    let sizes = [(612, 792), (792, 612), (1224, 792)];
    let numbers = ["M-101", "M-102", ""];
    let mut objs = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string()];
    objs.push("<< /Type /Pages /Kids [4 0 R 6 0 R 8 0 R] /Count 3 >>".to_string());
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    for (i, (w, _)) in sizes.iter().enumerate() {
        let h = sizes[i].1;
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>",
            5 + 2 * i
        ));
        let number = if numbers[i].is_empty() { String::new() } else { format!("BT /F1 14 Tf {} 40 Td (SHEET NO. {}) Tj ET\n", w - 160, numbers[i]) };
        let body = format!("{number}BT /F1 10 Tf {} 20 Td (FIRST FLOOR PLAN {}) Tj ET\n", w - 250, i + 1);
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

fn harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "set.pdf", None, set()).expect("opens");
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
        app
    });
    h.run_steps(6);
    h
}

#[test]
fn the_boxes_are_read_on_every_page_and_the_numbers_become_page_labels() {
    let mut h = harness();
    assert!(h.execute("page.sheet_numbers"));
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Sheet numbers and titles");
    // The boxes, as dragged on page 1 round its number and its title.
    let ctx = h.ctx.clone();
    assert!(h.state_mut().set_sheet_box(&ctx, false, 0, [440.0, 734.0, 600.0, 758.0]));
    assert!(h.state_mut().set_sheet_box(&ctx, true, 0, [360.0, 760.0, 600.0, 786.0]));
    crate::support::wait_until(&mut h, "every page's text layer", |app| (0..3).all(|p| app.views[0].has_page_text(p)));
    h.run_steps(4);
    // The numbers read on the sheets of other sizes stand in the table, to correct.
    assert!(h.query_all_by_value("M-101").next().is_some(), "page 1");
    assert!(h.query_all_by_value("M-102").next().is_some(), "page 2, a landscape sheet");
    h.get_by_label_contains("No sheet number read here");
    h.get_by_label("Apply").click();
    h.run_steps(4);
    let id = h.state().views[0].id;
    let labels: Vec<String> = h.state().session.get(id).unwrap().info.pages.iter().map(|p| p.label.clone()).collect();
    assert_eq!(labels, ["M-101", "M-102", "3"], "a page with no number keeps its page number");
    // The titles read stay on their pages (where the classic AlmostPDF keeps them too).
    let titles = h.state().session.get(id).unwrap().info.sheet_titles.clone();
    assert_eq!(titles, ["FIRST FLOOR PLAN 1", "FIRST FLOOR PLAN 2", "FIRST FLOOR PLAN 3"]);
    assert_eq!(h.state().session.get(id).unwrap().can_undo(), Some("Sheet numbers"));
    assert!(crate::support::shown_notice(&h).is_some_and(|n| n.contains("Sheet numbers on 2 pages")));
}
