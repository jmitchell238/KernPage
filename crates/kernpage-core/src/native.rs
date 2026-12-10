//! KernPage's own file format, `.kern` (documented in `docs/spec/KERN-FORMAT.md`): a ZIP
//! container holding the document as JSON plus one file per distinct picture. Reading treats
//! the bytes as untrusted: entry count, names, compression and sizes are checked and nothing
//! is ever written to disk.

use crate::model::{media, Document};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The format version this build writes (major.minor).
pub const FORMAT_VERSION: &str = "1.0";
/// The version written when the document has master pages (ids, descriptions, two-page
/// masters and margins of masters; spec KERN-FORMAT.md, "Version 1.1").
pub const FORMAT_VERSION_MASTERS: &str = "1.1";
/// The optional feature named in the manifest of such a file.
pub const FEATURE_MASTER_PAGES: &str = "master-pages";
/// The version written when the document has named text styles (the style sheet and each
/// paragraph's style; spec KERN-FORMAT.md, "Version 1.2").
pub const FORMAT_VERSION_STYLES: &str = "1.2";
/// The optional feature named in the manifest of such a file.
pub const FEATURE_STYLES: &str = "styles";
/// The version written when the document has a data source or data fields (spec
/// KERN-FORMAT.md, "Version 1.3").
pub const FORMAT_VERSION_DATA: &str = "1.3";
/// The optional feature named in the manifest of such a file.
pub const FEATURE_DATA_FIELDS: &str = "data-fields";
/// The version written when a table repeats a row or has spanning cells (spec KERN-FORMAT.md,
/// "Version 1.4").
pub const FORMAT_VERSION_TABLES: &str = "1.4";
/// The optional feature named in the manifest of such a file.
pub const FEATURE_DATA_TABLES: &str = "data-tables";
/// The version written when the document has tab stops, rotated text or rounded rectangles
/// (spec KERN-FORMAT.md, "Version 1.5").
pub const FORMAT_VERSION_POSTER: &str = "1.5";
/// The optional feature named in the manifest of such a file.
pub const FEATURE_POSTER_TEXT: &str = "poster-text";
/// The version written when a run has All Caps or Small Caps, or a box or cell turns its text 270
/// degrees (spec KERN-FORMAT.md, "Version 1.6").
pub const FORMAT_VERSION_CAPS: &str = "1.6";
/// The optional feature named in the manifest of a file with capitals.
pub const FEATURE_CAPS: &str = "caps";
/// The optional feature named in the manifest of a file with text turned 270 degrees.
pub const FEATURE_ROTATE_270: &str = "rotate-270";
/// The version written when a table cell spans several columns (spec KERN-FORMAT.md, "Version
/// 1.7").
pub const FORMAT_VERSION_MERGED: &str = "1.7";
/// The optional feature named in the manifest of a file with cells that span columns.
pub const FEATURE_MERGED_CELLS: &str = "merged-cells";
/// The version written when a text box has its text at the center or bottom (spec KERN-FORMAT.md,
/// "Version 1.8").
pub const FORMAT_VERSION_VALIGN: &str = "1.8";
/// The optional feature named in the manifest of a file with vertically aligned text.
pub const FEATURE_VERTICAL_ALIGN: &str = "vertical-align";
/// The version written when a paragraph has a drop cap (spec KERN-FORMAT.md, "Version 1.9").
pub const FORMAT_VERSION_DROP_CAP: &str = "1.9";
/// The optional feature named in the manifest of a file with drop caps.
pub const FEATURE_DROP_CAP: &str = "drop-cap";
const MAJOR: u32 = 1;
/// The version written when a run has non-default character spacing (spec KERN-FORMAT.md,
/// "Version 1.10").
pub const FORMAT_VERSION_CHAR_SPACING: &str = "1.10";
/// The optional feature named in the manifest of a file with character spacing.
pub const FEATURE_CHAR_SPACING: &str = "char-spacing";
/// The version written when a page or master page has a background (spec KERN-FORMAT.md,
/// "Version 1.11").
pub const FORMAT_VERSION_PAGE_BACKGROUND: &str = "1.11";
/// The optional feature named in the manifest of a file with page backgrounds.
pub const FEATURE_PAGE_BACKGROUND: &str = "page-background";
/// The version written when a page-number section uses the ordinal or word formats (spec
/// KERN-FORMAT.md, "Version 1.12").
pub const FORMAT_VERSION_PAGE_SECTIONS: &str = "1.12";
/// The optional feature named in the manifest of a file with those page-number formats.
pub const FEATURE_PAGE_SECTIONS: &str = "page-sections";
/// The version written when a page or master page has ruler guides (spec KERN-FORMAT.md, "Version
/// 1.13").
pub const FORMAT_VERSION_RULER_GUIDES: &str = "1.13";
/// The optional feature named in the manifest of a file with ruler guides.
pub const FEATURE_RULER_GUIDES: &str = "ruler-guides";
/// The version written when a document has a layout other than one page per sheet (spec
/// KERN-FORMAT.md, "Version 1.14").
pub const FORMAT_VERSION_SHEET_LAYOUT: &str = "1.14";
/// The optional feature named in the manifest of a file with a sheet layout.
pub const FEATURE_SHEET_LAYOUT: &str = "sheet-layout";
/// The version written when the document has summary properties (title, author, ...); KERN-FORMAT.md,
/// "Version 1.15".
pub const FORMAT_VERSION_PROPERTIES: &str = "1.15";
/// The optional feature named in the manifest of a file with summary properties.
pub const FEATURE_PROPERTIES: &str = "properties";
const MINOR: u32 = 15;
pub const MIMETYPE: &str = "application/vnd.kernpage.document+zip";
const DOCUMENT_ENTRY: &str = "document.json";
const IMAGE_DIR: &str = "assets/images/";
/// Most entries a file may hold.
pub const MAX_ENTRIES: usize = 4096;
/// Most bytes all entries may add up to once unpacked (same cap as an opened `.pub`).
pub const MAX_UNCOMPRESSED_BYTES: u64 = 512 << 20;

#[derive(Debug)]
pub enum KernError {
    /// Not a KernPage file at all.
    NotKern,
    /// Made by a newer KernPage (a later major version, or needing a newer reader).
    TooNew(String),
    /// Needs a feature this KernPage does not have.
    Unsupported(String),
    /// Over the entry-count or size limits.
    TooLarge,
    /// Damaged or malformed.
    Damaged(String),
}

impl std::fmt::Display for KernError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KernError::NotKern => write!(f, "this is not a KernPage file"),
            KernError::TooNew(v) => write!(
                f,
                "this file was made by a newer KernPage (file format version {v}); update KernPage to open it"
            ),
            KernError::Unsupported(what) => write!(
                f,
                "this file needs a feature this KernPage does not have (\"{what}\"); update KernPage to open it"
            ),
            KernError::TooLarge => write!(f, "the file is too large to be a KernPage publication"),
            KernError::Damaged(e) => write!(f, "the KernPage file is damaged ({e})"),
        }
    }
}

impl std::error::Error for KernError {}

pub type Result<T> = std::result::Result<T, KernError>;

#[derive(Serialize)]
struct GeneratorOut<'a> {
    application: &'a str,
    version: &'a str,
}

#[derive(Serialize)]
struct ManifestOut<'a> {
    format: &'a str,
    format_version: &'a str,
    minimum_reader_version: &'a str,
    document_id: &'a str,
    generator: GeneratorOut<'a>,
    document: &'a str,
    required_features: Vec<String>,
    optional_features: Vec<String>,
}

#[derive(Deserialize)]
struct ManifestIn {
    #[serde(default)]
    format: String,
    #[serde(default)]
    format_version: String,
    #[serde(default)]
    minimum_reader_version: Option<String>,
    #[serde(default)]
    document_id: String,
    #[serde(default)]
    document: Option<String>,
    #[serde(default)]
    required_features: Vec<String>,
}

fn damaged(e: impl std::fmt::Display) -> KernError {
    KernError::Damaged(e.to_string())
}

/// "1.0" to (1, 0); a missing minor is 0.
fn parse_version(v: &str) -> Option<(u32, u32)> {
    let mut parts = v.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = match parts.next() {
        Some(m) => m.parse().ok()?,
        None => 0,
    };
    Some((major, minor))
}

/// Whether `bytes` start like a `.kern` file: the ZIP signature, then a stored first entry
/// named `mimetype` holding the KernPage type (a cheap check; `read_kern` does the real work).
pub fn is_kern(bytes: &[u8]) -> bool {
    const NAME: &[u8] = b"mimetype";
    let at = 30 + NAME.len();
    bytes.starts_with(b"PK\x03\x04")
        && bytes.get(30..at) == Some(NAME)
        && bytes.get(at..at + MIMETYPE.len()) == Some(MIMETYPE.as_bytes())
}

/// A new random 128-bit document identifier (32 hex digits).
pub fn new_document_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(N.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    // The address of a stack value adds a little more per-process variation.
    let local = 0u8;
    h.update((&local as *const u8 as usize).to_le_bytes());
    let digest = h.finalize();
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether the document has tab stops, rotated text or rounded rectangles (the `.kern` 1.4
/// additions).
pub fn uses_poster_text(doc: &Document) -> bool {
    use crate::model::{Paragraph, ShapeKind};
    let tabs = |ps: &[Paragraph]| ps.iter().any(|p| !p.tabs.is_empty());
    let shape = |s: &crate::model::Shape| {
        s.corner.is_some()
            || !s.text_direction.is_horizontal()
            || match &s.kind {
                ShapeKind::TextBox { paragraphs } => tabs(paragraphs),
                ShapeKind::Table { cells, .. } => cells
                    .iter()
                    .any(|c| tabs(&c.paragraphs) || !c.text_direction.is_horizontal()),
                _ => false,
            }
    };
    doc.pages.iter().flat_map(|p| &p.shapes).any(shape)
        || doc
            .masters
            .iter()
            .flat_map(|m| m.shapes.iter().chain(&m.left_shapes))
            .any(shape)
}

/// Whether any page or master page of the document has a background.
pub fn uses_page_background(doc: &Document) -> bool {
    doc.pages.iter().any(|p| p.background.is_some()) || doc.masters.iter().any(|m| m.background.is_some())
}

/// Whether any page or master page of the document has a ruler guide.
pub fn uses_ruler_guides(doc: &Document) -> bool {
    doc.pages.iter().any(|p| !p.ruler_guides.is_empty()) || doc.masters.iter().any(|m| !m.ruler_guides.is_empty())
}

/// Whether a page-number section uses a format that 1.11 readers do not know (1st, One,
/// First, or a stored value above 7).
pub fn uses_page_sections(doc: &Document) -> bool {
    use pub_format::NumberFormat;
    doc.sections.iter().any(|s| {
        matches!(
            s.format,
            NumberFormat::Ordinal
                | NumberFormat::CardinalText
                | NumberFormat::OrdinalText
                | NumberFormat::Other(_)
        )
    })
}

/// Whether any run of the document has tracking, scaling, kerning or a pair-kerning threshold
/// other than the default.
pub fn uses_char_spacing(doc: &Document) -> bool {
    use crate::model::{CharSpacing, Paragraph, ShapeKind};
    let any = |ps: &[Paragraph]| {
        ps.iter()
            .flat_map(|p| &p.runs)
            .any(|r| r.spacing != CharSpacing::default())
    };
    let shape = |s: &crate::model::Shape| match &s.kind {
        ShapeKind::TextBox { paragraphs } => any(paragraphs),
        ShapeKind::Table { cells, .. } => cells.iter().any(|c| any(&c.paragraphs)),
        _ => false,
    };
    all_shapes(doc).any(shape)
}

/// Whether any run of the document has All Caps or Small Caps.
pub fn uses_caps(doc: &Document) -> bool {
    use crate::model::{Caps, Paragraph, ShapeKind};
    let any = |ps: &[Paragraph]| ps.iter().flat_map(|p| &p.runs).any(|r| r.caps != Caps::None);
    let shape = |s: &crate::model::Shape| match &s.kind {
        ShapeKind::TextBox { paragraphs } => any(paragraphs),
        ShapeKind::Table { cells, .. } => cells.iter().any(|c| any(&c.paragraphs)),
        _ => false,
    };
    all_shapes(doc).any(shape)
}

/// Whether any text box or table cell turns its text 270 degrees.
pub fn uses_rotate_270(doc: &Document) -> bool {
    use crate::model::{ShapeKind, TextDirection};
    let shape = |s: &crate::model::Shape| {
        s.text_direction == TextDirection::Rotate270
            || matches!(&s.kind, ShapeKind::Table { cells, .. }
                if cells.iter().any(|c| c.text_direction == TextDirection::Rotate270))
    };
    all_shapes(doc).any(shape)
}

/// Whether any text box has its text at the center or bottom.
pub fn uses_vertical_align(doc: &Document) -> bool {
    all_shapes(doc).any(|s| !s.vertical_align.is_top())
}

/// Whether any paragraph of a text box has a drop cap.
pub fn uses_drop_cap(doc: &Document) -> bool {
    all_shapes(doc).any(|s| {
        matches!(&s.kind, crate::model::ShapeKind::TextBox { paragraphs } if paragraphs.iter().any(|p| p.drop_cap.is_some()))
    })
}

fn all_shapes(doc: &Document) -> impl Iterator<Item = &crate::model::Shape> {
    doc.pages.iter().flat_map(|p| p.shapes.iter()).chain(
        doc.masters
            .iter()
            .flat_map(|m| m.shapes.iter().chain(&m.left_shapes)),
    )
}

/// Serialize a document to `.kern` bytes with a fresh document id.
pub fn write_kern(doc: &Document) -> Result<Vec<u8>> {
    write_kern_with_id(doc, &new_document_id())
}

/// Serialize a document, keeping `document_id` (the same id on every save of one document).
/// Each distinct picture is written once.
pub fn write_kern_with_id(doc: &Document, document_id: &str) -> Result<Vec<u8>> {
    let guard = media::Guard::install(media::Mode::Write(Default::default()));
    // The rows of a data source stay in the data file unless the document embeds them.
    let json = match &doc.data_source {
        Some(d) if !d.embed_rows && !d.rows.is_empty() => {
            let mut copy = doc.clone();
            if let Some(d) = &mut copy.data_source {
                d.rows.clear();
            }
            serde_json::to_vec(&copy)
        }
        _ => serde_json::to_vec(doc),
    }
    .map_err(damaged);
    let pictures = guard.take_written();
    let json = json?;
    // Master pages carry more than a 1.0 reader knows (an id, a description, two-page masters,
    // margins): such a file is 1.1 and says so in an optional feature, so a 1.0 reader still
    // opens it (and shows the shapes behind the pages, as before).
    let masters = !doc.masters.is_empty();
    // Styles are the same kind of addition (a style sheet and a style on each paragraph): 1.2,
    // optional feature `styles`; an older reader shows the text with the formatting it has.
    let styles = crate::styles::document_uses_styles(doc);
    let mut features: Vec<String> = Vec::new();
    if masters {
        features.push(FEATURE_MASTER_PAGES.to_owned());
    }
    if styles {
        features.push(FEATURE_STYLES.to_owned());
    }
    // Data fields and a data source: 1.3, optional feature `data-fields`.
    let data = doc.data_source.is_some() || !doc.data_field_names().is_empty();
    if data {
        features.push(FEATURE_DATA_FIELDS.to_owned());
    }
    let tables = !doc.table_repeats.is_empty()
        || doc.pages.iter().flat_map(|p| &p.shapes).chain(doc.masters.iter().flat_map(|m| m.all_shapes())).any(|s| {
            matches!(&s.kind, crate::model::ShapeKind::Table { cells, .. } if cells.iter().any(|c| c.row_span != 1))
        });
    if tables {
        features.push(FEATURE_DATA_TABLES.to_owned());
    }
    // Tab stops, rotated text and rounded corners: 1.5, optional feature `poster-text`; an older
    // reader shows the text with default tab stops, horizontal, and the shape with square corners.
    let poster = uses_poster_text(doc);
    if poster {
        features.push(FEATURE_POSTER_TEXT.to_owned());
    }
    // Capitals and text turned 270 degrees: 1.6, optional features `caps` and `rotate-270`; an
    // older reader shows the text as it is stored, horizontal.
    let caps = uses_caps(doc);
    if caps {
        features.push(FEATURE_CAPS.to_owned());
    }
    let rotate270 = uses_rotate_270(doc);
    if rotate270 {
        features.push(FEATURE_ROTATE_270.to_owned());
    }
    // Cells that span columns: 1.7, optional feature `merged-cells`; an older reader draws the
    // cell one column wide (the cells it covers stay hidden).
    let merged = doc.pages.iter().flat_map(|p| &p.shapes).chain(doc.masters.iter().flat_map(|m| m.all_shapes())).any(|s| {
        matches!(&s.kind, crate::model::ShapeKind::Table { cells, .. } if cells.iter().any(|c| c.col_span != 1))
    });
    if merged {
        features.push(FEATURE_MERGED_CELLS.to_owned());
    }
    // Text at the center or bottom of its box: 1.8, optional feature `vertical-align`; an older
    // reader shows the text at the top.
    let valign = uses_vertical_align(doc);
    if valign {
        features.push(FEATURE_VERTICAL_ALIGN.to_owned());
    }
    // Drop caps: 1.9, optional feature `drop-cap`; an older reader shows the text with no drop cap.
    let drop_cap = uses_drop_cap(doc);
    if drop_cap {
        features.push(FEATURE_DROP_CAP.to_owned());
    }
    // Character spacing: 1.10, optional feature `char-spacing`; an older reader shows the text
    // with normal spacing.
    let char_spacing = uses_char_spacing(doc);
    if char_spacing {
        features.push(FEATURE_CHAR_SPACING.to_owned());
    }
    // Page backgrounds: 1.11, optional feature `page-background`; an older reader shows the page
    // without a background.
    let page_background = uses_page_background(doc);
    if page_background {
        features.push(FEATURE_PAGE_BACKGROUND.to_owned());
    }
    // Page-number formats 1st, One, First: 1.12, optional feature `page-sections`; an older
    // reader cannot read the section list, so it shows Arabic page numbers (it must skip the
    // file's sections, which it does only when it knows the feature).
    let page_sections = uses_page_sections(doc);
    if page_sections {
        features.push(FEATURE_PAGE_SECTIONS.to_owned());
    }
    // Ruler guides: 1.13, optional feature `ruler-guides`; an older reader shows no guides.
    let ruler_guides = uses_ruler_guides(doc);
    if ruler_guides {
        features.push(FEATURE_RULER_GUIDES.to_owned());
    }
    // Sheet layout (several pages per sheet, folds): 1.14, optional feature `sheet-layout`; an
    // older reader prints one page per sheet.
    let sheet_layout = doc.sheet_layout != pub_format::SheetLayout::default();
    if sheet_layout {
        features.push(FEATURE_SHEET_LAYOUT.to_owned());
    }
    let properties = !doc.properties.is_blank();
    if properties {
        features.push(FEATURE_PROPERTIES.to_owned());
    }
    let manifest = serde_json::to_vec(&ManifestOut {
        format: "KERN",
        format_version: if properties {
            FORMAT_VERSION_PROPERTIES
        } else if sheet_layout {
            FORMAT_VERSION_SHEET_LAYOUT
        } else if ruler_guides {
            FORMAT_VERSION_RULER_GUIDES
        } else if page_sections {
            FORMAT_VERSION_PAGE_SECTIONS
        } else if page_background {
            FORMAT_VERSION_PAGE_BACKGROUND
        } else if char_spacing {
            FORMAT_VERSION_CHAR_SPACING
        } else if drop_cap {
            FORMAT_VERSION_DROP_CAP
        } else if valign {
            FORMAT_VERSION_VALIGN
        } else if merged {
            FORMAT_VERSION_MERGED
        } else if caps || rotate270 {
            FORMAT_VERSION_CAPS
        } else if poster {
            FORMAT_VERSION_POSTER
        } else if tables {
            FORMAT_VERSION_TABLES
        } else if data {
            FORMAT_VERSION_DATA
        } else if styles {
            FORMAT_VERSION_STYLES
        } else if masters {
            FORMAT_VERSION_MASTERS
        } else {
            FORMAT_VERSION
        },
        minimum_reader_version: FORMAT_VERSION,
        document_id,
        generator: GeneratorOut { application: "KernPage", version: env!("CARGO_PKG_VERSION") },
        document: DOCUMENT_ENTRY,
        required_features: Vec::new(),
        optional_features: features,
    })
    .map_err(damaged)?;

    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, opts: SimpleFileOptions, data: &[u8]| -> Result<()> {
        zip.start_file(name, opts).map_err(damaged)?;
        zip.write_all(data).map_err(damaged)
    };
    put("mimetype", stored, MIMETYPE.as_bytes())?;
    put("manifest.json", deflated, &manifest)?;
    put(DOCUMENT_ENTRY, deflated, &json)?;
    for (name, bytes) in &pictures {
        // Pictures are already compressed (PNG, JPEG).
        put(name, stored, bytes)?;
    }
    Ok(zip.finish().map_err(damaged)?.into_inner())
}

/// A name that cannot climb out of or point outside the archive.
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && !name.starts_with('/')
        && !name.starts_with('\\')
        && !name.contains(['\0', '\\', ':'])
        && name.split('/').all(|part| part != ".." && part != ".")
}

/// Read the whole entry, never more than `budget` bytes (which is reduced by what was read).
fn read_entry(file: &mut impl Read, budget: &mut u64) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let n = file.take(*budget + 1).read_to_end(&mut out).map_err(damaged)? as u64;
    if n > *budget {
        return Err(KernError::TooLarge);
    }
    *budget -= n;
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Load a document from `.kern` bytes. Never panics; every problem is an error.
pub fn read_kern(bytes: &[u8]) -> Result<Document> {
    read_kern_with_id(bytes).map(|(doc, _)| doc)
}

/// Like `read_kern`, also returning the document id from the manifest.
pub fn read_kern_with_id(bytes: &[u8]) -> Result<(Document, String)> {
    if !is_kern(bytes) {
        return Err(KernError::NotKern);
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
    if zip.len() > MAX_ENTRIES {
        return Err(KernError::TooLarge);
    }
    // First pass: look at every entry header without unpacking anything.
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut declared: u64 = 0;
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(damaged)?;
        let name = file.name().map_err(damaged)?.into_owned();
        if !safe_name(&name) {
            return Err(damaged(format!("unsafe entry name \"{}\"", name.escape_default())));
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(damaged(format!("entry \"{name}\" appears twice")));
        }
        if file.encrypted() {
            return Err(damaged("an entry is encrypted"));
        }
        if !matches!(file.compression(), CompressionMethod::Stored | CompressionMethod::Deflated) {
            return Err(damaged("an entry uses an unsupported compression method"));
        }
        declared = declared.saturating_add(file.size());
        if declared > MAX_UNCOMPRESSED_BYTES {
            return Err(KernError::TooLarge);
        }
        index.insert(name, i);
    }
    // The limit that counts is on the bytes actually unpacked, whatever the headers say.
    let mut budget = MAX_UNCOMPRESSED_BYTES;
    let mut read = |name: &str, budget: &mut u64| -> Result<Option<Vec<u8>>> {
        match index.get(name) {
            Some(&i) => {
                let mut file = zip.by_index(i).map_err(damaged)?;
                read_entry(&mut file, budget).map(Some)
            }
            None => Ok(None),
        }
    };

    let manifest_bytes = read("manifest.json", &mut budget)?.ok_or_else(|| damaged("no manifest"))?;
    let manifest: ManifestIn = serde_json::from_slice(&manifest_bytes).map_err(damaged)?;
    if manifest.format != "KERN" {
        return Err(KernError::NotKern);
    }
    let (major, _) = parse_version(&manifest.format_version)
        .ok_or_else(|| damaged("the format version is not understood"))?;
    if major != MAJOR {
        return Err(if major > MAJOR {
            KernError::TooNew(manifest.format_version.clone())
        } else {
            KernError::Unsupported(format!("format version {}", manifest.format_version))
        });
    }
    if let Some(min) = &manifest.minimum_reader_version {
        let min = parse_version(min).ok_or_else(|| damaged("the minimum reader version is not understood"))?;
        if min > (MAJOR, MINOR) {
            return Err(KernError::TooNew(manifest.format_version.clone()));
        }
    }
    if let Some(f) = manifest.required_features.first() {
        return Err(KernError::Unsupported(f.clone()));
    }
    let doc_name = manifest.document.as_deref().unwrap_or(DOCUMENT_ENTRY);
    let json = read(doc_name, &mut budget)?.ok_or_else(|| damaged("no document"))?;

    let mut pictures: HashMap<String, Arc<Vec<u8>>> = HashMap::new();
    let image_names: Vec<String> = index.keys().filter(|n| n.starts_with(IMAGE_DIR)).cloned().collect();
    for name in image_names {
        let data = read(&name, &mut budget)?.unwrap_or_default();
        // The name is the picture's SHA-256; a different content is damage.
        let stem = name[IMAGE_DIR.len()..].split('.').next().unwrap_or("");
        if stem.len() == 64 && hex(&Sha256::digest(&data)) != stem.to_ascii_lowercase() {
            return Err(damaged(format!("picture \"{name}\" does not match its name")));
        }
        pictures.insert(name, Arc::new(data));
    }
    let guard = media::Guard::install(media::Mode::Read(pictures));
    let parsed = serde_json::from_slice::<Document>(&json);
    drop(guard);
    let mut doc = parsed.map_err(damaged)?;
    if doc.pages.is_empty() {
        return Err(damaged("the document has no pages"));
    }
    doc.renew_page_ids();
    doc.repair_next_id();
    doc.repair_masters();
    crate::styles::repair(&mut doc);
    // Rows are read again from the data file unless the file embeds them.
    if let Some(d) = &mut doc.data_source {
        if d.embed_rows {
            d.missing = false;
        } else {
            d.rows.clear();
            d.load_rows();
        }
    }
    let id = if manifest.document_id.is_empty() { new_document_id() } else { manifest.document_id };
    Ok((doc, id))
}

/// Write `.kern` bytes to `path` safely: a temp file in the same folder, read back and checked
/// with `read_kern`, and only then renamed over the destination. On any failure the old file is
/// untouched. When `backup` is set and `path` exists it is first copied to `<path>.bak`.
pub fn write_file_checked(path: &Path, bytes: &[u8], backup: bool) -> std::result::Result<(), String> {
    let (mut f, tmp) = crate::save::create_unique_temp(path).map_err(|e| e.to_string())?;
    let result = (|| -> std::result::Result<(), String> {
        f.write_all(bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        let back = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        read_kern(&back).map_err(|e| format!("the saved file did not check out: {e}"))?;
        if backup && path.exists() {
            let mut bak = path.file_name().unwrap_or_default().to_os_string();
            bak.push(".bak");
            std::fs::copy(path, path.with_file_name(bak)).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}
