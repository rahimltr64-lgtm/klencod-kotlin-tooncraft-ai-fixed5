//! JPEG files: baseline, no chroma subsampling (each pixel keeps its own colour), with the JPEG
//! standard's example quantization and Huffman tables, the quantization scaled by the quality
//! the usual way (50 % as the tables are, 100 % all ones).

/// The standard's example tables (its Annex K), in natural order.
const LUMA_Q: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51,
    87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103, 99,
];
const CHROMA_Q: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99,
];

/// The zigzag order: the natural index of each coefficient as written.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

/// Huffman tables as the file lists them: how many codes of each length 1..16, then the values.
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14,
    0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09,
    0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a,
    0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65,
    0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88,
    0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9,
    0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
    0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea,
    0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32,
    0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16,
    0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39,
    0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86,
    0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8,
    0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9,
    0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// A Huffman table's code for each value: (code, length).
struct Codes([(u16, u8); 256]);

impl Codes {
    fn new(bits: &[u8; 16], values: &[u8]) -> Codes {
        let mut table = [(0u16, 0u8); 256];
        let mut code = 0u16;
        let mut k = 0usize;
        for (len, &n) in bits.iter().enumerate() {
            for _ in 0..n {
                if let Some(t) = values.get(k).and_then(|&v| table.get_mut(usize::from(v))) {
                    *t = (code, len as u8 + 1);
                }
                code = code.wrapping_add(1);
                k += 1;
            }
            code <<= 1;
        }
        Codes(table)
    }

    fn get(&self, v: u8) -> (u16, u8) {
        self.0.get(usize::from(v)).copied().unwrap_or((0, 0))
    }
}

/// Bits written most significant first, 0xFF bytes followed by a 0.
struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    fn put(&mut self, code: u32, len: u8) {
        let len = u32::from(len);
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | (code & ((1 << len) - 1));
        self.n += len;
        while self.n >= 8 {
            let byte = (self.acc >> (self.n - 8)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            self.n -= 8;
        }
        self.acc &= (1 << self.n) - 1;
    }

    /// Pads the last byte with ones.
    fn flush(&mut self) {
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad as u8);
        }
    }
}

/// The quantization table `base` scaled for `quality` (0..1), in natural order.
fn scaled(base: &[u16; 64], quality: f32) -> [u16; 64] {
    let q = if quality.is_finite() { (quality * 100.0).round().clamp(1.0, 100.0) as u32 } else { 100 };
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut out = [1u16; 64];
    for (o, &b) in out.iter_mut().zip(base) {
        *o = ((u32::from(b) * scale + 50) / 100).clamp(1, 255) as u16;
    }
    out
}

/// The 8 × 8 forward DCT of `block` (values centred on 0), in natural order.
fn dct(block: &[f32; 64]) -> [f32; 64] {
    let mut cos = [[0.0f32; 8]; 8];
    for (x, row) in cos.iter_mut().enumerate() {
        for (u, c) in row.iter_mut().enumerate() {
            *c = ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos();
        }
    }
    let scale = |u: usize| if u == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
    // rows, then columns
    let mut tmp = [0.0f32; 64];
    for y in 0..8 {
        for u in 0..8 {
            let mut s = 0.0;
            for x in 0..8 {
                s += block.get(y * 8 + x).copied().unwrap_or(0.0)
                    * cos.get(x).and_then(|r| r.get(u)).copied().unwrap_or(0.0);
            }
            if let Some(t) = tmp.get_mut(y * 8 + u) {
                *t = s * scale(u) / 2.0;
            }
        }
    }
    let mut out = [0.0f32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0.0;
            for y in 0..8 {
                s += tmp.get(y * 8 + u).copied().unwrap_or(0.0)
                    * cos.get(y).and_then(|r| r.get(v)).copied().unwrap_or(0.0);
            }
            if let Some(o) = out.get_mut(v * 8 + u) {
                *o = s * scale(v) / 2.0;
            }
        }
    }
    out
}

/// The number of bits a coefficient's magnitude takes, and the bits written for it.
fn magnitude(v: i32) -> (u8, u32) {
    let size = 32 - v.unsigned_abs().leading_zeros();
    let bits = if v < 0 { (v - 1) as u32 } else { v as u32 };
    (size as u8, bits & ((1u32 << size) - 1))
}

struct Channel<'a> {
    q: &'a [u16; 64],
    dc: &'a Codes,
    ac: &'a Codes,
    last_dc: i32,
}

fn encode_block(bits: &mut Bits, ch: &mut Channel<'_>, block: &[f32; 64]) {
    let f = dct(block);
    let mut z = [0i32; 64];
    for (k, &n) in ZIGZAG.iter().enumerate() {
        let q = f32::from(ch.q.get(n).copied().unwrap_or(1));
        if let Some(slot) = z.get_mut(k) {
            *slot = (f.get(n).copied().unwrap_or(0.0) / q).round() as i32;
        }
    }
    let dc = z.first().copied().unwrap_or(0);
    let (size, b) = magnitude(dc - ch.last_dc);
    ch.last_dc = dc;
    let (code, len) = ch.dc.get(size);
    bits.put(u32::from(code), len);
    bits.put(b, size);
    let mut run = 0u8;
    for &v in z.iter().skip(1) {
        if v == 0 {
            run += 1;
            continue;
        }
        while run >= 16 {
            let (code, len) = ch.ac.get(0xF0);
            bits.put(u32::from(code), len);
            run -= 16;
        }
        let (size, b) = magnitude(v);
        let (code, len) = ch.ac.get((run << 4) | size);
        bits.put(u32::from(code), len);
        bits.put(b, size);
        run = 0;
    }
    if run > 0 {
        let (code, len) = ch.ac.get(0x00);
        bits.put(u32::from(code), len);
    }
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(body);
}

/// RGB pixels (`width` × `height`) as a JPEG file at `quality` (0..1).
pub fn encode(width: u32, height: u32, rgb: &[u8], quality: f32) -> Vec<u8> {
    let (w, h) = (width.clamp(1, 0xFFFF) as usize, height.clamp(1, 0xFFFF) as usize);
    let (lq, cq) = (scaled(&LUMA_Q, quality), scaled(&CHROMA_Q, quality));
    let mut out = vec![0xFF, 0xD8];
    segment(&mut out, 0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0, 72, 0, 72, 0, 0]);
    for (id, table) in [(0u8, &lq), (1, &cq)] {
        let mut body = vec![id];
        body.extend(ZIGZAG.iter().map(|&n| table.get(n).copied().unwrap_or(1) as u8));
        segment(&mut out, 0xDB, &body);
    }
    let mut sof = vec![8];
    sof.extend_from_slice(&(h as u16).to_be_bytes());
    sof.extend_from_slice(&(w as u16).to_be_bytes());
    sof.extend_from_slice(&[3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    segment(&mut out, 0xC0, &sof);
    for (class_id, bits, values) in [
        (0x00u8, &DC_LUMA_BITS, &DC_VALUES[..]),
        (0x10, &AC_LUMA_BITS, &AC_LUMA_VALUES[..]),
        (0x01, &DC_CHROMA_BITS, &DC_VALUES[..]),
        (0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALUES[..]),
    ] {
        let mut body = vec![class_id];
        body.extend_from_slice(bits);
        body.extend_from_slice(values);
        segment(&mut out, 0xC4, &body);
    }
    segment(&mut out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    let (dc_l, ac_l) = (Codes::new(&DC_LUMA_BITS, &DC_VALUES), Codes::new(&AC_LUMA_BITS, &AC_LUMA_VALUES));
    let (dc_c, ac_c) = (Codes::new(&DC_CHROMA_BITS, &DC_VALUES), Codes::new(&AC_CHROMA_BITS, &AC_CHROMA_VALUES));
    let mut channels = [
        Channel { q: &lq, dc: &dc_l, ac: &ac_l, last_dc: 0 },
        Channel { q: &cq, dc: &dc_c, ac: &ac_c, last_dc: 0 },
        Channel { q: &cq, dc: &dc_c, ac: &ac_c, last_dc: 0 },
    ];
    let mut bits = Bits { out: Vec::with_capacity(w * h), acc: 0, n: 0 };
    let pixel = |x: usize, y: usize| -> [f32; 3] {
        let (x, y) = (x.min(w - 1), y.min(h - 1));
        let i = (y * w + x) * 3;
        match rgb.get(i..i + 3) {
            Some(&[r, g, b]) => {
                let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
                // JFIF's full-range YCbCr, centred on 0
                [
                    0.299 * r + 0.587 * g + 0.114 * b - 128.0,
                    -0.168_736 * r - 0.331_264 * g + 0.5 * b,
                    0.5 * r - 0.418_688 * g - 0.081_312 * b,
                ]
            }
            _ => [-128.0, 0.0, 0.0],
        }
    };
    for by in (0..h).step_by(8) {
        for bx in (0..w).step_by(8) {
            let mut blocks = [[0.0f32; 64]; 3];
            for y in 0..8 {
                for x in 0..8 {
                    let p = pixel(bx + x, by + y);
                    for (b, v) in blocks.iter_mut().zip(p) {
                        if let Some(slot) = b.get_mut(y * 8 + x) {
                            *slot = v;
                        }
                    }
                }
            }
            for (ch, block) in channels.iter_mut().zip(&blocks) {
                encode_block(&mut bits, ch, block);
            }
        }
    }
    bits.flush();
    out.extend_from_slice(&bits.out);
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_hold_their_counts() {
        let count = |b: &[u8; 16]| b.iter().map(|&n| usize::from(n)).sum::<usize>();
        assert_eq!(count(&AC_LUMA_BITS), AC_LUMA_VALUES.len());
        assert_eq!(count(&AC_CHROMA_BITS), AC_CHROMA_VALUES.len());
        assert_eq!(count(&DC_LUMA_BITS), 12);
        assert_eq!(count(&DC_CHROMA_BITS), 12);
        let mut seen = ZIGZAG.to_vec();
        seen.sort_unstable();
        assert_eq!(seen, (0..64).collect::<Vec<_>>());
        // the end of block code is 1010
        assert_eq!(Codes::new(&AC_LUMA_BITS, &AC_LUMA_VALUES).get(0), (0b1010, 4));
        assert_eq!(Codes::new(&DC_LUMA_BITS, &DC_VALUES).get(0), (0, 2));
    }

    #[test]
    fn quality_scales_the_tables() {
        assert_eq!(scaled(&LUMA_Q, 0.5), LUMA_Q);
        assert!(scaled(&LUMA_Q, 1.0).iter().all(|&q| q == 1));
        assert_eq!(scaled(&LUMA_Q, 0.0)[0], 255);
        assert_eq!(magnitude(-3), (2, 0));
        assert_eq!(magnitude(5), (3, 5));
        assert_eq!(magnitude(0), (0, 0));
    }

    #[test]
    fn a_flat_picture_is_a_short_valid_file() {
        let rgb = vec![200u8; 16 * 16 * 3];
        let f = encode(16, 16, &rgb, 0.8);
        assert_eq!(&f[..2], &[0xFF, 0xD8]);
        assert!(f.ends_with(&[0xFF, 0xD9]));
        // no 0xFF in the entropy data without its 0 after it
        let start = f.windows(2).rposition(|w| w == [0xFF, 0xDA]).unwrap() + 2 + 12;
        let data = &f[start..f.len() - 2];
        for (i, &b) in data.iter().enumerate() {
            if b == 0xFF {
                assert_eq!(data[i + 1], 0);
            }
        }
    }
}
