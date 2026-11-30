//! The Schedules templates filled from the generic sample CSV: one page, groups, leaders, caps,
//! turned month labels, and that every field they use is a column of the data.

use kernpage_core::data::DataSource;
use kernpage_core::native::read_kern;
use kernpage_core::schedules::*;
use kernpage_core::{Caps, Document, ShapeKind, TabLeader, TextDirection};
use std::path::PathBuf;

fn samples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples")
}

fn source() -> DataSource {
    let path = samples().join("data/schedule-generic-sample.csv");
    DataSource::open(path.to_str().unwrap()).unwrap()
}

fn filled(doc: &Document) -> Document {
    let src = source();
    let rows = src.included_rows();
    assert_eq!(rows.len(), 13);
    doc.filled_copy(&src, &rows, rows[0])
}

fn table(doc: &Document) -> (usize, usize, &Vec<kernpage_core::TableCell>) {
    let t = doc.pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    let ShapeKind::Table { rows, cols, cells, .. } = &t.kind else { unreachable!() };
    (*rows as usize, *cols as usize, cells)
}

#[test]
fn sample_files_match_the_built_in_templates() {
    for (file, _name, build) in schedule_templates() {
        let bytes = std::fs::read(samples().join("templates/schedules").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let from_file = read_kern(&bytes).unwrap();
        let built = build();
        assert_eq!(from_file.table_repeats, built.table_repeats, "{file}");
        assert_eq!(from_file.pages[0].shapes.len(), built.pages[0].shapes.len(), "{file}");
    }
}

#[test]
fn every_template_uses_only_columns_of_the_generic_sample() {
    let src = source();
    for (file, _name, build) in schedule_templates() {
        let doc = build();
        for name in doc.data_field_names() {
            assert!(src.column_index(&name).is_some(), "{file}: {name} is not a column");
        }
        let f = filled(&doc);
        assert_eq!(f.pages.len(), 1, "{file}: everything on one page");
        let (rows, _, cells) = table(&f);
        assert_eq!(rows, 14, "{file}");
        let all: Vec<String> = cells.iter().flat_map(|c| c.paragraphs.iter().map(|p| p.text())).collect();
        assert!(all.iter().all(|t| !t.contains('\u{ab}')), "{file}: unfilled field in the table");
        for s in &f.pages[0].shapes {
            if let ShapeKind::TextBox { paragraphs } = &s.kind {
                assert!(paragraphs.iter().all(|p| !p.text().contains('\u{ab}')), "{file}: unfilled field in a box");
            }
        }
    }
}

#[test]
fn poster_templates_group_months_turned_with_all_caps_and_dot_leaders() {
    for (file, _name, build) in schedule_templates() {
        if file.contains("starter") {
            continue;
        }
        let f = filled(&build());
        let (rows, cols, cells) = table(&f);
        let anchors: Vec<_> = (1..rows).map(|r| &cells[r * cols]).filter(|c| c.row_span > 1).collect();
        assert_eq!(anchors.iter().map(|c| c.row_span).collect::<Vec<_>>(), [4, 5, 4], "{file}");
        assert_eq!(anchors.iter().map(|c| c.paragraphs[0].text()).collect::<Vec<_>>(), ["Dec", "Jan", "Feb"], "{file}");
        assert!(anchors.iter().all(|c| c.text_direction == TextDirection::Rotate270), "{file}: month labels read bottom to top");
        assert!(anchors.iter().all(|c| c.paragraphs[0].runs.iter().all(|r| r.caps == Caps::All)), "{file}: All Caps month");
        for r in 1..rows {
            let lesson = &cells[r * cols + 3].paragraphs[0];
            assert_eq!(lesson.tabs.len(), 1, "{file}");
            assert_eq!(lesson.tabs[0].leader, TabLeader::Dots, "{file}");
            assert!(lesson.runs.iter().any(|x| x.caps == Caps::All && x.font == "Lilita One"), "{file}: lessons in capitals");
        }
        let badges = f.pages[0].shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Rectangle) && s.corner == Some(0.3)).count();
        assert!(badges >= 3, "{file}: month badges");
        let pdf = kernpage_core::export_pdf(&f, Vec::new());
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("0 -1 1 0") || text.contains("0 1 -1 0"), "{file}: month labels are turned");
        assert_eq!(text.matches("/Type /Page\n").count() + text.matches("/Type /Page ").count(), 1, "{file}");
    }
}

#[test]
fn rows_keep_their_set_heights() {
    // A turned month label must not make a row taller than the others.
    let f = filled(&teacher_schedule_2());
    let t = f.pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    let ShapeKind::Table { row_heights_emu, .. } = &t.kind else { unreachable!() };
    let data = &row_heights_emu[1..];
    assert!(data.iter().all(|h| *h == data[0]), "{row_heights_emu:?}");
}

#[test]
fn the_starter_has_plain_month_headings_and_the_legend_line() {
    let f = filled(&teaching_schedule_starter());
    let (rows, cols, cells) = table(&f);
    let anchors: Vec<_> = (1..rows).map(|r| &cells[r * cols]).filter(|c| c.row_span > 1).collect();
    assert_eq!(anchors.len(), 3);
    assert!(anchors.iter().all(|c| c.text_direction == TextDirection::Horizontal));
    assert!(f.pages[0].shapes.iter().any(|s| matches!(&s.kind, ShapeKind::TextBox { paragraphs } if paragraphs[0].text() == "\u{2605} Christmas lesson")));
    assert_eq!(cells[3].paragraphs[0].text(), "KIDS");
}
