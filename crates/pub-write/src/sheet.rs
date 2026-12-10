//! How pages sit on sheets (spec 4ZB): items 13 (fit), 14 (left and top margin) and 15
//! (horizontal and vertical gap) of the printer-list object (kind 75). A zero value is not
//! stored, and an item with no value left is removed, as Publisher saves them. Publisher's
//! automation reads the margins and gaps from the sheet record of the page-setup object
//! (kind 138, item 4 > item 20 > element > item 8: `{2: columns, 3: rows, 6: gap across,
//! 7: gap down, 10: left margin, 11: top margin}`), so that record is written too. Folds (the
//! facing-page structure of the settings object) are not written.

use super::group::Cts;
use super::pagesetup::{edit_object, put_item};
use super::{Result, WriteError};
use pub_format::items::{Item, Value};
use pub_format::Streams;

const KIND_PRINTERS: u64 = 75;
const KIND_SETUP: u64 = 138;

/// The sheet parameters to write (EMU). `fit` is the stored item 13: 0 = absent (the page is
/// as big as the paper), 1 = bigger than the paper, 3 = smaller than the paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SheetOut {
    pub fit: u32,
    pub margin_left: u32,
    pub margin_top: u32,
    pub gap_x: u32,
    pub gap_y: u32,
    /// Pages across and down on a sheet (both 0 for one page per sheet).
    pub columns: u32,
    pub rows: u32,
}

fn int(id: u16, v: u32) -> Item {
    Item { id, class: 4, value: Value::Int(u64::from(v)) }
}

/// A pair record `{1: a, 2: b}` that leaves out a zero; `None` when both are zero.
fn pair(id: u16, a: u32, b: u32) -> Option<Item> {
    let mut body = Vec::new();
    if a != 0 {
        body.push(int(1, a));
    }
    if b != 0 {
        body.push(int(2, b));
    }
    (!body.is_empty()).then_some(Item { id, class: 17, value: Value::Record(body) })
}

pub fn write_sheet_layout(input: &[u8], out: &SheetOut) -> Result<Vec<u8>> {
    if !matches!(out.fit, 0 | 1 | 3) {
        return Err(WriteError::PageSetup(format!("unknown sheet fit {}", out.fit)));
    }
    let streams = Streams::from_cfb(input)?;
    let mut cts = Cts::parse(&streams.contents)?;
    let Some(slot) = cts.slot_of_kind(KIND_PRINTERS) else {
        return Err(WriteError::PageSetup("the file has no printer-list object".into()));
    };
    edit_object(&mut cts, slot, |items| {
        items.retain(|i| !matches!(i.id, 13..=15));
        if out.fit != 0 {
            put_item(items, int(13, out.fit));
        }
        if let Some(p) = pair(14, out.margin_left, out.margin_top) {
            put_item(items, p);
        }
        if let Some(p) = pair(15, out.gap_x, out.gap_y) {
            put_item(items, p);
        }
        Ok(())
    })?;
    let Some(setup) = cts.slot_of_kind(KIND_SETUP) else {
        return Err(WriteError::PageSetup("the file has no page-setup object".into()));
    };
    edit_object(&mut cts, setup, |items| {
        // A file whose setup object has no record yet (a new blank) keeps only items 13 to 15.
        let element = items
            .iter_mut()
            .find(|i| i.id == 4)
            .and_then(|i| match &mut i.value {
                Value::Record(r) => r.iter_mut().find(|i| i.id == 20),
                _ => None,
            })
            .and_then(|i| match &mut i.value {
                Value::List(l) => l.first_mut(),
                _ => None,
            })
            .and_then(|i| match &mut i.value {
                Value::Record(r) => Some(r),
                _ => None,
            });
        let Some(element) = element else {
            return Ok(());
        };
        let keep: Vec<Item> = element
            .iter()
            .find(|i| i.id == 8)
            .and_then(|i| match &i.value {
                Value::Record(r) => Some(r.iter().filter(|i| matches!(i.id, 8 | 9)).cloned().collect()),
                _ => None,
            })
            .unwrap_or_default();
        let mut rec = vec![int(2, out.columns), int(3, out.rows)];
        for (id, v) in [(6, out.gap_x), (7, out.gap_y), (10, out.margin_left), (11, out.margin_top)] {
            if v != 0 {
                rec.push(int(id, v));
            }
        }
        rec.extend(keep);
        rec.sort_by_key(|i| i.id);
        put_item(element, Item { id: 8, class: 17, value: Value::Record(rec) });
        Ok(())
    })?;
    let contents = cts.finish()?;
    super::group::install(input, &contents, &streams.escher)
}
