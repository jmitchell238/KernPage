//! The nine Align buttons of the Text Box tab (vertical + horizontal alignment of a text box),
//! driven with real clicks.

use super::support::*;
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{Align, Paragraph, Rect, Shape, ShapeKind, VerticalAlign};

const A: u64 = 1;

fn text_box() -> Shape {
    Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(5.0), in_to_emu(2.0)),
        ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Aligned"), Paragraph::plain("Two")] },
    )
}

fn aligns(ui: &TestUi) -> Vec<Align> {
    match &ui.shape(A).kind {
        ShapeKind::TextBox { paragraphs } => paragraphs.iter().map(|p| p.align).collect(),
        _ => panic!("not a text box"),
    }
}

const NAMES: [&str; 9] = [
    "Align Top Left", "Align Top Center", "Align Top Right",
    "Align Center Left", "Align Center", "Align Center Right",
    "Align Bottom Left", "Align Bottom Center", "Align Bottom Right",
];

fn text_box_tab() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![text_box()]));
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    ui.click_tab("Text Box");
    ui
}

#[test]
fn the_nine_buttons_are_live_for_a_text_box() {
    let ui = text_box_tab();
    for n in NAMES {
        assert!(ui.ribbon(n).enabled, "{n} is live");
    }
}

#[test]
fn align_bottom_center_sets_both_and_one_undo_restores_both() {
    let mut ui = text_box_tab();
    ui.click_ribbon("Align Bottom Center");
    assert_eq!(ui.shape(A).vertical_align, VerticalAlign::Bottom);
    assert_eq!(aligns(&ui), [Align::Center, Align::Center]);
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert_eq!(ui.shape(A).vertical_align, VerticalAlign::Top);
    assert_eq!(aligns(&ui), [Align::Left, Align::Left]);
}

#[test]
fn the_button_for_the_current_box_shows_as_selected() {
    let mut ui = text_box_tab();
    assert!(ui.ribbon("Align Top Left").selected);
    ui.click_ribbon("Align Center Right");
    assert_eq!(ui.shape(A).vertical_align, VerticalAlign::Center);
    assert_eq!(aligns(&ui), [Align::Right, Align::Right]);
    assert!(ui.ribbon("Align Center Right").selected);
    assert!(!ui.ribbon("Align Top Left").selected);
}

#[test]
fn the_table_layout_grid_stays_greyed() {
    let cells = (0..4).map(|i| kernpage_core::TableCell::plain(&format!("c{i}"))).collect();
    let table = Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(4.0), in_to_emu(2.0)),
        ShapeKind::Table { rows: 2, cols: 2, col_widths_emu: vec![], row_heights_emu: vec![], row_set_emu: vec![], cells },
    );
    let mut ui = TestUi::with_doc(letter_doc(vec![table]));
    ui.click_at(ui.center_of(A));
    ui.click_tab("Layout");
    let unnamed = ui.greyed().iter().filter(|b| b.label.is_empty() && b.tip.is_empty()).count();
    assert_eq!(unnamed, 9);
    assert!(!ui.has_ribbon("Align Top Left"));
}
