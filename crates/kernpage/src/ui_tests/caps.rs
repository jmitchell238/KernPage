//! The Font Effects (capitals) control on the Home tab: All Caps, Small Caps and No Caps on a
//! selected text box, the selected state, and undo. The stored text never changes.

use super::support::*;
use egui_kittest::kittest::Queryable;
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{Caps, Paragraph, Rect, Run, Shape, ShapeKind};

const A: u64 = 1;
const CTRL: &str = "Font Effects (capitals)";

fn fresh() -> TestUi {
    let boxed = Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(4.0), in_to_emu(2.0)),
        ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Hello world")] },
    );
    TestUi::with_doc(letter_doc(vec![boxed, rect_shape(1.0, 6.0, 2.0, 1.5)]))
}

fn box_ui() -> TestUi {
    let mut ui = fresh();
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    ui
}

fn runs(ui: &TestUi) -> Vec<Run> {
    ui.paragraphs(A).iter().flat_map(|p| p.runs.clone()).collect()
}

fn all(ui: &TestUi, c: Caps) -> bool {
    runs(ui).iter().all(|r| r.caps == c)
}

#[test]
fn the_control_is_live_for_a_text_box_and_greyed_for_a_rectangle() {
    let mut ui = box_ui();
    assert!(ui.ribbon(CTRL).enabled);
    ui.click_at(ui.center_of(2));
    assert!(!ui.ribbon(CTRL).enabled);
}

#[test]
fn all_caps_small_caps_and_no_caps_are_chosen_from_the_menu_with_undo() {
    let mut ui = box_ui();
    ui.click_ribbon(CTRL);
    ui.h.get_by_label("All Caps").click();
    ui.settle();
    assert!(all(&ui, Caps::All));
    assert_eq!(ui.paragraphs(A)[0].text(), "Hello world", "the stored text is unchanged");
    ui.click_ribbon(CTRL);
    ui.h.get_by_label("Small Caps").click();
    ui.settle();
    assert!(all(&ui, Caps::Small), "the two effects are exclusive");
    ui.click_ribbon(CTRL);
    ui.h.get_by_label("No Caps").click();
    ui.settle();
    assert!(all(&ui, Caps::None));
    ui.undo();
    assert!(all(&ui, Caps::Small));
    ui.undo();
    assert!(all(&ui, Caps::All));
    ui.undo();
    assert!(all(&ui, Caps::None));
}

#[test]
fn a_partial_selection_in_edit_mode_capitalises_only_that_part() {
    let mut ui = fresh();
    ui.double_click_at(ui.at_in(1.14, 1.12));
    assert!(ui.app().edit.is_some());
    ui.settle();
    ui.set_selection_range(6, 11);
    ui.click_ribbon(CTRL);
    ui.h.get_by_label("All Caps").click();
    ui.settle();
    let got: Vec<(String, Caps)> = runs(&ui).iter().map(|r| (r.text.clone(), r.caps)).collect();
    assert_eq!(got, [("Hello ".to_owned(), Caps::None), ("world".to_owned(), Caps::All)]);
}
