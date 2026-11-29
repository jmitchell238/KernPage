//! Writes data-field `.pub` files with KernPage's save pipeline for a check in Publisher 2021
//! (research 2026-11-28, `verify/`): set `KERNPAGE_VERIFY_OUT` to an empty folder and run this
//! test; without it the test does nothing. The files and a `cases.json` list land in that folder.

use kernpage_core::data::{self, DataFormat, DataSource};
use kernpage_core::text::insert_field;
use kernpage_core::{Command, Editor, Field, Paragraph, Rect, Shape, ShapeKind};
use std::path::{Path, PathBuf};

fn open(rel: &str) -> (kernpage_core::SaveSource, Editor) {
    let bytes = kernpage_samples::read(rel);
    let src = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = kernpage_core::from_pub_flowed("t.pub", &src, &breaks);
    (kernpage_core::SaveSource::new(bytes, &src, &model, &breaks), Editor::new(model))
}

fn text_boxes(e: &Editor) -> Vec<(usize, kernpage_core::ShapeId, Vec<Paragraph>)> {
    let mut out = Vec::new();
    for (i, p) in e.doc().pages.iter().enumerate() {
        for s in &p.shapes {
            if let ShapeKind::TextBox { paragraphs } = &s.kind {
                if paragraphs.iter().any(|p| !p.text().is_empty()) {
                    out.push((i, s.id, paragraphs.clone()));
                }
            }
        }
    }
    out
}

/// Put the named fields, separated by `sep`, after the text of the paragraphs.
fn with_fields(paragraphs: &[Paragraph], names: &[&str], sep: &str) -> Vec<Paragraph> {
    let mut p = paragraphs.to_vec();
    for (i, n) in names.iter().enumerate() {
        if i > 0 && !sep.is_empty() {
            let last = p.last_mut().unwrap();
            let mut r = last
                .runs
                .iter()
                .rev()
                .find(|r| r.field.is_none())
                .cloned()
                .unwrap_or_else(|| last.runs[0].clone());
            r.text = sep.to_owned();
            r.field = None;
            last.runs.push(r);
        }
        let end = kernpage_core::text::text_len(&p);
        p = insert_field(&p, end, Field::Data((*n).to_owned()));
    }
    p
}

fn save(src: &mut kernpage_core::SaveSource, e: &Editor, out: &Path, name: &str, cases: &mut Vec<String>, note: &str) {
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{name}: {:?}", plan.unsupported);
    std::fs::write(out.join(format!("{name}.pub")), &bytes).unwrap();
    if let Some(c) = &plan.data_copy {
        data::write_data_copy(&c.path, &c.text).unwrap();
    }
    let (fields, source) = {
        let d = pub_format::read_bytes(&bytes).unwrap();
        let f: Vec<String> = d
            .pages
            .iter()
            .flat_map(|p| p.shapes.iter())
            .flat_map(|s| s.paragraphs.iter().flat_map(|p| p.runs.iter()))
            .filter_map(|r| match &r.field {
                Some(pub_format::Field::Data(n)) => Some(n.clone()),
                _ => None,
            })
            .collect();
        (f, d.data_source)
    };
    let (path, cols) = source.map_or((String::new(), Vec::new()), |s| (s.path, s.columns));
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    cases.push(format!(
        "{{\"name\":{},\"note\":{},\"source\":{},\"columns\":[{}],\"fields\":[{}]}}",
        q(name),
        q(note),
        q(&path),
        cols.iter().map(|c| q(c)).collect::<Vec<_>>().join(","),
        fields.iter().map(|c| q(c)).collect::<Vec<_>>().join(",")
    ));
}

fn source_of(file: &Path) -> DataSource {
    DataSource::open(&file.to_string_lossy()).unwrap()
}

#[kernpage_samples::test]
fn write_the_files_for_publisher() {
    let Ok(dir) = std::env::var("KERNPAGE_VERIFY_OUT") else { return };
    let out = PathBuf::from(dir);
    std::fs::create_dir_all(&out).unwrap();
    let mut cases = Vec::new();
    // The data files the cases point at.
    let lessons = out.join("lessons.txt");
    std::fs::write(
        &lessons,
        "date_label\tmonth_label\tlesson_title\tkids\tadults\r\nDec 7\tDecember\tFaith of Abraham\tIsaac and the Ram\tOffering Isaac\r\nDec 14\tDecember\tThe Shepherds\tGlory in the Fields\tSeeing and Telling\r\nDec 21\tDecember\tThe Wise Men\tGifts for a King\tWorship and Giving\r\nDec 28\tDecember\tSimeon and Anna\tWaiting in the Temple\tPatient Hope\r\n",
    )
    .unwrap();
    let csv = out.join("people.csv");
    std::fs::write(&csv, "name,city,phone\n\"Smith, J\",Zürich,555-0101\nAnna,Köln,555-0102\n").unwrap();
    let nine = out.join("nine.txt");
    let mut t = (1..=9).map(|i| format!("col{i}")).collect::<Vec<_>>().join("\t") + "\r\n";
    for r in 1..=3 {
        t += &((1..=9).map(|i| format!("v{r}_{i}")).collect::<Vec<_>>().join("\t") + "\r\n");
    }
    std::fs::write(&nine, t).unwrap();

    // 1. A field in an existing story, new source on a file that has none.
    let (mut s, mut e) = open("datamerge/dm-ref.pub");
    let (page, id, paras) = text_boxes(&e).remove(0);
    e.execute(Command::ConnectDataSource { source: source_of(&lessons) }).unwrap();
    e.execute(Command::SetText { page, id, paragraphs: with_fields(&paras, &["kids"], "") }).unwrap();
    save(&mut s, &e, &out, "v1-field-existing-story", &mut cases, "one field at the end of the text of an existing box");

    // 2. Several fields in one story.
    let (mut s, mut e) = open("datamerge/dm-ref.pub");
    let (page, id, paras) = text_boxes(&e).remove(0);
    e.execute(Command::ConnectDataSource { source: source_of(&lessons) }).unwrap();
    e.execute(Command::SetText { page, id, paragraphs: with_fields(&paras, &["date_label", "lesson_title", "kids", "adults"], " / ") }).unwrap();
    save(&mut s, &e, &out, "v2-four-fields-one-story", &mut cases, "four fields, two columns after a longer one");

    // 3. Fields in two stories: both boxes of a two-box file get another field; the source is replaced by a 9-column one.
    let (mut s, mut e) = open("datamerge/dm-2box.pub");
    e.execute(Command::ConnectDataSource { source: source_of(&nine) }).unwrap();
    // (the old fields name kids/adults, which the nine-column file lacks: remove them first)
    for (page, id, _) in text_boxes(&e) {
        e.execute(Command::SetText { page, id, paragraphs: with_fields(&[Paragraph::plain("Name ")], &["col3", "col9"], " - ") }).unwrap();
    }
    save(&mut s, &e, &out, "v3-fields-two-stories", &mut cases, "two existing boxes, each with two fields, source replaced by nine columns");

    // 4. Fields in a new text box.
    let (mut s, mut e) = open("datamerge/dm-ref.pub");
    e.execute(Command::ConnectDataSource { source: source_of(&lessons) }).unwrap();
    let shape = Shape::text_box(Rect::new(914_400, 4_000_000, 4_000_000, 700_000), with_fields(&[Paragraph::plain("Lesson: ")], &["lesson_title", "month_label"], " in "));
    e.execute(Command::AddShape { page: 0, shape }).unwrap();
    save(&mut s, &e, &out, "v4-new-text-box", &mut cases, "a new text box with two fields");

    // 5. New source only, no fields.
    let (mut s, mut e) = open("datamerge/dm-ref.pub");
    e.execute(Command::ConnectDataSource { source: source_of(&lessons) }).unwrap();
    save(&mut s, &e, &out, "v5-source-only", &mut cases, "a source on a file that has none, no fields");

    // 6. A CSV source, through the tab copy.
    let (mut s, mut e) = open("datamerge/dm-ref.pub");
    let (page, id, paras) = text_boxes(&e).remove(0);
    let src = source_of(&csv);
    assert_eq!(src.format, DataFormat::Csv);
    e.execute(Command::ConnectDataSource { source: src }).unwrap();
    e.execute(Command::SetText { page, id, paragraphs: with_fields(&paras, &["city", "name"], ", ") }).unwrap();
    save(&mut s, &e, &out, "v6-csv-source", &mut cases, "a comma-separated source, written as <name>.kernpage.txt (UTF-16)");

    // 7. A source with 9 columns, fields from the far end.
    let (mut s, mut e) = open("datamerge/dm-ref.pub");
    let (page, id, paras) = text_boxes(&e).remove(0);
    e.execute(Command::ConnectDataSource { source: source_of(&nine) }).unwrap();
    e.execute(Command::SetText { page, id, paragraphs: with_fields(&paras, &["col9", "col1", "col7", "col2"], " ") }).unwrap();
    save(&mut s, &e, &out, "v7-nine-columns", &mut cases, "nine columns, fields col9, col1, col7, col2");

    // 8. A larger real publication with fields added to its biggest text box.
    let (mut s, mut e) = open("gen/bulletin.pub");
    let (page, id, paras) = text_boxes(&e).into_iter().max_by_key(|(_, _, p)| p.iter().map(|q| q.text().len()).sum::<usize>()).unwrap();
    e.execute(Command::ConnectDataSource { source: source_of(&lessons) }).unwrap();
    e.execute(Command::SetText { page, id, paragraphs: with_fields(&paras, &["date_label", "kids"], " - ") }).unwrap();
    save(&mut s, &e, &out, "v8-larger-publication", &mut cases, "bulletin.pub with a source and two fields added to its longest box");

    // 10. Change the source of a file that has one and fields (columns move).
    let (mut s, mut e) = open("datamerge/dm-f-kids.pub");
    let rev = out.join("lessons-rev.txt");
    std::fs::write(
        &rev,
        "adults\tkids\tlesson_title\tmonth_label\tdate_label\r\nOffering Isaac\tIsaac and the Ram\tFaith of Abraham\tDecember\tDec 7\r\n",
    )
    .unwrap();
    let other = source_of(&rev);
    e.execute(Command::ConnectDataSource { source: other }).unwrap();
    save(&mut s, &e, &out, "v10-changed-source", &mut cases, "dm-f-kids with a source whose columns are in the opposite order");

    std::fs::write(out.join("cases.json"), format!("[{}]", cases.join(",\n"))).unwrap();
}
