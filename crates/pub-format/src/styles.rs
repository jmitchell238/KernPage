//! Named text styles (research 2026-11-28, spec 6.3.2): what the style sheet chunks
//! `STSH` 0, 1 and 2 of a publication say about each style.

use crate::color::Color;
use crate::list::{ListInfo, ListType, ParaIndents};
use crate::quill::{Alignment, LineSpacing, ParaSpacing};
use serde::Serialize;

/// Item ids that can be overridden in the character entry of a style's `STSH` 2 block.
pub const OWN_SIZE: u16 = 0x20C;
pub const OWN_FONT: u16 = 0x224;
pub const OWN_BOLD: u16 = 0x202;
pub const OWN_ITALIC: u16 = 0x203;
pub const OWN_UNDERLINE: u16 = 0x21E;
pub const OWN_COLOR: u16 = 0x244;
/// Item ids that can be overridden in the paragraph entry.
pub const OWN_ALIGN: u16 = 0x204;
pub const OWN_BEFORE: u16 = 0x212;
pub const OWN_AFTER: u16 = 0x213;
pub const OWN_LINE: u16 = 0x234;
pub const OWN_LEFT: u16 = 0x20D;
pub const OWN_FIRST: u16 = 0x20C;
pub const OWN_RIGHT: u16 = 0x20E;

/// One style of the style sheet. Index `k` of the style in the sheet is its position in the
/// list (a paragraph names its style by that index; index 0 is Normal).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StyleDef {
    /// The `STSH` 0 identifier: negative for a built-in style, 0 for one the user made.
    pub id: i32,
    pub name: String,
    pub builtin: bool,
    /// Index of the base style; `None` = based on nothing.
    pub base: Option<usize>,
    /// Index of the style a paragraph typed after this one gets.
    pub next: usize,
    /// The full character formatting (the `STSH` 1 entry; absent size = 12 pt).
    pub font: String,
    pub size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// `None` = automatic (black).
    pub color: Option<Color>,
    /// The full paragraph formatting.
    pub align: Alignment,
    pub spacing: ParaSpacing,
    pub indents: ParaIndents,
    pub list: Option<ListInfo>,
    /// Ids of the character properties the style sets itself (the `STSH` 2 override block);
    /// the others follow the base. Everything is the style's own when it has no base.
    pub own_char: Vec<u16>,
    pub own_para: Vec<u16>,
}

/// Size of a style that sets none (research: absent = 12 pt).
pub const STYLE_DEFAULT_SIZE_PT: f32 = 12.0;

/// The built-in styles in sheet order: id, name, font, size pt, space after pt, line
/// spacing multiple, italic (spec 6.3.2 data table, research 2026-11-28 section 1).
const BUILTINS: [(i32, &str, &str, f32, f32, f32, bool); 36] = [
    (-1, "Normal", "Calibri", 10.0, 6.0, 1.19, false),
    (-3, "Heading 2", "Cambria", 16.0, 6.0, 1.19, false),
    (-6, "Heading 5", "Cambria", 14.0, 6.0, 1.19, false),
    (-55, "List Bullet 2", "Cambria", 9.0, 12.0, 1.19, false),
    (-5, "Heading 4", "Cambria", 12.0, 16.0, 1.19, false),
    (-82, "Body Text 3", "Calibri", 9.5, 6.0, 1.19, false),
    (-7, "Heading 6", "Cambria", 13.0, 12.0, 1.19, false),
    (-67, "Body Text", "Calibri", 10.0, 6.0, 1.10, false),
    (-49, "List Bullet", "Cambria", 10.0, 12.0, 1.19, false),
    (-102, "Title 2", "Cambria", 36.0, 0.0, 1.19, false),
    (-107, "Body Text 5", "Calibri", 11.0, 0.0, 1.75, false),
    (-108, "Accent Text", "Calibri", 8.0, 0.0, 1.19, false),
    (-109, "Accent Text 2", "Calibri", 8.0, 4.0, 1.19, false),
    (-111, "Accent Text 4", "Calibri", 8.0, 0.0, 1.19, false),
    (-112, "Accent Text 5", "Calibri", 9.0, 0.0, 1.19, false),
    (-114, "Accent Text 7", "Calibri", 10.0, 0.0, 1.19, false),
    (-115, "Accent Text 8", "Calibri", 10.0, 0.0, 1.19, false),
    (-116, "Accent Text 9", "Calibri", 8.0, 0.0, 1.19, false),
    (-117, "Accent Text 10", "Calibri", 12.0, 0.0, 1.19, false),
    (-118, "Organization Name", "Cambria", 11.0, 0.0, 1.19, false),
    (-119, "Organization Name 2", "Cambria", 11.0, 0.0, 1.19, false),
    (-122, "Address", "Calibri", 9.0, 0.0, 1.19, false),
    (-123, "Tagline", "Calibri", 12.0, 0.0, 1.19, false),
    (-103, "Title 3", "Cambria", 28.0, 0.0, 1.19, false),
    (-104, "Title 4", "Cambria", 18.0, 0.0, 1.19, false),
    (-105, "Title 5", "Cambria", 16.0, 0.0, 1.19, false),
    (-4, "Heading 3", "Cambria", 14.0, 0.0, 1.19, false),
    (-8, "Heading 7", "Cambria", 14.0, 6.0, 1.19, false),
    (-81, "Body Text 2", "Calibri", 12.0, 6.0, 1.10, false),
    (-106, "Body Text 4", "Calibri", 9.5, 6.0, 1.19, true),
    (-110, "Accent Text 3", "Calibri", 10.0, 0.0, 1.19, false),
    (-113, "Accent Text 6", "Calibri", 12.0, 0.0, 1.19, false),
    (-120, "Individual Name", "Calibri", 10.0, 0.0, 1.19, false),
    (-121, "Job Title", "Calibri", 9.0, 0.0, 1.19, false),
    (-63, "Title", "Cambria", 48.0, 0.0, 1.19, false),
    (-2, "Heading 1", "Cambria", 18.0, 0.0, 1.19, false),
];

/// The name of the built-in style with `STSH` 0 identifier `id` (the file does not store it).
pub fn builtin_name(id: i32) -> Option<&'static str> {
    BUILTINS.iter().find(|b| b.0 == id).map(|b| b.1)
}

impl StyleDef {
    /// A style whose every property is its own and that is based on nothing.
    fn full(id: i32, name: &str, builtin: bool, k: usize) -> StyleDef {
        StyleDef {
            id,
            name: name.to_owned(),
            builtin,
            base: None,
            next: k,
            font: "Calibri".to_owned(),
            size_pt: STYLE_DEFAULT_SIZE_PT,
            bold: false,
            italic: false,
            underline: false,
            color: None,
            align: Alignment::Left,
            spacing: ParaSpacing {
                space_before_pt: 0.0,
                space_after_pt: 0.0,
                line: LineSpacing::Multiple(1.19),
            },
            indents: ParaIndents::default(),
            list: None,
            own_char: Vec::new(),
            own_para: Vec::new(),
        }
    }
}

/// The 36 built-in styles of a blank publication, in sheet order.
pub fn default_sheet() -> Vec<StyleDef> {
    BUILTINS
        .iter()
        .enumerate()
        .map(|(k, &(id, name, font, size, after, line, italic))| {
            let mut s = StyleDef::full(id, name, true, k);
            s.font = font.to_owned();
            s.size_pt = size;
            s.italic = italic;
            s.spacing.space_after_pt = after;
            s.spacing.line = LineSpacing::Multiple(line);
            // The two list styles have a bullet and a hanging indent of 0.15 in.
            let bullet = match id {
                -55 => Some((183, 10.0)),
                -49 => Some((168, 9.0)),
                _ => None,
            };
            if let Some((ch, size)) = bullet {
                s.indents = ParaIndents::for_list(10.8);
                s.list = Some(ListInfo {
                    kind: ListType::Bullet,
                    bullet_char: ch,
                    bullet_font: "Symbol".to_owned(),
                    bullet_size_pt: Some(size),
                    separator: 3,
                    start: 1,
                    list_indent_pt: 10.8,
                });
            }
            s
        })
        .collect()
}

/// Longest style name Publisher accepts.
pub const MAX_NAME_CHARS: usize = 31;
