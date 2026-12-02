//! Writing tables with merged cells (spec 4E.2): the writer's file reads back like the one
//! Publisher 2021 saved for the same merge (`samples/gen/table-merge-*.pub`).

use pub_format::{read_bytes, Table};
use pub_write::{add_table_merged_emu, delete_table, replace_table_merged, WriteError};
use std::path::PathBuf;

fn gen(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../samples/gen/{name}.pub"));
    std::fs::read(kernpage_samples::resolve(p)).unwrap()
}

fn table_of(bytes: &[u8]) -> Table {
    let doc = read_bytes(bytes).unwrap();
    let mut tables: Vec<Table> = doc
        .pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .filter_map(|s| s.table.clone())
        .collect();
    assert_eq!(tables.len(), 1, "one table");
    tables.remove(0)
}

fn slots() -> Vec<String> {
    (1..=3)
        .flat_map(|r| (1..=3).map(move |c| format!("r{r}c{c}")))
        .collect()
}

/// Our 3 x 3 table (3 columns of 1,524,000 EMU, 3 rows of 508,000) with the given merges and
/// the already joined text in the merged cell's top left slot.
fn ours(texts: &[(usize, &str)], merges: &[[u32; 4]]) -> Vec<u8> {
    let mut t = slots();
    for &(i, s) in texts {
        t[i] = s.to_owned();
    }
    let (bytes, _) = add_table_merged_emu(
        &gen("table-empty"),
        0,
        914_400,
        914_400,
        &[1_524_000; 3],
        &[508_000; 3],
        &t,
        merges,
    )
    .unwrap();
    bytes
}

fn same_table(ours: &[u8], theirs: &str) {
    let (a, b) = (table_of(ours), table_of(&gen(theirs)));
    assert_eq!(a.cells, b.cells, "{theirs} cells");
    assert_eq!(a.column_widths_emu, b.column_widths_emu);
    // (Publisher grew the first row of the two paragraph sample to fit the text; we keep the
    // heights we were given and Publisher recomputes them on open, spec 4E.)
    if theirs != "table-merge-multi" {
        assert_eq!(a.row_heights_emu, b.row_heights_emu);
    }
    let spans = |t: &Table| -> Vec<(u32, u32, u32, u32)> {
        t.cell_props
            .iter()
            .map(|p| (p.first_row, p.last_row, p.first_column, p.last_column))
            .collect()
    };
    assert_eq!(spans(&a), spans(&b), "{theirs} spans");
    assert_eq!(a.cell_paragraphs.len(), b.cell_paragraphs.len());
}

#[test]
fn a_horizontal_merge_reads_back_like_publishers() {
    let bytes = ours(&[(0, "r1c1 r1c2")], &[[0, 0, 0, 1]]);
    same_table(&bytes, "table-merge-h");
}

#[test]
fn a_vertical_merge_reads_back_like_publishers() {
    let bytes = ours(&[(0, "r1c1 r2c1")], &[[0, 1, 0, 0]]);
    same_table(&bytes, "table-merge-v");
}

#[test]
fn a_block_merge_reads_back_like_publishers() {
    let bytes = ours(&[(0, "r1c1 r1c2 r2c1 r2c2")], &[[0, 1, 0, 1]]);
    same_table(&bytes, "table-merge-block");
}

#[test]
fn two_merges_read_back_like_publishers() {
    let bytes = ours(&[(0, "r1c1 r1c2"), (7, "r3c2 r3c3")], &[[0, 0, 0, 1], [2, 2, 1, 2]]);
    same_table(&bytes, "table-merge-two");
}

#[test]
fn merged_cells_keep_their_paragraphs() {
    let bytes = ours(&[(0, "a1\nsecond para b1\nb-second")], &[[0, 0, 0, 1]]);
    same_table(&bytes, "table-merge-multi");
}

#[test]
fn the_story_holds_one_cell_per_record_and_a_cell_per_slot_reads_back() {
    // 8 cells for one merge of two: TCD has 8 ends, the cells object lists 8 records.
    let bytes = ours(&[(0, "x")], &[[0, 0, 0, 1]]);
    let t = table_of(&bytes);
    assert_eq!(t.cells[0], "x");
    assert_eq!(t.cell_paragraphs.iter().filter(|p| !p.is_empty()).count(), 8);
}

#[test]
fn a_table_with_merged_cells_can_be_deleted_and_replaced() {
    let theirs = gen("table-merge-block");
    let doc = read_bytes(&theirs).unwrap();
    let object = doc.pages[0].shapes.iter().find(|s| s.table.is_some()).unwrap().object_number;
    let gone = delete_table(&theirs, object).unwrap();
    let doc = read_bytes(&gone).unwrap();
    assert!(doc.pages.iter().flat_map(|p| &p.shapes).all(|s| s.table.is_none()));

    // Replace Publisher's merged table by ours with another merge.
    let (bytes, _) = replace_table_merged(
        &theirs,
        object,
        914_400,
        914_400,
        &[1_524_000; 3],
        &[508_000; 3],
        &slots(),
        &[[1, 2, 1, 2]],
    )
    .unwrap();
    let t = table_of(&bytes);
    let p = t.cell_props[4];
    assert_eq!((p.first_row, p.last_row, p.first_column, p.last_column), (1, 2, 1, 2));
    assert_eq!(t.cells[4], "r2c2");
    assert_eq!(t.cells[0], "r1c1");
}

#[test]
fn bad_merges_are_refused() {
    let one = add_table_merged_emu(&gen("table-empty"), 0, 0, 0, &[1_524_000; 3], &[508_000; 3], &slots(), &[[1, 1, 1, 1]]);
    assert!(matches!(one, Err(WriteError::Table(_))), "one cell");
    let outside = add_table_merged_emu(&gen("table-empty"), 0, 0, 0, &[1_524_000; 3], &[508_000; 3], &slots(), &[[0, 0, 2, 3]]);
    assert!(matches!(outside, Err(WriteError::Table(_))), "outside the grid");
    let overlap = add_table_merged_emu(
        &gen("table-empty"),
        0,
        0,
        0,
        &[1_524_000; 3],
        &[508_000; 3],
        &slots(),
        &[[0, 0, 0, 1], [0, 1, 1, 2]],
    );
    assert!(matches!(overlap, Err(WriteError::Table(_))), "overlap");
}
