//! "Edit in place" saving for `.pub` files.
//!
//! A document opened from a file keeps the file's original bytes plus a link from every editor shape
//! back to its source (page index, shape index, story). On save the editor model is
//! compared with the model as it was when the file was opened (the baseline); moves and
//! resizes become `set_shape_frame` calls and changed text becomes one `set_story_text_keep_formatting`
//! call per story. Anything else that changed is reported as an "unsupported change" so the
//! caller can warn instead of silently dropping data. A publication made in the editor
//! saves the same way against a generated blank ([`SaveSource::for_new`]).

use crate::model::*;
use pub_format as pf;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug)]
pub enum SaveError {
    Write(pub_write::WriteError),
    Io(std::io::Error),
    /// The bytes produced by the writer could not be read back; nothing was written.
    Verify(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Write(e) => write!(f, "{e}"),
            SaveError::Io(e) => write!(f, "{e}"),
            SaveError::Verify(e) => write!(f, "the saved file failed its check ({e})"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<pub_write::WriteError> for SaveError {
    fn from(e: pub_write::WriteError) -> Self {
        SaveError::Write(e)
    }
}
impl From<std::io::Error> for SaveError {
    fn from(e: std::io::Error) -> Self {
        SaveError::Io(e)
    }
}

/// Where an editor shape came from in the source file.
#[derive(Debug, Clone, Copy)]
struct Link {
    page: usize,
    shape: usize,
    /// The shape is a child of a rotated group (spec 4J): moving it is not supported.
    group_rotated: bool,
}

/// The frames of one story (a standalone text box, or a linked chain in chain order).
#[derive(Debug, Clone)]
struct Unit {
    /// Index into the file's stories (as taken by `pub_write::set_story_text_keep_formatting`).
    story_index: usize,
    frames: Vec<ShapeId>,
    /// `mid_para[i]`: frame `i` starts in the middle of the paragraph frame `i - 1` ends in.
    mid_para: Vec<bool>,
    /// The overflow: story text after the last frame's break, exactly as read. It is in no
    /// frame, so it is appended to the story when saving (never dropped).
    tail: Vec<Paragraph>,
    /// The first tail paragraph continues the last frame's last paragraph.
    tail_mid: bool,
}

/// A moved or resized shape.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub rect: crate::geometry::Rect,
}

/// A shape whose fill, outline, rotation or line flips changed.
#[derive(Debug, Clone, PartialEq)]
pub struct LookChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub look: pub_write::ShapeLook,
}

/// A text box whose text direction changed (research 2026-11-29).
#[derive(Debug, Clone, PartialEq)]
pub struct DirectionChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub dir: pub_format::TextDirection,
}

/// A text box whose margins changed (spec 4U).
#[derive(Debug, Clone, PartialEq)]
pub struct MarginChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    /// Left, top, right, bottom in EMU.
    pub margins_emu: [u32; 4],
}

/// A text box whose vertical alignment changed (spec 4V).
#[derive(Debug, Clone, PartialEq)]
pub struct VerticalAlignChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub align: pub_format::VerticalAlign,
}

/// A table of the file (same grid) whose cells' text directions changed: the direction of every
/// cell, row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct CellDirectionChange {
    pub id: ShapeId,
    /// The table's `Contents` object number in the source file.
    pub object: u32,
    pub dirs: Vec<pub_format::TextDirection>,
}

/// A shape whose text wrap type changed (spec 4K).
#[derive(Debug, Clone, PartialEq)]
pub struct WrapChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub wrap: pub_format::WrapType,
}

/// A text box whose column count or gap changed (spec 4I).
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub columns: u32,
    pub gap_emu: i64,
}

/// A story whose text changed.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryChange {
    pub story_index: usize,
    pub text: String,
    /// Text offsets (UTF-16 units) of the page-number fields the story has now (spec 4T.3).
    pub fields: Vec<usize>,
    /// The data fields the story has now, with the column of the data source each shows
    /// (spec 4T.14).
    pub data_fields: Vec<pub_write::DataFieldAt>,
}

/// The tab-separated copy of a data file that Publisher can read (spec 4T.14), written next to
/// the original when the file is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataCopy {
    pub path: String,
    pub text: String,
}

/// A table whose cell text changed: one string per cell, row-major, paragraphs joined by `\n`.
#[derive(Debug, Clone, PartialEq)]
pub struct TableChange {
    pub id: ShapeId,
    pub story_index: usize,
    pub cells: Vec<String>,
}

/// A story or table whose character or paragraph formatting changed: the formatting the
/// edited paragraphs must carry, at UTF-16 offsets of the story text after the text
/// changes of the same plan are applied.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatChange {
    pub story_index: usize,
    /// Set when the story belongs to a table.
    pub table: Option<ShapeId>,
    pub chars: Vec<pub_write::CharSpan>,
    pub paras: Vec<pub_write::ParaSpan>,
    /// Bullets, numbering and indents of the edited paragraphs (spec 4R); written after
    /// `paras`. Empty for tables.
    pub lists: Vec<pub_write::ListSpan>,
    /// The named style of each edited paragraph (written first), and the style each one is
    /// formatted on top of.
    pub styled: Vec<pub_write::ParaStyleSpan>,
    pub bases: Vec<pub_write::ParaBase>,
}

/// The style sheet to write (spec 6.3.2): every style in its final order.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleSheetChange {
    pub styles: Vec<pub_write::StyleOut>,
}

/// A new stacking order for the shapes of one page.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderChange {
    pub page: usize,
    /// Shape ids, back-most first.
    pub ids: Vec<ShapeId>,
    /// The same shapes as indexes into the source file's page, back-most first.
    pub order: Vec<usize>,
}

/// A group created or dissolved since the file was opened (spec 4J-b).
#[derive(Debug, Clone, PartialEq)]
pub enum GroupChange {
    /// Group these members (ids, and their shape indexes in the source file's page).
    Group {
        page: usize,
        group: ShapeId,
        members: Vec<ShapeId>,
        shapes: Vec<usize>,
    },
    /// Ungroup the file's group shape at this index of the source page.
    Ungroup {
        page: usize,
        group: ShapeId,
        shape: usize,
        members: Vec<ShapeId>,
    },
}

/// A plain text box created since the file was opened (spec 4L). Frame in points from the
/// page's top-left corner; paragraphs of `text` are separated by `\r`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTextBox {
    pub id: ShapeId,
    pub page_index: usize,
    /// Creation sequence shared with [`NewShape`]: new objects are written in this order.
    pub seq: usize,
    pub left_pt: f64,
    pub top_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub text: String,
    /// The formatted paragraphs, written after the plain text is added.
    pub paragraphs: Vec<Paragraph>,
    /// Text offsets (UTF-16 units) of the page-number fields in `text` (spec 4T.3).
    pub fields: Vec<usize>,
    /// The data fields in `text`, with the column each shows (spec 4T.14).
    pub data_fields: Vec<pub_write::DataFieldAt>,
    /// Text columns (1 = none) and the gap between them, EMU (spec 4I); written after the box is added.
    pub columns: u32,
    pub column_gap_emu: i64,
    /// The direction of the box's text (research 2026-11-29); written after the box is added.
    pub text_direction: pub_format::TextDirection,
    /// Text margins left, top, right, bottom, EMU (spec 4U); written when they differ from
    /// the 0.04 in Publisher gives a new box.
    pub inset_emu: [i64; 4],
    /// Vertical alignment of the text (spec 4V); written when it is not top.
    pub vertical_align: pub_format::VerticalAlign,
}

/// A plain rectangle, oval or line created since the file was opened (spec 4N). Frame in
/// points from the page's top-left corner; a line is described by its normalised box and
/// flip flags.
#[derive(Debug, Clone, PartialEq)]
pub struct NewShape {
    pub id: ShapeId,
    pub page_index: usize,
    /// Creation sequence shared with [`NewTextBox`].
    pub seq: usize,
    pub kind: pub_write::NewShapeKind,
    pub left_pt: f64,
    pub top_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub style: pub_write::ShapeStyle,
}

/// A picture inserted since the file was opened (spec 4C.1). Frame in points from the
/// page's top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPicture {
    pub id: ShapeId,
    pub page_index: usize,
    /// Creation sequence shared with [`NewTextBox`] and [`NewShape`].
    pub seq: usize,
    pub data: Arc<Vec<u8>>,
    pub format: pub_write::PictureKind,
    pub file_name: String,
    /// The source file's last-write time as a FILETIME, when known.
    pub modified: Option<u64>,
    pub left_pt: f64,
    pub top_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
}

/// A picture of the file that now shows another image (Change Picture, spec 4C.1.6). A
/// new frame is a separate [`FrameChange`].
#[derive(Debug, Clone, PartialEq)]
pub struct PictureChange {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    /// The picture's `Contents` object number in the source file.
    pub object: u32,
    pub data: Arc<Vec<u8>>,
    pub format: pub_write::PictureKind,
    pub file_name: String,
    pub modified: Option<u64>,
}

/// A picture of the file that was deleted (spec 4C.1.7).
#[derive(Debug, Clone, PartialEq)]
pub struct PictureDeletion {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub object: u32,
}

/// A table created since the file was opened (spec 4E.1). Positions and track sizes in EMU
/// from the page's top-left corner; `texts` has one string per cell, row-major, paragraphs
/// joined by `\n`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTableObject {
    pub id: ShapeId,
    pub page_index: usize,
    /// Creation sequence shared with the other new objects.
    pub seq: usize,
    pub left_emu: i64,
    pub top_emu: i64,
    pub widths: Vec<u32>,
    pub heights: Vec<u32>,
    pub texts: Vec<String>,
    /// The formatted paragraphs of all cells in story order, written after the table is added.
    pub paragraphs: Vec<Paragraph>,
    /// The text direction of each cell, row-major.
    pub directions: Vec<pub_format::TextDirection>,
    /// The merged cells as rectangles `[first_row, last_row, first_column, last_column]`.
    pub merges: Vec<[u32; 4]>,
}

/// A table of the file whose rows or columns changed: it is replaced (deleted and added again
/// at the same place with the edited grid, spec 4E.1.7a), which is what the writer's row and
/// column inserts and deletes do. The result is the same for any series of such edits, so
/// the editor's final grid is written; cell formatting is written back afterwards.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRebuild {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    /// The table's `Contents` object number in the source file.
    pub object: u32,
    pub left_emu: i64,
    pub top_emu: i64,
    pub widths: Vec<u32>,
    pub heights: Vec<u32>,
    pub texts: Vec<String>,
    pub paragraphs: Vec<Paragraph>,
    /// The text direction of each cell, row-major.
    pub directions: Vec<pub_format::TextDirection>,
    /// The merged cells as rectangles `[first_row, last_row, first_column, last_column]`.
    pub merges: Vec<[u32; 4]>,
    /// Filled in by [`SaveSource::build`]: the new table's object number.
    pub new_object: Option<u32>,
    /// Filled in by [`SaveSource::build`]: the page's stacking order was put back (the new
    /// table is written on top of the page, then moved to where it was).
    pub order_restored: bool,
}

/// A table of the file that was deleted (spec 4E.1.5).
#[derive(Debug, Clone, PartialEq)]
pub struct TableDeletion {
    pub page: usize,
    pub shape: usize,
    pub id: ShapeId,
    pub object: u32,
}

/// One page operation, in the order it is applied. Indexes refer to the file as it is
/// when the step runs (see [`SavePlan::page_ops`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageOp {
    /// Delete the page and everything on it.
    Delete { index: usize },
    /// Move a page so that it becomes page `to`.
    Move { from: usize, to: usize },
    /// Add a blank page after page `after`; `None` puts it first.
    Add { after: Option<usize> },
    /// Duplicate page `index` (spec 4P.5); the copy becomes page `index + 1`.
    Duplicate { index: usize },
}

/// Where each page of the opened file ends up after `ops`: `None` for a deleted page.
fn page_map(pages: usize, ops: &[PageOp]) -> Vec<Option<usize>> {
    // `Some(original)` for a page of the file, `None` for a page added by the plan.
    let mut list: Vec<Option<usize>> = (0..pages).map(Some).collect();
    for op in ops {
        match *op {
            PageOp::Delete { index } if index < list.len() => {
                list.remove(index);
            }
            PageOp::Move { from, to } if from < list.len() && to < list.len() => {
                let p = list.remove(from);
                list.insert(to, p);
            }
            PageOp::Add { after } => {
                let at = after.map_or(0, |a| (a + 1).min(list.len()));
                list.insert(at, None);
            }
            PageOp::Duplicate { index } if index < list.len() => {
                list.insert(index + 1, None);
            }
            _ => {}
        }
    }
    (0..pages)
        .map(|i| list.iter().position(|p| *p == Some(i)))
        .collect()
}

/// Page Setup changes (spec 4Q): a new page size (every page) and/or new margin guides.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageSetupChange {
    pub size: Option<(i64, i64)>,
    pub margins: Option<Margins>,
}

/// A master of the file renamed (spec 4T.9). `index` is its place in the final master list.
#[derive(Debug, Clone, PartialEq)]
pub struct MasterRename {
    pub index: usize,
    pub letter: char,
    pub name: String,
}

/// A master added since the file was opened; added after the last master, in this order.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMaster {
    pub letter: char,
    pub name: String,
}

/// The master a page should use and whether it ignores it (spec 4T.2, 4T.9). `master` is an
/// index into the final master list.
#[derive(Debug, Clone, PartialEq)]
pub struct PageMasterChange {
    pub page: PageId,
    pub master: Option<usize>,
    pub ignore: bool,
}

/// A new, changed or removed page or master background (spec 4Y). `surface` is the page's index
/// in the final document, or a [`master_surface`] index of the final master list.
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundChange {
    pub surface: usize,
    pub background: Option<PageBackground>,
}

/// New, changed or removed ruler guides of a page or master (spec 4T.12): the whole new set.
/// `surface` is as in [`BackgroundChange`].
#[derive(Debug, Clone, PartialEq)]
pub struct RulerGuideChange {
    pub surface: usize,
    pub guides: Vec<RulerGuide>,
}

/// What a save would do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavePlan {
    /// Page deletions, moves and additions. Application order of a whole plan (so that the
    /// shape and story indexes the other steps use stay valid): 1. every per-page edit
    /// (groups, looks, wraps, columns, frames, stories, tables, formats, stacking order) on
    /// the ORIGINAL page and shape indexes; 2. page deletions, highest page first; 3. page
    /// moves, which bring the surviving pages into their final relative order; 4. page
    /// additions, in final page order, each `after` the page that precedes it in the
    /// final document (which is already in place); 5. new text boxes and shapes, on the
    /// FINAL page indexes (so they can sit on a page added in step 4). Stories of deleted
    /// text boxes stay in the file as unreferenced orphans (spec 4P.4). A page made by
    /// Duplicate Page whose content still equals its source's is a `Duplicate` step (in
    /// the same slot as an addition, followed by a `Move` when the copy is not right
    /// after its source); otherwise it is an addition plus new objects.
    pub page_ops: Vec<PageOp>,
    /// The editor pages written as page duplicates (copy, source), in the order of the
    /// `Duplicate` steps.
    pub duplicated: Vec<(PageId, PageId)>,
    /// Ungroups first, then groups.
    pub groups: Vec<GroupChange>,
    pub frames: Vec<FrameChange>,
    /// Fill, outline, rotation and flip changes; applied before the frames.
    pub looks: Vec<LookChange>,
    /// Wrap type changes, then column changes; applied after the looks.
    pub wraps: Vec<WrapChange>,
    pub columns: Vec<ColumnChange>,
    /// Text direction changes of text boxes and of the cells of existing tables; applied
    /// after the columns.
    pub directions: Vec<DirectionChange>,
    pub cell_directions: Vec<CellDirectionChange>,
    /// Text margin changes of text boxes; applied after the text directions.
    pub margins: Vec<MarginChange>,
    /// Vertical alignment changes of text boxes; applied after the margins.
    pub vertical_aligns: Vec<VerticalAlignChange>,
    pub stories: Vec<StoryChange>,
    pub tables: Vec<TableChange>,
    pub formats: Vec<FormatChange>,
    pub orders: Vec<OrderChange>,
    /// New plain text boxes, in creation order; applied last.
    pub new_text_boxes: Vec<NewTextBox>,
    /// New rectangles, ovals and lines, in creation order; applied last, interleaved with
    /// the new text boxes by `seq`.
    pub new_shapes: Vec<NewShape>,
    /// New pictures, in creation order; applied last, interleaved with the other new
    /// objects by `seq`.
    pub new_pictures: Vec<NewPicture>,
    /// Pictures with another image; applied first, by object number.
    pub picture_changes: Vec<PictureChange>,
    /// Deleted pictures; applied after every step that uses the source file's shape
    /// indexes (and before the page operations).
    pub deleted_pictures: Vec<PictureDeletion>,
    /// Deleted tables, then tables with new rows or columns (replaced); applied right after
    /// the deleted pictures, by object number.
    pub deleted_tables: Vec<TableDeletion>,
    pub table_rebuilds: Vec<TableRebuild>,
    /// New tables, in creation order; applied last, interleaved with the other new objects.
    pub new_tables: Vec<NewTableObject>,
    /// Masters deleted (indexes in the opened file, highest first), renamed (final index),
    /// and added; applied after the page operations, in this order. Then every page's master
    /// is set (`page_masters`, on the final page list) and the new objects are written.
    pub deleted_masters: Vec<usize>,
    pub renamed_masters: Vec<MasterRename>,
    pub new_masters: Vec<NewMaster>,
    pub page_masters: Vec<PageMasterChange>,
    /// New, changed and removed page and master backgrounds (spec 4Y), on the final page and
    /// master indexes; applied after the masters and before the new objects.
    pub backgrounds: Vec<BackgroundChange>,
    /// New, changed and removed ruler guides (spec 4T.12), on the final page and master indexes;
    /// applied right after the backgrounds.
    pub ruler_guides: Vec<RulerGuideChange>,
    /// A new page size and/or new margins. Applied after everything else: every other step
    /// is planned in the page's OLD size (the plan is made on the document shifted back by
    /// [`SaveSource::rebased`]), because the writer converts positions with the file's
    /// current page size, shapes keep their anchor from the page centre when the size
    /// changes (spec 4Q.4), and shapes that leave the page are moved to the scratch area by
    /// the writer, after which the source file's shape indexes no longer hold.
    pub page_setup: Option<PageSetupChange>,
    /// The page-number sections (spec 4T.4) when they differ from the file's: the whole list,
    /// written after the page operations (the section object is created when the file has
    /// none). Empty = the sections are as in the file.
    pub sections: Vec<pub_write::SectionOut>,
    /// The two-page spread view when it differs from the file's (spec 4ZA).
    pub two_page_spread: Option<bool>,
    /// The sheet layout (spec 4ZB) when it differs from the file's: margins and gaps of several
    /// pages per sheet, written after the page operations.
    pub sheet: Option<pub_write::SheetOut>,
    /// New summary properties (spec 4ZC), the whole set.
    pub properties: Option<DocProperties>,
    /// The style sheet, when styles were added, deleted, renamed or changed; written first.
    pub styles: Option<StyleSheetChange>,
    /// The data source: `Some(None)` removes it, `Some(Some(_))` connects or changes it
    /// (spec 4T.14); the fields of the text are in `stories` and `new_text_boxes`.
    pub data_source: Option<Option<pub_write::DataSourceOut>>,
    /// The tab-separated copy to write beside a CSV data file when the source is connected.
    pub data_copy: Option<DataCopy>,
    /// The document's styles at planning time (formatting of table cells is planned
    /// against them); not part of what is written.
    pub(crate) sheet_now: Vec<crate::styles::Style>,
    /// Human-readable descriptions of changes that cannot be saved yet.
    pub unsupported: Vec<String>,
}

impl SavePlan {
    pub fn is_empty(&self) -> bool {
        self.page_ops.is_empty()
            && self.frames.is_empty()
            && self.looks.is_empty()
            && self.wraps.is_empty()
            && self.columns.is_empty()
            && self.directions.is_empty()
            && self.cell_directions.is_empty()
            && self.margins.is_empty()
            && self.vertical_aligns.is_empty()
            && self.stories.is_empty()
            && self.tables.is_empty()
            && self.formats.is_empty()
            && self.orders.is_empty()
            && self.groups.is_empty()
            && self.new_text_boxes.is_empty()
            && self.new_shapes.is_empty()
            && self.new_pictures.is_empty()
            && self.picture_changes.is_empty()
            && self.deleted_pictures.is_empty()
            && self.deleted_tables.is_empty()
            && self.table_rebuilds.is_empty()
            && self.new_tables.is_empty()
            && self.page_setup.is_none()
            && self.sections.is_empty()
            && self.two_page_spread.is_none()
            && self.sheet.is_none()
            && self.properties.is_none()
            && self.deleted_masters.is_empty()
            && self.renamed_masters.is_empty()
            && self.new_masters.is_empty()
            && self.page_masters.is_empty()
            && self.backgrounds.is_empty()
            && self.ruler_guides.is_empty()
            && self.styles.is_none()
            && self.data_source.is_none()
            && self.unsupported.is_empty()
    }
}

/// The original file and everything needed to patch it from the edited model.
#[derive(Debug, Clone)]
pub struct SaveSource {
    original: Arc<Vec<u8>>,
    baseline: Document,
    links: HashMap<ShapeId, Link>,
    units: Vec<Unit>,
    /// Table shapes and the index of the story holding their cell text.
    tables: HashMap<ShapeId, usize>,
    /// The document save counter was already raised for this opened file (spec 4M).
    counter_bumped: bool,
    /// The file has a style sheet (`STSH` chunks) that can be rewritten.
    sheet_in_file: bool,
}

/// The section list to write: each editor section takes the next record of the file that
/// matches it in everything but the start page (its other items are kept); a section with
/// no such record (a new one, or one whose numbering changed) is written from scratch.
fn section_records(file: &[Section], now: &[Section]) -> Vec<pub_write::SectionOut> {
    let mut at = 0;
    now.iter()
        .map(|n| {
            let keep = (at..file.len()).find(|&k| {
                let f = &file[k];
                f.first_number == n.first_number
                    && f.format == n.format
                    && f.hide_first_page_hf == n.hide_first_page_hf
            });
            if let Some(k) = keep {
                at = k + 1;
            }
            pub_write::SectionOut {
                start_page: n.start_page,
                first_number: n.first_number,
                format: n.format.stored(),
                hide_first_page_hf: n.hide_first_page_hf,
                keep,
            }
        })
        .collect()
}

/// Text offsets (UTF-16 units, one unit per paragraph break) of the page-number field runs
/// of a story, in the text [`story_text_of`] makes.
fn field_offsets(paragraphs: &[Paragraph]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = 0;
    for (i, p) in paragraphs.iter().enumerate() {
        if i > 0 {
            at += 1;
        }
        for r in &p.runs {
            if r.field == Some(crate::model::Field::PageNumber) {
                out.push(at);
            }
            at += r.text.encode_utf16().count();
        }
    }
    out
}

fn story_text_of(paragraphs: &[Paragraph]) -> String {
    paragraphs
        .iter()
        .map(Paragraph::text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a data field can not be saved as: it names a column the data source does not have.
const DATA_FIELD_NO_COLUMN: &str = "data fields that name a column the data source does not have";
/// Repeating table rows are a KernPage feature; Create filled publication gives a plain table.
const REPEATING_TABLE_ROWS: &str = "repeating table rows (use Finish > Create filled publication first)";
/// Fields in table cells are not written.
const DATA_FIELDS_IN_TABLES: &str = "data fields in tables";
/// Publisher keeps one kind of field per story.
const DATA_FIELD_MIXED: &str = "page-number fields and data fields in one story";

/// The data fields of a story (the text [`story_text_of`] makes) with the column of `columns`
/// each names; `None` for a field whose column is not there.
fn data_fields_in(paragraphs: &[Paragraph], columns: &[String]) -> Vec<(usize, usize, Option<usize>)> {
    let mut out = Vec::new();
    let mut at = 0;
    for (i, p) in paragraphs.iter().enumerate() {
        if i > 0 {
            at += 1;
        }
        for r in &p.runs {
            let len = r.text.encode_utf16().count();
            if let Some(crate::model::Field::Data(name)) = &r.field {
                out.push((at, len, columns.iter().position(|c| c == name)));
            }
            at += len;
        }
    }
    out
}

/// [`data_fields_in`] as the writer's list, `None` when a column is missing.
fn writable_data_fields(found: &[(usize, usize, Option<usize>)]) -> Option<Vec<pub_write::DataFieldAt>> {
    found
        .iter()
        .map(|&(cp, len, column)| column.map(|column| pub_write::DataFieldAt { cp, len, column }))
        .collect()
}

/// One new object of a plan.
enum NewObject<'a> {
    TextBox(&'a NewTextBox),
    Shape(&'a NewShape),
    Picture(&'a NewPicture),
    Table(&'a NewTableObject),
}

/// The plan's new text boxes and shapes in creation order.
fn new_objects_in_order(plan: &SavePlan) -> Vec<NewObject<'_>> {
    let mut v: Vec<(usize, NewObject<'_>)> = plan
        .new_text_boxes
        .iter()
        .map(|b| (b.seq, NewObject::TextBox(b)))
        .chain(plan.new_shapes.iter().map(|n| (n.seq, NewObject::Shape(n))))
        .chain(
            plan.new_pictures
                .iter()
                .map(|n| (n.seq, NewObject::Picture(n))),
        )
        .chain(plan.new_tables.iter().map(|n| (n.seq, NewObject::Table(n))))
        .collect();
    v.sort_by_key(|e| e.0);
    v.into_iter().map(|e| e.1).collect()
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn para_align(a: Align) -> pub_write::ParaAlign {
    match a {
        Align::Left => pub_write::ParaAlign::Left,
        Align::Center => pub_write::ParaAlign::Center,
        Align::Right => pub_write::ParaAlign::Right,
        Align::Justify => pub_write::ParaAlign::Justify,
    }
}

/// For each paragraph of `after`: whether it differs from `before` (compared at the same
/// position from the start, or from the end, as formatted text).
fn changed_flags(before: &[Paragraph], after: &[Paragraph]) -> Vec<bool> {
    let (cb, ca) = (
        crate::text::canonical(before),
        crate::text::canonical(after),
    );
    (0..ca.len())
        .map(|i| {
            let from_end = ca.len() - 1 - i;
            let same_start = cb.get(i) == Some(&ca[i]);
            let same_end = from_end < cb.len() && cb[cb.len() - 1 - from_end] == ca[i];
            !(same_start || same_end)
        })
        .collect()
}

/// What `format_spans` makes of the edited paragraphs of a story.
#[derive(Default)]
struct FormatSpans {
    chars: Vec<pub_write::CharSpan>,
    paras: Vec<pub_write::ParaSpan>,
    lists: Vec<pub_write::ListSpan>,
    /// The style of each edited paragraph (file numbering: its place in the sheet).
    styled: Vec<pub_write::ParaStyleSpan>,
    /// The style each edited paragraph is formatted on top of.
    bases: Vec<pub_write::ParaBase>,
    /// Some edited paragraph is in a style with bullets or numbering but has none itself.
    list_removed_from_style: bool,
}

/// The look of a resolved style, in the writer's terms.
fn style_look(r: &crate::styles::Resolved) -> pub_write::StyleLook {
    pub_write::StyleLook {
        font: r.font.clone(),
        size_pt: r.size_pt,
        bold: r.bold,
        italic: r.italic,
        underline: r.underline,
        color: [r.color.0, r.color.1, r.color.2],
        align: para_align(r.align),
        before_pt: r.spacing.space_before_pt,
        after_pt: r.spacing.space_after_pt,
        line: match r.spacing.line {
            crate::model::LineSpacing::Multiple(m) => Some(pub_write::LineRule::Multiple(m)),
            crate::model::LineSpacing::Exactly(pt) => Some(pub_write::LineRule::Exactly(pt)),
            crate::model::LineSpacing::Unknown(_) => None,
        },
        left_pt: r.indents.left_pt,
        first_pt: r.indents.first_line_pt,
        right_pt: r.indents.right_pt,
    }
}

/// The formatting spans of the `changed` paragraphs of a story made of `paras` (each
/// followed by its break). A paragraph that is a single run also formats its break, as
/// formatting a whole paragraph in Publisher does. Each changed paragraph is written on top
/// of its named style (`styles`, whose order is the file's): only what differs from the
/// style is written, and its style is recorded.
fn format_spans(
    before: &[Paragraph],
    paras: &[Paragraph],
    changed: &[bool],
    styles: &[crate::styles::Style],
) -> FormatSpans {
    let mut out = FormatSpans::default();
    let has_list_state =
        |p: &Paragraph| {
            p.list.is_some()
                || p.indents != crate::model::ParaIndents::default()
                || !p.tabs.is_empty()
                || p.drop_cap.is_some()
        };
    let mut pos = 0;
    for (i, (p, &ch)) in paras.iter().zip(changed).enumerate() {
        let runs = crate::text::normalize_runs(&p.runs);
        // Colours are written only for paragraphs whose set of colours changed, so text
        // coloured by the document's scheme keeps that link when only its font changes.
        let recolor = before.get(i).is_none_or(|b| color_set(b) != color_set(p));
        let color = |r: &crate::model::Run| recolor.then_some([r.color.0, r.color.1, r.color.2]);
        let len = utf16_len(&p.text());
        if ch {
            let resolved = crate::styles::resolve(styles, p.style);
            let style_index = styles.iter().position(|s| s.id == p.style).unwrap_or(0) as u32;
            out.styled.push(pub_write::ParaStyleSpan {
                start: pos,
                end: pos + len + 1,
                style: style_index,
            });
            out.bases.push(pub_write::ParaBase {
                start: pos,
                end: pos + len + 1,
                look: style_look(&resolved),
                list: resolved.list.clone(),
                restyled: before.get(i).is_none_or(|b| b.style != p.style),
            });
            let mut at = pos;
            let uniform = runs.len() == 1;
            for r in runs.iter().filter(|r| !r.text.is_empty()) {
                let n = utf16_len(&r.text);
                out.chars.push(pub_write::CharSpan {
                    start: at,
                    end: at + n + usize::from(uniform),
                    format: pub_write::CharFormat {
                        bold: r.bold,
                        italic: r.italic,
                        underline: r.underline,
                        script: script_out(r.script),
                        caps: r.caps,
                        size_pt: r.size_pt,
                        font: r.font.clone(),
                        color: color(r),
                        scheme_color: None,
                        spacing: r.spacing,
                    },
                });
                at += n;
            }
            if len == 0 {
                // An empty paragraph: only its break carries the style.
                let r = &runs[0];
                out.chars.push(pub_write::CharSpan {
                    start: pos,
                    end: pos + 1,
                    format: pub_write::CharFormat {
                        bold: r.bold,
                        italic: r.italic,
                        underline: r.underline,
                        script: script_out(r.script),
                        caps: r.caps,
                        size_pt: r.size_pt,
                        font: r.font.clone(),
                        color: color(r),
                        scheme_color: None,
                        spacing: r.spacing,
                    },
                });
            }
            out.paras.push(pub_write::ParaSpan {
                start: pos,
                end: pos + len + 1,
                align: para_align(p.align),
                spacing: Some(para_spacing(p.spacing)),
            });
            // List items are written for list paragraphs, paragraphs with indents, and
            // paragraphs that were in a list or had indents (the same position from the
            // start or from the end) or whose style has them; other paragraphs keep
            // whatever they have.
            let from_end = paras.len() - 1 - i;
            let was = before.get(i).is_some_and(has_list_state)
                || from_end < before.len() && has_list_state(&before[before.len() - 1 - from_end]);
            let style_has = resolved.list.is_some() || resolved.indents != crate::model::ParaIndents::default();
            if resolved.list.is_some() && p.list.is_none() {
                out.list_removed_from_style = true;
            }
            if has_list_state(p) || was || style_has {
                out.lists.push(pub_write::ListSpan {
                    start: pos,
                    end: pos + len + 1,
                    list: p.list.clone(),
                    indents: p.indents,
                    tabs: p.tabs.clone(),
                    drop_cap: p.drop_cap.clone(),
                });
            }
        }
        pos += len + 1;
    }
    out
}

/// The distinct colours of a paragraph's text.
fn color_set(p: &Paragraph) -> Vec<Rgb> {
    let mut out: Vec<Rgb> = p
        .runs
        .iter()
        .filter(|r| !r.text.is_empty() || p.runs.len() == 1)
        .map(|r| r.color)
        .collect();
    out.sort_by_key(|c| (c.0, c.1, c.2));
    out.dedup();
    out
}

fn para_spacing(s: crate::model::ParaSpacing) -> pub_write::ParaSpacing {
    pub_write::ParaSpacing {
        space_before_pt: s.space_before_pt,
        space_after_pt: s.space_after_pt,
        line: match s.line {
            crate::model::LineSpacing::Multiple(m) => Some(pub_write::LineRule::Multiple(m)),
            crate::model::LineSpacing::Exactly(pt) => Some(pub_write::LineRule::Exactly(pt)),
            crate::model::LineSpacing::Unknown(_) => None,
        },
    }
}

fn paragraphs_of(shape: &Shape) -> &[Paragraph] {
    match &shape.kind {
        ShapeKind::TextBox { paragraphs } => paragraphs,
        _ => &[],
    }
}

impl SaveSource {
    /// `bytes` are the file as read; `source` its parsed form; `model` the document that
    /// `from_pub_flowed(.., source, breaks)` produced (same page and shape order).
    pub fn new(
        bytes: Vec<u8>,
        source: &pf::Document,
        model: &Document,
        breaks: &[Vec<crate::StoryPos>],
    ) -> SaveSource {
        let mut links = HashMap::new();
        let streams = pub_format::Streams::from_cfb(&bytes).ok();
        let rotated = |ss: &pf::Shape| {
            ss.group.is_some()
                && streams
                    .as_ref()
                    .and_then(|st| pf::shape_slots(st, ss.object_number).ok().flatten())
                    .and_then(|sl| sl.child)
                    // Not a known child anchor: do not risk moving it.
                    .is_none_or(|c| c.group_rotation != 0.0)
        };
        for (pi, (sp, mp)) in source.pages.iter().zip(&model.pages).enumerate() {
            for (si, (ss, ms)) in sp.shapes.iter().zip(&mp.shapes).enumerate() {
                links.insert(
                    ms.id,
                    Link {
                        page: pi,
                        shape: si,
                        group_rotated: rotated(ss),
                    },
                );
            }
        }
        // The shapes of the masters are addressed by their master surface index.
        for (mi, (sm, mm)) in source.masters.iter().zip(&model.masters).enumerate() {
            for (si, (ss, ms)) in sm.shapes.iter().zip(&mm.shapes).enumerate() {
                links.insert(
                    ms.id,
                    Link {
                        page: master_surface(mi, false),
                        shape: si,
                        group_rotated: rotated(ss),
                    },
                );
            }
        }
        let numbers = source.story_numbers();

        let id_at = |r: &pf::ShapeRef| {
            model
                .pages
                .get(r.page)
                .and_then(|p| p.shapes.get(r.shape))
                .map(|s| s.id)
        };
        let mut units = Vec::new();
        let mut covered: Vec<pf::ShapeRef> = Vec::new();
        let mut flowed = breaks.iter();
        for chain in source.chains() {
            let ends = if chain.len() > 1 { flowed.next() } else { None };
            covered.extend(chain.iter().copied());
            let shapes: Vec<&pf::Shape> = chain
                .iter()
                .map(|r| &source.pages[r.page].shapes[r.shape])
                .collect();
            let Some(number) = shapes.iter().find_map(|s| s.story) else {
                continue;
            };
            let Some(story_index) = numbers.iter().position(|&n| n == number) else {
                continue;
            };
            if shapes.iter().any(|s| s.table.is_some()) {
                continue;
            }
            let Some(frames) = chain.iter().map(id_at).collect::<Option<Vec<_>>>() else {
                continue;
            };
            let mut mid_para = vec![false; frames.len()];
            if let Some(ends) = ends {
                for (i, flag) in mid_para.iter_mut().enumerate().skip(1) {
                    *flag = ends.get(i - 1).is_some_and(|e| e.1 > 0);
                }
            }
            let (mut tail, mut tail_mid) = (Vec::new(), false);
            if let Some(last) = ends.and_then(|e| e.get(frames.len() - 1)).copied() {
                let story = shapes
                    .iter()
                    .find(|s| !s.paragraphs.is_empty())
                    .map(|s| &s.paragraphs);
                if let Some(story) = story {
                    let sch = source.color_scheme.as_ref();
                    tail = crate::convert::story_slice(story, last, (story.len(), 0))
                        .iter()
                        .map(|p| crate::convert::paragraph(p, sch))
                        .collect();
                    tail_mid = last.1 > 0 && !tail.is_empty();
                }
            }
            units.push(Unit {
                story_index,
                frames,
                mid_para,
                tail,
                tail_mid,
            });
        }
        // Text boxes with a story but no chain information.
        for (pi, page) in source.pages.iter().enumerate() {
            for (si, s) in page.shapes.iter().enumerate() {
                let r = pf::ShapeRef {
                    page: pi,
                    shape: si,
                };
                if covered.contains(&r) || s.table.is_some() {
                    continue;
                }
                let (Some(number), Some(id)) = (s.story, id_at(&r)) else {
                    continue;
                };
                if let Some(story_index) = numbers.iter().position(|&n| n == number) {
                    units.push(Unit {
                        story_index,
                        frames: vec![id],
                        mid_para: vec![false],
                        tail: Vec::new(),
                        tail_mid: false,
                    });
                }
            }
        }
        // The text boxes of the masters, one story each (a chain across master shapes is
        // not followed: its frames get no unit, so editing their text is reported).
        let chained: std::collections::HashSet<(usize, usize)> = source
            .surface_chains()
            .iter()
            .filter(|c| c.len() > 1)
            .flatten()
            .map(|r| (r.page, r.shape))
            .collect();
        for (mi, (sm, mm)) in source.masters.iter().zip(&model.masters).enumerate() {
            for (si, (ss, ms)) in sm.shapes.iter().zip(&mm.shapes).enumerate() {
                if ss.table.is_some() || chained.contains(&(master_surface(mi, false), si)) {
                    continue;
                }
                let Some(story_index) = ss.story.and_then(|n| numbers.iter().position(|&x| x == n))
                else {
                    continue;
                };
                units.push(Unit {
                    story_index,
                    frames: vec![ms.id],
                    mid_para: vec![false],
                    tail: Vec::new(),
                    tail_mid: false,
                });
            }
        }
        // Only text boxes carry editable text.
        units.retain(|u| {
            u.frames
                .iter()
                .all(|id| model_shape(model, *id).is_some_and(Shape::is_text_box))
        });
        let mut tables = HashMap::new();
        let page_shapes = source.pages.iter().zip(&model.pages).map(|(sp, mp)| (&sp.shapes, &mp.shapes));
        let master_shapes = source.masters.iter().zip(&model.masters).map(|(sm, mm)| (&sm.shapes, &mm.shapes));
        for (sp, mp) in page_shapes.chain(master_shapes) {
            for (ss, ms) in sp.iter().zip(mp.iter()) {
                if let (Some(number), true) = (ss.story, ss.table.is_some()) {
                    if let Some(i) = numbers.iter().position(|&n| n == number) {
                        tables.insert(ms.id, i);
                    }
                }
            }
        }
        SaveSource {
            original: Arc::new(bytes),
            baseline: model.clone(),
            links,
            units,
            tables,
            counter_bumped: false,
            sheet_in_file: !source.styles.is_empty(),
        }
    }

    /// A source for a publication made in the editor that has no file yet: a generated
    /// blank with the same page count and size, whose pages take the editor pages' ids so
    /// that every object of `doc` plans as an addition.
    pub fn for_new(doc: &Document) -> Result<SaveSource, SaveError> {
        let first = doc
            .pages
            .first()
            .ok_or_else(|| SaveError::Verify("the publication has no pages".into()))?;
        // The blank has one page size; pages of other sizes are not written as such.
        let out_of_range = |_| SaveError::Verify("the page size is out of range".into());
        let spec = pub_write::NewPublication::new(
            u32::try_from(first.width_emu).map_err(out_of_range)?,
            u32::try_from(first.height_emu).map_err(out_of_range)?,
            u32::try_from(doc.pages.len()).map_err(out_of_range)?,
        );
        let bytes = pub_write::new_publication(&spec)?;
        let source = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
        let breaks = pub2pdf::chain_breaks(&source, &pub2pdf::Options::default());
        let mut model = crate::convert::from_pub_flowed(&doc.name, &source, &breaks);
        for (page, editor_page) in model.pages.iter_mut().zip(&doc.pages) {
            page.id = editor_page.id;
        }
        // A new publication starts with the built-in styles; a style the user changed or added
        // shows as a difference from them (the blank's own style sheet is not the baseline,
        // its list styles differ in small ways).
        model.styles = crate::styles::default_styles();
        // The blank's master A is the editor's first master.
        for (m, editor_master) in model.masters.iter_mut().zip(&doc.masters) {
            m.uid = editor_master.uid;
        }
        Ok(SaveSource::new(bytes, &source, &model, &breaks))
    }

    /// The bytes of the file as last read or saved.
    /// The merge type (2 = one copy per row) the opened file records for its data source.
    fn file_merge_type(&self) -> u8 {
        pf::read_bytes(&self.original)
            .ok()
            .and_then(|d| d.data_source)
            .map_or(2, |d| d.merge_type)
    }

    pub fn original_bytes(&self) -> &[u8] {
        &self.original
    }

    fn unit_of(&self, id: ShapeId) -> Option<&Unit> {
        self.units.iter().find(|u| u.frames.contains(&id))
    }

    /// The paragraphs of a whole story reconstructed from its frames in chain order: a
    /// paragraph that continues into the next frame is joined back into one.
    ///
    /// A document that has a [`Story`] for the unit (what opening a linked file makes)
    /// supplies the whole text itself, overflow included: the frames' current texts are
    /// spliced into it. Without one the frames are joined and the overflow kept from the
    /// source file (`Unit::tail`).
    fn compose(&self, unit: &Unit, doc: &Document) -> Vec<Paragraph> {
        // The story of any frame the unit still has (a deleted frame leaves it).
        let story = unit
            .frames
            .iter()
            .find_map(|&id| doc.story_of(id))
            .filter(|s| s.frames.iter().all(|f| unit.frames.contains(f)));
        if let Some(story) = story {
            return doc.story_text(story);
        }
        self.compose_frames(unit, doc)
    }

    /// [`compose`](Self::compose) from the frames and the overflow remembered at open.
    fn compose_frames(&self, unit: &Unit, doc: &Document) -> Vec<Paragraph> {
        let mut out: Vec<Paragraph> = Vec::new();
        for (i, id) in unit.frames.iter().enumerate() {
            let Some(shape) = find_shape(doc, *id) else {
                continue;
            };
            let paras = paragraphs_of(shape);
            // An empty frame (one empty paragraph) contributes nothing.
            if paras.len() == 1 && paras[0].text().is_empty() {
                continue;
            }
            for (j, p) in paras.iter().enumerate() {
                let joined_to_previous = j == 0 && i > 0 && unit.mid_para[i];
                match out.last_mut() {
                    Some(prev) if joined_to_previous => prev.runs.extend(p.runs.iter().cloned()),
                    _ => out.push(p.clone()),
                }
            }
        }
        for (j, p) in unit.tail.iter().enumerate() {
            match out.last_mut() {
                Some(prev) if j == 0 && unit.tail_mid => prev.runs.extend(p.runs.iter().cloned()),
                _ => out.push(p.clone()),
            }
        }
        out
    }

    /// Page deletions, moves and additions that turn the opened file's page list into
    /// the editor's (`pairs`: file page index, editor page index of the surviving pages).
    fn plan_page_ops(
        &self,
        doc: &Document,
        pairs: &[(usize, usize)],
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
    ) {
        let base = &self.baseline;
        // 2. Deletions, highest page first.
        for bi in (0..base.pages.len()).rev() {
            if !pairs.iter().any(|p| p.0 == bi) {
                plan.page_ops.push(PageOp::Delete { index: bi });
            }
        }
        // 3. Moves: survivors in file order -> survivors in editor order.
        let mut order: Vec<PageId> = base
            .pages
            .iter()
            .filter(|p| doc.pages.iter().any(|d| d.id == p.id))
            .map(|p| p.id)
            .collect();
        let want: Vec<PageId> = doc
            .pages
            .iter()
            .filter(|d| order.contains(&d.id))
            .map(|d| d.id)
            .collect();
        for t in 0..want.len() {
            if order[t] != want[t] {
                if let Some(j) = order.iter().position(|x| *x == want[t]) {
                    let id = order.remove(j);
                    order.insert(t, id);
                    plan.page_ops.push(PageOp::Move { from: j, to: t });
                }
            }
        }
        // 4. Additions in final order. `cur` is the file's page list as the steps run.
        let (w, h) = (base.pages[0].width_emu, base.pages[0].height_emu);
        let mut cur: Vec<PageId> = want.clone();
        for (k, p) in doc.pages.iter().enumerate() {
            if base.pages.iter().any(|b| b.id == p.id) {
                continue;
            }
            if p.width_emu != w || p.height_emu != h {
                unsupported.add("added pages of a different size");
            }
            if let Some(src) = p.duplicate_of {
                match self.duplicable_source(doc, p, src, &cur) {
                    Ok(()) => {
                        let s = cur.iter().position(|x| *x == src).unwrap_or(0);
                        plan.page_ops.push(PageOp::Duplicate { index: s });
                        cur.insert(s + 1, p.id);
                        if s + 1 != k {
                            plan.page_ops.push(PageOp::Move { from: s + 1, to: k });
                            let id = cur.remove(s + 1);
                            cur.insert(k, id);
                        }
                        plan.duplicated.push((p.id, src));
                        continue;
                    }
                    Err(Some(why)) => unsupported.add(why),
                    Err(None) => {}
                }
            }
            plan.page_ops.push(PageOp::Add {
                after: k.checked_sub(1),
            });
            cur.insert(k.min(cur.len()), p.id);
            // 5. Shapes on the new page.
            let empty = Page {
                shapes: Vec::new(),
                ..p.clone()
            };
            self.plan_new_objects(&empty, p, k, plan, unsupported);
        }
    }

    /// Whether the new editor page `p` can be written as a duplicate of the file's page
    /// `src` (spec 4P.5): `src` is a page of the opened file with no unsaved object
    /// changes of its own, the copy still equals it (ignoring ids), and the writer can
    /// clone every object. `Err(Some(why))` names unsupported content; `Err(None)` just
    /// means the copy is saved as a new page with new objects.
    fn duplicable_source(
        &self,
        doc: &Document,
        p: &Page,
        src: PageId,
        cur: &[PageId],
    ) -> Result<(), Option<&'static str>> {
        let (Some(bp), Some(sp)) = (
            self.baseline.pages.iter().find(|b| b.id == src),
            doc.pages.iter().find(|d| d.id == src),
        ) else {
            return Err(None);
        };
        if !cur.contains(&src) {
            return Err(None);
        }
        if self.page_blocks_duplicate(sp) {
            return Err(Some("duplicated pages with linked text boxes that continue on another page"));
        }
        let same_objects = sp.shapes.len() == bp.shapes.len()
            && sp.shapes.iter().zip(&bp.shapes).all(|(a, b)| {
                a.id == b.id
                    && self.links.contains_key(&a.id)
                    && (!a.is_text_box() || self.unit_of(a.id).is_some())
            });
        let neutral = |s: &Shape| Shape {
            id: 0,
            group: None,
            ..s.clone()
        };
        let same_copy = p.shapes.len() == sp.shapes.len()
            && p.shapes.iter().zip(&sp.shapes).all(|(a, b)| neutral(a) == neutral(b))
            && p.width_emu == sp.width_emu
            && p.height_emu == sp.height_emu;
        if same_objects && same_copy {
            Ok(())
        } else {
            Err(None)
        }
    }

    /// New text boxes and shapes of page `cp` (editor page `page_index`) that the file's
    /// page `bp` does not hold yet.
    fn plan_new_objects(
        &self,
        bp: &Page,
        cp: &Page,
        page_index: usize,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
    ) {
        let in_page = |id: &ShapeId, p: &Page| p.shapes.iter().any(|s| s.id == *id);
        let is_group = |s: &Shape| matches!(s.kind, ShapeKind::Group);
        for ns in cp
            .shapes
            .iter()
            .filter(|s| !is_group(s) && !in_page(&s.id, bp))
        {
            let pt = EMU_PER_POINT as f64;
            let seq = plan.new_text_boxes.len()
                + plan.new_shapes.len()
                + plan.new_pictures.len()
                + plan.new_tables.len();
            match &ns.kind {
                ShapeKind::TextBox { paragraphs }
                    if ns.rotation_deg == 0.0 && ns.group.is_none() =>
                {
                    plan.new_text_boxes.push(NewTextBox {
                        id: ns.id,
                        page_index: page_index,
                        seq,
                        left_pt: ns.rect.x as f64 / pt,
                        top_pt: ns.rect.y as f64 / pt,
                        width_pt: ns.rect.w as f64 / pt,
                        height_pt: ns.rect.h as f64 / pt,
                        text: paragraphs
                            .iter()
                            .map(|p| p.text())
                            .collect::<Vec<_>>()
                            .join("\r"),
                        paragraphs: paragraphs.clone(),
                        fields: field_offsets(paragraphs),
                        data_fields: Vec::new(),
                        columns: ns.columns,
                        column_gap_emu: ns.column_gap_emu,
                        text_direction: ns.text_direction,
                        inset_emu: ns.inset_emu,
                        vertical_align: ns.vertical_align,
                    });
                }
                ShapeKind::TextBox { .. } => {
                    unsupported.add("new text boxes that are rotated or grouped");
                }
                ShapeKind::Rectangle | ShapeKind::Ellipse | ShapeKind::Line => {
                    match self.new_shape(ns, page_index, seq) {
                        Ok(n) => plan.new_shapes.push(n),
                        Err(why) => unsupported.add(why),
                    }
                }
                ShapeKind::Picture { .. } => match new_picture(ns, page_index, seq) {
                    Ok(n) => plan.new_pictures.push(n),
                    Err(why) => unsupported.add(why),
                },
                ShapeKind::Table { .. } => match new_table_object(ns, page_index, seq) {
                    Ok(n) => plan.new_tables.push(n),
                    Err(why) => unsupported.add(why),
                },
                _ => unsupported.add("new objects"),
            }
        }
    }

    /// Compare `doc` with the baseline and describe what a save would do.
    /// The page size and margins the document wants, when they differ from the file's
    /// (taken from the document's first page: the editor keeps every page alike).
    fn page_setup_change(&self, doc: &Document) -> Option<PageSetupChange> {
        let (b, d) = (self.baseline.pages.first()?, doc.pages.first()?);
        let change = PageSetupChange {
            size: ((d.width_emu, d.height_emu) != (b.width_emu, b.height_emu))
                .then_some((d.width_emu, d.height_emu)),
            margins: (d.margins_emu != b.margins_emu).then_some(d.margins_emu),
        };
        (change != PageSetupChange::default()).then_some(change)
    }

    /// `doc` as it would be at the file's current page size and margins: every page's size
    /// and margins set back to the baseline's and its shapes shifted back by half the size
    /// change (the editor keeps shapes at their place from the page centre, spec 4Q.4).
    /// Everything but the final page-setup step is planned and written against this.
    fn rebased<'a>(&self, doc: &'a Document) -> std::borrow::Cow<'a, Document> {
        let Some(b) = self.baseline.pages.first() else {
            return std::borrow::Cow::Borrowed(doc);
        };
        let same = |p: &Page| {
            (p.width_emu, p.height_emu) == (b.width_emu, b.height_emu)
                && p.margins_emu == b.margins_emu
        };
        if doc.pages.iter().all(same) {
            return std::borrow::Cow::Borrowed(doc);
        }
        let mut d = doc.clone();
        // The masters follow the first page's size change (they keep one size).
        let (mdx, mdy) = doc.pages.first().map_or((0, 0), |p| {
            (b.width_emu / 2 - p.width_emu / 2, b.height_emu / 2 - p.height_emu / 2)
        });
        for m in &mut d.masters {
            m.margins_emu = b.margins_emu;
            for s in m.shapes.iter_mut().chain(m.left_shapes.iter_mut()) {
                s.rect = s.rect.translated(mdx, mdy);
            }
        }
        for p in &mut d.pages {
            let dx = b.width_emu / 2 - p.width_emu / 2;
            let dy = b.height_emu / 2 - p.height_emu / 2;
            for s in &mut p.shapes {
                s.rect = s.rect.translated(dx, dy);
            }
            (p.width_emu, p.height_emu, p.margins_emu) =
                (b.width_emu, b.height_emu, b.margins_emu);
        }
        std::borrow::Cow::Owned(d)
    }

    pub fn plan(&self, doc: &Document) -> SavePlan {
        let setup = self.page_setup_change(doc);
        let pages_differ = doc.pages.windows(2).any(|w| {
            (w[0].width_emu, w[0].height_emu) != (w[1].width_emu, w[1].height_emu)
        });
        let doc = self.rebased(doc);
        let (eff, skipped) = self.without_blocked_duplicates(&doc);
        let mut plan = self.plan_effective(&eff);
        plan.page_setup = setup;
        if pages_differ {
            plan.unsupported
                .push("pages of different sizes (the file has one page size)".to_string());
        }
        if skipped {
            let why = "duplicated pages with linked text boxes that continue on another page (the page is not saved)"
                .to_string();
            if !plan.unsupported.contains(&why) {
                plan.unsupported.push(why);
            }
        }
        plan
    }

    /// `doc` without the new pages that duplicate a page of the file whose content the
    /// writer cannot clone (a chain of linked text boxes that runs on to another page), and without copies of
    /// such pages. They are left out of the plan altogether (the rest of the document
    /// still saves), so every later page index is the file's. The flag says whether any
    /// page was left out.
    fn without_blocked_duplicates<'a>(
        &self,
        doc: &'a Document,
    ) -> (std::borrow::Cow<'a, Document>, bool) {
        let mut left_out: Vec<PageId> = Vec::new();
        loop {
            let before = left_out.len();
            for p in &doc.pages {
                let Some(src) = p.duplicate_of else { continue };
                if left_out.contains(&p.id) || self.baseline.pages.iter().any(|b| b.id == p.id) {
                    continue;
                }
                let blocked = left_out.contains(&src)
                    || (self.baseline.pages.iter().any(|b| b.id == src)
                        && doc.pages.iter().find(|d| d.id == src).is_some_and(|sp| {
                            self.page_blocks_duplicate(sp)
                        }));
                if blocked {
                    left_out.push(p.id);
                }
            }
            if left_out.len() == before {
                break;
            }
        }
        if left_out.is_empty() {
            return (std::borrow::Cow::Borrowed(doc), false);
        }
        let mut d = doc.clone();
        d.pages.retain(|p| !left_out.contains(&p.id));
        (std::borrow::Cow::Owned(d), true)
    }

    /// Whether the writer cannot clone page `sp`: it holds a shape of a kind it does not know,
    /// or a chain of linked text boxes that continues on another page (a chain whole on the
    /// page is cloned as a new chain; groups and tables are cloned with their members and
    /// cells, spec 4ZD).
    fn page_blocks_duplicate(&self, sp: &Page) -> bool {
        sp.shapes.iter().any(|s| {
            let ok_kind = matches!(
                s.kind,
                ShapeKind::TextBox { .. }
                    | ShapeKind::Picture { .. }
                    | ShapeKind::Rectangle
                    | ShapeKind::Ellipse
                    | ShapeKind::Line
                    | ShapeKind::Group
                    | ShapeKind::Table { .. }
            );
            let runs_on = matches!(s.kind, ShapeKind::TextBox { .. })
                && self
                    .unit_of(s.id)
                    .is_some_and(|u| u.frames.iter().any(|f| !sp.shapes.iter().any(|x| x.id == *f)));
            !ok_kind || runs_on
        })
    }

    fn plan_effective(&self, doc: &Document) -> SavePlan {
        let mut plan = SavePlan {
            sheet_now: doc.styles.clone(),
            ..SavePlan::default()
        };
        let mut unsupported = Unsupported::default();
        if !doc.table_repeats.is_empty() {
            unsupported.add(REPEATING_TABLE_ROWS);
        }
        let base = &self.baseline;

        // Pages are matched by identity: a page of the editor is the page of the file it
        // was opened as, wherever it now sits.
        let pairs: Vec<(usize, usize)> = base
            .pages
            .iter()
            .enumerate()
            .filter_map(|(bi, bp)| {
                doc.pages
                    .iter()
                    .position(|p| p.id == bp.id)
                    .map(|ci| (bi, ci))
            })
            .collect();
        if pairs.is_empty() {
            unsupported.add("replacing all pages");
        } else {
            self.plan_page_ops(doc, &pairs, &mut plan, &mut unsupported);
        }
        let mut text_units: Vec<usize> = Vec::new();
        for &(bp_index, cp_index) in &pairs {
            let (bp, cp) = (&base.pages[bp_index], &doc.pages[cp_index]);
            if bp.width_emu != cp.width_emu || bp.height_emu != cp.height_emu {
                unsupported.add("page size changes");
            }
            self.plan_surface(bp, cp, bp_index, cp_index, &mut plan, &mut unsupported, &mut text_units);
        }
        self.plan_master_surfaces(doc, &mut plan, &mut unsupported, &mut text_units);
        self.plan_backgrounds(doc, &mut plan, &mut unsupported);
        self.plan_ruler_guides(doc, &mut plan);
        self.plan_styles(doc, &mut plan, &mut unsupported);
        // The data source (spec 4T.14): a new, changed or removed source. Fields follow below.
        let written = |s: Option<&crate::data::DataSource>| {
            s.map(|s| (crate::data::pub_path(s), s.columns.clone()))
        };
        if base.data_source.is_some() && doc.data_source.is_none() {
            // Publisher 2021 refuses a file it saved with a source once the source object is
            // removed (checked), so a disconnect is reported, never written.
            unsupported.add("disconnecting a data source (the file keeps its source)");
        } else if written(base.data_source.as_ref()) != written(doc.data_source.as_ref()) {
            plan.data_source = Some(doc.data_source.as_ref().map(|s| pub_write::DataSourceOut {
                path: crate::data::pub_path(s),
                columns: s.columns.clone(),
                merge_type: self.file_merge_type(),
            }));
            if let Some(s) = doc.data_source.as_ref().filter(|s| crate::data::needs_tab_copy(s)) {
                if !s.missing || !s.rows.is_empty() {
                    plan.data_copy = Some(DataCopy {
                        path: crate::data::pub_path(s),
                        text: crate::data::tab_text(s),
                    });
                }
            }
        }
        // Fields name their column by position: a changed column list rewrites every story that
        // has fields.
        let base_columns: Vec<String> =
            base.data_source.as_ref().map(|d| d.columns.clone()).unwrap_or_default();
        let now_columns: Vec<String> = doc
            .data_source
            .as_ref()
            .map(|d| d.columns.clone())
            .unwrap_or_else(|| base_columns.clone());
        if base_columns != now_columns {
            for (ui, unit) in self.units.iter().enumerate() {
                if crate::data::has_data_fields(&self.compose(unit, base)) {
                    text_units.push(ui);
                }
            }
        }
        for b in &mut plan.new_text_boxes {
            let found = data_fields_in(&b.paragraphs, &now_columns);
            if found.is_empty() {
                continue;
            }
            match writable_data_fields(&found) {
                _ if !b.fields.is_empty() => unsupported.add(DATA_FIELD_MIXED),
                Some(d) => b.data_fields = d,
                None => unsupported.add(DATA_FIELD_NO_COLUMN),
            }
        }
        // Chains: the file's links (items 39/40 of each frame) cannot be rewritten yet, so a
        // chain that lost a frame (deleted, or on a deleted page) or changed in any other
        // way is reported, never silently written differently.
        for unit in self.units.iter().filter(|u| u.frames.len() > 1) {
            if unit.frames.iter().any(|&id| find_shape(doc, id).is_none()) {
                unsupported.add(LINKED_DELETE);
            } else if doc
                .story_of(unit.frames[0])
                .is_some_and(|s| s.frames != unit.frames)
            {
                unsupported.add("changes to linked text boxes");
            }
        }
        // Stories: compare the reconstructed text, once per story.
        text_units.sort_unstable();
        text_units.dedup();
        for ui in text_units {
            let unit = &self.units[ui];
            // Without the story the text of a chain with a deleted frame cannot be put
            // together: leave the story in the file as it is.
            let story_kept = unit.frames.iter().any(|&id| doc.story_of(id).is_some());
            if !story_kept && unit.frames.iter().any(|&id| find_shape(doc, id).is_none()) {
                continue;
            }
            let (before, after) = (self.compose(unit, base), self.compose(unit, doc));
            let (before_text, after_text) = (story_text_of(&before), story_text_of(&after));
            let same_text = before_text == after_text;
            let flags = changed_flags(&before, &after);
            if flags.iter().any(|&c| c) {
                let f = format_spans(&before, &after, &flags, &doc.styles);
                if f.list_removed_from_style {
                    unsupported.add(STYLE_LIST_UNSUPPORTED);
                }
                plan.formats.push(FormatChange {
                    story_index: unit.story_index,
                    table: None,
                    chars: f.chars,
                    paras: f.paras,
                    lists: f.lists,
                    styled: f.styled,
                    bases: f.bases,
                });
            }
            let data_before = data_fields_in(&before, &base_columns);
            let data_after = data_fields_in(&after, &now_columns);
            if !same_text || data_before != data_after {
                let fields = field_offsets(&after);
                match writable_data_fields(&data_after) {
                    _ if !fields.is_empty() && !data_after.is_empty() => {
                        unsupported.add(DATA_FIELD_MIXED)
                    }
                    None => unsupported.add(DATA_FIELD_NO_COLUMN),
                    Some(data_fields) => plan.stories.push(StoryChange {
                        story_index: unit.story_index,
                        text: after_text,
                        fields,
                        data_fields,
                    }),
                }
            }
        }
        // Ungroups run before groups so freed shapes can be regrouped.
        plan.groups
            .sort_by_key(|g| !matches!(g, GroupChange::Ungroup { .. }));
        if doc.sections != base.sections {
            if doc.sections.is_empty() {
                unsupported.add("removing every page-number section");
            } else {
                plan.sections = section_records(&base.sections, &doc.sections);
            }
        }
        if doc.two_page_spread != base.two_page_spread {
            plan.two_page_spread = Some(doc.two_page_spread);
        }
        if doc.sheet_layout != base.sheet_layout {
            use pub_format::SheetFit;
            let l = &doc.sheet_layout;
            let fit = match l.fit {
                SheetFit::Same => Some(0),
                SheetFit::Larger => Some(1),
                SheetFit::Smaller => Some(3),
                SheetFit::Other(_) => None,
            };
            match fit {
                // In a folded file item 14 holds the sheet's page size, not a margin: not written.
                Some(fit) if l.fold == base.sheet_layout.fold && l.fold.is_none() => {
                    plan.sheet = Some(pub_write::SheetOut {
                        fit,
                        margin_left: l.margin_left,
                        margin_top: l.margin_top,
                        gap_x: l.gap_x,
                        gap_y: l.gap_y,
                        columns: l.columns,
                        rows: l.rows,
                    });
                }
                _ => unsupported.add("the layout type of a folded publication"),
            }
        }
        if doc.properties != base.properties {
            plan.properties = Some(doc.properties.clone());
        }
        plan.unsupported = unsupported.into_list();
        plan.sheet_now = Vec::new();
        plan
    }

    /// The comparison of one page or master with its baseline: deleted objects, new objects,
    /// stacking order, groups and changed shapes. `bp_index` is the surface in the opened
    /// file, `cp_index` its place in the final document (they differ after page operations).
    #[allow(clippy::too_many_arguments)]
    fn plan_surface(
        &self,
        bp: &Page,
        cp: &Page,
        bp_index: usize,
        cp_index: usize,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
        text_units: &mut Vec<usize>,
    ) {
        let in_page = |id: &ShapeId, p: &Page| p.shapes.iter().any(|s| s.id == *id);
        let is_group = |s: &Shape| matches!(s.kind, ShapeKind::Group);
        // Group shapes are derived from their members: they take no part in the
        // object and stacking-order comparisons below.
        let deleted: Vec<&Shape> = bp
            .shapes
            .iter()
            .filter(|s| !is_group(s) && !in_page(&s.id, cp))
            .collect();
        if !deleted.is_empty() {
            let objects = object_numbers(&self.original);
            for s in deleted {
                match self.picture_deletion(s, objects.as_ref()) {
                    Some(d) => plan.deleted_pictures.push(d),
                    None => match self.table_deletion(s, objects.as_ref()) {
                        Some(d) => plan.deleted_tables.push(d),
                        // Reported with the chain changes below.
                        None if self.unit_of(s.id).is_some_and(|u| u.frames.len() > 1) => {}
                        None => unsupported.add("deleted objects"),
                    },
                }
            }
        }
        self.plan_new_objects(bp, cp, cp_index, plan, unsupported);
        // With the same groups on both sides the file's own order (groups included)
        // is permuted; `set_shape_order` keeps a group's members inside it.
        let gids = |p: &Page| -> Vec<ShapeId> {
            let mut v: Vec<ShapeId> = p
                .shapes
                .iter()
                .filter(|s| is_group(s))
                .map(|s| s.id)
                .collect();
            v.sort_unstable();
            v
        };
        let same_groups = gids(bp) == gids(cp)
            && bp
                .shapes
                .iter()
                .all(|b| cp.shape(b.id).is_none_or(|c| c.group == b.group));
        let ids_of = |p: &Page| -> Vec<ShapeId> {
            p.shapes
                .iter()
                .filter(|s| same_groups || !is_group(s))
                .map(|s| s.id)
                .collect()
        };
        let order_of = |a: &Page, b: &Page| -> Vec<ShapeId> {
            a.shapes
                .iter()
                .filter(|s| same_groups || !is_group(s))
                .map(|s| s.id)
                .filter(|id| in_page(id, b))
                .collect()
        };
        let same_shapes =
            ids_of(bp).len() == ids_of(cp).len() && ids_of(bp).iter().all(|id| in_page(id, cp));
        if order_of(bp, cp) != order_of(cp, bp) && !same_shapes {
            unsupported.add("changes to the stacking order of objects");
        } else if same_shapes && ids_of(bp) != ids_of(cp) {
            let order: Option<Vec<usize>> = cp
                .shapes
                .iter()
                .map(|s| self.links.get(&s.id).map(|l| l.shape))
                .collect();
            match order {
                Some(_) if !same_groups => {
                    unsupported.add("changes to the stacking order of grouped objects");
                }
                Some(order) => plan.orders.push(OrderChange {
                    page: bp_index,
                    ids: ids_of(cp),
                    order,
                }),
                None => unsupported.add("changes to the stacking order of objects"),
            }
        }
        self.plan_groups(bp_index, bp, cp, plan, unsupported);
        for cs in &cp.shapes {
            let Some(bs) = bp.shapes.iter().find(|s| s.id == cs.id) else {
                continue;
            };
            if bs == cs || matches!(cs.kind, ShapeKind::Group) {
                continue;
            }
            let Some(link) = self.links.get(&cs.id) else {
                unsupported.add("changes to objects added after opening");
                continue;
            };
            self.diff_shape(bs, cs, link, plan, unsupported, text_units);
        }
    }

    /// Named text styles (spec 6.3.2): when the style sheet changed (styles added, changed,
    /// renamed, re-based or deleted) it is written (`plan.styles`); the paragraphs' styles
    /// are written with the formatting of the paragraphs that changed. What the file cannot
    /// hold is reported: bullets or numbering that a style would have to carry, and a file
    /// that has no style sheet at all.
    fn plan_styles(&self, doc: &Document, plan: &mut SavePlan, unsupported: &mut Unsupported) {
        let (old, new) = (&self.baseline.styles, &doc.styles);
        if old == new {
            return;
        }
        if !self.sheet_in_file {
            unsupported.add(STYLE_SHEET_UNSUPPORTED);
            return;
        }
        if new.first().map(|s| s.id) != Some(crate::styles::NORMAL)
            || old.first().map(|s| s.id) != Some(crate::styles::NORMAL)
        {
            unsupported.add(STYLE_SHEET_ODD);
            return;
        }
        use crate::styles::{resolve, Style};
        use pf::styles::*;
        let index_of = |id: crate::styles::StyleId| new.iter().position(|s| s.id == id);
        // The style of the file that `s` is, when it is one (same id, same kind).
        let old_of = |s: &Style| -> Option<usize> {
            old.iter().position(|o| o.id == s.id && o.builtin == s.builtin)
        };
        let mut outs = Vec::with_capacity(new.len());
        for (j, s) in new.iter().enumerate() {
            let look = style_look(&resolve(new, s.id));
            let oi = old_of(s);
            let was = oi.map(|k| style_look(&resolve(old, old[k].id)));
            let base = s.base.and_then(index_of).filter(|&b| b != j);
            // What the sheet entries will carry for the list of this style: new styles copy
            // their base's (Normal's) entries and the file's own entries stay.
            let want_list = resolve(new, s.id).list;
            let have_list = match oi {
                Some(k) => resolve(old, old[k].id).list,
                None => resolve(new, new[base.unwrap_or(0)].id).list,
            };
            if want_list != have_list {
                unsupported.add(STYLE_LIST_UNSUPPORTED);
            }
            let mut own_char = Vec::new();
            for (on, id) in [
                (s.font.is_some(), OWN_FONT),
                (s.size_pt.is_some(), OWN_SIZE),
                (s.bold.is_some(), OWN_BOLD),
                (s.italic.is_some(), OWN_ITALIC),
                (s.underline.is_some(), OWN_UNDERLINE),
                (s.color.is_some(), OWN_COLOR),
            ] {
                if on {
                    own_char.push(id);
                }
            }
            let mut own_para = Vec::new();
            for (on, id) in [
                (s.align.is_some(), OWN_ALIGN),
                (s.before_pt.is_some(), OWN_BEFORE),
                (s.after_pt.is_some(), OWN_AFTER),
                (s.line.is_some(), OWN_LINE),
                (s.left_pt.is_some(), OWN_LEFT),
                (s.first_line_pt.is_some(), OWN_FIRST),
                (s.right_pt.is_some(), OWN_RIGHT),
            ] {
                if on {
                    own_para.push(id);
                }
            }
            outs.push(pub_write::StyleOut {
                old: oi,
                name: s.name.clone(),
                base,
                next: index_of(s.next).unwrap_or(j),
                look,
                was,
                own_char,
                own_para,
            });
        }
        plan.styles = Some(StyleSheetChange { styles: outs });
    }

    /// Master page changes (spec 4T.8 to 4T.12): masters added, deleted and renamed, the
    /// shapes on every master, the master each page uses and whether it ignores it. Masters
    /// are matched with the file's by [`MasterPage::uid`]; the master list is the file's
    /// surviving masters in their order, then the new ones. Two-page masters and a margin
    /// that differs between masters are reported. A master's description has no place in
    /// the file (research 2026-11-28) and is not written, which is not reported either.
    /// A document whose masters were never touched (none in the editor model) has no changes.
    fn plan_master_surfaces(
        &self,
        doc: &Document,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
        text_units: &mut Vec<usize>,
    ) {
        let base = &self.baseline;
        if doc.masters.is_empty() {
            return;
        }
        if base.masters.is_empty() {
            unsupported.add("adding master pages to a file that has none");
            return;
        }
        let survivors: Vec<(usize, usize)> = base
            .masters
            .iter()
            .enumerate()
            .filter_map(|(bi, b)| doc.masters.iter().position(|d| d.uid == b.uid).map(|ci| (bi, ci)))
            .collect();
        if survivors.iter().enumerate().any(|(k, &(_, ci))| ci != k) {
            unsupported.add("reordering master pages");
            return;
        }
        if doc.masters.iter().any(|m| m.two_page || !m.left_shapes.is_empty())
            || base.masters.iter().any(|m| m.two_page)
        {
            unsupported.add("two-page master pages");
            return;
        }
        let margins = doc.pages.first().map(|p| p.margins_emu);
        if margins.is_some_and(|m| doc.masters.iter().any(|d| d.margins_emu != m)) {
            unsupported.add("margins that differ between master pages");
        }
        for bi in (0..base.masters.len()).rev() {
            if !survivors.iter().any(|s| s.0 == bi) {
                plan.deleted_masters.push(bi);
            }
        }
        for &(bi, ci) in &survivors {
            let (b, d) = (&base.masters[bi], &doc.masters[ci]);
            if b.id != d.id || b.name != d.name {
                plan.renamed_masters.push(MasterRename {
                    index: ci,
                    letter: d.id,
                    name: d.name.clone(),
                });
            }
            let (Some(bp), Some(cp)) = (
                base.surface(master_surface(bi, false)),
                doc.surface(master_surface(ci, false)),
            ) else {
                continue;
            };
            self.plan_surface(
                &bp,
                &cp,
                master_surface(bi, false),
                master_surface(ci, false),
                plan,
                unsupported,
                text_units,
            );
        }
        for ci in survivors.len()..doc.masters.len() {
            let d = &doc.masters[ci];
            plan.new_masters.push(NewMaster {
                letter: d.id,
                name: d.name.clone(),
            });
            let Some(cp) = doc.surface(master_surface(ci, false)) else {
                continue;
            };
            let empty = Page {
                shapes: Vec::new(),
                ..cp.clone().into_owned()
            };
            self.plan_new_objects(&empty, &cp, master_surface(ci, false), plan, unsupported);
        }
        // Which master each page uses, and whether it ignores it.
        for p in &doc.pages {
            let changed = match base.pages.iter().find(|b| b.id == p.id) {
                None => true,
                Some(b) => b.master != p.master || b.ignore_master != p.ignore_master,
            };
            if changed {
                plan.page_masters.push(PageMasterChange {
                    page: p.id,
                    master: p.master,
                    ignore: p.ignore_master,
                });
            }
        }
    }

    /// Page and master backgrounds that differ from the opened file's (spec 4Y). A pattern the
    /// editor did not change stays as it is in the file.
    fn plan_backgrounds(&self, doc: &Document, plan: &mut SavePlan, unsupported: &mut Unsupported) {
        let base = &self.baseline;
        let mut change = |surface: usize, before: Option<&PageBackground>, now: Option<&PageBackground>| {
            if before == now {
                return;
            }
            if now.is_some_and(|b| !b.is_writable()) {
                unsupported.add("pattern page backgrounds and pictures that are not PNG or JPEG");
                return;
            }
            plan.backgrounds.push(BackgroundChange { surface, background: now.cloned() });
        };
        for (ci, p) in doc.pages.iter().enumerate() {
            // A page saved as a duplicate starts with a copy of the file's background of its source.
            let from = plan.duplicated.iter().find(|d| d.0 == p.id).map_or(p.id, |d| d.1);
            let before = base.pages.iter().find(|b| b.id == from).and_then(|b| b.background.as_ref());
            change(ci, before, p.background.as_ref());
        }
        if base.masters.is_empty() {
            return;
        }
        for (ci, m) in doc.masters.iter().enumerate() {
            let before = base.masters.iter().find(|b| b.uid == m.uid).and_then(|b| b.background.as_ref());
            change(master_surface(ci, false), before, m.background.as_ref());
        }
    }

    /// Ruler guides that differ from the opened file's (spec 4T.12). A page saved as a duplicate
    /// is always written when either it or its source has guides, since whether the file copy
    /// carries the source's guides is not assumed (the writer sets the whole list either way).
    fn plan_ruler_guides(&self, doc: &Document, plan: &mut SavePlan) {
        let base = &self.baseline;
        for (ci, p) in doc.pages.iter().enumerate() {
            let dup = plan.duplicated.iter().find(|d| d.0 == p.id).map(|d| d.1);
            let source = base.pages.iter().find(|b| b.id == dup.unwrap_or(p.id));
            let before = source.map_or(&[][..], |b| &b.ruler_guides[..]);
            let changed = if dup.is_some() {
                !(before.is_empty() && p.ruler_guides.is_empty())
            } else {
                before != &p.ruler_guides[..]
            };
            if changed {
                plan.ruler_guides.push(RulerGuideChange { surface: ci, guides: p.ruler_guides.clone() });
            }
        }
        if base.masters.is_empty() {
            return;
        }
        for (ci, m) in doc.masters.iter().enumerate() {
            let before = base.masters.iter().find(|b| b.uid == m.uid).map_or(&[][..], |b| &b.ruler_guides[..]);
            // A master that is new in this session starts with no guides in the file.
            if before != &m.ruler_guides[..] {
                plan.ruler_guides.push(RulerGuideChange { surface: master_surface(ci, false), guides: m.ruler_guides.clone() });
            }
        }
    }

    /// Publisher's default outline colour: scheme colour 0 of the source file (spec 4N).
    fn default_line_color(&self) -> Rgb {
        pf::read_bytes(&self.original)
            .ok()
            .and_then(|d| d.color_scheme)
            .map_or(Rgb::BLACK, |c| {
                let [r, g, b] = c.colors[0];
                Rgb(r, g, b)
            })
    }

    /// The deletion of a picture of the file that sits directly on its page, when the
    /// writer can remove it.
    fn picture_deletion(
        &self,
        s: &Shape,
        objects: Option<&ObjectNumbers>,
    ) -> Option<PictureDeletion> {
        if !matches!(s.kind, ShapeKind::Picture { .. }) || s.group.is_some() {
            return None;
        }
        let l = self.links.get(&s.id)?;
        let object = *objects?.get(l.page)?.get(l.shape)?;
        pub_write::delete_picture(&self.original, object).ok()?;
        Some(PictureDeletion {
            page: l.page,
            shape: l.shape,
            id: s.id,
            object,
        })
    }

    /// The deletion of a table of the file that sits directly on its page, when the writer
    /// can remove it.
    fn table_deletion(&self, s: &Shape, objects: Option<&ObjectNumbers>) -> Option<TableDeletion> {
        if !matches!(s.kind, ShapeKind::Table { .. }) || s.group.is_some() {
            return None;
        }
        let l = self.links.get(&s.id)?;
        let object = *objects?.get(l.page)?.get(l.shape)?;
        pub_write::delete_table(&self.original, object).ok()?;
        Some(TableDeletion {
            page: l.page,
            shape: l.shape,
            id: s.id,
            object,
        })
    }

    /// A new rectangle, oval or line as a plan entry, or the reason it cannot be saved.
    fn new_shape(
        &self,
        s: &Shape,
        page_index: usize,
        seq: usize,
    ) -> Result<NewShape, &'static str> {
        use pub_write::NewShapeKind as K;
        let pt = EMU_PER_POINT as f64;
        let is_line = matches!(s.kind, ShapeKind::Line);
        if s.rotation_deg != 0.0 || s.group.is_some() {
            return Err("new shapes that are rotated or grouped");
        }
        if s.rect.w < 0 || s.rect.h < 0 || (!is_line && (s.rect.w == 0 || s.rect.h == 0)) {
            return Err("new shapes without a size");
        }
        if is_line && s.fill.is_some() {
            return Err("new lines with a fill");
        }
        // Publisher's defaults (spec 4N): no fill, a 0.75 pt scheme-colour outline.
        let default_weight = 9_525;
        let stroke = s.line.unwrap_or(Stroke {
            color: self.default_line_color(),
            width_emu: default_weight,
        });
        if is_line && s.line.is_none() {
            return Err("new lines without an outline");
        }
        let style = pub_write::ShapeStyle {
            no_line: s.line.is_none(),
            fill: s.fill.map(|c| [c.0, c.1, c.2]),
            line: (stroke.color != self.default_line_color()).then_some([
                stroke.color.0,
                stroke.color.1,
                stroke.color.2,
            ]),
            line_weight_pt: (stroke.width_emu != default_weight)
                .then(|| stroke.width_emu as f64 / pt),
        };
        if stroke.width_emu <= 0 {
            return Err("new shapes without an outline weight");
        }
        let kind = match s.kind {
            ShapeKind::Rectangle => match s.corner {
                Some(c) => K::RoundedRectangle {
                    adjust: corner_adjust(c),
                },
                None => K::Rectangle,
            },
            ShapeKind::Ellipse => K::Oval,
            _ => K::Line {
                flip_h: s.flip_h,
                flip_v: s.flip_v,
            },
        };
        Ok(NewShape {
            id: s.id,
            page_index,
            seq,
            kind,
            left_pt: s.rect.x as f64 / pt,
            top_pt: s.rect.y as f64 / pt,
            width_pt: s.rect.w as f64 / pt,
            height_pt: s.rect.h as f64 / pt,
            style,
        })
    }

    /// Groups made or dissolved on one page since the baseline.
    fn plan_groups(
        &self,
        page: usize,
        bp: &Page,
        cp: &Page,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
    ) {
        let members = |p: &Page, g: ShapeId| -> Vec<ShapeId> {
            p.shapes
                .iter()
                .filter(|s| s.group == Some(g))
                .map(|s| s.id)
                .collect()
        };
        fn groups(p: &Page) -> Vec<&Shape> {
            p.shapes
                .iter()
                .filter(|s| matches!(s.kind, ShapeKind::Group))
                .collect()
        }
        for g in groups(cp) {
            let now = members(cp, g.id);
            match bp.shape(g.id) {
                Some(_) => {
                    if members(bp, g.id) != now && !plan_has_deleted(bp, cp, &now) {
                        unsupported.add("changes to group membership");
                    }
                }
                None => {
                    let shapes: Option<Vec<usize>> = now
                        .iter()
                        .map(|id| {
                            let b = bp.shape(*id)?;
                            (b.group.is_none() && !matches!(b.kind, ShapeKind::Group))
                                .then(|| self.links.get(id).map(|l| l.shape))
                                .flatten()
                        })
                        .collect();
                    match shapes {
                        Some(shapes) if g.group.is_none() && shapes.len() >= 2 => {
                            plan.groups.push(GroupChange::Group {
                                page,
                                group: g.id,
                                members: now,
                                shapes,
                            });
                        }
                        _ => unsupported.add("nested groups or grouping new objects"),
                    }
                }
            }
        }
        for g in groups(bp) {
            if cp.shape(g.id).is_some() {
                continue;
            }
            let was = members(bp, g.id);
            // Deleted together with its members: reported as deleted objects.
            if was.iter().any(|id| cp.shape(*id).is_none()) {
                continue;
            }
            let nested = g.group.is_some()
                || was
                    .iter()
                    .any(|id| matches!(bp.shape(*id).map(|s| &s.kind), Some(ShapeKind::Group)));
            match self.links.get(&g.id) {
                Some(l) if !nested => plan.groups.push(GroupChange::Ungroup {
                    page,
                    group: g.id,
                    shape: l.shape,
                    members: was,
                }),
                _ => unsupported.add("ungrouping nested groups"),
            }
        }
    }

    fn diff_shape(
        &self,
        bs: &Shape,
        cs: &Shape,
        link: &Link,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
        text_units: &mut Vec<usize>,
    ) {
        if std::mem::discriminant(&bs.kind) != std::mem::discriminant(&cs.kind) {
            unsupported.add("changes to the type of an object");
            return;
        }
        if bs.wrap != cs.wrap {
            if pub_write::set_shape_wrap(&self.original, link.page, link.shape, cs.wrap).is_ok() {
                plan.wraps.push(WrapChange {
                    page: link.page,
                    shape: link.shape,
                    id: cs.id,
                    wrap: cs.wrap,
                });
            } else {
                unsupported.add("wrap type changes");
            }
        }
        if bs.text_direction != cs.text_direction {
            if cs.is_text_box()
                && pub_write::set_text_direction(&self.original, link.page, link.shape, cs.text_direction)
                    .is_ok()
            {
                plan.directions.push(DirectionChange {
                    page: link.page,
                    shape: link.shape,
                    id: cs.id,
                    dir: cs.text_direction,
                });
            } else {
                unsupported.add("text direction changes");
            }
        }
        if bs.inset_emu != cs.inset_emu && cs.is_text_box() {
            let to_u32 = |v: i64| u32::try_from(v);
            let m = cs.inset_emu.map(to_u32);
            match m {
                [Ok(l), Ok(t), Ok(r), Ok(b)]
                    if pub_write::set_text_margins(&self.original, link.page, link.shape, [l, t, r, b])
                        .is_ok() =>
                {
                    plan.margins.push(MarginChange {
                        page: link.page,
                        shape: link.shape,
                        id: cs.id,
                        margins_emu: [l, t, r, b],
                    });
                }
                _ => unsupported.add("text margin changes"),
            }
        }
        if bs.vertical_align != cs.vertical_align && cs.is_text_box() {
            if pub_write::set_vertical_alignment(&self.original, link.page, link.shape, cs.vertical_align)
                .is_ok()
            {
                plan.vertical_aligns.push(VerticalAlignChange {
                    page: link.page,
                    shape: link.shape,
                    id: cs.id,
                    align: cs.vertical_align,
                });
            } else {
                unsupported.add("vertical alignment changes");
            }
        }
        if bs.columns != cs.columns || bs.column_gap_emu != cs.column_gap_emu {
            let gap = u32::try_from(cs.column_gap_emu).unwrap_or(0);
            if pub_write::set_text_columns(&self.original, link.page, link.shape, cs.columns, gap)
                .is_ok()
            {
                plan.columns.push(ColumnChange {
                    page: link.page,
                    shape: link.shape,
                    id: cs.id,
                    columns: cs.columns,
                    gap_emu: cs.column_gap_emu,
                });
            } else {
                unsupported.add("text box column changes");
            }
        }
        let mut look = pub_write::ShapeLook::default();
        let rgb = |c: Rgb| [c.0, c.1, c.2];
        if bs.fill != cs.fill {
            look.fill = Some(cs.fill.map(rgb));
        }
        if bs.line != cs.line {
            look.line_on = (bs.line.is_some() != cs.line.is_some()).then_some(cs.line.is_some());
            if let Some(l) = cs.line {
                if bs.line.is_none_or(|b| b.color != l.color) {
                    look.line_color = Some(rgb(l.color));
                }
                if bs.line.is_none_or(|b| b.width_emu != l.width_emu) {
                    match u32::try_from(l.width_emu) {
                        Ok(w) => look.line_weight_emu = Some(w),
                        Err(_) => unsupported.add("outline weights out of range"),
                    }
                }
            }
        }
        if bs.corner != cs.corner && matches!(cs.kind, ShapeKind::Rectangle) {
            look.corner = Some(cs.corner.map(corner_adjust));
        }
        if bs.rotation_deg != cs.rotation_deg {
            look.rotation_deg = Some(cs.rotation_deg);
        }
        if bs.flip_h != cs.flip_h {
            look.flip_h = Some(cs.flip_h);
        }
        if bs.flip_v != cs.flip_v {
            look.flip_v = Some(cs.flip_v);
        }
        if look != pub_write::ShapeLook::default() {
            plan.looks.push(LookChange {
                page: link.page,
                shape: link.shape,
                id: cs.id,
                look,
            });
        }
        if bs.rect != cs.rect {
            let is_table = matches!(cs.kind, ShapeKind::Table { .. });
            let resized = bs.rect.w != cs.rect.w || bs.rect.h != cs.rect.h;
            if link.group_rotated {
                unsupported.add("moving or resizing objects inside a rotated group");
            } else if is_table && table_grid_changed(&bs.kind, &cs.kind) {
                // The table is written again with its new grid and position (diff_table).
            } else if is_table && resized {
                unsupported.add("resizing tables");
            } else {
                plan.frames.push(FrameChange {
                    page: link.page,
                    shape: link.shape,
                    id: cs.id,
                    rect: cs.rect,
                });
            }
        }
        match (&bs.kind, &cs.kind) {
            (ShapeKind::TextBox { paragraphs: bp }, ShapeKind::TextBox { paragraphs: cp })
                if bp != cp =>
            {
                match self.unit_of(cs.id) {
                    Some(_) => {
                        let ui = self.units.iter().position(|u| u.frames.contains(&cs.id));
                        text_units.extend(ui);
                    }
                    None => unsupported.add("text typed into text boxes that had no text story"),
                }
            }
            (a @ ShapeKind::Table { .. }, b @ ShapeKind::Table { .. }) if a != b => {
                self.diff_table(a, b, cs, link, plan, unsupported);
            }
            (
                ShapeKind::Picture { data: before, .. },
                ShapeKind::Picture {
                    data, format, file, ..
                },
            ) => {
                if before != data {
                    self.diff_picture(cs.id, link, data, *format, file.as_ref(), plan, unsupported);
                }
            }
            (a, b) if a != b && !matches!(a, ShapeKind::TextBox { .. }) => {
                unsupported.add(match b {
                    ShapeKind::Table { .. } => "changes to table contents",
                    ShapeKind::Picture { .. } => "picture changes",
                    _ => "object changes",
                });
            }
            _ => {}
        }
    }

    /// A picture that shows another image: supported for PNG and JPEG when the writer can
    /// swap it.
    #[allow(clippy::too_many_arguments)]
    fn diff_picture(
        &self,
        id: ShapeId,
        link: &Link,
        data: &Arc<Vec<u8>>,
        format: PictureFormat,
        file: Option<&PictureFile>,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
    ) {
        let object = object_numbers(&self.original)
            .and_then(|o| o.get(link.page)?.get(link.shape).copied());
        let (Some(kind), Some(object)) = (picture_kind(format), object) else {
            unsupported.add("picture changes");
            return;
        };
        let (file_name, modified) = picture_file(file, kind);
        let source = pub_write::PictureSource {
            image: data,
            format: kind,
            file_name: &file_name,
            modified,
        };
        if pub_write::replace_picture(&self.original, object, source).is_err() {
            unsupported.add("picture changes");
            return;
        }
        plan.picture_changes.push(PictureChange {
            page: link.page,
            shape: link.shape,
            id,
            object,
            data: Arc::clone(data),
            format: kind,
            file_name,
            modified,
        });
    }

    /// A table whose cells changed: supported when only the text of cells changed.
    fn diff_table(
        &self,
        before: &ShapeKind,
        after: &ShapeKind,
        cs: &Shape,
        link: &Link,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
    ) {
        let id = cs.id;
        // A table with merged cells is written whole (the story holds one cell per merged
        // rectangle, so the cell texts cannot be patched in place): the same replacement as a
        // row or column change.
        let has_merged = |k: &ShapeKind| matches!(k, ShapeKind::Table { cells, .. } if cells.iter().any(|c| c.merged));
        if table_grid_changed(before, after) || has_merged(before) || has_merged(after) {
            self.plan_table_rebuild(before, cs, link, plan, unsupported);
            return;
        }
        let (
            ShapeKind::Table {
                rows: br,
                cols: bc,
                col_widths_emu: bw,
                row_heights_emu: bh,
                cells: b,
                ..
            },
            ShapeKind::Table {
                rows: ar,
                cols: ac,
                col_widths_emu: aw,
                row_heights_emu: ah,
                cells: a,
                ..
            },
        ) = (before, after)
        else {
            return;
        };
        let same_grid = br == ar
            && bc == ac
            && bw == aw
            && bh == ah
            && b.len() == a.len()
            && b.iter().zip(a).all(|(x, y)| x.margins_emu == y.margins_emu);
        let Some(&story_index) = self.tables.get(&id).filter(|_| same_grid) else {
            unsupported.add("changes to table contents");
            return;
        };
        let text = |c: &crate::model::TableCell| {
            c.paragraphs
                .iter()
                .map(Paragraph::text)
                .collect::<Vec<_>>()
                .join("\n")
        };
        let (bt, at): (Vec<String>, Vec<String>) =
            (b.iter().map(text).collect(), a.iter().map(text).collect());
        let flat = |cells: &[crate::model::TableCell]| -> Vec<Paragraph> {
            cells.iter().flat_map(|c| c.paragraphs.clone()).collect()
        };
        let (bp, ap) = (flat(b), flat(a));
        let flags: Vec<bool> = b
            .iter()
            .zip(a)
            .flat_map(|(x, y)| changed_flags(&x.paragraphs, &y.paragraphs))
            .collect();
        if flags.iter().any(|&c| c) {
            let f = format_spans(&bp, &ap, &flags, &plan.sheet_now);
            // Only the tab stops of cell paragraphs are written as list items (research
            // 2026-11-29); cell lists and indents are not saved yet.
            let tab_lists: Vec<pub_write::ListSpan> =
                f.lists.iter().filter(|l| !l.tabs.is_empty()).cloned().collect();
            plan.formats.push(FormatChange {
                story_index,
                table: Some(id),
                chars: f.chars,
                paras: f.paras,
                lists: tab_lists,
                styled: f.styled,
                bases: f.bases,
            });
        }
        let (bd, ad): (Vec<_>, Vec<_>) = (
            b.iter().map(|c| c.text_direction).collect(),
            a.iter().map(|c| c.text_direction).collect(),
        );
        if bd != ad {
            let object = object_numbers(&self.original)
                .and_then(|o| o.get(link.page)?.get(link.shape).copied());
            match object {
                Some(object) => plan.cell_directions.push(CellDirectionChange {
                    id,
                    object,
                    dirs: ad,
                }),
                None => unsupported.add("text direction changes in table cells"),
            }
        }
        if bt != at && (crate::data::has_data_fields(&bp) || crate::data::has_data_fields(&ap)) {
            unsupported.add(DATA_FIELDS_IN_TABLES);
        } else if bt != at {
            plan.tables.push(TableChange {
                id,
                story_index,
                cells: at,
            });
        }
    }

    /// A table of the file whose rows or columns changed: planned as a replacement, or
    /// reported when the writer cannot do it.
    fn plan_table_rebuild(
        &self,
        before: &ShapeKind,
        cs: &Shape,
        link: &Link,
        plan: &mut SavePlan,
        unsupported: &mut Unsupported,
    ) {
        const WHY: &str = "row and column changes in this table";
        if cs.rotation_deg != 0.0 || cs.group.is_some() || !self.tables.contains_key(&cs.id) {
            unsupported.add(WHY);
            return;
        }
        let _ = before;
        let Ok(parts) = table_parts(cs) else {
            unsupported.add(WHY);
            return;
        };
        let object = object_numbers(&self.original)
            .and_then(|o| o.get(link.page)?.get(link.shape).copied());
        let Some(object) = object else {
            unsupported.add(WHY);
            return;
        };
        let ok = pub_write::replace_table_merged(
            &self.original,
            object,
            cs.rect.x,
            cs.rect.y,
            &parts.widths,
            &parts.heights,
            &parts.texts,
            &parts.merges,
        )
        .is_ok();
        if !ok {
            unsupported.add(WHY);
            return;
        }
        plan.table_rebuilds.push(TableRebuild {
            page: link.page,
            shape: link.shape,
            id: cs.id,
            object,
            left_emu: cs.rect.x,
            top_emu: cs.rect.y,
            widths: parts.widths,
            heights: parts.heights,
            texts: parts.texts,
            paragraphs: parts.paragraphs,
            directions: parts.directions,
            merges: parts.merges,
            new_object: None,
            order_restored: false,
        });
    }

    /// Produce the saved file from the original bytes: apply every supported change.
    pub fn build(&self, doc: &Document) -> Result<(Vec<u8>, SavePlan), SaveError> {
        let mut plan = self.plan(doc);
        let rebased = self.rebased(doc);
        let eff = self.without_blocked_duplicates(&rebased).0;
        let doc = &*eff;
        let model_styles = doc.styles.clone();
        let mut bytes: Vec<u8> = self.original.as_ref().clone();
        for c in &plan.picture_changes {
            let source = pub_write::PictureSource {
                image: &c.data,
                format: c.format,
                file_name: &c.file_name,
                modified: c.modified,
            };
            bytes = pub_write::replace_picture(&bytes, c.object, source)?;
        }
        for l in &plan.looks {
            bytes = pub_write::set_shape_style(&bytes, l.page, l.shape, &l.look)?;
        }
        for w in &plan.wraps {
            bytes = pub_write::set_shape_wrap(&bytes, w.page, w.shape, w.wrap)?;
        }
        for c in &plan.columns {
            let gap = u32::try_from(c.gap_emu).unwrap_or(0);
            bytes = pub_write::set_text_columns(&bytes, c.page, c.shape, c.columns, gap)?;
        }
        for d in &plan.directions {
            bytes = pub_write::set_text_direction(&bytes, d.page, d.shape, d.dir)?;
        }
        for d in &plan.cell_directions {
            bytes = pub_write::set_table_cell_directions(&bytes, d.object, &d.dirs)?;
        }
        for m in &plan.margins {
            bytes = pub_write::set_text_margins(&bytes, m.page, m.shape, m.margins_emu)?;
        }
        for v in &plan.vertical_aligns {
            bytes = pub_write::set_vertical_alignment(&bytes, v.page, v.shape, v.align)?;
        }
        for f in &plan.frames {
            let page = doc
                .pages
                .iter()
                .find(|p| p.shape(f.id).is_some())
                .unwrap_or(&doc.pages[f.page.min(doc.pages.len() - 1)]);
            // (a master has the size of the pages)
            let (pw, ph) = (page.width_emu, page.height_emu);
            let to_i32 =
                |v: i64| i32::try_from(v).map_err(|_| pub_write::WriteError::OutOfRange(v));
            let to_u32 =
                |v: i64| u32::try_from(v).map_err(|_| pub_write::WriteError::OutOfRange(v));
            bytes = pub_write::set_shape_frame(
                &bytes,
                f.page,
                f.shape,
                to_i32(f.rect.x - pw / 2)?,
                to_i32(f.rect.y - ph / 2)?,
                to_u32(f.rect.w)?,
                to_u32(f.rect.h)?,
            )?;
        }
        // The style sheet goes first: it renumbers the paragraphs' styles in the whole file, so
        // everything below (copied paragraph records, formatting on top of a style) sees the
        // final numbers.
        if let Some(sheet) = &plan.styles {
            bytes = pub_write::set_style_sheet(&bytes, &sheet.styles)?;
        }
        for s in &plan.stories {
            bytes = if s.data_fields.is_empty() {
                pub_write::set_story_text_with_fields(&bytes, s.story_index, &s.text, &s.fields)?
            } else {
                pub_write::set_story_text_with_data_fields(
                    &bytes,
                    s.story_index,
                    &s.text,
                    &s.data_fields,
                )?
            };
        }
        if let Some(source) = &plan.data_source {
            bytes = pub_write::set_data_source(&bytes, source.as_ref())?;
        }
        for t in &plan.tables {
            bytes = pub_write::set_table_text(&bytes, t.story_index, &t.cells)?;
        }
        for f in &plan.formats {
            if !f.styled.is_empty() {
                bytes = pub_write::set_paragraph_styles(&bytes, f.story_index, &f.styled)?;
            }
            bytes = pub_write::set_story_format_based(&bytes, f.story_index, &f.chars, &f.paras, &f.bases)?;
            if !f.lists.is_empty() {
                bytes = pub_write::set_story_lists_based(&bytes, f.story_index, &f.lists, &f.bases)?;
            }
        }
        for o in &plan.orders {
            bytes = pub_write::set_shape_order(&bytes, o.page, &o.order)?;
        }
        if !plan.groups.is_empty() {
            let objs = object_numbers(&self.original)
                .ok_or_else(|| SaveError::Verify("cannot read the source file".into()))?;
            for g in &plan.groups {
                // The earlier steps move shapes around in the file: find them by object.
                let now = object_numbers(&bytes)
                    .ok_or_else(|| SaveError::Verify("cannot read the edited file".into()))?;
                let find = |page: usize, shape: usize| -> Result<usize, SaveError> {
                    let want = objs[page][shape];
                    now[page]
                        .iter()
                        .position(|o| *o == want)
                        .ok_or_else(|| SaveError::Verify("a grouped object went missing".into()))
                };
                bytes = match g {
                    GroupChange::Group { page, shapes, .. } => {
                        let ix = shapes
                            .iter()
                            .map(|s| find(*page, *s))
                            .collect::<Result<Vec<_>, _>>()?;
                        pub_write::group_shapes(&bytes, *page, &ix)?
                    }
                    GroupChange::Ungroup { page, shape, .. } => {
                        pub_write::ungroup(&bytes, *page, find(*page, *shape)?)?
                    }
                };
            }
        }
        // Deleted pictures: found by object number, as the shape indexes of the source
        // file are no longer used.
        for d in &plan.deleted_pictures {
            bytes = pub_write::delete_picture(&bytes, d.object)?;
        }
        // Deleted tables, then replaced ones (also by object number). Everything that used the
        // source file's story indexes ran above: a table's story goes away with it.
        for d in &plan.deleted_tables {
            bytes = pub_write::delete_table(&bytes, d.object)?;
        }
        for r in &mut plan.table_rebuilds {
            let (b, new_object) = pub_write::replace_table_merged(
                &bytes,
                r.object,
                r.left_emu,
                r.top_emu,
                &r.widths,
                &r.heights,
                &r.texts,
                &r.merges,
            )?;
            bytes = write_table_format(b, new_object, &r.paragraphs)?;
            if r.directions.iter().any(|d| !d.is_horizontal()) {
                bytes = pub_write::set_table_cell_directions(&bytes, new_object, &r.directions)?;
            }
            r.new_object = Some(new_object);
        }
        if !plan.table_rebuilds.is_empty() {
            bytes = self.restore_stacking(bytes, doc, &mut plan)?;
        }
        // Page operations (see `SavePlan::page_ops` for the whole order).
        for op in &plan.page_ops {
            bytes = match *op {
                PageOp::Delete { index } => pub_write::delete_page(&bytes, index)?,
                PageOp::Move { from, to } => pub_write::move_page(&bytes, from, to)?,
                PageOp::Add { after } => pub_write::add_page(&bytes, after)?,
                PageOp::Duplicate { index } => pub_write::duplicate_page(&bytes, index)?,
            };
        }
        // Page-number sections follow the pages (spec 4T.4).
        if !plan.sections.is_empty() {
            bytes = pub_write::write_sections(&bytes, &plan.sections)?;
        }
        if let Some(on) = plan.two_page_spread {
            bytes = pub_write::set_two_page_spread(&bytes, on)?;
        }
        if let Some(sheet) = &plan.sheet {
            bytes = pub_write::write_sheet_layout(&bytes, sheet)?;
        }
        if let Some(p) = &plan.properties {
            bytes = pub_write::set_properties(
                &bytes,
                &pf::DocProperties {
                    title: p.title.clone(),
                    subject: p.subject.clone(),
                    author: p.author.clone(),
                    manager: p.manager.clone(),
                    company: p.company.clone(),
                    category: p.category.clone(),
                    keywords: p.keywords.clone(),
                    comments: p.comments.clone(),
                    ..pf::DocProperties::default()
                },
            )?;
        }
        // Master pages (spec 4T.8, 4T.9): deleted, renamed, added; then the master every page
        // uses (read back from the file as it is now, so only real differences are written).
        for &index in &plan.deleted_masters {
            bytes = pub_write::delete_master(&bytes, index)?;
        }
        for r in &plan.renamed_masters {
            bytes = pub_write::rename_master(&bytes, r.index, r.letter, &r.name)?;
        }
        for m in &plan.new_masters {
            bytes = pub_write::add_master(&bytes, 0, m.letter, &m.name)?;
        }
        if !plan.page_masters.is_empty() {
            let file = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
            let mut changes = Vec::new();
            for c in &plan.page_masters {
                let Some(ix) = doc.pages.iter().position(|p| p.id == c.page) else {
                    continue;
                };
                let Some(fp) = file.pages.get(ix) else { continue };
                let master = c.master.filter(|m| *m < file.masters.len() && fp.master != Some(*m));
                if master.is_some() || fp.ignore_master != c.ignore {
                    changes.push(pub_write::PageMaster {
                        page: ix,
                        master,
                        ignore: c.ignore,
                    });
                }
            }
            if !changes.is_empty() {
                bytes = pub_write::set_page_masters(&bytes, &changes)?;
            }
        }
        // Page and master backgrounds (spec 4Y), on the final page and master indexes.
        for b in &plan.backgrounds {
            let bg = b.background.as_ref().map(|b| crate::export::pub_background(b, true));
            bytes = pub_write::set_background(&bytes, b.surface, bg.as_ref())?;
        }
        // Ruler guides (spec 4T.12), on the same indexes.
        for c in &plan.ruler_guides {
            let guides: Vec<pf::RulerGuide> = c
                .guides
                .iter()
                .map(|g| {
                    Ok(pf::RulerGuide {
                        axis: match g.axis {
                            GuideAxis::Vertical => pf::GuideAxis::Vertical,
                            GuideAxis::Horizontal => pf::GuideAxis::Horizontal,
                        },
                        position_emu: u32::try_from(g.position_emu)
                            .map_err(|_| SaveError::from(pub_write::WriteError::OutOfRange(g.position_emu)))?,
                    })
                })
                .collect::<std::result::Result<_, SaveError>>()?;
            bytes = pub_write::set_ruler_guides(&bytes, c.surface, &guides)?;
        }
        // New text boxes and shapes go LAST: every step above addresses stories and shapes by their
        // index in the original file, and adding a box appends a story and a shape, which
        // would otherwise shift those indices. Creation order is kept.
        for item in new_objects_in_order(&plan) {
            let b = match item {
                NewObject::Table(n) => {
                    let (b, object) = pub_write::add_table_merged_emu(
                        &bytes,
                        n.page_index,
                        n.left_emu,
                        n.top_emu,
                        &n.widths,
                        &n.heights,
                        &n.texts,
                        &n.merges,
                    )?;
                    bytes = write_table_format(b, object, &n.paragraphs)?;
                    if n.directions.iter().any(|d| !d.is_horizontal()) {
                        bytes = pub_write::set_table_cell_directions(&bytes, object, &n.directions)?;
                    }
                    continue;
                }
                NewObject::Picture(n) => {
                    let pic = pub_write::NewPicture {
                        image: &n.data,
                        format: n.format,
                        file_name: &n.file_name,
                        modified: n.modified,
                        left_pt: n.left_pt,
                        top_pt: n.top_pt,
                        width_pt: n.width_pt,
                        height_pt: n.height_pt,
                    };
                    bytes = pub_write::add_picture(&bytes, n.page_index, pic)?.0;
                    continue;
                }
                NewObject::Shape(n) => {
                    bytes = pub_write::add_shape(
                        &bytes,
                        n.page_index,
                        n.kind,
                        n.left_pt,
                        n.top_pt,
                        n.width_pt,
                        n.height_pt,
                        n.style,
                    )?;
                    continue;
                }
                NewObject::TextBox(b) => b,
            };
            bytes = pub_write::add_text_box(
                &bytes,
                b.page_index,
                b.left_pt,
                b.top_pt,
                b.width_pt,
                b.height_pt,
                &b.text,
            )?;
            if b.columns > 1 {
                // The new box is the last shape of its page.
                let doc = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
                let shape = doc
                    .surface_shapes(b.page_index)
                    .and_then(|p| p.len().checked_sub(1))
                    .ok_or_else(|| SaveError::Verify("the new text box is missing".into()))?;
                let gap = u32::try_from(b.column_gap_emu).unwrap_or(0);
                bytes = pub_write::set_text_columns(&bytes, b.page_index, shape, b.columns, gap)?;
            }
            if b.inset_emu != [Shape::DEFAULT_INSET_EMU; 4] {
                let doc = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
                let shape = doc
                    .surface_shapes(b.page_index)
                    .and_then(|p| p.len().checked_sub(1))
                    .ok_or_else(|| SaveError::Verify("the new text box is missing".into()))?;
                let m = b.inset_emu.map(|v| u32::try_from(v.max(0)).unwrap_or(0));
                bytes = pub_write::set_text_margins(&bytes, b.page_index, shape, m)?;
            }
            if !b.vertical_align.is_top() {
                let doc = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
                let shape = doc
                    .surface_shapes(b.page_index)
                    .and_then(|p| p.len().checked_sub(1))
                    .ok_or_else(|| SaveError::Verify("the new text box is missing".into()))?;
                bytes = pub_write::set_vertical_alignment(&bytes, b.page_index, shape, b.vertical_align)?;
            }
            if !b.text_direction.is_horizontal() {
                let doc = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
                let shape = doc
                    .surface_shapes(b.page_index)
                    .and_then(|p| p.len().checked_sub(1))
                    .ok_or_else(|| SaveError::Verify("the new text box is missing".into()))?;
                bytes = pub_write::set_text_direction(&bytes, b.page_index, shape, b.text_direction)?;
            }
            if !b.fields.is_empty()
                || !b.data_fields.is_empty()
                || b.paragraphs.iter().any(|p| !is_plain_para(p))
            {
                // The new box is the last shape of its page; read its story back.
                let doc = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
                let numbers = doc.story_numbers();
                let story_index = doc
                    .surface_shapes(b.page_index)
                    .and_then(|p| p.last())
                    .and_then(|s| s.story)
                    .and_then(|n| numbers.iter().position(|&x| x == n))
                    .ok_or_else(|| SaveError::Verify("the new text box has no story".into()))?;
                if !b.data_fields.is_empty() {
                    bytes = pub_write::set_story_text_with_data_fields(
                        &bytes,
                        story_index,
                        &b.text,
                        &b.data_fields,
                    )?;
                } else if !b.fields.is_empty() {
                    // The field characters get their own runs and the story its field table.
                    bytes = pub_write::set_story_text_with_fields(
                        &bytes,
                        story_index,
                        &b.text,
                        &b.fields,
                    )?;
                }
                if b.paragraphs.iter().any(|p| !is_plain_para(p)) {
                    let flags = vec![true; b.paragraphs.len()];
                    let f = format_spans(&[], &b.paragraphs, &flags, &model_styles);
                    if f.styled.iter().any(|s| s.style != 0) {
                        bytes = pub_write::set_paragraph_styles(&bytes, story_index, &f.styled)?;
                    }
                    bytes = pub_write::set_story_format_based(&bytes, story_index, &f.chars, &f.paras, &f.bases)?;
                    if !f.lists.is_empty() {
                        bytes = pub_write::set_story_lists_based(&bytes, story_index, &f.lists, &f.bases)?;
                    }
                }
            }
        }
        // Page setup last (see `SavePlan::page_setup`). The writer refuses cases it has not
        // seen Publisher do (a picture, group, table or rotated shape leaving the page,
        // facing-page masters, ...): the change is then left out and reported.
        if let Some(ps) = plan.page_setup.take() {
            let mut applied = PageSetupChange::default();
            let to_u32 = |v: i64| u32::try_from(v).ok();
            if let Some((w, h)) = ps.size {
                let r = match (to_u32(w), to_u32(h)) {
                    (Some(w), Some(h)) => pub_write::set_page_size(&bytes, w, h),
                    _ => Err(pub_write::WriteError::PageSetup(
                        "the page size is out of range".into(),
                    )),
                };
                match r {
                    Ok(b) => {
                        bytes = b;
                        applied.size = Some((w, h));
                    }
                    Err(pub_write::WriteError::PageSetup(why)) => {
                        plan.unsupported.push(format!("page size changes ({why})"));
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            if let Some(m) = ps.margins {
                let r = match m.to_array().map(to_u32) {
                    [Some(l), Some(r), Some(t), Some(b)] => {
                        pub_write::set_margins(&bytes, l, r, t, b)
                    }
                    _ => Err(pub_write::WriteError::PageSetup(
                        "a margin is out of range".into(),
                    )),
                };
                match r {
                    Ok(b) => {
                        bytes = b;
                        applied.margins = Some(m);
                    }
                    Err(pub_write::WriteError::PageSetup(why)) => {
                        plan.unsupported.push(format!("margin changes ({why})"));
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            plan.page_setup = (applied != PageSetupChange::default()).then_some(applied);
        }
        if !self.counter_bumped {
            bytes = pub_write::bump_save_counter(&bytes)?;
        }
        pub_format::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
        Ok((bytes, plan))
    }

    /// Re-point the links at the saved file's shape order and bring the baseline's groups
    /// up to date. Must run before `original` is replaced.
    fn mark_groups_saved(&mut self, new_bytes: &[u8], doc: &Document, plan: &SavePlan, mm: &[Option<usize>]) {
        let (Some(old), Some(new)) = (object_numbers(&self.original), object_numbers(new_bytes))
        else {
            return;
        };
        // Page operations of the same save move pages: `new` is indexed by final page.
        let pm = page_map(self.baseline.pages.len(), &plan.page_ops);
        let fin = |page: usize| match pf::master_surface_index(page) {
            Some(m) => mm.get(m).copied().flatten().map(|f| master_surface(f, false)),
            None => pm.get(page).copied().flatten(),
        };
        let mut keep = HashMap::new();
        // Replaced tables have new object numbers.
        let renamed: HashMap<u32, u32> = plan
            .table_rebuilds
            .iter()
            .filter_map(|r| Some((r.object, r.new_object?)))
            .collect();
        for (id, l) in &self.links {
            let Some(obj) = old.get(l.page).and_then(|p| p.get(l.shape)) else {
                continue;
            };
            let obj = renamed.get(obj).unwrap_or(obj);
            let Some(np) = fin(l.page) else { continue };
            if let Some(shape) = new
                .get(np)
                .and_then(|p| p.iter().position(|o| o == obj))
            {
                keep.insert(*id, Link { shape, ..*l });
            }
        }
        let new_doc = pf::read_bytes(new_bytes).ok();
        for g in &plan.groups {
            match g {
                GroupChange::Group {
                    page,
                    group,
                    members,
                    ..
                } => {
                    // The new group is the parent of the members in the saved file.
                    let parent = members.first().and_then(|m| {
                        let l = keep.get(m)?;
                        new_doc
                            .as_ref()?
                            .surface_shapes(fin(l.page)?)?
                            .get(l.shape)?
                            .group
                    });
                    if let Some(shape) = parent.and_then(|o| {
                        new.get(fin(*page)?)?.iter().position(|x| *x == o)
                    }) {
                        keep.insert(
                            *group,
                            Link {
                                page: *page,
                                shape,
                                group_rotated: false,
                            },
                        );
                    }
                    let dp = self.doc_surface(doc, *page).map(std::borrow::Cow::into_owned);
                    let group_shape = dp.as_ref().and_then(|p| p.shape(*group)).cloned();
                    if let (Some(gs), Some(bs)) = (group_shape, self.baseline.shapes_mut(*page)) {
                        bs.push(gs);
                        for s in bs.iter_mut().filter(|s| members.contains(&s.id)) {
                            s.group = Some(*group);
                        }
                        // Keep the baseline in the document's stacking order.
                        if let Some(dp) = &dp {
                            bs.sort_by_key(|s| dp.shapes.iter().position(|x| x.id == s.id));
                        }
                    }
                }
                GroupChange::Ungroup {
                    page,
                    group,
                    members,
                    ..
                } => {
                    keep.remove(group);
                    if let Some(bs) = self.baseline.shapes_mut(*page) {
                        bs.retain(|s| s.id != *group);
                        for s in bs.iter_mut().filter(|s| members.contains(&s.id)) {
                            s.group = None;
                        }
                    }
                }
            }
        }
        self.links = keep;
    }

    /// The editor's page or master that the opened file's surface `index` is.
    fn doc_surface<'a>(&self, doc: &'a Document, index: usize) -> Option<std::borrow::Cow<'a, Page>> {
        match pf::master_surface_index(index) {
            None => {
                let id = self.baseline.pages.get(index)?.id;
                doc.pages.iter().find(|p| p.id == id).map(std::borrow::Cow::Borrowed)
            }
            Some(m) => {
                let uid = self.baseline.masters.get(m)?.uid;
                let ci = doc.masters.iter().position(|d| d.uid == uid)?;
                doc.surface(master_surface(ci, false))
            }
        }
    }

    /// Where each master of the opened file ends up after the plan's master deletions.
    fn master_map(&self, plan: &SavePlan) -> Vec<Option<usize>> {
        let mut next = 0;
        (0..self.baseline.masters.len())
            .map(|bi| {
                if plan.deleted_masters.contains(&bi) {
                    None
                } else {
                    next += 1;
                    Some(next - 1)
                }
            })
            .collect()
    }

    /// Give the boxes just added a text unit, read back from the saved file, so later
    /// text edits to them save like any other box. Stories are numbered by sorted object
    /// number, so existing story indexes are remapped in case the new ones sort among them.
    fn register_new_stories(
        &mut self,
        new_bytes: &[u8],
        plan: &SavePlan,
        dup_text: &[ShapeId],
        dup_chains: &[(Vec<ShapeId>, Unit)],
    ) {
        let (Ok(old), Ok(new)) = (pf::read_bytes(&self.original), pf::read_bytes(new_bytes)) else {
            return;
        };
        let numbers = |d: &pf::Document| d.story_numbers();
        let (old_n, new_n) = (numbers(&old), numbers(&new));
        let remap = |i: usize| old_n.get(i).and_then(|n| new_n.iter().position(|x| x == n));
        for u in &mut self.units {
            if let Some(i) = remap(u.story_index) {
                u.story_index = i;
            }
        }
        for i in self.tables.values_mut() {
            if let Some(j) = remap(*i) {
                *i = j;
            }
        }
        let new_ids = plan
            .new_text_boxes
            .iter()
            .map(|b| b.id)
            .chain(dup_text.iter().copied());
        for id in new_ids {
            let Some(l) = self.links.get(&id) else {
                continue;
            };
            let Some(number) = new
                .surface_shapes(l.page)
                .and_then(|p| p.get(l.shape))
                .and_then(|s| s.story)
            else {
                continue;
            };
            if let Some(story_index) = new_n.iter().position(|&n| n == number) {
                self.units.push(Unit {
                    story_index,
                    frames: vec![id],
                    mid_para: vec![false],
                    tail: Vec::new(),
                    tail_mid: false,
                });
            }
        }
        // The copy of a chain: its own story, the copies of the source frames in chain order.
        for (frames, template) in dup_chains {
            let number = frames
                .first()
                .and_then(|id| self.links.get(id))
                .and_then(|l| new.surface_shapes(l.page)?.get(l.shape))
                .and_then(|s| s.chain_story.or(s.story));
            if let Some(story_index) = number.and_then(|n| new_n.iter().position(|&x| x == n)) {
                self.units.push(Unit {
                    story_index,
                    frames: frames.clone(),
                    ..template.clone()
                });
            }
        }
    }

    /// A replaced table is the top-most shape of its page: put the page's shapes back in the
    /// editor's stacking order. Pages with groups are left alone (the next save reports it).
    fn restore_stacking(
        &self,
        mut bytes: Vec<u8>,
        doc: &Document,
        plan: &mut SavePlan,
    ) -> Result<Vec<u8>, SaveError> {
        let Some(old) = object_numbers(&self.original) else {
            return Ok(bytes);
        };
        let renamed: HashMap<u32, u32> = plan
            .table_rebuilds
            .iter()
            .filter_map(|r| Some((r.object, r.new_object?)))
            .collect();
        let mut pages: Vec<usize> = plan.table_rebuilds.iter().map(|r| r.page).collect();
        pages.sort_unstable();
        pages.dedup();
        for pi in pages {
            let (Some(bp), Some(dp)) = (self.baseline.surface(pi), self.doc_surface(doc, pi)) else {
                continue;
            };
            let group = |s: &Shape| matches!(s.kind, ShapeKind::Group);
            if dp.shapes.iter().chain(&bp.shapes).any(group) {
                continue;
            }
            let Some(now) = object_numbers(&bytes).and_then(|n| n.get(pi).cloned()) else {
                continue;
            };
            let want: Vec<u32> = dp
                .shapes
                .iter()
                .filter_map(|s| {
                    let l = self.links.get(&s.id).filter(|l| l.page == pi)?;
                    let o = *old.get(pi)?.get(l.shape)?;
                    Some(*renamed.get(&o).unwrap_or(&o))
                })
                .collect();
            let order: Option<Vec<usize>> = want
                .iter()
                .map(|o| now.iter().position(|x| x == o))
                .collect();
            let Some(order) = order.filter(|o| o.len() == now.len()) else {
                continue;
            };
            if order.iter().enumerate().any(|(i, &x)| i != x) {
                bytes = pub_write::set_shape_order(&bytes, pi, &order)?;
            }
            for r in plan.table_rebuilds.iter_mut().filter(|r| r.page == pi) {
                r.order_restored = true;
            }
        }
        Ok(bytes)
    }

    /// Point `self.tables` at the story of every table of the saved file (a table that was
    /// added, replaced or deleted changes the story list).
    fn refresh_tables(&mut self, new_bytes: &[u8]) {
        let Ok(new) = pf::read_bytes(new_bytes) else {
            return;
        };
        let numbers = new.story_numbers();
        let mut tables = HashMap::new();
        for (id, l) in &self.links {
            let Some(s) = new.surface_shapes(l.page).and_then(|p| p.get(l.shape)) else {
                continue;
            };
            if s.table.is_none() {
                continue;
            }
            if let Some(i) = s.story.and_then(|n| numbers.iter().position(|&x| x == n)) {
                tables.insert(*id, i);
            }
        }
        self.tables = tables;
    }

    /// Record that `bytes` (the result of [`build`](Self::build) for `doc` with `plan`)
    /// were written: the file now holds the supported changes, so only changes that are
    /// still unsaved remain in later plans.
    pub fn mark_saved(&mut self, bytes: Vec<u8>, doc: &Document, plan: &SavePlan) {
        let rebased = self.rebased(doc);
        let eff = self.without_blocked_duplicates(&rebased).0;
        let doc = &*eff;
        let mm = self.master_map(plan);
        let deleted = plan
            .deleted_pictures
            .iter()
            .map(|d| d.id)
            .chain(plan.deleted_tables.iter().map(|d| d.id));
        for d in deleted {
            for shapes in self.baseline.shape_lists_mut() {
                shapes.retain(|s| s.id != d);
            }
        }
        // (see `mark_groups_saved` for the group steps; it also re-points the links
        // after pictures were deleted)
        // A size change can move shapes to the scratch area, which takes them out of their
        // page's shape list: the links follow the file's new order and drop those shapes.
        let resized = plan.page_setup.as_ref().is_some_and(|p| p.size.is_some());
        if !plan.groups.is_empty()
            || !plan.deleted_pictures.is_empty()
            || !plan.deleted_tables.is_empty()
            || !plan.table_rebuilds.is_empty()
            || resized
        {
            self.mark_groups_saved(&bytes, doc, plan, &mm);
        }
        if !plan.sections.is_empty() {
            self.baseline.sections = doc.sections.clone();
        }
        if let Some(on) = plan.two_page_spread {
            self.baseline.two_page_spread = on;
        }
        if plan.sheet.is_some() {
            self.baseline.sheet_layout = doc.sheet_layout;
        }
        if let Some(p) = &plan.properties {
            self.baseline.properties = p.clone();
        }
        // Page operations: the baseline and the links follow the file's new page list
        // (links still hold the original page indexes here).
        let pm = page_map(self.baseline.pages.len(), &plan.page_ops);
        // Duplicated pages: each copy shape sits at the file index of its source shape (read
        // before the links follow the page moves).
        let mut dup_links: Vec<(ShapeId, usize, usize)> = Vec::new();
        let mut dup_pages: Vec<PageId> = Vec::new();
        // The copies of a chain that was whole on the duplicated page are a chain of their own
        // (one new story): the source's unit with the copies as frames.
        let mut dup_chains: Vec<(Vec<ShapeId>, Unit)> = Vec::new();
        for (copy, src) in &plan.duplicated {
            let (Some(k), Some(sp)) = (
                doc.pages.iter().position(|p| p.id == *copy),
                doc.pages.iter().find(|p| p.id == *src),
            ) else {
                continue;
            };
            dup_pages.push(*copy);
            for (c, s) in doc.pages[k].shapes.iter().zip(&sp.shapes) {
                if let Some(l) = self.links.get(&s.id) {
                    dup_links.push((c.id, k, l.shape));
                }
            }
            let copy_of = |id: ShapeId| {
                sp.shapes
                    .iter()
                    .position(|s| s.id == id)
                    .and_then(|i| doc.pages[k].shapes.get(i))
                    .map(|c| c.id)
            };
            for u in self.units.iter().filter(|u| u.frames.len() > 1) {
                let copies: Option<Vec<ShapeId>> = u.frames.iter().map(|f| copy_of(*f)).collect();
                if let Some(frames) = copies {
                    dup_chains.push((frames, u.clone()));
                }
            }
        }
        let masters_changed = !plan.deleted_masters.is_empty()
            || !plan.renamed_masters.is_empty()
            || !plan.new_masters.is_empty();
        if !plan.page_ops.is_empty() || masters_changed {
            // Where a surface of the opened file is now: pages by the page operations, masters
            // by the master deletions.
            let fin = |page: usize| match pf::master_surface_index(page) {
                Some(m) => mm.get(m).copied().flatten().map(|f| master_surface(f, false)),
                None => pm.get(page).copied().flatten(),
            };
            let gone: Vec<ShapeId> = self
                .links
                .iter()
                .filter(|(_, l)| fin(l.page).is_none())
                .map(|(id, _)| *id)
                .collect();
            self.links.retain(|id, _| !gone.contains(id));
            for l in self.links.values_mut() {
                l.page = fin(l.page).unwrap_or(l.page);
            }
            self.units.retain(|u| !u.frames.iter().any(|f| gone.contains(f)));
            self.tables.retain(|id, _| !gone.contains(id));
        }
        if masters_changed {
            let old = std::mem::take(&mut self.baseline.masters);
            let mut now: Vec<MasterPage> = old
                .into_iter()
                .enumerate()
                .filter(|(bi, _)| mm.get(*bi).copied().flatten().is_some())
                .map(|(_, m)| m)
                .collect();
            for r in &plan.renamed_masters {
                if let Some(m) = now.get_mut(r.index) {
                    m.id = r.letter;
                    m.name = r.name.clone();
                }
            }
            for _ in &plan.new_masters {
                let Some(d) = doc.masters.get(now.len()) else { break };
                now.push(MasterPage {
                    shapes: Vec::new(),
                    left_shapes: Vec::new(),
                    ..d.clone()
                });
            }
            self.baseline.masters = now;
        }
        // The master of each page and whether it is ignored are in the file now.
        for c in &plan.page_masters {
            if let (Some(bp), Some(dp)) = (
                self.baseline.pages.iter_mut().find(|b| b.id == c.page),
                doc.pages.iter().find(|p| p.id == c.page),
            ) {
                (bp.master, bp.ignore_master) = (dp.master, dp.ignore_master);
            }
        }
        if !plan.page_ops.is_empty() {
            let old = std::mem::take(&mut self.baseline.pages);
            self.baseline.pages = doc
                .pages
                .iter()
                .map(|dp| {
                    old.iter().find(|b| b.id == dp.id).cloned().unwrap_or_else(|| Page {
                        shapes: if dup_pages.contains(&dp.id) {
                            dp.shapes.clone()
                        } else {
                            Vec::new()
                        },
                        ..dp.clone()
                    })
                })
                .collect();
            for &(id, page, shape) in &dup_links {
                self.links.insert(
                    id,
                    Link {
                        page,
                        shape,
                        group_rotated: false,
                    },
                );
            }
        }
        // New text boxes and shapes were appended to the end of their page: the baseline
        // now holds them (so a second save does not add them again) and they get links at
        // their new positions (only the last `n` shapes of the page, in creation order).
        if !plan.new_text_boxes.is_empty()
            || !plan.new_shapes.is_empty()
            || !plan.new_pictures.is_empty()
            || !plan.new_tables.is_empty()
        {
            let counts = object_numbers(&bytes);
            let mut per_page: Vec<(usize, Vec<ShapeId>)> = Vec::new();
            for item in new_objects_in_order(plan) {
                let (page_index, id) = match item {
                    NewObject::TextBox(b) => (b.page_index, b.id),
                    NewObject::Shape(n) => (n.page_index, n.id),
                    NewObject::Picture(n) => (n.page_index, n.id),
                    NewObject::Table(n) => (n.page_index, n.id),
                };
                match per_page.iter_mut().find(|(p, _)| *p == page_index) {
                    Some((_, v)) => v.push(id),
                    None => per_page.push((page_index, vec![id])),
                }
            }
            for (page_index, ids) in per_page {
                let total = counts
                    .as_ref()
                    .and_then(|c| c.get(page_index))
                    .map_or(0, Vec::len);
                for (k, id) in ids.iter().enumerate() {
                    if let (Some(shape), Some(bs)) = (
                        find_shape(doc, *id).cloned(),
                        self.baseline.shapes_mut(page_index),
                    ) {
                        bs.push(shape);
                    }
                    if total >= ids.len() {
                        self.links.insert(
                            *id,
                            Link {
                                page: page_index,
                                shape: total - ids.len() + k,
                                group_rotated: false,
                            },
                        );
                    }
                }
            }
        }
        let table_ops = !plan.new_tables.is_empty()
            || !plan.table_rebuilds.is_empty()
            || !plan.deleted_tables.is_empty();
        if !plan.new_text_boxes.is_empty() || !dup_links.is_empty() || table_ops {
            let dup_text: Vec<ShapeId> = dup_links
                .iter()
                .map(|d| d.0)
                .filter(|id| find_shape(doc, *id).is_some_and(Shape::is_text_box))
                .filter(|id| !dup_chains.iter().any(|c| c.0.contains(id)))
                .collect();
            self.register_new_stories(&bytes, plan, &dup_text, &dup_chains);
            self.refresh_tables(&bytes);
        }
        for b in &plan.backgrounds {
            self.baseline.set_background_of(b.surface, b.background.clone());
        }
        for c in &plan.ruler_guides {
            self.baseline.set_ruler_guides_of(c.surface, c.guides.clone());
        }
        self.counter_bumped = true;
        if plan.data_source.is_some() {
            self.baseline.data_source = doc.data_source.clone();
        }
        self.original = Arc::new(bytes);
        for l in &plan.looks {
            let now = doc
                .pages
                .iter()
                .flat_map(|p| &p.shapes)
                .find(|s| s.id == l.id);
            if let (Some(s), Some(n)) = (baseline_shape_mut(&mut self.baseline, l.id), now) {
                (s.fill, s.line, s.rotation_deg) = (n.fill, n.line, n.rotation_deg);
                (s.flip_h, s.flip_v) = (n.flip_h, n.flip_v);
                s.corner = n.corner;
            }
        }
        for d in &plan.directions {
            if let Some(s) = baseline_shape_mut(&mut self.baseline, d.id) {
                s.text_direction = d.dir;
            }
        }
        for m in &plan.margins {
            if let Some(s) = baseline_shape_mut(&mut self.baseline, m.id) {
                s.inset_emu = m.margins_emu.map(i64::from);
            }
        }
        for v in &plan.vertical_aligns {
            if let Some(s) = baseline_shape_mut(&mut self.baseline, v.id) {
                s.vertical_align = v.align;
            }
        }
        for d in &plan.cell_directions {
            if let Some(ShapeKind::Table { cells, .. }) =
                baseline_shape_mut(&mut self.baseline, d.id).map(|s| &mut s.kind)
            {
                for (c, dir) in cells.iter_mut().zip(&d.dirs) {
                    c.text_direction = *dir;
                }
            }
        }
        for c in &plan.picture_changes {
            if let (Some(cur), Some(b)) = (
                find_shape(doc, c.id),
                baseline_shape_mut(&mut self.baseline, c.id),
            ) {
                b.kind = cur.kind.clone();
            }
        }
        for w in &plan.wraps {
            if let Some(s) = baseline_shape_mut(&mut self.baseline, w.id) {
                s.wrap = w.wrap;
            }
        }
        for c in &plan.columns {
            if let Some(s) = baseline_shape_mut(&mut self.baseline, c.id) {
                (s.columns, s.column_gap_emu) = (c.columns, c.gap_emu);
            }
        }
        for f in &plan.frames {
            if let Some(s) = baseline_shape_mut(&mut self.baseline, f.id) {
                s.rect = f.rect;
            }
        }
        // A replaced table is the top-most shape of its page in the saved file unless its
        // page's stacking order was put back.
        for r in &plan.table_rebuilds {
            let Some(cur) = find_shape(doc, r.id) else {
                continue;
            };
            for shapes in self.baseline.shape_lists_mut() {
                if let Some(i) = shapes.iter().position(|s| s.id == r.id) {
                    if r.order_restored {
                        shapes[i] = cur.clone();
                    } else {
                        shapes.remove(i);
                        shapes.push(cur.clone());
                    }
                    break;
                }
            }
        }
        for o in &plan.orders {
            let fp = match pf::master_surface_index(o.page) {
                Some(m) => mm.get(m).copied().flatten().map_or(o.page, |f| master_surface(f, false)),
                None => pm.get(o.page).copied().flatten().unwrap_or(o.page),
            };
            if let Some(shapes) = self.baseline.shapes_mut(fp) {
                shapes.sort_by_key(|s| o.ids.iter().position(|i| *i == s.id));
            }
            // The file now lists this page's shapes in the new order.
            for (pos, id) in o.ids.iter().enumerate() {
                if let Some(l) = self.links.get_mut(id) {
                    l.shape = pos;
                }
            }
        }
        // Everything above was recorded at the file's old page size; now bring the baseline
        // to the new size and margins.
        if let Some(ps) = &plan.page_setup {
            let (ow, oh) = self
                .baseline
                .pages
                .first()
                .map_or((0, 0), |p| (p.width_emu, p.height_emu));
            for bp in &mut self.baseline.pages {
                if let Some((w, h)) = ps.size {
                    let (dx, dy) = (w / 2 - bp.width_emu / 2, h / 2 - bp.height_emu / 2);
                    for s in &mut bp.shapes {
                        s.rect = s.rect.translated(dx, dy);
                    }
                    (bp.width_emu, bp.height_emu) = (w, h);
                }
                if let Some(m) = ps.margins {
                    bp.margins_emu = m;
                }
            }
            // The masters keep their shapes at the same place from the page centre too.
            for m in &mut self.baseline.masters {
                if let Some((w, h)) = ps.size {
                    let (dx, dy) = (w / 2 - ow / 2, h / 2 - oh / 2);
                    for s in m.shapes.iter_mut().chain(m.left_shapes.iter_mut()) {
                        s.rect = s.rect.translated(dx, dy);
                    }
                }
                if let Some(mg) = ps.margins {
                    m.margins_emu = mg;
                }
            }
        }
        let table_ids = plan
            .tables
            .iter()
            .map(|t| t.id)
            .chain(plan.formats.iter().filter_map(|f| f.table));
        for id in table_ids {
            if let (Some(cur), Some(b)) = (
                find_shape(doc, id),
                baseline_shape_mut(&mut self.baseline, id),
            ) {
                b.kind = cur.kind.clone();
            }
        }
        let story_indexes = plan.stories.iter().map(|s| s.story_index).chain(
            plan.formats
                .iter()
                .filter(|f| f.table.is_none())
                .map(|f| f.story_index),
        );
        for story_index in story_indexes {
            let Some(unit) = self.units.iter().find(|u| u.story_index == story_index) else {
                continue;
            };
            for id in unit.frames.clone() {
                let Some(cur) = find_shape(doc, id).cloned() else {
                    continue;
                };
                if let (Some(b), ShapeKind::TextBox { paragraphs }) =
                    (baseline_shape_mut(&mut self.baseline, id), &cur.kind)
                {
                    b.kind = ShapeKind::TextBox {
                        paragraphs: paragraphs.clone(),
                    };
                }
            }
        }
    }
}

/// Everything the writer needs of a table shape.
struct TableParts {
    widths: Vec<u32>,
    heights: Vec<u32>,
    texts: Vec<String>,
    paragraphs: Vec<Paragraph>,
    directions: Vec<pub_format::TextDirection>,
    merges: Vec<[u32; 4]>,
}

/// Has a table's grid (row or column count, track sizes or cell count) changed?
fn table_grid_changed(before: &ShapeKind, after: &ShapeKind) -> bool {
    match (before, after) {
        (
            ShapeKind::Table {
                rows: br,
                cols: bc,
                col_widths_emu: bw,
                row_heights_emu: bh,
                ..
            },
            ShapeKind::Table {
                rows: ar,
                cols: ac,
                col_widths_emu: aw,
                row_heights_emu: ah,
                ..
            },
        ) => !(br == ar && bc == ac && bw == aw && bh == ah),
        _ => false,
    }
}

fn script_out(s: crate::model::Script) -> pub_format::Script {
    match s {
        crate::model::Script::Normal => pub_format::Script::Normal,
        crate::model::Script::Superscript => pub_format::Script::Superscript,
        crate::model::Script::Subscript => pub_format::Script::Subscript,
    }
}

/// A paragraph with a table's defaults (Calibri 10, left, no spacing): what a new cell holds.
fn is_table_plain_para(p: &Paragraph) -> bool {
    p.align == Align::Left
        && p.spacing == ParaSpacing::default()
        && p.runs.iter().all(|r| {
            r.font == DEFAULT_FONT
                && r.size_pt == FILE_DEFAULT_SIZE_PT
                && !r.bold
                && !r.italic
                && !r.underline
                && r.script == crate::model::Script::Normal
                && r.caps == crate::model::Caps::None
                && r.spacing == crate::model::CharSpacing::default()
                && r.color == Rgb::BLACK
        })
}

/// The tracks, texts and formatted paragraphs of a table shape, or why it cannot be written.
fn table_parts(s: &Shape) -> Result<TableParts, &'static str> {
    let ShapeKind::Table {
        rows,
        cols,
        col_widths_emu,
        row_heights_emu,
        cells,
        ..
    } = &s.kind
    else {
        return Err("new objects");
    };
    if cells.iter().any(|c| crate::data::has_data_fields(&c.paragraphs)) {
        return Err(DATA_FIELDS_IN_TABLES);
    }
    if cells.iter().flat_map(|c| &c.paragraphs).any(|p| p.style != crate::styles::NORMAL) {
        return Err("named text styles in new or rebuilt tables");
    }
    if cells
        .iter()
        .any(|c| c.margins_emu != [TableCell::DEFAULT_MARGIN_EMU; 4])
    {
        return Err("tables with changed cell margins");
    }
    let (r, c) = ((*rows).max(1) as usize, (*cols).max(1) as usize);
    let to_u32 = |v: &i64| u32::try_from(*v).map_err(|_| "tables with a size out of range");
    let widths = crate::table::tracks_of(col_widths_emu, c, s.rect.w)
        .iter()
        .map(to_u32)
        .collect::<Result<Vec<_>, _>>()?;
    let heights = crate::table::tracks_of(row_heights_emu, r, s.rect.h)
        .iter()
        .map(to_u32)
        .collect::<Result<Vec<_>, _>>()?;
    // Merged cells: each rectangle is one cell, written at its top left slot; the slots it
    // covers have no text (spec 4E.2).
    let rects = crate::table::slot_rects(r, c, cells);
    let covered = |i: usize| rects[i][0] * c + rects[i][2] != i;
    let mut merges: Vec<[u32; 4]> = Vec::new();
    for i in 0..r * c {
        let q = rects[i];
        if !covered(i) && (q[0] != q[1] || q[2] != q[3]) {
            merges.push(q.map(|v| v as u32));
        }
    }
    let mut texts = Vec::with_capacity(r * c);
    let mut paragraphs = Vec::new();
    let mut directions = Vec::with_capacity(r * c);
    for i in 0..r * c {
        directions.push(cells.get(i).map_or(Default::default(), |c| c.text_direction));
        if covered(i) {
            texts.push(String::new());
            continue;
        }
        let cell_paras: Vec<Paragraph> = match cells.get(i) {
            Some(cell) if !cell.paragraphs.is_empty() => cell.paragraphs.clone(),
            _ => vec![Paragraph::plain("")],
        };
        texts.push(story_text_of(&cell_paras));
        paragraphs.extend(cell_paras);
    }
    Ok(TableParts {
        widths,
        heights,
        texts,
        paragraphs,
        directions,
        merges,
    })
}

/// A new table as a plan entry, or the reason it cannot be saved.
fn new_table_object(
    s: &Shape,
    page_index: usize,
    seq: usize,
) -> Result<NewTableObject, &'static str> {
    if s.rotation_deg != 0.0 || s.group.is_some() {
        return Err("new tables that are rotated or grouped");
    }
    let parts = table_parts(s)?;
    Ok(NewTableObject {
        id: s.id,
        page_index,
        seq,
        left_emu: s.rect.x,
        top_emu: s.rect.y,
        widths: parts.widths,
        heights: parts.heights,
        texts: parts.texts,
        paragraphs: parts.paragraphs,
        directions: parts.directions,
        merges: parts.merges,
    })
}

/// Give the cells of table `object` (just written) the character and paragraph formatting of
/// `paragraphs` (all cells in story order); paragraphs with a new table's defaults are left
/// as the writer made them.
fn write_table_format(
    bytes: Vec<u8>,
    object: u32,
    paragraphs: &[Paragraph],
) -> Result<Vec<u8>, SaveError> {
    let flags: Vec<bool> = paragraphs
        .iter()
        .map(|p| !is_table_plain_para(p) || !p.tabs.is_empty())
        .collect();
    if !flags.iter().any(|&f| f) {
        return Ok(bytes);
    }
    let doc = pf::read_bytes(&bytes).map_err(|e| SaveError::Verify(e.to_string()))?;
    let numbers = doc.story_numbers();
    let story_index = doc
        .pages
        .iter()
        .flat_map(|p| &p.shapes)
        .chain(doc.masters.iter().flat_map(|m| &m.shapes))
        .find(|s| s.object_number == object && s.table.is_some())
        .and_then(|s| s.story)
        .and_then(|n| numbers.iter().position(|&x| x == n))
        .ok_or_else(|| SaveError::Verify("the table has no story".into()))?;
    let f = format_spans(&[], paragraphs, &flags, &[]);
    let bytes = pub_write::set_story_format(&bytes, story_index, &f.chars, &f.paras)?;
    // Tab stops are written with the paragraph's list items (spec 4R, research 2026-11-29).
    let lists: Vec<pub_write::ListSpan> = f.lists.into_iter().filter(|l| !l.tabs.is_empty()).collect();
    if lists.is_empty() {
        return Ok(bytes);
    }
    Ok(pub_write::set_story_lists(&bytes, story_index, &lists)?)
}

fn picture_kind(f: PictureFormat) -> Option<pub_write::PictureKind> {
    match f {
        PictureFormat::Png => Some(pub_write::PictureKind::Png),
        PictureFormat::Jpeg => Some(pub_write::PictureKind::Jpeg),
        _ => None,
    }
}

/// The file name and modification time recorded with a picture; a picture without a known
/// file is named after its format.
fn picture_file(
    file: Option<&PictureFile>,
    kind: pub_write::PictureKind,
) -> (String, Option<u64>) {
    match file {
        Some(f) if !f.name.is_empty() => (f.name.clone(), f.modified),
        _ => (
            match kind {
                pub_write::PictureKind::Png => "picture.png",
                pub_write::PictureKind::Jpeg => "picture.jpg",
            }
            .to_owned(),
            file.and_then(|f| f.modified),
        ),
    }
}

/// A new picture as a plan entry, or the reason it cannot be saved.
fn new_picture(s: &Shape, page_index: usize, seq: usize) -> Result<NewPicture, &'static str> {
    let ShapeKind::Picture { data, format, file } = &s.kind else {
        return Err("new objects");
    };
    if s.rotation_deg != 0.0 || s.group.is_some() {
        return Err("new pictures that are rotated or grouped");
    }
    if s.fill.is_some() || s.line.is_some() {
        return Err("new pictures with a fill or an outline");
    }
    if s.rect.w <= 0 || s.rect.h <= 0 {
        return Err("new pictures without a size");
    }
    let Some(format) = picture_kind(*format) else {
        return Err("new pictures other than PNG or JPEG");
    };
    let (file_name, modified) = picture_file(file.as_ref(), format);
    let pt = EMU_PER_POINT as f64;
    Ok(NewPicture {
        id: s.id,
        page_index,
        seq,
        data: Arc::clone(data),
        format,
        file_name,
        modified,
        left_pt: s.rect.x as f64 / pt,
        top_pt: s.rect.y as f64 / pt,
        width_pt: s.rect.w as f64 / pt,
        height_pt: s.rect.h as f64 / pt,
    })
}

/// The corner adjust value Publisher stores for a corner radius of `c` times the shorter side.
fn corner_adjust(c: f32) -> u32 {
    (c.clamp(0.0, 0.5) * pub_format::ADJUST_SCALE as f32).round() as u32
}

/// A paragraph with no formatting beyond the editor's defaults (what a new box starts with).
fn is_plain_para(p: &Paragraph) -> bool {
    let d = Run::plain("");
    p.style == crate::styles::NORMAL
        && p.align == Align::Left
        && p.spacing == ParaSpacing::default()
        && p.list.is_none()
        && p.indents == crate::model::ParaIndents::default()
        && p.tabs.is_empty()
        && p.drop_cap.is_none()
        && p.runs.iter().all(|r| {
            r.font == d.font
                && r.size_pt == d.size_pt
                && r.bold == d.bold
                && r.italic == d.italic
                && r.underline == d.underline
                && r.script == d.script
                && r.caps == crate::model::Caps::None
                && r.spacing == crate::model::CharSpacing::default()
                && r.color == d.color
        })
}

fn plan_has_deleted(bp: &Page, cp: &Page, now: &[ShapeId]) -> bool {
    bp.shapes
        .iter()
        .any(|b| cp.shape(b.id).is_none() && !now.contains(&b.id))
}

/// Object numbers of the shapes of every page and every master, in file order, addressed
/// like the shape links: a page index, or a master surface index.
struct ObjectNumbers {
    pages: Vec<Vec<u32>>,
    masters: Vec<Vec<u32>>,
}

impl ObjectNumbers {
    fn get(&self, surface: usize) -> Option<&Vec<u32>> {
        match pf::master_surface_index(surface) {
            None => self.pages.get(surface),
            Some(m) => self.masters.get(m),
        }
    }
}

impl std::ops::Index<usize> for ObjectNumbers {
    type Output = Vec<u32>;
    fn index(&self, surface: usize) -> &Vec<u32> {
        self.get(surface).expect("a page or master of the file")
    }
}

fn object_numbers(bytes: &[u8]) -> Option<ObjectNumbers> {
    let doc = pf::read_bytes(bytes).ok()?;
    let numbers = |shapes: &[pf::Shape]| shapes.iter().map(|s| s.object_number).collect();
    Some(ObjectNumbers {
        pages: doc.pages.iter().map(|p| numbers(&p.shapes)).collect(),
        masters: doc.masters.iter().map(|m| numbers(&m.shapes)).collect(),
    })
}

fn model_shape(doc: &Document, id: ShapeId) -> Option<&Shape> {
    find_shape(doc, id)
}

fn find_shape(doc: &Document, id: ShapeId) -> Option<&Shape> {
    doc.pages
        .iter()
        .find_map(|p| p.shape(id))
        .or_else(|| doc.masters.iter().flat_map(|m| m.all_shapes()).find(|s| s.id == id))
}

fn baseline_shape_mut(doc: &mut Document, id: ShapeId) -> Option<&mut Shape> {
    doc.pages
        .iter_mut()
        .flat_map(|p| p.shapes.iter_mut())
        .chain(
            doc.masters
                .iter_mut()
                .flat_map(|m| m.left_shapes.iter_mut().chain(m.shapes.iter_mut())),
        )
        .find(|s| s.id == id)
}

#[derive(Default)]
struct Unsupported(Vec<String>);

/// What the save reports when a style with bullets or numbering would have to be written.
pub const STYLE_LIST_UNSUPPORTED: &str =
    "bullets or numbering in a named text style (new or changed styles, or taking a style's bullets off a paragraph)";

/// What the save reports when the file has no style sheet to write into.
pub const STYLE_SHEET_UNSUPPORTED: &str = "named text styles in a file that has no style sheet";

/// What the save reports for a style sheet it cannot express.
pub const STYLE_SHEET_ODD: &str = "named text styles whose sheet is not in the usual order (Normal first)";

/// What the save reports when a linked text box was deleted.
const LINKED_DELETE: &str = "changes to linked text boxes (deleting a linked text box)";

impl Unsupported {
    fn add(&mut self, what: &str) {
        if !self.0.iter().any(|w| w == what) {
            self.0.push(what.to_owned());
        }
    }
    fn into_list(self) -> Vec<String> {
        self.0
    }
}

/// Write `bytes` to `path` safely: a temp file next to it, then an atomic rename. When
/// `backup` is set and `path` exists, it is first copied to `<path>.bak`.
pub fn write_atomic(path: &Path, bytes: &[u8], backup: bool) -> Result<(), SaveError> {
    let (mut f, tmp) = create_unique_temp(path)?;
    let result = (|| -> Result<(), SaveError> {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if backup && path.exists() {
            std::fs::copy(path, sibling(path, ".bak"))?;
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Create a new, uniquely named temp file next to `path` (never follows an existing file or
/// link: `create_new`). The name is the target name plus process id and a counter/time suffix.
pub(crate) fn create_unique_temp(path: &Path) -> std::io::Result<(std::fs::File, PathBuf)> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut last = None;
    for _ in 0..8 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = sibling(path, &format!(".{}-{n}-{nanos:x}.tmp", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => return Ok((f, tmp)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::from(std::io::ErrorKind::AlreadyExists)))
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}
