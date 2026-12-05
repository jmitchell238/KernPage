//! Page backgrounds (spec 4Y) read from the Publisher-saved `samples/gen/bg-*.pub`.

use pub_format::{Background, Color, Document, PictureFormat};

fn doc(name: &str) -> Document {
    pub_format::read_bytes(&kernpage_samples::read(&format!("gen/bg-{name}.pub"))).unwrap()
}

fn page_bg(name: &str, page: usize) -> Option<Background> {
    doc(name).pages[page].background.clone()
}

fn solid(color: Color, transparency: f32) -> Option<Background> {
    Some(Background::Solid {
        color,
        transparency,
    })
}

#[kernpage_samples::test]
fn none_and_removed_have_no_background() {
    assert_eq!(page_bg("none", 0), None);
    assert_eq!(page_bg("removed", 0), None);
}

#[kernpage_samples::test]
fn solid_colours_scheme_colour_and_transparency() {
    assert_eq!(page_bg("solid-red", 0), solid(Color::Rgb(255, 0, 0), 0.0));
    assert_eq!(
        page_bg("solid-blue", 0),
        solid(Color::Rgb(0x20, 0x70, 0xC0), 0.0)
    );
    assert_eq!(page_bg("solid-scheme", 0), solid(Color::Scheme(1), 0.0));
    assert_eq!(
        page_bg("solid-transp", 0),
        solid(Color::Rgb(0, 255, 0), 0.5)
    );
}

#[kernpage_samples::test]
fn gradients_keep_colours_angle_and_focus() {
    assert_eq!(
        page_bg("gradient-horiz", 0),
        Some(Background::Gradient {
            fore: Color::Rgb(255, 0, 0),
            back: Color::Rgb(0, 0, 255),
            angle_deg: 0.0,
            focus: 100
        })
    );
    assert_eq!(
        page_bg("gradient-vert", 0),
        Some(Background::Gradient {
            fore: Color::Rgb(255, 255, 0),
            back: Color::Rgb(255, 0, 255),
            angle_deg: -90.0,
            focus: 100
        })
    );
}

#[kernpage_samples::test]
fn pattern_picture_and_texture_carry_their_bitmaps() {
    match page_bg("pattern", 0) {
        Some(Background::Pattern { fore, back, blip }) => {
            // The back colour is not stored (white, scheme colour 7).
            assert_eq!((fore, back), (Color::Rgb(0, 0, 0), Color::Scheme(7)));
            assert_eq!(blip.format, PictureFormat::Other(7));
            // The 5 % pattern: a few fore pixels in an 8 x 8 cell.
            let (w, h, fore) = pub_format::background::pattern_mask(&blip.bytes).unwrap();
            assert_eq!((w, h, fore.iter().filter(|&&f| f).count()), (8, 8, 2));
        }
        other => panic!("not a pattern: {other:?}"),
    }
    for (name, tiled) in [("picture", false), ("texture", true)] {
        let blip = match (page_bg(name, 0), tiled) {
            (Some(Background::Picture { blip }), false)
            | (Some(Background::Tiled { blip }), true) => blip,
            (other, _) => panic!("{name}: {other:?}"),
        };
        assert_eq!(blip.format, PictureFormat::Png, "{name}");
        assert!(blip.bytes.starts_with(b"\x89PNG"), "{name}");
    }
}

#[kernpage_samples::test]
fn background_shape_is_not_an_ordinary_shape() {
    for name in [
        "solid-red",
        "gradient-horiz",
        "picture",
        "master-solid",
        "two-pages",
    ] {
        let d = doc(name);
        assert!(d.pages.iter().all(|p| p.shapes.is_empty()), "{name}");
        assert!(d.masters.iter().all(|m| m.shapes.is_empty()), "{name}");
    }
    // A plain page-sized rectangle stays a shape and gives no background.
    let d = doc("control-rect");
    assert_eq!(d.pages[0].shapes.len(), 1);
    assert_eq!(d.pages[0].background, None);
}

#[kernpage_samples::test]
fn master_and_page_backgrounds_are_kept_apart() {
    let light = solid(Color::Rgb(0xFF, 0xFF, 0x80), 0.0);
    let d = doc("master-solid");
    assert_eq!(d.masters[0].background, light);
    assert_eq!(d.pages[0].background, None);
    let both = doc("master-and-page");
    assert_eq!(both.masters[0].background, light);
    assert_eq!(both.pages[0].background, solid(Color::Rgb(255, 0, 0), 0.0));
    assert_eq!(both.pages[1].background, None);
    assert_eq!(both.pages[1].master, both.pages[0].master);
}

#[kernpage_samples::test]
fn each_page_has_its_own_background() {
    assert_eq!(page_bg("two-pages", 0), solid(Color::Rgb(255, 0, 0), 0.0));
    assert_eq!(page_bg("two-pages", 1), solid(Color::Rgb(0, 0, 255), 0.0));
}
