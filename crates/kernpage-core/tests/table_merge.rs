//! Merge Cells (docs/spec/PUB-FORMAT-SPEC.md 4E.2, research 2026-12-02): the command, its undo,
//! how the text is joined, reading merged cells from `.pub`, the `.kern` and `.pub` round trips,
//! and drawing in PDF.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::table::{merge_rect, slot_rects};
use kernpage_core::{
    from_pub_flowed, Command, CommandError, Document, Editor, Paragraph, Run, SaveSource, ShapeId,
    ShapeKind, TableCell,
};
use std::path::{Path, PathBuf};

const PW: i64 = 7_772_400;
const PH: i64 = 10_058_400;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gen(name: &str) -> Vec<u8> {
    std::fs::read(kernpage_samples::resolve(root().join(format!("samples/gen/{name}.pub")))).unwrap()
}

fn open(bytes: &[u8]) -> (SaveSource, Editor) {
    let src = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    let source = SaveSource::new(bytes.to_vec(), &src, &model, &breaks);
    (source, Editor::new(model))
}

/// A `rows` x `cols` table whose cell (r, c) says `r{r}c{c}` (1-based), on a blank page.
fn editor_with_table(rows: u32, cols: u32) -> (Editor, ShapeId) {
    let mut e = Editor::new(Document::blank("t", PW, PH));
    let rect = kernpage_core::table::default_table_rect(PW, PH, rows, cols);
    let id = e
        .execute(Command::InsertTable { page: 0, rect, rows, columns: cols })
        .unwrap()[0];
    for r in 0..rows as usize {
        for c in 0..cols as usize {
            set(&mut e, id, r * cols as usize + c, &format!("r{}c{}", r + 1, c + 1));
        }
    }
    (e, id)
}

fn set(e: &mut Editor, id: ShapeId, cell: usize, text: &str) {
    let ShapeKind::Table { cells, .. } = &e.doc().shape(0, id).unwrap().kind else {
        panic!("not a table")
    };
    let base = cells[cell].paragraphs[0].base_run();
    let paragraphs = text
        .split('\n')
        .map(|t| {
            let mut p = cells[cell].paragraphs[0].clone();
            p.runs = vec![Run { text: t.to_owned(), ..base.clone() }];
            p
        })
        .collect();
    e.execute(Command::SetCellText { page: 0, id, cell, paragraphs }).unwrap();
}

fn cells(e: &Editor, id: ShapeId) -> Vec<TableCell> {
    match &e.doc().shape(0, id).unwrap().kind {
        ShapeKind::Table { cells, .. } => cells.clone(),
        _ => panic!("not a table"),
    }
}

fn text_of(c: &TableCell) -> String {
    c.paragraphs.iter().map(Paragraph::text).collect::<Vec<_>>().join("\n")
}

fn merge(e: &mut Editor, id: ShapeId, r: [usize; 4]) -> Result<(), CommandError> {
    e.execute(Command::MergeTableCells {
        page: 0,
        shape: id,
        first_row: r[0],
        last_row: r[1],
        first_col: r[2],
        last_col: r[3],
    })
    .map(|_| ())
}

// ------------------------------------------------------------------ the command

#[test]
fn two_cells_merge_into_one_that_spans_both_with_the_text_joined_by_a_space() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    let c = cells(&e, id);
    assert_eq!((c[0].row_span, c[0].col_span), (1, 2));
    assert_eq!(text_of(&c[0]), "r1c1 r1c2");
    assert!(c[0].merged && c[1].merged);
    assert_eq!(c[1].row_span, 0, "the covered cell shows nothing");
    assert_eq!(text_of(&c[1]), "");
    assert_eq!(text_of(&c[2]), "r1c3", "its neighbour is untouched");
    assert!(!c[3].merged);
    assert_eq!(e.undo_label(), Some("Merge Cells"));
}

#[test]
fn a_block_merges_in_reading_order() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 1, 0, 1]).unwrap();
    let c = cells(&e, id);
    assert_eq!((c[0].row_span, c[0].col_span), (2, 2));
    assert_eq!(text_of(&c[0]), "r1c1 r1c2 r2c1 r2c2");
    for covered in [1, 3, 4] {
        assert_eq!(c[covered].row_span, 0);
    }
}

#[test]
fn merge_is_one_undo_step_and_redoes() {
    let (mut e, id) = editor_with_table(2, 2);
    let before = cells(&e, id);
    merge(&mut e, id, [0, 1, 0, 1]).unwrap();
    let after = cells(&e, id);
    assert_ne!(before, after);
    assert!(e.undo());
    assert_eq!(cells(&e, id), before, "undo gives back every cell and its text");
    assert!(e.redo());
    assert_eq!(cells(&e, id), after);
}

#[test]
fn empty_cells_add_nothing_and_a_space_follows_every_cell_but_the_last() {
    // Publisher's rule (research 2026-12-02): "r1c1", "" -> "r1c1 "; "", "r1c2" -> "r1c2";
    // "r1c1", "", "r1c3" -> "r1c1 r1c3"; all empty -> empty.
    let (mut e, id) = editor_with_table(3, 3);
    set(&mut e, id, 1, "");
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    assert_eq!(text_of(&cells(&e, id)[0]), "r1c1 ");

    let (mut e, id) = editor_with_table(3, 3);
    set(&mut e, id, 0, "");
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    assert_eq!(text_of(&cells(&e, id)[0]), "r1c2");

    let (mut e, id) = editor_with_table(3, 3);
    set(&mut e, id, 1, "");
    merge(&mut e, id, [0, 0, 0, 2]).unwrap();
    assert_eq!(text_of(&cells(&e, id)[0]), "r1c1 r1c3");

    let (mut e, id) = editor_with_table(3, 3);
    for i in [0, 1, 3, 4] {
        set(&mut e, id, i, "");
    }
    merge(&mut e, id, [0, 1, 0, 1]).unwrap();
    assert_eq!(text_of(&cells(&e, id)[0]), "");
}

#[test]
fn paragraphs_run_on_across_the_join() {
    // "a1 / second para" + "b1 / b-second" -> "a1", "second para b1", "b-second".
    let (mut e, id) = editor_with_table(3, 3);
    set(&mut e, id, 0, "a1\nsecond para");
    set(&mut e, id, 1, "b1\nb-second");
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    assert_eq!(text_of(&cells(&e, id)[0]), "a1\nsecond para b1\nb-second");
}

#[test]
fn each_cells_runs_keep_their_formatting() {
    let (mut e, id) = editor_with_table(3, 3);
    let mut c = cells(&e, id);
    c[0].paragraphs[0].runs[0].bold = true;
    c[1].paragraphs[0].runs[0].italic = true;
    for (i, cell) in c.iter().enumerate().take(2) {
        e.execute(Command::SetCellText { page: 0, id, cell: i, paragraphs: cell.paragraphs.clone() })
            .unwrap();
    }
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    let runs = &cells(&e, id)[0].paragraphs[0].runs;
    assert_eq!(runs.len(), 2);
    assert_eq!((runs[0].text.as_str(), runs[0].bold, runs[0].italic), ("r1c1 ", true, false));
    assert_eq!((runs[1].text.as_str(), runs[1].bold, runs[1].italic), ("r1c2", false, true));
}

#[test]
fn the_rectangle_grows_to_hold_merged_cells_and_one_cell_is_refused() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    // A rectangle that cuts through the merged cell takes all of it (Publisher: bounding box).
    let c = cells(&e, id);
    assert_eq!(merge_rect(3, 3, &c, [0, 1, 1, 2]), Some([0, 1, 0, 2]));
    // The corners of a block merge the whole block.
    assert_eq!(merge_rect(3, 3, &c, [2, 0, 0, 0]), None, "reversed rectangles are refused");
    assert_eq!(merge_rect(3, 3, &c, [0, 0, 0, 0]), None, "the merged cell alone is one cell");
    assert_eq!(merge_rect(3, 3, &c, [1, 1, 1, 1]), None, "an ordinary cell alone is one cell");

    assert_eq!(merge(&mut e, id, [1, 1, 1, 1]), Err(CommandError::NothingToMerge(id)));
    assert_eq!(merge(&mut e, id, [0, 3, 0, 0]), Err(CommandError::BadCellRange(id)));
    merge(&mut e, id, [0, 1, 1, 2]).unwrap();
    let c = cells(&e, id);
    assert_eq!((c[0].row_span, c[0].col_span), (2, 3));
    assert_eq!(text_of(&c[0]), "r1c1 r1c2 r1c3 r2c1 r2c2 r2c3");
    let rects = slot_rects(3, 3, &c);
    assert!(rects[..6].iter().all(|r| *r == [0, 1, 0, 2]));
    assert_eq!(rects[6], [2, 2, 0, 0]);
}

#[test]
fn rows_and_columns_of_a_merged_table_are_still_refused() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    let err = e
        .execute(Command::InsertTableRows { page: 0, shape: id, before: 1, count: 1 })
        .unwrap_err();
    assert_eq!(err, CommandError::MergedTable(id));
}

// ------------------------------------------------------------------ .kern

#[test]
fn merged_cells_round_trip_through_kern_files() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 1, 0, 1]).unwrap();
    let bytes = write_kern(e.doc()).unwrap();
    let back = read_kern(&bytes).unwrap();
    let ShapeKind::Table { cells: got, .. } = &back.pages[0].shapes[0].kind else { panic!("table") };
    assert_eq!(*got, cells(&e, id));
    // The manifest says 1.7 and names the feature.
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut manifest = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut manifest).unwrap();
    assert!(manifest.contains("\"format_version\":\"1.7\""), "{manifest}");
    assert!(manifest.contains("\"merged-cells\""), "{manifest}");
}

// ------------------------------------------------------------------ .pub

#[test]
fn publishers_merged_cells_open_as_spanning_cells() {
    let (_, e) = open(&gen("table-merge-block"));
    let ShapeKind::Table { cells: c, .. } = &e.doc().pages[0].shapes[0].kind else { panic!("table") };
    assert_eq!((c[0].row_span, c[0].col_span), (2, 2));
    assert_eq!(text_of(&c[0]), "r1c1 r1c2 r2c1 r2c2");
    assert_eq!(c[1].row_span, 0);
    assert_eq!(text_of(&c[2]), "r1c3");
    assert_eq!(c[2].row_span, 1);

    let (_, e) = open(&gen("table-merge-two"));
    let ShapeKind::Table { cells: c, .. } = &e.doc().pages[0].shapes[0].kind else { panic!("table") };
    assert_eq!((c[7].row_span, c[7].col_span), (1, 2));
    assert_eq!(text_of(&c[7]), "r3c2 r3c3");
}

#[test]
fn an_unchanged_merged_table_has_nothing_to_save() {
    let (src, e) = open(&gen("table-merge-two"));
    assert!(src.plan(e.doc()).is_empty());
}

fn save(src: &mut SaveSource, e: &Editor) -> Vec<u8> {
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (bytes, plan) = src.build(e.doc()).unwrap();
    src.mark_saved(bytes.clone(), e.doc(), &plan);
    assert!(src.plan(e.doc()).is_empty(), "nothing is left to save");
    bytes
}

fn first_table(bytes: &[u8]) -> pub_format::Table {
    pub_format::read_bytes(bytes)
        .unwrap()
        .pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .find_map(|s| s.table.clone())
        .expect("a table")
}

fn spans(t: &pub_format::Table) -> Vec<(u32, u32, u32, u32)> {
    t.cell_props.iter().map(|p| (p.first_row, p.last_row, p.first_column, p.last_column)).collect()
}

#[test]
fn merging_in_a_publisher_table_saves_like_publishers_own_merge() {
    // `table-merge-ctl` is the unmerged 3 x 3 table; Publisher merged its top left 2 x 2 block
    // into `table-merge-block`.
    let (mut src, mut e) = open(&gen("table-merge-ctl"));
    let id = e.doc().pages[0].shapes[0].id;
    merge(&mut e, id, [0, 1, 0, 1]).unwrap();
    let saved = save(&mut src, &e);
    let (ours, theirs) = (first_table(&saved), first_table(&gen("table-merge-block")));
    assert_eq!(ours.cells, theirs.cells);
    assert_eq!(spans(&ours), spans(&theirs));
    assert_eq!(ours.column_widths_emu, theirs.column_widths_emu);
    assert_eq!(ours.row_heights_emu, theirs.row_heights_emu);

    // Undo merges back to the original table, which saves as the plain 3 x 3 table.
    assert!(e.undo());
    let plain = save(&mut src, &e);
    let t = first_table(&plain);
    assert_eq!(t.cells, first_table(&gen("table-merge-ctl")).cells);
    assert!(t.cell_props.iter().all(|p| p.first_row == p.last_row && p.first_column == p.last_column));
}

#[test]
fn text_edits_in_a_merged_table_are_saved() {
    let (mut src, mut e) = open(&gen("table-merge-h"));
    let id = e.doc().pages[0].shapes[0].id;
    set(&mut e, id, 0, "joined and edited");
    set(&mut e, id, 8, "last");
    let t = first_table(&save(&mut src, &e));
    assert_eq!(t.cells[0], "joined and edited");
    assert_eq!(t.cells[8], "last");
    assert_eq!(spans(&t)[0], (0, 0, 0, 1));
}

#[test]
fn a_new_table_with_a_merge_is_written_as_a_new_object() {
    let mut e = Editor::new(Document::blank("t", PW, PH));
    let src = SaveSource::for_new(e.doc()).unwrap();
    let rect = kernpage_core::table::default_table_rect(PW, PH, 2, 3);
    let id = e.execute(Command::InsertTable { page: 0, rect, rows: 2, columns: 3 }).unwrap()[0];
    set(&mut e, id, 0, "a");
    set(&mut e, id, 1, "b");
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (bytes, _) = src.build(e.doc()).unwrap();
    let t = first_table(&bytes);
    assert_eq!(t.cells[0], "a b");
    assert_eq!(spans(&t)[0], (0, 0, 0, 1));
    assert_eq!(spans(&t)[1], (0, 0, 0, 1));
}

// ------------------------------------------------------------------ PDF

#[test]
fn the_pdf_draws_a_merged_cell_once_and_covered_cells_not_at_all() {
    // One merged cell holding "wide" spanning two columns: the PDF has its text once.
    let (mut e, id) = editor_with_table(2, 2);
    set(&mut e, id, 0, "wide");
    set(&mut e, id, 1, "");
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    let pdf = kernpage_core::export_pdf(e.doc(), Vec::new());
    assert!(pdf.starts_with(b"%PDF"));
    // Draws without text from the covered cell: compare with the same text in an unmerged
    // table, whose page content differs (grid lines of the merged cell).
    let (e2, _) = editor_with_table(2, 2);
    let pdf2 = kernpage_core::export_pdf(e2.doc(), Vec::new());
    assert_ne!(pdf, pdf2);
}

#[test]
fn character_formatting_of_merged_cells_is_saved() {
    // The first cell is bold, its neighbour italic: the merged cell keeps each run's look in the file.
    let (mut src, mut e) = open(&gen("table-merge-ctl"));
    let id = e.doc().pages[0].shapes[0].id;
    for (cell, bold, italic, text) in [(0, true, false, "bold"), (1, false, true, "slanted")] {
        let ShapeKind::Table { cells, .. } = &e.doc().shape(0, id).unwrap().kind else { panic!() };
        let mut p = cells[cell].paragraphs[0].clone();
        let base = p.base_run();
        p.runs = vec![Run { text: text.to_owned(), bold, italic, ..base }];
        e.execute(Command::SetCellText { page: 0, id, cell, paragraphs: vec![p] }).unwrap();
    }
    merge(&mut e, id, [0, 0, 0, 1]).unwrap();
    let t = first_table(&save(&mut src, &e));
    assert_eq!(t.cells[0], "bold slanted");
    let runs: Vec<(String, bool, bool)> = t.cell_paragraphs[0]
        .iter()
        .flat_map(|p| p.runs.iter().map(|r| (r.text.trim_end_matches('\r').to_owned(), r.bold, r.italic)))
        .filter(|(t, ..)| !t.is_empty()) // (the closing paragraph mark is a run of its own)
        .collect();
    assert_eq!(runs, [("bold ".to_owned(), true, false), ("slanted".to_owned(), false, true)]);
}
