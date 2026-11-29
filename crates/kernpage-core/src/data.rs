//! Data-driven publishing: a data source (a comma- or tab-separated text file), data fields in
//! text, and the copies a publication makes from the rows (research 2026-11-28).
//!
//! The source keeps the path, the column names and the rows read from the file (a cache, written
//! to a `.kern` file only when `embed_rows` is set). A data field is a run whose `field` is
//! [`Field::Data`]: its text is the code `«name»`; with values shown it is the value of that
//! column in the active row.

use crate::model::{Field, Paragraph, Run, Shape, ShapeKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// The two text layouts a data file can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataFormat {
    /// Comma-separated values (RFC 4180).
    Csv,
    /// Tab-separated text.
    Tab,
}

impl DataFormat {
    /// The name a `.kern` file stores.
    pub fn name(self) -> &'static str {
        match self {
            DataFormat::Csv => "csv",
            DataFormat::Tab => "tab",
        }
    }

    pub fn from_name(s: &str) -> Option<DataFormat> {
        match s {
            "csv" => Some(DataFormat::Csv),
            "tab" => Some(DataFormat::Tab),
            _ => None,
        }
    }

    fn delimiter(self) -> char {
        match self {
            DataFormat::Csv => ',',
            DataFormat::Tab => '\t',
        }
    }
}

/// What a data file holds: a header row of column names and the rows below it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataTable {
    pub columns: Vec<String>,
    /// Every row has exactly `columns.len()` cells.
    pub rows: Vec<Vec<String>>,
}

/// Split `text` into records of cells (RFC 4180: quoted cells may hold the delimiter, quotes
/// written twice, and line breaks). A line break is CRLF, LF or a lone CR. A line with no
/// cell text at all is skipped.
fn records(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false; // inside a quoted cell
    let mut was_quoted = false; // the cell began with a quote
    let mut chars = text.chars().peekable();
    let mut end_record = |row: &mut Vec<String>, cell: &mut String, was_quoted: &mut bool| {
        row.push(std::mem::take(cell));
        let blank = row.len() == 1 && row[0].is_empty() && !*was_quoted;
        *was_quoted = false;
        let r = std::mem::take(row);
        if !blank {
            out.push(r);
        }
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() && !was_quoted => {
                quoted = true;
                was_quoted = true;
            }
            c if c == delim => {
                row.push(std::mem::take(&mut cell));
                was_quoted = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                end_record(&mut row, &mut cell, &mut was_quoted);
            }
            '\n' => end_record(&mut row, &mut cell, &mut was_quoted),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() || was_quoted {
        end_record(&mut row, &mut cell, &mut was_quoted);
    }
    out
}

/// Read delimited text: the first record names the columns, the others are rows (padded with
/// empty cells or cut to the column count). A byte-order mark is ignored.
pub fn parse_delimited(text: &str, format: DataFormat) -> DataTable {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut recs = records(text, format.delimiter()).into_iter();
    let Some(head) = recs.next() else {
        return DataTable::default();
    };
    let columns: Vec<String> = head.into_iter().map(|c| c.trim().to_owned()).collect();
    let n = columns.len();
    let rows = recs
        .map(|mut r| {
            r.resize(n, String::new());
            r
        })
        .collect();
    DataTable { columns, rows }
}

pub fn parse_csv(text: &str) -> DataTable {
    parse_delimited(text, DataFormat::Csv)
}

pub fn parse_tab(text: &str) -> DataTable {
    parse_delimited(text, DataFormat::Tab)
}

/// Decode a file's bytes: UTF-8 (with or without a byte-order mark) or UTF-16 with a mark;
/// anything else is read as UTF-8 with bad bytes replaced.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(b) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&u);
    }
    if let Some(b) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// The layout of a data file: by extension (`.csv` comma; `.tsv` and `.tab` tab); for other
/// names (`.txt`) the first line decides: more tabs than commas means tab-separated.
pub fn detect_format(path: &str, text: &str) -> DataFormat {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "csv" => DataFormat::Csv,
        "tsv" | "tab" => DataFormat::Tab,
        _ => {
            let first = text.trim_start_matches('\u{feff}').lines().next().unwrap_or("");
            let tabs = first.matches('\t').count();
            if tabs > first.matches(',').count() {
                DataFormat::Tab
            } else {
                DataFormat::Csv
            }
        }
    }
}

/// Read the data file at `path`.
pub fn read_file(path: &str) -> Result<(DataFormat, DataTable), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{e}"))?;
    let text = decode_text(&bytes);
    let format = detect_format(path, &text);
    let table = parse_delimited(&text, format);
    if table.columns.is_empty() {
        return Err("The file has no column names in its first line.".to_owned());
    }
    Ok((format, table))
}

/// The data source of a publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataSource {
    /// The file the rows come from (full path).
    pub path: String,
    pub format: DataFormat,
    /// Column names in file order.
    pub columns: Vec<String>,
    /// The rows last read from the file (or embedded in a `.kern` file).
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
    /// Indexes of the rows left out of copies.
    #[serde(default)]
    pub excluded: BTreeSet<usize>,
    /// Write the rows into a `.kern` file instead of reading them from `path` again.
    #[serde(default)]
    pub embed_rows: bool,
    /// The file could not be read when the source was last loaded (the fields show codes).
    #[serde(default)]
    pub missing: bool,
}

impl DataSource {
    /// A source with the contents of `table`.
    pub fn from_table(path: &str, format: DataFormat, table: DataTable) -> DataSource {
        DataSource {
            path: path.to_owned(),
            format,
            columns: table.columns,
            rows: table.rows,
            excluded: BTreeSet::new(),
            embed_rows: false,
            missing: false,
        }
    }

    /// Read the file at `path`.
    pub fn open(path: &str) -> Result<DataSource, String> {
        let (format, table) = read_file(path)?;
        Ok(DataSource::from_table(path, format, table))
    }

    /// A source known only by its path and column names (a file that is not there): fields
    /// keep their codes.
    pub fn without_rows(path: &str, columns: Vec<String>) -> DataSource {
        let format = detect_format(path, "");
        DataSource {
            path: path.to_owned(),
            format,
            columns,
            rows: Vec::new(),
            excluded: BTreeSet::new(),
            embed_rows: false,
            missing: true,
        }
    }

    /// Try to read the rows of a source known by path and columns: when the file is there and
    /// has these columns the rows are loaded; otherwise the source stays `missing`.
    pub fn load_rows(&mut self) {
        match read_file(&self.path) {
            Ok((format, table)) => {
                self.format = format;
                self.columns = table.columns;
                self.rows = table.rows;
                self.missing = false;
                let n = self.rows.len();
                self.excluded.retain(|&i| i < n);
            }
            Err(_) => self.missing = true,
        }
    }

    /// The file name for display.
    pub fn file_name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
    }

    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == name)
    }

    /// The value of column `name` in row `row`; empty when the row or column is missing.
    pub fn value(&self, row: usize, name: &str) -> &str {
        self.column_index(name)
            .and_then(|c| self.rows.get(row).and_then(|r| r.get(c)))
            .map_or("", String::as_str)
    }

    /// Indexes of the rows not excluded, in file order.
    pub fn included_rows(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|i| !self.excluded.contains(i)).collect()
    }

    /// Whether `columns` and `path` are what a `.pub` file would record (rows and exclusions
    /// are not part of it).
    pub fn same_link(&self, other: &DataSource) -> bool {
        self.path == other.path && self.columns == other.columns
    }
}

/// Whether a `.pub` file needs a tab-separated copy of this source: Publisher reads only
/// tab-separated `.txt` and `.tab` files as real columns (research 2026-11-28, section 1). A
/// source that could not be read is left alone (its path is what the file says).
pub fn needs_tab_copy(src: &DataSource) -> bool {
    if src.missing {
        return false;
    }
    let ext = Path::new(&src.path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    src.format != DataFormat::Tab || !matches!(ext.as_str(), "txt" | "tab")
}

/// Where the tab-separated copy of the data file at `path` goes: `<name>.kernpage.txt` beside it.
pub fn tab_copy_path(path: &str) -> String {
    let p = Path::new(path);
    let stem = p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let name = format!("{stem}.kernpage.txt");
    match p.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join(name).to_string_lossy().into_owned(),
        _ => name,
    }
}

/// The path a `.pub` file records for this source: the file itself, or its tab-separated copy.
pub fn pub_path(src: &DataSource) -> String {
    if needs_tab_copy(src) {
        tab_copy_path(&src.path)
    } else {
        src.path.clone()
    }
}

/// The source as a tab-separated file: the column names, then the rows (a tab or line break
/// inside a value becomes a space).
pub fn tab_text(src: &DataSource) -> String {
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let line = |cells: &[String]| cells.iter().map(|c| clean(c)).collect::<Vec<_>>().join("\t");
    let mut out = line(&src.columns);
    out.push_str("\r\n");
    for row in &src.rows {
        out.push_str(&line(row));
        out.push_str("\r\n");
    }
    out
}

/// Write the tab-separated copy of a data file (left alone when it already holds this text).
pub fn write_data_copy(path: &str, text: &str) -> Result<(), String> {
    // UTF-16 with a byte-order mark: Publisher 2021 reads that with every character right, and
    // stops answering when it opens a UTF-8 file that has letters outside ASCII.
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    if std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

/// The text a data field's run shows when its code is drawn.
pub fn field_code(name: &str) -> String {
    format!("\u{ab}{name}\u{bb}")
}

fn is_data(r: &Run) -> bool {
    matches!(r.field, Some(Field::Data(_)))
}

/// Whether any run of `paragraphs` is a data field.
pub fn has_data_fields(paragraphs: &[Paragraph]) -> bool {
    paragraphs.iter().flat_map(|p| &p.runs).any(is_data)
}

/// The names of the data fields of `paragraphs`, in reading order.
pub fn field_names(paragraphs: &[Paragraph]) -> Vec<String> {
    paragraphs
        .iter()
        .flat_map(|p| &p.runs)
        .filter_map(|r| match &r.field {
            Some(Field::Data(n)) => Some(n.clone()),
            _ => None,
        })
        .collect()
}

/// `paragraphs` with each data field showing its value in `row` (empty when the row or column
/// is missing). With `plain` the fields become ordinary text. `None` when there is no data
/// field.
pub fn fill_paragraphs(paragraphs: &[Paragraph], source: &DataSource, row: usize, plain: bool) -> Option<Vec<Paragraph>> {
    if !has_data_fields(paragraphs) {
        return None;
    }
    let mut out = paragraphs.to_vec();
    for r in out.iter_mut().flat_map(|p| p.runs.iter_mut()) {
        if let Some(Field::Data(name)) = &r.field {
            r.text = source.value(row, name).to_owned();
            if plain {
                r.field = None;
            }
        }
    }
    if plain {
        for p in &mut out {
            p.runs = crate::text::normalize_runs(&p.runs);
        }
    }
    Some(out)
}

impl Shape {
    /// A copy whose data fields show their values in `row` of `source` (see
    /// [`fill_paragraphs`]); `None` when the shape has no data field. Text boxes and table
    /// cells are looked at.
    pub fn with_data_values(&self, source: &DataSource, row: usize, plain: bool) -> Option<Shape> {
        match &self.kind {
            ShapeKind::TextBox { paragraphs } => {
                let paragraphs = fill_paragraphs(paragraphs, source, row, plain)?;
                let mut s = self.clone();
                s.kind = ShapeKind::TextBox { paragraphs };
                Some(s)
            }
            ShapeKind::Table { cells, .. } => {
                if !cells.iter().any(|c| has_data_fields(&c.paragraphs)) {
                    return None;
                }
                let mut s = self.clone();
                if let ShapeKind::Table { cells, .. } = &mut s.kind {
                    for c in cells {
                        if let Some(p) = fill_paragraphs(&c.paragraphs, source, row, plain) {
                            c.paragraphs = p;
                        }
                    }
                }
                Some(s)
            }
            _ => None,
        }
    }

    /// The data field names used in this shape's text.
    pub fn data_field_names(&self) -> Vec<String> {
        match &self.kind {
            ShapeKind::TextBox { paragraphs } => field_names(paragraphs),
            ShapeKind::Table { cells, .. } => cells.iter().flat_map(|c| field_names(&c.paragraphs)).collect(),
            _ => Vec::new(),
        }
    }
}

/// Make the data fields of `paragraphs` match what they show: a data-field run whose text is
/// not exactly its code (typing or formatting went into it) turns back into plain text.
pub(crate) fn repair_field_runs(runs: &mut [Run]) {
    for r in runs {
        if let Some(Field::Data(name)) = &r.field {
            if r.text != field_code(name) {
                r.field = None;
            }
        }
    }
}

impl crate::model::Document {
    /// Every data field name in the document's pages and masters, in order.
    pub fn data_field_names(&self) -> Vec<String> {
        self.pages
            .iter()
            .flat_map(|p| p.shapes.iter())
            .chain(self.masters.iter().flat_map(|m| m.all_shapes()))
            .flat_map(Shape::data_field_names)
            .collect()
    }

    /// A new document with the pages of this one repeated once per row of `rows` (indexes
    /// into the data source's rows), each copy showing that row's values as plain text. The
    /// result has no data source. Master pages and sections are kept; linked text boxes become
    /// ordinary text boxes (each copy's text is its own).
    pub fn merged_copy(&self, source: &DataSource, rows: &[usize]) -> crate::model::Document {
        let stride = self
            .pages
            .iter()
            .flat_map(|p| p.shapes.iter())
            .chain(self.masters.iter().flat_map(|m| m.all_shapes()))
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            + 1;
        let mut pages = Vec::new();
        for (k, &row) in rows.iter().enumerate() {
            let offset = k as u64 * stride;
            for p in &self.pages {
                let mut page = p.clone();
                page.id = crate::model::new_page_id();
                page.duplicate_of = None;
                for s in &mut page.shapes {
                    if let Some(filled) = s.with_data_values(source, row, true) {
                        *s = filled;
                    }
                    s.id += offset;
                    s.group = s.group.map(|g| g + offset);
                }
                pages.push(page);
            }
        }
        let mut doc = crate::model::Document::new("Publication", pages);
        doc.masters = self.masters.clone();
        doc.sections = self.sections.clone();
        doc.styles = self.styles.clone();
        doc.default_line = self.default_line;
        doc.repair_next_id();
        doc
    }
}
