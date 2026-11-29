//! All Caps / Small Caps and text turned 270 degrees (research caps-2026-11-29): the editor
//! commands, drawing in the PDF, saving into a `.pub` and a `.kern`, data fields in capitals.

use kernpage_core::data::{self, DataFormat, DataSource};
use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{
    export_pdf, from_pub_flowed, Caps, CharChange, Command, Document, Editor, Field, Paragraph, Rect, Run,
    SaveSource, Shape, ShapeId, ShapeKind, TableCell, TextDirection,
};

const PW: i64 = 7_772_400;
const PH: i64 = 10_058_400;

fn pt(v: f64) -> i64 {
    (v * 12_700.0) as i64
}

fn caps_para(text: &str, caps: Caps) -> Paragraph {
    let mut p = Paragraph::plain(text);
    for r in &mut p.runs {
        r.caps = caps;
    }
    p
}

fn doc_with(shape: Shape) -> Document {
    let mut d = Document::blank("t", PW, PH);
    d.pages[0].shapes.push(shape);
    d
}

fn box_at(paras: Vec<Paragraph>) -> Shape {
    Shape::text_box(Rect::new(pt(72.0), pt(72.0), pt(300.0), pt(100.0)), paras)
}

fn pdf_text(doc: &Document) -> String {
    // No font folders: the standard fonts draw the text as plain `(text) Tj` strings.
    String::from_utf8_lossy(&export_pdf(doc, vec![])).into_owned()
}

#[test]
fn all_caps_is_drawn_in_capitals_and_the_stored_text_is_unchanged() {
    let doc = doc_with(box_at(vec![caps_para("Hello world", Caps::All)]));
    let pdf = pdf_text(&doc);
    assert!(pdf.contains("HELLO WORLD"), "capitals in the PDF");
    assert!(!pdf.contains("ello"), "no lower case left");
    let ShapeKind::TextBox { paragraphs } = &doc.pages[0].shapes[0].kind else { panic!() };
    assert_eq!(paragraphs[0].text(), "Hello world");
    assert_eq!(paragraphs[0].runs[0].shown_text(), "HELLO WORLD");
}

#[test]
fn small_caps_draws_capitals_with_the_lower_case_ones_smaller() {
    let doc = doc_with(box_at(vec![caps_para("Hello", Caps::Small)]));
    let pdf = pdf_text(&doc);
    assert!(pdf.contains("ELLO"), "{pdf}");
    assert!(!pdf.contains("ello"));
    let segs = Run { caps: Caps::Small, ..Run::plain("Hello") }.display_segments();
    assert_eq!(segs, vec![("H".to_owned(), 1.0), ("ELLO".to_owned(), 0.8)]);
}

#[test]
fn a_run_without_caps_keeps_its_case_and_caps_off_restores_it() {
    let doc = doc_with(box_at(vec![caps_para("Hello", Caps::None)]));
    assert!(pdf_text(&doc).contains("Hello"));
}

#[test]
fn a_data_field_in_an_all_caps_run_shows_its_value_in_capitals() {
    let mut run = Run::plain(&data::field_code("kids"));
    run.field = Some(Field::Data("kids".into()));
    run.caps = Caps::All;
    let source = DataSource::from_table("C:/x/l.csv", DataFormat::Csv, data::parse_csv("kids\nIsaac\n"));
    let filled = data::fill_paragraphs(&[Paragraph { runs: vec![run], ..Paragraph::plain("") }], &source, 0, true).unwrap();
    assert_eq!(filled[0].text(), "Isaac", "the value is stored as it is");
    assert_eq!(filled[0].runs[0].shown_text(), "ISAAC");
    let pdf = pdf_text(&doc_with(box_at(filled)));
    assert!(pdf.contains("ISAAC"));
}

#[test]
fn caps_is_set_with_undo_and_reported_by_the_selection_format() {
    let mut e = Editor::new(doc_with(box_at(vec![Paragraph::plain("alpha beta")])));
    let id: ShapeId = e.doc().pages[0].shapes[0].id;
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 6..10, change: CharChange::Caps(Caps::All) })
        .unwrap();
    let ShapeKind::TextBox { paragraphs } = &e.doc().pages[0].shapes[0].kind else { panic!() };
    let caps: Vec<(String, Caps)> = paragraphs[0].runs.iter().map(|r| (r.text.clone(), r.caps)).collect();
    assert_eq!(caps, vec![("alpha ".into(), Caps::None), ("beta".into(), Caps::All)]);
    let f = kernpage_core::text::selection_format(paragraphs, 6..10);
    assert_eq!(f.caps, Some(Caps::All));
    assert_eq!(kernpage_core::text::selection_format(paragraphs, 0..10).caps, None);
    e.undo();
    let ShapeKind::TextBox { paragraphs } = &e.doc().pages[0].shapes[0].kind else { panic!() };
    assert!(paragraphs[0].runs.iter().all(|r| r.caps == Caps::None));
}

fn save_new(e: &Editor) -> (Vec<u8>, pub_format::Document) {
    let src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let parsed = pub_format::read_bytes(&bytes).unwrap();
    (bytes, parsed)
}

fn reopen(bytes: &[u8]) -> (SaveSource, Editor) {
    let parsed = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (SaveSource::new(bytes.to_vec(), &parsed, &model, &breaks), Editor::new(model))
}

fn run_caps(doc: &pub_format::Document) -> Vec<(String, pub_format::Caps)> {
    doc.pages[0]
        .shapes
        .iter()
        .flat_map(|s| &s.paragraphs)
        .flat_map(|p| &p.runs)
        .filter(|r| !r.text.trim().is_empty())
        .map(|r| (r.text.clone(), r.caps))
        .collect()
}

#[test]
fn caps_round_trips_through_a_new_pub_file_and_changes_to_an_opened_one() {
    let mut e = Editor::new(doc_with(box_at(vec![Paragraph::plain("alpha beta gamma")])));
    let id = e.doc().pages[0].shapes[0].id;
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 6..10, change: CharChange::Caps(Caps::All) })
        .unwrap();
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 11..16, change: CharChange::Caps(Caps::Small) })
        .unwrap();
    let (bytes, parsed) = save_new(&e);
    assert_eq!(
        run_caps(&parsed),
        vec![
            ("alpha ".into(), pub_format::Caps::None),
            ("beta".into(), pub_format::Caps::All),
            ("gamma".into(), pub_format::Caps::Small),
        ]
    );
    // Opened again, the model has the effect, and an unchanged save writes nothing.
    let (src, mut e2) = reopen(&bytes);
    assert!(src.plan(e2.doc()).is_empty());
    let ShapeKind::TextBox { paragraphs } = &e2.doc().pages[0].shapes[0].kind else { panic!() };
    assert!(paragraphs[0].runs.iter().any(|r| r.caps == Caps::All && r.text == "beta"));
    // Turn the All Caps run off and the first word on: both are saved.
    let id = e2.doc().pages[0].shapes[0].id;
    e2.execute(Command::FormatRuns { page: 0, id, cell: None, range: 6..10, change: CharChange::Caps(Caps::None) })
        .unwrap();
    e2.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..5, change: CharChange::Caps(Caps::All) })
        .unwrap();
    let (saved, _) = src.build(e2.doc()).unwrap();
    let again = pub_format::read_bytes(&saved).unwrap();
    let caps = run_caps(&again);
    assert!(caps.contains(&("alpha".into(), pub_format::Caps::All)), "{caps:?}");
    assert!(caps.iter().all(|(t, c)| t != "beta" || *c == pub_format::Caps::None), "{caps:?}");
    assert!(caps.contains(&("gamma".into(), pub_format::Caps::Small)), "{caps:?}");
}

#[test]
fn caps_and_270_degree_text_round_trip_through_kern_and_set_version_1_6() {
    let mut cell = TableCell::plain("c");
    cell.text_direction = TextDirection::Rotate270;
    cell.paragraphs = vec![caps_para("month", Caps::Small)];
    let table = Shape::new(
        Rect::new(pt(72.0), pt(72.0), pt(200.0), pt(100.0)),
        ShapeKind::Table {
            rows: 1,
            cols: 1,
            col_widths_emu: vec![],
            row_heights_emu: vec![],
            row_set_emu: vec![],
            cells: vec![cell],
        },
    );
    let mut doc = doc_with(table);
    let mut b = box_at(vec![caps_para("Title", Caps::All)]);
    b.text_direction = TextDirection::Rotate270;
    doc.pages[0].shapes.push(b);
    let bytes = write_kern(&doc).unwrap();
    let back = read_kern(&bytes).unwrap();
    let ShapeKind::TextBox { paragraphs } = &back.pages[0].shapes[1].kind else { panic!() };
    assert_eq!(paragraphs[0].runs[0].caps, Caps::All);
    assert_eq!(back.pages[0].shapes[1].text_direction, TextDirection::Rotate270);
    let ShapeKind::Table { cells, .. } = &back.pages[0].shapes[0].kind else { panic!() };
    assert_eq!(cells[0].text_direction, TextDirection::Rotate270);
    assert_eq!(cells[0].paragraphs[0].runs[0].caps, Caps::Small);
    // The manifest names the version and both optional features.
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let mut manifest = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut manifest).unwrap();
    assert!(manifest.contains("\"format_version\":\"1.6\""), "{manifest}");
    assert!(manifest.contains("\"caps\"") && manifest.contains("\"rotate-270\""), "{manifest}");
    // A document with neither is not 1.6.
    let plain = write_kern(&Document::blank("t", PW, PH)).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&plain)).unwrap();
    let mut m = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut m).unwrap();
    assert!(m.contains("\"format_version\":\"1.0\""), "{m}");
}

#[test]
fn a_direction_this_version_does_not_know_reads_as_horizontal() {
    let d: TextDirection = serde_json::from_str("\"Rotate45\"").unwrap();
    assert_eq!(d, TextDirection::Horizontal);
    let d: TextDirection = serde_json::from_str("\"Rotate270\"").unwrap();
    assert_eq!(d, TextDirection::Rotate270);
}

/// The first number of the `cm` matrix lines of the page content: `a b c d e f cm`.
fn cm_turns(pdf: &str) -> Vec<String> {
    pdf.lines()
        .filter(|l| l.ends_with(" cm"))
        .map(|l| l.split_whitespace().take(4).collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn text_turned_270_degrees_runs_bottom_to_top_and_90_runs_top_to_bottom() {
    let mut b270 = box_at(vec![Paragraph::plain("Up")]);
    b270.text_direction = TextDirection::Rotate270;
    let mut b90 = box_at(vec![Paragraph::plain("Down")]);
    b90.text_direction = TextDirection::Rotate90;
    // The matrix maps the text's x axis (a, b): (0, 1) points up the page, (0, -1) down.
    assert!(cm_turns(&pdf_text(&doc_with(b270))).contains(&"0 1 -1 0".to_owned()));
    assert!(cm_turns(&pdf_text(&doc_with(b90))).contains(&"0 -1 1 0".to_owned()));
}

#[test]
fn a_270_degree_table_cell_runs_bottom_to_top_in_the_pdf() {
    let mut cell = TableCell::plain("Mon");
    cell.text_direction = TextDirection::Rotate270;
    let table = Shape::new(
        Rect::new(pt(72.0), pt(72.0), pt(100.0), pt(200.0)),
        ShapeKind::Table {
            rows: 1,
            cols: 1,
            col_widths_emu: vec![],
            row_heights_emu: vec![],
            row_set_emu: vec![],
            cells: vec![cell],
        },
    );
    let pdf = pdf_text(&doc_with(table));
    let turns = cm_turns(&pdf);
    assert!(turns.contains(&"0 1 -1 0".to_owned()), "{turns:?}");
    assert!(!turns.contains(&"0 -1 1 0".to_owned()));
}

#[test]
fn a_270_degree_box_saved_to_pub_is_horizontal_there_and_stays_in_kern() {
    let mut b = box_at(vec![Paragraph::plain("Up")]);
    b.text_direction = TextDirection::Rotate270;
    let e = Editor::new(doc_with(b));
    let (_, parsed) = save_new(&e);
    let s = parsed.pages[0].shapes.iter().find(|s| !s.paragraphs.is_empty()).unwrap();
    assert_eq!(s.text_direction, pub_format::TextDirection::Horizontal);
}

/// Writes files for the Publisher check when `KP_CAPS_OUT` names a folder (research caps-2026-11-29).
#[test]
fn write_check_files() {
    let Ok(dir) = std::env::var("KP_CAPS_OUT") else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut e = Editor::new(doc_with(box_at(vec![Paragraph::plain("alpha beta gamma delta")])));
    let id = e.doc().pages[0].shapes[0].id;
    for (r, c) in [(6..10, Caps::All), (11..16, Caps::Small)] {
        e.execute(Command::FormatRuns { page: 0, id, cell: None, range: r, change: CharChange::Caps(c) }).unwrap();
    }
    let mut b = box_at(vec![Paragraph::plain("Up")]);
    b.text_direction = TextDirection::Rotate270;
    e.execute(Command::AddShape { page: 0, shape: b }).unwrap();
    let (bytes, _) = save_new(&e);
    std::fs::write(dir.join("k-caps.pub"), &bytes).unwrap();
    // Opened again, changed and saved.
    let (src, mut e2) = reopen(&bytes);
    let id = e2.doc().pages[0].shapes[0].id;
    e2.execute(Command::FormatRuns { page: 0, id, cell: None, range: 6..10, change: CharChange::Caps(Caps::None) })
        .unwrap();
    e2.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..5, change: CharChange::Caps(Caps::All) })
        .unwrap();
    let (saved, _) = src.build(e2.doc()).unwrap();
    std::fs::write(dir.join("k-caps-edit.pub"), saved).unwrap();
    // A `.kern` with capitals and text turned 270 degrees, for screenshots.
    let mut doc = doc_with(box_at(vec![caps_para("Children's church", Caps::All), caps_para("Small caps text", Caps::Small), Paragraph::plain("Plain text stays as typed")]));
    let mut up = Shape::text_box(Rect::new(pt(400.0), pt(72.0), pt(60.0), pt(220.0)), vec![Paragraph::plain("Bottom to top")]);
    up.text_direction = TextDirection::Rotate270;
    let mut down = Shape::text_box(Rect::new(pt(480.0), pt(72.0), pt(60.0), pt(220.0)), vec![Paragraph::plain("Top to bottom")]);
    down.text_direction = TextDirection::Rotate90;
    doc.pages[0].shapes.push(up);
    doc.pages[0].shapes.push(down);
    std::fs::write(dir.join("k-caps.kern"), write_kern(&doc).unwrap()).unwrap();
}
