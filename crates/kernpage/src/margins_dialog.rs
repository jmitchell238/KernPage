//! The Text Margins dialog (Text Box tab > Margins): how far the text sits inside the edge
//! of the selected text box, in inches. The state, the checks and the command to run are
//! plain code (tested below); only `margins_dialog_ui` touches egui.

use crate::app::App;
use crate::page_dialog::{error_line, spin, Field};
use crate::widgets::ACCENT_COLOR;
use eframe::egui::{self, Key, Stroke};
use kernpage_core::command::StyleChange;
use kernpage_core::{Command, ShapeId, ShapeKind};

const EMU_PER_INCH: i64 = kernpage_core::model::EMU_PER_INCH;
/// A margin may be at most this long (a text box is never wider than a page).
const MAX_EMU: i64 = 49 * EMU_PER_INCH;

/// Which box a message belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

const SIDES: [(Side, &str); 4] = [
    (Side::Left, "Left:"),
    (Side::Top, "Top:"),
    (Side::Right, "Right:"),
    (Side::Bottom, "Bottom:"),
];

pub struct MarginsDialog {
    /// The text boxes the margins are applied to (one undo step).
    pub ids: Vec<ShapeId>,
    pub page: usize,
    /// Left, top, right, bottom.
    pub fields: [Field; 4],
    /// Put the cursor in the first box when the dialog opens.
    pub fresh: bool,
}

impl MarginsDialog {
    pub fn new(page: usize, ids: Vec<ShapeId>, margins_emu: [i64; 4]) -> Self {
        MarginsDialog {
            ids,
            page,
            fields: margins_emu.map(Field::new),
            fresh: true,
        }
    }

    /// Check every box. Ok = left, top, right, bottom in EMU.
    pub fn validate(&self) -> Result<[i64; 4], Vec<(Side, String)>> {
        let mut errs = Vec::new();
        let mut out = [0; 4];
        for (i, (side, _)) in SIDES.iter().enumerate() {
            match self.fields[i].value() {
                Ok(v) if v < 0 => errs.push((*side, "A margin cannot be negative.".to_owned())),
                Ok(v) if v > MAX_EMU => {
                    errs.push((*side, "A margin cannot be more than 49\".".to_owned()))
                }
                Ok(v) => out[i] = v,
                Err(m) => errs.push((*side, m)),
            }
        }
        if errs.is_empty() {
            Ok(out)
        } else {
            Err(errs)
        }
    }

    /// The command OK runs: one undo step for every selected text box.
    pub fn command(&self) -> Option<Command> {
        let m = self.validate().ok()?;
        Some(Command::StyleShapes {
            page: self.page,
            ids: self.ids.clone(),
            change: StyleChange::Margins(m),
        })
    }
}

impl App {
    /// The selected text boxes (empty when none is selected).
    pub(crate) fn selected_text_boxes(&self) -> Vec<ShapeId> {
        let Some(ed) = &self.editor else {
            return Vec::new();
        };
        self.selected_ids()
            .into_iter()
            .filter(|id| {
                ed.doc()
                    .shape(self.page, *id)
                    .is_some_and(|s| matches!(s.kind, ShapeKind::TextBox { .. }))
            })
            .collect()
    }

    pub fn open_margins_dialog(&mut self) {
        let ids = self.selected_text_boxes();
        let Some(first) = ids.first() else {
            return;
        };
        let Some(m) = self
            .editor
            .as_ref()
            .and_then(|e| e.doc().shape(self.page, *first))
            .map(|s| s.inset_emu)
        else {
            return;
        };
        self.margins_dialog = Some(MarginsDialog::new(self.page, ids, m));
    }

    pub(crate) fn margins_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.margins_dialog else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        let errors = d.validate().err().unwrap_or_default();
        let fresh = std::mem::take(&mut d.fresh);
        egui::Modal::new(egui::Id::new("margins_dialog")).show(ctx, |ui| {
            ui.heading("Text Margins");
            ui.separator();
            ui.set_width(230.0);
            for (i, (side, label)) in SIDES.iter().enumerate() {
                let err = errors.iter().find(|e| e.0 == *side).map(|e| e.1.as_str());
                let r = spin(ui, label, &mut d.fields[i], err);
                if fresh && i == 0 {
                    r.request_focus();
                }
                error_line(ui, err);
            }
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
            if let Some(cmd) = self.margins_dialog.as_ref().and_then(|d| d.command()) {
                self.margins_dialog = None;
                self.exec(cmd);
            }
        } else if cancel {
            self.margins_dialog = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_boxes_keep_the_exact_values() {
        let d = MarginsDialog::new(0, vec![1], [36_576, 45_720, 12_345, 0]);
        assert_eq!(d.validate().unwrap(), [36_576, 45_720, 12_345, 0]);
    }

    #[test]
    fn typed_units_are_read_and_bad_values_are_refused() {
        let mut d = MarginsDialog::new(0, vec![1], [0; 4]);
        d.fields[0].text = "0.5".into();
        d.fields[1].text = "36 pt".into();
        assert_eq!(d.validate().unwrap(), [EMU_PER_INCH / 2, EMU_PER_INCH / 2, 0, 0]);
        d.fields[2].text = "-1".into();
        d.fields[3].text = "abc".into();
        let errs = d.validate().unwrap_err();
        assert_eq!(errs.len(), 2);
        assert!(d.command().is_none());
    }
}
