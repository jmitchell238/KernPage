//! Text margins of existing boxes: write, read back, and compare with Publisher's own files
//! (spec 4U).

use pub_format::Streams;
use pub_write::set_text_margins;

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

fn margins(bytes: &[u8]) -> [u32; 4] {
    let (p, s) = text_shape(bytes);
    pub_format::read_bytes(bytes).unwrap().pages[p].shapes[s].inset_emu
}

const ALL: [u32; 4] = [91_440, 182_880, 274_320, 365_760];

#[kernpage_samples::test]
fn margins_round_trip_on_boxes_and_shapes() {
    for name in ["tb-margins-default.pub", "tb-margins-zero.pub", "shape-margins-all.pub", "tb-margins-all.pub"] {
        let src = sample(name);
        let (p, s) = text_shape(&src);
        for want in [
            [0; 4],
            ALL,
            [91_440, 45_720, 91_440, 45_720],
            [36_576; 4],
            [12_700, 25_400, 0, 91_440],
        ] {
            let out = set_text_margins(&src, p, s, want).unwrap();
            assert_eq!(margins(&out), want, "{name}");
            // And the file is still a well-formed publication with the same shapes.
            let (a, b) = (pub_format::read_bytes(&src).unwrap(), pub_format::read_bytes(&out).unwrap());
            assert_eq!(a.pages[p].shapes.len(), b.pages[p].shapes.len(), "{name}");
        }
    }
}

#[kernpage_samples::test]
fn unchanged_margins_are_byte_identical() {
    let src = sample("tb-margins-all.pub");
    let (p, s) = text_shape(&src);
    assert_eq!(set_text_margins(&src, p, s, ALL).unwrap(), src);
}

/// Setting the values of Publisher's "all" file on its untouched box gives the same shape
/// property table, drawing lengths and frame items.
#[kernpage_samples::test]
fn matches_publishers_own_margin_change() {
    for (base, target) in [
        ("tb-margins-default.pub", "tb-margins-all.pub"),
        ("tb-margins-default.pub", "tb-margins-left.pub"),
        ("tb-margins-default.pub", "tb-margins-escher-defaults.pub"),
        ("tb-margins-default.pub", "tb-margins-zero.pub"),
        ("tb-margins-all.pub", "tb-margins-default.pub"),
    ] {
        let (src, want) = (sample(base), sample(target));
        let (p, s) = text_shape(&src);
        let out = set_text_margins(&src, p, s, margins(&want)).unwrap();
        let (got, exp) = (Streams::from_cfb(&out).unwrap(), Streams::from_cfb(&want).unwrap());
        assert_eq!(got.escher, exp.escher, "{base} -> {target}: Escher stream");
        assert_eq!(got.quill.len(), exp.quill.len());
        // The text engine stream differs only where every save changes it (spec 4U.1; each is a 4-byte value).
        let diff: Vec<usize> = (0..got.quill.len()).filter(|&i| got.quill[i] != exp.quill[i]).collect();
        assert!(
            diff.iter().all(|i| [0x21B, 0x397, 0x43D1, 0x4E55].iter().any(|b| (*b..*b + 4).contains(i))),
            "{base} -> {target}: unexpected Quill differences {diff:x?}"
        );
    }
}
