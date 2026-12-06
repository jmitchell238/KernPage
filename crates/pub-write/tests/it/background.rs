//! Page backgrounds written into `samples/gen/bg-none.pub` (spec 4Y) and compared with the files
//! Publisher 2021 saved for the same change: the same Contents objects and items, and the same
//! Escher stream byte for byte.

use pub_format::{master_surface, Background, Color, Document, Streams};
use pub_write::{add_page, set_background, set_background_named};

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
    let (a, b) = (dump(written), dump(&want));
    if a != b {
        let n = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        panic!(
            "{expected}: Contents differ at line {n} ({} vs {} objects)\nours: {:.600?}\nwant: {:.600?}",
            a.len(),
            b.len(),
            a.get(n),
            b.get(n)
        );
    }
    assert!(escher(written) == escher(&want), "{expected}: Escher");
}

/// The Escher stream with the last four bytes of the first picture-store entry zeroed: Publisher
/// writes save-to-save garbage there (spec 4C.1.1) and the writer zeros.
fn escher_without_store_garbage(bytes: &[u8]) -> Vec<u8> {
    let mut e = escher(bytes);
    assert_eq!(&e[0x40..0x44], &[0x62, 0, 0x07, 0xF0], "the first store entry");
    e[0x68..0x6C].fill(0);
    e
}

fn same_picture_as_publisher(written: &[u8], expected: &str) {
    let want = sample(expected);
    assert_eq!(dump(written), dump(&want), "{expected}: Contents");
    assert!(
        escher_without_store_garbage(written) == escher_without_store_garbage(&want),
        "{expected}: Escher"
    );
    assert_eq!(delay(written), delay(&want), "{expected}: EscherDelayStm");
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
    // A pattern cannot be written.
    let pat = read(&sample("pattern")).pages[0].background.clone().unwrap();
    assert!(set_background(&sample("none"), 0, Some(&pat)).is_err());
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

fn delay(bytes: &[u8]) -> Vec<u8> {
    Streams::from_cfb(bytes).unwrap().delay
}

#[kernpage_samples::test]
fn picture_and_texture_equal_publishers() {
    let none = sample("none");
    for name in ["picture", "texture"] {
        let want = read(&sample(name)).pages[0].background.clone().unwrap();
        let out = set_background_named(&none, 0, Some(&want), "kernpage-bg-quarters.png").unwrap();
        same_picture_as_publisher(&out, name);
        assert_eq!(read(&out).pages[0].background, Some(want), "{name}");
    }
}

#[kernpage_samples::test]
fn changing_between_picture_texture_colour_and_removing_frees_the_picture() {
    let none = sample("none");
    let pic = read(&sample("picture")).pages[0].background.clone().unwrap();
    let Background::Picture { blip } = pic.clone() else {
        panic!("not a picture")
    };
    let tiled = Background::Tiled { blip };
    let name = "kernpage-bg-quarters";
    let p = set_background_named(&none, 0, Some(&pic), name).unwrap();
    // Picture to texture is the texture file, picture to colour the colour file.
    let t = set_background_named(&p, 0, Some(&tiled), name).unwrap();
    assert_eq!(read(&t).pages[0].background, Some(tiled));
    // The picture was released and taken again: still one entry, the same bytes as before.
    assert_eq!(delay(&t), delay(&p));
    let red = set_background(&t, 0, Some(&solid(255, 0, 0))).unwrap();
    assert_eq!(read(&red).pages[0].background, Some(solid(255, 0, 0)));
    // The picture is gone from the file: no store entry, no delay stream bytes.
    assert!(delay(&red).is_empty());
    assert!(!escher(&red).windows(4).any(|w| w == [0x1F, 0x00, 0x01, 0xF0]));
    // Removing it likewise.
    let gone = set_background(&p, 0, None).unwrap();
    same_as_publisher(&gone, "removed");
    assert!(delay(&gone).is_empty());
    // A colour back to a picture.
    let again = set_background_named(&red, 0, Some(&pic), name).unwrap();
    assert_eq!(read(&again).pages[0].background, Some(pic));
    assert_eq!(delay(&again), delay(&p));
}

#[kernpage_samples::test]
fn the_same_picture_on_two_pages_is_stored_once() {
    let two = add_page(&sample("none"), Some(0)).unwrap();
    let pic = read(&sample("picture")).pages[0].background.clone().unwrap();
    let a = set_background_named(&two, 0, Some(&pic), "a.png").unwrap();
    let b = set_background_named(&a, 1, Some(&pic), "a.png").unwrap();
    assert_eq!(delay(&a), delay(&b), "no second copy of the picture");
    let d = read(&b);
    assert_eq!(d.pages[0].background, Some(pic.clone()));
    assert_eq!(d.pages[1].background, Some(pic));
    // Removing one keeps the picture for the other; removing both frees it.
    let one = set_background(&b, 0, None).unwrap();
    assert_eq!(delay(&one), delay(&a));
    assert_eq!(read(&one).pages[1].background, read(&b).pages[1].background);
    let none = set_background(&one, 1, None).unwrap();
    assert!(delay(&none).is_empty());
}

#[kernpage_samples::test]
fn only_png_and_jpeg_pictures_are_written() {
    let none = sample("none");
    let bad = Background::Picture {
        blip: pub_format::Picture {
            format: pub_format::PictureFormat::Png,
            bytes: b"not a png".to_vec(),
        },
    };
    assert!(set_background(&none, 0, Some(&bad)).is_err());
    let emf = Background::Tiled {
        blip: pub_format::Picture {
            format: pub_format::PictureFormat::Emf,
            bytes: vec![1, 2, 3],
        },
    };
    assert!(set_background(&none, 0, Some(&emf)).is_err());
}

/// Publisher's copy of a duplicated page numbers its objects two higher (it leaves two slots
/// unused); the shape's client data names the background object. Make `want` use our number.
fn with_object_number(mut escher: Vec<u8>, from: u8, to: u8) -> Vec<u8> {
    let pat = [0x0a, 0, 0, 0, 0x01, 0x68, from, 0x01, 0, 0];
    let at = escher.windows(10).position(|w| w == pat).expect("client data");
    escher[at + 6] = to;
    escher
}

#[kernpage_samples::test]
fn duplicating_a_page_copies_its_background() {
    for (src, want) in [("solid-red", "dup-solid"), ("picture", "dup-picture")] {
        let out = pub_write::duplicate_page(&sample(src), 0).unwrap();
        let d = read(&out);
        assert_eq!(d.pages.len(), 2, "{src}");
        let first = read(&sample(src)).pages[0].background.clone();
        assert!(first.is_some());
        assert_eq!(d.pages[0].background, first, "{src}");
        assert_eq!(d.pages[1].background, first, "{src}");
        // The new page has its own kind-1 background object (item 10), a second shape in the
        // drawing with a shape id of its own, and (a picture) one more reference.
        let streams = Streams::from_cfb(&out).unwrap();
        let c = pub_format::contents::Contents::parse(&streams.contents).unwrap();
        let bg_of = |page: u32| {
            let o = c.objects.iter().find(|o| o.number == page).unwrap();
            let it = c.decode(o).unwrap();
            let item = it.iter().find(|i| i.id == 10).expect("item 10");
            format!("{:?}", item.value)
        };
        let (p0, p1) = (d.pages[0].object_number, d.pages[1].object_number);
        assert_ne!(bg_of(p0), bg_of(p1), "{src}: a background object per page");
        let want_bytes = sample(want);
        let ours = escher(&out);
        let theirs = with_object_number(escher(&want_bytes), 0x2e, 0x2c);
        if src == "picture" {
            // Neither file has our zeroed store garbage: compare around it.
            let (mut a, mut b) = (ours.clone(), theirs.clone());
            a[0x68..0x6C].fill(0);
            b[0x68..0x6C].fill(0);
            assert!(a == b, "{src}: Escher");
            assert_eq!(delay(&out), delay(&want_bytes), "{src}: delay");
        } else {
            assert!(ours == theirs, "{src}: Escher");
        }
    }
    // Deleting the copy puts the file back as it was (the picture keeps one reference).
    let dup = pub_write::duplicate_page(&sample("picture"), 0).unwrap();
    let back = pub_write::delete_page(&dup, 1).unwrap();
    assert_eq!(read(&back).pages.len(), 1);
    assert_eq!(read(&back).pages[0].background, read(&sample("picture")).pages[0].background);
    assert_eq!(delay(&back), delay(&sample("picture")));
}

#[kernpage_samples::test]
fn duplicating_a_page_without_a_background_adds_none() {
    let out = pub_write::duplicate_page(&sample("none"), 0).unwrap();
    assert!(read(&out).pages.iter().all(|p| p.background.is_none()));
}
