//! Picture files from an exported frame: PNG, JPEG, TIFF, BMP and TGA.
//!
//! Frames come premultiplied. PNG, TIFF and TGA keep transparency (written straight); JPEG and
//! BMP have none, so a frame is laid over black for them (its premultiplied colours as they are).

use crate::projfile::zip::crc32;

/// The picture formats an image export writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImageFormat {
    #[default]
    Png,
    Jpeg,
    Tiff,
    Bmp,
    Tga,
}

impl ImageFormat {
    pub const ALL: [ImageFormat; 5] =
        [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Tiff, ImageFormat::Bmp, ImageFormat::Tga];

    /// The file name's ending.
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpeg",
            ImageFormat::Tiff => "tiff",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Tga => "tga",
        }
    }

    /// Whether the format keeps transparency.
    pub fn has_alpha(self) -> bool {
        !matches!(self, ImageFormat::Jpeg | ImageFormat::Bmp)
    }

    /// The file's media type.
    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Tiff => "image/tiff",
            ImageFormat::Bmp => "image/bmp",
            ImageFormat::Tga => "image/x-tga",
        }
    }
}

/// `rgba` (premultiplied, `width` × `height`) as a file of `format`; `quality` (0..1) is JPEG's.
pub fn encode(format: ImageFormat, width: u32, height: u32, rgba: &[u8], quality: f32) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if width == 0 || height == 0 || rgba.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    Some(match format {
        ImageFormat::Png => png(width, height, &straight(rgba), 4),
        ImageFormat::Jpeg => super::jpeg::encode(width, height, &over_black(rgba), quality),
        ImageFormat::Tiff => tiff(width, height, &straight(rgba)),
        ImageFormat::Bmp => bmp(width, height, &over_black(rgba)),
        ImageFormat::Tga => tga(width, height, &straight(rgba)),
    })
}

/// Premultiplied RGBA made straight.
pub fn straight(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            *px = [0; 4];
        } else if a < 255 {
            for c in px.iter_mut().take(3) {
                *c = ((u32::from(*c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
            }
        }
    }
    out
}

/// Premultiplied RGBA laid over black: RGB.
pub fn over_black(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect()
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(out.get(start..).unwrap_or_default());
    out.extend_from_slice(&crc.to_be_bytes());
}

/// The predictor of PNG's Paeth filter.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = ((p - i16::from(a)).abs(), (p - i16::from(b)).abs(), (p - i16::from(c)).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Row `line` filtered by PNG's filter `kind` (none, sub, up, average, Paeth) into `out`, `prev`
/// being the row above (zeros above the first) and the pixels `channels` bytes each: each byte less
/// what the filter predicts from the byte to its left (`a`), above (`b`) and above that (`c`).
fn filter_row(kind: u8, line: &[u8], prev: &[u8], channels: usize, out: &mut [u8]) {
    let n = line.len().min(prev.len()).min(out.len());
    let (line, prev) = (line.get(..n).unwrap_or_default(), prev.get(..n).unwrap_or_default());
    let Some(out) = out.get_mut(..n) else { return };
    let head = channels.min(n);
    // the first pixel has nothing to its left: a and c are 0
    let (line_head, line_rest) = line.split_at(head);
    let (prev_head, prev_rest) = prev.split_at(head);
    let left = line.get(..n - head).unwrap_or_default();
    let above_left = prev.get(..n - head).unwrap_or_default();
    match kind {
        0 => out.copy_from_slice(line),
        1 => {
            let (out_head, out_rest) = out.split_at_mut(head);
            out_head.copy_from_slice(line_head);
            for ((o, &x), &a) in out_rest.iter_mut().zip(line_rest).zip(left) {
                *o = x.wrapping_sub(a);
            }
        }
        2 => {
            for ((o, &x), &b) in out.iter_mut().zip(line).zip(prev) {
                *o = x.wrapping_sub(b);
            }
        }
        3 => {
            let average = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
            let (out_head, out_rest) = out.split_at_mut(head);
            for ((o, &x), &b) in out_head.iter_mut().zip(line_head).zip(prev_head) {
                *o = x.wrapping_sub(average(0, b));
            }
            for (((o, &x), &a), &b) in out_rest.iter_mut().zip(line_rest).zip(left).zip(prev_rest) {
                *o = x.wrapping_sub(average(a, b));
            }
        }
        _ => {
            let (out_head, out_rest) = out.split_at_mut(head);
            for ((o, &x), &b) in out_head.iter_mut().zip(line_head).zip(prev_head) {
                *o = x.wrapping_sub(paeth(0, b, 0));
            }
            for ((((o, &x), &a), &b), &c) in out_rest.iter_mut().zip(line_rest).zip(left).zip(prev_rest).zip(above_left)
            {
                *o = x.wrapping_sub(paeth(a, b, c));
            }
        }
    }
}

/// Pixels of `channels` bytes (3: RGB, 4: RGBA straight) as a PNG file, each row filtered by
/// whichever of the five filters leaves the smallest differences.
pub fn png(width: u32, height: u32, pixels: &[u8], channels: usize) -> Vec<u8> {
    let row = width as usize * channels;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    let blank = vec![0u8; row];
    let mut prev: &[u8] = &blank;
    let mut trial = vec![0u8; row];
    let mut best = vec![0u8; row];
    for line in pixels.chunks_exact(row.max(1)).take(height as usize) {
        let mut best_kind = 0u8;
        let mut best_cost = u64::MAX;
        for kind in 0u8..5 {
            filter_row(kind, line, prev, channels, &mut trial);
            let cost: u64 = trial.iter().map(|&v| u64::from((v as i8).unsigned_abs())).sum();
            if cost < best_cost {
                best_cost = cost;
                best_kind = kind;
                std::mem::swap(&mut best, &mut trial);
            }
        }
        raw.push(best_kind);
        raw.extend_from_slice(&best);
        prev = line;
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    let colour = if channels == 4 { 6 } else { 2 };
    ihdr.extend_from_slice(&[8, colour, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    // sRGB, perceptual
    chunk(&mut out, b"sRGB", &[0]);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// RGB as a 24-bit BMP file, its rows from the bottom up, each padded to four bytes.
pub fn bmp(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row = (width as usize * 3).div_ceil(4) * 4;
    let size = row * height as usize;
    let mut out = Vec::with_capacity(54 + size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + size) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // no compression
    out.extend_from_slice(&(size as u32).to_le_bytes());
    // 72 dots an inch, in dots a metre
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let line = width as usize * 3;
    for y in (0..height as usize).rev() {
        let start = out.len();
        if let Some(src) = rgb.get(y * line..(y + 1) * line) {
            out.extend(src.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [b, g, r]));
        }
        out.resize(start + row, 0);
    }
    out
}

/// Straight RGBA as an uncompressed 32-bit TGA file, its rows from the top, with the format's
/// closing footer.
pub fn tga(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(18 + rgba.len() + 26);
    out.extend_from_slice(&[0, 0, 2, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(width.min(0xFFFF) as u16).to_le_bytes());
    out.extend_from_slice(&(height.min(0xFFFF) as u16).to_le_bytes());
    // 32 bits a pixel; 8 of them alpha, the first row at the top
    out.extend_from_slice(&[32, 0x28]);
    out.extend(rgba.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]));
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(b"TRUEVISION-XFILE.\0");
    out
}

/// Straight RGBA as an uncompressed TIFF file (little-endian, one strip, alpha unassociated).
pub fn tiff(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    // the header, then the pixels, then what the directory points at, then the directory
    let data_at = 8u32;
    let data_len = rgba.len() as u32;
    let bits_at = data_at + data_len;
    let res_at = bits_at + 8;
    let ifd_at = res_at + 16;
    let mut out = Vec::with_capacity(ifd_at as usize + 2 + 15 * 12 + 4);
    out.extend_from_slice(b"II*\0");
    out.extend_from_slice(&ifd_at.to_le_bytes());
    out.extend_from_slice(rgba);
    for _ in 0..4 {
        out.extend_from_slice(&8u16.to_le_bytes());
    }
    for _ in 0..2 {
        out.extend_from_slice(&72u32.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
    }
    // (tag, type, count, value): type 3 short, 4 long, 5 rational
    let entries: [(u16, u16, u32, u32); 14] = [
        (256, 4, 1, width),
        (257, 4, 1, height),
        (258, 3, 4, bits_at),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, 1, data_at),
        (277, 3, 1, 4),
        (278, 4, 1, height),
        (279, 4, 1, data_len),
        (282, 5, 1, res_at),
        (283, 5, 1, res_at + 8),
        (284, 3, 1, 1),
        (296, 3, 1, 2),
        (338, 3, 1, 2),
    ];
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        if kind == 3 && count == 1 {
            out.extend_from_slice(&(value as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        } else {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The PNG writer as it was first written (each byte's neighbours looked up one by one), to
    /// check the quicker filters give the very same files.
    fn first_png(width: u32, height: u32, pixels: &[u8], channels: usize) -> Vec<u8> {
        let row = width as usize * channels;
        let mut raw = Vec::with_capacity((row + 1) * height as usize);
        let blank = vec![0u8; row];
        let mut prev: &[u8] = &blank;
        let mut trial = vec![0u8; row];
        let mut best = vec![0u8; row];
        for line in pixels.chunks_exact(row.max(1)).take(height as usize) {
            let mut best_kind = 0u8;
            let mut best_cost = u64::MAX;
            for kind in 0u8..5 {
                for i in 0..row {
                    let x = line.get(i).copied().unwrap_or(0);
                    let a = if i >= channels { line.get(i - channels).copied().unwrap_or(0) } else { 0 };
                    let b = prev.get(i).copied().unwrap_or(0);
                    let c = if i >= channels { prev.get(i - channels).copied().unwrap_or(0) } else { 0 };
                    let predicted = match kind {
                        0 => 0,
                        1 => a,
                        2 => b,
                        3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                        _ => super::paeth(a, b, c),
                    };
                    if let Some(t) = trial.get_mut(i) {
                        *t = x.wrapping_sub(predicted);
                    }
                }
                let cost: u64 = trial.iter().map(|&v| u64::from((v as i8).unsigned_abs())).sum();
                if cost < best_cost {
                    best_cost = cost;
                    best_kind = kind;
                    std::mem::swap(&mut best, &mut trial);
                }
            }
            raw.push(best_kind);
            raw.extend_from_slice(&best);
            prev = line;
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        let colour = if channels == 4 { 6 } else { 2 };
        ihdr.extend_from_slice(&[8, colour, 0, 0, 0]);
        super::chunk(&mut out, b"IHDR", &ihdr);
        // sRGB, perceptual
        super::chunk(&mut out, b"sRGB", &[0]);
        super::chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        super::chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn the_quick_filters_write_the_files_the_first_ones_wrote() {
        for (w, h) in [(1u32, 1u32), (1, 5), (2, 3), (37, 23), (97, 61), (300, 4)] {
            for channels in [3usize, 4] {
                let px: Vec<u8> = (0..w * h * channels as u32)
                    .map(|i| match i % 5 {
                        0 => (i / 7) as u8,
                        1 => (i.wrapping_mul(2_654_435_761) >> 24) as u8,
                        _ => (i % (w * channels as u32) * 3) as u8,
                    })
                    .collect();
                assert_eq!(png(w, h, &px, channels), first_png(w, h, &px, channels), "{w} x {h} x {channels}");
                // fewer rows than the height says: those there
                let short = &px[..px.len() / 2];
                assert_eq!(png(w, h, short, channels), first_png(w, h, short, channels), "{w} x {h} x {channels}");
            }
        }
    }

    fn sample() -> Vec<u8> {
        // 3 x 2: opaque red, half-covered white, clear; opaque green, blue, black
        vec![255, 0, 0, 255, 128, 128, 128, 128, 0, 0, 0, 0, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 255]
    }

    #[test]
    fn pictures_are_made_straight_or_laid_over_black() {
        let s = straight(&sample());
        assert_eq!(&s[4..8], &[255, 255, 255, 128]);
        assert_eq!(&s[8..12], &[0, 0, 0, 0]);
        let b = over_black(&sample());
        assert_eq!(b.len(), 18);
        assert_eq!(&b[3..6], &[128, 128, 128]);
    }

    #[test]
    fn png_files_read_back_the_same() {
        let rgba = straight(&sample());
        let file = encode(ImageFormat::Png, 3, 2, &sample(), 1.0).unwrap();
        let (w, h, back) = crate::projfile::png::decode(&file).unwrap();
        assert_eq!((w, h), (3, 2));
        assert_eq!(back, rgba);
        // a bigger, smoother picture: every filter in play
        let (w, h) = (37u32, 23u32);
        let px: Vec<u8> =
            (0..w * h).flat_map(|i| [(i % w * 7) as u8, (i / w * 11) as u8, (i * 3) as u8, 255]).collect();
        let (_, _, back) = crate::projfile::png::decode(&png(w, h, &px, 4)).unwrap();
        assert_eq!(back, px);
        let rgb: Vec<u8> = px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let (_, _, back) = crate::projfile::png::decode(&png(w, h, &rgb, 3)).unwrap();
        assert_eq!(back, px);
    }

    #[test]
    fn bmp_tga_and_tiff_lay_out_their_pixels() {
        let bmp = encode(ImageFormat::Bmp, 3, 2, &sample(), 1.0).unwrap();
        assert_eq!(&bmp[..2], b"BM");
        // rows of 9 bytes padded to 12, the bottom row first
        assert_eq!(bmp.len(), 54 + 24);
        assert_eq!(&bmp[54..57], &[0, 255, 0]);
        assert_eq!(&bmp[66..69], &[0, 0, 255]);
        let tga = encode(ImageFormat::Tga, 3, 2, &sample(), 1.0).unwrap();
        assert_eq!((tga[2], tga[16], tga[17]), (2, 32, 0x28));
        assert_eq!(&tga[18..22], &[0, 0, 255, 255]);
        assert!(tga.ends_with(b"TRUEVISION-XFILE.\0"));
        let tiff = encode(ImageFormat::Tiff, 3, 2, &sample(), 1.0).unwrap();
        assert_eq!(&tiff[..4], b"II*\0");
        assert_eq!(&tiff[8..12], &[255, 0, 0, 255]);
        let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
        assert_eq!(u16::from_le_bytes([tiff[ifd], tiff[ifd + 1]]), 14);
        assert!(encode(ImageFormat::Png, 4, 2, &sample(), 1.0).is_none());
        assert!(ImageFormat::Png.has_alpha() && !ImageFormat::Jpeg.has_alpha() && !ImageFormat::Bmp.has_alpha());
    }
}
