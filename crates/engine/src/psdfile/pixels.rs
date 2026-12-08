//! A PSD's pixels: channels unpacked (raw, PackBits, zlib with or without prediction) to 8 bits a
//! value from any depth, and channels put together as straight RGBA from any colour mode.

use super::{ColourMode, Cursor, Psd, PsdError, Record, damaged, rect_size};

/// One channel's values, 8 bits each, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plane {
    pub width: u32,
    pub height: u32,
    pub values: Vec<u8>,
}

/// The most pixels one picture may hold once unpacked (a 16384 × 16384 canvas).
const MOST_PIXELS: u64 = 1 << 28;

/// The bytes a row of `width` values at `depth` bits takes.
fn row_bytes(width: u32, depth: u16) -> usize {
    match depth {
        1 => (width as usize).div_ceil(8),
        16 => width as usize * 2,
        32 => width as usize * 4,
        _ => width as usize,
    }
}

/// Unpacks PackBits `packed` into `out` until it holds `n` bytes (what is missing stays zero).
fn unpack_bits(packed: &[u8], n: usize, out: &mut Vec<u8>) {
    let start = out.len();
    let mut i = 0;
    while out.len() - start < n {
        let Some(&h) = packed.get(i) else { break };
        i += 1;
        let h = h as i8;
        if h >= 0 {
            let len = h as usize + 1;
            let Some(lit) = packed.get(i..i + len) else { break };
            out.extend_from_slice(lit);
            i += len;
        } else if h != -128 {
            let len = (1 - i32::from(h)) as usize;
            let Some(&b) = packed.get(i) else { break };
            out.extend(std::iter::repeat_n(b, len));
            i += 1;
        }
    }
    out.resize(start + n, 0);
}

/// Values of `depth` bits in `raw` (rows of `width`) as 8-bit values; a 32-bit float's colour
/// carried from linear light to the screen's curve when `colour`.
fn to_eight(raw: &[u8], width: u32, height: u32, depth: u16, colour: bool, bitmap: bool) -> Vec<u8> {
    let n = width as usize * height as usize;
    match depth {
        1 => {
            let stride = row_bytes(width, 1);
            let mut out = Vec::with_capacity(n);
            for y in 0..height as usize {
                for x in 0..width as usize {
                    let byte = raw.get(y * stride + x / 8).copied().unwrap_or(0);
                    let set = byte & (0x80 >> (x % 8)) != 0;
                    // in a bitmap a set bit is black
                    out.push(if set == bitmap { 0 } else { 255 });
                }
            }
            out
        }
        // the top of the range kept, the rest cut off
        16 => raw
            .as_chunks::<2>()
            .0
            .iter()
            .take(n)
            .map(|&p| (u32::from(u16::from_be_bytes(p)) * 255 / 65_535) as u8)
            .collect(),
        32 => raw
            .as_chunks::<4>()
            .0
            .iter()
            .take(n)
            .map(|&p| {
                let v = f32::from_be_bytes(p);
                let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
                let v = if colour { v.powf(1.0 / 2.2) } else { v };
                (v * 255.0) as u8
            })
            .collect(),
        _ => raw.get(..n).map(<[u8]>::to_vec).unwrap_or_else(|| {
            let mut v = raw.to_vec();
            v.resize(n, 0);
            v
        }),
    }
}

/// Undoes zlib's prediction: each row's values were stored as the change from the one before.
fn unpredict(raw: &mut [u8], width: u32, depth: u16) {
    let stride = row_bytes(width, depth);
    if stride == 0 {
        return;
    }
    for row in raw.chunks_mut(stride) {
        match depth {
            16 => {
                let mut prev = 0u16;
                for p in row.as_chunks_mut::<2>().0 {
                    let v = prev.wrapping_add(u16::from_be_bytes(*p));
                    *p = v.to_be_bytes();
                    prev = v;
                }
            }
            32 => {
                // bytes kept by place (every value's first byte, then second…), each a change
                let mut prev = 0u8;
                for b in row.iter_mut() {
                    *b = prev.wrapping_add(*b);
                    prev = *b;
                }
                let w = width as usize;
                let planar = row.to_vec();
                for x in 0..w {
                    for k in 0..4 {
                        if let (Some(dst), Some(src)) = (row.get_mut(x * 4 + k), planar.get(k * w + x)) {
                            *dst = *src;
                        }
                    }
                }
            }
            _ => {
                let mut prev = 0u8;
                for b in row.iter_mut() {
                    *b = prev.wrapping_add(*b);
                    prev = *b;
                }
            }
        }
    }
}

/// How a picture's values are packed, by their number.
fn checked_compression(v: u16) -> Result<u16, PsdError> {
    if v <= 3 { Ok(v) } else { Err(PsdError::Compression(v)) }
}

/// One layer channel's data (its packing first) as `width` × `height` 8-bit values.
fn channel(
    data: &[u8],
    width: u32,
    height: u32,
    depth: u16,
    big: bool,
    colour: bool,
    bitmap: bool,
) -> Result<Vec<u8>, PsdError> {
    let mut c = Cursor::new(data);
    if c.left() < 2 {
        // an empty channel: nothing painted
        return Ok(vec![0; width as usize * height as usize]);
    }
    let compression = checked_compression(c.u16()?)?;
    let raw = packed(&mut c, compression, &[height as usize], width, depth, big)?;
    let mut planes = raw.into_iter();
    let raw = planes.next().unwrap_or_default();
    Ok(to_eight(&raw, width, height, depth, colour, bitmap))
}

/// The raw rows of channels packed one after another as `compression` says (`heights` the rows of
/// each; PackBits lists every channel's row lengths first).
fn packed(
    c: &mut Cursor<'_>,
    compression: u16,
    heights: &[usize],
    width: u32,
    depth: u16,
    big: bool,
) -> Result<Vec<Vec<u8>>, PsdError> {
    let stride = row_bytes(width, depth);
    let mut out = Vec::with_capacity(heights.len());
    match compression {
        0 => {
            for &h in heights {
                let n = stride.checked_mul(h).ok_or_else(|| damaged("a picture is too large"))?;
                let take = n.min(c.left());
                let mut v = c.take(take)?.to_vec();
                v.resize(n, 0);
                out.push(v);
            }
        }
        1 => {
            let rows: usize = heights.iter().sum();
            let mut counts = Vec::with_capacity(rows);
            for _ in 0..rows {
                counts.push(if big { c.u32()? as usize } else { c.u16()? as usize });
            }
            let mut counts = counts.into_iter();
            for &h in heights {
                let mut v = Vec::with_capacity(stride * h);
                for _ in 0..h {
                    let n = counts.next().unwrap_or(0);
                    let row = c.take(n.min(c.left()))?;
                    unpack_bits(row, stride, &mut v);
                }
                out.push(v);
            }
        }
        _ => {
            // zlib: one stream (a layer's channel; the flattened picture's channels in one)
            let n: usize =
                heights.iter().sum::<usize>().checked_mul(stride).ok_or_else(|| damaged("a picture is too large"))?;
            let mut all = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(c.rest(), n)
                .map_err(|_| damaged("a zlib stream is broken"))?;
            all.resize(n, 0);
            if compression == 3 {
                unpredict(&mut all, width, depth);
            }
            let mut rest = all.as_slice();
            for &h in heights {
                let (a, b) = rest.split_at((stride * h).min(rest.len()));
                out.push(a.to_vec());
                rest = b;
            }
            c.skip(c.left())?;
        }
    }
    Ok(out)
}

/// Straight RGBA from the colour planes of `mode` (and transparency, opaque without).
fn compose(mode: ColourMode, colour: &[Vec<u8>], alpha: Option<&[u8]>, palette: &[u8], n: usize) -> Vec<u8> {
    let at = |p: usize, i: usize| colour.get(p).and_then(|v| v.get(i)).copied().unwrap_or(0);
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let a = alpha.map_or(255, |a| a.get(i).copied().unwrap_or(0));
        let [r, g, b] = match mode {
            ColourMode::Rgb | ColourMode::Multichannel => [at(0, i), at(1, i), at(2, i)],
            ColourMode::Grayscale | ColourMode::Duotone | ColourMode::Bitmap => {
                let v = at(0, i);
                [v, v, v]
            }
            ColourMode::Indexed => {
                let k = at(0, i) as usize;
                let p = |o: usize| palette.get(o + k).copied().unwrap_or(0);
                [p(0), p(256), p(512)]
            }
            ColourMode::Cmyk => {
                // stored inverted: 255 is no ink
                let k = u32::from(at(3, i));
                let ch = |p: usize| ((u32::from(at(p, i)) * k + 127) / 255) as u8;
                [ch(0), ch(1), ch(2)]
            }
            ColourMode::Lab => lab_to_rgb(at(0, i), at(1, i), at(2, i)),
        };
        out.extend_from_slice(&[r, g, b, a]);
    }
    out
}

/// A Lab colour (L 0..255 for 0..100, a and b offset by 128; white D50) as sRGB.
fn lab_to_rgb(l: u8, a: u8, b: u8) -> [u8; 3] {
    let l = f32::from(l) * 100.0 / 255.0;
    let (a, b) = (f32::from(a) - 128.0, f32::from(b) - 128.0);
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let f = |t: f32| if t > 6.0 / 29.0 { t * t * t } else { 3.0 * (6.0f32 / 29.0).powi(2) * (t - 4.0 / 29.0) };
    // D50 white, then carried to D65 (Bradford)
    let (x, y, z) = (0.9642 * f(fx), f(fy), 0.8249 * f(fz));
    let (x, y, z) = (
        0.955_577_4 * x - 0.023_039_3 * y + 0.063_163_6 * z,
        -0.028_289_5 * x + 1.009_941_6 * y + 0.021_007_7 * z,
        0.012_298_2 * x - 0.020_483 * y + 1.329_909_8 * z,
    );
    let lin = [
        3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ];
    lin.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() as u8
    })
}

impl Psd<'_> {
    fn bitmap(&self) -> bool {
        self.mode == ColourMode::Bitmap
    }

    fn checked_size(width: u32, height: u32) -> Result<(), PsdError> {
        if u64::from(width) * u64::from(height) > MOST_PIXELS {
            return Err(damaged("a picture is too large to open"));
        }
        Ok(())
    }

    /// Record `r`'s pixels as straight RGBA, its rectangle's size, without its mask; none when it
    /// has no pixels (a folder, an empty layer).
    pub fn layer_pixels(&self, r: &Record<'_>) -> Result<Option<Vec<u8>>, PsdError> {
        let Some((w, h)) = r.size() else { return Ok(None) };
        Self::checked_size(w, h)?;
        let colours = self.mode.colour_channels();
        let mut planes = Vec::with_capacity(colours);
        for id in 0..colours {
            let p = match r.channel(id as i16) {
                Some(ch) => channel(ch.data, w, h, self.depth, self.big, true, self.bitmap())?,
                None => vec![0; w as usize * h as usize],
            };
            planes.push(p);
        }
        let alpha = match r.channel(-1) {
            Some(ch) => Some(channel(ch.data, w, h, self.depth, self.big, false, false)?),
            None => None,
        };
        Ok(Some(compose(self.mode, &planes, alpha.as_deref(), self.mode_data, w as usize * h as usize)))
    }

    /// Record `r`'s pixel mask (its real one when it has two): its rectangle (top, left, bottom,
    /// right), its values and the value outside it; none without one, or when it is turned off.
    pub fn layer_mask(&self, r: &Record<'_>) -> Result<Option<([i32; 4], Plane, u8)>, PsdError> {
        let (mask, id) = match (r.real_mask, r.channel(-3)) {
            (Some(m), Some(_)) => (m, -3),
            _ => match r.mask {
                Some(m) => (m, -2),
                None => return Ok(None),
            },
        };
        if mask.disabled() {
            return Ok(None);
        }
        let Some(ch) = r.channel(id) else { return Ok(None) };
        let Some((w, h)) = rect_size(mask.rect) else {
            return Ok(Some((mask.rect, Plane { width: 0, height: 0, values: Vec::new() }, mask.default)));
        };
        Self::checked_size(w, h)?;
        let values = channel(ch.data, w, h, self.depth, self.big, false, false)?;
        Ok(Some((mask.rect, Plane { width: w, height: h, values }, mask.default)))
    }

    /// The flattened picture as straight RGBA, the canvas's size; none when the file has none.
    pub fn merged_pixels(&self) -> Result<Option<Vec<u8>>, PsdError> {
        let Some(data) = self.merged else { return Ok(None) };
        let (w, h) = (self.width, self.height);
        Self::checked_size(w, h)?;
        let mut c = Cursor::new(data);
        let compression = checked_compression(c.u16()?)?;
        let colours = self.mode.colour_channels();
        let count = (self.channels as usize).max(colours);
        let heights = vec![h as usize; count];
        let raw = packed(&mut c, compression, &heights, w, self.depth, self.big)?;
        let planes: Vec<Vec<u8>> = raw
            .iter()
            .enumerate()
            .map(|(i, r)| to_eight(r, w, h, self.depth, i < colours, i < colours && self.bitmap()))
            .collect();
        let alpha = (self.channels as usize > colours).then(|| planes.get(colours)).flatten();
        Ok(Some(compose(self.mode, &planes, alpha.map(Vec::as_slice), self.mode_data, w as usize * h as usize)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packbits_literals_runs_and_the_no_op_unpack() {
        let mut out = Vec::new();
        unpack_bits(&[2, 1, 2, 3, 0xFE, 9, 0x80, 0, 7], 7, &mut out);
        assert_eq!(out, [1, 2, 3, 9, 9, 9, 7]);
        // cut short: the rest stays zero
        let mut out = Vec::new();
        unpack_bits(&[0xFD, 5], 6, &mut out);
        assert_eq!(out, [5, 5, 5, 5, 0, 0]);
    }

    #[test]
    fn deep_values_come_to_eight_bits() {
        assert_eq!(to_eight(&[0xFF, 0xFF, 0x80, 0x00, 0, 0], 3, 1, 16, true, false), [255, 127, 0]);
        let half = 0.5f32.to_be_bytes();
        let one = 1.0f32.to_be_bytes();
        let v = to_eight(&[half, one].concat(), 2, 1, 32, false, false);
        assert_eq!(v, [127, 255]);
        // a bitmap's set bit is black
        assert_eq!(to_eight(&[0b1010_0000], 3, 1, 1, true, true), [0, 255, 0]);
        let mut row = vec![1u8, 1, 1, 0xFE];
        unpredict(&mut row, 4, 8);
        assert_eq!(row, [1, 2, 3, 1]);
    }

    #[test]
    fn every_colour_mode_makes_rgb() {
        let px = |mode, planes: &[Vec<u8>]| compose(mode, planes, None, &[], 1);
        assert_eq!(px(ColourMode::Grayscale, &[vec![77]]), [77, 77, 77, 255]);
        assert_eq!(px(ColourMode::Cmyk, &[vec![255], vec![0], vec![255], vec![255]]), [255, 0, 255, 255]);
        let mut palette = vec![0u8; 768];
        palette[3] = 10;
        palette[256 + 3] = 20;
        palette[512 + 3] = 30;
        assert_eq!(compose(ColourMode::Indexed, &[vec![3]], Some(&[128]), &palette, 1), [10, 20, 30, 128]);
        // Lab white and a mid grey
        assert_eq!(lab_to_rgb(255, 128, 128), [255, 255, 255]);
        let g = lab_to_rgb(137, 128, 128);
        assert!(g.iter().all(|&v| (127..=129).contains(&v)), "{g:?}");
    }
}
