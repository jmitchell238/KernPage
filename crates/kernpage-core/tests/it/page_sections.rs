//! Page-number formats, first numbers and sections (spec 4T.4): the three commands, the page
//! operations that keep sections right, saving into a `.pub` and the `.kern` file.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{from_pub_flowed, Command, CommandError, Document, Editor, SaveSource};
use pub_format::NumberFormat;

fn editor(pages: usize) -> Editor {
    let mut e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    for _ in 1..pages {
        e.execute(Command::InsertPage { after: 0 }).unwrap();
    }
    e
}

fn shown(e: &Editor) -> Vec<String> {
    (0..e.doc().pages.len())
        .map(|i| e.doc().page_number_text(i))
        .collect()
}

fn set(e: &mut Editor, section: usize, format: NumberFormat, start: Option<u32>) {
    e.execute(Command::SetSectionNumbering {
        section,
        format,
        start,
    })
    .unwrap();
}

fn starts(e: &Editor) -> Vec<u32> {
    e.doc().sections.iter().map(|s| s.start_page).collect()
}

#[test]
fn set_numbering_changes_the_numbers_in_one_undo_step() {
    let mut e = editor(4);
    assert!(e.doc().sections.is_empty());
    assert_eq!(shown(&e), ["1", "2", "3", "4"]);
    set(&mut e, 0, NumberFormat::LowerRoman, Some(5));
    assert_eq!(shown(&e), ["v", "vi", "vii", "viii"]);
    assert_eq!(e.doc().sections.len(), 1);
    assert!(e.undo());
    assert!(e.doc().sections.is_empty());
    assert_eq!(shown(&e), ["1", "2", "3", "4"]);
    assert!(e.redo());
    assert_eq!(shown(&e), ["v", "vi", "vii", "viii"]);
    // Setting the same numbering again changes nothing (no undo step).
    let before = e.doc().clone();
    set(&mut e, 0, NumberFormat::LowerRoman, Some(5));
    assert_eq!(e.doc(), &before);
}

#[test]
fn every_format_shows_in_the_document() {
    let mut e = editor(3);
    for (f, want) in [
        (NumberFormat::Ordinal, ["1st", "2nd", "3rd"]),
        (NumberFormat::CardinalText, ["One", "Two", "Three"]),
        (NumberFormat::OrdinalText, ["First", "Second", "Third"]),
        (NumberFormat::UpperLetter, ["A", "B", "C"]),
        (NumberFormat::Arabic, ["1", "2", "3"]),
    ] {
        set(&mut e, 0, f, None);
        assert_eq!(shown(&e), want);
    }
}

#[test]
fn bad_arguments_are_refused() {
    let mut e = editor(3);
    let run = |e: &mut Editor, c| e.execute(c).unwrap_err();
    let num = |section, start| Command::SetSectionNumbering {
        section,
        format: NumberFormat::Arabic,
        start,
    };
    assert_eq!(
        run(&mut e, num(0, Some(0))),
        CommandError::BadPageNumberStart(0)
    );
    assert_eq!(
        run(&mut e, num(0, Some(1001))),
        CommandError::BadPageNumberStart(1001)
    );
    assert_eq!(run(&mut e, num(1, None)), CommandError::NoSuchSection(1));
    assert_eq!(
        run(&mut e, Command::StartSection { page: 0 }),
        CommandError::CannotStartSection(0)
    );
    assert_eq!(
        run(&mut e, Command::StartSection { page: 7 }),
        CommandError::NoSuchPage(7)
    );
    assert_eq!(
        run(&mut e, Command::RemoveSection { page: 1 }),
        CommandError::NoSectionBreak(1)
    );
    e.execute(Command::StartSection { page: 1 }).unwrap();
    assert_eq!(
        run(&mut e, Command::StartSection { page: 1 }),
        CommandError::CannotStartSection(1)
    );
    assert_eq!(
        run(&mut e, Command::RemoveSection { page: 0 }),
        CommandError::NoSectionBreak(0)
    );
    set(&mut e, 0, NumberFormat::Arabic, Some(1000));
    assert_eq!(shown(&e), ["1000", "1001", "1002"]);
}

#[test]
fn start_and_remove_a_section_are_one_undo_step_each() {
    let mut e = editor(4);
    e.execute(Command::StartSection { page: 2 }).unwrap();
    assert_eq!(starts(&e), [1, 3]);
    // A new section continues the numbering in Arabic (as Publisher's Sections.Add does).
    assert_eq!(shown(&e), ["1", "2", "3", "4"]);
    set(&mut e, 1, NumberFormat::LowerRoman, Some(1));
    assert_eq!(shown(&e), ["1", "2", "i", "ii"]);
    assert_eq!(e.doc().section_of_page(1), 0);
    assert_eq!(e.doc().section_of_page(2), 1);
    assert_eq!(e.doc().section_pages(0), (0, 1));
    assert_eq!(e.doc().section_pages(1), (2, 3));
    e.execute(Command::RemoveSection { page: 2 }).unwrap();
    assert_eq!(starts(&e), [1]);
    assert_eq!(shown(&e), ["1", "2", "3", "4"]);
    assert!(e.undo());
    assert_eq!(shown(&e), ["1", "2", "i", "ii"]);
    assert!(e.undo()); // the numbering of section 2
    assert_eq!(starts(&e), [1, 3]);
    assert!(e.undo()); // the break
    assert!(e.doc().sections.is_empty());
}

#[test]
fn page_operations_keep_the_sections_right() {
    // Insert before a section start: it moves one page later.
    let mut e = editor(4);
    e.execute(Command::StartSection { page: 2 }).unwrap();
    e.execute(Command::InsertPage { after: 0 }).unwrap();
    assert_eq!(starts(&e), [1, 4]);
    // Delete a page before it: it moves back.
    e.execute(Command::DeletePage { page: 1 }).unwrap();
    assert_eq!(starts(&e), [1, 3]);
    // Delete the first page of the second section: the section now starts at what was the
    // next page (its start index stays).
    e.execute(Command::DeletePage { page: 2 }).unwrap();
    assert_eq!(starts(&e), [1, 3]);
    assert_eq!(e.doc().pages.len(), 3);
    // Delete its last remaining page: the section goes.
    e.execute(Command::DeletePage { page: 2 }).unwrap();
    assert_eq!(starts(&e), [1]);
    // Duplicating a page before a section start shifts it.
    let mut e = editor(3);
    e.execute(Command::StartSection { page: 2 }).unwrap();
    e.execute(Command::DuplicatePage { page: 0 }).unwrap();
    assert_eq!(starts(&e), [1, 4]);
    // Moving a page changes no start: the page joins the section it lands in.
    e.execute(Command::MovePage { from: 0, to: 3 }).unwrap();
    assert_eq!(starts(&e), [1, 4]);
}

fn sample(name: &str) -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/gen");
    std::fs::read(kernpage_samples::resolve(p.join(name))).unwrap()
}

fn open(bytes: &[u8]) -> (SaveSource, Editor) {
    let src = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    (
        SaveSource::new(bytes.to_vec(), &src, &model, &breaks),
        Editor::new(model),
    )
}

fn saved_numbers(bytes: &[u8]) -> Vec<String> {
    let d = pub_format::read_bytes(bytes).unwrap();
    (0..d.pages.len())
        .map(|i| pub_format::page_number_text(&d, i))
        .collect()
}

#[kernpage_samples::test]
fn saving_creates_the_section_object_and_reopens_with_the_same_numbers() {
    let bytes = sample("sect-none.pub");
    let (source, mut e) = open(&bytes);
    assert!(e.doc().sections.is_empty());
    e.execute(Command::StartSection { page: 2 }).unwrap();
    set(&mut e, 0, NumberFormat::UpperRoman, None);
    set(&mut e, 1, NumberFormat::OrdinalText, Some(1));
    assert_eq!(shown(&e), ["I", "II", "First", "Second"]);
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert_eq!(saved_numbers(&out), shown(&e));
    // The saved file opens again with the same sections, and a later save changes them again.
    let (source2, mut e2) = open(&out);
    assert_eq!(e2.doc().sections, e.doc().sections);
    e2.execute(Command::RemoveSection { page: 2 }).unwrap();
    let (out2, _) = source2.build(e2.doc()).unwrap();
    assert_eq!(saved_numbers(&out2), ["I", "II", "III", "IV"]);
}

#[kernpage_samples::test]
fn saving_a_removed_section_and_a_reset_matches_publisher() {
    let theirs = sample("sect-add3-deleted.pub");
    let (source, mut e) = open(&sample("sect-add3.pub"));
    e.execute(Command::RemoveSection { page: 2 }).unwrap();
    let (out, _) = source.build(e.doc()).unwrap();
    let a = pub_format::read_bytes(&out).unwrap();
    let b = pub_format::read_bytes(&theirs).unwrap();
    assert_eq!(a.sections, b.sections);
    // Roman back to Arabic on a file that has a roman second section.
    let (source, mut e) = open(&sample("sect-add3-roman.pub"));
    set(&mut e, 1, NumberFormat::Arabic, None);
    let (out, _) = source.build(e.doc()).unwrap();
    assert_eq!(saved_numbers(&out), ["1", "2", "3", "4"]);
    // The first number of an opened file's section changes and is kept.
    let (source, mut e) = open(&sample("sect-start5.pub"));
    set(&mut e, 0, NumberFormat::Arabic, Some(1));
    let (out, _) = source.build(e.doc()).unwrap();
    assert_eq!(saved_numbers(&out), ["1", "2", "3", "4"]);
    assert_eq!(
        pub_format::read_bytes(&out).unwrap().sections[0].first_number,
        Some(1)
    );
}

fn manifest(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut m = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut m).unwrap();
    m
}

#[test]
fn kern_keeps_sections_and_is_1_12_only_for_the_new_formats() {
    let mut e = editor(4);
    e.execute(Command::StartSection { page: 2 }).unwrap();
    set(&mut e, 0, NumberFormat::LowerRoman, None);
    let bytes = write_kern(e.doc()).unwrap();
    assert_eq!(read_kern(&bytes).unwrap().sections, e.doc().sections);
    let m = manifest(&bytes);
    assert!(
        !m.contains("page-sections") && !m.contains("\"1.12\""),
        "{m}"
    );
    for f in [
        NumberFormat::Ordinal,
        NumberFormat::CardinalText,
        NumberFormat::OrdinalText,
        NumberFormat::Other(12),
    ] {
        set(&mut e, 1, f, Some(7));
        let bytes = write_kern(e.doc()).unwrap();
        let back = read_kern(&bytes).unwrap();
        assert_eq!(back.sections, e.doc().sections);
        let m = manifest(&bytes);
        assert!(
            m.contains("\"format_version\":\"1.12\"") && m.contains("\"page-sections\""),
            "{m}"
        );
    }
}

fn hf(e: &mut Editor, section: usize, show: bool) {
    e.execute(Command::SetSectionFirstPageHeaderFooter { section, show }).unwrap();
}

#[test]
fn first_page_header_footer_is_one_undo_step_and_checks_the_section() {
    let mut e = editor(4);
    assert!(e.doc().sections.is_empty());
    assert!(!pub_format::hides_header_footer(&e.doc().sections, 0));
    hf(&mut e, 0, false);
    assert!(e.doc().sections[0].hide_first_page_hf);
    assert!(pub_format::hides_header_footer(&e.doc().sections, 0));
    assert!(!pub_format::hides_header_footer(&e.doc().sections, 1));
    assert!(e.undo());
    assert!(!pub_format::hides_header_footer(&e.doc().sections, 0));
    assert!(e.redo());
    assert!(e.doc().sections[0].hide_first_page_hf);
    // The same choice again is not an undo step.
    let before = e.doc().clone();
    hf(&mut e, 0, false);
    assert_eq!(e.doc(), &before);
    // Only the first page of the section it belongs to is affected.
    e.execute(Command::StartSection { page: 2 }).unwrap();
    hf(&mut e, 1, false);
    let hidden: Vec<bool> = (0..4).map(|i| pub_format::hides_header_footer(&e.doc().sections, i)).collect();
    assert_eq!(hidden, [true, false, true, false]);
    hf(&mut e, 1, true);
    assert!(!e.doc().sections[1].hide_first_page_hf);
    assert_eq!(
        e.execute(Command::SetSectionFirstPageHeaderFooter { section: 5, show: true }),
        Err(CommandError::NoSuchSection(5))
    );
}

#[test]
fn kern_keeps_the_first_page_header_footer_choice() {
    let mut e = editor(2);
    hf(&mut e, 0, false);
    let back = read_kern(&write_kern(e.doc()).unwrap()).unwrap();
    assert_eq!(back.sections, e.doc().sections);
    assert!(back.sections[0].hide_first_page_hf);
}

#[kernpage_samples::test]
fn the_first_page_leaves_out_the_master_header_and_footer_boxes() {
    let bytes = sample("master-pn-2p.pub");
    let src = pub_format::read_bytes(&bytes).unwrap();
    let mut model = from_pub_flowed("t.pub", &src, &pub2pdf::chain_breaks(&src, &pub2pdf::Options::default()));
    let mut e = Editor::new(model.clone());
    let page_numbers = |e: &Editor, i: usize| e.doc().master_shapes_drawn(i).len();
    let all = e.doc().master_shapes(0).len();
    assert!(all > 0);
    // In the sample the page number sits in the body area: it is not a header or footer.
    hf(&mut e, 0, false);
    assert_eq!(page_numbers(&e, 0), all);
    // Moved into the top band (0.2 in from the page top, inside the 0.5 in margin) it is.
    model.masters[0].shapes[0].rect.y = 182_880;
    let mut e = Editor::new(model);
    assert_eq!((page_numbers(&e, 0), page_numbers(&e, 1)), (all, all));
    hf(&mut e, 0, false);
    // Gone from page 1 only; the master itself is unchanged.
    assert_eq!(page_numbers(&e, 0), 0);
    assert_eq!(page_numbers(&e, 1), all);
    assert_eq!(e.doc().master_shapes(0).len(), all);
    hf(&mut e, 0, true);
    assert_eq!(page_numbers(&e, 0), all);
}

#[kernpage_samples::test]
fn saving_the_first_page_header_footer_choice_reopens_the_same() {
    let (source, mut e) = open(&sample("sect-none.pub"));
    hf(&mut e, 0, false);
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert!(pub_format::read_bytes(&out).unwrap().sections[0].hide_first_page_hf);
    let (source2, mut e2) = open(&out);
    assert_eq!(e2.doc().sections, e.doc().sections);
    hf(&mut e2, 0, true);
    let (out2, _) = source2.build(e2.doc()).unwrap();
    assert!(!pub_format::read_bytes(&out2).unwrap().sections[0].hide_first_page_hf);
}
