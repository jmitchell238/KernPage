//! Drawing a page or master page background (spec 4Y) on the canvas and in the thumbnails.

use crate::render::{color, PageView};
use eframe::egui::{self, epaint::Vertex, Color32, Context, Mesh, Pos2, Vec2};
use kernpage_core::{BgColor, PageBackground, PictureFormat};

/// The colour as drawn: its RGB value.
fn shade(c: BgColor) -> Color32 {
    color(c.rgb)
}

/// A colour blended with white paper: `transparency` 0 keeps it, 1 is white.
pub fn blend_white(c: Color32, transparency: f32) -> Color32 {
    let t = transparency.clamp(0.0, 1.0);
    let mix = |v: u8| (f32::from(v) * (1.0 - t) + 255.0 * t).round() as u8;
    Color32::from_rgb(mix(c.r()), mix(c.g()), mix(c.b()))
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Where along a gradient of `angle_deg` the point `p` of `rect` lies: 0 at the start (the
/// fore colour), 1 at the end. Angle 0 runs down the page, -90 to the right.
pub fn gradient_t(rect: egui::Rect, angle_deg: f32, p: Pos2) -> f32 {
    let a = angle_deg.to_radians();
    let d = Vec2::new(-a.sin(), a.cos());
    let len = (rect.width() * d.x).abs() + (rect.height() * d.y).abs();
    if len <= f32::EPSILON {
        return 0.0;
    }
    (((p - rect.center()).dot(d)) / len + 0.5).clamp(0.0, 1.0)
}

impl PageView<'_> {
    /// Draw `bg` over the page whose top-left corner is `self.origin` and whose size is
    /// `page_emu`, under everything else.
    pub fn draw_background(&mut self, ctx: &Context, bg: &PageBackground, page_emu: (i64, i64)) {
        let rect = egui::Rect::from_min_size(
            self.origin,
            Vec2::new(self.px(page_emu.0), self.px(page_emu.1)),
        );
        #[cfg(test)]
        probe::with(|p| p.push((rect, bg.clone())));
        let painter = self.painter;
        match bg {
            PageBackground::Solid {
                color,
                transparency,
            } => {
                painter.rect_filled(rect, 0.0, blend_white(shade(*color), *transparency));
            }
            PageBackground::Gradient {
                fore,
                back,
                angle_deg,
            } => {
                // Colours interpolate linearly across a triangle, as the gradient does, so the
                // four corners are enough.
                let (fore, back) = (shade(*fore), shade(*back));
                let mut mesh = Mesh::default();
                for corner in [
                    rect.left_top(),
                    rect.right_top(),
                    rect.right_bottom(),
                    rect.left_bottom(),
                ] {
                    mesh.vertices.push(Vertex {
                        pos: corner,
                        uv: egui::epaint::WHITE_UV,
                        color: lerp(fore, back, gradient_t(rect, *angle_deg, corner)),
                    });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                painter.add(egui::Shape::mesh(mesh));
            }
            PageBackground::Picture { data, format } => {
                if matches!(format, PictureFormat::Wmf | PictureFormat::Emf) {
                    if let Some(pic) = self.pics.get_meta(ctx, data) {
                        let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
                        pic.draw(&clipped, self.fonts, rect, &|p| p, 0.0);
                    }
                } else if let Some(tex) = self.pics.get(ctx, data) {
                    let uv = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                    painter.image(tex.id(), rect, uv, Color32::WHITE);
                }
            }
            PageBackground::Tiled { data, .. } => {
                if let Some(tex) = self.pics.get_repeat(ctx, data) {
                    // The picture at its natural size: its pixels at the resolution it names.
                    let dpi = pub_format::background::natural_dpi(data);
                    let emu = |px: f32| (f64::from(px) * 914_400.0 / f64::from(dpi)).round() as i64;
                    let size = tex.size_vec2();
                    let tile =
                        Vec2::new(self.px(emu(size.x)).max(1.0), self.px(emu(size.y)).max(1.0));
                    let uv = egui::Rect::from_min_max(
                        Pos2::ZERO,
                        Pos2::new(rect.width() / tile.x, rect.height() / tile.y),
                    );
                    painter.image(tex.id(), rect, uv, Color32::WHITE);
                }
            }
            PageBackground::Pattern { fore, back, data } => {
                let (fore, back) = (shade(*fore), shade(*back));
                match self.pics.pattern(ctx, data, fore, back) {
                    Some((tex, cell)) => {
                        // One pattern pixel is one pixel at 96 dpi.
                        let tile = Vec2::new(
                            self.px(cell.0 as i64 * 9525).max(1.0),
                            self.px(cell.1 as i64 * 9525).max(1.0),
                        );
                        let uv = egui::Rect::from_min_max(
                            Pos2::ZERO,
                            Pos2::new(rect.width() / tile.x, rect.height() / tile.y),
                        );
                        painter.image(tex.id(), rect, uv, Color32::WHITE);
                    }
                    // A bitmap we cannot read: the fore colour.
                    None => {
                        painter.rect_filled(rect, 0.0, fore);
                    }
                }
            }
        }
    }
}

/// Test-only record of the backgrounds drawn since the last [`probe::clear`]: the screen rectangle
/// of the page they covered and the background.
#[cfg(test)]
pub mod probe {
    use eframe::egui::Rect;
    use kernpage_core::PageBackground;
    use std::cell::RefCell;

    thread_local! {
        static DRAWN: RefCell<Vec<(Rect, PageBackground)>> = const { RefCell::new(Vec::new()) };
    }

    pub fn clear() {
        DRAWN.with(|d| d.borrow_mut().clear());
    }

    pub fn drawn() -> Vec<(Rect, PageBackground)> {
        DRAWN.with(|d| d.borrow().clone())
    }

    pub(crate) fn with(f: impl FnOnce(&mut Vec<(Rect, PageBackground)>)) {
        DRAWN.with(|d| f(&mut d.borrow_mut()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gradient_runs_down_at_angle_0_and_right_at_minus_90() {
        let r = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 200.0));
        let is = |got: f32, want: f32| (got - want).abs() < 1e-5;
        assert!(is(gradient_t(r, 0.0, r.center_top()), 0.0));
        assert!(is(gradient_t(r, 0.0, r.center_bottom()), 1.0));
        assert!(is(gradient_t(r, 0.0, r.center()), 0.5));
        assert!(is(gradient_t(r, -90.0, r.left_center()), 0.0));
        assert!(is(gradient_t(r, -90.0, r.right_center()), 1.0));
        // The side edges do not change with the position down the page at angle 0.
        assert!(is(
            gradient_t(r, 0.0, r.left_top()),
            gradient_t(r, 0.0, r.right_top())
        ));
    }

    #[test]
    fn transparency_blends_with_white() {
        let red = Color32::from_rgb(255, 0, 0);
        assert_eq!(blend_white(red, 0.0), red);
        assert_eq!(blend_white(red, 1.0), Color32::WHITE);
        assert_eq!(blend_white(red, 0.5), Color32::from_rgb(255, 128, 128));
    }
}
