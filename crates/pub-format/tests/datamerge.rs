//! Data fields and the data source of a publication, read from Publisher-made samples
//! (research 2026-11-28). The samples live outside the repository (`datamerge/` in the folder
//! `KERNPAGE_EXTRA_SAMPLES` names); a test that needs one is skipped when it is missing.

use pub_format::{Document, Field, TextRun};

fn load(name: &str) -> Document {
    let rel = format!("datamerge/{name}.pub");
    pub_format::read_bytes(&kernpage_samples::read(&rel)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn runs(doc: &Document) -> Vec<TextRun> {
    doc.pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .flat_map(|s| s.paragraphs.iter().flat_map(|p| p.runs.iter().cloned()))
        .collect()
}

fn fields(doc: &Document) -> Vec<(String, String)> {
    runs(doc)
        .into_iter()
        .filter_map(|r| match r.field {
            Some(Field::Data(n)) => Some((n, r.text)),
            _ => None,
        })
        .collect()
}

#[kernpage_samples::test]
fn a_field_shows_its_code_and_names_its_column() {
    let doc = load("dm-f-kids");
    assert_eq!(fields(&doc), [("kids".to_owned(), "\u{ab}kids\u{bb}".to_owned())]);
    // The text around the field is ordinary text.
    let doc = load("dm-view-true");
    assert_eq!(fields(&doc).len(), 1);
    assert!(runs(&doc).iter().any(|r| r.field.is_none() && r.text.starts_with("Hi ")));
}

#[kernpage_samples::test]
fn the_first_column_is_a_field_too() {
    let doc = load("dm-f-date_label");
    assert_eq!(fields(&doc).len(), 1);
    assert_eq!(fields(&doc)[0].0, "date_label");
}

#[kernpage_samples::test]
fn two_fields_in_one_story_stay_two() {
    let doc = load("dm-2f");
    let f = fields(&doc);
    assert_eq!(f.len(), 2, "{f:?}");
    assert!(f.iter().all(|(n, t)| *t == format!("\u{ab}{n}\u{bb}")));
    let same = fields(&load("dm-2same"));
    assert_eq!(same.len(), 2);
    assert_eq!(same[0].0, same[1].0);
}

#[kernpage_samples::test]
fn the_data_source_gives_path_and_column_names() {
    let doc = load("dm-src-t2");
    let src = doc.data_source.expect("a connected source");
    assert!(src.path.ends_with("lessons-tab.txt"), "{}", src.path);
    assert_eq!(src.columns, ["date_label", "month_label", "lesson_title", "kids", "adults"]);
    assert_eq!(src.merge_type, 2);
    assert_eq!(src.table, "lessons-tab.tx#");
}

#[kernpage_samples::test]
fn a_file_with_no_source_has_none() {
    let bytes = kernpage_samples::read("datamerge/dm-f-kids.pub");
    let doc = pub_format::read_bytes(&bytes).unwrap();
    // dm-f-kids was saved with a source too; the plain blank file has none.
    let blank = kernpage_samples::find("hello-moved.pub")
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| pub_format::read_bytes(&b).unwrap());
    assert!(doc.data_source.is_some() || blank.is_none());
    if let Some(b) = blank {
        assert!(b.data_source.is_none());
    }
}
