//! Ruler guides written into `samples/gen/guide-none.pub` (spec 4T.12) and compared with the files
//! Publisher 2021 saved for the same guides: the same Contents objects and items.

use pub_format::GuideAxis::{Horizontal, Vertical};
use pub_format::{master_surface, RulerGuide, Streams};
use pub_write::{add_page, set_ruler_guides};

const PT: u32 = 12_700;

fn sample(name: &str) -> Vec<u8> {
    kernpage_samples::read(&format!("gen/guide-{name}.pub"))
}

fn g(axis: pub_format::GuideAxis, pt: f64) -> RulerGuide {
    RulerGuide {
        axis,
        position_emu: (pt * f64::from(PT)) as u32,
    }
}

/// Every Contents object with its kind, parent and items, except the save counter.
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
            format!("{} kind {} parent {:?}: {items:?}", o.number, o.kind, o.parent)
        })
        .collect()
}

fn guides(bytes: &[u8], surface: usize) -> Vec<RulerGuide> {
    let doc = pub_format::read_bytes(bytes).unwrap();
    doc.surface(surface).unwrap().ruler_guides.clone()
}

/// Our file and Publisher's agree object for object, and read back the same.
fn same_as_publisher(ours: &[u8], name: &str) {
    let theirs = sample(name);
    assert_eq!(dump(ours), dump(&theirs), "{name}");
    let (a, b) = (pub_format::read_bytes(ours).unwrap(), pub_format::read_bytes(&theirs).unwrap());
    assert_eq!(
        a.pages.iter().map(|p| p.ruler_guides.clone()).collect::<Vec<_>>(),
        b.pages.iter().map(|p| p.ruler_guides.clone()).collect::<Vec<_>>()
    );
    assert_eq!(
        a.masters.iter().map(|p| p.ruler_guides.clone()).collect::<Vec<_>>(),
        b.masters.iter().map(|p| p.ruler_guides.clone()).collect::<Vec<_>>()
    );
}

#[kernpage_samples::test]
fn one_guide_matches_publisher() {
    let out = set_ruler_guides(&sample("none"), 0, &[g(Vertical, 144.0)]).unwrap();
    same_as_publisher(&out, "type1");
    let out = set_ruler_guides(&sample("none"), 0, &[g(Horizontal, 216.0)]).unwrap();
    same_as_publisher(&out, "type2");
}

#[kernpage_samples::test]
fn several_guides_match_publisher_whatever_the_order() {
    let want = [
        g(Horizontal, 300.0),
        g(Vertical, 400.0),
        g(Vertical, 100.0),
        g(Horizontal, 50.0),
        g(Vertical, 250.5),
    ];
    let out = set_ruler_guides(&sample("none"), 0, &want).unwrap();
    same_as_publisher(&out, "multi");
    let edges = [g(Horizontal, 792.0), g(Vertical, 612.0), g(Vertical, 0.0)];
    same_as_publisher(&set_ruler_guides(&sample("none"), 0, &edges).unwrap(), "edges");
}

#[kernpage_samples::test]
fn master_guides_match_publisher() {
    let out = set_ruler_guides(&sample("none"), master_surface(0), &[g(Vertical, 72.0), g(Horizontal, 180.0)]).unwrap();
    same_as_publisher(&out, "master");
}

#[kernpage_samples::test]
fn second_page_guides_match_publisher() {
    let two = add_page(&sample("none"), Some(0)).unwrap();
    let out = set_ruler_guides(&two, 1, &[g(Vertical, 288.0), g(Horizontal, 144.0)]).unwrap();
    assert_eq!(guides(&out, 1), vec![g(Vertical, 288.0), g(Horizontal, 144.0)]);
    assert!(guides(&out, 0).is_empty());
    // Object for object with Publisher's own two-page file with the same guides.
    same_as_publisher(&out, "page2");
}

#[kernpage_samples::test]
fn move_and_remove_round_trip() {
    let one = set_ruler_guides(&sample("none"), 0, &[g(Vertical, 100.0)]).unwrap();
    let moved = set_ruler_guides(&one, 0, &[g(Vertical, 300.0)]).unwrap();
    assert_eq!(guides(&moved, 0), vec![g(Vertical, 300.0)]);
    // The same guides as Publisher's moved file (which numbers its guide object one higher), and
    // the same file as writing the new position directly.
    assert_eq!(guides(&sample("moved"), 0), guides(&moved, 0));
    assert_eq!(dump(&moved), dump(&set_ruler_guides(&sample("none"), 0, &[g(Vertical, 300.0)]).unwrap()));
    // More guides, then back to fewer, then none: the file is the blank again.
    let many = set_ruler_guides(&moved, 0, &[g(Vertical, 300.0), g(Horizontal, 20.0), g(Horizontal, 30.0)]).unwrap();
    assert_eq!(guides(&many, 0).len(), 3);
    let fewer = set_ruler_guides(&many, 0, &[g(Horizontal, 30.0)]).unwrap();
    assert_eq!(guides(&fewer, 0), vec![g(Horizontal, 30.0)]);
    let none = set_ruler_guides(&fewer, 0, &[]).unwrap();
    assert_eq!(dump(&none), dump(&sample("none")));
    assert!(guides(&none, 0).is_empty());
}

#[kernpage_samples::test]
fn unchanged_guides_return_the_same_bytes() {
    let input = sample("multi");
    let same = guides(&input, 0);
    assert_eq!(set_ruler_guides(&input, 0, &same).unwrap(), input);
    let blank = sample("none");
    assert_eq!(set_ruler_guides(&blank, 0, &[]).unwrap(), blank);
}

#[kernpage_samples::test]
fn guides_on_one_surface_leave_the_others_alone() {
    let a = set_ruler_guides(&sample("none"), 0, &[g(Vertical, 10.0)]).unwrap();
    let b = set_ruler_guides(&a, master_surface(0), &[g(Horizontal, 20.0)]).unwrap();
    assert_eq!(guides(&b, 0), vec![g(Vertical, 10.0)]);
    assert_eq!(guides(&b, master_surface(0)), vec![g(Horizontal, 20.0)]);
    // Removing the page's guides keeps the master's.
    let c = set_ruler_guides(&b, 0, &[]).unwrap();
    assert!(guides(&c, 0).is_empty());
    assert_eq!(guides(&c, master_surface(0)), vec![g(Horizontal, 20.0)]);
    // Margins are still read from the layout guides.
    assert_eq!(pub_format::read_bytes(&c).unwrap().margins_emu, pub_format::read_bytes(&sample("none")).unwrap().margins_emu);
}

#[kernpage_samples::test]
fn a_new_page_has_no_guides_and_deleting_a_page_removes_its_guides() {
    let a = set_ruler_guides(&sample("none"), 0, &[g(Vertical, 10.0)]).unwrap();
    let two = add_page(&a, Some(0)).unwrap();
    assert_eq!(guides(&two, 0), vec![g(Vertical, 10.0)]);
    assert!(guides(&two, 1).is_empty());
    let both = set_ruler_guides(&two, 1, &[g(Horizontal, 99.0)]).unwrap();
    // Deleting page 1 (index 0) drops its guide object; page 2 keeps its own.
    let one = pub_write::delete_page(&both, 0).unwrap();
    assert_eq!(guides(&one, 0), vec![g(Horizontal, 99.0)]);
    assert_eq!(pub_format::read_bytes(&one).unwrap().pages.len(), 1);
    // And the guides can still be edited afterwards.
    let again = set_ruler_guides(&one, 0, &[]).unwrap();
    assert!(guides(&again, 0).is_empty());
}
