//! Drop caps (spec 4W) read from the Publisher-saved `samples/gen/dropcap-*.pub`.

use pub_format::{Color, DropCap};

fn cap(name: &str) -> Option<DropCap> {
    let doc = pub_format::read_bytes(&kernpage_samples::read(&format!("gen/dropcap-{name}.pub"))).unwrap();
    let s = doc.pages[0]
        .shapes
        .iter()
        .find(|s| s.story.is_some() && s.table.is_none())
        .expect("text box");
    assert_eq!(s.paragraphs.len(), 1, "{name}");
    s.paragraphs[0].drop_cap.clone()
}

fn dc(lines: u32, raised: u32, letters: u32) -> DropCap {
    DropCap { lines, raised, letters, ..DropCap::dropped(lines) }
}

#[kernpage_samples::test]
fn none_and_cleared_have_no_drop_cap() {
    assert_eq!(cap("none"), None);
    // Publisher's Clear leaves the font and colour items behind without item 0x208.
    assert_eq!(cap("cleared"), None);
}

#[kernpage_samples::test]
fn sizes_spans_and_raised() {
    assert_eq!(cap("3lines"), Some(dc(3, 0, 1)));
    assert_eq!(cap("5lines"), Some(dc(5, 0, 1)));
    assert_eq!(cap("span3"), Some(dc(3, 0, 3)));
    assert_eq!(cap("raised"), Some(dc(3, 2, 1)));
}

#[kernpage_samples::test]
fn font_bold_italic_and_colour() {
    let f = cap("font").unwrap();
    assert_eq!((f.lines, f.font.as_deref(), f.bold, f.italic), (3, Some("Georgia"), true, true));
    assert_eq!(f.color, None);
    let c = cap("color").unwrap();
    assert_eq!(c.color, Some(Color::Rgb(192, 0, 0)));
    assert_eq!((c.font, c.bold, c.italic), (None, false, false));
}
