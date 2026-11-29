//! Writes the built-in Teacher Schedule template as `samples/kern/teacher-schedule-template.kern`.
//! Run: `cargo run -p kernpage-core --example make_teacher_schedule -- samples/kern/teacher-schedule-template.kern`

fn main() {
    let out = std::env::args().nth(1).expect("usage: make_teacher_schedule <out.kern>");
    let bytes = kernpage_core::native::write_kern(&kernpage_core::template::teacher_schedule()).expect("write");
    std::fs::write(out, bytes).expect("save");
}
