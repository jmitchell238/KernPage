//! Vertical alignment of existing boxes: write, read back, compare with Publisher's own
//! files (spec 4V).

use pub_format::{Streams, VerticalAlign};
use pub_write::set_vertical_alignment;

fn sample(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("gen/{name}"))
}

fn text_shape(bytes: &[u8]) -> (usize, usize) {
    let d = pub_format::read_bytes(bytes).unwrap();
    for (p, page) in d.pages.iter().enumerate() {
        if let Some(s) = page.shapes.iter().position(|s| s.story.is_some() && s.table.is_none()) {
            return (p, s);
        }
    }
    panic!("no text box");
}

fn valign(bytes: &[u8]) -> VerticalAlign {
    let (p, s) = text_shape(bytes);
    pub_format::read_bytes(bytes).unwrap().pages[p].shapes[s].vertical_align
}

#[kernpage_samples::test]
fn round_trips_on_boxes_and_shapes() {
    for name in ["tb-valign-default.pub", "tb-valign-bottom.pub", "shape-valign-default.pub"] {
        let src = sample(name);
        let (p, s) = text_shape(&src);
        for want in [VerticalAlign::Center, VerticalAlign::Bottom, VerticalAlign::Top] {
            let out = set_vertical_alignment(&src, p, s, want).unwrap();
            assert_eq!(valign(&out), want, "{name}");
        }
    }
}

#[kernpage_samples::test]
fn unchanged_value_is_byte_identical() {
    let src = sample("tb-valign-bottom.pub");
    let (p, s) = text_shape(&src);
    assert_eq!(set_vertical_alignment(&src, p, s, VerticalAlign::Bottom).unwrap(), src);
}

/// Writing center / bottom into the untouched box changes exactly the one MCLD mirror item that
/// Publisher's own file holds at that place (the Contents item is checked in the unit tests).
#[kernpage_samples::test]
fn matches_publishers_own_item() {
    let base = sample("tb-valign-default.pub");
    let (p, s) = text_shape(&base);
    for (target, want) in [
        ("tb-valign-center.pub", VerticalAlign::Center),
        ("tb-valign-bottom.pub", VerticalAlign::Bottom),
    ] {
        let theirs = Streams::from_cfb(&sample(target)).unwrap();
        let out = set_vertical_alignment(&base, p, s, want).unwrap();
        let (got, orig) = (Streams::from_cfb(&out).unwrap(), Streams::from_cfb(&base).unwrap());
        assert_eq!(got.quill.len(), orig.quill.len());
        let diff: Vec<usize> = (0..got.quill.len()).filter(|&i| got.quill[i] != orig.quill[i]).collect();
        assert_eq!(diff.len(), 1, "{target}: {diff:x?}");
        assert_eq!(got.quill[diff[0]], theirs.quill[diff[0]], "{target}");
        assert_eq!(got.escher, orig.escher);
    }
}

