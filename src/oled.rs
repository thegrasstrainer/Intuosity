//! Renders labels for the Intuos4 key displays and writes them through the kernel's
//! `wacom_led/button<N>_rawimg` files. Each display is 64x32 pixels with 16 grey levels.

use font8x8::{BASIC_FONTS, UnicodeFonts};
use std::path::Path;
use std::{fs, io};

pub const W: usize = 64;
pub const H: usize = 32;
const GLYPH: usize = 8;

/// Row-major, one 4-bit grey level (0..=15) per pixel.
pub type Image = [[u8; W]; H];

/// Draw `text` as large as fits: word-wrapped (also after `+`), each line centered, the whole
/// block centered by its inked pixels. Returns an error instead of ever cutting text off.
pub fn render_text(text: &str) -> Result<Image, String> {
    for scale in [4, 3, 2, 1] {
        let cell = GLYPH * scale;
        let lines = wrap(text, W / cell);
        if lines.len() * cell <= H {
            let mut img = [[0; W]; H];
            let top = (H - lines.len() * cell) / 2;
            for (row, line) in lines.iter().enumerate() {
                let left = (W - line.chars().count() * cell) / 2;
                for (col, ch) in line.chars().enumerate() {
                    let glyph = BASIC_FONTS.get(ch).or(BASIC_FONTS.get('?')).unwrap();
                    for (gy, bits) in glyph.iter().enumerate() {
                        for gx in (0..GLYPH).filter(|gx| bits & (1 << gx) != 0) {
                            for (dy, dx) in (0..scale).flat_map(|dy| (0..scale).map(move |dx| (dy, dx))) {
                                img[top + row * cell + gy * scale + dy][left + col * cell + gx * scale + dx] = 15;
                            }
                        }
                    }
                }
            }
            return Ok(center(&img));
        }
    }
    Err(format!("{text:?} does not fit on a key display (at most 4 lines of 8 characters)"))
}

/// Greedy word wrap to `cols` characters. Breaks after `+` so `Ctrl+Shift+S` splits as
/// `Ctrl+` / `Shift+S`. Words longer than a line are split hard.
fn wrap(text: &str, cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut new_word = true;
        for seg in word.split_inclusive('+') {
            let chars: Vec<char> = seg.chars().collect();
            for piece in chars.chunks(cols) {
                let sep = if new_word && !cur.is_empty() { " " } else { "" };
                if cur.chars().count() + sep.len() + piece.len() > cols {
                    lines.push(std::mem::take(&mut cur));
                } else {
                    cur.push_str(sep);
                }
                cur.extend(piece);
                new_word = false;
            }
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Move the inked pixels so their bounding box sits in the middle of the display.
fn center(img: &Image) -> Image {
    let lit = || (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|&(x, y)| img[y][x] != 0);
    let Some((x0, x1, y0, y1)) = lit().fold(None, |b, (x, y)| match b {
        None => Some((x, x, y, y)),
        Some((a, b, c, d)) => Some((a.min(x), b.max(x), c.min(y), d.max(y))),
    }) else {
        return *img;
    };
    let (nx, ny) = ((W - (x1 - x0 + 1)) / 2, (H - (y1 - y0 + 1)) / 2);
    let mut out = [[0; W]; H];
    for (x, y) in lit() {
        out[y - y0 + ny][x - x0 + nx] = img[y][x];
    }
    out
}

/// Mirror left↔right and/or top↔bottom. Both together rotate it 180°.
pub fn flip(img: &Image, x: bool, y: bool) -> Image {
    let mut out = [[0; W]; H];
    for (r, row) in out.iter_mut().enumerate() {
        for (c, px) in row.iter_mut().enumerate() {
            *px = img[if y { H - 1 - r } else { r }][if x { W - 1 - c } else { c }];
        }
    }
    out
}

/// Kernel ABI (sysfs-driver-wacom): 16 chunks of 64 bytes. Chunk k holds display rows 2k and
/// 2k+1. In byte x the low nibble is row 2k and the high nibble is row 2k+1.
pub fn pack(img: &Image) -> [u8; 1024] {
    let mut out = [0; 1024];
    for k in 0..H / 2 {
        for x in 0..W {
            out[k * W + x] = (img[2 * k][x] & 0x0f) | (img[2 * k + 1][x] << 4);
        }
    }
    out
}

pub fn write(led_dir: &Path, button: u8, img: &Image) -> io::Result<()> {
    // Verified on hardware (right-handed): the display scans right-to-left, so mirror x.
    fs::write(led_dir.join(format!("button{button}_rawimg")), pack(&flip(img, true, false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bbox(img: &Image) -> (usize, usize, usize, usize) {
        let lit: Vec<_> = (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|&(x, y)| img[y][x] != 0).collect();
        let xs = lit.iter().map(|p| p.0);
        let ys = lit.iter().map(|p| p.1);
        (xs.clone().min().unwrap(), xs.max().unwrap(), ys.clone().min().unwrap(), ys.max().unwrap())
    }

    fn assert_centered(img: &Image) {
        let (x0, x1, y0, y1) = bbox(img);
        assert!(x0.abs_diff(W - 1 - x1) <= 1, "x margins {x0} / {}", W - 1 - x1);
        assert!(y0.abs_diff(H - 1 - y1) <= 1, "y margins {y0} / {}", H - 1 - y1);
    }

    #[test]
    fn wraps_shortcuts_after_plus() {
        assert_eq!(wrap("Ctrl+Shift+S", 8), ["Ctrl+", "Shift+S"]);
        assert_eq!(wrap("Save As", 8), ["Save As"]);
        assert_eq!(wrap("Brush size", 8), ["Brush", "size"]);
        assert_eq!(wrap("ABCDEFGHIJ", 8), ["ABCDEFGH", "IJ"]);
    }

    #[test]
    fn labels_fit_and_are_centered() {
        for label in ["B", "Undo", "Ctrl+Z", "Ctrl+Shift+S", "Brush size up", "0", "7"] {
            assert_centered(&render_text(label).unwrap());
        }
    }

    #[test]
    fn short_labels_are_drawn_big() {
        let (x0, x1, _, _) = bbox(&render_text("B").unwrap());
        assert!(x1 - x0 + 1 > 16, "single letter should use a large scale");
    }

    #[test]
    fn too_long_is_an_error_not_a_crop() {
        assert!(render_text("This label is far too long to fit on a tiny OLED").is_err());
    }

    #[test]
    fn font_bit0_is_leftmost() {
        // 'L' has its stem on the left, so the lit pixels lean left within the glyph cell.
        let g = BASIC_FONTS.get('L').unwrap();
        assert!(g.iter().all(|row| *row == 0 || row & 0b11 != 0));
    }

    #[test]
    fn flip_moves_pixels() {
        let mut img = [[0; W]; H];
        img[1][2] = 9;
        assert_eq!(flip(&img, true, false)[1][W - 3], 9);
        assert_eq!(flip(&img, false, true)[H - 2][2], 9);
        assert_eq!(flip(&flip(&img, true, true), true, true), img);
    }

    #[test]
    fn pack_matches_kernel_layout() {
        let mut img = [[0; W]; H];
        img[0][3] = 0xA;
        img[1][3] = 0x5;
        img[2][0] = 0x1;
        img[31][63] = 0xF;
        let p = pack(&img);
        assert_eq!(p[3], 0x5A);
        assert_eq!(p[64], 0x01);
        assert_eq!(p[1023], 0xF0);
    }
}
