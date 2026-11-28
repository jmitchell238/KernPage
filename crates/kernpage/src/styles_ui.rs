//! Named text styles in the editor: the Styles gallery on the Home tab, the Style dialog (new
//! and modify, and a short one for a style made from the selection) and the Manage Styles
//! dialog. The model and commands are in `kernpage_core::styles` and `Command::AddStyle` and
//! friends; applying a style goes through `Command::ApplyStyle` like every other edit.

use crate::app::App;
use crate::filedialog::{Filter, OpenRequest};
use crate::icons::Icon;
use crate::widgets::{Btn, ACCENT_COLOR};
use eframe::egui::{self, Color32, Key, Popup, RichText, Stroke, Ui};
use kernpage_core::styles::{self, Resolved, Style, StyleId, NORMAL};
use kernpage_core::{Align, Command, LineSpacing, Rgb, ShapeId};

/// What the Style dialog is for.
#[derive(Clone, Debug)]
pub enum StyleDialogKind {
    /// A new style, prefilled from the current paragraph's style.
    New,
    /// Change the style `draft.id`.
    Modify,
    /// A new style with the formatting of the selected text: only its name is asked for.
    FromSelection {
        page: usize,
        id: ShapeId,
        cell: Option<usize>,
        range: std::ops::Range<usize>,
        /// The formatting the selection has (shown, and what the style will be).
        sample: Resolved,
    },
}

/// The Style dialog's state. `draft` holds what the user set; a property the user did not touch
/// is `None` in it and follows the base style.
#[derive(Clone, Debug)]
pub struct StyleDialog {
    pub kind: StyleDialogKind,
    pub draft: Style,
    pub fresh: bool,
}

/// The sheet with the draft in it (a new style is added with its temporary id).
fn with_draft(styles: &[Style], draft: &Style) -> Vec<Style> {
    let mut v = styles.to_vec();
    match v.iter_mut().find(|s| s.id == draft.id) {
        Some(slot) => *slot = draft.clone(),
        None => v.push(draft.clone()),
    }
    v
}

impl StyleDialog {
    /// What the draft looks like once it follows its base.
    pub fn resolved(&self, styles: &[Style]) -> Resolved {
        match &self.kind {
            StyleDialogKind::FromSelection { sample, .. } => sample.clone(),
            _ => styles::resolve(&with_draft(styles, &self.draft), self.draft.id),
        }
    }

    /// The command OK runs, or what is wrong with the input.
    pub fn command(&self, styles: &[Style]) -> Result<Command, String> {
        let except = matches!(self.kind, StyleDialogKind::Modify).then_some(self.draft.id);
        let name = styles::check_name(styles, &self.draft.name, except).map_err(|e| e.to_string())?;
        if let StyleDialogKind::FromSelection { page, id, cell, range, .. } = &self.kind {
            return Ok(Command::AddStyleFromSelection {
                page: *page,
                id: *id,
                cell: *cell,
                range: range.clone(),
                name,
            });
        }
        if styles::base_would_loop(styles, self.draft.id, self.draft.base) {
            return Err(styles::StyleError::BaseLoop.to_string());
        }
        // Keep only what differs from the base as the style's own.
        let want = self.resolved(styles);
        let mut style = self.draft.clone();
        style.name = name;
        let base = style.base.map(|b| styles::resolve(styles, b));
        style.set_formatting(base.as_ref(), &want);
        Ok(match self.kind {
            StyleDialogKind::Modify => Command::ModifyStyle { style },
            _ => Command::AddStyle { style },
        })
    }
}

/// Copy what changed between `before` and `after` into the draft as the style's own values.
fn record_changes(d: &mut Style, before: &Resolved, after: &Resolved) {
    if before.font != after.font {
        d.font = Some(after.font.clone());
    }
    if before.size_pt != after.size_pt {
        d.size_pt = Some(after.size_pt);
    }
    if before.bold != after.bold {
        d.bold = Some(after.bold);
    }
    if before.italic != after.italic {
        d.italic = Some(after.italic);
    }
    if before.underline != after.underline {
        d.underline = Some(after.underline);
    }
    if before.color != after.color {
        d.color = Some(after.color);
    }
    if before.align != after.align {
        d.align = Some(after.align);
    }
    if before.spacing.space_before_pt != after.spacing.space_before_pt {
        d.before_pt = Some(after.spacing.space_before_pt);
    }
    if before.spacing.space_after_pt != after.spacing.space_after_pt {
        d.after_pt = Some(after.spacing.space_after_pt);
    }
    if before.spacing.line != after.spacing.line {
        d.line = Some(after.spacing.line);
    }
    if before.indents.left_pt != after.indents.left_pt {
        d.left_pt = Some(after.indents.left_pt);
    }
    if before.indents.first_line_pt != after.indents.first_line_pt {
        d.first_line_pt = Some(after.indents.first_line_pt);
    }
    if before.indents.right_pt != after.indents.right_pt {
        d.right_pt = Some(after.indents.right_pt);
    }
}

/// The Manage Styles dialog's state.
#[derive(Clone, Debug)]
pub struct ManageDialog {
    pub selected: StyleId,
    /// The new name while the Rename row is open.
    pub rename: Option<String>,
    pub error: String,
}

const ERROR_RED: Color32 = Color32::from_rgb(0xC0, 0x30, 0x30);
/// A style name is drawn at roughly its own size (1.2 px per point), kept within this range
/// (px) so the smallest stay readable and the biggest fit a tile.
const GALLERY_MIN_PX: f32 = 9.0;
const GALLERY_MAX_PX: f32 = 26.0;

/// The size a style's name is drawn at in the gallery and the Manage Styles list.
pub(crate) fn name_px(size_pt: f32) -> f32 {
    (size_pt * 1.2).clamp(GALLERY_MIN_PX, GALLERY_MAX_PX)
}
/// The gallery's height limit; longer lists scroll.
const GALLERY_MAX_H: f32 = 700.0;
/// One style tile in the gallery (points).
const TILE_W: f32 = 250.0;
const TILE_H: f32 = 46.0;

/// One physical pixel's worth of rectangle on each of the chosen sides of `rect`, so the
/// border is one crisp pixel wide wherever the tile sits on screen.
fn crisp_border(p: &egui::Painter, rect: egui::Rect, col: Color32, top: bool, width_px: f32) {
    let ppp = p.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let w = width_px / ppp;
    let (l, r, t, b) = (snap(rect.left()), snap(rect.right()), snap(rect.top()), snap(rect.bottom()));
    let mut bars = vec![
        egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(l + w, b)),
        egui::Rect::from_min_max(egui::pos2(r - w, t), egui::pos2(r, b)),
        egui::Rect::from_min_max(egui::pos2(l, b - w), egui::pos2(r, b)),
    ];
    if top {
        bars.push(egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, t + w)));
    }
    for bar in bars {
        p.rect_filled(bar, 0.0, col);
    }
}

impl App {
    /// The style of the paragraph(s) the selection touches; `None` where they differ.
    pub fn selection_style(&self, ctx: &egui::Context) -> Option<StyleId> {
        let info = self.format_info(ctx)?;
        let paragraphs = self.formatted_paragraphs()?;
        styles::selection_style(&paragraphs, info.range)
    }

    /// Put the paragraphs the selection touches in `style`.
    pub fn apply_style(&mut self, ctx: &egui::Context, style: StyleId) {
        let Some(info) = self.format_info(ctx) else { return };
        let Some((page, id, cell)) = self.format_target() else { return };
        self.sync_edit();
        self.exec(Command::ApplyStyle { page, id, cell, range: info.range, style });
        self.refocus_edit();
    }

    fn doc_styles(&self) -> Vec<Style> {
        self.editor.as_ref().map(|e| e.doc().styles.clone()).unwrap_or_default()
    }

    /// Open the Style dialog. `Modify` edits `style`; `New` starts from `style`'s formatting
    /// (Normal when `None`); `FromSelection` asks for a name only.
    pub fn open_style_dialog(&mut self, ctx: &egui::Context, kind: StyleDialogKind, style: Option<StyleId>) {
        let styles = self.doc_styles();
        if styles.is_empty() {
            return;
        }
        let fresh_id = styles::next_style_id(&styles);
        let (kind, draft) = match kind {
            StyleDialogKind::Modify => {
                let Some(s) = style.and_then(|id| styles::find(&styles, id)) else { return };
                (StyleDialogKind::Modify, s.clone())
            }
            StyleDialogKind::New => {
                // Based on the style the selection is in, changing nothing yet.
                let base = style.filter(|b| styles::find(&styles, *b).is_some()).unwrap_or(NORMAL);
                let mut s = Style::new(fresh_id, "", Some(base));
                s.next = fresh_id;
                (StyleDialogKind::New, s)
            }
            StyleDialogKind::FromSelection { .. } => {
                let Some(info) = self.format_info(ctx) else { return };
                let Some((page, id, cell)) = self.format_target() else { return };
                let Some(paragraphs) = self.formatted_paragraphs() else { return };
                let Some(at) = styles::first_touched(&paragraphs, &info.range) else { return };
                let sample = Resolved::of_paragraph(&paragraphs[at]);
                let mut s = Style::new(fresh_id, "", None);
                s.next = fresh_id;
                (StyleDialogKind::FromSelection { page, id, cell, range: info.range, sample }, s)
            }
        };
        self.style_dialog = Some(StyleDialog { kind, draft, fresh: true });
    }

    /// Open the Manage Styles dialog on the selection's style.
    pub fn open_manage_dialog(&mut self, ctx: &egui::Context) {
        if self.editor.is_none() {
            return;
        }
        let selected = self.selection_style(ctx).unwrap_or(NORMAL);
        self.manage_dialog = Some(ManageDialog { selected, rename: None, error: String::new() });
    }

    // ---- the Home > Styles gallery ----------------------------------------------------------

    /// Make `style` match the formatting of the selected text (Update Style to Match Selection).
    fn update_style_to_selection(&mut self, ctx: &egui::Context, style: StyleId) {
        let Some(info) = self.format_info(ctx) else { return };
        let Some(paragraphs) = self.formatted_paragraphs() else { return };
        let Some(at) = styles::first_touched(&paragraphs, &info.range) else { return };
        let all = self.doc_styles();
        let Some(mut st) = styles::find(&all, style).cloned() else { return };
        let want = Resolved::of_paragraph(&paragraphs[at]);
        let base = st.base.map(|b| styles::resolve(&all, b));
        st.set_formatting(base.as_ref(), &want);
        st.list = match &base {
            Some(b) if b.list == want.list => None,
            _ => want.list.clone(),
        };
        self.sync_edit();
        self.exec(Command::ModifyStyle { style: st });
        self.refocus_edit();
    }

    /// Add a copy of `style` under a new name ("Heading 1 Copy", "Heading 1 Copy 2", ...).
    fn duplicate_style(&mut self, style: StyleId) {
        let all = self.doc_styles();
        let Some(orig) = styles::find(&all, style) else { return };
        let mut copy = orig.clone();
        copy.id = 0;
        copy.next = if orig.next == orig.id { 0 } else { orig.next };
        let stem: String = orig.name.chars().take(styles::MAX_NAME_CHARS - 8).collect();
        let mut n = 1;
        loop {
            let name = if n == 1 { format!("{stem} Copy") } else { format!("{stem} Copy {n}") };
            if styles::check_name(&all, &name, None).is_ok() {
                copy.name = name;
                break;
            }
            n += 1;
        }
        self.exec(Command::AddStyle { style: copy });
    }

    /// Ask for a `.pub` or `.kern` file and bring its styles into the publication.
    pub fn import_styles(&mut self) {
        if self.editor.is_none() {
            return;
        }
        let picked = self.dialogs.pick_open(&OpenRequest {
            title: "Import Styles".to_owned(),
            filters: vec![
                Filter::new("KernPage and Publisher files (*.kern;*.pub)", &["kern", "pub"]),
                Filter::new("All files", &["*"]),
            ],
        });
        let Some(path) = picked else { return };
        let shown = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        match crate::app::load_document(&path) {
            Ok(doc) => {
                self.exec(Command::ImportStyles { styles: doc.styles });
            }
            Err(e) => self.error = Some(format!("KernPage cannot read the styles in \"{shown}\".\n\n{e}")),
        }
    }

    // ---- the Home > Styles gallery ----------------------------------------------------------

    /// Home > Styles: a drop-down list of the styles in two sections ("Styles in use" and
    /// "Other styles"), each a tile with its name drawn in its own font and size, the selected
    /// paragraph's style outlined. A right-click on a tile opens that style's commands; the
    /// bottom has Import Styles and New Style.
    pub(crate) fn styles_gallery(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let has_text = self.format_info(&ctx).is_some() || self.edit.is_some();
        let styles = self.doc_styles();
        let in_use = self.editor.as_ref().map(|e| styles::styles_in_use(e.doc())).unwrap_or_default();
        let current = if has_text { self.selection_style(&ctx) } else { None };
        let r = Btn::large(Icon::Styles, "Styles")
            .tip("Styles: apply a named text style")
            .dropdown()
            .enabled(has_text)
            .show(ui);
        let dbg_tile = self.debug_menu.as_deref() == Some("styles-tile");
        self.open_for_debug(ui, &r, if dbg_tile { "styles-tile" } else { "styles" });
        enum Act {
            Apply(StyleId),
            Update(StyleId),
            Modify(StyleId),
            Rename(StyleId),
            Delete(StyleId),
            Duplicate(StyleId),
            Manage(StyleId),
            FromSelection,
            Import,
            New,
        }
        let mut act = None;
        let fonts = &self.fonts;
        Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_min_width(TILE_W + 14.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let ordered = styles::display_order(&styles);
            let sections: [(&str, Vec<&Style>); 2] = [
                ("Styles in use", ordered.iter().copied().filter(|s| in_use.contains(&s.id)).collect()),
                ("Other styles", ordered.iter().copied().filter(|s| !in_use.contains(&s.id)).collect()),
            ];
            egui::ScrollArea::vertical()
                .max_height(GALLERY_MAX_H)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    let ppp = ui.ctx().pixels_per_point();
                    let tile_h = (TILE_H * ppp).round() / ppp;
                    for (title, list) in &sections {
                        if list.is_empty() {
                            continue;
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new(*title).strong());
                        ui.add_space(4.0);
                        for (i, st) in list.iter().enumerate() {
                            let res = styles::resolve(&styles, st.id);
                            let (rect, tile) = ui.allocate_exact_size(egui::vec2(TILE_W, tile_h), egui::Sense::click());
                            let is_current = current == Some(st.id);
                            tile.widget_info(|| {
                                egui::WidgetInfo::selected(egui::Role::Button, true, is_current, st.name.clone())
                            });
                            if ui.is_rect_visible(rect) {
                                let p = ui.painter();
                                let fill = if tile.hovered() { crate::theme::accent_tint() } else { Color32::WHITE };
                                p.rect_filled(rect, 0.0, fill);
                                crisp_border(p, rect, Color32::from_gray(0xA8), i == 0, 1.0);
                                if is_current {
                                    crisp_border(p, rect, crate::theme::accent(), true, 2.0);
                                }
                                let font = fonts.font_id(&res.font, res.bold, res.italic, name_px(res.size_pt));
                                let colour = Color32::from_rgb(res.color.0, res.color.1, res.color.2);
                                let mut fmt = egui::TextFormat::simple(font, colour);
                                if res.underline {
                                    fmt.underline = Stroke::new(1.0, colour);
                                }
                                let mut job = egui::text::LayoutJob::single_section(st.name.clone(), fmt);
                                job.wrap.max_width = TILE_W - 16.0;
                                job.wrap.max_rows = 1;
                                let galley = ui.painter().layout_job(job);
                                ui.painter().galley(rect.min + egui::vec2(8.0, 4.0), galley, colour);
                            }
                            if tile.clicked() {
                                act = Some(Act::Apply(st.id));
                                ui.close();
                            }
                            // Not `context_menu`: that one keeps a single popup open and would close
                            // the gallery it is in.
                            let open_id = tile.id.with("tile_menu");
                            let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
                            // Screenshot option `--menu styles-tile`: open the Heading 1 tile's menu.
                            let shot = dbg_tile && st.name == "Heading 1" && !open;
                            if shot && ui.data(|d| d.get_temp::<bool>(open_id.with("shot"))).is_none() {
                                ui.data_mut(|d| d.insert_temp(open_id.with("shot"), true));
                                ui.data_mut(|d| d.insert_temp(open_id.with("at"), rect.center()));
                                open = true;
                            }
                            if tile.secondary_clicked() {
                                open = true;
                                let at = tile.interact_pointer_pos().unwrap_or(rect.center());
                                ui.data_mut(|d| d.insert_temp(open_id.with("at"), at));
                            }
                            if open {
                                Popup::menu(&tile)
                                    .open_bool(&mut open)
                                    .at_position(ui.data(|d| d.get_temp(open_id.with("at"))).unwrap_or(rect.center()))
                                    .layout(egui::Layout::top_down_justified(egui::Align::Min))
                                    .show(|ui| {
                                        let mut item = |ui: &mut Ui, label: &str, on: bool, a: Act| {
                                            if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                                                act = Some(a);
                                                ui.close();
                                            }
                                        };
                                        item(ui, "Apply Style", has_text, Act::Apply(st.id));
                                        item(ui, "Update Style to Match Selection", has_text, Act::Update(st.id));
                                        item(ui, "New Style from Selection...", has_text, Act::FromSelection);
                                        item(ui, "Modify...", true, Act::Modify(st.id));
                                        item(ui, "Rename...", !st.builtin, Act::Rename(st.id));
                                        item(ui, "Duplicate", true, Act::Duplicate(st.id));
                                        item(ui, "Delete", st.id != NORMAL, Act::Delete(st.id));
                                        ui.separator();
                                        item(ui, "Manage Styles...", true, Act::Manage(st.id));
                                    });
                            }
                            ui.data_mut(|d| d.insert_temp(open_id, open));
                        }
                    }
                });
            ui.add_space(4.0);
            ui.separator();
            if ui.button("Import Styles...").clicked() {
                act = Some(Act::Import);
                ui.close();
            }
            if ui.button("New Style...").clicked() {
                act = Some(Act::New);
                ui.close();
            }
        });
        let Some(a) = act else { return };
        Popup::close_id(&ctx, Popup::default_response_id(&r));
        match a {
            Act::Apply(id) => self.apply_style(&ctx, id),
            Act::Update(id) => self.update_style_to_selection(&ctx, id),
            Act::Modify(id) => self.open_style_dialog(&ctx, StyleDialogKind::Modify, Some(id)),
            Act::Rename(id) => {
                self.open_manage_dialog(&ctx);
                let name = styles::find(&styles, id).map(|s| s.name.clone());
                if let Some(m) = self.manage_dialog.as_mut() {
                    m.selected = id;
                    m.rename = name;
                }
            }
            Act::Delete(id) => {
                self.exec(Command::DeleteStyle { style: id });
            }
            Act::Duplicate(id) => self.duplicate_style(id),
            Act::Manage(id) => {
                self.open_manage_dialog(&ctx);
                if let Some(m) = self.manage_dialog.as_mut() {
                    m.selected = id;
                }
            }
            Act::FromSelection => {
                let sample = Resolved::defaults();
                let kind = StyleDialogKind::FromSelection { page: 0, id: 0, cell: None, range: 0..0, sample };
                self.open_style_dialog(&ctx, kind, None);
            }
            Act::Import => self.import_styles(),
            Act::New => self.open_style_dialog(&ctx, StyleDialogKind::New, current),
        }
    }

    // ---- the Style dialog -------------------------------------------------------------------

    pub(crate) fn style_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.style_dialog else { return };
        let styles: Vec<Style> = self.editor.as_ref().map(|e| e.doc().styles.clone()).unwrap_or_default();
        let (mut ok, mut cancel) = (false, false);
        let error = d.command(&styles).err();
        let short = matches!(d.kind, StyleDialogKind::FromSelection { .. });
        let title = match d.kind {
            StyleDialogKind::New => "New Style",
            StyleDialogKind::Modify => "Modify Style",
            StyleDialogKind::FromSelection { .. } => "New Style from Selection",
        };
        let builtin = styles::find(&styles, d.draft.id).is_some_and(|s| s.builtin);
        let fresh = std::mem::take(&mut d.fresh);
        let before = d.resolved(&styles);
        let mut want = before.clone();
        let fonts = &self.fonts;
        let families = &self.fonts.families;
        egui::Modal::new(egui::Id::unique("style_dialog")).show(ctx, |ui| {
            ui.set_width(470.0);
            ui.heading(title);
            ui.separator();
            egui::Grid::new("style_dialog_grid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Name:");
                let name_edit = egui::TextEdit::singleline(&mut d.draft.name).desired_width(250.0);
                let r = ui.add_enabled(!builtin, name_edit);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Style name"));
                if fresh {
                    r.request_focus();
                }
                ui.end_row();
                if short {
                    return;
                }
                ui.label("Based on:");
                let none = "(no style)";
                let shown =
                    d.draft.base.and_then(|b| styles::find(&styles, b)).map_or(none.to_owned(), |s| s.name.clone());
                egui::ComboBox::from_id_salt("style_base").selected_text(shown).width(250.0).show_ui(ui, |ui| {
                    if d.draft.id != NORMAL && ui.selectable_label(d.draft.base.is_none(), none).clicked() {
                        d.draft.base = None;
                    }
                    for s in &styles {
                        if s.id != d.draft.id
                            && !styles::base_would_loop(&styles, d.draft.id, Some(s.id))
                            && ui.selectable_label(d.draft.base == Some(s.id), &s.name).clicked()
                        {
                            d.draft.base = Some(s.id);
                        }
                    }
                });
                ui.end_row();
                ui.label("Next paragraph style:");
                let own = "(same style)";
                let shown = styles::find(&styles, d.draft.next)
                    .filter(|s| s.id != d.draft.id)
                    .map_or(own.to_owned(), |s| s.name.clone());
                egui::ComboBox::from_id_salt("style_next").selected_text(shown).width(250.0).show_ui(ui, |ui| {
                    if ui.selectable_label(d.draft.next == d.draft.id, own).clicked() {
                        d.draft.next = d.draft.id;
                    }
                    for s in &styles {
                        if s.id != d.draft.id && ui.selectable_label(d.draft.next == s.id, &s.name).clicked() {
                            d.draft.next = s.id;
                        }
                    }
                });
                ui.end_row();
                ui.label("Font:");
                egui::ComboBox::from_id_salt("style_font").selected_text(want.font.clone()).width(250.0).show_ui(
                    ui,
                    |ui| {
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for fam in families {
                                ui.selectable_value(&mut want.font, fam.clone(), fam);
                            }
                        });
                    },
                );
                ui.end_row();
                ui.label("Size:");
                ui.horizontal(|ui| {
                    let r =
                        ui.add(egui::DragValue::new(&mut want.size_pt).range(1.0..=1638.0).speed(0.25).suffix(" pt"));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Style size"));
                    ui.checkbox(&mut want.bold, "Bold");
                    ui.checkbox(&mut want.italic, "Italic");
                    ui.checkbox(&mut want.underline, "Underline");
                });
                ui.end_row();
                ui.label("Colour:");
                let mut c = [want.color.0, want.color.1, want.color.2];
                if ui.color_edit_button_srgb(&mut c).changed() {
                    want.color = Rgb(c[0], c[1], c[2]);
                }
                ui.end_row();
                ui.label("Alignment:");
                ui.horizontal(|ui| {
                    for (a, label) in [
                        (Align::Left, "Left"),
                        (Align::Center, "Centre"),
                        (Align::Right, "Right"),
                        (Align::Justify, "Justify"),
                    ] {
                        ui.selectable_value(&mut want.align, a, label);
                    }
                });
                ui.end_row();
                ui.label("Space before / after:");
                ui.horizontal(|ui| {
                    let r = ui
                        .add(egui::DragValue::new(&mut want.spacing.space_before_pt).range(0.0..=1584.0).suffix(" pt"));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Space before"));
                    let r = ui
                        .add(egui::DragValue::new(&mut want.spacing.space_after_pt).range(0.0..=1584.0).suffix(" pt"));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Space after"));
                });
                ui.end_row();
                ui.label("Line spacing:");
                ui.horizontal(|ui| {
                    let (mut exact, mut value) = match want.spacing.line {
                        LineSpacing::Exactly(pt) => (true, pt),
                        LineSpacing::Multiple(m) => (false, m),
                        LineSpacing::Unknown(_) => (false, 1.0),
                    };
                    let was = exact;
                    ui.selectable_value(&mut exact, false, "Lines");
                    ui.selectable_value(&mut exact, true, "Exactly");
                    if was != exact {
                        value = if exact { 12.0 } else { 1.0 };
                    }
                    let r = if exact {
                        ui.add(egui::DragValue::new(&mut value).range(1.0..=1584.0).suffix(" pt"))
                    } else {
                        ui.add(egui::DragValue::new(&mut value).range(0.1..=10.0).speed(0.05))
                    };
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Line spacing"));
                    want.spacing.line = if exact { LineSpacing::Exactly(value) } else { LineSpacing::Multiple(value) };
                });
                ui.end_row();
                ui.label("Indents (left, first line, right):");
                ui.horizontal(|ui| {
                    for (v, name) in [
                        (&mut want.indents.left_pt, "Left indent"),
                        (&mut want.indents.first_line_pt, "First line indent"),
                        (&mut want.indents.right_pt, "Right indent"),
                    ] {
                        let r = ui.add(egui::DragValue::new(v).range(-1584.0..=1584.0).suffix(" pt"));
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, name));
                    }
                });
                ui.end_row();
            });
            if !short {
                record_changes(&mut d.draft, &before, &want);
            }
            ui.add_space(6.0);
            // The sample, drawn with the style's own font and size.
            let res = if short { before.clone() } else { want.clone() };
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, Color32::from_gray(0x9A)))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(60.0);
                    let layout = match res.align {
                        Align::Center => egui::Layout::top_down(egui::Align::Center),
                        Align::Right => egui::Layout::top_down(egui::Align::Max),
                        _ => egui::Layout::top_down(egui::Align::Min),
                    };
                    ui.with_layout(layout, |ui| {
                        let font = fonts.font_id(&res.font, res.bold, res.italic, res.size_pt.clamp(6.0, 28.0));
                        let mut t = RichText::new("AaBbCc The quick brown fox").font(font).color(Color32::from_rgb(
                            res.color.0,
                            res.color.1,
                            res.color.2,
                        ));
                        if res.underline {
                            t = t.underline();
                        }
                        ui.label(t);
                    });
                });
            ui.add_space(4.0);
            ui.label(RichText::new(res.describe()).size(12.0));
            ui.add_space(4.0);
            ui.label(RichText::new(error.clone().unwrap_or_default()).color(ERROR_RED).size(12.0));
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button("  Cancel  ").clicked();
                ok = ui.add(egui::Button::new("     OK     ").stroke(Stroke::new(1.5, ACCENT_COLOR))).clicked();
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
            let Some(d) = &self.style_dialog else { return };
            if let Ok(cmd) = d.command(&styles) {
                self.style_dialog = None;
                self.sync_edit();
                self.exec(cmd);
                self.refocus_edit();
            }
        } else if cancel {
            self.style_dialog = None;
        }
    }

    // ---- the Manage Styles dialog ----------------------------------------------------------

    pub(crate) fn manage_dialog_ui(&mut self, ctx: &egui::Context) {
        // The Style dialog sits on top; this one comes back when it closes.
        if self.style_dialog.is_some() {
            return;
        }
        let has_text = self.edit.is_some() || self.selected().is_some_and(|s| s.is_text_box());
        let styles: Vec<Style> = self.editor.as_ref().map(|e| e.doc().styles.clone()).unwrap_or_default();
        let Some(m) = &mut self.manage_dialog else { return };
        if styles::find(&styles, m.selected).is_none() {
            m.selected = NORMAL;
        }
        enum Act {
            New,
            FromSelection,
            Modify,
            StartRename,
            Rename(String),
            Delete,
            Close,
        }
        let mut act = None;
        let fonts = &self.fonts;
        egui::Modal::new(egui::Id::unique("manage_styles")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading("Manage Styles");
            ui.separator();
            egui::ScrollArea::vertical().max_height(240.0).id_salt("manage_list").show(ui, |ui| {
                for st in styles::display_order(&styles) {
                    let res = styles::resolve(&styles, st.id);
                    let font = fonts.font_id(&res.font, res.bold, res.italic, name_px(res.size_pt));
                    let r = ui.selectable_label(m.selected == st.id, RichText::new(&st.name).font(font));
                    if r.clicked() {
                        m.selected = st.id;
                        m.rename = None;
                        m.error.clear();
                    }
                }
            });
            ui.add_space(4.0);
            if let Some(s) = styles::find(&styles, m.selected) {
                let base = s.base.and_then(|b| styles::find(&styles, b)).map_or("no style", |b| b.name.as_str());
                ui.label(RichText::new(styles::resolve(&styles, s.id).describe()).size(12.0));
                ui.label(RichText::new(format!("Based on: {base}")).size(12.0));
            }
            ui.add_space(6.0);
            if let Some(text) = &mut m.rename {
                ui.horizontal(|ui| {
                    ui.label("New name:");
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(200.0));
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "New style name"));
                    r.request_focus();
                    if ui.button("  Rename  ").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        act = Some(Act::Rename(text.clone()));
                    }
                    if ui.button("Cancel").clicked() {
                        act = Some(Act::StartRename);
                    }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("New...").clicked() {
                        act = Some(Act::New);
                    }
                    if ui.add_enabled(has_text, egui::Button::new("New from Selection...")).clicked() {
                        act = Some(Act::FromSelection);
                    }
                    if ui.button("Modify...").clicked() {
                        act = Some(Act::Modify);
                    }
                    let custom = styles::find(&styles, m.selected).is_some_and(|s| !s.builtin);
                    if ui.add_enabled(custom, egui::Button::new("Rename...")).clicked() {
                        act = Some(Act::StartRename);
                    }
                    if ui.add_enabled(m.selected != NORMAL, egui::Button::new("Delete")).clicked() {
                        act = Some(Act::Delete);
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(RichText::new(m.error.clone()).color(ERROR_RED).size(12.0));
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
        let Some(m) = &mut self.manage_dialog else { return };
        let selected = m.selected;
        match act {
            None => {}
            Some(Act::Close) => self.manage_dialog = None,
            Some(Act::New) => self.open_style_dialog(ctx, StyleDialogKind::New, Some(selected)),
            Some(Act::FromSelection) => {
                let kind = StyleDialogKind::FromSelection {
                    page: 0,
                    id: 0,
                    cell: None,
                    range: 0..0,
                    sample: Resolved::defaults(),
                };
                self.open_style_dialog(ctx, kind, None);
            }
            Some(Act::Modify) => self.open_style_dialog(ctx, StyleDialogKind::Modify, Some(selected)),
            Some(Act::StartRename) => {
                m.error.clear();
                m.rename = match m.rename {
                    Some(_) => None,
                    None => styles::find(&styles, selected).map(|s| s.name.clone()),
                };
            }
            Some(Act::Rename(name)) => {
                let r = self.try_exec(Command::RenameStyle { style: selected, name });
                if let Some(m) = &mut self.manage_dialog {
                    match r {
                        Ok(()) => {
                            m.rename = None;
                            m.error.clear();
                        }
                        Err(e) => m.error = e,
                    }
                }
            }
            Some(Act::Delete) => {
                let r = self.try_exec(Command::DeleteStyle { style: selected });
                if let Some(m) = &mut self.manage_dialog {
                    match r {
                        Ok(()) => {
                            m.selected = NORMAL;
                            m.error.clear();
                        }
                        Err(e) => m.error = e,
                    }
                }
            }
        }
    }
}
