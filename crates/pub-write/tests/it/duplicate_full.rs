//! Duplicating a page with groups, tables and linked text boxes (spec 4ZD), against
//! Publisher 2021's own `Page.Duplicate` output (samples/gen/dup-*-pub.pub, made by
//! tools/make_duplicate_samples.ps1 from dup-*-src.pub).

use pub_format::items::{Item, Value};
use pub_write::{duplicate_page, WriteError};
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn gen(name: &str) -> Vec<u8> {
    std::fs::read(kernpage_samples::resolve(root().join(format!("samples/gen/{name}.pub")))).unwrap()
}

/// Items that legitimately differ between our copy and Publisher's: the per-session value
/// (4), the overlap bookkeeping (43, 44, 45, 70, 71), and references and lists that are
/// compared through the tree walk instead (1, 2, 21, 58, 107).
const SKIP: [u16; 11] = [1, 2, 4, 21, 43, 44, 45, 58, 70, 71, 107];

fn list_ids(items: &[Item], id: u16) -> Vec<u32> {
    items
        .iter()
        .find(|i| i.id == id)
        .map(|i| match &i.value {
            Value::List(l) => l
                .iter()
                .filter_map(|e| match e.value {
                    Value::Int(v) => Some(v as u32),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        })
        .unwrap_or_default()
}

/// The objects of page `p` as text lines, depth first in z-order, with story numbers
/// replaced by the order in which they first appear (so a shared story shows as a repeat).
fn tree(b: &[u8], p: usize) -> Vec<String> {
    let doc = pub_format::read_bytes(b).unwrap();
    let st = pub_format::Streams::from_cfb(b).unwrap();
    let c = pub_format::contents::Contents::parse(&st.contents).unwrap();
    let mut out = Vec::new();
    let mut stories = Vec::new();
    fn walk(
        c: &pub_format::contents::Contents,
        obj: u32,
        depth: usize,
        stories: &mut Vec<u64>,
        out: &mut Vec<String>,
    ) {
        let e = c.get(obj).unwrap();
        let items = c.decode(e).unwrap();
        let mut line = format!("{depth} kind {}", e.kind);
        for i in &items {
            if SKIP.contains(&i.id) || (i.id == 12 && e.kind == 48) {
                continue;
            }
            if i.id == 39 {
                let Value::Int(v) = i.value else { panic!("story item") };
                let k = stories.iter().position(|&s| s == v).unwrap_or_else(|| {
                    stories.push(v);
                    stories.len() - 1
                });
                line += &format!(" 39=story#{k}");
            } else {
                line += &format!(" {}={:?}", i.id, i.value);
            }
        }
        out.push(line);
        let kids: Vec<u32> = if e.kind == 48 {
            list_ids(&items, 21)
        } else {
            let mut v: Vec<u32> = c
                .objects
                .iter()
                .filter(|o| o.parent == Some(obj) && matches!(o.kind, 99 | 102))
                .map(|o| o.number)
                .collect();
            v.sort_unstable();
            v
        };
        for k in kids {
            walk(c, k, depth + 1, stories, out);
        }
    }
    let po = doc.pages[p].object_number;
    let pe = c.get(po).unwrap();
    for k in list_ids(&c.decode(pe).unwrap(), 2) {
        walk(&c, k, 0, &mut stories, &mut out);
    }
    out
}

/// What a reader sees on page `p`.
fn view(b: &[u8], p: usize) -> Vec<String> {
    let doc = pub_format::read_bytes(b).unwrap();
    let nums = doc.story_numbers();
    let mut classes: Vec<Option<u32>> = Vec::new();
    doc.pages[p]
        .shapes
        .iter()
        .map(|s| {
            let st = s.chain_story.or(s.story);
            let k = st.map(|n| {
                classes.iter().position(|c| *c == Some(n)).unwrap_or_else(|| {
                    classes.push(Some(n));
                    classes.len() - 1
                })
            });
            format!(
                "kind {} [{} {} {} {}] story#{:?} pos {} group {} text {:?} runs {:?} table {:?} (in quill: {})",
                s.kind,
                s.left_emu,
                s.top_emu,
                s.right_emu,
                s.bottom_emu,
                k,
                s.chain_pos,
                s.group.is_some(),
                s.text,
                s.runs,
                s.table,
                st.is_none_or(|n| nums.contains(&n)),
            )
        })
        .collect()
}

fn recs(b: &[u8], kind: u16) -> Vec<Vec<String>> {
    let st = pub_format::Streams::from_cfb(b).unwrap();
    let c = pub_format::contents::Contents::parse(&st.contents).unwrap();
    let o = c.objects.iter().find(|o| o.kind == kind).unwrap();
    let items = c.decode(o).unwrap();
    items
        .iter()
        .filter(|i| i.id == 2)
        .flat_map(|i| match &i.value {
            Value::List(l) => l
                .iter()
                .map(|r| match &r.value {
                    Value::Record(f) => f.iter().map(|x| format!("{}={:?}", x.id, x.value)).collect(),
                    _ => Vec::new(),
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

/// Every shape container (0xF004) of the Escher stream, in file order: the shape-id record,
/// the properties without the text-id, and which client records it has.
fn escher_shapes(b: &[u8]) -> Vec<String> {
    let st = pub_format::Streams::from_cfb(b).unwrap();
    let d = &st.escher;
    let u32_at = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap()) as usize;
    let mut out = Vec::new();
    fn recs(d: &[u8], mut pos: usize, end: usize, out: &mut Vec<String>) {
        while pos + 8 <= end {
            let vi = u16::from_le_bytes([d[pos], d[pos + 1]]);
            let ty = u16::from_le_bytes([d[pos + 2], d[pos + 3]]);
            let len = u32::from_le_bytes(d[pos + 4..pos + 8].try_into().unwrap()) as usize;
            if vi & 0xF == 0xF {
                if ty == 0xF004 {
                    // The kids, flattened.
                    let mut s = String::from("shape");
                    let mut p = pos + 8;
                    while p + 8 <= pos + 8 + len {
                        let kvi = u16::from_le_bytes([d[p], d[p + 1]]);
                        let kty = u16::from_le_bytes([d[p + 2], d[p + 3]]);
                        let klen = u32::from_le_bytes(d[p + 4..p + 8].try_into().unwrap()) as usize;
                        let body = &d[p + 8..p + 8 + klen];
                        match kty {
                            0xF00A => s += &format!(" spid {:02x?} inst {}", body, kvi >> 4),
                            0xF00B => {
                                let mut q = body.to_vec();
                                for i in 0..usize::from(kvi >> 4) {
                                    if q[6 * i] == 0x80 && q[6 * i + 1] & 0x3F == 0 {
                                        q[6 * i + 2..6 * i + 6].copy_from_slice(&[0; 4]);
                                    }
                                }
                                s += &format!(" props {q:02x?}");
                            }
                            0xF00D => s += " text-client",
                            0xF011 => s += " client",
                            _ => {}
                        }
                        p += 8 + klen;
                    }
                    out.push(s);
                } else {
                    recs(d, pos + 8, pos + 8 + len, out);
                }
            }
            pos += 8 + len;
        }
    }
    let head = u32_at(4);
    let mut pos = 8 + head;
    while pos < d.len() {
        pos += 4;
        let len = u32_at(pos + 4);
        recs(d, pos, pos + 8 + len, &mut out);
        pos += 8 + len;
    }
    out
}

fn counters(b: &[u8]) -> Vec<u8> {
    let st = pub_format::Streams::from_cfb(b).unwrap();
    let d = &st.escher;
    let mut out = Vec::new();
    // 0xF006 (document counters) and every 0xF008 (drawing counters) data, found by tag.
    let mut i = 0;
    while i + 8 <= d.len() {
        let ty = u16::from_le_bytes([d[i + 2], d[i + 3]]);
        let len = u32::from_le_bytes(d[i + 4..i + 8].try_into().unwrap()) as usize;
        if ty == 0xF006 || ty == 0xF008 {
            out.extend_from_slice(&d[i + 8..i + 8 + len]);
            i += 8 + len;
        } else if d[i] & 0xF == 0xF {
            i += 8;
        } else {
            i += 8 + len;
        }
    }
    out
}

/// Assert two line lists are equal, showing only the first differing line.
fn same(case: &str, what: &str, a: &[String], b: &[String]) {
    for (k, (x, y)) in a.iter().zip(b).enumerate() {
        if x != y {
            let at = x.chars().zip(y.chars()).take_while(|(p, q)| p == q).count();
            let cut = |s: &str| s.chars().skip(at.saturating_sub(40)).take(200).collect::<String>();
            panic!("{case}: {what}, line {k} differs at char {at}:\n ours   ...{}\n theirs ...{}", cut(x), cut(y));
        }
    }
    assert_eq!(a.len(), b.len(), "{case}: {what}: number of lines");
}

fn compare(case: &str) {
    compare_files(case, &format!("{case}-src"), &format!("{case}-pub"), 0);
}

/// Our duplicate of page `page` of sample `src` against Publisher's (sample `theirs`).
fn compare_files(case: &str, src: &str, theirs: &str, page: usize) {
    let src = gen(src);
    let theirs = gen(theirs);
    let ours = duplicate_page(&src, page).unwrap();
    // The original page is untouched, the copy is Publisher's copy.
    for p in 0..=page {
        same(case, "pages before the copy", &tree(&ours, p), &tree(&src, p));
        same(case, "pages before the copy as read", &view(&ours, p), &view(&theirs, p));
    }
    let n = page + 1;
    same(case, "copy objects", &tree(&ours, n), &tree(&theirs, n));
    same(case, "copy as read", &view(&ours, n), &view(&theirs, n));
    // Same story numbers as Publisher chose.
    assert_eq!(
        pub_format::read_bytes(&ours).unwrap().story_numbers(),
        pub_format::read_bytes(&theirs).unwrap().story_numbers(),
        "{case}: story numbers"
    );
    let (e_src, e_ours, e_theirs) = (escher_shapes(&src), escher_shapes(&ours), escher_shapes(&theirs));
    assert_eq!(e_src.len() + (e_theirs.len() - e_src.len()), e_theirs.len());
    assert_eq!(e_ours.len(), e_theirs.len(), "{case}: Escher shape count");
    assert_eq!(e_ours[..e_src.len()], e_src[..], "{case}: Escher shapes of page 1");
    for (k, (a, t)) in e_ours[e_src.len()..].iter().zip(&e_theirs[e_src.len()..]).enumerate() {
        assert_eq!(a, t, "{case}: new Escher shape {k}");
    }
    assert_eq!(counters(&ours), counters(&theirs), "{case}: Escher counters");
    // Registries: same stories and chain positions; the object ids are ours.
    let strip = |v: Vec<Vec<String>>| -> Vec<Vec<String>> {
        v.into_iter().map(|r| r.into_iter().filter(|f| !f.starts_with("3=")).collect()).collect()
    };
    assert_eq!(strip(recs(&ours, 97)), strip(recs(&theirs, 97)), "{case}: registry 283");
    assert_eq!(recs(&ours, 101), recs(&theirs, 101), "{case}: registry 284");
}

#[kernpage_samples::test]
fn duplicating_a_group_matches_publisher_2021() {
    compare("dup-group");
}

#[kernpage_samples::test]
fn duplicating_a_nested_group_matches_publisher_2021() {
    compare("dup-group-nested");
}

#[kernpage_samples::test]
fn duplicating_a_table_matches_publisher_2021() {
    compare("dup-table");
}

#[kernpage_samples::test]
fn duplicating_linked_boxes_matches_publisher_2021() {
    compare("dup-linked");
    compare("dup-linked2");
    compare("dup-linked-between");
}

/// A copy duplicated again (Publisher's own second duplicate is `dup-<case>-pub-twice.pub`).
#[kernpage_samples::test]
fn duplicating_a_copy_of_linked_boxes_matches_publisher_2021() {
    for case in ["dup-linked", "dup-linked2"] {
        compare_files(case, &format!("{case}-pub"), &format!("{case}-pub-twice"), 1);
    }
}

#[kernpage_samples::test]
fn a_chain_that_runs_on_to_another_page_is_still_refused() {
    for name in ["dup-linked-pages-src", "dup-linked-part-src"] {
        let b = gen(name);
        assert!(matches!(duplicate_page(&b, 0), Err(WriteError::Unsupported(_))), "{name}");
    }
    // A single box of a chain on the page where the tail is.
    assert!(matches!(
        duplicate_page(&gen("dup-linked-tail-src"), 1),
        Err(WriteError::Unsupported(_))
    ));
}

/// Writes our duplicates for a manual Publisher check (git-ignored out/page-dup-full/);
/// run with `--ignored`, then tools/verify_duplicate_files.ps1.
#[kernpage_samples::test]
#[ignore = "writes files for a manual Publisher check"]
fn write_full_duplicate_samples_for_publisher() {
    let dir = root().join("out/page-dup-full");
    std::fs::create_dir_all(&dir).unwrap();
    for case in [
        "dup-group",
        "dup-group-nested",
        "dup-table",
        "dup-linked",
        "dup-linked2",
        "dup-linked-between",
    ] {
        let out = duplicate_page(&gen(&format!("{case}-src")), 0).unwrap();
        std::fs::write(dir.join(format!("{case}.pub")), &out).unwrap();
        // The copy duplicated again (a copy of a copy).
        std::fs::write(dir.join(format!("{case}-twice.pub")), duplicate_page(&out, 1).unwrap()).unwrap();
    }
    for name in ["group", "table"] {
        if let Some(b) = kernpage_samples::read_opt(&format!("gen/{name}.pub")) {
            std::fs::write(dir.join(format!("{name}-sample.pub")), duplicate_page(&b, 0).unwrap()).unwrap();
        }
    }
}
