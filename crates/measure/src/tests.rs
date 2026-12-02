use super::*;
use pdfcraft_cos::{SaveOptions, write_full};
use pdfcraft_testkit::Pdf;
use std::sync::Arc;
fn fixture(content: &str, attrs: &str, extra: &[&str]) -> Document {
    fixture_with("4 0 R", content, attrs, extra)
}
fn fixture_with(contents: &str, content: &str, attrs: &str, extra: &[&str]) -> Document {
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Contents {contents} /Resources << /XObject << /Nested 5 0 R >> >> {attrs} >>"))
        .stream("", content)
        .objs(extra);
    Document::open(Arc::new(pdf.build())).unwrap()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}
fn new(kind: Kind, points: Vec<Point>) -> NewMeasurement {
    NewMeasurement {
        page: 0,
        kind,
        points,
        scale: Scale::new(2.0, "m", 3).unwrap(),
        style: Style { color: [0.0, 0.47, 0.84], ..Style::default() },
        label: "Room 1".into(),
        author: "A".into(),
        subject: String::new(),
    }
}
#[test]
fn calibrated_lengths_concave_areas_and_axis_scales() {
    let scale = Scale::calibrate([20.0, 30.0], [23.0, 34.0], 10.0, "m", 3).unwrap();
    let distance = reading(Kind::Distance, &[[20.0, 30.0], [23.0, 34.0]], &scale).unwrap();
    close(distance.value, 10.0);
    close(distance.delta_x, 6.0);
    close(distance.delta_y, 8.0);
    assert_eq!(distance.label, "10.000 m");
    let path = [[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 0.0]];
    close(reading(Kind::Perimeter, &path, &scale).unwrap().value, 24.0);
    let concave = [[1e8, 1e8], [1e8 + 3.0, 1e8], [1e8 + 3.0, 1e8 + 1.0], [1e8 + 1.0, 1e8 + 1.0], [1e8 + 1.0, 1e8 + 3.0], [1e8, 1e8 + 3.0]];
    close(reading(Kind::Area, &concave, &scale).unwrap().value, 20.0);
    let reversed: Vec<_> = concave.into_iter().rev().collect();
    close(reading(Kind::Area, &reversed, &scale).unwrap().value, 20.0);
    let anisotropic = Scale { y: 3.0, ..Scale::new(2.0, "m", 2).unwrap() };
    close(reading(Kind::Distance, &[[0.0, 0.0], [3.0, 4.0]], &anisotropic).unwrap().value, 180f64.sqrt());
    close(reading(Kind::Area, &[[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]], &anisotropic).unwrap().value, 36.0);
}
#[test]
fn viewport_precedence_first_point_user_unit_and_roundtrip() {
    let mut d = fixture("", "/UserUnit 2 /Rotate 90 /CropBox [10 20 210 320]", &[]);
    close(scale_at(&d, 0, [50.0, 50.0]).unwrap().x, 2.0 / 72.0);
    set_scale(&mut d, 0, [10.0, 20.0, 210.0, 320.0], "large", &Scale::new(1.0, "m", 2).unwrap()).unwrap();
    set_scale(&mut d, 0, [20.0, 30.0, 50.0, 60.0], "detail", &Scale::new(10.0, "m", 4).unwrap()).unwrap();
    close(scale_at(&d, 0, [25.0, 35.0]).unwrap().x, 10.0);
    close(scale_at(&d, 0, [100.0, 100.0]).unwrap().x, 1.0);
    // An annotation carries the chosen scale even when its second point leaves the viewport.
    let mut m = new(Kind::Distance, vec![[25.0, 35.0], [100.0, 35.0]]);
    m.scale = scale_at(&d, 0, m.points[0]).unwrap();
    add(&mut d, &m, &Meta { date: None, id: "measure".into() }).unwrap();
    let bytes = write_full(&d, &SaveOptions::default()).unwrap();
    let reopened = Document::open(Arc::new(bytes)).unwrap();
    let measurements = list(&reopened).measurements;
    close(measurements[0].reading.value, 750.0);
    assert_eq!(measurements[0].id, "measure");
    assert_eq!(scale_at(&reopened, 0, [25.0, 35.0]).unwrap().precision, 4);
}
#[test]
fn standard_annotations_captions_restyle_move_and_unknown_keys() {
    let mut d = fixture("", "", &[]);
    let meta = Meta { date: None, id: String::new() };
    for m in [
        new(Kind::Distance, vec![[0.0, 0.0], [3.0, 4.0]]),
        new(Kind::Perimeter, vec![[20.0, 0.0], [23.0, 0.0], [23.0, 4.0]]),
        new(Kind::Area, vec![[40.0, 0.0], [43.0, 0.0], [43.0, 4.0]]),
    ] {
        add(&mut d, &m, &meta).unwrap();
    }
    assert_eq!(list(&d).measurements.iter().map(|m| m.reading.value).collect::<Vec<_>>(), vec![10.0, 14.0, 24.0]);
    let (r, dict) = annot(&d, 0, 0).unwrap();
    assert_eq!(dict.name(b"IT"), Some(&b"LineDimension"[..]));
    d.update_dict(r, |d| d.set(b"VendorKey".to_vec(), Object::Int(42))).unwrap();
    pdfcraft_annot::set_style(&mut d, 0, 0, pdfcraft_annot::StyleChange::new(Some([1.0, 0.0, 0.0]), None, Some(2.0), None), &meta).unwrap();
    let (_, dict) = annot(&d, 0, 0).unwrap();
    assert_eq!(dict.int(b"VendorKey"), Some(42));
    let ap = d.resolve(dict.get(b"AP").unwrap());
    let normal = d.resolve(ap.as_dict().unwrap().get(b"N").unwrap());
    let Object::Stream(stream) = normal.as_ref() else { panic!("appearance missing") };
    let stream = String::from_utf8(stream.decoded().unwrap()).unwrap();
    assert!(stream.contains("(10.000 m) Tj"), "{stream}");
    pdfcraft_annot::move_annotation(&mut d, 0, 0, 50.0, 60.0, &meta).unwrap();
    assert_eq!(list(&d).measurements[0].points, vec![[50.0, 60.0], [53.0, 64.0]]);
    close(list(&d).measurements[0].reading.value, 10.0);
}
#[test]
fn rejects_invalid_geometry_and_unsupported_scales() {
    let mut d = fixture("", "", &[]);
    for points in [vec![[f64::NAN, 0.0], [2.0, 0.0]], vec![[0.0, 0.0]; 2], vec![[0.0, 0.0], [1e10, 0.0]]] {
        assert!(add(&mut d, &new(Kind::Distance, points), &Meta::default()).is_err());
    }
    assert!(add(&mut d, &new(Kind::Area, vec![[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]]), &Meta::default()).is_err());
    assert!(Scale::new(f64::INFINITY, "m", 2).is_err());
    assert!(Scale::new(1.0, "m", 7).is_err());
    assert!(Scale::calibrate([0.0; 2], [0.0; 2], 1.0, "m", 2).is_err());
    let mut dict = Scale::default().dictionary().unwrap();
    dict.set(b"Subtype".to_vec(), Object::name("GEO"));
    assert!(Scale::read(&d, &Object::Dict(dict)).unwrap_err().to_string().contains("rectilinear"));
    assert!(set_scale(&mut d, 0, [0.0; 4], "bad", &Scale::default()).is_err());
}
#[test]
fn filled_open_triangle_snaps_to_closing_edge() {
    for (op, closed) in [("f", true), ("F", true), ("f*", true), ("B", true), ("B*", true), ("h f", true), ("S", false)] {
        let d = fixture(&format!("40 50 m 160 50 l 100 170 l {op}"), "", &[]);
        let paths = snap::geometry(&d, 0).unwrap();
        assert_eq!(paths.segment_count(), if closed { 3 } else { 2 }, "{op}");
        let hit = paths.snap([70.0, 110.0], 5.0, snap::SnapOptions::default()).unwrap();
        assert_eq!(hit.is_some(), closed, "{op}");
    }
}
#[test]
fn snap_paths_endpoints_midpoints_and_intersections() {
    let d = fixture("10 20 m 110 20 l S 60 0 m 60 80 l S 10 100 100 40 re S", "", &[]);
    let paths = snap::geometry(&d, 0).unwrap();
    assert_eq!(paths.segment_count(), 6);
    let opts = snap::SnapOptions::default();
    let hit = paths.snap([11.0, 20.0], 3.0, opts).unwrap().unwrap();
    assert_eq!(hit.kind, snap::SnapKind::Endpoint);
    assert_eq!(hit.point, [10.0, 20.0]);
    let hit = paths.snap([60.0, 41.0], 3.0, opts).unwrap().unwrap();
    assert_eq!(hit.kind, snap::SnapKind::Midpoint);
    assert_eq!(hit.point, [60.0, 40.0]);
    let hit = paths.snap([59.0, 21.0], 3.0, snap::SnapOptions { midpoints: false, ..opts }).unwrap().unwrap();
    assert_eq!(hit.kind, snap::SnapKind::Intersection);
    assert_eq!(hit.point, [60.0, 20.0]);
    let hit = paths.snap([32.0, 22.0], 3.0, opts).unwrap().unwrap();
    assert_eq!(hit.kind, snap::SnapKind::Path);
    assert_eq!(hit.point, [32.0, 20.0]);
    assert!(paths.snap([200.0, 200.0], 3.0, opts).unwrap().is_none());
    assert!(paths.snap([f64::NAN, 0.0], 3.0, opts).is_err());
}
#[test]
fn filled_open_subpath_offers_the_same_snap_edges_as_explicit_close() {
    let open = fixture("40 50 m 160 50 l 100 170 l f", "", &[]);
    let closed = fixture("40 50 m 160 50 l 100 170 l h f", "", &[]);
    let stroke = fixture("40 50 m 160 50 l 100 170 l S", "", &[]);
    let filled = snap::geometry(&open, 0).unwrap();
    let explicit = snap::geometry(&closed, 0).unwrap();
    let stroked = snap::geometry(&stroke, 0).unwrap();

    assert!(filled.segments().eq(explicit.segments()));
    assert_eq!(filled.segment_count(), 3);
    assert_eq!(stroked.segment_count(), 2);
    let paths_only = snap::SnapOptions { endpoints: false, midpoints: false, intersections: false, paths: true };
    let hit = filled.snap([55.0, 80.0], 5.0, paths_only).unwrap().unwrap();
    assert_eq!(hit.kind, snap::SnapKind::Path);
    assert_eq!(hit.point, [55.0, 80.0]);
    assert!(stroked.snap([55.0, 80.0], 5.0, paths_only).unwrap().is_none());
}

#[test]
fn fills_close_all_open_subpaths_but_strokes_do_not() {
    let triangles = "0 0 m 20 0 l 10 20 l 40 0 m 60 0 l 50 20 l";
    for paint in ["f", "F", "f*", "B", "B*", "b", "b*"] {
        let doc = fixture(&format!("{triangles} {paint}"), "", &[]);
        let geometry = snap::geometry(&doc, 0).unwrap();
        assert_eq!(geometry.segment_count(), 6, "{paint}");
        assert!(geometry.segments().any(|s| s == [[10.0, 20.0], [0.0, 0.0]]), "{paint}");
        assert!(geometry.segments().any(|s| s == [[50.0, 20.0], [40.0, 0.0]]), "{paint}");
    }
    let stroked = fixture(&format!("{triangles} S"), "", &[]);
    assert_eq!(snap::geometry(&stroked, 0).unwrap().segment_count(), 4);
}

#[test]
fn nested_forms_transforms_curves_and_cycles_are_bounded() {
    let body = "0 0 m 10 0 l S 0 0 m 0 10 10 10 10 0 c S /Nested Do";
    let form = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 10 10] /Matrix [2 0 0 3 0 0] /Resources << /XObject << /Nested 5 0 R >> >> /Length {} >>\nstream\n{body}\nendstream",
        body.len()
    );
    let d = fixture("q 1 0 0 1 100 200 cm /Nested Do Q", "", &[&form]);
    let geometry = snap::geometry(&d, 0).unwrap();
    assert_eq!(geometry.segments().next(), Some([[100.0, 200.0], [120.0, 200.0]]));
    assert!(geometry.endpoints().any(|p| p == [120.0, 200.0]));
    assert!(geometry.midpoints().any(|p| p == [110.0, 222.5]));
    assert!(geometry.segment_count() > 4 && geometry.segment_count() < 200);
    let d = fixture(&"0 0 m 1 1 l S ".repeat(20_001), "", &[]);
    assert!(snap::geometry_with_limits(&d, 0, SMALL).unwrap().truncated);
}
#[test]
fn measurement_csv_quotes_newlines_and_blocks_formula_cells() {
    let mut d = fixture("", "", &[]);
    let mut m = new(Kind::Distance, vec![[0.0, 0.0], [3.0, 4.0]]);
    m.label = "=SUM(1,2)\n\"room\"".into();
    m.author = "  @cmd".into();
    add(&mut d, &m, &Meta::default()).unwrap();
    let csv = csv(&list(&d).measurements);
    assert!(csv.contains("\"'=SUM(1,2)\n\"\"room\"\"\""));
    assert!(csv.contains("\"'  @cmd\""));
    assert!(csv.starts_with("Page,Index,Type,Value"));
}

#[test]
fn coordinates_roundtrip_for_crop_rotation_and_user_unit() {
    for rotation in [0, 90, 180, 270] {
        let d = fixture("", &format!("/UserUnit 2 /Rotate {rotation} /CropBox [10 20 210 320]"), &[]);
        for view in [[0.0, 0.0], [37.125, 81.375], [123.0, 175.0]] {
            let user = view_to_user(&d, 0, view).unwrap();
            let actual = user_to_view(&d, 0, user).unwrap();
            close(actual[0], view[0]);
            close(actual[1], view[1]);
        }
        let a = view_to_user(&d, 0, [10.0, 20.0]).unwrap();
        let b = view_to_user(&d, 0, [70.0, 100.0]).unwrap();
        let scale = scale_at(&d, 0, a).unwrap();
        close(reading(Kind::Distance, &[a, b], &scale).unwrap().value, 100.0 / 72.0);
    }
}

#[test]
fn zero_decimal_scale_uses_standard_rounding_format() {
    let d = fixture("", "", &[]);
    let scale = Scale::new(1.0, "m", 0).unwrap();
    let dict = scale.dictionary().unwrap();
    let first = dict.get(b"D").unwrap().as_array().unwrap()[0].as_dict().unwrap();
    assert_eq!(first.name(b"F"), Some(&b"R"[..]));
    assert_eq!(Scale::read(&d, &Object::Dict(dict)).unwrap(), scale);
}

#[test]
fn imported_measurement_appearance_is_not_silently_replaced() {
    let mut d = fixture("", "", &[]);
    add(&mut d, &new(Kind::Distance, vec![[10.0, 20.0], [40.0, 60.0]]), &Meta::default()).unwrap();
    let (r, dict) = annot(&d, 0, 0).unwrap();
    let original = dict.get(b"AP").unwrap().clone();
    d.update_dict(r, |d| {
        d.remove(b"PCMeasureValue");
    })
    .unwrap();
    assert!(pdfcraft_annot::set_appearance(&mut d, r).is_err());
    assert_eq!(annot(&d, 0, 0).unwrap().1.get(b"AP"), Some(&original));
    close(list(&d).measurements[0].reading.value, 100.0);
}

/// The limits snapping had before heavy sheets, which the cap tests below were written for.
const SMALL: snap::Limits = snap::Limits { segments: 20_000, targets: 40_000, bytes: 16 << 20 };

#[test]
fn degenerate_and_dense_paths_keep_snap_targets_bounded() {
    // Rejected (zero-length) segments record no endpoints or midpoints at all.
    let d = fixture(&"0 0 0 0 re f ".repeat(100_000), "", &[]);
    let g = snap::geometry_with_limits(&d, 0, SMALL).unwrap();
    assert!(g.segment_count() == 0 && g.endpoints().next().is_none() && g.midpoints().next().is_none());
    // Every paint drains into the page geometry; the page-wide target cap still holds.
    let d = fixture(&"0 0 1 1 re f ".repeat(30_000), "", &[]);
    let g = snap::geometry_with_limits(&d, 0, SMALL).unwrap();
    assert!(g.truncated);
    let targets = g.endpoints().count() + g.midpoints().count();
    assert!(targets <= 40_000 + 12, "{targets}");
    assert!(g.segment_count() <= 20_000 + 4);
    // Unpainted curves and lines are capped too.
    let d = fixture(&"0 0 m 5 9 1 9 7 0 c 0 3 l ".repeat(30_000), "", &[]);
    let g = snap::geometry_with_limits(&d, 0, SMALL).unwrap();
    assert!(g.truncated && g.endpoints().next().is_none());
}
#[test]
fn deep_graphics_state_and_unreadable_streams_are_skipped_not_fatal() {
    let d = fixture(&format!("0 0 m 10 0 l S {}", "q ".repeat(300)), "", &[]);
    let g = snap::geometry(&d, 0).unwrap();
    assert!(g.truncated);
    assert_eq!(g.segment_count(), 1);
    // An unsupported filter cannot be decoded at all (corrupt Flate is decoded tolerantly).
    let broken = "<< /Length 10 /Filter /NoSuchDecode >>\nstream\nnot-zlib!!\nendstream";
    let d = fixture_with("[4 0 R 5 0 R]", "0 0 m 10 0 l S", "", &[broken]);
    let g = snap::geometry(&d, 0).unwrap();
    assert_eq!(g.unreadable, 1);
    assert_eq!(g.segment_count(), 1);
    let d = fixture_with("5 0 R", "", "", &[broken]);
    assert_eq!(snap::geometry(&d, 0).unwrap().unreadable, 1);
}
#[test]
fn unsupported_measurements_are_reported_not_fatal() {
    let mut d = fixture("", "", &[]);
    add(&mut d, &new(Kind::Distance, vec![[0.0, 0.0], [3.0, 4.0]]), &Meta::default()).unwrap();
    add(&mut d, &new(Kind::Distance, vec![[10.0, 0.0], [13.0, 4.0]]), &Meta::default()).unwrap();
    // An imported format this crate can't show (an unknown /F).
    let (r, _) = annot(&d, 0, 1).unwrap();
    let format = |unit: &str, c: f64| {
        let mut f = Dict::new();
        f.set(b"Type".to_vec(), Object::name("NumberFormat"));
        f.set(b"U".to_vec(), PdfString::text(unit));
        f.set(b"C".to_vec(), Object::Real(c));
        f.set(b"F".to_vec(), Object::name("X"));
        Object::Dict(f)
    };
    d.update_dict(r, |a| {
        let mut m = Scale::default().dictionary().unwrap();
        m.set(b"D".to_vec(), Object::Array(vec![format("ft", 1.0 / 864.0), format("in", 12.0)]));
        a.set(b"Measure".to_vec(), Object::Dict(m));
    })
    .unwrap();
    let listing = list(&d);
    assert_eq!(listing.measurements.len(), 1);
    assert_eq!(listing.unsupported.len(), 1);
    assert_eq!((listing.unsupported[0].page, listing.unsupported[0].index), (0, 1));
    assert_eq!(listing.unsupported[0].reason, "unknown measurement number format");
    // Invalid geometry on an imported annotation is reported the same way.
    let (r, _) = annot(&d, 0, 0).unwrap();
    d.update_dict(r, |a| a.set(b"L".to_vec(), nums([0.0, 0.0, f64::NAN, 1.0]))).unwrap();
    let listing = list(&d);
    assert!(listing.measurements.is_empty());
    assert_eq!(listing.unsupported.len(), 2);
}
#[test]
fn non_ascii_units_roundtrip_and_render_in_win_ansi() {
    let mut d = fixture("", "", &[]);
    let mut m = new(Kind::Area, vec![[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]]);
    m.scale = Scale { area_unit: "m²".into(), ..Scale::new(2.0, "m", 1).unwrap() };
    add(&mut d, &m, &Meta::default()).unwrap();
    let bytes = write_full(&d, &SaveOptions::default()).unwrap();
    let d = Document::open(Arc::new(bytes)).unwrap();
    let listing = list(&d);
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    assert_eq!(listing.measurements[0].scale.area_unit, "m²");
    assert_eq!(listing.measurements[0].reading.label, "24.0 m²");
    let (_, dict) = annot(&d, 0, 0).unwrap();
    let ap = d.resolve(dict.get(b"AP").unwrap());
    let normal = d.resolve(ap.as_dict().unwrap().get(b"N").unwrap());
    let Object::Stream(stream) = normal.as_ref() else { panic!("appearance missing") };
    let data = stream.decoded().unwrap();
    // "²" is WinAnsi 0xB2, written as a raw byte rather than a UTF-8 replacement character.
    assert!(data.windows(5).any(|w| w == b"0 m\xb2)"), "{}", String::from_utf8_lossy(&data));
    assert!(!data.windows(3).any(|w| w == "\u{fffd}".as_bytes()));
    assert!(Scale::new(1.0, "m\n", 2).is_err());
    assert!(Scale::new(1.0, &"x".repeat(25), 2).is_err());
}
#[test]
fn closed_polygon_with_repeated_first_vertex_is_not_self_intersecting() {
    let mut d = fixture("", "", &[]);
    let points = vec![[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 4.0], [0.0, 0.0]];
    add(&mut d, &new(Kind::Area, points.clone()), &Meta::default()).unwrap();
    let listing = list(&d);
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    close(listing.measurements[0].reading.value, 48.0);
    assert_eq!(listing.measurements[0].points, points);
    // A closing duplicate doesn't turn too few vertices into a polygon.
    assert!(add(&mut d, &new(Kind::Area, vec![[0.0, 0.0], [3.0, 0.0], [0.0, 0.0]]), &Meta::default()).is_err());
}
#[test]
fn indirect_viewport_array_stays_indirect() {
    let mut d = fixture("", "/VP 5 0 R", &["[]"]);
    set_scale(&mut d, 0, [0.0, 0.0, 100.0, 100.0], "plan", &Scale::new(1.0, "m", 2).unwrap()).unwrap();
    let page = crate::page(&d, 0).unwrap();
    let r = page.dict.get(b"VP").and_then(Object::as_ref).expect("VP stays a reference");
    assert_eq!(d.get(r).as_array().map(Vec::len), Some(1));
    close(scale_at(&d, 0, [50.0, 50.0]).unwrap().x, 1.0);
}

#[test]
fn user_unit_is_read_as_acrobat_reads_it() {
    // Values below 1 and values that aren't numbers count as 1, values over 75,000 as 75,000.
    for (attrs, unit) in [("/UserUnit 0", 1.0), ("/UserUnit 0.5", 1.0), ("/UserUnit (2)", 1.0), ("/UserUnit 100000", 75_000.0)] {
        let d = fixture("", attrs, &[]);
        close(scale_at(&d, 0, [50.0, 50.0]).unwrap().x, unit / 72.0);
        let user = view_to_user(&d, 0, [36.0, 72.0]).unwrap();
        let view = user_to_view(&d, 0, user).unwrap();
        close(view[0], 36.0);
        close(view[1], 72.0);
    }
}

#[test]
fn a_scale_ratio_converts_its_page_side_to_points() {
    // #2752: a plan drawn at 1:50 is "1 mm = 50 mm", so a line 10 mm long on the page is 500 mm.
    // The page side used to be points: 1 pt = 50 mm read the line as 1417 mm (50 × 72 / 25.4).
    let mm = 72.0 / 25.4;
    let line = [[20.0, 30.0], [20.0 + 10.0 * mm, 30.0]];
    let scale = Scale::ratio([0.0, 0.0], [1.0, 0.0], 1.0, PageUnit::Mm, 50.0, "mm", 2).unwrap();
    close(reading(Kind::Distance, &line, &scale).unwrap().value, 500.0);
    assert_eq!(reading(Kind::Distance, &line, &scale).unwrap().label, "500.00 mm");
    assert_eq!(scale.ratio, "1 mm = 50 mm");
    // The PDF stores the factors per point (ISO 32000-2 §12.9): X converts user units to mm.
    let dict = scale.dictionary().unwrap();
    let x = dict.get(b"X").unwrap().as_array().unwrap()[0].as_dict().unwrap();
    close(x.get(b"C").and_then(Object::as_f64).unwrap(), 50.0 / mm);
    assert_eq!(Scale::read(&fixture("", "", &[]), &Object::Dict(dict)).unwrap(), scale);
    // Every page unit converts: one of it on the page is one metre.
    for (unit, points) in [(PageUnit::Pt, 1.0), (PageUnit::In, 72.0), (PageUnit::Mm, mm), (PageUnit::Cm, 10.0 * mm)] {
        assert_eq!(PageUnit::from_label(unit.label()), Some(unit));
        let scale = Scale::ratio([0.0, 0.0], [1.0, 0.0], 2.0, unit, 2.0, "m", 3).unwrap();
        close(reading(Kind::Distance, &[[0.0, 0.0], [0.0, 3.0 * points]], &scale).unwrap().value, 3.0);
        assert_eq!(scale.ratio, format!("2 {} = 2 m", unit.label()));
    }
    assert_eq!(PageUnit::from_label("ft"), None);
    // On a UserUnit 2 page one display point spans half a user unit; the ratio still holds on screen.
    let mut d = fixture("", "/UserUnit 2", &[]);
    let (a, b) = (view_to_user(&d, 0, [0.0, 0.0]).unwrap(), view_to_user(&d, 0, [1.0, 0.0]).unwrap());
    let scale = Scale::ratio(a, b, 1.0, PageUnit::Cm, 0.5, "m", 2).unwrap();
    let ends = [view_to_user(&d, 0, [10.0, 10.0]).unwrap(), view_to_user(&d, 0, [10.0 + 4.0 * 10.0 * mm, 10.0]).unwrap()];
    close(reading(Kind::Distance, &ends, &scale).unwrap().value, 2.0);
    // Saved and reopened, the viewport keeps the factors and the ratio as written.
    set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "plan", &scale).unwrap();
    let d = Document::open(Arc::new(write_full(&d, &SaveOptions::default()).unwrap())).unwrap();
    assert_eq!(scale_at(&d, 0, ends[0]).unwrap(), scale);
    // Points per unit keep meaning points, and both sides must be finite and positive.
    assert_eq!(Scale::calibrate([0.0, 0.0], [1.0, 0.0], 50.0, "mm", 2).unwrap().ratio, "1 pt = 50 mm");
    for (page, real) in [(0.0, 1.0), (-1.0, 1.0), (f64::NAN, 1.0), (f64::INFINITY, 1.0), (1.0, 0.0), (1.0, f64::NAN), (1e-300, 1e300)] {
        assert!(Scale::ratio([0.0, 0.0], [1.0, 0.0], page, PageUnit::Mm, real, "mm", 2).is_err(), "{page} {real}");
    }
}
/// A content stream reads its `/XObject` resources once, not again (as a copy of a direct
/// dictionary) for every `Do`.
#[test]
fn xobject_resources_are_read_once_per_stream() {
    let d = fixture(&"/Missing Do\n".repeat(10_000), "", &[]);
    snap::XOBJECT_DICT_READS.with(|c| c.set(0));
    let paths = snap::geometry(&d, 0).unwrap();
    assert_eq!(paths.segment_count(), 0);
    let reads = snap::XOBJECT_DICT_READS.with(std::cell::Cell::get);
    assert!(reads <= 1, "{reads} reads of the page's XObject resources");
}
/// Finding the scale under a point reads only well-formed viewport boxes, and only as many
/// viewports as a page can be given, however many a file lists or however long their boxes.
#[test]
fn scale_lookup_reads_viewports_within_bounds() {
    let vp = vec!["5 0 R"; 5_000].join(" ");
    let long_box = vec!["0"; 2_000].join(" ");
    let d = fixture("", &format!("/VP [{vp}]"), &["<< /Type /Viewport /BBox 6 0 R >>", &format!("[{long_box}]")]);
    VIEWPORT_NUMBERS_READ.with(|c| c.set(0));
    let scale = scale_at(&d, 0, [10.0, 10.0]).unwrap();
    assert_eq!(scale.unit, "in");
    let read = VIEWPORT_NUMBERS_READ.with(std::cell::Cell::get);
    assert!(read <= 4 * 1024, "{read} viewport numbers read");
}

#[test]
fn listing_skips_repeated_refs_and_caps_what_it_keeps() {
    let mut d = fixture("", "", &[]);
    let points: Vec<Point> = (0..MAX_POINTS).map(|i| [i as f64 * 0.1, 0.0]).collect();
    add(&mut d, &new(Kind::Perimeter, points), &Meta::default()).unwrap();
    let (r, mut annotation) = annot(&d, 0, 0).unwrap();
    let page = pdfcraft_model::pages(&d)[0].obj;
    let set_annots = |d: &mut Document, list: Vec<Object>| d.update_dict(page, |p| p.set(b"Annots".to_vec(), Object::Array(list))).unwrap();
    // One annotation referenced 1000 times is one measurement.
    set_annots(&mut d, vec![Object::Ref(r); 1000]);
    assert_eq!(list(&d).measurements.len(), 1);
    // Many small annotations sharing one 2048-point vertex array stop at the retained budget.
    let vertices = d.add(annotation.get(b"Vertices").unwrap().clone());
    annotation.set(b"Vertices".to_vec(), Object::Ref(vertices));
    set_annots(&mut d, vec![Object::Dict(annotation); 1200]);
    let listing = list(&d);
    assert!(listing.truncated);
    assert!(listing.measurements.iter().map(retained).sum::<usize>() <= MAX_LISTED_BYTES);
    assert!(!listing.measurements.is_empty());
}
#[test]
fn ortho_holds_a_vertex_level_or_plumb_with_the_last() {
    let last = [10.0, 20.0];
    assert_eq!(snap::ortho(last, [50.0, 27.0]), [50.0, 20.0], "mostly across: level");
    assert_eq!(snap::ortho(last, [-30.0, 13.0]), [-30.0, 20.0], "to the left too");
    assert_eq!(snap::ortho(last, [14.0, 80.0]), [10.0, 80.0], "mostly up: plumb");
    assert_eq!(snap::ortho(last, [8.0, -40.0]), [10.0, -40.0], "and down");
    assert_eq!(snap::ortho(last, [30.0, 40.0]), [30.0, 20.0], "a tie stays level");
    assert_eq!(snap::ortho(last, last), last);
}
#[test]
fn a_stream_over_the_byte_budget_uses_it_up_once() {
    // 50 references to one Flate stream that inflates past the 16 MiB budget decode once.
    let big = pdfcraft_cos::Stream::flate(Dict::new(), &vec![b' '; 17 << 20]);
    let hex: String = big.raw.iter().map(|b| format!("{b:02x}")).collect();
    let bomb = String::from_utf8(pdfcraft_testkit::stream_obj("/Filter [/ASCIIHexDecode /FlateDecode]", hex)).unwrap();
    let contents = format!("[4 0 R{}]", " 5 0 R".repeat(50));
    let d = fixture_with(&contents, "0 0 m 10 0 l S", "", &[bomb.as_str()]);
    let g = snap::geometry_with_limits(&d, 0, SMALL).unwrap();
    assert_eq!(g.unreadable, 1);
    assert!(g.truncated);
    assert_eq!(g.segment_count(), 1, "the parts before it still snap");
}

/// A content stream drawn again and again pays for every filter stage's output each time, not
/// only for what the last stage leaves: `/ASCIIHexDecode /RunLengthDecode` turns 4 MiB of hex
/// into 2 MiB and then 1 MiB, and eight draws of it are 24 MiB of decoding against a 16 MiB bound.
#[test]
fn repeated_content_pays_for_every_filter_stage() {
    let hex = "0058".repeat(1 << 20);
    let pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj("<< /Type /Page /Parent 2 0 R /Contents [4 0 R 4 0 R 4 0 R 4 0 R 4 0 R 4 0 R 4 0 R 4 0 R] >>")
        .stream("/Filter [/ASCIIHexDecode /RunLengthDecode]", &hex);
    let d = Document::open(Arc::new(pdf.build())).unwrap();
    let g = snap::geometry_with_limits(&d, 0, SMALL).unwrap();
    assert!(g.truncated, "eight draws decode past the page's bound");
}

/// One scale shared by many measurements is read once, and the self-intersection check of many
/// areas is charged against one work bound rather than run in full for each.
#[test]
fn listing_reads_a_shared_scale_once_and_bounds_boundary_checks() {
    let measure = "<< /Type /Measure /Subtype /RL /R (1 pt = 1 pt) /X [<< /Type /NumberFormat /U (pt) /C 1 /D 100 >>] /D [<< /Type /NumberFormat /U (pt) /C 1 /D 100 >>] /A [<< /Type /NumberFormat /U (pt) /C 1 /D 100 >>] >>";
    // A convex 2,048-gon: every one of its edges is checked against every other.
    let n = MAX_POINTS;
    let verts: Vec<String> = (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            format!("{:.3} {:.3}", 300.0 + 100.0 * a.cos(), 400.0 + 100.0 * a.sin())
        })
        .collect();
    let verts = verts.join(" ");
    let areas = 40;
    let annots: Vec<String> = (0..areas).map(|i| format!("{} 0 R", 6 + i)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Annots [{}] >>", annots.join(" ")))
        .stream("", "")
        .obj(measure);
    for _ in 0..areas {
        pdf = pdf.obj(format!("<< /Type /Annot /Subtype /Polygon /IT /PolygonDimension /Rect [0 0 612 792] /Vertices [{verts}] /Measure 5 0 R >>"));
    }
    let d = Document::open(Arc::new(pdf.build())).unwrap();
    let l = list(&d);
    // 40 areas of 2,048 vertices are 168 million pairs: the listing stops at its bound, with the
    // areas before it listed.
    assert!(l.truncated, "{} listed", l.measurements.len());
    assert!((5..areas).contains(&l.measurements.len()), "{} listed", l.measurements.len());
    assert!(l.unsupported.is_empty(), "{:?}", l.unsupported);
}

/// Perimeters and distances read their vertices once: only areas pay for the pairwise boundary
/// check, so many maximal perimeters list in full.
#[test]
fn perimeters_are_charged_linear_work() {
    let measure = "<< /Type /Measure /Subtype /RL /R (1 pt = 1 pt) /X [<< /Type /NumberFormat /U (pt) /C 1 /D 100 >>] /D [<< /Type /NumberFormat /U (pt) /C 1 /D 100 >>] /A [<< /Type /NumberFormat /U (pt) /C 1 /D 100 >>] >>";
    let verts: Vec<String> = (0..MAX_POINTS).map(|i| format!("{} {}", 10 + i % 500, 10 + i / 500 * 3 + (i % 2))).collect();
    let verts = verts.join(" ");
    let lines = 40;
    let annots: Vec<String> = (0..lines).map(|i| format!("{} 0 R", 6 + i)).collect();
    let mut pdf = Pdf::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
        .obj(format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Annots [{}] >>", annots.join(" ")))
        .stream("", "")
        .obj(measure);
    for _ in 0..lines {
        pdf = pdf.obj(format!("<< /Type /Annot /Subtype /PolyLine /IT /PolyLineDimension /Rect [0 0 612 792] /Vertices [{verts}] /Measure 5 0 R >>"));
    }
    let d = Document::open(Arc::new(pdf.build())).unwrap();
    let l = list(&d);
    assert!(!l.truncated, "{} listed", l.measurements.len());
    assert_eq!(l.measurements.len() + l.unsupported.len(), lines, "{:?}", l.unsupported.first());
}

#[test]
fn indirect_scale_fields_and_closed_area_edges_are_handled() {
    let mut d = fixture("", "", &[]);
    let mut m = new(Kind::Area, vec![[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 4.0]]);
    m.scale = Scale { y: 3.0, ..Scale::new(2.0, "m", 2).unwrap() };
    add(&mut d, &m, &Meta { date: None, id: "area-1".into() }).unwrap();

    // Open and closed vertex lists for the same rectangle produce identical readings (including perimeter length).
    let open = reading(Kind::Area, &[[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 4.0]], &m.scale).unwrap();
    let closed = reading(Kind::Area, &[[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 4.0], [0.0, 0.0]], &m.scale).unwrap();
    close(open.length, 36.0);
    close(closed.length, 36.0);

    // A doubled closing vertex leaves a zero-length closing edge after stripping one closing duplicate,
    // and an area with fewer than 3 distinct vertices or a NaN coordinate is also rejected.
    assert!(add(&mut d, &new(Kind::Area, vec![[0.0, 0.0], [3.0, 0.0], [3.0, 4.0], [0.0, 0.0], [0.0, 0.0]]), &Meta::default()).is_err());
    assert!(add(&mut d, &new(Kind::Area, vec![[0.0, 0.0], [3.0, 0.0], [0.0, 0.0]]), &Meta::default()).is_err());
    assert!(add(&mut d, &new(Kind::Area, vec![[0.0, 0.0], [3.0, 0.0], [f64::NAN, 4.0]]), &Meta::default()).is_err());
    assert!(reading(Kind::Area, &[[0.0, 0.0], [3.0, 0.0], [f64::NAN, 4.0]], &m.scale).is_err());

    // Indirect PDF objects inside /Measure, /NumberFormat, and the annotation dictionary still resolve cleanly.
    let (r, mut annot_dict) = annot(&d, 0, 0).unwrap();
    let it_ref = d.add(Object::name("PolygonDimension"));
    let nm_ref = d.add(PdfString::text("area-indirect"));
    let author_ref = d.add(PdfString::text("Architect"));
    let label_ref = d.add(PdfString::text("Floor Plan"));
    let rl_ref = d.add(Object::name("RL"));
    let ratio_ref = d.add(PdfString::text("1 pt = 2 m"));
    let cyx_ref = d.add(Object::Real(1.5));
    let unit_ref = d.add(PdfString::text("m"));
    let area_unit_ref = d.add(PdfString::text("m^2"));
    let factor_x_ref = d.add(Object::Real(2.0));
    let factor_y_ref = d.add(Object::Real(2.0));
    let factor_d_ref = d.add(Object::Real(1.0));
    let factor_a_ref = d.add(Object::Real(1.0));
    let fmt_d_ref = d.add(Object::name("D"));
    let denom_ref = d.add(Object::Int(1000));

    let nf = |u: ObjRef, c: ObjRef| {
        let mut f = Dict::new();
        f.set(b"Type".to_vec(), Object::name("NumberFormat"));
        f.set(b"U".to_vec(), Object::Ref(u));
        f.set(b"C".to_vec(), Object::Ref(c));
        f.set(b"F".to_vec(), Object::Ref(fmt_d_ref));
        f.set(b"D".to_vec(), Object::Ref(denom_ref));
        Object::Array(vec![Object::Dict(f)])
    };
    let mut measure = Dict::new();
    measure.set(b"Type".to_vec(), Object::name("Measure"));
    measure.set(b"Subtype".to_vec(), Object::Ref(rl_ref));
    measure.set(b"R".to_vec(), Object::Ref(ratio_ref));
    measure.set(b"CYX".to_vec(), Object::Ref(cyx_ref));
    measure.set(b"X".to_vec(), nf(unit_ref, factor_x_ref));
    measure.set(b"Y".to_vec(), nf(unit_ref, factor_y_ref));
    measure.set(b"D".to_vec(), nf(unit_ref, factor_d_ref));
    measure.set(b"A".to_vec(), nf(area_unit_ref, factor_a_ref));

    annot_dict.set(b"IT".to_vec(), Object::Ref(it_ref));
    annot_dict.set(b"NM".to_vec(), Object::Ref(nm_ref));
    annot_dict.set(b"T".to_vec(), Object::Ref(author_ref));
    annot_dict.set(b"PCMeasureLabel".to_vec(), Object::Ref(label_ref));
    annot_dict.set(b"Measure".to_vec(), Object::Dict(measure.clone()));
    d.update_dict(r, |target| *target = annot_dict).unwrap();

    // Non-RL indirect subtypes and numeric subtypes are rejected by Scale::read.
    let geo_ref = d.add(Object::name("GEO"));
    let mut bad_geo = measure.clone();
    bad_geo.set(b"Subtype".to_vec(), Object::Ref(geo_ref));
    assert!(Scale::read(&d, &Object::Dict(bad_geo)).is_err());
    let mut bad_num = measure;
    bad_num.set(b"Subtype".to_vec(), Object::Int(42));
    assert!(Scale::read(&d, &Object::Dict(bad_num)).is_err());

    let listing = list(&d);
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    assert_eq!(listing.measurements.len(), 1);
    let item = &listing.measurements[0];
    assert_eq!(item.id, "area-indirect");
    assert_eq!(item.author, "Architect");
    assert_eq!(item.label, "Floor Plan");
    assert_eq!(item.scale, Scale { y: 3.0, ..Scale::new(2.0, "m", 3).unwrap() });
}

/// An Acrobat-style drawing scale of 1 in = 1 ft whose distances show in feet and sixteenths of
/// inches (ISO 32000-2 §12.9.2): a viewport and a saved measurement using it read, are labelled
/// in feet and inches, and a measurement added inside the viewport keeps the formats.
#[test]
fn compound_and_fractional_scales_read_label_and_carry_into_new_measurements() {
    let feet_inches = "[<< /Type /NumberFormat /U (ft) /C 0.0138888888888889 /D 100 >> << /U (in) /C 12 /F /F /D 16 >>]";
    let measure = format!(
        "<< /Type /Measure /Subtype /RL /R (1 in = 1 ft) /X {feet_inches} /D [<< /U (ft) /C 1 >> << /U (in) /C 12 /F /F /D 16 >>] /A [<< /U (sq ft) /C 1 /F /T >>] >>"
    );
    let mut d = fixture("", &format!("/VP [<< /Type /Viewport /BBox [0 0 612 792] /Measure {measure} >>]"), &[]);
    let scale = scale_at(&d, 0, [10.0, 10.0]).unwrap();
    assert_eq!((scale.unit.as_str(), scale.area_unit.as_str(), scale.precision), ("ft", "sq ft", 0));
    close(scale.x, 1.0 / 72.0);
    let formats = scale.formats.as_ref().unwrap();
    assert_eq!(formats.distance.len(), 2);
    // 3 ft 6 1/2 in at 1 in = 1 ft is 3 in and 6.5 / 12 in on the page: 216 + 39 points.
    let distance = reading(Kind::Distance, &[[0.0, 0.0], [0.0, 255.0]], &scale).unwrap();
    close(distance.value, 255.0 / 72.0);
    // Feet then fractions of inches are written the shop's way.
    assert_eq!(distance.label, "3'-6 1/2\"");
    // Just short of 2 ft carries into the feet; an area of 2.9 sq ft is cut off to 2.
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [143.99, 0.0]], &scale).unwrap().label, "2'-0\"");
    let side = (2.9f64).sqrt() * 72.0;
    assert_eq!(reading(Kind::Area, &[[0.0, 0.0], [side, 0.0], [side, side], [0.0, side]], &scale).unwrap().label, "2 sq ft");

    // Added inside the viewport, as the Measure tool and measure_distance do, the measurement
    // keeps the compound formats and reads the same after a save.
    let mut m = new(Kind::Distance, vec![[0.0, 0.0], [0.0, 255.0]]);
    m.scale = scale.clone();
    add(&mut d, &m, &Meta { date: None, id: "plan".into() }).unwrap();
    let (_, dict) = annot(&d, 0, 0).unwrap();
    assert_eq!(text(&d, &dict, b"Contents"), "3'-6 1/2\"");
    let saved = d.resolve(dict.get(b"Measure").unwrap());
    let saved_d = d.resolve(saved.as_dict().unwrap().get(b"D").unwrap());
    let inches = saved_d.as_array().unwrap()[1].as_dict().unwrap().clone();
    assert_eq!(inches.get(b"F").and_then(Object::as_name), Some(b"F".as_slice()));
    assert_eq!(inches.get(b"D").and_then(Object::as_int), Some(16));
    let reopened = Document::open(Arc::new(write_full(&d, &SaveOptions::default()).unwrap())).unwrap();
    let listing = list(&reopened);
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    assert_eq!(listing.measurements[0].reading.label, "3'-6 1/2\"");
    close(listing.measurements[0].scale.x, scale.x);
    assert_eq!(listing.measurements[0].scale.formats.as_ref().map(|f| (f.x.len(), f.distance.len(), f.area.len())), Some((2, 2, 1)));
    // A plain decimal scale keeps no formats and labels as before.
    assert_eq!(Scale::read(&d, &Object::Dict(Scale::new(2.0, "m", 3).unwrap().dictionary().unwrap())).unwrap().formats, None);
}

/// A compound Y in units of its own (metres and centimetres against feet and inches) is written
/// back as read, with its CYX, so a viewer showing y coordinates reads the same units.
#[test]
fn a_compound_y_keeps_its_units_and_cyx() {
    let x = "[<< /U (ft) /C 0.0138888888888889 >> << /U (in) /C 12 /F /F /D 16 >>]";
    let y = "[<< /U (m) /C 0.000352778 >> << /U (cm) /C 100 /D 10 >>]";
    let measure = format!("<< /Type /Measure /Subtype /RL /X {x} /Y {y} /CYX 3.28084 /D {x} /A [<< /U (sq ft) /C 1 >>] >>");
    let d = fixture("", &format!("/VP [<< /Type /Viewport /BBox [0 0 612 792] /Measure {measure} >>]"), &[]);
    let scale = scale_at(&d, 0, [10.0, 10.0]).unwrap();
    close(scale.y, 0.000352778 * 3.28084);
    let written = scale.dictionary().unwrap();
    close(written.get(b"CYX").and_then(Object::as_f64).unwrap(), 3.28084);
    let ys = written.get(b"Y").and_then(Object::as_array).unwrap();
    let first = ys[0].as_dict().unwrap();
    assert_eq!(text(&d, first, b"U"), "m");
    close(first.get(b"C").and_then(Object::as_f64).unwrap(), 0.000352778);
    assert_eq!(text(&d, ys[1].as_dict().unwrap(), b"U"), "cm");
    let again = Scale::read(&d, &Object::Dict(written)).unwrap();
    close(again.y, scale.y);
    let formats = again.formats.unwrap();
    assert_eq!((formats.y.unwrap()[1].factor, formats.cyx), (100.0, 3.28084));
    // If `Scale.y` is mutated so `self.y / cyx` exceeds the factor bound, `dictionary()` refuses it.
    let mut overflow_y = scale;
    if let Some(f) = &mut overflow_y.formats {
        f.cyx = 1e-12;
    }
    overflow_y.y = 2.0;
    assert!(overflow_y.dictionary().is_err());
}

/// The /Measure dictionary the classic AlmostPDF writes for `1/4" = 1'-0"` (printed by its own
/// `measureDict`): /D is a copy of /X and /A is the square of /X's factor.
const CLASSIC_MEASURE: &str = "<< /Type /Measure /Subtype /RL /R (1/4\" = 1'-0\") \
    /X [<< /Type /NumberFormat /U (ft) /C 0.05555555555555555 /F /D /D 1 >> << /Type /NumberFormat /U (in) /C 12 /F /F /D 16 >>] \
    /D [<< /Type /NumberFormat /U (ft) /C 0.05555555555555555 /F /D /D 1 >> << /Type /NumberFormat /U (in) /C 12 /F /F /D 16 >>] \
    /A [<< /Type /NumberFormat /U (sq ft) /C 0.0030864197530864196 /F /D /D 100 >>] /O [0 0] >>";
/// The same scale as a standard reader writes it: /D and /A convert what /X gave, so /C is 1.
const STANDARD_MEASURE: &str = "<< /Type /Measure /Subtype /RL /R (1/4\" = 1'-0\") \
    /X [<< /Type /NumberFormat /U (ft) /C 0.05555555555555555 /F /D /D 1 >> << /Type /NumberFormat /U (in) /C 12 /F /F /D 16 >>] \
    /D [<< /Type /NumberFormat /U (ft) /C 1 /F /D /D 1 >> << /Type /NumberFormat /U (in) /C 12 /F /F /D 16 >>] \
    /A [<< /Type /NumberFormat /U (sq ft) /C 1 /F /D /D 100 >>] /O [0 0] >>";

/// A page with a viewport named `viewport` over it and a measured line (10'-0" at 1/4" = 1'-0",
/// 180 points) and room (10' by 5': 180 by 90 points) that use `measure`, `marked` as the
/// classic marks its annotations with /JDPDF.
fn drawn(measure: &str, viewport: &str, marked: bool) -> Document {
    let mark = if marked { "/JDPDF <FEFF007B007D> " } else { "" };
    let line = format!("<< /Type /Annot /Subtype /Line /Rect [100 90 280 110] /L [100 100 280 100] /IT /LineDimension {mark}/Measure {measure} >>");
    let room = format!(
        "<< /Type /Annot /Subtype /Polygon /Rect [100 200 280 290] /Vertices [100 200 280 200 280 290 100 290] /IT /PolygonDimension {mark}/Measure {measure} >>"
    );
    fixture("", &format!("/VP [<< /Type /Viewport /BBox [0 0 612 792] /Name ({viewport}) /Measure {measure} >>] /Annots [{line} {room}]"), &[])
}

/// ISO 32000-2 §12.9.2: /X converts user space units to its units, and the first element of /D
/// and of /A converts what /X gave (the existing Acrobat-style test above has /C 1 there). The
/// classic AlmostPDF repeated /X's factor in /D and squared it in /A, so a 10'-0" line read
/// 0'-6 11/16" and a 50 sq ft room 0.15 sq ft. The program shows its own files right, and
/// leaves a file of any other writer as written.
#[test]
fn the_classics_measurements_read_in_feet_and_inches() {
    // A classic file: marked annotations in a viewport named "AlmostPDF".
    let classic = drawn(CLASSIC_MEASURE, "AlmostPDF", true);
    let listing = list(&classic);
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    let [line, room] = listing.measurements.as_slice() else { panic!("{listing:?}") };
    assert_eq!(line.reading.label, "10'-0\"");
    close(line.reading.value, 10.0);
    assert_eq!(room.reading.label, "50.00 sq ft");
    assert_eq!(room.reading.length_label, "30'-0\"");
    close(room.reading.value, 50.0);
    assert_eq!(line.scale.shop_denominator(), Some(16));
    close(line.scale.distance_factor, 1.0);
    // The viewport reads the same, whichever way it is asked: by its name, or by the page's JDPDF_Scale.
    let live = scale_at(&classic, 0, [150.0, 100.0]).unwrap();
    assert_eq!(reading(Kind::Distance, &[[100.0, 100.0], [280.0, 100.0]], &live).unwrap().label, "10'-0\"");
    let by_page = fixture(
        "",
        &format!("/JDPDF_Scale <FEFF007B007D> /VP [<< /Type /Viewport /BBox [0 0 612 792] /Name (Detail) /Measure {CLASSIC_MEASURE} >>]"),
        &[],
    );
    let live = scale_at(&by_page, 0, [150.0, 100.0]).unwrap();
    assert_eq!(reading(Kind::Distance, &[[100.0, 100.0], [280.0, 100.0]], &live).unwrap().label, "10'-0\"");

    // A standard file (/C 1, as Acrobat writes it) reads 10'-0" as it is.
    let standard = drawn(STANDARD_MEASURE, "Viewport 1", false);
    let standard = list(&standard);
    assert_eq!(standard.measurements.iter().map(|m| m.reading.label.as_str()).collect::<Vec<_>>(), ["10'-0\"", "50.00 sq ft"]);

    // The same dictionary of another writer, D repeating X, is read as written: the file says 0'-6 11/16".
    let foreign = list(&drawn(CLASSIC_MEASURE, "Viewport 1", false));
    assert_eq!(foreign.measurements.first().map(|m| m.reading.label.as_str()), Some("0'-6 11/16\""));
    // A classic mark with a dictionary that does not repeat X is not touched either.
    let marked_standard = list(&drawn(STANDARD_MEASURE, "AlmostPDF", true));
    assert_eq!(marked_standard.measurements.first().map(|m| m.reading.label.as_str()), Some("10'-0\""));

    // Read once and written again, the file is a standard one: other readers, and this one, agree.
    let mut again = fixture("", "", &[]);
    let mut m = new(Kind::Distance, vec![[100.0, 100.0], [280.0, 100.0]]);
    m.scale = line.scale.clone();
    add(&mut again, &m, &Meta::default()).unwrap();
    let (_, dict) = annot(&again, 0, 0).unwrap();
    assert_eq!(text(&again, &dict, b"Contents"), "10'-0\"");
    let saved = again.resolve(dict.get(b"Measure").unwrap());
    let saved_d = again.resolve(saved.as_dict().unwrap().get(b"D").unwrap());
    close(saved_d.as_array().unwrap()[0].as_dict().unwrap().get(b"C").and_then(Object::as_f64).unwrap(), 1.0);
    let saved_a = again.resolve(saved.as_dict().unwrap().get(b"A").unwrap());
    close(saved_a.as_array().unwrap()[0].as_dict().unwrap().get(b"C").and_then(Object::as_f64).unwrap(), 1.0);
    let reread = list(&Document::open(Arc::new(write_full(&again, &SaveOptions::default()).unwrap())).unwrap());
    assert_eq!(reread.measurements[0].reading.label, "10'-0\"");
}

/// A plain (single-unit) scale written by the classic has the same duplicated factors: a metric
/// one reads right too.
#[test]
fn a_classic_metric_scale_reads_right() {
    // 1:50: 1 pt is 50 * 25.4 / 72 mm = 0.0176389 m.
    let metre = 0.0254 * 50.0 / 72.0;
    let measure = format!(
        "<< /Type /Measure /Subtype /RL /R (1:50) /X [<< /Type /NumberFormat /U (m) /C {metre} /F /D /D 1000 >>] \
         /D [<< /Type /NumberFormat /U (m) /C {metre} /F /D /D 1000 >>] /A [<< /Type /NumberFormat /U (m) /C {} /F /D /D 100 >>] >>",
        metre * metre
    );
    let classic = Document::open(Arc::new(
        Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>")
            .obj(format!("<< /Type /Page /Parent 2 0 R /VP [<< /Type /Viewport /BBox [0 0 612 792] /Name (AlmostPDF) /Measure {measure} >>] >>"))
            .build(),
    ))
    .unwrap();
    let scale = scale_at(&classic, 0, [10.0, 10.0]).unwrap();
    // 72 points of paper: one inch, 50 inches = 1.27 m.
    close(reading(Kind::Distance, &[[0.0, 0.0], [72.0, 0.0]], &scale).unwrap().value, 1.27);
    close(reading(Kind::Area, &[[0.0, 0.0], [72.0, 0.0], [72.0, 72.0], [0.0, 72.0]], &scale).unwrap().value, 1.27 * 1.27);
}

/// A scale in feet and inches: the reading, the saved label and the number formats other
/// programs show.
#[test]
fn architectural_scales_read_and_save_in_feet_and_inches() {
    let quarter = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.25, 12.0, 16).unwrap();
    assert_eq!(quarter.ratio, "1/4\" = 1'-0\"");
    assert_eq!(quarter.shop_denominator(), Some(16));
    close(quarter.x, 1.0 / 18.0);
    let distance = |points: &[Point]| reading(Kind::Distance, points, &quarter).unwrap();
    assert_eq!(distance(&[[0.0, 0.0], [180.0, 0.0]]).label, "10'-0\"");
    // 12'-3 5/16" is 147.3125 in; at 48:1 on paper, 3.0690 in or 220.97 pt.
    let twelve = 147.3125 / 48.0 * 72.0;
    assert_eq!(distance(&[[0.0, 0.0], [twelve, 0.0]]).label, "12'-3 5/16\"");
    assert_eq!(distance(&[[0.0, 0.0], [0.0, 13.125]]).label, "0'-8 3/4\"");
    close(distance(&[[0.0, 0.0], [180.0, 0.0]]).value, 10.0);
    // A reading just under the next foot carries into it.
    assert_eq!(distance(&[[0.0, 0.0], [(143.0 + 15.0 / 16.0) / 48.0 * 72.0, 0.0]]).label, "11'-11 15/16\"");
    assert_eq!(distance(&[[0.0, 0.0], [(143.0 + 15.0 / 16.0 + 1.0 / 32.0) / 48.0 * 72.0, 0.0]]).label, "12'-0\"");
    // The room: 10' by 5'.
    let room = reading(Kind::Area, &[[0.0, 0.0], [180.0, 0.0], [180.0, 90.0], [0.0, 90.0]], &quarter).unwrap();
    assert_eq!((room.label.as_str(), room.length_label.as_str()), ("50.00 sq ft", "30'-0\""));
    // A perimeter's label is its length; its length_label the same.
    let path = reading(Kind::Perimeter, &[[0.0, 0.0], [180.0, 0.0], [180.0, 90.0]], &quarter).unwrap();
    assert_eq!((path.label.as_str(), path.length_label.as_str()), ("15'-0\"", "15'-0\""));

    // The precision is the picker's: half an inch to 1/64".
    for (den, label) in [(2, "0'-6 1/2\""), (4, "0'-6 1/2\""), (16, "0'-6 3/8\""), (64, "0'-6 13/32\"")] {
        let s = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.25, 12.0, den).unwrap();
        assert_eq!(s.shop_denominator(), Some(den));
        // 6.4 in real.
        assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [6.4 / 48.0 * 72.0, 0.0]], &s).unwrap().label, label, "1/{den}");
    }

    // Saved as the standard compound format: /X and /D with feet then inches in /F fractions
    // of /D 16, /D's feet converting X's by 1, and the label in /R.
    let dict = quarter.dictionary().unwrap();
    let d =
        Document::open(Arc::new(Pdf::new().obj("<< /Type /Catalog /Pages 2 0 R >>").obj("<< /Type /Pages /Kids [] /Count 0 >>").build())).unwrap();
    let array = |key: &[u8]| dict.get(key).and_then(Object::as_array).unwrap().to_vec();
    let entry = |a: &[Object], i: usize| a[i].as_dict().unwrap().clone();
    let (x, dd, a) = (array(b"X"), array(b"D"), array(b"A"));
    assert_eq!(text(&d, &entry(&x, 0), b"U"), "ft");
    close(entry(&x, 0).get(b"C").and_then(Object::as_f64).unwrap(), 1.0 / 18.0);
    close(entry(&dd, 0).get(b"C").and_then(Object::as_f64).unwrap(), 1.0);
    for inches in [entry(&x, 1), entry(&dd, 1)] {
        assert_eq!(text(&d, &inches, b"U"), "in");
        close(inches.get(b"C").and_then(Object::as_f64).unwrap(), 12.0);
        assert_eq!(inches.get(b"F").and_then(Object::as_name), Some(b"F".as_slice()));
        assert_eq!(inches.get(b"D").and_then(Object::as_int), Some(16));
    }
    assert_eq!(text(&d, &entry(&a, 0), b"U"), "sq ft");
    close(entry(&a, 0).get(b"C").and_then(Object::as_f64).unwrap(), 1.0);
    assert_eq!(text(&d, &dict, b"R"), "1/4\" = 1'-0\"");
    // Read back, it is the same scale.
    let back = Scale::read(&d, &Object::Dict(dict)).unwrap();
    assert_eq!(back.shop_denominator(), Some(16));
    assert_eq!(back.ratio, quarter.ratio);
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [180.0, 0.0]], &back).unwrap().label, "10'-0\"");
    assert_eq!(reading(Kind::Area, &[[0.0, 0.0], [180.0, 0.0], [180.0, 90.0], [0.0, 90.0]], &back).unwrap().label, "50.00 sq ft");
}

/// A viewport and a measurement of this scale survive a save, and keep the shop's label in the
/// annotation's contents and caption.
#[test]
fn an_architectural_viewport_and_measurement_roundtrip() {
    let mut d = fixture("", "", &[]);
    let scale = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.125, 12.0, 16).unwrap();
    set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "AlmostPDF", &scale).unwrap();
    let at = scale_at(&d, 0, [50.0, 50.0]).unwrap();
    assert_eq!(at.ratio, "1/8\" = 1'-0\"");
    let mut m = new(Kind::Distance, vec![[50.0, 50.0], [50.0, 50.0 + 1.0 / 96.0 * 72.0 * 120.0]]);
    m.scale = at;
    add(&mut d, &m, &Meta::default()).unwrap();
    let reopened = Document::open(Arc::new(write_full(&d, &SaveOptions::default()).unwrap())).unwrap();
    let listing = list(&reopened);
    assert!(listing.unsupported.is_empty(), "{:?}", listing.unsupported);
    // 1/8" = 1'-0": 1 pt is 1/72 in of paper = 96/72 in real; 90 pt is 10'-0".
    assert_eq!(listing.measurements[0].reading.label, "10'-0\"");
    let (_, dict) = annot(&reopened, 0, 0).unwrap();
    assert_eq!(text(&reopened, &dict, b"Contents"), "10'-0\"");
    assert_eq!(text(&reopened, &dict, b"PCMeasureValue"), "10'-0\"");
}

/// A calibration of two points and the real length typed as `12'-0"`, and a page with a UserUnit.
#[test]
fn calibrating_in_feet_and_inches_names_the_scale_it_equals() {
    // Two points 3 in of paper apart that are 11'-0" are no listed scale.
    let a = [0.0, 0.0];
    let b = [0.0, 3.0 * 72.0];
    let s = Scale::calibrated(a, b, 3.0, 132.0, 16).unwrap();
    assert_eq!(s.ratio, "Calibrated: 3\" = 11'-0\"");
    assert_eq!(reading(Kind::Distance, &[a, b], &s).unwrap().label, "11'-0\"");
    // 3 in that are 12'-0" are 1/4" = 1'-0".
    assert_eq!(Scale::calibrated(a, b, 3.0, 144.0, 16).unwrap().ratio, "1/4\" = 1'-0\"");
    // A quarter inch of paper that is a foot is the listed scale, whatever the points.
    let s = Scale::calibrated([10.0, 10.0], [10.0, 28.0], 0.25, 12.0, 16).unwrap();
    assert_eq!(s.ratio, "1/4\" = 1'-0\"");
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [0.0, 18.0]], &s).unwrap().label, "1'-0\"");
    // A page with UserUnit 2: a display point is two user units, so 360 user units are 10'-0".
    let s = Scale::architectural([0.0, 0.0], [2.0, 0.0], 0.25, 12.0, 16).unwrap();
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [360.0, 0.0]], &s).unwrap().label, "10'-0\"");
    for (paper, real) in [(0.0, 12.0), (0.25, 0.0), (f64::NAN, 12.0), (0.25, f64::INFINITY)] {
        assert!(Scale::architectural([0.0, 0.0], [1.0, 0.0], paper, real, 16).is_err());
        assert!(Scale::calibrated([0.0, 0.0], [1.0, 0.0], paper, real, 16).is_err());
    }
    assert!(Scale::architectural([0.0, 0.0], [0.0, 0.0], 0.25, 12.0, 16).is_err());
}

/// A metric ratio is labelled as the shop writes it and reads in metres.
#[test]
fn a_metric_ratio_is_labelled_1_to_n_and_reads_in_metres() {
    let s = Scale::metric([0.0, 0.0], [1.0, 0.0], 50.0, 3).unwrap();
    assert_eq!(s.ratio, "1:50");
    assert_eq!(s.shop_denominator(), None);
    // 72 points are an inch of paper: 25.4 mm x 50 is 1.27 m.
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [72.0, 0.0]], &s).unwrap().label, "1.270 m");
    assert!(Scale::metric([0.0, 0.0], [1.0, 0.0], 0.0, 3).is_err());
}

/// Feet and inches kept from a file of another program read the shop's way too; other formats don't.
#[test]
fn another_programs_feet_and_inches_read_the_shops_way() {
    let feet_inches = "[<< /Type /NumberFormat /U (ft) /C 0.0138888888888889 /D 100 >> << /U (in) /C 12 /F /F /D 8 >>]";
    let measure = format!(
        "<< /Type /Measure /Subtype /RL /R (1 in = 1 ft) /X {feet_inches} /D [<< /U (ft) /C 1 >> << /U (in) /C 12 /F /F /D 8 >>] /A [<< /U (sq ft) /C 1 /F /T >>] >>"
    );
    let d = fixture("", &format!("/VP [<< /Type /Viewport /BBox [0 0 612 792] /Measure {measure} >>]"), &[]);
    let scale = scale_at(&d, 0, [10.0, 10.0]).unwrap();
    assert_eq!(scale.shop_denominator(), Some(8));
    // 255 pt is 3.54 in on paper: 3 ft 6 1/2 in; the shop writes 3'-6 1/2".
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [0.0, 255.0]], &scale).unwrap().label, "3'-6 1/2\"");
    // Decimal inches are not a fraction: they keep the program's own labels.
    let decimal = Scale::read(
        &d,
        &Object::Dict({
            let mut s = scale.dictionary().unwrap();
            let mut inches = Dict::new();
            inches.set(b"U".to_vec(), PdfString::text("in"));
            inches.set(b"C".to_vec(), Object::Real(12.0));
            inches.set(b"D".to_vec(), Object::Int(10));
            let mut feet = Dict::new();
            feet.set(b"U".to_vec(), PdfString::text("ft"));
            feet.set(b"C".to_vec(), Object::Real(1.0));
            s.set(b"D".to_vec(), Object::Array(vec![Object::Dict(feet), Object::Dict(inches)]));
            s
        }),
    )
    .unwrap();
    assert_eq!(decimal.shop_denominator(), None);
    assert_eq!(reading(Kind::Distance, &[[0.0, 0.0], [0.0, 255.0]], &decimal).unwrap().label, "3 ft 6.5 in");
}

// ───────────────────────────── counts, totals and the takeoff ─────────────────────────────

use crate::count::{self, NewCountMarks, Symbol, add_marks};
use crate::takeoff::{self, Source};

fn marks(points: &[Point], subject: &str, after: Option<Point>) -> NewCountMarks {
    NewCountMarks { points: points.to_vec(), after, author: "Est".into(), ..NewCountMarks::one(0, [0.0, 0.0], subject) }
}
fn dated() -> Meta {
    Meta { date: Some("D:20261127120000Z".into()), id: "count-1".into() }
}
fn reopened(d: &Document) -> Document {
    Document::open(Arc::new(write_full(d, &SaveOptions::default()).unwrap())).unwrap()
}

/// A count is one standard ink annotation with a stroke shape per mark: it reads back, in this
/// program and after a save, with the marks, subject, look and the number as its comment.
#[test]
fn a_count_is_saved_as_one_ink_annotation_and_reads_back() {
    for symbol in Symbol::ALL {
        let mut d = fixture("", "", &[]);
        let mut new = marks(&[[100.0, 200.0], [150.5, 220.25]], "SD-1", None);
        new.symbol = symbol;
        new.size = 12.0;
        let first = add_marks(&mut d, &NewCountMarks { points: vec![[100.0, 200.0]], ..new.clone() }, &dated()).unwrap();
        // The second click continues the count: still one annotation, still one position.
        let second = add_marks(&mut d, &NewCountMarks { points: vec![[150.5, 220.25]], after: Some([100.0, 200.0]), ..new }, &dated()).unwrap();
        assert_eq!(first, second);
        let back = reopened(&d);
        let listing = list(&back);
        let [c] = listing.counts.as_slice() else { panic!("{:?}", listing.counts) };
        assert_eq!((c.subject.as_str(), c.symbol, c.size, c.author.as_str(), c.classic), ("SD-1", symbol, 12.0, "Est", false));
        assert_eq!(c.points, vec![[100.0, 200.0], [150.5, 220.25]]);
        assert_eq!(c.modified, "2026-11-27T12:00:00.000Z");
        // What another program sees: ink, one stroke shape per mark, the number as its comment.
        let (_, dict) = annot(&back, 0, 0).unwrap();
        assert_eq!(dict.name(b"Subtype"), Some(&b"Ink"[..]));
        assert_eq!(dict.name(b"IT"), Some(count::INTENT.as_bytes()));
        assert_eq!(text(&back, &dict, b"Subj"), "SD-1");
        assert_eq!(text(&back, &dict, b"Contents"), "2");
        let strokes = back.resolve(dict.get(b"InkList").unwrap()).as_array().unwrap().len();
        assert_eq!(
            strokes,
            2 * match symbol {
                Symbol::Square => 4,
                Symbol::Circle => 1,
                _ => 2,
            }
        );
        assert!(dict.get(b"AP").is_some());
        assert!(list(&back).measurements.is_empty() && list(&back).unsupported.is_empty());
    }
}

/// A click continues the count only when it follows that count's last mark with the same
/// subject; after an undo, or with another subject, it starts a count of its own.
#[test]
fn a_mark_continues_only_the_count_it_follows() {
    let mut d = fixture("", "", &[]);
    add_marks(&mut d, &marks(&[[10.0, 10.0]], "SD-1", None), &dated()).unwrap();
    add_marks(&mut d, &marks(&[[20.0, 20.0]], "SD-1", Some([10.0, 10.0])), &dated()).unwrap();
    // Another subject, another count; and a click that follows a mark which is not there.
    add_marks(&mut d, &marks(&[[30.0, 30.0]], "SD-2", Some([20.0, 20.0])), &dated()).unwrap();
    add_marks(&mut d, &marks(&[[40.0, 40.0]], "SD-2", Some([99.0, 99.0])), &dated()).unwrap();
    let counts = list(&d).counts;
    assert_eq!(counts.iter().map(|c| (c.subject.as_str(), c.points.len())).collect::<Vec<_>>(), [("SD-1", 2), ("SD-2", 1), ("SD-2", 1)]);
    assert!(add_marks(&mut d, &NewCountMarks { size: 1.0, ..marks(&[[1.0, 1.0]], "x", None) }, &dated()).is_err());
    assert!(add_marks(&mut d, &marks(&[], "x", None), &dated()).is_err());
    // A count another program moved reads where it is now.
    let (r, mut dict) = annot(&d, 0, 0).unwrap();
    let moved: Vec<Object> = d
        .resolve(dict.get(b"InkList").unwrap())
        .as_array()
        .unwrap()
        .iter()
        .map(|s| Object::Array(d.resolve(s).as_array().unwrap().iter().map(|n| Object::Real(n.as_f64().unwrap() + 5.0)).collect()))
        .collect();
    dict.set(b"InkList".to_vec(), Object::Array(moved));
    d.update_dict(r, |t| *t = dict).unwrap();
    let c = &list(&d).counts[0];
    assert!(c.points.iter().zip([[15.0, 15.0], [25.0, 25.0]]).all(|(a, b)| distance(*a, b) < 0.01), "{:?}", c.points);
    // Deleting a count is deleting its annotation.
    pdfcraft_annot::delete_annotation(&mut d, 0, 0).unwrap();
    assert_eq!(list(&d).counts.len(), 2);
}

/// A count the classic AlmostPDF wrote (its own `writeAnnot`, run with node for three `SD-1`
/// check marks): an ink annotation with the markup as JSON in /JDPDF.
const CLASSIC_COUNT: &str = "<< /Type /Annot /Subtype /Ink /Rect [ 95.75 196.25 304.75 404.25 ] /NM <FEFF006D005F00630031> \
/T <FEFF0045007300740069006D00610074006F0072> /Subj <FEFF00530044002D0031> /Contents <FEFF0033> /M (D:20261127120000Z) \
/CreationDate (D:20261127120000Z) /F 4 /C [ 0.816 0.125 0.565 ] /CA 1 /BS << /Type /Border /W 1 /S /S >> \
/InkList [ [ 96.5 200 99 197 104 203.5 ] [ 147 220.25 149.5 217.25 154.5 223.75 ] [ 296.5 400 299 397 304 403.5 ] ] \
/JDPDF <FEFF007B0022006900640022003A0022006D005F006300310022002C002200740079007000650022003A0022006D002D0063006F0075006E00740022002C00220063006F006C006F00720022003A002200230064003000320030003900300022002C002200730069007A00650022003A00310030002C002200730079006D0062006F006C0022003A00220063006800650063006B0022002C00220070007400730022003A005B003100300030002C003200300030002C003100350030002E0035002C003200320030002E00320035002C003300300030002C003400300030005D002C00220061007500740068006F00720022003A00220045007300740069006D00610074006F00720022002C0022007300750062006A0065006300740022003A002200530044002D00310022002C00220063006F006D006D0065006E00740022003A00220022002C002200630072006500610074006500640022003A00220032003000320036002D00310031002D00320037005400310032003A00300030003A00300030002E003000300030005A0022002C0022006D006F0064006900660069006500640022003A00220032003000320036002D00310031002D00320037005400310032003A00300030003A00300030002E003000300030005A0022002C0022006C006F0063006B006500640022003A00660061006C00730065002C0022007700690064007400680022003A0031002C0022006F0070006100630069007400790022003A0031007D> >>";

#[test]
fn the_classics_counts_read_as_counts() {
    let d = fixture("", &format!("/Annots [{CLASSIC_COUNT}]"), &[]);
    let listing = list(&d);
    assert!(listing.measurements.is_empty() && listing.unsupported.is_empty());
    let [c] = listing.counts.as_slice() else { panic!("{listing:?}") };
    assert_eq!(c.points, vec![[100.0, 200.0], [150.5, 220.25], [300.0, 400.0]]);
    assert_eq!((c.subject.as_str(), c.symbol, c.size, c.author.as_str(), c.id.as_str()), ("SD-1", Symbol::Check, 10.0, "Estimator", "m_c1"));
    assert!(c.classic);
    assert_eq!(c.modified, "2026-11-27T12:00:00.000Z");
    assert!(c.color.iter().zip([0.816, 0.125, 0.565]).all(|(a, b)| (a - b).abs() < 0.01), "{:?}", c.color);
    // Another classic pen stroke is not a count.
    let pen = CLASSIC_COUNT.replace("m-count", "pen").replace("0022006D002D0063006F0075006E0074", "00220070006500");
    assert!(list(&fixture("", &format!("/Annots [{pen}]"), &[])).counts.is_empty());
}

/// The classic's line (10'-0") and room (50 sq ft) plus a count of three, as the classic's
/// takeoff panel totals them.
fn job() -> Document {
    let mut d = drawn(CLASSIC_MEASURE, "AlmostPDF", true);
    add_marks(&mut d, &marks(&[[10.0, 10.0], [20.0, 20.0], [30.0, 30.0]], "SD-1", None), &dated()).unwrap();
    d
}

#[test]
fn totals_add_up_by_type_and_subject() {
    let mut d = job();
    add_marks(&mut d, &marks(&[[40.0, 40.0]], "SD-1", Some([30.0, 30.0])), &dated()).unwrap();
    add_marks(&mut d, &marks(&[[50.0, 50.0]], "VD-2", None), &dated()).unwrap();
    // A second line of the same (empty) subject adds to the first.
    let mut line = new(Kind::Distance, vec![[100.0, 300.0], [280.0, 300.0]]);
    line.scale = scale_at(&d, 0, [150.0, 300.0]).unwrap();
    line.subject = "24x12 SA".into();
    add(&mut d, &line, &Meta::default()).unwrap();
    add(&mut d, &line, &Meta::default()).unwrap();
    let all = takeoff::totals(&list(&d), None);
    let view = all.iter().map(|t| (t.kind.name(), t.subject.as_str(), t.items, t.display.as_str())).collect::<Vec<_>>();
    assert_eq!(
        view,
        [
            ("length", "", 1, "10'-0\""),
            ("area", "", 1, "50.00 sq ft"),
            ("count", "SD-1", 1, "4 ea"),
            ("count", "VD-2", 1, "1 ea"),
            ("length", "24x12 SA", 2, "20'-0\""),
        ]
    );
    assert_eq!(all[1].perimeter_display.as_deref(), Some("30'-0\""));
    assert_eq!(all[2].members, vec![(0, 2)]);
    assert!((all[4].length_in.unwrap() - 240.0).abs() < 1e-6);
    // One page: the same job has everything on its one page; another page has nothing.
    assert_eq!(takeoff::totals(&list(&d), Some(0)).len(), 5);
    assert!(takeoff::totals(&list(&d), Some(1)).is_empty());
}

/// The takeoff is the classic's `jdpdf-takeoff` version 1: its field names, in its order, and its
/// inches and square inches. The expected keys are what the classic's `takeoffText` printed (run
/// with node) for a line, a room and a count of three.
#[test]
fn the_takeoff_json_has_the_classics_shape() {
    let d = job();
    let labels = ["M-101".to_string()];
    let json = takeoff::takeoff_json(&list(&d), &Source { file: "job.pdf", exported: "2026-11-27T12:00:00.000Z", page_labels: &labels });
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
    let classic_top = ["exported", "file", "format", "items", "totals", "units", "version"].map(String::from).into_iter().collect();
    assert_eq!(keys(&v), classic_top);
    assert_eq!((v["format"].as_str(), v["version"].as_i64(), v["units"].as_str()), (Some("jdpdf-takeoff"), Some(1), Some("inches")));
    let item_keys: Vec<&str> =
        "id page pageLabel type subject comment lengthIn areaSqIn perimeterIn count display scale points author modified".split(' ').collect();
    let total_keys: Vec<&str> = "subject type items lengthIn areaSqIn perimeterIn count".split(' ').collect();
    // Same keys as the classic, and written in the same order (one space of indent per level).
    let written = |depth: usize, after: &str| -> Vec<String> {
        let pad = " ".repeat(depth);
        json.split_once(after)
            .unwrap()
            .1
            .lines()
            .skip(1)
            .take_while(|l| l.starts_with(&pad))
            .filter(|l| l[pad.len()..].starts_with('"'))
            .map(|l| l.trim().split('"').nth(1).unwrap().to_string())
            .collect()
    };
    assert_eq!(written(3, "\"items\": [\n  {"), item_keys);
    assert_eq!(written(3, "\"totals\": [\n  {"), total_keys);
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    let [line, room, count] = [&items[0], &items[1], &items[2]];
    // The classic's numbers for the same data: 120 in, 7200 sq in, 360 in, 3, and its scale 1/4" = 1'-0".
    assert_eq!(
        (line["type"].as_str(), line["lengthIn"].as_f64(), line["page"].as_i64(), line["pageLabel"].as_str()),
        (Some("length"), Some(120.0), Some(1), Some("M-101"))
    );
    assert_eq!(
        (room["type"].as_str(), room["areaSqIn"].as_f64(), room["perimeterIn"].as_f64(), room["lengthIn"].is_null()),
        (Some("area"), Some(7200.0), Some(360.0), true)
    );
    assert_eq!(
        (count["type"].as_str(), count["count"].as_i64(), count["subject"].as_str(), count["lengthIn"].is_null()),
        (Some("count"), Some(3), Some("SD-1"), true)
    );
    assert!((line["scale"]["inchesPerPoint"].as_f64().unwrap() - 0.6666666666666666).abs() < 1e-9);
    assert_eq!(line["scale"]["units"], "ft-in");
    assert_eq!(line["scale"]["label"], "1/4\" = 1'-0\"");
    assert_eq!(line["points"], serde_json::json!([100, 100, 280, 100]));
    assert_eq!(count["points"], serde_json::json!([10, 10, 20, 20, 30, 30]));
    assert!(count["scale"].is_null());
    // Whole numbers are written as the classic writes them.
    assert!(json.contains("\"lengthIn\": 120,"), "{json}");
    let totals = v["totals"].as_array().unwrap();
    assert_eq!(totals.iter().map(|t| t["subject"].as_str().unwrap()).collect::<Vec<_>>(), ["Length", "Area", "SD-1"]);
    assert_eq!((totals[2]["count"].as_i64(), totals[2]["lengthIn"].is_null()), (Some(3), true));
}

#[test]
fn the_csv_has_the_takeoff_columns() {
    let d = job();
    let csv = takeoff::csv_listing(&list(&d));
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("Page,Index,Type,Value,Unit,Label,Author,Scale,Subject,Display,Length (in),Area (sq in),Perimeter (in),Count"));
    let rows: Vec<&str> = lines.collect();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].starts_with("1,1,distance,10,\"ft\""), "{}", rows[0]);
    assert!(rows[0].contains("\"10'-0\"\"\"") && rows[0].ends_with(",120,,,"), "{}", rows[0]);
    assert!(rows[1].contains("\"50.00 sq ft\"") && rows[1].ends_with(",,7200,360,"), "{}", rows[1]);
    assert!(rows[2].starts_with("1,3,count,3,\"ea\"") && rows[2].contains("\"SD-1\"") && rows[2].ends_with(",,,,3"), "{}", rows[2]);
    // The measurements alone, as before, with the new columns after the old ones.
    assert!(csv_of_measurements(&d).starts_with("Page,Index,Type,Value,Unit,Label,Author,Scale,"));
}
fn csv_of_measurements(d: &Document) -> String {
    csv(&list(d).measurements)
}

/// A page 612 x 792 with a scale over it (1/4" = 1'-0": 48 real inches to the paper inch) and an enlarged-plan zone
/// at twice that (1/2" = 1'-0"), and a distance measured in each before either scale was set (at true size).
fn page_with_zone() -> Document {
    let mut d = fixture("", "", &[]);
    let quarter = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.25, 12.0, 16).unwrap();
    set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "Drawing scale", &quarter).unwrap();
    let meta = Meta { date: Some("D:20261130120000Z".into()), id: "m1".into() };
    let true_size = Scale::new(1.0 / 72.0, "in", 2).unwrap();
    for points in [vec![[50.0, 50.0], [122.0, 50.0]], vec![[420.0, 620.0], [492.0, 620.0]]] {
        add(&mut d, &NewMeasurement { scale: true_size.clone(), ..new(Kind::Distance, points) }, &meta).unwrap();
    }
    let half = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.5, 12.0, 16).unwrap();
    set_scale(&mut d, 0, [400.0, 600.0, 600.0, 780.0], "ENLARGED PLAN", &half).unwrap();
    d
}

#[test]
fn a_zone_is_told_from_the_pages_own_scale_and_can_be_taken_off() {
    let mut d = page_with_zone();
    let all = zones::viewports(&d, 0).unwrap();
    assert_eq!(all.iter().filter(|v| v.whole_page).count(), 1, "the scale over the page is not a zone");
    let zone = zones::zones(&d, 0).unwrap();
    assert_eq!(zone.len(), 1);
    assert_eq!(zone[0].name, "ENLARGED PLAN");
    let in_zone = zones::viewport_scale_at(&d, 0, [500.0, 700.0]).unwrap().unwrap();
    let outside = zones::viewport_scale_at(&d, 0, [50.0, 50.0]).unwrap().unwrap();
    assert!(zones::inches_per_point(&outside).unwrap() > zones::inches_per_point(&in_zone).unwrap(), "the enlarged plan stands for less");
    zones::remove_viewport(&mut d, 0, zone[0].index).unwrap();
    assert!(zones::zones(&d, 0).unwrap().is_empty());
    // the page's own scale holds there again
    assert_eq!(zones::viewport_scale_at(&d, 0, [500.0, 700.0]).unwrap(), Some(outside));
}

#[test]
fn measurements_keep_their_scale_until_re_measured_and_the_zone_keeps_its_own() {
    let mut d = page_with_zone();
    let inches = |m: &Measurement| m.reading.value * takeoff::inches_per_unit(&m.scale.unit).unwrap();
    let before = list(&d).measurements;
    assert!(before.iter().all(|m| (inches(m) - 1.0).abs() < 1e-6), "measured at true size: an inch each");
    let meta = Meta { date: Some("D:20261130120500Z".into()), id: "m2".into() };
    // the page's scale: only the one outside the zone
    let done = zones::remeasure(&mut d, 0, None, &meta).unwrap();
    assert_eq!(done.len(), 1);
    let after = list(&d).measurements;
    let outside = after.iter().find(|m| m.points[0][0] < 300.0).unwrap();
    let inside = after.iter().find(|m| m.points[0][0] > 300.0).unwrap();
    assert!(inches(outside) > 10.0 * inches(inside), "the one outside is now 4'-0\", the one in the zone still an inch");
    // the zone's scale: the one in it
    let done = zones::remeasure(&mut d, 0, Some([400.0, 600.0, 600.0, 780.0]), &meta).unwrap();
    assert_eq!(done.len(), 1);
    let again = list(&d).measurements;
    let (o, i) = (again.iter().find(|m| m.points[0][0] < 300.0).unwrap(), again.iter().find(|m| m.points[0][0] > 300.0).unwrap());
    assert!(inches(o) > inches(i) && inches(i) > 1.0, "the enlarged plan reads half what the page does");
    // a second time changes nothing
    assert!(zones::remeasure(&mut d, 0, None, &meta).unwrap().is_empty());
}

#[test]
fn a_page_the_classic_scaled_says_the_same_in_its_own_json_after_a_change() {
    let mut d = fixture("", r#"/JDPDF_Scale (x)"#, &[]);
    let quarter = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.25, 12.0, 16).unwrap();
    set_scale(&mut d, 0, [0.0, 0.0, 612.0, 792.0], "Drawing scale", &quarter).unwrap();
    let half = Scale::architectural([0.0, 0.0], [1.0, 0.0], 0.5, 12.0, 16).unwrap();
    set_scale(&mut d, 0, [400.0, 600.0, 600.0, 780.0], "ENLARGED PLAN", &half).unwrap();
    let read = |d: &Document| -> serde_json::Value {
        let p = pdfcraft_model::pages(d)[0].clone();
        serde_json::from_str(&d.resolve(p.dict.get(b"JDPDF_Scale").unwrap()).as_string().unwrap().to_text()).unwrap()
    };
    let j = read(&d);
    assert_eq!(j["units"], "ft-in");
    assert!((j["ratio"].as_f64().unwrap() - 48.0 / 72.0).abs() < 1e-9, "real inches per point, as the classic keeps it");
    assert_eq!(j["zones"].as_array().unwrap().len(), 1);
    assert!(j["zones"][0]["scale"]["ratio"].as_f64().unwrap() < j["ratio"].as_f64().unwrap());
    let zone = zones::zones(&d, 0).unwrap()[0].index;
    zones::remove_viewport(&mut d, 0, zone).unwrap();
    assert!(read(&d).get("zones").is_none(), "the zone left the classic's JSON too");
}
