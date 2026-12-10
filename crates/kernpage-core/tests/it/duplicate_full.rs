//! Duplicating a page with a group, a table or a linked chain (spec 4ZD): the editor's copy,
//! the saved file, and a later edit of the copy that leaves the original alone.

use kernpage_core::{
    from_pub_flowed, Command, Document, Editor, PageOp, Paragraph, SaveSource, ShapeId, ShapeKind,
};

fn sample(name: &str) -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/gen");
    std::fs::read(kernpage_samples::resolve(p.join(name))).unwrap()
}

fn open(bytes: &[u8]) -> (SaveSource, Editor) {
    let src = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    (SaveSource::new(bytes.to_vec(), &src, &model, &breaks), Editor::new(model))
}

fn save(source: &mut SaveSource, doc: &Document) -> Vec<u8> {
    let (out, plan) = source.build(doc).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    source.mark_saved(out.clone(), doc, &plan);
    out
}

fn paragraphs(doc: &Document, page: usize, id: ShapeId) -> Vec<Paragraph> {
    let ShapeKind::TextBox { paragraphs } = &doc.shape(page, id).unwrap().kind else {
        panic!("not a text box")
    };
    paragraphs.clone()
}

/// The text of every shape of every page of a saved file, with the story number classes.
fn file_view(bytes: &[u8]) -> Vec<Vec<(u16, String)>> {
    pub_format::read_bytes(bytes)
        .unwrap()
        .pages
        .iter()
        .map(|p| p.shapes.iter().map(|s| (s.kind, s.text.clone().unwrap_or_default())).collect())
        .collect()
}

fn story_of_page(bytes: &[u8], page: usize) -> Vec<Option<u32>> {
    pub_format::read_bytes(bytes).unwrap().pages[page]
        .shapes
        .iter()
        .map(|s| s.chain_story.or(s.story))
        .collect()
}

fn text_ids(doc: &Document, page: usize) -> Vec<ShapeId> {
    doc.pages[page].shapes.iter().filter(|s| s.is_text_box()).map(|s| s.id).collect()
}

fn duplicate_and_save(name: &str) -> (SaveSource, Editor, Vec<u8>, Vec<u8>) {
    let bytes = sample(name);
    let (mut source, mut ed) = open(&bytes);
    ed.execute(Command::DuplicatePage { page: 0 }).unwrap();
    let (_, plan) = source.build(ed.doc()).unwrap();
    assert_eq!(plan.page_ops, vec![PageOp::Duplicate { index: 0 }], "{name}");
    assert!(plan.unsupported.is_empty(), "{name}: {:?}", plan.unsupported);
    let out = save(&mut source, ed.doc());
    // Saved: nothing more to write, and the file's reading is the editor's (two equal pages).
    assert!(source.plan(ed.doc()).is_empty(), "{name}");
    let v = file_view(&out);
    assert_eq!(v.len(), 2, "{name}");
    assert_eq!(v[0], v[1], "{name}: the copy reads like the source");
    (source, ed, bytes, out)
}

#[kernpage_samples::test]
fn a_page_with_a_group_is_duplicated_saved_and_edited_apart() {
    let (mut source, mut ed, _, out) = duplicate_and_save("dup-group-src.pub");
    let doc = pub_format::read_bytes(&out).unwrap();
    assert_eq!(doc.pages[1].shapes.iter().filter(|s| s.group.is_some()).count(), 2, "two members");
    // The copy's members point at the copy's group, not at the original's.
    let g0: Vec<_> = doc.pages[0].shapes.iter().filter_map(|s| s.group).collect();
    let g1: Vec<_> = doc.pages[1].shapes.iter().filter_map(|s| s.group).collect();
    assert!(g0.iter().all(|g| !g1.contains(g)));
    // Editing the grouped text box of the copy changes the copy only.
    let id = ed.doc().pages[1]
        .shapes
        .iter()
        .find(|s| s.is_text_box() && s.group.is_some())
        .unwrap()
        .id;
    let mut p = paragraphs(ed.doc(), 1, id);
    p[0].runs[0].text = "Edited on the copy\r".to_string();
    ed.execute(Command::SetText { page: 1, id, paragraphs: p }).unwrap();
    let out2 = save(&mut source, ed.doc());
    let v = file_view(&out2);
    assert_eq!(v[0], file_view(&out)[0], "page 1 unchanged");
    assert!(v[1].iter().any(|t| t.1.starts_with("Edited on the copy")), "{v:?}");
    assert!(source.plan(ed.doc()).is_empty());
}

#[kernpage_samples::test]
fn a_page_with_a_table_is_duplicated_and_saved() {
    let (source, ed, _, out) = duplicate_and_save("dup-table-src.pub");
    let doc = pub_format::read_bytes(&out).unwrap();
    let cells = |p: usize| doc.pages[p].shapes.iter().find_map(|s| s.table.as_ref().map(|t| t.cells.clone()));
    assert_eq!(cells(0), cells(1));
    assert_eq!(cells(1).unwrap(), ["c11", "c12", "c21", "c22"]);
    assert_ne!(story_of_page(&out, 0), story_of_page(&out, 1), "the table has its own story");
    // The editor still has both tables (and reopening the saved file gives the same page count).
    assert!(ed.doc().pages[1].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Table { .. })));
    assert!(source.plan(ed.doc()).is_empty());
}

#[kernpage_samples::test]
fn a_chain_that_is_whole_on_the_page_is_copied_as_a_new_chain() {
    let bytes = sample("dup-linked2-src.pub");
    let (mut source, mut ed) = open(&bytes);
    let before = ed.doc().stories.clone();
    assert_eq!(before.len(), 1);
    ed.execute(Command::DuplicatePage { page: 0 }).unwrap();
    // The editor: a second chain of the three copies, with the original's text.
    assert_eq!(ed.doc().stories.len(), 2);
    assert_eq!(ed.doc().stories[0], before[0], "the original chain is untouched");
    let copy = ed.doc().stories[1].clone();
    assert_eq!(copy.frames.len(), 3);
    assert!(copy.frames.iter().all(|f| !before[0].frames.contains(f)));
    assert_eq!(copy.paragraphs, before[0].paragraphs, "the copy keeps the text");
    assert!(ed.doc().story_caches_consistent());
    for (a, b) in before[0].frames.iter().zip(&copy.frames) {
        assert_eq!(paragraphs(ed.doc(), 0, *a), paragraphs(ed.doc(), 1, *b));
    }
    // Saving writes a page duplicate (no unsupported note) whose chain is a new story.
    let (_, plan) = source.build(ed.doc()).unwrap();
    assert_eq!(plan.page_ops, vec![PageOp::Duplicate { index: 0 }]);
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let out = save(&mut source, ed.doc());
    let (s0, s1) = (story_of_page(&out, 0), story_of_page(&out, 1));
    assert_eq!(s0[0], s0[1]);
    assert_eq!(s1[0], s1[1]);
    assert_ne!(s0[0], s1[0], "the copy is not linked to the original");
    let v = file_view(&out);
    assert_eq!(v[0], v[1]);
    assert!(source.plan(ed.doc()).is_empty());
    // Editing the copy's first frame changes the copy's story only: in the editor ...
    let ids = text_ids(ed.doc(), 1);
    let id = copy.frames[0];
    assert!(ids.contains(&id));
    let mut p = paragraphs(ed.doc(), 1, id);
    p[0].runs[0].text = format!("COPY {}", p[0].runs[0].text);
    ed.execute(Command::SetText { page: 1, id, paragraphs: p }).unwrap();
    assert_eq!(ed.doc().stories[0], before[0], "the original story did not change");
    assert!(ed.doc().stories[1].paragraphs[0].text().starts_with("COPY "));
    for f in &before[0].frames {
        assert!(!paragraphs(ed.doc(), 0, *f)[0].text().contains("COPY"));
    }
    // ... and in the saved file.
    let out2 = save(&mut source, ed.doc());
    let v2 = file_view(&out2);
    assert_eq!(v2[0], v[0], "page 1 of the file is unchanged");
    assert!(v2[1][0].1.starts_with("COPY "), "{:?}", v2[1][0]);
    assert!(source.plan(ed.doc()).is_empty());
    // The file reopens as the same two chains.
    let (_, again) = open(&out2);
    assert_eq!(again.doc().stories.len(), 2);
    assert_eq!(again.doc().stories[0].paragraphs, before[0].paragraphs);
    assert!(again.doc().stories[1].paragraphs[0].text().starts_with("COPY "));
}

#[kernpage_samples::test]
fn a_chain_that_runs_on_to_another_page_is_copied_empty_in_the_editor_and_not_saved() {
    let bytes = sample("dup-linked-part-src.pub");
    let (source, mut ed) = open(&bytes);
    ed.execute(Command::DuplicatePage { page: 0 }).unwrap();
    // Publisher: the copies are an empty chain of their own, not linked to the original.
    let st = &ed.doc().stories;
    assert_eq!(st.len(), 2);
    assert_eq!(st[1].frames.len(), 2);
    assert!(st[1].paragraphs.iter().all(|p| p.text().is_empty()));
    let plan = source.plan(ed.doc());
    assert!(!plan.unsupported.is_empty());
    assert!(plan.page_ops.is_empty());
}
