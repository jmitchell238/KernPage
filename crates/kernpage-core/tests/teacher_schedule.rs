//! The Teacher Schedule template filled from the sample CSV: one page, groups, leaders, and what
//! the PDF export draws (tab leaders, rotated month labels, rounded badges).

use kernpage_core::data::DataSource;
use kernpage_core::native::read_kern;
use kernpage_core::template::teacher_schedule;
use kernpage_core::{Document, ShapeKind, TabLeader, TextDirection};
use std::path::PathBuf;

fn samples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples")
}

fn source() -> DataSource {
    let path = samples().join("data/teacher-schedule-sample.csv");
    DataSource::open(path.to_str().unwrap()).unwrap()
}

fn filled() -> Document {
    let src = source();
    let rows = src.included_rows();
    assert_eq!(rows.len(), 13);
    teacher_schedule().filled_copy(&src, &rows, rows[0])
}

fn table(doc: &Document) -> (u32, &Vec<kernpage_core::TableCell>) {
    let t = doc.pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    let ShapeKind::Table { rows, cells, .. } = &t.kind else { unreachable!() };
    (*rows, cells)
}

#[test]
fn sample_file_matches_the_built_in_template() {
    let bytes = std::fs::read(samples().join("kern/teacher-schedule-template.kern")).unwrap();
    let from_file = read_kern(&bytes).unwrap();
    assert_eq!(from_file.table_repeats, teacher_schedule().table_repeats);
    assert_eq!(from_file.pages.len(), 1);
    assert_eq!(from_file.pages[0].shapes.len(), teacher_schedule().pages[0].shapes.len());
}

#[test]
fn filling_the_sample_gives_one_page_with_three_month_groups() {
    let doc = filled();
    assert_eq!(doc.pages.len(), 1, "everything on one page");
    let (rows, cells) = table(&doc);
    assert_eq!(rows, 14, "a header row and 13 data rows");
    let group_cells: Vec<_> = (1..rows as usize).map(|r| &cells[r * 5]).collect();
    let anchors: Vec<_> = group_cells.iter().filter(|c| c.row_span > 1).collect();
    assert_eq!(anchors.len(), 3, "3 groups");
    let spans: Vec<u32> = anchors.iter().map(|c| c.row_span).collect();
    assert_eq!(spans, [4, 5, 4]);
    let texts: Vec<String> = anchors.iter().map(|c| c.paragraphs[0].text()).collect();
    assert_eq!(texts, ["DEC", "JAN", "FEB"]);
    assert!(anchors.iter().all(|c| c.text_direction == TextDirection::Rotate90));
    // Group badges: three rounded rectangles in the three colours, and rules between groups
    // and before KIDS and ADULTS.
    let badges = doc.pages[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Rectangle) && s.corner == Some(0.3)).count();
    assert_eq!(badges, 3);
    let lines = doc.pages[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Line)).count();
    assert_eq!(lines, 1 + 2 + 2, "top rule, two group rules, two column rules");
}

#[test]
fn lesson_cells_have_a_dot_leader_tab_and_no_field_is_left_over() {
    let doc = filled();
    let (rows, cells) = table(&doc);
    for r in 1..rows as usize {
        let p = &cells[r * 5 + 2].paragraphs[0];
        assert!(p.text().contains('\t'), "row {r} has the tab");
        assert_eq!(p.tabs.len(), 1);
        assert_eq!(p.tabs[0].leader, TabLeader::Dots);
    }
    assert_eq!(cells[3 * 5 + 2].paragraphs[0].text().trim_end(), "Angels Bring Good News \u{2605}\t".trim_end());
    let all: Vec<String> = cells.iter().flat_map(|c| c.paragraphs.iter().map(|p| p.text())).collect();
    assert!(all.iter().all(|t| !t.contains('\u{ab}')), "no unfilled field");
    for s in &doc.pages[0].shapes {
        if let ShapeKind::TextBox { paragraphs } = &s.kind {
            assert!(paragraphs.iter().all(|p| !p.text().contains('\u{ab}')));
        }
    }
    assert!(doc.pages[0].shapes.iter().any(|s| matches!(&s.kind, ShapeKind::TextBox { paragraphs } if paragraphs[0].text() == "Children's Church \u{2013} Winter")));
}

#[test]
fn pdf_draws_leaders_rotation_and_rounded_corners() {
    // No font folders: text uses the standard fonts, so the content stream is readable.
    let pdf = kernpage_core::export_pdf(&filled(), Vec::new());
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("(......"), "dot leaders are drawn");
    assert!(text.contains("0 -1 1 0"), "the month labels are turned a quarter");
    assert!(text.contains(" c\n"), "rounded corners are curves");
    // Rendering the whole filled schedule gives exactly one page.
    assert_eq!(text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count(), 1);
}

/// Midpoint of a string drawn by one `x y Td` + `(text) Tj` pair at `size` pt in Helvetica-Bold
/// (standard-font PDFs): x + width / 2.
fn drawn_midpoint(text: &str, label: &str, bold_widths: &[u16]) -> f32 {
    let at = text.find(&format!("({label})")).unwrap_or_else(|| panic!("{label} not drawn"));
    let line = text[..at].lines().rev().find(|l| l.ends_with(" Td")).unwrap();
    let x: f32 = line.split_whitespace().next().unwrap().parse().unwrap();
    let w: u16 = label.chars().map(|c| bold_widths[c as usize - 'A' as usize]).sum();
    x + w as f32 / 1000.0 * 12.0 / 2.0
}

#[test]
fn header_labels_are_centred_in_their_pills() {
    // Helvetica-Bold advances of A..Z (the stand-in for a missing or unlisted font).
    let bold: [u16; 26] = [
        722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722,
        667, 944, 667, 667, 611,
    ];
    let doc = filled();
    // No font folders: the standard fonts stand in, so the content stream is readable.
    let pdf = kernpage_core::export_pdf(&doc, Vec::new());
    let text = String::from_utf8_lossy(&pdf);
    for label in ["DATE", "LESSON", "KIDS", "ADULTS"] {
        let pill = doc.pages[0]
            .shapes
            .iter()
            .find(|s| matches!(&s.kind, ShapeKind::TextBox { paragraphs } if paragraphs[0].text() == label))
            .unwrap();
        let centre = (pill.rect.x as f32 + pill.rect.w as f32 / 2.0) / 12700.0;
        let mid = drawn_midpoint(&text, label, &bold);
        assert!((mid - centre).abs() < 0.5, "{label}: text midpoint {mid} vs pill centre {centre}");
    }
}
