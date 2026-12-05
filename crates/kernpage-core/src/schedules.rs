//! The Schedules templates: five one-page layouts filled from a data file (Data tab or
//! `kernpage fill`) with the generic schedule columns (`schedule_title`, `month_label`,
//! `date_label`, `lesson_title`, `scripture`, `footnote_mark`, `legend_line`, `teacher_N`,
//! `teacher_N_header`). The poster style is sized in CSS pixels (96 per inch) so it can follow a
//! reference layout exactly.

use crate::geometry::Rect;
use crate::model::*;

const CREAM: Rgb = Rgb(0xFC, 0xEB, 0xDC);
const PLUM: Rgb = Rgb(0x7A, 0x0E, 0x4A);
const INK: Rgb = Rgb(0x1A, 0x1A, 0x1A);
const RULE: Rgb = Rgb(0x33, 0x33, 0x33);
const FOOT: Rgb = Rgb(0x6B, 0x4A, 0x3A);
const LILITA: &str = "Lilita One";
const FREDOKA: &str = "Fredoka";
const CAPRASIMO: &str = "Caprasimo";

/// The file name, tile name and builder of each Schedules template, in tile order.
pub fn schedule_templates() -> Vec<(&'static str, &'static str, fn() -> Document)> {
    vec![
        ("teacher-schedule-2.kern", "Teacher Schedule", teacher_schedule_2),
        ("teacher-schedule-1.kern", "One Teacher", teacher_schedule_1),
        ("teacher-schedule-3.kern", "Three Teachers", teacher_schedule_3),
        ("teaching-schedule-starter.kern", "Starter", teaching_schedule_starter),
        ("teacher-schedule-portrait-1.kern", "Portrait", teacher_schedule_portrait_1),
    ]
}

/// CSS pixels to EMU.
fn px(v: f64) -> i64 {
    (v * 9525.0).round() as i64
}

/// CSS pixels to points.
fn pxpt(v: f64) -> f32 {
    (v * 0.75) as f32
}

fn run(text: &str, font: &str, size_pt: f32, bold: bool, color: Rgb, caps: Caps) -> Run {
    Run {
        text: text.to_owned(),
        font: font.to_owned(),
        size_pt,
        bold,
        italic: false,
        underline: false,
        script: Script::Normal,
        caps,
        spacing: Default::default(),
        color,
        field: None,
    }
}

fn field(name: &str, font: &str, size_pt: f32, bold: bool, color: Rgb, caps: Caps) -> Run {
    let mut r = run(&crate::data::field_code(name), font, size_pt, bold, color, caps);
    r.field = Some(Field::Data(name.to_owned()));
    r
}

fn symbol(mut r: Run) -> Run {
    r.font = "Segoe UI Symbol".to_owned();
    r
}

fn para(runs: Vec<Run>, align: Align) -> Paragraph {
    Paragraph {
        runs,
        align,
        spacing: ParaSpacing { space_before_pt: 0.0, space_after_pt: 0.0, line: LineSpacing::Multiple(1.0) },
        list: None,
        indents: Default::default(),
        tabs: Vec::new(),
        drop_cap: None,
        style: Default::default(),
    }
}

fn cell(paragraphs: Vec<Paragraph>, margins_pt: [f64; 4]) -> TableCell {
    let mut c = TableCell::plain("");
    c.paragraphs = paragraphs;
    c.margins_emu = margins_pt.map(|p| (p * EMU_PER_POINT as f64) as i64);
    c
}

fn rect_shape(x: f64, y: f64, w: f64, h: f64, fill: Rgb, corner: Option<f32>) -> Shape {
    let mut s = Shape::new(Rect::new(px(x), px(y), px(w), px(h)), ShapeKind::Rectangle);
    s.fill = Some(fill);
    s.corner = corner;
    s
}

fn ellipse(x: f64, y: f64, w: f64, h: f64, fill: Rgb) -> Shape {
    let mut s = Shape::new(Rect::new(px(x), px(y), px(w), px(h)), ShapeKind::Ellipse);
    s.fill = Some(fill);
    s
}

fn text_box(x: f64, y: f64, w: f64, h: f64, paragraphs: Vec<Paragraph>, inset_top_px: f64) -> Shape {
    let mut s = Shape::text_box(Rect::new(px(x), px(y), px(w), px(h)), paragraphs);
    s.inset_emu = [0, px(inset_top_px), 0, 0];
    s
}

/// The layout numbers of one poster-style schedule (pixels, 96 per inch).
struct Poster {
    name: &'static str,
    page_w: f64,
    page_h: f64,
    margin_x: f64,
    margin_bottom: f64,
    banner_h: f64,
    teachers: usize,
    date_w: f64,
    teacher_w: f64,
    /// Text sizes in px.
    row_px: f64,
    badge_px: f64,
    pill_px: f64,
    title_pt: f32,
    title_w: f64,
    title_h: f64,
}

/// A banner made of tinted strips (a soft gradient) and a few round shapes, with a cream title
/// plate and the schedule title in Caprasimo.
fn banner(p: &Poster, shapes: &mut Vec<Shape>) {
    let strips = 10;
    let (top, bot) = ((0xC9u32, 0xB8u32, 0xE0u32), (0xF3u32, 0xD3u32, 0xE6u32));
    let h = p.banner_h / strips as f64;
    for i in 0..strips {
        let t = i as f64 / (strips - 1) as f64;
        let mix = |a: u32, b: u32| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
        // Overlap a little so no seam shows between strips.
        shapes.push(rect_shape(0.0, i as f64 * h, p.page_w, h + 1.0, Rgb(mix(top.0, bot.0), mix(top.1, bot.1), mix(top.2, bot.2)), None));
    }
    let w = p.page_w;
    let bh = p.banner_h;
    let dots = [
        (0.04, 0.12, 0.16, Rgb(0xE9, 0xD8, 0xF2)),
        (0.17, 0.52, 0.10, Rgb(0xFB, 0xDD, 0xC6)),
        (0.08, 0.70, 0.07, Rgb(0xDD, 0xC5, 0xEE)),
        (0.80, 0.06, 0.12, Rgb(0xFB, 0xDD, 0xC6)),
        (0.90, 0.40, 0.17, Rgb(0xE9, 0xD8, 0xF2)),
        (0.74, 0.62, 0.08, Rgb(0xDD, 0xC5, 0xEE)),
        (0.28, 0.05, 0.06, Rgb(0xFB, 0xE8, 0xF1)),
        (0.62, 0.78, 0.09, Rgb(0xFB, 0xE8, 0xF1)),
    ];
    for (fx, fy, fd, c) in dots {
        let d = bh * fd * 2.2;
        shapes.push(ellipse(w * fx, bh * fy, d, d, c));
    }
    let cx = p.page_w / 2.0;
    let cy = p.banner_h / 2.0;
    shapes.push(rect_shape(cx - p.title_w / 2.0, cy - p.title_h / 2.0, p.title_w, p.title_h, Rgb(0xFF, 0xF4, 0xDC), Some(0.3)));
    let size = p.title_pt;
    // One line of Caprasimo: the first baseline sits at inset + ascent; centred by the inset.
    let inset = (p.title_h - size as f64 / 0.75 * 1.2) / 2.0;
    shapes.push(text_box(
        cx - p.title_w / 2.0,
        cy - p.title_h / 2.0,
        p.title_w,
        p.title_h,
        vec![para(vec![field("schedule_title", CAPRASIMO, size, false, Rgb(0xE8, 0x64, 0x4F), Caps::None)], Align::Center)],
        inset,
    ));
}

fn pill(p: &Poster, shapes: &mut Vec<Shape>, label: Vec<Run>, w: f64, x: f64, y: f64) {
    let h = p.pill_px * 1.25 + 6.0;
    shapes.push(rect_shape(x, y, w, h, PLUM, Some(0.5)));
    let inset = (h - p.pill_px * 1.2) / 2.0 - 0.5;
    shapes.push(text_box(x, y, w, h, vec![para(label, Align::Center)], inset));
}

fn poster_doc(p: &Poster) -> Document {
    let mut shapes = vec![rect_shape(0.0, 0.0, p.page_w, p.page_h, CREAM, None)];
    banner(p, &mut shapes);

    let tw = p.page_w - 2.0 * p.margin_x;
    let tx = p.margin_x;
    let ty = p.banner_h;
    let (badge_w, gap_w) = (44.0, 16.0);
    let lesson_w = tw - badge_w - gap_w - p.date_w - p.teacher_w * p.teachers as f64;
    let head_h = 44.0;
    let body_h = p.page_h - p.banner_h - head_h - 20.0 - p.margin_bottom;
    let n_rows = 13.0;
    let row_h = (body_h / n_rows).min(48.0);
    let mut widths = vec![badge_w, gap_w, p.date_w, lesson_w];
    widths.extend(std::iter::repeat(p.teacher_w).take(p.teachers));
    let ncols = widths.len();

    // Header pills.
    let pill_h = p.pill_px * 1.25 + 6.0;
    let pill_y = ty + 4.0 + (40.0 - pill_h) / 2.0;
    let plain = |t: &str| vec![run(t, FREDOKA, pxpt(p.pill_px), true, Rgb::WHITE, Caps::None)];
    let chars_w = |chars: usize| 32.0 + chars.max(3) as f64 * (p.pill_px * 0.72);
    pill(p, &mut shapes, plain("DATE"), chars_w(4), tx + badge_w + gap_w, pill_y);
    pill(p, &mut shapes, plain("LESSON"), chars_w(6), tx + badge_w + gap_w + p.date_w, pill_y);
    let mut col_x = tx + badge_w + gap_w + p.date_w + lesson_w;
    for k in 1..=p.teachers {
        let name = format!("teacher_{k}_header");
        let label = vec![field(&name, FREDOKA, pxpt(p.pill_px), true, Rgb::WHITE, Caps::All)];
        // The pill spans its column, so a long class name stays on one line inside it.
        pill(p, &mut shapes, label, p.teacher_w - 24.0, col_x + 16.0, pill_y);
        col_x += p.teacher_w;
    }
    // Rule under the header.
    let mut top_rule = Shape::new(Rect::new(px(tx), px(ty + head_h), px(tw), 0), ShapeKind::Line);
    top_rule.line = Some(Stroke { color: RULE, width_emu: 19_050 });
    shapes.push(top_rule);

    // Table cells: header row (empty), one repeating row.
    let blank = || cell(vec![para(vec![run("", LILITA, pxpt(p.row_px), false, INK, Caps::None)], Align::Left)], [0.0; 4]);
    let mut cells: Vec<TableCell> = (0..ncols).map(|_| blank()).collect();
    let row_pt = pxpt(p.row_px);
    // Lilita One: the line is about 1.28 em tall; centre it in the row.
    let top_m = ((row_h * 0.75) - row_pt as f64 * 1.28) / 2.0 + 1.5;
    let lf = |name: &str| field(name, LILITA, row_pt, false, INK, Caps::All);
    let mut month = cell(
        vec![para(vec![field("month_label", LILITA, pxpt(p.badge_px), false, INK, Caps::All)], Align::Center)],
        [(badge_w * 0.75 - pxpt(p.badge_px) as f64 * 1.28) / 2.0, 0.0, 0.0, 0.0],
    );
    month.text_direction = TextDirection::Rotate270;
    let mut lesson = para(
        vec![
            lf("lesson_title"),
            run(" ", LILITA, row_pt, false, INK, Caps::None),
            symbol(field("footnote_mark", LILITA, row_pt * 0.8, false, INK, Caps::None)),
            run("\t", LILITA, row_pt, false, INK, Caps::None),
        ],
        Align::Left,
    );
    lesson.tabs = vec![TabStop { pos_pt: pxpt(lesson_w - 10.0), align: TabAlign::Right, leader: TabLeader::Dots }];
    cells.extend([
        month,
        blank(),
        cell(vec![para(vec![lf("date_label")], Align::Left)], [0.0, top_m, 0.0, 0.0]),
        cell(vec![lesson], [0.0, top_m, 0.0, 0.0]),
    ]);
    for k in 1..=p.teachers {
        cells.push(cell(vec![para(vec![lf(&format!("teacher_{k}"))], Align::Left)], [12.0, top_m, 0.0, 0.0]));
    }
    let mut table = Shape::new(
        Rect::new(px(tx), px(ty), px(tw), px(head_h + row_h)),
        ShapeKind::Table {
            rows: 2,
            cols: ncols as u32,
            col_widths_emu: widths.iter().map(|w| px(*w)).collect(),
            row_heights_emu: vec![px(head_h), px(row_h)],
            row_set_emu: Vec::new(),
            cells,
        },
    );
    table.line = Some(Stroke { color: RULE, width_emu: 0 });
    shapes.push(table);

    // Footer: the legend line, 10.5 px Fredoka, 3 px above the bottom of its 20 px strip.
    let foot_y = ty + head_h + body_h + 20.0 - 3.0 - 10.5 * 1.2;
    shapes.push(text_box(
        tx,
        foot_y,
        tw,
        10.5 * 1.3,
        vec![para(vec![symbol(field("legend_line", FREDOKA, pxpt(10.5), false, FOOT, Caps::None))], Align::Left)],
        0.0,
    ));

    let mut page = Page::blank(px(p.page_w), px(p.page_h));
    page.margins_emu = Margins::all(px(p.margin_x.min(p.margin_bottom)));
    page.shapes = shapes;
    let mut doc = Document::new(p.name, vec![page]);
    let id = doc.pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).map(|s| s.id).unwrap_or(0);
    let mut rep = crate::repeat::TableRepeat::new(id);
    rep.repeat_row = Some(1);
    rep.group_by = Some("month_label".to_owned());
    rep.group_rule = true;
    rep.group_badges = true;
    rep.badge_inset_y_emu = px(8.0);
    rep.rule_columns = (4..ncols as u32).collect();
    rep.group_fills = vec![Rgb(0xD7, 0xA3, 0xEA), Rgb(0xFB, 0xB9, 0x5E), Rgb(0xC4, 0xF0, 0x6C)];
    doc.table_repeats = vec![rep];
    doc
}

fn landscape(name: &'static str, teachers: usize, teacher_w: f64, row_px: f64) -> Poster {
    Poster {
        name,
        page_w: 1056.0,
        page_h: 816.0,
        margin_x: 33.6,
        margin_bottom: 33.6,
        banner_h: 235.2,
        teachers,
        date_w: 112.0,
        teacher_w,
        row_px,
        badge_px: 20.0,
        pill_px: 13.0,
        title_pt: 28.0,
        title_w: 800.0,
        title_h: 96.0,
    }
}

/// The poster layout, two teacher columns (the built-in Teacher Schedule).
pub fn teacher_schedule_2() -> Document {
    // Two columns of 200 and 170 px in the reference; one width is used for both here.
    poster_doc(&landscape("Teacher Schedule", 2, 185.0, 17.0))
}

pub fn teacher_schedule_1() -> Document {
    poster_doc(&landscape("Teacher Schedule 1", 1, 200.0, 17.0))
}

pub fn teacher_schedule_3() -> Document {
    // 170 px columns leave 146 px for the pill; "ADULT SUNDAY SCHOOL" is 148.8 px at 13 px, so 12 px.
    let mut p = landscape("Teacher Schedule 3", 3, 170.0, 15.0);
    p.pill_px = 12.0;
    poster_doc(&p)
}

pub fn teacher_schedule_portrait_1() -> Document {
    poster_doc(&Poster {
        name: "Teacher Schedule Portrait",
        page_w: 816.0,
        page_h: 1056.0,
        margin_x: 48.0,
        margin_bottom: 48.0,
        banner_h: 192.0,
        teachers: 1,
        date_w: 104.0,
        teacher_w: 190.0,
        row_px: 17.0,
        badge_px: 20.0,
        pill_px: 13.0,
        title_pt: 24.0,
        title_w: 680.0,
        title_h: 90.0,
    })
}

/// A plain portrait teaching schedule: title, then rows grouped by month.
pub fn teaching_schedule_starter() -> Document {
    let slate = Rgb(0x26, 0x32, 0x38);
    let grey = Rgb(0x60, 0x6B, 0x73);
    let f = "Arial";
    let inch = crate::geometry::in_to_emu;
    let mut shapes = Vec::new();
    shapes.push(text_box(
        0.6 * 96.0,
        0.55 * 96.0,
        7.3 * 96.0,
        0.6 * 96.0,
        vec![para(vec![field("schedule_title", f, 24.0, true, slate, Caps::None)], Align::Left)],
        0.0,
    ));
    let widths = [0.85, 0.95, 3.0, 1.25, 1.25];
    let total: f64 = widths.iter().sum();
    let (tx, ty, head_h, row_h) = (0.6, 1.3, 0.4, 0.46);
    let h = |t: &str| {
        cell(vec![para(vec![run(t, f, 9.0, true, grey, Caps::All)], Align::Left)], [4.0, 8.0, 2.0, 0.0])
    };
    let hf = |n: &str| {
        cell(vec![para(vec![field(n, f, 9.0, true, grey, Caps::All)], Align::Left)], [4.0, 8.0, 2.0, 0.0])
    };
    let mut cells = vec![h(""), h("Date"), h("Lesson"), hf("teacher_1_header"), hf("teacher_2_header")];
    let mut month = cell(vec![para(vec![field("month_label", f, 12.0, true, slate, Caps::None)], Align::Left)], [4.0, 6.0, 2.0, 0.0]);
    month.text_direction = TextDirection::Horizontal;
    let lesson = vec![
        para(
            vec![
                field("lesson_title", f, 11.0, true, slate, Caps::None),
                run(" ", f, 11.0, true, slate, Caps::None),
                symbol(field("footnote_mark", f, 11.0, true, slate, Caps::None)),
            ],
            Align::Left,
        ),
        para(vec![field("scripture", f, 9.0, false, grey, Caps::None)], Align::Left),
    ];
    cells.extend([
        month,
        cell(vec![para(vec![field("date_label", f, 11.0, false, slate, Caps::None)], Align::Left)], [4.0, 6.0, 2.0, 0.0]),
        cell(lesson, [4.0, 6.0, 2.0, 0.0]),
        cell(vec![para(vec![field("teacher_1", f, 11.0, false, slate, Caps::None)], Align::Left)], [4.0, 6.0, 2.0, 0.0]),
        cell(vec![para(vec![field("teacher_2", f, 11.0, false, slate, Caps::None)], Align::Left)], [4.0, 6.0, 2.0, 0.0]),
    ]);
    let mut table = Shape::new(
        Rect::new(inch(tx), inch(ty), inch(total), inch(head_h + row_h)),
        ShapeKind::Table {
            rows: 2,
            cols: 5,
            col_widths_emu: widths.iter().map(|w| inch(*w)).collect(),
            row_heights_emu: vec![inch(head_h), inch(row_h)],
            row_set_emu: Vec::new(),
            cells,
        },
    );
    table.line = Some(Stroke { color: Rgb(0xB8, 0xC0, 0xC6), width_emu: 0 });
    shapes.push(table);
    let mut head_rule = Shape::new(Rect::new(inch(tx), inch(ty + head_h), inch(total), 0), ShapeKind::Line);
    head_rule.line = Some(Stroke { color: slate, width_emu: 19_050 });
    shapes.push(head_rule);
    shapes.push(text_box(
        tx * 96.0,
        10.35 * 96.0,
        total * 96.0,
        16.0,
        vec![para(vec![symbol(field("legend_line", f, 9.0, false, grey, Caps::None))], Align::Left)],
        0.0,
    ));
    let mut page = Page::blank(inch(8.5), inch(11.0));
    page.margins_emu = Margins::all(inch(0.5));
    page.shapes = shapes;
    let mut doc = Document::new("Teaching Schedule Starter", vec![page]);
    let id = doc.pages[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table { .. })).map(|s| s.id).unwrap_or(0);
    let mut rep = crate::repeat::TableRepeat::new(id);
    rep.repeat_row = Some(1);
    rep.group_by = Some("month_label".to_owned());
    rep.group_rule = true;
    rep.group_fills = vec![Rgb(0xF1, 0xF4, 0xF6)];
    doc.table_repeats = vec![rep];
    doc
}
