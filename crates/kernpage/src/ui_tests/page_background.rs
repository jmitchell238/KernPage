//! Page Design > Background: the drop-down, the Page Background dialog, undo, saving and the
//! master page's background showing on a page that has none (spec 4Y), driven with real clicks.

use super::support::*;
use crate::app::Tab;
use eframe::egui::{
    accesskit::{Role, Toggled},
    Key, Modifiers,
};
use egui_kittest::kittest::{NodeT, Queryable};
use kernpage_core::{BgColor, Command, PageBackground, Rgb, DEFAULT_SCHEME};

const NONE: Modifiers = Modifiers::NONE;

fn design_tab() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![rect_shape(1.0, 1.0, 2.0, 1.5)]));
    ui.click_tab("Page Design");
    assert_eq!(ui.tab(), Tab::PageDesign);
    ui
}

fn own(ui: &TestUi, page: usize) -> Option<PageBackground> {
    ui.doc().pages[page].background.clone()
}

fn accent(i: usize) -> BgColor {
    BgColor::scheme(i as u8, DEFAULT_SCHEME[i])
}

/// Open the Background drop-down and click `item` (a menu item or a swatch's name).
fn pick(ui: &mut TestUi, item: &str) {
    ui.click_ribbon("Background");
    ui.h.get_by_label(item).click();
    ui.settle();
}

fn open_dialog() -> TestUi {
    let mut ui = design_tab();
    pick(&mut ui, "More Backgrounds...");
    assert!(
        ui.app().background_dialog.is_some(),
        "the menu item opened the dialog"
    );
    ui.h.get_by_label("Page Background");
    ui
}

/// The dialog's number box is the last text box on screen (the ribbon has some too).
fn type_transparency(ui: &mut TestUi, text: &str) {
    let all = ui.h.get_all_by_role(Role::TextInput).count();
    let node =
        ui.h.get_all_by_role(Role::TextInput)
            .nth(all - 1)
            .expect("text box");
    node.click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(text);
}

fn ok(ui: &mut TestUi) {
    ui.h.get_by_label("     OK     ").click();
    ui.settle();
}

#[test]
fn the_button_is_a_live_drop_down_and_apply_image_waits_for_phase_two() {
    let mut ui = design_tab();
    assert!(ui.ribbon("Background").enabled);
    assert!(
        !ui.ribbon("Apply Image").enabled,
        "Apply Image is a later step"
    );
    ui.click_ribbon("Background");
    for item in [
        "No Background",
        "Solid colour",
        "Gradient",
        "More Backgrounds...",
    ] {
        ui.h.get_by_label(item);
    }
    for name in [
        "Main", "Accent 1", "Accent 2", "Accent 3", "Accent 4", "Accent 5",
    ] {
        ui.h.get_by_label(&format!("Solid colour: {name}"));
    }
    for name in ["Accent 1", "Accent 2", "Accent 3", "Accent 4", "Accent 5"] {
        ui.h.get_by_label(&format!("Gradient: {name}"));
    }
    assert_eq!(ui.undo_steps(), 0, "opening the menu changes nothing");
}

#[test]
fn no_background_is_checked_while_the_page_has_none() {
    let mut ui = design_tab();
    ui.click_ribbon("Background");
    assert_eq!(
        ui.h.get_by_label("No Background")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    ui.key(NONE, Key::Escape);
    pick(&mut ui, "Solid colour: Accent 1");
    ui.click_ribbon("Background");
    assert_eq!(
        ui.h.get_by_label("No Background")
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
}

#[test]
fn a_solid_swatch_sets_a_scheme_colour_and_one_undo_removes_it() {
    let mut ui = design_tab();
    pick(&mut ui, "Solid colour: Accent 2");
    assert_eq!(own(&ui, 0), Some(PageBackground::solid(accent(2))));
    assert_eq!(ui.undo_steps(), 1);
    ui.undo();
    assert_eq!(own(&ui, 0), None);
    ui.key(Modifiers::COMMAND, Key::Y);
    assert_eq!(own(&ui, 0), Some(PageBackground::solid(accent(2))), "redo");
}

#[test]
fn a_gradient_swatch_fades_the_accent_to_white_top_to_bottom() {
    let mut ui = design_tab();
    pick(&mut ui, "Gradient: Accent 3");
    assert_eq!(
        own(&ui, 0),
        Some(PageBackground::Gradient {
            fore: accent(3),
            back: BgColor::rgb(Rgb::WHITE),
            angle_deg: 0.0
        })
    );
    // The swatch of the colour on the page has the heavier outline: it is a real choice.
    pick(&mut ui, "Solid colour: Main");
    assert_eq!(own(&ui, 0), Some(PageBackground::solid(accent(0))));
    assert_eq!(ui.undo_steps(), 2);
}

#[test]
fn no_background_removes_it() {
    let mut ui = design_tab();
    pick(&mut ui, "Solid colour: Accent 1");
    pick(&mut ui, "No Background");
    assert_eq!(own(&ui, 0), None);
    assert_eq!(ui.undo_steps(), 2);
    // Choosing it on a page that has none adds no undo step.
    pick(&mut ui, "No Background");
    assert_eq!(ui.undo_steps(), 2);
}

#[test]
fn the_background_is_drawn_on_the_canvas_and_in_the_thumbnails_at_once() {
    let mut ui = design_tab();
    crate::pagebg::probe::clear();
    ui.settle();
    assert!(
        crate::pagebg::probe::drawn().is_empty(),
        "no background, none drawn"
    );
    pick(&mut ui, "Solid colour: Accent 1");
    crate::pagebg::probe::clear();
    ui.settle();
    let drawn = crate::pagebg::probe::drawn();
    let bg = PageBackground::solid(accent(1));
    assert!(drawn.iter().all(|(_, b)| *b == bg), "{drawn:?}");
    let canvas = drawn.iter().map(|(r, _)| r.width()).fold(0.0, f32::max);
    let smallest = drawn
        .iter()
        .map(|(r, _)| r.width())
        .fold(f32::MAX, f32::min);
    assert!(
        drawn.len() >= 2,
        "the canvas and the page thumbnail: {drawn:?}"
    );
    assert!(
        smallest < canvas / 2.0,
        "a thumbnail is smaller than the page on the canvas"
    );
}

#[test]
fn more_backgrounds_makes_a_solid_colour_with_transparency() {
    let mut ui = open_dialog();
    assert_eq!(
        ui.app().background_dialog.as_ref().unwrap().kind,
        crate::background_dialog::Kind::None
    );
    ui.h.get_by_label("Solid colour").click();
    ui.settle();
    ui.h.get_by_label("Colour:");
    ui.h.get_by_label("Transparency:");
    type_transparency(&mut ui, "40");
    ok(&mut ui);
    assert!(ui.app().background_dialog.is_none(), "OK closes the dialog");
    match own(&ui, 0) {
        Some(PageBackground::Solid { transparency, .. }) => {
            assert!((transparency - 0.4).abs() < 1e-6)
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(ui.undo_steps(), 1);
}

#[test]
fn the_dialog_makes_a_gradient_with_a_direction_and_shows_the_current_one_again() {
    let mut ui = open_dialog();
    ui.h.get_by_label("Gradient").click();
    ui.settle();
    ui.h.get_by_label("Colour 1:");
    ui.h.get_by_label("Colour 2:");
    ui.h.get_by_label("Direction:");
    ui.h.get_by_label("Left to right").click();
    ui.settle();
    ok(&mut ui);
    let bg = own(&ui, 0).expect("a gradient");
    assert!(
        matches!(bg, PageBackground::Gradient { angle_deg, .. } if angle_deg == -90.0),
        "{bg:?}"
    );
    // Opening it again shows the page's own background.
    pick(&mut ui, "More Backgrounds...");
    assert_eq!(
        ui.app().background_dialog.as_ref().unwrap().kind,
        crate::background_dialog::Kind::Gradient
    );
    ui.h.get_by_label("Top to bottom").click();
    ui.settle();
    ok(&mut ui);
    assert!(
        matches!(own(&ui, 0), Some(PageBackground::Gradient { angle_deg, .. }) if angle_deg == 0.0)
    );
    // None in the dialog removes it.
    pick(&mut ui, "More Backgrounds...");
    ui.h.get_by_label("None").click();
    ui.settle();
    ok(&mut ui);
    assert_eq!(own(&ui, 0), None);
}

#[test]
fn cancel_and_escape_change_nothing_and_a_bad_transparency_keeps_the_dialog_open() {
    let mut ui = open_dialog();
    ui.h.get_by_label("Solid colour").click();
    ui.settle();
    type_transparency(&mut ui, "101");
    ok(&mut ui);
    assert!(ui.app().background_dialog.is_some(), "invalid: stays open");
    assert_eq!(own(&ui, 0), None);
    ui.h.get_by_label("  Cancel  ").click();
    ui.settle();
    assert!(ui.app().background_dialog.is_none());
    assert_eq!(ui.undo_steps(), 0);
    pick(&mut ui, "More Backgrounds...");
    ui.h.get_by_label("Solid colour").click();
    ui.settle();
    ui.key(NONE, Key::Escape);
    assert!(
        ui.app().background_dialog.is_none(),
        "Esc closes the dialog"
    );
    assert_eq!(own(&ui, 0), None);
    assert_eq!(ui.undo_steps(), 0);
}

#[test]
fn a_page_without_a_background_shows_its_masters_and_its_own_replaces_it() {
    let mut ui = TestUi::with_pub_sample("gen/bg-master-solid.pub");
    ui.wait_for_fonts();
    let light = PageBackground::solid(BgColor::rgb(Rgb(0xFF, 0xFF, 0x80)));
    assert_eq!(own(&ui, 0), None);
    crate::pagebg::probe::clear();
    ui.settle();
    let drawn = crate::pagebg::probe::drawn();
    assert!(
        !drawn.is_empty() && drawn.iter().all(|(_, b)| *b == light),
        "the master's: {drawn:?}"
    );
    // The page's own replaces it.
    ui.click_tab("Page Design");
    pick(&mut ui, "Solid colour: Accent 1");
    crate::pagebg::probe::clear();
    ui.settle();
    let own_bg = own(&ui, 0).unwrap();
    assert!(crate::pagebg::probe::drawn()
        .iter()
        .all(|(_, b)| *b == own_bg));
    // And back: with none the master's shows again.
    pick(&mut ui, "No Background");
    crate::pagebg::probe::clear();
    ui.settle();
    assert!(crate::pagebg::probe::drawn()
        .iter()
        .all(|(_, b)| *b == light));
}

#[test]
fn while_editing_a_master_the_background_belongs_to_the_master() {
    let mut ui = TestUi::with_pub_sample("gen/bg-master-solid.pub");
    ui.app().enter_master_view(Some(0));
    ui.settle();
    ui.click_tab("Page Design");
    pick(&mut ui, "Solid colour: Accent 4");
    let want = PageBackground::solid(BgColor::scheme(4, ui.doc().scheme()[4]));
    assert_eq!(ui.doc().masters[0].background, Some(want.clone()));
    assert_eq!(
        ui.doc().pages[0].background,
        None,
        "the page itself is untouched"
    );
    crate::pagebg::probe::clear();
    ui.settle();
    assert!(
        crate::pagebg::probe::drawn()
            .iter()
            .all(|(_, b)| *b == want),
        "the master page shows it"
    );
    ui.undo();
    assert_eq!(
        ui.doc().masters[0]
            .background
            .as_ref()
            .map(|b| matches!(b, PageBackground::Solid { .. })),
        Some(true)
    );
    pick(&mut ui, "No Background");
    assert_eq!(ui.doc().masters[0].background, None);
    // Leaving the master view shows the page, whose master now has none.
    ui.app().leave_master_view();
    ui.settle();
    assert_eq!(ui.doc().shown_background(0), None);
}

#[test]
fn saving_and_reopening_keeps_the_background() {
    let mut ui = design_tab();
    pick(&mut ui, "Solid colour: Accent 2");
    let target = ui.env.files.join("bg.pub");
    ui.dialogs.script_save(Some(target.clone()));
    ui.key(CTRL, Key::S);
    assert!(
        ui.app().error.is_none(),
        "{:?}",
        ui.app().error.as_ref().map(|e| e.to_string())
    );
    let file = pub_format::read(&target).unwrap();
    assert!(
        matches!(file.pages[0].background, Some(pub_format::Background::Solid { color: pub_format::Color::Scheme(2), transparency }) if transparency == 0.0),
        "{:?}",
        file.pages[0].background
    );
    // Opened again, the background is there; a gradient on a second save too.
    let mut again = TestUi::start_in(ui.env.clone());
    again.app().open_path(&target);
    again.settle();
    assert_eq!(
        again.doc().pages[0]
            .background
            .as_ref()
            .map(|b| matches!(b, PageBackground::Solid { color, .. } if color.scheme == Some(2))),
        Some(true)
    );
    again.click_tab("Page Design");
    pick(&mut again, "Gradient: Accent 5");
    again.key(CTRL, Key::S);
    assert!(again.app().error.is_none());
    let file = pub_format::read(&target).unwrap();
    assert!(
        matches!(
            file.pages[0].background,
            Some(pub_format::Background::Gradient { .. })
        ),
        "{:?}",
        file.pages[0].background
    );
    assert!(
        file.pages[0].shapes.len() == 1,
        "only the rectangle is a shape"
    );
}

#[test]
fn a_pictures_background_from_a_file_survives_an_unrelated_edit_and_save() {
    let (mut ui, copy) = {
        let mut ui = TestUi::start();
        let copy = ui.env.files.join("pic.pub");
        std::fs::copy(sample("gen/bg-picture.pub"), &copy).unwrap();
        ui.app().open_path(&copy);
        ui.settle();
        (ui, copy)
    };
    assert!(matches!(own(&ui, 0), Some(PageBackground::Picture { .. })));
    // The dialog keeps it as a choice, and Cancel leaves it.
    ui.click_tab("Page Design");
    pick(&mut ui, "More Backgrounds...");
    ui.h.get_by_label("Picture, texture or pattern from the file");
    ui.h.get_by_label("  Cancel  ").click();
    ui.settle();
    assert!(matches!(own(&ui, 0), Some(PageBackground::Picture { .. })));
    // An edit elsewhere (a new page) and a save keep the picture in the file.
    ui.app().exec(Command::InsertPage { after: 0 });
    ui.key(CTRL, Key::S);
    assert!(ui.app().error.is_none());
    if let Some(crate::app::Prompt::Unsupported { items, .. }) = &ui.app().prompt {
        panic!("unsupported: {items:?}");
    }
    let file = pub_format::read(&copy).unwrap();
    assert_eq!(file.pages.len(), 2);
    assert!(matches!(
        file.pages[0].background,
        Some(pub_format::Background::Picture { .. })
    ));
    assert_eq!(file.pages[1].background, None);
}
