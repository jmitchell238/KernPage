//! Drop caps written onto existing paragraphs (spec 4W): the paragraph property block is
//! compared byte for byte with the ones Publisher 2021 saved in `samples/gen/dropcap-*.pub`.

use pub_format::{Color, DropCap};
use pub_write::{set_story_lists, story_records, ListSpan};

fn sample(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("gen/dropcap-{name}.pub"))
}

/// The text story of a sample (its only paragraph).
fn story_of(bytes: &[u8]) -> usize {
    let doc = pub_format::read_bytes(bytes).unwrap();
    doc.pages[0]
        .shapes
        .iter()
        .find(|s| s.story.is_some() && s.table.is_none())
        .and_then(|s| doc.story_numbers().iter().position(|&n| Some(n) == s.story))
        .expect("text story")
}

fn para_record(bytes: &[u8]) -> Vec<u8> {
    let r = story_records(bytes, story_of(bytes)).unwrap();
    assert_eq!(r.paragraphs.len(), 1);
    r.para_records[r.paragraphs[0].record].clone()
}

fn cap_of(bytes: &[u8]) -> Option<DropCap> {
    let doc = pub_format::read_bytes(bytes).unwrap();
    doc.pages[0].shapes.iter().find(|s| s.story.is_some()).unwrap().paragraphs[0].drop_cap.clone()
}

/// Set (or remove) the drop cap of the only paragraph of `src`.
pub fn with_cap(src: &[u8], cap: Option<DropCap>) -> Vec<u8> {
    let story = story_of(src);
    let r = story_records(src, story).unwrap();
    let p = &r.paragraphs[0];
    let mut span = ListSpan::new(p.start, p.end, None);
    span.drop_cap = cap;
    set_story_lists(src, story, &[span]).unwrap()
}

fn dc(lines: u32, raised: u32, letters: u32) -> DropCap {
    DropCap { lines, raised, letters, ..DropCap::dropped(lines) }
}

fn georgia() -> DropCap {
    DropCap { font: Some("Georgia".into()), bold: true, italic: true, ..DropCap::dropped(3) }
}

fn red() -> DropCap {
    DropCap { color: Some(Color::Rgb(192, 0, 0)), ..DropCap::dropped(3) }
}

#[kernpage_samples::test]
fn written_blocks_equal_publishers() {
    let none = sample("none");
    for (name, cap) in [
        ("3lines", dc(3, 0, 1)),
        ("5lines", dc(5, 0, 1)),
        ("span3", dc(3, 0, 3)),
        ("raised", dc(3, 2, 1)),
        ("font", georgia()),
        ("color", red()),
    ] {
        let out = with_cap(&none, Some(cap.clone()));
        assert_eq!(para_record(&out), para_record(&sample(name)), "{name}");
        assert_eq!(cap_of(&out), Some(cap), "{name} re-reads");
    }
}

#[kernpage_samples::test]
fn the_example_block_of_the_spec() {
    let out = with_cap(&sample("none"), Some(dc(3, 0, 1)));
    let rec = para_record(&out);
    let tail = [
        0x08, 0x12, 3, 0, 0x53, 0x1a, 0, 0, 0x56, 0x8a, 0x0a, 0, 0, 0, 0, 0x22, 0, 0, 0, 0,
    ];
    assert!(rec.ends_with(&tail), "{rec:02x?}");
}

#[kernpage_samples::test]
fn remove_and_replace() {
    let none = sample("none");
    assert_eq!(para_record(&with_cap(&none, None)), para_record(&none));
    for name in ["3lines", "raised", "font", "color"] {
        let removed = with_cap(&sample(name), None);
        assert_eq!(cap_of(&removed), None, "{name}");
        assert_eq!(para_record(&removed), para_record(&none), "{name}: all items gone");
    }
    // Change one cap into another.
    let changed = with_cap(&sample("raised"), Some(dc(5, 0, 2)));
    assert_eq!(cap_of(&changed), Some(dc(5, 0, 2)));
    // Publisher's `cleared` file keeps leftovers; an untouched paragraph keeps them.
    let cleared = sample("cleared");
    assert_eq!(para_record(&with_cap(&cleared, None)), para_record(&cleared));
    assert_eq!(cap_of(&with_cap(&cleared, Some(dc(2, 0, 1)))), Some(dc(2, 0, 1)));
}
