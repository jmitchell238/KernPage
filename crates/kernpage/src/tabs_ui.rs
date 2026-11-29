//! The Tabs dialog (Home > Paragraph > Tabs...): tab stops with alignment and leaders, and
//! the Text Direction and Corner Radius controls of the poster-text features.

use crate::app::App;
use crate::widgets::ACCENT_COLOR;
use eframe::egui::{self, Stroke, Vec2};
use kernpage_core::text::ListChange;
use kernpage_core::{TabAlign, TabLeader, TabStop};
use std::ops::Range;

/// State of the Tabs dialog.
pub struct TabsDialog {
    /// The characters the dialog applies to, fixed when it opened.
    pub range: Range<usize>,
    pub stops: Vec<TabStop>,
    /// The stop shown in the list as selected.
    pub sel: Option<usize>,
    /// The stop being edited, in inches.
    pub pos_in: f32,
    pub align: TabAlign,
    pub leader: TabLeader,
}

fn align_name(a: TabAlign) -> &'static str {
    match a {
        TabAlign::Left => "Left",
        TabAlign::Center => "Center",
        TabAlign::Right => "Right",
        TabAlign::Decimal => "Decimal",
    }
}

fn leader_name(l: TabLeader) -> &'static str {
    match l {
        TabLeader::None => "None",
        TabLeader::Dots => "Dots",
        TabLeader::Dashes => "Dashes",
        TabLeader::Line => "Line",
        TabLeader::Bullets => "Bullets",
        TabLeader::Other(_) => "Other",
    }
}

fn describe(t: &TabStop) -> String {
    let lead = if t.leader == TabLeader::None {
        String::new()
    } else {
        format!(", {} leader", leader_name(t.leader).to_lowercase())
    };
    format!("{:.2}\"  {}{}", t.pos_pt / 72.0, align_name(t.align), lead)
}

impl TabsDialog {
    /// Set (add or replace) the stop at the position being edited.
    pub fn set(&mut self) {
        let stop = TabStop {
            pos_pt: self.pos_in.max(0.0) * 72.0,
            align: self.align,
            leader: self.leader,
        };
        self.stops.push(stop);
        self.stops = pub_format::tabs::normalized(&self.stops);
        self.sel = self
            .stops
            .iter()
            .position(|t| (t.pos_pt - stop.pos_pt).abs() < 0.01);
    }

    pub fn clear_selected(&mut self) {
        if let Some(i) = self.sel.take().filter(|&i| i < self.stops.len()) {
            self.stops.remove(i);
        }
    }

    fn pick(&mut self, i: usize) {
        if let Some(t) = self.stops.get(i) {
            self.sel = Some(i);
            self.pos_in = t.pos_pt / 72.0;
            self.align = t.align;
            self.leader = t.leader;
        }
    }
}

impl App {
    /// Open the Tabs dialog, prefilled from the selected paragraphs.
    pub fn open_tabs_dialog(&mut self, ctx: &egui::Context) {
        let Some(info) = self.format_info(ctx) else {
            return;
        };
        let stops = self
            .formatted_paragraphs()
            .and_then(|p| kernpage_core::text::selection_tabs(&p, info.range.clone()))
            .unwrap_or_default();
        let mut d = TabsDialog {
            range: info.range,
            stops,
            sel: None,
            pos_in: 1.0,
            align: TabAlign::Left,
            leader: TabLeader::None,
        };
        if !d.stops.is_empty() {
            d.pick(0);
        }
        self.tabs_dialog = Some(d);
    }

    pub(crate) fn tabs_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.tabs_dialog else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::new("tabs_dialog")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading("Tabs");
            ui.horizontal(|ui| {
                ui.label("Tab stop position:");
                ui.add(
                    egui::DragValue::new(&mut d.pos_in)
                        .range(0.0..=60.0)
                        .speed(0.05)
                        .fixed_decimals(2)
                        .suffix("\""),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Alignment:");
                for a in [TabAlign::Left, TabAlign::Center, TabAlign::Right, TabAlign::Decimal] {
                    ui.selectable_value(&mut d.align, a, align_name(a));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Leader:");
                for l in [
                    TabLeader::None,
                    TabLeader::Dots,
                    TabLeader::Dashes,
                    TabLeader::Line,
                    TabLeader::Bullets,
                ] {
                    ui.selectable_value(&mut d.leader, l, leader_name(l));
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Set").clicked() {
                    d.set();
                }
                if ui.add_enabled(d.sel.is_some(), egui::Button::new("Clear")).clicked() {
                    d.clear_selected();
                }
                if ui.add_enabled(!d.stops.is_empty(), egui::Button::new("Clear All")).clicked() {
                    d.stops.clear();
                    d.sel = None;
                }
            });
            ui.separator();
            ui.label("Tab stops:");
            let mut pick = None;
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                if d.stops.is_empty() {
                    ui.weak("(default stops every 0.5\")");
                }
                for (i, t) in d.stops.iter().enumerate() {
                    if ui.selectable_label(d.sel == Some(i), describe(t)).clicked() {
                        pick = Some(i);
                    }
                }
            });
            if let Some(i) = pick {
                d.pick(i);
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui
                    .add(egui::Button::new("Cancel").min_size(Vec2::new(80.0, 0.0)))
                    .clicked();
                ok = ui
                    .add(
                        egui::Button::new("OK")
                            .min_size(Vec2::new(80.0, 0.0))
                            .stroke(Stroke::new(1.5, ACCENT_COLOR)),
                    )
                    .clicked();
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if ok {
            if let Some(d) = self.tabs_dialog.take() {
                self.format_list(ctx, Some(d.range), ListChange::Tabs(d.stops));
            }
        } else if cancel {
            self.tabs_dialog = None;
        }
    }
}
