//! Drop caps (spec 4W): paragraph items 0x208 (height in lines; present = a drop cap), 0x22C
//! (lines raised), 0x22D (letters), 0x253 (font index), 0x254 / 0x255 (bold, italic) and the
//! nested 0x256 / 0x200 (colour index in the text colour list).

use crate::color::Color;
use serde::{Deserialize, Serialize};

pub const PROP_LINES: u16 = 0x208;
pub const PROP_RAISED: u16 = 0x22C;
pub const PROP_LETTERS: u16 = 0x22D;
pub const PROP_FONT: u16 = 0x253;
pub const PROP_BOLD: u16 = 0x254;
pub const PROP_ITALIC: u16 = 0x255;
pub const PROP_COLOR: u16 = 0x256;
/// The sub-item of 0x256 that holds the colour index.
pub const COLOR_INDEX: u16 = 0x200;

/// Largest height and number of letters the editor offers.
pub const MAX_LINES: u32 = 10;
pub const MAX_LETTERS: u32 = 15;

/// The drop cap of a paragraph: its first `letters` characters are drawn large.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropCap {
    /// Height of the cap in lines of text (1 or more).
    pub lines: u32,
    /// How many of those lines the cap rises above the first line (0 = dropped into the text).
    #[serde(default)]
    pub raised: u32,
    /// Number of letters that make the cap.
    pub letters: u32,
    /// Font of the cap; `None` = the paragraph's font.
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    /// Colour of the cap; `None` = the text colour.
    #[serde(default)]
    pub color: Option<Color>,
}

impl DropCap {
    /// A cap of `lines` lines, one letter, dropped into the text, in the paragraph's look.
    pub fn dropped(lines: u32) -> DropCap {
        DropCap {
            lines,
            raised: 0,
            letters: 1,
            font: None,
            bold: false,
            italic: false,
            color: None,
        }
    }

    /// The cap with every number inside what the editor offers: 1 to 10 lines, 1 to 15
    /// letters, and at least one line left inside the text when raised.
    pub fn clamped(mut self) -> DropCap {
        self.lines = self.lines.clamp(1, MAX_LINES);
        self.letters = self.letters.clamp(1, MAX_LETTERS);
        self.raised = self.raised.min(self.lines - 1);
        self.font = self.font.filter(|f| !f.is_empty());
        self
    }

    /// Lines of text that are indented beside the cap.
    pub fn indented_lines(&self) -> u32 {
        self.lines.saturating_sub(self.raised).max(1)
    }
}
