//! Paragraph tab stops (research 2026-11-29): the item `0x232` of a paragraph record, and the
//! rule that turns a tab character into a gap, with an optional leader, up to the next stop.
//!
//! Stored form: item `0x232` (class 16, raw bytes) holds the items `0x227` (class 3, the
//! number of stops) and `0x228` (class 17, a block of one record per stop, ids 0, 1, ..., sorted
//! by position). A stop record has `0` (class 4): the position in EMU from the left text edge;
//! `1` (class 2, absent = left): `0x6001` right, `0x6002` centre, `0x6003` decimal; `2`
//! (class 3, absent = none): the leader character code (`.` dots, `-` dashes, `_` line,
//! U+00B7 bullets).

use crate::items::{self, Item, Value};
use serde::{Deserialize, Serialize};

/// Paragraph property id of the tab-stop list.
pub const PROP_TABS: u16 = 0x232;
const TAB_COUNT: u16 = 0x227;
const TAB_LIST: u16 = 0x228;
const ENTRY_POSITION: u16 = 0;
const ENTRY_ALIGNMENT: u16 = 1;
const ENTRY_LEADER: u16 = 2;
const EMU_PER_POINT: f32 = 12_700.0;
/// The distance between default tab stops, points (half an inch).
pub const DEFAULT_TAB_INTERVAL_PT: f32 = 36.0;
/// Publisher keeps at most this many stops in a paragraph (no limit was found; a guard).
pub const MAX_TABS: usize = 64;

/// How the text after a tab sits at its stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabAlign {
    /// The text starts at the stop.
    #[default]
    Left,
    /// The text is centred on the stop.
    Center,
    /// The text ends at the stop.
    Right,
    /// The decimal point (or the end of a number) is at the stop.
    Decimal,
}

impl TabAlign {
    fn from_code(c: u64) -> TabAlign {
        match c & 0xFF {
            1 => TabAlign::Right,
            2 => TabAlign::Center,
            3 => TabAlign::Decimal,
            _ => TabAlign::Left,
        }
    }

    fn code(self) -> Option<u16> {
        match self {
            TabAlign::Left => None,
            TabAlign::Right => Some(0x6001),
            TabAlign::Center => Some(0x6002),
            TabAlign::Decimal => Some(0x6003),
        }
    }
}

/// The characters that fill the gap before a tab stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabLeader {
    #[default]
    None,
    Dots,
    Dashes,
    /// A continuous line (underscores).
    Line,
    Bullets,
    /// Any other character code Publisher accepts.
    Other(char),
}

impl TabLeader {
    /// The character repeated to fill the gap, `None` for no leader.
    pub fn character(self) -> Option<char> {
        match self {
            TabLeader::None => None,
            TabLeader::Dots => Some('.'),
            TabLeader::Dashes => Some('-'),
            TabLeader::Line => Some('_'),
            TabLeader::Bullets => Some('\u{B7}'),
            TabLeader::Other(c) => Some(c),
        }
    }

    pub fn from_char(c: char) -> TabLeader {
        match c {
            '.' => TabLeader::Dots,
            '-' => TabLeader::Dashes,
            '_' => TabLeader::Line,
            '\u{B7}' => TabLeader::Bullets,
            other => TabLeader::Other(other),
        }
    }
}

/// One tab stop of a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabStop {
    /// Position in points from the left edge of the text area.
    pub pos_pt: f32,
    #[serde(default)]
    pub align: TabAlign,
    #[serde(default)]
    pub leader: TabLeader,
}

impl TabStop {
    pub fn left(pos_pt: f32) -> TabStop {
        TabStop {
            pos_pt,
            align: TabAlign::Left,
            leader: TabLeader::None,
        }
    }
}

/// `stops` sorted by position, positions rounded to whole EMU, equal positions merged (the
/// last wins), at most [`MAX_TABS`]: the form that is stored and compared.
pub fn normalized(stops: &[TabStop]) -> Vec<TabStop> {
    let mut v: Vec<TabStop> = stops
        .iter()
        .filter(|t| t.pos_pt.is_finite() && t.pos_pt >= 0.0)
        .map(|t| TabStop {
            pos_pt: (t.pos_pt * EMU_PER_POINT).round() / EMU_PER_POINT,
            ..*t
        })
        .collect();
    v.sort_by(|a, b| a.pos_pt.total_cmp(&b.pos_pt));
    let mut out: Vec<TabStop> = Vec::with_capacity(v.len());
    for t in v {
        match out.last_mut() {
            Some(last) if (last.pos_pt - t.pos_pt).abs() < 1.0 / EMU_PER_POINT => *last = t,
            _ => out.push(t),
        }
    }
    out.truncate(MAX_TABS);
    out
}

/// The tab stops of a paragraph record (empty when it has none).
pub fn read_tabs(record: &[Item]) -> Vec<TabStop> {
    let Some(Value::Raw(raw)) = items::find(record, PROP_TABS).map(|i| &i.value) else {
        return Vec::new();
    };
    let mut block = Vec::with_capacity(raw.len() + 4);
    block.extend_from_slice(&((raw.len() + 4) as u32).to_le_bytes());
    block.extend_from_slice(raw);
    let Ok(inner) = items::decode_block(&block, 0) else {
        return Vec::new();
    };
    let Some(Value::Record(entries) | Value::List(entries)) =
        items::find(&inner, TAB_LIST).map(|i| &i.value)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries {
        let Value::Record(fields) = &e.value else {
            continue;
        };
        let Some(pos) = items::find_int(fields, ENTRY_POSITION) else {
            continue;
        };
        out.push(TabStop {
            pos_pt: pos as u32 as f32 / EMU_PER_POINT,
            align: items::find_int(fields, ENTRY_ALIGNMENT).map_or(TabAlign::Left, TabAlign::from_code),
            leader: items::find_int(fields, ENTRY_LEADER)
                .and_then(|c| char::from_u32(c as u32))
                .filter(|&c| c != '\0')
                .map_or(TabLeader::None, TabLeader::from_char),
        });
    }
    normalized(&out)
}

fn put_item(out: &mut Vec<u8>, id: u16, class: u8, payload: &[u8]) {
    out.extend_from_slice(&items::header(id, class));
    out.extend_from_slice(payload);
}

/// The whole item `0x232` (header included) for `stops`, or `None` for no stops.
pub fn encode_tabs(stops: &[TabStop]) -> Option<Vec<u8>> {
    let stops = normalized(stops);
    if stops.is_empty() {
        return None;
    }
    let mut list = Vec::new();
    for (i, t) in stops.iter().enumerate() {
        let mut entry = Vec::new();
        put_item(
            &mut entry,
            ENTRY_POSITION,
            4,
            &((f64::from(t.pos_pt) * f64::from(EMU_PER_POINT)).round() as u32).to_le_bytes(),
        );
        if let Some(a) = t.align.code() {
            put_item(&mut entry, ENTRY_ALIGNMENT, 2, &a.to_le_bytes());
        }
        if let Some(c) = t.leader.character() {
            put_item(&mut entry, ENTRY_LEADER, 3, &(c as u32 as u16).to_le_bytes());
        }
        put_item(&mut list, i as u16, 17, &((entry.len() + 4) as u32).to_le_bytes());
        list.extend_from_slice(&entry);
    }
    let mut raw = Vec::new();
    put_item(&mut raw, TAB_COUNT, 3, &(stops.len() as u16).to_le_bytes());
    put_item(&mut raw, TAB_LIST, 17, &((list.len() + 4) as u32).to_le_bytes());
    raw.extend_from_slice(&list);
    let mut item = Vec::new();
    put_item(&mut item, PROP_TABS, 16, &((raw.len() + 4) as u32).to_le_bytes());
    item.extend_from_slice(&raw);
    Some(item)
}

/// Where a tab character sends the text, and what fills the gap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabPlacement {
    /// The stop used (points from the left text edge), or the default grid position.
    pub stop_pt: f32,
    pub align: TabAlign,
    pub leader: TabLeader,
    /// Where the text after the tab starts: the gap runs from the tab's own x to here.
    pub text_x_pt: f32,
}

/// The first stop to the right of `x_pt`: a custom stop, else the next multiple of `interval`
/// beyond the last custom stop (default stops left of a custom stop do not exist).
pub fn next_stop(stops: &[TabStop], x_pt: f32, interval: f32) -> TabStop {
    const EPS: f32 = 0.01;
    if let Some(t) = stops.iter().find(|t| t.pos_pt > x_pt + EPS) {
        return *t;
    }
    let interval = if interval > 0.0 { interval } else { DEFAULT_TAB_INTERVAL_PT };
    let from = stops.last().map_or(0.0, |t| t.pos_pt).max(x_pt);
    let n = (from / interval + EPS).floor() + 1.0;
    TabStop::left(n * interval)
}

/// Place one tab. `x_pt` is where the tab character starts (points from the left text
/// edge); `after_w` the width of the text between this tab and the next tab or the end of
/// the line; `to_decimal_w` the width of that text up to its decimal point (the whole text
/// when it has none). The text never starts left of `x_pt`.
pub fn place_tab(
    stops: &[TabStop],
    x_pt: f32,
    after_w: f32,
    to_decimal_w: f32,
    interval: f32,
) -> TabPlacement {
    let stop = next_stop(stops, x_pt, interval);
    let start = match stop.align {
        TabAlign::Left => stop.pos_pt,
        TabAlign::Right => stop.pos_pt - after_w,
        TabAlign::Center => stop.pos_pt - after_w / 2.0,
        TabAlign::Decimal => stop.pos_pt - to_decimal_w,
    };
    TabPlacement {
        stop_pt: stop.pos_pt,
        align: stop.align,
        leader: stop.leader,
        text_x_pt: start.max(x_pt),
    }
}

/// How many `unit_w`-wide leader characters fill `gap_w`, and the space left over (the
/// leader starts after it, so that the characters end exactly at the next text).
pub fn leader_fill(gap_w: f32, unit_w: f32) -> (usize, f32) {
    if gap_w <= 0.0 || unit_w <= 0.0 || !gap_w.is_finite() || !unit_w.is_finite() {
        return (0, gap_w.max(0.0));
    }
    let n = (gap_w / unit_w).floor();
    (n as usize, gap_w - n * unit_w)
}

/// One piece of a tabbed paragraph, in drawing order.
#[derive(Debug, Clone, PartialEq)]
pub struct TabSeg {
    /// Index of the run the piece belongs to (its font and colour).
    pub run: usize,
    /// The text of the piece; a tab is shown as one space.
    pub text: String,
    /// Extra space before the piece, in the caller's unit.
    pub leading: f32,
    /// For a tab: the gap it fills and the leader character, if any.
    pub tab: Option<TabGap>,
}

/// The gap a tab character leaves: starts `x` after the start of the line and is `width`
/// wide (the tab's own space included), in the caller's unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabGap {
    pub x: f32,
    pub width: f32,
    pub leader: TabLeader,
    pub align: TabAlign,
}

/// Cut the runs of a paragraph at its tab characters and line breaks and give each tab its
/// gap. `runs` are the run texts; `width(run, text)` the width of a piece of text and
/// `space(run)` the width of one space in that run's font, both in one unit of length, of which
/// `per_pt` make one point. `origin_pt` is where the first line's text starts (points from the
/// left text edge), `rest_pt` where the lines after a line break start. Tab stops count
/// from the text edge, not from the indent. Text after a tab sits at the stop by the stop's
/// alignment; widths are those of the text up to the next tab or line break, laid out in a
/// single line (a wrapped line is not handled).
pub fn tab_segments(
    runs: &[&str],
    stops: &[TabStop],
    origin_pt: f32,
    rest_pt: f32,
    per_pt: f32,
    width: &mut dyn FnMut(usize, &str) -> f32,
    space: &mut dyn FnMut(usize) -> f32,
) -> Vec<TabSeg> {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Text,
        Tab,
        Newline,
    }
    // Pieces: (run, kind, text).
    let mut pieces: Vec<(usize, Kind, String)> = Vec::new();
    for (ri, text) in runs.iter().enumerate() {
        let mut cur = String::new();
        for ch in text.chars() {
            if ch == '\t' || ch == '\n' {
                if !cur.is_empty() {
                    pieces.push((ri, Kind::Text, std::mem::take(&mut cur)));
                }
                pieces.push((ri, if ch == '\t' { Kind::Tab } else { Kind::Newline }, ch.to_string()));
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() {
            pieces.push((ri, Kind::Text, cur));
        }
    }
    let per_pt = if per_pt > 0.0 { per_pt } else { 1.0 };
    let mut out = Vec::new();
    let mut origin = origin_pt;
    let mut x = 0.0f32;
    for i in 0..pieces.len() {
        let (run, kind, ref text) = pieces[i];
        match kind {
            Kind::Text => {
                out.push(TabSeg { run, text: text.clone(), leading: 0.0, tab: None });
                x += width(run, text);
            }
            Kind::Newline => {
                out.push(TabSeg { run, text: "
".into(), leading: 0.0, tab: None });
                x = 0.0;
                origin = rest_pt;
            }
            Kind::Tab => {
                // The text after the tab up to the next tab or line break.
                let mut after = 0.0f32;
                let mut to_point = 0.0f32;
                let mut seen_point = false;
                for (r2, k2, t2) in pieces[i + 1..].iter().take_while(|p| p.1 == Kind::Text) {
                    let _ = k2;
                    after += width(*r2, t2);
                    if !seen_point {
                        match t2.find('.') {
                            Some(at) => {
                                to_point += width(*r2, &t2[..at]);
                                seen_point = true;
                            }
                            None => to_point += width(*r2, t2),
                        }
                    }
                }
                let here_pt = origin + x / per_pt;
                let placed = place_tab(
                    stops,
                    here_pt,
                    after / per_pt,
                    to_point / per_pt,
                    DEFAULT_TAB_INTERVAL_PT,
                );
                let advance = ((placed.text_x_pt - here_pt) * per_pt).max(0.0);
                let sp = space(run);
                let leading = (advance - sp).max(0.0);
                out.push(TabSeg {
                    run,
                    text: " ".into(),
                    leading,
                    tab: Some(TabGap {
                        x,
                        width: leading + sp,
                        leader: placed.leader,
                        align: placed.align,
                    }),
                });
                x += leading + sp;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(pos: f32, align: TabAlign, leader: TabLeader) -> TabStop {
        TabStop {
            pos_pt: pos,
            align,
            leader,
        }
    }

    #[test]
    fn stored_form_matches_publishers_own_bytes() {
        // Research 2026-11-29: a right tab at 100 pt with a dot leader.
        let item = encode_tabs(&[stop(100.0, TabAlign::Right, TabLeader::Dots)]).unwrap();
        let hex: String = item.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            concat!(
                "3282", "22000000", "271a0100", "288a18000000", "0088", "12000000",
                "0020f0601300", "01100160", "02182e00"
            )
        );
    }

    #[test]
    fn encode_then_read_round_trips() {
        let stops = vec![
            stop(50.0, TabAlign::Left, TabLeader::None),
            stop(150.5, TabAlign::Center, TabLeader::Dashes),
            stop(300.0, TabAlign::Right, TabLeader::Dots),
            stop(400.0, TabAlign::Decimal, TabLeader::Line),
            stop(450.0, TabAlign::Left, TabLeader::Bullets),
        ];
        let bytes = encode_tabs(&stops).unwrap();
        let mut block = ((bytes.len() + 4) as u32).to_le_bytes().to_vec();
        block.extend_from_slice(&bytes);
        let record = items::decode_block(&block, 0).unwrap();
        assert_eq!(read_tabs(&record), stops);
    }

    #[test]
    fn no_stops_means_no_item() {
        assert!(encode_tabs(&[]).is_none());
        assert!(read_tabs(&[]).is_empty());
    }

    #[test]
    fn stops_are_sorted_and_merged() {
        let n = normalized(&[
            stop(150.0, TabAlign::Left, TabLeader::None),
            stop(50.0, TabAlign::Left, TabLeader::None),
            stop(50.0, TabAlign::Right, TabLeader::Dots),
        ]);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].pos_pt, 50.0);
        assert_eq!(n[0].align, TabAlign::Right);
    }

    #[test]
    fn a_left_stop_starts_the_text_at_the_stop() {
        let p = place_tab(&[TabStop::left(100.0)], 30.0, 20.0, 20.0, 36.0);
        assert_eq!(p.text_x_pt, 100.0);
        assert_eq!(p.align, TabAlign::Left);
    }

    #[test]
    fn a_right_stop_ends_the_text_at_the_stop() {
        let stops = [stop(300.0, TabAlign::Right, TabLeader::Dots)];
        let p = place_tab(&stops, 80.0, 25.0, 25.0, 36.0);
        assert_eq!(p.text_x_pt, 275.0);
        assert_eq!(p.leader, TabLeader::Dots);
    }

    #[test]
    fn a_centre_stop_centres_the_text() {
        let stops = [stop(200.0, TabAlign::Center, TabLeader::None)];
        assert_eq!(place_tab(&stops, 10.0, 40.0, 40.0, 36.0).text_x_pt, 180.0);
    }

    #[test]
    fn a_decimal_stop_puts_the_point_at_the_stop() {
        let stops = [stop(200.0, TabAlign::Decimal, TabLeader::None)];
        assert_eq!(place_tab(&stops, 10.0, 50.0, 30.0, 36.0).text_x_pt, 170.0);
    }

    #[test]
    fn text_too_wide_for_a_right_stop_starts_where_the_tab_is() {
        let stops = [stop(100.0, TabAlign::Right, TabLeader::None)];
        assert_eq!(place_tab(&stops, 60.0, 90.0, 90.0, 36.0).text_x_pt, 60.0);
    }

    #[test]
    fn past_the_last_stop_the_default_grid_continues() {
        let stops = [TabStop::left(50.0)];
        assert_eq!(next_stop(&stops, 20.0, 36.0).pos_pt, 50.0);
        assert_eq!(next_stop(&stops, 50.0, 36.0).pos_pt, 72.0);
        assert_eq!(next_stop(&stops, 75.0, 36.0).pos_pt, 108.0);
        assert_eq!(next_stop(&[], 0.0, 36.0).pos_pt, 36.0);
        assert_eq!(next_stop(&[], 36.0, 36.0).pos_pt, 72.0);
    }

    #[test]
    fn leader_fill_counts_whole_characters() {
        assert_eq!(leader_fill(100.0, 3.0), (33, 1.0));
        assert_eq!(leader_fill(2.0, 3.0), (0, 2.0));
        assert_eq!(leader_fill(-5.0, 3.0), (0, 0.0));
    }

    fn seg_widths(runs: &[&str], stops: &[TabStop], origin: f32) -> Vec<TabSeg> {
        // 6 units per character, 1 unit per point, a space is 6 wide.
        tab_segments(
            runs,
            stops,
            origin,
            origin,
            1.0,
            &mut |_, t| 6.0 * t.chars().count() as f32,
            &mut |_| 6.0,
        )
    }

    #[test]
    fn a_right_tab_with_dots_fills_up_to_the_stop() {
        // "LESSON" (36 wide), tab, "12" (12 wide): the right stop at 200 puts "12" at 188..200.
        let stops = [stop(200.0, TabAlign::Right, TabLeader::Dots)];
        let segs = seg_widths(&["LESSON	12"], &stops, 0.0);
        assert_eq!(segs.len(), 3);
        let gap = segs[1].tab.unwrap();
        assert_eq!(gap.x, 36.0);
        assert_eq!(gap.leader, TabLeader::Dots);
        // The tab starts at 36 and the text after it at 188: the gap is 152 wide.
        assert_eq!(gap.width, 152.0);
        assert_eq!(segs[1].leading + 6.0, 152.0);
        assert_eq!(segs[2].text, "12");
    }

    #[test]
    fn the_text_edge_not_the_indent_is_where_stops_count_from() {
        // A paragraph indented 20 pt: its text starts at 20, so the stop at 100 is 80 further.
        let stops = [TabStop::left(100.0)];
        let segs = seg_widths(&["ab	cd"], &stops, 20.0);
        let gap = segs[1].tab.unwrap();
        assert_eq!(gap.x, 12.0);
        assert_eq!(gap.width, 100.0 - 20.0 - 12.0);
    }

    #[test]
    fn a_line_break_starts_over() {
        let stops = [TabStop::left(100.0)];
        let segs = seg_widths(&["ab
cd	ef"], &stops, 0.0);
        let gap = segs.iter().find_map(|s| s.tab).unwrap();
        assert_eq!(gap.x, 12.0, "measured from the start of the new line");
        assert_eq!(gap.width, 88.0);
    }

    #[test]
    fn tabs_in_several_runs_use_the_widths_of_each() {
        let stops = [stop(150.0, TabAlign::Center, TabLeader::None)];
        // Run 0 "x" then a tab in run 1, then "abcd" in run 2 (24 wide, centred on 150).
        let segs = seg_widths(&["x", "	", "abcd"], &stops, 0.0);
        let gap = segs[1].tab.unwrap();
        assert_eq!(segs[1].run, 1);
        assert_eq!(gap.x, 6.0);
        assert_eq!(gap.width, 150.0 - 12.0 - 6.0);
    }

    #[test]
    fn default_stops_apply_without_custom_ones() {
        let segs = seg_widths(&["a	b"], &[], 0.0);
        let gap = segs[1].tab.unwrap();
        assert_eq!(gap.width, 36.0 - 6.0);
    }
}
