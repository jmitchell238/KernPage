//! The data source of a publication (spec 4T.14): the kind-84 object of `Contents` with the
//! path of the data file, its table name, a connection string, and two small children, a list
//! of the column names (kind 93) and a column count (kind 132).
//!
//! Publisher reads only tab-separated text as real columns, so the caller points the source at a
//! tab-separated file; the path is written as given.

use super::group::{index_entry, install, Cts};
use super::masters::{items, ref_item, string_item};
use super::pagesetup::{edit_object, enc_block, put_item};
use super::{Result, WriteError};
use pub_format::items::{Item, Value};
use pub_format::Streams;

const KIND_DATA_SOURCE: u64 = 84;
const KIND_COLUMN_NAMES: u16 = 93;
const KIND_COLUMN_COUNT: u16 = 132;

/// The source of a publication's data fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSourceOut {
    /// The absolute path of the data file (tab-separated text).
    pub path: String,
    /// The column names, in file order.
    pub columns: Vec<String>,
    /// 2 = one copy per row, 3 = repeating area, 4 = email.
    pub merge_type: u8,
}

fn fail<T>(m: impl Into<String>) -> Result<T> {
    Err(WriteError::DataSource(m.into()))
}

fn int_item(id: u16, class: u8, v: usize) -> Item {
    Item {
        id,
        class,
        value: Value::Int(v as u64),
    }
}

fn raw_item(id: u16, bytes: Vec<u8>) -> Item {
    Item {
        id,
        class: 16,
        value: Value::Raw(bytes),
    }
}

/// Item 11 of the object: 30 empty entries behind a 16-byte header (as Publisher writes it).
fn item11() -> Vec<u8> {
    let mut v = vec![
        0x16, 0x00, 0x74, 0x01, 0x00, 0x00, 0x04, 0x00, 0x1e, 0x00, 0x00, 0x00, 0x01, 0x00, 0x68, 0x01,
    ];
    for _ in 0..30 {
        v.extend_from_slice(&[0x04, 0, 0x04, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]);
    }
    v
}

/// Item 12: four 8-byte entries whose values differ from file to file (they do not matter to
/// Publisher: files that differ only here open the same); these are the ones of a file
/// Publisher 2021 wrote.
const ITEM12: [u8; 64] = [
    0x15, 0x00, 0x3c, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x00, 0x00, 0x01, 0x00, 0x30, 0x00,
    0x03, 0x00, 0x04, 0x00, 0x7d, 0x4e, 0x10, 0xc9, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x04, 0x00,
    0x34, 0x33, 0xf5, 0x77, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x04, 0x00, 0x18, 0xd8, 0x9e, 0xae,
    0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x04, 0x00, 0xd2, 0x6b, 0xb1, 0xed, 0x00, 0x00, 0x00, 0x00,
];

/// The OLE DB connection text Publisher writes (the folder of the data file after `Data Source=`;
/// it keeps only the first 511 characters).
fn connection(path: &str) -> String {
    let dir = match path.rfind(['\\', '/']) {
        Some(i) => &path[..i],
        None => "",
    };
    let s = format!(
        "Provider=Microsoft.ACE.OLEDB.12.0;User ID=Admin;Data Source={dir};Mode=Share Deny None;\
         Extended Properties=\"HDR=YES;\";Jet OLEDB:System database=\"\";Jet OLEDB:Registry Path=\"\";\
         Jet OLEDB:Engine Type=96;Jet OLEDB:Database Locking Mode=0;Jet OLEDB:Global Partial Bulk Ops=2;\
         Jet OLEDB:Global Bulk Transactions=1;Jet OLEDB:New Database Password=\"\";\
         Jet OLEDB:Create System Database=False;Jet OLEDB:Encrypt Database=False;\
         Jet OLEDB:Don't Copy Locale on Compact=False;Jet OLEDB:Compact Without Replica Repair=False;"
    );
    s.encode_utf16().take(511).map(|u| char::from_u32(u32::from(u)).unwrap_or(' ')).collect()
}

/// The table name Publisher gives a data file: its name with the last character replaced by `#`;
/// a `.tab` file has none.
pub fn table_name(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    if name.to_ascii_lowercase().ends_with(".tab") {
        return String::new();
    }
    let mut chars: Vec<char> = name.chars().collect();
    if let Some(last) = chars.last_mut() {
        *last = '#';
    }
    chars.into_iter().collect()
}

fn column_names_block(columns: &[String]) -> Result<Vec<u8>> {
    let list: Vec<Item> = columns
        .iter()
        .map(|c| Item {
            id: 0,
            class: 17,
            value: Value::Record(vec![int_item(1, 3, 0), string_item(2, c)]),
        })
        .collect();
    enc_block(&[
        int_item(1, 4, columns.len()),
        Item {
            id: 2,
            class: 20,
            value: Value::List(list),
        },
    ])
}

fn count_block(n: usize) -> Result<Vec<u8>> {
    enc_block(&[int_item(1, 3, n)])
}

/// Connect the publication to `source` (`Some`) or disconnect it (`None`). A file that already
/// has a source keeps its two helper objects and gets their contents replaced; a file without
/// one gets them added. Disconnecting removes the helpers and empties the data-source object, as
/// in a publication that never had one. Fields in the text are not touched here.
pub fn set_data_source(input: &[u8], source: Option<&DataSourceOut>) -> Result<Vec<u8>> {
    let streams = Streams::from_cfb(input)?;
    let mut cts = Cts::parse(&streams.contents)?;
    let Some(slot) = cts.slot_of_kind(KIND_DATA_SOURCE) else {
        return fail("the file has no data-source object");
    };
    let old = items(&cts, slot)?;
    let old_ref = |id: u16| -> Option<usize> {
        old.iter()
            .find(|i| i.id == id)
            .and_then(Item::as_int)
            .map(|v| v as usize)
            .filter(|&s| s < cts.entries.len())
    };
    let (names_slot, count_slot) = (old_ref(7), old_ref(13));
    let Some(src) = source else {
        let gone: Vec<usize> = [names_slot, count_slot].into_iter().flatten().collect();
        edit_object(&mut cts, slot, |it| {
            it.retain(|i| !matches!(i.id, 1..=4 | 6..=13 | 18));
            Ok(())
        })?;
        // the object's index entry has item 11 = 17 only while a source is connected
        set_entry_item11(&mut cts.entries[slot], None);
        for g in gone {
            remove_slot(&mut cts, g)?;
        }
        let contents = cts.finish()?;
        return install(input, &contents, &streams.escher);
    };
    if src.columns.is_empty() {
        return fail("a data source needs at least one column");
    }
    if src.path.is_empty() {
        return fail("the data source has no path");
    }
    set_entry_item11(&mut cts.entries[slot], Some(17));
    let names = column_names_block(&src.columns)?;
    let count = count_block(src.columns.len())?;
    let (names_slot, count_slot) = match (names_slot, count_slot) {
        (Some(n), Some(c)) => {
            for (s, b) in [(n, &names), (c, &count)] {
                let off = cts.offset(s)?;
                let len = super::group::rd(&cts.blocks, off)? as usize;
                cts.splice(off, len, b)?;
            }
            (n, c)
        }
        (None, None) => {
            let (id, at) = cts.tail()?;
            let ins: Vec<u8> = names.iter().chain(&count).copied().collect();
            cts.blocks.splice(at..at, ins.iter().copied());
            cts.shift(at, true, ins.len() as isize)?;
            cts.insert_entries(
                id,
                vec![
                    index_entry(KIND_COLUMN_NAMES, slot as u32, 258, true, 1),
                    index_entry(KIND_COLUMN_COUNT, slot as u32, 258, true, 17),
                ],
            )?;
            cts.set_int(id, 4, at)?;
            cts.set_int(id + 1, 4, at + names.len())?;
            (id, id + 1)
        }
        _ => return fail("the data-source object has a column list but no column count (or the reverse)"),
    };
    let columns_changed = old
        .iter()
        .find(|i| i.id == 7)
        .is_none_or(|_| !same_columns(&cts, &old, &src.columns));
    edit_object(&mut cts, slot, |it| {
        put_item(it, string_item(1, &src.path));
        let table = table_name(&src.path);
        if table.is_empty() {
            it.retain(|i| i.id != 2);
        } else {
            put_item(it, string_item(2, &table));
        }
        put_item(it, string_item(3, &connection(&src.path)));
        // (5 in every file Publisher wrote, whatever the number of columns)
        put_item(it, int_item(4, 4, 5));
        put_item(it, int_item(6, 4, 1));
        put_item(it, ref_item(7, names_slot));
        put_item(it, raw_item(11, item11()));
        put_item(it, raw_item(12, ITEM12.to_vec()));
        put_item(it, ref_item(13, count_slot));
        put_item(it, int_item(18, 4, usize::from(src.merge_type)));
        if columns_changed {
            // a filter or sort names columns by position
            it.retain(|i| !matches!(i.id, 8 | 9));
        }
        Ok(())
    })?;
    let contents = cts.finish()?;
    install(input, &contents, &streams.escher)
}

/// Item 11 of the object's index entry (the last item of the entry): Publisher writes 17 on the
/// data-source object while a source is connected and leaves it out otherwise (c: Publisher
/// refuses a file whose source was removed but whose entry still has it).
fn set_entry_item11(entry: &mut Vec<u8>, value: Option<u16>) {
    let n = entry.len();
    if n >= 10 && entry[n - 4] == 0x0B && entry[n - 3] == 0x18 {
        entry.truncate(n - 4);
    }
    if let Some(v) = value {
        entry.extend_from_slice(&[0x0B, 0x18]);
        entry.extend_from_slice(&v.to_le_bytes());
    }
    let len = (entry.len() - 2) as u32;
    entry[2..6].copy_from_slice(&len.to_le_bytes());
}

/// True when the column list the old object points at holds exactly `columns`.
fn same_columns(cts: &Cts, old: &[Item], columns: &[String]) -> bool {
    let Some(slot) = old.iter().find(|i| i.id == 7).and_then(Item::as_int) else {
        return false;
    };
    let Ok(list) = items(cts, slot as usize) else {
        return false;
    };
    let Some(Value::List(recs)) = list.iter().find(|i| i.id == 2).map(|i| &i.value) else {
        return false;
    };
    let names: Vec<String> = recs
        .iter()
        .filter_map(|r| match &r.value {
            Value::Record(f) => f.iter().find(|i| i.id == 2),
            _ => None,
        })
        .filter_map(|i| match &i.value {
            Value::Raw(b) => Some(
                String::from_utf16_lossy(
                    &b.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect::<Vec<_>>(),
                )
                .trim_end_matches('\0')
                .to_owned(),
            ),
            _ => None,
        })
        .collect();
    names == columns
}

/// Remove one object: its block and its index entry (the slot stays empty, or goes when it is
/// the last).
fn remove_slot(cts: &mut Cts, slot: usize) -> Result<()> {
    let off = cts.offset(slot)?;
    let len = super::group::rd(&cts.blocks, off)? as usize;
    cts.entries[slot] = super::pages::EMPTY_SLOT.to_vec();
    cts.splice(off, len, &[])?;
    if let Some(mut font) = cts.font_slot_opt()? {
        while font > 0 && cts.entries[font - 1] == super::pages::EMPTY_SLOT {
            let fp = cts.parent(font)?;
            cts.entries.remove(font - 1);
            cts.repoint(fp, font, font - 1)?;
            font -= 1;
        }
    }
    while cts.entries.last().is_some_and(|e| *e == super::pages::EMPTY_SLOT) {
        cts.entries.pop();
    }
    Ok(())
}
