//! Tab characters in drawn text: the gap up to the next tab stop (a `LayoutJob` section with
//! leading space) and the leader characters that fill it (research 2026-11-29).

use crate::render::color;
use eframe::egui::{
    self,
    text::{CCursor, LayoutJob},
    Color32, FontId, Painter, Pos2,
};
use kernpage_core::geometry::pt_to_px;
use kernpage_core::Paragraph;
use std::sync::Arc;

/// A leader to draw: `gap_px` wide, starting `x_px` after the left end of the line, on the
/// row holding character `char_index` of the job.
#[derive(Debug, Clone)]
pub struct LeaderMark {
    pub char_index: usize,
    pub x_px: f32,
    pub gap_px: f32,
    pub ch: char,
    pub font: FontId,
    pub color: Color32,
}

/// Apply the paragraph's tab stops to `job` (built from its runs). Each tab becomes a space
/// with enough leading space to reach the stop; `origin_pt` / `rest_pt` is where the first
/// line / the lines after a line break start (points from the text edge).
pub fn tabbed_job(
    job: LayoutJob,
    p: &Paragraph,
    origin_pt: f32,
    rest_pt: f32,
    zoom: f64,
    width: &mut dyn FnMut(&FontId, &str) -> f32,
) -> (LayoutJob, Vec<LeaderMark>) {
    if !job.text.contains('\t') {
        return (job, Vec::new());
    }
    let per_pt = pt_to_px(1.0, zoom) as f32;
    let texts: Vec<String> = job
        .sections
        .iter()
        .map(|s| job.text[s.byte_range.start.0..s.byte_range.end.0].to_owned())
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let fonts: Vec<FontId> = job.sections.iter().map(|s| s.format.font_id.clone()).collect();
    let widths = std::cell::RefCell::new(width);
    let segs = pub_format::tabs::tab_segments(
        &refs,
        &p.tabs,
        origin_pt,
        rest_pt,
        per_pt,
        &mut |r, t| (widths.borrow_mut())(&fonts[r], t),
        &mut |r| (widths.borrow_mut())(&fonts[r], " "),
    );
    let mut out = job.clone();
    out.text.clear();
    out.sections.clear();
    let mut marks = Vec::new();
    let mut chars = 0usize;
    for s in &segs {
        let fmt = job.sections[s.run].format.clone();
        if let Some(gap) = s.tab {
            if let Some(ch) = gap.leader.character() {
                marks.push(LeaderMark {
                    char_index: chars,
                    x_px: gap.x,
                    gap_px: gap.width,
                    ch,
                    font: fmt.font_id.clone(),
                    color: fmt.color,
                });
            }
        }
        chars += s.text.chars().count();
        out.append(&s.text, s.leading, fmt);
    }
    (out, marks)
}

/// The leader strings for `marks` of a galley placed at `at` (its anchor): one galley and
/// position each, filling the gap with whole characters ending at the next text.
pub fn leader_galleys(
    painter: &Painter,
    galley: &egui::Galley,
    at: Pos2,
    marks: &[LeaderMark],
) -> Vec<(Pos2, Arc<egui::Galley>)> {
    let mut out = Vec::new();
    for m in marks {
        let one = painter.layout_no_wrap(m.ch.to_string(), m.font.clone(), m.color);
        let unit = one.size().x;
        let (n, rest) = pub_format::tabs::leader_fill(m.gap_px, unit);
        if n == 0 {
            continue;
        }
        let text: String = std::iter::repeat_n(m.ch, n).collect();
        let g = painter.layout_no_wrap(text, m.font.clone(), m.color);
        let cur = galley.pos_from_cursor(CCursor::new(m.char_index));
        let x = at.x + galley.rect.min.x + m.x_px + rest;
        let y = at.y + cur.max.y - g.size().y;
        out.push((Pos2::new(x, y), g));
    }
    out
}

/// Colour helper kept for symmetry with the page renderer.
#[allow(dead_code)]
pub fn run_color(r: &kernpage_core::Run) -> Color32 {
    color(r.color)
}
