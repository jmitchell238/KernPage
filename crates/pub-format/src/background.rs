//! Page backgrounds (spec 4Y): the fill of the shape that item 10 of a page or master page object
//! points to. The shape is an ordinary Escher rectangle that covers the page; its fill properties
//! are the standard [MS-ODRAW] ones.

use crate::color::Color;
use crate::escher::Picture;
use serde::Serialize;

/// Fill type (0x0180): 0 solid, 1 pattern, 2 tiled picture ("texture"), 3 picture, 4 to 7 shades.
pub const PROP_FILL_TYPE: u16 = 0x0180;
/// Fill colour (0x0181) and back colour (0x0183).
pub const PROP_FILL_COLOR: u16 = 0x0181;
pub const PROP_FILL_BACK: u16 = 0x0183;
/// Opacity as 16.16 fixed point (0x0182); absent = fully opaque.
pub const PROP_FILL_OPACITY: u16 = 0x0182;
/// 1-based picture store index of the fill picture or pattern (0x0186).
pub const PROP_FILL_BLIP: u16 = 0x0186;
/// Gradient angle in 16.16 fixed-point degrees (0x018B) and focus in percent (0x018C).
pub const PROP_FILL_ANGLE: u16 = 0x018B;
pub const PROP_FILL_FOCUS: u16 = 0x018C;
/// Fill style booleans (0x01BF); the `fFilled` bit is 0x10 of the low word.
pub const PROP_FILL_BOOLS: u16 = 0x01BF;
const BOOL_FILLED: u32 = 0x10;

/// The fill type values.
pub const FILL_SOLID: u32 = 0;
pub const FILL_PATTERN: u32 = 1;
pub const FILL_TEXTURE: u32 = 2;
pub const FILL_PICTURE: u32 = 3;
/// The first and last "shade" fill types (a gradient).
pub const FILL_SHADE_FIRST: u32 = 4;
pub const FILL_SHADE_LAST: u32 = 7;
/// The fill type Publisher writes for a two-colour gradient.
pub const FILL_SHADE_SCALE: u32 = 7;
/// The focus Publisher writes for a two-colour gradient: fore colour to back colour.
pub const GRADIENT_FOCUS: u32 = 100;

/// What a page (or master page) is painted with before anything else is drawn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Background {
    /// One colour; `transparency` is 0 (opaque) to 1 (invisible), blended with white paper.
    Solid { color: Color, transparency: f32 },
    /// Two colours fading into each other. Angle 0 runs from the top (fore colour) to the bottom
    /// (back colour); -90 runs from the left to the right (spec 4Y.4). `focus` is the stored
    /// focus in percent (Publisher writes 100).
    Gradient {
        fore: Color,
        back: Color,
        angle_deg: f32,
        focus: u32,
    },
    /// A picture stretched over the page.
    Picture { blip: Picture },
    /// A picture repeated at its natural size ("texture").
    Tiled { blip: Picture },
    /// A one-bit pattern bitmap repeated; 0 bits are painted with the fore colour and 1 bits with
    /// the back colour (spec 4Y.5).
    Pattern {
        fore: Color,
        back: Color,
        blip: Picture,
    },
}

impl Background {
    /// Read the fill from the property table of a background shape. `blip` returns the picture
    /// for a 1-based picture store index. `None` when the shape is not filled or its picture
    /// cannot be read.
    pub(crate) fn from_props(
        props: &[(u16, u32)],
        blip: &mut dyn FnMut(u32) -> Option<Picture>,
    ) -> Option<Background> {
        let get = |id| props.iter().find(|p| p.0 == id).map(|p| p.1);
        if get(PROP_FILL_BOOLS).is_none_or(|v| v & BOOL_FILLED == 0) {
            return None;
        }
        let fore = get(PROP_FILL_COLOR).map_or(Color::Scheme(7), Color::from_u32);
        let back = get(PROP_FILL_BACK).map_or(Color::Scheme(7), Color::from_u32);
        let mut picture = || get(PROP_FILL_BLIP).and_then(&mut *blip);
        match get(PROP_FILL_TYPE).unwrap_or(FILL_SOLID) {
            FILL_PATTERN => picture().map(|blip| Background::Pattern { fore, back, blip }),
            FILL_TEXTURE => picture().map(|blip| Background::Tiled { blip }),
            FILL_PICTURE => picture().map(|blip| Background::Picture { blip }),
            FILL_SHADE_FIRST..=FILL_SHADE_LAST => Some(Background::Gradient {
                fore,
                back,
                angle_deg: get(PROP_FILL_ANGLE).map_or(0.0, |v| (v as i32) as f32 / 65536.0),
                focus: get(PROP_FILL_FOCUS).unwrap_or(0),
            }),
            _ => Some(Background::Solid {
                color: fore,
                transparency: get(PROP_FILL_OPACITY)
                    .map_or(0.0, |v| (1.0 - v as f32 / 65536.0).clamp(0.0, 1.0)),
            }),
        }
    }
}

/// The dots-per-inch a picture says it has (PNG `pHYs`, JPEG JFIF density), or 96 when it says
/// nothing usable. A tiled background is drawn at its pixel size at this resolution.
pub fn natural_dpi(bytes: &[u8]) -> f32 {
    const DEFAULT: f32 = 96.0;
    let sane = |dpi: f32| (dpi.is_finite() && (10.0..=2400.0).contains(&dpi)).then_some(dpi);
    // PNG: the `pHYs` chunk, pixels per metre when the unit byte is 1.
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut at = 8;
        while let Some(head) = bytes.get(at..at + 8) {
            let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
            let body = at + 8;
            if &head[4..8] == b"pHYs" {
                return bytes
                    .get(body..body + 9)
                    .filter(|b| b[8] == 1)
                    .and_then(|b| {
                        sane(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f32 * 0.0254)
                    })
                    .unwrap_or(DEFAULT);
            }
            if &head[4..8] == b"IDAT" {
                break;
            }
            at = match body.checked_add(len).and_then(|n| n.checked_add(4)) {
                Some(n) => n,
                None => break,
            };
        }
        return DEFAULT;
    }
    // JPEG: the JFIF `APP0` segment, units 1 = dots per inch, 2 = per centimetre.
    if bytes.starts_with(&[0xFF, 0xD8]) && bytes.get(2..4) == Some(&[0xFF, 0xE0]) {
        if let Some(b) = bytes.get(6..18).filter(|b| b.starts_with(b"JFIF\0")) {
            let x = f32::from(u16::from_be_bytes([b[8], b[9]]));
            return match b[7] {
                1 => sane(x),
                2 => sane(x * 2.54),
                _ => None,
            }
            .unwrap_or(DEFAULT);
        }
    }
    DEFAULT
}

/// A pattern bitmap: `fore[y * width + x]` is `true` where the pixel takes the fore colour (a 0
/// bit of the one-bit bitmap, spec 4Y.5). The DIB is the file's: a bitmap header, a palette and
/// bottom-up rows padded to four bytes. `None` for anything but an uncompressed one-bit bitmap
/// of at most 64 x 64 pixels.
pub fn pattern_mask(dib: &[u8]) -> Option<(usize, usize, Vec<bool>)> {
    let u32_at = |o: usize| {
        dib.get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let header = u32_at(0)? as usize;
    let (w, h) = (u32_at(4)? as i32, u32_at(8)? as i32);
    let bits = u16::from_le_bytes([*dib.get(14)?, *dib.get(15)?]);
    if header < 40
        || bits != 1
        || u32_at(16)? != 0
        || w <= 0
        || h == 0
        || w > 64
        || h.unsigned_abs() > 64
    {
        return None;
    }
    let (w, top_down, h) = (w as usize, h < 0, h.unsigned_abs() as usize);
    let colors = match u32_at(32)? {
        0 => 2,
        n => n.min(2) as usize,
    };
    let rows_at = header + 4 * colors;
    let stride = w.div_ceil(32) * 4;
    let mut fore = vec![false; w * h];
    for y in 0..h {
        let row = rows_at + stride * if top_down { y } else { h - 1 - y };
        let bytes = dib.get(row..row + stride)?;
        for x in 0..w {
            fore[y * w + x] = bytes[x / 8] & (0x80 >> (x % 8)) == 0;
        }
    }
    Some((w, h, fore))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_with_phys(ppm: u32, unit: u8) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&[0; 13]);
        v.extend_from_slice(&[0; 4]);
        v.extend_from_slice(&9u32.to_be_bytes());
        v.extend_from_slice(b"pHYs");
        v.extend_from_slice(&ppm.to_be_bytes());
        v.extend_from_slice(&ppm.to_be_bytes());
        v.push(unit);
        v.extend_from_slice(&[0; 4]);
        v
    }

    #[test]
    fn dpi_comes_from_the_picture_or_is_96() {
        assert!((natural_dpi(&png_with_phys(11_811, 1)) - 300.0).abs() < 0.1);
        assert_eq!(natural_dpi(&png_with_phys(11_811, 0)), 96.0);
        assert_eq!(natural_dpi(&png_with_phys(0, 1)), 96.0);
        assert_eq!(natural_dpi(b"not a picture"), 96.0);
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        jpeg.extend_from_slice(b"JFIF\0\x01\x01\x01");
        jpeg.extend_from_slice(&[0, 72, 0, 72, 0, 0]);
        assert_eq!(natural_dpi(&jpeg), 72.0);
    }

    #[test]
    fn a_one_bit_bitmap_gives_the_fore_pixels() {
        // 8 x 2; the rows are stored bottom first.
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[4] = 8;
        dib[8] = 2;
        dib[14] = 1;
        dib[32] = 2;
        dib.extend_from_slice(&[255, 255, 255, 0, 0, 0, 0, 0]);
        dib.extend_from_slice(&[0xFE, 0, 0, 0]); // bottom row: the last pixel is a 0 bit
        dib.extend_from_slice(&[0xFF, 0, 0, 0]); // top row: all 1 bits
        let (w, h, fore) = pattern_mask(&dib).unwrap();
        assert_eq!((w, h), (8, 2));
        assert_eq!(fore.iter().filter(|&&f| f).count(), 1);
        assert!(fore[8 + 7], "the bottom row is the second row");
        assert!(pattern_mask(&dib[..30]).is_none());
    }
}
