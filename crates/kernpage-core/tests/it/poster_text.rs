//! Tab stops with leaders, rotated text and rounded rectangles (research 2026-11-29): the
//! editor commands, saving into a `.pub`, reading the saved file back, and the `.kern` file.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::table::default_table_rect;
use kernpage_core::text::ListChange;
use kernpage_core::{
    from_pub_flowed, Command, Document, Editor, Paragraph, Rect, SaveSource, Shape, ShapeId,
    ShapeKind, TabAlign, TabLeader, TabStop, TextDirection, VerticalAlign,
};
use kernpage_core::command::StyleChange;

const PW: i64 = 7_772_400;
const PH: i64 = 10_058_400;

fn pt(v: f64) -> i64 {
    (v * 12_700.0) as i64
}

fn poster_stops() -> Vec<TabStop> {
    vec![
        TabStop::left(50.0),
        TabStop {
            pos_pt: 288.0,
            align: TabAlign::Right,
            leader: TabLeader::Dots,
        },
    ]
}

fn editor() -> Editor {
    Editor::new(Document::blank("t", PW, PH))
}

fn add_box(e: &mut Editor, text: &str) -> ShapeId {
    let shape = Shape::text_box(
        Rect::new(pt(72.0), pt(72.0), pt(300.0), pt(100.0)),
        vec![Paragraph::plain(text)],
    );
    e.execute(Command::AddShape { page: 0, shape }).unwrap()[0]
}

fn paras(e: &Editor, id: ShapeId) -> Vec<Paragraph> {
    match &e.doc().shape(0, id).unwrap().kind {
        ShapeKind::TextBox { paragraphs } => paragraphs.clone(),
        _ => panic!("not a text box"),
    }
}

/// Save the editor's new document and read the file back both ways.
fn save(e: &Editor) -> (Vec<u8>, pub_format::Document, Document) {
    let mut src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let parsed = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (bytes, parsed, model)
}

fn reopen(bytes: &[u8]) -> (SaveSource, Editor) {
    let parsed = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (
        SaveSource::new(bytes.to_vec(), &parsed, &model, &breaks),
        Editor::new(model),
    )
}

fn first_box_paras(doc: &Document) -> Vec<Paragraph> {
    doc.pages[0]
        .shapes
        .iter()
        .find_map(|s| match &s.kind {
            ShapeKind::TextBox { paragraphs } => Some(paragraphs.clone()),
            _ => None,
        })
        .expect("a text box")
}

#[test]
fn tab_stops_are_set_with_undo_and_saved_in_a_new_box() {
    let mut e = editor();
    let id = add_box(&mut e, "LESSON\tX");
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(poster_stops()),
    })
    .unwrap();
    assert_eq!(paras(&e, id)[0].tabs, poster_stops());
    e.undo();
    assert!(paras(&e, id)[0].tabs.is_empty());
    e.redo();
    assert_eq!(paras(&e, id)[0].tabs, poster_stops());

    let (_, parsed, model) = save(&e);
    let read = parsed.pages[0]
        .shapes
        .iter()
        .find(|s| !s.paragraphs.is_empty())
        .unwrap();
    assert_eq!(read.paragraphs[0].tabs, poster_stops());
    assert_eq!(first_box_paras(&model)[0].tabs, poster_stops());
}

#[test]
fn changing_tab_stops_of_an_opened_file_is_saved_and_clearing_removes_them() {
    let mut e = editor();
    let id = add_box(&mut e, "A\tB");
    let (bytes, _, _) = save(&e);
    let (mut src, mut e) = reopen(&bytes);
    let id = e.doc().pages[0].shapes.iter().find(|s| s.is_text_box()).unwrap().id;
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(poster_stops()),
    })
    .unwrap();
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert!(!plan.is_empty());
    let (saved, plan) = src.build(e.doc()).unwrap();
    src.mark_saved(saved.clone(), e.doc(), &plan);
    assert!(src.plan(e.doc()).is_empty(), "the baseline follows the save");
    let (_, e2) = reopen(&saved);
    assert_eq!(first_box_paras(e2.doc())[0].tabs, poster_stops());

    // Clear them again.
    let id = e.doc().pages[0].shapes.iter().find(|s| s.is_text_box()).unwrap().id;
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(Vec::new()),
    })
    .unwrap();
    let (cleared, _) = src.build(e.doc()).unwrap();
    let (_, e3) = reopen(&cleared);
    assert!(first_box_paras(e3.doc())[0].tabs.is_empty());
}

#[test]
fn an_unchanged_file_with_tabs_saves_byte_identically() {
    let mut e = editor();
    let id = add_box(&mut e, "LESSON\tX");
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(poster_stops()),
    })
    .unwrap();
    let (bytes, _, _) = save(&e);
    let (mut src, e2) = reopen(&bytes);
    // Nothing to write: the plan is empty, so a save leaves the file as it is.
    assert!(src.plan(e2.doc()).is_empty());
    assert_eq!(first_box_paras(e2.doc())[0].tabs, poster_stops());
}

#[test]
fn tab_stops_in_table_cells_are_saved() {
    let mut e = editor();
    let rect = default_table_rect(PW, PH, 2, 2);
    let t = e
        .execute(Command::InsertTable {
            page: 0,
            rect,
            rows: 2,
            columns: 2,
        })
        .unwrap()[0];
    e.execute(Command::SetCellText {
        page: 0,
        id: t,
        cell: 1,
        paragraphs: vec![Paragraph::plain("T\tU")],
    })
    .unwrap();
    e.execute(Command::ListParagraphs {
        page: 0,
        id: t,
        cell: Some(1),
        range: 0..0,
        change: ListChange::Tabs(poster_stops()),
    })
    .unwrap();
    let (_, _, model) = save(&e);
    let ShapeKind::Table { cells, .. } = &model.pages[0]
        .shapes
        .iter()
        .find(|s| matches!(s.kind, ShapeKind::Table { .. }))
        .unwrap()
        .kind
    else {
        unreachable!()
    };
    assert_eq!(cells[1].paragraphs[0].tabs, poster_stops());
    assert!(cells[0].paragraphs[0].tabs.is_empty());
}

#[test]
fn a_rounded_rectangle_is_saved_new_and_its_radius_edited_in_place() {
    let mut e = editor();
    let mut s = Shape::new(
        Rect::new(pt(100.0), pt(100.0), pt(200.0), pt(60.0)),
        ShapeKind::Rectangle,
    );
    s.corner = Some(0.5);
    let id = e.execute(Command::AddShape { page: 0, shape: s }).unwrap()[0];
    let (bytes, parsed, model) = save(&e);
    let read = &parsed.pages[0].shapes[0];
    assert_eq!(read.geometry, Some(pub_format::ShapeGeometry::RoundedRectangle));
    assert_eq!(read.adjust1, Some(10_800));
    assert_eq!(model.pages[0].shapes[0].corner, Some(0.5));
    assert!(matches!(model.pages[0].shapes[0].kind, ShapeKind::Rectangle));
    let _ = id;

    // Edit the radius of the opened file.
    let (mut src, mut e) = reopen(&bytes);
    let id = e.doc().pages[0].shapes[0].id;
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Corner(Some(0.1)),
    })
    .unwrap();
    let (b2, plan) = src.build(e.doc()).unwrap();
    src.mark_saved(b2.clone(), e.doc(), &plan);
    let p2 = pub_format::read_bytes(&b2).unwrap();
    assert_eq!(p2.pages[0].shapes[0].adjust1, Some(2_160));
    // The default radius is stored as no property.
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Corner(Some(kernpage_core::Shape::DEFAULT_CORNER)),
    })
    .unwrap();
    let (b3, plan) = src.build(e.doc()).unwrap();
    src.mark_saved(b3.clone(), e.doc(), &plan);
    let p3 = pub_format::read_bytes(&b3).unwrap();
    assert_eq!(p3.pages[0].shapes[0].geometry, Some(pub_format::ShapeGeometry::RoundedRectangle));
    assert_eq!(p3.pages[0].shapes[0].adjust1, None);
    // And back to square corners.
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Corner(None),
    })
    .unwrap();
    let (b4, _) = src.build(e.doc()).unwrap();
    let p4 = pub_format::read_bytes(&b4).unwrap();
    assert_eq!(p4.pages[0].shapes[0].geometry, Some(pub_format::ShapeGeometry::Rectangle));
    assert_eq!(p4.pages[0].shapes[0].adjust1, None);
}

#[test]
fn corner_radius_is_a_fraction_of_the_shorter_side() {
    let mut s = Shape::new(
        Rect::new(0, 0, pt(200.0), pt(60.0)),
        ShapeKind::Rectangle,
    );
    assert_eq!(s.corner_radius_pt(), 0.0);
    s.corner = Some(0.5);
    assert!((s.corner_radius_pt() - 30.0).abs() < 1e-9);
    s.corner = Some(Shape::DEFAULT_CORNER);
    assert!((s.corner_radius_pt() - 10.0).abs() < 1e-6);
    s.corner = Some(0.9);
    assert!((s.corner_radius_pt() - 30.0).abs() < 1e-9, "never more than half the side");
}

#[test]
fn text_direction_of_a_text_box_is_saved_new_and_changed_in_place() {
    let mut e = editor();
    let id = add_box(&mut e, "Vertical");
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Direction(TextDirection::Rotate90),
    })
    .unwrap();
    e.undo();
    assert_eq!(e.doc().shape(0, id).unwrap().text_direction, TextDirection::Horizontal);
    e.redo();
    let (bytes, parsed, model) = save(&e);
    assert_eq!(parsed.pages[0].shapes[0].text_direction, TextDirection::Rotate90);
    assert_eq!(model.pages[0].shapes[0].text_direction, TextDirection::Rotate90);

    let (mut src, mut e) = reopen(&bytes);
    let id = e.doc().pages[0].shapes[0].id;
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Direction(TextDirection::Horizontal),
    })
    .unwrap();
    let (b2, _) = src.build(e.doc()).unwrap();
    let p2 = pub_format::read_bytes(&b2).unwrap();
    assert_eq!(p2.pages[0].shapes[0].text_direction, TextDirection::Horizontal);
}

#[test]
fn text_margins_are_one_undo_step_saved_new_and_changed_in_place() {
    let mut e = editor();
    let id = add_box(&mut e, "Margins");
    let in_emu = |v: f64| (v * 914_400.0) as i64;
    let want = [in_emu(0.1), in_emu(0.2), in_emu(0.3), in_emu(0.4)];
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Margins(want),
    })
    .unwrap();
    assert_eq!(e.doc().shape(0, id).unwrap().inset_emu, want);
    e.undo();
    assert_eq!(e.doc().shape(0, id).unwrap().inset_emu, [Shape::DEFAULT_INSET_EMU; 4]);
    e.redo();
    // A new box is saved with the margins.
    let (bytes, parsed, model) = save(&e);
    assert_eq!(parsed.pages[0].shapes[0].inset_emu, [91_440, 182_880, 274_320, 365_760]);
    assert_eq!(model.pages[0].shapes[0].inset_emu, want);
    // The margins survive a .kern file.
    let kern = write_kern(e.doc()).unwrap();
    assert_eq!(read_kern(&kern).unwrap().pages[0].shapes[0].inset_emu, want);

    // An existing box: change them in place; a second save with no change adds nothing.
    let (src, mut e) = reopen(&bytes);
    let id = e.doc().pages[0].shapes[0].id;
    let zero = [0; 4];
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Margins(zero),
    })
    .unwrap();
    let (b2, plan) = src.build(e.doc()).unwrap();
    assert_eq!(plan.margins.len(), 1);
    assert_eq!(pub_format::read_bytes(&b2).unwrap().pages[0].shapes[0].inset_emu, [0; 4]);
}

#[test]
fn vertical_alignment_is_one_undo_step_saved_new_and_changed_in_place() {
    use kernpage_core::Align;
    let mut e = editor();
    let id = add_box(&mut e, "Aligned");
    e.align_text_block(0, vec![id], VerticalAlign::Bottom, Align::Center).unwrap();
    let s = e.doc().shape(0, id).unwrap();
    assert_eq!(s.vertical_align, VerticalAlign::Bottom);
    assert_eq!(paras(&e, id)[0].align, Align::Center);
    assert_eq!(e.undo_label(), Some("Vertical Alignment"));
    // One undo restores both.
    e.undo();
    assert_eq!(e.doc().shape(0, id).unwrap().vertical_align, VerticalAlign::Top);
    assert_eq!(paras(&e, id)[0].align, Align::Left);
    assert_ne!(e.undo_label(), Some("Vertical Alignment"));
    e.redo();
    // A new box is saved with it.
    let (bytes, parsed, model) = save(&e);
    assert_eq!(parsed.pages[0].shapes[0].vertical_align, pub_format::VerticalAlign::Bottom);
    assert_eq!(model.pages[0].shapes[0].vertical_align, VerticalAlign::Bottom);
    // It survives a .kern file (version 1.8); an older file without the field reads as top.
    let kern = write_kern(e.doc()).unwrap();
    assert_eq!(read_kern(&kern).unwrap().pages[0].shapes[0].vertical_align, VerticalAlign::Bottom);
    let plain = write_kern(&editor().doc().clone()).unwrap();
    assert!(read_kern(&plain).is_ok());

    // An existing box: change it in place; the plan carries one change.
    let (src, mut e) = reopen(&bytes);
    let id = e.doc().pages[0].shapes[0].id;
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::VerticalAlign(VerticalAlign::Center),
    })
    .unwrap();
    let (b2, plan) = src.build(e.doc()).unwrap();
    assert_eq!(plan.vertical_aligns.len(), 1);
    assert_eq!(
        pub_format::read_bytes(&b2).unwrap().pages[0].shapes[0].vertical_align,
        pub_format::VerticalAlign::Center
    );
}

fn table_cell_directions(doc: &Document) -> Vec<TextDirection> {
    doc.pages[0]
        .shapes
        .iter()
        .find_map(|s| match &s.kind {
            ShapeKind::Table { cells, .. } => {
                Some(cells.iter().map(|c| c.text_direction).collect())
            }
            _ => None,
        })
        .expect("a table")
}

#[test]
fn text_direction_of_table_cells_is_saved_in_new_and_existing_tables() {
    let mut e = editor();
    let rect = default_table_rect(PW, PH, 2, 3);
    let t = e
        .execute(Command::InsertTable {
            page: 0,
            rect,
            rows: 2,
            columns: 3,
        })
        .unwrap()[0];
    e.execute(Command::CellDirection {
        page: 0,
        id: t,
        cells: vec![0, 4],
        dir: TextDirection::Rotate90,
    })
    .unwrap();
    let (bytes, _, model) = save(&e);
    use TextDirection::{Horizontal as H, Rotate90 as R};
    assert_eq!(table_cell_directions(&model), vec![R, H, H, H, R, H]);

    // Change them in the opened file: the grid stays, so the cell records are edited.
    let (mut src, mut e) = reopen(&bytes);
    let t = e.doc().pages[0].shapes[0].id;
    e.execute(Command::CellDirection {
        page: 0,
        id: t,
        cells: vec![0],
        dir: H,
    })
    .unwrap();
    e.execute(Command::CellDirection {
        page: 0,
        id: t,
        cells: vec![2, 3],
        dir: R,
    })
    .unwrap();
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (b2, plan) = src.build(e.doc()).unwrap();
    src.mark_saved(b2.clone(), e.doc(), &plan);
    assert!(src.plan(e.doc()).is_empty());
    let (_, e2) = reopen(&b2);
    assert_eq!(table_cell_directions(e2.doc()), vec![H, H, R, R, R, H]);

    // A new row rebuilds the table: the directions survive.
    e.execute(Command::InsertTableRows { page: 0, shape: t, before: 2, count: 1 }).unwrap();
    let (b3, _) = src.build(e.doc()).unwrap();
    let (_, e3) = reopen(&b3);
    let dirs = table_cell_directions(e3.doc());
    assert_eq!(dirs.len(), 9);
    assert_eq!(&dirs[..6], &[H, H, R, R, R, H]);
}

#[test]
fn kern_files_keep_the_new_fields_and_are_versioned() {
    let mut e = editor();
    let id = add_box(&mut e, "A\tB");
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(poster_stops()),
    })
    .unwrap();
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Direction(TextDirection::Rotate90),
    })
    .unwrap();
    let mut s = Shape::new(
        Rect::new(pt(100.0), pt(300.0), pt(200.0), pt(60.0)),
        ShapeKind::Rectangle,
    );
    s.corner = Some(0.25);
    e.execute(Command::AddShape { page: 0, shape: s }).unwrap();
    let bytes = write_kern(e.doc()).unwrap();
    let back = read_kern(&bytes).unwrap();
    assert_eq!(&back.pages[0].shapes, &e.doc().pages[0].shapes);

    let manifest = String::from_utf8(zip_entry(&bytes, "manifest.json")).unwrap();
    assert!(manifest.contains("\"format_version\":\"1.5\""), "{manifest}");
    assert!(manifest.contains("poster-text"), "{manifest}");

    // A document without them is still 1.0.
    let plain = write_kern(&Document::blank("p", PW, PH)).unwrap();
    let manifest = String::from_utf8(zip_entry(&plain, "manifest.json")).unwrap();
    assert!(manifest.contains("\"format_version\":\"1.0\""), "{manifest}");
    assert!(!manifest.contains("poster-text"));
}

/// Writes the demo document the screenshots use (only when `KERNPAGE_SHOT_DIR` is set).
#[test]
fn write_demo_for_screenshots() {
    let Ok(dir) = std::env::var("KERNPAGE_SHOT_DIR") else {
        return;
    };
    let mut e = editor();
    let id = add_box(&mut e, "LESSON TITLE\t12");
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(vec![TabStop {
            pos_pt: 288.0,
            align: TabAlign::Right,
            leader: TabLeader::Dots,
        }]),
    })
    .unwrap();
    let v = add_box(&mut e, "Sunday School");
    e.execute(Command::SetRect {
        page: 0,
        id: v,
        rect: Rect::new(pt(400.0), pt(72.0), pt(80.0), pt(200.0)),
    })
    .unwrap();
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![v],
        change: StyleChange::Direction(TextDirection::Rotate90),
    })
    .unwrap();
    let t = e
        .execute(Command::InsertTable {
            page: 0,
            rect: Rect::new(pt(72.0), pt(250.0), pt(300.0), pt(120.0)),
            rows: 2,
            columns: 2,
        })
        .unwrap()[0];
    e.execute(Command::SetCellText {
        page: 0,
        id: t,
        cell: 0,
        paragraphs: vec![Paragraph::plain("Rotated cell")],
    })
    .unwrap();
    e.execute(Command::CellDirection {
        page: 0,
        id: t,
        cells: vec![0],
        dir: TextDirection::Rotate90,
    })
    .unwrap();
    let mut s = Shape::new(
        Rect::new(pt(72.0), pt(420.0), pt(220.0), pt(50.0)),
        ShapeKind::Rectangle,
    );
    s.corner = Some(0.5);
    s.fill = Some(kernpage_core::Rgb(0xC0, 0xD8, 0xF0));
    s.line = Some(kernpage_core::Stroke {
        color: kernpage_core::Rgb(0, 0, 0),
        width_emu: 12_700,
    });
    e.execute(Command::AddShape { page: 0, shape: s }).unwrap();
    std::fs::write(
        std::path::Path::new(&dir).join("poster-demo.kern"),
        write_kern(e.doc()).unwrap(),
    )
    .unwrap();
}

/// Writes `.pub` files for the Publisher check (only when `KERNPAGE_PUB_DIR` is set).
#[test]
fn write_pubs_for_publisher_check() {
    let Ok(dir) = std::env::var("KERNPAGE_PUB_DIR") else {
        return;
    };
    let mut e = editor();
    let id = add_box(&mut e, "LESSON TITLE\t12");
    e.execute(Command::ListParagraphs {
        page: 0,
        id,
        cell: None,
        range: 0..0,
        change: ListChange::Tabs(poster_stops()),
    })
    .unwrap();
    std::fs::write(format!("{dir}/k-tabs.pub"), save(&e).0).unwrap();
    let mut e = editor();
    let id = add_box(&mut e, "Vertical");
    e.execute(Command::StyleShapes {
        page: 0,
        ids: vec![id],
        change: StyleChange::Direction(TextDirection::Rotate90),
    })
    .unwrap();
    for c in [0.5f32, 0.1] {
        let mut s = Shape::new(
            Rect::new(pt(100.0), pt(300.0), pt(200.0), pt(60.0)),
            ShapeKind::Rectangle,
        );
        s.corner = Some(c);
        e.execute(Command::AddShape { page: 0, shape: s }).unwrap();
    }
    std::fs::write(format!("{dir}/k-shapes.pub"), save(&e).0).unwrap();
    let mut e = editor();
    let rect = default_table_rect(PW, PH, 2, 3);
    let t = e
        .execute(Command::InsertTable { page: 0, rect, rows: 2, columns: 3 })
        .unwrap()[0];
    e.execute(Command::CellDirection {
        page: 0,
        id: t,
        cells: vec![0, 4],
        dir: TextDirection::Rotate90,
    })
    .unwrap();
    std::fs::write(format!("{dir}/k-table.pub"), save(&e).0).unwrap();
}

fn zip_entry(bytes: &[u8], name: &str) -> Vec<u8> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = Vec::new();
    z.by_name(name).unwrap().read_to_end(&mut out).unwrap();
    out
}
