//! Page backgrounds written into `samples/gen/bg-none.pub` (spec 4Y) and compared with the files
//! Publisher 2021 saved for the same change: the same Contents objects and items, and the same
//! Escher stream byte for byte.

use pub_format::{master_surface, Background, Color, Document, Streams};
use pub_write::{add_page, set_background};

fn sample(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("gen/bg-{name}.pub"))
}

fn solid(r: u8, g: u8, b: u8) -> Background {
    Background::Solid {
        color: Color::Rgb(r, g, b),
        transparency: 0.0,
    }
}

/// Every Contents object with its kind, parent and items, except the save counter (item 60 of
/// the settings object, which Publisher bumps on every save).
fn dump(bytes: &[u8]) -> Vec<String> {
    let streams = Streams::from_cfb(bytes).unwrap();
    let c = pub_format::contents::Contents::parse(&streams.contents).unwrap();
    c.objects
        .iter()
        .map(|o| {
            let items: Vec<_> = c
                .decode(o)
                .unwrap()
                .into_iter()
                .filter(|i| !(o.kind == 68 && i.id == 60))
                .collect();
            format!(
                "{} kind {} parent {:?}: {items:?}",
                o.number, o.kind, o.parent
            )
        })
        .collect()
}

fn escher(bytes: &[u8]) -> Vec<u8> {
    Streams::from_cfb(bytes).unwrap().escher
}

fn same_as_publisher(written: &[u8], expected: &str) {
    let want = sample(expected);
    assert_eq!(dump(written), dump(&want), "{expected}: Contents");
    assert_eq!(escher(written), escher(&want), "{expected}: Escher");
}

fn read(bytes: &[u8]) -> Document {
    pub_format::read_bytes(bytes).unwrap()
}

#[kernpage_samples::test]
fn solid_colours_equal_publishers() {
    let none = sample("none");
    for (name, bg) in [
        ("solid-red", solid(255, 0, 0)),
        ("solid-blue", solid(0x20, 0x70, 0xC0)),
        (
            "solid-scheme",
            Background::Solid {
                color: Color::Scheme(1),
                transparency: 0.0,
            },
        ),
        (
            "solid-transp",
            Background::Solid {
                color: Color::Rgb(0, 255, 0),
                transparency: 0.5,
            },
        ),
    ] {
        let out = set_background(&none, 0, Some(&bg)).unwrap();
        same_as_publisher(&out, name);
        assert_eq!(read(&out).pages[0].background, Some(bg), "{name}");
    }
}

#[kernpage_samples::test]
fn gradients_equal_publishers() {
    let none = sample("none");
    for (name, bg) in [
        (
            "gradient-horiz",
            Background::Gradient {
                fore: Color::Rgb(255, 0, 0),
                back: Color::Rgb(0, 0, 255),
                angle_deg: 0.0,
                focus: 100,
            },
        ),
        (
            "gradient-vert",
            Background::Gradient {
                fore: Color::Rgb(255, 255, 0),
                back: Color::Rgb(255, 0, 255),
                angle_deg: -90.0,
                focus: 100,
            },
        ),
    ] {
        let out = set_background(&none, 0, Some(&bg)).unwrap();
        same_as_publisher(&out, name);
        assert_eq!(read(&out).pages[0].background, Some(bg), "{name}");
    }
}

#[kernpage_samples::test]
fn master_background_equals_publishers() {
    let bg = solid(0xFF, 0xFF, 0x80);
    let out = set_background(&sample("none"), master_surface(0), Some(&bg)).unwrap();
    same_as_publisher(&out, "master-solid");
    let d = read(&out);
    assert_eq!(d.masters[0].background, Some(bg));
    assert_eq!(d.pages[0].background, None);
}

#[kernpage_samples::test]
fn two_pages_each_get_their_own() {
    let two = add_page(&sample("none"), Some(0)).unwrap();
    let out = set_background(&two, 0, Some(&solid(255, 0, 0))).unwrap();
    let out = set_background(&out, 1, Some(&solid(0, 0, 255))).unwrap();
    let d = read(&out);
    assert_eq!(d.pages[0].background, Some(solid(255, 0, 0)));
    assert_eq!(d.pages[1].background, Some(solid(0, 0, 255)));
    // The page the editor adds is a blank one: it does not share the background of the last page.
    let three = add_page(&out, Some(1)).unwrap();
    let d = read(&three);
    assert_eq!(d.pages.len(), 3);
    assert_eq!(d.pages[2].background, None);
    assert_eq!(d.pages[1].background, Some(solid(0, 0, 255)));
}

#[kernpage_samples::test]
fn master_and_page_equal_publishers() {
    let two = add_page(&sample("none"), Some(0)).unwrap();
    let out = set_background(&two, master_surface(0), Some(&solid(0xFF, 0xFF, 0x80))).unwrap();
    let out = set_background(&out, 0, Some(&solid(255, 0, 0))).unwrap();
    let d = read(&out);
    assert_eq!(d.masters[0].background, Some(solid(0xFF, 0xFF, 0x80)));
    assert_eq!(d.pages[0].background, Some(solid(255, 0, 0)));
    assert_eq!(d.pages[1].background, None);
    let want = read(&sample("master-and-page"));
    assert_eq!(d.masters[0].background, want.masters[0].background);
    assert_eq!(escher(&out), escher(&sample("master-and-page")));
}

#[kernpage_samples::test]
fn removing_equals_publishers() {
    let red = set_background(&sample("none"), 0, Some(&solid(255, 0, 0))).unwrap();
    let out = set_background(&red, 0, None).unwrap();
    same_as_publisher(&out, "removed");
    assert_eq!(read(&out).pages[0].background, None);
    // Removing from a page that has none changes nothing.
    assert_eq!(
        set_background(&sample("none"), 0, None).unwrap(),
        sample("none")
    );
}

#[kernpage_samples::test]
fn changing_edits_the_fill_in_place() {
    let red = set_background(&sample("none"), 0, Some(&solid(255, 0, 0))).unwrap();
    let blue = set_background(&red, 0, Some(&solid(0x20, 0x70, 0xC0))).unwrap();
    same_as_publisher(&blue, "solid-blue");
    // Solid to gradient and back.
    let grad = Background::Gradient {
        fore: Color::Rgb(255, 0, 0),
        back: Color::Rgb(0, 0, 255),
        angle_deg: 0.0,
        focus: 100,
    };
    let g = set_background(&blue, 0, Some(&grad)).unwrap();
    same_as_publisher(&g, "gradient-horiz");
    let back = set_background(&g, 0, Some(&solid(255, 0, 0))).unwrap();
    same_as_publisher(&back, "solid-red");
}

#[kernpage_samples::test]
fn pictures_textures_and_patterns_survive_unchanged() {
    for name in ["picture", "texture", "pattern"] {
        let src = sample(name);
        let bg = read(&src).pages[0].background.clone();
        assert!(bg.is_some(), "{name}");
        // Saving the same background back is a no-op.
        assert_eq!(set_background(&src, 0, bg.as_ref()).unwrap(), src, "{name}");
        // Another page-level change keeps it: remove it, or replace it with a colour.
        let out = set_background(&src, 0, Some(&solid(255, 0, 0))).unwrap();
        assert_eq!(
            read(&out).pages[0].background,
            Some(solid(255, 0, 0)),
            "{name}"
        );
        let gone = set_background(&src, 0, None).unwrap();
        assert_eq!(read(&gone).pages[0].background, None, "{name}");
    }
    // Writing a picture background is not supported yet.
    let pic = read(&sample("picture")).pages[0]
        .background
        .clone()
        .unwrap();
    assert!(set_background(&sample("none"), 0, Some(&pic)).is_err());
}

#[kernpage_samples::test]
fn deleting_a_page_removes_its_background() {
    let two = add_page(&sample("none"), Some(0)).unwrap();
    let out = set_background(&two, 1, Some(&solid(0, 0, 255))).unwrap();
    let out = pub_write::delete_page(&out, 1).unwrap();
    let d = read(&out);
    assert_eq!(d.pages.len(), 1);
    assert_eq!(d.pages[0].background, None);
    // The reader sees no stray shape either.
    assert!(d.pages[0].shapes.is_empty());
}

#[kernpage_samples::test]
fn missing_surface_is_an_error() {
    assert!(set_background(&sample("none"), 7, Some(&solid(1, 2, 3))).is_err());
}

/// The four anchor values of the background shape (the client anchor right after the header the
/// writer and Publisher use for it).
fn background_anchor(bytes: &[u8]) -> Vec<i32> {
    let e = escher(bytes);
    let at = e
        .windows(8)
        .position(|w| w == [0xAA, 0x01, 0x10, 0xF0, 0x1C, 0, 0, 0])
        .expect("a background anchor");
    // The block is `1c 00 00 00` then four items `n 20 <i32>`.
    (0..4)
        .map(|i| {
            i32::from_le_bytes(
                e[at + 8 + 4 + 6 * i + 2..at + 8 + 4 + 6 * i + 6]
                    .try_into()
                    .unwrap(),
            )
        })
        .collect()
}

#[kernpage_samples::test]
fn a_page_size_change_keeps_the_background_covering_the_page() {
    let blank = pub_write::new_publication(&pub_write::NewPublication::letter(1)).unwrap();
    let red = set_background(&blank, 0, Some(&solid(255, 0, 0))).unwrap();
    assert_eq!(
        background_anchor(&red),
        vec![-3_886_200, -5_029_200, 3_886_200, 5_029_200]
    );
    let wide = pub_write::set_page_size(&red, 10_058_400, 7_772_400).unwrap();
    assert_eq!(
        background_anchor(&wide),
        vec![-5_029_200, -3_886_200, 5_029_200, 3_886_200]
    );
    assert_eq!(read(&wide).pages[0].background, Some(solid(255, 0, 0)));
}
