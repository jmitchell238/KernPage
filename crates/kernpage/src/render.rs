//! Drawing document shapes with egui (used by the page view and the thumbnails).

use crate::fontmgr::FontMgr;
use crate::metapic::MetaPic;
use eframe::egui::{
    self, text::LayoutJob, Align, Color32, Context, FontId, Painter, Pos2, Stroke, StrokeKind,
    TextFormat, TextureHandle, Vec2,
};
use kernpage_core::geometry::{emu_to_px, pt_to_px};
use kernpage_core::wrap::free_spans;
use kernpage_core::{
    Align as PAlign, LineSpacing, ParaSpacing, Paragraph, PictureFormat, Rect, Rgb, Shape,
    ShapeKind,
};
use pub_format::wrap::Poly;
use std::collections::HashMap;
use std::sync::Arc;

/// Fallback text inset in points, for a box whose margins are not known.
pub const INSET_PT: f64 = 3.6;
/// Extra space between a box's margin and its text (see `pub2pdf::TEXT_PAD_PT`).
pub const TEXT_PAD_PT: f64 = 0.72;

/// Where text starts inside a shape (left, top, right, bottom) in screen pixels at `zoom`:
/// the box's own text-frame margins plus the 0.72 pt Publisher adds (same as the PDF export).
pub fn shape_inset_px(shape: &kernpage_core::Shape, zoom: f64) -> [f32; 4] {
    shape
        .inset_emu
        .map(|e| (emu_to_px(e, zoom) + pt_to_px(TEXT_PAD_PT, zoom)) as f32)
}
/// Largest picture edge uploaded as a texture.
const MAX_TEXTURE_EDGE: u32 = 2048;
/// Pictures come from untrusted files: refuse more than this many pixels per side and more than
/// this much decoder memory (security audit PW-SEC-002), instead of trusting the header.
pub const MAX_PICTURE_EDGE: u32 = 16_384;
pub const MAX_PICTURE_ALLOC: u64 = 256 << 20;

/// Decode a PNG/JPEG with explicit dimension and memory limits. `None` for anything unreadable
/// or over the limits.
pub fn decode_picture(data: &[u8]) -> Option<image::DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_EDGE);
    limits.max_image_height = Some(MAX_PICTURE_EDGE);
    limits.max_alloc = Some(MAX_PICTURE_ALLOC);
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    reader.limits(limits);
    reader.decode().ok()
}

#[cfg(test)]
mod picture_limit_tests {
    use super::*;

    fn png_with_size(w: u32, h: u32) -> Vec<u8> {
        // A valid PNG signature + IHDR claiming w x h, then no pixel data: a decoder that
        // trusted the header would try to allocate w*h*4 bytes.
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        v.extend_from_slice(&(ihdr.len() as u32).to_be_bytes());
        let mut chunk = b"IHDR".to_vec();
        chunk.extend_from_slice(&ihdr);
        v.extend_from_slice(&chunk);
        v.extend_from_slice(&crc32(&chunk).to_be_bytes());
        v
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    #[test]
    fn a_picture_claiming_huge_dimensions_is_refused_without_allocating() {
        assert!(decode_picture(&png_with_size(60_000, 60_000)).is_none());
        assert!(decode_picture(&png_with_size(u32::MAX >> 1, 4)).is_none());
        assert!(decode_picture(&png_with_size(16_384, 16_384)).is_none()); // in range, but no data
    }

    #[test]
    fn junk_and_empty_pictures_are_refused() {
        assert!(decode_picture(&[]).is_none());
        assert!(decode_picture(b"not an image").is_none());
    }

    #[test]
    fn a_small_real_png_still_decodes() {
        let png = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packaging/windows/icon/png-master/256.png")).unwrap();
        let img = decode_picture(&png).expect("icon decodes");
        assert_eq!((img.width(), img.height()), (256, 256));
    }
}

pub fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

/// Decoded pictures, keyed by the address of their shared byte buffer. Clear it when the
/// document is replaced (addresses may be reused).
#[derive(Default)]
pub struct PictureCache {
    map: HashMap<usize, Option<TextureHandle>>,
    /// Metafile clip art, converted once per picture (zoom-independent).
    metas: HashMap<usize, Option<Arc<MetaPic>>>,
    /// Pictures that repeat (a tiled page background).
    repeating: HashMap<usize, Option<TextureHandle>>,
    /// Pattern bitmaps of a page background with their fore and back colours, and their size.
    patterns: HashMap<(usize, [u8; 6]), Option<(TextureHandle, (usize, usize))>>,
}

impl PictureCache {
    pub fn clear(&mut self) {
        self.map.clear();
        self.metas.clear();
        self.repeating.clear();
        self.patterns.clear();
    }

    /// The picture as a texture that repeats when drawn over more than its own size.
    pub(crate) fn get_repeat(&mut self, ctx: &Context, data: &Arc<Vec<u8>>) -> Option<TextureHandle> {
        let key = Arc::as_ptr(data) as usize;
        self.repeating
            .entry(key)
            .or_insert_with(|| {
                let img = decode_picture(data)?;
                let img = if img.width().max(img.height()) > MAX_TEXTURE_EDGE {
                    img.thumbnail(MAX_TEXTURE_EDGE, MAX_TEXTURE_EDGE)
                } else {
                    img
                };
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                Some(ctx.load_texture(format!("tile{key}"), ci, egui::TextureOptions::LINEAR_REPEAT))
            })
            .clone()
    }

    /// A one-bit pattern bitmap drawn with `fore` (0 bits) and `back` (1 bits), as a texture that
    /// repeats, and its size in pixels. `None` when the bitmap cannot be read.
    pub(crate) fn pattern(
        &mut self,
        ctx: &Context,
        data: &Arc<Vec<u8>>,
        fore: Color32,
        back: Color32,
    ) -> Option<(TextureHandle, (usize, usize))> {
        let key = (
            Arc::as_ptr(data) as usize,
            [fore.r(), fore.g(), fore.b(), back.r(), back.g(), back.b()],
        );
        self.patterns
            .entry(key)
            .or_insert_with(|| {
                let (w, h, mask) = pub_format::background::pattern_mask(data)?;
                let pixels = mask.iter().map(|&f| if f { fore } else { back }).collect();
                let ci = egui::ColorImage { size: [w, h], source_size: Vec2::new(w as f32, h as f32), pixels };
                let name = format!("pattern{}-{:?}", key.0, key.1);
                Some((ctx.load_texture(name, ci, egui::TextureOptions::NEAREST_REPEAT), (w, h)))
            })
            .clone()
    }

    pub(crate) fn get_meta(&mut self, ctx: &Context, data: &Arc<Vec<u8>>) -> Option<Arc<MetaPic>> {
        let key = Arc::as_ptr(data) as usize;
        self.metas
            .entry(key)
            .or_insert_with(|| {
                let mf = metafile::parse(data).ok()?;
                Some(Arc::new(MetaPic::build(ctx, &mf, key)))
            })
            .clone()
    }

    pub(crate) fn get(&mut self, ctx: &Context, data: &Arc<Vec<u8>>) -> Option<TextureHandle> {
        let key = Arc::as_ptr(data) as usize;
        self.map
            .entry(key)
            .or_insert_with(|| {
                let img = decode_picture(data)?;
                let img = if img.width().max(img.height()) > MAX_TEXTURE_EDGE {
                    img.thumbnail(MAX_TEXTURE_EDGE, MAX_TEXTURE_EDGE)
                } else {
                    img
                };
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                Some(ctx.load_texture(format!("pic{key}"), ci, egui::TextureOptions::LINEAR))
            })
            .clone()
    }
}

/// Everything needed to draw one page.
pub struct PageView<'a> {
    pub painter: &'a Painter,
    pub fonts: &'a FontMgr,
    pub pics: &'a mut PictureCache,
    /// Screen position of the page's top-left corner.
    pub origin: Pos2,
    pub zoom: f64,
    /// Draw a thin outline around text boxes (View > Boundaries).
    pub boundaries: bool,
    /// The page's shapes in z-order, for text wrap around objects (spec 4K).
    pub shapes: &'a [Shape],
    /// The table cell being edited in place (only that cell's text is hidden).
    pub editing_cell: Option<usize>,
    /// The document's linked-text stories, so a list that runs on from one frame into the
    /// next keeps counting (empty: every frame numbers on its own).
    pub stories: &'a [kernpage_core::Story],
}

impl PageView<'_> {
    pub fn px(&self, emu: i64) -> f32 {
        emu_to_px(emu, self.zoom) as f32
    }

    pub fn screen_rect(&self, r: Rect) -> egui::Rect {
        let min = self.origin + Vec2::new(self.px(r.x), self.px(r.y));
        egui::Rect::from_min_size(min, Vec2::new(self.px(r.w), self.px(r.h)))
    }

    /// Draw `shape`, optionally at a different rectangle (during a drag). When
    /// `hide_text` is set the shape's text is not drawn (an editor is over it). A rotated
    /// shape (spec 4H) is drawn in its unrotated rectangle, then turned about its centre.
    /// Draw the master page's shapes (spec 4T.6): behind the page's own shapes, with a
    /// page-number field showing `number`. Text wrap around the master's shapes is not
    /// applied (~).
    pub fn draw_master(&mut self, ctx: &Context, master: &[&Shape], number: &str) {
        let saved = std::mem::take(&mut self.shapes);
        for s in master.iter().copied() {
            self.draw_shape_numbered(ctx, s, number);
        }
        self.shapes = saved;
    }

    /// [`Self::draw_shape`] with page-number fields showing `number`.
    pub fn draw_shape_numbered(&mut self, ctx: &Context, shape: &Shape, number: &str) {
        match shape.with_page_number(number) {
            Some(s) => self.draw_shape(ctx, &s, None, false),
            None => self.draw_shape(ctx, shape, None, false),
        }
    }

    pub fn draw_shape(&mut self, ctx: &Context, shape: &Shape, at: Option<Rect>, hide_text: bool) {
        let rect = self.screen_rect(at.unwrap_or(shape.rect));
        let turn = (shape.rotation_deg.rem_euclid(360.0) != 0.0).then(|| Turn {
            centre: rect.center(),
            angle: shape.rotation_deg.to_radians(),
        });
        let stroke = shape
            .line
            .map(|l| Stroke::new(self.px(l.width_emu).max(0.75), color(l.color)));
        let painter = self.painter;
        match &shape.kind {
            ShapeKind::TextBox { paragraphs } => {
                if let Some(f) = shape.fill {
                    self.fill_rect(turn, rect, color(f));
                }
                if let Some(s) = stroke {
                    self.stroke_rect(turn, rect, s);
                } else if self.boundaries {
                    let s = Stroke::new(1.0, Color32::from_gray(190));
                    let corners = [
                        rect.left_top(),
                        rect.right_top(),
                        rect.right_bottom(),
                        rect.left_bottom(),
                        rect.left_top(),
                    ]
                    .map(|p| turn.map_or(p, |t| t.pt(p)));
                    for seg in egui::Shape::dashed_line(&corners, s, 3.0, 3.0) {
                        painter.add(seg);
                    }
                }
                if !hide_text {
                    let labels = frame_labels(self.stories, shape.id, paragraphs);
                    let cols = Columns {
                        count: shape.columns.max(1) as usize,
                        gap: self.px(shape.column_gap_emu),
                    };
                    // Text wrap (spec 4K): one-column, unrotated boxes that are not being
                    // dragged; other boxes ignore wrapping objects for now.
                    let obstacles = if turn.is_none() && cols.count <= 1 && at.is_none() {
                        kernpage_core::wrap::obstacles(self.shapes, shape.id)
                    } else {
                        Vec::new()
                    };
                    if !shape.text_direction.is_horizontal() {
                        let (r2, t2, ins) =
                            rotated_text_frame(rect, turn, shape_inset_px(shape, self.zoom), shape.text_direction);
                        self.draw_text(ctx, r2, paragraphs, &labels, Some(t2), Columns::default(), ins, shape.vertical_align);
                    } else if obstacles.is_empty() {
                        self.draw_text(ctx, rect, paragraphs, &labels, turn, cols, shape_inset_px(shape, self.zoom), shape.vertical_align);
                    } else {
                        self.draw_wrapped(rect, paragraphs, &labels, &obstacles, shape_inset_px(shape, self.zoom));
                    }
                }
            }
            ShapeKind::Picture {
                data,
                format: PictureFormat::Wmf | PictureFormat::Emf,
                ..
            } if self.pics.get_meta(ctx, data).is_some() => {
                if let Some(pic) = self.pics.get_meta(ctx, data) {
                    let xf = |p: Pos2| turn.map_or(p, |t| t.pt(p));
                    let angle = turn.map_or(0.0, |t| t.angle);
                    // Unturned pictures are clipped to their frame.
                    let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
                    let target = if turn.is_none() { &clipped } else { painter };
                    pic.draw(target, self.fonts, rect, &xf, angle);
                }
            }
            ShapeKind::Picture { data, .. } => match self.pics.get(ctx, data) {
                Some(tex) => self.image(turn, rect, tex.id()),
                None => {
                    self.fill_rect(turn, rect, Color32::from_gray(225));
                    let gray = Stroke::new(1.0, Color32::GRAY);
                    self.stroke_rect(turn, rect, gray);
                    let t = |p: Pos2| turn.map_or(p, |t| t.pt(p));
                    painter.line_segment([t(rect.left_top()), t(rect.right_bottom())], gray);
                    painter.line_segment([t(rect.right_top()), t(rect.left_bottom())], gray);
                }
            },
            // A group draws nothing; its members draw themselves.
            ShapeKind::Group => {}
            ShapeKind::Rectangle if shape.corner.is_some() => {
                let radius = (shape.corner_radius_pt() * f64::from(pt_to_px(1.0, self.zoom) as f32)) as f32;
                let pts = rounded_points(rect, radius, turn);
                if let Some(f) = shape.fill {
                    painter.add(egui::Shape::convex_polygon(pts.clone(), color(f), Stroke::NONE));
                }
                if let Some(s) = stroke {
                    painter.add(egui::Shape::closed_line(pts, s));
                }
            }
            ShapeKind::Rectangle => {
                if let Some(f) = shape.fill {
                    self.fill_rect(turn, rect, color(f));
                }
                if let Some(s) = stroke {
                    self.stroke_rect(turn, rect, s);
                }
            }
            ShapeKind::Ellipse => {
                if turn.is_some() {
                    let pts = ellipse_points(rect, turn);
                    if let Some(f) = shape.fill {
                        painter.add(egui::Shape::convex_polygon(
                            pts.clone(),
                            color(f),
                            Stroke::NONE,
                        ));
                    }
                    if let Some(s) = stroke {
                        painter.add(egui::Shape::closed_line(pts, s));
                    }
                } else {
                    if let Some(f) = shape.fill {
                        painter.add(egui::Shape::ellipse_filled(
                            rect.center(),
                            rect.size() / 2.0,
                            color(f),
                        ));
                    }
                    if let Some(s) = stroke {
                        painter.add(egui::Shape::ellipse_stroke(
                            rect.center(),
                            rect.size() / 2.0,
                            s,
                        ));
                    }
                }
            }
            ShapeKind::Line => {
                let s = stroke.unwrap_or(Stroke::new(1.0, Color32::BLACK));
                let t = |p: Pos2| turn.map_or(p, |t| t.pt(p));
                let (a, b) = if shape.flip_h != shape.flip_v {
                    (rect.left_bottom(), rect.right_top())
                } else {
                    (rect.left_top(), rect.right_bottom())
                };
                painter.line_segment([t(a), t(b)], s);
            }
            ShapeKind::Table {
                rows,
                cols,
                col_widths_emu,
                row_heights_emu,
                cells,
                ..
            } => {
                let (rows, cols) = (
                    (*rows).clamp(1, 1000) as usize,
                    (*cols).clamp(1, 1000) as usize,
                );
                if let Some(f) = shape.fill {
                    self.fill_rect(turn, rect, color(f));
                }
                // A table whose line is 0 wide has no grid (only fills, rules and text).
                let no_grid = shape.line.is_some_and(|l| l.width_emu == 0);
                let grid = Stroke::new(
                    (pt_to_px(0.75, self.zoom) as f32).max(0.75),
                    stroke.map_or(Color32::BLACK, |s| s.color),
                );
                // Cumulative cell edges in pixels from the table's top-left: the stored
                // sizes when present, else equal cells filling the frame.
                let edges = |sizes: &[i64], n: usize, total: f32| -> Vec<f32> {
                    let mut e = vec![0.0f32];
                    for i in 0..n {
                        let step = if sizes.len() == n {
                            emu_to_px(sizes[i], self.zoom) as f32
                        } else {
                            total / n as f32
                        };
                        e.push(e[i] + step);
                    }
                    e
                };
                let xs = edges(col_widths_emu, cols, rect.width());
                let ys = edges(row_heights_emu, rows, rect.height());
                for r in 0..rows {
                    for c in 0..cols {
                        // A merged cell (or a group cell of a filled repeating table) covers
                        // the rows below it and the columns to its right; the cells it covers
                        // draw nothing.
                        let span = cells.get(r * cols + c).map_or(1, |c| c.row_span);
                        if span == 0 {
                            continue;
                        }
                        let last = (r + span as usize).min(rows);
                        let across = cells.get(r * cols + c).map_or(1, |c| c.col_span.max(1));
                        let last_col = (c + across as usize).min(cols);
                        let cell_rect = egui::Rect::from_min_max(
                            rect.min + Vec2::new(xs[c], ys[r]),
                            rect.min + Vec2::new(xs[last_col], ys[last]),
                        );
                        if !no_grid {
                            self.stroke_rect(turn, cell_rect, grid);
                        }
                        if hide_text && self.editing_cell.is_none_or(|e| e == r * cols + c) {
                            continue;
                        }
                        if let Some(cell) = cells.get(r * cols + c) {
                            let inset = cell.margins_emu.map(|m| emu_to_px(m, self.zoom) as f32);
                            if !cell.text_direction.is_horizontal() && turn.is_none() {
                                let (r2, t2, ins) = rotated_text_frame(cell_rect, None, inset, cell.text_direction);
                                let labels = kernpage_core::text::list_labels(&cell.paragraphs);
                                self.draw_text_inset(ctx, r2, &cell.paragraphs, &labels, Some(t2), Columns::default(), ins, Default::default());
                            } else {
                                let labels = kernpage_core::text::list_labels(&cell.paragraphs);
                                self.draw_text_inset(
                                    ctx,
                                    cell_rect,
                                    &cell.paragraphs,
                                    &labels,
                                    turn,
                                    Columns::default(),
                                    inset,
                                    Default::default(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn fill_rect(&self, turn: Option<Turn>, rect: egui::Rect, col: Color32) {
        match turn {
            None => {
                self.painter.rect_filled(rect, 0.0, col);
            }
            Some(t) => {
                self.painter.add(egui::Shape::convex_polygon(
                    t.corners(rect),
                    col,
                    Stroke::NONE,
                ));
            }
        }
    }

    fn stroke_rect(&self, turn: Option<Turn>, rect: egui::Rect, s: Stroke) {
        match turn {
            None => {
                self.painter.rect_stroke(rect, 0.0, s, StrokeKind::Middle);
            }
            Some(t) => {
                self.painter
                    .add(egui::Shape::closed_line(t.corners(rect), s));
            }
        }
    }

    fn image(&self, turn: Option<Turn>, rect: egui::Rect, tex: egui::TextureId) {
        let uv = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        match turn {
            None => {
                self.painter.image(tex, rect, uv, Color32::WHITE);
            }
            Some(t) => {
                let mut mesh = egui::Mesh::with_texture(tex);
                let uvs = [
                    uv.left_top(),
                    uv.right_top(),
                    uv.right_bottom(),
                    uv.left_bottom(),
                ];
                for (pos, uv) in t.corners(rect).into_iter().zip(uvs) {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos,
                        uv,
                        color: Color32::WHITE,
                    });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                self.painter.add(egui::Shape::mesh(mesh));
            }
        }
    }

    /// Lay out and draw paragraphs inside `rect`, in `cols` text columns (spec 4I). The
    /// text is clipped to the column; a turned shape is not clipped and keeps one column.
    fn draw_text(
        &self,
        ctx: &Context,
        rect: egui::Rect,
        paragraphs: &[Paragraph],
        labels: &[Option<String>],
        turn: Option<Turn>,
        cols: Columns,
        inset: [f32; 4],
        valign: kernpage_core::VerticalAlign,
    ) {
        self.draw_text_inset(ctx, rect, paragraphs, labels, turn, cols, inset, valign);
    }

    /// Text of a one-column, unrotated box flowed around `obstacles` (spec 4K; regions in
    /// page points, see `kernpage_core::wrap`): each line's band is cut into free pieces,
    /// text fills the pieces left to right on the same baseline, then the next line.
    fn draw_wrapped(
        &self,
        rect: egui::Rect,
        paragraphs: &[Paragraph],
        labels: &[Option<String>],
        obstacles: &[Poly],
        inset: [f32; 4],
    ) {
        let k = pt_to_px(1.0, self.zoom) as f32;
        let width = (rect.width() - inset[0] - inset[2]).max(1.0);
        let height = (rect.height() - inset[1] - inset[3]).max(0.0);
        let (left, top) = (rect.min.x + inset[0], rect.min.y + inset[1]);
        let base = self
            .painter
            .with_clip_rect(rect.intersect(self.painter.clip_rect()));
        let mut row_height = |f: &FontId| base.fonts_mut(|fv| fv.row_height(f));
        let to_pt = |p: Pos2| ((p.x - self.origin.x) / k, (p.y - self.origin.y) / k);
        let mut y = 0.0f32;
        for (pi, p) in paragraphs.iter().enumerate() {
            y += pt_to_px(f64::from(p.spacing.space_before_pt), self.zoom) as f32;
            let mut cur = p.clone();
            // spec: ? no rule for the narrowest usable piece; about half an em.
            let min_piece = 0.5 * p.base_run().size_pt;
            // Indents and the list label (spec 4R): the first line starts at its own
            // indent, the label hangs before it.
            let label_g = labels[pi].as_deref().map(|text| {
                let (text, font_id, col) = self.label_style(p, text);
                base.layout_no_wrap(text, font_id, col)
            });
            let geom = indent_layout(
                p.indents,
                width,
                label_g.as_ref().map(|g| g.size().x),
                self.zoom,
            );
            let right_pt = p.indents.right_pt.max(0.0);
            let mut first_line = true;
            let mut first = true;
            while first || !cur.text().is_empty() {
                first = false;
                if y > height {
                    return;
                }
                let (indent_px, line_w) = if first_line {
                    (geom.first_x, geom.first_w)
                } else {
                    (geom.rest_x, geom.rest_w)
                };
                let probe = base.layout_job(paragraph_job(
                    self.fonts,
                    &cur,
                    line_w,
                    self.zoom,
                    &mut row_height,
                    &mut |f, t| base.layout_no_wrap(t.to_owned(), f.clone(), Color32::WHITE).size().x,
                ));
                let line_h = probe.rows.first().map_or(0.0, |r| r.height());
                let (x0, y0) = to_pt(Pos2::new(left, top + y));
                let y1 = y0 + line_h / k;
                let spans = free_spans(
                    obstacles,
                    y0,
                    y1,
                    x0 + indent_px / k,
                    (x0 + width / k - right_pt).max(x0 + indent_px / k),
                    min_piece,
                );
                if spans.is_empty() {
                    // Nothing free in this band: try the next one down.
                    y += line_h.max(1.0);
                    continue;
                }
                let chars: Vec<char> = cur.text().chars().collect();
                let mut used = 0usize;
                let mut placed: Vec<(f32, f32, Arc<egui::Galley>)> = Vec::new();
                for fallback in [false, true] {
                    if !placed.is_empty() {
                        break;
                    }
                    for &(a, b) in &spans {
                        let wpx = (b - a) * k;
                        let rest = skip_chars(&cur, used);
                        if rest.text().is_empty() {
                            break;
                        }
                        let g = base.layout_job(paragraph_job(
                            self.fonts,
                            &rest,
                            wpx,
                            self.zoom,
                            &mut row_height,
                            &mut |f, t| base.layout_no_wrap(t.to_owned(), f.clone(), Color32::WHITE).size().x,
                        ));
                        let Some(n) = g.rows.first().map(|r| r.char_count_including_newline().0)
                        else {
                            continue;
                        };
                        let end = used + n;
                        // A first word that fits no piece waits for a wider one.
                        let mid_word = spans.len() > 1
                            && !fallback
                            && end < chars.len()
                            && end > 0
                            && chars[end - 1] != ' '
                            && chars[end] != ' '
                            && chars[used] != ' '
                            && !chars[used..end].contains(&' ');
                        if mid_word {
                            continue;
                        }
                        placed.push((a, b, g));
                        used = end;
                    }
                }
                for (a, b, g) in &placed {
                    let (sx0, sx1) = (self.origin.x + a * k, self.origin.x + b * k);
                    let anchor = match p.align {
                        PAlign::Center => (sx1 - sx0) / 2.0,
                        PAlign::Right => sx1 - sx0,
                        _ => 0.0,
                    };
                    let row_h = g.rows.first().map_or(0.0, |r| r.height());
                    let band = egui::Rect::from_min_max(
                        Pos2::new(sx0, top + y),
                        Pos2::new(sx1, top + y + row_h),
                    );
                    let painter = self
                        .painter
                        .with_clip_rect(band.intersect(base.clip_rect()));
                    let gp = Pos2::new(sx0 + anchor, top + y);
                    painter.galley(gp, g.clone(), Color32::BLACK);
                    paint_underlines(&painter, g, gp, None);
                }
                if let (true, Some(lg), Some((a, _, _))) = (first_line, &label_g, placed.first()) {
                    // The label hangs left of the first piece, level with its line.
                    let lx = self.origin.x + a * k - (geom.first_x - geom.label_x);
                    let dy = (line_h - lg.size().y).max(0.0);
                    base.galley(Pos2::new(lx, top + y + dy), lg.clone(), Color32::BLACK);
                }
                first_line = false;
                if used == 0 {
                    // Empty paragraph (or nothing fit): one empty line.
                    y += line_h;
                    break;
                }
                cur = skip_chars(&cur, used);
                y += line_h;
            }
            y += pt_to_px(f64::from(p.spacing.space_after_pt), self.zoom) as f32;
        }
    }

    /// The galleys of a paragraph with indents or a list (spec 4R), placed in a column of
    /// width `wrap` whose paragraph top is `y`, and the paragraph's height: the label at
    /// the first-line position, the first line, then the other lines laid out at the
    /// left indent (a hanging indent has the lines after the first start at the text).
    fn indented_galleys(
        &self,
        painter: &Painter,
        p: &Paragraph,
        label: Option<&str>,
        wrap: f32,
        y: f32,
    ) -> (Vec<(Pos2, Arc<egui::Galley>)>, f32) {
        let label_galley = label.map(|text| {
            let (text, font_id, col) = self.label_style(p, text);
            painter.layout_no_wrap(text, font_id, col)
        });
        let geom = indent_layout(
            p.indents,
            wrap,
            label_galley.as_ref().map(|g| g.size().x),
            self.zoom,
        );
        let mut parts = Vec::new();
        let anchor = |x: f32, w: f32| match p.align {
            PAlign::Center => x + w / 2.0,
            PAlign::Right => x + w,
            _ => x,
        };
        // The first line, laid out at its own width; a paragraph of more rows is cut after
        // its first row and the rest laid out again at the left indent.
        let k = pt_to_px(1.0, self.zoom) as f32;
        let (full, full_marks) = self.layout_p(painter, p, geom.first_w, geom.first_x / k, geom.rest_x / k);
        let (first, rest, first_marks) = match full.rows.get(1) {
            None => (full, None, full_marks),
            Some(_) => {
                let n = full.rows[0].char_count_including_newline().0;
                let mut head = take_chars(p, n);
                // The row's own line end is not part of the line.
                if let Some(r) = head.runs.last_mut() {
                    if r.text.ends_with('\n') {
                        r.text.pop();
                    }
                }
                let (first, marks) =
                    self.layout_p(painter, &head, geom.first_w, geom.first_x / k, geom.rest_x / k);
                // Cut alone, the first row would be a last line and stay unstretched. In a
                // justified paragraph (no tabs) keep the first row of the full layout, which
                // is stretched to the full width like the PDF does.
                let (first, marks) = if p.align == PAlign::Justify
                    && full_marks.is_empty()
                    && !full.rows[0].ends_with_newline
                {
                    let mut g = (*full).clone();
                    g.rows.truncate(1);
                    g.rect = g.rows[0].rect();
                    (Arc::new(g), marks)
                } else {
                    (first, marks)
                };
                let (rest, _) = self.layout_p(
                    painter,
                    &skip_chars(p, n),
                    geom.rest_w,
                    geom.rest_x / k,
                    geom.rest_x / k,
                );
                (first, Some(rest), marks)
            }
        };
        let first_h = first.size().y;
        if let Some(g) = label_galley {
            // Bottom-aligned with the first line (a bigger or smaller bullet shares its
            // baseline closely enough).
            let dy = (first_h - g.size().y).max(0.0);
            parts.push((Pos2::new(geom.label_x, y + dy), g));
        }
        let first_at = Pos2::new(anchor(geom.first_x, geom.first_w), y);
        parts.extend(crate::tabtext::leader_galleys(painter, &first, first_at, &first_marks));
        parts.push((first_at, first));
        let mut h = first_h;
        if let Some(rest) = rest {
            let rest_h = rest.size().y;
            parts.push((Pos2::new(anchor(geom.rest_x, geom.rest_w), y + first_h), rest));
            h += rest_h;
        }
        (parts, h)
    }

    /// A paragraph with a drop cap (spec 4W) as galleys placed in a column of width `wrap`
    /// whose paragraph top is `y`, and the paragraph's height. The first letters are drawn
    /// large (the cap spans `lines` lines from the top of the first line's capitals to the
    /// baseline of line `lines - raised`); the first `lines - raised` lines start after the
    /// cap and a gap of 0.1 in; the rest of the lines use the whole column. `None` (the
    /// paragraph is drawn plainly) for a list paragraph, one with indents, or no text.
    fn drop_cap_galleys(
        &self,
        painter: &Painter,
        p: &Paragraph,
        wrap: f32,
        y: f32,
    ) -> Option<(Vec<(Pos2, Arc<egui::Galley>)>, f32)> {
        let dc = p.drop_cap.clone()?.clamped();
        if p.list.is_some() || p.indents != kernpage_core::ParaIndents::default() {
            return None;
        }
        let shown = |c: &char| !matches!(c, '\r' | '\n');
        let total: usize = p.runs.iter().map(|r| r.text.chars().filter(shown).count()).sum();
        if total == 0 {
            return None;
        }
        let letters = (dc.letters as usize).min(total);
        let k = pt_to_px(1.0, self.zoom) as f32;
        let first_run = p.base_run();
        let cap_text: String = take_chars(p, letters)
            .runs
            .iter()
            .flat_map(|r| r.text.chars())
            .filter(shown)
            .collect();
        let mut rest = skip_chars(p, letters);
        if rest.runs.is_empty() {
            rest.runs.push(first_run.with_text(""));
        }
        // The line height and baseline of the body text.
        let (probe, _) = self.layout_p(painter, &rest, wrap, 0.0, 0.0);
        let line_h = probe.rows.first().map_or(0.0, |r| r.height()).max(1.0);
        let asc = probe
            .rows
            .first()
            .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(0.8 * line_h);
        let body_px = pt_to_px(f64::from(first_run.size_pt), self.zoom) as f32;
        let cap_px = (dc.lines - 1) as f32 * line_h / CAP_HEIGHT_EM + body_px;
        let font = dc.font.as_deref().unwrap_or(first_run.font.as_str());
        let col = match dc.color {
            Some(c) => {
                let [r, g, b] = c.to_rgb(None);
                color(Rgb(r, g, b))
            }
            None => color(first_run.color),
        };
        let cap = painter.layout_no_wrap(
            cap_text,
            self.fonts
                .font_id(font, dc.bold || first_run.bold, dc.italic || first_run.italic, cap_px),
            col,
        );
        let gap = DROP_CAP_GAP_PT * k;
        let (cap_w, in_w) = (cap.size().x + gap, (wrap - cap.size().x - gap).max(1.0));
        let anchor = |x: f32, w: f32| match p.align {
            PAlign::Center => x + w / 2.0,
            PAlign::Right => x + w,
            _ => x,
        };
        let m = dc.indented_lines() as usize;
        let (full, _) = self.layout_p(painter, &rest, in_w, 0.0, 0.0);
        let (first, tail) = if full.rows.len() <= m {
            (full, None)
        } else {
            let n: usize = full.rows[..m].iter().map(|r| r.char_count_including_newline().0).sum();
            let mut head = take_chars(&rest, n);
            if let Some(r) = head.runs.last_mut() {
                if r.text.ends_with('\n') {
                    r.text.pop();
                }
            }
            let first = if p.align == PAlign::Justify {
                // Cut alone, the rows would be last lines and stay unstretched.
                let mut g = (*full).clone();
                g.rows.truncate(m);
                g.rect = egui::Rect::from_min_max(
                    g.rows[0].rect().min,
                    Pos2::new(g.rows[0].rect().max.x, g.rows[m - 1].rect().max.y),
                );
                Arc::new(g)
            } else {
                self.layout_p(painter, &head, in_w, 0.0, 0.0).0
            };
            (first, Some(self.layout_p(painter, &skip_chars(&rest, n), wrap, 0.0, 0.0).0))
        };
        let above = dc.raised as f32 * line_h;
        let top = y + above;
        let baseline = top + (dc.lines - dc.raised - 1) as f32 * line_h + asc;
        let cap_asc = cap
            .rows
            .first()
            .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(0.8 * cap.size().y);
        let mut parts = vec![(Pos2::new(0.0, baseline - cap_asc), cap)];
        let first_h = first.size().y;
        parts.push((Pos2::new(anchor(cap_w, in_w), top), first));
        let mut h = above + first_h;
        if let Some(tail) = tail {
            let tail_h = tail.size().y;
            parts.push((Pos2::new(anchor(0.0, wrap), top + first_h), tail));
            h += tail_h;
        }
        // Room for the cap itself when the text has fewer lines than the cap is tall.
        h = h.max(baseline - y + 0.25 * cap_px);
        Some((parts, h))
    }

    /// One paragraph's galley with its tab stops applied, and the leaders to draw. `origin_pt`
    /// / `rest_pt` are where the first line / later lines of text start (points from the edge).
    fn layout_p(
        &self,
        painter: &Painter,
        p: &Paragraph,
        wrap: f32,
        origin_pt: f32,
        rest_pt: f32,
    ) -> (Arc<egui::Galley>, Vec<crate::tabtext::LeaderMark>) {
        let mut row_height = |f: &FontId| painter.fonts_mut(|fv| fv.row_height(f));
        let mut width = |f: &FontId, t: &str| {
            painter.layout_no_wrap(t.to_owned(), f.clone(), Color32::WHITE).size().x
        };
        let job = paragraph_job(self.fonts, p, wrap, self.zoom, &mut row_height, &mut width);
        let (job, marks) =
            crate::tabtext::tabbed_job(job, p, origin_pt, rest_pt, self.zoom, &mut width);
        (stretch_galley(painter.layout_job(job)), marks)
    }

    /// The text, font and colour a list label of `p` is drawn in: a bullet in its own font
    /// and size (a symbol-encoded font's code becomes Unicode, drawn in the text font), a
    /// number in the text style of the paragraph's last run.
    fn label_style(&self, p: &Paragraph, text: &str) -> (String, FontId, Color32) {
        let run = p.runs.last().cloned().unwrap_or_else(|| p.base_run());
        let size_px = |pt: f32| pt_to_px(f64::from(pt), self.zoom) as f32;
        match &p.list {
            Some(l) if l.kind.is_bullet() => {
                let font = if l.bullet_font.is_empty() || pub_format::is_symbol_font(&l.bullet_font)
                {
                    run.font.as_str()
                } else {
                    l.bullet_font.as_str()
                };
                let ch = pub_format::bullet_display_char(l.bullet_char, &l.bullet_font);
                let pt = l.bullet_size_pt.filter(|s| *s > 0.0).unwrap_or(run.size_pt);
                (
                    ch.to_string(),
                    self.fonts.font_id(font, false, false, size_px(pt)),
                    color(run.color),
                )
            }
            _ => (
                text.to_owned(),
                self.fonts
                    .font_id(&run.font, run.bold, run.italic, size_px(run.size_pt)),
                color(run.color),
            ),
        }
    }

    /// [`Self::draw_text`] with an explicit text inset in screen pixels.
    fn draw_text_inset(
        &self,
        _ctx: &Context,
        rect: egui::Rect,
        paragraphs: &[Paragraph],
        labels: &[Option<String>],
        turn: Option<Turn>,
        cols: Columns,
        inset: [f32; 4],
        valign: kernpage_core::VerticalAlign,
    ) {
        let n = if turn.is_some() { 1 } else { cols.count.max(1) };
        let inner_w = (rect.width() - inset[0] - inset[2]).max(1.0);
        let wrap = ((inner_w - (n - 1) as f32 * cols.gap) / n as f32).max(1.0);
        let height = (rect.height() - inset[1] - inset[3]).max(0.0);
        let base = self
            .painter
            .with_clip_rect(rect.intersect(self.painter.clip_rect()));
        let clipped = if turn.is_some() { self.painter } else { &base };

        // Lay the story out as one strip of width `wrap`; `rows` holds the strip y of
        // every row bottom so a column can end on a whole line.
        let mut placed: Vec<(Pos2, Arc<egui::Galley>)> = Vec::new();
        let mut y = 0.0f32;
        let mut last_after = 0.0f32;
        for (pi, p) in paragraphs.iter().enumerate() {
            // Spec 3.6: space before + lines + space after; line height is a multiple of
            // the font's row height or an exact size.
            y += pt_to_px(f64::from(p.spacing.space_before_pt), self.zoom) as f32;
            let cap = if n == 1 && turn.is_none() && p.drop_cap.is_some() {
                self.drop_cap_galleys(clipped, p, wrap, y)
            } else {
                None
            };
            let h = if let Some((parts, h)) = cap {
                placed.extend(parts);
                h
            } else if is_indented(p) {
                let (parts, h) = self.indented_galleys(clipped, p, labels[pi].as_deref(), wrap, y);
                placed.extend(parts);
                h
            } else {
                let (galley, marks) = self.layout_p(clipped, p, wrap, 0.0, 0.0);
                // The alignment anchor of a galley is the point it is placed at.
                let x = match p.align {
                    PAlign::Center => wrap / 2.0,
                    PAlign::Right => wrap,
                    _ => 0.0,
                };
                let h = galley.size().y;
                let at = Pos2::new(x, y);
                for (pos, g) in crate::tabtext::leader_galleys(clipped, &galley, at, &marks) {
                    placed.push((pos, g));
                }
                placed.push((at, galley));
                h
            };
            last_after = pt_to_px(f64::from(p.spacing.space_after_pt), self.zoom) as f32;
            y += h + last_after;
            if n == 1 && y > height {
                break;
            }
            if n > 1 && y > height * n as f32 {
                break;
            }
        }
        // Vertical alignment (spec 4V): a one-column, unturned box moves the whole text block
        // down; text taller than the area stays at the top.
        let drop = if n == 1 && turn.is_none() {
            let room = (height - (y - last_after)).max(0.0);
            match valign {
                kernpage_core::VerticalAlign::Top => 0.0,
                kernpage_core::VerticalAlign::Center => room / 2.0,
                kernpage_core::VerticalAlign::Bottom => room,
            }
        } else {
            0.0
        };
        let mut row_bottoms: Vec<f32> = Vec::new();
        for (pos, g) in &placed {
            row_bottoms.extend(g.rows.iter().map(|r| pos.y + r.max_y()));
        }

        let mut start = 0.0f32;
        for c in 0..n {
            // This column ends at the last row bottom that fits; it may not fit at all
            // for the last column, which just clips.
            let limit = start + height;
            let end = if c + 1 < n {
                row_bottoms
                    .iter()
                    .copied()
                    .filter(|&b| b > start && b <= limit + 0.5)
                    .fold(start, f32::max)
            } else {
                limit
            };
            let col_left = rect.min.x + inset[0] + c as f32 * (wrap + cols.gap);
            let col_top = rect.min.y + inset[1];
            let col_clip = if turn.is_some() {
                None
            } else {
                Some(egui::Rect::from_min_max(
                    Pos2::new(col_left, col_top),
                    Pos2::new(col_left + wrap, col_top + height),
                ))
            };
            for (pos, g) in &placed {
                let (top, bottom) = (pos.y, pos.y + g.size().y);
                if bottom < start || top > end {
                    continue;
                }
                let at = Pos2::new(col_left + pos.x, col_top + pos.y - start + drop);
                match (turn, col_clip) {
                    (Some(t), _) => {
                        self.painter.add(
                            egui::epaint::TextShape::new(t.pt(at), g.clone(), Color32::BLACK)
                                .with_angle(t.angle),
                        );
                        paint_underlines(self.painter, g, at, Some(t));
                    }
                    (None, Some(clip)) => {
                        // Clip to the whole line band of this column.
                        let band = egui::Rect::from_min_max(
                            clip.min,
                            Pos2::new(clip.max.x, col_top + (end - start)),
                        );
                        let p = self
                            .painter
                            .with_clip_rect(band.intersect(base.clip_rect()));
                        p.galley(at, g.clone(), Color32::BLACK);
                        paint_underlines(&p, g, at, None);
                    }
                    (None, None) => {}
                }
            }
            start = end;
        }
    }
}

/// Height of a capital letter as a fraction of the font size (an average over common fonts),
/// used to size a drop cap.
const CAP_HEIGHT_EM: f32 = 0.72;
/// Distance between a drop cap and the text beside it, points (0.1 in).
const DROP_CAP_GAP_PT: f32 = 7.2;

/// The list label of each paragraph a frame shows. A frame of a linked story takes them
/// from the whole story, so a numbered list carries on across frames as it does in the
/// PDF export (the first paragraph of a frame that starts mid-paragraph has no label).
fn frame_labels(
    stories: &[kernpage_core::Story],
    id: kernpage_core::ShapeId,
    paragraphs: &[Paragraph],
) -> Vec<Option<String>> {
    let own = || kernpage_core::text::list_labels(paragraphs);
    let Some(story) = stories.iter().find(|s| s.frames.contains(&id)) else {
        return own();
    };
    let Some(i) = story.frame_index(id) else {
        return own();
    };
    let start = story.start_of(i);
    let all = kernpage_core::text::list_labels(&story.paragraphs);
    let Some(mut labels) = all.get(start.0..).and_then(|a| a.get(..paragraphs.len())).map(<[_]>::to_vec)
    else {
        return own();
    };
    if start.1 > 0 {
        if let Some(first) = labels.first_mut() {
            *first = None;
        }
    }
    labels
}

/// Whether a paragraph needs the indented layout: it is in a list or has any indent.
fn is_indented(p: &Paragraph) -> bool {
    p.list.is_some() || p.indents != kernpage_core::ParaIndents::default()
}

/// Where the parts of an indented paragraph go, in pixels from the column's left edge, and
/// how wide the first line and the other lines are (spec 4R; the same rule as the PDF,
/// [`pub_format::line_starts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IndentLayout {
    /// The list label.
    pub label_x: f32,
    /// The first line's text and the width it may fill.
    pub first_x: f32,
    pub first_w: f32,
    /// The lines after the first: they start at the left indent, not at the label.
    pub rest_x: f32,
    pub rest_w: f32,
}

/// The [`IndentLayout`] of a paragraph with `indents` in a column `wrap` pixels wide;
/// `label_w` is the width in pixels of its list label, if it has one.
pub fn indent_layout(
    indents: kernpage_core::ParaIndents,
    wrap: f32,
    label_w: Option<f32>,
    zoom: f64,
) -> IndentLayout {
    let k = pt_to_px(1.0, zoom) as f32;
    let s = pub_format::line_starts(indents, label_w.map(|w| w / k));
    let width = |x: f32| (wrap - (x + s.right) * k).max(1.0);
    IndentLayout {
        label_x: s.label_x * k,
        first_x: s.first_x * k,
        first_w: width(s.first_x),
        rest_x: s.rest_x * k,
        rest_w: width(s.rest_x),
    }
}

/// The first `n` characters of the paragraph (runs keep their formatting).
fn take_chars(p: &Paragraph, mut n: usize) -> Paragraph {
    let mut out = p.clone();
    out.runs.clear();
    for r in &p.runs {
        if n == 0 {
            break;
        }
        let len = r.text.chars().count();
        out.runs
            .push(r.with_text(&r.text.chars().take(n).collect::<String>()));
        n = n.saturating_sub(len);
    }
    if out.runs.is_empty() {
        out.runs.extend(p.runs.first().map(|r| r.with_text("")));
    }
    out
}

/// The paragraph without its first `n` characters (runs keep their formatting).
fn skip_chars(p: &Paragraph, mut n: usize) -> Paragraph {
    let mut out = p.clone();
    out.runs.clear();
    for r in &p.runs {
        let len = r.text.chars().count();
        if n >= len {
            n -= len;
            continue;
        }
        out.runs
            .push(r.with_text(&r.text.chars().skip(n).collect::<String>()));
        n = 0;
    }
    out
}

/// A rotation of a drawn shape about its centre, in screen space (angle clockwise, radians).
#[derive(Clone, Copy)]
pub struct Turn {
    pub centre: Pos2,
    pub angle: f32,
}

impl Turn {
    fn pt(&self, p: Pos2) -> Pos2 {
        self.centre + egui::emath::Rot2::from_angle(self.angle) * (p - self.centre)
    }

    /// Corners of `rect` (top-left first, clockwise), turned.
    fn corners(&self, rect: egui::Rect) -> Vec<Pos2> {
        [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ]
        .into_iter()
        .map(|p| self.pt(p))
        .collect()
    }
}

/// Text columns of a box: count and gap in pixels (spec 4I).
#[derive(Clone, Copy)]
struct Columns {
    count: usize,
    gap: f32,
}

impl Default for Columns {
    fn default() -> Self {
        Columns { count: 1, gap: 0.0 }
    }
}

/// The frame text of a box turned 90 degrees clockwise is laid out in: the box's rectangle
/// with width and height swapped about its centre, turned a quarter more than the box, and
/// the box's insets going round with it (the box's top inset becomes the layout's left).
/// For 270 degrees ([`kernpage_core::TextDirection::Rotate270`]) the quarter turn goes the other
/// way (lines run bottom to top, the first line at the left) and the layout's left inset is
/// the box's bottom one.
pub fn rotated_text_frame(
    rect: egui::Rect,
    turn: Option<Turn>,
    inset: [f32; 4],
    dir: kernpage_core::TextDirection,
) -> (egui::Rect, Turn, [f32; 4]) {
    let c = rect.center();
    let r2 = egui::Rect::from_center_size(c, Vec2::new(rect.height(), rect.width()));
    let base = turn.map_or(0.0, |t| t.angle);
    if dir == kernpage_core::TextDirection::Rotate270 {
        let angle = base - std::f32::consts::FRAC_PI_2;
        return (r2, Turn { centre: c, angle }, [inset[3], inset[0], inset[1], inset[2]]);
    }
    let angle = base + std::f32::consts::FRAC_PI_2;
    (r2, Turn { centre: c, angle }, [inset[1], inset[2], inset[3], inset[0]])
}

/// The outline of `rect` with corners of `radius` pixels, turned.
pub fn rounded_points(rect: egui::Rect, radius: f32, turn: Option<Turn>) -> Vec<Pos2> {
    const STEPS: usize = 12;
    let r = radius.clamp(0.0, rect.width().min(rect.height()) / 2.0);
    let corners = [
        (Pos2::new(rect.max.x - r, rect.min.y + r), -std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0),
        (Pos2::new(rect.min.x + r, rect.max.y - r), std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.min.x + r, rect.min.y + r), std::f32::consts::PI),
    ];
    let mut pts = Vec::new();
    for (c, a0) in corners {
        for i in 0..=STEPS {
            let a = a0 + std::f32::consts::FRAC_PI_2 * i as f32 / STEPS as f32;
            let p = c + Vec2::new(r * a.cos(), r * a.sin());
            pts.push(turn.map_or(p, |t| t.pt(p)));
        }
    }
    pts
}

/// Points around an ellipse inscribed in `rect`, turned.
fn ellipse_points(rect: egui::Rect, turn: Option<Turn>) -> Vec<Pos2> {
    const STEPS: usize = 64;
    let (c, r) = (rect.center(), rect.size() / 2.0);
    (0..STEPS)
        .map(|i| {
            let a = i as f32 / STEPS as f32 * std::f32::consts::TAU;
            let p = c + Vec2::new(r.x * a.cos(), r.y * a.sin());
            turn.map_or(p, |t| t.pt(p))
        })
        .collect()
}

/// Line height in pixels for a run whose font has natural row height `natural`.
fn line_height_px(sp: &ParaSpacing, natural: f32, zoom: f64) -> f32 {
    match sp.line {
        LineSpacing::Multiple(k) => k * natural,
        LineSpacing::Exactly(pt) => pt_to_px(f64::from(pt), zoom) as f32,
        LineSpacing::Unknown(_) => 1.19 * natural,
    }
}

/// Marks an underlined run in a layout job. A zero-width stroke is skipped by egui, which
/// would draw the line at the bottom of the row; [`underline_segments`] reads the mark and
/// draws the line near the baseline instead.
pub fn underline_mark(on: bool, col: Color32) -> Stroke {
    if on {
        Stroke::new(0.0, col)
    } else {
        Stroke::NONE
    }
}

/// One underline line segment in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnderlineSeg {
    pub from: Pos2,
    pub to: Pos2,
    pub width: f32,
    pub color: Color32,
}

/// Distance of an underline below the baseline, in em (the same as the PDF export).
pub const UNDERLINE_OFFSET_EM: f32 = 0.145;
/// Underline thickness, in em (the same as the PDF export).
pub const UNDERLINE_THICKNESS_EM: f32 = 0.066;

type OpenSeg = (usize, f32, f32, f32);

/// The underline segments of `galley` placed at `at`: one per underlined stretch of a row,
/// just below the baseline, scaled with the (script) font size of the run. Trailing spaces
/// of an underlined run are included.
pub fn underline_segments(galley: &egui::Galley, at: Pos2) -> Vec<UnderlineSeg> {
    let job = &galley.job;
    // Run of each char: the section whose byte range holds it.
    let sec_of: Vec<usize> = job
        .text
        .char_indices()
        .map(|(byte, _)| {
            job.sections
                .iter()
                .position(|sec| sec.byte_range.contains(&egui::text::ByteIndex(byte)))
                .unwrap_or(0)
        })
        .collect();
    let mut out = Vec::new();
    let mut char_ix = 0usize;
    for row in &galley.rows {
        let mut cur: Option<OpenSeg> = None; // section, x0, x1, baseline y
        let flush = |cur: &mut Option<OpenSeg>, out: &mut Vec<UnderlineSeg>| {
            if let Some((sec, x0, x1, by)) = cur.take() {
                let f = &job.sections[sec].format;
                let size = f.font_id.size;
                let y = at.y + row.pos.y + by + UNDERLINE_OFFSET_EM * size;
                out.push(UnderlineSeg {
                    from: Pos2::new(at.x + row.pos.x + x0, y),
                    to: Pos2::new(at.x + row.pos.x + x1, y),
                    width: (UNDERLINE_THICKNESS_EM * size).max(1.0),
                    color: f.underline.color,
                });
            }
        };
        for g in &row.glyphs {
            let sec = sec_of.get(char_ix).copied();
            char_ix += 1;
            let under = sec.filter(|&s| {
                let u = job.sections[s].format.underline;
                u != Stroke::NONE && u.width <= 0.0
            });
            match (under, &mut cur) {
                (Some(s), Some(c)) if c.0 == s && (c.3 - g.pos.y).abs() < 0.01 => {
                    c.2 = g.pos.x + g.advance_width;
                }
                (Some(s), _) => {
                    flush(&mut cur, &mut out);
                    cur = Some((s, g.pos.x, g.pos.x + g.advance_width, g.pos.y));
                }
                (None, _) => flush(&mut cur, &mut out),
            }
        }
        flush(&mut cur, &mut out);
        if row.ends_with_newline {
            char_ix += 1;
        }
    }
    out
}

/// Draw the underlines of `galley` placed at `at`; `turn` maps the points of a turned shape.
fn paint_underlines(painter: &Painter, galley: &egui::Galley, at: Pos2, turn: Option<Turn>) {
    for u in underline_segments(galley, at) {
        let map = |p: Pos2| turn.map_or(p, |t| t.pt(p));
        painter.line_segment([map(u.from), map(u.to)], Stroke::new(u.width, u.color));
    }
}

/// [`paint_underlines`] for the text editor's galley.
pub fn paint_edit_underlines(painter: &Painter, galley: &egui::Galley, at: Pos2) {
    paint_underlines(painter, galley, at, None);
}

/// The font a run is drawn in: superscript and subscript use 0.65 x the nominal size.
pub fn script_font(fonts: &FontMgr, r: &kernpage_core::Run, zoom: f64, nominal: FontId) -> FontId {
    if r.script == kernpage_core::Script::Normal {
        return nominal;
    }
    let px = pt_to_px(f64::from(r.size_pt * r.script.size_factor()), zoom) as f32;
    fonts.font_id(&r.font, r.bold, r.italic, px)
}

/// Append `r` to `job` as shown: in capitals under All Caps and Small Caps, the letters that were
/// lower case at SMALL_CAPS_FACTOR (0.8, measured) of the size under Small Caps. The same characters as `r.text`, one for one.
pub fn append_run(
    job: &mut LayoutJob,
    r: &kernpage_core::Run,
    fmt: TextFormat,
    width: &mut dyn FnMut(&FontId, &str) -> f32,
) {
    // Pixels per point of this run, from the font size it was given.
    let px_per_pt = fmt.font_id.size / (r.size_pt * r.script.size_factor()).max(1.0);
    let scale = r.spacing.scaling_pct / 100.0;
    let segments: Vec<(String, f32)> = if r.caps == kernpage_core::Caps::None {
        vec![(r.text.clone(), 1.0)]
    } else {
        r.display_segments()
    };
    for (seg, factor) in segments {
        let mut f = fmt.clone();
        f.font_id.size *= factor;
        f.extra_letter_spacing = letter_spacing_px(r, f.font_id.size, px_per_pt);
        if (scale - 1.0).abs() < 1e-4 {
            job.append(&seg, 0.0, f);
            continue;
        }
        // Scaling stretches each letter: every character is its own section whose gap grows by
        // (scale - 1) x its advance, so the line breaks where the PDF breaks it, and the section
        // carries the factor for `stretch_galley`, which widens the drawn letter.
        f.expand_bg = scale;
        for ch in seg.chars() {
            let mut one = f.clone();
            if !ch.is_control() {
                one.extra_letter_spacing += (scale - 1.0) * width(&f.font_id, &ch.to_string());
            }
            job.append(&ch.to_string(), 0.0, one);
        }
    }
}

/// Stretch the letters of scaled runs (spec 4X): the advances are already wider (see
/// [`append_run`]); this widens each drawn letter by the same factor and its logical advance with
/// it. egui cannot do it itself, so the glyph quads of the finished galley are edited. The factor
/// is carried in the section's `expand_bg`, which this program never uses for a background.
pub fn stretch_galley(galley: Arc<egui::Galley>) -> Arc<egui::Galley> {
    let scale_of = |g: &egui::Galley| -> Vec<(std::ops::Range<usize>, f32)> {
        g.job
            .sections
            .iter()
            .filter(|s| (s.format.expand_bg - 1.0).abs() > 1e-4)
            .map(|s| (s.byte_range.start.0..s.byte_range.end.0, s.format.expand_bg))
            .collect()
    };
    let scaled = scale_of(&galley);
    if scaled.is_empty() {
        return galley;
    }
    let mut galley = galley;
    let g = Arc::make_mut(&mut galley);
    let text = g.job.text.clone();
    let byte_of: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
    let mut at = 0usize;
    let mut bounds = egui::Rect::NOTHING;
    for placed in &mut g.rows {
        let row = Arc::make_mut(&mut placed.row);
        let range = row.visuals.glyph_vertex_range.clone();
        for glyph in &mut row.glyphs {
            let byte = byte_of.get(at).copied().unwrap_or(usize::MAX);
            at += 1;
            let Some((_, s)) = scaled.iter().find(|(r, _)| r.contains(&byte)) else {
                continue;
            };
            glyph.advance_width *= s;
            let first = glyph.first_vertex as usize;
            if glyph.uv_rect.is_nothing() || first < range.start || first + 4 > range.end {
                continue;
            }
            let verts = &mut row.visuals.mesh.vertices[first..first + 4];
            // The bottom left corner is the unslanted left edge, also for italics.
            let left = verts[2].pos.x;
            for v in verts {
                v.pos.x = left + (v.pos.x - left) * s;
            }
        }
        row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
        bounds |= row.visuals.mesh_bounds.translate(placed.pos.to_vec2());
    }
    g.mesh_bounds = bounds;
    galley
}

/// The font's average character width in em that tracking scales (spec 4X: the OS/2
/// `xAvgCharWidth`; here the value of the standard-font family the name maps to).
fn avg_char_em(font: &str) -> f32 {
    let f = font.to_ascii_lowercase();
    const MONO: [&str; 4] = ["courier", "consolas", "lucida console", "monaco"];
    const SERIF: [&str; 11] = [
        "times",
        "georgia",
        "cambria",
        "garamond",
        "palatino",
        "book antiqua",
        "bookman",
        "century",
        "constantia",
        "baskerville",
        "serif",
    ];
    if MONO.iter().any(|m| f.contains(m)) {
        0.6
    } else if SERIF.iter().any(|s| f.contains(s)) && !f.contains("sans") {
        0.401
    } else {
        0.441
    }
}

/// Extra space after each character, in pixels, for a run drawn at `size_px`: tracking and kerning
/// as in the PDF. Scaling is not included: it is a per-letter factor, see [`append_run`] and
/// [`stretch_galley`].
pub fn letter_spacing_px(r: &kernpage_core::Run, size_px: f32, px_per_pt: f32) -> f32 {
    let s = r.spacing;
    let em = avg_char_em(&r.font) * size_px;
    (s.tracking_pct / 100.0 - 1.0) * em + s.kerning_pt * px_per_pt
}

/// Superscript sits at the top of the line, subscript and normal text at the bottom.
pub fn script_valign(s: kernpage_core::Script) -> Align {
    match s {
        kernpage_core::Script::Superscript => Align::TOP,
        _ => Align::BOTTOM,
    }
}

/// One paragraph as an egui layout job at `zoom`; `wrap` is the width in pixels.
/// `row_height` gives a font's natural row height in pixels.
pub fn paragraph_job(
    fonts: &FontMgr,
    p: &Paragraph,
    wrap: f32,
    zoom: f64,
    row_height: &mut dyn FnMut(&FontId) -> f32,
    width: &mut dyn FnMut(&FontId, &str) -> f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    job.halign = match p.align {
        PAlign::Left | PAlign::Justify => Align::Min,
        PAlign::Center => Align::Center,
        PAlign::Right => Align::Max,
    };
    job.justify = p.align == PAlign::Justify;
    for r in &p.runs {
        let col = color(r.color);
        let font_id = fonts.font_id(
            &r.font,
            r.bold,
            r.italic,
            pt_to_px(f64::from(r.size_pt), zoom) as f32,
        );
        // The line is as tall as the nominal size; the glyphs are drawn smaller (spec 4S.3).
        let line_height = Some(line_height_px(&p.spacing, row_height(&font_id), zoom));
        let font_id = script_font(fonts, r, zoom, font_id);
        append_run(
            &mut job,
            r,
            TextFormat {
                font_id,
                line_height,
                valign: script_valign(r.script),
                color: col,
                italics: r.italic,
                underline: underline_mark(r.underline, col),
                ..Default::default()
            },
            width,
        );
    }
    if job.text.is_empty() {
        // An empty paragraph still takes one line of its own height.
        let r = p.base_run();
        let font_id = fonts.font_id(
            &r.font,
            r.bold,
            r.italic,
            pt_to_px(f64::from(r.size_pt), zoom) as f32,
        );
        let line_height = Some(line_height_px(&p.spacing, row_height(&font_id), zoom));
        job.append(
            " ",
            0.0,
            TextFormat {
                font_id,
                line_height,
                color: Color32::TRANSPARENT,
                ..Default::default()
            },
        );
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernpage_core::{ListInfo, ListType, ParaIndents};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    /// A list paragraph's label sits at left + first-line indent (the column's left edge
    /// by default), the first line's text and the wrapped lines start at the list indent.
    #[test]
    fn list_label_hangs_and_text_lines_up_at_the_list_indent() {
        let zoom = 1.0;
        let k = pt_to_px(1.0, zoom) as f32;
        let wrap = 300.0 * k;
        let l = indent_layout(ParaIndents::for_list(18.0), wrap, Some(6.0 * k), zoom);
        assert!(close(l.label_x, 0.0));
        assert!(close(l.first_x, 18.0 * k));
        assert!(close(l.rest_x, 18.0 * k));
        assert!(close(l.first_w, 282.0 * k));
        assert!(close(l.rest_w, 282.0 * k));
        // A bigger list indent moves the text, not the label.
        let l = indent_layout(ParaIndents::for_list(36.0), wrap, Some(6.0 * k), zoom);
        assert!(close(l.label_x, 0.0) && close(l.first_x, 36.0 * k) && close(l.rest_x, 36.0 * k));
        // A label wider than the hanging indent pushes the text to the next 36 pt stop.
        let l = indent_layout(ParaIndents::for_list(18.0), wrap, Some(20.0 * k), zoom);
        assert!(close(l.first_x, 36.0 * k) && close(l.rest_x, 18.0 * k), "{l:?}");
        // The right indent narrows both widths.
        let ind = ParaIndents {
            right_pt: 10.0,
            ..ParaIndents::for_list(18.0)
        };
        let l = indent_layout(ind, wrap, Some(6.0 * k), zoom);
        assert!(close(l.first_w, 272.0 * k) && close(l.rest_w, 272.0 * k));
    }

    /// Plain indents: the first line is offset by the first-line indent, the rest by left.
    #[test]
    fn plain_indents_offset_the_first_line_and_the_rest() {
        let k = pt_to_px(1.0, 1.0) as f32;
        let ind = ParaIndents {
            left_pt: 54.0,
            first_line_pt: -10.0,
            right_pt: 12.0,
        };
        let l = indent_layout(ind, 400.0 * k, None, 1.0);
        assert!(close(l.first_x, 44.0 * k) && close(l.rest_x, 54.0 * k));
        assert!(close(l.first_w, 344.0 * k) && close(l.rest_w, 334.0 * k));
    }

    #[test]
    fn only_lists_and_indents_take_the_indented_layout() {
        let mut p = Paragraph::plain("x");
        assert!(!is_indented(&p));
        p.list = Some(ListInfo::numbered(ListType::Arabic));
        assert!(is_indented(&p));
        p.list = None;
        p.indents.left_pt = 4.0;
        assert!(is_indented(&p));
    }

    fn numbered(text: &str) -> Paragraph {
        let mut p = Paragraph::plain(text);
        p.list = Some(ListInfo::numbered(ListType::Arabic));
        p
    }

    /// A numbered list that runs from one linked frame into the next keeps counting on
    /// the canvas, as in the PDF export; a box that is not linked numbers on its own.
    #[test]
    fn a_numbered_list_continues_across_linked_frames() {
        let paragraphs: Vec<Paragraph> = ["a", "b", "c", "d"].map(numbered).into();
        let story = kernpage_core::Story { id: 1, frames: vec![10, 11], paragraphs, ends: vec![(2, 0), (4, 0)] };
        let stories = [story.clone()];
        let s = |t: &str| Some(t.to_owned());
        assert_eq!(frame_labels(&stories, 10, &story.slice(0)), [s("1."), s("2.")]);
        assert_eq!(frame_labels(&stories, 11, &story.slice(1)), [s("3."), s("4.")]);
        assert_eq!(frame_labels(&stories, 99, &story.slice(1)), [s("1."), s("2.")]);
    }

    /// The first line of a justified list paragraph is stretched to the full width of the
    /// line like the lines after it (the PDF export does the same); a left-aligned one is not.
    #[test]
    fn the_first_line_of_a_justified_list_paragraph_is_justified() {
        let ctx = egui::Context::default();
        let fonts = FontMgr::new(&ctx);
        let mut pics = PictureCache::default();
        let mut got = Vec::new();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let view = PageView {
                painter: ui.painter(),
                fonts: &fonts,
                pics: &mut pics,
                origin: Pos2::ZERO,
                zoom: 1.0,
                boundaries: false,
                shapes: &[],
                editing_cell: None,
                stories: &[],
            };
            for wrap in [260.0f32, 280.0, 300.0, 320.0] {
                for align in [PAlign::Justify, PAlign::Left] {
                    let mut p = numbered(
                        "the quick brown fox jumps over the lazy dog and then keeps running far                          across the wide open field until the sun goes down behind the hills",
                    );
                    p.align = align;
                    let (parts, _) = view.indented_galleys(ui.painter(), &p, Some("1."), wrap, 0.0);
                    let geom = indent_layout(p.indents, wrap, Some(10.0), 1.0);
                    // label, first line, rest
                    assert_eq!(parts.len(), 3);
                    got.push((align, parts[1].1.rows[0].rect().max.x, geom.first_w));
                }
            }
        });
        out.drop_without_applying_deltas();
        let mut gap = 0.0f32;
        for (align, right, width) in got {
            if align == PAlign::Justify {
                assert!((right - width).abs() < 4.0, "justified first line {right} vs {width}");
            } else {
                gap = gap.max(width - right);
            }
        }
        assert!(gap > 6.0, "a left-aligned first line stays short of the width somewhere");
    }

    /// A drop cap (spec 4W): the cap is one big letter at the left edge whose bottom is the
    /// baseline of line `lines - raised`; the first lines start after it, the others do not;
    /// a raised cap pushes the text down. Lists and paragraphs with no text are drawn plainly.
    #[test]
    fn a_drop_cap_is_big_indents_the_first_lines_and_a_raised_one_makes_room() {
        let ctx = egui::Context::default();
        let fonts = FontMgr::new(&ctx);
        let mut pics = PictureCache::default();
        let text = "the quick brown fox jumps over the lazy dog and then keeps running far across the wide open field until the sun goes down behind the hills";
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let view = PageView {
                painter: ui.painter(),
                fonts: &fonts,
                pics: &mut pics,
                origin: Pos2::ZERO,
                zoom: 1.0,
                boundaries: false,
                shapes: &[],
                editing_cell: None,
                stories: &[],
            };
            let mut plain = Paragraph::plain(text);
            let wrap = 300.0;
            let (_, plain_h) = view.indented_galleys(ui.painter(), &plain, None, wrap, 0.0);
            let plain_row = view.layout_p(ui.painter(), &plain, wrap, 0.0, 0.0).0;
            let line_h = plain_row.rows[0].height();
            plain.drop_cap = Some(pub_format::DropCap::dropped(3));
            let (parts, h) = view.drop_cap_galleys(ui.painter(), &plain, wrap, 0.0).expect("drawn");
            let (cap, first, tail) = (&parts[0], &parts[1], &parts[2]);
            assert_eq!(cap.1.text(), "t", "one letter is the cap");
            assert!(cap.1.size().y > 2.0 * line_h, "the cap is tall: {} vs {line_h}", cap.1.size().y);
            assert_eq!(cap.0.x, 0.0);
            assert!(first.0.x > cap.1.size().x, "the first lines start after the cap");
            assert_eq!(first.1.rows.len(), 3, "three lines beside the cap");
            assert_eq!(tail.0.x, 0.0, "the later lines use the whole width");
            assert!((tail.0.y - first.1.size().y).abs() < 0.5);
            assert!(h >= plain_h - 1.0, "no smaller than the plain paragraph: {h} {plain_h}");
            // Raised 2 of 3: one indented line, and two lines of room above.
            plain.drop_cap = Some(pub_format::DropCap { raised: 2, ..pub_format::DropCap::dropped(3) });
            let (parts, raised_h) = view.drop_cap_galleys(ui.painter(), &plain, wrap, 0.0).unwrap();
            assert_eq!(parts[1].1.rows.len(), 1);
            assert!((parts[1].0.y - 2.0 * line_h).abs() < 0.5, "text starts two lines down");
            assert!(raised_h > h);
            // Not drawn: a list paragraph, and text with no letters.
            let mut list = plain.clone();
            list.list = Some(kernpage_core::ListInfo::bullet());
            assert!(view.drop_cap_galleys(ui.painter(), &list, wrap, 0.0).is_none());
            assert!(view.drop_cap_galleys(ui.painter(), &Paragraph::plain(""), wrap, 0.0).is_none());
        });
        out.drop_without_applying_deltas();
    }

    #[test]
    fn take_and_skip_split_a_paragraph() {
        let mut p = Paragraph::plain("hello world");
        p.runs.push(kernpage_core::Run::plain("!!"));
        assert_eq!(take_chars(&p, 7).text(), "hello w");
        assert_eq!(skip_chars(&p, 7).text(), "orld!!");
        assert_eq!(take_chars(&p, 12).text(), "hello world!");
    }

    /// Lay out `job` with egui's bundled fonts and return the underline segments, the
    /// baseline of the first row and the bottom of the first row (galley placed at 0, 0).
    fn lay_out(job: egui::text::LayoutJob) -> (Vec<UnderlineSeg>, f32, f32) {
        let ctx = egui::Context::default();
        let mut got = None;
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let g = ui.fonts_mut(|f| f.layout_job(job.clone()));
            let row = &g.rows[0];
            let baseline = row.pos.y + row.glyphs[0].pos.y;
            got = Some((underline_segments(&g, Pos2::ZERO), baseline, row.max_y()));
        });
        out.drop_without_applying_deltas();
        got.expect("laid out")
    }

    fn fmt(size: f32, line_height: Option<f32>, under: bool) -> egui::text::TextFormat {
        egui::text::TextFormat {
            font_id: FontId::proportional(size),
            line_height,
            color: Color32::BLACK,
            underline: underline_mark(under, Color32::BLACK),
            ..Default::default()
        }
    }

    /// The underline sits just below the baseline (0.145 em, measured from a Publisher 2021 PDF export), not at the bottom of a tall
    /// row (a row with extra line spacing); thickness follows the font size; the trailing
    /// space of the underlined run is covered, the plain tail is not.
    #[test]
    fn underline_is_just_below_the_baseline_not_at_the_row_bottom() {
        for size in [13.0f32, 26.0] {
            let mut job = egui::text::LayoutJob::default();
            job.append("under ", 0.0, fmt(size, Some(size * 2.5), true));
            job.append("plain", 0.0, fmt(size, Some(size * 2.5), false));
            let (segs, baseline, bottom) = lay_out(job);
            assert_eq!(segs.len(), 1, "{segs:?}");
            let u = segs[0];
            let d = u.from.y - baseline;
            assert!((d - UNDERLINE_OFFSET_EM * size).abs() < 0.01, "offset {d} for size {size}");
            assert!(u.from.y < bottom - size * 0.5, "not at the row bottom: {u:?} {bottom}");
            assert!((u.width - (UNDERLINE_THICKNESS_EM * size).max(1.0)).abs() < 0.01);
            assert_eq!(u.from.y, u.to.y);
            assert!(u.to.x > u.from.x);
        }
    }

    /// A superscript run is underlined at its own (smaller) size and baseline.
    #[test]
    fn underline_follows_a_smaller_script_run() {
        let mut job = egui::text::LayoutJob::default();
        job.append("big", 0.0, fmt(20.0, None, true));
        job.append("up", 0.0, egui::text::TextFormat { valign: Align::TOP, ..fmt(13.0, None, true) });
        let (segs, _, _) = lay_out(job);
        assert_eq!(segs.len(), 2, "{segs:?}");
        assert!(segs[1].from.y < segs[0].from.y, "the raised run is underlined higher");
        assert!(segs[1].width <= segs[0].width);
    }

    /// Text without an underline mark gets no segments; egui paints none for the mark.
    #[test]
    fn no_underline_no_segments() {
        let mut job = egui::text::LayoutJob::default();
        job.append("plain", 0.0, fmt(16.0, None, false));
        assert!(lay_out(job).0.is_empty());
    }

    /// Tracking adds a share of the font's average character width, kerning adds points (spec 4X).
    #[test]
    fn letter_spacing_follows_the_pdf_formulas() {
        let mut r = kernpage_core::Run {
            font: "Arial".into(),
            ..kernpage_core::Run::plain("x")
        };
        assert_eq!(letter_spacing_px(&r, 72.0, 1.0), 0.0);
        r.spacing.tracking_pct = 200.0;
        assert!((letter_spacing_px(&r, 72.0, 1.0) - 0.441 * 72.0).abs() < 0.01);
        r.spacing.tracking_pct = 50.0;
        assert!(letter_spacing_px(&r, 72.0, 1.0) < 0.0, "condensed");
        r.spacing = kernpage_core::CharSpacing {
            kerning_pt: 10.0,
            ..Default::default()
        };
        assert!(
            (letter_spacing_px(&r, 72.0, 2.0) - 20.0).abs() < 1e-4,
            "points times zoom"
        );
        r.font = "Courier New".into();
        r.spacing = kernpage_core::CharSpacing {
            tracking_pct: 150.0,
            ..Default::default()
        };
        assert!((letter_spacing_px(&r, 10.0, 1.0) - 3.0).abs() < 1e-4);
    }

    /// The page's own path (`layout_p`: `paragraph_job`, then `stretch_galley`) for a paragraph
    /// of Arial 28 pt text with `scaling` percent: the line's right edge, the left edge of each
    /// letter, and the width of each drawn letter quad.
    fn page_line(scaling: f32, text: &str) -> (f32, Vec<f32>, Vec<f32>) {
        let ctx = egui::Context::default();
        let fonts = FontMgr::new(&ctx);
        let mut pics = PictureCache::default();
        let mut out = (0.0, Vec::new(), Vec::new());
        let mut full = ctx.run_ui(egui::RawInput::default(), |ui| {
            let view = PageView {
                painter: ui.painter(),
                fonts: &fonts,
                pics: &mut pics,
                origin: Pos2::ZERO,
                zoom: 1.0,
                boundaries: false,
                shapes: &[],
                editing_cell: None,
                stories: &[],
            };
            let mut p = Paragraph::plain(text);
            for r in &mut p.runs {
                r.font = "Arial".into();
                r.size_pt = 28.0;
                r.spacing.scaling_pct = scaling;
            }
            let (g, _) = view.layout_p(ui.painter(), &p, 5000.0, 0.0, 0.0);
            let row = &g.rows[0].row;
            let last = row.glyphs.last().expect("glyphs");
            out.0 = last.pos.x + last.advance_width;
            out.1 = row.glyphs.iter().map(|g| g.pos.x).collect();
            let v = &row.visuals.mesh.vertices;
            out.2 = v[row.visuals.glyph_vertex_range.clone()].chunks(4).map(|q| q[1].pos.x - q[0].pos.x).collect();
        });
        full.textures_delta.clear();
        out
    }

    /// Scaling stretches the drawn letters and the line grows by the same factor, with the
    /// letters as close together as at 100 % (spec 4X).
    #[test]
    fn scaling_stretches_the_drawn_letters() {
        let text = "Stretched to 150%";
        let (plain_w, plain_x, plain_q) = page_line(100.0, text);
        let (wide_w, wide_x, wide_q) = page_line(150.0, text);
        assert!((wide_w / plain_w - 1.5).abs() < 0.02, "line {plain_w} -> {wide_w}");
        // Every letter starts where 1.5 x its old start puts it, give or take pair kerning and
        // whole-pixel rounding (the letters are as close together as at 100 %).
        assert_eq!(plain_x.len(), wide_x.len());
        for (i, (a, b)) in plain_x.iter().zip(&wide_x).enumerate() {
            assert!((b - 1.5 * a).abs() < 0.025 * wide_w, "letter {i} starts at {a} -> {b}");
        }
        assert_eq!(plain_q.len(), wide_q.len());
        for (a, b) in plain_q.iter().zip(&wide_q) {
            assert!((b - 1.5 * a).abs() <= 1.5, "quad {a} -> {b}"); // a pixel of glyph rounding
        }
        let (narrow_w, _, _) = page_line(50.0, text);
        assert!((narrow_w / plain_w - 0.5).abs() < 0.02, "{narrow_w}");
    }

    /// A new text box carries Publisher's 0.04 in margin on each side, and the canvas insets
    /// the text by the box's own margins (here at 54 % zoom), not by a fixed constant.
    #[test]
    fn text_inset_comes_from_the_boxs_own_margins() {
        use kernpage_core::geometry::in_to_emu;
        let mut s = Shape::text_box(
            Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(3.0), in_to_emu(1.0)),
            vec![Paragraph::plain("Hello")],
        );
        let one = ((0.04 * 96.0 + 0.72 / 72.0 * 96.0) * 0.54) as f32;
        for v in shape_inset_px(&s, 0.54) {
            assert!((v - one).abs() < 1e-3, "{v}");
        }
        s.inset_emu = [in_to_emu(0.1), in_to_emu(0.2), in_to_emu(0.3), in_to_emu(0.4)];
        let px = shape_inset_px(&s, 1.0);
        for (v, inches) in px.iter().zip([0.1, 0.2, 0.3, 0.4]) {
            assert!((v - (inches * 96.0 + 0.96)).abs() < 1e-3, "{px:?}");
        }
        assert!(INSET_PT > 0.0 && pt_to_px(INSET_PT, 1.0) > 0.0);
    }
}
