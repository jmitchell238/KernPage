//! The Data tab: connect a data source (a comma- or tab-separated file), edit which rows are
//! used, insert data fields in text, preview the values of a row, and make copies of the
//! publication (print, a new publication, or one PDF), one per row.

use crate::app::{App, Pending};
use crate::filedialog::{Filter, OpenRequest, SaveRequest};
use crate::icons::Icon;
use crate::widgets::{self, group, Btn, ACCENT_COLOR};
use eframe::egui::{self, Color32, Key, Popup, RichText, Stroke, Ui};
use kernpage_core::{Command, DataSource, Document, Field, ShapeKind};
use std::collections::BTreeSet;

/// The colour of a note that something is missing.
const WARN: Color32 = Color32::from_rgb(0xB0, 0x60, 0x10);

/// The Data tab's own state (what is shown, never saved).
#[derive(Default)]
pub struct DataView {
    /// Preview Results is on: fields show the values of the active record.
    pub show_values: bool,
    /// The active record: a position among the rows that are not excluded.
    pub active: usize,
    /// The text of the record box while it is being typed in.
    pub record_text: String,
    /// The Edit Data List dialog is open.
    pub list_open: bool,
    /// The Group Colours dialog is open for this table.
    pub colours_open: Option<kernpage_core::ShapeId>,
    /// The expanded page of the preview of a repeating table, with what it was made from
    /// (revision, row, page): drawn in place of the page's shapes.
    pub expanded: Option<(u64, usize, usize, kernpage_core::Page)>,
}

impl DataView {
    /// The row (index into the file's rows) the preview shows, when it shows one.
    pub fn preview_row(&self, doc: &Document) -> Option<usize> {
        if !self.show_values {
            return None;
        }
        let ds = doc.data_source.as_ref().filter(|d| !d.missing)?;
        let rows = ds.included_rows();
        rows.get(self.active.min(rows.len().saturating_sub(1))).copied()
    }
}

/// What the tab needs to know about the source, so the ribbon does not clone every row.
struct Info {
    file: String,
    columns: Vec<String>,
    rows: usize,
    included: usize,
    missing: bool,
}

impl Info {
    fn of(ds: &DataSource) -> Info {
        Info {
            file: ds.file_name(),
            columns: ds.columns.clone(),
            rows: ds.rows.len(),
            included: ds.rows.len() - ds.excluded.iter().filter(|&&i| i < ds.rows.len()).count(),
            missing: ds.missing,
        }
    }
}

fn inert(btn: Btn<'_>, dd: bool, tip: &str, ui: &mut Ui) {
    let b = btn.disabled().tip(tip);
    if dd { b.dropdown() } else { b }.show(ui);
}

/// `name` cut to `max` characters with an ellipsis.
fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_owned()
    } else {
        let head: String = name.chars().take(max.saturating_sub(1)).collect();
        format!("{head}\u{2026}")
    }
}

enum FinishAct {
    Print,
    NewPublication,
    Pdf,
}

impl App {
    fn data_info(&self) -> Option<Info> {
        self.editor.as_ref()?.doc().data_source.as_ref().map(Info::of)
    }

    /// The Data tab.
    pub(crate) fn data_tab(&mut self, ui: &mut Ui) {
        let has_doc = self.editor.is_some();
        let info = self.data_info();
        let have = info.as_ref().is_some_and(|i| !i.columns.is_empty());
        let usable = info.as_ref().is_some_and(|i| !i.missing && i.included > 0);
        let editing_text = self.edit.is_some() || self.selected().is_some_and(|s| s.is_text_box());

        group(ui, "Data Source", false, |ui| {
            if Btn::large(Icon::Table, "Connect\nData Source")
                .tip("Connect Data Source: choose a .csv or tab-separated .txt file")
                .enabled(has_doc)
                .show(ui)
                .clicked()
            {
                self.connect_data_source();
            }
            widgets::col(ui, |ui| {
                if Btn::small(Icon::Rename, "Edit Data List")
                    .tip("Edit Data List: choose which rows to use")
                    .enabled(have)
                    .show(ui)
                    .clicked()
                {
                    self.data.list_open = true;
                }
                if Btn::small(Icon::Rotate, "Refresh")
                    .tip("Refresh: read the data file again")
                    .enabled(have)
                    .show(ui)
                    .clicked()
                {
                    self.refresh_data_source();
                }
                if Btn::small(Icon::Close, "Disconnect")
                    .tip("Disconnect: the fields stay and show their names")
                    .enabled(have)
                    .show(ui)
                    .clicked()
                {
                    self.disconnect_data_source();
                }
            });
            widgets::col(ui, |ui| {
                let (line1, line2, warn) = match &info {
                    None => ("No data source".to_owned(), "Connect a file".to_owned(), false),
                    Some(i) if i.missing => (short(&i.file, 22), "File not found".to_owned(), true),
                    Some(i) => (short(&i.file, 22), format!("{} of {} rows used", i.included, i.rows), false),
                };
                ui.label(RichText::new(line1).size(12.0));
                let c = if warn { WARN } else { crate::theme::status_dim() };
                ui.label(RichText::new(line2).size(12.0).color(c));
            });
        });
        group(ui, "Fields", false, |ui| {
            let can_insert = have && editing_text;
            let r = Btn::large(Icon::Field, "Insert\nField")
                .tip("Insert Field: put a column of the data list in the text")
                .dropdown()
                .enabled(can_insert)
                .show(ui);
            self.open_for_debug(ui, &r, "insert-field");
            let mut picked: Option<String> = None;
            Popup::menu(&r).show(|ui| {
                ui.set_min_width(160.0);
                for c in info.iter().flat_map(|i| i.columns.iter()) {
                    if ui.button(c).clicked() {
                        picked = Some(c.clone());
                        ui.close();
                    }
                }
            });
            if let Some(name) = picked {
                let ctx = ui.ctx().clone();
                self.insert_data_field(&ctx, &name);
            }
            inert(
                Btn::large(Icon::Picture, "Picture\nField"),
                false,
                "Coming soon: show a different picture for each row, from a file name in the list",
                ui,
            );
            inert(
                Btn::large(Icon::Sequence, "Numbering"),
                false,
                "Coming soon: ticket or certificate numbers like 001-500 without a spreadsheet",
                ui,
            );
        });
        group(ui, "Layout", false, |ui| {
            inert(
                Btn::large(Icon::RepeatArea, "Repeating\nArea"),
                false,
                "Coming soon: a directory or menu built from the list",
                ui,
            );
            inert(
                Btn::large(Icon::PerSheet, "Per\nSheet"),
                true,
                "Coming soon: several copies on one printed sheet, such as 6 name badges",
                ui,
            );
        });
        group(ui, "Check", false, |ui| {
            let on = self.data.show_values;
            if Btn::large(Icon::Eye, "Preview\nResults")
                .tip("Preview Results: show the values of a row in place of the field names")
                .selected(on)
                .enabled(usable)
                .show(ui)
                .clicked()
            {
                self.data.show_values = !on;
                self.data.active = self.data.active.min(info.as_ref().map_or(0, |i| i.included.saturating_sub(1)));
            }
            widgets::col(ui, |ui| {
                self.record_nav(ui, info.as_ref().map_or(0, |i| i.included), on);
                inert(Btn::small(Icon::Find, "Find Row"), false, "Coming soon: jump to a row that contains some text", ui);
            });
        });
        let filled = self.editor.as_ref().is_some_and(|e| e.doc().has_repeat_rows());
        group(ui, "Finish", false, |ui| {
            let r = Btn::large(Icon::CreatePage, "Finish")
                .tip(if filled {
                    "Finish: make one publication with the repeating tables filled from the rows"
                } else {
                    "Finish: make one copy of the publication for each row"
                })
                .dropdown()
                .enabled(usable)
                .show(ui);
            self.open_for_debug(ui, &r, "finish");
            let mut act = None;
            Popup::menu(&r).show(|ui| {
                ui.set_min_width(200.0);
                let items = if filled {
                    [
                        ("Print filled publication...", FinishAct::Print),
                        ("Create filled publication", FinishAct::NewPublication),
                        ("Save filled publication as PDF...", FinishAct::Pdf),
                    ]
                } else {
                    [
                        ("Print copies...", FinishAct::Print),
                        ("Create new publication", FinishAct::NewPublication),
                        ("Save copies as PDF...", FinishAct::Pdf),
                    ]
                };
                for (label, a) in items {
                    if ui.button(label).clicked() {
                        act = Some(a);
                        ui.close();
                    }
                }
            });
            match act {
                Some(FinishAct::Print) => self.print_copies(),
                Some(FinishAct::NewPublication) => self.create_new_publication(),
                Some(FinishAct::Pdf) => self.save_copies_pdf(),
                None => {}
            }
        });
    }

    /// First, previous, record number, next and last: live while Preview Results is on (`on`)
    /// and the source has `rows` rows to use.
    fn record_nav(&mut self, ui: &mut Ui, rows: usize, on: bool) {
        let live = on && rows > 0;
        let at = self.data.active.min(rows.saturating_sub(1));
        ui.horizontal(|ui| {
            let mut go = None;
            for (icon, tip, target) in [
                (Icon::Back, "First Record", 0),
                (Icon::Back, "Previous Record", at.saturating_sub(1)),
            ] {
                if Btn::small(icon, "").tip(tip).enabled(live && at > 0).show(ui).clicked() {
                    go = Some(target);
                }
            }
            let id = ui.scope_id().with("data_record_box");
            let mut text = if ui.memory(|m| m.has_focus(id)) {
                self.data.record_text.clone()
            } else {
                format!("{} of {}", if rows > 0 { at + 1 } else { 0 }, rows)
            };
            let r = ui
                .add_enabled_ui(live, |ui| {
                    ui.add_sized(
                        [84.0, 20.0],
                        egui::TextEdit::singleline(&mut text).id(id).margin(egui::Margin::symmetric(4, 2)),
                    )
                })
                .inner;
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, live, "Record number"));
            if r.gained_focus() {
                text = (at + 1).to_string();
            }
            self.data.record_text = text.clone();
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let n: String = text.chars().filter(char::is_ascii_digit).collect();
                if let Ok(n) = n.parse::<usize>() {
                    go = Some(n.clamp(1, rows.max(1)) - 1);
                }
            }
            for (icon, tip, target) in [
                (Icon::Arrow, "Next Record", (at + 1).min(rows.saturating_sub(1))),
                (Icon::Arrow, "Last Record", rows.saturating_sub(1)),
            ] {
                if Btn::small(icon, "").tip(tip).enabled(live && at + 1 < rows).show(ui).clicked() {
                    go = Some(target);
                }
            }
            if let Some(g) = go {
                self.data.active = g;
            }
        });
    }

    // ---- the source ----------------------------------------------------------------------

    /// Ask for a data file and connect it (replacing a source the publication has).
    pub fn connect_data_source(&mut self) {
        if self.editor.is_none() {
            return;
        }
        let picked = self.dialogs.pick_open(&OpenRequest {
            title: "Connect Data Source".to_owned(),
            filters: vec![
                Filter::new("Data files (*.csv;*.txt;*.tsv;*.tab)", &["csv", "txt", "tsv", "tab"]),
                Filter::new("All files", &["*"]),
            ],
        });
        let Some(path) = picked else { return };
        self.connect_data_file(&path);
    }

    /// Connect the data file at `path`; a file that cannot be read is reported.
    pub fn connect_data_file(&mut self, path: &std::path::Path) {
        let shown = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        match DataSource::open(&path.to_string_lossy()) {
            Ok(source) => {
                self.exec(Command::ConnectDataSource { source });
                self.data.active = 0;
            }
            Err(e) => self.error = Some(format!("KernPage cannot read \"{shown}\".\n\n{e}")),
        }
    }

    pub fn refresh_data_source(&mut self) {
        let Some(name) = self.data_info().map(|i| i.file) else { return };
        self.commit_edit();
        if let Err(e) = self.try_exec(Command::RefreshDataSource) {
            self.error = Some(format!("KernPage cannot read \"{name}\" again.\n\n{e}"));
        }
        self.data.active = 0;
    }

    pub fn disconnect_data_source(&mut self) {
        self.exec(Command::DisconnectDataSource);
        self.data.show_values = false;
        self.data.list_open = false;
    }

    /// Put the field `name` at the caret of the text being edited, or at the end of the text of
    /// the selected text box.
    pub fn insert_data_field(&mut self, ctx: &egui::Context, name: &str) {
        let field = Field::Data(name.to_owned());
        if let Some(edit) = self.edit.as_ref() {
            let caret = crate::app::caret_chars(ctx, edit);
            let (page, id, cell) = (edit.page, edit.id, edit.cell);
            let Some(paras) = self.formatted_paragraphs() else { return };
            let new = kernpage_core::text::insert_field(&paras, caret, field);
            let cmd = match cell {
                None => Command::SetText { page, id, paragraphs: new.clone() },
                Some(cell) => Command::SetCellText { page, id, cell, paragraphs: new.clone() },
            };
            self.exec(cmd);
            if let Some(e) = &mut self.edit {
                e.text = kernpage_core::text::paragraphs_to_text(&new);
            }
            self.pending_selection = Some(caret + name.chars().count() + 2..caret + name.chars().count() + 2);
            return;
        }
        let Some(sel) = self.selected() else { return };
        let (id, page) = (sel.id, self.page);
        let ShapeKind::TextBox { paragraphs } = &sel.kind else { return };
        let end = kernpage_core::text::text_len(paragraphs);
        let new = kernpage_core::text::insert_field(paragraphs, end, field);
        self.exec(Command::SetText { page, id, paragraphs: new });
    }

    // ---- Edit Data List ------------------------------------------------------------------

    /// The Edit Data List dialog: every row with a check box; unchecked rows make no copy.
    pub(crate) fn data_list_dialog_ui(&mut self, ctx: &egui::Context) {
        if !self.data.list_open {
            return;
        }
        let Some(ds) = self.editor.as_ref().and_then(|e| e.doc().data_source.as_ref()) else {
            self.data.list_open = false;
            return;
        };
        enum Act {
            Exclude(BTreeSet<usize>),
            Embed(bool),
            Close,
        }
        let mut act = None;
        let n = ds.rows.len();
        let used = n - ds.excluded.len().min(n);
        egui::Modal::new(egui::Id::unique("edit_data_list")).show(ctx, |ui| {
            ui.set_width(820.0);
            ui.heading("Edit Data List");
            ui.add(egui::Label::new(RichText::new(&ds.path).size(12.0)).truncate());
            ui.separator();
            if ds.missing {
                ui.label(RichText::new("The data file was not found, so there are no rows. Fields show their names.").color(WARN));
            }
            let row_h = ui.spacing().interact_size.y;
            egui::ScrollArea::both().max_height(300.0).auto_shrink([false, true]).id_salt("data_list_rows").show_rows(
                ui,
                row_h,
                n + 1,
                |ui, range| {
                    egui::Grid::new("data_list_grid").striped(true).min_col_width(70.0).show(ui, |ui| {
                        for k in range {
                            if k == 0 {
                                ui.label(RichText::new("Use").strong());
                                ui.label(RichText::new("Row").strong());
                                for c in &ds.columns {
                                    ui.label(RichText::new(c).strong());
                                }
                                ui.end_row();
                                continue;
                            }
                            let i = k - 1;
                            let mut inc = !ds.excluded.contains(&i);
                            let r = ui.add(egui::Checkbox::without_text(&mut inc));
                            r.widget_info(|| {
                                egui::WidgetInfo::selected(egui::Role::CheckBox, true, inc, format!("Use row {}", i + 1))
                            });
                            if r.changed() {
                                let mut ex = ds.excluded.clone();
                                if inc {
                                    ex.remove(&i);
                                } else {
                                    ex.insert(i);
                                }
                                act = Some(Act::Exclude(ex));
                            }
                            ui.label((i + 1).to_string());
                            for c in 0..ds.columns.len() {
                                ui.label(ds.rows[i].get(c).map_or("", String::as_str));
                            }
                            ui.end_row();
                        }
                    });
                },
            );
            ui.add_space(6.0);
            ui.label(format!("{used} of {n} rows will make a copy"));
            ui.horizontal(|ui| {
                if ui.button("Use all rows").clicked() {
                    act = Some(Act::Exclude(BTreeSet::new()));
                }
                if ui.button("Use no rows").clicked() {
                    act = Some(Act::Exclude((0..n).collect()));
                }
            });
            let mut embed = ds.embed_rows;
            if ui.checkbox(&mut embed, "Keep a copy of the rows in the .kern file").changed() {
                act = Some(Act::Embed(embed));
            }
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
            Some(Act::Close) => self.data.list_open = false,
            Some(Act::Exclude(excluded)) => {
                self.exec(Command::SetExcludedRows { excluded });
                let rows = self.data_info().map_or(0, |i| i.included);
                self.data.active = self.data.active.min(rows.saturating_sub(1));
            }
            Some(Act::Embed(embed)) => {
                self.exec(Command::SetEmbedRows { embed });
            }
        }
    }

    // ---- Finish --------------------------------------------------------------------------

    /// The publication repeated once per row that is not excluded, values filled in as text.
    fn merged_document(&mut self) -> Option<Document> {
        self.commit_edit();
        let doc = self.editor.as_ref()?.doc();
        let ds = doc.data_source.as_ref()?;
        let rows = ds.included_rows();
        if rows.is_empty() || ds.missing {
            self.error = Some("There are no rows to make copies from.".to_owned());
            return None;
        }
        let filled = doc.has_repeat_rows();
        let mut merged = if filled { doc.filled_copy(ds, &rows, rows[0]) } else { doc.merged_copy(ds, &rows) };
        let stem = doc.name.trim_end_matches(".pub").trim_end_matches(".kern").trim().to_owned();
        let (word, fallback) = if filled { ("filled", "Filled") } else { ("copies", "Copies") };
        merged.name = if stem.is_empty() { fallback.to_owned() } else { format!("{stem} {word}") };
        Some(merged)
    }

    /// Finish > Create new publication: the copies as a new publication, opened like New does.
    pub fn create_new_publication(&mut self) {
        if let Some(doc) = self.merged_document() {
            self.request(Pending::New(Box::new(doc)));
        }
    }

    /// Finish > Print copies: the copies as a new publication, opened on the Print page (it
    /// prints through the same settings as any publication).
    pub fn print_copies(&mut self) {
        if let Some(doc) = self.merged_document() {
            self.request(Pending::NewForPrint(Box::new(doc)));
        }
    }

    /// Finish > Save copies as PDF: one PDF with the pages repeated per row.
    pub fn save_copies_pdf(&mut self) {
        let Some(doc) = self.merged_document() else { return };
        let stem: String = doc
            .name
            .chars()
            .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
            .collect();
        let picked = self.dialogs.pick_save(&SaveRequest {
            title: "Save copies as PDF".to_owned(),
            default_dir: self.path.as_ref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf),
            default_name: format!("{stem}.pdf"),
            filters: vec![Filter::new("PDF (*.pdf)", &["pdf"])],
        });
        let Some(mut target) = picked else { return };
        if target.extension().is_none() {
            target.set_extension("pdf");
        }
        let dirs = pub2pdf::default_font_dirs();
        let bytes = std::panic::catch_unwind(move || kernpage_core::export_pdf(&doc, dirs));
        let shown = target.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.error = Some(match bytes {
            Ok(b) => match std::fs::write(&target, b) {
                Ok(()) => format!("The PDF \"{shown}\" was created.\n\n{}", target.display()),
                Err(e) => format!("KernPage cannot save \"{shown}\".\n\n{e}"),
            },
            Err(_) => "KernPage cannot create the PDF.\n\nSomething in this publication could not be drawn."
                .to_owned(),
        });
    }
}
