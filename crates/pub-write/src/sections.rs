//! Page-number sections (spec 4T.4): the kind-117 object named by item 47 of the settings
//! object (kind 68). Its item 1 is the record count and item 2 the list of records. A record
//! is `{1: start page (1-based), 2: first number (only when not continuing), 3: format (only
//! when not Arabic)}`, plus items 4 and 5 (both flags) when the header and footer are hidden
//! on the first page. The object is created on the first change and kept afterwards, even
//! when everything is back to the defaults, as Publisher does.

use super::group::{items_of, Cts};
use super::masters::{items, ref_item};
use super::pagesetup::{edit_object, enc_block, put_item};
use super::{Result, WriteError};
use pub_format::items::{Item, Value};
use pub_format::Streams;

const KIND_SETTINGS: u64 = 68;
const KIND_SECTIONS: u64 = 117;
const ITEM_SECTIONS: u16 = 47;

fn fail<T>(m: impl Into<String>) -> Result<T> {
    Err(WriteError::Pages(m.into()))
}

/// One section to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionOut {
    /// First page of the section, 1-based; the first section starts at 1.
    pub start_page: u32,
    /// The number of the first page; `None` = continue from the previous section (item 2 absent).
    pub first_number: Option<u32>,
    /// The stored format (0 = Arabic = item 3 absent).
    pub format: u16,
    /// Items 4 and 5 (the header and footer are hidden on the first page).
    pub hide_first_page_hf: bool,
    /// The record of the file this section came from: its other items are kept.
    pub keep: Option<usize>,
}

fn small(id: u16, v: u32) -> Result<Item> {
    if v > u32::from(u16::MAX) {
        return Err(WriteError::OutOfRange(i64::from(v)));
    }
    Ok(Item {
        id,
        class: 3,
        value: Value::Int(u64::from(v)),
    })
}

fn record(out: &SectionOut, old: Option<&[Item]>) -> Result<Item> {
    let mut body: Vec<Item> = old
        .map(|o| {
            o.iter()
                .filter(|i| !matches!(i.id, 1..=5))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    put_item(
        &mut body,
        Item {
            id: 1,
            class: 4,
            value: Value::Int(u64::from(out.start_page)),
        },
    );
    if let Some(n) = out.first_number {
        put_item(&mut body, small(2, n)?);
    }
    if out.format != 0 {
        put_item(&mut body, small(3, u32::from(out.format))?);
    }
    if out.hide_first_page_hf {
        for id in [4, 5] {
            put_item(
                &mut body,
                Item {
                    id,
                    class: 0,
                    value: Value::Flag,
                },
            );
        }
    }
    Ok(Item {
        id: 0,
        class: 17,
        value: Value::Record(body),
    })
}

/// Write the whole section list. The kind-117 object is created when the file has none.
/// `sections` must not be empty and its first start page must be 1.
pub fn write_sections(input: &[u8], sections: &[SectionOut]) -> Result<Vec<u8>> {
    if sections.first().map(|s| s.start_page) != Some(1) {
        return fail("the first section starts at page 1");
    }
    if sections
        .windows(2)
        .any(|w| w[0].start_page >= w[1].start_page)
    {
        return fail("section start pages must increase");
    }
    let streams = Streams::from_cfb(input)?;
    let mut cts = Cts::parse(&streams.contents)?;
    let Some(settings) = cts.slot_of_kind(KIND_SETTINGS) else {
        return fail("the file has no settings object");
    };
    let soff = cts.offset(settings)?;
    let target = items_of(&cts.blocks, soff)?
        .into_iter()
        .find(|i| i.0 == ITEM_SECTIONS && i.3 - i.2 == 4)
        .map(|i| super::group::int_at(&cts.blocks, i.2, 4));
    let existing = target.filter(|&t| cts.kind(t) == Some(KIND_SECTIONS));
    let old_records: Vec<Vec<Item>> = match existing {
        Some(slot) => match items(&cts, slot)?.into_iter().find(|i| i.id == 2) {
            Some(Item {
                value: Value::List(l),
                ..
            }) => l
                .into_iter()
                .map(|r| match r.value {
                    Value::Record(b) => b,
                    _ => Vec::new(),
                })
                .collect(),
            _ => Vec::new(),
        },
        None => Vec::new(),
    };
    let mut list = Vec::new();
    for s in sections {
        let old = s.keep.and_then(|k| old_records.get(k)).map(Vec::as_slice);
        list.push(record(s, old)?);
    }
    let count = small(1, sections.len() as u32)?;
    let list_item = Item {
        id: 2,
        class: 20,
        value: Value::List(list),
    };
    match existing {
        Some(slot) => edit_object(&mut cts, slot, |body| {
            put_item(body, count);
            put_item(body, list_item);
            Ok(())
        })?,
        None => {
            if target.is_some() {
                return fail("item 47 of the settings object does not name a section object");
            }
            let block = enc_block(&[count, list_item])?;
            let (id, at) = cts.tail()?;
            // The index entry is a copy of another child of the settings object.
            let template = (0..cts.entries.len())
                .find(|&k| k != settings && cts.int(k, 5) == Some(settings))
                .ok_or_else(|| WriteError::Pages("no object to copy an index entry from".into()))?;
            let entry = cts.entries[template].clone();
            cts.blocks.splice(at..at, block.iter().copied());
            cts.shift(at, true, block.len() as isize)?;
            cts.insert_entries(id, vec![entry])?;
            cts.set_int(id, 2, KIND_SECTIONS as usize)?;
            cts.set_int(id, 4, at)?;
            cts.set_int(id, 5, settings)?;
            edit_object(&mut cts, settings, |s| {
                put_item(s, ref_item(ITEM_SECTIONS, id));
                Ok(())
            })?;
        }
    }
    let contents = cts.finish()?;
    super::group::install(input, &contents, &streams.escher)
}

const ITEM_TWO_PAGE_SPREAD: u16 = 11;

/// Turn the two-page spread view on or off: item 11 of the settings object (kind 68) is a
/// flag that is there when the view is on and absent when it is off (spec 4ZA).
pub fn set_two_page_spread(input: &[u8], on: bool) -> Result<Vec<u8>> {
    let streams = Streams::from_cfb(input)?;
    let mut cts = Cts::parse(&streams.contents)?;
    let Some(settings) = cts.slot_of_kind(KIND_SETTINGS) else {
        return fail("the file has no settings object");
    };
    edit_object(&mut cts, settings, |body| {
        if on {
            put_item(body, super::pagesetup::flag(ITEM_TWO_PAGE_SPREAD));
        } else {
            body.retain(|i| i.id != ITEM_TWO_PAGE_SPREAD);
        }
        Ok(())
    })?;
    let contents = cts.finish()?;
    super::group::install(input, &contents, &streams.escher)
}
