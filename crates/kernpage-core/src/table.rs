//! Table rules shared by the commands and the save planner: Publisher 2021's default
//! table, track (row and column) sizes, and inserting and deleting rows and columns
//! (docs/ui/TABLES.md sections 1, 4 and 5).

use crate::command::CommandError;
use crate::geometry::Rect;
use crate::model::*;

/// Rows or columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Rows,
    Columns,
}

impl Axis {
    pub fn name(self) -> &'static str {
        match self {
            Axis::Rows => "row",
            Axis::Columns => "column",
        }
    }
}

/// Width of one column of a table inserted from the Insert > Table grid: 72 pt (1 inch).
pub const DEFAULT_COLUMN_EMU: i64 = 914_400;
/// Height of one row of such a table: 27.10543 pt (TABLES.md section 1.1 measured 27.105 pt
/// rows, spec 4E.1.1 gives 27.10543 pt); 344,238 EMU.
pub const DEFAULT_ROW_EMU: i64 = 344_238;
/// Publisher puts a new table's left edge this far left of exact centring (measured: a 3
/// column table on a 612 pt page starts at 196.875 pt, exact centring is 198 pt; 6 columns
/// 88.875 vs 90 pt): 1.125 pt.
const LEFT_BIAS_EMU: i64 = 14_288;
/// Publisher's top edge of a new table on a 792 pt page: 369.79 pt, i.e. 26.21 pt above the
/// page centre, whatever the table's height. 26.21 pt = 332,867 EMU.
const TOP_ABOVE_CENTRE_EMU: i64 = 332_867;

/// The frame Publisher gives a table of `rows` x `columns` picked in the Insert > Table
/// grid (or the Create Table dialog) on a page of the given size, in EMU from the page's
/// top left corner. Derived from TABLES.md section 1.1 (one place, so it can be corrected):
/// width = columns x 72 pt, height = rows x 27.10543 pt; horizontally centred, then 1.125 pt
/// left (both measured cases agree); top = page centre - 26.21 pt, independent of the
/// height (measured for 2 and 4 rows on a 792 pt page; how it scales with page height is
/// not known, so the same offset from the centre is used on every page).
pub fn default_table_rect(page_w: i64, page_h: i64, rows: u32, columns: u32) -> Rect {
    let w = DEFAULT_COLUMN_EMU * i64::from(columns);
    let h = DEFAULT_ROW_EMU * i64::from(rows);
    Rect::new(
        (page_w - w) / 2 - LEFT_BIAS_EMU,
        page_h / 2 - TOP_ABOVE_CENTRE_EMU,
        w,
        h,
    )
}

/// An empty cell as Publisher makes it: one empty Calibri 10 paragraph, default margins.
pub fn empty_cell() -> TableCell {
    let mut cell = TableCell::plain("");
    for p in &mut cell.paragraphs {
        for r in &mut p.runs {
            r.size_pt = FILE_DEFAULT_SIZE_PT;
        }
    }
    cell
}

/// An empty cell that sits next to `src`: its text is empty and it types in the formatting of
/// the first run of `src`'s first paragraph (with that paragraph's alignment and spacing).
/// Publisher's rule for new cells is not in the spec; this is the neighbour the new track's
/// size is copied from.
pub fn empty_cell_like(src: &TableCell) -> TableCell {
    let Some(p) = src.paragraphs.first() else {
        return empty_cell();
    };
    let mut run = p.base_run();
    run.text.clear();
    TableCell {
        paragraphs: vec![Paragraph {
            runs: vec![run],
            align: p.align,
            spacing: p.spacing,
            list: None,
            indents: ParaIndents::default(),
            tabs: Vec::new(),
            drop_cap: None,
            style: p.style,
        }],
        margins_emu: src.margins_emu,
        merged: false,
        row_span: 1,
        col_span: 1,
        text_direction: src.text_direction,
    }
}

/// `n` track sizes: the stored ones when they match, else equal tracks filling `total`
/// (rounded so that they add up to `total`, as `Shapes.AddTable` splits).
pub fn tracks_of(sizes: &[i64], n: usize, total: i64) -> Vec<i64> {
    if sizes.len() == n {
        return sizes.to_vec();
    }
    even_tracks(total, n)
}

/// `n` equal tracks across `total` EMU, rounded to whole EMU, summing to `total`.
pub fn even_tracks(total: i64, n: usize) -> Vec<i64> {
    let n64 = n.max(1) as i64;
    let mut prev = 0;
    (1..=n64)
        .map(|i| {
            let edge = (total * i + n64 / 2) / n64;
            let size = edge - prev;
            prev = edge;
            size
        })
        .collect()
}

/// A new table of `rows` x `columns` filling `rect` evenly, empty cells. Refuses sizes
/// outside what Publisher accepts (at least 1 x 1, at most 65,535 cells, columns of at least
/// 16.94 pt and rows of at least one 10 pt line).
pub fn new_table(rect: Rect, rows: u32, columns: u32) -> Result<ShapeKind, CommandError> {
    let cells = u64::from(rows) * u64::from(columns);
    if rows == 0 || columns == 0 || cells > u64::from(pub_write::MAX_CELLS) {
        return Err(CommandError::BadTableSize);
    }
    let widths = even_tracks(rect.w, columns as usize);
    let heights = even_tracks(rect.h, rows as usize);
    if widths.iter().any(|&w| w < i64::from(pub_write::MIN_COLUMN_EMU))
        || heights.iter().any(|&h| h < i64::from(pub_write::MIN_ROW_EMU))
    {
        return Err(CommandError::TableTooSmall);
    }
    Ok(ShapeKind::Table {
        rows,
        cols: columns,
        col_widths_emu: widths,
        row_heights_emu: heights,
        row_set_emu: Vec::new(),
        cells: (0..cells).map(|_| empty_cell()).collect(),
    })
}

/// The grid of a table shape, refusing other shapes and tables with merged cells.
struct Grid<'a> {
    rect: &'a mut Rect,
    rows: &'a mut u32,
    cols: &'a mut u32,
    widths: &'a mut Vec<i64>,
    heights: &'a mut Vec<i64>,
    set: &'a mut Vec<i64>,
    cells: &'a mut Vec<TableCell>,
}

fn grid(shape: &mut Shape) -> Result<Grid<'_>, CommandError> {
    let id = shape.id;
    match &mut shape.kind {
        ShapeKind::Table {
            rows,
            cols,
            col_widths_emu,
            row_heights_emu,
            row_set_emu,
            cells,
        } => {
            if cells.iter().any(|c| c.merged) {
                return Err(CommandError::MergedTable(id));
            }
            Ok(Grid {
                rect: &mut shape.rect,
                rows,
                cols,
                widths: col_widths_emu,
                heights: row_heights_emu,
                set: row_set_emu,
                cells,
            })
        }
        _ => Err(CommandError::NotTable(id)),
    }
}

/// Insert `count` empty rows/columns before track `before` (0-based; the track count
/// appends), like `Rows.Add` / `Columns.Add`: each new track copies the size of the one it
/// goes before (the last when appending), the table grows by that and keeps its left and
/// top, and the text of the other cells stays in its cells.
pub fn insert_tracks(
    shape: &mut Shape,
    axis: Axis,
    before: usize,
    count: usize,
) -> Result<(), CommandError> {
    let g = grid(shape)?;
    let (r, c) = ((*g.rows).max(1) as usize, (*g.cols).max(1) as usize);
    let n = if axis == Axis::Rows { r } else { c };
    let other = if axis == Axis::Rows { c } else { r };
    let new_cells = other as u64 * (n as u64 + count as u64);
    if count == 0 || before > n || new_cells > u64::from(pub_write::MAX_CELLS) {
        return Err(CommandError::BadTrackRange(axis));
    }
    let mut w = tracks_of(g.widths, c, g.rect.w);
    let mut h = tracks_of(g.heights, r, g.rect.h);
    let mut cells: Vec<TableCell> = std::mem::take(g.cells);
    cells.resize_with(r * c, empty_cell);
    match axis {
        Axis::Rows => {
            let size = h[before.min(r - 1)];
            h.splice(before..before, std::iter::repeat(size).take(count));
            if g.set.len() == r {
                let set = g.set[before.min(r - 1)];
                g.set.splice(before..before, std::iter::repeat(set).take(count));
            } else {
                g.set.clear();
            }
            let at = before * c;
            let src = before.min(r - 1) * c;
            let blank: Vec<TableCell> = (0..c).map(|i| empty_cell_like(&cells[src + i])).collect();
            cells.splice(at..at, blank.iter().cloned().cycle().take(count * c));
            g.rect.h += size * count as i64;
            *g.rows = (r + count) as u32;
        }
        Axis::Columns => {
            let size = w[before.min(c - 1)];
            w.splice(before..before, std::iter::repeat(size).take(count));
            let mut out = Vec::with_capacity(r * (c + count));
            let mut it = cells.into_iter();
            for _ in 0..r {
                let row: Vec<TableCell> = it.by_ref().take(c).collect();
                out.extend(row[..before].iter().cloned());
                let blank = empty_cell_like(&row[before.min(c - 1)]);
                out.extend(std::iter::repeat(blank).take(count));
                out.extend(row[before..].iter().cloned());
            }
            cells = out;
            g.rect.w += size * count as i64;
            *g.cols = (c + count) as u32;
        }
    }
    *g.widths = w;
    *g.heights = h;
    *g.cells = cells;
    Ok(())
}

/// Delete `count` rows/columns from `first` with their text, like `Rows(n).Delete`: the
/// table shrinks by their size. Deleting every row or every column is refused.
pub fn delete_tracks(
    shape: &mut Shape,
    axis: Axis,
    first: usize,
    count: usize,
) -> Result<(), CommandError> {
    let g = grid(shape)?;
    let (r, c) = ((*g.rows).max(1) as usize, (*g.cols).max(1) as usize);
    let n = if axis == Axis::Rows { r } else { c };
    if count == 0 || first >= n || first + count > n {
        return Err(CommandError::BadTrackRange(axis));
    }
    if count >= n {
        return Err(CommandError::LastTrack(axis));
    }
    let mut w = tracks_of(g.widths, c, g.rect.w);
    let mut h = tracks_of(g.heights, r, g.rect.h);
    let mut cells: Vec<TableCell> = std::mem::take(g.cells);
    cells.resize_with(r * c, empty_cell);
    match axis {
        Axis::Rows => {
            g.rect.h -= h.drain(first..first + count).sum::<i64>();
            if g.set.len() == r {
                g.set.drain(first..first + count);
            } else {
                g.set.clear();
            }
            cells.drain(first * c..(first + count) * c);
            *g.rows = (r - count) as u32;
        }
        Axis::Columns => {
            g.rect.w -= w.drain(first..first + count).sum::<i64>();
            let mut out = Vec::with_capacity(r * (c - count));
            let mut it = cells.into_iter();
            for _ in 0..r {
                out.extend(it.by_ref().take(first));
                it.by_ref().take(count).for_each(drop);
                out.extend(it.by_ref().take(c - first - count));
            }
            cells = out;
            *g.cols = (c - count) as u32;
        }
    }
    *g.widths = w;
    *g.heights = h;
    *g.cells = cells;
    Ok(())
}

/// The rectangle `[first_row, last_row, first_col, last_col]` (0-based, inclusive) of the
/// cell each slot (row-major) belongs to: its own slot for an ordinary cell, the whole
/// rectangle of a merged cell for the cell's top left slot and for every slot it covers
/// (spec 4E.2; `row_span` / `col_span` of [`TableCell`]).
pub fn slot_rects(rows: usize, cols: usize, cells: &[TableCell]) -> Vec<[usize; 4]> {
    let mut out: Vec<[usize; 4]> = (0..rows * cols)
        .map(|i| [i / cols, i / cols, i % cols, i % cols])
        .collect();
    for (i, c) in cells.iter().enumerate().take(rows * cols) {
        if c.row_span == 0 || (c.row_span == 1 && c.col_span <= 1) {
            continue;
        }
        let (r, k) = (i / cols, i % cols);
        let rect = [
            r,
            (r + c.row_span as usize - 1).min(rows - 1),
            k,
            (k + c.col_span.max(1) as usize - 1).min(cols - 1),
        ];
        for rr in rect[0]..=rect[1] {
            for cc in rect[2]..=rect[3] {
                out[rr * cols + cc] = rect;
            }
        }
    }
    out
}

/// The rectangle Merge Cells would make from the slot rectangle `rect` (`[first_row, last_row,
/// first_col, last_col]`): it grows until it holds every merged cell it touches, as Publisher's
/// does (merging two cells that are the corners of a block merges the whole block, and a block
/// that cuts through a merged cell takes the whole cell). `None` when the result is one cell.
pub fn merge_rect(rows: usize, cols: usize, cells: &[TableCell], rect: [usize; 4]) -> Option<[usize; 4]> {
    if rows == 0 || cols == 0 || rect[0] > rect[1] || rect[2] > rect[3] || rect[1] >= rows || rect[3] >= cols {
        return None;
    }
    let rects = slot_rects(rows, cols, cells);
    let mut r = rect;
    loop {
        let before = r;
        for rr in r[0]..=r[1] {
            for cc in r[2]..=r[3] {
                let q = rects[rr * cols + cc];
                r = [r[0].min(q[0]), r[1].max(q[1]), r[2].min(q[2]), r[3].max(q[3])];
            }
        }
        if r == before {
            break;
        }
    }
    let one_cell = rects[r[0] * cols + r[2]] == r;
    (!one_cell).then_some(r)
}

fn has_text(c: &TableCell) -> bool {
    c.paragraphs.iter().any(|p| p.runs.iter().any(|r| !r.text.is_empty()))
}

/// The text of merged cells, joined the way Publisher joins it (research 2026-12-02): the cells
/// in reading order, each cell's text running on from the one before (its last paragraph
/// continues into the next cell's first) with one space after the text of every non-empty
/// cell except the last cell of the merge; empty cells add nothing; each cell's runs keep their
/// own formatting. All cells empty: the first cell's (empty) paragraphs.
pub fn join_cell_text(cells: &[&TableCell]) -> Vec<Paragraph> {
    let mut out: Vec<Paragraph> = Vec::new();
    let n = cells.len();
    for (k, cell) in cells.iter().enumerate() {
        if !has_text(cell) {
            continue;
        }
        let mut paras = cell.paragraphs.clone();
        if k + 1 < n {
            if let Some(run) = paras.last_mut().and_then(|p| p.runs.iter_mut().rev().find(|r| !r.text.is_empty())) {
                run.text.push(' ');
            }
        }
        if out.is_empty() {
            out = paras;
        } else {
            let first = paras.remove(0);
            if let Some(last) = out.last_mut() {
                last.runs.extend(first.runs);
            }
            out.extend(paras);
        }
    }
    if out.is_empty() {
        out = cells[0].paragraphs.clone();
    }
    out
}

/// Layout > Merge Cells: the slots of `rect` (`[first_row, last_row, first_col, last_col]`,
/// grown by [`merge_rect`]) become one cell. Its top left slot holds the joined text
/// ([`join_cell_text`]) and spans the rectangle; the other slots are covered (`row_span` 0, empty).
pub fn merge_cells(shape: &mut Shape, rect: [usize; 4]) -> Result<(), CommandError> {
    let id = shape.id;
    let ShapeKind::Table { rows, cols, cells, .. } = &mut shape.kind else {
        return Err(CommandError::NotTable(id));
    };
    let (r, c) = ((*rows).clamp(1, 1000) as usize, (*cols).clamp(1, 1000) as usize);
    if rect[0] > rect[1] || rect[2] > rect[3] || rect[1] >= r || rect[3] >= c {
        return Err(CommandError::BadCellRange(id));
    }
    cells.resize_with(r * c, empty_cell);
    let rect = merge_rect(r, c, cells, rect).ok_or(CommandError::NothingToMerge(id))?;
    let rects = slot_rects(r, c, cells);
    // The cells inside the rectangle, each once, in reading order (a merged cell by its top
    // left slot).
    let anchors: Vec<usize> = (rect[0]..=rect[1])
        .flat_map(|rr| (rect[2]..=rect[3]).map(move |cc| rr * c + cc))
        .filter(|&i| rects[i][0] * c + rects[i][2] == i)
        .collect();
    let joined = {
        let list: Vec<&TableCell> = anchors.iter().map(|&i| &cells[i]).collect();
        join_cell_text(&list)
    };
    let first = rect[0] * c + rect[2];
    for rr in rect[0]..=rect[1] {
        for cc in rect[2]..=rect[3] {
            let i = rr * c + cc;
            if i == first {
                continue;
            }
            let mut covered = empty_cell();
            covered.margins_emu = cells[i].margins_emu;
            covered.text_direction = cells[i].text_direction;
            covered.merged = true;
            covered.row_span = 0;
            cells[i] = covered;
        }
    }
    let cell = &mut cells[first];
    cell.paragraphs = joined;
    cell.merged = true;
    cell.row_span = (rect[1] - rect[0] + 1) as u32;
    cell.col_span = (rect[3] - rect[2] + 1) as u32;
    Ok(())
}

/// The merged cell that holds slot (`row`, `col`) as `[first_row, last_row, first_col,
/// last_col]`; `None` for an ordinary cell or a slot outside the table.
pub fn merged_cell_at(rows: usize, cols: usize, cells: &[TableCell], row: usize, col: usize) -> Option<[usize; 4]> {
    if row >= rows || col >= cols {
        return None;
    }
    let r = slot_rects(rows, cols, cells)[row * cols + col];
    (r[0] != r[1] || r[2] != r[3]).then_some(r)
}

/// Layout > Split Cells: the merged cell that holds slot (`row`, `col`) becomes ordinary cells
/// again, one per slot of its rectangle. Publisher 2021 keeps all the text in the top left cell
/// and leaves the others empty (research tblsplit-2026-12-02); the cells keep the formatting
/// they had before the merge where this model still has it (margins, text direction).
pub fn split_cell(shape: &mut Shape, row: usize, col: usize) -> Result<(), CommandError> {
    let id = shape.id;
    let ShapeKind::Table { rows, cols, cells, .. } = &mut shape.kind else {
        return Err(CommandError::NotTable(id));
    };
    let (r, c) = ((*rows).clamp(1, 1000) as usize, (*cols).clamp(1, 1000) as usize);
    if row >= r || col >= c {
        return Err(CommandError::BadCellRange(id));
    }
    cells.resize_with(r * c, empty_cell);
    let rect = merged_cell_at(r, c, cells, row, col).ok_or(CommandError::NothingToSplit(id))?;
    let first = rect[0] * c + rect[2];
    let blank = empty_cell_like(&cells[first]).paragraphs;
    for rr in rect[0]..=rect[1] {
        for cc in rect[2]..=rect[3] {
            let i = rr * c + cc;
            let cell = &mut cells[i];
            if i != first {
                cell.paragraphs = blank.clone();
            }
            cell.row_span = 1;
            cell.col_span = 1;
            cell.merged = false;
        }
    }
    // A slot that is still inside another merged cell keeps the flag (the merged flag marks
    // every slot of a table that has merged cells).
    let still = slot_rects(r, c, cells);
    for (i, cell) in cells.iter_mut().enumerate().take(r * c) {
        let q = still[i];
        cell.merged = q[0] != q[1] || q[2] != q[3];
    }
    Ok(())
}

/// Publisher grows a table row to fit its text (`GrowToFitText`, spec 4E.1): a row is as
/// high as its tallest cell's text plus that cell's top and bottom margins, and never lower
/// than the height it was set to (`row_set_emu`, else the stored height). Call it after
/// anything that changes cell text, formatting, row heights or column widths: rows grow or
/// shrink back, and the frame height follows the sum of the rows. Does nothing for other
/// shapes, for tables with merged cells, or while no row is taller than its set height.
pub fn fit_rows(shape: &mut Shape) {
    let ShapeKind::Table {
        rows,
        cols,
        col_widths_emu,
        row_heights_emu,
        row_set_emu,
        cells,
    } = &mut shape.kind
    else {
        return;
    };
    if cells.iter().any(|c| c.merged) {
        return;
    }
    let (r, c) = ((*rows).clamp(1, 1000) as usize, (*cols).clamp(1, 1000) as usize);
    let stored = row_heights_emu.len() == r;
    let widths = tracks_of(col_widths_emu, c, shape.rect.w);
    let heights = tracks_of(row_heights_emu, r, shape.rect.h);
    let set = if row_set_emu.len() == r { row_set_emu.clone() } else { heights.clone() };
    let mut need = vec![0i64; r];
    {
        let mut guard = crate::story::FLOW.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = guard
            .get_or_insert_with(|| pub2pdf::FlowContext::new(&pub2pdf::Options::default()));
        for (i, cell) in cells.iter().enumerate().take(r * c) {
            if cell.text_direction != TextDirection::Horizontal {
                continue; // turned text runs along the column; it does not set the row height
            }
            let m = cell.margins_emu;
            let width_pt = (widths[i % c] - m[0] - m[2]) as f32 / 12_700.0;
            let paras = crate::export::flow_paragraphs(&cell.paragraphs);
            let text_pt = ctx.text_height(&paras, width_pt);
            let emu = (f64::from(text_pt) * 12_700.0).ceil() as i64 + m[1] + m[3];
            need[i / c] = need[i / c].max(emu);
        }
    }
    let grown: Vec<i64> = set.iter().zip(&need).map(|(&s, &n)| s.max(n)).collect();
    if grown == set {
        // Nothing is taller than its set height: rows are at their set heights.
        if stored && heights != set {
            shape.rect.h += set.iter().sum::<i64>() - heights.iter().sum::<i64>();
            *row_heights_emu = set;
        }
        row_set_emu.clear();
    } else {
        shape.rect.h += grown.iter().sum::<i64>() - heights.iter().sum::<i64>();
        *row_heights_emu = grown;
        *row_set_emu = set;
    }
}
