//! Tests of text boxes, callouts, stamps, signatures, Replace Text, links, redaction marks and dimensions kept as the
//! classic AlmostPDF's own, against what the classic's own writer and appearance builder wrote for made-up markups
//! (`review_fixtures.rs`; the generator scripts are not kept in the repository).

use super::review_fixtures::{CLASSIC, DRAWN};
use super::tests::{annot_at, page_with, reopen, same};
use super::*;
use crate::types::{LineEnding, Markup, NewAnnotation, OverlayLook, Shape, StampKind, Style, TextReplacement};

fn meta(date: &str, id: &str) -> Meta {
    Meta { date: Some(date.into()), id: id.into() }
}

fn json(doc: &Document, i: usize) -> Option<Map<String, Value>> {
    super::super::json_of(doc, &annot_at(doc, i))
}

fn first_x(j: &Map<String, Value>) -> f64 {
    let first = |k: &str| j.get(k).and_then(Value::as_array).and_then(|a| a.first().cloned());
    let v = first("rect").or_else(|| first("pts")).or_else(|| first("quads").and_then(|q| q.as_array()?.first().cloned()));
    v.and_then(|v| v.as_f64()).unwrap_or(f64::NAN)
}

/// The fields the classic draws each kind kept here from (and its comment).
fn read_from(kind: &str) -> &'static [&'static str] {
    match kind {
        "text" => &["rect", "text", "color", "fontColor", "fontSize", "fill", "width", "opacity", "align", "rot"],
        "callout" => &["rect", "text", "leader", "color", "fontColor", "fontSize", "fill", "width", "opacity", "align"],
        "image" => &["rect", "rot", "assetId", "opacity"],
        "link" => &["rect", "target", "color", "width", "dash"],
        "redact" => &["rect", "redactFill", "color", "width", "opacity", "comment"],
        _ => &[],
    }
}

fn r(doc: &Document, i: usize) -> pdfcraft_cos::ObjRef {
    let p = crate::lookup::page_refs(doc).expect("pages")[0];
    crate::lookup::annots(doc, p)[i].as_ref().expect("indirect")
}

#[test]
fn each_review_markup_the_classic_wrote_reads_back_field_by_field() {
    for (kind, annot) in CLASSIC {
        let mut doc = page_with(&[annot]);
        let d = annot_at(&doc, 0);
        let classic = super::super::json_of(&doc, &d).unwrap_or_else(|| panic!("{kind}: the classic's own"));
        assert_eq!(classic.get("type").and_then(Value::as_str), Some(kind));
        if ["stamp", "replace", "dimension"].contains(&kind) {
            // drawn here from its JSON: what this program writes for it is what the classic wrote
            assert!(super::super::drawn_kind(&d).is_some(), "{kind}: drawn here from its JSON");
            let spec = super::super::spec_of(&classic).unwrap_or_else(|| panic!("{kind}: drawn"));
            assert_eq!(d.name(b"Subtype"), Some(spec.subtype.as_bytes()), "{kind}");
            let rect = nums_at(None, &d, b"Rect").expect("rect");
            assert!(rect.iter().zip(spec.rect).all(|(a, b)| (a - b).abs() < 1e-3), "{kind}: /Rect {rect:?} against {:?}", spec.rect);
            for (k, v) in &spec.keys {
                let theirs = d.get(k.as_bytes()).unwrap_or_else(|| panic!("{kind}: the classic wrote /{k}"));
                let ok = match (nums(None, theirs), nums(None, v)) {
                    (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-3),
                    _ => match (theirs.as_f64(), v.as_f64()) {
                        (Some(a), Some(b)) => (a - b).abs() < 1e-3,
                        _ => format!("{theirs:?}") == format!("{v:?}"),
                    },
                };
                assert!(ok, "{kind}./{k}: the classic wrote {theirs:?}, drawn here {v:?}");
            }
            assert_eq!(text_at(None, &d, b"Contents").unwrap_or_default(), spec.contents, "{kind}: /Contents");
            continue;
        }
        if ["text", "callout"].contains(&kind) {
            let own = own_free_text(&doc, r(&doc, 0)).expect("made this program's own");
            doc.set(r(&doc, 0), Object::Dict(own));
            assert!(super::super::json_of(&doc, &annot_at(&doc, 0)).is_some(), "{kind}: still the classic's own as it was");
        }
        let d = annot_at(&doc, 0);
        assert_eq!(type_of(Some(&doc), &d), Some(kind));
        // read from the annotation alone (with what only the classic knows: a picture's id)
        let was: Map<String, Value> = classic.iter().filter(|(k, _)| *k == "assetId").map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut read = fields(Some(&doc), &d, kind, &was).unwrap_or_else(|| panic!("{kind}: readable"));
        read.insert("assetId".into(), was.get("assetId").cloned().unwrap_or(Value::Null));
        for key in read_from(kind) {
            let (want, got) = (classic.get(*key).unwrap_or(&Value::Null), read.get(*key).unwrap_or(&Value::Null));
            assert!(same(want, got), "{kind}.{key}: the classic wrote {want}, read back {got}");
        }
    }
}

#[test]
fn the_classics_review_markups_moved_here_stay_its_own_and_keep_their_look() {
    let m = meta("D:20261130130000Z", "e1");
    for (kind, annot) in CLASSIC.into_iter().filter(|(k, _)| *k != "link") {
        let mut doc = page_with(&[annot]);
        let before = json(&doc, 0).expect("the classic's own");
        crate::move_annotation(&mut doc, 0, 0, 24.0, -12.0, &m).unwrap_or_else(|e| panic!("{kind}: moved: {e}"));
        let doc = reopen(&doc);
        let after = json(&doc, 0).unwrap_or_else(|| panic!("{kind}: still the classic's own after the move"));
        assert_eq!(after.get("id"), before.get("id"), "{kind}");
        assert_eq!(after.get("type"), before.get("type"), "{kind}");
        assert!((first_x(&after) - first_x(&before) - 24.0).abs() < 1e-3, "{kind}: moved with it ({} to {})", first_x(&before), first_x(&after));
        for key in ["color", "fill", "fontColor", "fontSize", "text", "sub", "stampId", "scale", "redactFill", "author"] {
            assert!(same(before.get(key).unwrap_or(&Value::Null), after.get(key).unwrap_or(&Value::Null)), "{kind}.{key} kept: {before:?} {after:?}");
        }
        if kind == "callout" {
            let (b, a) = (before["leader"].as_array().expect("leader"), after["leader"].as_array().expect("leader"));
            assert!((a[0].as_f64().unwrap_or(0.0) - b[0].as_f64().unwrap_or(0.0) - 24.0).abs() < 1e-3, "its leader went along");
        }
    }
}

#[test]
fn the_classics_stamps_replace_text_and_dimensions_are_drawn_here_as_the_classic_draws_them() {
    // `\(...\)` or `<...>` is one text run; every other token is compared, numbers to the classic's rounding
    let tokens = |s: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = s;
        while let Some(i) = rest.find(|c: char| !c.is_whitespace()) {
            rest = &rest[i..];
            let end = match rest.as_bytes()[0] {
                b'(' => rest.find(") ").or_else(|| rest.find(")\n")).map_or(rest.len(), |e| e + 1),
                b'<' if !rest.starts_with("<<") => rest.find('>').map_or(rest.len(), |e| e + 1),
                _ => rest.find(char::is_whitespace).unwrap_or(rest.len()),
            };
            let t = &rest[..end];
            out.push(if t.starts_with('(') || (t.starts_with('<') && !t.starts_with("<<")) { "TEXT".into() } else { t.to_owned() });
            rest = &rest[end..];
        }
        out
    };
    for (j, rect, content) in DRAWN {
        let Ok(Value::Object(j)) = serde_json::from_str::<Value>(j) else { panic!("json") };
        let spec = super::super::spec_of(&j).expect("drawn");
        assert!(
            spec.rect.iter().zip(rect).all(|(a, b)| (a - b).abs() < 2e-3),
            "{:?}: /Rect {:?} against the classic's {rect:?}",
            j["type"],
            spec.rect
        );
        let ours = String::from_utf8_lossy(&spec.form.decoded().expect("decodes")).into_owned();
        let (a, b) = (tokens(content), tokens(&ours));
        assert_eq!(a.len(), b.len(), "{:?}: the classic draws\n{content}\nhere\n{ours}", j["type"]);
        for (n, (x, y)) in a.iter().zip(&b).enumerate() {
            // where a line of words starts: the classic measures its words with Helvetica's kerning, which this
            // program's standard fonts don't carry, so a centred line may start up to about a point aside
            // (and a size fitted to a box may differ by as much)
            let start = (1..=2).any(|k| a.get(n + k).is_some_and(|t| t == "Tm"));
            let size = a.get(n + 1).is_some_and(|t| t == "Tf");
            let ok = match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(p), Ok(q)) if size => (p - q).abs() <= p.abs() * 0.03,
                (Ok(p), Ok(q)) => (p - q).abs() < if start { 1.0 } else { 2e-3 },
                _ => x == y,
            };
            assert!(ok, "{:?}: {x} drawn here as {y}\nthe classic:\n{content}\nhere:\n{ours}", j["type"]);
        }
    }
}

fn made(shape: Shape, contents: &str) -> (Document, usize) {
    let mut doc = page_with(&[]);
    let style = Style::default_for(&shape);
    let new = NewAnnotation { page: 0, shape, style, contents: contents.into(), author: "Estimator".into() };
    let i = crate::add_annotation(&mut doc, &new, &meta("D:20261130120000Z", "n1")).expect("added");
    (doc, i)
}

#[test]
fn text_boxes_callouts_stamps_signatures_and_marks_made_here_open_as_the_classics_own() {
    let cases: Vec<(&str, Shape, &[&str])> = vec![
        (
            "text",
            Shape::TextBox { rect: [100.0, 600.0, 260.0, 640.0], font_size: 12.0 },
            &["rect", "text", "fontSize", "fontColor", "color", "fill", "align"],
        ),
        (
            "callout",
            Shape::Callout {
                rect: [300.0, 600.0, 460.0, 630.0],
                knee: [288.0, 615.0],
                point: [250.0, 540.0],
                font_size: 10.0,
                ending: LineEnding::OpenArrow,
            },
            &["rect", "text", "leader", "fontSize"],
        ),
        (
            "stamp",
            Shape::Stamp { rect: [100.0, 400.0, 260.0, 442.0], stamp: StampKind::DynApproved, by: Some("By Estimator".into()) },
            &["rect", "text", "sub", "stampId", "color"],
        ),
        ("image", Shape::Signature { strokes: vec![vec![[320.0, 410.0], [360.0, 440.0], [400.0, 415.0]]] }, &["rect", "assetId"]),
        (
            "redact",
            Shape::Redact {
                quads: vec![crate::types::rect_quad([100.0, 200.0, 220.0, 220.0])],
                overlay: String::new(),
                look: OverlayLook::default(),
            },
            &["rect", "redactFill"],
        ),
    ];
    for (kind, shape, keys) in cases {
        let (doc, i) = made(shape, "CHECK HEIGHT");
        let doc = reopen(&doc);
        let j = json(&doc, i).unwrap_or_else(|| panic!("{kind}: the classic reads it back as its own"));
        assert_eq!(j.get("type").and_then(Value::as_str), Some(kind));
        for key in keys {
            assert!(j.get(*key).is_some_and(|v| !v.is_null() || *key == "fill"), "{kind}: the classic draws it from {key}: {j:?}");
        }
        if kind == "stamp" {
            assert_eq!(j["text"], "APPROVED");
            assert_eq!(j["sub"], "By Estimator");
        }
        if matches!(kind, "text" | "callout") {
            assert_eq!(j["text"], "CHECK HEIGHT");
        }
        if kind == "image" {
            // the picture the classic draws, kept with it
            let d = annot_at(&doc, i);
            let asset = d.reference(b"JDPDF_Asset").expect("its picture");
            let obj = doc.get(asset);
            let Object::Stream(s) = &*obj else { panic!("a stream") };
            assert!(s.raw.starts_with(b"\x89PNG"), "a PNG");
            assert_eq!(s.dict.get(b"JDMime").and_then(|o| o.as_string()).map(|s| s.bytes.clone()), Some(b"image/png".to_vec()));
        }
    }
}

#[test]
fn a_redaction_over_several_lines_is_left_foreign_to_the_classic() {
    let quads = vec![crate::types::rect_quad([100.0, 200.0, 220.0, 212.0]), crate::types::rect_quad([100.0, 186.0, 160.0, 198.0])];
    let (doc, i) = made(Shape::Redact { quads, overlay: String::new(), look: OverlayLook::default() }, "");
    assert!(annot_at(&doc, i).get(KEY).is_none(), "the classic would apply it as one box round both lines");
}

#[test]
fn replace_text_made_here_is_the_classics_replace_with_the_carets_words() {
    let mut doc = page_with(&[]);
    let quads = [[100.0, 312.0, 220.0, 312.0, 100.0, 300.0, 220.0, 300.0]];
    let style = Style::default_for(&Shape::TextMarkup { kind: Markup::StrikeOut, quads: quads.to_vec() });
    let (sm, cm) = (meta("D:20261130120000Z", "s1"), meta("D:20261130120000Z", "c1"));
    let c = crate::add_text_replacement(
        &mut doc,
        TextReplacement {
            page: 0,
            quads: &quads,
            replacement: "14x12",
            author: "Estimator",
            strike: &style,
            caret: &style,
            strike_meta: &sm,
            caret_meta: &cm,
        },
    )
    .expect("replaced");
    let strike = (0..2).find(|i| *i != c).expect("the strikeout");
    let j = json(&doc, strike).expect("the classic's own Replace Text");
    assert_eq!(j["type"], "replace");
    assert_eq!(j["text"], "14x12");
    assert!(super::super::drawn_kind(&annot_at(&doc, strike)).is_none(), "drawn here as this program's strikeout and caret");
    crate::set_contents(&mut doc, 0, c, "16x12", &meta("D:20261130121000Z", "c1")).expect("retyped");
    let doc = reopen(&doc);
    assert_eq!(json(&doc, strike).expect("still the classic's own")["text"], "16x12", "the caret's new words");
}

#[test]
fn links_made_and_changed_here_are_the_classics_own() {
    let mut doc = page_with(&[]);
    let style = crate::links::LinkStyle { visible: true, ..Default::default() };
    let action = crate::links::LinkAction::Uri("https://example.com/spec".into());
    let i = crate::links::add(&mut doc, 0, [300.0, 300.0, 420.0, 320.0], &action, &style).expect("linked");
    super::super::date_link(&mut doc, 0, i, &meta("D:20261130120000Z", "l1"));
    let j = json(&doc, i).expect("the classic's own link");
    assert_eq!(j["target"]["url"], "https://example.com/spec");
    // one of the classic's own, moved here
    let mut doc = page_with(&[CLASSIC.iter().find(|(k, _)| *k == "link").expect("a link").1]);
    let before = json(&doc, 0).expect("the classic's own");
    crate::links::set(&mut doc, 0, 0, Some([330.0, 280.0, 451.0, 301.0]), None, None).expect("moved");
    super::super::date_link(&mut doc, 0, 0, &meta("D:20261130130000Z", "l2"));
    let doc = reopen(&doc);
    let after = json(&doc, 0).expect("still the classic's own");
    assert_eq!(after["id"], before["id"]);
    assert!(first_x(&after) > first_x(&before) + 29.0, "{before:?} {after:?}");
    assert_eq!(after["target"], before["target"]);
}

#[test]
fn the_shops_stamp_and_a_dimension_made_here_are_the_classics_own_drawn_its_way() {
    let mut doc = page_with(&[]);
    let stamp = super::super::NewClassic {
        page: 0,
        kind: super::super::NewKind::Stamp { rect: [100.0, 400.0, 290.0, 446.0], id: "approved-noted".into(), sub: "ESTIMATOR  11/30/2026".into() },
        color: None,
        fill: None,
        width: None,
        author: "Estimator".into(),
    };
    let s = super::super::add_classic(&mut doc, &stamp, &meta("D:20261130120000Z", "st1")).expect("stamped");
    let scale = json!({ "ratio": 48.0 / 72.0, "label": "1/4\" = 1'-0\"", "units": "ft-in", "precision": 16 });
    let dim = super::super::NewClassic {
        page: 0,
        kind: super::super::NewKind::Dimension { from: [100.0, 100.0], to: [460.0, 100.0], offset: 18.0, scale: Some(scale) },
        color: None,
        fill: None,
        width: None,
        author: "Estimator".into(),
    };
    let di = super::super::add_classic(&mut doc, &dim, &meta("D:20261130120000Z", "d1")).expect("dimensioned");
    let doc0 = reopen(&doc);
    let (sj, dj) = (json(&doc0, s).expect("its own stamp"), json(&doc0, di).expect("its own dimension"));
    assert_eq!((sj["stampId"].as_str(), sj["color"].as_str()), (Some("approved-noted"), Some("#1f6fb5")), "the shop's stamp, its colour");
    assert_eq!(text_at(Some(&doc0), &annot_at(&doc0, di), b"Contents").as_deref(), Some("20'-0\""), "its length at 1/4\" = 1'-0\"");
    assert_eq!(dj["text"], "", "a length, not words of its own");
    // moved and re-measured here, still the classic's own
    crate::move_annotation(&mut doc, 0, s, 10.0, 0.0, &meta("D:20261130121000Z", "st1")).expect("moved");
    crate::set_points(&mut doc, 0, di, &[[100.0, 100.0], [484.0, 100.0]], &meta("D:20261130121000Z", "d1")).expect("stretched");
    let doc = reopen(&doc);
    assert!((first_x(&json(&doc, s).expect("own")) - 110.0).abs() < 1e-3);
    assert_eq!(text_at(Some(&doc), &annot_at(&doc, di), b"Contents").as_deref(), Some("21'-4\""), "measured again at its scale");
}

#[test]
fn a_lighter_line_with_no_fill_opacity_of_its_own_takes_the_fill_along() {
    let rect = super::tests::CLASSIC[0].1;
    let mut doc = page_with(&[rect]);
    crate::move_annotation(&mut doc, 0, 0, 5.0, 0.0, &meta("D:20261130130000Z", "e1")).expect("moved");
    assert_eq!(json(&doc, 0).expect("own")["fillOpacity"], 0.25, "a move keeps the classic's fill opacity");
    let change = crate::StyleChange { opacity: Some(0.5), ..Default::default() };
    crate::set_style(&mut doc, 0, 0, change, &meta("D:20261130130100Z", "e1")).expect("lighter");
    let j = json(&doc, 0).expect("own");
    assert_eq!(
        (j["opacity"].as_f64(), j["fillOpacity"].as_f64()),
        (Some(0.5), Some(0.5)),
        "drawn here with the line's opacity, so the classic draws it so too"
    );
}
