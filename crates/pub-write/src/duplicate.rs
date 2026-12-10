//! Duplicate a page (spec 4P.5, 4ZD): a new page right after the source plus a clone of every
//! child (text boxes, AutoShapes, lines, pictures, groups with their members, tables, and
//! linked text boxes whose whole chain is on the page). Every cloned story is a new Quill
//! story holding a copy of the source story with its full formatting; the boxes of a chain
//! share one new story and are not linked to the original.

use super::group::{
    drawing_counters, group_counters, install, items_of, list_bytes, list_ids, put, rd, Body, Cts,
    EscherDoc, Rec,
};
use super::pages::{add_page, adjust_crefs, bump_item, picture_indexes};
use super::quill;
use super::textbox::append_record;
use super::{install_quill, Result, WriteError};
use pub_format::Streams;
use std::collections::HashMap;

const KIND_SHAPE: u64 = 1;
const KIND_TABLE: u64 = 16;
const KIND_GROUP: u64 = 48;
const KIND_TABLE_CELLS: u64 = 99;
const KIND_PICTURE_FILE: u64 = 102;
const KIND_STORY_MAP: u64 = 97;
const KIND_STORY_INFO: u64 = 101;
const ITEM_STORY: u16 = 39;
const ITEM_PICTURE_REF: u16 = 58;
const ITEM_TABLE_CELLS_REF: u16 = 107;
const ITEM_GROUP_SERIAL: u16 = 12;
const ITEM_GROUP_MEMBERS: u16 = 21;
/// Object 256 item 35: the serial counter (a page and every cloned group take one).
const ITEM_SERIAL: u16 = 35;
/// Overlap bookkeeping (spec 4L.2) is page specific; Publisher drops it on clones.
const DROPPED: [u16; 3] = [45, 70, 71];

fn unsupported<T>(m: impl Into<String>) -> Result<T> {
    Err(WriteError::Unsupported(m.into()))
}

/// One Contents object to clone, in the order Publisher numbers them: a page child, then
/// its own children (a group's members in z-order, a picture's file name, a table's cells).
struct Node {
    old: u32,
    kind: u64,
    /// Index of the owner in the node list (`None`: a child of the page).
    owner: Option<usize>,
    /// The story (item 39) of a text box or table.
    story: Option<u32>,
    new: u32,
}

fn int_item(cts: &Cts, slot: usize, id: u16) -> Result<Option<u32>> {
    let off = cts.offset(slot)?;
    Ok(items_of(&cts.blocks, off)?
        .into_iter()
        .find(|i| i.0 == id && i.3 - i.2 == 4)
        .map(|(_, _, p, _)| rd(&cts.blocks, p))
        .transpose()?)
}

/// The page children and everything below them, depth first.
fn collect(cts: &Cts, obj: u32, owner: Option<usize>, out: &mut Vec<Node>) -> Result<()> {
    let slot = obj as usize;
    let kind = cts.kind(slot);
    let Some(kind @ (KIND_SHAPE | KIND_TABLE | KIND_GROUP)) = kind else {
        return unsupported(format!(
            "the page holds an object of kind {}",
            kind.map_or_else(|| "?".to_string(), |v| v.to_string())
        ));
    };
    let me = out.len();
    out.push(Node {
        old: obj,
        kind,
        owner,
        story: int_item(cts, slot, ITEM_STORY)?,
        new: 0,
    });
    // Everything that hangs below the object must be understood.
    let below: Vec<u32> = (0..cts.entries.len() as u32)
        .filter(|&i| cts.kind(i as usize).is_some() && cts.parent(i as usize).ok() == Some(slot))
        .collect();
    if kind == KIND_GROUP {
        let off = cts.offset(slot)?;
        let members = items_of(&cts.blocks, off)?
            .into_iter()
            .find(|i| i.0 == ITEM_GROUP_MEMBERS)
            .ok_or_else(|| WriteError::Unsupported(format!("group {obj} has no member list")))?;
        let ids = list_ids(&cts.blocks, members.2, members.3)?;
        if ids.len() != below.len() || below.iter().any(|b| !ids.contains(b)) {
            return unsupported(format!("group {obj} has objects that are not members"));
        }
        for m in ids {
            collect(cts, m, Some(me), out)?;
        }
    } else {
        let sub_kind = if kind == KIND_TABLE { KIND_TABLE_CELLS } else { KIND_PICTURE_FILE };
        for c in below {
            if cts.kind(c as usize) != Some(sub_kind) {
                return unsupported(format!("shape {obj} has an unsupported child object {c}"));
            }
            out.push(Node {
                old: c,
                kind: sub_kind,
                owner: Some(me),
                story: None,
                new: 0,
            });
        }
    }
    Ok(())
}

/// The records of registry object `slot` (`00 88 <len> <items>`).
fn registry_records(cts: &Cts, slot: usize) -> Result<Vec<Vec<u8>>> {
    let off = cts.offset(slot)?;
    let items = items_of(&cts.blocks, off)?;
    // A registry of a file without text has no list yet.
    let Some(&(_, _, lp, le)) = items.iter().find(|i| i.0 == 2) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut pos = lp + 4;
    while pos < le {
        let len = rd(&cts.blocks, pos + 2)? as usize;
        if cts.blocks[pos + 1] >> 3 != 17 || pos + 2 + len > le {
            return Err(WriteError::Pages("unexpected registry record".into()));
        }
        out.push(cts.blocks[pos..pos + 2 + len].to_vec());
        pos += 2 + len;
    }
    Ok(out)
}

/// Item `id` of a registry record as an integer (2 or 4 bytes).
fn rec_item(rec: &[u8], id: u16) -> Option<u32> {
    let (_, _, p, e) = items_of(rec, 2).ok()?.into_iter().find(|i| i.0 == id)?;
    match e - p {
        2 => Some(u32::from(u16::from_le_bytes([rec[p], rec[p + 1]]))),
        4 => rd(rec, p).ok(),
        _ => None,
    }
}

fn set_rec_item(rec: &mut [u8], id: u16, v: u32) -> Result<()> {
    let at = items_of(rec, 2)?
        .into_iter()
        .find(|i| i.0 == id && i.3 - i.2 == 4)
        .ok_or_else(|| WriteError::Pages(format!("registry record lacks item {id}")))?
        .2;
    put(rec, at, v)
}

/// Rewrite the Escher containers of one cloned page child: new shape ids (spids), Contents
/// object ids and story numbers. Returns the number of shapes (0xF004) in it.
fn remap_container(
    rec: &mut Rec,
    spid: &mut u32,
    ids: &HashMap<u32, u32>,
    stories: &HashMap<u32, Option<u32>>,
    tables: &[u32],
    seen: &mut Vec<u32>,
) -> Result<u32> {
    match rec.ty {
        0xF003 => {
            let mut n = 0;
            for k in rec.kids_mut()? {
                n += remap_container(k, spid, ids, stories, tables, seen)?;
            }
            Ok(n)
        }
        0xF004 => {
            let old = rec
                .object()
                .ok_or_else(|| WriteError::Unsupported("an Escher shape has no object".into()))?;
            let Some(&new_id) = ids.get(&old) else {
                return unsupported(format!("Escher shape of object {old} is not cloned"));
            };
            let story = stories.get(&old).copied().flatten();
            *spid += 1;
            seen.push(old);
            for k in rec.kids_mut()? {
                match k.ty {
                    0xF00A => put(k.data_mut()?, 0, *spid)?,
                    0xF00B => {
                        // Publisher adds property 0x007f = 0x01000000 to a cloned table (4ZD).
                        if tables.contains(&old) && !k.data_mut()?.chunks(6).any(|c| c[..2] == [0x7f, 0]) {
                            let d = k.data_mut()?;
                            d.splice(0..0, [0x7f, 0, 0, 0, 0, 1]);
                            k.vi += 1 << 4;
                        }
                        if let Some(st) = story {
                            let cnt = usize::from(k.vi >> 4);
                            let d = k.data_mut()?;
                            if let Some(at) = (0..cnt).find(|i| {
                                d.get(6 * i..6 * i + 2)
                                    .is_some_and(|b| b[0] == 0x80 && b[1] & 0x3F == 0)
                            }) {
                                put(d, 6 * at + 2, st)?;
                            }
                        }
                    }
                    0xF011 => {
                        let d = k.data_mut()?;
                        if d.len() != 10 {
                            return unsupported("unexpected client data in an Escher container");
                        }
                        put(d, 6, new_id)?;
                    }
                    0xF00D => {
                        if let Some(st) = story {
                            let d = k.data_mut()?;
                            if d.len() != 10 {
                                return unsupported("unexpected text client data");
                            }
                            put(d, 6, st)?;
                        }
                    }
                    _ => {}
                }
            }
            // Publisher gives a cloned group's own shape record a property table with the one
            // property 0x0388 = 0 (spec 4ZD).
            let kids = rec.kids_mut()?;
            if kids.iter().any(|k| k.ty == 0xF009) && !kids.iter().any(|k| k.ty == 0xF00B) {
                let at = kids.iter().position(|k| k.ty == 0xF00A).map_or(0, |i| i + 1);
                kids.insert(at, Rec::atom(0x13 | (1 << 4), 0xF00B, vec![0x88, 0x03, 0, 0, 0, 0]));
            }
            Ok(1)
        }
        _ => Ok(0),
    }
}

/// Duplicate document page `index` (0-based); the copy becomes page `index + 1`.
/// Groups (with their members), tables and linked text boxes whose whole chain is on the
/// page are cloned with it. A chain that continues on another page is refused with
/// [`WriteError::Unsupported`], like any content the writer does not know; nothing is
/// half-copied.
pub fn duplicate_page(input: &[u8], index: usize) -> Result<Vec<u8>> {
    let doc = pub_format::read_bytes(input)?;
    let page = doc.pages.get(index).ok_or(WriteError::NoSuchPage(index))?;
    let streams = Streams::from_cfb(input)?;
    let cts0 = Cts::parse(&streams.contents)?;
    let kid_ids = cts0.child_ids(page.object_number as usize)?;
    let numbers = doc.story_numbers();

    // ---- Validate and collect the objects (z-order, depth first).
    let mut nodes: Vec<Node> = Vec::new();
    for &k in &kid_ids {
        collect(&cts0, k, None, &mut nodes)?;
    }
    // A story shared with an object off the page (a chain that runs on) is not copied.
    let on_page: Vec<u32> = nodes.iter().map(|n| n.old).collect();
    for slot in 0..cts0.entries.len() {
        if !matches!(cts0.kind(slot), Some(KIND_SHAPE | KIND_TABLE)) || on_page.contains(&(slot as u32)) {
            continue;
        }
        if let Some(st) = int_item(&cts0, slot, ITEM_STORY)? {
            if nodes.iter().any(|n| n.story == Some(st)) {
                return unsupported("the page holds linked text boxes whose chain continues on another page");
            }
        }
    }

    // ---- Quill: copy the stories of the text-bearing objects.
    // Publisher processes the shapes last-to-first: the last text box gets the lowest new
    // story number and its text comes first (spec 4P.5); the boxes of a chain share one
    // story, numbered where the first of them is met (spec 4ZD).
    let mut src_idx = Vec::new();
    let mut story_order: Vec<u32> = Vec::new();
    for n in nodes.iter().rev() {
        if let Some(sn) = n.story {
            if story_order.contains(&sn) {
                continue;
            }
            let Some(i) = numbers.iter().position(|&x| x == sn) else {
                return unsupported(format!("story {sn} is not in the Quill stream"));
            };
            src_idx.push(i);
            story_order.push(sn);
        }
    }
    let new_quill = if src_idx.is_empty() {
        None
    } else {
        Some(quill::duplicate_stories(&streams.quill, &src_idx)?)
    };
    let mut new_numbers = new_quill
        .as_ref()
        .map(|q| q.1.clone())
        .unwrap_or_default()
        .into_iter();
    let story_map: HashMap<u32, u32> = story_order.into_iter().zip(new_numbers.by_ref()).collect();

    // ---- The new page (blank), then its children.
    let paged = add_page(input, Some(index))?;
    let new_page = pub_format::read_bytes(&paged)?
        .pages
        .get(index + 1)
        .map(|p| p.object_number)
        .ok_or_else(|| WriteError::Pages("the new page was not found".into()))?;
    let s1 = Streams::from_cfb(&paged)?;
    let mut cts = Cts::parse(&s1.contents)?;
    let mut esc = EscherDoc::parse(&s1.escher)?;
    // The background of the source page (spec 4Y.6) comes before the cloned shapes.
    super::background::copy_background(&mut cts, &mut esc, page.object_number as usize, new_page as usize)?;
    let (font0, _) = cts.tail()?;
    let reg_parent = cts
        .slot_of_kind(91)
        .ok_or_else(|| WriteError::Pages("the story root object (kind 91) is missing".into()))?;
    let slot_of = |cts: &Cts, kind: u64| {
        (0..cts.entries.len())
            .find(|&i| cts.kind(i) == Some(kind) && cts.parent(i).ok() == Some(reg_parent))
    };
    let regs = (slot_of(&cts, KIND_STORY_MAP), slot_of(&cts, KIND_STORY_INFO));
    if !story_map.is_empty() && (regs.0.is_none() || regs.1.is_none()) {
        return Err(WriteError::Pages(
            "the story registries (kinds 97 and 101) are missing".into(),
        ));
    }
    // The registry records of the source stories (copied before any is added).
    let recs_map = match regs.0 {
        Some(r) => registry_records(&cts, r)?,
        None => Vec::new(),
    };
    let recs_info = match regs.1 {
        Some(r) => registry_records(&cts, r)?,
        None => Vec::new(),
    };

    // New object ids, depth first, from the font slot up.
    let mut next = font0 as u32;
    let mut ids: HashMap<u32, u32> = HashMap::new();
    for n in &mut nodes {
        n.new = next;
        ids.insert(n.old, next);
        next += 1;
    }
    let root = cts.parent(new_page as usize)?;
    let mut pibs: Vec<u32> = Vec::new();
    for ni in 0..nodes.len() {
        let (old, new_id, kind) = (nodes[ni].old, nodes[ni].new, nodes[ni].kind);
        let owner_new = nodes[ni].owner.map_or(new_page, |o| nodes[o].new);
        // Contents body: story renumbered, references repointed, overlap items dropped.
        let off = cts.offset(old as usize)?;
        let mut body = vec![0u8; 4];
        for (id, h, p, e) in items_of(&cts.blocks, off)? {
            // A table clone drops item 42 too (spec 4ZD).
            if DROPPED.contains(&id) || (kind == KIND_TABLE && id == 42) {
                continue;
            }
            let four = e - p == 4;
            if id == ITEM_STORY {
                let Some(&ns) = nodes[ni].story.and_then(|s| story_map.get(&s)) else {
                    return unsupported("a story item without a story");
                };
                body.extend_from_slice(&cts.blocks[h..p]);
                body.extend_from_slice(&ns.to_le_bytes());
            } else if (id == ITEM_PICTURE_REF || id == ITEM_TABLE_CELLS_REF) && four {
                let Some(&nc) = ids.get(&rd(&cts.blocks, p)?) else {
                    return unsupported("a reference to an object that is not cloned");
                };
                body.extend_from_slice(&cts.blocks[h..p]);
                body.extend_from_slice(&nc.to_le_bytes());
            } else if kind == KIND_GROUP && id == ITEM_GROUP_MEMBERS {
                let members: Option<Vec<u32>> = list_ids(&cts.blocks, p, e)?
                    .iter()
                    .map(|m| ids.get(m).copied())
                    .collect();
                let Some(members) = members else {
                    return unsupported("a group member is not cloned");
                };
                body.extend_from_slice(&cts.blocks[h..p]);
                body.extend_from_slice(&list_bytes(&members));
            } else if kind == KIND_GROUP && id == ITEM_GROUP_SERIAL && e - p == 8 {
                // Publisher gives each cloned group the next document serial (spec 4ZD).
                let serial = bump_item(&mut cts, root as usize, ITEM_SERIAL, 1)?;
                body.extend_from_slice(&cts.blocks[h..p]);
                body.extend_from_slice(&((serial << 32) | 2).to_le_bytes());
            } else if cts.blocks[h + 1] >> 3 == 14 {
                return unsupported(format!("object {old} has an unknown reference (item {id})"));
            } else {
                body.extend_from_slice(&cts.blocks[h..e]);
            }
        }
        let n = body.len() as u32;
        body[..4].copy_from_slice(&n.to_le_bytes());
        let (font, at) = cts.tail()?;
        if font as u32 != new_id {
            return Err(WriteError::Pages("object id allocation drifted".into()));
        }
        cts.blocks.splice(at..at, body.iter().copied());
        cts.shift(at, true, body.len() as isize)?;
        let entry = cts.entries[old as usize].clone();
        cts.insert_entries(font, vec![entry])?;
        cts.set_int(font, 4, at)?;
        cts.set_int(font, 5, owner_new as usize)?;

    }

    // Escher: one container per page child (a group's holds its members' too), appended in
    // the order the source page's group lists them.
    let mut order: Vec<(usize, usize)> = Vec::new();
    for (ni, n) in nodes.iter().enumerate().filter(|(_, n)| n.owner.is_none()) {
        let pos = esc.drawings.iter().find_map(|(_, d)| {
            d.kids()
                .iter()
                .find(|r| r.ty == 0xF003)?
                .kids()
                .iter()
                .position(|k| matches!(k.ty, 0xF003 | 0xF004) && k.object() == Some(n.old))
        });
        order.push((pos.unwrap_or(usize::MAX), ni));
    }
    order.sort_unstable();
    for (_, ni) in order {
        let old = nodes[ni].old;
        let mut hit: Option<(usize, Rec)> = None;
        for (di, (_, d)) in esc.drawings.iter().enumerate() {
            if let Some(g) = d.kids().iter().find(|r| r.ty == 0xF003) {
                if let Some(k) = g
                    .kids()
                    .iter()
                    .find(|k| matches!(k.ty, 0xF003 | 0xF004) && k.object() == Some(old))
                {
                    hit = Some((di, k.clone()));
                }
            }
        }
        let Some((di, mut cont)) = hit else {
            return unsupported(format!("shape {old} has no Escher container"));
        };
        let drawing = &mut esc.drawings[di].1;
        let dgid = drawing.find(0xF008).map_or(0, |r| r.vi >> 4);
        let mut spid = match drawing.find(0xF008).map(|r| &r.body) {
            Some(Body::Atom(d)) => rd(d, 4)?,
            _ => return Err(WriteError::Pages("the drawing has no 0xF008".into())),
        };
        let stories: HashMap<u32, Option<u32>> = nodes
            .iter()
            .map(|n| (n.old, n.story.and_then(|s| story_map.get(&s)).copied()))
            .collect();
        let mut seen = Vec::new();
        let tables: Vec<u32> = nodes.iter().filter(|n| n.kind == KIND_TABLE).map(|n| n.old).collect();
        let shapes = remap_container(&mut cont, &mut spid, &ids, &stories, &tables, &mut seen)?;
        // Every cloned shape-like object below this child has its container in the clone.
        let mut want = vec![old];
        let mut stack = vec![ni];
        while let Some(o) = stack.pop() {
            for (j, m) in nodes.iter().enumerate() {
                if m.owner == Some(o) && matches!(m.kind, KIND_SHAPE | KIND_TABLE | KIND_GROUP) {
                    want.push(m.old);
                    stack.push(j);
                }
            }
        }
        if want.len() != seen.len() || want.iter().any(|w| !seen.contains(w)) {
            return unsupported(format!("shape {old}'s Escher container does not match its members"));
        }
        picture_indexes(&cont, &mut pibs);
        drawing_counters(drawing, shapes as i32, Some(spid))?;
        drawing
            .kids_mut()?
            .iter_mut()
            .find(|r| r.ty == 0xF003)
            .ok_or_else(|| WriteError::Pages("the drawing has no page group".into()))?
            .kids_mut()?
            .push(cont);
        group_counters(&mut esc.head, dgid, shapes as i32, shapes as i32)?;
    }
    if !pibs.is_empty() {
        adjust_crefs(&mut esc.head, &mut 0, &pibs, 1);
    }
    let new_ids: Vec<u32> = nodes.iter().filter(|n| n.owner.is_none()).map(|n| n.new).collect();
    if !new_ids.is_empty() {
        cts.set_child_ids(new_page as usize, &new_ids)?;
    }

    // Registries 283 / 284: a record per cloned story box (283) and per cloned story (284),
    // each a copy of the source's with the new story, object and ordinal (ascending story
    // number; the boxes of a chain in chain order).
    if let (Some(map), Some(info)) = regs {
        let mut r283: Vec<(u32, u32, Vec<u8>)> = Vec::new();
        for n in nodes.iter().filter(|n| n.story.is_some()) {
            let Some(&ns) = n.story.and_then(|s| story_map.get(&s)) else {
                continue;
            };
            // Tables are in 284 only.
            let Some(src) = recs_map.iter().find(|r| rec_item(r, 3) == Some(n.old)) else {
                continue;
            };
            let mut r = src.clone();
            set_rec_item(&mut r, 1, ns)?;
            set_rec_item(&mut r, 3, n.new)?;
            r283.push((ns, rec_item(src, 2).unwrap_or(0), r));
        }
        r283.sort_by_key(|r| (r.0, r.1));
        for (_, _, r) in &r283 {
            append_record(&mut cts, map, &|_, _| Ok(r[6..].to_vec()))?;
        }
        // A story's ordinal is its Quill MCLD record id: the ids above the high-water mark, in
        // the order the stories were copied (spec 4ZD).
        let high = if story_map.is_empty() { 0 } else { quill::mcld_high_water(&streams.quill)? };
        let mut stories: Vec<(u32, u32)> = story_map.iter().map(|(&o, &n)| (n, o)).collect();
        stories.sort_unstable();
        let mut ordinal = high;
        for (ns, old) in stories {
            let Some(src) = recs_info.iter().find(|r| rec_item(r, 1) == Some(old)) else {
                return Err(WriteError::Pages(format!("story {old} has no registry record")));
            };
            ordinal += 1;
            let mut r = src.clone();
            set_rec_item(&mut r, 1, ns)?;
            set_rec_item(&mut r, 7, ordinal)?;
            append_record(&mut cts, info, &|_, _| Ok(r[6..].to_vec()))?;
        }
    }
    let out = install(&paged, &cts.finish()?, &esc.to_bytes())?;
    match new_quill {
        Some((q, _)) => install_quill(&out, &q),
        None => Ok(out),
    }
}
