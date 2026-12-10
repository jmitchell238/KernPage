//! The two-page spread view setting (spec 4ZA): a flag, item 11 of the settings object, saved
//! with the publication. `samples/gen/spread-view-on.pub` is `spread-6p.pub` saved by
//! Publisher with `Document.ViewTwoPageSpread = True`.

use kernpage_core::{from_pub_flowed, Command, Editor, SaveSource};

fn open(name: &str) -> (SaveSource, Editor) {
    let bytes = kernpage_samples::read(&format!("gen/{name}.pub"));
    let src = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    (SaveSource::new(bytes, &src, &model, &breaks), Editor::new(model))
}

fn save(source: &mut SaveSource, e: &Editor) -> Vec<u8> {
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "unsupported: {:?}", plan.unsupported);
    source.mark_saved(out.clone(), e.doc(), &plan);
    out
}

fn contents_len(bytes: &[u8]) -> usize {
    pub_format::Streams::from_cfb(bytes).unwrap().contents.len()
}

#[test]
fn the_flag_is_read_from_publishers_files() {
    assert!(!open("spread-6p").1.doc().two_page_spread);
    assert!(open("spread-view-on").1.doc().two_page_spread);
}

#[test]
fn turning_the_view_on_and_off_is_saved_and_undoable() {
    let (mut source, mut e) = open("spread-6p");
    assert!(source.plan(e.doc()).is_empty());
    e.execute(Command::SetTwoPageSpread { on: true }).unwrap();
    assert!(e.doc().two_page_spread);
    assert!(!source.plan(e.doc()).is_empty(), "the setting is a change to save");
    let out = save(&mut source, &e);
    assert!(pub_format::read_bytes(&out).unwrap().two_page_spread);
    // One 2-byte flag more, as in Publisher's own file with the view on.
    let orig = contents_len(&kernpage_samples::read("gen/spread-6p.pub"));
    assert_eq!(contents_len(&out), orig + 2);
    assert!(source.plan(e.doc()).is_empty());
    // KERNPAGE_SPREAD_OUT=<dir> keeps our file, to reopen it in Publisher through COM.
    if let Some(dir) = std::env::var_os("KERNPAGE_SPREAD_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("ours-view-on.pub"), &out).unwrap();
    }

    // Off again: the flag goes, the file is as long as the original.
    e.execute(Command::SetTwoPageSpread { on: false }).unwrap();
    let out = save(&mut source, &e);
    assert!(!pub_format::read_bytes(&out).unwrap().two_page_spread);
    assert_eq!(contents_len(&out), orig);

    assert!(e.undo());
    assert!(e.doc().two_page_spread);
    assert!(e.redo());
    assert!(!e.doc().two_page_spread);
}

#[test]
fn turning_it_on_and_back_off_before_saving_leaves_nothing_to_save() {
    let (source, mut e) = open("spread-6p");
    e.execute(Command::SetTwoPageSpread { on: true }).unwrap();
    e.execute(Command::SetTwoPageSpread { on: false }).unwrap();
    assert!(source.plan(e.doc()).is_empty());
}

#[test]
fn the_setting_is_kept_in_a_kern_file_and_other_settings_stay() {
    let (_, mut e) = open("spread-6p");
    e.execute(Command::SetTwoPageSpread { on: true }).unwrap();
    let json = serde_json::to_string(e.doc()).unwrap();
    let back: kernpage_core::Document = serde_json::from_str(&json).unwrap();
    assert!(back.two_page_spread);
    // A document without it (an older .kern file) shows single pages.
    let plain = serde_json::to_string(open("spread-6p").1.doc()).unwrap();
    assert!(!plain.contains("two_page_spread"));
}

#[test]
fn a_file_saved_with_the_view_on_can_be_switched_off() {
    let (mut source, mut e) = open("spread-view-on");
    e.execute(Command::SetTwoPageSpread { on: false }).unwrap();
    let out = save(&mut source, &e);
    assert!(!pub_format::read_bytes(&out).unwrap().two_page_spread);
    assert_eq!(contents_len(&out) + 2, contents_len(&kernpage_samples::read("gen/spread-view-on.pub")));
}
