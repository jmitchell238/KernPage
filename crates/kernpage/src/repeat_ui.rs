//! Repeating table rows in the Table Layout tab (beyond Publisher): mark the row that is
//! repeated for each data row, group the rows by a column, draw a rule between groups and
//! choose the colours of the groups. Each change is one core command.

use crate::app::App;
use crate::icons::Icon;
use crate::widgets::{self, group, Btn, ACCENT_COLOR};
use eframe::egui::{self, Key, Popup, RichText, Stroke, Ui};
use kernpage_core::repeat::{default_group_fills, TableRepeat};
use kernpage_core::{Command, Rgb, ShapeId, ShapeKind};

/// What the group needs to know about the selected table.
struct Info {
    id: ShapeId,
    repeat: Option<TableRepeat>,
    /// The row of the text cursor.
    caret_row: Option<u32>,
    columns: Vec<String>,
    has_source: bool,
}

impl App {
    fn repeat_info(&self) -> Option<Info> {
        let sel = self.selected()?;
        if !matches!(sel.kind, ShapeKind::Table { .. }) {
            return None;
        }
        let doc = self.editor.as_ref()?.doc();
        Some(Info {
            id: sel.id,
            repeat: doc.table_repeat(sel.id).cloned(),
            caret_row: self.table_caret().map(|c| c.row as u32),
            columns: doc.data_source.as_ref().map(|d| d.columns.clone()).unwrap_or_default(),
            has_source: doc.data_source.is_some(),
        })
    }

    fn set_repeat(&mut self, id: ShapeId, repeat: TableRepeat) {
        self.exec(Command::SetTableRepeat { shape: id, repeat: Some(repeat) });
    }

    /// Table Layout > Data: Repeat Row for Each Data Row, Group Rows By, Line Between Groups
    /// and Group Colours.
    pub(crate) fn table_repeat_group(&mut self, ui: &mut Ui) {
        let info = self.repeat_info();
        let source = info.as_ref().is_some_and(|i| i.has_source);
        let marked = info.as_ref().and_then(|i| i.repeat.as_ref()).is_some_and(|r| r.repeat_row.is_some());
        group(ui, "Data", false, |ui| {
            let can_toggle = source && info.as_ref().is_some_and(|i| marked || i.caret_row.is_some());
            let on_caret_row = info.as_ref().is_some_and(|i| {
                i.repeat.as_ref().and_then(|r| r.repeat_row).is_some_and(|r| Some(r) == i.caret_row)
            });
            let tip = if source {
                "Repeat Row for Each Data Row: the row with the text cursor is repeated once for each row of the data"
            } else {
                "Repeat Row for Each Data Row: connect a data source first (Data tab)"
            };
            if Btn::large(Icon::RepeatArea, "Repeat Row for\nEach Data Row")
                .tip(tip)
                .selected(marked)
                .enabled(can_toggle)
                .show(ui)
                .clicked()
            {
                if let Some(i) = &info {
                    let mut rep = i.repeat.clone().unwrap_or_else(|| TableRepeat::new(i.id));
                    // Clicking on the marked row turns it off; elsewhere it marks that row.
                    rep.repeat_row = match (rep.repeat_row, i.caret_row) {
                        (Some(_), None) => None,
                        (Some(r), Some(c)) if r == c || on_caret_row => None,
                        (_, Some(c)) => Some(c),
                        (None, None) => None,
                    };
                    self.set_repeat(i.id, rep);
                }
            }
            widgets::col(ui, |ui| {
                let r = Btn::small(Icon::Table, "Group Rows By")
                    .tip("Group Rows By: rows with the same value in this column make one group")
                    .dropdown()
                    .enabled(marked && source)
                    .show(ui);
                self.open_for_debug(ui, &r, "group-rows-by");
                let mut picked: Option<Option<String>> = None;
                let current = info.as_ref().and_then(|i| i.repeat.as_ref()).and_then(|r| r.group_by.clone());
                Popup::menu(&r).show(|ui| {
                    ui.set_min_width(160.0);
                    if ui.selectable_label(current.is_none(), "(none)").clicked() {
                        picked = Some(None);
                        ui.close();
                    }
                    for c in info.iter().flat_map(|i| i.columns.iter()) {
                        if ui.selectable_label(current.as_deref() == Some(c.as_str()), c).clicked() {
                            picked = Some(Some(c.clone()));
                            ui.close();
                        }
                    }
                });
                if let (Some(p), Some(i)) = (picked, &info) {
                    if let Some(mut rep) = i.repeat.clone() {
                        rep.group_by = p;
                        self.set_repeat(i.id, rep);
                    }
                }
                let rule = info.as_ref().and_then(|i| i.repeat.as_ref()).is_some_and(|r| r.group_rule);
                if Btn::small(Icon::Spacing, "Line Between Groups")
                    .tip("Line Between Groups: draw a rule where a new group starts")
                    .selected(rule && marked)
                    .enabled(marked)
                    .show(ui)
                    .clicked()
                {
                    if let Some(i) = &info {
                        if let Some(mut rep) = i.repeat.clone() {
                            rep.group_rule = !rep.group_rule;
                            self.set_repeat(i.id, rep);
                        }
                    }
                }
                if Btn::small(Icon::Palette, "Group Colours...")
                    .tip("Group Colours: the fill colours of the groups, used in turn")
                    .enabled(marked)
                    .show(ui)
                    .clicked()
                {
                    self.data.colours_open = info.as_ref().map(|i| i.id);
                }
            });
        });
    }

    /// The Group Colours dialog: the colour list of the table, add, remove and reorder.
    pub(crate) fn group_colours_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(id) = self.data.colours_open else { return };
        let Some(rep) = self.editor.as_ref().and_then(|e| e.doc().table_repeat(id)).cloned() else {
            self.data.colours_open = None;
            return;
        };
        enum Act {
            Set(Vec<Rgb>),
            Close,
        }
        let mut act = None;
        let fills = rep.group_fills.clone();
        egui::Modal::new(egui::Id::unique("group_colours")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading("Group Colours");
            ui.label("Each group of rows uses the next colour; after the last the list starts again.");
            ui.separator();
            for (i, c) in fills.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("{}", i + 1));
                    let mut rgb = [c.0, c.1, c.2];
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        let mut v = fills.clone();
                        v[i] = Rgb(rgb[0], rgb[1], rgb[2]);
                        act = Some(Act::Set(v));
                    }
                    if ui.add_enabled(i > 0, egui::Button::new("Up")).clicked() {
                        let mut v = fills.clone();
                        v.swap(i, i - 1);
                        act = Some(Act::Set(v));
                    }
                    if ui.add_enabled(i + 1 < fills.len(), egui::Button::new("Down")).clicked() {
                        let mut v = fills.clone();
                        v.swap(i, i + 1);
                        act = Some(Act::Set(v));
                    }
                    if ui.button("Remove").clicked() {
                        let mut v = fills.clone();
                        v.remove(i);
                        act = Some(Act::Set(v));
                    }
                });
            }
            if fills.is_empty() {
                ui.label(RichText::new("No colours: the groups have no fill.").size(12.0));
            }
            ui.horizontal(|ui| {
                if ui.button("Add colour").clicked() {
                    let mut v = fills.clone();
                    v.push(default_group_fills()[fills.len() % 3]);
                    act = Some(Act::Set(v));
                }
                if ui.button("Reset colours").clicked() {
                    act = Some(Act::Set(default_group_fills()));
                }
            });
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new("     Close     ").stroke(Stroke::new(1.5, ACCENT_COLOR))).clicked() {
                    act = Some(Act::Close);
                }
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            act = Some(Act::Close);
        }
        match act {
            None => {}
            Some(Act::Close) => self.data.colours_open = None,
            Some(Act::Set(v)) => {
                let mut rep = rep;
                rep.group_fills = v;
                self.set_repeat(id, rep);
            }
        }
    }
}
