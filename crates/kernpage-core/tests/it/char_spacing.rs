//! Character spacing (spec 4X): the editor commands, undo, saving into a `.pub` and a `.kern`.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{
    from_pub_flowed, CharChange, CharSpacingChange, Command, Document, Editor, Paragraph, Rect,
    SaveSource, Shape, ShapeId, ShapeKind, TextFormat,
};
use pub_format::CharSpacing;

const PW: i64 = 7_772_400;
const PH: i64 = 10_058_400;

fn pt(v: f64) -> i64 {
    (v * 12_700.0) as i64
}

fn editor(text: &str) -> Editor {
    let mut d = Document::blank("t", PW, PH);
    d.pages[0].shapes.push(Shape::text_box(
        Rect::new(pt(72.0), pt(72.0), pt(300.0), pt(100.0)),
        vec![Paragraph::plain(text)],
    ));
    Editor::new(d)
}

fn runs(e: &Editor) -> Vec<(String, CharSpacing)> {
    let ShapeKind::TextBox { paragraphs } = &e.doc().pages[0].shapes[0].kind else {
        panic!()
    };
    paragraphs[0]
        .runs
        .iter()
        .map(|r| (r.text.clone(), r.spacing))
        .collect()
}

fn set(e: &mut Editor, range: std::ops::Range<usize>, change: CharSpacingChange) {
    let id: ShapeId = e.doc().pages[0].shapes[0].id;
    e.execute(Command::FormatRuns {
        page: 0,
        id,
        cell: None,
        range,
        change: CharChange::Spacing(change),
    })
    .unwrap();
}

#[test]
fn spacing_is_set_clamped_and_undone_in_one_step() {
    let mut e = editor("alpha beta");
    set(
        &mut e,
        6..10,
        CharSpacingChange {
            tracking_pct: Some(130.0),
            scaling_pct: Some(900.0),
            kerning_pt: Some(-1.0),
            pair_kern_pt: None,
        },
    );
    let r = runs(&e);
    assert_eq!(r[0], ("alpha ".into(), CharSpacing::default()));
    assert_eq!(r[1].0, "beta");
    assert_eq!(
        (
            r[1].1.tracking_pct,
            r[1].1.scaling_pct,
            r[1].1.kerning_pt,
            r[1].1.pair_kern_pt
        ),
        (130.0, 600.0, -1.0, 14.0)
    );
    // Only the given values change.
    set(&mut e, 6..10, CharSpacingChange::tracking(80.0));
    assert_eq!(runs(&e)[1].1.kerning_pt, -1.0);
    assert_eq!(runs(&e)[1].1.tracking_pct, 80.0);
    e.undo();
    assert_eq!(runs(&e)[1].1.tracking_pct, 130.0);
    e.undo();
    assert_eq!(
        runs(&e),
        vec![("alpha beta".into(), CharSpacing::default())]
    );
}

#[test]
fn selection_format_reports_shared_values_and_none_for_mixed() {
    let mut e = editor("alpha beta");
    set(&mut e, 6..10, CharSpacingChange::tracking(150.0));
    let ShapeKind::TextBox { paragraphs } = &e.doc().pages[0].shapes[0].kind else {
        panic!()
    };
    let f = kernpage_core::text::selection_format(paragraphs, 6..10);
    assert_eq!(
        (f.tracking, f.scaling, f.kerning, f.pair_kern),
        (Some(150.0), Some(100.0), Some(0.0), Some(14.0))
    );
    let mixed = kernpage_core::text::selection_format(paragraphs, 0..10);
    assert_eq!((mixed.tracking, mixed.scaling), (None, Some(100.0)));
}

#[test]
fn clear_formatting_resets_spacing_and_a_whole_box_can_be_set() {
    let mut e = editor("alpha beta");
    let id: ShapeId = e.doc().pages[0].shapes[0].id;
    e.execute(Command::SetTextFormat {
        page: 0,
        ids: vec![id],
        format: TextFormat::Spacing(CharSpacingChange::tracking(75.0)),
    })
    .unwrap();
    assert_eq!(runs(&e)[0].1.tracking_pct, 75.0);
    set(&mut e, 0..10, CharSpacingChange::default());
    assert_eq!(
        runs(&e)[0].1.tracking_pct,
        75.0,
        "an empty change touches nothing"
    );
    e.execute(Command::FormatRuns {
        page: 0,
        id,
        cell: None,
        range: 0..10,
        change: CharChange::Clear,
    })
    .unwrap();
    assert_eq!(runs(&e)[0].1, CharSpacing::default());
}

fn save_new(e: &Editor) -> (Vec<u8>, pub_format::Document) {
    let src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let parsed = pub_format::read_bytes(&bytes).unwrap();
    (bytes, parsed)
}

fn pub_spacing(doc: &pub_format::Document) -> Vec<(String, CharSpacing)> {
    doc.pages[0]
        .shapes
        .iter()
        .flat_map(|s| &s.paragraphs)
        .flat_map(|p| &p.runs)
        .filter(|r| !r.text.trim().is_empty())
        .map(|r| (r.text.clone(), r.spacing))
        .collect()
}

#[test]
fn spacing_is_saved_into_a_new_pub_and_changes_to_an_opened_one() {
    let mut e = editor("alpha beta gamma");
    set(
        &mut e,
        6..10,
        CharSpacingChange {
            tracking_pct: Some(125.0),
            scaling_pct: Some(90.0),
            kerning_pt: Some(1.5),
            pair_kern_pt: Some(8.0),
        },
    );
    let (bytes, parsed) = save_new(&e);
    let got = pub_spacing(&parsed);
    let want = CharSpacing {
        tracking_pct: 125.0,
        scaling_pct: 90.0,
        kerning_pt: 1.5,
        pair_kern_pt: 8.0,
    };
    assert_eq!(
        got.iter().find(|r| r.0 == "beta").map(|r| r.1),
        Some(want),
        "{got:?}"
    );
    assert_eq!(
        got.iter().find(|r| r.0 == "alpha ").map(|r| r.1),
        Some(CharSpacing::default())
    );
    // Opened again: the model has it, and an unchanged save writes nothing.
    let pf = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&pf, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &pf, &breaks);
    let src = SaveSource::new(bytes.clone(), &pf, &model, &breaks);
    let mut e2 = Editor::new(model);
    assert!(src.plan(e2.doc()).is_empty());
    assert!(runs(&e2).iter().any(|r| r.0 == "beta" && r.1 == want));
    // Back to normal on that word and tracking on another: both saved.
    set(
        &mut e2,
        6..10,
        CharSpacingChange {
            tracking_pct: Some(100.0),
            scaling_pct: Some(100.0),
            kerning_pt: Some(0.0),
            pair_kern_pt: Some(14.0),
        },
    );
    set(&mut e2, 0..5, CharSpacingChange::tracking(75.0));
    let (saved, _) = src.build(e2.doc()).unwrap();
    let got = pub_spacing(&pub_format::read_bytes(&saved).unwrap());
    assert_eq!(
        got.iter()
            .find(|r| r.0 == "alpha")
            .map(|r| r.1.tracking_pct),
        Some(75.0),
        "{got:?}"
    );
    assert_eq!(
        got.iter().find(|r| r.0.contains("beta")).map(|r| r.1),
        Some(CharSpacing::default()),
        "{got:?}"
    );
}

fn manifest(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut m = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut m).unwrap();
    m
}

#[test]
fn kern_round_trips_spacing_with_version_1_10_only_when_used() {
    let mut e = editor("alpha beta");
    set(
        &mut e,
        6..10,
        CharSpacingChange {
            tracking_pct: Some(112.5),
            scaling_pct: None,
            kerning_pt: Some(2.0),
            pair_kern_pt: None,
        },
    );
    let bytes = write_kern(e.doc()).unwrap();
    let back = read_kern(&bytes).unwrap();
    let ShapeKind::TextBox { paragraphs } = &back.pages[0].shapes[0].kind else {
        panic!()
    };
    assert_eq!(
        paragraphs[0].runs[1].spacing,
        CharSpacing {
            tracking_pct: 112.5,
            kerning_pt: 2.0,
            ..Default::default()
        }
    );
    assert_eq!(paragraphs[0].runs[0].spacing, CharSpacing::default());
    let m = manifest(&bytes);
    assert!(m.contains("\"format_version\":\"1.10\""), "{m}");
    assert!(m.contains("\"char-spacing\""), "{m}");
    // A document with default spacing is not 1.10 and its runs carry no spacing key.
    let plain = write_kern(editor("alpha").doc()).unwrap();
    let m = manifest(&plain);
    assert!(
        m.contains("\"format_version\":\"1.0\"") && !m.contains("char-spacing"),
        "{m}"
    );
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&plain)).unwrap();
    let mut doc = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("document.json").unwrap(), &mut doc).unwrap();
    assert!(!doc.contains("tracking_pct"), "{doc}");
}

#[test]
fn an_old_snapshot_without_spacing_loads_with_the_defaults() {
    let run: kernpage_core::Run = serde_json::from_str(
        r#"{"text":"a","font":"Calibri","size_pt":10.0,"bold":false,"italic":false,"underline":false,"color":[0,0,0]}"#,
    )
    .unwrap();
    assert_eq!(run.spacing, CharSpacing::default());
}

fn pdf(e: &Editor) -> String {
    // No font folders: the standard fonts draw the text as plain `(text) Tj` strings.
    String::from_utf8_lossy(&kernpage_core::export_pdf(e.doc(), vec![])).into_owned()
}

#[test]
fn the_pdf_applies_scaling_and_tracking_and_puts_them_back_after_the_text() {
    let mut e = editor("Hello");
    assert!(!pdf(&e).contains(" Tz"), "normal text sets no scaling");
    set(
        &mut e,
        0..5,
        CharSpacingChange {
            scaling_pct: Some(150.0),
            tracking_pct: Some(200.0),
            ..Default::default()
        },
    );
    let p = pdf(&e);
    assert!(p.contains("150 Tz"), "{p}");
    // Tracking 200 % adds 1 x 0.441 em x 12 pt = 5.292 pt per character, given unstretched: / 1.5.
    assert!(p.contains("3.528 Tc"), "{p}");
    assert!(
        p.contains("100 Tz") && p.contains("0 Tc"),
        "reset after the text"
    );
}

#[test]
fn wider_text_wraps_sooner() {
    let text = "alpha beta gamma delta epsilon zeta eta theta";
    let lines = |e: &Editor| pdf(e).matches(") Tj").count();
    let mut e = editor(text);
    let before = lines(&e);
    set(&mut e, 0..text.len(), CharSpacingChange::tracking(300.0));
    assert!(
        lines(&e) > before,
        "{} lines before, {} after",
        before,
        lines(&e)
    );
    e.undo();
    set(
        &mut e,
        0..text.len(),
        CharSpacingChange {
            kerning_pt: Some(8.0),
            ..Default::default()
        },
    );
    assert!(lines(&e) > before);
    e.undo();
    set(
        &mut e,
        0..text.len(),
        CharSpacingChange {
            scaling_pct: Some(250.0),
            ..Default::default()
        },
    );
    assert!(lines(&e) > before);
    e.undo();
    set(&mut e, 0..text.len(), CharSpacingChange::tracking(50.0));
    assert!(lines(&e) <= before);
}
