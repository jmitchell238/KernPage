//! Ruler guides: pulled out of the rulers, moved, removed by dragging back, shown or hidden with
//! View > Guides, and the master page's guides shown (not editable) on its pages.

use super::support::*;
use eframe::egui::{CursorIcon, Pos2};
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{master_surface, Command, GuideAxis, RulerGuide};

const NONE: eframe::egui::Modifiers = eframe::egui::Modifiers::NONE;
const H: GuideAxis = GuideAxis::Horizontal;
const V: GuideAxis = GuideAxis::Vertical;

fn ui() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![rect_shape(1.0, 1.0, 2.0, 1.5)]));
    ui.settle();
    ui
}

fn guides(ui: &TestUi) -> Vec<RulerGuide> {
    ui.doc().pages[0].ruler_guides.clone()
}

/// A point on the top ruler above page x (inches).
fn top_ruler(ui: &TestUi, x: f64) -> Pos2 {
    let r = ui.h.state().probe.ruler_h.expect("rulers shown").0;
    Pos2::new(ui.at_in(x, 0.0).x, r.center().y)
}

/// A point on the left ruler beside page y (inches).
fn left_ruler(ui: &TestUi, y: f64) -> Pos2 {
    let r = ui.h.state().probe.ruler_v.expect("rulers shown").0;
    Pos2::new(r.center().x, ui.at_in(0.0, y).y)
}

fn at(g: GuideAxis, inches: f64) -> RulerGuide {
    RulerGuide { axis: g, position_emu: in_to_emu(inches) }
}

fn assert_guides_near(ui: &TestUi, want: &[(GuideAxis, f64)]) {
    let got = guides(ui);
    assert_eq!(got.len(), want.len(), "{got:?}");
    let tol = in_to_emu(0.03);
    for (g, (axis, inches)) in got.iter().zip(want) {
        assert_eq!(g.axis, *axis);
        assert!((g.position_emu - in_to_emu(*inches)).abs() <= tol, "{g:?} vs {inches}");
    }
}

fn painted(ui: &TestUi) -> Vec<(GuideAxis, bool, f32, eframe::egui::Color32)> {
    ui.h.state().probe.guides.clone()
}

fn add(ui: &mut TestUi, page: usize, g: RulerGuide) {
    ui.app().exec(Command::AddRulerGuide { page, axis: g.axis, position_emu: g.position_emu });
    ui.settle();
}

#[test]
fn dragging_from_the_top_ruler_makes_a_horizontal_guide() {
    let mut ui = ui();
    let from = top_ruler(&ui, 4.0);
    ui.drag(from, ui.at_in(4.0, 5.0));
    assert_guides_near(&ui, &[(H, 5.0)]);
    assert_eq!(ui.undo_steps(), 1);
    assert_eq!(painted(&ui).len(), 1);
}

#[test]
fn dragging_from_the_left_ruler_makes_a_vertical_guide() {
    let mut ui = ui();
    let from = left_ruler(&ui, 4.0);
    ui.drag(from, ui.at_in(3.0, 4.0));
    assert_guides_near(&ui, &[(V, 3.0)]);
    assert_eq!(ui.undo_steps(), 1);
}

#[test]
fn the_new_guide_shows_live_while_dragging_and_undo_removes_it() {
    let mut ui = ui();
    let from = top_ruler(&ui, 4.0);
    ui.drag_begin(from, ui.at_in(4.0, 6.0), NONE);
    assert!(guides(&ui).is_empty(), "nothing is added before the release");
    let live = painted(&ui);
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].0, H);
    assert!((live[0].2 - ui.at_in(0.0, 6.0).y).abs() < 1.5);
    ui.release_primary();
    ui.settle();
    assert_eq!(guides(&ui).len(), 1);
    ui.undo();
    ui.settle();
    assert!(guides(&ui).is_empty());
    assert!(painted(&ui).is_empty());
}

#[test]
fn releasing_over_the_ruler_cancels() {
    let mut ui = ui();
    let from = top_ruler(&ui, 4.0);
    ui.drag_begin(from, ui.at_in(4.0, 3.0), NONE);
    assert_eq!(painted(&ui).len(), 1);
    let back = top_ruler(&ui, 5.0);
    ui.mouse_to(back);
    assert!(painted(&ui).is_empty(), "no line while the pointer is over the ruler");
    ui.release_primary();
    ui.settle();
    assert!(guides(&ui).is_empty());
    assert!(!ui.can_undo());
}

#[test]
fn a_guide_moves_with_one_undo_step() {
    let mut ui = ui();
    add(&mut ui, 0, at(H, 5.0));
    let on = ui.at_in(6.0, 5.0);
    ui.drag_begin(on, ui.at_in(6.0, 7.0), NONE);
    assert!((painted(&ui)[0].2 - ui.at_in(0.0, 7.0).y).abs() < 1.5, "live preview follows the pointer");
    assert_guides_near(&ui, &[(H, 5.0)]);
    ui.release_primary();
    ui.settle();
    assert_guides_near(&ui, &[(H, 7.0)]);
    assert_eq!(ui.undo_steps(), 2, "the add and the move");
    ui.undo();
    ui.settle();
    assert_guides_near(&ui, &[(H, 5.0)]);
}

#[test]
fn hovering_a_guide_shows_a_resize_cursor() {
    let mut ui = ui();
    add(&mut ui, 0, at(H, 5.0));
    add(&mut ui, 0, at(V, 6.0));
    assert_eq!(ui.cursor_icon_at(ui.at_in(2.0, 5.0)), CursorIcon::ResizeRow);
    assert_eq!(ui.cursor_icon_at(ui.at_in(6.0, 9.0)), CursorIcon::ResizeColumn);
    assert_ne!(ui.cursor_icon_at(ui.at_in(2.0, 8.0)), CursorIcon::ResizeRow);
}

#[test]
fn dragging_a_guide_back_to_its_ruler_removes_it() {
    let mut ui = ui();
    add(&mut ui, 0, at(H, 5.0));
    add(&mut ui, 0, at(V, 6.0));
    ui.drag(ui.at_in(2.0, 5.0), top_ruler(&ui, 2.0));
    assert_guides_near(&ui, &[(V, 6.0)]);
    ui.undo();
    ui.settle();
    assert_eq!(guides(&ui).len(), 2);
}

#[test]
fn dragging_a_guide_off_the_page_removes_it() {
    let mut ui = ui();
    add(&mut ui, 0, at(V, 6.0));
    // Past the page's right edge, on the scratch area.
    ui.drag(ui.at_in(6.0, 8.0), ui.at_in(8.5, 8.0) + eframe::egui::vec2(30.0, 0.0));
    assert!(guides(&ui).is_empty());
}

#[test]
fn a_guide_wins_over_a_shape_body_and_a_rubber_band_but_a_selected_handle_wins() {
    let mut ui = ui();
    add(&mut ui, 0, at(H, 5.0));
    ui.drag(ui.at_in(2.0, 5.0), ui.at_in(2.0, 6.0));
    assert!(ui.selected().is_empty());
    assert_guides_near(&ui, &[(H, 6.0)]);
    // A guide through the shape: dragging there moves the guide, not the shape.
    add(&mut ui, 0, at(H, 1.75));
    let before = ui.rect_of(1);
    assert_eq!(ui.cursor_icon_at(ui.at_in(2.0, 1.75)), CursorIcon::ResizeRow);
    ui.drag(ui.at_in(2.0, 1.75), ui.at_in(2.0, 2.0));
    assert_eq!(ui.rect_of(1), before, "the shape stayed");
    assert!(guides(&ui).iter().any(|g| (g.position_emu - in_to_emu(2.0)).abs() < in_to_emu(0.03)));
    // With the shape selected, its handle (the bottom-right corner) wins over a guide there.
    ui.click_at(ui.center_of(1));
    add(&mut ui, 0, at(V, 3.0));
    let corner = ui.corner_of(1, 1, 1);
    ui.drag(corner, corner + eframe::egui::vec2(20.0, 20.0));
    assert_ne!(ui.rect_of(1), before, "the handle resized the shape");
    assert!(guides(&ui).iter().any(|g| g.axis == V && g.position_emu == in_to_emu(3.0)));
}

#[test]
fn every_guide_of_a_multi_guide_file_is_drawn_in_the_guide_colour() {
    let mut ui = TestUi::with_pub_sample("gen/guide-multi.pub");
    ui.settle();
    let seen = painted(&ui);
    assert_eq!(seen.len(), 5, "{seen:?}");
    assert!(seen.iter().all(|(_, master, _, c)| !*master && *c == super::super::canvas::ruler_guide_colour()));
    assert_eq!(seen.iter().filter(|g| g.0 == V).count(), 3);
    assert_eq!(seen.iter().filter(|g| g.0 == H).count(), 2);
}

#[test]
fn guides_are_hidden_when_guides_are_off() {
    let mut ui = ui();
    add(&mut ui, 0, at(H, 5.0));
    assert_eq!(painted(&ui).len(), 1);
    ui.app().show.guides = false;
    ui.settle();
    assert!(painted(&ui).is_empty());
    // And they cannot be created or grabbed meanwhile.
    ui.drag(top_ruler(&ui, 4.0), ui.at_in(4.0, 3.0));
    ui.drag(ui.at_in(6.0, 5.0), ui.at_in(6.0, 7.0));
    assert_guides_near(&ui, &[(H, 5.0)]);
    ui.app().show.guides = true;
    ui.settle();
    assert_eq!(painted(&ui).len(), 1);
}

#[test]
fn guide_lines_are_one_physical_pixel_on_pixel_centres() {
    let mut ui = ui();
    add(&mut ui, 0, at(H, 5.37));
    add(&mut ui, 0, at(V, 3.21));
    let ppp = ui.h.ctx.pixels_per_point();
    for (_, _, c, _) in painted(&ui) {
        let px = c * ppp;
        assert!((px.fract() - 0.5).abs() < 1e-3, "{c} -> {px}");
    }
}

#[test]
fn master_guides_show_on_pages_but_cannot_be_dragged() {
    let mut ui = ui();
    ui.app().exec(Command::EnsureMaster);
    ui.settle();
    let m = master_surface(0, false);
    add(&mut ui, m, at(V, 4.0));
    add(&mut ui, 0, at(H, 2.0));
    let seen = painted(&ui);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen.iter().any(|(a, master, _, _)| *a == V && *master));
    assert!(seen.iter().any(|(a, master, _, _)| *a == H && !*master));
    let before = ui.doc().masters[0].ruler_guides.clone();
    assert_ne!(ui.cursor_icon_at(ui.at_in(4.0, 8.0)), CursorIcon::ResizeColumn);
    ui.drag(ui.at_in(4.0, 8.0), ui.at_in(6.0, 8.0));
    assert_eq!(ui.doc().masters[0].ruler_guides, before);
}

#[test]
fn in_the_master_view_the_masters_guides_are_editable() {
    let mut ui = ui();
    ui.app().enter_master_view(None);
    ui.settle();
    let from = left_ruler(&ui, 4.0);
    ui.drag(from, ui.at_in(3.0, 4.0));
    let g = &ui.doc().masters[0].ruler_guides;
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].axis, V);
    ui.drag(ui.at_in(3.0, 8.0), ui.at_in(5.0, 8.0));
    assert!((ui.doc().masters[0].ruler_guides[0].position_emu - in_to_emu(5.0)).abs() < in_to_emu(0.03));
    assert!(ui.doc().pages[0].ruler_guides.is_empty());
}
