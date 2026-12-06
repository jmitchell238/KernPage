//! Page-number sections written into `.pub` files (spec 4T.4), compared with the files
//! Publisher 2021 itself made (`samples/gen/sect-*.pub`, tools/make_section_samples.ps1).

use pub_write::{write_sections, SectionOut};

fn sample(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("gen/{name}.pub"))
}

/// Every Contents object as one text line, leaving out object 256's save counter (item 60).
fn listing(bytes: &[u8]) -> Vec<String> {
    let st = pub_format::Streams::from_cfb(bytes).unwrap();
    let c = pub_format::contents::Contents::parse(&st.contents).unwrap();
    let mut out = Vec::new();
    let n = c.objects.iter().map(|o| o.number).max().unwrap();
    for i in 0..=n {
        // Kinds 75 and 79 (the printer list) are rewritten by every Publisher save.
        let Some(o) = c.get(i).filter(|o| !matches!(o.kind, 75 | 79)) else {
            continue;
        };
        let items = pub_format::items::decode_block(&st.contents, o.offset).unwrap();
        let text: Vec<String> = items
            .iter()
            .filter(|it| !(o.number == 256 && it.id == 60))
            .map(|it| format!("{}={:?}", it.id, it.value))
            .collect();
        out.push(format!(
            "{} kind {} parent {:?}: {}",
            o.number,
            o.kind,
            o.parent,
            text.join(" ")
        ));
    }
    out
}

fn assert_same(ours: &[u8], theirs: &[u8], what: &str) {
    let (a, b) = (listing(ours), listing(theirs));
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x, y, "{what}");
    }
    assert_eq!(a.len(), b.len(), "{what}: object count");
}

fn out(start: u32, first: Option<u32>, format: u16) -> SectionOut {
    SectionOut {
        start_page: start,
        first_number: first,
        format,
        hide_first_page_hf: false,
        keep: None,
    }
}

/// The section list a file holds, as the writer takes it.
fn read_sections(bytes: &[u8]) -> Vec<SectionOut> {
    let doc = pub_format::read_bytes(bytes).unwrap();
    doc.sections
        .iter()
        .map(|s| SectionOut {
            start_page: s.start_page,
            first_number: s.first_number,
            format: s.format.stored(),
            hide_first_page_hf: s.hide_first_page_hf,
            keep: None,
        })
        .collect()
}

fn numbers(bytes: &[u8]) -> Vec<String> {
    let d = pub_format::read_bytes(bytes).unwrap();
    (0..d.pages.len())
        .map(|i| pub_format::page_number_text(&d, i))
        .collect()
}

#[kernpage_samples::test]
fn a_new_section_object_matches_publishers_for_every_sample() {
    let none = sample("sect-none");
    for name in [
        "sect-add3",
        "sect-add3-start1",
        "sect-add3-roman",
        "sect-start5",
        "sect-fmt-ordinal",
        "sect-fmt-cardtext",
        "sect-fmt-ordtext",
        "sect-start5-reset",
        "sect-roman-reset",
        "sect-add3-deleted",
        "sect-two-deleted-one",
    ] {
        let theirs = sample(name);
        let ours = write_sections(&none, &read_sections(&theirs)).unwrap();
        assert_same(&ours, &theirs, name);
        assert_eq!(numbers(&ours), numbers(&theirs), "{name}");
        assert_eq!(read_sections(&ours), read_sections(&theirs), "{name}");
    }
}

#[kernpage_samples::test]
fn rewriting_an_existing_list_gives_publishers_reset_and_delete_results() {
    // Delete the second section.
    let ours = write_sections(&sample("sect-add3"), &[out(1, None, 0)]).unwrap();
    assert_same(&ours, &sample("sect-add3-deleted"), "delete");
    // Back to continuing, then to Arabic: the object stays.
    let ours = write_sections(&sample("sect-fmt-ordinal"), &[out(1, None, 0)]).unwrap();
    assert_same(&ours, &sample("sect-roman-reset"), "format back to Arabic");
    let ours = write_sections(&sample("sect-start5"), &[out(1, Some(1), 0)]).unwrap();
    assert_same(&ours, &sample("sect-start5-reset"), "start 1");
    // Drop the middle one of three.
    let three = write_sections(
        &sample("sect-none"),
        &[out(1, None, 0), out(2, None, 0), out(4, None, 4)],
    )
    .unwrap();
    assert_eq!(numbers(&three), ["1", "2", "3", "d"]);
    let ours = write_sections(&three, &[out(1, None, 0), out(4, None, 4)]).unwrap();
    assert_same(&ours, &sample("sect-two-deleted-one"), "delete the middle");
    // Growing a list of two to three and writing it again changes nothing.
    let again = write_sections(&three, &read_sections(&three)).unwrap();
    assert_same(&again, &three, "same list");
}

#[kernpage_samples::test]
fn unknown_items_of_a_kept_record_survive_and_bad_lists_are_refused() {
    let theirs = sample("sect-add3-roman");
    let mut list = read_sections(&theirs);
    list[1].keep = Some(1);
    let ours = write_sections(&theirs, &list).unwrap();
    assert_same(&ours, &theirs, "kept record");
    assert!(write_sections(&theirs, &[]).is_err());
    assert!(write_sections(&theirs, &[out(2, None, 0)]).is_err());
    assert!(write_sections(&theirs, &[out(1, None, 0), out(1, None, 0)]).is_err());
    assert!(write_sections(&theirs, &[out(1, Some(70000), 0)]).is_err());
}

#[kernpage_samples::test]
fn hidden_first_page_flags_are_written_and_cleared() {
    let none = sample("sect-none");
    let mut s = out(1, None, 0);
    s.hide_first_page_hf = true;
    let hidden = write_sections(&none, &[s]).unwrap();
    assert!(pub_format::read_bytes(&hidden).unwrap().sections[0].hide_first_page_hf);
    let shown = write_sections(&hidden, &[out(1, None, 0)]).unwrap();
    assert!(!pub_format::read_bytes(&shown).unwrap().sections[0].hide_first_page_hf);
}
