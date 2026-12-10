//! Document properties (spec 4ZC) read from the property-set streams.

use pub_format::props::*;
use pub_format::DocProperties;

fn stream(bytes: &[u8], path: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut cf = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).unwrap();
    if !cf.is_stream(path) {
        return None;
    }
    let mut v = Vec::new();
    cf.open_stream(path).unwrap().read_to_end(&mut v).unwrap();
    Some(v)
}

#[test]
fn the_template_files_author_is_read_and_the_rest_is_empty() {
    let doc = pub_format::read_bytes(&kernpage_samples::read("hello.pub")).unwrap();
    assert_eq!(doc.properties.author, "user_");
    assert!(doc.properties.title.is_empty() && doc.properties.company.is_empty());
    assert!(doc.properties.custom.is_empty());
}

#[test]
fn both_streams_parse_and_serialize_to_the_same_bytes() {
    let bytes = kernpage_samples::read("hello.pub");
    for path in [SUMMARY_STREAM, DOC_SUMMARY_STREAM] {
        let raw = stream(&bytes, path).unwrap();
        let set = PropertySet::parse(&raw).expect("parses");
        assert_eq!(set.to_bytes(), raw, "{path}");
    }
}

#[test]
fn a_file_with_no_property_streams_reads_as_empty() {
    assert_eq!(DocProperties::from_streams(None, None), DocProperties::default());
    assert_eq!(DocProperties::from_streams(Some(b"junk"), Some(&[])), DocProperties::default());
}

#[test]
fn text_with_accents_and_other_scripts_round_trips() {
    for s in ["Plain", "Caf\u{e9} \u{201C}quoted\u{201D} \u{20AC}", "\u{4F60}\u{597D}"] {
        let p = RawProp::text(PID_TITLE, s);
        assert_eq!(p.raw.len() % 4, 0);
        assert_eq!(p.as_text(1252).as_deref(), Some(s));
    }
    assert_eq!(RawProp::text(1, "abc").type_of(), VT_LPSTR);
    assert_eq!(RawProp::text(1, "\u{4F60}").type_of(), VT_LPWSTR);
}

#[test]
fn custom_properties_are_listed_by_name() {
    // A user-defined section: dictionary {2 = "Job"}, property 2 = "A-17".
    let mut dict = Vec::new();
    dict.extend_from_slice(&1u32.to_le_bytes());
    dict.extend_from_slice(&2u32.to_le_bytes());
    dict.extend_from_slice(&4u32.to_le_bytes());
    dict.extend_from_slice(b"Job\0");
    let set = PropertySet {
        byte_order: 0xFFFE,
        version: 0,
        system_id: 0x20206,
        clsid: [0; 16],
        sections: vec![PropSection {
            fmtid: FMTID_CUSTOM,
            props: vec![RawProp { id: 0, raw: dict }, RawProp::i2(1, 1252), RawProp::text(2, "A-17")],
        }],
    };
    let bytes = set.to_bytes();
    let p = DocProperties::from_streams(None, Some(&bytes));
    assert_eq!(p.custom.len(), 1);
    assert_eq!((p.custom[0].name.as_str(), p.custom[0].value.as_str()), ("Job", "A-17"));
}
