//! Page and master backgrounds (spec 4Y): the editor command (one undo step), what a page shows,
//! saving into a `.pub` (new and existing files) and the `.kern` file.

use kernpage_core::native::{read_kern, write_kern};
use kernpage_core::{
    from_pub_flowed, master_surface, BgColor, Command, Document, Editor, MasterPage,
    PageBackground, PictureFormat, Rgb, SaveSource,
};
use pub_format::{Background, Color};

fn editor() -> Editor {
    Editor::new(Document::blank("t", 7_772_400, 10_058_400))
}

fn red() -> PageBackground {
    PageBackground::solid(BgColor::rgb(Rgb(255, 0, 0)))
}

fn accent() -> PageBackground {
    PageBackground::Solid {
        color: BgColor::scheme(1, Rgb(0x20, 0x70, 0xC0)),
        transparency: 0.25,
    }
}

fn fade() -> PageBackground {
    PageBackground::Gradient {
        fore: BgColor::rgb(Rgb(255, 0, 0)),
        back: BgColor::rgb(Rgb(0, 0, 255)),
        angle_deg: -90.0,
    }
}

fn set(e: &mut Editor, page: usize, bg: Option<PageBackground>) {
    e.execute(Command::SetPageBackground {
        page,
        background: bg,
    })
    .unwrap();
}

fn reopen(bytes: &[u8]) -> (SaveSource, Editor) {
    let parsed = pub_format::read_bytes(bytes).unwrap();
    let breaks = pub2pdf::chain_breaks(&parsed, &pub2pdf::Options::default());
    let model = from_pub_flowed("t.pub", &parsed, &breaks);
    (
        SaveSource::new(bytes.to_vec(), &parsed, &model, &breaks),
        Editor::new(model),
    )
}

fn manifest(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut m = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("manifest.json").unwrap(), &mut m).unwrap();
    m
}

#[test]
fn the_command_is_one_undo_step_and_a_no_change_is_none() {
    let mut e = editor();
    assert!(!e.can_undo());
    set(&mut e, 0, Some(red()));
    assert_eq!(e.doc().pages[0].background, Some(red()));
    assert_eq!(e.undo_label(), Some("Page Background"));
    // Setting the same thing again makes no step.
    let revision = e.revision();
    set(&mut e, 0, Some(red()));
    assert_eq!(e.revision(), revision);
    set(&mut e, 0, Some(fade()));
    e.undo();
    assert_eq!(e.doc().pages[0].background, Some(red()));
    e.undo();
    assert_eq!(e.doc().pages[0].background, None);
    e.redo();
    e.redo();
    assert_eq!(e.doc().pages[0].background, Some(fade()));
    set(&mut e, 0, None);
    assert_eq!(e.doc().pages[0].background, None);
    assert!(e
        .execute(Command::SetPageBackground {
            page: 9,
            background: None
        })
        .is_err());
}

#[test]
fn a_page_shows_its_own_background_else_its_masters() {
    let mut e = editor();
    e.execute(Command::EnsureMaster).unwrap();
    e.execute(Command::InsertPage { after: 0 }).unwrap();
    set(&mut e, master_surface(0, false), Some(accent()));
    assert_eq!(e.doc().masters[0].background, Some(accent()));
    assert_eq!(e.doc().shown_background(0), Some(&accent()));
    set(&mut e, 0, Some(red()));
    assert_eq!(e.doc().shown_background(0), Some(&red()));
    assert_eq!(e.doc().shown_background(1), Some(&accent()));
    // A page that ignores its master shows only its own.
    e.execute(Command::ApplyMaster {
        pages: vec![1],
        master: None,
    })
    .unwrap();
    assert_eq!(e.doc().shown_background(1), None);
    // Undo works on the master too.
    e.undo();
    set(&mut e, master_surface(0, false), None);
    assert_eq!(e.doc().masters[0].background, None);
    e.undo();
    assert_eq!(e.doc().masters[0].background, Some(accent()));
}

#[test]
fn a_new_publication_saves_page_and_master_backgrounds() {
    let mut e = editor();
    e.execute(Command::EnsureMaster).unwrap();
    set(&mut e, 0, Some(accent()));
    set(&mut e, master_surface(0, false), Some(fade()));
    let src = SaveSource::for_new(e.doc()).unwrap();
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let parsed = pub_format::read_bytes(&bytes).unwrap();
    assert_eq!(
        parsed.pages[0].background,
        Some(Background::Solid {
            color: Color::Scheme(1),
            transparency: 0.25
        })
    );
    assert_eq!(
        parsed.masters[0].background,
        Some(Background::Gradient {
            fore: Color::Rgb(255, 0, 0),
            back: Color::Rgb(0, 0, 255),
            angle_deg: -90.0,
            focus: 100
        })
    );
}

#[kernpage_samples::test]
fn an_existing_file_gets_changes_and_removals_in_place() {
    let none = kernpage_samples::read("gen/bg-none.pub");
    let (src, mut e) = reopen(&none);
    assert_eq!(e.doc().pages[0].background, None);
    set(&mut e, 0, Some(red()));
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    assert_eq!(plan.backgrounds.len(), 1);
    let (src2, mut e2) = reopen(&bytes);
    assert_eq!(e2.doc().pages[0].background, Some(red()));
    // Saving again without a change plans nothing.
    assert!(src2.plan(e2.doc()).is_empty());
    set(&mut e2, 0, None);
    let (bytes2, _) = src2.build(e2.doc()).unwrap();
    assert_eq!(reopen(&bytes2).1.doc().pages[0].background, None);

    // Publisher's own file: a scheme colour keeps its slot.
    let (srcs, mut es) = reopen(&kernpage_samples::read("gen/bg-solid-scheme.pub"));
    assert_eq!(
        es.doc().pages[0]
            .background
            .as_ref()
            .map(|b| matches!(b, PageBackground::Solid { color, .. } if color.scheme == Some(1))),
        Some(true)
    );
    set(&mut es, 0, Some(fade()));
    let (b, _) = srcs.build(es.doc()).unwrap();
    assert_eq!(reopen(&b).1.doc().pages[0].background, Some(fade()));
}

#[kernpage_samples::test]
fn masters_and_two_pages_of_publishers_files_open_and_save_back() {
    let (src, mut e) = reopen(&kernpage_samples::read("gen/bg-master-and-page.pub"));
    let d = e.doc();
    assert_eq!(
        d.masters[0].background,
        Some(PageBackground::solid(BgColor::rgb(Rgb(0xFF, 0xFF, 0x80))))
    );
    assert_eq!(d.pages[0].background, Some(red()));
    assert_eq!(d.pages[1].background, None);
    assert_eq!(d.shown_background(1), d.masters[0].background.as_ref());
    // Nothing changed: nothing to write.
    assert!(src.plan(e.doc()).is_empty());
    set(&mut e, 1, Some(fade()));
    set(&mut e, master_surface(0, false), None);
    let (bytes, plan) = src.build(e.doc()).unwrap();
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (_, e2) = reopen(&bytes);
    assert_eq!(e2.doc().pages[0].background, Some(red()));
    assert_eq!(e2.doc().pages[1].background, Some(fade()));
    assert_eq!(e2.doc().masters[0].background, None);
}

#[kernpage_samples::test]
fn pictures_textures_and_patterns_are_kept_when_unchanged_and_replaced_by_a_colour() {
    for name in ["picture", "texture", "pattern"] {
        let bytes = kernpage_samples::read(&format!("gen/bg-{name}.pub"));
        let (src, mut e) = reopen(&bytes);
        let bg = e.doc().pages[0].background.clone().expect(name);
        // Pictures and textures can be written by the editor now; a pattern cannot.
        assert_eq!(bg.is_writable(), name != "pattern", "{name}");
        // Opened and saved without a change: no change planned, the file keeps its picture.
        assert!(src.plan(e.doc()).is_empty(), "{name}");
        // A kept background goes through .kern too.
        let kern = write_kern(e.doc()).unwrap();
        assert_eq!(
            read_kern(&kern).unwrap().pages[0].background,
            Some(bg.clone()),
            "{name}"
        );
        // Replacing it with a colour writes the colour.
        set(&mut e, 0, Some(red()));
        let (out, plan) = src.build(e.doc()).unwrap();
        assert!(
            plan.unsupported.is_empty(),
            "{name}: {:?}",
            plan.unsupported
        );
        assert_eq!(
            reopen(&out).1.doc().pages[0].background,
            Some(red()),
            "{name}"
        );
    }
    // Choosing a pattern is reported, never written wrongly.
    let (src, mut e) = reopen(&kernpage_samples::read("gen/bg-none.pub"));
    let pat = reopen(&kernpage_samples::read("gen/bg-pattern.pub"))
        .1
        .doc()
        .pages[0]
        .background
        .clone()
        .unwrap();
    set(&mut e, 0, Some(pat));
    assert!(!src.plan(e.doc()).unsupported.is_empty());
}

fn background_of_sample(name: &str) -> PageBackground {
    reopen(&kernpage_samples::read(&format!("gen/bg-{name}.pub")))
        .1
        .doc()
        .pages[0]
        .background
        .clone()
        .unwrap()
}

#[kernpage_samples::test]
fn a_picture_or_tiled_background_is_saved_into_a_file_and_reopens_the_same() {
    for name in ["picture", "texture"] {
        let bg = background_of_sample(name);
        let (src, mut e) = reopen(&kernpage_samples::read("gen/bg-none.pub"));
        set(&mut e, 0, Some(bg.clone()));
        let plan = src.plan(e.doc());
        assert!(plan.unsupported.is_empty(), "{name}: {:?}", plan.unsupported);
        assert_eq!(plan.backgrounds.len(), 1, "{name}");
        let (bytes, _) = src.build(e.doc()).unwrap();
        let (src2, mut e2) = reopen(&bytes);
        assert_eq!(e2.doc().pages[0].background, Some(bg.clone()), "{name}");
        // Saved again without a change: nothing to write; then removed again.
        assert!(src2.plan(e2.doc()).is_empty(), "{name}");
        set(&mut e2, 0, None);
        let (gone, _) = src2.build(e2.doc()).unwrap();
        assert_eq!(reopen(&gone).1.doc().pages[0].background, None, "{name}");
        // .kern keeps the picture too.
        let kern = write_kern(e.doc()).unwrap();
        assert_eq!(read_kern(&kern).unwrap().pages[0].background, Some(bg), "{name}");
    }
}

#[kernpage_samples::test]
fn a_metafile_picture_background_is_reported_not_written() {
    let (src, mut e) = reopen(&kernpage_samples::read("gen/bg-none.pub"));
    set(
        &mut e,
        0,
        Some(PageBackground::Picture {
            data: std::sync::Arc::new(vec![1, 2, 3]),
            format: kernpage_core::PictureFormat::Wmf,
        }),
    );
    assert!(!src.plan(e.doc()).unsupported.is_empty());
}

#[kernpage_samples::test]
fn a_duplicated_page_carries_the_background_and_saves_with_it() {
    for name in ["solid-red", "picture", "texture", "pattern"] {
        let (src, mut e) = reopen(&kernpage_samples::read(&format!("gen/bg-{name}.pub")));
        let bg = e.doc().pages[0].background.clone().expect(name);
        e.execute(Command::DuplicatePage { page: 0 }).unwrap();
        assert_eq!(e.doc().pages[1].background, Some(bg.clone()), "{name}");
        let plan = src.plan(e.doc());
        assert!(plan.unsupported.is_empty(), "{name}: {:?}", plan.unsupported);
        // The writer copies the background itself: no background step is planned.
        assert!(plan.backgrounds.is_empty(), "{name}");
        let (bytes, _) = src.build(e.doc()).unwrap();
        let d = reopen(&bytes).1;
        assert_eq!(d.doc().pages.len(), 2, "{name}");
        assert_eq!(d.doc().pages[0].background, Some(bg.clone()), "{name}");
        assert_eq!(d.doc().pages[1].background, Some(bg), "{name}");
    }
    // Changing the copy's background afterwards writes the change on top of the copy.
    let (src, mut e) = reopen(&kernpage_samples::read("gen/bg-picture.pub"));
    e.execute(Command::DuplicatePage { page: 0 }).unwrap();
    set(&mut e, 1, Some(red()));
    let (bytes, _) = src.build(e.doc()).unwrap();
    let d = reopen(&bytes).1;
    assert_eq!(d.doc().pages[1].background, Some(red()));
    assert_eq!(d.doc().pages[0].background, Some(background_of_sample("picture")));
}


fn red_picture_shape() -> kernpage_core::Shape {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/assets/red4x3.png"),
    )
    .unwrap();
    kernpage_core::Shape::new(
        kernpage_core::Rect::new(914_400, 914_400, 1_219_200, 914_400),
        kernpage_core::ShapeKind::Picture {
            data: std::sync::Arc::new(bytes),
            format: PictureFormat::Png,
            file: Some(kernpage_core::PictureFile { name: "red4x3.png".into(), modified: Some(132_000_000_000_000_000) }),
        },
    )
}

#[test]
fn apply_picture_background_moves_the_picture_into_the_background_in_one_undo_step() {
    for tiled in [false, true] {
        let mut e = editor();
        set(&mut e, 0, Some(red()));
        let id = e.execute(Command::AddShape { page: 0, shape: red_picture_shape() }).unwrap()[0];
        let shapes_before = e.doc().pages[0].shapes.len();
        e.execute(Command::ApplyPictureBackground { page: 0, id, tiled }).unwrap();
        assert_eq!(e.doc().pages[0].shapes.len(), shapes_before - 1);
        match (&e.doc().pages[0].background, tiled) {
            (Some(PageBackground::Tiled { format, .. }), true)
            | (Some(PageBackground::Picture { format, .. }), false) => {
                assert_eq!(*format, PictureFormat::Png)
            }
            (other, _) => panic!("{tiled}: {other:?}"),
        }
        e.undo();
        assert_eq!(e.doc().pages[0].shapes.len(), shapes_before);
        assert_eq!(e.doc().pages[0].background, Some(red()), "the old background is back");
        e.redo();
        assert!(e.doc().pages[0].shapes.iter().all(|s| s.id != id));
    }
}

#[test]
fn apply_picture_background_refuses_anything_but_a_picture() {
    let mut e = editor();
    let rect = e
        .execute(Command::AddShape {
            page: 0,
            shape: kernpage_core::Shape::new(
                kernpage_core::Rect::new(0, 0, 914_400, 914_400),
                kernpage_core::ShapeKind::Rectangle,
            ),
        })
        .unwrap()[0];
    assert!(e.execute(Command::ApplyPictureBackground { page: 0, id: rect, tiled: false }).is_err());
    assert!(e.execute(Command::ApplyPictureBackground { page: 0, id: 999, tiled: false }).is_err());
    assert!(e.execute(Command::ApplyPictureBackground { page: 5, id: rect, tiled: false }).is_err());
    assert_eq!(e.doc().pages[0].background, None);
}

#[test]
fn apply_picture_background_works_on_a_master_too() {
    let mut e = editor();
    e.execute(Command::EnsureMaster).unwrap();
    let s = master_surface(0, false);
    let id = e.execute(Command::AddShape { page: s, shape: red_picture_shape() }).unwrap()[0];
    e.execute(Command::ApplyPictureBackground { page: s, id, tiled: true }).unwrap();
    assert!(matches!(e.doc().masters[0].background, Some(PageBackground::Tiled { .. })));
    assert_eq!(e.doc().pages[0].background, None, "the page itself is untouched");
    e.undo();
    assert_eq!(e.doc().masters[0].background, None);
}

#[kernpage_samples::test]
fn an_applied_picture_is_saved_as_the_background_and_leaves_the_file_without_the_picture() {
    // A picture saved into a file, then applied as the background: the file has the picture once.
    let (src, mut e) = reopen(&kernpage_samples::read("gen/bg-none.pub"));
    let id = e.execute(Command::AddShape { page: 0, shape: red_picture_shape() }).unwrap()[0];
    let (bytes, _) = src.build(e.doc()).unwrap();
    assert_eq!(pub_format::read_bytes(&bytes).unwrap().pages[0].shapes.iter().filter(|s| s.picture.is_some()).count(), 1);
    let (src, mut e) = reopen(&bytes);
    let id = e.doc().pages[0]
        .shapes
        .iter()
        .find(|s| matches!(s.kind, kernpage_core::ShapeKind::Picture { .. }))
        .map_or(id, |s| s.id);
    e.execute(Command::ApplyPictureBackground { page: 0, id, tiled: false }).unwrap();
    let plan = src.plan(e.doc());
    assert!(plan.unsupported.is_empty(), "{:?}", plan.unsupported);
    let (out, _) = src.build(e.doc()).unwrap();
    let d = pub_format::read_bytes(&out).unwrap();
    assert!(matches!(d.pages[0].background, Some(pub_format::Background::Picture { .. })));
    assert!(d.pages[0].shapes.iter().all(|s| s.picture.is_none()), "the picture left the page");
    let (_, again) = reopen(&out);
    assert!(matches!(again.doc().pages[0].background, Some(PageBackground::Picture { .. })));
    // The same for a publication made in the editor.
    let mut e = editor();
    let id = e.execute(Command::AddShape { page: 0, shape: red_picture_shape() }).unwrap()[0];
    e.execute(Command::ApplyPictureBackground { page: 0, id, tiled: true }).unwrap();
    let new_src = SaveSource::for_new(e.doc()).unwrap();
    let (out, _) = new_src.build(e.doc()).unwrap();
    let d = pub_format::read_bytes(&out).unwrap();
    assert!(matches!(d.pages[0].background, Some(pub_format::Background::Tiled { .. })));
    assert!(d.pages[0].shapes.iter().all(|s| s.picture.is_none()));
}

#[test]
fn kern_keeps_backgrounds_with_version_1_11_only_when_used() {
    let mut e = editor();
    e.execute(Command::EnsureMaster).unwrap();
    set(&mut e, 0, Some(accent()));
    set(&mut e, master_surface(0, false), Some(fade()));
    let bytes = write_kern(e.doc()).unwrap();
    let back = read_kern(&bytes).unwrap();
    assert_eq!(back.pages[0].background, Some(accent()));
    assert_eq!(back.masters[0].background, Some(fade()));
    let m = manifest(&bytes);
    assert!(m.contains("\"format_version\":\"1.11\""), "{m}");
    assert!(m.contains("\"page-background\""), "{m}");
    // A document without a background is not 1.11 and its pages carry no `background` key.
    let plain = write_kern(editor().doc()).unwrap();
    let m = manifest(&plain);
    assert!(
        m.contains("\"format_version\":\"1.0\"") && !m.contains("page-background"),
        "{m}"
    );
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&plain)).unwrap();
    let mut doc = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("document.json").unwrap(), &mut doc).unwrap();
    assert!(!doc.contains("background"), "{doc}");
    // A page without the key (an older file) has none.
    let page: kernpage_core::Page = serde_json::from_str(
        r#"{"id":1,"width_emu":10,"height_emu":10,"margins_emu":{"left":1,"top":1,"right":1,"bottom":1},"shapes":[],"duplicate_of":null}"#,
    )
    .unwrap();
    assert_eq!(page.background, None);
}

#[test]
fn a_new_master_keeps_a_background_it_is_given() {
    let mut m = MasterPage::new('B', kernpage_core::Margins::all(1));
    assert_eq!(m.background, None);
    m.background = Some(red());
    assert_eq!(m.clone(), m);
    let mut other = m.clone();
    other.background = None;
    assert_ne!(m, other);
}
