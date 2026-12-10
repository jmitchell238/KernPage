//! Document properties (spec 4ZB): the two standard property-set streams of the compound file,
//! `\x05SummaryInformation` and `\x05DocumentSummaryInformation`, written from the public
//! [MS-OLEPS] layout. The property sets are parsed into raw values so a writer can change the
//! few properties it understands and keep every other one byte for byte.

use serde::Serialize;

/// The stream names (with the control character the compound file uses).
pub const SUMMARY_STREAM: &str = "/\u{5}SummaryInformation";
pub const DOC_SUMMARY_STREAM: &str = "/\u{5}DocumentSummaryInformation";

/// FMTID {F29F85E0-4FF9-1068-AB91-08002B27B3D9}, the summary section.
pub const FMTID_SUMMARY: [u8; 16] = [
    0xE0, 0x85, 0x9F, 0xF2, 0xF9, 0x4F, 0x68, 0x10, 0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9,
];
/// FMTID {D5CDD502-2E9C-101B-9397-08002B2CF9AE}, the document-summary section.
pub const FMTID_DOC_SUMMARY: [u8; 16] = [
    0x02, 0xD5, 0xCD, 0xD5, 0x9C, 0x2E, 0x1B, 0x10, 0x93, 0x97, 0x08, 0x00, 0x2B, 0x2C, 0xF9, 0xAE,
];
/// FMTID {D5CDD505-2E9C-101B-9397-08002B2CF9AE}, the user-defined (custom) section.
pub const FMTID_CUSTOM: [u8; 16] = [
    0x05, 0xD5, 0xCD, 0xD5, 0x9C, 0x2E, 0x1B, 0x10, 0x93, 0x97, 0x08, 0x00, 0x2B, 0x2C, 0xF9, 0xAE,
];

pub const VT_I2: u16 = 2;
pub const VT_I4: u16 = 3;
pub const VT_LPSTR: u16 = 30;
pub const VT_LPWSTR: u16 = 31;
pub const VT_FILETIME: u16 = 64;

/// Property ids of the summary section.
pub const PID_TITLE: u32 = 2;
pub const PID_SUBJECT: u32 = 3;
pub const PID_AUTHOR: u32 = 4;
pub const PID_KEYWORDS: u32 = 5;
pub const PID_COMMENTS: u32 = 6;
pub const PID_LAST_AUTHOR: u32 = 8;
pub const PID_CREATED: u32 = 12;
pub const PID_LAST_SAVED: u32 = 13;
/// Property ids of the document-summary section.
pub const PID_CATEGORY: u32 = 2;
pub const PID_MANAGER: u32 = 14;
pub const PID_COMPANY: u32 = 15;
/// The code page property of every section.
pub const PID_CODEPAGE: u32 = 1;

/// One property: its id and its bytes from the type word to the end of its padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawProp {
    pub id: u32,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropSection {
    pub fmtid: [u8; 16],
    pub props: Vec<RawProp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertySet {
    pub byte_order: u16,
    pub version: u16,
    pub system_id: u32,
    pub clsid: [u8; 16],
    pub sections: Vec<PropSection>,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

impl PropertySet {
    /// An empty set with the header Publisher writes.
    pub fn empty(system_id: u32) -> PropertySet {
        PropertySet { byte_order: 0xFFFE, version: 0, system_id, clsid: [0; 16], sections: Vec::new() }
    }

    /// Parse a property-set stream; `None` when it is not one (a reader then ignores it).
    pub fn parse(b: &[u8]) -> Option<PropertySet> {
        if u16_at(b, 0)? != 0xFFFE {
            return None;
        }
        let n = u32_at(b, 24)? as usize;
        if n > 16 {
            return None;
        }
        let mut sections = Vec::new();
        for s in 0..n {
            let at = 28 + s * 20;
            let fmtid: [u8; 16] = b.get(at..at + 16)?.try_into().ok()?;
            let off = u32_at(b, at + 16)? as usize;
            let size = u32_at(b, off)? as usize;
            let count = u32_at(b, off + 4)? as usize;
            let end = off.checked_add(size)?;
            if end > b.len() || count > 4096 || 8 + count * 8 > size {
                return None;
            }
            let mut table: Vec<(u32, usize)> = Vec::new();
            for i in 0..count {
                table.push((u32_at(b, off + 8 + i * 8)?, u32_at(b, off + 12 + i * 8)? as usize));
            }
            let mut starts: Vec<usize> = table.iter().map(|t| t.1).collect();
            starts.sort_unstable();
            let mut props = Vec::new();
            for (id, po) in table {
                if po < 8 + count * 8 || po > size {
                    return None;
                }
                let next = starts.iter().copied().find(|&s| s > po).unwrap_or(size);
                props.push(RawProp { id, raw: b.get(off + po..off + next)?.to_vec() });
            }
            sections.push(PropSection { fmtid, props });
        }
        Some(PropertySet {
            byte_order: 0xFFFE,
            version: u16_at(b, 2)?,
            system_id: u32_at(b, 4)?,
            clsid: b.get(8..24)?.try_into().ok()?,
            sections,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.byte_order.to_le_bytes());
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&self.system_id.to_le_bytes());
        out.extend_from_slice(&self.clsid);
        out.extend_from_slice(&(self.sections.len() as u32).to_le_bytes());
        let mut offset = 28 + self.sections.len() * 20;
        let mut bodies = Vec::new();
        for s in &self.sections {
            out.extend_from_slice(&s.fmtid);
            out.extend_from_slice(&(offset as u32).to_le_bytes());
            let mut body = Vec::new();
            let mut table = Vec::new();
            let mut pos = 8 + s.props.len() * 8;
            for p in &s.props {
                table.extend_from_slice(&p.id.to_le_bytes());
                table.extend_from_slice(&(pos as u32).to_le_bytes());
                body.extend_from_slice(&p.raw);
                pos += p.raw.len();
            }
            let mut sec = Vec::new();
            sec.extend_from_slice(&(pos as u32).to_le_bytes());
            sec.extend_from_slice(&(s.props.len() as u32).to_le_bytes());
            sec.extend_from_slice(&table);
            sec.extend_from_slice(&body);
            offset += sec.len();
            bodies.push(sec);
        }
        for b in bodies {
            out.extend_from_slice(&b);
        }
        out
    }

    pub fn section(&self, fmtid: &[u8; 16]) -> Option<&PropSection> {
        self.sections.iter().find(|s| &s.fmtid == fmtid)
    }

    /// The section, added at the end when missing (with the code page of Publisher's files).
    pub fn section_mut(&mut self, fmtid: &[u8; 16]) -> &mut PropSection {
        if let Some(i) = self.sections.iter().position(|s| &s.fmtid == fmtid) {
            return &mut self.sections[i];
        }
        self.sections.push(PropSection { fmtid: *fmtid, props: vec![RawProp::i2(PID_CODEPAGE, 1252)] });
        self.sections.last_mut().expect("just pushed")
    }
}

impl RawProp {
    pub fn type_of(&self) -> u16 {
        u16_at(&self.raw, 0).unwrap_or(0)
    }

    pub fn i2(id: u32, v: u16) -> RawProp {
        let mut raw = vec![0; 8];
        raw[0..2].copy_from_slice(&VT_I2.to_le_bytes());
        raw[4..6].copy_from_slice(&v.to_le_bytes());
        RawProp { id, raw }
    }

    /// A text property: a code-page string when every character fits Windows-1252 (the section's
    /// code page), otherwise a UTF-16 string, which any reader of the format must accept.
    pub fn text(id: u32, s: &str) -> RawProp {
        let mut raw = Vec::new();
        if let Some(bytes) = encode_1252(s) {
            raw.extend_from_slice(&u32::from(VT_LPSTR).to_le_bytes());
            raw.extend_from_slice(&((bytes.len() + 1) as u32).to_le_bytes());
            raw.extend_from_slice(&bytes);
            raw.push(0);
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            raw.extend_from_slice(&u32::from(VT_LPWSTR).to_le_bytes());
            raw.extend_from_slice(&((units.len() + 1) as u32).to_le_bytes());
            for u in units {
                raw.extend_from_slice(&u.to_le_bytes());
            }
            raw.extend_from_slice(&[0, 0]);
        }
        while raw.len() % 4 != 0 {
            raw.push(0);
        }
        RawProp { id, raw }
    }

    /// The text of a string property, decoded with the section's code page.
    pub fn as_text(&self, codepage: u16) -> Option<String> {
        let len = u32_at(&self.raw, 4)? as usize;
        match self.type_of() {
            VT_LPSTR => {
                let bytes = self.raw.get(8..8usize.checked_add(len)?)?;
                let bytes = bytes.split(|&b| b == 0).next().unwrap_or(&[]);
                Some(decode(bytes, codepage))
            }
            VT_LPWSTR => {
                let bytes = self.raw.get(8..8usize.checked_add(len.checked_mul(2)?)?)?;
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|&u| u != 0)
                    .collect();
                Some(String::from_utf16_lossy(&units))
            }
            _ => None,
        }
    }

    /// A FILETIME property (100 ns steps since 1601), if this is one.
    pub fn as_filetime(&self) -> Option<u64> {
        if self.type_of() != VT_FILETIME {
            return None;
        }
        Some(u64::from(u32_at(&self.raw, 4)?) | (u64::from(u32_at(&self.raw, 8)?) << 32))
    }
}

impl PropSection {
    pub fn get(&self, id: u32) -> Option<&RawProp> {
        self.props.iter().find(|p| p.id == id)
    }

    /// The section's code page (1252 when it names none).
    pub fn codepage(&self) -> u16 {
        self.get(PID_CODEPAGE)
            .filter(|p| p.type_of() == VT_I2)
            .and_then(|p| u16_at(&p.raw, 4))
            .unwrap_or(1252)
    }

    pub fn text(&self, id: u32) -> String {
        self.get(id).and_then(|p| p.as_text(self.codepage())).unwrap_or_default()
    }

    /// Set a text property; an empty text removes it. Other properties are untouched.
    pub fn set_text(&mut self, id: u32, s: &str) {
        let at = self.props.iter().position(|p| p.id == id);
        match (at, s.is_empty()) {
            (Some(i), true) => {
                self.props.remove(i);
            }
            (Some(i), false) => self.props[i] = RawProp::text(id, s),
            (None, false) => self.props.push(RawProp::text(id, s)),
            (None, true) => {}
        }
    }
}

const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}', '\u{90}',
    '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2DC}',
    '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

fn decode(bytes: &[u8], codepage: u16) -> String {
    if codepage == 65001 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    bytes
        .iter()
        .map(|&b| if (0x80..0xA0).contains(&b) { CP1252_HIGH[usize::from(b - 0x80)] } else { char::from(b) })
        .collect()
}

fn encode_1252(s: &str) -> Option<Vec<u8>> {
    s.chars()
        .map(|c| {
            let u = c as u32;
            if u < 0x80 || (0xA0..0x100).contains(&u) {
                Some(u as u8)
            } else {
                CP1252_HIGH.iter().position(|&h| h == c).filter(|&i| !matches!(i, 1 | 13 | 15 | 16 | 29)).map(|i| 0x80 + i as u8)
            }
        })
        .collect()
}

/// A custom (user-defined) property as the file keeps it, shown as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CustomProperty {
    pub name: String,
    pub value: String,
}

/// The properties of a publication that KernPage shows and edits (spec 4ZB), plus the facts the
/// file keeps about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DocProperties {
    pub title: String,
    pub subject: String,
    pub author: String,
    pub manager: String,
    pub company: String,
    pub category: String,
    pub keywords: String,
    pub comments: String,
    /// Who saved it last (read only).
    pub last_author: String,
    /// FILETIME of the creation and last-save time stored in the file (read only; 0 = none).
    pub created: u64,
    pub last_saved: u64,
    /// Custom properties (read only here; kept untouched on save).
    pub custom: Vec<CustomProperty>,
}

fn custom_properties(set: &PropertySet) -> Vec<CustomProperty> {
    let Some(sec) = set.section(&FMTID_CUSTOM) else { return Vec::new() };
    let cp = sec.codepage();
    let Some(dict) = sec.get(0) else { return Vec::new() };
    // The dictionary has no type word: a count, then (id, length, name) entries.
    let b = &dict.raw;
    let unicode = cp == 1200;
    let Some(count) = u32_at(b, 0) else { return Vec::new() };
    let mut pos = 4;
    let mut out = Vec::new();
    for _ in 0..count.min(1024) {
        let (Some(id), Some(len)) = (u32_at(b, pos), u32_at(b, pos + 4)) else { break };
        let len = len as usize;
        pos += 8;
        let nbytes = if unicode { len * 2 } else { len };
        let Some(raw) = b.get(pos..pos.saturating_add(nbytes)) else { break };
        pos += nbytes;
        if unicode {
            pos = (pos + 3) & !3;
        }
        let name = if unicode {
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
            String::from_utf16_lossy(&units)
        } else {
            decode(raw.split(|&x| x == 0).next().unwrap_or(&[]), cp)
        };
        let value = sec.get(id).map(|p| show_value(p, cp)).unwrap_or_default();
        out.push(CustomProperty { name, value });
    }
    out
}

fn show_value(p: &RawProp, cp: u16) -> String {
    match p.type_of() {
        VT_LPSTR | VT_LPWSTR => p.as_text(cp).unwrap_or_default(),
        VT_I2 => u16_at(&p.raw, 4).map(|v| (v as i16).to_string()).unwrap_or_default(),
        VT_I4 | 19 | 22 | 21 => u32_at(&p.raw, 4).map(|v| (v as i32).to_string()).unwrap_or_default(),
        11 => if u16_at(&p.raw, 4).unwrap_or(0) != 0 { "Yes" } else { "No" }.to_owned(),
        _ => String::new(),
    }
}

impl DocProperties {
    /// Read the properties from the two streams' bytes (either may be missing or unreadable).
    pub fn from_streams(summary: Option<&[u8]>, doc_summary: Option<&[u8]>) -> DocProperties {
        let mut p = DocProperties::default();
        if let Some(set) = summary.and_then(PropertySet::parse) {
            if let Some(s) = set.section(&FMTID_SUMMARY) {
                p.title = s.text(PID_TITLE);
                p.subject = s.text(PID_SUBJECT);
                p.author = s.text(PID_AUTHOR);
                p.keywords = s.text(PID_KEYWORDS);
                p.comments = s.text(PID_COMMENTS);
                p.last_author = s.text(PID_LAST_AUTHOR);
                p.created = s.get(PID_CREATED).and_then(RawProp::as_filetime).unwrap_or(0);
                p.last_saved = s.get(PID_LAST_SAVED).and_then(RawProp::as_filetime).unwrap_or(0);
            }
        }
        if let Some(set) = doc_summary.and_then(PropertySet::parse) {
            if let Some(s) = set.section(&FMTID_DOC_SUMMARY) {
                p.category = s.text(PID_CATEGORY);
                p.manager = s.text(PID_MANAGER);
                p.company = s.text(PID_COMPANY);
            }
            p.custom = custom_properties(&set);
        }
        p
    }

    /// Whether the editable fields are all empty.
    pub fn is_blank(&self) -> bool {
        self.edited_fields().iter().all(|s| s.is_empty())
    }

    pub fn edited_fields(&self) -> [&str; 8] {
        [&self.title, &self.subject, &self.author, &self.manager, &self.company, &self.category, &self.keywords, &self.comments]
    }
}
