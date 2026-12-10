//! The side of a two-page spread: delete, move or hide the master of one page of a spread, or
//! of both (Pages pane right-click menu). The state and the checks are plain code (tested in
//! `ui_tests::spread_sides`); only `spread_dialog_ui` touches egui. A spread is the pair of
//! pages that face each other: page 1 stands alone on the right, then 2 and 3, 4 and 5, ...

use crate::app::App;
use crate::page_dialog::error_line;
use crate::widgets::ACCENT_COLOR;
use eframe::egui::{self, Key, Stroke};
use kernpage_core::{Command, Document, PageSide};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpreadAct {
    Delete,
    Move,
    /// Hide or show the master page objects.
    Master,
}

#[derive(Clone, Debug)]
pub struct SpreadDialog {
    pub act: SpreadAct,
    /// A page of the spread (0-based): the thumbnail that was right-clicked.
    pub page: usize,
    pub side: PageSide,
    /// Move: the page number (1-based) to place the pages next to, as typed.
    pub target: String,
    /// Move: after (`true`) or before the target page.
    pub after: bool,
    /// Hide master objects (`true`) or show them (`false`).
    pub hide: bool,
}

impl SpreadDialog {
    pub fn new(doc: &Document, act: SpreadAct, page: usize) -> Self {
        let both = doc.spread_pages(page, PageSide::Both);
        // A move starts after the last page that is not in the spread; a master command
        // starts by hiding unless the whole spread hides its master already.
        let target = (0..doc.pages.len()).rev().find(|p| !both.contains(p)).unwrap_or(0);
        let hide = !both.iter().all(|p| doc.pages[*p].ignore_master);
        SpreadDialog { act, page, side: PageSide::Both, target: (target + 1).to_string(), after: true, hide }
    }

    /// The pages (0-based) the chosen side names.
    pub fn pages(&self, doc: &Document) -> Vec<usize> {
        doc.spread_pages(self.page, self.side)
    }

    /// What is wrong with the choice, if anything.
    pub fn validate(&self, doc: &Document) -> Result<(), String> {
        let pages = self.pages(doc);
        if pages.is_empty() {
            return Err("There is no page on that side.".to_owned());
        }
        match self.act {
            SpreadAct::Delete if pages.len() >= doc.pages.len() => {
                Err("A publication needs at least one page.".to_owned())
            }
            SpreadAct::Move => {
                let n = doc.pages.len();
                match self.target.trim().parse::<usize>() {
                    Ok(t) if (1..=n).contains(&t) && !pages.contains(&(t - 1)) => Ok(()),
                    Ok(t) if (1..=n).contains(&t) => Err(format!("Page {t} is one of the pages being moved.")),
                    _ => Err(format!("Type a page number from 1 to {n}.")),
                }
            }
            _ => Ok(()),
        }
    }

    pub fn title(&self) -> &'static str {
        match self.act {
            SpreadAct::Delete => "Delete Pages",
            SpreadAct::Move => "Move Pages",
            SpreadAct::Master => "Master Page Objects",
        }
    }

    /// The label of a side's radio button, with the page numbers.
    pub fn side_label(doc: &Document, page: usize, side: PageSide) -> String {
        let nums = |s| {
            doc.spread_pages(page, s).iter().map(|p| (p + 1).to_string()).collect::<Vec<_>>().join(" and ")
        };
        match side {
            PageSide::Both => format!("Both pages ({})", nums(side)),
            PageSide::Left => format!("Left page only ({})", nums(side)),
            PageSide::Right => format!("Right page only ({})", nums(side)),
        }
    }
}

impl App {
    /// Open the dialog for the spread that shows page `page` (0-based).
    pub fn open_spread_dialog(&mut self, act: SpreadAct, page: usize) {
        if self.master_view.is_some() {
            return;
        }
        let Some(ed) = &self.editor else { return };
        let doc = ed.doc();
        if doc.spread_pages(page, PageSide::Both).len() < 2 {
            return;
        }
        self.spread_dialog = Some(SpreadDialog::new(doc, act, page));
    }

    /// Delete the pages of the spread that shows `page` that `side` names (one undo step).
    pub fn delete_spread_pages_at(&mut self, page: usize, side: PageSide) {
        self.commit_edit();
        let Some(ed) = &mut self.editor else { return };
        let gone = ed.doc().spread_pages(page, side);
        match ed.delete_spread_pages(page, side) {
            Ok(()) => {
                // The page in view stays in view when it is still there, else the page that
                // took its place.
                let cur = self.page - gone.iter().filter(|p| **p < self.page).count();
                self.selection = None;
                self.multi.clear();
                self.page = usize::MAX; // force the view to refresh
                let last = self.page_count().saturating_sub(1);
                self.go_page(cur.min(last));
            }
            Err(e) => self.error = Some(format!("KernPage could not do that: {e}.")),
        }
    }

    /// Move the pages of the spread that shows `page` that `side` names next to the page
    /// `target` (one undo step) and show the first moved page.
    pub fn move_spread_pages_at(&mut self, page: usize, side: PageSide, target: usize, after: bool) {
        self.commit_edit();
        let Some(ed) = &mut self.editor else { return };
        match ed.move_spread_pages(page, side, target, after) {
            Ok(first) => self.go_page(first),
            Err(e) => self.error = Some(format!("KernPage could not do that: {e}.")),
        }
    }

    /// Hide (or show again) the master page objects on the pages of the spread that `side` names.
    pub fn hide_master_on_spread(&mut self, page: usize, side: PageSide, hide: bool) {
        if self.editor.is_none() || self.master_view.is_some() {
            return;
        }
        if self.masters().is_empty() {
            self.exec(Command::EnsureMaster);
        }
        let pages = self.editor.as_ref().map(|e| e.doc().spread_pages(page, side)).unwrap_or_default();
        self.exec(Command::SetIgnoreMaster { pages, ignore: hide });
    }

    pub(crate) fn spread_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.spread_dialog else { return };
        let Some(ed) = &self.editor else {
            self.spread_dialog = None;
            return;
        };
        let doc = ed.doc();
        let (mut ok, mut cancel) = (false, false);
        let error = d.validate(doc).err();
        egui::Modal::new(egui::Id::new("spread_dialog")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(d.title());
            ui.separator();
            let what = match d.act {
                SpreadAct::Delete => "Delete:",
                SpreadAct::Move => "Move:",
                SpreadAct::Master => "Apply to:",
            };
            ui.label(what);
            for side in [PageSide::Both, PageSide::Left, PageSide::Right] {
                let label = SpreadDialog::side_label(doc, d.page, side);
                let there = !doc.spread_pages(d.page, side).is_empty();
                ui.add_enabled_ui(there, |ui| ui.radio_value(&mut d.side, side, label));
            }
            ui.add_space(6.0);
            match d.act {
                SpreadAct::Move => {
                    ui.label("Place them:");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut d.after, false, "Before page");
                        ui.radio_value(&mut d.after, true, "After page");
                        let r = ui.add(egui::TextEdit::singleline(&mut d.target).desired_width(50.0));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Page number"));
                    });
                }
                SpreadAct::Master => {
                    ui.radio_value(&mut d.hide, true, "Hide the master page objects");
                    ui.radio_value(&mut d.hide, false, "Show the master page objects");
                }
                SpreadAct::Delete => {}
            }
            error_line(ui, error.as_deref());
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button("  Cancel  ").clicked();
                ok = ui
                    .add(egui::Button::new("     OK     ").stroke(Stroke::new(1.5, ACCENT_COLOR)))
                    .clicked();
            });
        });
        ctx.input(|i| {
            if i.key_pressed(Key::Enter) {
                ok = true;
            }
            if i.key_pressed(Key::Escape) {
                cancel = true;
            }
        });
        if ok {
            // A choice that cannot work keeps the dialog open; the message is already shown.
            let Some(d) = self.spread_dialog.clone() else { return };
            if d.validate(self.editor.as_ref().map(|e| e.doc()).unwrap()).is_err() {
                return;
            }
            self.spread_dialog = None;
            match d.act {
                SpreadAct::Delete => self.delete_spread_pages_at(d.page, d.side),
                SpreadAct::Move => {
                    let target = d.target.trim().parse::<usize>().unwrap_or(1) - 1;
                    self.move_spread_pages_at(d.page, d.side, target, d.after);
                }
                SpreadAct::Master => self.hide_master_on_spread(d.page, d.side, d.hide),
            }
        } else if cancel {
            self.spread_dialog = None;
        }
    }
}
