//! Frames as video encoders take them: BT.709 YCbCr in the video range (16..235 for luma), the
//! colour halved each way (4:2:0), as three planes (I420) or luma and interleaved colour (NV12).
//! Frames come premultiplied; a video has no transparency, so a frame is laid over black.

/// Luma and the two colour differences of one pixel, as 0..255 colours in, in the video range.
fn ycc(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let cb = (b - y) / 1.8556;
    let cr = (r - y) / 1.5748;
    (16.0 + 219.0 * y, 128.0 + 224.0 * cb, 128.0 + 224.0 * cr)
}

fn byte(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// The planes of `rgba` (`width` × `height`, both even): luma, then each colour difference's
/// quarter-size plane, or with `interleaved` the two of them side by side in one plane.
fn planes(rgba: &[u8], width: u32, height: u32, interleaved: bool) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0u8; w * h + 2 * cw * ch];
    let whole = w.checked_mul(h).and_then(|n| n.checked_mul(4)).is_some_and(|n| rgba.len() >= n);
    if !whole || w == 0 || h == 0 {
        planes_of_part(rgba, w, h, interleaved, &mut out);
        return out;
    }
    // each channel's share of luma, and a quarter of a sum of four as a part of 255, looked up
    // rather than divided for each pixel: the very values [`ycc`] works out
    let share = |weight: f32| -> [f32; 256] { std::array::from_fn(|c| weight * (c as f32 / 255.0)) };
    let (lr, lg, lb) = (share(0.2126), share(0.7152), share(0.0722));
    let quarter: Vec<f32> = (0..=1020u16).map(|s| f32::from(s) / 4.0 / 255.0).collect();
    let look = |table: &[f32], i: usize| table.get(i).copied().unwrap_or(0.0);
    let (luma, chroma) = out.split_at_mut(w * h);
    for (row, src) in luma.chunks_exact_mut(w).zip(rgba.chunks_exact(w * 4)) {
        for (v, &[r, g, b, _]) in row.iter_mut().zip(src.as_chunks::<4>().0) {
            let y = look(&lr, usize::from(r)) + look(&lg, usize::from(g)) + look(&lb, usize::from(b));
            *v = byte(16.0 + 219.0 * y);
        }
    }
    let (us, vs) = chroma.split_at_mut(cw * ch);
    let mut rows = rgba.chunks_exact(w * 4).take(h);
    for cy in 0..ch {
        let Some(top) = rows.next() else { break };
        // past the bottom the last row stands in for the one under it
        let bottom = rows.next().unwrap_or(top);
        let (top, bottom) = (top.as_chunks::<4>().0, bottom.as_chunks::<4>().0);
        for cx in 0..cw {
            let (x0, x1) = (cx * 2, (cx * 2 + 1).min(w - 1));
            let (mut r, mut g, mut b) = (0usize, 0usize, 0usize);
            for p in [top.get(x0), top.get(x1), bottom.get(x0), bottom.get(x1)] {
                let &[pr, pg, pb, _] = p.unwrap_or(&[0; 4]);
                r += usize::from(pr);
                g += usize::from(pg);
                b += usize::from(pb);
            }
            let (r, g, b) = (look(&quarter, r), look(&quarter, g), look(&quarter, b));
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let (u, v) = (128.0 + 224.0 * ((b - y) / 1.8556), 128.0 + 224.0 * ((r - y) / 1.5748));
            put_chroma(us, vs, cy * cw + cx, (byte(u), byte(v)), interleaved);
        }
    }
    out
}

/// The colour differences of quarter pixel `i` into their planes (`us`, then `vs`): each in its
/// own, or with `interleaved` both in turn through the two taken as one.
fn put_chroma(us: &mut [u8], vs: &mut [u8], i: usize, (u, v): (u8, u8), interleaved: bool) {
    let n = us.len();
    let mut set = |k: usize, value: u8| {
        let slot = if k < n { us.get_mut(k) } else { vs.get_mut(k - n) };
        if let Some(s) = slot {
            *s = value;
        }
    };
    if interleaved {
        set(i * 2, u);
        set(i * 2 + 1, v);
    } else {
        set(i, u);
        set(n + i, v);
    }
}

/// [`planes`] of a picture shorter than its size says (what is missing taken as black), into
/// `out`, a pixel at a time.
fn planes_of_part(rgba: &[u8], w: usize, h: usize, interleaved: bool, out: &mut [u8]) {
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let px = |x: usize, y: usize| -> (f32, f32, f32) {
        let i = (y.min(h.saturating_sub(1)) * w + x.min(w.saturating_sub(1))) * 4;
        match rgba.get(i..i + 3) {
            Some(&[r, g, b]) => (f32::from(r), f32::from(g), f32::from(b)),
            _ => (0.0, 0.0, 0.0),
        }
    };
    let (luma, chroma) = out.split_at_mut((w * h).min(out.len()));
    for (y, row) in luma.chunks_exact_mut(w.max(1)).enumerate().take(h) {
        for (x, v) in row.iter_mut().enumerate() {
            let (r, g, b) = px(x, y);
            *v = byte(ycc(r, g, b).0);
        }
    }
    let (us, vs) = chroma.split_at_mut((cw * ch).min(chroma.len()));
    for cy in 0..ch {
        for cx in 0..cw {
            let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = px(cx * 2 + dx, cy * 2 + dy);
                r += p.0;
                g += p.1;
                b += p.2;
            }
            let (_, u, v) = ycc(r / 4.0, g / 4.0, b / 4.0);
            put_chroma(us, vs, cy * cw + cx, (byte(u), byte(v)), interleaved);
        }
    }
}

/// `rgba` as I420: luma, then Cb's and Cr's quarter-size planes.
pub fn i420(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    planes(rgba, width, height, false)
}

/// `rgba` as NV12: luma, then Cb and Cr interleaved at quarter size.
pub fn nv12(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    planes(rgba, width, height, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The conversion as it was first written (a closure reading each pixel), to check the quicker
    /// one gives the very same bytes.
    fn first_planes(rgba: &[u8], width: u32, height: u32, interleaved: bool) -> Vec<u8> {
        let (w, h) = (width as usize, height as usize);
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let mut out = vec![0u8; w * h + 2 * cw * ch];
        let px = |x: usize, y: usize| -> (f32, f32, f32) {
            let i = (y.min(h.saturating_sub(1)) * w + x.min(w.saturating_sub(1))) * 4;
            match rgba.get(i..i + 3) {
                Some(&[r, g, b]) => (f32::from(r), f32::from(g), f32::from(b)),
                _ => (0.0, 0.0, 0.0),
            }
        };
        let (luma, chroma) = out.split_at_mut(w * h);
        for (y, row) in luma.chunks_exact_mut(w.max(1)).enumerate().take(h) {
            for (x, v) in row.iter_mut().enumerate() {
                let (r, g, b) = px(x, y);
                *v = byte(ycc(r, g, b).0);
            }
        }
        let (us, vs) = chroma.split_at_mut(cw * ch);
        for cy in 0..ch {
            for cx in 0..cw {
                let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = px(cx * 2 + dx, cy * 2 + dy);
                    r += p.0;
                    g += p.1;
                    b += p.2;
                }
                let (_, u, v) = ycc(r / 4.0, g / 4.0, b / 4.0);
                let i = cy * cw + cx;
                if interleaved {
                    // both differences, in turn, through the second and third quarters
                    let j = i * 2;
                    let (first, second) = (j, j + 1);
                    for (k, value) in [(first, u), (second, v)] {
                        let slot = if k < cw * ch { us.get_mut(k) } else { vs.get_mut(k - cw * ch) };
                        if let Some(s) = slot {
                            *s = byte(value);
                        }
                    }
                } else {
                    if let Some(s) = us.get_mut(i) {
                        *s = byte(u);
                    }
                    if let Some(s) = vs.get_mut(i) {
                        *s = byte(v);
                    }
                }
            }
        }
        out
    }

    #[test]
    fn the_quick_conversion_gives_the_bytes_the_first_one_gave() {
        let picture = |w: u32, h: u32| -> Vec<u8> {
            (0..w * h)
                .flat_map(|i| {
                    let a = (i.wrapping_mul(2_654_435_761) >> 24) as u8;
                    let c = |v: u32| ((v & 0xFF) * u32::from(a) / 255) as u8;
                    [c(i * 7), c(i * 13 + 5), c(i / 3), a]
                })
                .collect()
        };
        for (w, h) in [(2, 2), (4, 6), (64, 36), (97, 61), (1, 1), (3, 1), (1, 5), (130, 7)] {
            let px = picture(w, h);
            for interleaved in [false, true] {
                assert_eq!(planes(&px, w, h, interleaved), first_planes(&px, w, h, interleaved), "{w} x {h}");
                // a picture shorter than its size says: the rest black; longer: the rest left out
                let short = &px[..px.len() / 3];
                assert_eq!(planes(short, w, h, interleaved), first_planes(short, w, h, interleaved), "{w} x {h}");
                let long = [px.clone(), vec![255; (w * 8) as usize]].concat();
                assert_eq!(planes(&long, w, h, interleaved), first_planes(&long, w, h, interleaved), "{w} x {h}");
            }
        }
    }

    /// The quicker conversion's time on an export's frame (1920 × 1080), against the first one's.
    #[test]
    #[ignore]
    fn the_quick_conversion_takes_a_fraction_of_the_first_ones_time() {
        let (w, h) = (1920u32, 1080u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i * 7) as u8, (i * 13) as u8, (i / 7) as u8, 255]).collect();
        let time = |f: &dyn Fn() -> Vec<u8>| {
            let t = std::time::Instant::now();
            for _ in 0..5 {
                std::hint::black_box(f());
            }
            t.elapsed().as_secs_f64() * 1000.0 / 5.0
        };
        let quick = time(&|| nv12(&px, w, h));
        let old = time(&|| first_planes(&px, w, h, true));
        println!("NV12 of a 1920 × 1080 frame: {quick:.1} ms, the first conversion {old:.1} ms");
        assert!(quick * 2.0 < old, "{quick:.1} ms against {old:.1} ms");
    }

    #[test]
    fn colours_land_in_the_video_range() {
        assert_eq!(ycc(0.0, 0.0, 0.0), (16.0, 128.0, 128.0));
        let (y, u, v) = ycc(255.0, 255.0, 255.0);
        assert_eq!((byte(y), byte(u), byte(v)), (235, 128, 128));
        // pure red: BT.709's values
        let (y, u, v) = ycc(255.0, 0.0, 0.0);
        assert_eq!((byte(y), byte(u), byte(v)), (63, 102, 240));
    }

    #[test]
    fn planes_are_laid_out_as_each_layout_wants() {
        // 2 x 2: red, green over blue, white
        let px = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let a = i420(&px, 2, 2);
        let b = nv12(&px, 2, 2);
        assert_eq!(a.len(), 6);
        assert_eq!(&a[..4], &b[..4]);
        assert_eq!((a[4], a[5]), (b[4], b[5]));
        assert_eq!(a[3], 235);
        // a half-covered pixel counts as its colour over black
        let grey = i420(&[128, 128, 128, 128].repeat(4), 2, 2);
        assert_eq!(grey[0], byte(16.0 + 219.0 * 128.0 / 255.0));
    }
}
