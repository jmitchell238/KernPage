//! Publication layout (spec 4ZB): reading it from Publisher's files, the undoable command,
//! saving into a `.pub` and the `.kern` file.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{from_pub_flowed, Command, CommandError, Document, Editor, Margins, SaveSource};
use pub_format::{Fold, SheetFit, SheetLayout};

fn sample(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("gen/{name}.pub"))
}

fn open(bytes: &[u8]) -> (SaveSource, Editor) {
    let src = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    (SaveSource::new(bytes.to_vec(), &src, &model, &breaks), Editor::new(model))
}

fn multiple(left: u32, top: u32, gx: u32, gy: u32) -> SheetLayout {
    SheetLayout { fit: SheetFit::Smaller, margin_left: left, margin_top: top, gap_x: gx, gap_y: gy, columns: 3, rows: 10, ..Default::default() }
}

/// As [`multiple`] on a page that fits the paper (the fit follows the page size, not the layout).
fn multiple_same_fit(left: u32, top: u32, gx: u32, gy: u32) -> SheetLayout {
    SheetLayout { fit: SheetFit::Same, ..multiple(left, top, gx, gy) }
}

#[kernpage_samples::test]
fn an_opened_file_carries_its_layout() {
    let (_, e) = open(&sample("layout-business-cards"));
    assert_eq!(e.doc().sheet_layout, SheetLayout { columns: 2, rows: 5, ..multiple(540_000, 360_000, 360_000, 0) });
    let (_, e) = open(&sample("layout-booklet-letter"));
    assert_eq!(e.doc().sheet_layout.fold, Some(Fold::Side));
}

#[kernpage_samples::test]
fn changing_the_gaps_is_one_undo_step_and_saves_like_publisher() {
    let theirs = sample("layout-30-per-page");
    let (source, mut e) = open(&theirs);
    let was = e.doc().sheet_layout;
    // Start from other values, then set Publisher's back: the saved file reads the same.
    e.execute(Command::SetSheetLayout { layout: multiple(1, 2, 3, 4) }).unwrap();
    assert_eq!(e.undo_label(), Some("Layout Type"));
    assert_eq!(e.doc().sheet_layout, multiple(1, 2, 3, 4));
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert_eq!(pub_format::read_bytes(&out).unwrap().sheet_layout, multiple(1, 2, 3, 4));
    e.undo();
    assert_eq!(e.doc().sheet_layout, was);
    e.redo();
    assert_eq!(e.doc().sheet_layout, multiple(1, 2, 3, 4));
    // The saved file opens again with the layout.
    let (_, e2) = open(&out);
    assert_eq!(e2.doc().sheet_layout, multiple(1, 2, 3, 4));
}

#[kernpage_samples::test]
fn a_plain_file_gets_several_pages_per_sheet_with_the_page_setup_step() {
    let bytes = sample("page-base");
    let (source, mut e) = open(&bytes);
    let p = e.doc().pages[0].clone();
    let layout = multiple_same_fit(540_000, 360_000, 360_000, 0);
    e.execute(Command::SetPageSetup {
        width_emu: p.width_emu,
        height_emu: p.height_emu,
        margins: p.margins_emu,
        sheet: Some(layout),
    })
    .unwrap();
    assert_eq!(e.doc().sheet_layout, layout);
    e.undo();
    assert_eq!(e.doc().sheet_layout, SheetLayout::default());
    e.redo();
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert_eq!(pub_format::read_bytes(&out).unwrap().sheet_layout, layout);
    // Going back to one page per sheet removes the items again.
    let (source2, mut e2) = open(&out);
    e2.execute(Command::SetSheetLayout { layout: SheetLayout::default() }).unwrap();
    let (out2, _) = source2.build(e2.doc()).unwrap();
    assert_eq!(pub_format::read_bytes(&out2).unwrap().sheet_layout, SheetLayout::default());
}

#[kernpage_samples::test]
fn a_fold_cannot_be_changed_or_dropped() {
    let (_, mut e) = open(&sample("layout-foldq-top"));
    assert_eq!(e.doc().sheet_layout.fold, Some(Fold::Quarter));
    let flat = SheetLayout { fold: None, ..e.doc().sheet_layout };
    assert_eq!(e.execute(Command::SetSheetLayout { layout: flat }), Err(CommandError::BadSheetLayout));
    let side = SheetLayout { fold: Some(Fold::Side), ..e.doc().sheet_layout };
    assert_eq!(e.execute(Command::SetSheetLayout { layout: side }), Err(CommandError::BadSheetLayout));
    // The fit follows the page size: a banner stays a banner whatever the layout asks.
    let (_, mut e) = open(&sample("layout-banner-large"));
    assert_eq!(e.doc().sheet_layout.fit, SheetFit::Larger);
    assert_eq!(e.execute(Command::SetSheetLayout { layout: multiple(1, 1, 1, 1) }), Err(CommandError::BadSheetLayout));
    // Nothing changed and nothing to undo.
    assert_eq!(e.doc().sheet_layout.fit, SheetFit::Larger);
}

#[test]
fn kern_keeps_the_layout_and_is_1_13_only_with_one() {
    let mut e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    let plain = write_kern(e.doc()).unwrap();
    assert!(!String::from_utf8_lossy(&manifest(&plain)).contains("sheet-layout"));
    e.execute(Command::SetPageSetup {
        width_emu: 3_060_000,
        height_emu: 1_980_000,
        margins: Margins::all(0),
        sheet: Some(multiple_same_fit(540_000, 360_000, 360_000, 0)),
    })
    .unwrap();
    let bytes = write_kern(e.doc()).unwrap();
    assert_eq!(read_kern(&bytes).unwrap().sheet_layout, e.doc().sheet_layout);
    let m = String::from_utf8_lossy(&manifest(&bytes)).into_owned();
    assert!(m.contains("\"format_version\":\"1.14\"") && m.contains("\"sheet-layout\""), "{m}");
}

fn manifest(bytes: &[u8]) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut z.by_name("manifest.json").unwrap(), &mut out).unwrap();
    out
}

#[kernpage_samples::test]
#[ignore = "writes files for Publisher to open"]
fn write_publisher_check_files() {
    let out = std::env::var("LAYOUT_OUT_DIR").expect("set LAYOUT_OUT_DIR");
    std::fs::create_dir_all(&out).unwrap();
    // The 30-per-page page of Publisher's own file with other margins and gaps, and a plain
    // page given Publisher's business-card spacing.
    let (source, mut e) = open(&sample("layout-30-per-page"));
    e.execute(Command::SetSheetLayout { layout: multiple(228_600, 457_200, 127_000, 25_400) }).unwrap();
    std::fs::write(std::path::Path::new(&out).join("ours-30-per-page-changed.pub"), source.build(e.doc()).unwrap().0).unwrap();
    let (source, mut e) = open(&sample("page-base"));
    e.execute(Command::SetPageSetup {
        width_emu: 3_060_000,
        height_emu: 1_980_000,
        margins: Margins::all(0),
        sheet: Some(SheetLayout { columns: 2, rows: 5, ..multiple_same_fit(540_000, 360_000, 360_000, 0) }),
    })
    .unwrap();
    std::fs::write(std::path::Path::new(&out).join("ours-plain-to-cards.pub"), source.build(e.doc()).unwrap().0).unwrap();
}

/// Publisher's stored columns and rows for every several-per-sheet sample come back from the
/// layout grid rule; the fitting rule alone matches only some of them (business cards differ).
#[kernpage_samples::test]
fn the_grid_equals_the_one_publisher_stored_for_every_sample() {
    use kernpage_core::imposition::{layout_grid, sheet_grid, Spacing};
    let mut fitted = Vec::new();
    for name in ["layout-30-per-page", "layout-business-cards", "layout-envelope-na", "layout-quarter-letter", "layout-set-margins"] {
        let src = pub_format::read_bytes(&sample(name)).unwrap();
        let l = src.sheet_layout;
        assert!(l.several_per_sheet(), "{name}");
        let page = (f64::from(src.page_width_emu) / 12_700.0, f64::from(src.page_height_emu) / 12_700.0);
        let pt = |v: u32| f64::from(v) / 12_700.0;
        let sp = Spacing { margin_x: pt(l.margin_left), margin_y: pt(l.margin_top), gap_x: pt(l.gap_x), gap_y: pt(l.gap_y) };
        let stored = (l.columns as usize, l.rows as usize);
        assert_eq!(layout_grid((l.columns, l.rows), true, (612.0, 792.0), page, sp), stored, "{name}");
        let (_, c, r) = sheet_grid((612.0, 792.0), page, sp);
        if (c, r) == stored {
            fitted.push(name);
        }
    }
    // The fitting rule gives Publisher's numbers for these; business cards (2 x 5) it does not.
    assert_eq!(fitted, ["layout-30-per-page", "layout-envelope-na", "layout-quarter-letter", "layout-set-margins"]);
}
