//! Merged table cells read from files Publisher 2021 saved (spec 4E.2, research 2026-12-02):
//! a merged cell is one record that spans several rows or columns; the table's row-major
//! slots give the text to the top left slot and leave the covered slots empty, with the
//! span of the cell in their props.

use pub_format::{read, Document, Table};
use std::path::PathBuf;

fn load(name: &str) -> Document {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../samples/gen/{name}.pub"));
    read(&kernpage_samples::resolve(&p)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn table_of(doc: &Document) -> &Table {
    let tables: Vec<&Table> = doc
        .pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .filter_map(|s| s.table.as_ref())
        .collect();
    assert_eq!(tables.len(), 1, "exactly one table");
    tables[0]
}

/// `(first_row, last_row, first_column, last_column)` of every slot.
fn spans(t: &Table) -> Vec<(u32, u32, u32, u32)> {
    t.cell_props
        .iter()
        .map(|p| (p.first_row, p.last_row, p.first_column, p.last_column))
        .collect()
}

#[test]
fn two_cells_side_by_side_become_one_wide_cell() {
    let d = load("table-merge-h");
    let t = table_of(&d);
    assert_eq!((t.rows, t.columns), (3, 3));
    // Publisher joins the two texts with one space.
    assert_eq!(
        t.cells,
        ["r1c1 r1c2", "", "r1c3", "r2c1", "r2c2", "r2c3", "r3c1", "r3c2", "r3c3"]
    );
    let s = spans(t);
    assert_eq!(s[0], (0, 0, 0, 1), "the top left slot spans two columns");
    assert_eq!(s[1], (0, 0, 0, 1), "the covered slot carries the span of its cell");
    assert_eq!(s[2], (0, 0, 2, 2));
    assert_eq!(s[8], (2, 2, 2, 2));
    assert!(t.cell_paragraphs[1].is_empty(), "a covered slot has no text");
}

#[test]
fn two_cells_above_each_other_become_one_tall_cell() {
    let d = load("table-merge-v");
    let t = table_of(&d);
    assert_eq!(t.cells[0], "r1c1 r2c1");
    assert_eq!(t.cells[3], "");
    let s = spans(t);
    assert_eq!(s[0], (0, 1, 0, 0));
    assert_eq!(s[3], (0, 1, 0, 0));
    assert_eq!(s[1], (0, 0, 1, 1));
}

#[test]
fn a_block_of_four_cells_is_read_in_reading_order() {
    let d = load("table-merge-block");
    let t = table_of(&d);
    assert_eq!(t.cells[0], "r1c1 r1c2 r2c1 r2c2");
    assert_eq!(
        [t.cells[1].as_str(), t.cells[3].as_str(), t.cells[4].as_str()],
        ["", "", ""]
    );
    let s = spans(t);
    for slot in [0, 1, 3, 4] {
        assert_eq!(s[slot], (0, 1, 0, 1), "slot {slot}");
    }
    assert_eq!(s[2], (0, 0, 2, 2));
    assert_eq!(s[5], (1, 1, 2, 2));
}

#[test]
fn two_separate_merges_in_one_table() {
    let d = load("table-merge-two");
    let t = table_of(&d);
    assert_eq!(t.cells[0], "r1c1 r1c2");
    assert_eq!(t.cells[7], "r3c2 r3c3");
    assert_eq!(t.cells[8], "");
    let s = spans(t);
    assert_eq!(s[7], (2, 2, 1, 2));
    assert_eq!(s[8], (2, 2, 1, 2));
}

#[test]
fn a_merged_cell_keeps_every_paragraph_and_runs_formatting() {
    // Cells "a1 / second para" and "b1 / b-second": the last paragraph of the first cell runs
    // on into the first of the second.
    let d = load("table-merge-multi");
    let t = table_of(&d);
    assert_eq!(t.cells[0], "a1\rsecond para b1\rb-second");
    assert_eq!(t.cell_paragraphs[0].len(), 3);

    // Each cell's runs keep their formatting (bold first cell, italic second).
    let d = load("table-merge-fmt");
    let t = table_of(&d);
    assert_eq!(t.cells[0], "r1c1 r1c2");
    let runs: Vec<(String, bool, bool)> = t.cell_paragraphs[0]
        .iter()
        .flat_map(|p| p.runs.iter().map(|r| (r.text.clone(), r.bold, r.italic)))
        .collect();
    assert_eq!(runs[0], ("r1c1 ".to_owned(), true, false));
    assert_eq!(runs[1], ("r1c2\r".to_owned(), false, true));
}

#[test]
fn rows_added_after_a_merge_leave_the_merge_where_it_was() {
    let d = load("table-merge-addrow");
    let t = table_of(&d);
    assert_eq!((t.rows, t.columns), (4, 3));
    assert_eq!(t.cells[0], "r1c1 r1c2");
    assert_eq!(&t.cells[3..6], ["", "", ""], "the new row 2 is empty");
    assert_eq!(&t.cells[6..9], ["r2c1", "r2c2", "r2c3"]);
    let s = spans(t);
    assert_eq!(s[0], (0, 0, 0, 1));
    assert_eq!(s[3], (1, 1, 0, 0));
}
