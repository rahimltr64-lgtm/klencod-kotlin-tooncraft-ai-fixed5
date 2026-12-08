//! WAV files: read (whole-number samples of 8 to 32 bits, floating ones of 32 or 64 bits, the
//! extensible header's too) and written (16-bit).

use super::Pcm;

const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;

fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).and_then(|s| s.try_into().ok()).map(u16::from_le_bytes)
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).and_then(|s| s.try_into().ok()).map(u32::from_le_bytes)
}

/// The chunks of a RIFF body: (id, data), the data clipped to what the file holds.
fn chunks(body: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let (Some(id), Some(size)) =
        (body.get(at..at + 4).and_then(|s| <[u8; 4]>::try_from(s).ok()), u32_le(body, at + 4))
    {
        let start = at + 8;
        let end = start.saturating_add(size as usize).min(body.len());
        out.push((id, body.get(start..end).unwrap_or_default()));
        // chunks are padded to an even size
        at = start.saturating_add(size as usize).saturating_add(size as usize & 1);
    }
    out
}

/// A sample of `bits` whole-number bits (little-endian) or floating, in −1..1.
fn sample(b: &[u8], float: bool, bits: u16) -> f32 {
    match (float, bits, b) {
        (false, 8, [v]) => (f32::from(*v) - 128.0) / 128.0,
        (false, 16, [a, b]) => f32::from(i16::from_le_bytes([*a, *b])) / 32768.0,
        (false, 24, [a, b, c]) => (i32::from_le_bytes([0, *a, *b, *c]) >> 8) as f32 / 8_388_608.0,
        (false, 32, [a, b, c, d]) => i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2_147_483_648.0,
        (true, 32, [a, b, c, d]) => f32::from_le_bytes([*a, *b, *c, *d]),
        (true, 64, s) => s.try_into().map_or(0.0, |s| f64::from_le_bytes(s) as f32),
        _ => 0.0,
    }
}

/// Reads a WAV file; none when it isn't one of the kinds read.
pub fn decode(bytes: &[u8]) -> Option<Pcm> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return None;
    }
    let body = bytes.get(12..)?;
    let parts = chunks(body);
    let fmt = parts.iter().find(|(id, _)| id == b"fmt ")?.1;
    let data = parts.iter().find(|(id, _)| id == b"data")?.1;
    let mut format = u16_le(fmt, 0)?;
    let channels = u16_le(fmt, 2)?;
    let rate = u32_le(fmt, 4)?;
    let block = usize::from(u16_le(fmt, 12)?);
    let bits = u16_le(fmt, 14)?;
    if format == EXTENSIBLE {
        // the sub-format's first two bytes say which kind it is
        format = u16_le(fmt, 24)?;
    }
    let float = match format {
        PCM if matches!(bits, 8 | 16 | 24 | 32) => false,
        FLOAT if matches!(bits, 32 | 64) => true,
        _ => return None,
    };
    let width = usize::from(bits / 8);
    let n = usize::from(channels);
    if channels == 0 || rate == 0 || block < width * n {
        return None;
    }
    let mut samples = Vec::with_capacity(data.len() / block * n);
    for frame in data.chunks_exact(block) {
        for c in 0..n {
            samples.push(frame.get(c * width..(c + 1) * width).map_or(0.0, |s| sample(s, float, bits)));
        }
    }
    Some(Pcm::from_f32(rate, channels, &samples))
}

/// A 16-bit WAV file of `pcm`.
pub fn encode(pcm: &Pcm) -> Vec<u8> {
    let channels = pcm.channels.max(1);
    let data_len = (pcm.samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + pcm.samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&PCM.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&pcm.rate.to_le_bytes());
    out.extend_from_slice(&(pcm.rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in &pcm.samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}
