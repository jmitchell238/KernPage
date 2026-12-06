//! Page-number formats and sections (spec 4T.4): the display table Publisher 2021 shows
//! (`Field.Result`, formats 0 to 7) and the `samples/gen/sect-*.pub` section lists.

use pub_format::{page_number_text, NumberFormat};

/// Number | formats 0 to 7 as Publisher shows them.
const TABLE: &[&str] = &[
    "1|1|I|i|A|a|1st|One|First",
    "2|2|II|ii|B|b|2nd|Two|Second",
    "3|3|III|iii|C|c|3rd|Three|Third",
    "4|4|IV|iv|D|d|4th|Four|Fourth",
    "9|9|IX|ix|I|i|9th|Nine|Ninth",
    "10|10|X|x|J|j|10th|Ten|Tenth",
    "11|11|XI|xi|K|k|11th|Eleven|Eleventh",
    "12|12|XII|xii|L|l|12th|Twelve|Twelfth",
    "13|13|XIII|xiii|M|m|13th|Thirteen|Thirteenth",
    "14|14|XIV|xiv|N|n|14th|Fourteen|Fourteenth",
    "19|19|XIX|xix|S|s|19th|Nineteen|Nineteenth",
    "20|20|XX|xx|T|t|20th|Twenty|Twentieth",
    "22|22|XXII|xxii|V|v|22nd|Twenty-two|Twenty-second",
    "23|23|XXIII|xxiii|W|w|23rd|Twenty-three|Twenty-third",
    "26|26|XXVI|xxvi|Z|z|26th|Twenty-six|Twenty-sixth",
    "27|27|XXVII|xxvii|AA|aa|27th|Twenty-seven|Twenty-seventh",
    "28|28|XXVIII|xxviii|BB|bb|28th|Twenty-eight|Twenty-eighth",
    "52|52|LII|lii|ZZ|zz|52nd|Fifty-two|Fifty-second",
    "53|53|LIII|liii|AAA|aaa|53rd|Fifty-three|Fifty-third",
    "99|99|XCIX|xcix|UUUU|uuuu|99th|Ninety-nine|Ninety-ninth",
    "100|100|C|c|VVVV|vvvv|100th|One hundred|One hundredth",
    "101|101|CI|ci|WWWW|wwww|101st|One hundred one|One hundred first",
    "111|111|CXI|cxi|GGGGG|ggggg|111th|One hundred eleven|One hundred eleventh",
    "112|112|CXII|cxii|HHHHH|hhhhh|112th|One hundred twelve|One hundred twelfth",
    "113|113|CXIII|cxiii|IIIII|iiiii|113th|One hundred thirteen|One hundred thirteenth",
    "1000|1000|M|m|LLLLLLLLL|lllllllll|1000th|One thousand|One thousandth",
];

#[test]
fn every_format_matches_the_table() {
    assert!(TABLE.len() > 20);
    for row in TABLE {
        let c: Vec<&str> = row.split('|').collect();
        assert_eq!(c.len(), 9, "{row}");
        let n: u32 = c[0].parse().unwrap();
        for f in 0..8u64 {
            assert_eq!(
                NumberFormat::from_stored(f).format(n),
                c[1 + f as usize],
                "format {f}, number {n}"
            );
        }
    }
}

/// Upper-case letters for larger numbers (Publisher 2021 COM `Field.Result`, format 3): the letter
/// repeats once more every 26 up to 30 letters, then 781 starts again at A.
#[test]
fn letters_cycle_after_thirty_repeats() {
    for (n, want) in [
        (200, "R".repeat(8)),
        (208, "Z".repeat(8)),
        (209, "A".repeat(9)),
        (234, "Z".repeat(9)),
        (235, "A".repeat(10)),
        (261, "A".repeat(11)),
        (500, "F".repeat(20)),
        (780, "Z".repeat(30)),
        (781, "A".to_string()),
        (999, "K".repeat(9)),
    ] {
        assert_eq!(NumberFormat::from_stored(3).format(n), want, "number {n}");
    }
}

#[test]
fn stored_values_round_trip_and_unknown_ones_show_arabic() {
    for v in 0..=7u64 {
        assert_eq!(u64::from(NumberFormat::from_stored(v).stored()), v);
    }
    let other = NumberFormat::from_stored(12);
    assert_eq!(other, NumberFormat::Other(12));
    assert_eq!(other.stored(), 12);
    assert_eq!(other.format(33), "33");
}

fn doc(name: &str) -> pub_format::Document {
    pub_format::read_bytes(&kernpage_samples::read(&format!("gen/{name}.pub"))).unwrap()
}

/// (start page, first number, stored format) of every section.
fn recs(name: &str) -> Vec<(u32, Option<u32>, u16)> {
    doc(name)
        .sections
        .iter()
        .map(|s| (s.start_page, s.first_number, s.format.stored()))
        .collect()
}

fn shown(name: &str) -> Vec<String> {
    let d = doc(name);
    (0..d.pages.len())
        .map(|i| page_number_text(&d, i))
        .collect()
}

#[kernpage_samples::test]
fn sect_samples_section_lists() {
    assert_eq!(recs("sect-none"), []);
    assert_eq!(recs("sect-add3"), [(1, None, 0), (3, None, 0)]);
    assert_eq!(recs("sect-add3-start1"), [(1, None, 0), (3, Some(1), 0)]);
    assert_eq!(recs("sect-add3-roman"), [(1, None, 0), (3, None, 2)]);
    assert_eq!(recs("sect-start5"), [(1, Some(5), 0)]);
    assert_eq!(recs("sect-fmt-ordinal"), [(1, None, 5)]);
    assert_eq!(recs("sect-fmt-cardtext"), [(1, None, 6)]);
    assert_eq!(recs("sect-fmt-ordtext"), [(1, None, 7)]);
    assert_eq!(recs("sect-start5-reset"), [(1, Some(1), 0)]);
    assert_eq!(recs("sect-roman-reset"), [(1, None, 0)]);
    assert_eq!(recs("sect-add3-deleted"), [(1, None, 0)]);
    assert_eq!(recs("sect-two-deleted-one"), [(1, None, 0), (4, None, 4)]);
}

#[kernpage_samples::test]
fn sect_samples_numbers_on_each_page() {
    assert_eq!(shown("sect-none"), ["1", "2", "3", "4"]);
    assert_eq!(shown("sect-add3"), ["1", "2", "3", "4"]);
    assert_eq!(shown("sect-add3-start1"), ["1", "2", "1", "2"]);
    assert_eq!(shown("sect-add3-roman"), ["1", "2", "iii", "iv"]);
    assert_eq!(shown("sect-start5"), ["5", "6", "7", "8"]);
    assert_eq!(shown("sect-fmt-ordinal"), ["1st", "2nd", "3rd", "4th"]);
    assert_eq!(shown("sect-fmt-cardtext"), ["One", "Two", "Three", "Four"]);
    assert_eq!(
        shown("sect-fmt-ordtext"),
        ["First", "Second", "Third", "Fourth"]
    );
    assert_eq!(shown("sect-start5-reset"), ["1", "2", "3", "4"]);
    assert_eq!(shown("sect-roman-reset"), ["1", "2", "3", "4"]);
    assert_eq!(shown("sect-add3-deleted"), ["1", "2", "3", "4"]);
    assert_eq!(shown("sect-two-deleted-one"), ["1", "2", "3", "d"]);
}
