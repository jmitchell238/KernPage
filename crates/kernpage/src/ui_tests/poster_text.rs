//! Tab stops with leaders (Tabs dialog), Text Direction and rounded rectangles, driven with
//! real clicks (docs/testing/UI-TEST-PLAN.md, poster text).

use super::support::*;
use crate::app::{Tab, Tool};
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{
    Paragraph, Rect, Shape, ShapeKind, TabAlign, TabLeader, TableCell, TextDirection,
};

const A: u64 = 1;
const NONE: Modifiers = Modifiers::NONE;

fn text_box() -> Shape {
    Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(5.0), in_to_emu(2.0)),
        ShapeKind::TextBox {
            paragraphs: vec![Paragraph::plain("LESSON TITLE\t12")],
        },
    )
}

fn undo_depth(ui: &mut TestUi) -> usize {
    let ed = ui.app().editor.as_mut().expect("editor");
    let mut n = 0;
    while ed.undo() {
        n += 1;
    }
    for _ in 0..n {
        ed.redo();
    }
    n
}

fn selected_box() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![text_box()]));
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    ui
}

fn spin(ui: &mut TestUi, n: usize, text: &str) {
    let node = ui.h.get_all_by_role(Role::SpinButton).nth(n).expect("spin box");
    node.click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(text);
    ui.key(NONE, Key::Enter);
}

#[test]
fn the_tabs_dialog_sets_a_right_tab_with_a_dot_leader_in_one_undo_step() {
    let mut ui = selected_box();
    ui.click_ribbon("Line Spacing");
    ui.h.get_by_label("Tabs...").click();
    ui.settle();
    assert!(ui.app().tabs_dialog.is_some(), "dialog open");
    spin(&mut ui, 0, "4");
    ui.h.get_by_label("Right").click();
    ui.h.get_by_label("Dots").click();
    ui.h.get_by_label("Set").click();
    ui.settle();
    {
        let d = ui.app().tabs_dialog.as_ref().unwrap();
        assert_eq!(d.stops.len(), 1);
        assert_eq!(d.stops[0].pos_pt, 288.0);
        assert_eq!(d.stops[0].align, TabAlign::Right);
        assert_eq!(d.stops[0].leader, TabLeader::Dots);
    }
    ui.h.get_by_label("OK").click();
    ui.settle();
    assert!(ui.app().tabs_dialog.is_none());
    let tabs = ui.paragraphs(A)[0].tabs.clone();
    assert_eq!(tabs.len(), 1);
    assert_eq!((tabs[0].pos_pt, tabs[0].align, tabs[0].leader), (288.0, TabAlign::Right, TabLeader::Dots));
    assert_eq!(undo_depth(&mut ui), 1);
}

#[test]
fn the_tabs_dialog_prefills_clears_and_cancels() {
    let mut ui = selected_box();
    ui.click_ribbon("Line Spacing");
    ui.h.get_by_label("Tabs...").click();
    ui.settle();
    ui.h.get_by_label("Set").click();
    ui.settle();
    ui.h.get_by_label("OK").click();
    ui.settle();
    assert_eq!(ui.paragraphs(A)[0].tabs.len(), 1);
    // Reopen: the stop is listed; Clear All then Cancel leaves it alone.
    ui.click_ribbon("Line Spacing");
    ui.h.get_by_label("Tabs...").click();
    ui.settle();
    assert_eq!(ui.app().tabs_dialog.as_ref().unwrap().stops.len(), 1);
    ui.h.get_by_label("Clear All").click();
    ui.settle();
    ui.h.get_by_label("Cancel").click();
    ui.settle();
    assert_eq!(ui.paragraphs(A)[0].tabs.len(), 1);
    // And Clear All with OK removes it.
    ui.click_ribbon("Line Spacing");
    ui.h.get_by_label("Tabs...").click();
    ui.settle();
    ui.h.get_by_label("Clear All").click();
    ui.settle();
    ui.h.get_by_label("OK").click();
    ui.settle();
    assert!(ui.paragraphs(A)[0].tabs.is_empty());
}

#[test]
fn text_direction_toggles_for_a_text_box_with_undo() {
    let mut ui = selected_box();
    ui.click_tab("Text Box");
    assert_eq!(ui.tab(), Tab::TextBox);
    ui.click_ribbon("Text Direction");
    ui.h.get_by_label("Rotate all text 90\u{b0}").click();
    ui.settle();
    assert_eq!(ui.shape(A).text_direction, TextDirection::Rotate90);
    ui.click_ribbon("Text Direction");
    ui.h.get_by_label("Horizontal").click();
    ui.settle();
    assert_eq!(ui.shape(A).text_direction, TextDirection::Horizontal);
    ui.key(Modifiers::COMMAND, Key::Z);
    ui.settle();
    assert_eq!(ui.shape(A).text_direction, TextDirection::Rotate90);
}

#[test]
fn text_direction_menu_offers_270_for_a_text_box_and_for_table_cells() {
    let mut ui = selected_box();
    ui.click_tab("Text Box");
    ui.click_ribbon("Text Direction");
    ui.h.get_by_label("Rotate all text 270\u{b0}").click();
    ui.settle();
    assert_eq!(ui.shape(A).text_direction, TextDirection::Rotate270);
    ui.click_ribbon("Text Direction");
    ui.h.get_by_label("Rotate all text 90\u{b0}").click();
    ui.settle();
    assert_eq!(ui.shape(A).text_direction, TextDirection::Rotate90);
    ui.key(Modifiers::COMMAND, Key::Z);
    ui.settle();
    assert_eq!(ui.shape(A).text_direction, TextDirection::Rotate270);

    let cells = (0..4).map(|i| TableCell::plain(&format!("c{i}"))).collect();
    let table = Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(4.0), in_to_emu(2.0)),
        ShapeKind::Table {
            rows: 2,
            cols: 2,
            col_widths_emu: vec![],
            row_heights_emu: vec![],
            row_set_emu: vec![],
            cells,
        },
    );
    let mut ui = TestUi::with_doc(letter_doc(vec![table]));
    ui.click_at(ui.at_in(1.05, 1.05));
    ui.click_tab("Layout");
    ui.click_ribbon("Text Direction");
    ui.h.get_by_label("Rotate all text 270\u{b0}").click();
    ui.settle();
    let ShapeKind::Table { cells, .. } = &ui.shape(A).kind else {
        panic!("table")
    };
    assert!(cells.iter().all(|c| c.text_direction == TextDirection::Rotate270));
}

#[test]
fn text_direction_in_table_layout_turns_every_cell() {
    let cells = (0..4).map(|i| TableCell::plain(&format!("c{i}"))).collect();
    let table = Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(4.0), in_to_emu(2.0)),
        ShapeKind::Table {
            rows: 2,
            cols: 2,
            col_widths_emu: vec![],
            row_heights_emu: vec![],
            row_set_emu: vec![],
            cells,
        },
    );
    let mut ui = TestUi::with_doc(letter_doc(vec![table]));
    ui.click_at(ui.at_in(1.05, 1.05));
    ui.click_tab("Layout");
    ui.click_ribbon("Text Direction");
    ui.h.get_by_label("Rotate all text 90\u{b0}").click();
    ui.settle();
    let ShapeKind::Table { cells, .. } = &ui.shape(A).kind else {
        panic!("table")
    };
    assert!(cells.iter().all(|c| c.text_direction == TextDirection::Rotate90));
}

#[test]
fn the_rounded_rectangle_tool_draws_one_and_its_radius_can_be_changed() {
    let mut ui = TestUi::with_doc(letter_doc(vec![]));
    ui.set_tool(Tool::RoundedRectangle);
    let (from, to) = (ui.at_in(1.0, 1.0), ui.at_in(4.0, 2.0));
    ui.drag(from, to);
    assert_eq!(ui.shapes().len(), 1);
    let id = ui.shapes()[0].id;
    assert!(matches!(ui.shapes()[0].kind, ShapeKind::Rectangle));
    assert_eq!(ui.shapes()[0].corner, Some(Shape::DEFAULT_CORNER));
    ui.click_at(ui.center_of(id));
    ui.click_tab("Shape Format");
    // The radius box shows the default: 1/6 of the shorter side (1 in = 72 pt) = 12 pt.
    let nodes: Vec<_> = ui.h.get_all_by_role(Role::SpinButton).collect();
    let radius = nodes
        .iter()
        .position(|n| n.accesskit_node().numeric_value().is_some_and(|v| (v - 12.0).abs() < 0.2))
        .expect("the corner radius box");
    drop(nodes);
    spin(&mut ui, radius, "36");
    let c = ui.shape(id).corner.unwrap();
    assert!((c - 0.5).abs() < 0.01, "36 pt on a 72 pt side is the full pill: {c}");
    assert!((ui.shape(id).corner_radius_pt() - 36.0).abs() < 0.5);
    ui.h.get_by_label("Rounded corners").click();
    ui.settle();
    assert_eq!(ui.shape(id).corner, None, "unchecking gives square corners");
}
