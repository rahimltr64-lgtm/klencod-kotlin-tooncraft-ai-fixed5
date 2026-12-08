//! AIFF and AIFF-C files: read (whole-number samples of 8 to 32 bits either way round, floating
//! ones of 32 or 64 bits).

use super::Pcm;

fn u16_be(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).and_then(|s| s.try_into().ok()).map(u16::from_be_bytes)
}

fn u32_be(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).and_then(|s| s.try_into().ok()).map(u32::from_be_bytes)
}

/// An 80-bit extended number (the sample rate's form): sign, 15 bits of exponent, 64 of mantissa
/// with its leading one written out.
fn extended(b: &[u8]) -> Option<f64> {
    let head = u16_be(b, 0)?;
    let mantissa = b.get(2..10).and_then(|s| s.try_into().ok()).map(u64::from_be_bytes)?;
    let exponent = i32::from(head & 0x7FFF) - 16383 - 63;
    let v = mantissa as f64 * 2f64.powi(exponent);
    Some(if head & 0x8000 != 0 { -v } else { v })
}

/// How the samples are laid out.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Big,
    Little,
    Float,
}

fn sample(b: &[u8], layout: Layout, bits: u16) -> f32 {
    match (layout, b) {
        (Layout::Float, [a, b, c, d]) if bits == 32 => f32::from_be_bytes([*a, *b, *c, *d]),
        (Layout::Float, s) if bits == 64 => s.try_into().map_or(0.0, |s| f64::from_be_bytes(s) as f32),
        (Layout::Big, [v]) | (Layout::Little, [v]) => f32::from(*v as i8) / 128.0,
        (Layout::Big, [a, b]) => f32::from(i16::from_be_bytes([*a, *b])) / 32768.0,
        (Layout::Little, [a, b]) => f32::from(i16::from_le_bytes([*a, *b])) / 32768.0,
        (Layout::Big, [a, b, c]) => (i32::from_be_bytes([*a, *b, *c, 0]) >> 8) as f32 / 8_388_608.0,
        (Layout::Little, [a, b, c]) => (i32::from_le_bytes([0, *a, *b, *c]) >> 8) as f32 / 8_388_608.0,
        (Layout::Big, [a, b, c, d]) => i32::from_be_bytes([*a, *b, *c, *d]) as f32 / 2_147_483_648.0,
        (Layout::Little, [a, b, c, d]) => i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2_147_483_648.0,
        _ => 0.0,
    }
}

/// Reads an AIFF or AIFF-C file; none when it isn't one of the kinds read.
pub fn decode(bytes: &[u8]) -> Option<Pcm> {
    if bytes.get(..4) != Some(b"FORM") {
        return None;
    }
    let compressed = match bytes.get(8..12)? {
        b"AIFF" => false,
        b"AIFC" => true,
        _ => return None,
    };
    let mut comm = None;
    let mut ssnd = None;
    let mut at = 12usize;
    while let (Some(id), Some(size)) = (bytes.get(at..at + 4), u32_be(bytes, at + 4)) {
        let start = at + 8;
        let end = start.saturating_add(size as usize).min(bytes.len());
        let body = bytes.get(start..end).unwrap_or_default();
        match id {
            b"COMM" => comm = Some(body),
            b"SSND" => ssnd = Some(body),
            _ => {}
        }
        at = start.saturating_add(size as usize).saturating_add(size as usize & 1);
    }
    let comm = comm?;
    let channels = u16_be(comm, 0)?;
    let frames = u32_be(comm, 2)? as usize;
    let bits = u16_be(comm, 6)?;
    let rate = extended(comm.get(8..18)?)?;
    let layout = if compressed {
        match comm.get(18..22)? {
            b"NONE" | b"twos" => Layout::Big,
            b"sowt" => Layout::Little,
            b"fl32" | b"FL32" | b"fl64" | b"FL64" => Layout::Float,
            _ => return None,
        }
    } else {
        Layout::Big
    };
    let bits = match layout {
        Layout::Float if comm.get(18..22).is_some_and(|c| c.eq_ignore_ascii_case(b"fl64")) => 64,
        Layout::Float => 32,
        _ => bits,
    };
    if channels == 0 || !(1.0..=1_000_000.0).contains(&rate) || !(1..=32).contains(&bits) && layout != Layout::Float {
        return None;
    }
    let ssnd = ssnd?;
    let offset = u32_be(ssnd, 0)? as usize;
    let data = ssnd.get(8usize.saturating_add(offset)..).unwrap_or_default();
    let width = usize::from(bits.div_ceil(8));
    let n = usize::from(channels);
    let block = width * n;
    let mut samples = Vec::with_capacity(frames.min(data.len() / block) * n);
    for frame in data.chunks_exact(block).take(frames) {
        for c in 0..n {
            samples.push(frame.get(c * width..(c + 1) * width).map_or(0.0, |s| sample(s, layout, bits)));
        }
    }
    Some(Pcm::from_f32(rate.round() as u32, channels, &samples))
}
