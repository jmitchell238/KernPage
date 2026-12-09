//! One side of a two-page spread: hide the master on the left or right page, delete one or
//! both pages of a spread, move them before or after another page (spec 4Z). Pages 2|3 and
//! 4|5 face each other, page 1 stands alone on the right; the samples in `samples/gen/spread-*`
//! were made by Publisher's own `Page.IgnoreMaster`, `Page.Delete` and `Page.Move`.

use kernpage_core::{
    from_pub_flowed, pages_after_move, text::paragraphs_to_text, ShapeKind, Command, CommandError, Document, Editor, PageSide, SaveSource,
};

fn open(name: &str) -> (SaveSource, Editor) {
    let bytes = kernpage_samples::read(&format!("gen/{name}.pub"));
    let src = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    (SaveSource::new(bytes, &src, &model, &breaks), Editor::new(model))
}

/// Per page of a file: its text box text and whether it ignores its master.
fn file_pages(bytes: &[u8]) -> Vec<(String, bool)> {
    pub_format::read_bytes(bytes)
        .unwrap()
        .pages
        .iter()
        .map(|p| (p.shapes[0].text.clone().unwrap_or_default().trim_end().to_string(), p.ignore_master))
        .collect()
}

fn model_pages(d: &Document) -> Vec<(String, bool)> {
    d.pages
        .iter()
        .map(|p| {
            let text = match &p.shapes[0].kind {
                ShapeKind::TextBox { paragraphs } => paragraphs_to_text(paragraphs),
                _ => String::new(),
            };
            (text.trim_end().to_string(), p.ignore_master)
        })
        .collect()
}

fn save(source: &mut SaveSource, e: &Editor) -> Vec<u8> {
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "unsupported: {:?}", plan.unsupported);
    source.mark_saved(out.clone(), e.doc(), &plan);
    out
}

/// Run `steps` on the 6-page sample, save, and check the file has the pages of Publisher's
/// `theirs` sample (same texts, same ignore flags) and the editor shows the same.
fn matches_publisher(theirs: &str, steps: impl Fn(&mut Editor)) {
    let (mut source, mut e) = open("spread-6p");
    let before = model_pages(e.doc());
    steps(&mut e);
    let want = file_pages(&kernpage_samples::read(&format!("gen/{theirs}.pub")));
    assert_eq!(model_pages(e.doc()), want, "editor: {theirs}");
    let out = save(&mut source, &e);
    assert_eq!(file_pages(&out), want, "saved file: {theirs}");
    // KERNPAGE_SPREAD_OUT=<dir> keeps our files, to reopen them in Publisher through COM.
    if let Some(dir) = std::env::var_os("KERNPAGE_SPREAD_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(format!("ours-{theirs}.pub")), &out).unwrap();
    }
    // Saved once, nothing is left to save; undoing is one step and the editor is as before.
    assert!(source.plan(e.doc()).is_empty());
    assert!(e.undo(), "{theirs}: one undo step");
    assert_eq!(model_pages(e.doc()), before, "{theirs}: undone");
    assert!(!e.undo(), "{theirs}: only one undo step");
    assert!(e.redo());
    assert_eq!(model_pages(e.doc()), want, "{theirs}: redone");
}

#[test]
fn spreads_pair_page_two_with_three_and_leave_page_one_alone() {
    let d = Document::blank("t", 7_772_400, 10_058_400);
    let mut e = Editor::new(d);
    for _ in 0..4 {
        e.execute(Command::InsertPage { after: 0 }).unwrap();
    }
    let d = e.doc(); // five pages
    assert_eq!(d.spread_of(0), Some((None, Some(0))));
    assert_eq!(d.spread_of(1), Some((Some(1), Some(2))));
    assert_eq!(d.spread_of(2), Some((Some(1), Some(2))));
    assert_eq!(d.spread_of(3), Some((Some(3), Some(4))));
    assert_eq!(d.spread_of(5), None);
    assert_eq!(d.spread_pages(0, PageSide::Left), Vec::<usize>::new());
    assert_eq!(d.spread_pages(0, PageSide::Both), [0]);
    assert_eq!(d.spread_pages(2, PageSide::Left), [1]);
    assert_eq!(d.spread_pages(1, PageSide::Right), [2]);
    assert_eq!(d.spread_pages(4, PageSide::Both), [3, 4]);
    // An even page count ends with a lone left page.
    e.execute(Command::InsertPage { after: 0 }).unwrap();
    assert_eq!(e.doc().spread_of(5), Some((Some(5), None)));
    assert_eq!(e.doc().spread_pages(5, PageSide::Right), Vec::<usize>::new());
}

#[test]
fn the_new_page_order_for_a_move() {
    assert_eq!(pages_after_move(6, &[2], 4, true), [0, 1, 3, 4, 2, 5]);
    assert_eq!(pages_after_move(6, &[1, 2], 4, true), [0, 3, 4, 1, 2, 5]);
    assert_eq!(pages_after_move(6, &[1, 2], 0, false), [1, 2, 0, 3, 4, 5]);
    assert_eq!(pages_after_move(6, &[3, 4], 0, true), [0, 3, 4, 1, 2, 5]);
}

#[kernpage_samples::test]
fn ignoring_the_master_on_one_side_matches_publisher() {
    matches_publisher("spread-ignore-left", |e| {
        e.execute(Command::SetIgnoreMaster { pages: e.doc().spread_pages(1, PageSide::Left), ignore: true }).unwrap();
    });
    matches_publisher("spread-ignore-right", |e| {
        e.execute(Command::SetIgnoreMaster { pages: e.doc().spread_pages(1, PageSide::Right), ignore: true }).unwrap();
    });
    matches_publisher("spread-ignore-both", |e| {
        e.execute(Command::SetIgnoreMaster { pages: e.doc().spread_pages(2, PageSide::Both), ignore: true }).unwrap();
    });
}

#[kernpage_samples::test]
fn showing_the_master_again_keeps_the_master_the_page_uses() {
    let (mut source, mut e) = open("spread-ignore-both");
    let uses: Vec<_> = e.doc().pages.iter().map(|p| p.master).collect();
    e.execute(Command::SetIgnoreMaster { pages: vec![2], ignore: false }).unwrap();
    assert_eq!(e.doc().pages.iter().map(|p| p.ignore_master).collect::<Vec<_>>(), [false, true, false, false, false, false]);
    assert_eq!(e.doc().pages.iter().map(|p| p.master).collect::<Vec<_>>(), uses);
    let out = save(&mut source, &e);
    let want = file_pages(&kernpage_samples::read("gen/spread-ignore-left.pub"));
    assert_eq!(file_pages(&out), want);
    // The same value again is not an edit (one undo step in all); a page that is not there is refused.
    e.execute(Command::SetIgnoreMaster { pages: vec![2], ignore: false }).unwrap();
    assert_eq!(e.undo_label(), Some("Hide Master Page Objects"));
    assert!(e.undo());
    assert!(!e.can_undo());
    assert_eq!(
        e.execute(Command::SetIgnoreMaster { pages: vec![9], ignore: true }),
        Err(CommandError::NoSuchPage(9))
    );
}

#[kernpage_samples::test]
fn deleting_one_or_both_pages_of_a_spread_matches_publisher() {
    matches_publisher("spread-delete-left", |e| e.delete_spread_pages(2, PageSide::Left).unwrap());
    matches_publisher("spread-delete-right", |e| e.delete_spread_pages(1, PageSide::Right).unwrap());
    matches_publisher("spread-delete-both", |e| e.delete_spread_pages(2, PageSide::Both).unwrap());
}

#[test]
fn delete_refusals_change_nothing() {
    let mut e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    e.execute(Command::InsertPage { after: 0 }).unwrap(); // two pages
    // The first spread has only a right page.
    assert_eq!(e.delete_spread_pages(0, PageSide::Left), Err(CommandError::NoSuchPage(0)));
    assert_eq!(e.delete_spread_pages(5, PageSide::Both), Err(CommandError::NoSuchPage(5)));
    // Both pages of a spread that is all there is.
    e.execute(Command::DeletePage { page: 0 }).unwrap();
    assert_eq!(e.delete_spread_pages(0, PageSide::Both), Err(CommandError::CannotDeleteLastPage));
    assert_eq!(e.doc().pages.len(), 1);
}

#[kernpage_samples::test]
fn moving_one_or_both_pages_of_a_spread_matches_publisher() {
    matches_publisher("spread-move-right-after5", |e| {
        assert_eq!(e.move_spread_pages(1, PageSide::Right, 4, true).unwrap(), 4);
    });
    matches_publisher("spread-move-left-before1", |e| {
        assert_eq!(e.move_spread_pages(2, PageSide::Left, 0, false).unwrap(), 0);
    });
    matches_publisher("spread-move-both-after5", |e| {
        assert_eq!(e.move_spread_pages(1, PageSide::Both, 4, true).unwrap(), 3);
    });
    matches_publisher("spread-move-both-before1", |e| {
        assert_eq!(e.move_spread_pages(2, PageSide::Both, 0, false).unwrap(), 0);
    });
}

#[test]
fn move_refusals_change_nothing() {
    let mut e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    for _ in 0..3 {
        e.execute(Command::InsertPage { after: 0 }).unwrap();
    }
    let ids: Vec<_> = e.doc().pages.iter().map(|p| p.id).collect();
    // The target is one of the moved pages, or there is no such page or side.
    assert!(e.move_spread_pages(1, PageSide::Both, 2, true).is_err());
    assert!(e.move_spread_pages(0, PageSide::Left, 2, true).is_err());
    assert!(e.move_spread_pages(1, PageSide::Left, 9, true).is_err());
    assert_eq!(e.doc().pages.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
    assert!(e.can_undo(), "only the setup steps");
    // Moving a page next to where it already is changes nothing and records nothing.
    let n = e.doc().pages.len();
    e.move_spread_pages(1, PageSide::Left, 0, true).unwrap();
    assert_eq!(e.doc().pages.len(), n);
    assert_eq!(e.doc().pages.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
}
