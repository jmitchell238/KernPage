//! New-document starting points.

use crate::geometry::{in_to_emu, Rect};
use crate::model::*;

pub const LETTER_W_EMU: i64 = 7_772_400;
pub const LETTER_H_EMU: i64 = 10_058_400;
/// Our own accent colour (a deep blue).
pub const ACCENT: Rgb = Rgb(0x1F, 0x3A, 0x6E);

pub fn blank_portrait() -> Document {
    Document::blank("Publication1", LETTER_W_EMU, LETTER_H_EMU)
}

pub fn blank_landscape() -> Document {
    Document::blank("Publication1", LETTER_H_EMU, LETTER_W_EMU)
}

fn run(text: &str, font: &str, size: f32, bold: bool, italic: bool, color: Rgb) -> Run {
    Run {
        text: text.to_owned(),
        font: font.to_owned(),
        size_pt: size,
        bold,
        italic,
        underline: false,
        script: crate::model::Script::Normal,
        caps: crate::model::Caps::None,
        color,
        field: None,
    }
}

fn para(text: &str, font: &str, size: f32, bold: bool, italic: bool, align: Align) -> Paragraph {
    Paragraph {
        runs: vec![run(text, font, size, bold, italic, Rgb::BLACK)],
        align,
        spacing: Default::default(),
        list: None,
        indents: Default::default(),
        tabs: Vec::new(),
        style: Default::default(),
    }
}

fn heading(text: &str) -> Paragraph {
    Paragraph {
        runs: vec![run(text, "Georgia", 20.0, true, false, ACCENT)],
        align: Align::Left,
        spacing: Default::default(),
        list: None,
        indents: Default::default(),
        tabs: Vec::new(),
        style: Default::default(),
    }
}

fn body(text: &str) -> Paragraph {
    para(text, "Calibri", 14.0, false, false, Align::Left)
}

/// A two-page Letter church bulletin: a title box and an order of service on page 1,
/// announcements on page 2. Every box is ordinary editable text.
pub fn church_bulletin() -> Document {
    let inch = in_to_emu;
    let title = Shape::text_box(
        Rect::new(inch(0.75), inch(0.6), inch(7.0), inch(1.3)),
        vec![
            Paragraph {
                runs: vec![run(
                    "Your Church Name",
                    "Georgia",
                    30.0,
                    true,
                    false,
                    ACCENT,
                )],
                align: Align::Center,
                spacing: Default::default(),
                list: None,
                indents: Default::default(),
                tabs: Vec::new(),
                style: Default::default(),
            },
            para(
                "Sunday Morning Worship",
                "Georgia",
                16.0,
                false,
                true,
                Align::Center,
            ),
            para(
                "Sunday, 10:30 a.m.",
                "Calibri",
                12.0,
                false,
                false,
                Align::Center,
            ),
        ],
    );
    let mut rule = Shape::new(
        Rect::new(inch(0.75), inch(2.0), inch(7.0), 0),
        ShapeKind::Line,
    );
    rule.line = Some(Stroke {
        color: ACCENT,
        width_emu: 2 * EMU_PER_POINT,
    });
    let mut order = vec![heading("Order of Service")];
    order.extend(
        [
            "Welcome and Announcements",
            "Opening Hymn",
            "Prayer",
            "Scripture Reading",
            "Offering",
            "Message",
            "Closing Hymn",
            "Benediction",
        ]
        .map(body),
    );
    let order_box = Shape::text_box(
        Rect::new(inch(0.75), inch(2.3), inch(7.0), inch(7.4)),
        order,
    );
    let mut page1 = Page::blank(LETTER_W_EMU, LETTER_H_EMU);
    page1.shapes = vec![title, rule, order_box];

    let mut ann = vec![heading("Announcements")];
    ann.extend(
        [
            "Wednesday Bible Study at 6:30 p.m.",
            "Nursery is available during the morning service.",
            "Please see the welcome table for the prayer list.",
        ]
        .map(body),
    );
    let ann_box = Shape::text_box(Rect::new(inch(0.75), inch(0.75), inch(7.0), inch(8.5)), ann);
    let mut page2 = Page::blank(LETTER_W_EMU, LETTER_H_EMU);
    page2.shapes = vec![ann_box];

    Document::new("Church Bulletin", vec![page1, page2])
}

/// The plum of the schedule's heading pills.
const PLUM: Rgb = Rgb(0x7A, 0x0E, 0x4A);
const CREAM: Rgb = Rgb(0xFC, 0xEB, 0xDC);
const INK: Rgb = Rgb(0x1A, 0x1A, 0x1A);
const SCHEDULE_FONT: &str = "Impact";

fn field_run(name: &str, size: f32, color: Rgb) -> Run {
    let mut r = run(&crate::data::field_code(name), SCHEDULE_FONT, size, false, false, color);
    r.field = Some(Field::Data(name.to_owned()));
    r
}

/// The run in a symbol font (the star of a footnote mark is not in the text fonts).
fn symbol_run(mut r: Run) -> Run {
    r.font = "Segoe UI Symbol".to_owned();
    r
}

fn plain_para(runs: Vec<Run>, align: Align) -> Paragraph {
    Paragraph {
        runs,
        align,
        spacing: Default::default(),
        list: None,
        indents: Default::default(),
        tabs: Vec::new(),
        style: Default::default(),
    }
}

fn schedule_cell(paragraphs: Vec<Paragraph>, margins_pt: [f64; 4]) -> TableCell {
    let mut c = TableCell::plain("");
    c.paragraphs = paragraphs;
    c.margins_emu = margins_pt.map(|p| (p * EMU_PER_POINT as f64) as i64);
    c
}

/// A one-page landscape Letter teacher schedule for Children's Church: a picture placeholder and
/// title at the top, then a table (DATE, LESSON, KIDS, ADULTS) with one repeating row, grouped by
/// month with a rotated month badge. Fill it from a data file (Data tab or `kernpage fill`) with
/// the columns `schedule_title`, `month_label`, `date_label`, `lesson_title`, `footnote_mark`,
/// `childrens_church` and `adult_sunday_school`.
pub fn teacher_schedule() -> Document {
    let inch = in_to_emu;
    let mut shapes: Vec<Shape> = Vec::new();
    let mut bg = Shape::new(Rect::new(0, 0, inch(11.0), inch(8.5)), ShapeKind::Rectangle);
    bg.fill = Some(CREAM);
    shapes.push(bg);
    let mut banner = Shape::new(Rect::new(0, 0, inch(11.0), inch(2.45)), ShapeKind::Rectangle);
    banner.fill = Some(Rgb(0xCF, 0xC4, 0xDA));
    shapes.push(banner);
    let mut hint = Shape::text_box(
        Rect::new(inch(2.0), inch(1.8), inch(7.0), inch(0.4)),
        vec![para(
            "Your picture here (Insert > Pictures > Change Picture)",
            "Calibri",
            12.0,
            false,
            true,
            Align::Center,
        )],
    );
    hint.inset_emu = [0; 4];
    shapes.push(hint);
    let mut plate = Shape::new(Rect::new(inch(2.0), inch(0.4), inch(7.0), inch(1.25)), ShapeKind::Rectangle);
    plate.fill = Some(Rgb(0xFF, 0xF4, 0xDC));
    plate.corner = Some(0.25);
    shapes.push(plate);
    let title = Shape::text_box(
        Rect::new(inch(2.0), inch(0.62), inch(7.0), inch(0.9)),
        vec![plain_para(
            vec![field_run("schedule_title", 40.0, Rgb(0xE8, 0x64, 0x4F))],
            Align::Center,
        )],
    );
    shapes.push(title);

    // Columns (inches): month badge, date, lesson, kids, adults.
    let widths = [0.7, 1.2, 5.5, 1.6, 1.3];
    let (tx, ty, head_h, row_h) = (0.35, 2.5, 0.5, 0.37);
    let mut col_x = tx;
    for (i, label) in ["", "DATE", "LESSON", "KIDS", "ADULTS"].iter().enumerate() {
        if !label.is_empty() {
            let w = 0.28 + 0.115 * label.len() as f64;
            let x = col_x + if i < 3 { 0.05 } else { 0.1 };
            let mut pill = Shape::new(Rect::new(inch(x), inch(ty + 0.1), inch(w), inch(0.3)), ShapeKind::Rectangle);
            pill.fill = Some(PLUM);
            pill.corner = Some(0.5);
            shapes.push(pill);
            let mut text = Shape::text_box(
                Rect::new(inch(x), inch(ty + 0.1), inch(w), inch(0.3)),
                vec![plain_para(
                    vec![run(label, "Arial", 12.0, true, false, Rgb::WHITE)],
                    Align::Center,
                )],
            );
            // Text boxes have no vertical centring, so the top inset centres the capitals. The
            // first baseline sits at inset + 0.72 pt (the text pad) + 0.905 x size x 1.19 (Arial's
            // ascent scaled by the default line spacing) and should fall 0.358 x size (half of
            // Arial's cap height) below the pill's middle:
            // inset = 21.6 / 2 + 0.358 x 12 - 0.72 - 0.905 x 1.19 x 12 = 1.47 pt. Space after is 0.
            text.inset_emu = [0, (1.47 * EMU_PER_POINT as f64) as i64, 0, 0];
            shapes.push(text);
        }
        col_x += widths[i];
    }
    let mut top_rule = Shape::new(Rect::new(inch(tx), inch(ty + head_h), inch(10.3), 0), ShapeKind::Line);
    top_rule.line = Some(Stroke { color: Rgb(0x33, 0x33, 0x33), width_emu: 19_050 });
    shapes.push(top_rule);

    // The table: a header row (the pills sit on it) and one repeating row.
    let lesson_w_pt = widths[2] * 72.0;
    let mut lesson = plain_para(
        vec![
            field_run("lesson_title", 15.0, INK),
            run(" ", SCHEDULE_FONT, 15.0, false, false, INK),
            symbol_run(field_run("footnote_mark", 15.0, INK)),
            run("\t", SCHEDULE_FONT, 15.0, false, false, INK),
        ],
        Align::Left,
    );
    lesson.tabs = vec![TabStop {
        pos_pt: (lesson_w_pt - 4.0 - 8.0) as f32,
        align: TabAlign::Right,
        leader: TabLeader::Dots,
    }];
    let mut month = schedule_cell(
        vec![plain_para(vec![field_run("month_label", 18.0, INK)], Align::Center)],
        [0.0, 2.0, 11.0, 2.0],
    );
    month.text_direction = TextDirection::Rotate90;
    let name_cell = |name: &str| {
        schedule_cell(vec![plain_para(vec![field_run(name, 15.0, INK)], Align::Left)], [12.0, 4.0, 4.0, 0.0])
    };
    let blank = || schedule_cell(vec![plain_para(vec![run("", "Arial", 10.0, false, false, INK)], Align::Left)], [3.0; 4]);
    let mut cells: Vec<TableCell> = (0..5).map(|_| blank()).collect();
    cells.extend([
        month,
        schedule_cell(vec![plain_para(vec![field_run("date_label", 15.0, INK)], Align::Left)], [4.0, 4.0, 4.0, 0.0]),
        schedule_cell(vec![lesson], [4.0, 4.0, 8.0, 0.0]),
        name_cell("childrens_church"),
        name_cell("adult_sunday_school"),
    ]);
    let mut table = Shape::new(
        Rect::new(inch(tx), inch(ty), inch(10.3), inch(head_h + row_h)),
        ShapeKind::Table {
            rows: 2,
            cols: 5,
            col_widths_emu: widths.iter().map(|w| inch(*w)).collect(),
            row_heights_emu: vec![inch(head_h), inch(row_h)],
            row_set_emu: Vec::new(),
            cells,
        },
    );
    // Line width 0 = no grid; the rules between groups and before KIDS and ADULTS are drawn.
    table.line = Some(Stroke { color: Rgb(0x33, 0x33, 0x33), width_emu: 0 });
    shapes.push(table);

    let mut foot = Shape::text_box(
        Rect::new(inch(tx), inch(7.95), inch(4.0), inch(0.3)),
        vec![plain_para(
            vec![
                symbol_run(run("\u{2605}", "Arial", 10.5, false, false, Rgb(0x6B, 0x4A, 0x3A))),
                run(" Christmas Lesson", "Arial", 10.5, false, false, Rgb(0x6B, 0x4A, 0x3A)),
            ],
            Align::Left,
        )],
    );
    foot.inset_emu = [0; 4];
    shapes.push(foot);

    let mut page = Page::blank(inch(11.0), inch(8.5));
    page.margins_emu = Margins::all(inch(0.25));
    page.shapes = shapes;
    let mut doc = Document::new("Teacher Schedule", vec![page]);
    let id = doc.pages[0]
        .shapes
        .iter()
        .find(|s| matches!(s.kind, ShapeKind::Table { .. }))
        .map(|s| s.id)
        .unwrap_or(0);
    let mut rep = crate::repeat::TableRepeat::new(id);
    rep.repeat_row = Some(1);
    rep.group_by = Some("month_label".to_owned());
    rep.group_rule = true;
    rep.group_badges = true;
    rep.rule_columns = vec![3, 4];
    rep.group_fills = vec![Rgb(0xD7, 0xA3, 0xEA), Rgb(0xFB, 0xB9, 0x5E), Rgb(0xC4, 0xF0, 0x6C)];
    doc.table_repeats = vec![rep];
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_sizes() {
        let p = blank_portrait();
        assert_eq!(
            (p.pages[0].width_emu, p.pages[0].height_emu),
            (7_772_400, 10_058_400)
        );
        let l = blank_landscape();
        assert_eq!(
            (l.pages[0].width_emu, l.pages[0].height_emu),
            (10_058_400, 7_772_400)
        );
        assert!(p.pages[0].shapes.is_empty());
    }

    #[test]
    fn bulletin_has_two_pages_with_title_order_and_announcements() {
        let d = church_bulletin();
        assert_eq!(d.pages.len(), 2);
        let texts = |i: usize| -> Vec<String> {
            d.pages[i]
                .shapes
                .iter()
                .filter_map(|s| match &s.kind {
                    ShapeKind::TextBox { paragraphs } => Some(paragraphs[0].text()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(texts(0), ["Your Church Name", "Order of Service"]);
        assert_eq!(texts(1), ["Announcements"]);
        let mut ids: Vec<_> = d
            .pages
            .iter()
            .flat_map(|p| p.shapes.iter().map(|s| s.id))
            .collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4);
        // Everything sits inside the page.
        for p in &d.pages {
            for s in &p.shapes {
                assert!(s.rect.right() <= p.width_emu && s.rect.bottom() <= p.height_emu);
            }
        }
    }
}
