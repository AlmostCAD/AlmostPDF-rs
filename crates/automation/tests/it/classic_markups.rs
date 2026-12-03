//! Round trips with the classic AlmostPDF: markups, statuses, sheet titles and scale zones it wrote open here as
//! its own (editable, of their kind), and stay its own after they are changed here.
//!
//! The annotation objects and page keys below were written by the classic AlmostPDF's own writer
//! for a made-up page, appearance streams left out (they are drawn again here): a Cloud+, a revision delta, a fire
//! damper symbol, a rectangle with the Question status, the sheet title, and a 1/4" = 1'-0" page with a 1/2" zone.

use pdfcraft_automation::{Automation, Content};
use serde_json::{Value, json};

const CLASSIC_ANNOTS: [&str; 4] = [
    r#"<< /Type /Annot /Subtype /Polygon /Rect [90.25 390.25 429.75 509.75] /NM <FEFF006D0063006C006100730073006900630063006C006F007500640070006C00750073> /T <FEFF0045007300740069006D00610074006F0072> /Subj <FEFF0063006C006F007500640070006C00750073> /Contents <FEFF004600490045004C00440020005600450052004900460059> /M (D:20261130120000Z) /CreationDate (D:20261130120000Z) /F 4 /C [0.878 0.125 0.106] /CA 1 /BS << /Type /Border /W 1.5 /S /S >> /Vertices [100 400 220 400 220 500 100 500] /BE << /S /C /I 1 >> /JDPDF <FEFF007B0022006900640022003A0022006D0063006C006100730073006900630063006C006F007500640070006C007500730022002C002200740079007000650022003A00220063006C006F007500640070006C007500730022002C00220063006F006C006F00720022003A002200230065003000320030003100620022002C0022007700690064007400680022003A0031002E0035002C0022006F0070006100630069007400790022003A0031002C00220061007500740068006F00720022003A00220045007300740069006D00610074006F00720022002C0022007300750062006A0065006300740022003A00220063006C006F007500640070006C007500730022002C00220063006F006D006D0065006E00740022003A00220022002C002200630072006500610074006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006D006F0064006900660069006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006C006F0063006B006500640022003A00660061006C00730065002C00220070007400730022003A005B003100300030002C003400300030002C003200320030002C003400300030002C003200320030002C003500300030002C003100300030002C003500300030005D002C00220061007200630022003A00310038002C002200720065006300740022003A005B003300300030002C003400340030002C003400320030002C003400360030005D002C002200740065007800740022003A0022004600490045004C004400200056004500520049004600590022002C00220066006F006E007400530069007A00650022003A00310032002C00220066006F006E00740043006F006C006F00720022003A002200230065003000320030003100620022002C00220062006F007800460069006C006C0022003A002200230066006600660066006600660022002C002200660069006C006C004F0070006100630069007400790022003A0030002E00310035002C002200660069006C006C0022003A006E0075006C006C002C00220061006C00690067006E0022003A0022006C0065006600740022002C00220072006F00740022003A0030007D> >>"#,
    r#"<< /Type /Annot /Subtype /Polygon /Rect [450 600 473 620] /NM <FEFF006D0063006C0061007300730069006300640065006C00740061> /T <FEFF0045007300740069006D00610074006F0072> /Subj <FEFF005200650076006900730069006F006E00200032> /Contents <FEFF0032> /M (D:20261130120000Z) /CreationDate (D:20261130120000Z) /F 4 /C [0.878 0.125 0.106] /IC [1 1 1] /CA 1 /BS << /Type /Border /W 1.5 /S /S >> /Vertices [451.5 600.9 471.5 600.9 461.5 618.5] /JDPDF <FEFF007B0022006900640022003A0022006D0063006C0061007300730069006300640065006C007400610022002C002200740079007000650022003A002200640065006C007400610022002C00220063006F006C006F00720022003A002200230065003000320030003100620022002C0022007700690064007400680022003A0031002E0035002C0022006F0070006100630069007400790022003A0031002C00220061007500740068006F00720022003A00220045007300740069006D00610074006F00720022002C0022007300750062006A0065006300740022003A0022005200650076006900730069006F006E002000320022002C00220063006F006D006D0065006E00740022003A00220022002C002200630072006500610074006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006D006F0064006900660069006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006C006F0063006B006500640022003A00660061006C00730065002C002200720065006300740022003A005B003400350030002C003600300030002C003400370033002C003600320030005D002C002200740065007800740022003A002200320022002C002200660069006C006C0022003A002200230066006600660066006600660022002C002200660069006C006C004F0070006100630069007400790022003A0031007D> >>"#,
    r#"<< /Type /Annot /Subtype /Stamp /Rect [100 100 118 118] /NM <FEFF006D0063006C0061007300730069006300730079006D0062006F006C> /T <FEFF0045007300740069006D00610074006F0072> /Subj <FEFF00730079006D0062006F006C> /Contents <FEFF00460044> /M (D:20261130120000Z) /CreationDate (D:20261130120000Z) /F 4 /C [0.878 0.125 0.106] /IC [1 1 1] /CA 1 /BS << /Type /Border /W 1 /S /S >> /Name /fire-damper /JDPDF <FEFF007B0022006900640022003A0022006D0063006C0061007300730069006300730079006D0062006F006C0022002C002200740079007000650022003A002200730079006D0062006F006C0022002C00220063006F006C006F00720022003A002200230065003000320030003100620022002C0022007700690064007400680022003A0031002C0022006F0070006100630069007400790022003A0031002C00220061007500740068006F00720022003A00220045007300740069006D00610074006F00720022002C0022007300750062006A0065006300740022003A002200730079006D0062006F006C0022002C00220063006F006D006D0065006E00740022003A00220022002C002200630072006500610074006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006D006F0064006900660069006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006C006F0063006B006500640022003A00660061006C00730065002C002200720065006300740022003A005B003100300030002C003100300030002C003100310038002C003100310038005D002C002200730079006D0062006F006C004900640022003A00220066006900720065002D00640061006D0070006500720022002C002200740065007800740022003A0022004600440022002C002200660069006C006C0022003A002200230066006600660066006600660022002C002200660069006C006C004F0070006100630069007400790022003A0031002C00220072006F00740022003A0030007D> >>"#,
    r#"<< /Type /Annot /Subtype /Square /Rect [299.25 99.25 400.75 160.75] /NM <FEFF006D0063006C006100730073006900630072006500630074> /T <FEFF0045007300740069006D00610074006F0072> /Subj <FEFF0072006500630074> /Contents <FEFF> /M (D:20261130120000Z) /CreationDate (D:20261130120000Z) /F 4 /C [0.878 0.125 0.106] /CA 1 /BS << /Type /Border /W 1.5 /S /S >> /RD [0.75 0.75 0.75 0.75] /JDPDF <FEFF007B0022006900640022003A0022006D0063006C0061007300730069006300720065006300740022002C002200740079007000650022003A002200720065006300740022002C00220063006F006C006F00720022003A002200230065003000320030003100620022002C0022007700690064007400680022003A0031002E0035002C0022006F0070006100630069007400790022003A0031002C00220061007500740068006F00720022003A00220045007300740069006D00610074006F00720022002C0022007300750062006A0065006300740022003A002200720065006300740022002C00220063006F006D006D0065006E00740022003A00220022002C002200630072006500610074006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006D006F0064006900660069006500640022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022002C0022006C006F0063006B006500640022003A00660061006C00730065002C002200720065006300740022003A005B003300300030002C003100300030002C003400300030002C003100360030005D002C002200660069006C006C0022003A006E0075006C006C002C00220073007400610074007500730022003A0022005100750065007300740069006F006E0022002C0022007300740061007400750073004200790022003A00220043006800650063006B006500720022002C002200730074006100740075007300440061007400650022003A00220032003000320036002D00310031002D00330030005400310032003A00300030003A00300030002E003000300030005A0022007D> >>"#,
];
const CLASSIC_TITLE: &str = r#"<FEFF0046004900520053005400200046004C004F004F0052002000440055004300540057004F0052004B>"#;
const CLASSIC_SCALE: &str = r#"<FEFF007B00220072006100740069006F0022003A0030002E0036003600360036003600360036003600360036003600360036003600360036002C0022006C006100620065006C0022003A00220031002F0034005C00220020003D002000310027002D0030005C00220022002C00220075006E0069007400730022003A002200660074002D0069006E0022002C00220070007200650063006900730069006F006E0022003A00310036002C0022007A006F006E006500730022003A005B007B0022006900640022003A0022007A00310022002C0022006E0061006D00650022003A00220045004E004C0041005200470045004400200050004C0041004E0022002C00220062006F00780022003A005B003400300030002C00350030002C003600300030002C003300300030005D002C0022007300630061006C00650022003A007B00220072006100740069006F0022003A0030002E0033003300330033003300330033003300330033003300330033003300330033002C0022006C006100620065006C0022003A00220031002F0032005C00220020003D002000310027002D0030005C00220022002C00220075006E0069007400730022003A002200660074002D0069006E0022002C00220070007200650063006900730069006F006E0022003A00310036007D007D005D007D>"#;
const CLASSIC_VP: &str = r#"[<< /Type /Viewport /BBox [0 0 612 792] /Name <FEFF0041006C006D006F00730074005000440046> /Measure << /Type /Measure /Subtype /RL /R <FEFF0031002F003400220020003D002000310027002D00300022> /X [<< /Type /NumberFormat /U <FEFF00660074> /C 0.05555555555555555 /F /D /D 1 >> << /Type /NumberFormat /U <FEFF0069006E> /C 12 /F /F /D 16 >>] /D [<< /Type /NumberFormat /U <FEFF00660074> /C 1 /F /D /D 1 >> << /Type /NumberFormat /U <FEFF0069006E> /C 12 /F /F /D 16 >>] /A [<< /Type /NumberFormat /U <FEFF00730071002000660074> /C 1 /F /D /D 100 >>] /O [0 0] >> >> << /Type /Viewport /BBox [400 50 600 300] /Name <FEFF0045004E004C0041005200470045004400200050004C0041004E> /Measure << /Type /Measure /Subtype /RL /R <FEFF0031002F003200220020003D002000310027002D00300022> /X [<< /Type /NumberFormat /U <FEFF00660074> /C 0.027777777777777776 /F /D /D 1 >> << /Type /NumberFormat /U <FEFF0069006E> /C 12 /F /F /D 16 >>] /D [<< /Type /NumberFormat /U <FEFF00660074> /C 1 /F /D /D 1 >> << /Type /NumberFormat /U <FEFF0069006E> /C 12 /F /F /D 16 >>] /A [<< /Type /NumberFormat /U <FEFF00730071002000660074> /C 1 /F /D /D 100 >>] /O [0 0] >> >>]"#;

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => v,
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

/// The page as the classic saved it.
fn classic_page() -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into(), "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into()];
    let refs: Vec<String> = (0..CLASSIC_ANNOTS.len()).map(|i| format!("{} 0 R", i + 4)).collect();
    objs.push(format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [{}] /JDPDF_Title {CLASSIC_TITLE} /JDPDF_Scale {CLASSIC_SCALE} /VP {CLASSIC_VP} >>",
        refs.join(" ")
    ));
    objs.extend(CLASSIC_ANNOTS.iter().map(|s| (*s).to_owned()));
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

fn workdir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-classic-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("classic.pdf"), classic_page()).unwrap();
    dir
}

fn by_kind(list: &Value, kind: &str) -> Value {
    list["comments"].as_array().unwrap().iter().find(|c| c["kind"] == kind).cloned().unwrap_or_else(|| panic!("no {kind} in {list}"))
}

#[test]
fn what_the_classic_wrote_opens_as_its_own_kinds_with_its_status_title_and_zone() {
    let dir = workdir("open");
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_800_000_000);
    let doc = ok(&mut a, "doc_open", json!({"path":"classic.pdf"}))["doc"].as_u64().unwrap();
    let list = ok(&mut a, "comment_list", json!({"doc":doc}));
    for kind in ["cloudplus", "delta", "symbol", "rect"] {
        by_kind(&list, kind);
    }
    assert_eq!(by_kind(&list, "rect")["status"], "Question", "kept in the classic's own data, with no state reply");
    let info = ok(&mut a, "doc_info", json!({"doc":doc}));
    assert_eq!(info["pages"][0]["title"], "FIRST FLOOR DUCTWORK");
    let zones = ok(&mut a, "measure_zones", json!({"doc":doc,"page":1}));
    assert_eq!(zones["zones"][0]["name"], "ENLARGED PLAN");
    assert!(zones["scale"].as_str().is_some_and(|s| s.contains("1/4")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_classics_markups_changed_here_stay_its_own() {
    let dir = workdir("edit");
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_800_000_000);
    let doc = ok(&mut a, "doc_open", json!({"path":"classic.pdf"}))["doc"].as_u64().unwrap();
    let list = ok(&mut a, "comment_list", json!({"doc":doc}));
    let (cloud, delta, rect) = (by_kind(&list, "cloudplus"), by_kind(&list, "delta"), by_kind(&list, "rect"));
    ok(&mut a, "comment_edit", json!({"doc":doc,"id":cloud["id"],"contents":"FIELD VERIFY ALL"}));
    ok(&mut a, "comment_edit", json!({"doc":doc,"id":delta["id"],"contents":"3"}));
    ok(&mut a, "comment_set_status", json!({"doc":doc,"id":rect["id"],"status":"accepted","author":"Checker"}));
    let list = ok(&mut a, "comment_list", json!({"doc":doc}));
    // still listed as the classic's kinds: their data kept in step with the change
    assert_eq!(by_kind(&list, "cloudplus")["contents"], "FIELD VERIFY ALL");
    assert_eq!(by_kind(&list, "delta")["contents"], "3");
    assert_eq!(by_kind(&list, "rect")["status"], "Accepted");
    // and as saved: the next program to open it finds them the same
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"saved.pdf"}));
    let again = ok(&mut a, "doc_open", json!({"path":"saved.pdf"}))["doc"].as_u64().unwrap();
    let list = ok(&mut a, "comment_list", json!({"doc":again}));
    assert_eq!(by_kind(&list, "cloudplus")["contents"], "FIELD VERIFY ALL");
    assert_eq!(by_kind(&list, "rect")["status"], "Accepted");
    let _ = std::fs::remove_dir_all(dir);
}

/// Writes a page with one of each markup made here, a Question status, a sheet title and a scale zone, and prints it
/// (hex, between markers) for the classic AlmostPDF's reader to check (run with --nocapture).
#[test]
fn markups_made_here_are_saved_for_the_classic() {
    let dir = workdir("made");
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_800_000_000);
    let doc = ok(&mut a, "doc_open", json!({"path":"classic.pdf"}))["doc"].as_u64().unwrap();
    ok(
        &mut a,
        "comment_add",
        json!({"doc":doc,"page":1,"type":"cloudplus","points":[[60,60],[160,60],[160,160],[60,160]],"rect":[200,90,320,110],"contents":"ADD DAMPER"}),
    );
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"delta","at":[300,300],"contents":"4"}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"symbol","symbol":"smoke-damper","at":[100,400]}));
    let added = ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"rectangle","rect":[300,400,360,440]}));
    ok(&mut a, "comment_set_status", json!({"doc":doc,"id":added["comment"]["id"],"status":"question","author":"Checker"}));
    let cloud = by_kind(&ok(&mut a, "comment_list", json!({"doc":doc})), "cloudplus");
    ok(&mut a, "comment_set_status", json!({"doc":doc,"id":cloud["id"],"status":"question","author":"Checker"}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"line","from":[60,500],"to":[200,520]}));
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":[[60,560],[420,560]],"color":"#e0201b"}));
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":[[300,600],[444,600],[444,708],[300,708]]}));
    ok(&mut a, "measure_count_add", json!({"doc":doc,"page":1,"points":[[500,500],[520,520]],"subject":"SD-1"}));
    // round 2: text boxes, callouts, stamps (the shop's and the standard ones), Replace Text, redaction marks and a
    // dimension
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"textbox","rect":[60,40,220,70],"contents":"FIELD VERIFY HEIGHT"}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"callout","rect":[300,40,460,70],"to":[250,120],"contents":"NEW 12x10 DUCT"}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"shop_stamp","stamp":"approved-noted","at":[450,200],"name":"Checker"}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"shop_stamp","stamp":"field-verify","at":[450,260]}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"stamp","stamp":"approved","at":[450,320]}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"replace","quads":[[60,470,180,470,60,482,180,482]],"contents":"14x12"}));
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"dimension","from":[60,740],"to":[420,740],"at":[240,720]}));
    ok(&mut a, "sheet_set", json!({"doc":doc,"page":1,"sheet_number":"M-301","title":"ROOF PLAN"}));
    ok(&mut a, "measure_zone_remove", json!({"doc":doc,"page":1,"name":"ENLARGED PLAN"}));
    ok(&mut a, "measure_scale", json!({"doc":doc,"page":1,"scale":"1\" = 1'-0\"","rect":[20,600,220,780],"name":"DETAIL 3"}));
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"made.pdf"}));
    let bytes = std::fs::read(dir.join("made.pdf")).unwrap();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    println!("CLASSIC-ROUND-TRIP-BEGIN {hex} CLASSIC-ROUND-TRIP-END");
    assert!(bytes.starts_with(b"%PDF"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn measurements_and_counts_made_here_are_the_classics_own_in_the_colour_asked() {
    let dir = workdir("measure");
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_800_000_000);
    let doc = ok(&mut a, "doc_open", json!({"path":"classic.pdf"}))["doc"].as_u64().unwrap();
    ok(&mut a, "measure_distance", json!({"doc":doc,"page":1,"points":[[60,560],[420,560]],"color":"#e0201b"}));
    ok(&mut a, "measure_area", json!({"doc":doc,"page":1,"points":[[300,600],[444,600],[444,708],[300,708]]}));
    ok(&mut a, "measure_perimeter", json!({"doc":doc,"page":1,"points":[[60,600],[200,600],[200,700]]}));
    ok(&mut a, "measure_count_add", json!({"doc":doc,"page":1,"points":[[500,500],[520,520]],"subject":"SD-1"}));
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"measured.pdf"}));
    let again = ok(&mut a, "doc_open", json!({"path":"measured.pdf"}))["doc"].as_u64().unwrap();
    let list = ok(&mut a, "comment_list", json!({"doc":again}));
    let length = by_kind(&list, "m-length");
    let area = by_kind(&list, "m-area");
    by_kind(&list, "m-polylength");
    by_kind(&list, "m-count");
    // the colour asked for, where the classic's own length would be blue; an area keeps the classic's green
    assert_ne!(length["color"], area["color"]);
    assert!(length["color"].as_str().is_some_and(|c| c.eq_ignore_ascii_case("#E0201B")), "{length}");
    // and they still measure here as they did, at the page's scale
    let m = ok(&mut a, "measure_list", json!({"doc":again,"page":1}));
    assert!(m["count"].as_u64().is_some_and(|n| n >= 3), "{m}");
    assert!(m["unsupported"].as_array().is_some_and(Vec::is_empty), "{m}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_shops_stamps_and_dimensions_made_here_are_the_classics_and_every_markup_exports_in_its_columns() {
    let dir = workdir("shop");
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_800_000_000);
    let doc = ok(&mut a, "doc_open", json!({"path":"classic.pdf"}))["doc"].as_u64().unwrap();
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"shop_stamp","stamp":"approved-noted","at":[450,200],"name":"Checker"}));
    // a dimension 360 points long at 1/4" = 1'-0": 20'-0"
    ok(&mut a, "comment_add", json!({"doc":doc,"page":1,"type":"dimension","from":[60,740],"to":[420,740],"at":[240,720]}));
    let refused = a.call("comment_add", &json!({"doc":doc,"page":1,"type":"shop_stamp","stamp":"teapot","at":[100,100]}));
    assert!(refused.is_err_and(|e| e.to_string().contains("approved-noted")), "the refusal names the stamps there are");
    ok(&mut a, "doc_save", json!({"doc":doc,"path":"shop.pdf"}));
    let again = ok(&mut a, "doc_open", json!({"path":"shop.pdf"}))["doc"].as_u64().unwrap();
    let list = ok(&mut a, "comment_list", json!({"doc":again}));
    let stamp = by_kind(&list, "stamp");
    // a stamp's words are its own picture: its comment (/Contents) is empty, which the list shows as none
    assert!(stamp["contents"].is_null(), "a new stamp has no comment: {stamp}");
    let dim = by_kind(&list, "dimension");
    assert_eq!(dim["contents"], "20'-0\"");
    ok(&mut a, "comment_export_csv", json!({"doc":again,"out":"markups.csv"}));
    let csv = std::fs::read_to_string(dir.join("markups.csv")).unwrap();
    let mut lines = csv.trim_start_matches('\u{feff}').lines();
    assert_eq!(
        lines.next(),
        Some("Page,Page label,Type,Subject,Comment,Text,Author,Created,Modified,Value,Length,Length unit,Area,Area unit,Count,Scale,Color")
    );
    let rows: Vec<&str> = lines.collect();
    assert!(rows.iter().any(|r| r.contains(",Stamp,") && r.contains("APPROVED AS NOTED")), "{csv}");
    assert!(rows.iter().any(|r| r.contains(",Dimension,")), "{csv}");
    assert!(rows.iter().any(|r| r.contains(",Cloud+,")), "the classic's own markups the file had: {csv}");
    let _ = std::fs::remove_dir_all(dir);
}
