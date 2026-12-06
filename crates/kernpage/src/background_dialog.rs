//! Page Design > Page Background > Background: the drop-down of colour and gradient swatches and
//! the Page Background dialog. The state and the background to apply are plain code (tested
//! below); only `background_dialog_ui` and `background_menu` touch egui.

use crate::app::App;
use crate::icons::Icon;
use crate::pagebg::{blend_white, gradient_t};
use crate::render::color;
use crate::widgets::{Btn, ACCENT_COLOR};
use eframe::egui::{self, accesskit::Role, epaint::Vertex, Color32, Key, Popup, Stroke};
use kernpage_core::{BgColor, Command, PageBackground, PictureFormat, Rgb};
use std::sync::Arc;

/// The scheme colours the swatches offer: the main colour and accents 1 to 5.
pub const SCHEME_NAMES: [&str; 6] = [
    "Main", "Accent 1", "Accent 2", "Accent 3", "Accent 4", "Accent 5",
];

/// Which kind of background the dialog is making.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    None,
    Solid,
    Gradient,
    /// A picture stretched over the page.
    Picture,
    /// A picture repeated at its natural size.
    Tiled,
    /// The page's pattern (or a picture of a kind the editor cannot write), kept as it is.
    Kept,
}

/// The picture of a picture or tiled background and the name it is shown under.
#[derive(Clone, PartialEq, Debug)]
pub struct ChosenPicture {
    pub data: Arc<Vec<u8>>,
    pub format: PictureFormat,
    /// The file name; empty for the picture the page already had (the file does not keep it).
    pub name: String,
}

pub struct BackgroundDialog {
    pub kind: Kind,
    pub color: BgColor,
    /// The transparency in percent as typed.
    pub transparency: String,
    pub fore: BgColor,
    pub back: BgColor,
    /// 0 = top to bottom, -90 = left to right (other angles of a file are kept).
    pub angle_deg: f32,
    /// The picture of the Picture and Tiled choices (shared by both).
    pub picture: Option<ChosenPicture>,
    /// A pattern (or unwritable picture) of the page; chosen again by "Keep".
    pub kept: Option<PageBackground>,
}

impl BackgroundDialog {
    /// A dialog showing `current` (a new dialog on a page without one starts with a solid
    /// colour ready to pick).
    pub fn new(current: Option<&PageBackground>, scheme: &[Rgb; 8]) -> Self {
        let accent = BgColor::scheme(1, scheme[1]);
        let mut d = BackgroundDialog {
            kind: Kind::None,
            color: accent,
            transparency: "0".to_owned(),
            fore: accent,
            back: BgColor::rgb(Rgb::WHITE),
            angle_deg: 0.0,
            picture: None,
            kept: None,
        };
        match current {
            None => {}
            Some(PageBackground::Solid {
                color,
                transparency,
            }) => {
                d.kind = Kind::Solid;
                d.color = *color;
                d.transparency = format!("{}", (transparency * 100.0).round());
            }
            Some(PageBackground::Gradient {
                fore,
                back,
                angle_deg,
            }) => {
                d.kind = Kind::Gradient;
                (d.fore, d.back, d.angle_deg) = (*fore, *back, *angle_deg);
            }
            Some(
                PageBackground::Picture { data, format } | PageBackground::Tiled { data, format },
            ) if matches!(format, PictureFormat::Png | PictureFormat::Jpeg) => {
                d.kind = if matches!(current, Some(PageBackground::Tiled { .. })) {
                    Kind::Tiled
                } else {
                    Kind::Picture
                };
                d.picture = Some(ChosenPicture {
                    data: data.clone(),
                    format: *format,
                    name: String::new(),
                });
            }
            Some(other) => {
                d.kind = Kind::Kept;
                d.kept = Some(other.clone());
            }
        }
        d
    }

    /// The transparency box as a fraction (0 to 1).
    fn transparency_fraction(&self) -> Result<f32, String> {
        match self.transparency.trim().parse::<u32>() {
            Ok(v) if v <= 100 => Ok(v as f32 / 100.0),
            Ok(_) => Err("The transparency must be from 0 to 100.".to_owned()),
            Err(_) => Err("The transparency must be a whole number from 0 to 100.".to_owned()),
        }
    }

    /// The error to show under the transparency box, if any.
    pub fn transparency_error(&self) -> Option<String> {
        (self.kind == Kind::Solid)
            .then(|| self.transparency_fraction().err())
            .flatten()
    }

    /// Check the boxes. Ok = the background to apply (`None` = no background).
    pub fn validate(&self) -> Result<Option<PageBackground>, String> {
        Ok(match self.kind {
            Kind::None => None,
            Kind::Solid => Some(PageBackground::Solid {
                color: self.color,
                transparency: self.transparency_fraction()?,
            }),
            Kind::Gradient => Some(PageBackground::Gradient {
                fore: self.fore,
                back: self.back,
                angle_deg: self.angle_deg,
            }),
            Kind::Picture | Kind::Tiled => {
                let Some(p) = &self.picture else {
                    return Err("Choose a picture.".to_owned());
                };
                let (data, format) = (p.data.clone(), p.format);
                Some(if self.kind == Kind::Tiled {
                    PageBackground::Tiled { data, format }
                } else {
                    PageBackground::Picture { data, format }
                })
            }
            Kind::Kept => self.kept.clone(),
        })
    }

    /// The message under the picture choices when OK cannot be used yet.
    pub fn picture_error(&self) -> Option<String> {
        (matches!(self.kind, Kind::Picture | Kind::Tiled) && self.picture.is_none())
            .then(|| "Choose a picture.".to_owned())
    }

    /// What the preview shows: the background as far as the boxes are valid.
    fn preview(&self) -> Option<PageBackground> {
        match self.kind {
            Kind::Solid => Some(PageBackground::Solid {
                color: self.color,
                transparency: self.transparency_fraction().unwrap_or(0.0),
            }),
            _ => self.validate().ok().flatten(),
        }
    }
}

/// Paint the dialog's preview: like [`paint_swatch`], but a picture is drawn for real (stretched
/// to the preview, or repeated at its natural size on a page `page_w_in` inches wide).
fn paint_preview(
    ui: &egui::Ui,
    pics: &mut crate::render::PictureCache,
    rect: egui::Rect,
    bg: Option<&PageBackground>,
    page_w_in: f32,
) {
    let mut draw = |data: &Arc<Vec<u8>>, tiled: bool| -> bool {
        let ctx = ui.ctx();
        if tiled {
            let Some(tex) = pics.get_repeat(ctx, data) else {
                return false;
            };
            let dpi = pub_format::background::natural_dpi(data);
            let per_inch = rect.width() / page_w_in.max(1.0);
            let size = tex.size_vec2() / dpi * per_inch;
            let uv = egui::Rect::from_min_max(
                egui::Pos2::ZERO,
                egui::pos2(rect.width() / size.x.max(1.0), rect.height() / size.y.max(1.0)),
            );
            ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
        } else {
            let Some(tex) = pics.get(ctx, data) else {
                return false;
            };
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
        }
        true
    };
    match bg {
        Some(PageBackground::Picture { data, format }) | Some(PageBackground::Tiled { data, format })
            if matches!(format, PictureFormat::Png | PictureFormat::Jpeg) =>
        {
            ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
            let tiled = matches!(bg, Some(PageBackground::Tiled { .. }));
            if draw(data, tiled) {
                #[cfg(test)]
                preview_probe::drawn_picture(tiled);
                return;
            }
            paint_swatch(ui, rect, bg);
        }
        _ => paint_swatch(ui, rect, bg),
    }
}

/// The background of a solid scheme-colour swatch.
fn solid_swatch(index: usize, scheme: &[Rgb; 8]) -> PageBackground {
    PageBackground::solid(BgColor::scheme(index as u8, scheme[index]))
}

/// The background of a gradient swatch: the accent fading to white, top to bottom.
fn gradient_swatch(index: usize, scheme: &[Rgb; 8]) -> PageBackground {
    PageBackground::gradient(
        BgColor::scheme(index as u8, scheme[index]),
        BgColor::rgb(Rgb::WHITE),
    )
}

/// Paint `bg` (or white paper) into `rect`, as in the canvas.
fn paint_swatch(ui: &egui::Ui, rect: egui::Rect, bg: Option<&PageBackground>) {
    let p = ui.painter();
    match bg {
        Some(PageBackground::Solid {
            color,
            transparency,
        }) => {
            p.rect_filled(
                rect,
                0.0,
                blend_white(crate::render::color(color.rgb), *transparency),
            );
        }
        Some(PageBackground::Gradient {
            fore,
            back,
            angle_deg,
        }) => {
            let mut mesh = egui::Mesh::default();
            let (f, b) = (color(fore.rgb), color(back.rgb));
            for corner in [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ] {
                let t = gradient_t(rect, *angle_deg, corner);
                let mix =
                    |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
                mesh.vertices.push(Vertex {
                    pos: corner,
                    uv: egui::epaint::WHITE_UV,
                    color: Color32::from_rgb(
                        mix(f.r(), b.r()),
                        mix(f.g(), b.g()),
                        mix(f.b(), b.b()),
                    ),
                });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            p.add(egui::Shape::mesh(mesh));
        }
        // A picture, texture or pattern: a plain grey cell (the page shows the real thing).
        Some(_) => {
            p.rect_filled(rect, 0.0, Color32::from_gray(200));
        }
        None => {
            p.rect_filled(rect, 0.0, Color32::WHITE);
        }
    }
}

/// One clickable swatch with an accessible name.
fn swatch(ui: &mut egui::Ui, label: &str, bg: &PageBackground, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    paint_swatch(ui, rect, Some(bg));
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                ACCENT_COLOR
            } else {
                Color32::GRAY
            },
        ),
        egui::StrokeKind::Inside,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, label));
    resp.on_hover_text(label)
}

/// What the menu chose.
enum Pick {
    Set(Option<PageBackground>),
    More,
}

impl App {
    /// The page's own background (not the one it inherits); the master's while editing masters.
    fn own_background(&self) -> Option<PageBackground> {
        self.editor
            .as_ref()?
            .doc()
            .background_of(self.page)
            .cloned()
    }

    fn scheme_colors(&self) -> [Rgb; 8] {
        self.editor
            .as_ref()
            .map_or(kernpage_core::DEFAULT_SCHEME, |e| e.doc().scheme())
    }

    /// Set (or remove) the background of the page shown, or of the master page being edited, as
    /// one undo step.
    pub(crate) fn apply_background(&mut self, background: Option<PageBackground>) {
        if self.editor.is_none() {
            return;
        }
        self.commit_edit();
        self.exec(Command::SetPageBackground {
            page: self.page,
            background,
        });
    }

    pub fn open_background_dialog(&mut self) {
        if self.editor.is_none() {
            return;
        }
        let scheme = self.scheme_colors();
        self.background_dialog = Some(BackgroundDialog::new(
            self.own_background().as_ref(),
            &scheme,
        ));
    }

    /// Page Design > Apply Image: a split button, enabled while exactly one picture is selected.
    /// The button stretches the picture over the page; its menu also offers tiling it.
    pub(crate) fn apply_image_button(&mut self, ui: &mut egui::Ui) {
        let has = self.selected_picture().is_some();
        let (main, arrow) = crate::widgets::large_split(
            ui,
            Btn::large(Icon::Background, "Apply\nImage")
                .enabled(has)
                .tip("Use the selected picture as the page background"),
        );
        let mut tiled: Option<bool> = None;
        if main.clicked() && has && !arrow.clicked() {
            tiled = Some(false);
        }
        Popup::menu(&arrow).show(|ui| {
            ui.set_min_width(120.0);
            if ui.button("Fill Page").clicked() {
                tiled = Some(false);
                ui.close();
            }
            if ui.button("Tile Page").clicked() {
                tiled = Some(true);
                ui.close();
            }
        });
        if let Some(t) = tiled.filter(|_| has) {
            self.apply_image(t);
        }
    }

    /// The Background drop-down of the Page Design tab.
    pub(crate) fn background_menu(&mut self, ui: &mut egui::Ui) {
        let has = self.editor.is_some();
        let resp = Btn::large(Icon::Palette, "Background")
            .tip("Background")
            .dropdown()
            .enabled(has)
            .show(ui);
        self.open_for_debug(ui, &resp, "background");
        if !has {
            return;
        }
        let current = self.own_background();
        let scheme = self.scheme_colors();
        let mut pick: Option<Pick> = None;
        Popup::menu(&resp).show(|ui| {
            ui.set_min_width(190.0);
            if ui
                .add(egui::Button::new("No Background").selected(current.is_none()))
                .clicked()
            {
                pick = Some(Pick::Set(None));
                ui.close();
            }
            ui.separator();
            ui.label("Solid colour");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (i, name) in SCHEME_NAMES.iter().enumerate() {
                    let bg = solid_swatch(i, &scheme);
                    if swatch(
                        ui,
                        &format!("Solid colour: {name}"),
                        &bg,
                        current.as_ref() == Some(&bg),
                    )
                    .clicked()
                    {
                        pick = Some(Pick::Set(Some(bg)));
                        ui.close();
                    }
                }
            });
            ui.add_space(4.0);
            ui.label("Gradient");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (i, name) in SCHEME_NAMES.iter().enumerate().skip(1) {
                    let bg = gradient_swatch(i, &scheme);
                    if swatch(
                        ui,
                        &format!("Gradient: {name}"),
                        &bg,
                        current.as_ref() == Some(&bg),
                    )
                    .clicked()
                    {
                        pick = Some(Pick::Set(Some(bg)));
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button("More Backgrounds...").clicked() {
                pick = Some(Pick::More);
                ui.close();
            }
        });
        match pick {
            Some(Pick::Set(bg)) => self.apply_background(bg),
            Some(Pick::More) => self.open_background_dialog(),
            None => {}
        }
    }

    pub(crate) fn background_dialog_ui(&mut self, ctx: &egui::Context) {
        let scheme = self.scheme_colors();
        let page_w_in = self.page_size().0 as f32 / 914_400.0;
        let Some(d) = &mut self.background_dialog else {
            return;
        };
        let (mut ok, mut cancel, mut choose) = (false, false, false);
        egui::Modal::new(egui::Id::new("background_dialog")).show(ctx, |ui| {
            ui.heading("Page Background");
            ui.separator();
            ui.set_width(360.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(235.0);
                    ui.radio_value(&mut d.kind, Kind::None, "None");
                    ui.radio_value(&mut d.kind, Kind::Solid, "Solid colour");
                    if d.kind == Kind::Solid {
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.add_sized([86.0, 20.0], egui::Label::new("Colour:"));
                            color_button(ui, "background_color", &mut d.color, &scheme);
                        });
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.add_sized([86.0, 20.0], egui::Label::new("Transparency:"));
                            let bad = d.transparency_error().is_some();
                            ui.add(
                                egui::TextEdit::singleline(&mut d.transparency)
                                    .desired_width(40.0)
                                    .text_color(if bad {
                                        Color32::from_rgb(0xC0, 0x30, 0x30)
                                    } else {
                                        crate::theme::text()
                                    }),
                            );
                            ui.label("%");
                        });
                        crate::page_dialog::error_line(ui, d.transparency_error().as_deref());
                    }
                    ui.radio_value(&mut d.kind, Kind::Gradient, "Gradient");
                    if d.kind == Kind::Gradient {
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.add_sized([86.0, 20.0], egui::Label::new("Colour 1:"));
                            color_button(ui, "background_fore", &mut d.fore, &scheme);
                        });
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.add_sized([86.0, 20.0], egui::Label::new("Colour 2:"));
                            color_button(ui, "background_back", &mut d.back, &scheme);
                        });
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.add_sized([86.0, 20.0], egui::Label::new("Direction:"));
                            let across = d.angle_deg == -90.0;
                            if ui.radio(!across, "Top to bottom").clicked() {
                                d.angle_deg = 0.0;
                            }
                            if ui.radio(across, "Left to right").clicked() {
                                d.angle_deg = -90.0;
                            }
                        });
                    }
                    for (kind, label) in [(Kind::Picture, "Picture"), (Kind::Tiled, "Tiled picture")] {
                        ui.radio_value(&mut d.kind, kind, label);
                        if d.kind == kind {
                            ui.horizontal(|ui| {
                                ui.add_space(18.0);
                                if ui.button("Choose Picture...").clicked() {
                                    choose = true;
                                }
                                let shown = match &d.picture {
                                    Some(p) if p.name.is_empty() => "Current picture",
                                    Some(p) => p.name.as_str(),
                                    None => "No picture chosen",
                                };
                                ui.add(egui::Label::new(shown).truncate());
                            });
                            crate::page_dialog::error_line(ui, d.picture_error().as_deref());
                        }
                    }
                    if d.kept.is_some() {
                        ui.radio_value(&mut d.kind, Kind::Kept, "Pattern or picture from the file");
                    }
                });
                // A small page showing the result.
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(96.0, 124.0), egui::Sense::hover());
                paint_preview(ui, &mut self.pics, rect, d.preview().as_ref(), page_w_in);
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, Color32::GRAY),
                    egui::StrokeKind::Inside,
                );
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
        if choose {
            if let Some(p) = self.pick_background_picture() {
                if let Some(d) = &mut self.background_dialog {
                    d.picture = Some(p);
                }
            }
        }
        if ok {
            // Invalid input keeps the dialog open; the message is already shown.
            if let Some(bg) = self
                .background_dialog
                .as_ref()
                .and_then(|d| d.validate().ok())
            {
                self.background_dialog = None;
                self.apply_background(bg);
            }
        } else if cancel {
            self.background_dialog = None;
        }
    }
}

/// A colour button: the colour and its hex value; its menu offers the scheme colours and the
/// palette.
fn color_button(ui: &mut egui::Ui, id: &str, value: &mut BgColor, scheme: &[Rgb; 8]) {
    let Rgb(r, g, b) = value.rgb;
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::proportional(13.0);
    job.append(
        "\u{25A0} ",
        0.0,
        egui::TextFormat::simple(font.clone(), Color32::from_rgb(r, g, b)),
    );
    job.append(
        &format!("#{r:02X}{g:02X}{b:02X}"),
        0.0,
        egui::TextFormat::simple(font, crate::theme::text()),
    );
    let resp = ui.add(egui::Button::new(job));
    Popup::menu(&resp).show(|ui| {
        ui.label("Colour scheme");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (i, name) in SCHEME_NAMES.iter().enumerate() {
                let bg = solid_swatch(i, scheme);
                if swatch(
                    ui,
                    &format!("Scheme colour: {name}"),
                    &bg,
                    value.scheme == Some(i as u8),
                )
                .clicked()
                {
                    *value = BgColor::scheme(i as u8, scheme[i]);
                    ui.close();
                }
            }
        });
        ui.add_space(4.0);
        ui.label("Colours");
        egui::Grid::new(format!("{id}_swatches"))
            .spacing([3.0, 3.0])
            .show(ui, |ui| {
                for (i, c) in crate::widgets::palette().into_iter().enumerate() {
                    let (rect, r) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rect, 2.0, Color32::from_rgb(c[0], c[1], c[2]));
                    ui.painter().rect_stroke(
                        rect,
                        2.0,
                        Stroke::new(
                            if value.scheme.is_none() && value.rgb == Rgb(c[0], c[1], c[2]) {
                                2.0
                            } else {
                                1.0
                            },
                            ACCENT_COLOR.gamma_multiply(0.6),
                        ),
                        egui::StrokeKind::Inside,
                    );
                    if r.on_hover_text(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
                        .clicked()
                    {
                        *value = BgColor::rgb(Rgb(c[0], c[1], c[2]));
                        ui.close();
                    }
                    if i % 8 == 7 {
                        ui.end_row();
                    }
                }
            });
    });
}

/// Test-only record of the pictures the dialog's preview drew (`true` = tiled).
#[cfg(test)]
pub mod preview_probe {
    use std::cell::RefCell;

    thread_local! {
        static DRAWN: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    }

    pub fn clear() {
        DRAWN.with(|d| d.borrow_mut().clear());
    }

    pub fn drawn() -> Vec<bool> {
        DRAWN.with(|d| d.borrow().clone())
    }

    pub(super) fn drawn_picture(tiled: bool) {
        DRAWN.with(|d| d.borrow_mut().push(tiled));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernpage_core::DEFAULT_SCHEME;

    fn dialog(current: Option<&PageBackground>) -> BackgroundDialog {
        BackgroundDialog::new(current, &DEFAULT_SCHEME)
    }

    #[test]
    fn a_new_dialog_makes_no_background_until_a_kind_is_chosen() {
        let d = dialog(None);
        assert_eq!(d.kind, Kind::None);
        assert_eq!(d.validate().unwrap(), None);
    }

    #[test]
    fn it_shows_the_existing_background_and_gives_it_back() {
        let solid = PageBackground::Solid {
            color: BgColor::scheme(2, Rgb(192, 80, 77)),
            transparency: 0.5,
        };
        assert_eq!(dialog(Some(&solid)).validate().unwrap(), Some(solid));
        let grad = PageBackground::Gradient {
            fore: BgColor::rgb(Rgb(255, 0, 0)),
            back: BgColor::rgb(Rgb(0, 0, 255)),
            angle_deg: -90.0,
        };
        assert_eq!(dialog(Some(&grad)).validate().unwrap(), Some(grad));
        // A pattern of the file is kept, and replaced when another kind is chosen.
        let pic = PageBackground::Pattern {
            fore: BgColor::rgb(Rgb::BLACK),
            back: BgColor::rgb(Rgb::WHITE),
            data: std::sync::Arc::new(vec![1, 2, 3]),
        };
        let mut d = dialog(Some(&pic));
        assert_eq!((d.kind, d.validate().unwrap()), (Kind::Kept, Some(pic)));
        d.kind = Kind::Solid;
        assert!(matches!(
            d.validate().unwrap(),
            Some(PageBackground::Solid { .. })
        ));
    }

    #[test]
    fn the_transparency_is_checked() {
        let mut d = dialog(None);
        d.kind = Kind::Solid;
        d.transparency = "101".into();
        assert!(d.validate().is_err() && d.transparency_error().is_some());
        d.transparency = "x".into();
        assert!(d.validate().is_err());
        d.transparency = " 25 ".into();
        assert_eq!(
            d.validate().unwrap(),
            Some(PageBackground::Solid {
                color: d.color,
                transparency: 0.25
            })
        );
        // The box only matters for a solid colour.
        d.kind = Kind::Gradient;
        assert!(d.validate().is_ok() && d.transparency_error().is_none());
    }

    #[test]
    fn the_swatches_are_scheme_colours_and_accents_fading_to_white() {
        assert_eq!(
            solid_swatch(3, &DEFAULT_SCHEME),
            PageBackground::solid(BgColor::scheme(3, DEFAULT_SCHEME[3]))
        );
        assert_eq!(
            gradient_swatch(1, &DEFAULT_SCHEME),
            PageBackground::Gradient {
                fore: BgColor::scheme(1, DEFAULT_SCHEME[1]),
                back: BgColor::rgb(Rgb::WHITE),
                angle_deg: 0.0
            }
        );
    }

    #[test]
    fn a_picture_needs_choosing_and_gives_a_stretched_or_tiled_background() {
        let mut d = dialog(None);
        d.kind = Kind::Picture;
        assert!(d.validate().is_err() && d.picture_error().is_some());
        let data = std::sync::Arc::new(vec![1, 2, 3]);
        d.picture = Some(ChosenPicture {
            data: data.clone(),
            format: PictureFormat::Png,
            name: "a.png".into(),
        });
        assert!(d.picture_error().is_none());
        assert_eq!(
            d.validate().unwrap(),
            Some(PageBackground::Picture { data: data.clone(), format: PictureFormat::Png })
        );
        d.kind = Kind::Tiled;
        assert_eq!(
            d.validate().unwrap(),
            Some(PageBackground::Tiled { data, format: PictureFormat::Png })
        );
        // Another kind needs no picture.
        d.kind = Kind::None;
        assert!(d.picture_error().is_none() && d.validate().unwrap().is_none());
    }

    #[test]
    fn an_existing_picture_background_opens_as_that_choice_and_a_pattern_is_kept() {
        let data = std::sync::Arc::new(vec![1, 2, 3]);
        for (bg, kind) in [
            (PageBackground::Picture { data: data.clone(), format: PictureFormat::Jpeg }, Kind::Picture),
            (PageBackground::Tiled { data: data.clone(), format: PictureFormat::Png }, Kind::Tiled),
        ] {
            let d = dialog(Some(&bg));
            assert_eq!(d.kind, kind);
            assert_eq!(d.validate().unwrap(), Some(bg));
        }
        // A picture the editor cannot write, and a pattern, are kept as they are.
        for bg in [
            PageBackground::Picture { data: data.clone(), format: PictureFormat::Wmf },
            PageBackground::Pattern { fore: BgColor::rgb(Rgb::BLACK), back: BgColor::rgb(Rgb::WHITE), data },
        ] {
            let d = dialog(Some(&bg));
            assert_eq!((d.kind, d.validate().unwrap()), (Kind::Kept, Some(bg)));
        }
    }
}
