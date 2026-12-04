//! Change the text margins (insets) of a text box or text shape (spec 4U): the four Escher
//! properties 0x81..0x84, which are left out of the table when they equal the Escher
//! default, and the story's `MCLD` frame items 6..9 (top, left, bottom, right), which are
//! always written.

use super::group::{find_path, install, rec_at, EscherDoc, Rec};
use super::style::{remove_prop, set_prop};
use super::{mcld_item_slots, Result, WriteError};
use cfb::CompoundFile;
use pub_format::Streams;
use std::io::Cursor;

/// Escher properties: left, top, right, bottom.
const PROP_INSET: [u16; 4] = [0x0081, 0x0082, 0x0083, 0x0084];
/// What an absent property means, in the same order (also what Publisher leaves out).
const ESCHER_DEFAULT: [u32; 4] = pub_format::ESCHER_DEFAULT_INSET_EMU;
/// `MCLD` frame items in the order top, left, bottom, right (they carry the 0x200 id bit).
const FRAME_ITEMS: [u16; 4] = [0x206, 0x207, 0x208, 0x209];

/// Set the margins `[left, top, right, bottom]` (EMU) of shape `shape_index` on page
/// `page_index`. A value equal to its Escher default is removed from the property table
/// (the table, its record and every enclosing container shrink by 6 bytes each); any other
/// value is added or updated in id order. The frame items are rewritten in place when the
/// shape maps to a text frame.
pub fn set_text_margins(
    input: &[u8],
    page_index: usize,
    shape_index: usize,
    margins_emu: [u32; 4],
) -> Result<Vec<u8>> {
    let doc = pub_format::read_bytes(input)?;
    let shape = doc
        .surface_shapes(page_index)
        .ok_or(WriteError::NoSuchPage(page_index))?
        .get(shape_index)
        .ok_or(WriteError::NoSuchShape {
            page: page_index,
            shape: shape_index,
        })?;
    if shape.inset_emu == margins_emu {
        return Ok(input.to_vec());
    }
    let obj = shape.object_number;
    let streams = Streams::from_cfb(input)?;
    let mut esc = EscherDoc::parse(&streams.escher)?;
    let pred = |r: &Rec| r.ty == 0xF004 && r.object() == Some(obj);
    let (di, path) = esc
        .drawings
        .iter()
        .enumerate()
        .find_map(|(di, (_, d))| find_path(std::slice::from_ref(d), &pred).map(|p| (di, p)))
        .ok_or(WriteError::NoSuchShape {
            page: page_index,
            shape: shape_index,
        })?;
    let sp = rec_at(&mut esc.drawings[di].1, &path[1..])?;
    let table = sp
        .kids_mut()?
        .iter_mut()
        .find(|r| r.ty == 0xF00B)
        .ok_or_else(|| WriteError::Shape("the shape has no property table".into()))?;
    for i in 0..4 {
        if margins_emu[i] == ESCHER_DEFAULT[i] {
            remove_prop(table, PROP_INSET[i])?;
        } else {
            set_prop(table, PROP_INSET[i], margins_emu[i])?;
        }
    }
    let mut out = install(input, &streams.contents, &esc.to_bytes())?;

    // The frame items: top, left, bottom, right.
    let [l, t, r, b] = margins_emu;
    let values = [t, l, b, r];
    if let Ok(Some(slots)) = mcld_item_slots(&doc, &streams, page_index, shape_index, FRAME_ITEMS) {
        if slots.iter().all(|s| s.1 == 4) {
            let mut cf = CompoundFile::open(Cursor::new(out))?;
            {
                use std::io::{Seek, SeekFrom, Write};
                let mut s = cf.open_stream("/Quill/QuillSub/CONTENTS")?;
                for (slot, v) in slots.iter().zip(values) {
                    s.seek(SeekFrom::Start(slot.0 as u64))?;
                    s.write_all(&v.to_le_bytes())?;
                }
            }
            cf.flush()?;
            out = cf.into_inner().into_inner();
        }
    }
    Ok(out)
}
