//! Literal `{{column}}` text turned into data fields (beyond Publisher): a template written
//! by another program can name its columns this way; connecting a data source turns them
//! into real fields. A name that is not a column of the source still becomes a field (it
//! shows its code).

use crate::data::field_code;
use crate::model::*;

/// `paragraphs` with every literal `{{name}}` turned into a data field run (the run keeps the
/// formatting of the text it replaces; spaces inside the braces are ignored). `None` when the
/// text has none.
pub fn literal_to_fields(paragraphs: &[Paragraph]) -> Option<Vec<Paragraph>> {
    let mut changed = false;
    let mut out = paragraphs.to_vec();
    for p in &mut out {
        let chars: Vec<(char, usize)> =
            p.runs.iter().enumerate().flat_map(|(i, r)| r.text.chars().map(move |c| (c, i))).collect();
        // (run the text came from, text, field name)
        let mut pieces: Vec<(usize, String, Option<String>)> = Vec::new();
        let mut plain = String::new();
        let mut plain_run = 0usize;
        let mut i = 0;
        while i < chars.len() {
            let (c, run) = chars[i];
            if c == '{' && chars.get(i + 1).is_some_and(|x| x.0 == '{') {
                let close = (i + 2..chars.len().saturating_sub(1))
                    .find(|&j| chars[j].0 == '}' && chars[j + 1].0 == '}');
                if let Some(j) = close {
                    let name: String = chars[i + 2..j].iter().map(|x| x.0).collect();
                    let name = name.trim();
                    if !name.is_empty() && !name.contains(['{', '}']) {
                        if !plain.is_empty() {
                            pieces.push((plain_run, std::mem::take(&mut plain), None));
                        }
                        pieces.push((run, field_code(name), Some(name.to_owned())));
                        i = j + 2;
                        continue;
                    }
                }
            }
            if !plain.is_empty() && plain_run != run {
                pieces.push((plain_run, std::mem::take(&mut plain), None));
            }
            plain_run = run;
            plain.push(c);
            i += 1;
        }
        if !plain.is_empty() {
            pieces.push((plain_run, plain, None));
        }
        if pieces.iter().any(|x| x.2.is_some()) {
            changed = true;
            let runs: Vec<Run> = pieces
                .into_iter()
                .map(|(run, text, field)| {
                    let mut r = p.runs[run].clone();
                    r.text = text;
                    r.field = field.map(Field::Data);
                    r
                })
                .collect();
            p.runs = crate::text::normalize_runs(&runs);
        }
    }
    changed.then_some(out)
}

impl Shape {
    /// A copy with literal `{{name}}` text turned into data fields in a text box or in table
    /// cells; `None` when there is none.
    pub fn with_literal_fields(&self) -> Option<Shape> {
        match &self.kind {
            ShapeKind::TextBox { paragraphs } => {
                let paragraphs = literal_to_fields(paragraphs)?;
                let mut s = self.clone();
                s.kind = ShapeKind::TextBox { paragraphs };
                Some(s)
            }
            ShapeKind::Table { cells, .. } => {
                if !cells.iter().any(|c| literal_to_fields(&c.paragraphs).is_some()) {
                    return None;
                }
                let mut s = self.clone();
                if let ShapeKind::Table { cells, .. } = &mut s.kind {
                    for c in cells {
                        if let Some(p) = literal_to_fields(&c.paragraphs) {
                            c.paragraphs = p;
                        }
                    }
                }
                Some(s)
            }
            _ => None,
        }
    }
}

/// A shape of a page changed by the conversion: page index, the shape before and after.
pub type LiteralChange = (usize, Shape, Shape);

impl Document {
    /// The changes that turn every literal `{{name}}` of the pages into fields: page index and
    /// the new shape; and the new masters when a master changes.
    pub fn literal_field_changes(&self) -> (Vec<LiteralChange>, Option<Vec<MasterPage>>) {
        let mut pages = Vec::new();
        for (i, p) in self.pages.iter().enumerate() {
            for s in &p.shapes {
                if let Some(n) = s.with_literal_fields() {
                    pages.push((i, s.clone(), n));
                }
            }
        }
        let mut masters = self.masters.clone();
        let mut any = false;
        for m in &mut masters {
            for s in m.shapes.iter_mut().chain(m.left_shapes.iter_mut()) {
                if let Some(n) = s.with_literal_fields() {
                    *s = n;
                    any = true;
                }
            }
        }
        (pages, any.then_some(masters))
    }
}

impl Document {
    /// Prepare a template for a command-line fill: every literal `{{name}}` becomes a data
    /// field, then every data field whose name is not in `columns` turns back into its visible
    /// code text (`«name»`). Returns the unknown names, each once, in order of appearance.
    pub fn prepare_for_fill(&mut self, columns: &[String]) -> Vec<String> {
        for s in self
            .pages
            .iter_mut()
            .flat_map(|p| p.shapes.iter_mut())
            .chain(self.masters.iter_mut().flat_map(|m| m.shapes.iter_mut().chain(m.left_shapes.iter_mut())))
        {
            if let Some(n) = s.with_literal_fields() {
                *s = n;
            }
        }
        let mut unknown: Vec<String> = Vec::new();
        for name in self.data_field_names() {
            if !columns.contains(&name) && !unknown.contains(&name) {
                unknown.push(name);
            }
        }
        if unknown.is_empty() {
            return unknown;
        }
        let strip = |paragraphs: &mut Vec<Paragraph>| {
            for r in paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
                if matches!(&r.field, Some(Field::Data(n)) if !columns.contains(n)) {
                    r.field = None;
                }
            }
        };
        for s in self
            .pages
            .iter_mut()
            .flat_map(|p| p.shapes.iter_mut())
            .chain(self.masters.iter_mut().flat_map(|m| m.shapes.iter_mut().chain(m.left_shapes.iter_mut())))
        {
            match &mut s.kind {
                ShapeKind::TextBox { paragraphs } => strip(paragraphs),
                ShapeKind::Table { cells, .. } => cells.iter_mut().for_each(|c| strip(&mut c.paragraphs)),
                _ => {}
            }
        }
        unknown
    }
}
