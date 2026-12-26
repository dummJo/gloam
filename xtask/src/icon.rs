// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Draw the gloam icon and write it as `gloam.ico` (16, 32, 48 and 256 px) and `gloam-256.png` (the window icon).
//!
//! The artwork is original: a compass needle (terracotta north, blue south) on a walnut tile, built from a few
//! rectangles, circles and polygons. There is no font and no outside asset. The 16 and 32 px sizes are drawn on their
//! own grids so that edges fall on whole pixels; 48 px is the 256 px drawing scaled. Pixels come from an exact
//! point-in-shape test with 8x8 samples per pixel (3x3 above 64 px), so no image library is needed.
//!
//! The icon is the only thing this command writes: `crates/gloam-desktop/assets/`, or `--out`. The files are
//! committed, because building gloam must not need this tooling.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::util::{relative, sha256};

/// Sizes packed into the `.ico`, smallest first.
pub const SIZES: [u32; 4] = [16, 32, 48, 256];
/// The size written as a stand-alone PNG, for the window icon.
pub const WINDOW_SIZE: u32 = 256;
/// Folder of the generated files, relative to the workspace.
pub const ASSETS: &str = "crates/gloam-desktop/assets";

/// Options of `cargo xtask icon`.
#[derive(Debug, clap::Args)]
pub struct Options {
    /// Folder to write to (default: the assets folder of gloam-desktop).
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rgb(u8, u8, u8);

/// A rounded rectangle: corners and radius, in design units.
#[derive(Debug, Clone, Copy)]
struct Round {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    r: f64,
}

impl Round {
    fn new(left: f64, top: f64, width: f64, height: f64, r: f64) -> Self {
        Self {
            x0: left,
            y0: top,
            x1: left + width,
            y1: top + height,
            r,
        }
    }

    /// Grown by `by` on every side (shrunk when negative); the radius follows.
    fn grown(self, by: f64) -> Self {
        Self {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
            r: (self.r + by).max(0.0),
        }
    }

    fn holds(self, x: f64, y: f64) -> bool {
        if x < self.x0 || x > self.x1 || y < self.y0 || y > self.y1 {
            return false;
        }
        // Only the corners are round: measure from the centre of the nearest corner circle.
        let cx = x.clamp(self.x0 + self.r, self.x1 - self.r);
        let cy = y.clamp(self.y0 + self.r, self.y1 - self.r);
        (x - cx).hypot(y - cy) <= self.r
    }
}

#[derive(Debug, Clone)]
enum Geom {
    Round(Round),
    /// The outline of a rounded rectangle, centred on its edge as in SVG.
    Frame(Round, f64),
    Poly(Vec<(f64, f64)>),
    Disc(f64, f64, f64),
    /// Outline of a circle: centre, radius, stroke width.
    Ring(f64, f64, f64, f64),
}

impl Geom {
    fn holds(&self, x: f64, y: f64) -> bool {
        match self {
            Self::Round(r) => r.holds(x, y),
            Self::Frame(r, width) => {
                r.grown(width / 2.0).holds(x, y) && !r.grown(-width / 2.0).holds(x, y)
            }
            Self::Poly(points) => inside(points, x, y),
            Self::Disc(cx, cy, r) => (x - cx).hypot(y - cy) <= *r,
            Self::Ring(cx, cy, r, width) => {
                let d = (x - cx).hypot(y - cy);
                (d - r).abs() <= width / 2.0
            }
        }
    }
}

/// Even-odd test; the shapes here are convex, so it is also the usual one.
fn inside(points: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut odd = false;
    let mut before = points[points.len() - 1];
    for &now in points {
        if (now.1 > y) != (before.1 > y) {
            let at = (before.0 - now.0) * (y - now.1) / (before.1 - now.1) + now.0;
            if x < at {
                odd = !odd;
            }
        }
        before = now;
    }
    odd
}

/// One shape and its colour; later layers lie on top.
#[derive(Debug, Clone)]
struct Layer(Geom, Rgb);

const TILE: Rgb = Rgb(0x2A, 0x1F, 0x16);
const RULE: Rgb = Rgb(0x8A, 0x6F, 0x52);
const INK: Rgb = Rgb(0xF2, 0xE6, 0xCA);
const PAPER: Rgb = Rgb(0x1D, 0x15, 0x0F);
const NORTH: Rgb = Rgb(0xD9, 0x77, 0x57);
const NORTH_LIT: Rgb = Rgb(0xE9, 0x91, 0x6C);
const SOUTH: Rgb = Rgb(0x8B, 0xB9, 0xE3);
const SOUTH_SHADE: Rgb = Rgb(0x6F, 0xA3, 0xD1);

fn poly(points: &[(f64, f64)], color: Rgb) -> Layer {
    Layer(Geom::Poly(points.to_vec()), color)
}

/// Grid of 16: tile, needle and two dots.
fn small() -> (f64, Vec<Layer>) {
    let tile = Round::new(0.5, 0.5, 15.0, 15.0, 3.5);
    let dot = |x: f64| poly(&[(x, 7.0), (x + 2.0, 7.0), (x + 2.0, 9.0), (x, 9.0)], INK);
    (
        16.0,
        vec![
            Layer(Geom::Round(tile), TILE),
            Layer(Geom::Frame(tile, 1.0), RULE),
            poly(&[(8.0, 2.0), (11.0, 8.0), (5.0, 8.0)], NORTH),
            poly(&[(8.0, 14.0), (11.0, 8.0), (5.0, 8.0)], SOUTH),
            dot(3.0),
            dot(11.0),
        ],
    )
}

/// Grid of 32: tile, needle, wings and a small hub.
fn medium() -> (f64, Vec<Layer>) {
    let tile = Round::new(1.0, 1.0, 30.0, 30.0, 6.0);
    (
        32.0,
        vec![
            Layer(Geom::Round(tile), TILE),
            Layer(Geom::Frame(tile, 2.0), RULE),
            poly(&[(16.0, 3.0), (22.0, 16.0), (10.0, 16.0)], NORTH),
            poly(&[(16.0, 29.0), (22.0, 16.0), (10.0, 16.0)], SOUTH),
            poly(&[(28.0, 16.0), (20.0, 13.0), (20.0, 19.0)], INK),
            poly(&[(4.0, 16.0), (12.0, 13.0), (12.0, 19.0)], INK),
            Layer(Geom::Disc(16.0, 16.0, 2.5), TILE),
            Layer(Geom::Ring(16.0, 16.0, 2.5, 1.5), INK),
        ],
    )
}

/// Grid of 256: the full drawing.
fn large() -> (f64, Vec<Layer>) {
    let tile = Round::new(8.0, 8.0, 240.0, 240.0, 56.0);
    let edge = Round::new(11.0, 11.0, 234.0, 234.0, 53.0);
    (
        256.0,
        vec![
            Layer(Geom::Round(tile), TILE),
            Layer(Geom::Frame(edge, 6.0), RULE),
            Layer(Geom::Ring(128.0, 128.0, 72.0, 7.0), RULE),
            poly(
                &[
                    (212.0, 128.0),
                    (148.0, 114.0),
                    (128.0, 128.0),
                    (148.0, 142.0),
                ],
                INK,
            ),
            poly(
                &[
                    (44.0, 128.0),
                    (108.0, 114.0),
                    (128.0, 128.0),
                    (108.0, 142.0),
                ],
                INK,
            ),
            poly(&[(128.0, 34.0), (150.0, 128.0), (128.0, 128.0)], NORTH_LIT),
            poly(&[(128.0, 34.0), (106.0, 128.0), (128.0, 128.0)], NORTH),
            poly(&[(128.0, 222.0), (150.0, 128.0), (128.0, 128.0)], SOUTH),
            poly(
                &[(128.0, 222.0), (106.0, 128.0), (128.0, 128.0)],
                SOUTH_SHADE,
            ),
            Layer(Geom::Disc(128.0, 128.0, 13.0), PAPER),
            Layer(Geom::Ring(128.0, 128.0, 13.0, 6.0), INK),
        ],
    )
}

/// The drawing for a pixel size.
fn design(px: u32) -> (f64, Vec<Layer>) {
    if px <= 16 {
        small()
    } else if px <= 32 {
        medium()
    } else {
        large()
    }
}

/// Straight (not premultiplied) RGBA, row by row.
fn render(px: u32) -> Vec<u8> {
    let (grid, layers) = design(px);
    let n: u32 = if px > 64 { 3 } else { 8 };
    let unit = grid / f64::from(px);
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    for row in 0..px {
        for col in 0..px {
            let (mut red, mut green, mut blue, mut seen) = (0_u32, 0_u32, 0_u32, 0_u32);
            for sy in 0..n {
                for sx in 0..n {
                    let x = (f64::from(col) + (f64::from(sx) + 0.5) / f64::from(n)) * unit;
                    let y = (f64::from(row) + (f64::from(sy) + 0.5) / f64::from(n)) * unit;
                    if let Some(Layer(_, c)) = layers.iter().rev().find(|l| l.0.holds(x, y)) {
                        red += u32::from(c.0);
                        green += u32::from(c.1);
                        blue += u32::from(c.2);
                        seen += 1;
                    }
                }
            }
            let all = n * n;
            let mean = |sum: u32| u8::try_from((sum + seen / 2) / seen.max(1)).unwrap_or(u8::MAX);
            let alpha = u8::try_from((seen * 255 + all / 2) / all).unwrap_or(u8::MAX);
            out.extend_from_slice(&[mean(red), mean(green), mean(blue), alpha]);
        }
    }
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) -> Result<()> {
    out.extend_from_slice(&u32::try_from(data.len())?.to_be_bytes());
    let from = out.len();
    out.extend_from_slice(&kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[from..]);
    out.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

/// A PNG of 8-bit RGBA.
fn png(px: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut raw = Vec::with_capacity(rgba.len() + px as usize);
    for row in rgba.chunks_exact(px as usize * 4) {
        raw.push(0); // filter "none"
        raw.extend_from_slice(row);
    }
    let mut zip = ZlibEncoder::new(Vec::new(), Compression::best());
    zip.write_all(&raw)?;
    let mut head = Vec::new();
    head.extend_from_slice(&px.to_be_bytes());
    head.extend_from_slice(&px.to_be_bytes());
    head.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bit, RGBA, deflate, standard filters, no interlace
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, *b"IHDR", &head)?;
    chunk(&mut out, *b"IDAT", &zip.finish()?)?;
    chunk(&mut out, *b"IEND", &[])?;
    Ok(out)
}

/// An `.ico` whose images are PNGs (Windows Vista and later read these at every size).
fn ico(images: &[(u32, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]); // reserved, type: icon
    out.extend_from_slice(&u16::try_from(images.len())?.to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (px, data) in images {
        // 256 is written as 0.
        let side = u8::try_from(*px).unwrap_or(0);
        out.extend_from_slice(&[side, side, 0, 0]); // size, no palette, reserved
        out.extend_from_slice(&1_u16.to_le_bytes()); // planes
        out.extend_from_slice(&32_u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&u32::try_from(data.len())?.to_le_bytes());
        out.extend_from_slice(&u32::try_from(offset)?.to_le_bytes());
        offset += data.len();
    }
    for (_, data) in images {
        out.extend_from_slice(data);
    }
    Ok(out)
}

/// The two files: `(gloam.ico, gloam-256.png)`.
///
/// # Errors
///
/// Fails when an image is too large for its format, which the fixed sizes rule out.
pub fn build() -> Result<(Vec<u8>, Vec<u8>)> {
    let mut images = Vec::new();
    for px in SIZES {
        images.push((px, png(px, &render(px))?));
    }
    let window = images
        .iter()
        .find(|(px, _)| *px == WINDOW_SIZE)
        .map(|(_, data)| data.clone())
        .context("no window size among the icon sizes")?;
    Ok((ico(&images)?, window))
}

/// Write the icon files.
///
/// # Errors
///
/// Fails when the folder cannot be created or a file cannot be written.
pub fn run(root: &Path, options: &Options) -> Result<()> {
    let out = options.out.clone().unwrap_or_else(|| root.join(ASSETS));
    fs::create_dir_all(&out).with_context(|| format!("cannot create {}", out.display()))?;
    let (ico, window) = build()?;
    for (name, data) in [("gloam.ico", ico), ("gloam-256.png", window)] {
        let path = out.join(name);
        fs::write(&path, &data).with_context(|| format!("cannot write {}", path.display()))?;
        println!(
            "{}: {} bytes, sha256 {}",
            relative(root, &path),
            data.len(),
            sha256(&data)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use flate2::read::ZlibDecoder;

    use super::*;

    fn pixel(rgba: &[u8], px: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * px + x) * 4) as usize;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    }

    #[test]
    fn the_large_drawing_has_a_clear_corner_a_hub_and_two_coloured_halves() {
        let rgba = render(256);
        assert_eq!(pixel(&rgba, 256, 0, 0)[3], 0, "outside the tile is clear");
        assert_eq!(pixel(&rgba, 256, 128, 128), [0x1D, 0x15, 0x0F, 255]);
        assert_eq!(pixel(&rgba, 256, 120, 100), [0xD9, 0x77, 0x57, 255]);
        assert_eq!(pixel(&rgba, 256, 120, 160), [0x6F, 0xA3, 0xD1, 255]);
        assert_eq!(pixel(&rgba, 256, 20, 128), [0x2A, 0x1F, 0x16, 255]);
    }

    #[test]
    fn small_sizes_keep_the_needle_and_a_visible_border() {
        let tiny = render(16);
        assert_eq!(pixel(&tiny, 16, 8, 4)[..3], [0xD9, 0x77, 0x57]);
        assert_eq!(pixel(&tiny, 16, 8, 10)[..3], [0x8B, 0xB9, 0xE3]);
        assert_eq!(pixel(&tiny, 16, 4, 8)[..3], [0xF2, 0xE6, 0xCA]);
        // The one pixel wide border on the whole pixel column 0 is the rule colour, not the tile.
        assert_eq!(pixel(&tiny, 16, 0, 8), [0x8A, 0x6F, 0x52, 255]);
        let mid = render(32);
        assert_eq!(pixel(&mid, 32, 16, 8)[..3], [0xD9, 0x77, 0x57]);
        assert_eq!(pixel(&mid, 32, 0, 16)[..3], [0x8A, 0x6F, 0x52]);
    }

    #[test]
    fn the_png_decodes_back_to_the_pixels() {
        let rgba = render(16);
        let file = png(16, &rgba).unwrap();
        assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n");
        // IHDR comes first: length 13, kind, width, height.
        assert_eq!(&file[8..16], b"\0\0\0\x0DIHDR");
        assert_eq!(&file[16..24], [0, 0, 0, 16, 0, 0, 0, 16]);
        let mut at = 8;
        let mut idat = Vec::new();
        while at < file.len() {
            let len = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            let kind = &file[at + 4..at + 8];
            let data = &file[at + 8..at + 8 + len];
            let crc = u32::from_be_bytes(file[at + 8 + len..at + 12 + len].try_into().unwrap());
            assert_eq!(crc, crc32(&file[at + 4..at + 8 + len]), "crc of a chunk");
            if kind == b"IDAT" {
                idat.extend_from_slice(data);
            }
            at += 12 + len;
        }
        let mut raw = Vec::new();
        ZlibDecoder::new(&idat[..]).read_to_end(&mut raw).unwrap();
        let rows: Vec<u8> = raw
            .chunks(16 * 4 + 1)
            .flat_map(|row| {
                assert_eq!(row[0], 0);
                row[1..].to_vec()
            })
            .collect();
        assert_eq!(rows, rgba);
    }

    #[test]
    fn crc32_matches_the_published_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn the_ico_lists_four_images_that_lie_inside_the_file() {
        let (file, window) = build().unwrap();
        assert_eq!(&file[..6], [0, 0, 1, 0, 4, 0]);
        let mut sides = Vec::new();
        for i in 0..4 {
            let e = &file[6 + 16 * i..6 + 16 * (i + 1)];
            sides.push(e[0]);
            let size = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
            let at = u32::from_le_bytes(e[12..16].try_into().unwrap()) as usize;
            assert_eq!(&file[at..at + 8], b"\x89PNG\r\n\x1a\n");
            assert!(at + size <= file.len());
        }
        assert_eq!(sides, [16, 32, 48, 0]);
        assert_eq!(&window[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn rendering_twice_gives_the_same_bytes() {
        assert_eq!(build().unwrap(), build().unwrap());
    }
}
