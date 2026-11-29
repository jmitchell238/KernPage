//! `kernpage fields <template.kern> [--json]`: lists the data fields a template uses
//! (docs/spec/DATA-FILL.md, "Listing fields"). No window opens.

use crate::fill::{Failure, EXIT_ARGS, EXIT_TEMPLATE};
use kernpage_core::{Document, Field, Paragraph, Shape, ShapeKind};
use std::path::PathBuf;

pub const USAGE: &str = "usage: kernpage fields <template.kern> [--json]";

pub struct FieldsArgs {
    pub template: PathBuf,
    pub json: bool,
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<FieldsArgs, Failure> {
    let bad = |m: String| Failure(EXIT_ARGS, format!("error: {m}; {USAGE}"));
    let (mut template, mut json) = (None, false);
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            s if s.starts_with("--") => return Err(bad(format!("unknown option {s}"))),
            s if template.is_none() => template = Some(PathBuf::from(s)),
            s => return Err(bad(format!("unexpected argument {s}"))),
        }
    }
    Ok(FieldsArgs { template: template.ok_or_else(|| bad("the template is missing".into()))?, json })
}

#[derive(Default)]
pub struct Found {
    /// (name, in a repeat row), first-seen order.
    pub fields: Vec<(String, bool)>,
    pub repeat_rows: usize,
    pub group_by: Vec<String>,
}

fn note(out: &mut Found, paras: &[Paragraph], in_repeat: bool) {
    for r in paras.iter().flat_map(|p| p.runs.iter()) {
        if let Some(Field::Data(n)) = &r.field {
            match out.fields.iter_mut().find(|f| &f.0 == n) {
                Some(f) => f.1 |= in_repeat,
                None => out.fields.push((n.clone(), in_repeat)),
            }
        }
    }
}

fn scan_shape(doc: &Document, shape: &Shape, out: &mut Found) {
    let converted = shape.with_literal_fields();
    let shape = converted.as_ref().unwrap_or(shape);
    match &shape.kind {
        ShapeKind::TextBox { paragraphs } => note(out, paragraphs, false),
        ShapeKind::Table { rows, cols, cells, .. } => {
            let rep = doc.table_repeat(shape.id);
            let row = rep.and_then(|r| r.repeat_row).filter(|&row| row < (*rows).max(1));
            if row.is_some() {
                out.repeat_rows += 1;
                if let Some(g) = rep.and_then(|r| r.group_by.clone()).filter(|g| !g.is_empty()) {
                    if !out.group_by.contains(&g) {
                        out.group_by.push(g);
                    }
                }
            }
            let cols = (*cols).max(1) as usize;
            for (i, c) in cells.iter().enumerate() {
                note(out, &c.paragraphs, row.is_some_and(|r| i / cols == r as usize));
            }
        }
        _ => {}
    }
}

/// The fields of `doc` (real field runs and literal `{{name}}` text).
pub fn find(doc: &Document) -> Found {
    let mut out = Found::default();
    for p in &doc.pages {
        for s in &p.shapes {
            scan_shape(doc, s, &mut out);
        }
    }
    for m in &doc.masters {
        for s in m.shapes.iter().chain(m.left_shapes.iter()) {
            scan_shape(doc, s, &mut out);
        }
    }
    out
}

/// The text for stdout.
pub fn run(a: &FieldsArgs) -> Result<String, Failure> {
    let err = |m: String| {
        Failure(EXIT_TEMPLATE, format!("error: template {}: {}", a.template.display(), m.split_whitespace().collect::<Vec<_>>().join(" ")))
    };
    let bytes = std::fs::read(&a.template).map_err(|e| err(e.to_string()))?;
    let doc = kernpage_core::native::read_kern(&bytes).map_err(|e| err(e.to_string()))?;
    let f = find(&doc);
    if a.json {
        let fields: Vec<_> = f.fields.iter().map(|(n, r)| serde_json::json!({"name": n, "inRepeat": r})).collect();
        let v = serde_json::json!({"fields": fields, "repeatRows": f.repeat_rows, "groupBy": f.group_by});
        return Ok(format!("{v}\n"));
    }
    let mut s = String::new();
    for (n, r) in &f.fields {
        s.push_str(n);
        if *r {
            s.push_str("\t(repeat)");
        }
        s.push('\n');
    }
    s.push_str(&format!("{} fields, {} repeat rows\n", f.fields.len(), f.repeat_rows));
    Ok(s)
}
