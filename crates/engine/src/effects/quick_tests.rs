//! The quicker passes against the plain ones they stand for ([`super::plain`]): the same pictures to
//! the bit, on pictures of many sizes and kinds; and how quick they are.

use super::StrokeAlign;
use super::plain;
use super::render::{self, CLEAR, Img, passes};
use crate::colour::Rgba;
use crate::geom::Vec2;
use crate::raster::Raster;

/// A run of numbers from `seed`, the same each time.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// 0..n.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// A `w` × `h` picture of mixed kinds of pixel, premultiplied: clear stretches (whole rows and
/// runs), opaque and part-covered pixels, as an 8-bit picture holds them or (`smooth`) any value.
fn mixed(w: usize, h: usize, seed: u64, smooth: bool) -> Img {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let clear_rows: Vec<bool> = (0..h).map(|_| dice.below(5) == 0).collect();
    let mut img = Img::new(w, h);
    for (y, row) in img.px.chunks_mut(w.max(1)).enumerate() {
        if clear_rows.get(y) == Some(&true) {
            continue;
        }
        let mut run_clear = false;
        for p in row.iter_mut() {
            if dice.below(9) == 0 {
                run_clear = !run_clear;
            }
            if run_clear {
                continue;
            }
            let a = match dice.below(4) {
                0 => 1.0,
                1 => 0.0,
                _ => dice.below(256) as f32 / 255.0,
            };
            let c = |d: &mut Dice| {
                if smooth {
                    a * (d.below(1 << 20) as f32 / (1 << 20) as f32)
                } else {
                    (d.below(256) as f32 / 255.0).min(a)
                }
            };
            *p = [c(&mut dice), c(&mut dice), c(&mut dice), a];
        }
    }
    img
}

/// Whether two pictures are the same to the bit.
fn same(a: &Img, b: &Img) -> bool {
    (a.w, a.h) == (b.w, b.h) && a.px.iter().zip(&b.px).all(|(p, q)| p.map(f32::to_bits) == q.map(f32::to_bits))
}

/// The sizes the passes are tried on: one pixel, single rows and columns, sizes smaller than a
/// blur's reach, and pictures large enough to be shared among threads.
const SIZES: [(usize, usize); 9] =
    [(1, 1), (1, 9), (11, 1), (5, 3), (17, 9), (40, 33), (67, 130), (130, 70), (300, 211)];

#[test]
fn the_blur_makes_the_plain_blurs_pictures_to_the_bit() {
    for (k, &(w, h)) in SIZES.iter().enumerate() {
        for smooth in [false, true] {
            let src = mixed(w, h, k as u64 + 1, smooth);
            for sigma in [0.2, 1.0, 2.7, 5.4, 10.8, 27.0] {
                let mut quick = src.clone();
                render::gaussian_blur(&mut quick, sigma);
                let mut slow = src.clone();
                plain::gaussian_blur(&mut slow, sigma);
                assert!(same(&quick, &slow), "{w} × {h}, σ {sigma}, smooth {smooth}");
            }
        }
    }
    // all clear: stays clear; a lone dot in a clear picture spreads as before
    let mut clear = Img::new(90, 70);
    render::gaussian_blur(&mut clear, 5.4);
    assert!(clear.px.iter().all(|p| *p == CLEAR));
    let mut dot = Img::new(150, 120);
    dot.px[60 * 150 + 75] = [0.5, 0.25, 0.0, 1.0];
    let mut slow = dot.clone();
    render::gaussian_blur(&mut dot, 10.8);
    plain::gaussian_blur(&mut slow, 10.8);
    assert!(same(&dot, &slow));
}

#[test]
fn the_stroke_makes_the_plain_strokes_pictures_to_the_bit() {
    let red = Rgba::new(1.0, 0.0, 0.0, 0.8);
    for (k, &(w, h)) in SIZES.iter().enumerate().skip(3) {
        let src = mixed(w, h, 40 + k as u64, false);
        for width in [0.5, 1.0, 2.5, 5.0, 12.3, 44.9, 45.0, 60.0] {
            for align in [StrokeAlign::Inside, StrokeAlign::Center, StrokeAlign::Outside] {
                for aa in [true, false] {
                    let mut quick = src.clone();
                    super::stroke::stroke(&mut quick, width, align, red, aa);
                    let mut slow = src.clone();
                    plain::stroke(&mut slow, width, align, red, aa);
                    assert!(same(&quick, &slow), "{w} × {h}, width {width}, {align:?}, anti-aliased {aa}");
                }
            }
        }
    }
}

#[test]
fn resizing_makes_the_plain_resizings_pictures_to_the_bit() {
    for (k, &(w, h)) in SIZES.iter().enumerate() {
        let src = mixed(w, h, 70 + k as u64, true);
        for (nw, nh) in [(1, 1), (w / 2, h / 3), (w * 2 + 1, h + 7), ((w * 7) / 10, (h * 13) / 10), (w, h + 1)] {
            assert!(same(&src.resized(nw, nh), &plain::resized(&src, nw, nh)), "{w} × {h} to {nw} × {nh}");
        }
    }
}

#[test]
fn placing_makes_the_plain_placings_pictures_to_the_bit() {
    let src = mixed(130, 70, 90, true);
    for (origin, scale) in [
        (Vec2::new(0.0, 0.0), 1.0),
        (Vec2::new(-12.0, 7.0), 1.0),
        (Vec2::new(3.25, -2.5), 1.0),
        (Vec2::new(10.0, 5.0), 0.5),
        (Vec2::new(-4.3, 2.7), 0.37),
        (Vec2::new(6.0, 1.5), 2.0),
        (Vec2::new(-3.1, 0.4), 3.3),
    ] {
        for (w, h) in [(200, 160), (90, 40)] {
            let quick = render::place_img(src.clone(), origin, scale, w, h);
            let slow = plain::place(&src, origin, scale, w, h);
            assert_eq!(quick, slow, "at {origin:?} × {scale} on {w} × {h}");
        }
    }
}

#[test]
fn the_shadow_pixelate_and_sharpness_make_the_plain_ones_pictures_to_the_bit() {
    for (k, &(w, h)) in SIZES.iter().enumerate() {
        let src = mixed(w, h, 110 + k as u64, false);
        for (grow, r, o) in [
            ((0, 0, 0, 0), 0.0, Vec2::ZERO),
            ((0, 0, 30, 30), 20.0, Vec2::new(20.0, 20.0)),
            ((12, 3, 0, 9), 5.5, Vec2::new(-7.25, 3.5)),
        ] {
            let quick = passes::drop_shadow(&src, grow, r, o, [0.2, 0.4, 0.6], 0.6);
            let slow = plain::drop_shadow(&src, grow, r, o, [0.2, 0.4, 0.6], 0.6);
            assert!(same(&quick, &slow), "shadow on {w} × {h}, {grow:?} {r} {o:?}");
        }
        for (cell, pivot) in
            [(1.0, Vec2::new(0.5, 0.5)), (3.0, Vec2::ZERO), (7.5, Vec2::new(1.0, 0.3)), (40.0, Vec2::new(0.5, 0.5))]
        {
            let (mut quick, mut slow) = (src.clone(), src.clone());
            passes::pixelate(&mut quick, cell, pivot);
            plain::pixelate(&mut slow, cell, pivot);
            assert!(same(&quick, &slow), "pixelate on {w} × {h}, {cell} {pivot:?}");
        }
        for amount in [0.2, 1.0] {
            let (mut quick, mut slow) = (src.clone(), src.clone());
            passes::sharpen(&mut quick, amount);
            plain::sharpen(&mut slow, amount);
            assert!(same(&quick, &slow), "sharpness on {w} × {h}, {amount}");
        }
    }
}

#[test]
fn a_layer_read_into_the_chain_and_padded_is_as_it_was() {
    let mut layer = Raster::new(150, 90);
    let src = mixed(150, 90, 7, false);
    let bytes: Vec<u8> = src.px.iter().flat_map(|p| p.map(|v| (v * 255.0).round() as u8)).collect();
    layer.paste(0, 0, 150, 90, &bytes);
    let read = Img::from_bytes(150, 90, &layer.read_rect(layer.bounds()));
    let plain_read: Vec<[f32; 4]> = bytes.as_chunks::<4>().0.iter().map(|p| p.map(|v| f32::from(v) / 255.0)).collect();
    assert!(same(&read, &Img { w: 150, h: 90, px: plain_read }));
    let padded = read.padded((3, 0, 5, 2));
    assert_eq!((padded.w, padded.h), (158, 92));
    for y in 0..92 {
        for x in 0..158 {
            let want = if (3..153).contains(&x) && y < 90 { read.px[y * 150 + x - 3] } else { CLEAR };
            assert_eq!(padded.px[y * 158 + x], want, "{x}, {y}");
        }
    }
}

/// The best of `n` runs of `f`, in milliseconds.
fn best_of(n: usize, f: &mut dyn FnMut()) -> f64 {
    (0..n)
        .map(|_| {
            let start = std::time::Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .fold(f64::INFINITY, f64::min)
}

/// How long each heavy effect takes over a whole layer of discs, the effect chain and all: in a
/// release build over 2048² against bounds for the PC (the first passes, measured on the same PC
/// at idle priority, beside them: a blur of radius 40 took 1389 ms, the default drop shadow 844
/// ms, a stroke 20 wide 1710 ms, a stroke 60 wide 344 ms, the chain alone 114 ms); in a debug
/// build over 512² against bounds as loose as such a build needs.
#[test]
fn the_heavy_effects_keep_within_their_times() {
    use super::EffectKind;
    let release = !cfg!(debug_assertions);
    let side = if release { 2048 } else { 512 };
    let layer = super::perf::discs(side);
    let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
    // (what, effects, bound in release, bound in debug), ms
    let cases: [(&str, EffectKind, f64, f64); 5] = [
        ("a blur of radius 40", EffectKind::GaussianBlur { radius: 40.0, clip_to_bounds: false }, 300.0, 600.0),
        ("the default drop shadow", EffectKind::new(super::DROP_SHADOW), 250.0, 400.0),
        (
            "a stroke 20 wide",
            EffectKind::Stroke { width: 20.0, align: StrokeAlign::Outside, colour: red, anti_alias: true },
            200.0,
            200.0,
        ),
        (
            "a stroke 60 wide",
            EffectKind::Stroke { width: 60.0, align: StrokeAlign::Outside, colour: red, anti_alias: true },
            250.0,
            250.0,
        ),
        ("the chain alone", EffectKind::Pixelate { cell_size: 1, pivot: Vec2::new(0.5, 0.5) }, 80.0, 100.0),
    ];
    for (what, kind, in_release, in_debug) in cases {
        let effects = [kind];
        let took = best_of(3, &mut || {
            std::hint::black_box(render::apply(&layer, &effects, 2048, [1.0, 0.0, 0.0, 1.0]));
        });
        let bound = if release { in_release } else { in_debug };
        println!("{what} over {side}²: {took:.1} ms (bound {bound} ms)");
        assert!(took < bound, "{what} over {side}²: {took:.1} ms");
    }
}

/// The blur's passes over a 2128² picture (a 2048² layer grown for a blur of radius 40) at σ 10.8:
/// four of them (the effect's blur runs the Gaussian twice) in a release build on the PC.
#[test]
fn the_blurs_passes_keep_within_their_time() {
    let release = !cfg!(debug_assertions);
    let side = if release { 2048 } else { 256 };
    let img =
        Img::from_raster(&super::perf::discs(side), crate::geom::IRect::from_size(side, side)).padded((40, 40, 40, 40));
    let took = best_of(3, &mut || {
        let mut work = img.clone();
        render::effect_blur(&mut work, 40.0);
        std::hint::black_box(&work);
    });
    let bound = if release { 200.0 } else { 300.0 };
    println!("the effect's blur of radius 40 over {}²: {took:.1} ms (bound {bound} ms)", img.w);
    assert!(took < bound, "{took:.1} ms");
}
