//! Document properties written into `samples/hello.pub` (spec 4ZC).

use pub_format::props::*;
use pub_format::DocProperties;
use pub_write::set_properties;
use std::io::{Cursor, Read};

fn stream(bytes: &[u8], path: &str) -> Vec<u8> {
    let mut cf = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
    let mut v = Vec::new();
    cf.open_stream(path).unwrap().read_to_end(&mut v).unwrap();
    v
}

fn filled() -> DocProperties {
    DocProperties {
        title: "Spring Newsletter".into(),
        subject: "Church news".into(),
        author: "J. Pastor".into(),
        manager: "Deacon".into(),
        company: "Napier Church".into(),
        category: "Newsletters".into(),
        keywords: "spring, news".into(),
        comments: "Caf\u{e9} \u{4F60}\u{597D}".into(),
        ..DocProperties::default()
    }
}

#[test]
fn every_field_is_written_and_read_back() {
    let out = set_properties(&kernpage_samples::read("hello.pub"), &filled()).unwrap();
    let doc = pub_format::read_bytes(&out).unwrap();
    assert_eq!(doc.properties, filled());
}

#[test]
fn the_publication_itself_is_untouched() {
    let src = kernpage_samples::read("hello.pub");
    let out = set_properties(&src, &filled()).unwrap();
    for path in ["/Contents", "/Escher/EscherStm", "/Quill/QuillSub/CONTENTS"] {
        assert_eq!(stream(&src, path), stream(&out, path), "{path}");
    }
}

#[test]
fn properties_we_do_not_understand_are_kept() {
    let src = kernpage_samples::read("hello.pub");
    let before_sum = PropertySet::parse(&stream(&src, SUMMARY_STREAM)).unwrap();
    let before_doc = PropertySet::parse(&stream(&src, DOC_SUMMARY_STREAM)).unwrap();
    let out = set_properties(&src, &filled()).unwrap();
    let after_sum = PropertySet::parse(&stream(&out, SUMMARY_STREAM)).unwrap();
    let after_doc = PropertySet::parse(&stream(&out, DOC_SUMMARY_STREAM)).unwrap();
    // The thumbnail, code page, application version and flags are byte for byte the same.
    for (b, a, ids) in [(&before_sum, &after_sum, vec![1u32, 17]), (&before_doc, &after_doc, vec![1, 11, 16, 19, 22, 23])] {
        for sec in &b.sections {
            let new = a.section(&sec.fmtid).unwrap();
            for id in &ids {
                assert_eq!(sec.get(*id), new.get(*id), "property {id}");
            }
        }
    }
    assert_eq!(before_sum.system_id, after_sum.system_id);
}

#[test]
fn a_foreign_property_and_a_custom_section_survive_a_change() {
    let src = kernpage_samples::read("hello.pub");
    // Put an unknown property into the summary section and a whole custom section into the other.
    let mut sum = PropertySet::parse(&stream(&src, SUMMARY_STREAM)).unwrap();
    sum.section_mut(&FMTID_SUMMARY).props.push(RawProp { id: 99, raw: vec![3, 0, 0, 0, 7, 0, 0, 0] });
    let mut doc = PropertySet::parse(&stream(&src, DOC_SUMMARY_STREAM)).unwrap();
    doc.sections.push(PropSection { fmtid: FMTID_CUSTOM, props: vec![RawProp::i2(1, 1252), RawProp::text(2, "kept")] });
    let mut cf = cfb::CompoundFile::open(Cursor::new(src.clone())).unwrap();
    {
        use std::io::{Seek, SeekFrom, Write};
        for (p, set) in [(SUMMARY_STREAM, &sum), (DOC_SUMMARY_STREAM, &doc)] {
            let data = set.to_bytes();
            let mut s = cf.open_stream(p).unwrap();
            s.set_len(data.len() as u64).unwrap();
            s.seek(SeekFrom::Start(0)).unwrap();
            s.write_all(&data).unwrap();
        }
    }
    cf.flush().unwrap();
    let seeded = cf.into_inner().into_inner();

    let out = set_properties(&seeded, &filled()).unwrap();
    let s = PropertySet::parse(&stream(&out, SUMMARY_STREAM)).unwrap();
    assert_eq!(s.section(&FMTID_SUMMARY).unwrap().get(99).unwrap().raw, vec![3, 0, 0, 0, 7, 0, 0, 0]);
    let d = PropertySet::parse(&stream(&out, DOC_SUMMARY_STREAM)).unwrap();
    assert_eq!(d.section(&FMTID_CUSTOM).unwrap().text(2), "kept");
    // And clearing a field removes just that property.
    let cleared = set_properties(&out, &DocProperties { title: String::new(), ..filled() }).unwrap();
    let s = PropertySet::parse(&stream(&cleared, SUMMARY_STREAM)).unwrap();
    let sec = s.section(&FMTID_SUMMARY).unwrap();
    assert!(sec.get(PID_TITLE).is_none() && sec.get(99).is_some());
}

#[test]
fn a_generated_publication_takes_properties_and_still_opens() {
    let blank = pub_write::new_publication(&pub_write::NewPublication::letter(1)).unwrap();
    let out = set_properties(&blank, &filled()).unwrap();
    let doc = pub_format::read_bytes(&out).unwrap();
    assert_eq!(doc.properties.title, "Spring Newsletter");
    assert_eq!(doc.pages.len(), 1);
}
