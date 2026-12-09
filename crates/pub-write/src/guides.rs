//! Ruler guides (spec 4T.12): set the guides of a page or master page.
//!
//! The guides live in a kind-76 object (the same kind as the layout guides) that is a child of the
//! page or master object, which names it in item 4. The object is added when the first guide is
//! set and removed when the last one goes.

use super::group::{install, rd, Cts};
use super::masters::{guide_slots, ref_item};
use super::pages::EMPTY_SLOT;
use super::pagesetup::{edit_object, enc_block, flag, int, put_item};
use super::{Result, WriteError};
use pub_format::items::{decode_block, find_int, Item, Value};
use pub_format::{GuideAxis, RulerGuide, Streams, ITEM_RULER_GUIDES};

const KIND_PAGE: u64 = 67;

fn fail<T>(m: impl Into<String>) -> Result<T> {
    Err(WriteError::Shape(m.into()))
}

/// A u16 item (class 3).
fn short(id: u16, v: usize) -> Item {
    Item {
        id,
        class: 3,
        value: Value::Int(v as u64),
    }
}

/// The items of the guide object that depend on the guides: count, list and the two axis counts.
fn guide_items(items: &mut Vec<Item>, guides: &[RulerGuide], w: u32, h: u32) -> Result<()> {
    let mut sorted = guides.to_vec();
    sorted.sort();
    let rec = |g: &RulerGuide| -> Result<Item> {
        let mut v = Vec::new();
        if g.position_emu != 0 {
            v.push(int(1, i64::from(g.position_emu))?);
        }
        v.push(flag(4));
        Ok(Item {
            id: 0,
            class: 17,
            value: Value::Record(v),
        })
    };
    let list = sorted.iter().map(rec).collect::<Result<Vec<_>>>()?;
    put_item(items, int(1, sorted.len() as i64)?);
    put_item(
        items,
        Item {
            id: 2,
            class: 20,
            value: Value::List(list),
        },
    );
    if !items.iter().any(|i| i.id == 3) {
        put_item(
            items,
            Item {
                id: 3,
                class: 17,
                value: Value::Record(vec![int(1, i64::from(w))?, int(2, i64::from(h))?]),
            },
        );
    }
    for (id, axis) in [(6, GuideAxis::Vertical), (7, GuideAxis::Horizontal)] {
        let n = sorted.iter().filter(|g| g.axis == axis).count();
        items.retain(|i| i.id != id);
        if n > 0 {
            put_item(items, short(id, n));
        }
    }
    for id in [9, 11] {
        if !items.iter().any(|i| i.id == id) {
            put_item(items, int(id, 0)?);
        }
    }
    Ok(())
}

/// Set the ruler guides of a page, or of a master page when `surface` is a
/// [`pub_format::master_surface`] index. The list is the whole set; any order is accepted (the
/// file keeps vertical guides first, each axis by position). Asking for the guides the file
/// already has changes nothing.
pub fn set_ruler_guides(input: &[u8], surface: usize, guides: &[RulerGuide]) -> Result<Vec<u8>> {
    let doc = pub_format::read_bytes(input)?;
    let page = doc
        .surface(surface)
        .ok_or(WriteError::NoSuchPage(surface))?;
    let mut want = guides.to_vec();
    want.sort();
    want.dedup();
    if want == page.ruler_guides {
        return Ok(input.to_vec());
    }
    let (w, h) = (doc.page_width_emu, doc.page_height_emu);
    let owner = page.object_number as usize;
    let streams = Streams::from_cfb(input)?;
    let mut cts = Cts::parse(&streams.contents)?;
    if cts.kind(owner) != Some(KIND_PAGE) {
        return fail("the page has no page object in Contents");
    }
    let off = cts.offset(owner)?;
    let current = find_int(&decode_block(&cts.blocks, off)?, ITEM_RULER_GUIDES).map(|v| v as usize);

    match (current, want.is_empty()) {
        (None, true) => Ok(input.to_vec()),
        (Some(obj), false) => {
            edit_object(&mut cts, obj, |items| guide_items(items, &want, w, h))?;
            install(input, &cts.finish()?, &streams.escher)
        }
        (Some(obj), true) => {
            edit_object(&mut cts, owner, |items| {
                items.retain(|i| i.id != ITEM_RULER_GUIDES);
                Ok(())
            })?;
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
            install(input, &cts.finish()?, &streams.escher)
        }
        (None, false) => {
            // The index entry of the layout guides object is the same as this one's (kind 76,
            // item 6 = 0x0102, item 8, item 11 = 15); only the parent differs.
            let template = *guide_slots(&cts)?
                .first()
                .ok_or_else(|| WriteError::Shape("the file has no guides object".into()))?;
            let entry = cts.entries[template].clone();
            let mut items = Vec::new();
            guide_items(&mut items, &want, w, h)?;
            let body = enc_block(&items)?;
            let (new_id, at) = cts.tail()?;
            cts.blocks.splice(at..at, body.iter().copied());
            cts.shift(at, true, body.len() as isize)?;
            cts.insert_entries(new_id, vec![entry])?;
            cts.set_int(new_id, 4, at)?;
            cts.set_int(new_id, 5, owner)?;
            edit_object(&mut cts, owner, |items| {
                put_item(items, ref_item(ITEM_RULER_GUIDES, new_id));
                Ok(())
            })?;
            install(input, &cts.finish()?, &streams.escher)
        }
    }
}
