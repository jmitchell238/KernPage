//! Named text styles: commands with undo and redo, base chains, deleting, the next style after
//! Enter, the `.kern` round trip, reading a `.pub` file's style sheet and what the `.pub` save
//! planner reports.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::styles::{self, Resolved, Style, StyleError, StyleId, NORMAL};
use kernpage_core::{
    from_pub_flowed, Align, Command, CommandError, Document, Editor, Page, Paragraph, Rect, SaveSource, Shape,
    ShapeKind,
};

fn doc_with(paragraphs: Vec<Paragraph>) -> Editor {
    let mut page = Page::blank(7_772_400, 10_058_400);
    page.shapes.push(Shape::text_box(Rect::new(914_400, 914_400, 2_743_200, 1_457_200), paragraphs));
    Editor::new(Document::new("t", vec![page]))
}

fn three() -> Editor {
    doc_with(vec![Paragraph::plain("one"), Paragraph::plain("two"), Paragraph::plain("three")])
}

fn paras(e: &Editor) -> Vec<Paragraph> {
    match &e.doc().pages[0].shapes[0].kind {
        ShapeKind::TextBox { paragraphs } => paragraphs.clone(),
        _ => unreachable!(),
    }
}

fn shape_id(e: &Editor) -> u64 {
    e.doc().pages[0].shapes[0].id
}

fn id_of(e: &Editor, name: &str) -> StyleId {
    e.doc().styles.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no style {name}")).id
}

/// Run `cmd`, check undo restores the document and redo repeats it; leaves it applied.
fn round_trip(e: &mut Editor, cmd: Command) {
    let before = e.doc().clone();
    e.execute(cmd).unwrap();
    let after = e.doc().clone();
    assert_ne!(after, before, "the command changed nothing");
    assert!(e.undo());
    assert_eq!(e.doc(), &before, "undo");
    assert!(e.redo());
    assert_eq!(e.doc(), &after, "redo");
}

fn apply(e: &Editor, range: std::ops::Range<usize>, style: StyleId) -> Command {
    Command::ApplyStyle { page: 0, id: shape_id(e), cell: None, range, style }
}

fn new_style(e: &mut Editor, name: &str, base: Option<StyleId>, f: impl FnOnce(&mut Style)) -> StyleId {
    let mut s = Style::new(0, name, base);
    f(&mut s);
    e.execute(Command::AddStyle { style: s }).unwrap();
    id_of(e, name)
}

#[test]
fn a_new_document_has_the_builtin_styles() {
    let e = three();
    assert_eq!(e.doc().styles.len(), 36);
    assert_eq!(e.doc().styles[0].name, "Normal");
    assert!(e.doc().styles.iter().all(|s| s.builtin));
    assert!(paras(&e).iter().all(|p| p.style == NORMAL));
}

#[test]
fn applying_a_style_formats_the_paragraphs_and_undoes() {
    let mut e = three();
    let h1 = id_of(&e, "Heading 1");
    // "one" is 0..3, "two" 4..7: a selection from inside one into two touches both.
    let cmd = apply(&e, 1..5, h1);
    round_trip(&mut e, cmd);
    let p = paras(&e);
    assert_eq!(p[0].style, h1);
    assert_eq!(p[1].style, h1);
    assert_eq!(p[2].style, NORMAL);
    assert_eq!((p[0].runs[0].font.as_str(), p[0].runs[0].size_pt), ("Cambria", 18.0));
    assert_eq!(p[0].spacing.space_after_pt, 0.0);
    assert_eq!(p[2].runs[0].font, "Calibri");
}

#[test]
fn applying_a_style_clears_paragraph_direct_formatting_and_whole_paragraph_character_formatting() {
    let mut e = three();
    let id = shape_id(&e);
    // Direct: centred, 30 pt over the whole of "one", bold on one word of "two".
    e.execute(Command::FormatParagraphs { page: 0, id, cell: None, range: 0..0, align: Align::Center }).unwrap();
    e.execute(Command::FormatRuns {
        page: 0,
        id,
        cell: None,
        range: 0..3,
        change: kernpage_core::CharChange::Size(30.0),
    })
    .unwrap();
    e.execute(Command::FormatRuns {
        page: 0,
        id,
        cell: None,
        range: 4..5,
        change: kernpage_core::CharChange::Bold(true),
    })
    .unwrap();
    let h2 = id_of(&e, "Heading 2");
    e.execute(apply(&e, 0..7, h2)).unwrap();
    let p = paras(&e);
    assert_eq!(p[0].align, Align::Left, "direct alignment goes");
    assert_eq!(p[0].runs.len(), 1);
    assert_eq!(p[0].runs[0].size_pt, 16.0, "a size over the whole paragraph goes");
    // "two": the bold letter is a part of the paragraph, so it stays.
    assert_eq!(p[1].runs.len(), 2);
    assert!(p[1].runs[0].bold && p[1].runs[0].text == "t");
    assert!(!p[1].runs[1].bold);
    assert_eq!(p[1].runs[1].size_pt, 16.0);
}

#[test]
fn a_new_style_is_added_with_the_next_id_and_undone() {
    let mut e = three();
    let mut s = Style::new(0, " Quote ", Some(NORMAL));
    s.italic = Some(true);
    s.size_pt = Some(14.0);
    round_trip(&mut e, Command::AddStyle { style: s });
    let q = e.doc().styles.last().unwrap();
    assert_eq!((q.name.as_str(), q.id, q.next, q.builtin), ("Quote", 36, 36, false));
    let r = styles::resolve(&e.doc().styles, q.id);
    assert_eq!((r.font.as_str(), r.size_pt, r.italic), ("Calibri", 14.0, true));
}

#[test]
fn names_are_validated_on_create_and_rename() {
    let mut e = three();
    let bad = |e: &mut Editor, name: &str| {
        e.execute(Command::AddStyle { style: Style::new(0, name, None) }).unwrap_err()
    };
    assert_eq!(bad(&mut e, "   "), CommandError::Style(StyleError::EmptyName));
    assert_eq!(bad(&mut e, &"n".repeat(32)), CommandError::Style(StyleError::NameTooLong));
    assert_eq!(bad(&mut e, "a;b"), CommandError::Style(StyleError::NameHasSemicolon));
    assert!(matches!(bad(&mut e, "heading 1"), CommandError::Style(StyleError::NameInUse(_))));
    let q = new_style(&mut e, "Quote", None, |_| {});
    new_style(&mut e, "Other", None, |_| {});
    assert!(e.execute(Command::RenameStyle { style: q, name: "OTHER".into() }).is_err());
    assert_eq!(
        e.execute(Command::RenameStyle { style: id_of(&e, "Heading 1"), name: "Big".into() }).unwrap_err(),
        CommandError::Style(StyleError::CannotRenameBuiltin)
    );
    // Renaming to the same name with other letters is fine, and undoes.
    round_trip(&mut e, Command::RenameStyle { style: q, name: "quote".into() });
    assert_eq!(e.doc().styles.iter().find(|s| s.id == q).unwrap().name, "quote");
    round_trip(&mut e, Command::RenameStyle { style: q, name: "Pull Quote".into() });
}

#[test]
fn modifying_a_style_re_renders_its_paragraphs_but_keeps_direct_formatting() {
    let mut e = three();
    let id = shape_id(&e);
    let q = new_style(&mut e, "Quote", Some(NORMAL), |s| s.size_pt = Some(14.0));
    e.execute(apply(&e, 0..7, q)).unwrap();
    // Direct bold on "two" only.
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 4..7, change: kernpage_core::CharChange::Bold(true) })
        .unwrap();
    // Direct 40 pt on "one".
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..3, change: kernpage_core::CharChange::Size(40.0) })
        .unwrap();
    let mut s = e.doc().styles.iter().find(|s| s.id == q).unwrap().clone();
    s.size_pt = Some(20.0);
    s.italic = Some(true);
    s.after_pt = Some(11.0);
    round_trip(&mut e, Command::ModifyStyle { style: s });
    let p = paras(&e);
    assert_eq!(p[0].runs[0].size_pt, 40.0, "direct size stays");
    assert!(p[0].runs[0].italic, "the new italic follows");
    assert_eq!(p[1].runs[0].size_pt, 20.0);
    assert!(p[1].runs[0].bold, "direct bold stays");
    assert_eq!(p[1].spacing.space_after_pt, 11.0);
    // The paragraph that is not in the style did not move.
    assert_eq!(p[2].runs[0].size_pt, 12.0);
    assert_eq!(p[2].style, NORMAL);
}

#[test]
fn a_style_follows_its_base_live() {
    let mut e = three();
    let base = new_style(&mut e, "Base", Some(NORMAL), |s| s.size_pt = Some(14.0));
    let child = new_style(&mut e, "Child", Some(base), |s| s.bold = Some(true));
    e.execute(apply(&e, 0..3, child)).unwrap();
    assert_eq!(paras(&e)[0].runs[0].size_pt, 14.0);
    // Change only the base: the child (which sets no size) and its paragraph follow.
    let mut b = e.doc().styles.iter().find(|s| s.id == base).unwrap().clone();
    b.size_pt = Some(22.0);
    b.font = Some("Georgia".into());
    e.execute(Command::ModifyStyle { style: b }).unwrap();
    let r = styles::resolve(&e.doc().styles, child);
    assert_eq!((r.size_pt, r.font.as_str(), r.bold), (22.0, "Georgia", true));
    let run = &paras(&e)[0].runs[0];
    assert_eq!((run.size_pt, run.font.as_str(), run.bold), (22.0, "Georgia", true));
    // A loop is refused.
    let mut b = e.doc().styles.iter().find(|s| s.id == base).unwrap().clone();
    b.base = Some(child);
    assert_eq!(
        e.execute(Command::ModifyStyle { style: b }).unwrap_err(),
        CommandError::Style(StyleError::BaseLoop)
    );
}

#[test]
fn deleting_a_style_sends_its_paragraphs_to_normal_and_rebases_its_children() {
    let mut e = three();
    let a = new_style(&mut e, "A", Some(NORMAL), |s| {
        s.size_pt = Some(16.0);
        s.font = Some("Arial".into());
    });
    let b = new_style(&mut e, "B", Some(a), |s| s.bold = Some(true));
    // B's next style is A.
    let mut sb = e.doc().styles.iter().find(|s| s.id == b).unwrap().clone();
    sb.next = a;
    e.execute(Command::ModifyStyle { style: sb }).unwrap();
    e.execute(apply(&e, 0..3, a)).unwrap();
    e.execute(apply(&e, 4..7, b)).unwrap();
    let before = e.doc().clone();
    round_trip(&mut e, Command::DeleteStyle { style: a });
    let d = e.doc();
    assert!(d.styles.iter().all(|s| s.id != a));
    let p = paras(&e);
    assert_eq!(p[0].style, NORMAL);
    assert_eq!((p[0].runs[0].font.as_str(), p[0].runs[0].size_pt), ("Calibri", 10.0), "back to Normal");
    // B is based on Normal now and keeps what it looked like (Arial 16 bold).
    let sb = d.styles.iter().find(|s| s.id == b).unwrap();
    assert_eq!((sb.base, sb.next), (Some(NORMAL), NORMAL));
    let r = styles::resolve(&d.styles, b);
    assert_eq!((r.font.as_str(), r.size_pt, r.bold), ("Arial", 16.0, true));
    assert_eq!((p[1].style, p[1].runs[0].size_pt), (b, 16.0));
    // Ids of the other styles did not change (so the paragraphs' references stay right).
    assert_eq!(d.styles.iter().filter(|s| s.id != a).count(), before.styles.len() - 1);
    // Normal cannot go.
    assert_eq!(
        e.execute(Command::DeleteStyle { style: NORMAL }).unwrap_err(),
        CommandError::Style(StyleError::CannotDeleteNormal)
    );
    // A built-in goes like any other.
    let tagline = id_of(&e, "Tagline");
    round_trip(&mut e, Command::DeleteStyle { style: tagline });
}

#[test]
fn a_style_from_the_selection_takes_the_paragraph_formatting() {
    let mut e = three();
    let id = shape_id(&e);
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..3, change: kernpage_core::CharChange::Size(33.0) })
        .unwrap();
    e.execute(Command::FormatParagraphs { page: 0, id, cell: None, range: 0..0, align: Align::Right }).unwrap();
    round_trip(
        &mut e,
        Command::AddStyleFromSelection { page: 0, id, cell: None, range: 1..2, name: "Mine".into() },
    );
    let m = id_of(&e, "Mine");
    let r = styles::resolve(&e.doc().styles, m);
    assert_eq!((r.size_pt, r.align), (33.0, Align::Right));
    let p = paras(&e);
    assert_eq!(p[0].style, m);
    assert_eq!(p[0].runs[0].size_pt, 33.0, "the paragraph looks the same");
    // Nothing selected in any paragraph of a box with no such paragraph is refused.
    assert!(e
        .execute(Command::AddStyleFromSelection { page: 0, id, cell: None, range: 1..2, name: "mine".into() })
        .is_err());
}

#[test]
fn updating_a_style_from_the_selection_changes_the_other_paragraphs() {
    let mut e = three();
    let id = shape_id(&e);
    let q = new_style(&mut e, "Quote", Some(NORMAL), |s| s.size_pt = Some(14.0));
    e.execute(apply(&e, 0..7, q)).unwrap();
    // Make "one" different by hand (direct 26 pt, italic), then update the style from it.
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..3, change: kernpage_core::CharChange::Size(26.0) })
        .unwrap();
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..3, change: kernpage_core::CharChange::Italic(true) })
        .unwrap();
    round_trip(&mut e, Command::UpdateStyleFromSelection { page: 0, id, cell: None, range: 1..1 });
    let r = styles::resolve(&e.doc().styles, q);
    assert_eq!((r.size_pt, r.italic), (26.0, true));
    let p = paras(&e);
    assert_eq!(p[1].runs[0].size_pt, 26.0, "the other paragraph follows the update");
    assert!(p[1].runs[0].italic);
    assert_eq!(p[2].runs[0].size_pt, 12.0);
}

#[test]
fn applying_the_style_again_returns_the_selection_to_it() {
    let mut e = three();
    let id = shape_id(&e);
    let q = new_style(&mut e, "Quote", Some(NORMAL), |s| s.size_pt = Some(14.0));
    e.execute(apply(&e, 0..3, q)).unwrap();
    e.execute(Command::FormatRuns { page: 0, id, cell: None, range: 0..3, change: kernpage_core::CharChange::Size(30.0) })
        .unwrap();
    assert_eq!(paras(&e)[0].runs[0].size_pt, 30.0);
    e.execute(apply(&e, 0..3, q)).unwrap();
    assert_eq!(paras(&e)[0].runs[0].size_pt, 14.0);
}

#[test]
fn enter_at_the_end_of_a_paragraph_starts_the_next_style() {
    let mut e = three();
    let h1 = id_of(&e, "Heading 1");
    let body = id_of(&e, "Body Text");
    let mut s = e.doc().styles.iter().find(|s| s.id == h1).unwrap().clone();
    s.next = body;
    e.execute(Command::ModifyStyle { style: s }).unwrap();
    e.execute(apply(&e, 0..3, h1)).unwrap();
    let old = paras(&e);
    let new = kernpage_core::text::rebuild_paragraphs_styled(&old, "one\n\ntwo\nthree", &e.doc().styles);
    assert_eq!(new.len(), 4);
    assert_eq!(new[0].style, h1);
    assert_eq!(new[1].style, body);
    assert_eq!(new[1].runs[0].size_pt, 10.0);
    assert_eq!(new[2].style, NORMAL);
    // Splitting a paragraph in the middle keeps its style on both halves.
    let new = kernpage_core::text::rebuild_paragraphs_styled(&old, "o\nne\ntwo\nthree", &e.doc().styles);
    assert_eq!((new[0].style, new[1].style), (h1, h1));
    // The plain rebuild has no next style.
    let new = kernpage_core::text::rebuild_paragraphs(&old, "one\n\ntwo\nthree");
    assert_eq!(new[1].style, h1);
}

fn manifest_of(kern: &[u8]) -> serde_json::Value {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(kern)).unwrap();
    let mut text = String::new();
    zip.by_name("manifest.json").unwrap().read_to_string(&mut text).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn styles_and_paragraph_styles_round_trip_through_a_kern_file() {
    let mut e = three();
    let q = new_style(&mut e, "Quote", Some(NORMAL), |s| {
        s.size_pt = Some(15.0);
        s.italic = Some(true);
    });
    e.execute(apply(&e, 4..7, q)).unwrap();
    let bytes = write_kern(e.doc()).unwrap();
    let back = read_kern(&bytes).unwrap();
    assert_eq!(back.styles, e.doc().styles);
    assert_eq!(back.pages[0].shapes[0].kind, e.doc().pages[0].shapes[0].kind);
    // The manifest says so: format 1.2 and the optional feature `styles`.
    let manifest = manifest_of(&bytes);
    assert_eq!(manifest["format_version"], "1.2");
    assert!(manifest["optional_features"].as_array().unwrap().iter().any(|f| f == "styles"));
    assert_eq!(manifest["minimum_reader_version"], "1.0");
    // A document with the default styles stays a 1.0 file with no style data.
    let plain = write_kern(three().doc()).unwrap();
    assert_eq!(manifest_of(&plain)["format_version"], "1.0");
    let back = read_kern(&plain).unwrap();
    assert_eq!(back.styles.len(), 36);
    assert!(styles::is_default(&back.styles));
}

#[test]
fn a_kern_file_without_styles_gets_the_defaults_and_a_bad_style_reference_falls_back() {
    let e = three();
    let mut json: serde_json::Value = serde_json::to_value(e.doc()).unwrap();
    assert!(json.get("styles").is_none(), "default styles are not written");
    // A paragraph naming a style the file does not have.
    json["pages"][0]["shapes"][0]["kind"]["TextBox"]["paragraphs"][0]["style"] = 999.into();
    let mut d: Document = serde_json::from_value(json).unwrap();
    assert_eq!(d.styles.len(), 36);
    styles::repair(&mut d);
    let ShapeKind::TextBox { paragraphs } = &d.pages[0].shapes[0].kind else { unreachable!() };
    assert_eq!(paragraphs[0].style, NORMAL);
}

#[test]
fn describing_a_style_names_its_formatting() {
    let e = three();
    let h1 = styles::resolve(&e.doc().styles, id_of(&e, "Heading 1"));
    let d = h1.describe();
    assert!(d.starts_with("Cambria, 18 pt, left aligned"), "{d}");
    assert!(d.contains("line spacing 1.19 lines"), "{d}");
    let r = Resolved { bold: true, italic: true, ..h1 };
    assert!(r.describe().contains("bold, italic"));
}

// ---- reading a .pub file's styles -----------------------------------------------------------

fn open_pub(rel: &str) -> Option<(SaveSource, Editor, Vec<u8>)> {
    let p = kernpage_samples::find(rel)?;
    let bytes = std::fs::read(p).ok()?;
    let src = pub_format::read_bytes(&bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&src, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &src, &breaks);
    Some((SaveSource::new(bytes.clone(), &src, &model, &breaks), Editor::new(model), bytes))
}

#[kernpage_samples::test]
fn a_blank_publication_has_the_36_builtin_styles_and_text_is_in_normal() {
    let (_, e, _) = open_pub("gen/formatting.pub").unwrap();
    let d = e.doc();
    assert_eq!(d.styles.len(), 36);
    assert_eq!(d.styles[0].name, "Normal");
    assert!(d.styles.iter().all(|s| s.builtin && s.base.is_none()));
    assert!(styles::paragraphs_of(d).all(|p| p.style == NORMAL));
    // What the file says equals what a new document starts with.
    let defaults = styles::default_styles();
    for (a, b) in d.styles.iter().zip(&defaults) {
        assert_eq!(a, b);
    }
    assert!(styles::is_default(&d.styles));
    // Names come from our table (the file stores none).
    let names: Vec<&str> = d.styles.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"Heading 1") && names.contains(&"Accent Text 10") && names.contains(&"Job Title"));
}

#[kernpage_samples::test]
fn an_untouched_pub_saves_as_before_and_a_style_change_is_reported() {
    let (source, e, bytes) = open_pub("gen/formatting.pub").unwrap();
    let plan = source.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (out, plan) = source.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty());
    assert_eq!(out.len(), bytes.len());

    let says = |source: &SaveSource, e: &Editor| {
        source.plan(e.doc()).unsupported.iter().any(|u| u == kernpage_core::save::STYLES_UNSUPPORTED)
    };
    // A new style.
    let (source, mut e, _) = open_pub("gen/formatting.pub").unwrap();
    new_style(&mut e, "Quote", None, |_| {});
    assert!(says(&source, &e));
    // A built-in changed.
    let (source, mut e, _) = open_pub("gen/formatting.pub").unwrap();
    let mut s = e.doc().styles[0].clone();
    s.size_pt = Some(11.0);
    e.execute(Command::ModifyStyle { style: s }).unwrap();
    assert!(says(&source, &e));
    // A style applied to a paragraph.
    let (source, mut e, _) = open_pub("gen/formatting.pub").unwrap();
    let h1 = id_of(&e, "Heading 1");
    let (page, shape) = e
        .doc()
        .pages
        .iter()
        .enumerate()
        .find_map(|(i, p)| p.shapes.iter().find(|s| s.is_text_box()).map(|s| (i, s.id)))
        .unwrap();
    e.execute(Command::ApplyStyle { page, id: shape, cell: None, range: 0..0, style: h1 }).unwrap();
    assert!(says(&source, &e));
    // ... and undoing it brings the file back to saveable.
    e.undo();
    assert!(!says(&source, &e));
}

/// More files, when `KERNPAGE_EXTRA_SAMPLES` has them (research 2026-11-28 style samples under
/// `styles/`): a custom style with a base, and the paragraphs that use it.
#[test]
fn the_research_style_samples_read_when_present() {
    let Some(dir) = std::env::var_os("KERNPAGE_EXTRA_SAMPLES") else { return };
    let dir = std::path::Path::new(&dir).join("styles");
    let Ok(bytes) = std::fs::read(dir.join("b2c-apply-child.pub")) else {
        eprintln!("skipped: styles/b2c-apply-child.pub");
        return;
    };
    let src = pub_format::read_bytes(&bytes).unwrap();
    let model = from_pub_flowed("t.pub", &src, &[]);
    assert_eq!(model.styles.len(), 38);
    let child = model.styles.iter().find(|s| s.name == "Child").unwrap();
    let base = model.styles.iter().find(|s| s.name == "MyStyle").unwrap();
    assert_eq!(child.base, Some(base.id));
    assert!(!child.builtin);
    let r = styles::resolve(&model.styles, child.id);
    assert_eq!((r.font.as_str(), r.size_pt, r.bold), ("Arial", 20.0, true));
    assert!(styles::paragraphs_of(&model).any(|p| p.style == child.id));
}

/// Hand tool, not a test: writes the document the style screenshots are taken of to the path in
/// `KERNPAGE_STYLE_SHOT_DOC` (run with `--ignored`).
#[test]
#[ignore = "writes a file for screenshots"]
fn write_the_screenshot_document() {
    let Some(path) = std::env::var_os("KERNPAGE_STYLE_SHOT_DOC") else { return };
    let texts = [
        "Grace Alone",
        "Ephesians 2:8-9",
        "For by grace are ye saved through faith; and that not of yourselves: it is the gift of God.",
        "Not of works, lest any man should boast.",
        "Three things to remember",
        "Grace is a gift, never a wage.",
    ];
    let mut e = doc_with(texts.iter().map(|t| Paragraph::plain(t)).collect());
    let title_base = id_of(&e, "Title");
    let title = new_style(&mut e, "Sermon Title", Some(title_base), |s| {
        s.size_pt = Some(30.0);
        s.bold = Some(true);
        s.align = Some(Align::Center);
        s.color = Some(kernpage_core::Rgb(0x1F, 0x3A, 0x5F));
    });
    let body_base = id_of(&e, "Body Text");
    let scripture = new_style(&mut e, "Scripture", Some(body_base), |s| {
        s.italic = Some(true);
        s.left_pt = Some(24.0);
        s.size_pt = Some(12.0);
    });
    let h2 = id_of(&e, "Heading 2");
    let body = id_of(&e, "Body Text");
    let id = shape_id(&e);
    let at = |e: &mut Editor, n: usize, style: StyleId| {
        let start: usize = texts[..n].iter().map(|t| t.chars().count() + 1).sum();
        e.execute(Command::ApplyStyle { page: 0, id, cell: None, range: start..start, style }).unwrap();
    };
    at(&mut e, 0, title);
    at(&mut e, 1, h2);
    at(&mut e, 2, scripture);
    at(&mut e, 3, scripture);
    at(&mut e, 4, h2);
    at(&mut e, 5, body);
    // A bigger box so every line shows.
    let mut d = e.doc().clone();
    d.pages[0].shapes[0].rect = Rect::new(914_400, 914_400, 5_486_400, 4_114_800);
    std::fs::write(path, write_kern(&d).unwrap()).unwrap();
}
