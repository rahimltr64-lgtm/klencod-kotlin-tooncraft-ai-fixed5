//! PNG pictures: written as 8-bit RGBA (straight alpha) or 8-bit grey, each row unfiltered,
//! deflated; read back (8-bit grey, grey and alpha, RGB, RGBA or palette, not interlaced) for the
//! projects' thumbnails and the brushes' pictures.

use super::zip::crc32;

/// `rgba` (`width` × `height`, straight alpha, row by row) as a PNG file; none when the pixels
/// don't fill the size.
pub fn encode(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    encode_as(width, height, rgba, 6, 4)
}

/// `grey` (`width` × `height` 8-bit values, row by row) as a grey PNG file; none when the values
/// don't fill the size.
pub fn encode_grey(width: u32, height: u32, grey: &[u8]) -> Option<Vec<u8>> {
    encode_as(width, height, grey, 0, 1)
}

/// `values` of colour type `colour` (`channels` bytes a pixel) as a PNG file.
fn encode_as(width: u32, height: u32, values: &[u8], colour: u8, channels: usize) -> Option<Vec<u8>> {
    let row = (width as usize).checked_mul(channels)?;
    if width == 0 || height == 0 || values.len() != row.checked_mul(height as usize)? {
        return None;
    }
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in values.chunks_exact(row) {
        raw.push(0); // no filter
        raw.extend_from_slice(line);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, colour, 0, 0, 0]); // 8 bits, deflate, no filter method, no interlace
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(out.get(start..).unwrap_or_default());
    out.extend_from_slice(&crc.to_be_bytes());
}

/// The most pixels a picture read may have.
const MOST_PIXELS: u64 = 4096 * 4096;

/// A PNG file's picture as straight RGBA, row by row, with its width and height; none for a file
/// that isn't one we read (16-bit, interlaced, damaged, too big).
pub fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut rest = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut head, mut palette, mut alpha, mut data) = (None, Vec::new(), Vec::new(), Vec::new());
    while rest.len() >= 12 {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let kind = rest.get(4..8)?;
        let body = rest.get(8..8usize.checked_add(len)?)?;
        match kind {
            b"IHDR" if body.len() == 13 => head = Some(body.to_vec()),
            b"PLTE" => palette = body.to_vec(),
            b"tRNS" => alpha = body.to_vec(),
            b"IDAT" => data.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        rest = rest.get(12usize.checked_add(len)?..)?;
    }
    let head = head?;
    let word = |at: usize| -> Option<u32> { Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?)) };
    let (width, height) = (word(0)?, word(4)?);
    let (depth, colour, interlace) = (*head.get(8)?, *head.get(9)?, *head.get(12)?);
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MOST_PIXELS || depth != 8 || interlace != 0 {
        return None;
    }
    let channels: usize = match colour {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let (w, h) = (width as usize, height as usize);
    let stride = w * channels;
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, (stride + 1) * h).ok()?;
    if raw.len() < (stride + 1) * h {
        return None;
    }
    // undo each row's filter against the row above
    let mut rows = vec![0u8; stride * h];
    for y in 0..h {
        let line = raw.get(y * (stride + 1)..(y + 1) * (stride + 1))?;
        let (&filter, line) = line.split_first()?;
        let (done, now) = rows.split_at_mut(y * stride);
        let above = done.get(done.len().saturating_sub(stride)..).filter(|_| y > 0);
        let now = now.get_mut(..stride)?;
        for x in 0..stride {
            let a = if x >= channels { now.get(x - channels).copied().unwrap_or(0) } else { 0 };
            let b = above.and_then(|r| r.get(x).copied()).unwrap_or(0);
            let c = if x >= channels { above.and_then(|r| r.get(x - channels).copied()).unwrap_or(0) } else { 0 };
            let v = line.get(x).copied().unwrap_or(0);
            let out = match filter {
                0 => v,
                1 => v.wrapping_add(a),
                2 => v.wrapping_add(b),
                3 => v.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => v.wrapping_add(paeth(a, b, c)),
                _ => return None,
            };
            if let Some(p) = now.get_mut(x) {
                *p = out;
            }
        }
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for px in rows.chunks_exact(channels) {
        let rgba = match *px {
            [g] if colour == 0 => [g, g, g, 255],
            [i] => {
                let i = usize::from(i);
                let rgb = palette.get(i * 3..i * 3 + 3)?;
                [*rgb.first()?, *rgb.get(1)?, *rgb.get(2)?, alpha.get(i).copied().unwrap_or(255)]
            }
            [g, a] => [g, g, g, a],
            [r, g, b] => [r, g, b, 255],
            [r, g, b, a] => [r, g, b, a],
            _ => return None,
        };
        out.extend_from_slice(&rgba);
    }
    Some((width, height, out))
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_encodes_with_its_size_and_pixels() {
        let px: Vec<u8> = (0..3 * 2 * 4).map(|i| i as u8 * 10).collect();
        let png = encode(3, 2, &px).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 3);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 2);
        // the pixels come back out of the IDAT chunk
        let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&png[41..41 + len]).unwrap();
        assert_eq!(&raw[1..13], &px[..12]);
        assert!(encode(3, 2, &px[1..]).is_none());
        assert!(encode(0, 2, &[]).is_none());
    }

    #[test]
    fn a_written_picture_reads_back_and_filtered_rows_undo() {
        let px: Vec<u8> = (0..5 * 3 * 4).map(|i| (i * 37 % 256) as u8).collect();
        assert_eq!(decode(&encode(5, 3, &px).unwrap()), Some((5, 3, px.clone())));
        // the same rows, each with another filter (sub, up, average, Paeth)
        let (w, c) = (5usize, 4usize);
        let mut raw = Vec::new();
        for y in 0..3 {
            let f = [1u8, 2, 4][y];
            raw.push(f);
            for x in 0..w * c {
                let v = px[y * w * c + x];
                let a = if x >= c { px[y * w * c + x - c] } else { 0 };
                let b = if y > 0 { px[(y - 1) * w * c + x] } else { 0 };
                let cc = if x >= c && y > 0 { px[(y - 1) * w * c + x - c] } else { 0 };
                raw.push(match f {
                    1 => v.wrapping_sub(a),
                    2 => v.wrapping_sub(b),
                    _ => v.wrapping_sub(paeth(a, b, cc)),
                });
            }
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&5u32.to_be_bytes());
        ihdr.extend_from_slice(&3u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        chunk(&mut png, b"IEND", &[]);
        assert_eq!(decode(&png), Some((5, 3, px)));
        // nothing that isn't a whole picture
        assert_eq!(decode(b"not a png"), None);
        assert_eq!(decode(&png[..png.len() / 2]), None);
    }
}
