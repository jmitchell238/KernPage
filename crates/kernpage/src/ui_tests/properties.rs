//! File > Info > All Properties...: the dialog with General, Summary, Statistics and Contents tabs,
//! driven with real clicks and keys (spec 4ZC).

use super::support::*;
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::Queryable;

const NONE: Modifiers = Modifiers::NONE;

fn open_dialog(ui: &mut TestUi) {
    if !ui.h.state().backstage {
        ui.click_tab("File");
    }
    ui.click_ribbon("nav:Info");
    ui.click_ribbon("flat:All Properties...");
    assert!(ui.app().properties_dialog.is_some(), "the button opened the dialog");
}

fn click(ui: &mut TestUi, label: &str) {
    ui.h.get_by_label(label).click();
    ui.settle();
}

fn has(ui: &TestUi, text: &str) -> bool {
    ui.h.query_all_by_label(text).count() > 0
}

/// Click into the n-th (0-based) text box of the Summary tab and replace its text.
fn type_field(ui: &mut TestUi, n: usize, text: &str) {
    let boxes: Vec<_> = ui
        .h
        .get_all_by_role(Role::TextInput)
        .chain(ui.h.get_all_by_role(Role::MultilineTextInput))
        .collect();
    let first = boxes.len() - 8;
    boxes[first + n].click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(text);
}

fn doc() -> TestUi {
    TestUi::with_doc(letter_doc(vec![rect_shape(1.0, 1.0, 2.0, 1.5)]))
}

#[test]
fn the_dialog_opens_on_the_summary_tab_with_its_fields() {
    let mut ui = doc();
    open_dialog(&mut ui);
    for l in ["Publication Properties", "General", "Summary", "Statistics", "Contents", "Title:", "Subject:", "Author:", "Manager:", "Company:", "Category:", "Keywords:", "Comments:"] {
        assert!(has(&ui, l), "{l}");
    }
    assert_eq!(ui.undo_steps(), 0, "opening changes nothing");
}

#[test]
fn typing_in_every_field_then_ok_is_one_undo_step() {
    let mut ui = doc();
    open_dialog(&mut ui);
    let values = ["Spring News", "Church", "J. Pastor", "Deacon", "Napier", "News", "spring, news", "A comment"];
    for (i, v) in values.iter().enumerate() {
        type_field(&mut ui, i, v);
    }
    click(&mut ui, "     OK     ");
    assert!(ui.app().properties_dialog.is_none());
    let p = &ui.doc().properties;
    assert_eq!(
        [&p.title, &p.subject, &p.author, &p.manager, &p.company, &p.category, &p.keywords, &p.comments].map(String::as_str),
        values
    );
    assert_eq!(ui.undo_steps(), 1, "one undo step");
    ui.undo();
    assert!(ui.doc().properties.is_blank());
    ui.key(Modifiers::COMMAND, Key::Y);
    assert_eq!(ui.doc().properties.title, "Spring News");
}

#[test]
fn cancel_and_escape_change_nothing() {
    let mut ui = doc();
    open_dialog(&mut ui);
    type_field(&mut ui, 0, "Lost");
    click(&mut ui, "  Cancel  ");
    assert!(ui.app().properties_dialog.is_none() && ui.doc().properties.is_blank());
    open_dialog(&mut ui);
    type_field(&mut ui, 0, "Lost");
    ui.key(NONE, Key::Escape);
    assert!(ui.app().properties_dialog.is_none() && ui.doc().properties.is_blank());
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn ok_without_changes_makes_no_undo_step() {
    let mut ui = doc();
    open_dialog(&mut ui);
    click(&mut ui, "     OK     ");
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn control_enter_accepts_from_the_keyboard() {
    let mut ui = doc();
    open_dialog(&mut ui);
    type_field(&mut ui, 2, "Pastor");
    ui.key(Modifiers::COMMAND, Key::Enter);
    assert!(ui.app().properties_dialog.is_none());
    assert_eq!(ui.doc().properties.author, "Pastor");
}

#[test]
fn the_other_tabs_show_the_file_counts_and_contents() {
    let mut ui = doc();
    open_dialog(&mut ui);
    click(&mut ui, "General");
    for l in ["File name:", "Type:", "Page size:", "8.5 x 11\"", "Not saved yet"] {
        assert!(has(&ui, l), "General: {l}");
    }
    click(&mut ui, "Statistics");
    for l in ["Pages:", "Words:", "Characters (with spaces):", "Pictures:"] {
        assert!(has(&ui, l), "Statistics: {l}");
    }
    click(&mut ui, "Contents");
    assert!(has(&ui, "Pages") && has(&ui, "    Page 1 (1 objects)"));
    // Typed text survives a trip to another tab and back.
    click(&mut ui, "Summary");
    type_field(&mut ui, 0, "Kept");
    click(&mut ui, "Statistics");
    click(&mut ui, "Summary");
    click(&mut ui, "     OK     ");
    assert_eq!(ui.doc().properties.title, "Kept");
}

#[test]
fn a_saved_file_shows_its_location_size_and_type() {
    let mut ui = TestUi::start();
    ui.app().open_path(&sample("two-boxes.pub"));
    ui.settle();
    open_dialog(&mut ui);
    click(&mut ui, "General");
    for l in ["Location:", "Size:", "Created:", "Modified:", "Publication file (.pub)"] {
        assert!(has(&ui, l), "{l}");
    }
}

#[test]
fn the_info_page_shows_a_set_title_and_author() {
    let mut ui = doc();
    open_dialog(&mut ui);
    type_field(&mut ui, 0, "Spring News");
    type_field(&mut ui, 2, "J. Pastor");
    click(&mut ui, "     OK     ");
    assert!(has(&ui, "Title") && has(&ui, "Spring News"));
    assert!(has(&ui, "Author") && has(&ui, "J. Pastor"));
}
