//! Document properties (spec 4ZC): rewrite the two property-set streams, changing the eight
//! properties KernPage edits and keeping every other property as it was.

use super::Result;
use cfb::CompoundFile;
use pub_format::props::*;
use pub_format::DocProperties;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

fn read_stream(cf: &mut CompoundFile<Cursor<Vec<u8>>>, path: &str) -> Option<Vec<u8>> {
    if !cf.is_stream(path) {
        return None;
    }
    let mut v = Vec::new();
    cf.open_stream(path).ok()?.read_to_end(&mut v).ok()?;
    Some(v)
}

fn put_stream(cf: &mut CompoundFile<Cursor<Vec<u8>>>, path: &str, data: &[u8]) -> Result<()> {
    if !cf.is_stream(path) {
        cf.create_stream(path)?;
    }
    let mut s = cf.open_stream(path)?;
    s.set_len(data.len() as u64)?;
    s.seek(SeekFrom::Start(0))?;
    s.write_all(data)?;
    Ok(())
}

/// Set the title, subject, author, keywords, comments (summary stream) and category, manager and
/// company (document-summary stream). An empty value removes that property. A property set that
/// does not exist yet is created only when there is something to put in it.
pub fn set_properties(input: &[u8], p: &DocProperties) -> Result<Vec<u8>> {
    let mut cf = CompoundFile::open(Cursor::new(input.to_vec()))?;
    let jobs: [(&str, [u8; 16], Vec<(u32, &str)>); 2] = [
        (
            SUMMARY_STREAM,
            FMTID_SUMMARY,
            vec![
                (PID_TITLE, &p.title),
                (PID_SUBJECT, &p.subject),
                (PID_AUTHOR, &p.author),
                (PID_KEYWORDS, &p.keywords),
                (PID_COMMENTS, &p.comments),
            ],
        ),
        (
            DOC_SUMMARY_STREAM,
            FMTID_DOC_SUMMARY,
            vec![(PID_CATEGORY, &p.category), (PID_MANAGER, &p.manager), (PID_COMPANY, &p.company)],
        ),
    ];
    for (path, fmtid, values) in jobs {
        let old = read_stream(&mut cf, path);
        let mut set = old
            .as_deref()
            .and_then(PropertySet::parse)
            .unwrap_or_else(|| PropertySet::empty(0x0002_0206));
        if old.is_none() && values.iter().all(|v| v.1.is_empty()) {
            continue;
        }
        let sec = set.section_mut(&fmtid);
        for (id, v) in values {
            sec.set_text(id, v);
        }
        put_stream(&mut cf, path, &set.to_bytes())?;
    }
    cf.flush()?;
    Ok(cf.into_inner().into_inner())
}
