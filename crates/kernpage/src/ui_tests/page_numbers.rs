//! Page numbers: Insert > Page Number > Format Page Numbers..., the Pages pane's section
//! commands and what the pages show, driven with real clicks and keys.

use super::support::*;
use eframe::egui::epaint::Shape as Paint;
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use kernpage_core::Command;
use pub_format::NumberFormat;
use std::path::PathBuf;

const NONE: Modifiers = Modifiers::NONE;

/// Every string painted in the last frame (text galleys, however nested).
fn drawn_text(ui: &TestUi) -> Vec<String> {
    fn walk(s: &Paint, out: &mut Vec<String>) {
        match s {
            Paint::Text(t) => out.push(t.galley.text().to_owned()),
            Paint::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in &ui.h.output().shapes {
        walk(&c.shape, &mut out);
    }
    out
}

/// A four-page publication with a page-number box on its master page.
fn four_pages() -> TestUi {
    let mut ui = TestUi::with_pub_sample("gen/sect-none.pub");
    ui.h.set_size(eframe::egui::Vec2::new(1700.0, 800.0));
    ui.wait_for_fonts();
    assert_eq!(ui.page_count(), 4);
    ui
}

fn shown(ui: &TestUi) -> Vec<String> {
    (0..ui.page_count())
        .map(|i| ui.doc().page_number_text(i))
        .collect()
}

fn starts(ui: &TestUi) -> Vec<u32> {
    ui.doc().sections.iter().map(|s| s.start_page).collect()
}

fn open_from_menu(ui: &mut TestUi) {
    ui.click_tab("Insert");
    ui.click_ribbon("Page Number");
    assert!(!ui
        .h
        .get_by_label("Format Page Numbers...")
        .accesskit_node()
        .is_disabled());
    ui.h.get_by_label("Format Page Numbers...").click();
    ui.settle();
    assert!(
        ui.app().page_numbers_dialog.is_some(),
        "the menu item opened the dialog"
    );
}

fn click(ui: &mut TestUi, label: &str) {
    ui.h.get_by_label(label).click();
    ui.settle();
}

/// Open the dialog's format combo box (the last one on screen).
fn open_formats(ui: &mut TestUi) {
    let all = ui.h.get_all_by_role(Role::ComboBox).count();
    ui.h.get_all_by_role(Role::ComboBox)
        .nth(all - 1)
        .expect("combo box")
        .click();
    ui.settle();
}

/// The last text box on screen: the first number box of the dialog.
fn type_start(ui: &mut TestUi, text: &str) {
    let all = ui.h.get_all_by_role(Role::TextInput).count();
    let node =
        ui.h.get_all_by_role(Role::TextInput)
            .nth(all - 1)
            .expect("text box");
    node.click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(text);
}

fn thumb_center(page: usize) -> eframe::egui::Pos2 {
    crate::nav::probe::get()
        .thumbs
        .into_iter()
        .find(|(i, _, _)| *i == page)
        .unwrap_or_else(|| panic!("no thumbnail for page {page}"))
        .1
        .center()
}

fn thumb_menu(ui: &mut TestUi, page: usize, name: &str) {
    ui.right_click_at(thumb_center(page));
    ui.h.get_by_label(name).click();
    ui.settle();
}

fn item_enabled(ui: &TestUi, name: &str) -> bool {
    !ui.h.get_by_label(name).accesskit_node().is_disabled()
}

#[test]
fn the_menu_item_is_enabled_and_opens_the_dialog_for_the_current_section() {
    let mut ui = four_pages();
    open_from_menu(&mut ui);
    for label in [
        "Page Numbers",
        "Number format:",
        "This section:",
        "Start at 1 (default)",
        "Start at",
        "Pages 1-4",
    ] {
        ui.h.get_by_label(label);
    }
    assert_eq!(
        ui.h.get_all_by_role(Role::ComboBox)
            .last()
            .unwrap()
            .value()
            .as_deref(),
        Some("1, 2, 3, ...")
    );
    assert_eq!(ui.undo_steps(), 0, "opening the dialog changes nothing");
}

#[test]
fn the_dialog_sets_format_and_start_and_the_pages_show_them() {
    let mut ui = four_pages();
    open_from_menu(&mut ui);
    open_formats(&mut ui);
    click(&mut ui, "i, ii, iii, ...");
    click(&mut ui, "Start at");
    type_start(&mut ui, "5");
    click(&mut ui, "     OK     ");
    assert!(ui.app().page_numbers_dialog.is_none());
    let s = &ui.doc().sections;
    assert_eq!(
        (s.len(), s[0].format, s[0].first_number),
        (1, NumberFormat::LowerRoman, Some(5))
    );
    assert_eq!(shown(&ui), ["v", "vi", "vii", "viii"]);
    // The master's number box is drawn with the new numbers (canvas and thumbnails).
    let text = drawn_text(&ui);
    for n in ["v", "vi", "vii", "viii"] {
        assert!(text.iter().any(|t| t.ends_with(n)), "{n} in {text:?}");
    }
    assert_eq!(ui.undo_steps(), 1, "one undo step");
    ui.undo();
    assert!(ui.doc().sections.is_empty());
    assert_eq!(shown(&ui), ["1", "2", "3", "4"]);
    ui.key(Modifiers::COMMAND, Key::Y);
    assert_eq!(shown(&ui), ["v", "vi", "vii", "viii"]);
}

#[test]
fn every_format_can_be_chosen() {
    let mut ui = four_pages();
    for (label, want) in [
        ("1st, 2nd, 3rd, ...", "2nd"),
        ("One, Two, Three, ...", "Two"),
        ("First, Second, Third, ...", "Second"),
        ("A, B, C, ...", "B"),
    ] {
        open_from_menu(&mut ui);
        open_formats(&mut ui);
        click(&mut ui, label);
        click(&mut ui, "     OK     ");
        assert_eq!(ui.doc().page_number_text(1), want, "{label}");
    }
}

#[test]
fn cancel_and_escape_change_nothing() {
    let mut ui = four_pages();
    open_from_menu(&mut ui);
    open_formats(&mut ui);
    click(&mut ui, "I, II, III, ...");
    click(&mut ui, "  Cancel  ");
    assert!(ui.app().page_numbers_dialog.is_none());
    assert!(ui.doc().sections.is_empty());
    open_from_menu(&mut ui);
    ui.key(NONE, Key::Escape);
    assert!(ui.app().page_numbers_dialog.is_none());
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn a_bad_start_keeps_the_dialog_open_with_a_message() {
    let mut ui = four_pages();
    open_from_menu(&mut ui);
    click(&mut ui, "Start at");
    type_start(&mut ui, "1001");
    click(&mut ui, "     OK     ");
    assert!(ui.app().page_numbers_dialog.is_some());
    ui.h.get_by_label("The first number must be from 1 to 1000.");
    assert!(ui.doc().sections.is_empty());
    type_start(&mut ui, "1000");
    click(&mut ui, "     OK     ");
    assert!(ui.app().page_numbers_dialog.is_none());
    assert_eq!(shown(&ui), ["1000", "1001", "1002", "1003"]);
}

#[test]
fn the_pages_pane_starts_and_removes_sections() {
    let mut ui = four_pages();
    // Page 1 cannot start a section and no section starts there to remove.
    ui.right_click_at(thumb_center(0));
    assert!(!item_enabled(&ui, "Start New Section Here"));
    assert!(!item_enabled(&ui, "Remove Section Break"));
    ui.key(NONE, Key::Escape);
    ui.settle();
    thumb_menu(&mut ui, 2, "Start New Section Here");
    assert_eq!(starts(&ui), [1, 3]);
    ui.h.get_by_label("Section 2");
    // Page 3 now starts a section: only Remove is enabled; page 2 can start one.
    ui.right_click_at(thumb_center(2));
    assert!(!item_enabled(&ui, "Start New Section Here"));
    assert!(item_enabled(&ui, "Remove Section Break"));
    ui.key(NONE, Key::Escape);
    ui.settle();
    ui.right_click_at(thumb_center(1));
    assert!(item_enabled(&ui, "Start New Section Here"));
    assert!(!item_enabled(&ui, "Remove Section Break"));
    ui.key(NONE, Key::Escape);
    ui.settle();
    assert_eq!(ui.undo_steps(), 1);
    thumb_menu(&mut ui, 2, "Remove Section Break");
    assert_eq!(starts(&ui), [1]);
    assert_eq!(ui.undo_steps(), 2);
    ui.undo();
    assert_eq!(starts(&ui), [1, 3]);
}

#[test]
fn the_dialog_works_on_the_section_of_the_current_page() {
    let mut ui = four_pages();
    thumb_menu(&mut ui, 2, "Start New Section Here");
    ui.app().go_page(2);
    ui.settle();
    open_from_menu(&mut ui);
    ui.h.get_by_label("Continue numbering from the previous section");
    ui.h.get_by_label("Pages 3-4");
    open_formats(&mut ui);
    click(&mut ui, "i, ii, iii, ...");
    click(&mut ui, "Start at");
    type_start(&mut ui, "1");
    click(&mut ui, "     OK     ");
    assert_eq!(shown(&ui), ["1", "2", "i", "ii"]);
    let s = &ui.doc().sections;
    assert_eq!(
        (s[0].format, s[1].format, s[1].first_number),
        (NumberFormat::Arabic, NumberFormat::LowerRoman, Some(1))
    );
    // Reopening the dialog on page 1 shows the first section.
    ui.app().go_page(0);
    ui.settle();
    open_from_menu(&mut ui);
    ui.h.get_by_label("Pages 1-2");
    ui.h.get_by_label("Start at 1 (default)");
}

#[test]
fn page_operations_keep_the_section_break_with_its_page() {
    let mut ui = four_pages();
    thumb_menu(&mut ui, 2, "Start New Section Here");
    thumb_menu(&mut ui, 0, "Insert Blank Page");
    assert_eq!(starts(&ui), [1, 4]);
    thumb_menu(&mut ui, 1, "Delete Page");
    assert_eq!(starts(&ui), [1, 3]);
}

#[test]
fn saving_and_reopening_keeps_sections_formats_and_numbers() {
    let mut ui = TestUi::start();
    let copy = ui.env.files.join("work.pub");
    std::fs::copy(sample("gen/sect-none.pub"), &copy).unwrap();
    ui.app().open_path(&copy);
    ui.settle();
    ui.h.set_size(eframe::egui::Vec2::new(1700.0, 800.0));
    ui.wait_for_fonts();
    thumb_menu(&mut ui, 2, "Start New Section Here");
    ui.app().exec(Command::SetSectionNumbering {
        section: 1,
        format: NumberFormat::UpperLetter,
        start: Some(3),
    });
    ui.app().exec(Command::SetSectionNumbering {
        section: 0,
        format: NumberFormat::OrdinalText,
        start: None,
    });
    let want = shown(&ui);
    assert_eq!(want, ["First", "Second", "C", "D"]);
    ui.key(CTRL, Key::S);
    assert!(ui.app().error.is_none(), "{:?}", ui.app().error);
    let bytes = std::fs::read(&copy).unwrap();
    let doc = pub_format::read_bytes(&bytes).unwrap();
    assert_eq!(
        (0..4)
            .map(|i| pub_format::page_number_text(&doc, i))
            .collect::<Vec<_>>(),
        want
    );
    // Open the saved file again.
    let mut ui2 = TestUi::start();
    ui2.app().open_path(&PathBuf::from(&copy));
    ui2.settle();
    assert_eq!(shown(&ui2), want);
    assert_eq!(starts(&ui2), [1, 3]);
}

const FIRST_PAGE_HF: &str = "Show header and footer on first page";

fn hf_checked(ui: &TestUi) -> bool {
    ui.h.get_by_label(FIRST_PAGE_HF).accesskit_node().toggled() == Some(eframe::egui::accesskit::Toggled::True)
}

#[test]
fn the_first_page_header_and_footer_box_changes_the_section_in_one_undo_step() {
    let mut ui = four_pages();
    open_from_menu(&mut ui);
    assert!(hf_checked(&ui), "shown by default");
    // OK without touching it changes nothing about the flag.
    click(&mut ui, FIRST_PAGE_HF);
    assert!(!hf_checked(&ui));
    click(&mut ui, FIRST_PAGE_HF);
    assert!(hf_checked(&ui));
    click(&mut ui, FIRST_PAGE_HF);
    click(&mut ui, "     OK     ");
    assert!(ui.app().page_numbers_dialog.is_none());
    assert!(ui.doc().sections[0].hide_first_page_hf);
    assert_eq!(ui.undo_steps(), 1);
    // Reopened, the box shows the saved choice; ticking it shows the header again.
    open_from_menu(&mut ui);
    assert!(!hf_checked(&ui));
    click(&mut ui, FIRST_PAGE_HF);
    click(&mut ui, "     OK     ");
    assert!(!ui.doc().sections[0].hide_first_page_hf);
    assert_eq!(ui.undo_steps(), 2);
    ui.undo();
    assert!(ui.doc().sections[0].hide_first_page_hf);
    // Cancel changes nothing.
    open_from_menu(&mut ui);
    click(&mut ui, FIRST_PAGE_HF);
    click(&mut ui, "  Cancel  ");
    assert!(ui.doc().sections[0].hide_first_page_hf);
}
