//! The `kernpage fill` command line (docs/spec/DATA-FILL.md): runs the built binary.

use kernpage_core::geometry::in_to_emu;
use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::repeat::TableRepeat;
use kernpage_core::table::new_table;
use kernpage_core::{Document, Page, Paragraph, Rect, Shape, ShapeKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CSV: &str = "\u{feff}month_label,date_label,lesson\r\nDecember,Dec 7,Isaac\r\nDecember,Dec 14,Jacob\r\nJanuary,Jan 4,Esau\r\n";

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kernpage-fill-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn set(shape: &mut Shape, row: usize, col: usize, text: &str) {
    let ShapeKind::Table { cols, cells, .. } = &mut shape.kind else { panic!() };
    cells[row * *cols as usize + col].paragraphs = vec![Paragraph::plain(text)];
}

/// A heading text box with `{{month_label}}` and a one-row-repeat table; `extra` is the text
/// of one more text box (e.g. an unknown field).
fn template(path: &Path, extra: &str) {
    let r = Rect::new(in_to_emu(1.0), in_to_emu(2.0), in_to_emu(6.0), in_to_emu(0.9));
    let kind = new_table(r, 2, 2).unwrap();
    let mut t = Shape::new(r, kind);
    t.id = 2;
    for (c, h) in ["DATE", "LESSON"].iter().enumerate() {
        set(&mut t, 0, c, h);
    }
    set(&mut t, 1, 0, "{{date_label}}");
    set(&mut t, 1, 1, "{{lesson}}");
    let mut head = Shape::text_box(Rect::new(100, 100, in_to_emu(5.0), 500_000), vec![Paragraph::plain("Month {{month_label}}")]);
    head.id = 1;
    let mut more = Shape::text_box(Rect::new(100, 600_000, in_to_emu(5.0), 500_000), vec![Paragraph::plain(extra)]);
    more.id = 3;
    let mut p = Page::blank(7_772_400, 10_058_400);
    p.shapes = vec![head, t, more];
    let mut doc = Document::new("T", vec![p]);
    let mut rep = TableRepeat::new(2);
    rep.repeat_row = Some(1);
    doc.table_repeats.push(rep);
    std::fs::write(path, write_kern(&doc).unwrap()).unwrap();
}

fn text_of(s: &Shape) -> String {
    match &s.kind {
        ShapeKind::TextBox { paragraphs } => paragraphs.iter().flat_map(|p| p.runs.iter()).map(|r| r.text.as_str()).collect(),
        ShapeKind::Table { cells, .. } => cells
            .iter()
            .map(|c| c.paragraphs.iter().flat_map(|p| p.runs.iter()).map(|r| r.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("|"),
        _ => String::new(),
    }
}

fn kp(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kernpage")).args(args).output().unwrap()
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn err_line(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn fills_and_writes_kern() {
    let d = dir("ok");
    let (t, c, o) = (d.join("t.kern"), d.join("d.csv"), d.join("out.kern"));
    template(&t, "plain");
    std::fs::write(&c, CSV).unwrap();
    let out = kp(&["fill", &s(&t), "--data", &s(&c), "--out", &s(&o)]);
    assert!(out.status.success(), "{}", err_line(&out));
    assert!(err_line(&out).is_empty());
    let doc = read_kern(&std::fs::read(&o).unwrap()).unwrap();
    assert!(doc.data_source.is_none());
    let shapes = &doc.pages[0].shapes;
    assert_eq!(text_of(&shapes[0]), "Month December");
    let table = text_of(&shapes[1]);
    assert_eq!(table, "DATE|LESSON|Dec 7|Isaac|Dec 14|Jacob|Jan 4|Esau");
}

#[test]
fn writes_a_pdf() {
    let d = dir("pdf");
    let (t, c, o, p) = (d.join("t.kern"), d.join("d.csv"), d.join("out.kern"), d.join("out.pdf"));
    template(&t, "plain");
    std::fs::write(&c, CSV).unwrap();
    let out = kp(&["fill", &s(&t), "--data", &s(&c), "--out", &s(&o), "--pdf", &s(&p)]);
    assert!(out.status.success(), "{}", err_line(&out));
    let bytes = std::fs::read(&p).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
}

#[test]
fn unknown_field_warns_and_stays_visible() {
    let d = dir("unk");
    let (t, c, o) = (d.join("t.kern"), d.join("d.csv"), d.join("out.kern"));
    template(&t, "Hi {{nope}} {{nope}}");
    std::fs::write(&c, CSV).unwrap();
    let out = kp(&["fill", &s(&t), "--data", &s(&c), "--out", &s(&o)]);
    assert!(out.status.success());
    assert_eq!(err_line(&out).trim(), "warning: unknown field \"nope\"");
    let doc = read_kern(&std::fs::read(&o).unwrap()).unwrap();
    assert_eq!(text_of(&doc.pages[0].shapes[2]), "Hi «nope» «nope»");
}

#[test]
fn error_codes() {
    let d = dir("err");
    let (t, c, o) = (d.join("t.kern"), d.join("d.csv"), d.join("out.kern"));
    template(&t, "x");
    std::fs::write(&c, CSV).unwrap();
    let one_line = |o: &Output| err_line(o).trim_end().lines().count() == 1;

    let r = kp(&["fill", &s(&t), "--out", &s(&o)]);
    assert_eq!(r.status.code(), Some(1));
    assert!(one_line(&r));
    let r = kp(&["fill", &s(&t), "--data", &s(&c), "--out", &s(&o), "--bogus"]);
    assert_eq!(r.status.code(), Some(1));

    let r = kp(&["fill", &s(&d.join("missing.kern")), "--data", &s(&c), "--out", &s(&o)]);
    assert_eq!(r.status.code(), Some(2));
    assert!(one_line(&r));
    let junk = d.join("junk.kern");
    std::fs::write(&junk, b"not a kern file").unwrap();
    assert_eq!(kp(&["fill", &s(&junk), "--data", &s(&c), "--out", &s(&o)]).status.code(), Some(2));

    let r = kp(&["fill", &s(&t), "--data", &s(&d.join("missing.csv")), "--out", &s(&o)]);
    assert_eq!(r.status.code(), Some(3));
    assert!(one_line(&r));
    let empty = d.join("empty.csv");
    std::fs::write(&empty, "").unwrap();
    assert_eq!(kp(&["fill", &s(&t), "--data", &s(&empty), "--out", &s(&o)]).status.code(), Some(3));
    let header_only = d.join("h.csv");
    std::fs::write(&header_only, "a,b\r\n").unwrap();
    assert_eq!(kp(&["fill", &s(&t), "--data", &s(&header_only), "--out", &s(&o)]).status.code(), Some(3));

    let r = kp(&["fill", &s(&t), "--data", &s(&c), "--out", &s(&d.join("no-such-dir").join("o.kern"))]);
    assert_eq!(r.status.code(), Some(4));
    assert!(one_line(&r));
}

#[test]
fn version_line() {
    let out = kp(&["--version"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(text.trim(), format!("KernPage {}", env!("CARGO_PKG_VERSION")));
}
