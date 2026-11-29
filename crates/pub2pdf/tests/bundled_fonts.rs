//! The open fonts that ship with KernPage (`assets/fonts`, `fonts` next to the program) are found
//! by the default font folders, in addition to the Windows ones.

use pub2pdf::{bundled_font_dirs, default_font_dirs, Fonts};

#[test]
fn the_bundled_folders_are_part_of_the_default_font_folders() {
    // Another test may set KERNPAGE_FONT_DIRS in this process, so look at the function that
    // does not read it, and at the default list when it is not set.
    let bundled = bundled_font_dirs();
    assert!(
        bundled.iter().any(|d| d.ends_with("lilita-one")),
        "debug builds search <repo>/assets/fonts: {bundled:?}"
    );
    if std::env::var_os(pub2pdf::FONT_DIRS_ENV).is_none() {
        let all = default_font_dirs();
        for d in &bundled {
            assert!(all.contains(d), "{d:?} missing from {all:?}");
        }
    }
}

#[test]
fn lilita_one_fredoka_and_caprasimo_are_found_without_installing_them() {
    let db = Fonts::scan(&bundled_font_dirs());
    for family in ["Lilita One", "Caprasimo", "Fredoka"] {
        let f = db.find(family, false, false).unwrap_or_else(|| panic!("{family} not found"));
        assert!(f.embeddable, "{family} may be embedded in a PDF");
    }
}

#[test]
fn the_font_folder_override_still_replaces_the_defaults() {
    // The override is read by default_font_dirs only; a folder list given to scan is used as it is.
    let db = Fonts::scan(&[std::path::PathBuf::from("/nonexistent/fonts")]);
    assert!(db.find("Lilita One", false, false).is_none());
}

#[test]
fn every_bundled_font_has_its_licence_next_to_it() {
    for dir in bundled_font_dirs() {
        let has_font = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).any(|e| {
            e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("ttf"))
        });
        if has_font {
            let ofl = std::fs::read_to_string(dir.join("OFL.txt")).unwrap_or_else(|_| panic!("no OFL.txt in {dir:?}"));
            assert!(ofl.contains("SIL OPEN FONT LICENSE Version 1.1"), "{dir:?}");
        }
    }
}
