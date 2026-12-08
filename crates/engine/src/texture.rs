//! The project file's picture container: `DVTX`, a version byte (2), a flag byte (1), the width
//! and height (u16, little-endian), then the RGBA pixels (width × height × 4 bytes, row by row)
//! compressed as LZ4 blocks (see `applz4`).
//!
//! Read as well: a flag byte of 0 (the pixels as they are, not compressed); version 1, whose
//! pixels follow the flag byte with no size of their own (the size the file's record gives is
//! theirs); and later versions, whose width and height are 32-bit (the pixels from byte 14).

use crate::applz4;

const MAGIC: &[u8; 4] = b"DVTX";
const VERSION: u8 = 2;
const FLAG: u8 = 1;
const HEADER: usize = 10;

/// A picture read from or written to the container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: u16,
    pub height: u16,
    /// RGBA bytes, row by row.
    pub pixels: Vec<u8>,
}

/// Packs `texture` into the container; none when its pixels don't fill its size exactly.
pub fn encode(texture: &Texture) -> Option<Vec<u8>> {
    let expected = usize::from(texture.width) * usize::from(texture.height) * 4;
    if texture.pixels.len() != expected {
        return None;
    }
    let mut out = Vec::with_capacity(HEADER + expected / 4);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.push(FLAG);
    out.extend_from_slice(&texture.width.to_le_bytes());
    out.extend_from_slice(&texture.height.to_le_bytes());
    out.extend_from_slice(&applz4::encode(&texture.pixels));
    Some(out)
}

/// What a container's header says: its size (none for version 1, which leaves it to the file's
/// record), where its pixels start and whether they are compressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub size: Option<(u32, u32)>,
    pub offset: usize,
    pub compressed: bool,
}

/// The header of a container; none when it isn't one (or its flag is neither raw nor LZ4).
pub fn header(data: &[u8]) -> Option<Header> {
    if data.get(..4)? != MAGIC {
        return None;
    }
    let compressed = match *data.get(5)? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let byte = |i: usize| data.get(i).copied();
    let (size, offset) = match *data.get(4)? {
        1 => (None, 6),
        VERSION => {
            let w = u16::from_le_bytes([byte(6)?, byte(7)?]);
            let h = u16::from_le_bytes([byte(8)?, byte(9)?]);
            (Some((u32::from(w), u32::from(h))), HEADER)
        }
        _ => {
            let w = u32::from_le_bytes([byte(6)?, byte(7)?, byte(8)?, byte(9)?]);
            let h = u32::from_le_bytes([byte(10)?, byte(11)?, byte(12)?, byte(13)?]);
            (Some((w, h)), 14)
        }
    };
    data.get(offset..)?;
    Some(Header { size, offset, compressed })
}

/// A container's width and height, read from its header alone; none when it isn't one, holds a
/// size past 65535 or leaves its size to the file's record (version 1).
pub fn dimensions(data: &[u8]) -> Option<(u16, u16)> {
    let (w, h) = header(data)?.size?;
    Some((u16::try_from(w).ok()?, u16::try_from(h).ok()?))
}

/// Reads a container; none when it isn't one, is damaged, or doesn't hold its size's pixels (or
/// the system had no memory for them: see [`decode_checked`]).
pub fn decode(data: &[u8]) -> Option<Texture> {
    decode_checked(data).ok()
}

/// Why a container wasn't read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Undecoded {
    /// Not one, damaged, or not holding its size's pixels.
    Damaged,
    /// The system refused the memory its pixels take (see [`crate::memory`]).
    NoMemory,
}

/// Reads a container, its pixels' memory asked for first (a refusal handed back, never an abort).
pub fn decode_checked(data: &[u8]) -> Result<Texture, Undecoded> {
    decode_sized(data, None)
}

/// Reads a container as [`decode_checked`] does; `size` is the size the file's record gives it,
/// taken for one whose header holds none (version 1).
pub fn decode_sized(data: &[u8], size: Option<(u32, u32)>) -> Result<Texture, Undecoded> {
    let head = header(data).ok_or(Undecoded::Damaged)?;
    let (w, h) = head.size.or(size).ok_or(Undecoded::Damaged)?;
    let (width, height) =
        (u16::try_from(w).map_err(|_| Undecoded::Damaged)?, u16::try_from(h).map_err(|_| Undecoded::Damaged)?);
    let expected = usize::from(width) * usize::from(height) * 4;
    let body = data.get(head.offset..).ok_or(Undecoded::Damaged)?;
    let pixels = if head.compressed {
        let out = crate::memory::room(expected).ok_or(Undecoded::NoMemory)?;
        applz4::decode_onto(body, expected, out).ok_or(Undecoded::Damaged)?
    } else {
        let raw = body.get(..expected).ok_or(Undecoded::Damaged)?;
        let mut out = crate::memory::room(expected).ok_or(Undecoded::NoMemory)?;
        out.extend_from_slice(raw);
        out
    };
    if pixels.len() != expected {
        return Err(Undecoded::Damaged);
    }
    Ok(Texture { width, height, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_round_trips_through_the_container() {
        let (w, h) = (300u16, 70u16);
        let pixels: Vec<u8> = (0..usize::from(w) * usize::from(h) * 4).map(|i| ((i / 7) % 251) as u8).collect();
        let t = Texture { width: w, height: h, pixels };
        let bytes = encode(&t).unwrap();
        assert_eq!(&bytes[..10], &[b'D', b'V', b'T', b'X', 2, 1, 44, 1, 70, 0]);
        assert_eq!(decode(&bytes), Some(t.clone()));
        // damaged, truncated, or not one at all
        assert!(decode(&bytes[..bytes.len() - 3]).is_none());
        assert!(decode(b"PNG").is_none());
        assert!(encode(&Texture { pixels: vec![0; 3], ..t.clone() }).is_none());
        // no memory for its pixels: told apart from damage
        crate::memory::refuse_over_here(Some(1000));
        assert_eq!(decode_checked(&bytes), Err(Undecoded::NoMemory));
        crate::memory::refuse_over_here(None);
        assert_eq!(decode_checked(&bytes), Ok(t));
        assert_eq!(decode_checked(b"PNG"), Err(Undecoded::Damaged));
    }

    #[test]
    fn raw_pixels_version_one_and_later_versions_are_read_too() {
        let (w, h) = (5u16, 3u16);
        let pixels: Vec<u8> = (0..usize::from(w) * usize::from(h) * 4).map(|i| (i * 13 % 256) as u8).collect();
        let t = Texture { width: w, height: h, pixels: pixels.clone() };
        let lz4 = applz4::encode(&pixels);
        let made = |version: u8, flag: u8, size: &[u8], body: &[u8]| -> Vec<u8> {
            [&MAGIC[..], &[version, flag], size, body].concat()
        };
        let sixteen = [w.to_le_bytes(), h.to_le_bytes()].concat();
        let thirty_two = [u32::from(w).to_le_bytes(), u32::from(h).to_le_bytes()].concat();
        // version 2, the pixels as they are
        let raw2 = made(2, 0, &sixteen, &pixels);
        assert_eq!(header(&raw2), Some(Header { size: Some((5, 3)), offset: 10, compressed: false }));
        assert_eq!(decode(&raw2), Some(t.clone()));
        assert!(decode(&raw2[..raw2.len() - 1]).is_none());
        // version 1: no size of its own; the record's taken
        for flag in [0u8, 1] {
            let v1 = made(1, flag, &[], if flag == 0 { &pixels } else { &lz4 });
            assert_eq!(header(&v1).map(|h| (h.size, h.offset)), Some((None, 6)));
            assert_eq!(dimensions(&v1), None);
            assert_eq!(decode_checked(&v1), Err(Undecoded::Damaged));
            assert_eq!(decode_sized(&v1, Some((5, 3))), Ok(t.clone()));
            // a record's size that doesn't fit the pixels: damaged
            assert_eq!(decode_sized(&v1, Some((6, 3))), Err(Undecoded::Damaged));
        }
        // a later version: 32-bit sizes, the pixels from byte 14
        for (flag, body) in [(1u8, &lz4), (0, &pixels)] {
            let v3 = made(3, flag, &thirty_two, body);
            assert_eq!(header(&v3).map(|h| (h.size, h.offset)), Some((Some((5, 3)), 14)));
            assert_eq!(decode(&v3), Some(t.clone()));
            // the record's size never overrides the header's
            assert_eq!(decode_sized(&v3, Some((1, 1))), Ok(t.clone()));
        }
        // too large for our pictures, or a flag that is neither: not read
        let huge = made(3, 1, &[0, 0, 1, 0, 1, 0, 0, 0], &lz4);
        assert_eq!((dimensions(&huge), decode_checked(&huge)), (None, Err(Undecoded::Damaged)));
        assert_eq!(header(&made(2, 7, &sixteen, &lz4)), None);
    }
}
