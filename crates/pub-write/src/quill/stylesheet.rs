//! Named text styles (spec 6.3.2, research 2026-11-28): rewriting the three `STSH` chunks
//! (names, full values, base / next / override blocks), renumbering the paragraphs' style item
//! `0x219` after styles were added or deleted, and setting a paragraph's style.

use super::*;
use crate::{LineRule, ParaAlign, ParaStyleSpan, StyleLook, StyleOut};

/// Paragraph property: the index of the paragraph's named style (class 3, u16).
pub(super) const ITEM_STYLE: u16 = 0x219;
const STSH_HEADER: usize = 20;
/// Writing-system sub-records of the font map that Publisher points at the chosen font.
const FONT_MAP_SUBS: [u8; 8] = FONT_SUBRECORDS;

/// One property of a style that [`set_style_sheet`] writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prop {
    Size,
    Font,
    Bold,
    Italic,
    Underline,
    Color,
    Align,
    Before,
    After,
    Line,
    Left,
    First,
    Right,
}

const CHAR_PROPS: [Prop; 6] = [
    Prop::Size,
    Prop::Font,
    Prop::Bold,
    Prop::Italic,
    Prop::Underline,
    Prop::Color,
];
const PARA_PROPS: [Prop; 7] = [
    Prop::Align,
    Prop::Before,
    Prop::After,
    Prop::Line,
    Prop::Left,
    Prop::First,
    Prop::Right,
];

impl Prop {
    fn id(self) -> u16 {
        use pub_format::styles::*;
        match self {
            Prop::Size => OWN_SIZE,
            Prop::Font => OWN_FONT,
            Prop::Bold => OWN_BOLD,
            Prop::Italic => OWN_ITALIC,
            Prop::Underline => OWN_UNDERLINE,
            Prop::Color => OWN_COLOR,
            Prop::Align => OWN_ALIGN,
            Prop::Before => OWN_BEFORE,
            Prop::After => OWN_AFTER,
            Prop::Line => OWN_LINE,
            Prop::Left => OWN_LEFT,
            Prop::First => OWN_FIRST,
            Prop::Right => OWN_RIGHT,
        }
    }

    /// Whether `cur` and `want` give the same value of this property.
    fn same(self, cur: &StyleLook, want: &StyleLook) -> bool {
        let pt = |a: f32, b: f32| (a - b).abs() < 0.005;
        match self {
            Prop::Size => pt(cur.size_pt, want.size_pt),
            Prop::Font => cur.font.eq_ignore_ascii_case(&want.font),
            Prop::Bold => cur.bold == want.bold,
            Prop::Italic => cur.italic == want.italic,
            Prop::Underline => cur.underline == want.underline,
            Prop::Color => cur.color == want.color,
            Prop::Align => cur.align == want.align,
            Prop::Before => pt(cur.before_pt, want.before_pt),
            Prop::After => pt(cur.after_pt, want.after_pt),
            Prop::Line => match (cur.line, want.line) {
                (Some(a), Some(b)) => packed_line(a) == packed_line(b),
                // A line spacing the model does not know is left as the file has it.
                _ => true,
            },
            Prop::Left => pt(cur.left_pt, want.left_pt),
            Prop::First => pt(cur.first_pt, want.first_pt),
            Prop::Right => pt(cur.right_pt, want.right_pt),
        }
    }
}

fn packed_line(l: LineRule) -> u64 {
    match l {
        LineRule::Multiple(m) => (((f64::from(m) * EMU_LINE).round() as u64) << 3) | 2,
        LineRule::Exactly(pt) => (((f64::from(pt) * EMU_PT).round() as u64) << 3) | 1,
    }
}

/// The FONT and PL tables, which a style may add to.
struct Tables {
    font_bytes: Vec<u8>,
    names: Vec<String>,
    font_changed: bool,
    pl_bytes: Vec<u8>,
    pl_changed: bool,
}

impl Tables {
    fn font_index(&mut self, name: &str) -> Result<usize> {
        if let Some(i) = self.names.iter().position(|n| n.eq_ignore_ascii_case(name)) {
            return Ok(i);
        }
        self.font_bytes = font_table_with(&self.font_bytes, name)?;
        self.names.push(name.to_owned());
        self.font_changed = true;
        Ok(self.names.len() - 1)
    }

    /// The PL index of the literal colour `c`; black is the automatic colour, index 0.
    fn color_index(&mut self, c: [u8; 3]) -> Result<usize> {
        if c == [0, 0, 0] {
            return Ok(0);
        }
        let want4 = [c[0], c[1], c[2], 0];
        if self.pl_bytes.is_empty() {
            return Err(bad("no PL chunk to add a colour to"));
        }
        let entries = pl_entries(&self.pl_bytes)?;
        let stored = |i: usize| match entries.get(i) {
            Some(Some(e)) if e[3] == 0 || e[3] == 8 => Some(*e),
            _ => None,
        };
        if let Some(i) = (0..entries.len()).find(|&i| stored(i) == Some(want4)) {
            return Ok(i);
        }
        self.pl_bytes.extend_from_slice(&pl_entry(want4));
        let n = u32_at(&self.pl_bytes, 0)? + 1;
        put_u32(&mut self.pl_bytes, 0, n);
        self.pl_changed = true;
        Ok(entries.len())
    }
}

/// The font map item with the writing systems of [`FONT_MAP_SUBS`] pointing at `index`; the
/// other sub-records (scripts the style does not set) are kept.
fn font_map_with(old: Option<&RawItem>, index: usize) -> Result<Vec<u8>> {
    let idx = (index as u16).to_le_bytes();
    let sub = |id: u8| vec![id, 0x88, 8, 0, 0, 0, 0, 0x18, idx[0], idx[1]];
    let Some(old) = old else {
        return Ok(font_item(index));
    };
    // `24 8a len(4)` then the sub-records.
    let mut subs: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut pos = 6;
    while pos < old.bytes.len() {
        let size = item_size(&old.bytes[pos..])?;
        let id = pub_format::items::split_header(old.bytes[pos], old.bytes[pos + 1]).0;
        let mut b = old.bytes[pos..pos + size].to_vec();
        if FONT_MAP_SUBS.iter().any(|&s| u16::from(s) == id) && b.len() == 10 {
            b[8..10].copy_from_slice(&idx);
        }
        subs.push((id as u8, b));
        pos += size;
    }
    if !subs.iter().any(|(id, _)| *id == 0) {
        subs.insert(0, (0, sub(0)));
    }
    let mut out = ih(ITEM_FONT, 0x8A).to_vec();
    let body: usize = subs.iter().map(|(_, b)| b.len()).sum();
    out.extend_from_slice(&((4 + body) as u32).to_le_bytes());
    for (_, b) in subs {
        out.extend_from_slice(&b);
    }
    Ok(out)
}

/// The item that gives `prop` the value in `want`. `None` = the property is simply absent
/// (a style's entry leaves a false flag and a left alignment out); `explicit` writes those
/// values too, as an override block does.
fn prop_item(
    prop: Prop,
    want: &StyleLook,
    tables: &mut Tables,
    old: Option<&RawItem>,
    explicit: bool,
) -> Result<Option<Vec<u8>>> {
    let emu = |pt: f32| (f64::from(pt) * EMU_PT).round() as i64;
    let flag = |id: u16, on: bool| {
        if on {
            Some(ih(id, 0x0A).to_vec())
        } else if explicit {
            Some(ih(id, 0x00).to_vec())
        } else {
            None
        }
    };
    Ok(match prop {
        Prop::Bold => flag(ITEM_BOLD, want.bold),
        Prop::Italic => flag(ITEM_ITALIC, want.italic),
        Prop::Underline => {
            if want.underline {
                // A style stores single underline as -4095 (research 2026-11-28).
                Some([&ih(ITEM_UNDERLINE, 0x12)[..], &[0x01, 0xF0][..]].concat())
            } else if explicit {
                Some([&ih(ITEM_UNDERLINE, 0x12)[..], &[0, 0][..]].concat())
            } else {
                None
            }
        }
        Prop::Size => Some(emu_item(ITEM_SIZE, emu(want.size_pt).max(0) as u64)),
        Prop::Font => {
            let i = tables.font_index(&want.font)?;
            Some(font_map_with(old, i)?)
        }
        Prop::Color => Some(color_item(tables.color_index(want.color)?)),
        Prop::Align => {
            let v: u8 = match want.align {
                ParaAlign::Left => 2,
                ParaAlign::Center => 1,
                ParaAlign::Right => 3,
                ParaAlign::Justify => 4,
            };
            if want.align == ParaAlign::Left && !explicit {
                None
            } else {
                Some([&ih(ITEM_ALIGN, 0x12)[..], &[v, 0][..]].concat())
            }
        }
        Prop::Before => Some(emu_item(ITEM_SPACE_BEFORE, emu(want.before_pt).max(0) as u64)),
        Prop::After => Some(emu_item(ITEM_SPACE_AFTER, emu(want.after_pt).max(0) as u64)),
        Prop::Line => want.line.map(|l| emu_item(ITEM_LINE, packed_line(l))),
        Prop::Left => Some(emu_item(ITEM_LEFT, emu(want.left_pt).max(0) as u64)),
        Prop::First => Some(signed_emu_item(ITEM_FIRST, emu(want.first_pt))),
        Prop::Right => Some(emu_item(ITEM_RIGHT, emu(want.right_pt).max(0) as u64)),
    })
}

/// Make the items of a style entry give `want` where `cur` (what the entry gives now)
/// differs; every other item stays byte for byte.
fn edit_entry(
    items: &mut Vec<RawItem>,
    props: &[Prop],
    cur: &StyleLook,
    want: &StyleLook,
    tables: &mut Tables,
) -> Result<()> {
    for &p in props {
        if p.same(cur, want) {
            continue;
        }
        let old = items.iter().find(|i| i.id == p.id()).map(|i| RawItem {
            id: i.id,
            bytes: i.bytes.clone(),
        });
        match prop_item(p, want, tables, old.as_ref(), false)? {
            Some(b) => put_item(items, p.id(), b),
            None => drop_item(items, p.id()),
        }
        if p == Prop::Color {
            // A style repeats the colour's list index in item 0x258 (research 2026-11-28).
            let idx = tables.color_index(want.color)?;
            set_color_mirror(items, idx);
        }
    }
    Ok(())
}

/// The colour record `0x258` of a style entry holds the colour's list index again, as its
/// sub-item `0x201`; set it.
fn set_color_mirror(items: &mut [RawItem], index: usize) {
    let Some(it) = items.iter_mut().find(|i| i.id == 0x258) else {
        return;
    };
    let mut pos = 6;
    while pos + 2 <= it.bytes.len() {
        let Ok(size) = item_size(&it.bytes[pos..]) else {
            return;
        };
        let id = pub_format::items::split_header(it.bytes[pos], it.bytes[pos + 1]).0;
        if id == 0x201 && size == 6 {
            it.bytes[pos + 2..pos + 6].copy_from_slice(&(index as u32).to_le_bytes());
            return;
        }
        pos += size;
    }
}

/// The entries of an `STSH` chunk (spec 6.3.1): 20-byte header, `count` offsets relative to
/// byte 20, the entries back to back.
fn entries(b: &[u8]) -> Result<Vec<&[u8]>> {
    let n = u32_at(b, 4)? as usize;
    if STSH_HEADER + 4 * n > b.len() {
        return Err(bad("STSH chunk too short for its offset table"));
    }
    let starts: Vec<usize> = (0..n)
        .map(|i| u32_at(b, STSH_HEADER + 4 * i).map(|o| STSH_HEADER + o as usize))
        .collect::<Result<_>>()?;
    let mut out = Vec::with_capacity(n);
    for (i, &s) in starts.iter().enumerate() {
        let e = starts.get(i + 1).copied().unwrap_or(b.len());
        out.push(
            b.get(s..e)
                .filter(|_| s <= e)
                .ok_or_else(|| bad("STSH entry runs past the chunk"))?,
        );
    }
    Ok(out)
}

/// An `STSH` chunk rebuilt from `entries`, with the header of `old`.
fn build_chunk(old: &[u8], entries: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut out = old
        .get(..STSH_HEADER)
        .ok_or_else(|| bad("STSH chunk shorter than its header"))?
        .to_vec();
    let n = entries.len();
    put_u32(&mut out, 4, n as u32);
    let mut at = 4 * n;
    let mut table = Vec::with_capacity(4 * n);
    for e in entries {
        table.extend_from_slice(&(at as u32).to_le_bytes());
        at += e.len();
    }
    out.extend_from_slice(&table);
    for e in entries {
        out.extend_from_slice(e);
    }
    let len = (out.len() - STSH_HEADER) as u32;
    put_u32(&mut out, 0, len);
    Ok(out)
}

/// An `STSH` 1 or 2 entry split into its leading words, its item block and its tail.
struct Entry {
    head: Vec<u8>,
    items: Vec<RawItem>,
    tail: Vec<u8>,
}

fn split_entry(e: &[u8], block_at: usize) -> Result<Entry> {
    let blen = u32_at(e, block_at)? as usize;
    let block = e
        .get(block_at..block_at + blen)
        .ok_or_else(|| bad("STSH entry block runs past its entry"))?;
    Ok(Entry {
        head: e[..block_at].to_vec(),
        items: split_items(block)?,
        tail: e[block_at + blen..].to_vec(),
    })
}

impl Entry {
    /// The entry bytes: the word count `W` (entry length = 2W + 2) is recomputed.
    fn bytes(&self) -> Vec<u8> {
        let block = join_items(&self.items);
        let mut out = self.head.clone();
        out.extend_from_slice(&block);
        out.extend_from_slice(&self.tail);
        let w = out.len().saturating_sub(2) / 2;
        out[..2].copy_from_slice(&(w as u16).to_le_bytes());
        out
    }
}

/// The `STSH` 0 entry of a style the user made.
fn custom_name_entry(name: &str) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = (units.len() as u16).to_le_bytes().to_vec();
    for u in units {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out.extend_from_slice(&0i32.to_le_bytes());
    out
}

/// `(name length, id)` of an `STSH` 0 entry.
fn name_entry_parts(e: &[u8]) -> (usize, i32) {
    let n = e.get(..2).map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    let id = e
        .get(2 + 2 * n..6 + 2 * n)
        .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    (n, id)
}

fn name_of(e: &[u8], n: usize) -> String {
    let units: Vec<u16> = e
        .get(2..2 + 2 * n)
        .unwrap_or(&[])
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Make the style sheet of the file `styles`, in this order (index 0 is Normal). A style with
/// `old` keeps its entries and only the properties that differ from `was` are edited; a new
/// style starts as a copy of its base's entries (Normal's when it has none, research
/// 2026-11-28 section 2). Every paragraph's style item is renumbered to follow.
pub(crate) fn set_style_sheet(q: &[u8], styles: &[StyleOut]) -> Result<Vec<u8>> {
    let dir = read_directory(q)?;
    let chunk = |i: u16| -> Result<&Chunk> {
        find(&dir, b"STSH", i).ok_or_else(|| bad(format!("no STSH {i} chunk")))
    };
    let (b0, b1, b2) = (data(q, chunk(0)?)?, data(q, chunk(1)?)?, data(q, chunk(2)?)?);
    let (e0, e1, e2) = (entries(b0)?, entries(b1)?, entries(b2)?);
    let n_old = e0.len();
    if e1.len() != 2 * n_old || e2.len() != 2 * n_old || n_old == 0 {
        return Err(bad("the style sheet chunks disagree on the number of styles"));
    }
    if styles.first().and_then(|s| s.old) != Some(0) {
        return Err(bad("the first style must be Normal"));
    }
    let mut map: Vec<Option<usize>> = vec![None; n_old];
    for (j, s) in styles.iter().enumerate() {
        if let Some(o) = s.old {
            if o >= n_old || map[o].is_some() {
                return Err(bad("a style of the file is used twice or does not exist"));
            }
            map[o] = Some(j);
        }
        if s.next >= styles.len() || s.base.is_some_and(|b| b >= styles.len() || b == j) {
            return Err(bad("a style names a base or next style that does not exist"));
        }
    }

    let font_chunk = find(&dir, b"FONT", 0).ok_or_else(|| bad("no FONT chunk"))?;
    let font_bytes = data(q, font_chunk)?.to_vec();
    let mut tables = Tables {
        names: font_names(&font_bytes)?,
        font_bytes,
        font_changed: false,
        pl_bytes: match find(&dir, b"PL  ", 0) {
            Some(c) => data(q, c)?.to_vec(),
            None => Vec::new(),
        },
        pl_changed: false,
    };

    let mut n0: Vec<Vec<u8>> = Vec::new();
    let mut n1: Vec<Vec<u8>> = Vec::new();
    let mut n2: Vec<Vec<u8>> = Vec::new();
    for (j, s) in styles.iter().enumerate() {
        // The entries to start from and what they give now.
        let (mut ce, mut pe, mut sc, mut sp, cur, name_e) = match s.old {
            Some(o) => (
                split_entry(e1[2 * o], 2)?,
                split_entry(e1[2 * o + 1], 2)?,
                split_entry(e2[2 * o], 10)?,
                split_entry(e2[2 * o + 1], 10)?,
                s.was.clone().ok_or_else(|| bad("a style of the file has no old look"))?,
                None,
            ),
            None => {
                let t = s.base.filter(|&b| b < j).unwrap_or(0);
                (
                    split_entry(&n1[2 * t], 2)?,
                    split_entry(&n1[2 * t + 1], 2)?,
                    split_entry(&n2[2 * t], 10)?,
                    split_entry(&n2[2 * t + 1], 10)?,
                    styles[t].look.clone(),
                    Some(custom_name_entry(&s.name)),
                )
            }
        };
        edit_entry(&mut ce.items, &CHAR_PROPS, &cur, &s.look, &mut tables)?;
        edit_entry(&mut pe.items, &PARA_PROPS, &cur, &s.look, &mut tables)?;

        // STSH 0.
        n0.push(match (s.old, name_e) {
            (Some(o), _) => {
                let (n, id) = name_entry_parts(e0[o]);
                if (n > 0 || id == 0) && name_of(e0[o], n) != s.name {
                    custom_name_entry(&s.name)
                } else {
                    e0[o].to_vec()
                }
            }
            (None, Some(e)) => e,
            (None, None) => unreachable!("a new style has a name entry"),
        });

        // STSH 2: base, next and the properties the style sets itself.
        // A style of the file that did not change keeps its entries as they are.
        if let Some(o) = s.old {
            let managed = |props: &[Prop]| props.iter().map(|p| p.id()).collect::<Vec<u16>>();
            let own_now = |e: &Entry, props: &[Prop]| {
                let m = managed(props);
                let mut v: Vec<u16> = e.items.iter().map(|i| i.id).filter(|i| m.contains(i)).collect();
                v.sort_unstable();
                v
            };
            let sorted = |v: &Vec<u16>| {
                let mut v = v.clone();
                v.sort_unstable();
                v
            };
            let old_base = e2[2 * o]
                .get(2..6)
                .map_or(-1, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let old_next = e2[2 * o].get(6..10).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let same_look = CHAR_PROPS.iter().chain(PARA_PROPS.iter()).all(|p| p.same(&cur, &s.look));
            let base_same = old_base == -1 && s.base.is_none()
                || (old_base >= 0 && s.base.is_some() && map.get(old_base as usize).copied().flatten() == s.base);
            let next_same = map.get(old_next as usize).copied().flatten() == Some(s.next);
            let own_same = s.base.is_none()
                || (own_now(&sc, &CHAR_PROPS) == sorted(&s.own_char) && own_now(&sp, &PARA_PROPS) == sorted(&s.own_para));
            if same_look && base_same && next_same && own_same {
                let renum = |e: &[u8], at: usize| -> Vec<u8> {
                    // base and next are renumbered in place
                    let mut v = e.to_vec();
                    let b = i32::from_le_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]);
                    if b >= 0 {
                        let nb = map.get(b as usize).copied().flatten().unwrap_or(0) as i32;
                        v[at..at + 4].copy_from_slice(&nb.to_le_bytes());
                    }
                    let nx = u32::from_le_bytes([v[at + 4], v[at + 5], v[at + 6], v[at + 7]]);
                    let nn = map.get(nx as usize).copied().flatten().unwrap_or(0) as u32;
                    v[at + 4..at + 8].copy_from_slice(&nn.to_le_bytes());
                    v
                };
                n1.push(e1[2 * o].to_vec());
                n1.push(e1[2 * o + 1].to_vec());
                n2.push(renum(e2[2 * o], 2));
                n2.push(renum(e2[2 * o + 1], 2));
                continue;
            }
        }
        let had_base = s.old.is_some_and(|o| {
            e2[2 * o]
                .get(2..6)
                .is_some_and(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) >= 0)
        });
        for (entry, items, own, props) in [
            (&mut sc, &ce.items, &s.own_char, &CHAR_PROPS[..]),
            (&mut sp, &pe.items, &s.own_para, &PARA_PROPS[..]),
        ] {
            let base = s.base.map_or(-1i32, |b| b as i32);
            entry.head = [
                &entry.head[..2],
                &base.to_le_bytes()[..],
                &(s.next as u32).to_le_bytes()[..],
            ]
            .concat();
            let mut managed: Vec<u16> = props.iter().map(|p| p.id()).collect();
            if props.contains(&Prop::Color) {
                managed.push(0x258);
            }
            let mut block: Vec<RawItem> = Vec::new();
            if s.base.is_some() {
                if had_base {
                    block.extend(
                        entry
                            .items
                            .iter()
                            .filter(|i| !managed.contains(&i.id))
                            .map(|i| RawItem {
                                id: i.id,
                                bytes: i.bytes.clone(),
                            }),
                    );
                }
                for &p in props.iter().filter(|p| own.contains(&p.id())) {
                    let b = match items.iter().find(|i| i.id == p.id()) {
                        Some(i) => Some(i.bytes.clone()),
                        None => prop_item(p, &s.look, &mut tables, None, true)?,
                    };
                    if let Some(b) = b {
                        put_item(&mut block, p.id(), b);
                    }
                    // (an own colour comes with its mirror record 0x258)
                    if p == Prop::Color {
                        if let Some(i) = items.iter().find(|i| i.id == 0x258) {
                            put_item(&mut block, 0x258, i.bytes.clone());
                        }
                    }
                }
            }
            entry.items = block;
        }
        n1.push(ce.bytes());
        n1.push(pe.bytes());
        n2.push(sc.bytes());
        n2.push(sp.bytes());
    }

    let new0 = build_chunk(b0, &n0)?;
    let new1 = build_chunk(b1, &n1)?;
    let new2 = build_chunk(b2, &n2)?;

    // Every paragraph's style item follows the renumbering; a deleted style's paragraphs are
    // Normal again.
    let (cruns, _) = read_runs(q, &dir, b"FDPC")?;
    let (pruns, _) = read_runs(q, &dir, b"FDPP")?;
    let para_runs = remap_runs(&pruns, &[], false, |_, _, rec| {
        let mut items = split_items(rec)?;
        let Some(k) = item_int(&items, ITEM_STYLE) else {
            return Ok(rec.to_vec());
        };
        match map.get(k as usize).copied().flatten() {
            Some(n) if n as u64 == k => return Ok(rec.to_vec()),
            Some(n) if n != 0 => put_item(&mut items, ITEM_STYLE, style_ref_item(n)),
            _ => drop_item(&mut items, ITEM_STYLE),
        }
        Ok(join_items(&items))
    })?;

    let text_bytes = match find(&dir, b"TEXT", 0) {
        Some(c) => data(q, c)?.to_vec(),
        None => Vec::new(),
    };
    let strs = match find(&dir, b"STRS", 0) {
        Some(c) => data(q, c)?.to_vec(),
        None => Vec::new(),
    };
    let edit = DirEdit {
        replace: vec![
            (*b"STSH", 0, new0),
            (*b"STSH", 1, new1),
            (*b"STSH", 2, new2),
        ],
        ..DirEdit::default()
    };
    rebuild_with(
        q,
        &dir,
        text_bytes,
        strs,
        &cruns,
        &para_runs,
        tables.font_changed.then_some(tables.font_bytes),
        tables.pl_changed.then_some(tables.pl_bytes),
        &[],
        &edit,
    )
}

/// The style item: class 3, u16 index.
pub(super) fn style_ref_item(k: usize) -> Vec<u8> {
    let mut b = ih(ITEM_STYLE, 0x1A).to_vec();
    b.extend_from_slice(&(k as u16).to_le_bytes());
    b
}

/// Put the paragraphs of `spans` (UTF-16 units of story `story_index`, including the break)
/// in their styles: the style item is set, or removed for Normal. Nothing else changes.
pub(crate) fn set_paragraph_styles(
    q: &[u8],
    story_index: usize,
    spans: &[ParaStyleSpan],
) -> Result<Vec<u8>> {
    let dir = read_directory(q)?;
    let loc = locate(q, &dir, story_index)?;
    let (s, e) = (loc.s, loc.e);
    let text = find(&dir, b"TEXT", 0).ok_or_else(|| bad("no TEXT chunk"))?;
    let (cruns, _) = read_runs(q, &dir, b"FDPC")?;
    let (pruns, _) = read_runs(q, &dir, b"FDPP")?;
    let abs = |off: usize| s + 2 * off;
    let mut cuts: Vec<usize> = Vec::new();
    for p in spans {
        cuts.push(abs(p.start));
        cuts.push(abs(p.end));
    }
    let para_runs = remap_runs(&pruns, &cuts, false, |x, y, rec| {
        if x < s || y > e {
            return Ok(rec.to_vec());
        }
        let Some(span) = spans.iter().find(|p| abs(p.start) <= x && y <= abs(p.end)) else {
            return Ok(rec.to_vec());
        };
        let mut items = split_items(rec)?;
        let cur = item_int(&items, ITEM_STYLE).unwrap_or(0);
        if cur == u64::from(span.style) {
            return Ok(rec.to_vec());
        }
        if span.style == 0 {
            drop_item(&mut items, ITEM_STYLE);
        } else {
            put_item(&mut items, ITEM_STYLE, style_ref_item(span.style as usize));
        }
        Ok(join_items(&items))
    })?;
    rebuild(
        q,
        &dir,
        data(q, text)?.to_vec(),
        loc.strs,
        &cruns,
        &para_runs,
        None,
        None,
    )
}
