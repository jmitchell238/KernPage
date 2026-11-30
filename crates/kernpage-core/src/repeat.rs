//! Repeating table rows (beyond Publisher, .kern 1.4, feature `data-tables`): a table can mark
//! one row that is repeated for each row of the data source, rows can be grouped by a column
//! (the first column of a group is one merged cell showing the group's value, with a colour
//! from a list and a rule between groups), and a table that grows past the bottom margin
//! continues on copies of the page.
//!
//! [`Document::filled_copy`] is the one place that does the expansion. The preview, Finish
//! and later a command-line tool all call it.

use crate::data::{self, DataSource};
use crate::geometry::Rect;
use crate::model::*;
use serde::{Deserialize, Serialize};

/// The settings of one table that repeats a row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableRepeat {
    /// The table's shape id.
    pub shape: ShapeId,
    /// The row (0-based) repeated for each data row; the rows above it (headers) and below it
    /// (footers) stay as they are. `None` = the table does not repeat.
    #[serde(default)]
    pub repeat_row: Option<u32>,
    /// The data column whose value starts a new group when it changes between rows.
    #[serde(default)]
    pub group_by: Option<String>,
    /// Draw a rule between groups (the table's line colour).
    #[serde(default)]
    pub group_rule: bool,
    /// Fill colours of the groups' first cells, used in turn.
    #[serde(default)]
    pub group_fills: Vec<Rgb>,
    /// Draw the group fills as rounded badges set slightly inside the first column (a pill
    /// per group) instead of filling the whole cell.
    #[serde(default)]
    pub group_badges: bool,
    /// Columns (0-based) that get a vertical rule on their left edge, as long as the data rows.
    #[serde(default)]
    pub rule_columns: Vec<u32>,
    /// Badges only: the gap above and below a badge, EMU; 0 = the default 0.04 in.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub badge_inset_y_emu: i64,
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

/// Group badges sit this far inside the first column (0.04 in) and have this corner radius.
const BADGE_INSET_EMU: i64 = 36_576;
const BADGE_CORNER: f32 = 0.3;
/// Rules between groups and before columns are at least 1.5 pt wide.
const MIN_RULE_EMU: i64 = 19_050;

/// The colours a table gets when it first has group colours.
pub fn default_group_fills() -> Vec<Rgb> {
    vec![Rgb(0xC6, 0xDF, 0xF4), Rgb(0xCF, 0xE8, 0xC8), Rgb(0xF6, 0xE0, 0xB4)]
}

impl TableRepeat {
    pub fn new(shape: ShapeId) -> TableRepeat {
        TableRepeat { shape, repeat_row: None, group_by: None, group_rule: false, group_fills: default_group_fills(), group_badges: false, rule_columns: Vec::new(), badge_inset_y_emu: 0 }
    }
}

impl Document {
    /// The repeat settings of table `id`.
    pub fn table_repeat(&self, id: ShapeId) -> Option<&TableRepeat> {
        self.table_repeats.iter().find(|r| r.shape == id)
    }

    /// Whether some table (that exists and has the row) repeats a row.
    pub fn has_repeat_rows(&self) -> bool {
        self.pages
            .iter()
            .flat_map(|p| &p.shapes)
            .any(|s| self.repeat_of(s).is_some())
    }

    /// The valid repeat settings of `shape`: it is a table with the marked row.
    fn repeat_of(&self, shape: &Shape) -> Option<&TableRepeat> {
        let rep = self.table_repeat(shape.id)?;
        let row = rep.repeat_row?;
        match &shape.kind {
            ShapeKind::Table { rows, .. } if row < (*rows).max(1) => Some(rep),
            _ => None,
        }
    }

    /// The publication with every repeating table expanded to one row per row of `rows`
    /// (indexes into the source), and every other data field showing its value as plain text:
    /// fields outside repeated rows take the values of row `outside`. The result has no data
    /// source and no repeat settings.
    pub fn filled_copy(&self, source: &DataSource, rows: &[usize], outside: usize) -> Document {
        let mut doc = self.clone();
        doc.repair_next_id();
        let mut pages = Vec::new();
        for page in std::mem::take(&mut doc.pages) {
            pages.extend(doc.fill_page(self, page, source, rows, outside));
        }
        doc.pages = pages;
        for m in &mut doc.masters {
            for s in m.shapes.iter_mut().chain(m.left_shapes.iter_mut()) {
                if let Some(f) = s.with_data_values(source, outside, true) {
                    *s = f;
                }
            }
        }
        doc.data_source = None;
        doc.table_repeats.clear();
        doc
    }

    /// Page `index` as the filled publication shows it: the page itself (a repeating table
    /// grown to its rows; what continues on page copies is left out). For the preview.
    pub fn filled_page(&self, index: usize, source: &DataSource, rows: &[usize], outside: usize) -> Option<Page> {
        let page = self.pages.get(index)?.clone();
        let mut doc = self.clone();
        doc.repair_next_id();
        doc.fill_page(self, page, source, rows, outside).into_iter().next()
    }

    /// One page of the original as filled pages: the page itself and, for tables that grew past
    /// the bottom margin, copies that carry the rest of the table.
    fn fill_page(&mut self, orig: &Document, mut page: Page, source: &DataSource, rows: &[usize], outside: usize) -> Vec<Page> {
        let limit = page.height_emu - page.margins_emu.bottom;
        // Pieces of each repeating table: (first piece's shapes in place; the others per page).
        let mut extra: Vec<Vec<Shape>> = Vec::new();
        let mut shapes = Vec::new();
        for s in std::mem::take(&mut page.shapes) {
            if let Some(rep) = orig.repeat_of(&s).cloned() {
                let mut pieces = self.expand_table(&s, &rep, source, rows, outside, limit);
                let first = pieces.remove(0);
                shapes.extend(first);
                for (k, p) in pieces.into_iter().enumerate() {
                    if extra.len() <= k {
                        extra.push(Vec::new());
                    }
                    extra[k].extend(p);
                }
            } else if let Some(f) = s.with_data_values(source, outside, true) {
                shapes.push(f);
            } else {
                shapes.push(s);
            }
        }
        page.shapes = shapes;
        let mut out = vec![page.clone()];
        for shapes in extra {
            let mut p = page.clone();
            p.id = new_page_id();
            p.duplicate_of = None;
            p.shapes = shapes;
            out.push(p);
        }
        out
    }

    /// The table `s` expanded: a list of pieces (one per page), each the shapes to draw (fills
    /// and rules under or over the table, then the table).
    fn expand_table(
        &mut self,
        s: &Shape,
        rep: &TableRepeat,
        source: &DataSource,
        rows: &[usize],
        outside: usize,
        limit: i64,
    ) -> Vec<Vec<Shape>> {
        let ShapeKind::Table { rows: nrows, cols, col_widths_emu, row_heights_emu, row_set_emu, cells } = &s.kind else {
            return vec![vec![s.clone()]];
        };
        let (nrows, ncols) = ((*nrows).max(1) as usize, (*cols).max(1) as usize);
        let rr = rep.repeat_row.unwrap_or(0) as usize;
        let widths = crate::table::tracks_of(col_widths_emu, ncols, s.rect.w);
        let heights = crate::table::tracks_of(row_heights_emu, nrows, s.rect.h);
        let set = if row_set_emu.len() == nrows { row_set_emu.clone() } else { heights };
        let cell_at = |r: usize, c: usize| cells.get(r * ncols + c).cloned().unwrap_or_else(crate::table::empty_cell);
        let fill_cell = |mut c: TableCell, row: usize| {
            if let Some(p) = data::fill_paragraphs(&c.paragraphs, source, row, true) {
                c.paragraphs = p;
            }
            c
        };
        // Can the first column be one cell per group?
        let group_col = rep.group_by.as_deref().filter(|g| {
            ncols > 0 && data::field_names(&cell_at(rr, 0).paragraphs).iter().any(|n| n == g)
        });
        let group_of = |row: usize| group_col.map(|g| source.value(row, g).to_owned());
        // Flat table: header, one row per data row, footer.
        let mut flat: Vec<TableCell> = Vec::new();
        let mut set_h: Vec<i64> = Vec::new();
        for (r, &h) in set.iter().enumerate().take(rr) {
            flat.extend((0..ncols).map(|c| fill_cell(cell_at(r, c), outside)));
            set_h.push(h);
        }
        let mut prev: Option<String> = None;
        let mut group_no: Vec<usize> = Vec::new(); // per data row
        let mut g = 0usize;
        for (k, &row) in rows.iter().enumerate() {
            let key = group_of(row);
            let starts = k == 0 || key.is_none() || key != prev;
            if starts && k > 0 {
                g += 1;
            }
            group_no.push(g);
            for c in 0..ncols {
                let mut cell = fill_cell(cell_at(rr, c), row);
                if c == 0 && group_col.is_some() && !starts {
                    cell.paragraphs = vec![Paragraph { runs: vec![cell.paragraphs[0].base_run()], ..cell.paragraphs[0].clone() }];
                    cell.paragraphs[0].runs[0].text.clear();
                }
                flat.push(cell);
            }
            set_h.push(set[rr]);
            prev = key;
        }
        let foot_start = flat.len() / ncols;
        for (r, &h) in set.iter().enumerate().take(nrows).skip(rr + 1) {
            flat.extend((0..ncols).map(|c| fill_cell(cell_at(r, c), outside)));
            set_h.push(h);
        }
        let total_rows = flat.len() / ncols;
        let mut full = s.clone();
        full.kind = ShapeKind::Table {
            rows: total_rows as u32,
            cols: ncols as u32,
            col_widths_emu: widths.clone(),
            row_heights_emu: set_h.clone(),
            row_set_emu: Vec::new(),
            cells: flat,
        };
        full.rect.h = set_h.iter().sum();
        crate::table::fit_rows(&mut full);
        let ShapeKind::Table { row_heights_emu: hts, cells: flat, .. } = &full.kind else { unreachable!() };
        let (hts, flat) = (hts.clone(), flat.clone());
        let head_h: i64 = hts[..rr].iter().sum();
        let foot_h: i64 = hts[foot_start..].iter().sum();
        let avail = (limit - s.rect.y).max(1);
        // Split the data rows into pieces; a group stays whole when it fits a page.
        let n = rows.len();
        let mut groups: Vec<(usize, usize)> = Vec::new(); // data-row ranges
        let mut a = 0;
        while a < n {
            let mut b = a + 1;
            while b < n && group_no[b] == group_no[a] {
                b += 1;
            }
            groups.push((a, b));
            a = b;
        }
        let h_of = |a: usize, b: usize| -> i64 { hts[rr + a..rr + b].iter().sum() };
        let mut pieces: Vec<(usize, usize)> = Vec::new(); // data-row ranges per piece
        let (mut start, mut used) = (0usize, head_h);
        let mut end = 0usize;
        for &(ga, gb) in &groups {
            let gh = h_of(ga, gb);
            if used + gh <= avail {
                used += gh;
                end = gb;
            } else if end > start && head_h + gh <= avail {
                pieces.push((start, end));
                start = ga;
                used = head_h + gh;
                end = gb;
            } else {
                // The group is taller than a page (or the first one does not fit): row by row.
                for r in ga..gb {
                    let rh = hts[rr + r];
                    if used + rh > avail && end > start {
                        pieces.push((start, end));
                        start = r;
                        used = head_h;
                    }
                    used += rh;
                    end = r + 1;
                }
            }
        }
        if start < end || pieces.is_empty() {
            pieces.push((start, end));
        }
        let last = pieces.len() - 1;
        let mut foot_piece = None;
        if foot_h > 0 && head_h + h_of(pieces[last].0, pieces[last].1) + foot_h > avail && pieces[last].1 > pieces[last].0 {
            foot_piece = Some(pieces.len());
            pieces.push((n, n));
        }
        let mut out = Vec::new();
        let line = s.line.unwrap_or(Stroke { color: self.default_line, width_emu: 25_400 });
        for (pi, &(a, b)) in pieces.iter().enumerate() {
            let with_foot = foot_h > 0 && (pi == last && foot_piece.is_none() || Some(pi) == foot_piece);
            let mut cells: Vec<TableCell> = Vec::new();
            let mut heights: Vec<i64> = hts[..rr].to_vec();
            cells.extend(flat[..rr * ncols].iter().cloned());
            cells.extend(flat[(rr + a) * ncols..(rr + b) * ncols].iter().cloned());
            heights.extend(&hts[rr + a..rr + b]);
            if with_foot {
                cells.extend(flat[foot_start * ncols..].iter().cloned());
                heights.extend(&hts[foot_start..]);
            }
            let y0 = s.rect.y;
            let mut decor_under: Vec<Shape> = Vec::new();
            let mut decor_over: Vec<Shape> = Vec::new();
            if group_col.is_some() && b > a {
                // Merge the first column of each run of rows with the same group.
                let mut k = a;
                let mut first = true;
                while k < b {
                    let mut e = k + 1;
                    while e < b && group_no[e] == group_no[k] {
                        e += 1;
                    }
                    let top: i64 = head_h + hts[rr + a..rr + k].iter().sum::<i64>();
                    let h = h_of(k, e);
                    let local_row = rr + (k - a);
                    let span = (e - k) as u32;
                    if span > 1 {
                        for j in 0..span as usize {
                            let c = &mut cells[(local_row + j) * ncols];
                            c.merged = true;
                            c.row_span = if j == 0 { span } else { 0 };
                        }
                    }
                    let fill = (!rep.group_fills.is_empty()).then(|| rep.group_fills[group_no[k] % rep.group_fills.len()]);
                    if let Some(f) = fill {
                        let mut r = Shape::new(Rect::new(s.rect.x, y0 + top, widths[0], h), ShapeKind::Rectangle);
                        if rep.group_badges {
                            let m = BADGE_INSET_EMU;
                            let my = if rep.badge_inset_y_emu > 0 { rep.badge_inset_y_emu } else { m };
                            r.rect = Rect::new(r.rect.x + m, r.rect.y + my, (r.rect.w - 2 * m).max(1), (r.rect.h - 2 * my).max(1));
                            r.corner = Some(BADGE_CORNER);
                        }
                        r.fill = Some(f);
                        r.line = None;
                        decor_under.push(r);
                    }
                    if rep.group_rule && !first {
                        let ly = y0 + top;
                        let mut l = Shape::new(Rect::new(s.rect.x, ly, widths.iter().sum(), 0), ShapeKind::Line);
                        // A table with no grid (line width 0) still gets a visible rule.
                        l.line = Some(Stroke { width_emu: line.width_emu.max(MIN_RULE_EMU), ..line });
                        decor_over.push(l);
                    }
                    first = false;
                    k = e;
                }
            }
            let data_h: i64 = hts[rr + a..rr + b].iter().sum();
            for &rc in &rep.rule_columns {
                let rc = rc as usize;
                if b > a && rc > 0 && rc < ncols {
                    let x = s.rect.x + widths[..rc].iter().sum::<i64>();
                    let mut l = Shape::new(Rect::new(x, y0 + head_h, 0, data_h), ShapeKind::Line);
                    l.line = Some(Stroke { width_emu: line.width_emu.max(MIN_RULE_EMU), ..line });
                    decor_over.push(l);
                }
            }
            let mut t = s.clone();
            t.kind = ShapeKind::Table {
                rows: (heights.len()) as u32,
                cols: ncols as u32,
                col_widths_emu: widths.clone(),
                row_heights_emu: heights.clone(),
                row_set_emu: Vec::new(),
                cells,
            };
            t.rect.h = heights.iter().sum();
            if pi > 0 {
                t.id = self.alloc_id();
            }
            let mut shapes: Vec<Shape> = Vec::new();
            for mut d in decor_under {
                d.id = self.alloc_id();
                shapes.push(d);
            }
            shapes.push(t);
            for mut d in decor_over {
                d.id = self.alloc_id();
                shapes.push(d);
            }
            out.push(shapes);
        }
        out
    }
}
