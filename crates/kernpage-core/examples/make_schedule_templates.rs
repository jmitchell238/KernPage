//! Writes the five Schedules templates as `.kern` files into a folder.
//! Run: `cargo run -p kernpage-core --example make_schedule_templates -- samples/templates/schedules`

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("usage: make_schedule_templates <folder>"));
    std::fs::create_dir_all(&dir).expect("folder");
    for (file, _name, build) in kernpage_core::schedules::schedule_templates() {
        let bytes = kernpage_core::native::write_kern(&build()).expect("write");
        std::fs::write(dir.join(file), bytes).expect("save");
    }
}
