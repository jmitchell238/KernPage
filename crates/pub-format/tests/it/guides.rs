//! Ruler guides (spec 4T.12) read from the Publisher-saved `samples/gen/guide-*.pub`.

use pub_format::GuideAxis::{Horizontal, Vertical};
use pub_format::{Document, RulerGuide};

const PT: u32 = 12_700;

fn doc(name: &str) -> Document {
    pub_format::read_bytes(&kernpage_samples::read(&format!("gen/guide-{name}.pub"))).unwrap()
}

fn g(axis: pub_format::GuideAxis, pt: f64) -> RulerGuide {
    RulerGuide {
        axis,
        position_emu: (pt * f64::from(PT)) as u32,
    }
}

#[kernpage_samples::test]
fn none_has_no_guides() {
    let d = doc("none");
    assert!(d.pages[0].ruler_guides.is_empty());
    assert!(d.masters[0].ruler_guides.is_empty());
    assert!(d.margins_emu.is_some());
}

#[kernpage_samples::test]
fn one_guide_of_each_kind() {
    // COM type 1 (position 144 pt) is a vertical line; type 2 (216 pt) a horizontal one.
    assert_eq!(doc("type1").pages[0].ruler_guides, vec![g(Vertical, 144.0)]);
    assert_eq!(doc("type2").pages[0].ruler_guides, vec![g(Horizontal, 216.0)]);
}

#[kernpage_samples::test]
fn several_guides_vertical_first_ascending() {
    let want = vec![
        g(Vertical, 100.0),
        g(Vertical, 250.5),
        g(Vertical, 400.0),
        g(Horizontal, 50.0),
        g(Horizontal, 300.0),
    ];
    assert_eq!(doc("multi").pages[0].ruler_guides, want);
    // Added out of order, stored sorted within each axis.
    assert_eq!(
        doc("order").pages[0].ruler_guides,
        vec![
            g(Vertical, 100.0),
            g(Vertical, 200.0),
            g(Vertical, 300.0),
            g(Horizontal, 200.0),
            g(Horizontal, 500.0)
        ]
    );
}

#[kernpage_samples::test]
fn guide_at_the_page_origin_has_no_position_item() {
    assert_eq!(
        doc("edges").pages[0].ruler_guides,
        vec![g(Vertical, 0.0), g(Vertical, 612.0), g(Horizontal, 792.0)]
    );
}

#[kernpage_samples::test]
fn master_and_second_page_guides() {
    let d = doc("master");
    assert!(d.pages[0].ruler_guides.is_empty());
    assert_eq!(d.masters[0].ruler_guides, vec![g(Vertical, 72.0), g(Horizontal, 180.0)]);
    let d = doc("page2");
    assert!(d.pages[0].ruler_guides.is_empty());
    assert_eq!(d.pages[1].ruler_guides, vec![g(Vertical, 288.0), g(Horizontal, 144.0)]);
}

#[kernpage_samples::test]
fn moved_and_deleted_guides() {
    assert_eq!(doc("moved").pages[0].ruler_guides, vec![g(Vertical, 300.0)]);
    assert_eq!(doc("deleted").pages[0].ruler_guides, vec![g(Horizontal, 200.0)]);
}

#[kernpage_samples::test]
fn ruler_guides_are_not_margins() {
    // Four ruler guides must not be read as the margin set.
    let d = doc("multi");
    assert_eq!(d.margins_emu, doc("none").margins_emu);
}
