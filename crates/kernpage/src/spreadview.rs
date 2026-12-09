//! The two-page spread view: the pages that face each other are shown side by side (page 1
//! stands alone on the right, then 2|3, 4|5, ...). The setting is saved with the publication
//! (`Document::two_page_spread`, spec 4ZA). Editing always happens on the *current page*
//! (`App::page`): the other page of the spread is drawn beside it, and pressing the mouse on
//! it makes it the current page, so rulers and the cursor position measure from the current
//! page. This file holds the switch and the layout arithmetic; the canvas paints.

use crate::app::App;
use eframe::egui::{Pos2, Rect, Ui, Vec2};
use kernpage_core::Command;

/// Offset of a page of the spread from the spread's left edge, in points; `px` is one
/// physical pixel in points (`1 / pixels_per_point`). The right page starts one pixel before
/// the left page ends, so the two pages share a single border line.
pub fn slot_x(page_w: f32, right: bool, px: f32) -> f32 {
    if right {
        page_w - px
    } else {
        0.0
    }
}

/// Width of both pages together.
pub fn span_w(page_w: f32, px: f32) -> f32 {
    2.0 * page_w - px
}

/// `v` moved to the nearest whole physical pixel (`px` as above).
pub fn snap(v: f32, px: f32) -> f32 {
    (v / px).round() * px
}

/// Whether a page (0-based) is on the right of its spread: pages 1, 3, 5, ... (1-based).
pub fn is_right(page: usize) -> bool {
    page % 2 == 0
}

/// Screen rectangles of the pages of the spread that holds `page`, with the spread's
/// top-left corner at `min`. A missing partner (page 1 has no left page, an even page count
/// ends with a lone left page) is left out; its room stays empty.
pub fn page_rects(doc: &kernpage_core::Document, page: usize, min: Pos2, page_px: Vec2, px: f32) -> Vec<(usize, Rect)> {
    let Some((left, right)) = doc.spread_of(page) else {
        return Vec::new();
    };
    let at = |p: usize, right_side: bool| {
        (p, Rect::from_min_size(min + Vec2::new(slot_x(page_px.x, right_side, px), 0.0), page_px))
    };
    left.map(|p| at(p, false)).into_iter().chain(right.map(|p| at(p, true))).collect()
}

impl App {
    /// The saved setting (also true in the Master Page view, where it does not apply).
    pub fn spread_setting(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.doc().two_page_spread)
    }

    /// Whether the canvas shows spreads now.
    pub fn spread_view(&self) -> bool {
        self.master_view.is_none() && self.spread_setting()
    }

    /// View > Two-Page Spread / Single Page.
    pub fn set_spread_view(&mut self, on: bool) {
        if self.master_view.is_some() || self.editor.is_none() || on == self.spread_setting() {
            return;
        }
        self.exec(Command::SetTwoPageSpread { on });
        self.reset_scroll = true;
        self.spread_hits.clear();
    }

    /// A mouse press on the other page of the spread makes it the current page, before the
    /// frame handles the press (so the same press selects or drags a shape there). Uses the
    /// page rectangles of the last frame.
    pub fn spread_press_switch(&mut self, ui: &Ui) {
        if !ui.input(|i| i.pointer.primary_pressed()) {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        // Not when a menu or dialog is over the canvas.
        if ui.ctx().layer_id_at(pos).is_none_or(|l| l != ui.layer_id()) {
            return;
        }
        if let Some(&(_, p)) = self.spread_hits.iter().find(|(r, p)| *p != self.page && r.contains(pos)) {
            self.commit_edit();
            self.page = p;
            self.selection = None;
            self.multi.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_page_overlaps_the_left_border_by_one_pixel() {
        assert_eq!(slot_x(100.0, false, 1.0), 0.0);
        assert_eq!(slot_x(100.0, true, 1.0), 99.0);
        assert_eq!(span_w(100.0, 1.0), 199.0);
        // At 125 % scaling a pixel is 0.8 points.
        assert!((slot_x(100.0, true, 0.8) - 99.2).abs() < 1e-4);
        assert!((snap(10.3, 0.8) - 10.4).abs() < 1e-4);
    }

    #[test]
    fn odd_numbered_pages_are_on_the_right() {
        assert!(is_right(0) && !is_right(1) && !is_right(2 - 1) && is_right(2) && is_right(4));
    }
}
