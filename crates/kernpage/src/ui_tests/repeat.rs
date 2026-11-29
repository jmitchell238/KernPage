//! Repeating table rows: Table Layout > Data (Repeat Row for Each Data Row, Group Rows By,
//! Line Between Groups, Group Colours), Preview Results with the grown table, and Finish >
//! Create filled publication. Driven with the mouse and keyboard through the headless harness.

use super::support::*;
use eframe::egui::Pos2;
use egui_kittest::kittest::Queryable;
use kernpage_core::geometry::in_to_emu;
use kernpage_core::table::new_table;
use kernpage_core::{Paragraph, Rect, Rgb, Shape, ShapeId, ShapeKind};

const T: ShapeId = 7;
const CSV: &str = "month_label,date_label,lesson\nDecember,Dec 6,Isaac\nDecember,Dec 13,Jacob\nJanuary,Jan 3,Esau\n";
const TOGGLE: &str = "Repeat Row for Each Data Row";

fn table_ui() -> TestUi {
    let rect = Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(6.0), in_to_emu(0.9));
    let mut t = Shape::new(rect, new_table(rect, 2, 3).unwrap());
    t.id = T;
    if let ShapeKind::Table { cells, .. } = &mut t.kind {
        for (i, text) in ["Month", "Date", "Lesson", "{{month_label}}", "{{date_label}}", "{{lesson}}"].iter().enumerate() {
            cells[i].paragraphs = vec![Paragraph::plain(text)];
        }
    }
    let mut ui = TestUi::with_doc(letter_doc(vec![t]));
    ui.wait_for_fonts();
    ui.h.set_size(eframe::egui::Vec2::new(1700.0, 900.0));
    ui.settle();
    ui
}

fn connect(ui: &mut TestUi) {
    let p = ui.env.files.join("lessons.csv");
    std::fs::write(&p, CSV).unwrap();
    ui.dialogs.script_open(Some(p));
    ui.click_tab("Data");
    ui.click_ribbon("Connect Data Source");
    ui.settle();
}

/// The text cursor in cell (`row`, `col`) of the 2 x 3 table.
fn caret_in(ui: &mut TestUi, row: usize, col: usize) {
    let s = ui.shape(T).clone();
    let ShapeKind::Table { col_widths_emu: w, row_heights_emu: h, .. } = &s.kind else { panic!() };
    ui.click_at(ui.center_of(T));
    let x = s.rect.x + w[..col].iter().sum::<i64>() + w[col] / 2;
    let y = s.rect.y + h[..row].iter().sum::<i64>() + h[row] / 2;
    let at: Pos2 = ui.at_emu(x, y);
    ui.click_at(at);
    ui.click_tab("Layout");
}

fn rep(ui: &TestUi) -> Option<kernpage_core::TableRepeat> {
    ui.doc().table_repeat(T).cloned()
}

#[test]
fn repeat_row_toggle_marks_the_caret_row_and_is_greyed_without_a_source() {
    let mut ui = table_ui();
    caret_in(&mut ui, 1, 0);
    assert!(!ui.ribbon(TOGGLE).enabled, "no data source yet");
    connect(&mut ui);
    caret_in(&mut ui, 1, 0);
    assert!(ui.ribbon(TOGGLE).enabled);
    assert!(!ui.ribbon(TOGGLE).selected);
    assert!(!ui.ribbon("Group Rows By").enabled, "nothing to group until a row repeats");
    ui.click_ribbon(TOGGLE);
    assert_eq!(rep(&ui).unwrap().repeat_row, Some(1));
    assert!(ui.ribbon(TOGGLE).selected, "checked while a row repeats");
    assert!(ui.ribbon("Group Rows By").enabled);
    assert_eq!(rep(&ui).unwrap().group_fills.len(), 3, "three colours to start with");
    // Clicking on the marked row turns it off; undo brings it back.
    ui.click_ribbon(TOGGLE);
    assert_eq!(rep(&ui).unwrap().repeat_row, None);
    ui.undo();
    assert_eq!(rep(&ui).unwrap().repeat_row, Some(1));
    // From the header row the mark moves to that row.
    caret_in(&mut ui, 0, 1);
    ui.click_ribbon(TOGGLE);
    assert_eq!(rep(&ui).unwrap().repeat_row, Some(0));
}

#[test]
fn group_rows_by_and_line_between_groups_set_the_table() {
    let mut ui = table_ui();
    connect(&mut ui);
    caret_in(&mut ui, 1, 0);
    ui.click_ribbon(TOGGLE);
    ui.click_ribbon("Group Rows By");
    ui.settle();
    for c in ["(none)", "month_label", "date_label", "lesson"] {
        ui.h.get_by_label(c);
    }
    ui.h.get_by_label("month_label").click();
    ui.settle();
    assert_eq!(rep(&ui).unwrap().group_by.as_deref(), Some("month_label"));
    assert!(!ui.ribbon("Line Between Groups").selected);
    ui.click_ribbon("Line Between Groups");
    assert!(rep(&ui).unwrap().group_rule);
    assert!(ui.ribbon("Line Between Groups").selected);
    ui.click_ribbon("Group Rows By");
    ui.settle();
    ui.h.get_by_label("(none)").click();
    ui.settle();
    assert_eq!(rep(&ui).unwrap().group_by, None);
    ui.undo();
    assert_eq!(rep(&ui).unwrap().group_by.as_deref(), Some("month_label"));
}

#[test]
fn group_colours_dialog_edits_the_list() {
    let mut ui = table_ui();
    connect(&mut ui);
    caret_in(&mut ui, 1, 0);
    ui.click_ribbon(TOGGLE);
    let before = rep(&ui).unwrap().group_fills;
    ui.click_ribbon("Group Colours...");
    ui.settle();
    ui.h.get_by_label("Group Colours");
    ui.h.get_by_label("Add colour").click();
    ui.settle();
    assert_eq!(rep(&ui).unwrap().group_fills.len(), 4);
    ui.h.get_by_label("Add colour").click();
    ui.settle();
    assert_eq!(rep(&ui).unwrap().group_fills.len(), 5);
    let before_move = rep(&ui).unwrap().group_fills;
    ui.h.get_all_by_label("Down").next().unwrap().click();
    ui.settle();
    let after = rep(&ui).unwrap().group_fills;
    assert_eq!((after[0], after[1]), (before_move[1], before_move[0]), "the first colour moved down");
    ui.h.get_all_by_label("Remove").next().unwrap().click();
    ui.settle();
    assert_eq!(rep(&ui).unwrap().group_fills.len(), 4);
    ui.h.get_by_label("Reset colours").click();
    ui.settle();
    assert_eq!(rep(&ui).unwrap().group_fills, before);
    ui.h.get_by_label("     Close     ").click();
    ui.settle();
    assert!(ui.app().data.colours_open.is_none());
    ui.undo();
    assert_eq!(rep(&ui).unwrap().group_fills.len(), 4, "each change is one undo step");
}

fn set_up_schedule(ui: &mut TestUi) {
    connect(ui);
    caret_in(ui, 1, 0);
    ui.click_ribbon(TOGGLE);
    ui.click_ribbon("Group Rows By");
    ui.settle();
    ui.h.get_by_label("month_label").click();
    ui.settle();
    ui.app().commit_edit();
}

#[test]
fn preview_shows_the_expanded_table() {
    let mut ui = table_ui();
    set_up_schedule(&mut ui);
    ui.click_tab("Data");
    let rows_before = match &ui.shape(T).kind {
        ShapeKind::Table { rows, .. } => *rows,
        _ => 0,
    };
    ui.click_ribbon("Preview Results");
    ui.settle();
    let exp = ui.app().data.expanded.clone().expect("the preview expanded the table");
    let t = exp.3.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    let ShapeKind::Table { rows, cells, .. } = &t.kind else { unreachable!() };
    assert_eq!(*rows, 4, "header + three data rows");
    assert_eq!(cells[3].row_span, 2, "December spans two rows");
    assert_eq!(cells[3].paragraphs[0].text(), "December");
    assert_eq!(cells[9].paragraphs[0].text(), "January");
    // The document itself keeps its two rows and its fields.
    assert!(matches!(&ui.shape(T).kind, ShapeKind::Table { rows, .. } if *rows == rows_before));
    // The record buttons do not change the table.
    ui.click_ribbon("Next Record");
    let again = ui.app().data.expanded.clone().unwrap();
    let t2 = again.3.shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    assert!(matches!(&t2.kind, ShapeKind::Table { rows, .. } if *rows == 4));
    // Fills sit under the table in the group colours.
    let fills: Vec<Rgb> = exp.3.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Rectangle)).filter_map(|s| s.fill).collect();
    assert_eq!(fills.len(), 2);
    ui.click_ribbon("Preview Results");
    ui.settle();
    assert!(ui.app().data.expanded.is_none(), "preview off: the table is drawn as it is");
}

#[test]
fn finish_creates_one_filled_publication() {
    let mut ui = table_ui();
    set_up_schedule(&mut ui);
    ui.click_tab("Data");
    ui.click_ribbon("Finish");
    ui.settle();
    ui.h.get_by_label("Print filled publication...");
    ui.h.get_by_label("Save filled publication as PDF...");
    ui.h.get_by_label("Create filled publication").click();
    ui.settle();
    if ui.app().prompt.is_some() {
        ui.h.get_by_label("  Don't Save  ").click();
        ui.settle();
    }
    assert_eq!(ui.page_count(), 1, "one publication, not one copy per row");
    assert!(ui.doc().data_source.is_none());
    assert!(ui.doc().table_repeats.is_empty());
    let t = ui.doc().pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).unwrap();
    let ShapeKind::Table { rows, cells, .. } = &t.kind else { unreachable!() };
    assert_eq!(*rows, 4);
    assert_eq!(cells[10].paragraphs[0].text(), "Jan 3");
    assert!(cells.iter().all(|c| !kernpage_core::data::has_data_fields(&c.paragraphs)));
}

#[test]
fn finish_keeps_one_copy_per_row_when_no_table_repeats() {
    let mut ui = table_ui();
    connect(&mut ui);
    ui.click_tab("Data");
    ui.click_ribbon("Finish");
    ui.settle();
    ui.h.get_by_label("Create new publication");
    ui.h.get_by_label("Print copies...");
}
