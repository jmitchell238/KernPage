//! Data-driven publishing: reading CSV and tab text, the data source commands with undo, data
//! fields in text (codes and values), the copies a merge makes, the `.kern` round trip and what
//! the `.pub` save planner reports.

use kernpage_core::data::{self, DataFormat, DataSource};
use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::text::insert_field;
use kernpage_core::{Command, CommandError, Document, Editor, Field, Page, Paragraph, Rect, Shape, ShapeKind};
use std::collections::BTreeSet;

fn temp_file(name: &str, bytes: &[u8]) -> String {
    let dir = std::env::temp_dir().join(format!("kernpage-data-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p.to_string_lossy().into_owned()
}

fn cells(t: &data::DataTable) -> Vec<Vec<&str>> {
    t.rows.iter().map(|r| r.iter().map(String::as_str).collect()).collect()
}

#[test]
fn csv_plain_and_crlf_and_trailing_newline() {
    let t = data::parse_csv("a,b,c\r\n1,2,3\r\n4,5,6\r\n");
    assert_eq!(t.columns, ["a", "b", "c"]);
    assert_eq!(cells(&t), [["1", "2", "3"], ["4", "5", "6"]]);
    let t = data::parse_csv("a,b\n1,2");
    assert_eq!(cells(&t), [["1", "2"]]);
    let t = data::parse_csv("a,b\r1,2\r3,4\r");
    assert_eq!(cells(&t), [["1", "2"], ["3", "4"]]);
}

#[test]
fn csv_quoted_cells_hold_commas_quotes_and_line_breaks() {
    let t = data::parse_csv("name,note\n\"Smith, J\",\"He said \"\"hi\"\"\"\n\"two\nlines\",\"a\r\nb\"\n");
    assert_eq!(t.columns, ["name", "note"]);
    assert_eq!(cells(&t), [["Smith, J", "He said \"hi\""], ["two\nlines", "a\r\nb"]]);
}

#[test]
fn csv_byte_order_mark_blank_lines_empty_cells_and_ragged_rows() {
    let t = data::parse_csv("\u{feff}a,b,c\n\n1,,3\n4\n5,6,7,8\n");
    assert_eq!(t.columns, ["a", "b", "c"]);
    assert_eq!(cells(&t), [["1", "", "3"], ["4", "", ""], ["5", "6", "7"]]);
    // A quoted empty cell on its own line is a row, not a blank line.
    let t = data::parse_csv("a\n\"\"\nx\n");
    assert_eq!(cells(&t), [[""], ["x"]]);
    assert_eq!(data::parse_csv("").columns.len(), 0);
}

#[test]
fn tab_separated_text() {
    let t = data::parse_tab("date_label\tkids\r\nJan 5\tGifts for a King\r\nJan 12\t\r\n");
    assert_eq!(t.columns, ["date_label", "kids"]);
    assert_eq!(cells(&t), [["Jan 5", "Gifts for a King"], ["Jan 12", ""]]);
    // Commas mean nothing in a tab file.
    let t = data::parse_tab("a\tb\nx, y\tz\n");
    assert_eq!(cells(&t), [["x, y", "z"]]);
}

#[test]
fn files_are_read_as_utf8_with_or_without_a_mark_or_utf16() {
    let p = temp_file("bom.csv", b"\xEF\xBB\xBFcol,x\n\xC3\xA9t\xC3\xA9,1\n");
    let s = DataSource::open(&p).unwrap();
    assert_eq!((s.format, s.columns.clone()), (DataFormat::Csv, vec!["col".to_owned(), "x".to_owned()]));
    assert_eq!(s.rows[0][0], "\u{e9}t\u{e9}");
    let utf16: Vec<u8> = [0xFFu8, 0xFE]
        .into_iter()
        .chain("a\tb\n1\t2\n".encode_utf16().flat_map(|u| u.to_le_bytes()))
        .collect();
    let p = temp_file("u16.txt", &utf16);
    let s = DataSource::open(&p).unwrap();
    assert_eq!((s.format, s.rows.len()), (DataFormat::Tab, 1));
    // A .txt file is sniffed from its first line.
    let p = temp_file("commas.txt", b"a,b\n1,2\n");
    assert_eq!(DataSource::open(&p).unwrap().format, DataFormat::Csv);
    assert!(DataSource::open(&temp_file("empty.csv", b"")).is_err());
    assert!(DataSource::open("C:/no/such/file.csv").is_err());
}

fn sample() -> DataSource {
    DataSource::from_table(
        "C:/x/lessons.csv",
        DataFormat::Csv,
        data::parse_csv("date_label,kids\nJan 5,Isaac\nJan 12,Glory\nJan 19,Gifts\n"),
    )
}

fn editor() -> Editor {
    let mut page = Page::blank(7_772_400, 10_058_400);
    page.shapes.push(Shape::text_box(
        Rect::new(914_400, 914_400, 2_743_200, 1_457_200),
        vec![Paragraph::plain("On  we learn ")],
    ));
    Editor::new(Document::new("t", vec![page]))
}

fn paras(e: &Editor) -> Vec<Paragraph> {
    match &e.doc().pages[0].shapes[0].kind {
        ShapeKind::TextBox { paragraphs } => paragraphs.clone(),
        _ => unreachable!(),
    }
}

fn with_fields(e: &mut Editor) {
    let id = e.doc().pages[0].shapes[0].id;
    let p = insert_field(&paras(e), 3, Field::Data("date_label".into()));
    let p = insert_field(&p, 3 + "\u{ab}date_label\u{bb}".chars().count() + 10, Field::Data("kids".into()));
    e.execute(Command::SetText { page: 0, id, paragraphs: p }).unwrap();
}

#[test]
fn connect_refresh_disconnect_and_exclude_are_undoable() {
    let mut e = editor();
    let none = e.doc().clone();
    e.execute(Command::ConnectDataSource { source: sample() }).unwrap();
    assert_eq!(e.doc().data_source.as_ref().unwrap().rows.len(), 3);
    assert_eq!(e.undo_label(), Some("Connect Data Source"));
    e.execute(Command::SetExcludedRows { excluded: BTreeSet::from([1, 7]) }).unwrap();
    // A row number past the end is dropped.
    assert_eq!(e.doc().data_source.as_ref().unwrap().excluded, BTreeSet::from([1]));
    assert_eq!(e.doc().data_source.as_ref().unwrap().included_rows(), [0, 2]);
    e.execute(Command::SetEmbedRows { embed: true }).unwrap();
    assert!(e.doc().data_source.as_ref().unwrap().embed_rows);
    e.undo();
    e.undo();
    assert!(e.doc().data_source.as_ref().unwrap().excluded.is_empty());
    e.redo();
    e.redo();
    e.execute(Command::DisconnectDataSource).unwrap();
    assert!(e.doc().data_source.is_none());
    e.undo();
    assert!(e.doc().data_source.is_some());
    while e.undo() {}
    assert_eq!(e.doc(), &none);
    assert!(matches!(e.execute(Command::DisconnectDataSource), Err(CommandError::NoDataSource)));
    assert!(matches!(e.execute(Command::RefreshDataSource), Err(CommandError::NoDataSource)));
}

#[test]
fn refresh_reads_the_file_again_and_keeps_exclusions() {
    let path = temp_file("refresh.csv", b"a,b\n1,2\n3,4\n5,6\n");
    let mut e = editor();
    e.execute(Command::ConnectDataSource { source: DataSource::open(&path).unwrap() }).unwrap();
    e.execute(Command::SetExcludedRows { excluded: BTreeSet::from([2]) }).unwrap();
    temp_file("refresh.csv", b"a,b,c\n1,2,x\n3,4,y\n");
    e.execute(Command::RefreshDataSource).unwrap();
    let s = e.doc().data_source.as_ref().unwrap();
    assert_eq!((s.columns.len(), s.rows.len()), (3, 2));
    assert!(s.excluded.is_empty(), "the excluded row is gone");
    e.undo();
    assert_eq!(e.doc().data_source.as_ref().unwrap().rows.len(), 3);
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(e.execute(Command::RefreshDataSource), Err(CommandError::DataFile(_))));
}

#[test]
fn insert_field_makes_a_code_run_and_undo_removes_it() {
    let mut e = editor();
    let before = paras(&e);
    with_fields(&mut e);
    let p = paras(&e);
    let text = p[0].text();
    assert_eq!(text, "On \u{ab}date_label\u{bb} we learn \u{ab}kids\u{bb}");
    let fields: Vec<_> = p[0].runs.iter().filter_map(|r| r.field.clone()).collect();
    assert_eq!(fields, [Field::Data("date_label".into()), Field::Data("kids".into())]);
    assert_eq!(e.doc().data_field_names(), ["date_label", "kids"]);
    e.undo();
    assert_eq!(paras(&e), before);
}

#[test]
fn text_shows_codes_or_values() {
    let mut e = editor();
    with_fields(&mut e);
    let s = sample();
    let shape = e.doc().pages[0].shapes[0].clone();
    // Codes: the text as it is.
    assert!(shape.with_data_values(&s, 0, false).is_some());
    let shown = |row| match &shape.with_data_values(&s, row, false).unwrap().kind {
        ShapeKind::TextBox { paragraphs } => paragraphs[0].text(),
        _ => unreachable!(),
    };
    assert_eq!(shown(0), "On Jan 5 we learn Isaac");
    assert_eq!(shown(2), "On Jan 19 we learn Gifts");
    // A row past the end shows nothing for its fields.
    assert_eq!(shown(9), "On  we learn ");
    // A shape without fields gives nothing to draw differently.
    assert!(Shape::text_box(Rect::new(0, 0, 10, 10), vec![Paragraph::plain("x")]).with_data_values(&s, 0, false).is_none());
    // A column the source does not have is empty.
    let mut other = s.clone();
    other.columns = vec!["x".into()];
    assert_eq!(match &shape.with_data_values(&other, 0, false).unwrap().kind {
        ShapeKind::TextBox { paragraphs } => paragraphs[0].text(),
        _ => unreachable!(),
    }, "On  we learn ");
}

#[test]
fn typing_inside_a_field_turns_it_back_into_text() {
    use kernpage_core::text::rebuild_paragraphs;
    let mut e = editor();
    with_fields(&mut e);
    let old = paras(&e);
    let text = old[0].text();
    // Type in the middle of the first code.
    let edited = text.replacen("date_", "date_X", 1);
    let new = rebuild_paragraphs(&old, &edited);
    let names: Vec<_> = new[0].runs.iter().filter_map(|r| r.field.clone()).collect();
    assert_eq!(names, [Field::Data("kids".into())]);
    assert_eq!(new[0].text(), edited);
}

#[test]
fn merged_copy_repeats_the_pages_once_per_row_with_plain_values() {
    let mut e = editor();
    with_fields(&mut e);
    let doc = e.doc().clone();
    let s = sample();
    let out = doc.merged_copy(&s, &s.included_rows());
    assert_eq!(out.pages.len(), 3);
    assert!(out.data_source.is_none());
    let texts: Vec<String> = out
        .pages
        .iter()
        .map(|p| match &p.shapes[0].kind {
            ShapeKind::TextBox { paragraphs } => paragraphs[0].text(),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(texts, ["On Jan 5 we learn Isaac", "On Jan 12 we learn Glory", "On Jan 19 we learn Gifts"]);
    assert!(out.data_field_names().is_empty(), "plain text, no fields");
    let ids: std::collections::HashSet<_> = out.pages.iter().flat_map(|p| p.shapes.iter().map(|s| s.id)).collect();
    assert_eq!(ids.len(), 3, "every copy's shape has its own id");
    // Only the included rows make copies, in file order.
    let mut s2 = s.clone();
    s2.excluded.insert(1);
    assert_eq!(doc.merged_copy(&s2, &s2.included_rows()).pages.len(), 2);
    assert_eq!(doc.merged_copy(&s, &[]).pages.len(), 0);
}

#[test]
fn kern_round_trip_keeps_fields_and_source_but_not_rows() {
    let path = temp_file("kern-rt.csv", b"date_label,kids\nJan 5,Isaac\nJan 12,Glory\n");
    let mut e = editor();
    with_fields(&mut e);
    e.execute(Command::ConnectDataSource { source: DataSource::open(&path).unwrap() }).unwrap();
    e.execute(Command::SetExcludedRows { excluded: BTreeSet::from([1]) }).unwrap();
    let bytes = write_kern(e.doc()).unwrap();
    let manifest: serde_json::Value = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        serde_json::from_reader(z.by_name("manifest.json").unwrap()).unwrap()
    };
    assert_eq!(manifest["format_version"], "1.3");
    assert!(manifest["optional_features"].as_array().unwrap().iter().any(|f| f == "data-fields"));
    assert_eq!(manifest["minimum_reader_version"], "1.0");
    // The rows are not in the file: change the data file and the new rows are read.
    assert!(!String::from_utf8_lossy(&bytes).contains("Isaac"));
    let back = read_kern(&bytes).unwrap();
    assert_eq!(back.data_field_names(), ["date_label", "kids"]);
    assert_eq!(back, *e.doc());
    temp_file("kern-rt.csv", b"date_label,kids\nA,B\n");
    let back = read_kern(&bytes).unwrap();
    assert_eq!(back.data_source.as_ref().unwrap().rows, [["A", "B"]]);
    assert!(back.data_source.as_ref().unwrap().excluded.is_empty() || back.data_source.as_ref().unwrap().excluded.iter().all(|&i| i < 1));
    // A missing file: the source and fields stay, the fields show their codes.
    std::fs::remove_file(&path).unwrap();
    let back = read_kern(&bytes).unwrap();
    let s = back.data_source.as_ref().unwrap();
    assert!(s.missing && s.rows.is_empty());
    assert_eq!(s.columns, ["date_label", "kids"]);
    assert_eq!(back.data_field_names(), ["date_label", "kids"]);
}

#[test]
fn embedded_rows_travel_with_the_kern_file() {
    let mut e = editor();
    let mut s = sample();
    s.embed_rows = true;
    s.excluded.insert(2);
    e.execute(Command::ConnectDataSource { source: s }).unwrap();
    let bytes = write_kern(e.doc()).unwrap();
    assert!(!bytes.is_empty());
    let back = read_kern(&bytes).unwrap();
    let s = back.data_source.unwrap();
    assert_eq!(s.rows.len(), 3);
    assert!(s.embed_rows && !s.missing);
    assert_eq!(s.included_rows(), [0, 1]);
}

#[test]
fn a_document_without_data_stays_a_1_0_file() {
    let bytes = write_kern(editor().doc()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let m: serde_json::Value = serde_json::from_reader(z.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(m["format_version"], "1.0");
    let json = std::io::read_to_string(z.by_name("document.json").unwrap()).unwrap();
    assert!(!json.contains("data_source") && !json.contains("data_field"));
}

#[test]
fn a_reader_that_does_not_know_data_fields_still_sees_the_code_as_text() {
    let mut e = editor();
    with_fields(&mut e);
    let bytes = write_kern(e.doc()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
    let json = std::io::read_to_string(z.by_name("document.json").unwrap()).unwrap();
    // The run keeps its text; the field is in a key an older reader ignores.
    assert!(json.contains("\"data_field\":\"kids\""));
    assert!(!json.contains("\"Data\""));
}

// ---- opening and saving a .pub file with data fields -----------------------------------------

fn open_pub(rel: &str) -> (kernpage_core::SaveSource, Editor, Vec<u8>) {
    let bytes = kernpage_samples::read(rel);
    let src = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = kernpage_core::from_pub_flowed("t.pub", &src, &breaks);
    (kernpage_core::SaveSource::new(bytes.clone(), &src, &model, &breaks), Editor::new(model), bytes)
}

#[kernpage_samples::test]
fn an_opened_pub_shows_its_fields_and_loads_the_file_when_it_is_there() {
    let (_, e, _) = open_pub("datamerge/dm-src-t2.pub");
    let s = e.doc().data_source.as_ref().expect("the connected source");
    assert_eq!(s.columns, ["date_label", "month_label", "lesson_title", "kids", "adults"]);
    // The research folder's data file is where the file says, or it is not: either way no error.
    assert_eq!(s.missing, s.rows.is_empty());
    let (_, e, _) = open_pub("datamerge/dm-2f.pub");
    assert_eq!(e.doc().data_field_names().len(), 2);
}

#[kernpage_samples::test]
fn an_unchanged_pub_with_data_saves_as_before_and_reports_nothing() {
    for rel in ["datamerge/dm-src-t2.pub", "datamerge/dm-f-kids.pub", "datamerge/dm-2f.pub"] {
        let (source, e, bytes) = open_pub(rel);
        let (out, plan) = source.build(e.doc()).unwrap();
        assert!(plan.unsupported.is_empty(), "{rel}: {:?}", plan.unsupported);
        // As for every other file, the writer changes one stamp byte and nothing else.
        assert_eq!(out.len(), bytes.len(), "{rel}");
        let diffs = out.iter().zip(&bytes).filter(|(a, b)| a != b).count();
        assert!(diffs <= 2, "{rel}: {diffs} bytes differ");
        assert_eq!(out, source.build(e.doc()).unwrap().0, "{rel}: building twice gives the same file");
    }
}

/// The data fields of a saved file, `(name, column)`, and its source (path, columns).
fn read_back(bytes: &[u8]) -> (Vec<String>, Option<(String, Vec<String>)>) {
    let d = pub_format::read_bytes(bytes).unwrap();
    let names = d
        .pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .flat_map(|s| s.paragraphs.iter().flat_map(|p| p.runs.iter()))
        .filter_map(|r| match &r.field {
            Some(pub_format::Field::Data(n)) => Some(n.clone()),
            _ => None,
        })
        .collect();
    (names, d.data_source.map(|s| (s.path, s.columns)))
}

fn tab_source(path: &str, columns: &[&str]) -> DataSource {
    let text = format!("{}\nv1\tv2\tv3\tv4\n", columns.join("\t"));
    let mut s = DataSource::from_table(path, DataFormat::Tab, data::parse_tab(&text));
    s.columns = columns.iter().map(|c| (*c).to_owned()).collect();
    s
}

fn first_text_box(e: &Editor) -> (usize, kernpage_core::ShapeId, Vec<Paragraph>) {
    e.doc()
        .pages
        .iter()
        .enumerate()
        .find_map(|(i, p)| {
            p.shapes.iter().find_map(|s| match &s.kind {
                ShapeKind::TextBox { paragraphs } if !paragraphs.is_empty() => Some((i, s.id, paragraphs.clone())),
                _ => None,
            })
        })
        .unwrap()
}

#[kernpage_samples::test]
fn a_new_source_is_written_and_the_old_fields_follow_the_new_columns() {
    let (source, mut e, _) = open_pub("datamerge/dm-f-kids.pub");
    // A tab file where `kids` is the second column (it was the fourth).
    let new = tab_source("C:/data/kids.txt", &["other", "kids", "x"]);
    e.execute(Command::ConnectDataSource { source: new }).unwrap();
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert!(plan.data_copy.is_none(), "a tab-separated .txt file is read as it is");
    let (names, src) = read_back(&out);
    assert_eq!(names, ["kids"]);
    let (path, columns) = src.unwrap();
    assert!(path.ends_with("kids.txt"), "{path}");
    assert_eq!(columns, ["other", "kids", "x"]);
    // The field now names column 1 (the table follows the new column list).
    let f = pub_write::story_records(&out, 0).unwrap();
    assert_eq!(String::from_utf16_lossy(&f.text), "\u{ab}kids\u{bb}\r");
    // Undoing the connection brings back what the file had.
    e.undo();
    assert!(source.build(e.doc()).unwrap().1.unsupported.is_empty());
}

#[kernpage_samples::test]
fn a_csv_source_is_written_as_its_tab_copy() {
    let (source, mut e, _) = open_pub("datamerge/dm-f-kids.pub");
    e.execute(Command::ConnectDataSource { source: sample() }).unwrap();
    let (out, plan) = source.build(e.doc()).unwrap();
    // `kids` is a column of the CSV source too.
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let copy = plan.data_copy.as_ref().expect("the tab-separated copy");
    assert!(copy.path.ends_with("lessons.kernpage.txt"), "{}", copy.path);
    assert_eq!(copy.text, "date_label\tkids\r\nJan 5\tIsaac\r\nJan 12\tGlory\r\nJan 19\tGifts\r\n");
    let (_, src) = read_back(&out);
    let (path, columns) = src.unwrap();
    assert_eq!(path, copy.path);
    assert_eq!(columns, ["date_label", "kids"]);
    // The copy is what a second save finds: nothing to write again.
    let mut source = source;
    source.mark_saved(out, e.doc(), &plan);
    let (_, plan2) = source.build(e.doc()).unwrap();
    assert!(plan2.data_source.is_none() && plan2.data_copy.is_none() && plan2.unsupported.is_empty());
}

#[kernpage_samples::test]
fn fields_are_inserted_changed_and_removed_in_a_pub() {
    let (source, mut e, _) = open_pub("datamerge/dm-f-kids.pub");
    let (page, id, paragraphs) = first_text_box(&e);
    // One more field in the same text.
    let new = insert_field(&paragraphs, 0, Field::Data("adults".into()));
    e.execute(Command::SetText { page, id, paragraphs: new }).unwrap();
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert_eq!(read_back(&out).0, ["adults", "kids"]);
    // And the file opens again with the two fields in the editor.
    let src2 = pub_format::read_bytes(&out).unwrap();
    let model = kernpage_core::from_pub_flowed("t.pub", &src2, &pub2pdf::chain_breaks(&src2, &pub2pdf::Options::default()));
    assert_eq!(model.data_field_names(), ["adults", "kids"]);
    // A field that names a column the source does not have is reported, not written.
    let (_, id, paragraphs) = first_text_box(&e);
    let bad = insert_field(&paragraphs, 0, Field::Data("nope".into()));
    e.execute(Command::SetText { page, id, paragraphs: bad }).unwrap();
    let (_, plan) = source.build(e.doc()).unwrap();
    assert_eq!(plan.unsupported, ["data fields that name a column the data source does not have"]);
    // Take every field out: the text stays, the field table goes.
    e.undo();
    e.undo();
    let (_, id, _) = first_text_box(&e);
    e.execute(Command::SetText { page, id, paragraphs: vec![Paragraph::plain("plain")] }).unwrap();
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert!(read_back(&out).0.is_empty());
}

#[kernpage_samples::test]
fn disconnecting_is_reported_and_the_file_keeps_its_source() {
    let (source, mut e, _) = open_pub("datamerge/dm-2f.pub");
    e.execute(Command::DisconnectDataSource).unwrap();
    let (out, plan) = source.build(e.doc()).unwrap();
    assert_eq!(plan.unsupported, ["disconnecting a data source (the file keeps its source)"]);
    let (names, src) = read_back(&out);
    assert!(src.is_some());
    assert_eq!(names, ["date_label", "lesson_title"]);
}

#[kernpage_samples::test]
fn a_source_and_fields_in_a_new_publication_and_a_new_text_box() {
    // A new publication saved as .pub: the source, a field in a new text box.
    let mut e = editor();
    e.execute(Command::ConnectDataSource { source: tab_source("C:/data/p.txt", &["name", "city", "phone"]) }).unwrap();
    let id = e.doc().pages[0].shapes[0].id;
    let p = insert_field(&paras(&e), 3, Field::Data("phone".into()));
    let p = insert_field(&p, 3 + "\u{ab}phone\u{bb}".chars().count() + 4, Field::Data("name".into()));
    e.execute(Command::SetText { page: 0, id, paragraphs: p }).unwrap();
    let source = kernpage_core::SaveSource::for_new(e.doc()).unwrap();
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (names, src) = read_back(&out);
    assert_eq!(names, ["phone", "name"]);
    assert_eq!(src.unwrap().1, ["name", "city", "phone"]);
}

#[kernpage_samples::test]
fn repeating_table_rows_are_reported_for_pub_files() {
    let (source, mut e, _) = open_pub("datamerge/dm-f-kids.pub");
    assert!(source.build(e.doc()).unwrap().1.unsupported.is_empty());
    let rep = kernpage_core::TableRepeat::new(1);
    e.execute(Command::SetTableRepeat { shape: 1, repeat: Some(rep) }).unwrap();
    let (_, plan) = source.build(e.doc()).unwrap();
    assert_eq!(plan.unsupported, ["repeating table rows (use Finish > Create filled publication first)"]);
    e.undo();
    assert!(source.build(e.doc()).unwrap().1.unsupported.is_empty());
}
