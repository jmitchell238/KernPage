//! Named text styles: the Home > Styles gallery, the Style dialog (new, modify, from the
//! selection), the Manage Styles dialog (modify, rename, delete). Driven with the mouse and
//! keyboard through the headless harness.

use super::support::*;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use kernpage_core::geometry::in_to_emu;
use kernpage_core::styles::{self, NORMAL};
use kernpage_core::{Align, Command, Paragraph, Rect, Shape, ShapeKind};

const A: u64 = 1;
const NONE: Modifiers = Modifiers::NONE;

fn text_ui() -> TestUi {
    let boxed = Shape::new(
        Rect::new(in_to_emu(1.0), in_to_emu(1.0), in_to_emu(4.0), in_to_emu(2.0)),
        ShapeKind::TextBox { paragraphs: vec![Paragraph::plain("Hello world"), Paragraph::plain("Second line")] },
    );
    let mut ui = TestUi::with_doc(letter_doc(vec![boxed]));
    ui.wait_for_fonts();
    select(&mut ui);
    ui
}

fn select(ui: &mut TestUi) {
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
}

fn style_id(ui: &TestUi, name: &str) -> u32 {
    ui.doc().styles.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no style {name}")).id
}

fn open_gallery(ui: &mut TestUi) {
    ui.click_ribbon("Styles: apply a named text style");
    ui.settle();
}

/// Click the control labelled `label`, scrolling a list first when it is out of view.
fn click_label(ui: &mut TestUi, label: &str) {
    ui.h.get_by_label(label).scroll_to_me();
    ui.settle();
    ui.h.get_by_label(label).click();
    ui.settle();
}

fn right_click(ui: &mut TestUi, label: &str) {
    let at = ui.h.get_by_label(label).rect().center();
    ui.right_click_at(at);
    ui.settle();
}

/// Right-click the tile named `tile` and choose `item` from its menu.
fn tile_menu(ui: &mut TestUi, tile: &str, item: &str) {
    ui.h.get_by_label(tile).scroll_to_me();
    ui.settle();
    right_click(ui, tile);
    ui.settle();
    ui.h.get_by_label(item).click();
    ui.settle();
}

fn is_marked(ui: &TestUi, label: &str) -> bool {
    use eframe::egui::accesskit::Toggled;
    ui.h.get_by_label(label).accesskit_node().toggled() == Some(Toggled::True)
}

fn ok(ui: &mut TestUi) {
    ui.h.get_by_label("     OK     ").click();
    ui.settle();
}

fn type_in(ui: &mut TestUi, field: &str, text: &str) {
    ui.h.get_by_label(field).click();
    ui.key(CTRL, Key::A);
    ui.type_text(text);
    ui.settle();
}

fn paras(ui: &TestUi) -> Vec<Paragraph> {
    ui.paragraphs(A)
}

#[test]
fn the_styles_button_is_live_only_with_text_selected() {
    let ui = TestUi::with_doc(letter_doc(vec![rect_shape(1.0, 1.0, 2.0, 1.0)]));
    assert!(!ui.ribbon("Styles: apply a named text style").enabled);
    let mut ui = text_ui();
    assert!(ui.ribbon("Styles: apply a named text style").enabled);
    ui.settle();
    // Editing the text keeps it live too.
    ui.double_click_at(ui.center_of(A));
    ui.settle();
    assert!(ui.app().edit.is_some());
    assert!(ui.ribbon("Styles: apply a named text style").enabled);
}

#[test]
fn the_gallery_lists_the_styles_and_a_click_applies_one() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    // Every built-in name is a row (the list scrolls; the rows are all in the tree).
    for name in ["Normal", "Heading 1", "Body Text", "Title"] {
        ui.h.get_by_label(name);
    }
    ui.h.get_by_label("New Style...");
    ui.h.get_by_label("Import Styles...");
    click_label(&mut ui, "Heading 1");
    let h1 = style_id(&ui, "Heading 1");
    let p = paras(&ui);
    assert!(p.iter().all(|p| p.style == h1), "the whole box was selected");
    assert_eq!((p[0].runs[0].font.as_str(), p[0].runs[0].size_pt), ("Cambria", 18.0));
    // One undo step.
    ui.undo();
    assert!(paras(&ui).iter().all(|p| p.style == NORMAL));
}

#[test]
fn the_gallery_marks_the_style_the_selection_is_in() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    assert!(is_marked(&ui, "Normal"));
    click_label(&mut ui, "Title");
    open_gallery(&mut ui);
    ui.h.get_by_label("Title").scroll_to_me();
    ui.settle();
    assert!(is_marked(&ui, "Title"));
    assert!(!is_marked(&ui, "Normal"));
    ui.key(NONE, Key::Escape);
}

#[test]
fn the_gallery_has_a_capped_height() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    // The last built-in style is far below the visible part: the list scrolls, so the popup
    // is not as tall as 36 rows (about 36 x 24 pt).
    let tall = ui.h.get_by_label("Normal").rect().height() * 36.0;
    let list = ui.h.get_by_label("New Style...").rect().bottom() - ui.h.get_by_label("Normal").rect().top();
    assert!(list < tall, "{list} < {tall}");
    assert!(list < 760.0, "{list}");
}

#[test]
fn a_new_style_is_made_in_the_dialog_and_applied_later() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    click_label(&mut ui, "New Style...");
    assert!(ui.app().style_dialog.is_some());
    // No name yet: refused with a message, and the dialog stays.
    ui.h.get_by_label_contains("a style needs a name");
    ok(&mut ui);
    assert!(ui.app().style_dialog.is_some());
    type_in(&mut ui, "Style name", "Sermon Title");
    click_label(&mut ui, "Bold");
    click_label(&mut ui, "Centre");
    ui.h.get_by_label_contains("bold, centred");
    ok(&mut ui);
    assert!(ui.app().style_dialog.is_none());
    let s = ui.doc().styles.last().unwrap().clone();
    assert_eq!(
        (s.name.as_str(), s.base, s.bold, s.align, s.size_pt),
        ("Sermon Title", Some(NORMAL), Some(true), Some(Align::Center), None)
    );
    // Apply it from the gallery.
    open_gallery(&mut ui);
    click_label(&mut ui, "Sermon Title");
    assert!(paras(&ui).iter().all(|p| p.style == s.id && p.align == Align::Center && p.runs[0].bold));
    // Undo twice: the application, then the style.
    ui.undo();
    ui.undo();
    assert_eq!(ui.doc().styles.len(), 36);
}

#[test]
fn a_duplicate_or_bad_name_is_refused_in_the_dialog() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    click_label(&mut ui, "New Style...");
    type_in(&mut ui, "Style name", "heading 1");
    ui.h.get_by_label_contains("already a style named");
    ok(&mut ui);
    assert!(ui.app().style_dialog.is_some());
    assert_eq!(ui.doc().styles.len(), 36);
    type_in(&mut ui, "Style name", "a;b");
    ui.h.get_by_label_contains("semicolon");
    ui.key(NONE, Key::Escape);
    assert!(ui.app().style_dialog.is_none());
}

#[test]
fn a_style_from_the_selection_needs_only_a_name() {
    let mut ui = text_ui();
    // Make the text 30 pt by hand first.
    let id = A;
    let page = 0;
    ui.app().exec(Command::FormatRuns {
        page,
        id,
        cell: None,
        range: 0..23,
        change: kernpage_core::CharChange::Size(30.0),
    });
    ui.settle();
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Normal", "New Style from Selection...");
    assert!(ui.app().style_dialog.is_some());
    ui.h.get_by_label_contains("30 pt");
    type_in(&mut ui, "Style name", "Big Text");
    ok(&mut ui);
    let s = ui.doc().styles.last().unwrap().clone();
    assert_eq!((s.name.as_str(), s.size_pt, s.base), ("Big Text", Some(30.0), None));
    assert!(paras(&ui).iter().all(|p| p.style == s.id && p.runs[0].size_pt == 30.0));
}

#[test]
fn manage_styles_modifies_a_style_and_its_paragraphs_follow() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    click_label(&mut ui, "Heading 1");
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 1", "Manage Styles...");
    assert!(ui.app().manage_dialog.is_some());
    // The style of the selection is the one selected in the list.
    let h1 = style_id(&ui, "Heading 1");
    assert_eq!(ui.app().manage_dialog.as_ref().unwrap().selected, h1);
    click_label(&mut ui, "Modify...");
    assert!(ui.app().style_dialog.is_some());
    click_label(&mut ui, "Italic");
    click_label(&mut ui, "Right");
    ok(&mut ui);
    // Back in the Manage dialog, then close it.
    assert!(ui.app().manage_dialog.is_some());
    click_label(&mut ui, "     Close     ");
    let s = ui.doc().styles.iter().find(|s| s.id == h1).unwrap();
    assert_eq!((s.italic, s.align), (Some(true), Some(Align::Right)));
    let p = paras(&ui);
    assert!(p.iter().all(|p| p.runs[0].italic && p.align == Align::Right && p.runs[0].size_pt == 18.0));
    ui.undo();
    assert!(paras(&ui).iter().all(|p| !p.runs[0].italic && p.align == Align::Left));
}

#[test]
fn a_built_in_style_cannot_be_renamed_but_a_new_one_can() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    click_label(&mut ui, "New Style...");
    type_in(&mut ui, "Style name", "Quote");
    ok(&mut ui);
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 1", "Manage Styles...");
    click_label(&mut ui, "Heading 2");
    ui.click_at(ui.h.get_by_label("Rename...").rect().center());
    ui.settle();
    assert!(ui.app().manage_dialog.as_ref().unwrap().rename.is_none(), "a built-in cannot be renamed");
    click_label(&mut ui, "Quote");
    click_label(&mut ui, "Rename...");
    type_in(&mut ui, "New style name", "Pull Quote");
    // A name another style has is refused with a message.
    type_in(&mut ui, "New style name", "Heading 3");
    click_label(&mut ui, "  Rename  ");
    ui.h.get_by_label_contains("already a style named");
    type_in(&mut ui, "New style name", "Pull Quote");
    click_label(&mut ui, "  Rename  ");
    assert!(ui.doc().styles.iter().any(|s| s.name == "Pull Quote"));
    assert!(!ui.doc().styles.iter().any(|s| s.name == "Quote"));
}

#[test]
fn deleting_a_style_in_manage_styles_puts_its_paragraphs_back_in_normal() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    click_label(&mut ui, "Heading 1");
    let h1 = style_id(&ui, "Heading 1");
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 1", "Manage Styles...");
    click_label(&mut ui, "Delete");
    click_label(&mut ui, "     Close     ");
    assert!(ui.doc().styles.iter().all(|s| s.id != h1));
    assert!(paras(&ui).iter().all(|p| p.style == NORMAL && p.runs[0].font == "Calibri" && p.runs[0].size_pt == 10.0));
    // Normal has no Delete.
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Normal", "Manage Styles...");
    assert_eq!(ui.app().manage_dialog.as_ref().unwrap().selected, NORMAL);
    assert!(ui.h.get_by_label("Delete").accesskit_node().is_disabled());
    ui.key(NONE, Key::Escape);
    assert!(ui.app().manage_dialog.is_none());
    ui.undo();
    assert!(ui.doc().styles.iter().any(|s| s.id == h1));
    assert!(paras(&ui).iter().all(|p| p.style == h1));
}

#[test]
fn update_style_to_match_selection_changes_the_style() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    click_label(&mut ui, "Body Text");
    ui.app().exec(Command::FormatRuns {
        page: 0,
        id: A,
        cell: None,
        range: 0..11,
        change: kernpage_core::CharChange::Size(19.0),
    });
    ui.settle();
    // A caret in the first paragraph is enough.
    ui.app().edit = None;
    select(&mut ui);
    ui.app().exec(Command::UpdateStyleFromSelection { page: 0, id: A, cell: None, range: 0..0 });
    ui.settle();
    let bt = style_id(&ui, "Body Text");
    assert_eq!(styles::resolve(&ui.doc().styles, bt).size_pt, 19.0);
    assert!(paras(&ui).iter().all(|p| p.runs[0].size_pt == 19.0));
}

#[test]
fn the_dialogs_own_the_keyboard_and_escape_closes_them() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 1", "Manage Styles...");
    ui.key(NONE, Key::Escape);
    assert!(ui.app().manage_dialog.is_none());
    let before = ui.revision();
    open_gallery(&mut ui);
    click_label(&mut ui, "New Style...");
    ui.key(NONE, Key::Escape);
    assert!(ui.app().style_dialog.is_none());
    assert_eq!(ui.revision(), before);
}

#[test]
fn style_names_are_drawn_in_proportion_to_their_size() {
    use crate::styles_ui::name_px;
    assert_eq!(name_px(5.0), 9.0);
    assert_eq!(name_px(10.0), 12.0);
    assert_eq!(name_px(18.0), 21.6);
    assert_eq!(name_px(48.0), 26.0);
    assert!(name_px(12.0) < name_px(14.0));
}

#[test]
fn the_gallery_has_two_sections_and_a_plain_sort() {
    let mut ui = text_ui();
    // Put the text in Heading 2: Normal and Heading 2 are in use, the rest are not.
    open_gallery(&mut ui);
    click_label(&mut ui, "Heading 2");
    open_gallery(&mut ui);
    let y = |ui: &TestUi, l: &str| ui.h.get_by_label(l).rect().top();
    let (in_use, other) = (y(&ui, "Styles in use"), y(&ui, "Other styles"));
    assert!(in_use < y(&ui, "Heading 2") && y(&ui, "Heading 2") < other);
    assert!(in_use < y(&ui, "Normal") && y(&ui, "Normal") < other);
    // "Accent Text 10" follows "Accent Text" (not "Accent Text 9").
    ui.h.get_by_label("Accent Text 10").scroll_to_me();
    ui.settle();
    assert!(y(&ui, "Accent Text 10") > other);
    let (a, a10, a2) = (y(&ui, "Accent Text"), y(&ui, "Accent Text 10"), y(&ui, "Accent Text 2"));
    assert!(a < a10 && a10 < a2, "{a} {a10} {a2}");
    // Only the two commands are left at the bottom.
    ui.h.get_by_label("Import Styles...");
    ui.h.get_by_label("New Style...");
    assert!(ui.h.query_by_label("Manage Styles...").is_none());
    assert!(ui.h.query_by_label("Delete").is_none());
}

#[test]
fn a_tile_menu_applies_updates_modifies_duplicates_and_deletes() {
    let mut ui = text_ui();
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 3", "Apply Style");
    let h3 = style_id(&ui, "Heading 3");
    assert!(paras(&ui).iter().all(|p| p.style == h3));
    // Update another style to match the selection.
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Body Text", "Update Style to Match Selection");
    let bt = style_id(&ui, "Body Text");
    assert_eq!(styles::resolve(&ui.doc().styles, bt).font, styles::resolve(&ui.doc().styles, h3).font);
    // Duplicate.
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 3", "Duplicate");
    assert!(ui.doc().styles.iter().any(|s| s.name == "Heading 3 Copy"));
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 3", "Duplicate");
    assert!(ui.doc().styles.iter().any(|s| s.name == "Heading 3 Copy 2"));
    // Modify opens the Style dialog on it.
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 3 Copy", "Modify...");
    assert!(ui.app().style_dialog.is_some());
    ui.key(NONE, Key::Escape);
    // Rename opens Manage Styles on the rename row; built-in styles cannot be renamed.
    open_gallery(&mut ui);
    ui.h.get_by_label("Heading 3 Copy").scroll_to_me();
    ui.settle();
    right_click(&mut ui, "Heading 3 Copy");
    ui.settle();
    assert!(ui.h.get_by_label("Rename...").accesskit_node().is_disabled() == false);
    ui.h.get_by_label("Rename...").click();
    ui.settle();
    let m = ui.app().manage_dialog.clone().unwrap();
    assert_eq!(m.rename.as_deref(), Some("Heading 3 Copy"));
    ui.key(NONE, Key::Escape);
    open_gallery(&mut ui);
    ui.h.get_by_label("Heading 3").scroll_to_me();
    ui.settle();
    right_click(&mut ui, "Heading 3");
    ui.settle();
    assert!(ui.h.get_by_label("Rename...").accesskit_node().is_disabled());
    ui.key(NONE, Key::Escape);
    ui.key(NONE, Key::Escape);
    // Delete: the paragraphs in it go to Normal; Normal has no Delete.
    // (Escape also dropped the selection.)
    select(&mut ui);
    open_gallery(&mut ui);
    tile_menu(&mut ui, "Heading 3", "Delete");
    assert!(ui.doc().styles.iter().all(|s| s.id != h3));
    assert!(paras(&ui).iter().all(|p| p.style == NORMAL));
    open_gallery(&mut ui);
    right_click(&mut ui, "Normal");
    ui.settle();
    assert!(ui.h.get_by_label("Delete").accesskit_node().is_disabled());
}

#[test]
fn import_styles_brings_in_another_files_styles_in_one_undo_step() {
    let mut ui = text_ui();
    // A .kern file whose Heading 1 is changed and that has one more style.
    let mut other = ui.doc().clone();
    let h1 = other.styles.iter().position(|s| s.name == "Heading 1").unwrap();
    other.styles[h1].size_pt = Some(40.0);
    let next = styles::next_style_id(&other.styles);
    other.styles.push(styles::Style::new(next, "Imported Note", Some(NORMAL)));
    let path = ui.env.files.join("styles-source.kern");
    std::fs::write(&path, kernpage_core::native::write_kern(&other).unwrap()).unwrap();
    // Put the text in Heading 1 first, so it follows the replaced formatting.
    open_gallery(&mut ui);
    click_label(&mut ui, "Heading 1");
    let before = ui.doc().styles.len();
    open_gallery(&mut ui);
    ui.dialogs.script_open(Some(path));
    click_label(&mut ui, "Import Styles...");
    let opens = ui.dialogs.opens();
    assert_eq!(opens.last().unwrap().title, "Import Styles");
    assert!(opens.last().unwrap().filters[0].extensions.iter().any(|e| e == "pub"));
    assert_eq!(ui.doc().styles.len(), before + 1);
    let h1 = style_id(&ui, "Heading 1");
    assert_eq!(styles::resolve(&ui.doc().styles, h1).size_pt, 40.0);
    assert!(paras(&ui).iter().all(|p| p.runs[0].size_pt == 40.0));
    style_id(&ui, "Imported Note");
    ui.undo();
    assert_eq!(ui.doc().styles.len(), before);
    assert_eq!(styles::resolve(&ui.doc().styles, h1).size_pt, 18.0);
    // Cancelling the picker changes nothing.
    open_gallery(&mut ui);
    ui.dialogs.script_open(None);
    click_label(&mut ui, "Import Styles...");
    assert_eq!(ui.doc().styles.len(), before);
}

