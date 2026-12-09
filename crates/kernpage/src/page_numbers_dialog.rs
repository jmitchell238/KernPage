//! Page Numbers (Insert > Header & Footer > Page Number > Format Page Numbers...): the number
//! format and the first number of the section that holds the current page. The state, the
//! checks and the command to run are plain code (tested below); only `page_numbers_dialog_ui`
//! touches egui.

use crate::app::App;
use crate::page_dialog::error_line;
use crate::widgets::ACCENT_COLOR;
use eframe::egui::{self, Key, Stroke};
use kernpage_core::Command;
use pub_format::NumberFormat;

/// The formats of the combo box, in our own words.
pub const FORMATS: [(NumberFormat, &str); 8] = [
    (NumberFormat::Arabic, "1, 2, 3, ..."),
    (NumberFormat::UpperRoman, "I, II, III, ..."),
    (NumberFormat::LowerRoman, "i, ii, iii, ..."),
    (NumberFormat::UpperLetter, "A, B, C, ..."),
    (NumberFormat::LowerLetter, "a, b, c, ..."),
    (NumberFormat::Ordinal, "1st, 2nd, 3rd, ..."),
    (NumberFormat::CardinalText, "One, Two, Three, ..."),
    (NumberFormat::OrdinalText, "First, Second, Third, ..."),
];

/// The label of a format (a stored value above 7 has no name here).
pub fn format_label(f: NumberFormat) -> String {
    FORMATS.iter().find(|x| x.0 == f).map_or_else(
        || format!("Other format ({})", f.stored()),
        |x| x.1.to_owned(),
    )
}

pub struct PageNumbersDialog {
    /// The section the dialog changes (0-based).
    pub section: usize,
    pub format: NumberFormat,
    /// "Start at" instead of "Continue numbering from the previous section".
    pub start_at: bool,
    pub start: String,
    /// The first section has nothing to continue from: its choice reads "Start at 1 (default)".
    pub first: bool,
    /// The first and last page of the section, 0-based.
    pub pages: (usize, usize),
    /// "Show header and footer on first page" (the section's flag turned round).
    pub show_first_page_hf: bool,
    /// The value the section had when the dialog opened.
    pub was_shown: bool,
    /// The format and first number the section had when the dialog opened.
    pub was_numbering: (NumberFormat, Option<u32>),
}

impl PageNumbersDialog {
    /// A dialog for section `section` of `doc`.
    pub fn new(doc: &kernpage_core::Document, section: usize) -> Self {
        let s = doc.sections.get(section);
        PageNumbersDialog {
            section,
            format: s.map_or(NumberFormat::Arabic, |s| s.format),
            start_at: s.is_some_and(|s| s.first_number.is_some()),
            start: s.and_then(|s| s.first_number).unwrap_or(1).to_string(),
            first: section == 0,
            pages: doc.section_pages(section),
            show_first_page_hf: s.is_none_or(|s| !s.hide_first_page_hf),
            was_shown: s.is_none_or(|s| !s.hide_first_page_hf),
            was_numbering: s.map_or((NumberFormat::Arabic, None), |s| (s.format, s.first_number)),
        }
    }

    /// The "Pages a-b" line.
    pub fn pages_text(&self) -> String {
        if self.pages.0 == self.pages.1 {
            format!("Page {}", self.pages.0 + 1)
        } else {
            format!("Pages {}-{}", self.pages.0 + 1, self.pages.1 + 1)
        }
    }

    /// The label of the "continue" choice.
    pub fn continue_label(&self) -> &'static str {
        if self.first {
            "Start at 1 (default)"
        } else {
            "Continue numbering from the previous section"
        }
    }

    /// The command for the first-page header and footer choice, when it changed.
    pub fn first_page_command(&self) -> Option<Command> {
        (self.show_first_page_hf != self.was_shown).then_some(
            Command::SetSectionFirstPageHeaderFooter {
                section: self.section,
                show: self.show_first_page_hf,
            },
        )
    }

    /// Check the first number. Ok = the command to run.
    pub fn validate(&self) -> Result<Command, String> {
        let start = if self.start_at {
            match self.start.trim().parse::<u32>() {
                Ok(n) if (1..=1000).contains(&n) => Some(n),
                Ok(_) => return Err("The first number must be from 1 to 1000.".to_owned()),
                Err(_) => return Err("The first number must be a whole number.".to_owned()),
            }
        } else {
            None
        };
        Ok(Command::SetSectionNumbering {
            section: self.section,
            format: self.format,
            start,
        })
    }

    fn step(&mut self, delta: i32) {
        let n = self.start.trim().parse::<i32>().unwrap_or(1);
        self.start = (n + delta).clamp(1, 1000).to_string();
    }
}

impl App {
    /// The page whose section the dialog changes: the page shown, or the page the Master
    /// Page view will return to.
    fn numbered_page(&self) -> usize {
        self.master_view
            .as_ref()
            .map_or(self.page, |m| m.return_page)
    }

    pub fn open_page_numbers_dialog(&mut self) {
        let Some(ed) = &self.editor else {
            return;
        };
        let doc = ed.doc();
        let section = doc.section_of_page(self.numbered_page());
        self.page_numbers_dialog = Some(PageNumbersDialog::new(doc, section));
    }

    pub(crate) fn page_numbers_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.page_numbers_dialog else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        let error = d.validate().err();
        egui::Modal::new(egui::Id::new("page_numbers_dialog")).show(ctx, |ui| {
            ui.heading("Page Numbers");
            ui.separator();
            ui.set_width(340.0);
            ui.label(
                egui::RichText::new(d.pages_text())
                    .size(11.5)
                    .color(crate::theme::disabled()),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new("Number format:"));
                egui::ComboBox::from_id_salt("page_numbers_format")
                    .width(190.0)
                    .selected_text(format_label(d.format))
                    .show_ui(ui, |ui| {
                        for (f, label) in FORMATS {
                            if ui.selectable_label(d.format == f, label).clicked() {
                                d.format = f;
                            }
                        }
                    });
            });
            ui.add_space(4.0);
            ui.horizontal_top(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new("This section:"));
                let continue_label = d.continue_label();
                ui.vertical(|ui| {
                    ui.radio_value(&mut d.start_at, false, continue_label);
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut d.start_at, true, "Start at");
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut d.start)
                                .desired_width(50.0)
                                .interactive(d.start_at)
                                .text_color(if error.is_some() {
                                    egui::Color32::from_rgb(0xC0, 0x30, 0x30)
                                } else {
                                    crate::theme::text()
                                }),
                        );
                        if r.has_focus() {
                            let (up, down) = ctx.input(|i| {
                                (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown))
                            });
                            if up {
                                d.step(1);
                            } else if down {
                                d.step(-1);
                            }
                        }
                        ui.add_enabled_ui(d.start_at, |ui| {
                            if ui
                                .small_button("\u{25B2}")
                                .on_hover_text("Next number")
                                .clicked()
                            {
                                d.step(1);
                            }
                            if ui
                                .small_button("\u{25BC}")
                                .on_hover_text("Previous number")
                                .clicked()
                            {
                                d.step(-1);
                            }
                        });
                    });
                });
            });
            if d.start_at {
                error_line(ui, error.as_deref());
            }
            ui.add_space(4.0);
            ui.checkbox(&mut d.show_first_page_hf, "Show header and footer on first page");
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
            // Invalid input keeps the dialog open; the message is already shown.
            if let Some((cmd, first, was)) = self.page_numbers_dialog.as_ref().and_then(|d| {
                d.validate().ok().map(|c| (c, d.first_page_command(), d.was_numbering))
            })
            {
                self.page_numbers_dialog = None;
                // Only the first-page choice changed: that is the one undo step.
                let numbering_same = matches!(
                    cmd,
                    Command::SetSectionNumbering { format, start, .. } if (format, start) == was
                );
                if first.is_none() || !numbering_same {
                    self.exec(cmd);
                }
                if let Some(first) = first {
                    self.exec(first);
                }
            }
        } else if cancel {
            self.page_numbers_dialog = None;
        }
    }

    /// Pages pane > Start New Section Here: page `page` (0-based) starts a section.
    pub fn start_section_at(&mut self, page: usize) {
        if self.editor.is_none() || self.master_view.is_some() || page >= self.page_count() {
            return;
        }
        self.exec(Command::StartSection { page });
    }

    /// Pages pane > Remove Section Break: the section that starts at `page` joins the one before.
    pub fn remove_section_at(&mut self, page: usize) {
        if self.editor.is_none() || self.master_view.is_some() || page >= self.page_count() {
            return;
        }
        self.exec(Command::RemoveSection { page });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernpage_core::Document;

    fn doc(pages: usize) -> Document {
        let mut d = Document::blank("t", 7_772_400, 10_058_400);
        for _ in 1..pages {
            d.pages.push(d.pages[0].clone());
        }
        d
    }

    #[test]
    fn a_document_without_sections_shows_arabic_and_the_default_start() {
        let d = PageNumbersDialog::new(&doc(3), 0);
        assert_eq!(
            (d.format, d.start_at, d.first),
            (NumberFormat::Arabic, false, true)
        );
        assert_eq!(d.continue_label(), "Start at 1 (default)");
        assert_eq!(d.pages_text(), "Pages 1-3");
        assert_eq!(
            d.validate().unwrap(),
            Command::SetSectionNumbering {
                section: 0,
                format: NumberFormat::Arabic,
                start: None
            }
        );
    }

    #[test]
    fn the_start_is_checked_and_applied() {
        let mut d = PageNumbersDialog::new(&doc(1), 0);
        assert_eq!(d.pages_text(), "Page 1");
        d.start_at = true;
        d.start = "1001".into();
        assert!(d.validate().is_err());
        d.start = "x".into();
        assert!(d.validate().is_err());
        d.start = "0".into();
        assert!(d.validate().is_err());
        d.start = "1000".into();
        d.format = NumberFormat::LowerRoman;
        assert_eq!(
            d.validate().unwrap(),
            Command::SetSectionNumbering {
                section: 0,
                format: NumberFormat::LowerRoman,
                start: Some(1000)
            }
        );
        d.step(1);
        assert_eq!(d.start, "1000");
        d.step(-999);
        assert_eq!(d.start, "1");
        // An unchecked "Start at" ignores whatever the box holds.
        d.start_at = false;
        d.start = "junk".into();
        assert!(d.validate().is_ok());
    }

    #[test]
    fn every_format_has_a_label_and_unknown_ones_are_named() {
        assert_eq!(FORMATS.len(), 8);
        assert_eq!(
            format_label(NumberFormat::OrdinalText),
            "First, Second, Third, ..."
        );
        assert_eq!(format_label(NumberFormat::Other(12)), "Other format (12)");
    }
}
