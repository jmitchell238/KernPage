//! `kernpage fill <template.kern> --data <file> --out <result.kern> [--pdf <result.pdf>] [--open]`:
//! the headless mode other programs use to make a filled publication (docs/spec/DATA-FILL.md).

use kernpage_core::data::DataSource;
use std::path::PathBuf;

pub const EXIT_ARGS: i32 = 1;
pub const EXIT_TEMPLATE: i32 = 2;
pub const EXIT_DATA: i32 = 3;
pub const EXIT_OUTPUT: i32 = 4;

pub const USAGE: &str = "usage: kernpage fill <template.kern> --data <file.csv> --out <result.kern> [--pdf <result.pdf>] [--open]";

pub struct FillArgs {
    pub template: PathBuf,
    pub data: PathBuf,
    pub out: PathBuf,
    pub pdf: Option<PathBuf>,
    pub open: bool,
}

/// A failure: the exit code and the one line for stderr.
pub struct Failure(pub i32, pub String);

pub fn parse(args: impl Iterator<Item = String>) -> Result<FillArgs, Failure> {
    let bad = |m: String| Failure(EXIT_ARGS, format!("error: {m}; {USAGE}"));
    let (mut template, mut data, mut out, mut pdf, mut open) = (None, None, None, None, false);
    let mut args = args;
    while let Some(a) = args.next() {
        let mut value = |n: &str| args.next().ok_or_else(|| bad(format!("{n} needs a value")));
        match a.as_str() {
            "--data" => data = Some(PathBuf::from(value("--data")?)),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--pdf" => pdf = Some(PathBuf::from(value("--pdf")?)),
            "--open" => open = true,
            s if s.starts_with("--") => return Err(bad(format!("unknown option {s}"))),
            s if template.is_none() => template = Some(PathBuf::from(s)),
            s => return Err(bad(format!("unexpected argument {s}"))),
        }
    }
    Ok(FillArgs {
        template: template.ok_or_else(|| bad("the template is missing".into()))?,
        data: data.ok_or_else(|| bad("--data is missing".into()))?,
        out: out.ok_or_else(|| bad("--out is missing".into()))?,
        pdf,
        open,
    })
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Make the filled publication and write the files. Warnings go to stderr as they are found.
pub fn run(a: &FillArgs) -> Result<(), Failure> {
    let tpl_err = |m: String| Failure(EXIT_TEMPLATE, one_line(&format!("error: template {}: {m}", a.template.display())));
    let bytes = std::fs::read(&a.template).map_err(|e| tpl_err(e.to_string()))?;
    let mut doc = kernpage_core::native::read_kern(&bytes).map_err(|e| tpl_err(e.to_string()))?;

    let data_err = |m: String| Failure(EXIT_DATA, one_line(&format!("error: data {}: {m}", a.data.display())));
    let source = DataSource::open(&a.data.to_string_lossy()).map_err(data_err)?;
    if source.rows.is_empty() {
        return Err(data_err("the file has no rows".into()));
    }

    for name in doc.prepare_for_fill(&source.columns) {
        eprintln!("warning: unknown field \"{name}\"");
    }
    let rows = source.included_rows();
    let mut filled = if doc.has_repeat_rows() {
        doc.filled_copy(&source, &rows, rows[0])
    } else {
        doc.merged_copy(&source, &rows)
    };
    let stem = a.out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    filled.name = if stem.is_empty() { "Filled".to_owned() } else { stem };

    let out_err = |p: &PathBuf, m: String| Failure(EXIT_OUTPUT, one_line(&format!("error: cannot write {}: {m}", p.display())));
    let kern = kernpage_core::native::write_kern(&filled).map_err(|e| out_err(&a.out, e.to_string()))?;
    kernpage_core::native::write_file_checked(&a.out, &kern, false).map_err(|e| out_err(&a.out, e))?;
    if let Some(pdf) = &a.pdf {
        let dirs = pub2pdf::default_font_dirs();
        let bytes = std::panic::catch_unwind(move || kernpage_core::export_pdf(&filled, dirs))
            .map_err(|_| out_err(pdf, "the PDF could not be created".into()))?;
        std::fs::write(pdf, bytes).map_err(|e| out_err(pdf, e.to_string()))?;
    }
    Ok(())
}
