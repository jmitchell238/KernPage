//! Named text styles. A [`Style`] has an optional base style: a property it does not set
//! itself follows the base (live, so changing the base changes the style). Resolving the chain
//! gives a [`Resolved`] set of concrete values.
//!
//! The text itself keeps concrete values (a run has its size, a paragraph its alignment) so
//! drawing never needs the style sheet; a paragraph also records which style it is in
//! ([`Paragraph::style`]). When a style changes, every property of a paragraph that still
//! equals the old style value follows the style, and a property that differs is direct
//! formatting and stays (see [`follow_style`]).

use crate::model::*;
use crate::text::normalize_runs;
use pub_format as pf;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Identifies a style within a document. Stays the same when other styles are deleted.
pub type StyleId = u32;
/// The style every paragraph without a style is in; it cannot be deleted.
pub const NORMAL: StyleId = 0;
/// Longest style name (characters).
pub const MAX_NAME_CHARS: usize = pf::styles::MAX_NAME_CHARS;

/// One named style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub id: StyleId,
    pub name: String,
    /// The style whose values this one follows where it sets none of its own.
    #[serde(default)]
    pub base: Option<StyleId>,
    /// The style of the paragraph typed after a paragraph in this style.
    pub next: StyleId,
    /// One of the 36 styles every publication starts with (they can be changed or deleted
    /// like the others, except Normal).
    #[serde(default)]
    pub builtin: bool,
    // Character properties; `None` = follow the base.
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub size_pt: Option<f32>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub underline: Option<bool>,
    #[serde(default)]
    pub color: Option<Rgb>,
    // Paragraph properties.
    #[serde(default)]
    pub align: Option<Align>,
    #[serde(default)]
    pub before_pt: Option<f32>,
    #[serde(default)]
    pub after_pt: Option<f32>,
    #[serde(default)]
    pub line: Option<LineSpacing>,
    #[serde(default)]
    pub left_pt: Option<f32>,
    #[serde(default)]
    pub first_line_pt: Option<f32>,
    #[serde(default)]
    pub right_pt: Option<f32>,
    /// The bullets or numbering of the style (kept as read; the style dialogs do not edit it).
    #[serde(default)]
    pub list: Option<ListInfo>,
}

/// Every value of a style after following its base chain.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub font: String,
    pub size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Rgb,
    pub align: Align,
    pub spacing: ParaSpacing,
    pub indents: ParaIndents,
    pub list: Option<ListInfo>,
}

impl Resolved {
    /// What a style that sets nothing and has no base gives (research 2026-11-28: a style
    /// with no size item is 12 pt).
    pub fn defaults() -> Resolved {
        Resolved {
            font: DEFAULT_FONT.to_owned(),
            size_pt: pf::styles::STYLE_DEFAULT_SIZE_PT,
            bold: false,
            italic: false,
            underline: false,
            color: Rgb::BLACK,
            align: Align::Left,
            spacing: ParaSpacing {
                space_before_pt: 0.0,
                space_after_pt: 0.0,
                line: LineSpacing::Multiple(1.19),
            },
            indents: ParaIndents::default(),
            list: None,
        }
    }

    /// The formatting of paragraph `p` as it is now: its paragraph values and the values of
    /// its first run (what a new style made from the selection takes).
    pub fn of_paragraph(p: &Paragraph) -> Resolved {
        let r = p.base_run();
        Resolved {
            font: r.font,
            size_pt: r.size_pt,
            bold: r.bold,
            italic: r.italic,
            underline: r.underline,
            color: r.color,
            align: p.align,
            spacing: p.spacing,
            indents: p.indents,
            list: p.list.clone(),
        }
    }

    /// One line describing the formatting, as shown in the style dialogs.
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = vec![self.font.clone(), format!("{} pt", fmt_pt(self.size_pt))];
        for (on, word) in [(self.bold, "bold"), (self.italic, "italic"), (self.underline, "underline")] {
            if on {
                parts.push(word.to_owned());
            }
        }
        if self.color != Rgb::BLACK {
            parts.push(format!("colour #{:02X}{:02X}{:02X}", self.color.0, self.color.1, self.color.2));
        }
        parts.push(
            match self.align {
                Align::Left => "left aligned",
                Align::Center => "centred",
                Align::Right => "right aligned",
                Align::Justify => "justified",
            }
            .to_owned(),
        );
        if self.spacing.space_before_pt > 0.0 {
            parts.push(format!("{} pt before", fmt_pt(self.spacing.space_before_pt)));
        }
        if self.spacing.space_after_pt > 0.0 {
            parts.push(format!("{} pt after", fmt_pt(self.spacing.space_after_pt)));
        }
        parts.push(match self.spacing.line {
            LineSpacing::Multiple(m) => format!("line spacing {} lines", fmt_pt(round2(m))),
            LineSpacing::Exactly(p) => format!("line spacing exactly {} pt", fmt_pt(p)),
            LineSpacing::Unknown(_) => "line spacing as set".to_owned(),
        });
        let ind = self.indents;
        if ind.left_pt != 0.0 || ind.first_line_pt != 0.0 || ind.right_pt != 0.0 {
            parts.push(format!(
                "indents {} / {} / {} pt",
                fmt_pt(ind.left_pt),
                fmt_pt(ind.first_line_pt),
                fmt_pt(ind.right_pt)
            ));
        }
        if self.list.is_some() {
            parts.push("list".to_owned());
        }
        parts.join(", ")
    }
}

fn round2(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn fmt_pt(v: f32) -> String {
    let t = format!("{:.2}", v);
    t.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Style {
    /// A style that sets nothing and follows `base`.
    pub fn new(id: StyleId, name: &str, base: Option<StyleId>) -> Style {
        Style {
            id,
            name: name.to_owned(),
            base,
            next: id,
            builtin: false,
            font: None,
            size_pt: None,
            bold: None,
            italic: None,
            underline: None,
            color: None,
            align: None,
            before_pt: None,
            after_pt: None,
            line: None,
            left_pt: None,
            first_line_pt: None,
            right_pt: None,
            list: None,
        }
    }

    /// A style with every value its own (based on nothing).
    pub fn from_resolved(id: StyleId, name: &str, r: &Resolved) -> Style {
        let mut s = Style::new(id, name, None);
        s.set_formatting(None, r);
        s.list = r.list.clone();
        s
    }

    /// Make this style give exactly `want`. With a base, a value equal to the base's is left to
    /// follow the base; without one, every value is the style's own. The list is not touched.
    pub fn set_formatting(&mut self, base: Option<&Resolved>, want: &Resolved) {
        fn pick<T: PartialEq + Clone>(base: Option<&T>, want: &T) -> Option<T> {
            match base {
                Some(b) if b == want => None,
                _ => Some(want.clone()),
            }
        }
        self.font = pick(base.map(|b| &b.font), &want.font);
        self.size_pt = pick(base.map(|b| &b.size_pt), &want.size_pt);
        self.bold = pick(base.map(|b| &b.bold), &want.bold);
        self.italic = pick(base.map(|b| &b.italic), &want.italic);
        self.underline = pick(base.map(|b| &b.underline), &want.underline);
        self.color = pick(base.map(|b| &b.color), &want.color);
        self.align = pick(base.map(|b| &b.align), &want.align);
        self.before_pt = pick(base.map(|b| &b.spacing.space_before_pt), &want.spacing.space_before_pt);
        self.after_pt = pick(base.map(|b| &b.spacing.space_after_pt), &want.spacing.space_after_pt);
        self.line = pick(base.map(|b| &b.spacing.line), &want.spacing.line);
        self.left_pt = pick(base.map(|b| &b.indents.left_pt), &want.indents.left_pt);
        self.first_line_pt = pick(base.map(|b| &b.indents.first_line_pt), &want.indents.first_line_pt);
        self.right_pt = pick(base.map(|b| &b.indents.right_pt), &want.indents.right_pt);
    }
}

/// The style with `id`.
pub fn find(styles: &[Style], id: StyleId) -> Option<&Style> {
    styles.iter().find(|s| s.id == id)
}

/// The base chain of `id`, the style first. Stops at a missing style or a loop.
fn chain(styles: &[Style], id: StyleId) -> Vec<&Style> {
    let mut out: Vec<&Style> = Vec::new();
    let mut cur = Some(id);
    while let Some(c) = cur {
        let Some(s) = find(styles, c) else { break };
        if out.iter().any(|x| x.id == s.id) || out.len() >= 32 {
            break;
        }
        out.push(s);
        cur = s.base;
    }
    out
}

/// Every value of style `id` (an unknown id gives Normal; no Normal gives the defaults).
pub fn resolve(styles: &[Style], id: StyleId) -> Resolved {
    let mut c = chain(styles, id);
    if c.is_empty() {
        c = chain(styles, NORMAL);
    }
    let mut r = Resolved::defaults();
    for s in c.iter().rev() {
        if let Some(v) = &s.font {
            r.font = v.clone();
        }
        r.size_pt = s.size_pt.unwrap_or(r.size_pt);
        r.bold = s.bold.unwrap_or(r.bold);
        r.italic = s.italic.unwrap_or(r.italic);
        r.underline = s.underline.unwrap_or(r.underline);
        r.color = s.color.unwrap_or(r.color);
        r.align = s.align.unwrap_or(r.align);
        r.spacing.space_before_pt = s.before_pt.unwrap_or(r.spacing.space_before_pt);
        r.spacing.space_after_pt = s.after_pt.unwrap_or(r.spacing.space_after_pt);
        r.spacing.line = s.line.unwrap_or(r.spacing.line);
        r.indents.left_pt = s.left_pt.unwrap_or(r.indents.left_pt);
        r.indents.first_line_pt = s.first_line_pt.unwrap_or(r.indents.first_line_pt);
        r.indents.right_pt = s.right_pt.unwrap_or(r.indents.right_pt);
        if s.list.is_some() {
            r.list = s.list.clone();
        }
    }
    r
}

/// Whether making `base` the base of `id` would make the chain loop.
pub fn base_would_loop(styles: &[Style], id: StyleId, base: Option<StyleId>) -> bool {
    let mut cur = base;
    for _ in 0..64 {
        match cur {
            None => return false,
            Some(c) if c == id => return true,
            Some(c) => cur = find(styles, c).and_then(|s| s.base),
        }
    }
    true
}

/// Why a style command was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleError {
    NoSuchStyle(StyleId),
    EmptyName,
    NameTooLong,
    NameHasSemicolon,
    NameInUse(String),
    CannotDeleteNormal,
    /// A built-in style keeps its name; the file does not store it.
    CannotRenameBuiltin,
    BaseLoop,
    /// The selection has no paragraph in a style that could be updated.
    NothingSelected,
}

impl fmt::Display for StyleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StyleError::NoSuchStyle(_) => write!(f, "that style no longer exists"),
            StyleError::EmptyName => write!(f, "a style needs a name"),
            StyleError::NameTooLong => write!(f, "a style name can have at most {MAX_NAME_CHARS} characters"),
            StyleError::NameHasSemicolon => write!(f, "a style name cannot contain a semicolon"),
            StyleError::NameInUse(n) => write!(f, "there is already a style named \"{n}\""),
            StyleError::CannotDeleteNormal => write!(f, "the Normal style cannot be deleted"),
            StyleError::CannotRenameBuiltin => write!(f, "a built-in style cannot be renamed"),
            StyleError::BaseLoop => write!(f, "a style cannot be based on itself or on a style based on it"),
            StyleError::NothingSelected => write!(f, "select some text first"),
        }
    }
}

/// Check a style name (1 to 31 characters, no `;`, not used by another style compared without
/// regard to case) and return it trimmed. `except` is the style being renamed.
pub fn check_name(styles: &[Style], name: &str, except: Option<StyleId>) -> Result<String, StyleError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StyleError::EmptyName);
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(StyleError::NameTooLong);
    }
    if name.contains(';') {
        return Err(StyleError::NameHasSemicolon);
    }
    let lower = name.to_lowercase();
    if styles.iter().any(|s| Some(s.id) != except && s.name.to_lowercase() == lower) {
        return Err(StyleError::NameInUse(name.to_owned()));
    }
    Ok(name.to_owned())
}

/// The styles in the order the lists show them: Normal first, then the rest by name with
/// numbers in order (`Heading 2` before `Heading 10`), ignoring case.
pub fn display_order(styles: &[Style]) -> Vec<&Style> {
    fn key(name: &str) -> Vec<(u8, String, u64)> {
        let mut out = Vec::new();
        let mut chars = name.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_ascii_digit() {
                let mut n = 0u64;
                while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                    n = n.saturating_mul(10).saturating_add(u64::from(d));
                    chars.next();
                }
                out.push((0, String::new(), n));
            } else {
                let mut t = String::new();
                while let Some(&c) = chars.peek().filter(|c| !c.is_ascii_digit()) {
                    t.extend(c.to_lowercase());
                    chars.next();
                }
                out.push((1, t, 0));
            }
        }
        out
    }
    let mut v: Vec<&Style> = styles.iter().collect();
    v.sort_by(|a, b| (a.id != NORMAL).cmp(&(b.id != NORMAL)).then_with(|| key(&a.name).cmp(&key(&b.name))));
    v
}

/// The first id no style uses.
pub fn next_style_id(styles: &[Style]) -> StyleId {
    styles.iter().map(|s| s.id).max().map_or(1, |m| m + 1).max(1)
}

/// The 36 built-in styles every publication starts with.
pub fn default_styles() -> Vec<Style> {
    from_pub(&pf::styles::default_sheet(), None)
}

/// Whether `styles` is the unchanged default sheet (a `.kern` file then stores none).
pub fn is_default(styles: &[Style]) -> bool {
    styles == default_styles().as_slice()
}

/// The styles of a `.pub` file's style sheet. A style's id is its index in the sheet. An empty
/// sheet gives the defaults.
pub fn from_pub(defs: &[pf::StyleDef], scheme: Option<&pf::ColorScheme>) -> Vec<Style> {
    if defs.is_empty() {
        return default_styles();
    }
    use pf::styles::*;
    defs.iter()
        .enumerate()
        .map(|(k, d)| {
            let c = |id: u16| d.base.is_none() || d.own_char.contains(&id);
            let p = |id: u16| d.base.is_none() || d.own_para.contains(&id);
            let mut s = Style::new(k as StyleId, &d.name, d.base.map(|b| b as StyleId));
            s.next = d.next as StyleId;
            s.builtin = d.builtin;
            s.font = c(OWN_FONT).then(|| if d.font.is_empty() { DEFAULT_FONT.to_owned() } else { d.font.clone() });
            s.size_pt = c(OWN_SIZE).then_some(d.size_pt);
            s.bold = c(OWN_BOLD).then_some(d.bold);
            s.italic = c(OWN_ITALIC).then_some(d.italic);
            s.underline = c(OWN_UNDERLINE).then_some(d.underline);
            s.color = c(OWN_COLOR).then(|| match d.color {
                Some(col) => {
                    let [r, g, b] = col.to_rgb(scheme);
                    Rgb(r, g, b)
                }
                None => Rgb::BLACK,
            });
            let align = match d.align {
                pf::Alignment::Left => Align::Left,
                pf::Alignment::Center => Align::Center,
                pf::Alignment::Right => Align::Right,
                pf::Alignment::Justify => Align::Justify,
            };
            s.align = p(OWN_ALIGN).then_some(align);
            s.before_pt = p(OWN_BEFORE).then_some(d.spacing.space_before_pt);
            s.after_pt = p(OWN_AFTER).then_some(d.spacing.space_after_pt);
            s.line = p(OWN_LINE).then_some(d.spacing.line);
            s.left_pt = p(OWN_LEFT).then_some(d.indents.left_pt);
            s.first_line_pt = p(OWN_FIRST).then_some(d.indents.first_line_pt);
            s.right_pt = p(OWN_RIGHT).then_some(d.indents.right_pt);
            s.list = d.list.clone();
            s
        })
        .collect()
}

/// Run formatting that follows a style change: each property equal to the old style's value
/// takes the new one.
fn follow_run(r: &mut Run, old: &Resolved, new: &Resolved) {
    if r.font == old.font {
        r.font = new.font.clone();
    }
    if r.size_pt == old.size_pt {
        r.size_pt = new.size_pt;
    }
    if r.bold == old.bold {
        r.bold = new.bold;
    }
    if r.italic == old.italic {
        r.italic = new.italic;
    }
    if r.underline == old.underline {
        r.underline = new.underline;
    }
    if r.color == old.color {
        r.color = new.color;
    }
}

/// A paragraph in a style whose values changed from `old` to `new`: what still equals the old
/// value follows; what differs is direct formatting and stays. Returns whether it changed.
pub fn follow_style(p: &mut Paragraph, old: &Resolved, new: &Resolved) -> bool {
    let before = p.clone();
    for r in &mut p.runs {
        follow_run(r, old, new);
    }
    p.runs = normalize_runs(&p.runs);
    if p.align == old.align {
        p.align = new.align;
    }
    if p.spacing.space_before_pt == old.spacing.space_before_pt {
        p.spacing.space_before_pt = new.spacing.space_before_pt;
    }
    if p.spacing.space_after_pt == old.spacing.space_after_pt {
        p.spacing.space_after_pt = new.spacing.space_after_pt;
    }
    if p.spacing.line == old.spacing.line {
        p.spacing.line = new.spacing.line;
    }
    if p.indents.left_pt == old.indents.left_pt {
        p.indents.left_pt = new.indents.left_pt;
    }
    if p.indents.first_line_pt == old.indents.first_line_pt {
        p.indents.first_line_pt = new.indents.first_line_pt;
    }
    if p.indents.right_pt == old.indents.right_pt {
        p.indents.right_pt = new.indents.right_pt;
    }
    if p.list == old.list {
        p.list = new.list.clone();
    }
    *p != before
}

/// Put paragraph `p` in style `id` as Applying a style does: its paragraph formatting becomes
/// the style's (direct paragraph formatting goes), and so does each character property that
/// is the same along the whole paragraph or that still equals the old style's value; a value
/// that only part of the paragraph has stays (a bold word stays bold). `old` is the
/// formatting of the style the paragraph was in. Returns whether anything changed.
pub fn apply_style(p: &mut Paragraph, id: StyleId, old: &Resolved, new: &Resolved) -> bool {
    let before = p.clone();
    p.style = id;
    p.align = new.align;
    p.spacing = new.spacing;
    p.indents = new.indents;
    p.list = new.list.clone();
    macro_rules! prop {
        ($field:ident) => {{
            let first = p.runs.first().map(|r| r.$field.clone());
            let uniform = p.runs.iter().all(|r| Some(&r.$field) == first.as_ref());
            for r in &mut p.runs {
                if uniform || r.$field == old.$field {
                    r.$field = new.$field.clone();
                }
            }
        }};
    }
    prop!(font);
    prop!(size_pt);
    prop!(bold);
    prop!(italic);
    prop!(underline);
    prop!(color);
    p.runs = normalize_runs(&p.runs);
    *p != before
}

/// The index of the first paragraph that the selection `range` touches.
pub fn first_touched(paragraphs: &[Paragraph], range: &std::ops::Range<usize>) -> Option<usize> {
    let spans = crate::text::para_spans(paragraphs);
    spans.iter().position(|&(ps, pe)| crate::text::touches(range, ps, pe))
}

/// The style shared by every paragraph that `range` touches; `None` where they differ (or
/// when none is touched).
pub fn selection_style(paragraphs: &[Paragraph], range: std::ops::Range<usize>) -> Option<StyleId> {
    let spans = crate::text::para_spans(paragraphs);
    let mut found: Option<StyleId> = None;
    for (p, &(ps, pe)) in paragraphs.iter().zip(&spans) {
        if !crate::text::touches(&range, ps, pe) {
            continue;
        }
        match found {
            None => found = Some(p.style),
            Some(f) if f != p.style => return None,
            _ => {}
        }
    }
    found
}

/// Put every paragraph that `range` touches in style `id` (see [`apply_style`]). Returns
/// whether anything changed.
pub fn apply_range(
    paragraphs: &mut [Paragraph],
    range: std::ops::Range<usize>,
    styles: &[Style],
    id: StyleId,
) -> bool {
    let spans = crate::text::para_spans(paragraphs);
    let new = resolve(styles, id);
    let mut any = false;
    for (p, &(ps, pe)) in paragraphs.iter_mut().zip(&spans) {
        if crate::text::touches(&range, ps, pe) {
            let old = resolve(styles, p.style);
            any |= apply_style(p, id, &old, &new);
        }
    }
    any
}

/// The style sheet after a style was deleted: the style goes; styles based on it are based
/// on its base (Normal when it had none) and keep their look; styles that came next after it
/// come next after Normal.
pub fn without_style(styles: &[Style], id: StyleId) -> Vec<Style> {
    let gone = find(styles, id).cloned();
    let mut out: Vec<Style> = styles.iter().filter(|s| s.id != id).cloned().collect();
    let Some(gone) = gone else { return out };
    let new_base = gone.base.filter(|b| out.iter().any(|s| s.id == *b)).unwrap_or(NORMAL);
    for i in 0..out.len() {
        if out[i].next == id {
            out[i].next = NORMAL;
        }
        if out[i].base == Some(id) {
            let before = resolve(styles, out[i].id);
            out[i].base = Some(new_base);
            let base_res = resolve(&out, new_base);
            let mut s = out[i].clone();
            s.set_formatting(Some(&base_res), &before);
            if s.list.is_none() && before.list != base_res.list {
                s.list = before.list.clone();
            }
            out[i] = s;
        }
    }
    out
}

/// Every paragraph of the document: text boxes and table cells of the pages and masters, and
/// the whole text of each linked story.
pub fn paragraphs_of(doc: &Document) -> impl Iterator<Item = &Paragraph> {
    let shapes = doc
        .pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .chain(doc.masters.iter().flat_map(|m| m.all_shapes()));
    let in_shapes = shapes.flat_map(|s| -> Vec<&Paragraph> {
        match &s.kind {
            ShapeKind::TextBox { paragraphs } => paragraphs.iter().collect(),
            ShapeKind::Table { cells, .. } => cells.iter().flat_map(|c| c.paragraphs.iter()).collect(),
            _ => Vec::new(),
        }
    });
    in_shapes.chain(doc.stories.iter().flat_map(|s| s.paragraphs.iter()))
}

/// The style of every paragraph, keyed by the object that holds it (a shape, a table cell or
/// a story), for telling whether a style was applied since the document was opened.
pub fn style_refs(doc: &Document) -> std::collections::BTreeMap<(u8, u64, usize), Vec<StyleId>> {
    let mut out = std::collections::BTreeMap::new();
    let shapes = doc
        .pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .chain(doc.masters.iter().flat_map(|m| m.all_shapes()));
    for s in shapes {
        match &s.kind {
            ShapeKind::TextBox { paragraphs } => {
                out.insert((0, s.id, 0), paragraphs.iter().map(|p| p.style).collect());
            }
            ShapeKind::Table { cells, .. } => {
                for (i, c) in cells.iter().enumerate() {
                    out.insert((1, s.id, i), c.paragraphs.iter().map(|p| p.style).collect());
                }
            }
            _ => {}
        }
    }
    for s in &doc.stories {
        out.insert((2, s.id, 0), s.paragraphs.iter().map(|p| p.style).collect());
    }
    out
}

/// Make the styles of a document read from a file usable: there is a Normal style, no style
/// is its own base or loops, names are valid, bases and next styles exist, and every
/// paragraph is in a style that exists.
pub fn repair(doc: &mut Document) {
    if find(&doc.styles, NORMAL).is_none() {
        let normal = default_styles().remove(0);
        doc.styles.insert(0, normal);
    }
    let ids: Vec<StyleId> = doc.styles.iter().map(|s| s.id).collect();
    for i in 0..doc.styles.len() {
        if doc.styles[..i].iter().any(|s| s.id == doc.styles[i].id) {
            // A repeated id: the later style is dropped below.
            doc.styles[i].name.clear();
        }
    }
    doc.styles.retain(|s| !s.name.is_empty() || s.id == NORMAL);
    for i in 0..doc.styles.len() {
        let s = &doc.styles[i];
        let bad_base = s.base.is_some_and(|b| !ids.contains(&b) || b == s.id || s.id == NORMAL);
        let next_ok = ids.contains(&s.next);
        let id = s.id;
        doc.styles[i].next = if next_ok { doc.styles[i].next } else { id };
        if bad_base {
            doc.styles[i].base = None;
        }
    }
    for i in 0..doc.styles.len() {
        let (id, base) = (doc.styles[i].id, doc.styles[i].base);
        if base.is_some() && base_would_loop(&doc.styles, id, base) {
            doc.styles[i].base = None;
        }
    }
    let ids: Vec<StyleId> = doc.styles.iter().map(|s| s.id).collect();
    let fix = |p: &mut Paragraph| {
        if !ids.contains(&p.style) {
            p.style = NORMAL;
        }
    };
    for s in doc.pages.iter_mut().flat_map(|p| p.shapes.iter_mut()) {
        fix_shape(s, &fix);
    }
    for s in doc.masters.iter_mut().flat_map(|m| m.left_shapes.iter_mut().chain(m.shapes.iter_mut())) {
        fix_shape(s, &fix);
    }
    for p in doc.stories.iter_mut().flat_map(|s| s.paragraphs.iter_mut()) {
        fix(p);
    }
}

fn fix_shape(s: &mut Shape, fix: &impl Fn(&mut Paragraph)) {
    match &mut s.kind {
        ShapeKind::TextBox { paragraphs } => paragraphs.iter_mut().for_each(fix),
        ShapeKind::Table { cells, .. } => cells.iter_mut().flat_map(|c| c.paragraphs.iter_mut()).for_each(fix),
        _ => {}
    }
}

/// Whether the document needs the styles of a `.kern` file: its style sheet is not the
/// default or some paragraph is in a style other than Normal.
pub fn document_uses_styles(doc: &Document) -> bool {
    !is_default(&doc.styles) || paragraphs_of(doc).any(|p| p.style != NORMAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sheet_has_the_builtins() {
        let s = default_styles();
        assert_eq!(s.len(), 36);
        assert_eq!(s[0].name, "Normal");
        assert_eq!(s[0].id, NORMAL);
        let h1 = s.iter().find(|x| x.name == "Heading 1").unwrap();
        let r = resolve(&s, h1.id);
        assert_eq!((r.font.as_str(), r.size_pt), ("Cambria", 18.0));
        assert!(is_default(&s));
    }

    #[test]
    fn child_follows_its_base_until_it_overrides() {
        let mut s = default_styles();
        let a = next_style_id(&s);
        let mut base = Style::new(a, "Base", Some(NORMAL));
        base.size_pt = Some(14.0);
        s.push(base);
        let mut child = Style::new(a + 1, "Child", Some(a));
        child.bold = Some(true);
        s.push(child);
        let r = resolve(&s, a + 1);
        assert_eq!((r.size_pt, r.bold), (14.0, true));
        // The base changes: the child follows (it has no size of its own).
        s.iter_mut().find(|x| x.id == a).unwrap().size_pt = Some(20.0);
        assert_eq!(resolve(&s, a + 1).size_pt, 20.0);
        // A child with its own size keeps it.
        s.iter_mut().find(|x| x.id == a + 1).unwrap().size_pt = Some(9.0);
        s.iter_mut().find(|x| x.id == a).unwrap().size_pt = Some(30.0);
        assert_eq!(resolve(&s, a + 1).size_pt, 9.0);
    }

    #[test]
    fn names_are_checked() {
        let s = default_styles();
        assert_eq!(check_name(&s, "  ", None), Err(StyleError::EmptyName));
        assert_eq!(check_name(&s, &"x".repeat(32), None), Err(StyleError::NameTooLong));
        assert!(check_name(&s, &"x".repeat(31), None).is_ok());
        assert_eq!(check_name(&s, "a;b", None), Err(StyleError::NameHasSemicolon));
        assert_eq!(check_name(&s, "NORMAL", None), Err(StyleError::NameInUse("NORMAL".into())));
        assert!(check_name(&s, "normal", Some(NORMAL)).is_ok());
    }

    #[test]
    fn lists_show_normal_first_then_names_with_numbers_in_order() {
        let mut s = default_styles();
        let a = next_style_id(&s);
        s.push(Style::new(a, "aardvark", None));
        let names: Vec<&str> = display_order(&s).iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names[0], "Normal");
        assert_eq!(names[1], "aardvark");
        let pos = |n: &str| names.iter().position(|x| *x == n).unwrap();
        assert!(pos("Accent Text 2") < pos("Accent Text 10"));
        assert!(pos("aardvark") < pos("Accent Text"));
        assert!(pos("Heading 1") < pos("Heading 2"));
    }

    #[test]
    fn loops_are_found() {
        let mut s = default_styles();
        let a = next_style_id(&s);
        s.push(Style::new(a, "A", Some(NORMAL)));
        s.push(Style::new(a + 1, "B", Some(a)));
        assert!(base_would_loop(&s, a, Some(a + 1)));
        assert!(base_would_loop(&s, a, Some(a)));
        assert!(!base_would_loop(&s, a + 1, Some(NORMAL)));
    }
}
