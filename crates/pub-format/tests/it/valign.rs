//! Vertical alignment of text boxes and shapes (spec 4V): MCLD frame item 0x218.

use pub_format::VerticalAlign;

fn valign_of(name: &str) -> VerticalAlign {
    let doc = pub_format::read_bytes(&kernpage_samples::read(&format!("gen/{name}")))
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    doc.pages[0]
        .shapes
        .iter()
        .find(|s| s.story.is_some() && s.table.is_none())
        .unwrap_or_else(|| panic!("{name}: no text shape"))
        .vertical_align
}

#[kernpage_samples::test]
fn text_boxes_read_their_vertical_alignment() {
    assert_eq!(valign_of("tb-valign-default.pub"), VerticalAlign::Top);
    assert_eq!(valign_of("tb-valign-top.pub"), VerticalAlign::Top);
    // Set to bottom, saved, set back to top, saved: the Contents item is gone again.
    assert_eq!(valign_of("tb-valign-back-to-top.pub"), VerticalAlign::Top);
    assert_eq!(valign_of("tb-valign-center.pub"), VerticalAlign::Center);
    assert_eq!(valign_of("tb-valign-bottom.pub"), VerticalAlign::Bottom);
}

#[kernpage_samples::test]
fn shapes_read_their_vertical_alignment() {
    assert_eq!(valign_of("shape-valign-default.pub"), VerticalAlign::Top);
    assert_eq!(valign_of("shape-valign-bottom.pub"), VerticalAlign::Bottom);
}

#[test]
fn unknown_values_read_as_top() {
    assert_eq!(VerticalAlign::from_item(3), VerticalAlign::Top);
    assert_eq!(VerticalAlign::from_item(1), VerticalAlign::Center);
}
