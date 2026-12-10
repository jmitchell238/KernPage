//! Publication layout (spec 4ZB): folds, tiling over several sheets and several pages per sheet,
//! read from the `samples/gen/layout-*.pub` files Publisher 2021 made by choosing a page size.

use pub_format::{Fold, SheetFit, SheetLayout};

fn layout_of(name: &str) -> SheetLayout {
    pub_format::read_bytes(&kernpage_samples::read(&format!("gen/{name}")))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
        .sheet_layout
}

#[kernpage_samples::test]
fn a_plain_page_has_no_fold_and_fits_the_sheet() {
    let l = pub_format::read_bytes(&kernpage_samples::read("blank.pub")).unwrap().sheet_layout;
    assert_eq!(l, SheetLayout::default());
}

#[kernpage_samples::test]
fn booklets_and_side_folds_are_one_fold() {
    for n in ["layout-booklet-letter.pub", "layout-booklet-half-letter.pub", "layout-booklet-a4.pub", "layout-foldh-side.pub", "layout-folda4-side.pub"] {
        assert_eq!(layout_of(n).fold, Some(Fold::Side), "{n}");
    }
    assert_eq!(layout_of("layout-booklet-letter.pub").fit, SheetFit::Same);
}

#[kernpage_samples::test]
fn quarter_folds_are_a_second_fold_kind() {
    for n in ["layout-foldq-top.pub", "layout-foldq-top-land.pub", "layout-folda4q-top.pub"] {
        let l = layout_of(n);
        assert_eq!(l.fold, Some(Fold::Quarter), "{n}");
        assert_eq!(l.fit, SheetFit::Smaller, "{n}");
    }
}

#[kernpage_samples::test]
fn pages_bigger_than_the_paper_are_tiled() {
    for n in ["layout-banner-large.pub", "layout-banner-small.pub", "layout-poster-a0.pub", "layout-a3.pub", "layout-envelope-size10.pub"] {
        let l = layout_of(n);
        assert_eq!((l.fold, l.fit), (None, SheetFit::Larger), "{n}");
    }
}

#[kernpage_samples::test]
fn several_pages_per_sheet_keep_margins_and_gaps() {
    // 30 per page: left 13.536 pt, top 36 pt, gap 9 pt across, none down.
    let l = layout_of("layout-30-per-page.pub");
    assert_eq!(l.fit, SheetFit::Smaller);
    assert_eq!((l.margin_left, l.margin_top, l.gap_x, l.gap_y), (171_907, 457_200, 114_300, 0));
    assert_eq!((l.columns, l.rows), (3, 10));
    // Business cards: left 42.52 pt, top 28.35 pt, gap 28.35 pt across.
    let l = layout_of("layout-business-cards.pub");
    assert_eq!((l.margin_left, l.margin_top, l.gap_x, l.gap_y), (540_000, 360_000, 360_000, 0));
    assert_eq!((l.columns, l.rows), (2, 5));
    // The small envelope: 36 pt and 12.02394 pt both for the margins and for the gaps.
    let l = layout_of("layout-envelope-na.pub");
    assert_eq!((l.margin_left, l.margin_top, l.gap_x, l.gap_y), (457_200, 152_704, 457_200, 152_704));
    assert!(l.several_per_sheet());
    // A quarter-page card has two by two pages and no margins; an index card and a square have none.
    let l = layout_of("layout-quarter-letter.pub");
    assert_eq!((l.columns, l.rows, l.margin_left), (2, 2, 0));
    for n in ["layout-index-card.pub", "layout-square.pub", "layout-postcard.pub"] {
        assert!(!layout_of(n).several_per_sheet(), "{n}");
    }
    // Cards without a stored margin read as zero.
    let l = layout_of("layout-index-card.pub");
    assert_eq!((l.fit, l.margin_left, l.gap_x), (SheetFit::Smaller, 0, 0));
}
