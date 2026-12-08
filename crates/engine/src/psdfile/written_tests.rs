//! PSDs written in the tests as other programs write them: 8, 16 and 32 bits a value, packed raw,
//! by PackBits, by zlib and by zlib with prediction, as PSD and as PSB (deep files' layers in a
//! block of their own), with folders open and closed, modes, opacities and hidden layers, and
//! canvases larger than the largest a project takes. Each is made a project as the import makes
//! one, and its layers' pixels are read back exactly.

use super::Psd;
use super::build::{Adjustment, PsdOptions, new_project};
use super::canvas::premultiply;
use crate::blending::Blend;
use crate::brush::BlendMode;
use crate::export::render::{self, Resampling};
use crate::project::{DrawingLayer, Project};

/// How a file's channels are packed (the number each says).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Packing {
    Raw = 0,
    PackBits = 1,
    Zip = 2,
    ZipPredicted = 3,
}

const PACKINGS: [Packing; 4] = [Packing::Raw, Packing::PackBits, Packing::Zip, Packing::ZipPredicted];

/// What a record is: a layer of pixels, a folder (open or closed) or the end under what a folder
/// holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pixels,
    Folder { open: bool },
    End,
}

/// A record: its name, rectangle (top, left, bottom, right), straight 8-bit RGBA of its size, blend
/// key, opacity and whether it is hidden.
struct Layer {
    name: String,
    rect: [i32; 4],
    rgba: Vec<u8>,
    blend: [u8; 4],
    opacity: u8,
    /// The clipping byte (1 clips).
    clipping: u8,
    hidden: bool,
    kind: Kind,
}

impl Layer {
    /// A layer over `rect` of the colours `paint` gives each of its pixels (by its place on the
    /// canvas).
    fn pixels(name: &str, rect: [i32; 4], paint: impl Fn(i32, i32) -> [u8; 4]) -> Layer {
        let mut rgba = Vec::new();
        for y in rect[0]..rect[2] {
            for x in rect[1]..rect[3] {
                rgba.extend_from_slice(&paint(x, y));
            }
        }
        Layer {
            name: name.to_owned(),
            rect,
            rgba,
            blend: *b"norm",
            opacity: 255,
            clipping: 0,
            hidden: false,
            kind: Kind::Pixels,
        }
    }

    fn folder(name: &str, open: bool, blend: [u8; 4]) -> Layer {
        Layer {
            name: name.to_owned(),
            rect: [0; 4],
            rgba: Vec::new(),
            blend,
            opacity: 255,
            clipping: 0,
            hidden: false,
            kind: Kind::Folder { open },
        }
    }

    fn end() -> Layer {
        Layer {
            name: "</Layer group>".to_owned(),
            rect: [0; 4],
            rgba: Vec::new(),
            blend: *b"norm",
            opacity: 255,
            clipping: 0,
            hidden: true,
            kind: Kind::End,
        }
    }
}

/// A file: its size, depth, packing, whether it is a PSB, its records (bottom first) and its
/// flattened picture (straight RGBA).
struct File {
    width: u32,
    height: u32,
    depth: u16,
    packing: Packing,
    big: bool,
    layers: Vec<Layer>,
    merged: Vec<u8>,
}

/// A value of 8 bits at `depth`: 16 bits a little above its own (so truncating finds it again and
/// rounding wouldn't); a 32-bit float midway into its level, on the screen's curve for a colour.
fn deep(v: u8, depth: u16, colour: bool, out: &mut Vec<u8>) {
    match depth {
        16 => {
            let w = if v == 255 { 65_535 } else { u16::from(v) * 257 + 200 };
            out.extend_from_slice(&w.to_be_bytes());
        }
        32 => {
            let f = if v == 255 {
                1.0
            } else {
                let level = (f64::from(v) + 0.5) / 255.0;
                if colour { level.powf(2.2) } else { level }
            };
            out.extend_from_slice(&(f as f32).to_be_bytes());
        }
        _ => out.push(v),
    }
}

/// PackBits: runs of three or more as runs, the rest as literals.
fn pack_bits(row: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < row.len() {
        let run = row[i..].iter().take(128).take_while(|&&b| b == row[i]).count();
        if run >= 3 {
            out.push((1 - run as i32) as i8 as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        while i < row.len() && i - start < 128 {
            if i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2] {
                break;
            }
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&row[start..i]);
    }
    out
}

/// Each row's values as the change from the one before (32 bits: each value's bytes split by place
/// first), as zlib with prediction stores them.
fn predicted(raw: &[u8], width: usize, depth: u16) -> Vec<u8> {
    let stride = width * usize::from(depth / 8);
    let mut out = Vec::with_capacity(raw.len());
    for row in raw.chunks(stride) {
        match depth {
            16 => {
                let mut prev = 0u16;
                for p in row.chunks(2) {
                    let v = u16::from_be_bytes([p[0], p[1]]);
                    out.extend_from_slice(&v.wrapping_sub(prev).to_be_bytes());
                    prev = v;
                }
            }
            _ => {
                let row: Vec<u8> = if depth == 32 {
                    (0..4).flat_map(|k| (0..width).map(move |x| row[x * 4 + k])).collect()
                } else {
                    row.to_vec()
                };
                let mut prev = 0u8;
                for b in row {
                    out.push(b.wrapping_sub(prev));
                    prev = b;
                }
            }
        }
    }
    out
}

impl File {
    fn new(width: u32, height: u32, depth: u16, packing: Packing, big: bool) -> File {
        File { width, height, depth, packing, big, layers: Vec::new(), merged: vec![0; (width * height * 4) as usize] }
    }

    fn length(&self, out: &mut Vec<u8>, n: usize) {
        if self.big {
            out.extend_from_slice(&(n as u64).to_be_bytes());
        } else {
            out.extend_from_slice(&(n as u32).to_be_bytes());
        }
    }

    /// Channel `c` of straight RGBA `rgba` (`w` × `h`) at the file's depth, rows of raw bytes.
    fn plane(&self, rgba: &[u8], c: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(rgba.len() / 4 * usize::from(self.depth / 8));
        rgba.iter().skip(c).step_by(4).for_each(|&v| deep(v, self.depth, c < 3, &mut out));
        out
    }

    /// One layer channel: its packing, then its data (rows of `w`).
    fn channel(&self, raw: &[u8], w: usize, h: usize) -> Vec<u8> {
        let mut out = (self.packing as u16).to_be_bytes().to_vec();
        if w == 0 || h == 0 {
            return out;
        }
        let stride = raw.len() / h;
        match self.packing {
            Packing::Raw => out.extend_from_slice(raw),
            Packing::PackBits => {
                let rows: Vec<Vec<u8>> = raw.chunks(stride).map(pack_bits).collect();
                for r in &rows {
                    if self.big {
                        out.extend_from_slice(&(r.len() as u32).to_be_bytes());
                    } else {
                        out.extend_from_slice(&(r.len() as u16).to_be_bytes());
                    }
                }
                rows.iter().for_each(|r| out.extend_from_slice(r));
            }
            Packing::Zip => out.extend(miniz_oxide::deflate::compress_to_vec_zlib(raw, 6)),
            Packing::ZipPredicted => {
                out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&predicted(raw, w, self.depth), 6));
            }
        }
        out
    }

    /// The layer info: the count, the records, then their channels' data.
    fn layer_info(&self) -> Vec<u8> {
        let mut info = (self.layers.len() as i16).to_be_bytes().to_vec();
        let mut data = Vec::new();
        for l in &self.layers {
            let (w, h) = ((l.rect[3] - l.rect[1]).max(0) as usize, (l.rect[2] - l.rect[0]).max(0) as usize);
            for v in l.rect {
                info.extend_from_slice(&v.to_be_bytes());
            }
            info.extend_from_slice(&4u16.to_be_bytes());
            for (id, c) in [(-1i16, 3usize), (0, 0), (1, 1), (2, 2)] {
                let bytes = self.channel(&self.plane(&l.rgba, c), w, h);
                info.extend_from_slice(&id.to_be_bytes());
                self.length(&mut info, bytes.len());
                data.extend(bytes);
            }
            info.extend_from_slice(b"8BIM");
            info.extend_from_slice(&l.blend);
            info.extend_from_slice(&[l.opacity, l.clipping, if l.hidden { 2 } else { 0 } | 8, 0]);
            let mut extra = 0u32.to_be_bytes().to_vec();
            extra.extend_from_slice(&0u32.to_be_bytes());
            // a short name (cut to 31), padded to four with its length byte
            let short: Vec<u8> = l.name.bytes().take(31).collect();
            extra.push(short.len() as u8);
            extra.extend_from_slice(&short);
            while !extra.len().is_multiple_of(4) {
                extra.push(0);
            }
            let mut block = |key: &[u8; 4], d: Vec<u8>| {
                extra.extend_from_slice(b"8BIM");
                extra.extend_from_slice(key);
                extra.extend_from_slice(&(d.len() as u32).to_be_bytes());
                extra.extend_from_slice(&d);
            };
            let mut unicode = (l.name.encode_utf16().count() as u32).to_be_bytes().to_vec();
            unicode.extend(l.name.encode_utf16().flat_map(u16::to_be_bytes));
            while !unicode.len().is_multiple_of(4) {
                unicode.push(0);
            }
            block(b"luni", unicode);
            let divider = match l.kind {
                Kind::Pixels => None,
                Kind::Folder { open } => Some(if open { 1u32 } else { 2 }),
                Kind::End => Some(3),
            };
            if let Some(kind) = divider {
                let mut d = kind.to_be_bytes().to_vec();
                d.extend_from_slice(b"8BIM");
                d.extend_from_slice(&l.blend);
                block(b"lsct", d);
            }
            info.extend_from_slice(&(extra.len() as u32).to_be_bytes());
            info.extend_from_slice(&extra);
        }
        info.extend(data);
        info
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = b"8BPS".to_vec();
        out.extend_from_slice(&(if self.big { 2u16 } else { 1 }).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&4u16.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&self.depth.to_be_bytes());
        out.extend_from_slice(&3u16.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes());
        // layers and masks: a deep file's layers in a block of their own after an empty layer info
        let mut section = Vec::new();
        let info = self.layer_info();
        if self.depth == 8 {
            let mut info = info;
            if info.len() % 2 == 1 {
                info.push(0);
            }
            self.length(&mut section, info.len());
            section.extend(info);
            section.extend_from_slice(&0u32.to_be_bytes());
        } else {
            self.length(&mut section, 0);
            section.extend_from_slice(&0u32.to_be_bytes());
            let mut info = info;
            while !info.len().is_multiple_of(4) {
                info.push(0);
            }
            section.extend_from_slice(b"8BIM");
            section.extend_from_slice(if self.depth == 16 { b"Lr16" } else { b"Lr32" });
            self.length(&mut section, info.len());
            section.extend(info);
        }
        self.length(&mut out, section.len());
        out.extend(section);
        // the flattened picture: PackBits when the layers are, else raw (as the programs write it)
        let h = self.height as usize;
        let planes: Vec<Vec<u8>> = [0, 1, 2, 3].iter().map(|&c| self.plane(&self.merged, c)).collect();
        if self.packing == Packing::PackBits {
            out.extend_from_slice(&1u16.to_be_bytes());
            let stride = planes[0].len() / h;
            let rows: Vec<Vec<u8>> = planes.iter().flat_map(|p| p.chunks(stride).map(pack_bits)).collect();
            for r in &rows {
                if self.big {
                    out.extend_from_slice(&(r.len() as u32).to_be_bytes());
                } else {
                    out.extend_from_slice(&(r.len() as u16).to_be_bytes());
                }
            }
            rows.iter().for_each(|r| out.extend_from_slice(r));
        } else {
            out.extend_from_slice(&0u16.to_be_bytes());
            planes.iter().for_each(|p| out.extend_from_slice(p));
        }
        out
    }
}

fn no_pictures(_: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    None
}

fn import(bytes: &[u8], options: PsdOptions) -> (Project, Adjustment) {
    let (p, imported) = new_project(bytes, "Made.psd", options, &no_pictures, 0).unwrap();
    (p, imported.adjustment)
}

/// A pattern that changes along each row and down (prediction and PackBits literals both used),
/// with a flat run on the left (PackBits runs).
fn pattern(x: i32, y: i32, seed: u8) -> [u8; 4] {
    if x < 6 {
        return [seed, 90, 200, 255];
    }
    let v = (x * 37 + y * 11) as u8;
    [v, v.wrapping_mul(3) ^ seed, 255 - v, 255]
}

/// The file of every test: on a 24 × 16 canvas, top first, a translucent Overlay layer; an open
/// Pass Through folder "Shapes" holding a clipped Multiply layer at half opacity, a hidden layer
/// and a closed folder "Inner" (at 200) holding a Screen layer; a background.
fn layered(depth: u16, packing: Packing, big: bool) -> File {
    let mut f = File::new(24, 16, depth, packing, big);
    let background = Layer::pixels("Background", [0, 0, 16, 24], |x, y| pattern(x, y, 1));
    let mut screen = Layer::pixels("Screen", [2, 3, 9, 20], |x, y| pattern(x, y, 2));
    screen.blend = *b"scrn";
    // not a 1: not clipped
    screen.clipping = 2;
    let mut inner = Layer::folder("Inner", false, *b"norm");
    inner.opacity = 200;
    let mut hidden = Layer::pixels("Hidden", [0, 0, 16, 24], |_, _| [9, 9, 9, 255]);
    hidden.hidden = true;
    let mut multiply = Layer::pixels("Multiply", [5, 1, 15, 11], |x, y| pattern(x, y, 3));
    multiply.blend = *b"mul ";
    multiply.opacity = 128;
    multiply.clipping = 1;
    let shapes = Layer::folder("Shapes", true, *b"pass");
    // half of it half clear, the rest clear but for a row
    let mut top = Layer::pixels("Top ✓ layer", [1, 0, 13, 24], |x, y| match (x + y) % 3 {
        0 => [200, 100, 50, 128],
        1 => [x as u8 * 10, y as u8 * 15, 77, 255],
        _ => [0, 0, 0, 0],
    });
    top.blend = *b"over";
    f.layers = vec![background, Layer::end(), Layer::end(), screen, inner, hidden, multiply, shapes, top];
    f.merged = (0..16).flat_map(|y| (0..24).flat_map(move |x| pattern(x, y, 4))).collect();
    f
}

/// Layer `l`'s pixel at canvas `x`, `y` as the file's record holds it (straight), premultiplied.
fn expected(f: &File, record: usize, x: i32, y: i32) -> [u8; 4] {
    let l = &f.layers[record];
    let [top, left, bottom, right] = l.rect;
    if x < left || x >= right || y < top || y >= bottom {
        return [0; 4];
    }
    let at = (((y - top) * (right - left) + (x - left)) * 4) as usize;
    let mut px = [l.rgba[at], l.rgba[at + 1], l.rgba[at + 2], l.rgba[at + 3]];
    premultiply(&mut px);
    px
}

fn shown(l: &DrawingLayer, x: i32, y: i32) -> [u8; 4] {
    l.pixels.pixel(x as u32, y as u32)
}

#[test]
fn layered_files_of_every_depth_and_packing_come_back_with_their_folders_modes_and_pixels() {
    let mut sizes = Vec::new();
    for big in [false, true] {
        for depth in [8u16, 16, 32] {
            for packing in PACKINGS {
                let f = layered(depth, packing, big);
                let bytes = f.bytes();
                sizes.push((depth, packing, big, bytes.len()));
                let what = format!("{depth} bits, {packing:?}, PSB {big}");
                let psd = Psd::read(&bytes).unwrap_or_else(|e| panic!("{what}: {e:?}"));
                assert_eq!((psd.depth, psd.big, psd.records.len()), (depth, big, 9), "{what}");
                // the flattened picture comes back exactly
                let merged = psd.merged_pixels().unwrap().unwrap();
                assert_eq!(merged, f.merged, "{what}");
                let (p, adjustment) = import(&bytes, PsdOptions::default());
                assert_eq!((p.name.as_str(), p.width, p.height, adjustment), ("Made", 24, 16, Adjustment::None));
                let scene = &p.scenes[0];
                assert_eq!((scene.fps, scene.layers.len(), scene.layers[0].drawings.len()), (24, 1, 1), "{what}");
                let d = &scene.layers[0].drawings[0];
                let layers: Vec<(&str, usize, bool, bool)> =
                    d.layers.iter().map(|l| (l.name.as_str(), l.depth, l.visible, l.is_group())).collect();
                assert_eq!(
                    layers,
                    [
                        ("Top ✓ layer", 0, true, false),
                        ("Shapes", 0, true, true),
                        ("Multiply", 1, true, false),
                        ("Hidden", 1, false, false),
                        ("Inner", 1, true, true),
                        ("Screen", 2, true, false),
                        ("Background", 0, true, false),
                    ],
                    "{what}"
                );
                let l = |i: usize| &d.layers[i];
                assert_eq!(l(0).blend, Blend::Mode(BlendMode::Overlay), "{what}");
                assert_eq!((l(1).blend, l(1).group.map(|g| g.collapsed)), (Blend::PassThrough, Some(false)));
                assert_eq!((l(2).blend, l(2).opacity), (Blend::Mode(BlendMode::Multiply), 128.0 / 255.0));
                assert_eq!((l(4).opacity, l(4).group.map(|g| g.collapsed)), (200.0 / 255.0, Some(true)));
                assert_eq!(l(5).blend, Blend::Mode(BlendMode::Screen));
                assert_eq!((l(2).masking.clipped, l(5).masking.clipped), (true, false), "{what}");
                // every pixel of every layer as the file holds it
                for (layer, record) in [(0, 8), (2, 6), (3, 5), (5, 3), (6, 0)] {
                    for y in 0..16 {
                        for x in 0..24 {
                            assert_eq!(
                                shown(l(layer), x, y),
                                expected(&f, record, x, y),
                                "{what}: {} at {x}, {y}",
                                l(layer).name
                            );
                        }
                    }
                }
            }
        }
    }
    for (depth, packing, big, n) in sizes {
        println!("{depth} bits, {packing:?}, PSB {big}: {n} bytes");
    }
}

#[test]
fn each_packing_of_a_deep_file_finds_the_same_values() {
    // a 16-bit value truncated to 8 bits (not rounded): 200 above 100 × 257 is still 100
    let mut f = File::new(3, 1, 16, Packing::Raw, false);
    f.layers = vec![Layer::pixels("A", [0, 0, 1, 3], |x, _| [[0, 100, 254][x as usize], 255, 1, 255])];
    for packing in PACKINGS {
        f.packing = packing;
        let (p, _) = import(&f.bytes(), PsdOptions::default());
        let l = &p.scenes[0].layers[0].drawings[0].layers[0];
        let row: Vec<[u8; 4]> = (0..3).map(|x| shown(l, x, 0)).collect();
        assert_eq!(row, [[0, 255, 1, 255], [100, 255, 1, 255], [254, 255, 1, 255]], "{packing:?}");
    }
}

/// The flattened picture of `p`'s first frame (premultiplied), as an export draws it.
fn drawn(p: &Project) -> Vec<u8> {
    let clip = &p.scenes[0];
    let canvas = (p.width, p.height);
    let c = p.with_symbols_at(clip, 1, canvas);
    render::frame(&c, &p.file, 1, canvas, canvas.0, canvas.1, Resampling::Standard, 2048)
}

#[test]
fn canvases_past_the_largest_are_shrunk_into_it_from_a_psb() {
    // 40 000 × 50, wider than a PSD may be: a PSB, 16 bits packed by zlib with prediction; red on
    // the left 30 000, blue on the rest, a green block 2 000 wide from 10 000
    let (w, h) = (40_000u32, 50u32);
    let mut f = File::new(w, h, 16, Packing::ZipPredicted, true);
    let ground = Layer::pixels("Ground", [0, 0, h as i32, w as i32], |x, _| {
        if x < 30_000 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }
    });
    let block = Layer::pixels("Block", [10, 10_000, 40, 12_000], |_, _| [0, 255, 0, 255]);
    f.layers = vec![ground, block];
    f.merged = vec![0; (w * h * 4) as usize];
    let bytes = f.bytes();
    // the largest canvas side 4096, the other cut by the same factor (5.12 to 5)
    let (p, adjustment) = import(&bytes, PsdOptions::default());
    assert_eq!((p.width, p.height, adjustment), (4096, 5, Adjustment::Downscaled));
    // the file's pixels scaled by the smaller of the two (5 / 50 below 4096 / 40 000): the canvas's
    // last 96 pixels across stay empty
    let k = 0.1_f64;
    let picture = drawn(&p);
    let at = |x: u32, y: u32| {
        let i = ((y * p.width + x) * 4) as usize;
        [picture[i], picture[i + 1], picture[i + 2], picture[i + 3]]
    };
    // the ground's colours either side of its edge, the block within its place shrunk
    assert_eq!(at(100, 0), [255, 0, 0, 255]);
    assert_eq!(at((29_000.0 * k) as u32, 2), [255, 0, 0, 255]);
    assert_eq!(at((31_000.0 * k) as u32, 2), [0, 0, 255, 255]);
    assert_eq!(at(3995, 4), [0, 0, 255, 255]);
    assert_ne!(at(4050, 2), [0, 0, 255, 255]);
    assert_eq!(at((11_000.0 * k) as u32, 2), [0, 255, 0, 255]);
    assert_eq!(at((9_000.0 * k) as u32, 2), [255, 0, 0, 255]);
    // Clip: what lies within 4096 of the file's own pixels, shrunk by the same factor
    let (p, adjustment) = import(&bytes, PsdOptions { clip: true, ..PsdOptions::default() });
    assert_eq!((p.width, p.height, adjustment), (4096, 5, Adjustment::Clipped));
    let layers = &p.scenes[0].layers[0].drawings[0].layers;
    let named = |name: &str| layers.iter().find(|l| l.name == name);
    let reach = (4096.0 * k).ceil() as i32;
    assert_eq!(named("Ground").unwrap().pixels.painted_bounds().x1, reach);
    // the block lies past what is kept
    assert!(named("Block").is_none_or(|l| l.pixels.painted_bounds().is_empty()));
}

#[test]
fn a_file_at_the_largest_canvas_keeps_its_size_and_one_past_it_is_cut_to_it() {
    for (w, h, made) in [(4096u32, 8u32, (4096, 8)), (4097, 8, (4096, 7)), (8, 6000, (5, 4096))] {
        let mut f = File::new(w, h, 8, Packing::PackBits, false);
        f.layers = vec![Layer::pixels("All", [0, 0, h as i32, w as i32], |x, y| pattern(x, y, 5))];
        let (p, adjustment) = import(&f.bytes(), PsdOptions::default());
        assert_eq!((p.width, p.height), made, "{w} × {h}");
        let fits = (w, h) == made;
        assert_eq!(adjustment == Adjustment::None, fits, "{w} × {h}");
        if fits {
            let l = &p.scenes[0].layers[0].drawings[0].layers[0];
            for (x, y) in [(0, 0), (4095, 7), (2000, 3)] {
                assert_eq!(shown(l, x, y), expected(&f, 0, x, y));
            }
        }
    }
}
