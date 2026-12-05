//! Drop Cap (Text Box tab > Drop Cap): the drop-down of presets and the custom dialog. The
//! state, the checks and the drop cap to apply are plain code (tested below); only
//! `drop_cap_dialog_ui` and `drop_cap_menu` touch egui.

use crate::app::App;
use crate::page_dialog::error_line;
use crate::widgets::{Btn, ACCENT_COLOR};
use crate::icons::Icon;
use eframe::egui::{self, Key, Popup, Stroke};
use kernpage_core::text::ListChange;
use kernpage_core::{Command, ShapeId, ShapeKind};
use pub_format::dropcap::{MAX_LETTERS, MAX_LINES};
use pub_format::{Color, DropCap};

/// The presets of the drop-down, in our own words.
pub const PRESETS: [(&str, u32, u32); 4] = [
    ("Dropped, 2 lines", 2, 0),
    ("Dropped, 3 lines", 3, 0),
    ("Dropped, 4 lines", 4, 0),
    ("Raised, 3 lines (2 up)", 3, 2),
];

/// The drop cap a preset makes: letters, font, style and colour are the text's own.
pub fn preset(lines: u32, raised: u32) -> DropCap {
    DropCap { raised, ..DropCap::dropped(lines) }
}

/// Which box a message belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Lines,
    Up,
    Letters,
}

pub struct DropCapDialog {
    /// Raised instead of dropped.
    pub raised: bool,
    pub up: String,
    pub lines: String,
    pub letters: String,
    /// `None` = the text's own font.
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    /// `None` = the text's own colour.
    pub color: Option<[u8; 3]>,
    /// Put the cursor in the first box when the dialog opens.
    pub fresh: bool,
}

impl DropCapDialog {
    /// A dialog showing `cap` (or the default 3-line dropped cap).
    pub fn new(cap: Option<&DropCap>) -> Self {
        let d = cap.cloned().unwrap_or_else(|| DropCap::dropped(3));
        DropCapDialog {
            raised: d.raised > 0,
            up: d.raised.max(1).to_string(),
            lines: d.lines.to_string(),
            letters: d.letters.to_string(),
            font: d.font,
            bold: d.bold,
            italic: d.italic,
            color: d.color.map(|c| c.to_rgb(None)),
            fresh: true,
        }
    }

    fn number(text: &str, what: &str, min: u32, max: u32) -> Result<u32, String> {
        match text.trim().parse::<u32>() {
            Ok(v) if (min..=max).contains(&v) => Ok(v),
            Ok(_) => Err(format!("{what} must be from {min} to {max}.")),
            Err(_) => Err(format!("{what} must be a whole number.")),
        }
    }

    /// Check every box. Ok = the drop cap to apply.
    pub fn validate(&self) -> Result<DropCap, Vec<(Part, String)>> {
        let mut errs = Vec::new();
        let lines = Self::number(&self.lines, "The size", 1, MAX_LINES);
        let letters = Self::number(&self.letters, "The number of letters", 1, MAX_LETTERS);
        if let Err(e) = &lines {
            errs.push((Part::Lines, e.clone()));
        }
        if let Err(e) = &letters {
            errs.push((Part::Letters, e.clone()));
        }
        let mut raised = 0;
        if self.raised {
            match &lines {
                Ok(n) if *n < 2 => errs.push((Part::Up, "A raised cap needs a size of 2 lines or more.".into())),
                Ok(n) => match Self::number(&self.up, "Lines up", 1, n - 1) {
                    Ok(v) => raised = v,
                    Err(e) => errs.push((Part::Up, e)),
                },
                Err(_) => {}
            }
        }
        match (lines, letters, errs.is_empty()) {
            (Ok(lines), Ok(letters), true) => Ok(DropCap {
                lines,
                raised,
                letters,
                font: self.font.clone().filter(|f| !f.is_empty()),
                bold: self.bold,
                italic: self.italic,
                color: self.color.map(|[r, g, b]| Color::Rgb(r, g, b)),
            }),
            _ => Err(errs),
        }
    }
}

impl App {
    /// The drop cap of the first paragraph of the first selected text box.
    fn current_drop_cap(&self) -> Option<DropCap> {
        let first = *self.selected_text_boxes().first()?;
        match &self.editor.as_ref()?.doc().shape(self.page, first)?.kind {
            ShapeKind::TextBox { paragraphs } => paragraphs.first()?.drop_cap.clone(),
            _ => None,
        }
    }

    /// Whether a caret in a text box's text is the target (else the whole selected boxes).
    fn drop_cap_at_caret(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.cell.is_none())
    }

    /// Apply a drop cap (or remove it) as one undo step: to the paragraphs of the selected
    /// text boxes, or to the paragraph with the caret while its text is being edited.
    pub(crate) fn apply_drop_cap(&mut self, ctx: &egui::Context, cap: Option<DropCap>) {
        if self.drop_cap_at_caret() {
            self.format_list(ctx, None, ListChange::DropCap(cap));
            return;
        }
        let ids: Vec<ShapeId> = self.selected_text_boxes();
        if ids.is_empty() {
            return;
        }
        self.commit_edit();
        self.exec(Command::DropCapShapes { page: self.page, ids, drop_cap: cap });
    }

    pub fn open_drop_cap_dialog(&mut self) {
        if self.selected_text_boxes().is_empty() {
            return;
        }
        let cap = self.current_drop_cap();
        self.drop_cap_dialog = Some(DropCapDialog::new(cap.as_ref()));
    }

    /// The Drop Cap drop-down of the Text Box tab.
    pub(crate) fn drop_cap_menu(&mut self, ui: &mut egui::Ui) {
        let on = !self.selected_text_boxes().is_empty();
        let resp = Btn::large(Icon::Abc, "Drop\nCap").dropdown().enabled(on).show(ui);
        if !on {
            return;
        }
        let current = self.current_drop_cap();
        let mut chosen: Option<Option<DropCap>> = None;
        let mut custom = false;
        Popup::menu(&resp).show(|ui| {
            ui.set_min_width(180.0);
            if ui.selectable_label(current.is_none(), "No Drop Cap").clicked() {
                chosen = Some(None);
                ui.close();
            }
            for (label, lines, raised) in PRESETS {
                let cap = preset(lines, raised);
                if ui.selectable_label(current.as_ref() == Some(&cap), label).clicked() {
                    chosen = Some(Some(cap));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Custom Drop Cap\u{2026}").clicked() {
                custom = true;
                ui.close();
            }
        });
        if let Some(cap) = chosen {
            let ctx = ui.ctx().clone();
            self.apply_drop_cap(&ctx, cap);
        } else if custom {
            self.open_drop_cap_dialog();
        }
    }

    pub(crate) fn drop_cap_dialog_ui(&mut self, ctx: &egui::Context) {
        let families = self.fonts.families.clone();
        let Some(d) = &mut self.drop_cap_dialog else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        let errors = d.validate().err().unwrap_or_default();
        let fresh = std::mem::take(&mut d.fresh);
        egui::Modal::new(egui::Id::new("drop_cap_dialog")).show(ctx, |ui| {
            ui.heading("Drop Cap");
            ui.separator();
            ui.set_width(300.0);
            let err = |p: Part| errors.iter().find(|e| e.0 == p).map(|e| e.1.as_str());
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new("Position:"));
                ui.radio_value(&mut d.raised, false, "Dropped");
                ui.radio_value(&mut d.raised, true, "Raised");
            });
            if d.raised {
                number_row(ui, "Lines up:", &mut d.up, err(Part::Up), false);
                error_line(ui, err(Part::Up));
            }
            let r = number_row(ui, "Size (lines):", &mut d.lines, err(Part::Lines), fresh);
            let _ = r;
            error_line(ui, err(Part::Lines));
            number_row(ui, "Letters:", &mut d.letters, err(Part::Letters), false);
            error_line(ui, err(Part::Letters));
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new("Font:"));
                egui::ComboBox::from_id_salt("drop_cap_font")
                    .width(170.0)
                    .selected_text(d.font.clone().unwrap_or_else(|| "Same as text".to_owned()))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(d.font.is_none(), "Same as text").clicked() {
                            d.font = None;
                        }
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for fam in &families {
                                if ui.selectable_label(d.font.as_ref() == Some(fam), fam).clicked() {
                                    d.font = Some(fam.clone());
                                }
                            }
                        });
                    });
            });
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new("Style:"));
                ui.checkbox(&mut d.bold, "Bold");
                ui.checkbox(&mut d.italic, "Italic");
            });
            ui.horizontal(|ui| {
                ui.add_sized([90.0, 20.0], egui::Label::new("Color:"));
                let mut job = egui::text::LayoutJob::default();
                let font = egui::FontId::proportional(13.0);
                match d.color {
                    None => job.append("Same as text", 0.0, egui::TextFormat::simple(font, crate::theme::text())),
                    Some([r, g, b]) => {
                        let swatch = egui::TextFormat::simple(font.clone(), egui::Color32::from_rgb(r, g, b));
                        job.append("\u{25A0} ", 0.0, swatch);
                        let hex = format!("#{r:02X}{g:02X}{b:02X}");
                        job.append(&hex, 0.0, egui::TextFormat::simple(font, crate::theme::text()));
                    }
                }
                let resp = ui.add(egui::Button::new(job));
                Popup::menu(&resp).show(|ui| {
                    if ui.selectable_label(d.color.is_none(), "Same as text").clicked() {
                        d.color = None;
                        ui.close();
                    }
                    egui::Grid::new("drop_cap_swatches").spacing([3.0, 3.0]).show(ui, |ui| {
                        for (i, c) in crate::widgets::palette().into_iter().enumerate() {
                            let (rect, r) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                            ui.painter().rect_filled(rect, 2.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
                            ui.painter().rect_stroke(
                                rect,
                                2.0,
                                Stroke::new(if d.color == Some(c) { 2.0 } else { 1.0 }, ACCENT_COLOR.gamma_multiply(0.6)),
                                egui::StrokeKind::Inside,
                            );
                            if r.on_hover_text(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])).clicked() {
                                d.color = Some(c);
                                ui.close();
                            }
                            if i % 8 == 7 {
                                ui.end_row();
                            }
                        }
                    });
                });
            });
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
            // Invalid input keeps the dialog open; the messages are already shown.
            if let Some(cap) = self.drop_cap_dialog.as_ref().and_then(|d| d.validate().ok()) {
                self.drop_cap_dialog = None;
                self.apply_drop_cap(ctx, Some(cap));
            }
        } else if cancel {
            self.drop_cap_dialog = None;
        }
    }
}

/// A labelled whole-number box.
fn number_row(ui: &mut egui::Ui, label: &str, text: &mut String, err: Option<&str>, focus: bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add_sized([90.0, 20.0], egui::Label::new(label));
        let r = ui.add(
            egui::TextEdit::singleline(text)
                .desired_width(60.0)
                .text_color(if err.is_some() { egui::Color32::from_rgb(0xC0, 0x30, 0x30) } else { crate::theme::text() }),
        );
        if focus {
            r.request_focus();
        }
        r
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_dialog_makes_a_three_line_dropped_cap() {
        let d = DropCapDialog::new(None);
        assert_eq!(d.validate().unwrap(), DropCap::dropped(3));
    }

    #[test]
    fn it_shows_the_existing_cap_and_gives_it_back() {
        let cap = DropCap {
            lines: 5,
            raised: 2,
            letters: 2,
            font: Some("Georgia".into()),
            bold: true,
            italic: true,
            color: Some(Color::Rgb(192, 0, 0)),
        };
        assert_eq!(DropCapDialog::new(Some(&cap)).validate().unwrap(), cap);
    }

    #[test]
    fn numbers_are_checked() {
        let mut d = DropCapDialog::new(None);
        d.lines = "11".into();
        d.letters = "0".into();
        let errs = d.validate().unwrap_err();
        assert_eq!(errs.iter().map(|e| e.0).collect::<Vec<_>>(), [Part::Lines, Part::Letters]);
        d.lines = "3".into();
        d.letters = "x".into();
        assert_eq!(d.validate().unwrap_err()[0].0, Part::Letters);
        // Raised: from 1 up to one less than the size.
        d.letters = "1".into();
        d.raised = true;
        d.up = "3".into();
        assert_eq!(d.validate().unwrap_err()[0].0, Part::Up);
        d.up = "2".into();
        assert_eq!(d.validate().unwrap().raised, 2);
        d.lines = "1".into();
        assert_eq!(d.validate().unwrap_err()[0].0, Part::Up);
    }
}
