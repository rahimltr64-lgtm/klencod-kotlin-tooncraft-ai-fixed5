//! What building a project from a PSD needs besides the file: its records as a tree of folders,
//! its blend keys as modes, and its pictures brought onto the project's canvas (shrunk to fit, or
//! clipped to it).

use super::{Divider, Psd, PsdError, Record, rect_size};
use crate::blending::Blend;
use crate::brush::BlendMode;
use crate::raster::Raster;

/// One entry of a PSD's layer tree: a record and, for a folder, what it holds (top first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Layer(usize),
    Folder(usize, Vec<Entry>),
}

impl Entry {
    /// The record it stands for.
    pub fn index(&self) -> usize {
        match self {
            Entry::Layer(i) | Entry::Folder(i, _) => *i,
        }
    }
}

/// The records (bottom first) as a tree, top first: a folder's end opens it as the records rise, its
/// start closes it. A start without its end holds nothing; an end left open at the top closes there
/// (its folder nameless and dropped, what it held kept).
pub fn tree(records: &[Record<'_>]) -> Vec<Entry> {
    // the folders open while rising, each with what it holds so far (bottom first)
    let mut open: Vec<Vec<Entry>> = vec![Vec::new()];
    for (i, r) in records.iter().enumerate() {
        match r.divider() {
            Some(Divider::End) => open.push(Vec::new()),
            Some(Divider::Start { .. }) => {
                let held = if open.len() > 1 { open.pop().unwrap_or_default() } else { Vec::new() };
                let mut held = held;
                held.reverse();
                if let Some(parent) = open.last_mut() {
                    parent.push(Entry::Folder(i, held));
                }
            }
            None => {
                if let Some(parent) = open.last_mut() {
                    parent.push(Entry::Layer(i));
                }
            }
        }
    }
    // ends never closed: what they hold goes up a level
    while open.len() > 1 {
        let held = open.pop().unwrap_or_default();
        if let Some(parent) = open.last_mut() {
            parent.extend(held);
        }
    }
    let mut top = open.pop().unwrap_or_default();
    top.reverse();
    top
}

/// A PSD blend key's mode: none for one the app has no mode for.
pub fn blend_of(key: &[u8; 4]) -> Option<Blend> {
    let m = match key {
        b"pass" => return Some(Blend::PassThrough),
        b"norm" => BlendMode::Normal,
        b"dark" => BlendMode::Darken,
        b"mul " => BlendMode::Multiply,
        b"idiv" => BlendMode::ColorBurn,
        b"lbrn" => BlendMode::LinearBurn,
        b"dkCl" => BlendMode::DarkerColor,
        b"lite" => BlendMode::Lighten,
        b"scrn" => BlendMode::Screen,
        b"div " => BlendMode::ColorDodge,
        b"lddg" => BlendMode::Add,
        b"lgCl" => BlendMode::LighterColor,
        b"over" => BlendMode::Overlay,
        b"sLit" => BlendMode::SoftLight,
        b"hLit" => BlendMode::HardLight,
        b"vLit" => BlendMode::VividLight,
        b"lLit" => BlendMode::LinearLight,
        b"pLit" => BlendMode::PinLight,
        b"hMix" => BlendMode::HardMix,
        b"diff" => BlendMode::Difference,
        b"smud" => BlendMode::Exclusion,
        b"fsub" => BlendMode::Subtract,
        b"fdiv" => BlendMode::Divide,
        b"hue " => BlendMode::Hue,
        b"sat " => BlendMode::Saturation,
        b"colr" => BlendMode::Color,
        b"lum " => BlendMode::Luminosity,
        _ => return None,
    };
    Some(Blend::Mode(m))
}

/// A size `w` × `h` shrunk to fit `limit_w` × `limit_h` with its shape kept, each side truncated
/// (at least one); unchanged when it fits.
pub fn fit_within(w: u32, h: u32, limit_w: u32, limit_h: u32) -> (u32, u32) {
    let (w, h) = (w.max(1), h.max(1));
    if w <= limit_w && h <= limit_h {
        return (w, h);
    }
    let k = (f64::from(limit_w) / f64::from(w)).min(f64::from(limit_h) / f64::from(h));
    let side = |v: u32| ((f64::from(v) * k) as u32).max(1);
    (side(w), side(h))
}

/// Straight RGBA premultiplied, in place, as the import lays a PSD's pixels in: each colour times
/// the transparency's share (in single precision), cut down to a whole level.
pub fn premultiply(px: &mut [u8]) {
    for p in px.as_chunks_mut::<4>().0 {
        if p[3] == 255 {
            continue;
        }
        let share = f32::from(p[3]) / 255.0;
        for c in p.iter_mut().take(3) {
            *c = (share * f32::from(*c)).min(255.0) as u8;
        }
    }
}

/// The pixels a source pixel `v` covers once scaled by `k` (and moved so the output starts at
/// `out0`), each with the share of it covered; only those within `0..n`.
fn spread(v: i64, k: f64, out0: i64, n: usize) -> Vec<(usize, f64)> {
    let (a, b) = (v as f64 * k, (v + 1) as f64 * k);
    let mut parts = Vec::with_capacity(2);
    let mut p = a.floor() as i64;
    while (p as f64) < b {
        let lo = a.max(p as f64);
        let hi = b.min((p + 1) as f64);
        let i = p - out0;
        if hi > lo && i >= 0 && (i as usize) < n {
            parts.push((i as usize, hi - lo));
        }
        p += 1;
    }
    parts
}

/// A picture (straight RGBA `rgba`, `size`) whose top left lies at `at` (in its own pixels) put
/// on a raster `out`, scaled by `k` across and down (premultiplied; at 1 copied, smaller averaged
/// over what each pixel covers). What lands off the raster is left out.
pub fn place(rgba: &[u8], size: (u32, u32), at: (i64, i64), k: (f64, f64), out: (u32, u32)) -> Raster {
    let mut raster = Raster::new(out.0, out.1);
    let (w, h) = size;
    if (k.0 - 1.0).abs() < 1e-9 && (k.1 - 1.0).abs() < 1e-9 {
        let mut px = rgba.to_vec();
        premultiply(&mut px);
        let x = i32::try_from(at.0).unwrap_or(i32::MAX);
        let y = i32::try_from(at.1).unwrap_or(i32::MAX);
        raster.paste(x, y, w, h, &px);
        return raster;
    }
    // the output pixels it reaches (within the raster)
    let x0 = ((at.0 as f64 * k.0).floor() as i64).max(0);
    let y0 = ((at.1 as f64 * k.1).floor() as i64).max(0);
    let x1 = (((at.0 + i64::from(w)) as f64 * k.0).ceil() as i64).min(i64::from(out.0));
    let y1 = (((at.1 + i64::from(h)) as f64 * k.1).ceil() as i64).min(i64::from(out.1));
    if x1 <= x0 || y1 <= y0 {
        return raster;
    }
    let (ow, oh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut sum = vec![0f64; ow * oh * 4];
    let xs: Vec<Vec<(usize, f64)>> = (0..i64::from(w)).map(|x| spread(at.0 + x, k.0, x0, ow)).collect();
    for y in 0..i64::from(h) {
        let ys = spread(at.1 + y, k.1, y0, oh);
        if ys.is_empty() {
            continue;
        }
        for (x, cols) in xs.iter().enumerate() {
            if cols.is_empty() {
                continue;
            }
            let s = (y as usize * w as usize + x) * 4;
            let Some(p) = rgba.get(s..s + 4).and_then(|p| <[u8; 4]>::try_from(p).ok()) else { continue };
            if p[3] == 0 {
                continue;
            }
            let a = f64::from(p[3]) / 255.0;
            let pre = [f64::from(p[0]) * a, f64::from(p[1]) * a, f64::from(p[2]) * a, f64::from(p[3])];
            for &(oy, fy) in &ys {
                for &(ox, fx) in cols {
                    let f = fx * fy;
                    let o = (oy * ow + ox) * 4;
                    if let Some(dst) = sum.get_mut(o..o + 4) {
                        for (d, v) in dst.iter_mut().zip(pre) {
                            *d += v * f;
                        }
                    }
                }
            }
        }
    }
    // the shares over a whole output pixel add up to one: what isn't covered is clear
    let px: Vec<u8> = sum.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect();
    raster.paste(x0 as i32, y0 as i32, ow as u32, oh as u32, &px);
    raster
}

/// A picture as straight RGBA with its size and top left.
pub type Picture = (Vec<u8>, (u32, u32), (i32, i32));

/// Record `r`'s pixels as straight RGBA with its rectangle's size and top left (none when it has
/// none), its pixel mask laid into its transparency when `masked` (the mask's own value outside
/// its rectangle).
pub fn layer_rgba(psd: &Psd<'_>, r: &Record<'_>, masked: bool) -> Result<Option<Picture>, PsdError> {
    let Some(mut rgba) = psd.layer_pixels(r)? else { return Ok(None) };
    let Some((w, h)) = r.size() else { return Ok(None) };
    let [top, left, _, _] = r.rect;
    if masked && let Some((rect, plane, outside)) = psd.layer_mask(r)? {
        let [mt, ml, _, _] = rect;
        let size = rect_size(rect);
        for y in 0..i64::from(h) {
            for x in 0..i64::from(w) {
                let (cx, cy) = (i64::from(left) + x, i64::from(top) + y);
                let m = match size {
                    Some((mw, mh)) => {
                        let (mx, my) = (cx - i64::from(ml), cy - i64::from(mt));
                        if mx >= 0 && my >= 0 && mx < i64::from(mw) && my < i64::from(mh) {
                            plane.values.get((my * i64::from(mw) + mx) as usize).copied().unwrap_or(outside)
                        } else {
                            outside
                        }
                    }
                    None => outside,
                };
                if let Some(a) = rgba.get_mut(((y * i64::from(w) + x) * 4 + 3) as usize) {
                    *a = ((u16::from(*a) * u16::from(m) + 127) / 255) as u8;
                }
            }
        }
    }
    Ok(Some((rgba, (w, h), (left, top))))
}

/// The part of a picture (`rgba`, `size`, its top left at `at`) inside the rectangle from (0, 0)
/// to `limit`: its pixels, size and top left; none when nothing of it is.
pub fn crop(rgba: &[u8], size: (u32, u32), at: (i32, i32), limit: (u32, u32)) -> Option<Picture> {
    let x0 = i64::from(at.0).max(0);
    let y0 = i64::from(at.1).max(0);
    let x1 = (i64::from(at.0) + i64::from(size.0)).min(i64::from(limit.0));
    let y1 = (i64::from(at.1) + i64::from(size.1)).min(i64::from(limit.1));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut out = Vec::with_capacity(cw * ch * 4);
    for y in y0..y1 {
        let row = (y - i64::from(at.1)) as usize * size.0 as usize;
        let from = (row + (x0 - i64::from(at.0)) as usize) * 4;
        out.extend_from_slice(rgba.get(from..from + cw * 4)?);
    }
    Some((out, (cw as u32, ch as u32), (x0 as i32, y0 as i32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_fit_by_truncation_and_pictures_shrink_by_area() {
        assert_eq!(fit_within(6000, 3000, 4096, 4096), (4096, 2048));
        assert_eq!(fit_within(5000, 3001, 4096, 4096), (4096, 2458));
        assert_eq!(fit_within(100, 50, 4096, 4096), (100, 50));
        // a 4 x 2 opaque white picture at half size: 2 x 1 white
        let white = [255u8; 32];
        let r = place(&white, (4, 2), (0, 0), (0.5, 0.5), (2, 1));
        assert_eq!(r.pixel(0, 0), [255; 4]);
        assert_eq!(r.pixel(1, 0), [255; 4]);
        // one opaque pixel of four: a quarter covered
        let mut one = vec![0u8; 16];
        one[..4].copy_from_slice(&[255, 0, 0, 255]);
        let r = place(&one, (2, 2), (2, 0), (0.5, 0.5), (2, 1));
        assert_eq!(r.pixel(1, 0), [64, 0, 0, 64]);
        assert_eq!(r.pixel(0, 0), [0; 4]);
        // at full size: a copy, premultiplied
        let r = place(&[255, 255, 255, 128], (1, 1), (1, 0), (1.0, 1.0), (2, 1));
        assert_eq!(r.pixel(1, 0), [128, 128, 128, 128]);
        // premultiplied by the transparency's share, cut down (rounding would make 101 at 128 into
        // 51); clear is clear, opaque as it is
        let mut px = [101, 255, 1, 128, 200, 7, 9, 0, 13, 14, 15, 255, 255, 254, 3, 1];
        premultiply(&mut px);
        assert_eq!(px, [50, 128, 0, 128, 0, 0, 0, 0, 13, 14, 15, 255, 1, 0, 0, 1]);
        // cut to a rectangle
        let px: Vec<u8> = (0..16u8).flat_map(|i| [i, 0, 0, 255]).collect();
        let (c, size, at) = crop(&px, (4, 4), (-1, -2), (2, 1)).unwrap();
        assert_eq!((size, at), ((2, 1), (0, 0)));
        assert_eq!((c[0], c[4]), (9, 10));
        assert!(crop(&px, (4, 4), (5, 5), (2, 2)).is_none());
    }
}
