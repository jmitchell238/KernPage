//! Text margins of text boxes and shapes (spec 4U): a property equal to the Escher default
//! is left out of the file and must read back as that default, not as Publisher's 0.04 in.

fn margins_of(name: &str) -> [u32; 4] {
    let doc = pub_format::read_bytes(&kernpage_samples::read(&format!("gen/{name}")))
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let s = doc.pages[0]
        .shapes
        .iter()
        .find(|s| s.story.is_some() && s.table.is_none())
        .unwrap_or_else(|| panic!("{name}: no text shape"));
    s.inset_emu
}

#[kernpage_samples::test]
fn margins_all_reads_back_with_the_omitted_left() {
    // Left 0.1 in equals the Escher default, so Publisher left property 0x81 out.
    assert_eq!(margins_of("tb-margins-all.pub"), [91_440, 182_880, 274_320, 365_760]);
}

#[kernpage_samples::test]
fn margins_left_only() {
    assert_eq!(margins_of("tb-margins-left.pub"), [91_440, 36_576, 36_576, 36_576]);
}

#[kernpage_samples::test]
fn margins_equal_to_escher_defaults_are_absent_and_read_as_defaults() {
    assert_eq!(margins_of("tb-margins-escher-defaults.pub"), [91_440, 45_720, 91_440, 45_720]);
}

#[kernpage_samples::test]
fn margins_zero_are_written_and_read_as_zero() {
    assert_eq!(margins_of("tb-margins-zero.pub"), [0; 4]);
}

#[kernpage_samples::test]
fn untouched_box_keeps_publishers_new_box_margin() {
    assert_eq!(margins_of("tb-margins-default.pub"), [pub_format::NEW_BOX_INSET_EMU; 4]);
}

#[kernpage_samples::test]
fn shape_margins_all() {
    assert_eq!(margins_of("shape-margins-all.pub"), [91_440, 182_880, 274_320, 365_760]);
}
