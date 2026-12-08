//! ProRes 4444 pictures with transparency, as QuickTime movies carry them (`ap4h` samples): our own
//! encoder, written from the format's public description (SMPTE RDD 36), and a decoder to read back
//! what it writes.
//!
//! A picture is 4:4:4 Y'CbCr (BT.709, the video range) with a 16-bit alpha channel, cut into
//! 16 × 16 macroblocks and those into slices of up to eight along a row. Each slice holds its
//! colour planes as 8 × 8 DCT blocks quantised by one scale (the default flat weights), their
//! coefficients coded across the slice's blocks with adaptive Rice / exp-Golomb codes, then its
//! alpha losslessly as differences and runs. Every slice takes the finest scale while the frame's
//! colour keeps within the 4444 data rate; past it each slice is held to its share of the rate.
//! Rows of macroblocks are encoded side by side on the machine's cores.
//!
//! Frames come premultiplied and their colour is written so, as it comes (a half clear pixel's colour
//! at half its level), as the movies of the app this one matches carry it.

use std::sync::OnceLock;

/// Macroblock side.
const MB: usize = 16;
/// Slices are up to 2^3 macroblocks wide.
const SLICE_LOG2: u32 = 3;
/// The colour's bytes a frame may take for each macroblock before scales are raised: the 4444 data
/// rate (330 Mbit/s for 1920 × 1080 at 29.97 frames a second, alpha aside).
const BUDGET: usize = 170;
/// The scales a slice may take, finest first (above 128 the format's steps of 4, up to its 512).
const SCALES: [u32; 25] =
    [2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32, 40, 48, 64, 80, 96, 128, 160, 192, 256, 320, 384, 448, 512];
/// The default weight of every coefficient (no matrices in the frame header).
const WEIGHT: f32 = 4.0;
/// Samples are worked in 12-bit units; the level the DC is taken from.
const MID: f32 = 2048.0;
/// The most threads a frame is encoded on.
const THREADS: usize = 8;

/// The codebooks: Rice order in the top three bits, exp-Golomb order in the next three, the number
/// of Rice prefixes before the switch in the last two.
const FIRST_DC: u8 = 0xB8;
const DC_BOOKS: [u8; 7] = [0x04, 0x28, 0x28, 0x4D, 0x4D, 0x70, 0x70];
const RUN_BOOKS: [u8; 16] =
    [0x06, 0x06, 0x05, 0x05, 0x04, 0x29, 0x29, 0x29, 0x29, 0x28, 0x28, 0x28, 0x28, 0x28, 0x28, 0x4C];
const LEVEL_BOOKS: [u8; 10] = [0x04, 0x0A, 0x05, 0x06, 0x04, 0x28, 0x28, 0x28, 0x28, 0x4C];
/// The progressive scan: the coefficients' order (row-major places, the row the vertical frequency).
const SCAN: [u8; 64] = [
    0, 1, 8, 9, 2, 3, 10, 11, 16, 17, 24, 25, 18, 19, 26, 27, 4, 5, 12, 20, 13, 6, 7, 14, 21, 28, 29, 22, 15, 23, 30,
    31, 32, 33, 40, 48, 41, 34, 35, 42, 49, 56, 57, 50, 43, 36, 37, 44, 51, 58, 59, 52, 45, 38, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];
/// Where a macroblock's four blocks lie, in the order they are coded: luma's row by row, the
/// colour planes' column by column.
const LUMA_BLOCKS: [(usize, usize); 4] = [(0, 0), (8, 0), (0, 8), (8, 8)];
const CHROMA_BLOCKS: [(usize, usize); 4] = [(0, 0), (0, 8), (8, 0), (8, 8)];
/// The encoder's mark in the frame header.
const VENDOR: &[u8; 4] = b"tc00";

/// An 8 × 8 block, row by row.
type Block = [[f32; 8]; 8];

/// The 8-point DCT's basis, orthonormal (`[k][n]` = c(k) / 2 · cos((2n + 1) k π / 16)), and its
/// transpose.
fn basis() -> &'static (Block, Block) {
    static BASIS: OnceLock<(Block, Block)> = OnceLock::new();
    BASIS.get_or_init(|| {
        let at = |k: usize, n: usize| {
            let c = if k == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            (c / 2.0 * ((2 * n + 1) as f64 * k as f64 * std::f64::consts::PI / 16.0).cos()) as f32
        };
        (
            std::array::from_fn(|k| std::array::from_fn(|n| at(k, n))),
            std::array::from_fn(|n| std::array::from_fn(|k| at(k, n))),
        )
    })
}

/// `a` × `b`.
fn product(a: &Block, b: &Block) -> Block {
    let mut out = [[0.0; 8]; 8];
    for (row, a_row) in out.iter_mut().zip(a) {
        for (a_ik, b_row) in a_row.iter().zip(b) {
            for (o, b_kj) in row.iter_mut().zip(b_row) {
                *o += a_ik * b_kj;
            }
        }
    }
    out
}

/// The 2-D DCT of a block of samples: `[v][u]`, `v` the vertical frequency.
fn forward(block: &Block) -> Block {
    let (m, t) = basis();
    product(&product(m, block), t)
}

/// The inverse of [`forward`].
fn inverse(coefficients: &Block) -> Block {
    let (m, t) = basis();
    product(&product(t, coefficients), m)
}

/// Bits written from the top of each byte down.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    acc: u64,
    used: u32,
}

impl BitWriter {
    /// The low `n` (up to 32) bits of `v`.
    fn put(&mut self, n: u32, v: u32) {
        if n == 0 {
            return;
        }
        let n = n.min(32);
        self.acc = (self.acc << n) | (u64::from(v) & ((1u64 << n) - 1));
        self.used += n;
        while self.used >= 8 {
            self.used -= 8;
            self.bytes.push((self.acc >> self.used) as u8);
        }
        self.acc &= (1u64 << self.used) - 1;
    }

    fn zeros(&mut self, mut n: u32) {
        while n > 0 {
            let k = n.min(32);
            self.put(k, 0);
            n -= k;
        }
    }

    /// The bytes, the last one filled with zeros.
    fn finish(mut self) -> Vec<u8> {
        if self.used > 0 {
            self.put(8 - self.used, 0);
        }
        self.bytes
    }
}

/// `value` in the code `book` describes: Rice codes below the switch, exp-Golomb codes above.
fn codeword(w: &mut BitWriter, book: u8, value: u32) {
    let rice = u32::from(book >> 5);
    let exp = u32::from((book >> 2) & 7);
    let switch = u32::from(book & 3);
    let limit = (switch + 1) << rice;
    if value < limit {
        w.put((value >> rice) + 1, 1);
        w.put(rice, value);
    } else {
        let v = value - limit + (1 << exp);
        let len = 32 - v.leading_zeros();
        w.zeros(len + switch - exp);
        w.put(len, v);
    }
}

/// A signed number as the codes take it: 0, −1, 1, −2, 2... as 0, 1, 2, 3, 4...
fn folded(v: i32) -> u32 {
    if v < 0 { (v.unsigned_abs() << 1) - 1 } else { v.unsigned_abs() << 1 }
}

/// One plane of a slice: its blocks' levels (row-major), DCs first, then the other coefficients
/// across the blocks in scan order as runs of zeros and levels.
fn encode_plane(blocks: &[[i32; 64]]) -> Vec<u8> {
    let mut w = BitWriter::default();
    let mut dcs = blocks.iter().map(|b| b[0]);
    let first = dcs.next().unwrap_or(0);
    codeword(&mut w, FIRST_DC, folded(first));
    // each delta's code chosen by the last one's (the first by 5)
    let (mut previous, mut last, mut negative) = (first, 5u32, false);
    for dc in dcs {
        let delta = dc - previous;
        let code = if delta == 0 {
            negative = false;
            0
        } else {
            // the code's parity says whether the sign changes from the last delta's
            let flip = u32::from((delta < 0) != negative);
            negative = delta < 0;
            (delta.unsigned_abs() << 1) - flip
        };
        codeword(&mut w, DC_BOOKS.get(last.min(6) as usize).copied().unwrap_or(0x70), code);
        previous = dc;
        last = code;
    }
    let (mut run, mut last_run, mut last_level) = (0u32, 4u32, 2u32);
    for &at in SCAN.iter().skip(1) {
        for b in blocks {
            let level = b.get(usize::from(at)).copied().unwrap_or(0);
            if level == 0 {
                run += 1;
                continue;
            }
            let size = level.unsigned_abs();
            codeword(&mut w, RUN_BOOKS.get(last_run.min(15) as usize).copied().unwrap_or(0x4C), run);
            codeword(&mut w, LEVEL_BOOKS.get(last_level.min(9) as usize).copied().unwrap_or(0x4C), size - 1);
            w.put(1, u32::from(level < 0));
            last_run = run;
            last_level = size;
            run = 0;
        }
    }
    w.finish()
}

/// A slice's alpha (16-bit, row by row across the slice): each change from the value before as a
/// small step or the whole difference, each run of the same value as its length.
fn encode_alpha(values: &[u16]) -> Vec<u8> {
    fn value(w: &mut BitWriter, now: u16, before: u16) {
        let step = now.wrapping_sub(before) as i16;
        if step != 0 && step.unsigned_abs() <= 64 {
            w.put(1, 0);
            w.put(6, u32::from(step.unsigned_abs() - 1));
            w.put(1, u32::from(step < 0));
        } else {
            w.put(1, 1);
            w.put(16, u32::from(now.wrapping_sub(before)));
        }
    }
    // a run in 4 bits, or 4 zero bits and 11 (a run of none, or of 16 and more)
    fn repeats(w: &mut BitWriter, run: u32) {
        if (1..16).contains(&run) {
            w.put(4, run);
        } else {
            w.put(4, 0);
            w.put(11, run);
        }
    }
    let mut w = BitWriter::default();
    let mut values = values.iter().copied();
    let Some(first) = values.next() else { return Vec::new() };
    value(&mut w, first, u16::MAX);
    let (mut before, mut run) = (first, 0u32);
    for now in values {
        if now == before {
            run += 1;
            continue;
        }
        // after a value: 1 when another value follows at once, else 0 and the run
        if run == 0 {
            w.put(1, 1);
        } else {
            w.put(1, 0);
            repeats(&mut w, run);
        }
        value(&mut w, now, before);
        before = now;
        run = 0;
    }
    // the last value: the decoder reads a run after it whether or not one is left
    if run == 0 {
        repeats(&mut w, 0);
    } else {
        w.put(1, 0);
        repeats(&mut w, run);
    }
    w.finish()
}

/// The slices of a row of `mbs` macroblocks: (first macroblock, count), whole slices then the rest
/// in halving sizes.
fn slices(mbs: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut x, mut size) = (0, 1usize << SLICE_LOG2);
    while x < mbs {
        while mbs - x < size {
            size >>= 1;
        }
        out.push((x, size));
        x += size;
    }
    out
}

/// Y'CbCr of a colour (0..1 each) in 12-bit video-range units, less the middle level.
fn ycc(r: f32, g: f32, b: f32) -> [f32; 3] {
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let cb = (b - y) / 1.8556;
    let cr = (r - y) / 1.5748;
    [256.0 + 3504.0 * y - MID, 3584.0 * cb, 3584.0 * cr]
}

/// A row of macroblocks of the picture: its three planes (less the middle level) and alpha, 16
/// rows of `width` (the macroblocks' width), the picture's edges repeated past them.
struct Strip {
    width: usize,
    planes: [Vec<f32>; 3],
    alpha: Vec<u16>,
}

fn strip(rgba: &[u8], width: usize, height: usize, row: usize, padded: usize) -> Strip {
    let mut planes = [vec![0.0; padded * MB], vec![0.0; padded * MB], vec![0.0; padded * MB]];
    let mut alpha = vec![0u16; padded * MB];
    for y in 0..MB {
        let sy = (row * MB + y).min(height.saturating_sub(1));
        for x in 0..padded {
            let sx = x.min(width.saturating_sub(1));
            let i = (sy * width + sx) * 4;
            let [r, g, b, a] = match rgba.get(i..i + 4) {
                Some(&[r, g, b, a]) => [r, g, b, a],
                _ => [0; 4],
            };
            let at = y * padded + x;
            let level = |c: u8| f32::from(c.min(a)) / 255.0;
            let c = ycc(level(r), level(g), level(b));
            for (p, v) in planes.iter_mut().zip(c) {
                if let Some(s) = p.get_mut(at) {
                    *s = v;
                }
            }
            if let Some(s) = alpha.get_mut(at) {
                *s = u16::from(a) * 257;
            }
        }
    }
    Strip { width: padded, planes, alpha }
}

/// The 8 × 8 block of `plane` (a strip `width` wide) with its corner at (`x`, `y`).
fn block_at(plane: &[f32], width: usize, x: usize, y: usize) -> Block {
    let mut b = [[0.0; 8]; 8];
    for (r, row) in b.iter_mut().enumerate() {
        let at = (y + r) * width + x;
        if let Some(src) = plane.get(at..at + 8) {
            row.copy_from_slice(src);
        }
    }
    b
}

fn block_places(plane: usize) -> [(usize, usize); 4] {
    if plane == 0 { LUMA_BLOCKS } else { CHROMA_BLOCKS }
}

/// The blocks of macroblocks `first..first + count` of a strip's plane (`index` 0 luma, 1 and 2
/// the colour differences): each macroblock's four in their order; their coefficients.
fn coefficients(plane: &[f32], index: usize, width: usize, first: usize, count: usize) -> Vec<Block> {
    let mut out = Vec::with_capacity(count * 4);
    for mb in first..first + count {
        for (bx, by) in block_places(index) {
            out.push(forward(&block_at(plane, width, mb * MB + bx, by)));
        }
    }
    out
}

fn quantised(blocks: &[Block], scale: u32) -> Vec<[i32; 64]> {
    let inverse_step = 1.0 / (WEIGHT * scale as f32);
    blocks
        .iter()
        .map(|b| {
            let mut q = [0i32; 64];
            for (o, c) in q.iter_mut().zip(b.as_flattened()) {
                *o = (c * inverse_step).round() as i32;
            }
            q
        })
        .collect()
}

/// A scale as the slice header holds it: itself up to 128, above it 128 and a step of 4.
fn scale_index(scale: u32) -> u8 {
    if scale <= 128 { scale as u8 } else { (128 + (scale - 128) / 4).min(224) as u8 }
}

/// A slice as coded: its colour's bytes (the three planes) and the whole slice.
struct Slice {
    colour: usize,
    bytes: Vec<u8>,
}

/// One slice: its header (size, scale, the three planes' sizes), its planes and its alpha; at the
/// finest scale, or with `allowance` the finest whose colour takes no more bytes.
fn encode_slice(s: &Strip, first: usize, count: usize, allowance: Option<usize>) -> Slice {
    let planes: Vec<Vec<Block>> =
        s.planes.iter().enumerate().map(|(i, p)| coefficients(p, i, s.width, first, count)).collect();
    let mut alpha = Vec::with_capacity(count * MB * MB);
    for y in 0..MB {
        let at = y * s.width + first * MB;
        alpha.extend_from_slice(s.alpha.get(at..at + count * MB).unwrap_or(&[]));
    }
    let alpha = encode_alpha(&alpha);
    let code = |scale: u32| -> (Vec<Vec<u8>>, usize) {
        let coded: Vec<Vec<u8>> = planes.iter().map(|p| encode_plane(&quantised(p, scale))).collect();
        let colour = coded.iter().map(Vec::len).sum();
        (coded, colour)
    };
    // a slice's sizes are 16-bit
    let fits = |colour: usize| colour + alpha.len() + 8 <= usize::from(u16::MAX);
    let ok = |colour: usize| fits(colour) && allowance.is_none_or(|a| colour <= a);
    // the finest scale that does: the first, else found by halving the scales between
    let finest = SCALES.first().copied().unwrap_or(2);
    let (mut scale, (mut coded, mut colour)) = (finest, code(finest));
    if !ok(colour) {
        let (mut low, mut high) = (0usize, SCALES.len() - 1);
        let mut best = None;
        while low < high {
            let mid = (low + high) / 2;
            let s = SCALES.get(mid).copied().unwrap_or(512);
            let tried = code(s);
            if ok(tried.1) {
                best = Some((s, tried));
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        (scale, (coded, colour)) = match best {
            Some((s, tried)) if SCALES.get(low) == Some(&s) => (s, tried),
            _ => {
                let s = SCALES.get(low).copied().unwrap_or(512);
                (s, code(s))
            }
        };
    }
    let mut out = vec![8 << 3, scale_index(scale)];
    for c in &coded {
        out.extend_from_slice(&(c.len() as u16).to_be_bytes());
    }
    for c in coded.drain(..) {
        out.extend_from_slice(&c);
    }
    out.extend_from_slice(&alpha);
    Slice { colour, bytes: out }
}

/// Encodes rows `0..rows` of macroblocks, `encode` making a row's slices, on up to [`THREADS`]
/// threads; the slices in order.
fn rows_in_turn(rows: usize, encode: &(dyn Fn(usize) -> Vec<Slice> + Sync)) -> Vec<Slice> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, THREADS).min(rows.max(1));
    if threads <= 1 {
        return (0..rows).flat_map(encode).collect();
    }
    let chunk = rows.div_ceil(threads);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|t| scope.spawn(move || (t * chunk..((t + 1) * chunk).min(rows)).flat_map(encode).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_default()).collect()
    })
}

/// `rgba` (premultiplied, `width` × `height`) as one ProRes 4444 frame with its alpha: the bytes of
/// a QuickTime sample.
pub fn encode(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    encode_within(rgba, width, height, BUDGET)
}

/// [`encode`] with the colour's bytes a macroblock may take.
fn encode_within(rgba: &[u8], width: u32, height: u32, rate: usize) -> Vec<u8> {
    let (w, h) = (width.clamp(1, 0xFFFF) as usize, height.clamp(1, 0xFFFF) as usize);
    let (mbs_x, mbs_y) = (w.div_ceil(MB), h.div_ceil(MB));
    let row_slices = slices(mbs_x);
    let per_row = row_slices.len();
    let each = |allowance: &(dyn Fn(usize) -> Option<usize> + Sync)| {
        rows_in_turn(mbs_y, &|row| {
            let s = strip(rgba, w, h, row, mbs_x * MB);
            row_slices
                .iter()
                .enumerate()
                .map(|(j, &(first, count))| encode_slice(&s, first, count, allowance(row * per_row + j)))
                .collect()
        })
    };
    // every slice at the finest scale; when the frame's colour passes the data rate, again, each
    // slice given the part of it that its share of the colour was
    let mut coded = each(&|_| None);
    let budget = rate.saturating_mul(mbs_x * mbs_y);
    let colour: usize = coded.iter().map(|s| s.colour).sum();
    if colour > budget {
        let finest: Vec<usize> = coded.iter().map(|s| s.colour).collect();
        let share = |i: usize| (finest.get(i).copied().unwrap_or(0) as f64 * budget as f64 / colour as f64) as usize;
        coded = each(&|i| Some(share(i)));
    }
    let sizes: Vec<u16> = coded.iter().map(|s| s.bytes.len() as u16).collect();
    let data: Vec<u8> = coded.into_iter().flat_map(|s| s.bytes).collect();
    let picture_size = 8 + sizes.len() * 2 + data.len();
    let mut picture = Vec::with_capacity(picture_size);
    picture.push(8 << 3);
    picture.extend_from_slice(&(picture_size as u32).to_be_bytes());
    picture.extend_from_slice(&(sizes.len() as u16).to_be_bytes());
    picture.push((SLICE_LOG2 as u8) << 4);
    for s in sizes {
        picture.extend_from_slice(&s.to_be_bytes());
    }
    picture.extend_from_slice(&data);

    let mut header = Vec::with_capacity(20);
    header.extend_from_slice(&20u16.to_be_bytes());
    header.push(0);
    // version 1: 4:4:4 and alpha
    header.push(1);
    header.extend_from_slice(VENDOR);
    header.extend_from_slice(&(w as u16).to_be_bytes());
    header.extend_from_slice(&(h as u16).to_be_bytes());
    // 4:4:4, progressive; the aspect and rate unstated
    header.push(3 << 6);
    header.push(0);
    // BT.709 primaries, transfer and matrix
    header.extend_from_slice(&[1, 1, 1]);
    // 16-bit alpha; the default (flat) weights
    header.extend_from_slice(&[2, 0, 0]);

    let size = 8 + header.len() + picture.len();
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&(size as u32).to_be_bytes());
    out.extend_from_slice(b"icpf");
    out.extend_from_slice(&header);
    out.extend_from_slice(&picture);
    out
}

/// A picture read back: RGBA as it was written (the colour premultiplied by the alpha).
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct BitReader<'a> {
    data: &'a [u8],
    at: usize,
}

impl BitReader<'_> {
    fn bit(&mut self) -> Option<u32> {
        let byte = *self.data.get(self.at / 8)?;
        let b = (byte >> (7 - self.at % 8)) & 1;
        self.at += 1;
        Some(u32::from(b))
    }

    fn bits(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Some(v)
    }

    /// Where the last 1 bit ends: past it only the filling after the last code.
    fn end(&self) -> usize {
        let Some(i) = self.data.iter().rposition(|b| *b != 0) else { return 0 };
        let last = self.data.get(i).copied().unwrap_or(0);
        i * 8 + 8 - last.trailing_zeros() as usize
    }

    fn codeword(&mut self, book: u8) -> Option<u32> {
        let rice = u32::from(book >> 5);
        let exp = u32::from((book >> 2) & 7);
        let switch = u32::from(book & 3);
        let mut q = 0u32;
        while self.bit()? == 0 {
            q += 1;
            if q > 32 {
                return None;
            }
        }
        if q > switch {
            let len = q + exp - switch;
            // the leading 1 was read already
            let rest = self.bits(len - 1)?;
            let v = (1u32 << (len - 1)) | rest;
            Some(v - (1 << exp) + ((switch + 1) << rice))
        } else {
            Some((q << rice) | self.bits(rice)?)
        }
    }
}

fn decode_plane(data: &[u8], count: usize) -> Option<Vec<[i32; 64]>> {
    let mut r = BitReader { data, at: 0 };
    let mut blocks = vec![[0i32; 64]; count];
    let first = r.codeword(FIRST_DC)?;
    let unfold = |c: u32| if c & 1 == 1 { -((c >> 1) as i32) - 1 } else { (c >> 1) as i32 };
    let mut dc = unfold(first);
    let (mut code, mut negative) = (5u32, false);
    for (i, b) in blocks.iter_mut().enumerate() {
        if i > 0 {
            code = r.codeword(DC_BOOKS.get(code.min(6) as usize).copied()?)?;
            if code == 0 {
                negative = false;
            } else if code & 1 == 1 {
                negative = !negative;
            }
            let size = code.div_ceil(2) as i32;
            dc += if negative { -size } else { size };
        }
        b[0] = dc;
    }
    let (mut last_run, mut last_level) = (4u32, 2u32);
    let mut place = count.saturating_sub(1);
    let end = r.end();
    while r.at < end {
        let run = r.codeword(RUN_BOOKS.get(last_run.min(15) as usize).copied()?)?;
        let size = r.codeword(LEVEL_BOOKS.get(last_level.min(9) as usize).copied()?)? + 1;
        let negative = r.bit()? == 1;
        place += run as usize + 1;
        let (scan, block) = (place / count, place % count);
        let at = usize::from(*SCAN.get(scan)?);
        *blocks.get_mut(block)?.get_mut(at)? = if negative { -(size as i32) } else { size as i32 };
        last_run = run;
        last_level = size;
    }
    Some(blocks)
}

fn decode_alpha(data: &[u8], count: usize) -> Option<Vec<u16>> {
    let mut r = BitReader { data, at: 0 };
    let mut out = Vec::with_capacity(count);
    let mut alpha = u16::MAX;
    while out.len() < count {
        loop {
            let step = if r.bit()? == 1 {
                r.bits(16)? as u16
            } else {
                let v = r.bits(7)?;
                let size = ((v >> 1) + 1) as u16;
                if v & 1 == 1 { size.wrapping_neg() } else { size }
            };
            alpha = alpha.wrapping_add(step);
            out.push(alpha);
            if out.len() >= count || r.bit()? == 0 {
                break;
            }
        }
        let mut run = r.bits(4)?;
        if run == 0 {
            run = r.bits(11)?;
        }
        let run = (run as usize).min(count - out.len());
        out.extend(std::iter::repeat_n(alpha, run));
    }
    Some(out)
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

/// Reads a frame [`encode`] wrote (4:4:4 with 16-bit alpha, progressive, the default weights).
pub fn decode(frame: &[u8]) -> Option<Picture> {
    if frame.get(4..8)? != b"icpf" {
        return None;
    }
    let header = frame.get(8..)?;
    let header_size = be16(header, 0)?;
    let (w, h) = (be16(header, 8)?, be16(header, 10)?);
    if w == 0 || h == 0 || header.get(12)? >> 6 != 3 || header.get(17)? & 0xF != 2 {
        return None;
    }
    let picture = header.get(header_size..)?;
    let picture_header = usize::from(picture.first()? >> 3);
    let count = be16(picture, 5)?;
    let log2 = u32::from(picture.get(7)? >> 4);
    let (mbs_x, mbs_y) = (w.div_ceil(MB), h.div_ceil(MB));
    let padded = mbs_x * MB;
    let mut planes = vec![vec![0f32; padded * mbs_y * MB]; 3];
    let mut alpha = vec![0u16; padded * mbs_y * MB];
    let mut at = picture_header + count * 2;
    let mut index = 0usize;
    for row in 0..mbs_y {
        let (mut x, mut size) = (0usize, 1usize << log2);
        while x < mbs_x {
            while mbs_x - x < size {
                size >>= 1;
            }
            let length = be16(picture, picture_header + index * 2)?;
            let slice = picture.get(at..at + length)?;
            let head = usize::from(slice.first()? >> 3);
            let scale_at = u32::from(*slice.get(1)?);
            let scale = if scale_at > 128 { 128 + (scale_at - 128) * 4 } else { scale_at };
            let step = WEIGHT * scale as f32;
            let sizes = [be16(slice, 2)?, be16(slice, 4)?, be16(slice, 6)?];
            let mut from = head;
            for (plane, (p, &n)) in planes.iter_mut().zip(&sizes).enumerate() {
                let blocks = decode_plane(slice.get(from..from + n)?, size * 4)?;
                from += n;
                for (k, levels) in blocks.iter().enumerate() {
                    let mut c = [[0.0f32; 8]; 8];
                    for (o, l) in c.as_flattened_mut().iter_mut().zip(levels) {
                        *o = *l as f32 * step;
                    }
                    let (bx, by) = block_places(plane).get(k % 4).copied().unwrap_or((0, 0));
                    let (px, py) = ((x + k / 4) * MB + bx, row * MB + by);
                    for (r, samples) in inverse(&c).iter().enumerate() {
                        let start = (py + r) * padded + px;
                        if let Some(dst) = p.get_mut(start..start + 8) {
                            dst.copy_from_slice(samples);
                        }
                    }
                }
            }
            let values = decode_alpha(slice.get(from..)?, size * MB * MB)?;
            for (r, line) in values.chunks_exact(size * MB).enumerate() {
                let start = (row * MB + r) * padded + x * MB;
                if let Some(dst) = alpha.get_mut(start..start + size * MB) {
                    dst.copy_from_slice(line);
                }
            }
            at += length;
            index += 1;
            x += size;
        }
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let i = y * padded + x;
            // the 12-bit samples within the format's range
            let get = |p: usize| {
                (planes.get(p).and_then(|p| p.get(i)).copied().unwrap_or(0.0) + MID).clamp(16.0, 4079.0) - MID
            };
            let luma = (get(0) + MID - 256.0) / 3504.0;
            let (cb, cr) = (get(1) / 3584.0, get(2) / 3584.0);
            let r = luma + 1.5748 * cr;
            let b = luma + 1.8556 * cb;
            let g = (luma - 0.2126 * r - 0.0722 * b) / 0.7152;
            let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
            let a = alpha.get(i).copied().unwrap_or(0);
            rgba.extend_from_slice(&[byte(r), byte(g), byte(b), ((u32::from(a) + 128) / 257) as u8]);
        }
    }
    Some(Picture { width: w as u32, height: h as u32, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A premultiplied picture: a gradient, a hard-edged disc, a soft clear band on the left and a
    /// clear corner.
    fn sample(w: u32, h: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let a = if x < 24 {
                    (x * 255 / 23) as u8
                } else if x > w - 10 && y > h - 10 {
                    0
                } else {
                    255
                };
                let (dx, dy) = (x as i32 - w as i32 / 2, y as i32 - h as i32 / 2);
                let inside = dx * dx + dy * dy < (h as i32 / 3).pow(2);
                let rgb = if inside { [230, 40, 60] } else { [(x * 255 / w) as u8, (y * 255 / h) as u8, 128] };
                let c = |v: u8| (u32::from(v) * u32::from(a) / 255) as u8;
                [c(rgb[0]), c(rgb[1]), c(rgb[2]), a]
            })
            .collect()
    }

    fn noise(w: u32, h: u32) -> Vec<u8> {
        let mut seed = 7u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        (0..w * h).flat_map(|_| [next(), next(), next(), 255]).collect()
    }

    fn worst(a: &[u8], b: &[u8]) -> (u8, u8) {
        // (colour where opaque, colour where partly clear: both premultiplied), the most either is off
        let (mut opaque, mut part) = (0u8, 0u8);
        for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
            assert_eq!(p[3], q[3], "alpha is kept exactly");
            for c in 0..3 {
                if p[3] == 255 {
                    opaque = opaque.max(p[c].abs_diff(q[c]));
                } else if p[3] > 0 {
                    part = part.max(p[c].abs_diff(q[c]));
                }
            }
        }
        (opaque, part)
    }

    /// The slices of a frame: (scale index, colour bytes).
    fn slice_scales(frame: &[u8]) -> Vec<(u8, usize)> {
        let picture = &frame[28..];
        let count = u16::from_be_bytes([picture[5], picture[6]]) as usize;
        let mut at = 8 + count * 2;
        let mut out = Vec::new();
        for i in 0..count {
            let len = u16::from_be_bytes([picture[8 + i * 2], picture[9 + i * 2]]) as usize;
            let s = &picture[at..at + len];
            out.push((s[1], (0..3).map(|k| u16::from_be_bytes([s[2 + k * 2], s[3 + k * 2]]) as usize).sum()));
            at += len;
        }
        out
    }

    #[test]
    fn a_partly_clear_colour_is_written_premultiplied_as_it_comes() {
        // a dark grey (20) at three levels of clear, and white at half: written at their
        // premultiplied levels, not made straight
        let w = 16u32;
        let px: Vec<u8> = (0..w * w)
            .flat_map(|i| match (i % w) / 4 {
                0 => [19, 19, 19, 238],
                1 => [14, 14, 14, 182],
                2 => [7, 7, 7, 94],
                _ => [128, 128, 128, 128],
            })
            .collect();
        let back = decode(&encode_within(&px, w, w, usize::MAX)).unwrap();
        for (p, q) in px.as_chunks::<4>().0.iter().zip(back.rgba.as_chunks::<4>().0) {
            assert_eq!(p[3], q[3]);
            assert!(p[0].abs_diff(q[0]) <= 2, "{p:?} read back {q:?}");
        }
    }

    #[test]
    fn a_frame_reads_back_with_its_alpha_exact_and_its_colour_close() {
        // a size of whole slices, one with slices of 8, 4 and 1 macroblocks, and odd edges
        for (w, h) in [(128u32, 64u32), (208, 48), (97, 61), (16, 16), (1, 1)] {
            let px = sample(w, h);
            // at the finest scale everywhere (no data rate)
            let frame = encode_within(&px, w, h, usize::MAX);
            assert!(slice_scales(&frame).iter().all(|(scale, _)| *scale == 2), "{w} x {h}");
            assert_eq!(u32::from_be_bytes(frame[0..4].try_into().unwrap()) as usize, frame.len());
            assert_eq!(&frame[4..8], b"icpf");
            let back = decode(&frame).unwrap();
            assert_eq!((back.width, back.height), (w, h));
            let (opaque, part) = worst(&px, &back.rgba);
            assert!(opaque <= 2, "{w} x {h}: opaque colour off by {opaque}");
            assert!(part <= 3, "{w} x {h}: partly clear colour off by {part}");
        }
    }

    #[test]
    fn clear_and_flat_pictures_stay_small() {
        let clear = vec![0u8; 64 * 32 * 4];
        let frame = encode(&clear, 64, 32);
        let back = decode(&frame).unwrap();
        assert!(back.rgba.iter().all(|v| *v == 0));
        // a frame of one colour: a few bytes a macroblock
        assert!(frame.len() < 400, "{}", frame.len());
        let flat: Vec<u8> = [200u8, 120, 40, 255].repeat(64 * 32);
        let back = decode(&encode(&flat, 64, 32)).unwrap();
        assert!(
            back.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255 && p[0].abs_diff(200) <= 1 && p[2].abs_diff(40) <= 1)
        );
    }

    #[test]
    fn noise_raises_the_scales_to_keep_the_frame_within_the_data_rate() {
        let frame = encode(&noise(256, 32), 256, 32);
        let slices = slice_scales(&frame);
        // 32 macroblocks in 4 slices: their colour together within the rate, every scale raised
        assert_eq!(slices.len(), 4);
        assert!(slices.iter().all(|(scale, _)| *scale > 2), "{slices:?}");
        let colour: usize = slices.iter().map(|s| s.1).sum();
        assert!(colour <= BUDGET * 32, "{colour}");
        let back = decode(&frame).unwrap();
        assert!(back.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        // the scales past 128 go by steps of 4
        assert_eq!((scale_index(128), scale_index(132), scale_index(512)), (128, 129, 224));
        // a calm picture keeps the finest scale
        let mut calm = [90u8, 160, 220, 255].repeat(128 * 32);
        for (i, p) in calm.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if (i % 128 / 8 + i / 128 / 8) % 2 == 0 {
                p.copy_from_slice(&[250, 250, 240, 255]);
            }
        }
        assert!(slice_scales(&encode(&calm, 128, 32)).iter().all(|(scale, _)| *scale == 2));
    }

    #[test]
    fn rows_encoded_side_by_side_come_out_in_order() {
        // taller than the threads, so each takes several rows: the same frame as row by row
        let (w, h) = (48u32, 16 * 21);
        let px = sample(w, h);
        let frame = encode_within(&px, w, h, usize::MAX);
        let one: Vec<Slice> = (0..21)
            .flat_map(|row| {
                let s = strip(&px, w as usize, h as usize, row, 48);
                slices(3).into_iter().map(move |(f, c)| encode_slice(&s, f, c, None)).collect::<Vec<_>>()
            })
            .collect();
        let data: Vec<u8> = one.into_iter().flat_map(|s| s.bytes).collect();
        assert!(frame.ends_with(&data));
        let (opaque, _) = worst(&px, &decode(&frame).unwrap().rgba);
        assert!(opaque <= 2);
    }

    #[test]
    fn the_headers_say_what_the_frame_holds() {
        let frame = encode(&sample(97, 61), 97, 61);
        let h = &frame[8..28];
        assert_eq!(u16::from_be_bytes([h[0], h[1]]), 20);
        assert_eq!(h[3], 1);
        assert_eq!((u16::from_be_bytes([h[8], h[9]]), u16::from_be_bytes([h[10], h[11]])), (97, 61));
        assert_eq!(h[12], 0xC0);
        assert_eq!(&h[14..20], &[1, 1, 1, 2, 0, 0]);
        let p = &frame[28..];
        assert_eq!(p[0], 0x40);
        assert_eq!(u32::from_be_bytes(p[1..5].try_into().unwrap()) as usize, p.len());
        // 7 macroblocks a row: slices of 4, 2 and 1; 4 rows
        assert_eq!(u16::from_be_bytes([p[5], p[6]]), 12);
        assert_eq!(p[7], 0x30);
        assert_eq!(slices(7), vec![(0, 4), (4, 2), (6, 1)]);
        assert_eq!(slices(13), vec![(0, 8), (8, 4), (12, 1)]);
        assert_eq!(slices(16), vec![(0, 8), (8, 8)]);
    }

    #[test]
    fn codes_read_back_as_written() {
        for book in [FIRST_DC, 0x04, 0x05, 0x06, 0x0A, 0x28, 0x29, 0x4C, 0x4D, 0x70] {
            let values: Vec<u32> = (0..300).chain([1000, 4095, 65_000]).collect();
            let mut w = BitWriter::default();
            for &v in &values {
                codeword(&mut w, book, v);
            }
            let bytes = w.finish();
            let mut r = BitReader { data: &bytes, at: 0 };
            for &v in &values {
                assert_eq!(r.codeword(book), Some(v), "book {book:#x}");
            }
        }
        // the DCT and its inverse
        let block: Block = std::array::from_fn(|y| std::array::from_fn(|x| ((y * 8 + x) * 37 % 101) as f32 - 50.0));
        let back = inverse(&forward(&block));
        assert!(block.as_flattened().iter().zip(back.as_flattened()).all(|(a, b)| (a - b).abs() < 1e-3));
        // a flat block's DC is eight times its value
        assert!((forward(&[[10.0; 8]; 8])[0][0] - 80.0).abs() < 1e-3);
        // a block changing across: its coefficients in the first row
        let across: Block = std::array::from_fn(|_| std::array::from_fn(|x| x as f32));
        let c = forward(&across);
        assert!(c[0][1].abs() > 1.0 && c[1][0].abs() < 1e-3);
    }

    #[test]
    fn alpha_runs_and_steps_read_back() {
        let mut values: Vec<u16> = vec![65_535; 100];
        values.extend((0..50).map(|i| (i * 257) as u16));
        values.extend([0, 0, 0, 30, 31, 31, 65_535, 1, 1]);
        values.extend(std::iter::repeat_n(12_345, 2000));
        values.push(7);
        let bytes = encode_alpha(&values);
        assert_eq!(decode_alpha(&bytes, values.len()).unwrap(), values);
        let ending_in_a_run = &values[..values.len() - 1];
        assert_eq!(decode_alpha(&encode_alpha(ending_in_a_run), ending_in_a_run.len()).unwrap(), ending_in_a_run);
    }
}
