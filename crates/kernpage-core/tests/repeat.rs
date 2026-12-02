//! Repeating table rows: `{{name}}` conversion, the expansion into a filled publication (groups,
//! merged first cells, fills, rules, overflow onto page copies), the `.kern` round trip and what
//! the `.pub` save planner says.

use kernpage_core::data::{DataFormat, DataSource};
use kernpage_core::geometry::in_to_emu;
use kernpage_core::literal::literal_to_fields;
use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::repeat::TableRepeat;
use kernpage_core::table::new_table;
use kernpage_core::{Command, Document, Editor, Field, Page, Paragraph, Rect, Rgb, Run, Shape, ShapeKind};

const CSV: &str = "month_label,date_label,lesson\nDecember,Dec 7,Isaac\nDecember,Dec 14,Jacob\nJanuary,Jan 4,Esau\nJanuary,Jan 11,Joseph\nJanuary,Jan 18,Moses\nFebruary,Feb 1,Aaron\n";

fn source() -> DataSource {
    DataSource::from_table("x.csv", DataFormat::Csv, kernpage_core::data::parse_csv(CSV))
}

fn set_text(shape: &mut Shape, row: usize, col: usize, text: &str) {
    let ShapeKind::Table { cols, cells, .. } = &mut shape.kind else { panic!() };
    let i = row * *cols as usize + col;
    cells[i].paragraphs = vec![Paragraph::plain(text)];
}

/// Header row + repeat row + footer row, three columns.
fn table(id: u64, top_in: f64) -> Shape {
    let kind = new_table(Rect::new(in_to_emu(1.0), in_to_emu(top_in), in_to_emu(6.0), in_to_emu(0.9)), 3, 3).unwrap();
    let mut t = Shape::new(Rect::new(in_to_emu(1.0), in_to_emu(top_in), in_to_emu(6.0), in_to_emu(0.9)), kind);
    t.id = id;
    for (c, h) in ["", "DATE", "LESSON"].iter().enumerate() {
        set_text(&mut t, 0, c, h);
    }
    for (c, f) in ["{{month_label}}", "{{date_label}}", "{{lesson}}"].iter().enumerate() {
        set_text(&mut t, 1, c, f);
    }
    for (c, f) in ["", "", "Total: {{month_label}}"].iter().enumerate() {
        set_text(&mut t, 2, c, f);
    }
    t
}

fn doc_with(shapes: Vec<Shape>, height_in: f64) -> Document {
    let mut page = Page::blank(in_to_emu(8.5), in_to_emu(height_in));
    page.shapes = shapes;
    Document::new("T", vec![page])
}

fn repeat(group: bool, rule: bool) -> TableRepeat {
    TableRepeat {
        shape: 1,
        repeat_row: Some(1),
        group_by: group.then(|| "month_label".to_owned()),
        group_rule: rule,
        group_fills: vec![Rgb(1, 1, 1), Rgb(2, 2, 2)],
        ..TableRepeat::new(1)
    }
}

fn cell_text(s: &Shape, row: usize, col: usize) -> String {
    let ShapeKind::Table { cols, cells, .. } = &s.kind else { panic!("not a table") };
    cells[row * *cols as usize + col].paragraphs.iter().map(Paragraph::text).collect::<Vec<_>>().join("\n")
}

fn tables(p: &Page) -> Vec<&Shape> {
    p.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Table { .. })).collect()
}

fn dims(s: &Shape) -> (u32, Vec<u32>) {
    let ShapeKind::Table { rows, cells, .. } = &s.kind else { panic!() };
    (*rows, cells.iter().map(|c| c.row_span).collect())
}

fn all_rows(src: &DataSource) -> Vec<usize> {
    src.included_rows()
}

#[test]
fn literal_names_become_fields_keeping_formatting() {
    let mut r = Run::plain("Hello {{ name }} and {{x}}!");
    r.bold = true;
    r.size_pt = 20.0;
    let out = literal_to_fields(&[Paragraph { runs: vec![r], ..Paragraph::plain("") }]).unwrap();
    let runs = &out[0].runs;
    assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Hello ", "\u{ab}name\u{bb}", " and ", "\u{ab}x\u{bb}", "!"]);
    assert_eq!(runs[1].field, Some(Field::Data("name".into())));
    assert!(runs.iter().all(|r| r.bold && r.size_pt == 20.0));
    assert!(literal_to_fields(&[Paragraph::plain("no names {here} or {{}} or {{a")]).is_none());
}

#[test]
fn a_name_split_over_runs_is_found() {
    let (a, b) = (Run::plain("x {{mon"), Run { bold: true, ..Run::plain("th}} y") });
    let out = literal_to_fields(&[Paragraph { runs: vec![a, b], ..Paragraph::plain("") }]).unwrap();
    assert_eq!(out[0].text(), "x \u{ab}month\u{bb} y");
    assert_eq!(out[0].runs.iter().filter(|r| r.field.is_some()).count(), 1);
}

#[test]
fn convert_command_changes_boxes_cells_and_masters_in_one_undo_step() {
    let mut boxed = Shape::new(
        Rect::new(0, 0, 1000, 1000),
        ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Dear {{lesson}}")] },
    );
    boxed.id = 9;
    let mut ed = Editor::new(doc_with(vec![boxed, table(1, 2.0)], 11.0));
    ed.execute(Command::ConvertLiteralFields).unwrap();
    assert!(ed.doc().data_field_names().contains(&"lesson".to_owned()));
    ed.undo();
    assert!(ed.doc().data_field_names().is_empty());
    assert!(ed.execute(Command::ConvertLiteralFields).is_ok());
    assert!(ed.execute(Command::ConvertLiteralFields).is_err(), "nothing left to convert");
}

#[test]
fn connecting_a_source_converts_literal_names() {
    let mut ed = Editor::new(doc_with(vec![table(1, 2.0)], 11.0));
    ed.execute(Command::ConnectDataSource { source: source() }).unwrap();
    assert!(!ed.doc().data_field_names().is_empty());
    ed.undo();
    assert!(ed.doc().data_source.is_none());
    assert!(ed.doc().data_field_names().is_empty());
}

fn converted(shapes: Vec<Shape>, height: f64, rep: TableRepeat) -> Document {
    let mut ed = Editor::new(doc_with(shapes, height));
    ed.execute(Command::ConnectDataSource { source: source() }).unwrap();
    ed.execute(Command::SetTableRepeat { shape: rep.shape, repeat: Some(rep) }).unwrap();
    ed.doc().clone()
}

#[test]
fn no_groups_one_row_per_data_row_header_and_footer_stay() {
    let doc = converted(vec![table(1, 1.0)], 11.0, repeat(false, false));
    assert!(doc.has_repeat_rows());
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    assert!(out.data_source.is_none() && out.table_repeats.is_empty());
    assert_eq!(out.pages.len(), 1);
    let t = tables(&out.pages[0])[0].clone();
    let (rows, spans) = dims(&t);
    assert_eq!(rows, 1 + 6 + 1);
    assert!(spans.iter().all(|&s| s == 1), "no merging without a group column");
    assert_eq!(cell_text(&t, 0, 1), "DATE");
    assert_eq!(cell_text(&t, 1, 2), "Isaac");
    assert_eq!(cell_text(&t, 6, 1), "Feb 1");
    assert_eq!(cell_text(&t, 7, 2), "Total: December", "footer fields take the first row");
    assert!(out.data_field_names().is_empty(), "everything is plain text");
}

#[test]
fn groups_merge_the_first_column_and_cycle_fills() {
    let doc = converted(vec![table(1, 1.0)], 11.0, repeat(true, false));
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    let page = &out.pages[0];
    let t = tables(page)[0];
    let (rows, spans) = dims(t);
    assert_eq!(rows, 8);
    // First column spans per group: December 2, January 3, February 1 (a single row stays 1).
    let col0: Vec<u32> = (0..8).map(|r| spans[r * 3]).collect();
    assert_eq!(col0, [1, 2, 0, 3, 0, 0, 1, 1]);
    assert_eq!(cell_text(t, 1, 0), "December");
    assert_eq!(cell_text(t, 2, 0), "");
    assert_eq!(cell_text(t, 3, 0), "January");
    assert_eq!(cell_text(t, 6, 0), "February");
    // Fills are rectangles under the table, colours in turn: 1, 2, 1.
    let fills: Vec<Rgb> = page.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Rectangle)).filter_map(|s| s.fill).collect();
    assert_eq!(fills, [Rgb(1, 1, 1), Rgb(2, 2, 2), Rgb(1, 1, 1)]);
    let first_rect = page.shapes.iter().position(|s| matches!(s.kind, ShapeKind::Rectangle)).unwrap();
    let table_at = page.shapes.iter().position(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    assert!(first_rect < table_at, "fills sit under the table");
    // The December badge is as tall as its two rows.
    let ShapeKind::Table { row_heights_emu: h, .. } = &t.kind else { panic!() };
    let r = page.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Rectangle)).unwrap();
    assert_eq!(r.rect.h, h[1] + h[2]);
    assert_eq!(r.rect.y, t.rect.y + h[0]);
}

#[test]
fn rules_go_between_groups_only() {
    let doc = converted(vec![table(1, 1.0)], 11.0, repeat(true, true));
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    let page = &out.pages[0];
    let lines: Vec<&Shape> = page.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Line)).collect();
    assert_eq!(lines.len(), 2, "three groups, two rules");
    let t = tables(page)[0];
    let ShapeKind::Table { row_heights_emu: h, .. } = &t.kind else { panic!() };
    assert_eq!(lines[0].rect.y, t.rect.y + h[0] + h[1] + h[2]);
    assert_eq!(lines[1].rect.y, t.rect.y + h[..6].iter().sum::<i64>());
    let none = converted(vec![table(1, 1.0)], 11.0, repeat(true, false)).filled_copy(&src, &all_rows(&src), 0);
    assert!(none.pages[0].shapes.iter().all(|s| !matches!(s.kind, ShapeKind::Line)));
}

#[test]
fn fields_outside_the_table_take_the_first_included_row() {
    let boxed = Shape::new(
        Rect::new(0, 0, 1000, 1000),
        ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Starts {{date_label}}")] },
    );
    let mut b = boxed;
    b.id = 9;
    let doc = converted(vec![b, table(1, 1.0)], 11.0, repeat(false, false));
    let src = source();
    let rows: Vec<usize> = vec![2, 3, 4];
    let out = doc.filled_copy(&src, &rows, rows[0]);
    let ShapeKind::TextBox { paragraphs } = &out.pages[0].shapes[0].kind else { panic!() };
    assert_eq!(paragraphs[0].text(), "Starts Jan 4");
    let t = tables(&out.pages[0])[0];
    assert_eq!(dims(t).0, 1 + 3 + 1);
}

#[test]
fn unknown_fields_are_empty_in_the_output() {
    let mut t = table(1, 1.0);
    set_text(&mut t, 1, 2, "{{nope}}");
    let doc = converted(vec![t], 11.0, repeat(false, false));
    assert!(doc.data_field_names().contains(&"nope".to_owned()), "an unknown name is still a field");
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    assert_eq!(cell_text(tables(&out.pages[0])[0], 1, 2), "");
}

#[test]
fn a_table_that_grows_past_the_bottom_margin_continues_on_page_copies() {
    // A 5 inch tall page: the table starts at 1 in and 0.5 in is the bottom margin.
    let mut boxed = Shape::new(Rect::new(0, 0, 1000, 1000), ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Title")] });
    boxed.id = 9;
    let doc = converted(vec![boxed, table(1, 1.0)], 3.2, repeat(true, false));
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    assert!(out.pages.len() >= 2, "got {} pages", out.pages.len());
    let limit = out.pages[0].height_emu - out.pages[0].margins_emu.bottom;
    for (i, p) in out.pages.iter().enumerate() {
        let t = tables(p)[0];
        assert!(t.rect.y + t.rect.h <= limit, "page {i} fits");
        assert_eq!((t.rect.x, t.rect.y), (in_to_emu(1.0), in_to_emu(1.0)), "same place on every page");
        assert_eq!(cell_text(t, 0, 1), "DATE", "the header repeats");
        if i > 0 {
            assert_eq!(p.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::TextBox { .. })).count(), 0, "other objects are not copied");
            assert_eq!(p.master, out.pages[0].master);
        }
    }
    // Every date appears exactly once, in order.
    let mut dates = Vec::new();
    for p in &out.pages {
        let t = tables(p)[0];
        let (rows, _) = dims(t);
        for r in 1..rows as usize {
            let d = cell_text(t, r, 1);
            if d.starts_with(|c: char| c.is_ascii_uppercase()) && d != "DATE" && !d.is_empty() {
                dates.push(d);
            }
        }
    }
    assert_eq!(dates, ["Dec 7", "Dec 14", "Jan 4", "Jan 11", "Jan 18", "Feb 1"]);
    // Unique shape ids.
    let mut ids: Vec<u64> = out.pages.iter().flat_map(|p| p.shapes.iter().map(|s| s.id)).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

#[test]
fn a_group_is_not_split_when_it_fits_on_the_next_page() {
    let doc = converted(vec![table(1, 1.0)], 3.2, repeat(true, false));
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    assert!(out.pages.len() >= 2);
    // No page starts (after its header) with a covered cell: a group never continues.
    for p in &out.pages {
        let t = tables(p)[0];
        let (_, spans) = dims(t);
        assert_ne!(spans[3], 0, "the first data row starts a group");
    }
    // January's three dates are on one page.
    let jan: Vec<usize> = out
        .pages
        .iter()
        .enumerate()
        .filter(|(_, p)| (1..dims(tables(p)[0]).0 as usize).any(|r| cell_text(tables(p)[0], r, 0) == "January"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(jan.len(), 1);
    let t = tables(&out.pages[jan[0]])[0];
    let r = (1..dims(t).0 as usize).find(|&r| cell_text(t, r, 0) == "January").unwrap();
    assert_eq!(dims(t).1[(r) * 3], 3);
}

#[test]
fn repeat_settings_round_trip_in_a_kern_file_and_old_readers_keep_the_table() {
    let doc = converted(vec![table(1, 1.0)], 11.0, repeat(true, true));
    let bytes = write_kern(&doc).unwrap();
    let back = read_kern(&bytes).unwrap();
    assert_eq!(back.table_repeats, doc.table_repeats);
    // A filled publication with merged cells also round trips.
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    let back = read_kern(&write_kern(&out).unwrap()).unwrap();
    assert_eq!(back.pages[0].shapes.len(), out.pages[0].shapes.len());
    assert_eq!(dims(tables(&back.pages[0])[0]), dims(tables(&out.pages[0])[0]));
    // A document without any of it is still 1.0 or older.
    let plain = write_kern(&doc_with(vec![], 11.0)).unwrap();
    assert!(read_kern(&plain).unwrap().table_repeats.is_empty());
}

#[test]
fn pdf_export_of_the_filled_publication_works_with_merged_groups() {
    let doc = converted(vec![table(1, 1.0)], 11.0, repeat(true, true));
    let src = source();
    let out = doc.filled_copy(&src, &all_rows(&src), 0);
    let pdf = std::panic::catch_unwind(|| kernpage_core::export_pdf(&out, Vec::new())).expect("exports");
    assert!(pdf.starts_with(b"%PDF"));
}

#[test]
fn a_filled_publication_saves_to_pub_with_or_without_merged_groups() {
    use kernpage_core::SaveSource;
    let src = source();
    let save = |rep: TableRepeat| {
        let filled = converted(vec![table(1, 1.0)], 11.0, rep).filled_copy(&src, &all_rows(&src), 0);
        let mut ed = Editor::new(Document::new("New", vec![Page::blank(in_to_emu(8.5), in_to_emu(11.0))]));
        let s = SaveSource::for_new(ed.doc()).unwrap();
        for shape in filled.pages[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Table { .. })) {
            ed.execute(Command::AddShape { page: 0, shape: shape.clone() }).unwrap();
        }
        s.plan(ed.doc()).unsupported
    };
    assert!(save(repeat(false, false)).is_empty(), "a plain filled table is written");
    // A merged group cell is written as a merged cell (spec 4E.2).
    let merged = save(repeat(true, false));
    assert!(merged.is_empty(), "a merged group cell is saved: {merged:?}");
}
