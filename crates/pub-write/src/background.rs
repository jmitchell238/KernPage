//! Page backgrounds (spec 4Y): set, change and remove the background of a page or master page.
//!
//! A background is a kind-1 `Contents` object whose parent is the page; item 10 of the page object
//! names it, and it is NOT in the page's child list. Its Escher shape is a page-sized rectangle added
//! to the top group of the drawing with id 2. Only solid and gradient fills are written; a picture,
//! texture or pattern that came from the file is kept untouched.

use super::group::{
    drawing_counters, find_path, group_counters, install, rd, rec_at, Body, Cts, EscherDoc, Rec,
    GROUP_ENTRY,
};
use super::masters::ref_item;
use super::pages::{strip_escher, EMPTY_SLOT};
use super::pagesetup::{edit_object, put_item};
use super::shape::props;
use super::{Result, WriteError};
use pub_format::background::{
    FILL_SHADE_SCALE, GRADIENT_FOCUS, PROP_FILL_ANGLE, PROP_FILL_BACK, PROP_FILL_COLOR,
    PROP_FILL_FOCUS, PROP_FILL_OPACITY, PROP_FILL_TYPE,
};
use pub_format::items::{decode_block, find_int};
use pub_format::{Background, Color, Streams};
use std::collections::HashSet;

const KIND_PAGE: u64 = 67;
const KIND_SHAPE: u8 = 1;
const ITEM_BACKGROUND: u16 = pub_format::ITEM_BACKGROUND;
/// The drawing that holds the background shapes of pages and masters.
const BACKGROUND_DRAWING: u16 = 2;
const FSP_FLAGS: u32 = 0x0A00;
/// Record header words Publisher 2021 writes for the anchor and client data of a shape.
const ANCHOR_VI: u16 = 0x01AA;

fn fail<T>(m: impl Into<String>) -> Result<T> {
    Err(WriteError::Shape(m.into()))
}

/// The stored value of a colour: R, G, B, flag (0x08 = scheme colour).
fn color_value(c: Color) -> u32 {
    match c {
        Color::Rgb(r, g, b) => u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16,
        Color::Scheme(i) => u32::from(i) | 0x0800_0000,
    }
}

/// The property tables (OPT and tertiary OPT) of a solid or gradient background.
fn fill_records(bg: &Background) -> Result<(Rec, Rec)> {
    let mut p: Vec<(u16, u32)> = vec![(0x7F, 0x01FF_01FF)];
    match bg {
        Background::Solid {
            color,
            transparency,
        } => {
            p.push((PROP_FILL_COLOR, color_value(*color)));
            if *transparency > 0.0 {
                let opacity = ((1.0 - transparency.clamp(0.0, 1.0)) * 65536.0).round() as u32;
                p.push((PROP_FILL_OPACITY, opacity));
            }
        }
        Background::Gradient {
            fore,
            back,
            angle_deg,
            ..
        } => {
            p.push((PROP_FILL_TYPE, FILL_SHADE_SCALE));
            p.push((PROP_FILL_COLOR, color_value(*fore)));
            p.push((PROP_FILL_BACK, color_value(*back)));
            let angle = (f64::from(*angle_deg) * 65536.0).round() as i64 as i32;
            if angle != 0 {
                p.push((PROP_FILL_ANGLE, angle as u32));
            }
            p.push((PROP_FILL_FOCUS, GRADIENT_FOCUS));
        }
        _ => return fail("only solid and gradient backgrounds can be written"),
    }
    p.extend([(0x1BF, 0x001F_001C), (0x1FF, 0x000C_0000)]);
    p.sort_by_key(|e| e.0);
    let t = [
        (0x1BF, 0x0060_0000),
        (0x1FF, 0x0040_0040),
        (0x8FF, 0x0001_0000),
    ];
    Ok((props(3, 0xF00B, &p), props(3, 0xF122, &t)))
}

/// Set (`Some`), change or remove (`None`) the background of document page `surface` or of a master
/// page (a [`pub_format::master_surface`] index). Only [`Background::Solid`] and
/// [`Background::Gradient`] can be set; asking for the background the file already has changes
/// nothing, so pictures, textures and patterns survive a save.
pub fn set_background(
    input: &[u8],
    surface: usize,
    background: Option<&Background>,
) -> Result<Vec<u8>> {
    let doc = pub_format::read_bytes(input)?;
    let page = doc
        .surface(surface)
        .ok_or(WriteError::NoSuchPage(surface))?;
    let owner = page.object_number as usize;
    if background.is_some() && background == page.background.as_ref() {
        return Ok(input.to_vec());
    }
    if let Some(bg) = background {
        if !matches!(bg, Background::Solid { .. } | Background::Gradient { .. }) {
            return Err(WriteError::Unsupported(
                "only solid and gradient page backgrounds can be written".into(),
            ));
        }
    }
    let streams = Streams::from_cfb(input)?;
    let cts = Cts::parse(&streams.contents)?;
    if cts.kind(owner) != Some(KIND_PAGE) {
        return fail("the page has no page object in Contents");
    }
    let off = cts.offset(owner)?;
    let current = find_int(&decode_block(&cts.blocks, off)?, ITEM_BACKGROUND).map(|v| v as usize);

    let Some(bg) = background else {
        let Some(obj) = current else {
            return Ok(input.to_vec());
        };
        return remove(input, &streams, cts, owner, obj);
    };
    let editable = matches!(
        page.background,
        Some(Background::Solid { .. } | Background::Gradient { .. })
    );
    match current {
        Some(obj) if editable => change(input, &streams, cts, obj, bg),
        // A picture, texture or pattern (or a fill we cannot read) is replaced.
        Some(obj) => {
            let removed = remove(input, &streams, cts, owner, obj)?;
            set_background(&removed, surface, background)
        }
        None => add(input, &streams, cts, &doc, owner, bg),
    }
}

/// The drawing (index) that holds the background shapes.
fn background_drawing(esc: &EscherDoc) -> Result<usize> {
    esc.drawings
        .iter()
        .position(|(_, d)| {
            d.find(0xF008)
                .is_some_and(|r| r.vi >> 4 == BACKGROUND_DRAWING)
        })
        .ok_or_else(|| WriteError::Shape("the file has no drawing for page backgrounds".into()))
}

fn add(
    input: &[u8],
    streams: &Streams,
    mut cts: Cts,
    doc: &pub_format::Document,
    owner: usize,
    bg: &Background,
) -> Result<Vec<u8>> {
    let mut esc = EscherDoc::parse(&streams.escher)?;
    let di = background_drawing(&esc)?;
    let (opt, tertiary) = fill_records(bg)?;
    let (new_id, at) = {
        let (slot, at) = cts.tail()?;
        (slot as u32, at)
    };

    // ---- Escher: a page-sized rectangle at the end of the top group.
    let drawing = &mut esc.drawings[di].1;
    let dgid = drawing.find(0xF008).map_or(0, |r| r.vi >> 4);
    let spid = match drawing.find(0xF008).map(|r| &r.body) {
        Some(Body::Atom(d)) => rd(d, 4)? + 1,
        _ => return fail("the drawing has no 0xF008"),
    };
    let half =
        |emu: u32| i32::try_from(emu / 2).map_err(|_| WriteError::OutOfRange(i64::from(emu)));
    let (hx, hy) = (half(doc.page_width_emu)?, half(doc.page_height_emu)?);
    let mut fsp = spid.to_le_bytes().to_vec();
    fsp.extend_from_slice(&FSP_FLAGS.to_le_bytes());
    let mut cd = vec![0x0a, 0, 0, 0, 0x01, 0x68];
    cd.extend_from_slice(&new_id.to_le_bytes());
    let container = Rec {
        vi: 0x000F,
        ty: 0xF004,
        body: Body::Cont(vec![
            Rec::atom((1 << 4) | 2, 0xF00A, fsp),
            opt,
            tertiary,
            Rec::atom(
                ANCHOR_VI,
                0xF010,
                super::group::client_anchor_bytes([-hx, -hy, hx, hy]),
            ),
            Rec::atom(ANCHOR_VI, 0xF011, cd),
        ]),
    };
    drawing_counters(drawing, 1, Some(spid))?;
    let group = drawing
        .kids_mut()?
        .iter_mut()
        .find(|r| r.ty == 0xF003)
        .ok_or_else(|| WriteError::Shape("the drawing has no page group".into()))?;
    group.kids_mut()?.push(container);
    group_counters(&mut esc.head, dgid, 1, 1)?;

    // ---- Contents: the object (not in the page's child list), its index entry, item 10.
    let mut body = vec![0u8; 4];
    body.extend_from_slice(&[0x04, 0x10, 0x03, 0x00]);
    body.extend_from_slice(&[0x0c, 0x28, 0, 0, 0, 0, 0, 0, 0, 0]);
    body.extend_from_slice(&[0x0d, 0x28, 0, 0, 0, 0, 0, 0, 0, 0]);
    body.extend_from_slice(&[0x34, 0x20, 0, 0, 0, 0]);
    body.extend_from_slice(&[0xb7, 0x20, 0, 0, 0, 0]);
    let n = body.len() as u32;
    body[..4].copy_from_slice(&n.to_le_bytes());
    cts.blocks.splice(at..at, body.iter().copied());
    cts.shift(at, true, body.len() as isize)?;
    let mut entry = GROUP_ENTRY.to_vec();
    entry[8] = KIND_SHAPE;
    cts.insert_entries(new_id as usize, vec![entry])?;
    cts.set_int(new_id as usize, 4, at)?;
    cts.set_int(new_id as usize, 5, owner)?;
    edit_object(&mut cts, owner, |items| {
        put_item(items, ref_item(ITEM_BACKGROUND, new_id as usize));
        Ok(())
    })?;
    install(input, &cts.finish()?, &esc.to_bytes())
}

/// Replace the fill of the existing solid or gradient background object `obj`.
fn change(
    input: &[u8],
    streams: &Streams,
    cts: Cts,
    obj: usize,
    bg: &Background,
) -> Result<Vec<u8>> {
    let mut esc = EscherDoc::parse(&streams.escher)?;
    let (opt, tertiary) = fill_records(bg)?;
    let want = obj as u32;
    let pred = |r: &Rec| r.ty == 0xF004 && r.object() == Some(want);
    let (di, path) = esc
        .drawings
        .iter()
        .enumerate()
        .find_map(|(di, (_, d))| find_path(std::slice::from_ref(d), &pred).map(|p| (di, p)))
        .ok_or_else(|| WriteError::Shape("the background shape is not in the drawing".into()))?;
    let sp = rec_at(&mut esc.drawings[di].1, &path[1..])?;
    for kid in sp.kids_mut()?.iter_mut() {
        match kid.ty {
            0xF00B => *kid = opt.clone(),
            0xF122 => *kid = tertiary.clone(),
            _ => {}
        }
    }
    install(input, &cts.finish()?, &esc.to_bytes())
}

/// Remove background object `obj` of page `owner`: item 10, the object and its Escher shape.
fn remove(
    input: &[u8],
    streams: &Streams,
    mut cts: Cts,
    owner: usize,
    obj: usize,
) -> Result<Vec<u8>> {
    edit_object(&mut cts, owner, |items| {
        items.retain(|i| i.id != ITEM_BACKGROUND);
        Ok(())
    })?;
    // The object has no registry records; drop its block and empty its slot.
    let off = cts.offset(obj)?;
    let len = rd(&cts.blocks, off)? as usize;
    if off + len > cts.blocks.len() {
        return fail("object block past the stream");
    }
    cts.entries[obj] = EMPTY_SLOT.to_vec();
    cts.splice(off, len, &[])?;
    if let Some(mut font) = cts.font_slot_opt()? {
        while font > 0 && cts.entries[font - 1] == EMPTY_SLOT {
            let fp = cts.parent(font)?;
            cts.entries.remove(font - 1);
            cts.repoint(fp, font, font - 1)?;
            font -= 1;
        }
    }
    while cts.entries.last().is_some_and(|e| *e == EMPTY_SLOT) {
        cts.entries.pop();
    }
    let escher = strip_escher(&streams.escher, &HashSet::from([obj as u32]))?;
    install(input, &cts.finish()?, &escher)
}

/// Make every background shape cover a page of `width` x `height` EMU (after a page size change).
pub(crate) fn resize_backgrounds(
    cts: &Cts,
    esc: &mut EscherDoc,
    width: i64,
    height: i64,
) -> Result<()> {
    let (hx, hy) = (width / 2, height / 2);
    let anchor = [-hx, -hy, hx, hy].map(|v| i32::try_from(v).unwrap_or(0));
    for slot in 0..cts.entries.len() {
        if cts.kind(slot) != Some(KIND_PAGE) {
            continue;
        }
        let off = cts.offset(slot)?;
        let Some(obj) = find_int(&decode_block(&cts.blocks, off)?, ITEM_BACKGROUND) else {
            continue;
        };
        let want = obj as u32;
        let pred = |r: &Rec| r.ty == 0xF004 && r.object() == Some(want);
        let Some((di, path)) =
            esc.drawings.iter().enumerate().find_map(|(di, (_, d))| {
                find_path(std::slice::from_ref(d), &pred).map(|p| (di, p))
            })
        else {
            continue;
        };
        let sp = rec_at(&mut esc.drawings[di].1, &path[1..])?;
        for kid in sp.kids_mut()?.iter_mut().filter(|k| k.ty == 0xF010) {
            *kid.data_mut()? = super::group::client_anchor_bytes(anchor);
        }
    }
    Ok(())
}
