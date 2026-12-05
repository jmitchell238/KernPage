//! `Quill/QuillSub/CONTENTS`: chunk directory (spec 3), the TEXT chunk, the STRS story
//! table (3.4), the FDPC character formatting page (3.5), the FDPP paragraph formatting
//! page (3.6) and the FONT table (3.7).

use crate::color::Color;
use crate::error::PubError;
use crate::items::{self, Item, Value};
use crate::list::{ListInfo, ListType, ParaIndents, DEFAULT_LIST_INDENT_PT, SEPARATOR_PLAIN};
use crate::styles::{self, StyleDef};
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 8] = b"CHNKINK ";
/// First directory block header (spec 3.1); its entries start 8 bytes later.
const DIR_BLOCK: usize = 0x18;
const NO_NEXT: u32 = 0xFFFF_FFFF;
const ENTRY_LEN: usize = 24;
const FDP_PAGE_LEN: usize = 512;
const FDP_RUNS_AT: usize = 8;
const EMU_PER_POINT: f32 = 12_700.0;
/// Publisher 2010's default character size when no size item is present (spec 3.5).
const DEFAULT_SIZE_PT: f32 = 10.0;
/// Character property ids (spec 3.5); the 0x200 bit is part of the 11-bit id (spec 4.2).
const PROP_BOLD: u16 = 0x202;
const PROP_ITALIC: u16 = 0x203;
const PROP_SIZE: u16 = 0x20C;
const PROP_SCRIPT: u16 = 0x20F;
const PROP_UNDERLINE: u16 = 0x21E;
const PROP_SMALL_CAPS: u16 = 0x213;
const PROP_ALL_CAPS: u16 = 0x214;
const PROP_FONT: u16 = 0x224;
/// Character spacing items (spec 4X): pair-kerning threshold, kerning, tracking, scaling.
pub const PROP_PAIR_KERN: u16 = 0x218;
pub const PROP_KERNING: u16 = 0x21B;
pub const PROP_TRACKING: u16 = 0x21F;
pub const PROP_SCALING: u16 = 0x220;
const PROP_COLOR: u16 = 0x244;
/// Paragraph property id of alignment (spec 3.6).
const PROP_ALIGNMENT: u16 = 0x204;
/// Paragraph property: the index of the paragraph's named style (absent = Normal, index 0).
const PROP_STYLE: u16 = 0x219;
/// Paragraph property ids of space before, space after (EMU) and the packed line spacing
/// (spec 3.6).
const PROP_SPACE_BEFORE: u16 = 0x212;
const PROP_SPACE_AFTER: u16 = 0x213;
const PROP_LINE_SPACING: u16 = 0x234;
/// Paragraph property ids of lists and indents (spec 4R.1).
const PROP_LIST: u16 = 0x257;
const PROP_LIST_SEPARATOR: u16 = 0x258;
const PROP_LIST_START: u16 = 0x215;
const PROP_LIST_INDENT: u16 = 0x206;
const PROP_BULLET_SIZE: u16 = 0x202;
const PROP_BULLET_FONT: u16 = 0x203;
const PROP_LEFT_INDENT: u16 = 0x20D;
const PROP_FIRST_INDENT: u16 = 0x20C;
const PROP_RIGHT_INDENT: u16 = 0x20E;
/// Sub-items of the list descriptor (0x257).
const LIST_TYPE: u16 = 0x200;
const LIST_BULLET_CHAR: u16 = 0x201;
/// Line spacing rules (low 3 bits of item 0x34) and the EMU that make one "line".
const RULE_MULTIPLE: u64 = 2;
const RULE_EXACT: u64 = 1;
const EMU_PER_LINE: f32 = 152_400.0;
const FONT_TABLE_ENTRIES_AT: usize = 0x14;

/// Superscript / subscript of a run (character property 0x20F, spec 4S.1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Script {
    #[default]
    Normal,
    Superscript,
    Subscript,
}

/// Capital-letter effect of a run (character items 0x213 small caps, 0x214 all caps; research
/// 2026-11-29: Publisher keeps the two exclusive). The stored text is unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Caps {
    #[default]
    None,
    All,
    Small,
}

impl Caps {
    /// The character as shown: its capital under All Caps and Small Caps. One character always
    /// maps to one character (a capital that would take two, like the one for the German sharp s, is not
    /// used), so positions in the stored text stay positions in the shown text.
    pub fn shown(self, ch: char) -> char {
        if self == Caps::None {
            return ch;
        }
        let mut up = ch.to_uppercase();
        match (up.next(), up.next()) {
            (Some(c), None) => c,
            _ => ch,
        }
    }
}

/// Character spacing of a run (spec 4X). The defaults are what an absent item means.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharSpacing {
    /// Tracking in percent (item 0x21F, stored x 10); 100 = normal.
    pub tracking_pct: f32,
    /// Horizontal scaling in percent (item 0x220, stored x 10); 100 = normal.
    pub scaling_pct: f32,
    /// Extra space after each character in points (item 0x21B, EMU, signed); 0 = none.
    pub kerning_pt: f32,
    /// Font pair kerning applies to text of at least this size in points (item 0x218).
    pub pair_kern_pt: f32,
}

impl CharSpacing {
    pub const DEFAULT_PAIR_KERN_PT: f32 = 14.0;
}

impl Default for CharSpacing {
    fn default() -> Self {
        CharSpacing {
            tracking_pct: 100.0,
            scaling_pct: 100.0,
            kerning_pt: 0.0,
            pair_kern_pt: Self::DEFAULT_PAIR_KERN_PT,
        }
    }
}

/// A stretch of story text with uniform character formatting. Paragraph breaks stay as `\r`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    /// Size in points (default 10 when the file has no size item).
    pub size_pt: f32,
    /// Font name from the Quill FONT table (empty if the table has no such entry).
    pub font: String,
    pub underline: bool,
    pub script: Script,
    pub caps: Caps,
    pub spacing: CharSpacing,
    /// Text colour from the `PL` colour list (spec 3.5, 3.8); `None` = default (black).
    pub color: Option<Color>,
    /// Set on a one-character run that is a field (spec 4T.3): its text is a literal `#`,
    /// drawn as the number of the page being shown.
    pub field: Option<Field>,
}

/// A field in story text (spec 4T.3; `TOKN`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    /// The current page number.
    PageNumber,
    /// A data field (research 2026-11-28): the run's text is `«name»`, and a data source shows the
    /// value of column `name` instead.
    Data(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

/// Line spacing of a paragraph (spec 3.6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LineSpacing {
    /// A multiple of the font's natural line height (1.0 = single).
    Multiple(f32),
    /// Exactly this many points per line.
    Exactly(f32),
    /// A rule not decoded yet (spec 3.6: "at least" is not sampled); the raw packed value.
    Unknown(u32),
}

/// Spacing of one paragraph (spec 3.6). `Default` is Publisher 2010's style default:
/// space before 0, space after 6 pt, 1.19 lines.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParaSpacing {
    pub space_before_pt: f32,
    pub space_after_pt: f32,
    pub line: LineSpacing,
}

impl Default for ParaSpacing {
    fn default() -> Self {
        ParaSpacing {
            space_before_pt: 0.0,
            space_after_pt: 6.0,
            line: LineSpacing::Multiple(1.19),
        }
    }
}

/// One paragraph: its runs (the final run normally ends with `\r`), its alignment and
/// its spacing, its indents and the list it is in (spec 4R).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Paragraph {
    pub runs: Vec<TextRun>,
    pub alignment: Alignment,
    pub spacing: ParaSpacing,
    /// `Some` exactly when the paragraph has the list descriptor `0x257`.
    pub list: Option<ListInfo>,
    pub indents: ParaIndents,
    /// Tab stops (item 0x232); empty = the default grid.
    pub tabs: Vec<crate::tabs::TabStop>,
    /// The drop cap (spec 4W): `Some` exactly when the paragraph has item 0x208.
    pub drop_cap: Option<crate::dropcap::DropCap>,
    /// The index of the paragraph's named style in [`Quill::styles`]; 0 = Normal.
    pub style: u32,
    /// Never set by the reader. Set by the editor's PDF export for the piece after a line
    /// break inside a paragraph: it continues the previous paragraph (no label, and it does
    /// not interrupt a numbering run).
    pub continued: bool,
}

/// Everything decoded from the Quill stream.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quill {
    /// `SYID` (spec 4L, 4P): the story number of each story, in `TEXT`/`STRS` order.
    /// Empty when the chunk is missing or inconsistent.
    pub story_ids: Vec<u32>,
    /// The whole `TEXT` chunk.
    pub text: String,
    /// One entry per story, each as paragraphs of formatted runs.
    pub stories: Vec<Vec<Paragraph>>,
    /// `MCLD` (spec 4G, 4I): per story group, its frames in chain order. Empty when the
    /// chunk is missing or unreadable.
    pub frames: Vec<Vec<Frame>>,
    /// `TCD ` chunks (spec 4E.1.3) indexed by chunk INSTANCE number, which is the 0-based
    /// ordinal of the table's story among all stories. Missing or unreadable instances
    /// are empty vectors.
    pub cell_ends: Vec<Vec<u32>>,
    /// The style sheet (`STSH` 0, 1, 2); empty when the file has none.
    pub styles: Vec<StyleDef>,
}

/// One text frame of the Quill `MCLD` chunk (spec 4G, 4I).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Frame {
    /// Item 4: frame width, EMU.
    pub width_emu: u32,
    /// Item 5: frame height, EMU.
    pub height_emu: u32,
    /// Item 0x0B + 1.
    pub columns: u32,
    /// Gap between columns, EMU: `(item 0x0A - 9525) / 2` rounded up, at least 0.
    pub column_gap_emu: u32,
}

/// Frame item ids (spec 4G, 4I).
/// Frame item ids (MCLD frame blocks); they carry the 0x200 id bit (spec 4.2).
const FRAME_WIDTH: u16 = 0x204;
const FRAME_HEIGHT: u16 = 0x205;
const FRAME_GAP: u16 = 0x20A;
const FRAME_COLUMNS: u16 = 0x20B;
const FRAME_GAP_BASE_EMU: u64 = 9_525;
/// Sanity bound on columns so a corrupt value cannot explode layout.
const MAX_COLUMNS: u64 = 64;

/// `MCLD` (spec 4G): `u32` (?), `u32` group count, that many `u32` (an index list), then
/// per group a small block, a `u32` frame count and one item block per frame. Returns
/// `None` when anything does not fit.
fn mcld(b: &[u8]) -> Option<Vec<Vec<Frame>>> {
    let groups = u32_at(b, 4)? as usize;
    let mut pos = groups.checked_mul(4)?.checked_add(8)?;
    let mut out = Vec::new();
    for _ in 0..groups {
        pos = pos.checked_add(u32_at(b, pos)? as usize)?; // the group's own small block
        let count = u32_at(b, pos)? as usize;
        pos += 4;
        let mut frames = Vec::new();
        for _ in 0..count {
            let len = u32_at(b, pos)? as usize;
            let items = items::decode_block(b.get(..pos.checked_add(len)?)?, pos).ok()?;
            let int = |id| items::find_int(&items, id);
            frames.push(Frame {
                width_emu: int(FRAME_WIDTH).unwrap_or(0) as u32,
                height_emu: int(FRAME_HEIGHT).unwrap_or(0) as u32,
                columns: (int(FRAME_COLUMNS).unwrap_or(0) + 1).min(MAX_COLUMNS) as u32,
                column_gap_emu: (int(FRAME_GAP)
                    .unwrap_or(0)
                    .saturating_sub(FRAME_GAP_BASE_EMU)
                    .div_ceil(2)) as u32,
            });
            pos += len;
        }
        out.push(frames);
    }
    Some(out)
}

/// Character formatting of one UTF-16 unit; `font` is an index into the FONT table.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CharFmt {
    bold: bool,
    italic: bool,
    size_pt: f32,
    font: usize,
    underline: bool,
    script: Script,
    caps: Caps,
    spacing: CharSpacing,
    /// Index into the `PL` colour list.
    color: Option<usize>,
    /// The unit is a `TOKN` page-number field (spec 4T.3).
    field: bool,
    /// 1 + the index (in reading order) of the data field the unit belongs to; 0 = none.
    data: u32,
}

impl Default for CharFmt {
    fn default() -> Self {
        CharFmt {
            bold: false,
            italic: false,
            size_pt: DEFAULT_SIZE_PT,
            font: 0,
            underline: false,
            script: Script::Normal,
            caps: Caps::None,
            spacing: CharSpacing::default(),
            color: None,
            field: false,
            data: 0,
        }
    }
}

struct Chunk {
    tag: [u8; 4],
    offset: usize,
    len: usize,
    /// Instance index among chunks of the same type (spec 3.2).
    instance: u16,
    /// Position of the directory entry, for error messages.
    entry_pos: usize,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    let s = b.get(o..o.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn directory(data: &[u8]) -> Result<Vec<Chunk>, PubError> {
    if data.get(..8) != Some(&MAGIC[..]) {
        return Err(PubError::format(
            0,
            "Quill stream does not start with `CHNKINK `",
        ));
    }
    let total = data
        .get(0x0C..0x0E)
        .map(|s| u16::from_le_bytes([s[0], s[1]]) as usize)
        .ok_or_else(|| PubError::format(0x0C, "Quill stream too short for a directory"))?;
    let mut chunks = Vec::new();
    let mut visited: Vec<usize> = Vec::new();
    let mut block = DIR_BLOCK;
    loop {
        if visited.contains(&block) {
            return Err(PubError::format(block, "directory block chain loops"));
        }
        visited.push(block);
        let hdr = block
            .checked_add(8)
            .and_then(|end| data.get(block..end))
            .ok_or_else(|| PubError::format(block, "directory block lies outside the stream"))?;
        let count = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
        let next = u32_at(hdr, 4).unwrap_or(NO_NEXT);
        for i in 0..count {
            let pos = block + 8 + i * ENTRY_LEN;
            let e = pos
                .checked_add(ENTRY_LEN)
                .and_then(|end| data.get(pos..end))
                .ok_or_else(|| PubError::format(pos, "directory entry lies outside the stream"))?;
            if u16::from_le_bytes([e[0], e[1]]) as usize != ENTRY_LEN {
                return Err(PubError::format(pos, "directory entry size is not 0x18"));
            }
            chunks.push(Chunk {
                tag: [e[2], e[3], e[4], e[5]],
                offset: u32_at(e, 16).unwrap_or(0) as usize,
                len: u32_at(e, 20).unwrap_or(0) as usize,
                instance: u16::from_le_bytes([e[6], e[7]]),
                entry_pos: pos,
            });
        }
        if next == NO_NEXT {
            break;
        }
        block = next as usize;
    }
    if chunks.len() != total {
        return Err(PubError::format(
            0x0C,
            format!(
                "directory holds {} entries but the header says {total}",
                chunks.len()
            ),
        ));
    }
    Ok(chunks)
}

fn chunk_bytes<'a>(data: &'a [u8], c: &Chunk) -> Result<&'a [u8], PubError> {
    c.offset
        .checked_add(c.len)
        .and_then(|end| data.get(c.offset..end))
        .ok_or_else(|| {
            PubError::format(
                c.entry_pos,
                format!(
                    "{} chunk lies outside the stream",
                    String::from_utf8_lossy(&c.tag)
                ),
            )
        })
}

fn units(bytes: &[u8]) -> Vec<u16> {
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs.iter().map(|c| u16::from_le_bytes(*c)).collect()
}

/// Parse the whole Quill stream. A missing `TEXT` chunk means no text (blank.pub).
pub fn read(data: &[u8]) -> Result<Quill, PubError> {
    let chunks = directory(data)?;
    let find = |tag: &[u8; 4]| chunks.iter().find(|c| &c.tag == tag);
    let all = |tag: &[u8; 4]| {
        let mut v: Vec<&Chunk> = chunks.iter().filter(|c| &c.tag == tag).collect();
        v.sort_by_key(|c| c.instance);
        v
    };
    let fonts = match find(b"FONT") {
        Some(c) => font_names(chunk_bytes(data, c)?, c).unwrap_or_default(),
        None => Vec::new(),
    };
    let palette = match find(b"PL  ") {
        Some(c) => palette(chunk_bytes(data, c)?),
        None => Vec::new(),
    };
    // The style sheet; a file without one has the formatting of a blank publication's Normal.
    let sheet_chunks = all(b"STSH");
    let (styles, sheet) = if sheet_chunks.len() >= 3 {
        let mut b: Vec<&[u8]> = Vec::new();
        for c in sheet_chunks.iter().take(3) {
            b.push(chunk_bytes(data, c)?);
        }
        read_styles(b[0], b[1], b[2], &fonts, &palette)
    } else {
        (Vec::new(), Vec::new())
    };
    let Some(text_chunk) = find(b"TEXT") else {
        return Ok(Quill {
            styles,
            ..Quill::default()
        });
    };
    let text = units(chunk_bytes(data, text_chunk)?);
    let normal = StyleFmt::default();
    let style_fmt = |k: u32| sheet.get(k as usize).unwrap_or(&normal);
    // Paragraph formatting first: it names each paragraph's style, which is the base of the
    // character formatting below.
    let mut aligns = vec![Alignment::Left; text.len()];
    let mut spacings = vec![ParaSpacing::default(); text.len()];
    let mut lists = vec![(None, ParaIndents::default()); text.len()];
    let mut tabs_at: Vec<Vec<crate::tabs::TabStop>> = vec![Vec::new(); text.len()];
    let mut drop_caps: Vec<Option<crate::dropcap::DropCap>> = vec![None; text.len()];
    let mut style_at = vec![0u32; text.len()];
    let mut next_run = text_chunk.offset;
    for c in all(b"FDPP") {
        for (from, to, record) in fdp_spans(data, c, text_chunk, text.len(), &mut next_run)? {
            let k = items::find_int(&record, PROP_STYLE)
                .map(|v| v as u32)
                .filter(|&k| (k as usize) < sheet.len())
                .unwrap_or(0);
            let sf = style_fmt(k);
            style_at[from..to].fill(k);
            aligns[from..to].fill(alignment_over(&record, sf.align));
            spacings[from..to].fill(spacing_over(&record, sf.spacing));
            lists[from..to].fill(list_and_indents_over(&record, &fonts, &(sf.list.clone(), sf.indents)));
            let tabs = crate::tabs::read_tabs(&record);
            if !tabs.is_empty() {
                tabs_at[from..to].fill(tabs);
            }
            if let Some(dc) = drop_cap_of(&record, &fonts, &palette) {
                drop_caps[from..to].fill(Some(dc));
            }
        }
    }
    let mut fmts: Vec<CharFmt> = style_at.iter().map(|&k| style_fmt(k).c).collect();
    // Every instance is one more page of runs; apply them in instance order (spec 3.1).
    // Runs continue across pages: each page starts where the previous one ended.
    let mut next_run = text_chunk.offset;
    for c in all(b"FDPC") {
        for (from, to, record) in fdp_spans(data, c, text_chunk, text.len(), &mut next_run)? {
            for i in from..to {
                fmts[i] = char_fmt_over(&record, style_fmt(style_at[i]).c);
            }
        }
    }
    let lengths = match find(b"STRS") {
        Some(c) => story_lengths(chunk_bytes(data, c)?, c, text.len())?,
        // UNCONFIRMED: with no STRS chunk the whole text is treated as one story.
        None => vec![text.len()],
    };
    // `TOKN` (spec 4T.3): one chunk per story that has fields, its instance the story's index
    // in `STRS`. A `PLC `: the field count n, two constants, then n + 1 cps counted from the
    // start of the story (a field per cp, then the story length). ~ A cp is a field only when
    // that unit is a literal `#`.
    let mut data_names: Vec<String> = Vec::new();
    {
        let mut starts = Vec::with_capacity(lengths.len());
        let mut at = 0;
        for l in &lengths {
            starts.push(at);
            at += l;
        }
        for c in all(b"TOKN") {
            let (Some(&start), Some(&len)) = (
                starts.get(usize::from(c.instance)),
                lengths.get(usize::from(c.instance)),
            ) else {
                continue;
            };
            let b = chunk_bytes(data, c)?;
            let n = u32_at(b, 0).unwrap_or(0) as usize;
            for i in 0..n.min(1 << 12) {
                let Some(cp) = u32_at(b, 12 + 4 * i).map(|v| v as usize) else {
                    break;
                };
                if cp < len && text.get(start + cp) == Some(&0x23) {
                    fmts[start + cp].field = true;
                } else if cp < len && text.get(start + cp) == Some(&0xAB) {
                    // A data field: `«name»` as real characters (research 2026-11-28 section 2).
                    let end = (start + cp..start + len).find(|&u| text[u] == 0xBB);
                    if let Some(end) = end {
                        let name = String::from_utf16_lossy(&text[start + cp + 1..end]);
                        data_names.push(name);
                        for f in &mut fmts[start + cp..=end] {
                            f.data = data_names.len() as u32;
                        }
                    }
                }
            }
        }
    }
    let mut stories = Vec::new();
    let mut start = 0;
    for &len in &lengths {
        // story_lengths guarantees start + len <= text.len().
        let end = start + len;
        stories.push(paragraphs(
            &text[start..end],
            &fmts[start..end],
            &aligns[start..end],
            &spacings[start..end],
            &lists[start..end],
            &tabs_at[start..end],
            &drop_caps[start..end],
            &style_at[start..end],
            &fonts,
            &palette,
            &data_names,
        ));
        start = end;
    }
    let frames = find(b"MCLD")
        .and_then(|c| mcld(chunk_bytes(data, c).ok()?))
        .unwrap_or_default();
    let mut cell_ends: Vec<Vec<u32>> = Vec::new();
    for c in all(b"TCD ") {
        let slot = usize::from(c.instance);
        if slot > 1 << 16 {
            continue;
        }
        if cell_ends.len() <= slot {
            cell_ends.resize(slot + 1, Vec::new());
        }
        if let Some(ends) = chunk_bytes(data, c).ok().and_then(tcd) {
            cell_ends[slot] = ends;
        }
    }
    let story_ids = find(b"SYID")
        .and_then(|c| {
            let b = chunk_bytes(data, c).ok()?;
            let n = u32_at(b, 4)? as usize;
            (b.len() >= 8 + 4 * n).then_some(())?;
            (0..n).map(|i| u32_at(b, 8 + 4 * i)).collect::<Option<Vec<u32>>>()
        })
        .unwrap_or_default();
    Ok(Quill {
        story_ids,
        text: String::from_utf16_lossy(&text),
        stories,
        frames,
        cell_ends,
        styles,
    })
}

/// What a style gives to the text of its paragraphs, in the reader's own terms.
#[derive(Clone)]
struct StyleFmt {
    c: CharFmt,
    align: Alignment,
    spacing: ParaSpacing,
    list: Option<ListInfo>,
    indents: ParaIndents,
}

impl Default for StyleFmt {
    /// A file with no style sheet: Publisher's Normal (10 pt, 6 pt after, 1.19 lines).
    fn default() -> Self {
        StyleFmt {
            c: CharFmt::default(),
            align: Alignment::Left,
            spacing: ParaSpacing::default(),
            list: None,
            indents: ParaIndents::default(),
        }
    }
}

/// The entries of an `STSH` chunk: its 20-byte header, a table of offsets (relative to byte
/// 20), then the entries back to back (spec 6.3.1).
fn stsh_entries(b: &[u8]) -> Vec<&[u8]> {
    const HEADER: usize = 20;
    let n = (u32_at(b, 4).unwrap_or(0) as usize).min(b.len() / 4);
    let starts: Vec<usize> = (0..n)
        .map_while(|i| u32_at(b, HEADER + 4 * i).map(|o| HEADER.saturating_add(o as usize)))
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let e = starts.get(i + 1).copied().unwrap_or(b.len()).min(b.len());
            b.get(s..e.max(s)).unwrap_or(&[])
        })
        .collect()
}

/// The item block at `at` of an `STSH` 1 entry (a `u16` word count, then the block) or an
/// `STSH` 2 entry (word count, base, next, then the block); empty when it does not decode.
fn stsh_block(entry: &[u8], at: usize) -> Vec<Item> {
    if entry.len() < at + 4 {
        return Vec::new();
    }
    items::decode_block(entry, at).unwrap_or_default()
}

/// Read the style sheet (research 2026-11-28 sections 1 and 2): names and identifiers from
/// `STSH` 0, the full formatting from `STSH` 1 (entry 2k characters, 2k+1 paragraph), base,
/// next and the override blocks from `STSH` 2.
fn read_styles(
    s0: &[u8],
    s1: &[u8],
    s2: &[u8],
    fonts: &[String],
    palette: &[Color],
) -> (Vec<StyleDef>, Vec<StyleFmt>) {
    let (e0, e1, e2) = (stsh_entries(s0), stsh_entries(s1), stsh_entries(s2));
    let count = e0.len();
    if count == 0 || e1.len() < 2 * count || e2.len() < 2 * count {
        return (Vec::new(), Vec::new());
    }
    let mut defs = Vec::with_capacity(count);
    let mut fmts = Vec::with_capacity(count);
    let char_default = CharFmt {
        size_pt: styles::STYLE_DEFAULT_SIZE_PT,
        ..CharFmt::default()
    };
    let spacing_default = ParaSpacing {
        space_before_pt: 0.0,
        space_after_pt: 0.0,
        line: LineSpacing::Multiple(1.19),
    };
    for k in 0..count {
        // STSH0: u16 name length in characters, the name, i32 id.
        let e = e0[k];
        let n = e.get(..2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let name_bytes = e.get(2..2 + 2 * n).unwrap_or(&[]);
        let id = e
            .get(2 + 2 * n..6 + 2 * n)
            .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let name = if n > 0 {
            utf16le(name_bytes)
        } else {
            styles::builtin_name(id).map_or_else(|| format!("Style {}", k + 1), str::to_owned)
        };
        let crec = stsh_block(e1[2 * k], 2);
        let prec = stsh_block(e1[2 * k + 1], 2);
        let mut c = char_fmt_over(&crec, char_default);
        // Colour index 0 is the automatic colour (black).
        if c.color == Some(0) {
            c.color = None;
        }
        let spacing = spacing_over(&prec, spacing_default);
        let (list, indents) = list_and_indents_over(&prec, fonts, &(None, ParaIndents::default()));
        let align = alignment_over(&prec, Alignment::Left);
        let own = |entry: &[u8]| -> Vec<u16> { stsh_block(entry, 10).iter().map(|i| i.id).collect() };
        let base = e2[2 * k]
            .get(2..6)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .filter(|&b| b >= 0 && (b as usize) < count && b as usize != k)
            .map(|b| b as usize);
        let next = e2[2 * k]
            .get(6..10)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .filter(|&b| b < count)
            .unwrap_or(k);
        defs.push(StyleDef {
            id,
            name,
            builtin: id < 0,
            base,
            next,
            font: fonts.get(c.font).cloned().unwrap_or_default(),
            size_pt: c.size_pt,
            bold: c.bold,
            italic: c.italic,
            underline: c.underline,
            color: c.color.and_then(|i| palette.get(i).copied()),
            align,
            spacing,
            indents,
            list: list.clone(),
            own_char: own(e2[2 * k]),
            own_para: own(e2[2 * k + 1]),
        });
        fmts.push(StyleFmt {
            c,
            align,
            spacing,
            list,
            indents,
        });
    }
    (defs, fmts)
}

/// `TCD ` (spec 4E): 12-byte header (`u32` cell count - 1, then two more), then one `u32`
/// per cell. `None` when the chunk is too short for its own count.
fn tcd(b: &[u8]) -> Option<Vec<u32>> {
    let n = (u32_at(b, 0)? as usize).checked_add(1)?;
    let end = n.checked_mul(4)?.checked_add(12)?;
    if end > b.len() {
        return None;
    }
    (0..n).map(|i| u32_at(b, 12 + 4 * i)).collect()
}

/// STRS (spec 3.4): `u32 count`, `u32` (8), `u32` (0xFF), then `count` u32 lengths in
/// UTF-16 units. Returns the lengths after checking they fit in the text.
fn story_lengths(b: &[u8], c: &Chunk, text_len: usize) -> Result<Vec<usize>, PubError> {
    let bad = |m: &str| PubError::format(c.entry_pos, format!("STRS: {m}"));
    let count = u32_at(b, 0).ok_or_else(|| bad("chunk too short"))? as usize;
    count
        .checked_mul(4)
        .and_then(|n| n.checked_add(12))
        .filter(|&n| n <= b.len())
        .ok_or_else(|| bad("story count does not fit in the chunk"))?;
    let mut out = Vec::with_capacity(count);
    let mut total = 0usize;
    for i in 0..count {
        let len = u32_at(b, 12 + 4 * i).ok_or_else(|| bad("truncated"))? as usize;
        total = total
            .checked_add(len)
            .filter(|&t| t <= text_len)
            .ok_or_else(|| bad("story lengths exceed the TEXT chunk"))?;
        out.push(len);
    }
    Ok(out)
}

/// FDPC/FDPP (spec 3.5, 3.6): consecutive 512-byte pages. Returns, for every run, the
/// UTF-16 unit range of TEXT it covers (clamped to the text) and its decoded property
/// record.
fn fdp_spans(
    data: &[u8],
    c: &Chunk,
    text_chunk: &Chunk,
    text_len: usize,
    run_start: &mut usize,
) -> Result<Vec<(usize, usize, Vec<Item>)>, PubError> {
    let bytes = chunk_bytes(data, c)?;
    let name = String::from_utf8_lossy(&c.tag).into_owned();
    if bytes.len() % FDP_PAGE_LEN != 0 {
        return Err(PubError::format(
            c.entry_pos,
            format!(
                "{name} chunk is {} bytes; it must be whole 512-byte pages",
                bytes.len()
            ),
        ));
    }
    let bad = |m: &str| PubError::format(c.offset, format!("{name}: {m}"));
    let mut out = Vec::new();
    for page in bytes.as_chunks::<FDP_PAGE_LEN>().0 {
        let n = u16::from_le_bytes([page[0], page[1]]) as usize;
        if FDP_RUNS_AT + 6 * n > FDP_PAGE_LEN {
            return Err(bad("run count does not fit in the page"));
        }
        let ends = FDP_RUNS_AT;
        let props = FDP_RUNS_AT + 4 * n;
        for i in 0..n {
            let end = u32_at(page, ends + 4 * i).ok_or_else(|| bad("truncated"))? as usize;
            let rec = u16::from_le_bytes([page[props + 2 * i], page[props + 2 * i + 1]]) as usize;
            if end < *run_start {
                return Err(bad("run ends are not increasing"));
            }
            let record = items::decode_block(page, rec)?;
            // Convert stream byte offsets to unit indexes within TEXT, clamped to it.
            let from = ((*run_start - text_chunk.offset) / 2).min(text_len);
            let to = ((end - text_chunk.offset) / 2).min(text_len);
            out.push((from, to, record));
            *run_start = end;
        }
    }
    Ok(out)
}

/// Item `id` of a record-valued item, e.g. the font record's sub-record or the colour
/// record's item 0.
fn inner_int(record: &[Item], id: u16, inner: u16) -> Option<u64> {
    match &items::find(record, id)?.value {
        Value::Record(v) => items::find_int(v, inner),
        _ => None,
    }
}

/// The drop cap of a paragraph record (spec 4W): exactly when item 0x208 is present with a
/// value of 1 or more. The font, flags and colour items without it are Publisher's leftovers
/// from clearing a drop cap and mean nothing.
fn drop_cap_of(record: &[Item], fonts: &[String], palette: &[Color]) -> Option<crate::dropcap::DropCap> {
    use crate::dropcap as d;
    let lines = items::find_int(record, d::PROP_LINES).filter(|&v| v >= 1)? as u32;
    let flag = |id| items::find(record, id).is_some_and(|it| it.class == 1);
    let color_index = inner_int(record, d::PROP_COLOR, d::COLOR_INDEX).unwrap_or(0) as usize;
    Some(d::DropCap {
        lines,
        raised: items::find_int(record, d::PROP_RAISED).unwrap_or(0) as u32,
        letters: items::find_int(record, d::PROP_LETTERS).map_or(1, |v| (v as u32).max(1)),
        font: items::find_int(record, d::PROP_FONT)
            .filter(|&i| i != 0)
            .and_then(|i| fonts.get(i as usize).cloned()),
        bold: flag(d::PROP_BOLD),
        italic: flag(d::PROP_ITALIC),
        color: if color_index == 0 { None } else { palette.get(color_index).copied() },
    })
}

/// The character formatting `record` gives to text whose formatting is otherwise `base`: an
/// item present replaces the base's value, an absent one keeps it.
fn char_fmt_over(record: &[Item], base: CharFmt) -> CharFmt {
    // Font: item 0x24 is a record of per-script sub-records; sub-record 0 (Latin) holds
    // item 0 = FONT table index. Absent = index 0 (spec 3.5).
    let font = match items::find(record, PROP_FONT).map(|i| &i.value) {
        Some(Value::Record(subs)) => match items::find(subs, 0).map(|i| &i.value) {
            Some(Value::Record(sub)) => items::find_int(sub, 0),
            Some(Value::Int(v)) => Some(*v),
            _ => None,
        },
        _ => None,
    };
    let flag = |id, was: bool| items::find(record, id).map_or(was, |it| it.class == 1);
    CharFmt {
        bold: flag(PROP_BOLD, base.bold),
        italic: flag(PROP_ITALIC, base.italic),
        size_pt: items::find_int(record, PROP_SIZE).map_or(base.size_pt, |emu| emu as f32 / EMU_PER_POINT),
        font: match items::find(record, PROP_FONT) {
            Some(_) => font.unwrap_or(0) as usize,
            None => base.font,
        },
        // UNCONFIRMED: underline = item 0x1E present with a non-zero value (one sample,
        // value 0x0401 for single underline).
        underline: items::find_int(record, PROP_UNDERLINE).map_or(base.underline, |v| v != 0),
        // Only the low byte counts: runs with an explicit size carry 0xE001 / 0xE002 (spec 4S.1).
        script: match items::find_int(record, PROP_SCRIPT).map(|v| v & 0xFF) {
            Some(1) => Script::Superscript,
            Some(2) => Script::Subscript,
            Some(_) => Script::Normal,
            None => base.script,
        },
        caps: if items::find(record, PROP_ALL_CAPS).is_some_and(|i| i.class == 1) {
            Caps::All
        } else if items::find(record, PROP_SMALL_CAPS).is_some_and(|i| i.class == 1) {
            Caps::Small
        } else if items::find(record, PROP_ALL_CAPS).is_some() || items::find(record, PROP_SMALL_CAPS).is_some() {
            Caps::None
        } else {
            base.caps
        },
        spacing: CharSpacing {
            tracking_pct: items::find_int(record, PROP_TRACKING)
                .map_or(base.spacing.tracking_pct, |v| v as f32 / 10.0),
            scaling_pct: items::find_int(record, PROP_SCALING)
                .map_or(base.spacing.scaling_pct, |v| v as f32 / 10.0),
            kerning_pt: items::find_int(record, PROP_KERNING)
                .map_or(base.spacing.kerning_pt, |v| {
                    (v as u32 as i32) as f32 / EMU_PER_POINT
                }),
            pair_kern_pt: items::find_int(record, PROP_PAIR_KERN)
                .map_or(base.spacing.pair_kern_pt, |v| v as f32 / EMU_PER_POINT),
        },
        color: inner_int(record, PROP_COLOR, 0x200).map_or(base.color, |v| Some(v as usize)),
        field: false,
        data: 0,
    }
}

/// Spec 3.6: absent = the style's (left for Normal), 1 = centre, 3 = right, 4 = justify.
/// A style stores left as 2 (research 2026-11-28); anything else maps to left.
fn alignment_over(record: &[Item], base: Alignment) -> Alignment {
    match items::find_int(record, PROP_ALIGNMENT) {
        None => base,
        Some(1) => Alignment::Center,
        Some(3) => Alignment::Right,
        Some(4) => Alignment::Justify,
        Some(_) => Alignment::Left,
    }
}

/// Spec 3.6: absent items take the style's values.
fn spacing_over(record: &[Item], base: ParaSpacing) -> ParaSpacing {
    let mut out = base;
    if let Some(v) = items::find_int(record, PROP_SPACE_BEFORE) {
        out.space_before_pt = v as f32 / EMU_PER_POINT;
    }
    if let Some(v) = items::find_int(record, PROP_SPACE_AFTER) {
        out.space_after_pt = v as f32 / EMU_PER_POINT;
    }
    if let Some(v) = items::find_int(record, PROP_LINE_SPACING) {
        let amount = (v >> 3) as f32;
        out.line = match v & 7 {
            RULE_MULTIPLE => LineSpacing::Multiple(amount / EMU_PER_LINE),
            RULE_EXACT => LineSpacing::Exactly(amount / EMU_PER_POINT),
            _ => LineSpacing::Unknown(v as u32),
        };
    }
    out
}

/// The list descriptor and indents of a paragraph record (spec 4R.1). The list exists
/// exactly when `0x257` does; leftover items (`0x202`, `0x206`, `0x258` after removing a
/// list) are ignored then.
fn list_and_indents_over(
    record: &[Item],
    fonts: &[String],
    base: &(Option<ListInfo>, ParaIndents),
) -> (Option<ListInfo>, ParaIndents) {
    let pt = |id| items::find_int(record, id).map(|v| v as u32 as f32 / EMU_PER_POINT);
    let indents = ParaIndents {
        left_pt: pt(PROP_LEFT_INDENT).unwrap_or(base.1.left_pt),
        first_line_pt: items::find_int(record, PROP_FIRST_INDENT)
            .map_or(base.1.first_line_pt, |v| v as u32 as i32 as f32 / EMU_PER_POINT),
        right_pt: pt(PROP_RIGHT_INDENT).unwrap_or(base.1.right_pt),
    };
    let list = match items::find(record, PROP_LIST).map(|i| &i.value) {
        Some(Value::Record(sub)) => {
            let kind = ListType::from_code(items::find_int(sub, LIST_TYPE).unwrap_or(0) as u32);
            let bullet = kind.is_bullet();
            Some(ListInfo {
                kind,
                bullet_char: items::find_int(sub, LIST_BULLET_CHAR).unwrap_or(0) as u32,
                bullet_font: if bullet {
                    items::find_int(record, PROP_BULLET_FONT)
                        .and_then(|i| fonts.get(i as usize).cloned())
                        .unwrap_or_default()
                } else {
                    String::new()
                },
                bullet_size_pt: if bullet { pt(PROP_BULLET_SIZE) } else { None },
                // Absent 0x258 = index 3 (plain) for numbering (spec 4R.3).
                separator: if bullet {
                    SEPARATOR_PLAIN
                } else {
                    items::find_int(record, PROP_LIST_SEPARATOR)
                        .map_or(SEPARATOR_PLAIN, |v| (v >> 16).min(255) as u8)
                },
                start: items::find_int(record, PROP_LIST_START).map_or(1, |v| v as u32),
                list_indent_pt: pt(PROP_LIST_INDENT).unwrap_or(DEFAULT_LIST_INDENT_PT),
            })
        }
        _ => base.0.clone(),
    };
    (list, indents)
}

/// PL (spec 3.8): `u32 count`, two more u32 (ignored), then `count` blocks in the
/// ordinary item encoding; item 1 (4 bytes) of each is the colour.
///
/// UNCONFIRMED: an entry without a decodable item 1 is read as black so later indexes
/// stay aligned; a block that does not decode ends the list (colours past it resolve to
/// `None`, i.e. the default).
fn palette(b: &[u8]) -> Vec<Color> {
    const HEADER: usize = 12;
    let count = u32_at(b, 0).unwrap_or(0) as usize;
    let mut out = Vec::new();
    let mut pos = HEADER;
    for _ in 0..count {
        let Some(len) = u32_at(b, pos).map(|l| l as usize).filter(|&l| l >= 4) else {
            break;
        };
        let Some(block) = b.get(..pos.saturating_add(len)) else {
            break;
        };
        let Ok(entry) = items::decode_block(block, pos) else {
            break;
        };
        out.push(
            items::find_int(&entry, 0x201).map_or(Color::Rgb(0, 0, 0), |v| Color::from_u32(v as u32)),
        );
        pos += len;
    }
    out
}

/// FONT (spec 3.7): the names, in table order.
fn font_names(b: &[u8], c: &Chunk) -> Result<Vec<String>, PubError> {
    let bad = |m: &str| PubError::format(c.offset, format!("FONT: {m}"));
    let n = u32_at(b, 4).ok_or_else(|| bad("chunk too short"))? as usize;
    n.checked_mul(4)
        .and_then(|x| x.checked_add(FONT_TABLE_ENTRIES_AT))
        .filter(|&x| x <= b.len())
        .ok_or_else(|| bad("font count does not fit in the chunk"))?;
    let mut names = Vec::with_capacity(n);
    for i in 0..n {
        let off = u32_at(b, FONT_TABLE_ENTRIES_AT + 4 * i).ok_or_else(|| bad("truncated"))?;
        let entry = (off as usize)
            .checked_add(FONT_TABLE_ENTRIES_AT)
            .ok_or_else(|| bad("entry offset overflow"))?;
        let chars = b
            .get(entry..entry.saturating_add(2))
            .map(|s| u16::from_le_bytes([s[0], s[1]]) as usize)
            .ok_or_else(|| bad("entry lies outside the chunk"))?;
        let name = b
            .get(entry + 2..entry + 2 + 2 * chars)
            .ok_or_else(|| bad("font name lies outside the chunk"))?;
        names.push(utf16le(name));
    }
    Ok(names)
}

/// Split a story into paragraphs at `\r` (kept in the paragraph) and each paragraph
/// into runs of identical formatting. A paragraph's alignment and spacing are those of its
/// first unit.
fn paragraphs(
    text: &[u16],
    fmts: &[CharFmt],
    aligns: &[Alignment],
    spacings: &[ParaSpacing],
    lists: &[(Option<ListInfo>, ParaIndents)],
    tabs_at: &[Vec<crate::tabs::TabStop>],
    drop_caps: &[Option<crate::dropcap::DropCap>],
    style_at: &[u32],
    fonts: &[String],
    palette: &[Color],
    data_names: &[String],
) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let end = text[start..]
            .iter()
            .position(|&u| u == 0x0D)
            .map_or(text.len(), |p| start + p + 1);
        let mut runs: Vec<TextRun> = Vec::new();
        let mut run_start = start;
        while run_start < end {
            let f = fmts[run_start];
            let mut run_end = run_start + 1;
            while run_end < end && fmts[run_end] == f {
                run_end += 1;
            }
            runs.push(TextRun {
                text: String::from_utf16_lossy(&text[run_start..run_end]),
                bold: f.bold,
                italic: f.italic,
                size_pt: f.size_pt,
                font: fonts.get(f.font).cloned().unwrap_or_default(),
                underline: f.underline,
                script: f.script,
                caps: f.caps,
                spacing: f.spacing,
                color: f.color.and_then(|i| palette.get(i).copied()),
                field: if f.field {
                    Some(Field::PageNumber)
                } else {
                    (f.data as usize)
                        .checked_sub(1)
                        .and_then(|i| data_names.get(i))
                        .map(|n| Field::Data(n.clone()))
                },
            });
            run_start = run_end;
        }
        out.push(Paragraph {
            runs,
            alignment: aligns[start],
            spacing: spacings[start],
            list: lists[start].0.clone(),
            indents: lists[start].1,
            tabs: tabs_at[start].clone(),
            drop_cap: drop_caps[start].clone(),
            style: style_at[start],
            continued: false,
        });
        start = end;
    }
    out
}

/// Decode UTF-16LE bytes (a trailing odd byte is ignored, bad units become U+FFFD).
pub fn utf16le(bytes: &[u8]) -> String {
    String::from_utf16_lossy(&units(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Streams;
    fn quill_stream(rel: &str) -> Option<Vec<u8>> {
        let bytes = std::fs::read(kernpage_samples::find(rel)?).ok()?;
        Some(Streams::from_cfb(&bytes).unwrap().quill)
    }

    #[kernpage_samples::test]
    fn single_block_directory_in_committed_sample() {
        let q = quill_stream("gen/linked.pub").unwrap();
        let dir = directory(&q).unwrap();
        assert_eq!(dir.len(), 15);
        assert!(dir.iter().any(|c| &c.tag == b"TEXT"));
        assert!(!read(&q).unwrap().stories.is_empty());
    }

    #[test]
    fn chained_directory_blocks_poi_newsletter() {
        let Some(q) = quill_stream("external/poi/SampleNewsletter.pub") else {
            eprintln!("SampleNewsletter.pub absent; skipping");
            return;
        };
        let dir = directory(&q).unwrap();
        assert_eq!(dir.len(), 46);
        let strs = dir.iter().find(|c| &c.tag == b"STRS").expect("STRS");
        let text = dir.iter().find(|c| &c.tag == b"TEXT").expect("TEXT");
        let lengths = story_lengths(chunk_bytes(&q, strs).unwrap(), strs, text.len / 2).unwrap();
        assert_eq!(lengths.len(), 44);
        assert_eq!(lengths.iter().sum::<usize>(), text.len / 2);
        assert_eq!(read(&q).unwrap().stories.len(), 44);
    }

    #[test]
    fn looping_or_inconsistent_directory_is_an_error() {
        let mut q = quill_stream("gen/linked.pub").unwrap();
        // Point the first block's next offset back at itself.
        q[0x1C..0x20].copy_from_slice(&0x18u32.to_le_bytes());
        assert!(directory(&q).is_err());
        // Next offset out of range.
        q[0x1C..0x20].copy_from_slice(&0x7FFF_FFF0u32.to_le_bytes());
        assert!(directory(&q).is_err());
        // Total disagreeing with the header count.
        let mut q = quill_stream("gen/linked.pub").unwrap();
        q[0x0C] = 99;
        assert!(directory(&q).is_err());
        // Entry count overrunning the stream.
        let mut q = quill_stream("gen/linked.pub").unwrap();
        q[0x1A] = 0xFF;
        q[0x1B] = 0xFF;
        assert!(directory(&q).is_err());
    }
}
