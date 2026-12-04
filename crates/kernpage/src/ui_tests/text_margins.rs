//! The Text Margins dialog (Text Box tab > Margins), driven with real clicks and keys.

use super::support::*;
use crate::app::Tab;
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{Paragraph, Rect, Shape, ShapeKind};

const A: u64 = 1;
const NONE: Modifiers = Modifiers::NONE;

fn text_box() -> Shape {
    Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(5.0), in_to_emu(2.0)),
        ShapeKind::TextBox {
            paragraphs: vec![Paragraph::plain("Margins")],
        },
    )
}

fn open_dialog() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![text_box()]));
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    ui.click_tab("Text Box");
    assert_eq!(ui.tab(), Tab::TextBox);
    ui.click_ribbon("Margins");
    assert!(ui.app().margins_dialog.is_some(), "the Margins button opened the dialog");
    ui.h.get_by_label("Text Margins");
    ui
}

fn type_into(ui: &mut TestUi, n: usize, text: &str) {
    // The dialog's four boxes are the last four text boxes on screen (the ribbon has some too).
    let all = ui.h.get_all_by_role(Role::TextInput).count();
    let node = ui.h.get_all_by_role(Role::TextInput).nth(all - 4 + n).expect("text box");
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
fn the_dialog_starts_with_the_boxs_own_margins() {
    let ui = open_dialog();
    let d = ui.h.state().margins_dialog.as_ref().unwrap();
    let texts: Vec<&str> = d.fields.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(texts, ["0.04\"", "0.04\"", "0.04\"", "0.04\""]);
}

#[test]
fn ok_sets_the_margins_in_one_undo_step_and_undo_restores_them() {
    let mut ui = open_dialog();
    type_into(&mut ui, 0, "0.1");
    type_into(&mut ui, 1, "0.2");
    type_into(&mut ui, 2, "0.3");
    type_into(&mut ui, 3, "0.4");
    ok(&mut ui);
    assert!(ui.app().margins_dialog.is_none(), "OK closes the dialog");
    assert_eq!(
        ui.shape(A).inset_emu,
        [in_to_emu(0.1), in_to_emu(0.2), in_to_emu(0.3), in_to_emu(0.4)]
    );
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert_eq!(ui.shape(A).inset_emu, [Shape::DEFAULT_INSET_EMU; 4]);
}

#[test]
fn cancel_and_escape_change_nothing() {
    let mut ui = open_dialog();
    type_into(&mut ui, 0, "1");
    ui.h.get_by_label("  Cancel  ").click();
    ui.settle();
    assert!(ui.app().margins_dialog.is_none());
    assert_eq!(ui.shape(A).inset_emu, [Shape::DEFAULT_INSET_EMU; 4]);
    assert_eq!(ui.undo_steps(), 0);

    ui.click_ribbon("Margins");
    assert!(ui.app().margins_dialog.is_some());
    type_into(&mut ui, 1, "1");
    ui.key(NONE, Key::Escape);
    assert!(ui.app().margins_dialog.is_none(), "Esc closes the dialog");
    assert_eq!(ui.shape(A).inset_emu, [Shape::DEFAULT_INSET_EMU; 4]);
}

#[test]
fn enter_confirms_and_a_bad_value_keeps_the_dialog_open() {
    let mut ui = open_dialog();
    type_into(&mut ui, 2, "-1");
    ok(&mut ui);
    assert!(ui.app().margins_dialog.is_some(), "invalid: stays open");
    assert_eq!(ui.shape(A).inset_emu, [Shape::DEFAULT_INSET_EMU; 4]);
    type_into(&mut ui, 2, "0");
    ui.key(NONE, Key::Enter);
    assert!(ui.app().margins_dialog.is_none(), "Enter confirms");
    assert_eq!(ui.shape(A).inset_emu[2], 0);
}
