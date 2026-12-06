//! Page Design > Background: the drop-down, the Page Background dialog, undo, saving and the
//! master page's background showing on a page that has none (spec 4Y), driven with real clicks.

use super::support::*;
use crate::app::Tab;
use eframe::egui::{
    accesskit::{Role, Toggled},
    Key, Modifiers,
};
use egui_kittest::kittest::{NodeT, Queryable};
use crate::filedialog::{Filter, OpenRequest};
use kernpage_core::{BgColor, Command, PageBackground, PictureFormat, Rgb, ShapeKind, DEFAULT_SCHEME};
use std::path::PathBuf;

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
fn the_button_is_a_live_drop_down_and_apply_image_needs_a_selected_picture() {
    let mut ui = design_tab();
    assert!(ui.ribbon("Background").enabled);
    assert!(
        !ui.ribbon("Apply Image").enabled,
        "no picture is selected"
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
    // The dialog shows it as the Picture choice, and Cancel leaves it.
    ui.click_tab("Page Design");
    pick(&mut ui, "More Backgrounds...");
    assert_eq!(
        ui.app().background_dialog.as_ref().unwrap().kind,
        crate::background_dialog::Kind::Picture
    );
    ui.h.get_by_label("Current picture");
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

// ---- pictures: the dialog, Apply Image ----------------------------------------------------------

fn asset(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/assets")
        .join(name)
}

fn picture_filters() -> Vec<Filter> {
    vec![Filter::new("Pictures", &["png", "jpg", "jpeg"])]
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(asset(name)).unwrap()
}

/// A page with a rectangle (id 1) and the red picture inserted through Home > Pictures (it is
/// selected), on the Page Design tab.
fn with_selected_picture() -> TestUi {
    let mut ui = TestUi::with_doc(letter_doc(vec![rect_shape(1.0, 1.0, 2.0, 1.5)]));
    ui.dialogs.script_open(Some(asset("red4x3.png")));
    ui.click_ribbon("Pictures");
    assert_eq!(ui.shapes().len(), 2);
    ui.click_tab("Page Design");
    ui
}

fn picture_shape_id(ui: &TestUi) -> u64 {
    ui.shapes()
        .iter()
        .find(|s| matches!(s.kind, ShapeKind::Picture { .. }))
        .expect("a picture")
        .id
}

fn pictures_on_page(ui: &TestUi) -> usize {
    ui.shapes()
        .iter()
        .filter(|s| matches!(s.kind, ShapeKind::Picture { .. }))
        .count()
}

/// Click the arrow part of the large Apply Image split button.
fn apply_image_arrow(ui: &mut TestUi) {
    let b = ui.ribbon("Apply Image");
    if b.rect.height() > 40.0 {
        ui.click_at(b.rect.center_bottom() - eframe::egui::Vec2::new(0.0, 6.0));
    } else {
        // A reduced ribbon shows it as a small split button.
        ui.click_ribbon_arrow("Apply Image");
    }
}

#[test]
fn the_dialogs_picture_choice_needs_a_file_and_makes_a_stretched_background() {
    let mut ui = open_dialog();
    ui.h.get_by_label("Picture").click();
    ui.settle();
    ui.h.get_by_label("Choose Picture...");
    ui.h.get_by_label("No picture chosen");
    ui.h.get_by_label("Choose a picture.");
    // Nothing chosen yet: OK keeps the dialog open.
    ok(&mut ui);
    assert!(ui.app().background_dialog.is_some());
    assert_eq!(own(&ui, 0), None);
    // The same picker as Insert > Pictures; cancelling it chooses nothing.
    ui.dialogs.script_open(None);
    ui.h.get_by_label("Choose Picture...").click();
    ui.settle();
    ui.h.get_by_label("No picture chosen");
    ui.dialogs.script_open(Some(asset("red4x3.png")));
    ui.h.get_by_label("Choose Picture...").click();
    ui.settle();
    assert_eq!(
        ui.dialogs.opens(),
        vec![
            OpenRequest { title: "Insert Picture".into(), filters: picture_filters() },
            OpenRequest { title: "Insert Picture".into(), filters: picture_filters() },
        ]
    );
    ui.h.get_by_label("red4x3.png");
    assert!(ui.h.query_by_label("Choose a picture.").is_none());
    // The preview shows the picture.
    crate::background_dialog::preview_probe::clear();
    ui.settle();
    assert_eq!(crate::background_dialog::preview_probe::drawn().first(), Some(&false));
    ok(&mut ui);
    assert!(ui.app().background_dialog.is_none());
    match own(&ui, 0) {
        Some(PageBackground::Picture { data, format }) => {
            assert_eq!(format, PictureFormat::Png);
            assert_eq!(*data, bytes("red4x3.png"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(ui.undo_steps(), 1);
    assert!(ui.dialogs.all_used());
    ui.undo();
    assert_eq!(own(&ui, 0), None);
}

#[test]
fn the_dialogs_tiled_picture_choice_repeats_the_picture_and_keeps_the_choice_between_kinds() {
    let mut ui = open_dialog();
    ui.h.get_by_label("Tiled picture").click();
    ui.settle();
    ui.dialogs.script_open(Some(asset("green8x6.jpg")));
    ui.h.get_by_label("Choose Picture...").click();
    ui.settle();
    ui.h.get_by_label("green8x6.jpg");
    crate::background_dialog::preview_probe::clear();
    ui.settle();
    assert_eq!(crate::background_dialog::preview_probe::drawn().first(), Some(&true));
    // Switching to Picture keeps the chosen file.
    ui.h.get_by_label("Picture").click();
    ui.settle();
    ui.h.get_by_label("green8x6.jpg");
    ui.h.get_by_label("Tiled picture").click();
    ui.settle();
    ok(&mut ui);
    match own(&ui, 0) {
        Some(PageBackground::Tiled { data, format }) => {
            assert_eq!(format, PictureFormat::Jpeg);
            assert_eq!(*data, bytes("green8x6.jpg"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(ui.undo_steps(), 1);
}

#[test]
fn a_file_that_is_not_a_picture_is_refused_and_the_dialog_stays_as_it_was() {
    let mut ui = open_dialog();
    ui.h.get_by_label("Picture").click();
    ui.settle();
    let bad = ui.env.files.join("fake.png");
    std::fs::write(&bad, b"not an image at all").unwrap();
    ui.dialogs.script_open(Some(bad));
    ui.h.get_by_label("Choose Picture...").click();
    ui.settle();
    let msg = ui.app().error.clone().unwrap_or_default();
    assert!(msg.contains("fake.png"), "{msg}");
    assert!(ui.app().background_dialog.as_ref().unwrap().picture.is_none());
}

#[test]
fn reopening_the_dialog_shows_the_picture_background_and_none_removes_it() {
    let mut ui = design_tab();
    ui.app().exec(Command::SetPageBackground {
        page: 0,
        background: Some(PageBackground::Tiled {
            data: std::sync::Arc::new(bytes("red4x3.png")),
            format: PictureFormat::Png,
        }),
    });
    ui.settle();
    // The Background drop-down checks nothing: not "No Background", and it still offers the rest.
    ui.click_ribbon("Background");
    assert_eq!(
        ui.h.get_by_label("No Background").accesskit_node().toggled(),
        Some(Toggled::False)
    );
    ui.key(NONE, Key::Escape);
    pick(&mut ui, "More Backgrounds...");
    let d = ui.app().background_dialog.as_ref().unwrap();
    assert_eq!(d.kind, crate::background_dialog::Kind::Tiled);
    ui.h.get_by_label("Current picture");
    ui.h.get_by_label("None").click();
    ui.settle();
    ok(&mut ui);
    assert_eq!(own(&ui, 0), None);
    ui.undo();
    assert!(matches!(own(&ui, 0), Some(PageBackground::Tiled { .. })));
    // No Background in the drop-down removes it too.
    pick(&mut ui, "No Background");
    assert_eq!(own(&ui, 0), None);
}

#[test]
fn apply_image_is_enabled_only_while_exactly_one_picture_is_selected() {
    let mut ui = with_selected_picture();
    let pic = picture_shape_id(&ui);
    assert_eq!(ui.selected(), vec![pic]);
    assert!(ui.ribbon("Apply Image").enabled);
    assert_eq!(
        ui.ribbon("Use the selected picture as the page background").label,
        "Apply Image"
    );
    // A rectangle alone: greyed. The picture and the rectangle together: greyed.
    ui.click_at(ui.center_of(1));
    assert!(!ui.ribbon("Apply Image").enabled, "a rectangle is not a picture");
    ui.click_at(ui.center_of(pic));
    assert!(ui.ribbon("Apply Image").enabled);
    ui.click_mods(ui.center_of(1), eframe::egui::Modifiers::SHIFT);
    assert_eq!(ui.selected().len(), 2);
    assert!(!ui.ribbon("Apply Image").enabled, "two objects");
    // Nothing selected: greyed, and clicking it does nothing.
    ui.click_at(eframe::egui::pos2(5.0, 400.0));
    let steps = ui.undo_steps();
    let r = ui.ribbon("Apply Image").rect.center();
    ui.click_at(r);
    assert_eq!(ui.undo_steps(), steps);
    assert_eq!(own(&ui, 0), None);
}

#[test]
fn apply_image_stretches_the_picture_over_the_page_and_removes_it_in_one_undo_step() {
    let mut ui = with_selected_picture();
    let steps = ui.undo_steps();
    ui.click_ribbon("Apply Image");
    assert_eq!(ui.undo_steps(), steps + 1, "one undo step for both changes");
    assert_eq!(pictures_on_page(&ui), 0, "the picture left the page");
    assert_eq!(ui.shapes().len(), 1);
    match own(&ui, 0) {
        Some(PageBackground::Picture { data, format }) => {
            assert_eq!(format, PictureFormat::Png);
            assert_eq!(*data, bytes("red4x3.png"));
        }
        other => panic!("{other:?}"),
    }
    assert!(ui.selected().is_empty());
    assert!(!ui.ribbon("Apply Image").enabled);
    // It is drawn on the canvas.
    crate::pagebg::probe::clear();
    ui.settle();
    assert!(crate::pagebg::probe::drawn()
        .iter()
        .any(|(_, b)| matches!(b, PageBackground::Picture { .. })));
    // One undo brings the picture back and the old (no) background; redo does both again.
    ui.undo();
    assert_eq!(pictures_on_page(&ui), 1);
    assert_eq!(own(&ui, 0), None);
    ui.key(CTRL, Key::Y);
    assert_eq!(pictures_on_page(&ui), 0);
    assert!(matches!(own(&ui, 0), Some(PageBackground::Picture { .. })));
}

#[test]
fn the_apply_image_menu_fills_or_tiles_the_page_and_undo_restores_the_old_background() {
    let mut ui = with_selected_picture();
    // The page already has a colour: Tile Page replaces it, undo gives it back.
    pick(&mut ui, "Solid colour: Accent 2");
    ui.click_at(ui.center_of(picture_shape_id(&ui)));
    apply_image_arrow(&mut ui);
    ui.h.get_by_label("Fill Page");
    ui.h.get_by_label("Tile Page").click();
    ui.settle();
    assert!(matches!(own(&ui, 0), Some(PageBackground::Tiled { .. })), "{:?}", own(&ui, 0));
    assert_eq!(pictures_on_page(&ui), 0);
    ui.undo();
    assert_eq!(own(&ui, 0), Some(PageBackground::solid(accent(2))));
    assert_eq!(pictures_on_page(&ui), 1);
    // Fill Page from the menu is the same as the button.
    ui.click_at(ui.center_of(picture_shape_id(&ui)));
    apply_image_arrow(&mut ui);
    ui.h.get_by_label("Fill Page").click();
    ui.settle();
    assert!(matches!(own(&ui, 0), Some(PageBackground::Picture { .. })));
    assert_eq!(pictures_on_page(&ui), 0);
}

#[test]
fn a_picture_background_and_a_duplicated_page_are_saved_and_reopened() {
    let mut ui = with_selected_picture();
    ui.click_ribbon("Apply Image");
    let want = own(&ui, 0).expect("a picture background");
    // Save As, then reopen: the picture is the page's background and not a shape.
    let target = ui.env.files.join("picbg.pub");
    ui.dialogs.script_save(Some(target.clone()));
    ui.key(CTRL, Key::S);
    assert!(ui.app().error.is_none(), "{:?}", ui.app().error);
    if let Some(crate::app::Prompt::Unsupported { items, .. }) = &ui.app().prompt {
        panic!("unsupported: {items:?}");
    }
    let file = pub_format::read(&target).unwrap();
    assert!(matches!(file.pages[0].background, Some(pub_format::Background::Picture { .. })));
    assert_eq!(file.pages[0].shapes.len(), 1, "only the rectangle is a shape");
    let mut again = TestUi::start_in(ui.env.clone());
    again.app().open_path(&target);
    again.settle();
    assert_eq!(again.doc().pages[0].background, Some(want.clone()));
    // Duplicate the page in the editor and save: the copy has the background too.
    again.app().exec(Command::DuplicatePage { page: 0 });
    assert_eq!(again.doc().pages[1].background, Some(want.clone()));
    again.key(CTRL, Key::S);
    assert!(again.app().error.is_none(), "{:?}", again.app().error);
    if let Some(crate::app::Prompt::Unsupported { items, .. }) = &again.app().prompt {
        panic!("unsupported: {items:?}");
    }
    let file = pub_format::read(&target).unwrap();
    assert_eq!(file.pages.len(), 2);
    assert_eq!(file.pages[0].background, file.pages[1].background);
    assert!(file.pages[1].background.is_some());
}
