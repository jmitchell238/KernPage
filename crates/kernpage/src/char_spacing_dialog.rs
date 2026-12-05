//! Character Spacing (Home and Text Box tabs > Font group): the drop-down of tracking presets and
//! the "Character Spacing" dialog with scaling, tracking, kerning and the pair-kerning
//! threshold (spec 4X). The state, the checks and the change to apply are plain code (tested
//! below); only `char_spacing_dialog_ui` and `char_spacing_menu` touch egui.

use crate::app::App;
use crate::icons::Icon;
use crate::page_dialog::error_line;
use crate::widgets::{Btn, ACCENT_COLOR};
use eframe::egui::{self, Key, Popup, Stroke};
use kernpage_core::text::SelectionFormat;
use kernpage_core::{CharChange, CharSpacing, CharSpacingChange, Command};
use std::ops::Range;

/// The presets of the drop-down and of the Tracking box: tracking in percent.
pub const TRACKING_PRESETS: [(&str, f32); 5] = [
    ("Very Tight", 75.0),
    ("Tight", 87.5),
    ("Normal", 100.0),
    ("Loose", 112.5),
    ("Very Loose", 125.0),
];

/// Ranges of the values (percent, percent, points either way, points).
const TRACKING_RANGE: (f32, f32) = (0.1, 600.0);
const SCALING_RANGE: (f32, f32) = (1.0, 600.0);
const KERNING_MAX: f32 = 600.0;
const PAIR_RANGE: (f32, f32) = (1.0, 999.9);

/// Which box a message belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Scaling,
    Tracking,
    Kerning,
    Pair,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KernMode {
    Normal,
    Expand,
    Condense,
}

impl KernMode {
    const ALL: [(KernMode, &'static str); 3] = [
        (KernMode::Normal, "Normal"),
        (KernMode::Expand, "Expand"),
        (KernMode::Condense, "Condense"),
    ];

    fn label(self) -> &'static str {
        Self::ALL.iter().find(|m| m.0 == self).map_or("", |m| m.1)
    }
}

/// What the boxes hold. A box of a mixed selection is blank (`kern_mode` `None`).
#[derive(Clone, PartialEq, Debug)]
pub struct Fields {
    pub scaling: String,
    pub tracking: String,
    pub kern_mode: Option<KernMode>,
    pub kern_by: String,
    pub pair: String,
}

pub struct CharSpacingDialog {
    pub fields: Fields,
    /// What the boxes held when the dialog opened or was last applied: boxes still equal to it
    /// are left alone.
    initial: Fields,
    /// The text the change applies to (offsets in the editable text).
    range: Range<usize>,
    /// Put the cursor in the first box when the dialog opens.
    pub fresh: bool,
}

/// A number as shown in a box: no trailing zeros.
fn show(v: f32) -> String {
    format!("{v}")
}

/// The preset a tracking box holds, if any.
pub fn preset_of(text: &str) -> Option<usize> {
    let v: f32 = text.trim().parse().ok()?;
    TRACKING_PRESETS
        .iter()
        .position(|p| (p.1 - v).abs() < 0.005)
}

impl CharSpacingDialog {
    /// A dialog showing the spacing `fmt` of the selection (`None` = mixed = blank box).
    pub fn new(fmt: &SelectionFormat, range: Range<usize>) -> Self {
        let num = |v: Option<f32>| v.map(show).unwrap_or_default();
        let (kern_mode, kern_by) = match fmt.kerning {
            Some(k) if k > 0.0 => (Some(KernMode::Expand), show(k)),
            Some(k) if k < 0.0 => (Some(KernMode::Condense), show(-k)),
            Some(_) => (Some(KernMode::Normal), "0".to_owned()),
            None => (None, String::new()),
        };
        let fields = Fields {
            scaling: num(fmt.scaling),
            tracking: num(fmt.tracking),
            kern_mode,
            kern_by,
            pair: num(fmt.pair_kern),
        };
        CharSpacingDialog {
            initial: fields.clone(),
            fields,
            range,
            fresh: true,
        }
    }

    fn number(text: &str, what: &str, (min, max): (f32, f32)) -> Result<f32, String> {
        match text.trim().parse::<f32>() {
            Ok(v) if v.is_finite() => Ok(v.clamp(min, max)),
            _ => Err(format!("{what} must be a number from {min} to {max}.")),
        }
    }

    /// Check the boxes the user changed. Ok = the change to apply (empty when nothing changed).
    pub fn validate(&self) -> Result<CharSpacingChange, Vec<(Part, String)>> {
        let (f, i) = (&self.fields, &self.initial);
        let mut errs = Vec::new();
        let mut change = CharSpacingChange::default();
        let mut field = |part, now: &str, was: &str, what: &str, range, out: &mut Option<f32>| {
            if now != was && !now.trim().is_empty() {
                match Self::number(now, what, range) {
                    Ok(v) => *out = Some(v),
                    Err(e) => errs.push((part, e)),
                }
            }
        };
        field(
            Part::Scaling,
            &f.scaling,
            &i.scaling,
            "Scaling",
            SCALING_RANGE,
            &mut change.scaling_pct,
        );
        field(
            Part::Tracking,
            &f.tracking,
            &i.tracking,
            "Tracking",
            TRACKING_RANGE,
            &mut change.tracking_pct,
        );
        field(
            Part::Pair,
            &f.pair,
            &i.pair,
            "The size",
            PAIR_RANGE,
            &mut change.pair_kern_pt,
        );
        if (f.kern_mode, &f.kern_by) != (i.kern_mode, &i.kern_by) {
            match f.kern_mode {
                None => {}
                Some(KernMode::Normal) => change.kerning_pt = Some(0.0),
                Some(mode) => match Self::number(&f.kern_by, "Kerning", (0.0, KERNING_MAX)) {
                    Ok(v) => {
                        change.kerning_pt = Some(if mode == KernMode::Condense { -v } else { v })
                    }
                    Err(e) => errs.push((Part::Kerning, e)),
                },
            }
        }
        if errs.is_empty() {
            Ok(change)
        } else {
            Err(errs)
        }
    }

    /// The spacing the sample shows: the boxes that hold a valid number, else the defaults.
    fn preview(&self) -> CharSpacing {
        let mut s = CharSpacing::default();
        self.validate().unwrap_or_default().apply(&mut s);
        if let Ok(v) = Self::number(&self.fields.tracking, "", TRACKING_RANGE) {
            s.tracking_pct = v;
        }
        if let Ok(v) = Self::number(&self.fields.scaling, "", SCALING_RANGE) {
            s.scaling_pct = v;
        }
        if let (Some(mode), Ok(v)) = (
            self.fields.kern_mode,
            Self::number(&self.fields.kern_by, "", (0.0, KERNING_MAX)),
        ) {
            s.kerning_pt = match mode {
                KernMode::Normal => 0.0,
                KernMode::Expand => v,
                KernMode::Condense => -v,
            };
        }
        s
    }

    /// After Apply: what is shown is now what the text holds.
    fn applied(&mut self) {
        self.initial = self.fields.clone();
    }
}

impl App {
    /// The character range and spacing of the current selection (whole text of the selected box
    /// when not editing); `None` when there is no selected text to apply to.
    fn spacing_target(&self, ctx: &egui::Context) -> Option<crate::app::FormatInfo> {
        let info = self.format_info(ctx)?;
        (!info.caret).then_some(info)
    }

    pub fn open_char_spacing_dialog(&mut self, ctx: &egui::Context) {
        if let Some(info) = self.spacing_target(ctx) {
            self.char_spacing_dialog = Some(CharSpacingDialog::new(&info.fmt, info.range));
        }
    }

    /// Apply `change` to the text range the dialog was opened for, as one undo step.
    fn apply_char_spacing(&mut self, range: Range<usize>, change: CharSpacingChange) {
        let Some((page, id, cell)) = self.format_target() else {
            return;
        };
        self.sync_edit();
        self.exec(Command::FormatRuns {
            page,
            id,
            cell,
            range,
            change: CharChange::Spacing(change),
        });
        self.refocus_edit();
    }

    /// The Character Spacing drop-down of the Font group.
    pub(crate) fn char_spacing_menu(
        &mut self,
        ui: &mut egui::Ui,
        tracking: Option<f32>,
        enabled: bool,
    ) {
        let resp = Btn::small(Icon::Spacing, "")
            .dropdown()
            .enabled(enabled)
            .tip("Character Spacing")
            .show(ui);
        if !enabled {
            return;
        }
        let mut chosen = None;
        let mut more = false;
        Popup::menu(&resp).show(|ui| {
            ui.set_min_width(130.0);
            for (label, pct) in TRACKING_PRESETS {
                if ui
                    .selectable_label(tracking.is_some_and(|t| (t - pct).abs() < 0.005), label)
                    .clicked()
                {
                    chosen = Some(pct);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("More Spacing\u{2026}").clicked() {
                more = true;
                ui.close();
            }
        });
        let ctx = ui.ctx().clone();
        if let Some(pct) = chosen {
            self.format_chars(&ctx, CharChange::Spacing(CharSpacingChange::tracking(pct)));
        } else if more {
            self.open_char_spacing_dialog(&ctx);
        }
    }

    pub(crate) fn char_spacing_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.char_spacing_dialog else {
            return;
        };
        let (mut ok, mut cancel, mut apply) = (false, false, false);
        let errors = d.validate().err().unwrap_or_default();
        let preview = d.preview();
        let fresh = std::mem::take(&mut d.fresh);
        egui::Modal::new(egui::Id::new("char_spacing_dialog")).show(ctx, |ui| {
            ui.heading("Character Spacing");
            ui.separator();
            ui.set_width(380.0);
            let err = |p: Part| errors.iter().find(|e| e.0 == p).map(|e| e.1.as_str());
            let f = &mut d.fields;
            section(ui, "Scaling");
            ui.horizontal(|ui| {
                ui.label("Stretch or squeeze the selected text:");
                number_box(ui, &mut f.scaling, err(Part::Scaling).is_some(), fresh);
                ui.label("%");
            });
            error_line(ui, err(Part::Scaling));
            section(ui, "Tracking");
            ui.horizontal(|ui| {
                let shown = match (f.tracking.trim(), preset_of(&f.tracking)) {
                    ("", _) => "",
                    (_, Some(i)) => TRACKING_PRESETS[i].0,
                    _ => "Custom",
                };
                egui::ComboBox::from_id_salt("char_spacing_tracking")
                    .width(110.0)
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (label, pct) in TRACKING_PRESETS {
                            if ui
                                .selectable_label(
                                    preset_of(&f.tracking) == preset_of(&show(pct)),
                                    label,
                                )
                                .clicked()
                            {
                                f.tracking = show(pct);
                            }
                        }
                        // Custom keeps the number that is in the box.
                        let _ = ui.selectable_label(
                            preset_of(&f.tracking).is_none() && !f.tracking.trim().is_empty(),
                            "Custom",
                        );
                    });
                ui.label("By:");
                number_box(ui, &mut f.tracking, err(Part::Tracking).is_some(), false);
                ui.label("%");
            });
            error_line(ui, err(Part::Tracking));
            section(ui, "Kerning");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("char_spacing_kerning")
                    .width(110.0)
                    .selected_text(f.kern_mode.map_or("", KernMode::label))
                    .show_ui(ui, |ui| {
                        for (mode, label) in KernMode::ALL {
                            if ui
                                .selectable_label(f.kern_mode == Some(mode), label)
                                .clicked()
                            {
                                f.kern_mode = Some(mode);
                                if mode == KernMode::Normal || f.kern_by.trim().is_empty() {
                                    f.kern_by = "0".to_owned();
                                }
                            }
                        }
                    });
                ui.label("By:");
                number_box(ui, &mut f.kern_by, err(Part::Kerning).is_some(), false);
                ui.label("pt");
            });
            error_line(ui, err(Part::Kerning));
            section(ui, "Pair kerning");
            ui.horizontal(|ui| {
                ui.label("Kern letter pairs at");
                number_box(ui, &mut f.pair, err(Part::Pair).is_some(), false);
                ui.label("pt and above");
            });
            error_line(ui, err(Part::Pair));
            section(ui, "Sample");
            sample(ui, preview);
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button("  Cancel  ").clicked();
                apply = ui.button("  Apply  ").clicked();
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
        if ok || apply {
            // Invalid input keeps the dialog open; the messages are already shown.
            let Some(d) = self.char_spacing_dialog.as_mut() else {
                return;
            };
            let Ok(change) = d.validate() else {
                return;
            };
            let range = d.range.clone();
            if ok {
                self.char_spacing_dialog = None;
            } else {
                d.applied();
            }
            if change != CharSpacingChange::default() {
                self.apply_char_spacing(range, change);
            }
        } else if cancel {
            self.char_spacing_dialog = None;
        }
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(title).strong());
}

/// A short number box; red text when its value is not valid.
fn number_box(ui: &mut egui::Ui, text: &mut String, bad: bool, focus: bool) {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(56.0)
            .text_color(if bad {
                egui::Color32::from_rgb(0xC0, 0x30, 0x30)
            } else {
                crate::theme::text()
            }),
    );
    if focus {
        r.request_focus();
    }
}

/// A line of sample text drawn with the spacing the boxes describe.
fn sample(ui: &mut egui::Ui, spacing: CharSpacing) {
    let mut run = kernpage_core::Run::plain("Sample text AaBbYyZz");
    run.spacing = spacing;
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat::simple(egui::FontId::proportional(18.0), crate::theme::text());
    let mut width = |f: &egui::FontId, t: &str| {
        ui.fonts_mut(|fv| fv.layout_no_wrap(t.to_owned(), f.clone(), egui::Color32::WHITE).size().x)
    };
    crate::render::append_run(&mut job, &run, format, &mut width);
    let galley = crate::render::stretch_galley(ui.fonts_mut(|f| f.layout_job(job)));
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    ui.painter().rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, ACCENT_COLOR.gamma_multiply(0.5)),
        egui::StrokeKind::Inside,
    );
    let at = egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0);
    ui.painter()
        .with_clip_rect(rect.shrink(1.0))
        .galley(at, galley, crate::theme::text());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog(t: Option<f32>, s: Option<f32>, k: Option<f32>, p: Option<f32>) -> CharSpacingDialog {
        let fmt = SelectionFormat {
            tracking: t,
            scaling: s,
            kerning: k,
            pair_kern: p,
            ..Default::default()
        };
        CharSpacingDialog::new(&fmt, 0..5)
    }

    #[test]
    fn it_shows_the_selections_values_and_changes_nothing_until_a_box_is_edited() {
        let d = dialog(Some(112.5), Some(100.0), Some(-1.5), Some(14.0));
        let f = &d.fields;
        assert_eq!(
            (
                f.tracking.as_str(),
                f.scaling.as_str(),
                f.kern_by.as_str(),
                f.pair.as_str()
            ),
            ("112.5", "100", "1.5", "14")
        );
        assert_eq!(f.kern_mode, Some(KernMode::Condense));
        assert_eq!(d.validate().unwrap(), CharSpacingChange::default());
    }

    #[test]
    fn a_mixed_value_is_blank_and_stays_untouched() {
        let mut d = dialog(None, Some(100.0), None, Some(14.0));
        assert_eq!((d.fields.tracking.as_str(), d.fields.kern_mode), ("", None));
        d.fields.scaling = "150".into();
        let c = d.validate().unwrap();
        assert_eq!(
            (c.scaling_pct, c.tracking_pct, c.kerning_pt, c.pair_kern_pt),
            (Some(150.0), None, None, None)
        );
    }

    #[test]
    fn values_are_clamped_and_text_is_refused() {
        let mut d = dialog(Some(100.0), Some(100.0), Some(0.0), Some(14.0));
        d.fields.scaling = "9000".into();
        d.fields.tracking = "0".into();
        d.fields.pair = "5000".into();
        let c = d.validate().unwrap();
        assert_eq!(
            (c.scaling_pct, c.tracking_pct, c.pair_kern_pt),
            (Some(600.0), Some(0.1), Some(999.9))
        );
        d.fields.scaling = "wide".into();
        assert_eq!(d.validate().unwrap_err()[0].0, Part::Scaling);
    }

    #[test]
    fn kerning_expand_is_positive_and_condense_negative() {
        let mut d = dialog(Some(100.0), Some(100.0), Some(0.0), Some(14.0));
        d.fields.kern_mode = Some(KernMode::Expand);
        d.fields.kern_by = "2".into();
        assert_eq!(d.validate().unwrap().kerning_pt, Some(2.0));
        d.fields.kern_mode = Some(KernMode::Condense);
        assert_eq!(d.validate().unwrap().kerning_pt, Some(-2.0));
        d.fields.kern_mode = Some(KernMode::Normal);
        assert_eq!(d.validate().unwrap().kerning_pt, Some(0.0));
        d.fields.kern_mode = Some(KernMode::Expand);
        d.fields.kern_by = "x".into();
        assert_eq!(d.validate().unwrap_err()[0].0, Part::Kerning);
    }

    #[test]
    fn the_tracking_box_names_its_preset() {
        assert_eq!(preset_of("75"), Some(0));
        assert_eq!(preset_of("112.5"), Some(3));
        assert_eq!(preset_of("113"), None);
    }
}
