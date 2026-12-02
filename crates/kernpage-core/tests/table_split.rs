//! Split Cells (docs/spec/PUB-FORMAT-SPEC.md 4E.2, research tblsplit-2026-12-02): the command,
//! its undo, where the text goes, the `.kern` and `.pub` round trips and the PDF.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::table::{merged_cell_at, slot_rects};
use kernpage_core::{
    from_pub_flowed, Command, CommandError, Document, Editor, Paragraph, Run, SaveSource, ShapeId, ShapeKind,
    TableCell,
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
    let id = e.execute(Command::InsertTable { page: 0, rect, rows, columns: cols }).unwrap()[0];
    for r in 0..rows as usize {
        for c in 0..cols as usize {
            let i = r * cols as usize + c;
            let ShapeKind::Table { cells, .. } = &e.doc().shape(0, id).unwrap().kind else { panic!() };
            let base = cells[i].paragraphs[0].base_run();
            let mut p = cells[i].paragraphs[0].clone();
            p.runs = vec![Run { text: format!("r{}c{}", r + 1, c + 1), ..base }];
            e.execute(Command::SetCellText { page: 0, id, cell: i, paragraphs: vec![p] }).unwrap();
        }
    }
    (e, id)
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

fn merge(e: &mut Editor, id: ShapeId, r: [usize; 4]) {
    e.execute(Command::MergeTableCells {
        page: 0,
        shape: id,
        first_row: r[0],
        last_row: r[1],
        first_col: r[2],
        last_col: r[3],
    })
    .unwrap();
}

fn split(e: &mut Editor, id: ShapeId, row: usize, col: usize) -> Result<(), CommandError> {
    e.execute(Command::SplitTableCells { page: 0, shape: id, row, col }).map(|_| ())
}

// ------------------------------------------------------------------ the command

#[test]
fn splitting_a_merged_cell_keeps_all_the_text_in_the_top_left_cell() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 1, 0, 1]);
    split(&mut e, id, 0, 0).unwrap();
    let c = cells(&e, id);
    assert_eq!(text_of(&c[0]), "r1c1 r1c2 r2c1 r2c2", "Publisher leaves the joined text in the first cell");
    for i in [1, 3, 4] {
        assert_eq!(text_of(&c[i]), "", "cell {i} is empty");
    }
    assert_eq!(text_of(&c[2]), "r1c3");
    assert!(c.iter().all(|x| (x.row_span, x.col_span) == (1, 1) && !x.merged), "no merged cell is left");
    assert_eq!(e.undo_label(), Some("Split Cells"));
}

#[test]
fn any_slot_of_the_merged_cell_splits_it_and_an_ordinary_cell_is_refused() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 0, 0, 2]);
    split(&mut e, id, 0, 2).unwrap(); // a covered slot
    assert!(cells(&e, id).iter().all(|c| !c.merged));
    assert_eq!(split(&mut e, id, 1, 1), Err(CommandError::NothingToSplit(id)));
    assert_eq!(split(&mut e, id, 5, 0), Err(CommandError::BadCellRange(id)));
}

#[test]
fn only_the_chosen_merged_cell_is_split() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 0, 0, 1]);
    merge(&mut e, id, [1, 2, 1, 1]);
    split(&mut e, id, 0, 0).unwrap();
    let c = cells(&e, id);
    assert_eq!((c[0].row_span, c[0].col_span, c[0].merged), (1, 1, false));
    assert_eq!((c[4].row_span, c[4].col_span, c[4].merged), (2, 1, true), "the other merge stays");
    assert_eq!(c[7].row_span, 0);
    assert!(c[7].merged);
    assert_eq!(merged_cell_at(3, 3, &c, 2, 1), Some([1, 2, 1, 1]));
    assert_eq!(merged_cell_at(3, 3, &c, 0, 1), None);
}

#[test]
fn a_merge_over_a_merge_is_one_cell_and_splits_into_every_slot() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 0, 0, 1]);
    merge(&mut e, id, [0, 1, 0, 1]);
    split(&mut e, id, 1, 1).unwrap();
    let rects = slot_rects(3, 3, &cells(&e, id));
    assert!(rects.iter().enumerate().all(|(i, r)| *r == [i / 3, i / 3, i % 3, i % 3]));
}

#[test]
fn undo_is_one_step_and_brings_the_merged_cell_back() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [1, 2, 0, 1]);
    let merged = cells(&e, id);
    split(&mut e, id, 1, 0).unwrap();
    assert!(e.undo());
    assert_eq!(cells(&e, id), merged);
    assert!(e.redo());
    assert!(cells(&e, id).iter().all(|c| !c.merged));
}

#[test]
fn a_split_table_accepts_row_changes_again() {
    let (mut e, id) = editor_with_table(2, 2);
    merge(&mut e, id, [0, 0, 0, 1]);
    split(&mut e, id, 0, 0).unwrap();
    e.execute(Command::InsertTableRows { page: 0, shape: id, before: 1, count: 1 }).unwrap();
}

#[test]
fn a_split_table_round_trips_through_kern_files() {
    let (mut e, id) = editor_with_table(3, 3);
    merge(&mut e, id, [0, 1, 0, 1]);
    split(&mut e, id, 0, 0).unwrap();
    let back = read_kern(&write_kern(e.doc()).unwrap()).unwrap();
    let ShapeKind::Table { cells: got, .. } = &back.pages[0].shapes[0].kind else { panic!("table") };
    assert_eq!(*got, cells(&e, id));
}

// ------------------------------------------------------------------ .pub

fn save(src: &mut SaveSource, e: &Editor) -> Vec<u8> {
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (bytes, plan) = src.build(e.doc()).unwrap();
    src.mark_saved(bytes.clone(), e.doc(), &plan);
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
fn splitting_in_a_publisher_table_saves_like_publishers_own_split() {
    // `table-merge-block` is Publisher's merged 2 x 2 block; `table-split-block` is the same
    // table after Publisher's Cell.Split().
    let (mut src, mut e) = open(&gen("table-merge-block"));
    let id = e.doc().pages[0].shapes[0].id;
    split(&mut e, id, 0, 0).unwrap();
    let ours = first_table(&save(&mut src, &e));
    let theirs = first_table(&gen("table-split-block"));
    assert_eq!(ours.cells, theirs.cells);
    assert_eq!(spans(&ours), spans(&theirs));
    assert_eq!(ours.column_widths_emu, theirs.column_widths_emu);
    assert_eq!(ours.row_heights_emu, theirs.row_heights_emu);

    // Undo goes back to the merged table, which saves as the merged table.
    assert!(e.undo());
    let t = first_table(&save(&mut src, &e));
    assert_eq!(spans(&t)[0], (0, 1, 0, 1));
}

#[test]
fn publishers_split_cells_open_as_separate_cells() {
    let (_, e) = open(&gen("table-split-h3"));
    let ShapeKind::Table { cells: c, .. } = &e.doc().pages[0].shapes[0].kind else { panic!("table") };
    assert!(c.iter().all(|x| (x.row_span, x.col_span) == (1, 1)));
    assert_eq!(text_of(&c[0]), "r1c1 r1c2 r1c3");
    assert_eq!(text_of(&c[1]), "");
    assert_eq!(text_of(&c[2]), "");
    let (_, e) = open(&gen("table-split-two"));
    let ShapeKind::Table { cells: c, .. } = &e.doc().pages[0].shapes[0].kind else { panic!("table") };
    assert_eq!(text_of(&c[0]), "r1c1 r1c2");
    assert_eq!((c[4].row_span, c[4].col_span), (2, 1), "the second merge stayed");
}

#[test]
fn a_new_table_with_a_split_is_written_and_reads_back() {
    let mut e = Editor::new(Document::blank("t", PW, PH));
    let src = SaveSource::for_new(e.doc()).unwrap();
    let rect = kernpage_core::table::default_table_rect(PW, PH, 3, 3);
    let id = e.execute(Command::InsertTable { page: 0, rect, rows: 3, columns: 3 }).unwrap()[0];
    let ShapeKind::Table { cells: cs, .. } = &e.doc().shape(0, id).unwrap().kind else { panic!() };
    let mut p = cs[0].paragraphs[0].clone();
    p.runs[0].text = "a".into();
    let mut q = p.clone();
    q.runs[0].text = "b".into();
    e.execute(Command::SetCellText { page: 0, id, cell: 0, paragraphs: vec![p] }).unwrap();
    e.execute(Command::SetCellText { page: 0, id, cell: 1, paragraphs: vec![q] }).unwrap();
    merge(&mut e, id, [0, 0, 0, 2]);
    merge(&mut e, id, [1, 2, 0, 0]);
    split(&mut e, id, 0, 0).unwrap();
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (bytes, _) = src.build(e.doc()).unwrap();
    let t = first_table(&bytes);
    assert_eq!(t.cells[0], "a b ", "the joined text keeps the space after the empty-neighbour join");
    assert_eq!(t.cells[1], "");
    let sp = spans(&t);
    assert_eq!(sp[0], (0, 0, 0, 0), "split: one slot");
    assert_eq!(sp[1], (0, 0, 1, 1));
    assert_eq!(sp[3], (1, 2, 0, 0), "the other merge stays");
}

// ------------------------------------------------------------------ PDF

#[test]
fn the_pdf_of_a_split_table_draws_its_grid_again() {
    let (mut e, id) = editor_with_table(2, 2);
    let plain = kernpage_core::export_pdf(e.doc(), Vec::new());
    merge(&mut e, id, [0, 0, 0, 1]);
    let merged = kernpage_core::export_pdf(e.doc(), Vec::new());
    split(&mut e, id, 0, 0).unwrap();
    let after = kernpage_core::export_pdf(e.doc(), Vec::new());
    assert_ne!(merged, after);
    assert!(after.starts_with(b"%PDF") && plain.starts_with(b"%PDF"));
}
