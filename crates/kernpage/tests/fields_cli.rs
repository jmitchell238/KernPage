//! The `kernpage fields` command line (docs/spec/DATA-FILL.md): runs the built binary.

use kernpage_core::geometry::in_to_emu;
use kernpage_core::model::{Field, Margins, MasterPage};
use kernpage_core::native::write_kern;
use kernpage_core::repeat::TableRepeat;
use kernpage_core::table::new_table;
use kernpage_core::{Document, Page, Paragraph, Rect, Shape, ShapeKind};
use std::path::PathBuf;
use std::process::{Command, Output};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kernpage-fields-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn set(shape: &mut Shape, row: usize, col: usize, text: &str) {
    let ShapeKind::Table { cols, cells, .. } = &mut shape.kind else { panic!() };
    cells[row * *cols as usize + col].paragraphs = vec![Paragraph::plain(text)];
}

fn text_box(id: kernpage_core::ShapeId, text: &str) -> Shape {
    let mut s = Shape::text_box(Rect::new(100, 100, in_to_emu(5.0), 500_000), vec![Paragraph::plain(text)]);
    s.id = id;
    s
}

fn template(path: &std::path::Path) {
    let r = Rect::new(in_to_emu(1.0), in_to_emu(2.0), in_to_emu(6.0), in_to_emu(0.9));
    let mut t = Shape::new(r, new_table(r, 2, 2).unwrap());
    t.id = 2;
    set(&mut t, 0, 0, "{{header}}");
    set(&mut t, 0, 1, "LESSON");
    set(&mut t, 1, 0, "{{month_label}}");
    set(&mut t, 1, 1, "{{lesson}} {{title}}");
    // a real field run (not literal text)
    let mut real = text_box(3, "x");
    if let ShapeKind::TextBox { paragraphs } = &mut real.kind {
        paragraphs[0].runs[0].text = "\u{ab}author\u{bb}".into();
        paragraphs[0].runs[0].field = Some(Field::Data("author".into()));
    }
    let mut p = Page::blank(7_772_400, 10_058_400);
    p.shapes = vec![text_box(1, "Hello {{title}} and {{ title }}"), t, real];
    let mut doc = Document::new("T", vec![p]);
    let mut rep = TableRepeat::new(2);
    rep.repeat_row = Some(1);
    rep.group_by = Some("month_label".into());
    doc.table_repeats.push(rep);
    let mut m = MasterPage::new('A', Margins::all(36_576));
    m.shapes.push(text_box(9, "Page {{footer}} {{lesson}}"));
    doc.masters.push(m);
    std::fs::write(path, write_kern(&doc).unwrap()).unwrap();
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kernpage")).args(args).output().unwrap()
}

#[test]
fn json_lists_fields_once_in_order() {
    let d = dir("json");
    let t = d.join("t.kern");
    template(&t);
    let o = run(&["fields", t.to_str().unwrap(), "--json"]);
    assert_eq!(o.status.code(), Some(0));
    let out = String::from_utf8(o.stdout).unwrap();
    assert_eq!(out.lines().count(), 1);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let list = v["fields"].as_array().unwrap();
    let names: Vec<_> = list.iter().map(|f| f["name"].as_str().unwrap().to_owned()).collect();
    // page order, then object order (text box, table, real field), then the master
    assert_eq!(names, ["title", "header", "month_label", "lesson", "author", "footer"]);
    let rep: Vec<_> = list.iter().map(|f| f["inRepeat"].as_bool().unwrap()).collect();
    // title and lesson occur in the repeat row (anywhere counts)
    assert_eq!(rep, [true, false, true, true, false, false]);
    assert_eq!(v["repeatRows"], 1);
    assert_eq!(v["groupBy"], serde_json::json!(["month_label"]));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn plain_output_has_repeat_marks_and_summary() {
    let d = dir("plain");
    let t = d.join("t.kern");
    template(&t);
    let o = run(&["fields", t.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(0));
    let out = String::from_utf8(o.stdout).unwrap();
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines[0], "title\t(repeat)");
    assert_eq!(lines[1], "header");
    assert_eq!(lines.len(), 7);
    assert!(lines[6].contains("6 fields"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn exit_codes() {
    let o = run(&["fields"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&o.stderr).lines().count(), 1);
    assert_eq!(run(&["fields", "a.kern", "--bogus"]).status.code(), Some(1));
    assert_eq!(run(&["fields", "a.kern", "b.kern"]).status.code(), Some(1));
    let d = dir("codes");
    let o = run(&["fields", d.join("missing.kern").to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&o.stderr).lines().count(), 1);
    let bad = d.join("bad.kern");
    std::fs::write(&bad, b"not a kern file").unwrap();
    let o = run(&["fields", bad.to_str().unwrap(), "--json"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}
