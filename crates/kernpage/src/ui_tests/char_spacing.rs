//! The Character Spacing drop-down and dialog (Home tab > Font group), driven with real clicks:
//! presets, the dialog's OK / Cancel / Apply, undo, a part of the text, and save and reopen.

use super::support::*;
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use kernpage_core::geometry::in_to_emu;
use kernpage_core::{CharSpacing, Paragraph, Rect, Shape, ShapeKind};

const A: u64 = 1;
const CTRL: &str = "Character Spacing";
const NONE: Modifiers = Modifiers::NONE;

fn fresh() -> TestUi {
    let boxed = Shape::new(
        Rect::new(
            in_to_emu(1.0),
            in_to_emu(1.0),
            in_to_emu(4.0),
            in_to_emu(2.0),
        ),
        ShapeKind::TextBox {
            paragraphs: vec![Paragraph::plain("Hello world")],
        },
    );
    TestUi::with_doc(letter_doc(vec![boxed, rect_shape(1.0, 6.0, 2.0, 1.5)]))
}

fn box_ui() -> TestUi {
    let mut ui = fresh();
    ui.click_at(ui.center_of(A));
    assert_eq!(ui.selected(), vec![A]);
    ui
}

fn spacing(ui: &TestUi) -> Vec<(String, CharSpacing)> {
    ui.paragraphs(A)
        .iter()
        .flat_map(|p| p.runs.iter().map(|r| (r.text.clone(), r.spacing)))
        .collect()
}

fn all(ui: &TestUi, s: CharSpacing) -> bool {
    spacing(ui).iter().all(|r| r.1 == s)
}

fn tracking(pct: f32) -> CharSpacing {
    CharSpacing {
        tracking_pct: pct,
        ..Default::default()
    }
}

fn pick(ui: &mut TestUi, item: &str) {
    ui.click_ribbon(CTRL);
    ui.h.get_by_label(item).click();
    ui.settle();
}

fn open_dialog(ui: &mut TestUi) {
    pick(ui, "More Spacing\u{2026}");
    assert!(
        ui.app().char_spacing_dialog.is_some(),
        "the menu item opened the dialog"
    );
    ui.h.get_by_label("Pair kerning");
}

/// The dialog's number boxes are the last four text boxes: scaling, tracking, kerning, pair size.
fn type_into(ui: &mut TestUi, from_end: usize, text: &str) {
    let all = ui.h.get_all_by_role(Role::TextInput).count();
    let node =
        ui.h.get_all_by_role(Role::TextInput)
            .nth(all - from_end)
            .expect("text box");
    node.click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(text);
}

fn button(ui: &mut TestUi, label: &str) {
    ui.h.get_by_label(label).click();
    ui.settle();
}

#[test]
fn the_control_is_live_for_a_text_box_and_greyed_for_a_rectangle() {
    let mut ui = box_ui();
    assert!(ui.ribbon(CTRL).enabled);
    ui.click_at(ui.center_of(2));
    assert!(!ui.ribbon(CTRL).enabled);
}

#[test]
fn the_menu_lists_the_five_presets_and_more_spacing_and_opening_it_changes_nothing() {
    let mut ui = box_ui();
    ui.click_ribbon(CTRL);
    for item in [
        "Very Tight",
        "Tight",
        "Normal",
        "Loose",
        "Very Loose",
        "More Spacing\u{2026}",
    ] {
        ui.h.get_by_label(item);
    }
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn a_preset_sets_the_tracking_with_undo_and_is_checked_afterwards() {
    let mut ui = box_ui();
    for (item, pct) in [
        ("Very Tight", 75.0),
        ("Tight", 87.5),
        ("Loose", 112.5),
        ("Very Loose", 125.0),
        ("Normal", 100.0),
    ] {
        pick(&mut ui, item);
        assert!(all(&ui, tracking(pct)), "{item}");
    }
    assert_eq!(
        ui.paragraphs(A)[0].text(),
        "Hello world",
        "the text is unchanged"
    );
    assert_eq!(ui.undo_steps(), 5, "one step per choice");
    ui.undo();
    assert!(all(&ui, tracking(125.0)));
    // The chosen preset shows as checked in the menu.
    ui.click_ribbon(CTRL);
    let on = format!("{:?}", ui.h.get_by_label("Very Loose"));
    let off = format!("{:?}", ui.h.get_by_label("Normal"));
    assert_ne!(
        on.replace("Very Loose", "").trim(),
        off.replace("Normal", "").trim(),
        "{on} / {off}"
    );
}

#[test]
fn the_dialog_shows_the_selections_values() {
    let mut ui = box_ui();
    pick(&mut ui, "Loose");
    open_dialog(&mut ui);
    let f =
        ui.h.state()
            .char_spacing_dialog
            .as_ref()
            .unwrap()
            .fields
            .clone();
    assert_eq!(
        (
            f.tracking.as_str(),
            f.scaling.as_str(),
            f.pair.as_str(),
            f.kern_by.as_str()
        ),
        ("112.5", "100", "14", "0")
    );
}

#[test]
fn ok_sets_every_value_in_one_undo_step() {
    let mut ui = box_ui();
    open_dialog(&mut ui);
    type_into(&mut ui, 4, "150");
    type_into(&mut ui, 3, "130");
    type_into(&mut ui, 2, "2");
    type_into(&mut ui, 1, "8");
    {
        let d = ui.app().char_spacing_dialog.as_mut().unwrap();
        d.fields.kern_mode = Some(crate::char_spacing_dialog::KernMode::Condense);
    }
    ui.settle();
    button(&mut ui, "     OK     ");
    assert!(
        ui.app().char_spacing_dialog.is_none(),
        "OK closes the dialog"
    );
    let want = CharSpacing {
        tracking_pct: 130.0,
        scaling_pct: 150.0,
        kerning_pt: -2.0,
        pair_kern_pt: 8.0,
    };
    assert!(all(&ui, want), "{:?}", spacing(&ui));
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert!(all(&ui, CharSpacing::default()));
}

#[test]
fn choosing_a_tracking_preset_in_the_dialog_fills_the_box() {
    let mut ui = box_ui();
    open_dialog(&mut ui);
    // The last two combo boxes are the dialog's: tracking, then kerning.
    let n = ui.h.get_all_by_role(Role::ComboBox).count();
    ui.h.get_all_by_role(Role::ComboBox)
        .nth(n - 2)
        .expect("tracking combo")
        .click();
    ui.settle();
    ui.h.get_by_label("Very Tight").click();
    ui.settle();
    assert_eq!(
        ui.h.state()
            .char_spacing_dialog
            .as_ref()
            .unwrap()
            .fields
            .tracking,
        "75"
    );
    button(&mut ui, "     OK     ");
    assert!(all(&ui, tracking(75.0)));
}

#[test]
fn apply_keeps_the_dialog_open_and_cancel_discards_unapplied_changes() {
    let mut ui = box_ui();
    open_dialog(&mut ui);
    type_into(&mut ui, 3, "140");
    button(&mut ui, "  Apply  ");
    assert!(
        ui.app().char_spacing_dialog.is_some(),
        "Apply leaves the dialog open"
    );
    assert!(all(&ui, tracking(140.0)));
    assert_eq!(ui.undo_steps(), 1);
    type_into(&mut ui, 3, "60");
    button(&mut ui, "  Cancel  ");
    assert!(ui.app().char_spacing_dialog.is_none());
    assert!(all(&ui, tracking(140.0)), "the unapplied 60 was dropped");
    assert_eq!(ui.undo_steps(), 1);
}

#[test]
fn escape_changes_nothing_and_a_bad_value_keeps_the_dialog_open() {
    let mut ui = box_ui();
    open_dialog(&mut ui);
    type_into(&mut ui, 4, "wide");
    button(&mut ui, "     OK     ");
    assert!(
        ui.app().char_spacing_dialog.is_some(),
        "invalid: stays open"
    );
    assert!(all(&ui, CharSpacing::default()));
    ui.key(NONE, Key::Escape);
    assert!(
        ui.app().char_spacing_dialog.is_none(),
        "Esc closes the dialog"
    );
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn an_unchanged_dialog_makes_no_undo_step_and_values_are_clamped() {
    let mut ui = box_ui();
    open_dialog(&mut ui);
    button(&mut ui, "     OK     ");
    assert_eq!(ui.undo_steps(), 0);
    open_dialog(&mut ui);
    type_into(&mut ui, 4, "9000");
    button(&mut ui, "     OK     ");
    assert!(all(
        &ui,
        CharSpacing {
            scaling_pct: 600.0,
            ..Default::default()
        }
    ));
}

#[test]
fn only_the_selected_part_of_the_text_is_changed_and_a_mixed_selection_stays_blank() {
    let mut ui = fresh();
    ui.double_click_at(ui.at_in(1.14, 1.12));
    assert!(ui.app().edit.is_some());
    ui.settle();
    ui.set_selection_range(6, 11);
    pick(&mut ui, "Very Loose");
    let got: Vec<(String, f32)> = spacing(&ui)
        .iter()
        .map(|r| (r.0.clone(), r.1.tracking_pct))
        .collect();
    assert_eq!(
        got,
        [("Hello ".to_owned(), 100.0), ("world".to_owned(), 125.0)]
    );
    // Select everything: tracking differs, so its box is blank and left alone by an edit of another.
    ui.set_selection_range(0, 11);
    open_dialog(&mut ui);
    assert_eq!(
        ui.h.state()
            .char_spacing_dialog
            .as_ref()
            .unwrap()
            .fields
            .tracking,
        ""
    );
    type_into(&mut ui, 4, "120");
    button(&mut ui, "     OK     ");
    let got: Vec<(f32, f32)> = spacing(&ui)
        .iter()
        .map(|r| (r.1.tracking_pct, r.1.scaling_pct))
        .collect();
    assert_eq!(got, [(100.0, 120.0), (125.0, 120.0)]);
}

#[test]
fn saved_into_a_pub_and_reopened_the_spacing_is_kept() {
    let mut ui = box_ui();
    open_dialog(&mut ui);
    type_into(&mut ui, 3, "112.5");
    type_into(&mut ui, 4, "90");
    button(&mut ui, "     OK     ");
    let target = ui.env.files.join("spacing.pub");
    ui.dialogs.script_save(Some(target.clone()));
    ui.key(Modifiers::COMMAND, Key::S);
    assert!(ui.app().error.is_none(), "{:?}", ui.app().error);
    let mut again = TestUi::start();
    again.app().open_path(&target);
    assert!(again.app().error.is_none(), "{:?}", again.app().error);
    again.settle();
    let runs: Vec<CharSpacing> = again
        .shapes()
        .iter()
        .filter_map(|s| match &s.kind {
            ShapeKind::TextBox { paragraphs } => Some(
                paragraphs
                    .iter()
                    .flat_map(|p| p.runs.iter().map(|r| r.spacing))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(!runs.is_empty());
    assert!(
        runs.iter()
            .all(|s| s.tracking_pct == 112.5 && s.scaling_pct == 90.0),
        "{runs:?}"
    );
}
