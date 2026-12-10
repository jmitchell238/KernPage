//! Document properties (spec 4ZC): the command and its undo step, saving into a `.pub`, the `.kern`
//! file, the counts and the PDF information.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{from_pub_flowed, Command, DocProperties, Document, Editor, SaveSource};

fn reopen(bytes: &[u8]) -> (SaveSource, Editor) {
    let parsed = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (SaveSource::new(bytes.to_vec(), &parsed, &model, &breaks), Editor::new(model))
}

fn props() -> DocProperties {
    DocProperties {
        title: "Spring Newsletter".into(),
        author: "J. Pastor".into(),
        company: "Napier Church".into(),
        keywords: "spring".into(),
        comments: "\u{4F60}\u{597D} caf\u{e9}".into(),
        ..DocProperties::default()
    }
}

fn set(e: &mut Editor, p: DocProperties) {
    e.execute(Command::SetDocumentProperties { properties: p }).unwrap();
}

#[test]
fn changing_the_properties_is_one_undo_step() {
    let mut e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    set(&mut e, props());
    assert_eq!(e.undo_label(), Some("Document Properties"));
    assert_eq!(e.doc().properties.title, "Spring Newsletter");
    assert!(e.undo());
    assert!(e.doc().properties.is_blank());
    assert!(e.redo());
    assert_eq!(e.doc().properties, props());
    // The same values again make no step.
    let rev = e.revision();
    set(&mut e, props());
    assert_eq!(e.revision(), rev);
}

#[test]
fn a_pub_opened_edited_saved_and_reopened_keeps_the_properties() {
    let bytes = kernpage_samples::read("hello.pub");
    let (src, mut e) = reopen(&bytes);
    assert_eq!(e.doc().properties.author, "user_");
    set(&mut e, props());
    let (out, plan) = src.build(e.doc()).unwrap();
    assert!(plan.properties.is_some());
    let (_, again) = reopen(&out);
    assert_eq!(again.doc().properties, props());
    // Nothing else changed in the document.
    assert_eq!(again.doc().pages.len(), e.doc().pages.len());
}

#[test]
fn an_unchanged_document_plans_no_property_change() {
    let (src, e) = reopen(&kernpage_samples::read("hello.pub"));
    assert!(src.plan(e.doc()).properties.is_none());
}

fn manifest_version(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut m = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut m).unwrap();
    m
}

#[test]
fn the_kern_file_stores_them_as_version_1_15() {
    let mut doc = Document::blank("t", 7_772_400, 10_058_400);
    let plain = write_kern(&doc).unwrap();
    assert!(!manifest_version(&plain).contains("\"properties\""));
    doc.properties = props();
    let bytes = write_kern(&doc).unwrap();
    let m = manifest_version(&bytes);
    assert!(m.contains("\"format_version\":\"1.15\"") && m.contains("\"properties\""), "{m}");
    assert_eq!(read_kern(&bytes).unwrap().properties, props());
}

#[test]
fn counts_words_characters_and_objects() {
    let (_, e) = reopen(&kernpage_samples::read("hello.pub"));
    let s = e.doc().statistics();
    assert_eq!(s.pages, 1);
    assert!(s.words >= 1 && s.characters >= s.words && s.characters_with_spaces >= s.characters);
    assert!(s.text_boxes >= 1);
}

#[test]
fn the_pdf_carries_title_and_author() {
    let (_, mut e) = reopen(&kernpage_samples::read("hello.pub"));
    set(&mut e, props());
    let pdf = kernpage_core::export_pdf(e.doc(), Vec::new());
    let text = String::from_utf8_lossy(&pdf).into_owned();
    assert!(text.contains("/Title") && text.contains("/Author"), "no info dictionary");
}

#[test]
fn a_new_publication_saved_as_pub_carries_the_properties() {
    let mut e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    set(&mut e, props());
    let mut src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, _) = src.build(e.doc()).unwrap();
    assert_eq!(pub_format::read_bytes(&bytes).unwrap().properties.title, "Spring Newsletter");
    // An untouched new publication has no properties, not even the template's placeholder author.
    let e = Editor::new(Document::blank("t", 7_772_400, 10_058_400));
    let mut src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, _) = src.build(e.doc()).unwrap();
    assert_eq!(pub_format::read_bytes(&bytes).unwrap().properties.author, "");
}
