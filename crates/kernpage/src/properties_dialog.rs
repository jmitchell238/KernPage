//! File > Info > All Properties: facts about the file, the summary fields (title, author, ...),
//! counts and contents (spec 4ZC). The state and the command to run are plain code (tested
//! below); only `properties_dialog_ui` touches egui.

use crate::app::App;
use crate::recent;
use crate::widgets::ACCENT_COLOR;
use eframe::egui::{self, Key, RichText, Stroke};
use kernpage_core::{Command, DocProperties, Document};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    General,
    Summary,
    Statistics,
    Contents,
}

pub const TABS: [(Tab, &str); 4] = [
    (Tab::General, "General"),
    (Tab::Summary, "Summary"),
    (Tab::Statistics, "Statistics"),
    (Tab::Contents, "Contents"),
];

/// The fields of the Summary tab, in order, with their labels.
pub const FIELDS: [&str; 8] = ["Title:", "Subject:", "Author:", "Manager:", "Company:", "Category:", "Keywords:", "Comments:"];

pub struct PropertiesDialog {
    pub tab: Tab,
    /// What the fields hold now (the order of [`FIELDS`]).
    pub values: [String; 8],
    original: DocProperties,
    /// The rows of the General tab, fixed when the dialog opens.
    pub general: Vec<(&'static str, String)>,
    /// The rows of the Statistics tab.
    pub stats: Vec<(&'static str, String)>,
    /// The Contents tab: headings with their entries.
    pub contents: Vec<(String, Vec<String>)>,
}

fn to_values(p: &DocProperties) -> [String; 8] {
    [&p.title, &p.subject, &p.author, &p.manager, &p.company, &p.category, &p.keywords, &p.comments].map(String::clone)
}

fn trim(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// "12.5 KB" style sizes.
pub fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}

impl PropertiesDialog {
    pub fn new(doc: &Document, path: Option<&Path>) -> Self {
        let name = doc.name.clone();
        let mut general = vec![("File name:", if path.is_some() { name.clone() } else { format!("{name} (not saved yet)") })];
        let kind = match path.and_then(|p| p.extension()).and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("kern") => "KernPage publication (.kern)",
            Some("pub") => "Publication file (.pub)",
            _ => "Not saved yet",
        };
        general.push(("Type:", kind.to_owned()));
        if let Some(p) = path {
            if let Some(dir) = p.parent() {
                general.push(("Location:", recent::breadcrumb(dir)));
            }
            if let Ok(m) = std::fs::metadata(p) {
                general.push(("Size:", size_text(m.len())));
                if let Ok(t) = m.created() {
                    general.push(("Created:", recent::date_text(t)));
                }
                if let Ok(t) = m.modified() {
                    general.push(("Modified:", recent::date_text(t)));
                }
            }
        }
        if let Some(p) = doc.pages.first() {
            general.push(("Page size:", format!("{} x {}\"", trim(p.width_emu as f64 / 914_400.0), trim(p.height_emu as f64 / 914_400.0))));
        }
        let s = doc.statistics();
        let stats = vec![
            ("Pages:", s.pages.to_string()),
            ("Master pages:", s.master_pages.to_string()),
            ("Text boxes:", s.text_boxes.to_string()),
            ("Paragraphs:", s.paragraphs.to_string()),
            ("Words:", s.words.to_string()),
            ("Characters (no spaces):", s.characters.to_string()),
            ("Characters (with spaces):", s.characters_with_spaces.to_string()),
            ("Pictures:", s.pictures.to_string()),
            ("Tables:", s.tables.to_string()),
            ("Other shapes:", s.other_shapes.to_string()),
        ];
        let pages = (0..doc.pages.len())
            .map(|i| format!("Page {} ({} objects)", i + 1, doc.pages[i].shapes.len()))
            .collect();
        let mut contents = vec![("Pages".to_owned(), pages)];
        if !doc.masters.is_empty() {
            contents.push(("Master pages".to_owned(), doc.masters.iter().map(|m| m.name.clone()).collect()));
        }
        PropertiesDialog {
            tab: Tab::Summary,
            values: to_values(&doc.properties),
            original: doc.properties.clone(),
            general,
            stats,
            contents,
        }
    }

    /// The properties the fields now hold.
    pub fn properties(&self) -> DocProperties {
        let [title, subject, author, manager, company, category, keywords, comments] = self.values.clone();
        DocProperties { title, subject, author, manager, company, category, keywords, comments }
    }

    /// The command OK runs; `None` when nothing changed.
    pub fn command(&self) -> Option<Command> {
        let p = self.properties();
        (p != self.original).then_some(Command::SetDocumentProperties { properties: p })
    }
}

impl App {
    pub fn open_properties_dialog(&mut self) {
        let Some(ed) = &self.editor else {
            return;
        };
        self.properties_dialog = Some(PropertiesDialog::new(ed.doc(), self.path.as_deref()));
    }

    pub(crate) fn properties_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.properties_dialog else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::new("properties_dialog")).show(ctx, |ui| {
            ui.heading("Publication Properties");
            ui.separator();
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                for (t, label) in TABS {
                    if ui.selectable_label(d.tab == t, label).clicked() {
                        d.tab = t;
                    }
                }
            });
            ui.separator();
            ui.allocate_ui(egui::Vec2::new(460.0, 300.0), |ui| {
                ui.set_min_height(300.0);
                match d.tab {
                    Tab::General => rows(ui, "properties_general", &d.general),
                    Tab::Statistics => rows(ui, "properties_stats", &d.stats),
                    Tab::Summary => {
                        egui::Grid::new("properties_summary").spacing(egui::Vec2::new(10.0, 6.0)).show(ui, |ui| {
                            for (i, label) in FIELDS.iter().enumerate() {
                                ui.label(*label);
                                if i == 7 {
                                    ui.add_sized([340.0, 90.0], egui::TextEdit::multiline(&mut d.values[i]));
                                } else {
                                    ui.add_sized([340.0, 22.0], egui::TextEdit::singleline(&mut d.values[i]));
                                }
                                ui.end_row();
                            }
                        });
                    }
                    Tab::Contents => {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            for (heading, entries) in &d.contents {
                                ui.label(RichText::new(heading).strong());
                                for e in entries {
                                    ui.label(format!("    {e}"));
                                }
                                ui.add_space(6.0);
                            }
                        });
                    }
                }
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button("  Cancel  ").clicked();
                ok = ui
                    .add(egui::Button::new("     OK     ").stroke(Stroke::new(1.5, ACCENT_COLOR)))
                    .clicked();
            });
        });
        // Enter would add a line in the comments box, so only the button and Ctrl+Enter accept.
        ctx.input(|i| {
            if i.key_pressed(Key::Enter) && i.modifiers.command {
                ok = true;
            }
            if i.key_pressed(Key::Escape) {
                cancel = true;
            }
        });
        if ok {
            let cmd = self.properties_dialog.as_ref().and_then(PropertiesDialog::command);
            self.properties_dialog = None;
            if let Some(c) = cmd {
                self.exec(c);
            }
        } else if cancel {
            self.properties_dialog = None;
        }
    }
}

fn rows(ui: &mut egui::Ui, id: &str, rows: &[(&'static str, String)]) {
    egui::Grid::new(id).spacing(egui::Vec2::new(24.0, 6.0)).show(ui, |ui| {
        for (k, v) in rows {
            ui.label(*k);
            ui.add(egui::Label::new(v.as_str()).wrap());
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(size_text(512), "512 bytes");
        assert_eq!(size_text(2048), "2.0 KB");
        assert_eq!(size_text(3 * 1_048_576), "3.0 MB");
    }

    #[test]
    fn no_change_no_command() {
        let doc = Document::blank("t", 7_772_400, 10_058_400);
        let mut d = PropertiesDialog::new(&doc, None);
        assert!(d.command().is_none());
        d.values[0] = "A".into();
        assert!(matches!(d.command(), Some(Command::SetDocumentProperties { properties }) if properties.title == "A"));
        assert_eq!(d.general[1].1, "Not saved yet");
    }
}
