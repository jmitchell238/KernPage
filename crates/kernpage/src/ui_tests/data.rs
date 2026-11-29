//! The Data tab: connect a data source (a scripted file dialog stands in for the native one),
//! Insert Field, Preview Results with the record buttons, Edit Data List, and the Finish
//! commands (Create new publication, Save copies as PDF, Print copies). Driven with the mouse
//! and keyboard through the headless harness.

use super::support::*;
use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{Field, Paragraph, Rect, Shape, ShapeKind};

const A: u64 = 1;
const CSV: &str = "date_label,lesson_title,kids\nJan 5,Isaac and the Ram,Offering Isaac\nJan 12,Glory in the Fields,Shepherds\nJan 19,Gifts for a King,Wise Men\n";

fn text_ui() -> TestUi {
    let boxed = Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(4.0), in_to_emu(2.0)),
        ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Lesson: ")] },
    );
    let mut ui = TestUi::with_doc(letter_doc(vec![boxed]));
    ui.wait_for_fonts();
    ui.h.set_size(eframe::egui::Vec2::new(1700.0, 800.0));
    ui.settle();
    ui.click_tab("Data");
    ui
}

fn data_file(ui: &TestUi, name: &str, text: &str) -> std::path::PathBuf {
    let p = ui.env.files.join(name);
    std::fs::write(&p, text).unwrap();
    p
}

fn connect(ui: &mut TestUi) {
    let p = data_file(ui, "lessons.csv", CSV);
    ui.dialogs.script_open(Some(p));
    ui.click_ribbon("Connect Data Source");
    ui.settle();
}

fn click_label(ui: &mut TestUi, label: &str) {
    ui.h.get_by_label(label).click();
    ui.settle();
}

fn box_text(ui: &TestUi) -> String {
    ui.text_of(A)
}

fn on(ui: &TestUi, name: &str) -> bool {
    ui.ribbon(name).enabled
}

#[test]
fn connect_data_source_reads_the_file_and_undo_removes_it() {
    let mut ui = text_ui();
    connect(&mut ui);
    let opens = ui.dialogs.opens();
    assert_eq!(opens.last().unwrap().title, "Connect Data Source");
    assert!(opens.last().unwrap().filters[0].extensions.iter().any(|e| e == "csv"));
    let ds = ui.doc().data_source.clone().expect("connected");
    assert_eq!(ds.columns, ["date_label", "lesson_title", "kids"]);
    assert_eq!(ds.rows.len(), 3);
    for n in ["Edit Data List", "Refresh", "Disconnect"] {
        assert!(on(&ui, n), "{n} is live");
    }
    assert!(!on(&ui, "Insert Field"), "no text box selected yet");
    assert!(on(&ui, "Finish"), "Finish is live with rows to copy");
    ui.undo();
    assert!(ui.doc().data_source.is_none());
    assert!(!on(&ui, "Edit Data List"));
}

#[test]
fn cancelling_or_a_bad_file_connects_nothing() {
    let mut ui = text_ui();
    ui.dialogs.script_open(None);
    ui.click_ribbon("Connect Data Source");
    assert!(ui.doc().data_source.is_none());
    let empty = data_file(&ui, "empty.csv", "");
    ui.dialogs.script_open(Some(empty));
    ui.click_ribbon("Connect Data Source");
    ui.settle();
    assert!(ui.doc().data_source.is_none());
    assert!(ui.app().error.as_ref().unwrap().contains("empty.csv"));
}

#[test]
fn insert_field_from_the_dropdown_goes_at_the_caret() {
    let mut ui = text_ui();
    connect(&mut ui);
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    assert!(on(&ui, "Insert Field"), "live with a text box selected");
    // Editing: the field lands at the caret.
    ui.app().begin_edit(A);
    ui.settle();
    ui.key(CTRL, Key::End);
    ui.click_ribbon("Insert Field");
    ui.settle();
    for c in ["date_label", "lesson_title", "kids"] {
        ui.h.get_by_label(c);
    }
    click_label(&mut ui, "lesson_title");
    ui.app().commit_edit();
    let paras = ui.paragraphs(A);
    assert_eq!(paras[0].text(), "Lesson: \u{ab}lesson_title\u{bb}");
    assert_eq!(paras[0].runs.last().unwrap().field, Some(Field::Data("lesson_title".into())));
    assert!(paras[0].runs[0].field.is_none());
    ui.undo();
    assert_eq!(box_text(&ui), "Lesson: ");
}

#[test]
fn insert_field_into_a_selected_box_that_is_not_being_edited_appends() {
    let mut ui = text_ui();
    connect(&mut ui);
    ui.click_at(ui.center_of(A));
    ui.click_ribbon("Insert Field");
    click_label(&mut ui, "kids");
    assert_eq!(box_text(&ui), "Lesson: \u{ab}kids\u{bb}");
}

fn with_two_fields(ui: &mut TestUi) {
    connect(ui);
    ui.click_at(ui.center_of(A));
    for c in ["date_label", "lesson_title"] {
        ui.click_ribbon("Insert Field");
        click_label(ui, c);
    }
    assert_eq!(box_text(ui), "Lesson: \u{ab}date_label\u{bb}\u{ab}lesson_title\u{bb}");
}

#[test]
fn preview_results_and_the_record_buttons_move_through_the_rows() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    ui.click_tab("Data");
    assert!(!ui.app().data.show_values);
    assert!(!on(&ui, "Next Record"), "the record buttons wait for Preview Results");
    ui.click_ribbon("Preview Results");
    assert!(ui.app().data.show_values);
    let row = |ui: &mut TestUi| {
        let doc = ui.doc().clone();
        ui.app().data.preview_row(&doc)
    };
    assert_eq!(row(&mut ui), Some(0));
    assert!(!on(&ui, "First Record") && !on(&ui, "Previous Record"));
    ui.click_ribbon("Next Record");
    assert_eq!(row(&mut ui), Some(1));
    ui.click_ribbon("Last Record");
    assert_eq!(row(&mut ui), Some(2));
    assert!(!on(&ui, "Next Record") && !on(&ui, "Last Record"));
    ui.click_ribbon("Previous Record");
    assert_eq!(row(&mut ui), Some(1));
    ui.click_ribbon("First Record");
    assert_eq!(row(&mut ui), Some(0));
    // The record box takes a number.
    ui.h.get_by_label("Record number").click();
    ui.key(CTRL, Key::A);
    ui.type_text("3");
    ui.key(NONE_KEYS, Key::Enter);
    ui.settle();
    assert_eq!(row(&mut ui), Some(2));
    // The model keeps the codes; only the drawing changes.
    assert_eq!(box_text(&ui), "Lesson: \u{ab}date_label\u{bb}\u{ab}lesson_title\u{bb}");
    ui.click_ribbon("Preview Results");
    assert!(!ui.app().data.show_values);
    assert_eq!(row(&mut ui), None);
}

const NONE_KEYS: eframe::egui::Modifiers = eframe::egui::Modifiers::NONE;

#[test]
fn edit_data_list_excludes_rows_and_the_preview_skips_them() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    ui.click_tab("Data");
    ui.click_ribbon("Edit Data List");
    ui.settle();
    ui.h.get_by_label("Edit Data List");
    ui.h.get_by_label("Use row 1");
    click_label(&mut ui, "Use row 2");
    assert_eq!(ui.doc().data_source.as_ref().unwrap().excluded.iter().copied().collect::<Vec<_>>(), [1]);
    ui.h.get_by_label("2 of 3 rows will make a copy");
    click_label(&mut ui, "Use no rows");
    assert_eq!(ui.doc().data_source.as_ref().unwrap().included_rows().len(), 0);
    click_label(&mut ui, "Use all rows");
    assert!(ui.doc().data_source.as_ref().unwrap().excluded.is_empty());
    click_label(&mut ui, "Use row 2");
    click_label(&mut ui, "     Close     ");
    assert!(!ui.app().data.list_open);
    ui.click_ribbon("Preview Results");
    ui.click_ribbon("Next Record");
    let doc = ui.doc().clone();
    assert_eq!(ui.app().data.preview_row(&doc), Some(2), "row 2 is left out");
    // Undo brings the row back.
    ui.undo();
    assert!(ui.doc().data_source.as_ref().unwrap().excluded.is_empty());
}

#[test]
fn refresh_reads_the_file_again_and_disconnect_keeps_the_fields() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    ui.click_tab("Data");
    data_file(&ui, "lessons.csv", "date_label,lesson_title,kids\nA,B,C\n");
    ui.click_ribbon("Refresh");
    assert_eq!(ui.doc().data_source.as_ref().unwrap().rows.len(), 1);
    ui.click_ribbon("Disconnect");
    assert!(ui.doc().data_source.is_none());
    assert_eq!(box_text(&ui), "Lesson: \u{ab}date_label\u{bb}\u{ab}lesson_title\u{bb}", "the fields stay");
    assert!(!on(&ui, "Preview Results"));
    ui.undo();
    assert!(ui.doc().data_source.is_some());
}

#[test]
fn a_missing_data_file_leaves_codes_and_an_info_note_but_no_error() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    let path = ui.env.files.join("lessons.csv");
    // A document that remembers the source but whose file is gone (as after opening a file on
    // another computer).
    let mut ds = ui.doc().data_source.clone().unwrap();
    ds.rows.clear();
    ds.missing = true;
    ui.app().exec(kernpage_core::Command::ConnectDataSource { source: ds });
    std::fs::remove_file(&path).unwrap();
    ui.settle();
    ui.click_tab("Data");
    ui.h.get_by_label("File not found");
    assert!(ui.app().error.is_none());
    assert!(!on(&ui, "Preview Results"), "nothing to preview without the file");
    assert!(!on(&ui, "Finish"));
}

fn confirm_new(ui: &mut TestUi) {
    if ui.app().prompt.is_some() {
        click_label(ui, "  Don't Save  ");
    }
}

#[test]
fn finish_creates_a_new_publication_with_a_copy_per_row() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    // Leave the middle row out.
    ui.click_tab("Data");
    ui.click_ribbon("Edit Data List");
    click_label(&mut ui, "Use row 2");
    click_label(&mut ui, "     Close     ");
    ui.click_ribbon("Finish");
    ui.settle();
    click_label(&mut ui, "Create new publication");
    confirm_new(&mut ui);
    assert_eq!(ui.page_count(), 2, "one page per included row");
    assert!(ui.doc().data_source.is_none());
    let texts: Vec<String> = ui
        .doc()
        .pages
        .iter()
        .map(|p| match &p.shapes[0].kind {
            ShapeKind::TextBox { paragraphs } => paragraphs[0].text(),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(texts, ["Lesson: Jan 5Isaac and the Ram", "Lesson: Jan 19Gifts for a King"]);
}

#[test]
fn finish_saves_one_pdf_with_every_copy() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    ui.click_tab("Data");
    let target = ui.env.files.join("copies.pdf");
    ui.dialogs.script_save(Some(target.clone()));
    ui.click_ribbon("Finish");
    ui.settle();
    click_label(&mut ui, "Save copies as PDF...");
    let bytes = std::fs::read(&target).expect("the PDF was written");
    assert!(bytes.starts_with(b"%PDF"));
    let text = String::from_utf8_lossy(&bytes);
    let pages: usize = ["/Type /Page\n", "/Type /Page ", "/Type /Page/"].iter().map(|p| text.matches(p).count()).sum();
    assert!(pages >= 3, "{pages} pages");
    assert!(ui.app().error.as_ref().unwrap().contains("copies.pdf"));
    assert_eq!(ui.dialogs.saves().last().unwrap().title, "Save copies as PDF");
}

#[test]
fn finish_print_copies_opens_the_copies_on_the_print_page() {
    let mut ui = text_ui();
    with_two_fields(&mut ui);
    ui.click_tab("Data");
    ui.click_ribbon("Finish");
    ui.settle();
    click_label(&mut ui, "Print copies...");
    confirm_new(&mut ui);
    assert!(ui.app().backstage, "the File screen is open");
    assert!(matches!(ui.app().section, crate::app::Section::Print));
    assert_eq!(ui.page_count(), 3, "every row prints as a page of the new publication");
}
