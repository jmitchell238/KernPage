//! Change the vertical alignment of a text box or text shape (spec 4V): the story's `MCLD`
//! `Contents` item 0x35 of the shape's object (1 center, 2 bottom, ABSENT for top: going back
//! to top removes it), the setting Publisher reads, and the story's `MCLD` frame item 0x218 (0
//! top, 1 center, 2 bottom), which mirrors it. Nothing else is written.

use super::{mcld_item_slots, Result, WriteError};
use super::group::{install, Cts};
use super::wrapcols::{dword_item, edit_item};
use cfb::CompoundFile;
use pub_format::{Streams, VerticalAlign};
use std::io::Cursor;

const FRAME_VALIGN: u16 = 0x218;
const ITEM_VALIGN: u16 = 0x35;

/// Set the vertical alignment of shape `shape_index` on page `page_index`. Linked boxes
/// each have their own frame, so only this box's frame changes. The file is returned
/// unchanged when the value is already set.
pub fn set_vertical_alignment(
    input: &[u8],
    page_index: usize,
    shape_index: usize,
    value: VerticalAlign,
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
    if shape.vertical_align == value {
        return Ok(input.to_vec());
    }
    let streams = Streams::from_cfb(input)?;
    let mut cts = Cts::parse(&streams.contents)?;
    let off = cts.offset(shape.object_number as usize)?;
    let item = (!value.is_top()).then(|| dword_item(ITEM_VALIGN, value.to_item()));
    edit_item(&mut cts, off, ITEM_VALIGN, item)?;
    let input = &install(input, &cts.finish()?, &streams.escher)?;
    // The Quill stream is untouched by the install; find its mirror slot in the new file.
    let doc = pub_format::read_bytes(input)?;
    let streams = Streams::from_cfb(input)?;
    let Some([(at, len)]) = mcld_item_slots(&doc, &streams, page_index, shape_index, [FRAME_VALIGN])? else {
        return Err(WriteError::Shape("the shape has no text frame to align".into()));
    };
    if len != 4 {
        return Err(WriteError::Shape("unexpected size of the vertical alignment item".into()));
    }
    let mut cf = CompoundFile::open(Cursor::new(input.to_vec()))?;
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut s = cf.open_stream("/Quill/QuillSub/CONTENTS")?;
        s.seek(SeekFrom::Start(at as u64))?;
        s.write_all(&value.to_item().to_le_bytes())?;
    }
    cf.flush()?;
    Ok(cf.into_inner().into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::rd;

    fn sample(name: &str) -> Vec<u8> {
        kernpage_samples::read(&format!("gen/{name}"))
    }

    fn text_shape(bytes: &[u8]) -> (usize, usize, u32) {
        let d = pub_format::read_bytes(bytes).unwrap();
        let s = d.pages[0].shapes.iter().position(|s| s.story.is_some() && s.table.is_none()).unwrap();
        (0, s, d.pages[0].shapes[s].object_number)
    }

    /// The bytes of the shape's own `Contents` object block (its items).
    fn object_items(bytes: &[u8], object: u32) -> Vec<u8> {
        let streams = Streams::from_cfb(bytes).unwrap();
        let cts = Cts::parse(&streams.contents).unwrap();
        let off = cts.offset(object as usize).unwrap();
        let len = rd(&cts.blocks, off).unwrap() as usize;
        cts.blocks[off..off + len].to_vec()
    }

    fn valign(bytes: &[u8]) -> VerticalAlign {
        let (p, s, _) = text_shape(bytes);
        pub_format::read_bytes(bytes).unwrap().pages[p].shapes[s].vertical_align
    }

    /// The Contents object equals Publisher's own after default -> center / bottom, and the
    /// item is removed again going back to top (the item header is `35 20`).
    #[test]
    fn contents_item_matches_publishers_files() {
        let base = sample("tb-valign-default.pub");
        let (p, s, obj) = text_shape(&base);
        for (target, v) in [("tb-valign-center.pub", VerticalAlign::Center), ("tb-valign-bottom.pub", VerticalAlign::Bottom)] {
            let theirs = sample(target);
            let out = set_vertical_alignment(&base, p, s, v).unwrap();
            assert_eq!(valign(&out), v);
            assert_eq!(object_items(&out, obj), object_items(&theirs, obj), "{target}");
            assert_eq!(valign(&theirs), v);
        }
        let center = sample("tb-valign-center.pub");
        let back = set_vertical_alignment(&center, p, s, VerticalAlign::Top).unwrap();
        assert_eq!(valign(&back), VerticalAlign::Top);
        assert_eq!(object_items(&back, obj), object_items(&base, obj));
        // Publisher's own round trip differs in one byte, a value that changes on every save
        // (byte 9 of the object: 237 in the original, 0 after the bottom-then-top saves).
        let (mut a, mut b) = (object_items(&back, obj), object_items(&sample("tb-valign-back-to-top.pub"), obj));
        assert_eq!(a.len(), b.len());
        (a[9], b[9]) = (0, 0);
        assert_eq!(a, b);
        // The same through bottom: write bottom, then top.
        let b = set_vertical_alignment(&base, p, s, VerticalAlign::Bottom).unwrap();
        let t = set_vertical_alignment(&b, p, s, VerticalAlign::Top).unwrap();
        assert_eq!(object_items(&t, obj), object_items(&base, obj));
        // Rectangles work the same way.
        let shape_base = sample("shape-valign-default.pub");
        let (p, s, obj) = text_shape(&shape_base);
        let out = set_vertical_alignment(&shape_base, p, s, VerticalAlign::Bottom).unwrap();
        assert_eq!(object_items(&out, obj), object_items(&sample("shape-valign-bottom.pub"), obj));
    }
}
