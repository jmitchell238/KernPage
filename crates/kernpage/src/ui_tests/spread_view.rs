//! The two-page spread view (View > Two-Page Spread): pages side by side on the canvas,
//! grouped thumbnails in the Pages pane, editing on both pages of a spread. Page 1 stands
//! alone on the right; pages 2 and 3, 4 and 5 face each other; page 6 is alone on the left.

use super::support::*;
use eframe::egui::{self, Pos2, Vec2};
use kernpage_core::geometry::{emu_to_px, in_to_emu};
use kernpage_core::{Document, Page, Rect, Shape, ShapeKind};

/// Six pages, each with one rectangle (shape ids 1..=6 in page order) at (1, 1) in, 2 x 1 in.
fn six_pages() -> TestUi {
    let pages = (1..=6)
        .map(|_| {
            let mut p = Page::blank(in_to_emu(8.5), in_to_emu(11.0));
            p.shapes.push(Shape::new(
                Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(2.0), in_to_emu(1.0)),
                ShapeKind::Rectangle,
            ));
            p
        })
        .collect();
    let mut ui = TestUi::with_doc(Document::new("Test", pages));
    ui.h.set_size(Vec2::new(1500.0, 1000.0));
    ui.wait_for_fonts();
    ui
}

fn spread_on(ui: &mut TestUi) {
    ui.click_tab("View");
    ui.click_body("Two-Page Spread");
    ui.settle();
}

fn pages_seen(ui: &TestUi) -> Vec<(usize, egui::Rect)> {
    ui.h.state().probe.pages.clone()
}

fn page_rect(ui: &TestUi, page: usize) -> egui::Rect {
    pages_seen(ui).into_iter().find(|(p, _)| *p == page).expect("page drawn").1
}

fn thumb(page: usize) -> egui::Rect {
    crate::nav::probe::get().thumbs.into_iter().find(|(i, _, _)| *i == page).expect("thumbnail").1
}

/// Screen position of the point (x, y) inches of `page`.
fn at(ui: &TestUi, page: usize, x: f64, y: f64) -> Pos2 {
    let z = ui.h.state().probe.zoom;
    page_rect(ui, page).min + Vec2::new(emu_to_px(in_to_emu(x), z) as f32, emu_to_px(in_to_emu(y), z) as f32)
}

#[test]
fn the_view_button_turns_spreads_on_and_off_and_undo_follows() {
    let mut ui = six_pages();
    assert!(pages_seen(&ui).is_empty(), "single page view draws no spread");
    assert!(ui.body_after_view_tab("Single Page").selected);
    spread_on(&mut ui);
    assert!(ui.doc().two_page_spread);
    assert!(!pages_seen(&ui).is_empty());
    assert!(ui.body("Two-Page Spread").selected && !ui.body("Single Page").selected);
    assert!(ui.can_undo(), "the setting is part of the publication");
    ui.click_body("Single Page");
    assert!(!ui.doc().two_page_spread);
    assert!(pages_seen(&ui).is_empty());
    ui.undo();
    assert!(ui.doc().two_page_spread, "undo brings the spread view back");
}

#[test]
fn the_status_bar_buttons_switch_the_view_too() {
    let mut ui = six_pages();
    let two = ui.ribbon("Two-Page Spread");
    assert!(two.enabled && !two.selected);
    ui.click_ribbon("Two-Page Spread");
    assert!(ui.doc().two_page_spread);
    ui.click_ribbon("Single Page");
    assert!(!ui.doc().two_page_spread);
}

#[test]
fn page_one_stands_alone_on_the_right_and_two_and_three_sit_side_by_side() {
    let mut ui = six_pages();
    spread_on(&mut ui);
    // Page 1: only the right slot is filled.
    let first = pages_seen(&ui);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].0, 0);
    let r1 = first[0].1;
    let canvas_mid = (ui.h.state().probe.ruler_h.expect("ruler").0.min.x + 1500.0) / 2.0;
    assert!(r1.min.x >= canvas_mid - 2.0, "page 1 is on the right of the spread: {r1:?}");
    // Page 2|3.
    ui.app().go_page(1);
    ui.settle();
    let seen = pages_seen(&ui);
    assert_eq!(seen.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [1, 2]);
    let (l, r) = (seen[0].1, seen[1].1);
    assert_eq!(l.min.y, r.min.y);
    assert_eq!(l.size(), r.size());
    // One sharp border: whole pixels, and the right page starts on the left page's last pixel.
    for v in [l.min.x, l.min.y, l.width(), l.height(), r.min.x] {
        assert_eq!(v, v.round(), "pixel-snapped: {v}");
    }
    assert_eq!(r.min.x, l.max.x - 1.0, "the pages share one border line");
    // The page that was page 1 on the right is where page 3 goes: the same slot.
    assert!((r.min.x - r1.min.x).abs() < 1.0, "right slot is the same place on every spread");
    // Page 6 (index 5) is a lone left page.
    ui.app().go_page(5);
    ui.settle();
    let last = pages_seen(&ui);
    assert_eq!(last.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [5]);
    assert!((last[0].1.min.x - l.min.x).abs() < 1.0, "page 6 sits in the left slot");
}

#[test]
fn whole_page_fit_shows_the_whole_spread() {
    let mut ui = six_pages();
    ui.app().go_page(1);
    ui.settle();
    let single = ui.h.state().probe.zoom;
    spread_on(&mut ui);
    let p = ui.h.state().probe.clone();
    assert!(p.zoom <= single * 1.01, "a spread is never zoomed in more than a page: {} vs {single}", p.zoom);
    let (l, r) = (p.pages[0].1, p.pages[1].1);
    let canvas = p.ruler_h.expect("ruler").0;
    assert!(l.min.x >= canvas.min.x && r.max.x <= canvas.max.x, "both pages fit across: {l:?} {r:?} in {canvas:?}");
    assert!(l.min.y >= 0.0 && l.max.y <= 1000.0, "and fit down");
}

#[test]
fn a_shape_on_the_right_hand_page_can_be_selected_and_dragged() {
    let mut ui = six_pages();
    spread_on(&mut ui);
    ui.app().go_page(1);
    ui.settle();
    // Page 3 (index 2) is the right-hand page; the rectangle there has id 3.
    let target = at(&ui, 2, 2.0, 1.5);
    ui.click_at(target);
    assert_eq!(ui.app().page, 2, "pressing on the other page makes it the current page");
    assert_eq!(ui.selected(), vec![3], "the same click selected the shape");
    let before = ui.doc().pages[2].shapes[0].rect;
    // Drag it 48 px right and 24 px down.
    let from = at(&ui, 2, 2.0, 1.5);
    ui.drag(from, from + Vec2::new(48.0, 24.0));
    let now = ui.doc().pages[2].shapes[0].rect;
    let z = ui.h.state().probe.zoom;
    assert!((emu_to_px(now.x - before.x, z) - 48.0).abs() < 1.5, "moved 48 px: {before:?} -> {now:?}");
    assert!((emu_to_px(now.y - before.y, z) - 24.0).abs() < 1.5);
    assert_eq!(ui.doc().pages[1].shapes[0].rect, Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(2.0), in_to_emu(1.0)), "the left page is untouched");
    ui.undo();
    assert_eq!(ui.doc().pages[2].shapes[0].rect, before);
}

#[test]
fn a_drag_that_starts_on_the_left_page_after_working_on_the_right_one_works_too() {
    let mut ui = six_pages();
    spread_on(&mut ui);
    ui.app().go_page(2);
    ui.settle();
    let from = at(&ui, 1, 2.0, 1.5);
    ui.drag(from, from + Vec2::new(30.0, 0.0));
    assert_eq!(ui.app().page, 1);
    let r = ui.doc().pages[1].shapes[0].rect;
    assert!(r.x > in_to_emu(1.0), "page 2's rectangle moved: {r:?}");
    assert_eq!(ui.doc().pages[2].shapes[0].rect.x, in_to_emu(1.0));
}

#[test]
fn rulers_and_the_cursor_position_measure_from_the_current_page() {
    let mut ui = six_pages();
    spread_on(&mut ui);
    ui.app().go_page(1);
    ui.settle();
    let left = page_rect(&ui, 1);
    assert_eq!(ui.h.state().probe.origin, left.min, "the ruler zero is the current page's corner");
    // Hover 1 inch from the right page's left edge: the cursor reads in the current (left)
    // page's coordinates, so it is one inch plus a page width.
    let over = at(&ui, 2, 1.0, 1.0);
    ui.mouse_to(over);
    ui.settle();
    let (x, _) = ui.app().cursor_emu.expect("cursor");
    let want = in_to_emu(8.5) + in_to_emu(1.0) - px_one_page_overlap_emu(&ui);
    assert!((x - want).abs() < in_to_emu(0.05), "cursor x {x} vs {want}");
    // Pressing on the right page makes it the current page: now zero is its corner.
    ui.click_at(at(&ui, 2, 5.0, 8.0));
    assert_eq!(ui.app().page, 2);
    assert_eq!(ui.h.state().probe.origin, page_rect(&ui, 2).min);
}

fn px_one_page_overlap_emu(ui: &TestUi) -> i64 {
    kernpage_core::geometry::px_to_emu(1.0, ui.h.state().probe.zoom)
}

#[test]
fn the_pages_pane_groups_thumbnails_into_spreads() {
    let mut ui = six_pages();
    let single_w = thumb(1).width();
    spread_on(&mut ui);
    let t: Vec<egui::Rect> = (0..6).map(thumb).collect();
    assert!(t[1].width() < single_w, "thumbnails are smaller to fit two across");
    // Page 1 alone, in the right column; 2|3 and 4|5 side by side; 6 alone, in the left column.
    assert!(t[0].min.x > t[1].min.x && (t[0].min.x - t[2].min.x).abs() < 1.0, "page 1 is in the right column");
    assert!(t[1].max.x < t[2].min.x, "page 2 is left of page 3");
    assert_eq!(t[1].min.y, t[2].min.y, "2 and 3 are in one row");
    assert_eq!(t[3].min.y, t[4].min.y, "4 and 5 are in one row");
    assert!(t[0].max.y < t[1].min.y && t[2].max.y < t[3].min.y && t[4].max.y < t[5].min.y, "one row per spread");
    assert!((t[5].min.x - t[1].min.x).abs() < 1.0, "page 6 is in the left column");
    // Clicking the right thumbnail of a spread shows that page.
    ui.click_at(t[4].center());
    assert_eq!(ui.app().page, 4);
    let seen = pages_seen(&ui);
    assert_eq!(seen.iter().map(|(p, _)| *p).collect::<Vec<_>>(), [3, 4]);
    // Back to single page: one thumbnail per row again.
    ui.click_body("Single Page");
    let (a, b) = (thumb(1), thumb(2));
    assert!(b.min.y > a.max.y, "single view lists the pages one under the other");
}

#[test]
fn the_spread_dialogs_are_reachable_from_a_thumbnail_in_spread_view() {
    let mut ui = six_pages();
    spread_on(&mut ui);
    ui.right_click_at(thumb(2).center());
    ui.h.get_by_label("Delete Pages of Spread...").click();
    ui.settle();
    ui.h.get_by_label("Both pages (2 and 3)");
    ui.h.get_by_label("Left page only (2)").click();
    ui.settle();
    ui.h.get_by_label("     OK     ").click();
    ui.settle();
    assert_eq!(ui.page_count(), 5);
    assert!(ui.doc().two_page_spread, "the view setting stays");
    // The pane menu of page 1 (alone in its spread) keeps the greyed spread items.
    ui.right_click_at(thumb(0).center());
    assert!(ui.h.get_by_label("Delete Pages of Spread...").accesskit_node().is_disabled());
}

#[test]
fn single_page_view_keeps_the_one_page_drawing_and_the_old_pane() {
    let mut ui = six_pages();
    ui.app().go_page(1);
    ui.settle();
    assert!(pages_seen(&ui).is_empty());
    let t1 = thumb(1);
    assert_eq!(t1.width(), crate::nav::THUMB_W);
    ui.right_click_at(t1.center());
    assert!(!ui.h.get_by_label("Delete Pages of Spread...").accesskit_node().is_disabled());
}

use egui_kittest::kittest::{NodeT, Queryable};

impl TestUi {
    fn body_after_view_tab(&mut self, name: &str) -> crate::widgets::probe::Seen {
        self.click_tab("View");
        self.body(name)
    }
}
