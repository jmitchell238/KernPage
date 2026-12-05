//! Writing character spacing (spec 4X) onto the Publisher-saved `samples/gen/spacing-*.pub`.

use pub_format::{Caps, CharSpacing, Script, TextRun};
use pub_write::{set_story_format, CharFormat, CharSpan};
use std::path::PathBuf;

fn gen(name: &str) -> Vec<u8> {
    std::fs::read(kernpage_samples::resolve(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../samples/gen/spacing-{name}.pub")),
    ))
    .unwrap()
}

fn story(bytes: &[u8]) -> (usize, usize) {
    let doc = pub_format::read_bytes(bytes).unwrap();
    let i = doc
        .stories
        .iter()
        .position(|t| t.contains("Character spacing"))
        .unwrap();
    (i, doc.stories[i].encode_utf16().count())
}

fn fmt(spacing: CharSpacing) -> CharFormat {
    CharFormat {
        bold: false,
        italic: false,
        underline: false,
        script: Script::Normal,
        caps: Caps::None,
        size_pt: 10.0,
        font: "Calibri".into(),
        color: None,
        scheme_color: None,
        spacing,
    }
}

fn runs(bytes: &[u8]) -> Vec<TextRun> {
    let doc = pub_format::read_bytes(bytes).unwrap();
    doc.pages[0]
        .shapes
        .iter()
        .flat_map(|s| s.paragraphs.iter())
        .flat_map(|p| p.runs.iter())
        .filter(|r| !r.text.replace('\r', "").is_empty())
        .cloned()
        .collect()
}

fn sp(tracking: f32, scaling: f32, kerning: f32, pair: f32) -> CharSpacing {
    CharSpacing {
        tracking_pct: tracking,
        scaling_pct: scaling,
        kerning_pt: kerning,
        pair_kern_pt: pair,
    }
}

/// Write `spacing` over all the text of `base`.
fn write_all(base: &[u8], spacing: CharSpacing) -> Vec<u8> {
    let (st, len) = story(base);
    set_story_format(
        base,
        st,
        &[CharSpan {
            start: 0,
            end: len,
            format: fmt(spacing),
        }],
        &[],
    )
    .unwrap()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Writing a sample's values into the plain sample gives the same spacing items Publisher saved.
#[kernpage_samples::test]
fn written_items_match_publisher_bytes() {
    let none = gen("none");
    let cases: [(&str, CharSpacing, Vec<u8>); 7] = [
        (
            "very-tight",
            sp(75.0, 100.0, 0.0, 14.0),
            vec![0x1f, 0x1a, 0xee, 0x02],
        ),
        (
            "very-loose",
            sp(125.0, 100.0, 0.0, 14.0),
            vec![0x1f, 0x1a, 0xe2, 0x04],
        ),
        (
            "scale-150",
            sp(100.0, 150.0, 0.0, 14.0),
            vec![0x20, 0x1a, 0xdc, 0x05],
        ),
        (
            "kern-minus1",
            sp(100.0, 100.0, -1.0, 14.0),
            vec![0x1b, 0x22, 0x64, 0xce, 0xff, 0xff],
        ),
        (
            "kern-plus2",
            sp(100.0, 100.0, 2.0, 14.0),
            vec![0x1b, 0x22, 0x38, 0x63, 0x00, 0x00],
        ),
        (
            "autokern-8",
            sp(100.0, 100.0, 0.0, 8.0),
            vec![0x18, 0x22, 0xe0, 0x8c, 0x01, 0x00],
        ),
        (
            "all",
            sp(120.0, 90.0, 1.5, 14.0),
            [
                &[0x1b, 0x22][..],
                &19_050i32.to_le_bytes()[..],
                &[0x1f, 0x1a, 0xb0, 0x04, 0x20, 0x1a, 0x84, 0x03],
            ]
            .concat(),
        ),
    ];
    for (name, spacing, bytes) in cases {
        let sample = gen(name);
        assert!(
            contains(&sample, &bytes),
            "{name}: Publisher's file lacks {bytes:02x?}"
        );
        let out = write_all(&none, spacing);
        assert!(
            contains(&out, &bytes),
            "{name}: written file lacks {bytes:02x?}"
        );
        assert_eq!(
            runs(&out).iter().map(|r| r.spacing).collect::<Vec<_>>(),
            runs(&sample).iter().map(|r| r.spacing).collect::<Vec<_>>(),
            "{name}"
        );
    }
}

#[kernpage_samples::test]
fn returning_to_defaults_removes_the_items() {
    let all = gen("all");
    let out = write_all(&all, CharSpacing::default());
    assert!(runs(&out)
        .iter()
        .all(|r| r.spacing == CharSpacing::default()));
    let tracking = [0x1f, 0x1a, 0xb0, 0x04];
    assert!(!contains(&out, &tracking));
    assert!(runs(&gen("none"))
        .iter()
        .all(|r| r.spacing == CharSpacing::default()));
}

#[kernpage_samples::test]
fn changing_one_value_keeps_the_others() {
    let all = gen("all");
    let out = write_all(&all, sp(150.0, 90.0, 1.5, 14.0));
    assert!(runs(&out)
        .iter()
        .all(|r| r.spacing == sp(150.0, 90.0, 1.5, 14.0)));
}

#[kernpage_samples::test]
fn part_of_the_text_matches_publisher() {
    let none = gen("none");
    let (st, _) = story(&none);
    // "spacing" is characters 10..17 of "Character spacing sample text".
    let out = set_story_format(
        &none,
        st,
        &[
            CharSpan {
                start: 0,
                end: 10,
                format: fmt(CharSpacing::default()),
            },
            CharSpan {
                start: 10,
                end: 17,
                format: fmt(sp(150.0, 100.0, 0.0, 14.0)),
            },
            CharSpan {
                start: 17,
                end: 30,
                format: fmt(CharSpacing::default()),
            },
        ],
        &[],
    )
    .unwrap();
    let tracked: String = runs(&out)
        .iter()
        .filter(|r| r.spacing.tracking_pct == 150.0)
        .map(|r| r.text.clone())
        .collect();
    assert_eq!(tracked, "spacing");
    let theirs: String = runs(&gen("part-track-150"))
        .iter()
        .filter(|r| r.spacing.tracking_pct == 150.0)
        .map(|r| r.text.clone())
        .collect();
    assert_eq!(tracked, theirs);
}
