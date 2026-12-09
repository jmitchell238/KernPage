//! Ruler guides (spec 4T.12): the editor commands (one undo step each), saving into a `.pub` and
//! the `.kern` file.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{
    from_pub_flowed, master_surface, Command, CommandError, Document, Editor, GuideAxis, RulerGuide,
    SaveSource,
};
use GuideAxis::{Horizontal, Vertical};

const PT: i64 = 12_700;

fn editor() -> Editor {
    Editor::new(Document::blank("t", 7_772_400, 10_058_400))
}

fn g(axis: GuideAxis, pt: i64) -> RulerGuide {
    RulerGuide { axis, position_emu: pt * PT }
}

fn add(e: &mut Editor, page: usize, axis: GuideAxis, pt: i64) {
    e.execute(Command::AddRulerGuide { page, axis, position_emu: pt * PT }).unwrap();
}

fn reopen(bytes: &[u8]) -> (SaveSource, Editor) {
    let parsed = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (SaveSource::new(bytes.to_vec(), &parsed, &model, &breaks), Editor::new(model))
}

fn manifest(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut m = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut m).unwrap();
    m
}

#[test]
fn add_move_remove_are_single_undo_steps_and_keep_the_list_sorted() {
    let mut e = editor();
    add(&mut e, 0, Horizontal, 300);
    add(&mut e, 0, Vertical, 200);
    add(&mut e, 0, Vertical, 100);
    assert_eq!(e.undo_label(), Some("Add Ruler Guide"));
    assert_eq!(
        e.doc().pages[0].ruler_guides,
        vec![g(Vertical, 100), g(Vertical, 200), g(Horizontal, 300)]
    );
    // Move the first vertical guide past the second: the list is re-sorted.
    e.execute(Command::MoveRulerGuide { page: 0, index: 0, position_emu: 250 * PT }).unwrap();
    assert_eq!(e.undo_label(), Some("Move Ruler Guide"));
    assert_eq!(
        e.doc().pages[0].ruler_guides,
        vec![g(Vertical, 200), g(Vertical, 250), g(Horizontal, 300)]
    );
    e.execute(Command::RemoveRulerGuide { page: 0, index: 2 }).unwrap();
    assert_eq!(e.undo_label(), Some("Remove Ruler Guide"));
    assert_eq!(e.doc().pages[0].ruler_guides.len(), 2);
    e.undo();
    assert_eq!(e.doc().pages[0].ruler_guides.len(), 3);
    e.undo();
    assert_eq!(e.doc().pages[0].ruler_guides[0], g(Vertical, 100));
    e.redo();
    assert_eq!(e.doc().pages[0].ruler_guides[0], g(Vertical, 200));
    // Moving to where it already is makes no step.
    let revision = e.revision();
    e.execute(Command::MoveRulerGuide { page: 0, index: 0, position_emu: 200 * PT }).unwrap();
    assert_eq!(e.revision(), revision);
}

#[test]
fn guides_must_be_on_the_page_and_exist() {
    let mut e = editor();
    let w = 7_772_400;
    let h = 10_058_400;
    let bad = |e: &mut Editor, axis, pos| {
        e.execute(Command::AddRulerGuide { page: 0, axis, position_emu: pos })
    };
    assert!(matches!(bad(&mut e, Vertical, -1), Err(CommandError::BadGuidePosition)));
    assert!(matches!(bad(&mut e, Vertical, w + 1), Err(CommandError::BadGuidePosition)));
    assert!(matches!(bad(&mut e, Horizontal, h + 1), Err(CommandError::BadGuidePosition)));
    // The edges are allowed (Publisher accepts 0 and the page size).
    assert!(bad(&mut e, Vertical, w).is_ok());
    assert!(bad(&mut e, Horizontal, 0).is_ok());
    assert!(matches!(
        e.execute(Command::RemoveRulerGuide { page: 0, index: 5 }),
        Err(CommandError::NoSuchGuide(5))
    ));
    assert!(matches!(
        e.execute(Command::MoveRulerGuide { page: 0, index: 0, position_emu: -5 }),
        Err(CommandError::BadGuidePosition)
    ));
    assert!(matches!(
        e.execute(Command::AddRulerGuide { page: 9, axis: Vertical, position_emu: 0 }),
        Err(CommandError::NoSuchPage(9))
    ));
}

#[test]
fn master_guides_use_the_master_surface() {
    let mut e = editor();
    e.execute(Command::EnsureMaster).unwrap();
    add(&mut e, master_surface(0, false), Vertical, 72);
    assert_eq!(e.doc().masters[0].ruler_guides, vec![g(Vertical, 72)]);
    assert!(e.doc().pages[0].ruler_guides.is_empty());
    assert_eq!(e.doc().ruler_guides_of(master_surface(0, false)), Some(&[g(Vertical, 72)][..]));
    e.undo();
    assert!(e.doc().masters[0].ruler_guides.is_empty());
}

#[test]
fn a_new_page_starts_without_guides() {
    let mut e = editor();
    add(&mut e, 0, Vertical, 100);
    e.execute(Command::InsertPage { after: 0 }).unwrap();
    assert!(e.doc().pages[1].ruler_guides.is_empty());
    assert_eq!(e.doc().pages[0].ruler_guides.len(), 1);
}

#[test]
fn kern_file_round_trips_guides_and_is_1_13() {
    let mut e = editor();
    add(&mut e, 0, Vertical, 100);
    add(&mut e, 0, Horizontal, 50);
    e.execute(Command::EnsureMaster).unwrap();
    add(&mut e, master_surface(0, false), Horizontal, 20);
    let bytes = write_kern(e.doc()).unwrap();
    let m = manifest(&bytes);
    assert!(m.contains("\"format_version\":\"1.13\"") && m.contains("\"ruler-guides\""), "{m}");
    let back = read_kern(&bytes).unwrap();
    assert_eq!(back.pages[0].ruler_guides, e.doc().pages[0].ruler_guides);
    assert_eq!(back.masters[0].ruler_guides, vec![g(Horizontal, 20)]);
    // A document with no guides is not marked.
    let plain = write_kern(editor().doc()).unwrap();
    assert!(!manifest(&plain).contains("ruler-guides"));
}

#[kernpage_samples::test]
fn an_existing_file_gets_added_moved_and_removed_guides() {
    let none = kernpage_samples::read("gen/guide-none.pub");
    let (src, mut e) = reopen(&none);
    add(&mut e, 0, Vertical, 144);
    add(&mut e, 0, Horizontal, 216);
    add(&mut e, master_surface(0, false), Vertical, 72);
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert_eq!(plan.ruler_guides.len(), 2);
    let (src2, mut e2) = reopen(&bytes);
    assert_eq!(e2.doc().pages[0].ruler_guides, vec![g(Vertical, 144), g(Horizontal, 216)]);
    assert_eq!(e2.doc().masters[0].ruler_guides, vec![g(Vertical, 72)]);
    // Saving again without a change plans nothing.
    assert!(src2.plan(e2.doc()).is_empty());
    // Move one, remove one.
    e2.execute(Command::MoveRulerGuide { page: 0, index: 0, position_emu: 300 * PT }).unwrap();
    e2.execute(Command::RemoveRulerGuide { page: 0, index: 1 }).unwrap();
    e2.execute(Command::RemoveRulerGuide { page: master_surface(0, false), index: 0 }).unwrap();
    let (bytes2, _) = src2.build(e2.doc()).unwrap();
    let d = reopen(&bytes2).1;
    assert_eq!(d.doc().pages[0].ruler_guides, vec![g(Vertical, 300)]);
    assert!(d.doc().masters[0].ruler_guides.is_empty());
}

#[kernpage_samples::test]
fn publishers_files_open_and_save_back_unchanged() {
    for name in ["multi", "master", "page2", "edges", "order"] {
        let bytes = kernpage_samples::read(&format!("gen/guide-{name}.pub"));
        let (src, e) = reopen(&bytes);
        assert!(src.plan(e.doc()).is_empty(), "{name}");
    }
    let (_, e) = reopen(&kernpage_samples::read("gen/guide-multi.pub"));
    assert_eq!(e.doc().pages[0].ruler_guides.len(), 5);
    assert_eq!(e.doc().pages[0].ruler_guides[1], RulerGuide { axis: Vertical, position_emu: 3_181_350 });
}

#[kernpage_samples::test]
fn a_duplicated_page_keeps_and_can_change_its_guides() {
    let (src, mut e) = reopen(&kernpage_samples::read("gen/guide-multi.pub"));
    e.execute(Command::DuplicatePage { page: 0 }).unwrap();
    assert_eq!(e.doc().pages[1].ruler_guides, e.doc().pages[0].ruler_guides);
    e.execute(Command::RemoveRulerGuide { page: 1, index: 0 }).unwrap();
    let (bytes, _) = src.build(e.doc()).unwrap();
    let d = reopen(&bytes).1;
    assert_eq!(d.doc().pages.len(), 2);
    assert_eq!(d.doc().pages[0].ruler_guides.len(), 5);
    assert_eq!(d.doc().pages[1].ruler_guides.len(), 4);
}

#[kernpage_samples::test]
fn guides_are_not_drawn_in_the_pdf() {
    let mut e = editor();
    let before = kernpage_core::export_pdf(e.doc(), Vec::new());
    add(&mut e, 0, Vertical, 100);
    let after = kernpage_core::export_pdf(e.doc(), Vec::new());
    assert_eq!(before.len(), after.len());
}
