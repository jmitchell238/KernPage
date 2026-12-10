//! File > Options > Personalize: the user's name becomes the author of every new publication;
//! opened files keep their own author.

use super::support::*;
use eframe::egui::{accesskit::Role, Key, Modifiers};
use egui_kittest::kittest::Queryable;

fn personalize(ui: &mut TestUi) {
    if !ui.h.state().backstage {
        ui.click_tab("File");
    }
    ui.click_ribbon("nav:Options");
    ui.click_ribbon("optcat:Personalize");
}

fn type_name(ui: &mut TestUi, name: &str) {
    ui.h.get_all_by_role(Role::TextInput).next().expect("the user name box").click();
    ui.settle();
    ui.key(Modifiers::COMMAND, Key::A);
    ui.type_text(name);
}

#[test]
fn the_user_name_option_is_shown_edited_and_saved() {
    let mut ui = TestUi::start();
    personalize(&mut ui);
    ui.h.get_by_label("User name:");
    type_name(&mut ui, "Pastor Jim");
    assert_eq!(ui.app().user_name, "Pastor Jim");
    assert_eq!(
        crate::username::load_from(&crate::username::settings_file()).as_deref(),
        Some("Pastor Jim"),
        "written to the settings folder"
    );
    // A new session reads it back.
    let again = TestUi::start_in(ui.env.clone());
    assert_eq!(again.h.state().user_name, "Pastor Jim");
}

#[test]
fn a_new_blank_publication_starts_with_the_user_as_author() {
    let mut ui = TestUi::start();
    personalize(&mut ui);
    type_name(&mut ui, "Pastor Jim");
    ui.click_ribbon("flat:Done");
    ui.app().backstage = true;
    ui.settle();
    ui.click_ribbon("nav:New");
    ui.click_ribbon("tile:Blank 8.5 x 11\"");
    assert_eq!(ui.doc().properties.author, "Pastor Jim");
}

#[test]
fn a_template_publication_starts_with_the_user_as_author() {
    let mut ui = TestUi::start();
    personalize(&mut ui);
    type_name(&mut ui, "Pastor Jim");
    ui.app().backstage = true;
    ui.click_ribbon("nav:Home");
    ui.click_ribbon("link:More templates");
    ui.settle();
    ui.click_ribbon("tile:Church Bulletin");
    assert_eq!(ui.doc().properties.author, "Pastor Jim");
}

#[test]
fn an_opened_file_keeps_its_own_author() {
    let mut ui = TestUi::start();
    ui.app().set_user_name("Pastor Jim".to_owned());
    ui.app().open_path(&sample("two-boxes.pub"));
    ui.settle();
    assert_ne!(ui.doc().properties.author, "Pastor Jim");
}

#[test]
fn with_no_name_the_author_stays_empty() {
    let mut ui = TestUi::start();
    ui.click_ribbon("tile:Blank 8.5 x 11\"");
    assert_eq!(ui.doc().properties.author, "");
}
