//! Writing the style sheet (spec 6.3.2): styles added, changed, renamed and deleted, and the
//! style of paragraphs. Every file is read back with `pub-format`.

use pub_format::{Alignment, LineSpacing, StyleDef};
use pub_write::{
    add_text_box, set_paragraph_styles, set_style_sheet, set_story_format_based, story_records,
    CharFormat, CharSpan, LineRule, ParaAlign, ParaBase, ParaSpan, ParaStyleSpan, StyleLook,
    StyleOut,
};

fn blank() -> Vec<u8> {
    kernpage_samples::read("blank.pub")
}

/// The blank publication with a box of three paragraphs.
fn three() -> Vec<u8> {
    add_text_box(&blank(), 0, 72.0, 72.0, 300.0, 300.0, "One\rTwo\rThree").unwrap()
}

fn defs(b: &[u8]) -> Vec<StyleDef> {
    pub_format::read_bytes(b).unwrap().styles
}

/// The style of every paragraph of every shape, page by page.
fn refs(b: &[u8]) -> Vec<Vec<u32>> {
    let d = pub_format::read_bytes(b).unwrap();
    d.pages
        .iter()
        .flat_map(|p| p.shapes.iter())
        .filter(|s| !s.paragraphs.is_empty())
        .map(|s| s.paragraphs.iter().map(|p| p.style).collect())
        .collect()
}

fn look(d: &StyleDef) -> StyleLook {
    StyleLook {
        font: d.font.clone(),
        size_pt: d.size_pt,
        bold: d.bold,
        italic: d.italic,
        underline: d.underline,
        color: d.color.map_or([0, 0, 0], |c| c.to_rgb(None)),
        align: match d.align {
            Alignment::Left => ParaAlign::Left,
            Alignment::Center => ParaAlign::Center,
            Alignment::Right => ParaAlign::Right,
            Alignment::Justify => ParaAlign::Justify,
        },
        before_pt: d.spacing.space_before_pt,
        after_pt: d.spacing.space_after_pt,
        line: match d.spacing.line {
            LineSpacing::Multiple(m) => Some(LineRule::Multiple(m)),
            LineSpacing::Exactly(p) => Some(LineRule::Exactly(p)),
            LineSpacing::Unknown(_) => None,
        },
        left_pt: d.indents.left_pt,
        first_pt: d.indents.first_line_pt,
        right_pt: d.indents.right_pt,
    }
}

/// The sheet as it is, to be edited.
fn outs(b: &[u8]) -> Vec<StyleOut> {
    defs(b)
        .iter()
        .enumerate()
        .map(|(k, d)| StyleOut {
            old: Some(k),
            name: d.name.clone(),
            base: d.base,
            next: d.next,
            look: look(d),
            was: Some(look(d)),
            own_char: d.own_char.clone(),
            own_para: d.own_para.clone(),
        })
        .collect()
}

fn new_style(name: &str, base: Option<usize>, next: usize, look: StyleLook, own_char: &[u16]) -> StyleOut {
    StyleOut {
        old: None,
        name: name.to_owned(),
        base,
        next,
        look,
        was: None,
        own_char: own_char.to_vec(),
        own_para: Vec::new(),
    }
}

const OWN_SIZE: u16 = 0x20C;
const OWN_BOLD: u16 = 0x202;
const OWN_FONT: u16 = 0x224;
const OWN_COLOR: u16 = 0x244;

#[test]
fn the_same_sheet_reads_back_the_same() {
    let b = three();
    let out = set_style_sheet(&b, &outs(&b)).unwrap();
    assert_eq!(defs(&out), defs(&b));
    assert_eq!(refs(&out), refs(&b));
    assert_eq!(
        pub_format::read_bytes(&out).unwrap().stories,
        pub_format::read_bytes(&b).unwrap().stories
    );
}

#[test]
fn a_publication_with_no_text_takes_a_style() {
    let b = blank();
    let mut o = outs(&b);
    let mut l = o[0].look.clone();
    l.size_pt = 22.0;
    o.push(new_style("Big", Some(0), 36, l, &[OWN_SIZE]));
    let out = set_style_sheet(&b, &o).unwrap();
    let d = defs(&out);
    assert_eq!(d.len(), 37);
    assert_eq!((d[36].name.as_str(), d[36].size_pt, d[36].base), ("Big", 22.0, Some(0)));
    assert_eq!(d[36].own_char, vec![OWN_SIZE]);
    // the new text box machinery still works on the result
    let with_text = add_text_box(&out, 0, 72.0, 72.0, 200.0, 50.0, "Hi").unwrap();
    assert_eq!(defs(&with_text).len(), 37);
}

#[test]
fn a_paragraph_is_put_in_a_style_and_back() {
    let b = three();
    let story = pub_format::read_bytes(&b).unwrap().stories.iter().position(|t| t.contains("One")).unwrap();
    let recs = story_records(&b, story).unwrap();
    let p = &recs.paragraphs;
    let spans = [ParaStyleSpan { start: p[1].start, end: p[1].end, style: 35 }];
    let out = set_paragraph_styles(&b, story, &spans).unwrap();
    assert_eq!(refs(&out), vec![vec![0, 35, 0]]);
    // the text and the style sheet are untouched
    assert_eq!(defs(&out), defs(&b));
    let spans = [ParaStyleSpan { start: p[1].start, end: p[1].end, style: 0 }];
    let back = set_paragraph_styles(&out, story, &spans).unwrap();
    assert_eq!(refs(&back), vec![vec![0, 0, 0]]);
    assert_eq!(set_paragraph_styles(&b, story, &[ParaStyleSpan { start: p[0].start, end: p[0].end, style: 0 }]).unwrap().len(), b.len());
}

#[test]
fn a_custom_style_with_a_font_a_colour_and_a_base() {
    let b = three();
    let mut o = outs(&b);
    let mut l = o[0].look.clone();
    l.font = "Arial".into();
    l.size_pt = 14.0;
    l.bold = true;
    l.color = [200, 0, 0];
    l.align = ParaAlign::Center;
    l.after_pt = 9.0;
    let mut s = new_style("MyStyle", Some(0), 36, l, &[OWN_SIZE, OWN_BOLD, OWN_FONT, OWN_COLOR]);
    s.own_para = vec![0x204, 0x213];
    o.push(s);
    let out = set_style_sheet(&b, &o).unwrap();
    let d = defs(&out);
    assert_eq!(d.len(), 37);
    let m = &d[36];
    assert_eq!((m.name.as_str(), m.font.as_str(), m.size_pt, m.bold), ("MyStyle", "Arial", 14.0, true));
    assert_eq!(m.color.map(|c| c.to_rgb(None)), Some([200, 0, 0]));
    assert_eq!((m.align, m.spacing.space_after_pt, m.base, m.next), (Alignment::Center, 9.0, Some(0), 36));
    assert_eq!(m.own_char.len(), 4);
    assert_eq!(m.own_para.len(), 2);
    // every other style is as it was
    assert_eq!(&d[..36], &defs(&b)[..]);
    // and a paragraph can be put in it
    let story = pub_format::read_bytes(&out).unwrap().stories.iter().position(|t| t.contains("One")).unwrap();
    let p = story_records(&out, story).unwrap().paragraphs;
    let out2 = set_paragraph_styles(&out, story, &[ParaStyleSpan { start: p[2].start, end: p[2].end, style: 36 }]).unwrap();
    assert_eq!(refs(&out2), vec![vec![0, 0, 36]]);
    let doc = pub_format::read_bytes(&out2).unwrap();
    let para = doc.pages.iter().flat_map(|p| &p.shapes).find(|s| !s.paragraphs.is_empty()).unwrap().paragraphs[2].clone();
    assert_eq!((para.runs[0].size_pt, para.runs[0].bold, para.alignment), (14.0, true, Alignment::Center));
}

#[test]
fn three_styles_with_bases_and_next_styles() {
    let b = three();
    let mut o = outs(&b);
    let n = o[0].look.clone();
    let mut a = n.clone();
    a.size_pt = 20.0;
    let mut c = a.clone();
    c.italic = true;
    let mut e = c.clone();
    e.size_pt = 9.0;
    o.push(new_style("A", Some(0), 38, a, &[OWN_SIZE]));
    o.push(new_style("B", Some(36), 36, c, &[0x203]));
    o.push(new_style("C", Some(37), 37, e, &[OWN_SIZE]));
    let out = set_style_sheet(&b, &o).unwrap();
    let d = defs(&out);
    assert_eq!(d.len(), 39);
    assert_eq!((d[36].base, d[36].next, d[36].size_pt), (Some(0), 38, 20.0));
    assert_eq!((d[37].base, d[37].next, d[37].italic, d[37].size_pt), (Some(36), 36, true, 20.0));
    assert_eq!((d[38].base, d[38].next, d[38].size_pt, d[38].italic), (Some(37), 37, 9.0, true));
    assert_eq!(&d[..36], &defs(&b)[..]);
}

#[test]
fn modify_a_builtin_and_a_base_with_a_child() {
    let b = three();
    let mut o = outs(&b);
    // Heading 1 (35) gets bigger and bold
    o[35].look.size_pt = 22.0;
    o[35].look.bold = true;
    // a custom style with a child that has its own size
    let n = o[0].look.clone();
    let mut a = n.clone();
    a.size_pt = 14.0;
    let mut child = a.clone();
    child.bold = true;
    o.push(new_style("Base", Some(0), 36, a, &[OWN_SIZE]));
    o.push(new_style("Child", Some(36), 37, child, &[OWN_BOLD]));
    let b1 = set_style_sheet(&b, &o).unwrap();
    let d = defs(&b1);
    assert_eq!((d[35].size_pt, d[35].bold), (22.0, true));
    assert_eq!(&d[1..35], &defs(&b)[1..35]);
    // the base grows: the child follows it
    let mut o2 = outs(&b1);
    o2[36].look.size_pt = 30.0;
    o2[37].look.size_pt = 30.0;
    let b2 = set_style_sheet(&b1, &o2).unwrap();
    let d2 = defs(&b2);
    assert_eq!((d2[36].size_pt, d2[37].size_pt, d2[37].bold), (30.0, 30.0, true));
    assert_eq!(d2[37].own_char, vec![OWN_BOLD]);
    // the child's base is Normal now
    let mut o3 = outs(&b2);
    o3[37].base = Some(0);
    let b3 = set_style_sheet(&b2, &o3).unwrap();
    assert_eq!(defs(&b3)[37].base, Some(0));
}

#[test]
fn a_custom_style_is_renamed_to_a_longer_and_a_shorter_name() {
    let b = three();
    let mut o = outs(&b);
    o.push(new_style("MyStyle", Some(0), 36, o[0].look.clone(), &[]));
    let b1 = set_style_sheet(&b, &o).unwrap();
    let mut o1 = outs(&b1);
    o1[36].name = "A much longer name \u{00e4}\u{4e2d}".into();
    let b2 = set_style_sheet(&b1, &o1).unwrap();
    assert_eq!(defs(&b2)[36].name, "A much longer name \u{00e4}\u{4e2d}");
    let mut o2 = outs(&b2);
    o2[36].name = "S".into();
    let b3 = set_style_sheet(&b2, &o2).unwrap();
    assert_eq!(defs(&b3)[36].name, "S");
    assert_eq!(&defs(&b3)[..36], &defs(&b)[..]);
}

#[test]
fn deleting_styles_renumbers_everything() {
    let b = three();
    let mut o = outs(&b);
    let n = o[0].look.clone();
    o.push(new_style("First", Some(0), 36, n.clone(), &[]));
    o.push(new_style("Second", Some(36), 37, n.clone(), &[]));
    o.push(new_style("Third", Some(37), 36, n, &[]));
    let b1 = set_style_sheet(&b, &o).unwrap();
    let story = pub_format::read_bytes(&b1).unwrap().stories.iter().position(|t| t.contains("One")).unwrap();
    let p = story_records(&b1, story).unwrap().paragraphs;
    let b2 = set_paragraph_styles(
        &b1,
        story,
        &[
            ParaStyleSpan { start: p[0].start, end: p[0].end, style: 36 },
            ParaStyleSpan { start: p[1].start, end: p[1].end, style: 37 },
            ParaStyleSpan { start: p[2].start, end: p[2].end, style: 38 },
        ],
    )
    .unwrap();
    assert_eq!(refs(&b2), vec![vec![36, 37, 38]]);
    // delete the middle one ("Second"): paragraphs of it are Normal, the later one moves down
    let mut o2 = outs(&b2);
    o2.remove(37);
    o2[36].next = 36;
    o2[37].base = Some(36); // Third was based on Second: now on First
    o2[37].next = 36;
    let b3 = set_style_sheet(&b2, &o2).unwrap();
    let d = defs(&b3);
    assert_eq!(d.len(), 38);
    assert_eq!((d[36].name.as_str(), d[37].name.as_str()), ("First", "Third"));
    assert_eq!((d[37].base, d[37].next), (Some(36), 36));
    assert_eq!(refs(&b3), vec![vec![36, 0, 37]]);
    // delete a built-in that a paragraph uses, and the first custom style
    let mut o3 = outs(&b3);
    o3.remove(36);
    o3.remove(35);
    // (Third was based on the deleted First: its base is Normal now and it comes next after itself)
    let last = o3.len() - 1;
    o3[last].base = Some(0);
    o3[last].next = last;
    let b4 = set_style_sheet(&b3, &o3).unwrap();
    let d4 = defs(&b4);
    assert_eq!(d4.len(), 36);
    assert_eq!(d4[35].name, "Third");
    assert_eq!(refs(&b4), vec![vec![0, 0, 35]]);
}

#[test]
fn formatting_goes_on_top_of_the_style() {
    let b = three();
    let mut o = outs(&b);
    let mut l = o[0].look.clone();
    l.size_pt = 18.0;
    l.bold = true;
    l.after_pt = 2.0;
    o.push(new_style("Head", Some(0), 36, l.clone(), &[OWN_SIZE, OWN_BOLD]));
    let b1 = set_style_sheet(&b, &o).unwrap();
    let story = pub_format::read_bytes(&b1).unwrap().stories.iter().position(|t| t.contains("One")).unwrap();
    let p = story_records(&b1, story).unwrap().paragraphs;
    let b2 = set_paragraph_styles(&b1, story, &[ParaStyleSpan { start: p[1].start, end: p[1].end, style: 36 }]).unwrap();
    // paragraph 1 is in the style and asks for exactly its look, plus italic
    let fmt = CharFormat {
        bold: true,
        italic: true,
        underline: false,
        script: pub_format::Script::Normal,
        caps: pub_format::Caps::None,
        size_pt: 18.0,
        font: l.font.clone(),
        color: None,
        scheme_color: None,
        spacing: Default::default(),
    };
    let base = ParaBase { start: p[1].start, end: p[1].end, look: l.clone(), list: None, restyled: true };
    let b3 = set_story_format_based(
        &b2,
        story,
        &[CharSpan { start: p[1].start, end: p[1].end, format: fmt }],
        &[ParaSpan {
            start: p[1].start,
            end: p[1].end,
            align: ParaAlign::Left,
            spacing: Some(pub_write::ParaSpacing { space_before_pt: 0.0, space_after_pt: 2.0, line: Some(LineRule::Multiple(1.19)) }),
        }],
        &[base],
    )
    .unwrap();
    let doc = pub_format::read_bytes(&b3).unwrap();
    let para = doc.pages.iter().flat_map(|p| &p.shapes).find(|s| !s.paragraphs.is_empty()).unwrap().paragraphs[1].clone();
    assert_eq!(para.style, 36);
    let r = &para.runs[0];
    assert_eq!((r.size_pt, r.bold, r.italic), (18.0, true, true));
    assert_eq!(para.spacing.space_after_pt, 2.0);
    // size, bold and spacing came from the style: only italic is in the character record
    let recs = story_records(&b3, story).unwrap();
    let rec = &recs.char_records[recs.runs.iter().find(|r| r.start <= p[1].start && p[1].start < r.end).unwrap().record];
    // (the italic flag and the two language items of the run)
    assert_eq!(rec.len(), 18, "only italic is written on top of the style: {rec:?}");
}

#[test]
fn the_research_samples_survive_an_identity_write_and_a_new_style() {
    for name in [
        "styles/base-text.pub",
        "styles/a2-add-props.pub",
        "styles/a3-add-child.pub",
        "styles/a4-add-two.pub",
        "styles/b2-apply-custom.pub",
        "styles/b2d-apply-second.pub",
        "styles/b2c-apply-child.pub",
        "styles/d2-delete-middle.pub",
        "styles/c3-delete-base.pub",
        "styles/f4-apply-then-direct-par.pub",
        "styles/h1-all-36-styles-applied.pub",
        "gen/formatting.pub",
        "gen/bulletin.pub",
        "two-boxes.pub",
    ] {
        let Some(b) = kernpage_samples::read_opt(name) else {
            println!("skipped: {name}");
            continue;
        };
        let o = outs(&b);
        let same = set_style_sheet(&b, &o).unwrap();
        assert_eq!(defs(&same), defs(&b), "{name}");
        assert_eq!(refs(&same), refs(&b), "{name}");
        // add one style, then delete the last custom style again
        let mut o2 = o.clone();
        let n = o2[0].look.clone();
        let mut l = n.clone();
        l.size_pt += 4.0;
        let k = o2.len();
        o2.push(new_style("Added by KernPage", Some(0), k, l, &[OWN_SIZE]));
        let added = set_style_sheet(&b, &o2).unwrap();
        let d = defs(&added);
        assert_eq!(d.len(), defs(&b).len() + 1, "{name}");
        assert_eq!(&d[..k], &defs(&b)[..], "{name}");
        assert_eq!(refs(&added), refs(&b), "{name}");
        let back = set_style_sheet(&added, &outs(&added)[..k]).unwrap();
        assert_eq!(defs(&back), defs(&b), "{name}");
        assert_eq!(refs(&back), refs(&b), "{name}");
    }
}
