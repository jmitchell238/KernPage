//! One side of a two-page spread: the Pages pane menu's "Delete Pages of Spread...", "Move Pages
//! of Spread..." and "Master Objects of Spread..." and their dialog, driven with real clicks
//! and keys. Page 1 stands alone; pages 2 and 3 face each other, then 4 and 5, then 6.

use super::support::*;
use eframe::egui::accesskit::Role;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{Document, Page, Paragraph, Rect, Shape, ShapeKind};

const NONE: Modifiers = Modifiers::NONE;

/// Six pages, each with a text box "P1".."P6".
fn six_pages() -> TestUi {
    let pages = (1..=6)
        .map(|n| {
            let mut p = Page::blank(in_to_emu(8.5), in_to_emu(11.0));
            p.shapes.push(Shape::new(
                Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(3.0), in_to_emu(0.5)),
                ShapeKind::TextBox { paragraphs: vec![Paragraph::plain(&format!("P{n}"))] },
            ));
            p
        })
        .collect();
    let mut ui = TestUi::with_doc(Document::new("Test", pages));
    ui.h.set_size(eframe::egui::Vec2::new(1500.0, 1400.0));
    ui.wait_for_fonts();
    ui
}

fn order(ui: &TestUi) -> String {
    ui.doc()
        .pages
        .iter()
        .map(|p| match &p.shapes[0].kind {
            ShapeKind::TextBox { paragraphs } => paragraphs[0].text(),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn ignoring(ui: &TestUi) -> Vec<bool> {
    ui.doc().pages.iter().map(|p| p.ignore_master).collect()
}

fn thumb_center(page: usize) -> eframe::egui::Pos2 {
    crate::nav::probe::get().thumbs.into_iter().find(|(i, _, _)| *i == page).expect("thumbnail").1.center()
}

fn enabled(ui: &TestUi, name: &str) -> bool {
    !ui.h.get_by_label(name).accesskit_node().is_disabled()
}

fn open_dialog(ui: &mut TestUi, page: usize, item: &str) {
    ui.right_click_at(thumb_center(page));
    ui.h.get_by_label(item).click();
    ui.settle();
}

fn click(ui: &mut TestUi, label: &str) {
    ui.h.get_by_label(label).click();
    ui.settle();
}

fn set_page_number(ui: &mut TestUi, n: &str) {
    ui.h.get_by_role_and_label(Role::TextInput, "Page number").click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(n);
}

#[test]
fn the_spread_items_are_greyed_for_the_lone_first_page() {
    let mut ui = six_pages();
    ui.right_click_at(thumb_center(0));
    assert!(!enabled(&ui, "Delete Pages of Spread..."), "page 1 has no partner");
    assert!(!enabled(&ui, "Move Pages of Spread..."));
    ui.key(NONE, Key::Escape);
    ui.right_click_at(thumb_center(1));
    assert!(enabled(&ui, "Delete Pages of Spread..."));
    assert!(enabled(&ui, "Move Pages of Spread..."));
    assert!(enabled(&ui, "Delete Page"), "the one-page commands stay");
}

#[test]
fn the_delete_dialog_offers_both_left_or_right_and_names_the_pages() {
    let mut ui = six_pages();
    // Right-click the right-hand page of the spread: the dialog is about the whole spread.
    open_dialog(&mut ui, 2, "Delete Pages of Spread...");
    ui.h.get_by_label("Delete Pages");
    for label in ["Both pages (2 and 3)", "Left page only (2)", "Right page only (3)"] {
        ui.h.get_by_label(label);
    }
    click(&mut ui, "  Cancel  ");
    assert_eq!(ui.page_count(), 6, "cancel changes nothing");
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn delete_left_only_right_only_and_both_each_one_undo_step() {
    for (choice, want) in [
        ("Left page only (2)", "P1 P3 P4 P5 P6"),
        ("Right page only (3)", "P1 P2 P4 P5 P6"),
        ("Both pages (2 and 3)", "P1 P4 P5 P6"),
    ] {
        let mut ui = six_pages();
        open_dialog(&mut ui, 1, "Delete Pages of Spread...");
        click(&mut ui, choice);
        click(&mut ui, "     OK     ");
        assert_eq!(order(&ui), want, "{choice}");
        assert_eq!(ui.undo_steps(), 1, "{choice}: one step");
        ui.undo();
        assert_eq!(order(&ui), "P1 P2 P3 P4 P5 P6", "{choice}: undone");
    }
}

#[test]
fn the_page_in_view_stays_in_view_after_a_delete() {
    let mut ui = six_pages();
    ui.app().go_page(5);
    ui.settle();
    open_dialog(&mut ui, 1, "Delete Pages of Spread...");
    click(&mut ui, "     OK     ");
    assert_eq!(order(&ui), "P1 P4 P5 P6");
    assert_eq!(ui.app().page, 3, "P6 is still shown");
}

#[test]
fn move_the_right_page_after_page_five() {
    let mut ui = six_pages();
    open_dialog(&mut ui, 1, "Move Pages of Spread...");
    ui.h.get_by_label("Move Pages");
    click(&mut ui, "Right page only (3)");
    set_page_number(&mut ui, "5");
    click(&mut ui, "     OK     ");
    assert_eq!(order(&ui), "P1 P2 P4 P5 P3 P6");
    assert_eq!(ui.app().page, 4, "the moved page is shown");
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert_eq!(order(&ui), "P1 P2 P3 P4 P5 P6");
}

#[test]
fn move_both_pages_before_page_one() {
    let mut ui = six_pages();
    open_dialog(&mut ui, 2, "Move Pages of Spread...");
    click(&mut ui, "Before page");
    set_page_number(&mut ui, "1");
    click(&mut ui, "     OK     ");
    assert_eq!(order(&ui), "P2 P3 P1 P4 P5 P6");
    assert_eq!(ui.app().page, 0);
    assert_eq!(ui.undo_steps(), 1);
}

#[test]
fn a_move_target_that_does_not_work_keeps_the_dialog_open_with_a_message() {
    let mut ui = six_pages();
    open_dialog(&mut ui, 1, "Move Pages of Spread...");
    // The default after page is the last page not in the spread (6): valid. Page 3 is one of the pages.
    set_page_number(&mut ui, "3");
    ui.settle();
    ui.h.get_by_label("Page 3 is one of the pages being moved.");
    click(&mut ui, "     OK     ");
    assert_eq!(order(&ui), "P1 P2 P3 P4 P5 P6");
    ui.h.get_by_label("Move Pages");
    // Out of range.
    set_page_number(&mut ui, "9");
    ui.settle();
    ui.h.get_by_label("Type a page number from 1 to 6.");
    click(&mut ui, "     OK     ");
    assert_eq!(ui.undo_steps(), 0);
    // Choosing the left page only makes page 3 a valid target.
    click(&mut ui, "Left page only (2)");
    set_page_number(&mut ui, "3");
    ui.settle();
    click(&mut ui, "     OK     ");
    assert_eq!(order(&ui), "P1 P3 P2 P4 P5 P6");
}

fn master_menu(ui: &mut TestUi, page: usize) {
    ui.right_click_at(thumb_center(page));
    ui.h.get_by_label("Master Pages").click();
    ui.settle();
    ui.h.get_by_label("Master Objects of Spread...").click();
    ui.settle();
}

#[test]
fn hide_the_master_on_the_right_page_only_then_show_it_again() {
    let mut ui = six_pages();
    master_menu(&mut ui, 1);
    ui.h.get_by_label("Master Page Objects");
    click(&mut ui, "Right page only (3)");
    click(&mut ui, "     OK     ");
    assert_eq!(ignoring(&ui), [false, false, true, false, false, false]);
    // The document had no master: it got master A first, then the pages were set (two steps).
    assert_eq!(ui.undo_steps(), 2);
    // Open again: the spread is not all hiding, so "Hide" is still the choice; show both.
    master_menu(&mut ui, 2);
    click(&mut ui, "Left page only (2)");
    click(&mut ui, "     OK     ");
    assert_eq!(ignoring(&ui), [false, true, true, false, false, false]);
    master_menu(&mut ui, 1);
    click(&mut ui, "Show the master page objects");
    click(&mut ui, "     OK     ");
    assert_eq!(ignoring(&ui), [false; 6]);
    ui.undo();
    assert_eq!(ignoring(&ui), [false, true, true, false, false, false]);
}
