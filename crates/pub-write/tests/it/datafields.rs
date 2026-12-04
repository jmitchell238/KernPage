//! Data fields and the data source written into `.pub` files (spec 4T.14), checked against
//! Publisher 2021's own files (research 2026-11-28, `datamerge/` in `KERNPAGE_EXTRA_SAMPLES`)
//! and by reading the result back.

use pub_format::{Document, Field};
use pub_write::{
    add_text_box, set_data_source, set_story_text_with_data_fields, table_name, DataFieldAt,
    DataSourceOut,
};

/// Every Quill chunk as (tag, instance, bytes), in directory order.
fn chunks(file: &[u8]) -> Vec<(String, u16, Vec<u8>)> {
    let q = pub_format::Streams::from_cfb(file).unwrap().quill;
    let mut out = Vec::new();
    let mut block = 0x18usize;
    loop {
        let n = u16::from_le_bytes([q[block + 2], q[block + 3]]) as usize;
        let next = u32::from_le_bytes(q[block + 4..block + 8].try_into().unwrap());
        for i in 0..n {
            let e = &q[block + 8 + 24 * i..block + 32 + 24 * i];
            let off = u32::from_le_bytes(e[16..20].try_into().unwrap()) as usize;
            let len = u32::from_le_bytes(e[20..24].try_into().unwrap()) as usize;
            out.push((
                String::from_utf8_lossy(&e[2..6]).into_owned(),
                u16::from_le_bytes([e[6], e[7]]),
                q[off..off + len].to_vec(),
            ));
        }
        if next == u32::MAX {
            break;
        }
        block = next as usize;
    }
    out
}

fn tokn(file: &[u8], instance: u16) -> Option<Vec<u8>> {
    chunks(file)
        .into_iter()
        .find(|c| c.0 == "TOKN" && c.1 == instance)
        .map(|c| c.2)
}

/// A TOKN with its changing `0e ca xx xx` stamp zeroed (Publisher's value is not understood).
fn without_stamp(mut b: Vec<u8>) -> Vec<u8> {
    let at = b
        .windows(2)
        .position(|w| w == [0x0E, 0xCA])
        .expect("a stamp");
    b[at + 2] = 0;
    b[at + 3] = 0;
    b
}

fn load(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("datamerge/{name}.pub"))
}

/// The data fields of story `k` as `(name, column)`, in text order.
fn fields_of(doc: &Document) -> Vec<(String, usize)> {
    let cols = doc
        .data_source
        .as_ref()
        .map(|d| d.columns.clone())
        .unwrap_or_default();
    doc.pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .flat_map(|s| s.paragraphs.iter().flat_map(|p| p.runs.iter()))
        .filter_map(|r| match &r.field {
            Some(Field::Data(n)) => Some((n.clone(), cols.iter().position(|c| c == n).unwrap_or(99))),
            _ => None,
        })
        .collect()
}

/// The fields of story `k` read from its text: where each `«name»` starts, its length and the
/// column of `columns` it names.
fn story_fields(text: &[u16], columns: &[String]) -> Vec<DataFieldAt> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if text[i] == 0xAB {
            let end = (i..text.len()).find(|&j| text[j] == 0xBB).unwrap();
            let name = String::from_utf16_lossy(&text[i + 1..end]);
            out.push(DataFieldAt {
                cp: i,
                len: end + 1 - i,
                column: columns.iter().position(|c| *c == name).unwrap(),
            });
            i = end;
        }
        i += 1;
    }
    out
}

const SAMPLES: [&str; 14] = [
    "dm-f-kids",
    "dm-f-date_label",
    "dm-2f",
    "dm-2same",
    "dm-g1b",
    "dm-g2b",
    "dm-g3a",
    "dm-g3b",
    "dm-g4",
    "dm-g5",
    "dm-g9",
    "dm-h1",
    "dm-h2",
    "dm-h3",
];

#[kernpage_samples::test]
fn the_field_table_is_what_publisher_writes() {
    for name in SAMPLES {
        let file = load(name);
        let doc = pub_format::read_bytes(&file).unwrap();
        let columns = doc.data_source.as_ref().unwrap().columns.clone();
        let rec = pub_write::story_records(&file, 0).unwrap();
        let fields = story_fields(&rec.text, &columns);
        assert!(!fields.is_empty(), "{name}");
        let text = String::from_utf16_lossy(&rec.text).replace('\r', "\n");
        // Rewrite the story with the same text and fields: the table is built, not copied.
        let ours = set_story_text_with_data_fields(&file, 0, &text, &fields).unwrap();
        assert_eq!(
            without_stamp(tokn(&ours, 0).unwrap()),
            without_stamp(tokn(&file, 0).unwrap()),
            "{name}: TOKN"
        );
        let d = pub_format::read_bytes(&ours).unwrap();
        assert_eq!(fields_of(&d), fields_of(&doc), "{name}: fields read back");
    }
}

fn source(columns: &[&str]) -> DataSourceOut {
    DataSourceOut {
        path: r"C:\Data\people.txt".into(),
        columns: columns.iter().map(|c| (*c).to_owned()).collect(),
        merge_type: 2,
    }
}

#[kernpage_samples::test]
fn a_new_source_reads_back() {
    let blank = kernpage_samples::read("blank.pub");
    assert!(pub_format::read_bytes(&blank).unwrap().data_source.is_none());
    let s = source(&["name", "city", "phone"]);
    let out = set_data_source(&blank, Some(&s)).unwrap();
    let d = pub_format::read_bytes(&out).unwrap().data_source.unwrap();
    assert_eq!(d.path, s.path);
    assert_eq!(d.columns, s.columns);
    assert_eq!(d.merge_type, 2);
    assert_eq!(d.table, "people.tx#");
    // Again with other columns: the same objects are rewritten.
    let s2 = source(&["a", "b", "c", "d", "e", "f", "g", "h", "i"]);
    let out2 = set_data_source(&out, Some(&s2)).unwrap();
    let d2 = pub_format::read_bytes(&out2).unwrap().data_source.unwrap();
    assert_eq!(d2.columns, s2.columns);
    // Disconnecting gives back what a file without a source has.
    let off = set_data_source(&out2, None).unwrap();
    assert!(pub_format::read_bytes(&off).unwrap().data_source.is_none());
    let (a, b) = (
        pub_format::read_bytes(&off).unwrap(),
        pub_format::read_bytes(&blank).unwrap(),
    );
    assert_eq!(a.pages.len(), b.pages.len());
}

#[kernpage_samples::test]
fn table_names_follow_publisher() {
    assert_eq!(table_name(r"C:\x\lessons-tab.txt"), "lessons-tab.tx#");
    assert_eq!(table_name(r"C:\x\lessons.csv"), "lessons.cs#");
    assert_eq!(table_name(r"C:\x\people.tab"), "");
}

#[kernpage_samples::test]
fn fields_in_new_and_existing_text_read_back() {
    let blank = kernpage_samples::read("blank.pub");
    let s = source(&["name", "city", "phone"]);
    let with_source = set_data_source(&blank, Some(&s)).unwrap();
    let text = "Hello \u{ab}city\u{bb}, \u{ab}name\u{bb}!";
    let b = add_text_box(&with_source, 0, 72.0, 72.0, 216.0, 36.0, text).unwrap();
    let story = pub_format::read_bytes(&b).unwrap().stories.len() - 1;
    let u: Vec<u16> = text.encode_utf16().collect();
    let fields = story_fields(&u, &s.columns);
    assert_eq!(fields.iter().map(|f| f.column).collect::<Vec<_>>(), [1, 0]);
    let b = set_story_text_with_data_fields(&b, story, text, &fields).unwrap();
    let doc = pub_format::read_bytes(&b).unwrap();
    assert_eq!(fields_of(&doc), [("city".into(), 1), ("name".into(), 0)]);
    // Change the text of that story: one field gone, one more column used.
    let text2 = "\u{ab}phone\u{bb} / \u{ab}name\u{bb} / \u{ab}name\u{bb}";
    let u2: Vec<u16> = text2.encode_utf16().collect();
    let b2 = set_story_text_with_data_fields(&b, story, text2, &story_fields(&u2, &s.columns)).unwrap();
    let doc2 = pub_format::read_bytes(&b2).unwrap();
    assert_eq!(
        fields_of(&doc2),
        [("phone".into(), 2), ("name".into(), 0), ("name".into(), 0)]
    );
    // The fields go: no table is left behind.
    let b3 = set_story_text_with_data_fields(&b2, story, "plain", &[]).unwrap();
    assert!(tokn(&b3, story as u16).is_none());
    assert!(fields_of(&pub_format::read_bytes(&b3).unwrap()).is_empty());
    // A field that does not match its text is refused.
    let bad = DataFieldAt { cp: 1, len: 4, column: 0 };
    assert!(set_story_text_with_data_fields(&b, story, text, &[bad]).is_err());
}

#[kernpage_samples::test]
fn editing_a_sample_story_keeps_other_stories_fields() {
    let file = load("dm-2box");
    let doc = pub_format::read_bytes(&file).unwrap();
    let cols = doc.data_source.as_ref().unwrap().columns.clone();
    let rec = pub_write::story_records(&file, 1).unwrap();
    let text = format!("{}!", String::from_utf16_lossy(&rec.text).replace('\r', "\n").trim_end());
    let u: Vec<u16> = text.encode_utf16().collect();
    let out = set_story_text_with_data_fields(&file, 1, &text, &story_fields(&u, &cols)).unwrap();
    assert_eq!(
        fields_of(&pub_format::read_bytes(&out).unwrap()),
        fields_of(&doc)
    );
    assert_eq!(tokn(&out, 0), tokn(&file, 0), "story 0 keeps its table");
}
