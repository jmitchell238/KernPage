//! The Drop Cap drop-down and dialog (Text Box tab > Drop Cap), driven with real clicks.

use super::support::*;
use crate::app::Tab;
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{Paragraph, Rect, Shape, ShapeKind};
use pub_format::DropCap;

const A: u64 = 1;
const NONE: Modifiers = Modifiers::NONE;

fn text_box() -> Shape {
    Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(5.0), in_to_emu(2.0)),
        ShapeKind::TextBox {
            paragraphs: vec![Paragraph::plain("Once upon a time"), Paragraph::plain("The end")],
        },
    )
}

fn text_box_tab() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![text_box()]));
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    ui.click_tab("Text Box");
    assert_eq!(ui.tab(), Tab::TextBox);
    ui
}

fn caps(ui: &TestUi) -> Vec<Option<DropCap>> {
    ui.paragraphs(A).iter().map(|p| p.drop_cap.clone()).collect()
}

fn pick(ui: &mut TestUi, item: &str) {
    ui.click_ribbon("Drop Cap");
    ui.h.get_by_label(item).click();
    ui.settle();
}

fn open_dialog() -> TestUi {
    let mut ui = text_box_tab();
    pick(&mut ui, "Custom Drop Cap\u{2026}");
    assert!(ui.app().drop_cap_dialog.is_some(), "the menu item opened the dialog");
    ui.h.get_by_label("Drop Cap");
    ui
}

/// The dialog's number boxes are the last `n` text boxes on screen (the ribbon has some too).
fn type_into(ui: &mut TestUi, from_end: usize, text: &str) {
    let all = ui.h.get_all_by_role(Role::TextInput).count();
    let node = ui.h.get_all_by_role(Role::TextInput).nth(all - from_end).expect("text box");
    node.click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(text);
}

fn ok(ui: &mut TestUi) {
    ui.h.get_by_label("     OK     ").click();
    ui.settle();
}

#[test]
fn the_button_is_a_live_drop_down() {
    let mut ui = text_box_tab();
    assert!(ui.ribbon("Drop Cap").enabled);
    ui.click_ribbon("Drop Cap");
    for item in [
        "No Drop Cap",
        "Dropped, 2 lines",
        "Dropped, 3 lines",
        "Dropped, 4 lines",
        "Raised, 3 lines (2 up)",
        "Custom Drop Cap\u{2026}",
    ] {
        ui.h.get_by_label(item);
    }
    assert_eq!(ui.undo_steps(), 0, "opening the menu changes nothing");
}

#[test]
fn a_preset_applies_to_every_paragraph_and_one_undo_removes_it() {
    let mut ui = text_box_tab();
    pick(&mut ui, "Dropped, 3 lines");
    assert_eq!(caps(&ui), vec![Some(DropCap::dropped(3)); 2]);
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert_eq!(caps(&ui), vec![None, None]);
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn the_raised_preset_rises_two_lines() {
    let mut ui = text_box_tab();
    pick(&mut ui, "Raised, 3 lines (2 up)");
    let cap = caps(&ui)[0].clone().unwrap();
    assert_eq!((cap.lines, cap.raised, cap.letters), (3, 2, 1));
}

#[test]
fn no_drop_cap_clears_it() {
    let mut ui = text_box_tab();
    pick(&mut ui, "Dropped, 2 lines");
    pick(&mut ui, "No Drop Cap");
    assert_eq!(caps(&ui), vec![None, None]);
    assert_eq!(ui.undo_steps(), 2);
}

#[test]
fn the_dialog_starts_with_a_three_line_dropped_cap_or_the_boxs_own() {
    let ui = open_dialog();
    let d = ui.h.state().drop_cap_dialog.as_ref().unwrap();
    assert_eq!((d.raised, d.lines.as_str(), d.letters.as_str()), (false, "3", "1"));
    let mut ui = text_box_tab();
    pick(&mut ui, "Dropped, 4 lines");
    pick(&mut ui, "Custom Drop Cap\u{2026}");
    assert_eq!(ui.h.state().drop_cap_dialog.as_ref().unwrap().lines, "4");
}

#[test]
fn ok_sets_the_values_in_one_undo_step() {
    let mut ui = open_dialog();
    ui.h.get_by_label("Raised").click();
    ui.settle();
    // Lines up, size, letters.
    type_into(&mut ui, 3, "2");
    type_into(&mut ui, 2, "4");
    type_into(&mut ui, 1, "2");
    ui.h.get_by_label("Bold").click();
    ui.h.get_by_label("Italic").click();
    ui.settle();
    {
        let d = ui.app().drop_cap_dialog.as_mut().unwrap();
        d.font = Some("Georgia".into());
        d.color = Some([192, 0, 0]);
    }
    ok(&mut ui);
    assert!(ui.app().drop_cap_dialog.is_none(), "OK closes the dialog");
    let want = DropCap {
        lines: 4,
        raised: 2,
        letters: 2,
        font: Some("Georgia".into()),
        bold: true,
        italic: true,
        color: Some(pub_format::Color::Rgb(192, 0, 0)),
    };
    assert_eq!(caps(&ui), vec![Some(want.clone()), Some(want)]);
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert_eq!(caps(&ui), vec![None, None]);
}

#[test]
fn cancel_and_escape_change_nothing_and_a_bad_value_keeps_the_dialog_open() {
    let mut ui = open_dialog();
    type_into(&mut ui, 2, "11");
    ok(&mut ui);
    assert!(ui.app().drop_cap_dialog.is_some(), "invalid: stays open");
    assert_eq!(caps(&ui), vec![None, None]);
    ui.h.get_by_label("  Cancel  ").click();
    ui.settle();
    assert!(ui.app().drop_cap_dialog.is_none());
    assert_eq!(ui.undo_steps(), 0);
    pick(&mut ui, "Custom Drop Cap\u{2026}");
    ui.key(NONE, Key::Escape);
    assert!(ui.app().drop_cap_dialog.is_none(), "Esc closes the dialog");
    assert_eq!(caps(&ui), vec![None, None]);
    pick(&mut ui, "Custom Drop Cap\u{2026}");
    ui.key(NONE, Key::Enter);
    assert!(ui.app().drop_cap_dialog.is_none(), "Enter confirms");
    assert_eq!(caps(&ui)[0], Some(DropCap::dropped(3)));
}

#[test]
fn while_editing_text_only_the_caret_paragraph_gets_the_cap() {
    let mut ui = TestUi::with_doc(letter_doc(vec![text_box()]));
    ui.double_click_at(ui.at_in(1.14, 1.12));
    assert!(ui.app().edit.is_some(), "editing the text");
    ui.settle();
    ui.set_selection_range(2, 2);
    // Clicking the tab itself would end the editing; show it the way the ribbon does.
    ui.app().tab = Tab::TextBox;
    ui.settle();
    assert!(ui.app().edit.is_some(), "still editing");
    pick(&mut ui, "Dropped, 2 lines");
    assert_eq!(caps(&ui), vec![Some(DropCap::dropped(2)), None]);
    assert_eq!(ui.undo_steps(), 1);
}
