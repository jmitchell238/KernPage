//! Sheet layout written into `.pub` files (spec 4ZB), compared with what Publisher 2021 saved
//! for the same parameters (`samples/gen/layout-*.pub`, tools/make_layout_samples.ps1).

use pub_format::SheetLayout;
use pub_write::{write_sheet_layout, SheetOut};

fn read(name: &str) -> SheetLayout {
    pub_format::read_bytes(&kernpage_samples::read(&format!("gen/{name}.pub"))).unwrap().sheet_layout
}

/// The items 13, 14 and 15 of the printer-list object, as text.
fn items_13_15(bytes: &[u8]) -> Vec<String> {
    let st = pub_format::Streams::from_cfb(bytes).unwrap();
    let c = pub_format::contents::Contents::parse(&st.contents).unwrap();
    let o = c.objects.iter().find(|o| o.kind == 75).unwrap();
    pub_format::items::decode_block(&st.contents, o.offset)
        .unwrap()
        .iter()
        .filter(|i| (13..=15).contains(&i.id))
        .map(|i| format!("{}={:?}", i.id, i.value))
        .collect()
}

fn out_of(l: &SheetLayout, fit: u32) -> SheetOut {
    SheetOut { fit, margin_left: l.margin_left, margin_top: l.margin_top, gap_x: l.gap_x, gap_y: l.gap_y, columns: l.columns, rows: l.rows }
}

#[kernpage_samples::test]
fn the_label_style_parameters_match_publishers_files() {
    // Write each sample's parameters into a blank page of the same page setup: the three
    // items must equal the ones Publisher wrote (the page size items are not compared here).
    for (name, fit) in [("layout-30-per-page", 3), ("layout-business-cards", 3), ("layout-envelope-na", 3), ("layout-index-card", 3), ("layout-banner-large", 1)] {
        let theirs = kernpage_samples::read(&format!("gen/{name}.pub"));
        let l = read(name);
        // Start from the sample itself with the items cleared, then write them back.
        let cleared = write_sheet_layout(&theirs, &SheetOut { fit: 0, margin_left: 0, margin_top: 0, gap_x: 0, gap_y: 0, columns: 0, rows: 0 }).unwrap();
        assert!(items_13_15(&cleared).is_empty(), "{name}");
        let ours = write_sheet_layout(&cleared, &out_of(&l, fit)).unwrap();
        assert_eq!(items_13_15(&ours), items_13_15(&theirs), "{name}");
        assert_eq!(read_bytes(&ours), l, "{name}");
    }
}

fn read_bytes(b: &[u8]) -> SheetLayout {
    pub_format::read_bytes(b).unwrap().sheet_layout
}

#[kernpage_samples::test]
fn a_plain_file_takes_margins_and_gaps() {
    let blank = kernpage_samples::read("gen/page-base.pub");
    let out = SheetOut { fit: 3, margin_left: 540_000, margin_top: 360_000, gap_x: 360_000, gap_y: 0, columns: 2, rows: 5 };
    let bytes = write_sheet_layout(&blank, &out).unwrap();
    let l = read_bytes(&bytes);
    assert_eq!((l.margin_left, l.margin_top, l.gap_x, l.gap_y, l.columns, l.rows), (540_000, 360_000, 360_000, 0, 2, 5));
    assert!(l.several_per_sheet());
    // Writing it twice changes nothing more.
    assert_eq!(items_13_15(&write_sheet_layout(&bytes, &out).unwrap()), items_13_15(&bytes));
}
