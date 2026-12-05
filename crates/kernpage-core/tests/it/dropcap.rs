//! Drop caps (spec 4W): the editor commands (one undo step), saving into a `.pub` (new and
//! existing boxes) and the `.kern` file.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::text::ListChange;
use kernpage_core::{
    from_pub_flowed, Command, Document, Editor, Paragraph, Rect, SaveSource, Shape, ShapeId, ShapeKind,
};
use pub_format::{Color, DropCap};

fn pt(v: f64) -> i64 {
    (v * 12_700.0) as i64
}

fn editor() -> Editor {
    Editor::new(Document::blank("t", 7_772_400, 10_058_400))
}

fn add_box(e: &mut Editor, text: &str) -> ShapeId {
    let shape = Shape::text_box(
        Rect::new(pt(72.0), pt(72.0), pt(300.0), pt(100.0)),
        vec![Paragraph::plain(text)],
    );
    e.execute(Command::AddShape { page: 0, shape }).unwrap()[0]
}

fn caps(doc: &Document) -> Vec<Option<DropCap>> {
    doc.pages[0]
        .shapes
        .iter()
        .flat_map(|s| match &s.kind {
            ShapeKind::TextBox { paragraphs } => paragraphs.iter().map(|p| p.drop_cap.clone()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn reopen(bytes: &[u8]) -> (SaveSource, Editor) {
    let parsed = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (SaveSource::new(bytes.to_vec(), &parsed, &model, &breaks), Editor::new(model))
}

fn fancy() -> DropCap {
    DropCap {
        lines: 4,
        raised: 1,
        letters: 2,
        font: Some("Georgia".into()),
        bold: true,
        italic: true,
        color: Some(Color::Rgb(192, 0, 0)),
    }
}

#[test]
fn one_undo_step_for_the_boxes_and_a_caret_paragraph() {
    let mut e = editor();
    let a = add_box(&mut e, "First box");
    let b = add_box(&mut e, "Second box");
    e.execute(Command::DropCapShapes { page: 0, ids: vec![a, b], drop_cap: Some(DropCap::dropped(3)) }).unwrap();
    assert_eq!(caps(e.doc()), vec![Some(DropCap::dropped(3)); 2]);
    assert_eq!(e.undo_label(), Some("Drop Cap"));
    e.undo();
    assert_eq!(caps(e.doc()), vec![None, None]);
    e.redo();
    e.execute(Command::DropCapShapes { page: 0, ids: vec![a, b], drop_cap: None }).unwrap();
    assert_eq!(caps(e.doc()), vec![None, None]);
    // A caret in the text of one box.
    e.execute(Command::ListParagraphs { page: 0, id: a, cell: None, range: 2..2, change: ListChange::DropCap(Some(fancy())) })
        .unwrap();
    assert_eq!(caps(e.doc()), vec![Some(fancy()), None]);
    assert_eq!(e.undo_label(), Some("Drop Cap"));
    // Numbers outside what the dialog offers are brought inside.
    let wild = DropCap { lines: 99, raised: 99, letters: 0, ..DropCap::dropped(1) };
    e.execute(Command::DropCapShapes { page: 0, ids: vec![a], drop_cap: Some(wild) }).unwrap();
    let c = caps(e.doc())[0].clone().unwrap();
    assert_eq!((c.lines, c.raised, c.letters), (10, 9, 1));
}

#[test]
fn a_new_box_saves_with_its_drop_cap_and_kern_keeps_it() {
    let mut e = editor();
    let a = add_box(&mut e, "Once upon a time there was a long story, told over and over again.");
    e.execute(Command::DropCapShapes { page: 0, ids: vec![a], drop_cap: Some(fancy()) }).unwrap();
    let src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let parsed = pub_format::read_bytes(&bytes).unwrap();
    let p = &parsed.pages[0].shapes.iter().find(|s| s.story.is_some()).unwrap().paragraphs[0];
    assert_eq!(p.drop_cap, Some(fancy()));

    let kern = write_kern(e.doc()).unwrap();
    assert_eq!(caps(&read_kern(&kern).unwrap()), vec![Some(fancy())]);
    // A document without drop caps writes none, and an old file reads as none.
    let plain = write_kern(editor().doc()).unwrap();
    assert!(caps(&read_kern(&plain).unwrap()).is_empty());
}

#[kernpage_samples::test]
fn an_existing_paragraph_gets_and_loses_a_drop_cap_in_place() {
    let none = kernpage_samples::read("gen/dropcap-none.pub");
    let (src, mut e) = reopen(&none);
    assert_eq!(caps(e.doc()), vec![None]);
    let id = e.doc().pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::TextBox { .. })).unwrap().id;
    e.execute(Command::DropCapShapes { page: 0, ids: vec![id], drop_cap: Some(fancy()) }).unwrap();
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (_, e2) = reopen(&bytes);
    assert_eq!(caps(e2.doc()), vec![Some(fancy())]);

    // Remove it again from the file just written.
    let (src2, mut e2) = reopen(&bytes);
    let id = e2.doc().pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::TextBox { .. })).unwrap().id;
    e2.execute(Command::DropCapShapes { page: 0, ids: vec![id], drop_cap: None }).unwrap();
    let (bytes2, _) = src2.build(e2.doc()).unwrap();
    assert_eq!(caps(reopen(&bytes2).1.doc()), vec![None]);

    // Publisher's own 5-line file loses its cap too.
    let five = kernpage_samples::read("gen/dropcap-5lines.pub");
    let (src5, mut e5) = reopen(&five);
    assert_eq!(caps(e5.doc()), vec![Some(DropCap::dropped(5))]);
    let id = e5.doc().pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::TextBox { .. })).unwrap().id;
    e5.execute(Command::DropCapShapes { page: 0, ids: vec![id], drop_cap: None }).unwrap();
    let (b5, _) = src5.build(e5.doc()).unwrap();
    assert_eq!(caps(reopen(&b5).1.doc()), vec![None]);
}
