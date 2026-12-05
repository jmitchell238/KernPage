//! Character spacing (spec 4X) read from the Publisher-saved `samples/gen/spacing-*.pub`.

use pub_format::{CharSpacing, TextRun};

fn runs(name: &str) -> Vec<TextRun> {
    let doc = pub_format::read_bytes(&kernpage_samples::read(&format!("gen/spacing-{name}.pub")))
        .unwrap();
    let s = doc.pages[0]
        .shapes
        .iter()
        .find(|s| s.story.is_some() && s.table.is_none())
        .expect("text box");
    s.paragraphs.iter().flat_map(|p| p.runs.clone()).collect()
}

/// The spacing every run of the sample shares.
fn one(name: &str) -> CharSpacing {
    let r = runs(name);
    let first = r[0].spacing;
    assert!(r.iter().all(|x| x.spacing == first), "{name}: {r:?}");
    first
}

fn sp(tracking: f32, scaling: f32, kerning: f32, pair: f32) -> CharSpacing {
    CharSpacing {
        tracking_pct: tracking,
        scaling_pct: scaling,
        kerning_pt: kerning,
        pair_kern_pt: pair,
    }
}

#[kernpage_samples::test]
fn defaults_when_items_are_absent() {
    assert_eq!(one("none"), CharSpacing::default());
    assert_eq!(CharSpacing::default(), sp(100.0, 100.0, 0.0, 14.0));
}

#[kernpage_samples::test]
fn tracking_presets_and_custom() {
    assert_eq!(one("very-tight"), sp(75.0, 100.0, 0.0, 14.0));
    assert_eq!(one("tight"), sp(87.5, 100.0, 0.0, 14.0));
    assert_eq!(one("loose"), sp(112.5, 100.0, 0.0, 14.0));
    assert_eq!(one("very-loose"), sp(125.0, 100.0, 0.0, 14.0));
    assert_eq!(one("track-130").tracking_pct, 130.0);
    assert_eq!(one("track-80").tracking_pct, 80.0);
}

#[kernpage_samples::test]
fn scaling_kerning_and_threshold() {
    assert_eq!(one("scale-150"), sp(100.0, 150.0, 0.0, 14.0));
    assert_eq!(one("scale-50"), sp(100.0, 50.0, 0.0, 14.0));
    assert_eq!(one("kern-plus2"), sp(100.0, 100.0, 2.0, 14.0));
    assert_eq!(one("kern-minus1"), sp(100.0, 100.0, -1.0, 14.0));
    assert_eq!(one("autokern-8"), sp(100.0, 100.0, 0.0, 8.0));
}

#[kernpage_samples::test]
fn all_three_together() {
    assert_eq!(one("all"), sp(120.0, 90.0, 1.5, 14.0));
}

#[kernpage_samples::test]
fn part_of_the_text_only() {
    let r = runs("part-track-150");
    let tracked: String = r
        .iter()
        .filter(|x| x.spacing.tracking_pct == 150.0)
        .map(|x| x.text.as_str())
        .collect();
    let plain: String = r
        .iter()
        .filter(|x| x.spacing.tracking_pct == 100.0)
        .map(|x| x.text.as_str())
        .collect();
    assert_eq!(tracked, "spacing");
    assert!(plain.starts_with("Character "), "{plain}");
    assert!(plain.contains("sample text"));
}
