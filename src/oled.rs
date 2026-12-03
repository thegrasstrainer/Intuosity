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

/// Character cell sizes in px. In-between sizes let common labels fit on one line
/// (10 px: 6 characters such as `Ctrl+Z`; 12 px: 5-letter words like `Space`).
const CELLS: [usize; 8] = [32, 24, 20, 16, 12, 10, 9, 8];

/// Draw `text` word-wrapped (also after `+`), each line centered, the whole block centered by
/// its inked pixels. Layout preference (owner's choice): words kept whole, then the fewest lines,
/// then the largest size. Returns an error instead of ever cutting text off.
pub fn render_text(text: &str) -> Result<Image, String> {
    let best = [false, true]
        .into_iter()
        .flat_map(|split_words| CELLS.map(move |cell| (split_words, cell)))
        .filter_map(|(split_words, cell)| {
            let lines = wrap(text, W / cell, split_words)?;
            (lines.len() * cell <= H).then_some((split_words, lines, cell))
        })
        .min_by_key(|(split_words, lines, cell)| (*split_words, lines.len(), std::cmp::Reverse(*cell)));
    let Some((_, lines, cell)) = best else {
        return Err(format!("{text:?} does not fit on a key display (at most 4 lines of 8 characters)"));
    };
    // Glyph pixel g covers [g*cell/8, (g+1)*cell/8): nearest-neighbour scaling, also for in-between sizes.
    let span = |g: usize| g * cell / GLYPH..(g + 1) * cell / GLYPH;
    let mut img = [[0; W]; H];
    let top = (H - lines.len() * cell) / 2;
    for (row, line) in lines.iter().enumerate() {
        let left = (W - line.chars().count() * cell) / 2;
        for (col, ch) in line.chars().enumerate() {
            let glyph = BASIC_FONTS.get(ch).or(BASIC_FONTS.get('?')).unwrap();
            for (gy, bits) in glyph.iter().enumerate() {
                for gx in (0..GLYPH).filter(|gx| bits & (1 << gx) != 0) {
                    for y in span(gy) {
                        for x in span(gx) {
                            img[top + row * cell + y][left + col * cell + x] = 15;
                        }
                    }
                }
            }
        }
    }
    Ok(center(&img))
}

/// Scale a PNG to fit the display (keeping its aspect ratio) and center it. The display can only
/// light pixels, so the icon's *shape* is drawn whatever its colour:
/// - with transparency: opaque parts light up (black-on-transparent and white-on-transparent both work);
/// - fully opaque: brightness, inverted when the background (the image border) is light.
pub fn render_icon(path: &Path) -> Result<Image, String> {
    let icon = image::open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .resize(W as u32, H as u32, image::imageops::FilterType::Triangle)
        .to_luma_alpha8();
    let (w, h) = icon.dimensions();
    let transparent = icon.pixels().any(|p| p.0[1] < 255);
    let border: Vec<u32> = icon
        .enumerate_pixels()
        .filter(|(x, y, _)| *x == 0 || *y == 0 || *x == w - 1 || *y == h - 1)
        .map(|(_, _, p)| p.0[0] as u32)
        .collect();
    let light_background = !transparent && border.iter().sum::<u32>() > 127 * border.len() as u32;
    let (left, top) = ((W - w as usize) / 2, (H - h as usize) / 2);
    let mut img = [[0; W]; H];
    for (x, y, px) in icon.enumerate_pixels() {
        let [luma, alpha] = px.0;
        let level = match (transparent, light_background) {
            (true, _) => alpha,
            (false, true) => 255 - luma,
            (false, false) => luma,
        };
        img[top + y as usize][left + x as usize] = level >> 4;
    }
    Ok(img)
}

/// Greedy word wrap to `cols` characters. Breaks after `+` so `Ctrl+Shift+S` splits as
/// `Ctrl+` / `Shift+S`. A piece longer than a line is split hard if `split_words`, else `None`.
fn wrap(text: &str, cols: usize, split_words: bool) -> Option<Vec<String>> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut new_word = true;
        for seg in word.split_inclusive('+') {
            let chars: Vec<char> = seg.chars().collect();
            if chars.len() > cols && !split_words {
                return None;
            }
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
    Some(lines)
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
        assert_eq!(wrap("Ctrl+Shift+S", 8, false).unwrap(), ["Ctrl+", "Shift+S"]);
        assert_eq!(wrap("Save As", 8, false).unwrap(), ["Save As"]);
        assert_eq!(wrap("Brush size", 8, false).unwrap(), ["Brush", "size"]);
        assert_eq!(wrap("Space", 4, false), None, "never split a word when not allowed");
        assert_eq!(wrap("ABCDEFGHIJ", 8, true).unwrap(), ["ABCDEFGH", "IJ"]);
    }

    #[test]
    fn labels_fit_and_are_centered() {
        for label in ["B", "Undo", "Ctrl+Z", "Ctrl+Shift+S", "Brush size up", "0", "7"] {
            assert_centered(&render_text(label).unwrap());
        }
    }

    #[test]
    fn words_stay_whole_when_any_size_fits() {
        // 5 letters at 12px = 60px wide: one line, taller than the 8px fallback
        for word in ["Space", "Brush"] {
            let (_, _, y0, y1) = bbox(&render_text(word).unwrap());
            let height = y1 - y0 + 1;
            assert!((9..=12).contains(&height), "{word} should be one line at 1.5x, got {height}px");
        }
    }

    fn line_count(img: &Image) -> usize {
        // count runs of lit rows separated by fully dark rows
        let lit: Vec<bool> = img.iter().map(|r| r.iter().any(|&p| p != 0)).collect();
        lit.windows(2).filter(|w| !w[0] && w[1]).count() + lit[0] as usize
    }

    #[test]
    fn prefers_one_line_for_short_shortcuts() {
        for s in ["Ctrl+Z", "Ctrl+S", "Alt+F4", "Meta+E", "Space", "Undo", "Ctrl+Z!"] {
            assert_eq!(line_count(&render_text(s).unwrap()), 1, "{s}");
        }
        assert_eq!(line_count(&render_text("Ctrl+Shift+S").unwrap()), 2);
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

    fn icon(name: &str, img: impl Into<image::DynamicImage>) -> Image {
        let path = std::env::temp_dir().join(format!("intuosity-test-{}-{name}.png", std::process::id()));
        img.into().save(&path).unwrap();
        let out = render_icon(&path).unwrap();
        std::fs::remove_file(&path).ok();
        out
    }

    #[test]
    fn icons_show_their_shape_whatever_the_colour() {
        // black ink on transparent (the common downloaded-icon case) must light up
        let black_on_clear = image::RgbaImage::from_fn(32, 32, |x, _| if x < 16 { image::Rgba([0, 0, 0, 255]) } else { image::Rgba([0, 0, 0, 0]) });
        let img = icon("black-clear", black_on_clear);
        assert_eq!((img[16][20], img[16][43]), (15, 0), "ink lit, transparent part dark");
        // black lines on an opaque white page: invert, so the lines light and the page stays dark
        let black_on_white = image::GrayImage::from_fn(32, 32, |x, _| image::Luma([if x == 15 || x == 16 { 0 } else { 255 }]));
        let img = icon("black-white", black_on_white);
        assert_eq!((img[16][31], img[16][20]), (15, 0));
        // white on black stays as it is
        let white_on_black = image::GrayImage::from_fn(32, 32, |x, _| image::Luma([if x == 15 || x == 16 { 255 } else { 0 }]));
        let img = icon("white-black", white_on_black);
        assert_eq!((img[16][31], img[16][20]), (15, 0));
    }

    #[test]
    fn icons_are_scaled_to_fit_and_centered() {
        // A tall 10x40 opaque icon must shrink to fit the 32px height and sit centered horizontally.
        let img = icon("tall", image::RgbaImage::from_pixel(10, 40, image::Rgba([0, 0, 0, 254])));
        let (x0, x1, y0, y1) = bbox(&img);
        assert_eq!((y0, y1), (0, H - 1));
        assert!(x1 - x0 < 9);
        assert_centered(&img);
        assert_eq!(img[16][32], 15);
        assert!(render_icon(Path::new("/nonexistent.png")).is_err());
    }

    #[test]
    fn bundled_icons_render() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
        let mut count = 0;
        for entry in fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "png")) {
            let img = render_icon(&entry.path()).unwrap_or_else(|e| panic!("{e}"));
            let lit = img.iter().flatten().filter(|&&p| p >= 8).count();
            assert!(lit > 40, "{} draws almost nothing ({lit} lit pixels)", entry.path().display());
            count += 1;
        }
        assert!(count >= 20, "expected the bundled Krita icons in icons/");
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
