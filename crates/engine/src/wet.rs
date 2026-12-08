//! The wet mix: a patch of colour a brush carries, over its stamp's own square.
//!
//! The stamps one pen sample lays go down together. First the patch is renewed at the last of them:
//! the picture under that stamp is taken up into what the patch held, as far as the stamp isn't wet
//! (a wet brush's pick-up laid over what it held, a smudge's mixed with it), and the result is
//! pulled toward the brush's own colour by the stamp's attack. A stroke's first stamps take the
//! picture up as it is. Then each stamp mixes the patch into the layer as far as its shape, its
//! opacity and the strength say, the patch going from the old one to the renewed one along the
//! stamps (slowly at first). All in linear light on premultiplied values, so transparency is
//! carried as well as colour and nothing is made out of nothing; on a layer whose transparency is
//! locked only the colours move.

use crate::brush::Dab;
use crate::colour::Rgba;
use crate::geom::IRect;
use crate::paint::Look;
use crate::raster::{Raster, TILE};

/// The most cells a patch has a side.
const MOST_CELLS: usize = 2049;

/// A patch over a stamp's own square (−1 … 1 each way, turned and stretched with the stamp):
/// premultiplied linear RGBA, `n` cells a side.
#[derive(Clone, Debug)]
struct Patch {
    n: usize,
    px: Vec<[f32; 4]>,
}

impl Patch {
    /// The colour at (`u`, `v`) of the stamp's square, between its cells; clear outside it.
    fn at(&self, u: f32, v: f32) -> [f32; 4] {
        if !(u.abs() <= 1.0 && v.abs() <= 1.0) || self.n == 0 {
            return [0.0; 4];
        }
        let n = self.n as f32;
        let fx = ((u + 1.0) / 2.0 * n - 0.5).clamp(0.0, n - 1.0);
        let fy = ((v + 1.0) / 2.0 * n - 0.5).clamp(0.0, n - 1.0);
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.n - 1), (y0 + 1).min(self.n - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let cell = |x: usize, y: usize| self.px.get(y * self.n + x).copied().unwrap_or([0.0; 4]);
        let top = mix(cell(x0, y0), cell(x1, y0), tx);
        let bottom = mix(cell(x0, y1), cell(x1, y1), tx);
        mix(top, bottom, ty)
    }
}

/// `a` going to `b` by `t`, part by part.
fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let mut out = a;
    for (o, b) in out.iter_mut().zip(b) {
        *o += (b - *o) * t;
    }
    out
}

/// `a` times `k`, part by part.
fn scaled(a: [f32; 4], k: f32) -> [f32; 4] {
    a.map(|v| v * k)
}

/// `a` plus `b`, part by part.
fn sum(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let mut out = a;
    for (o, b) in out.iter_mut().zip(b) {
        *o += b;
    }
    out
}

/// sRGB to linear light and back.
fn linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn gamma(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// A stored pixel (premultiplied sRGB bytes) as premultiplied linear light.
fn to_linear(p: [u8; 4]) -> [f32; 4] {
    let a = f32::from(p[3]) / 255.0;
    if a <= 0.0 {
        return [0.0; 4];
    }
    let c = |v: u8| linear((f32::from(v) / 255.0 / a).min(1.0)) * a;
    [c(p[0]), c(p[1]), c(p[2]), a]
}

/// Premultiplied linear light back to stored bytes.
fn to_bytes(p: [f32; 4]) -> [u8; 4] {
    let a = p[3].clamp(0.0, 1.0);
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    if a <= 0.0 {
        return [0; 4];
    }
    let c = |v: f32| byte(gamma((v / a).clamp(0.0, 1.0)) * a);
    [c(p[0]), c(p[1]), c(p[2]), byte(a)]
}

/// Where a canvas point (`dx`, `dy`) from `dab`'s middle falls in its own square (−1 … 1 each way).
fn local(dab: &Dab, (cos, sin): (f32, f32), dx: f32, dy: f32) -> (f32, f32) {
    let r = dab.radius.max(1e-4);
    let h = r * dab.aspect.clamp(1e-3, 1.0);
    ((dx * cos + dy * sin) / r, (-dx * sin + dy * cos) / h)
}

/// The patch a brush carries along a stroke, the brush's own colour it is pulled toward, and
/// whether it smears (a smudge: the pick-up mixed with what it held, not laid over it).
#[derive(Clone, Debug)]
pub(crate) struct WetMix {
    patch: Option<Patch>,
    reservoir: [f32; 4],
    smearing: bool,
}

impl WetMix {
    /// A wet brush's mix, pulled toward `colour` by its attack.
    pub(crate) fn brush(colour: Rgba) -> WetMix {
        let c = colour.clamped();
        WetMix { patch: None, reservoir: [linear(c.r), linear(c.g), linear(c.b), 1.0], smearing: false }
    }

    /// A smudge's mix: it smears and has no colour of its own.
    pub(crate) fn smudge() -> WetMix {
        WetMix { patch: None, reservoir: [0.0, 0.0, 0.0, 1.0], smearing: true }
    }

    /// The patch renewed at `dab` on `picture`: what is under the stamp taken into what it held.
    fn renew(&self, picture: &Raster, look: &Look, dab: &Dab) -> Patch {
        let reach = look.reach(dab.radius).max(0.5);
        let n = ((2.0 * reach).ceil() as usize + 1).clamp(1, MOST_CELLS);
        let (sin, cos) = dab.angle.sin_cos();
        let r = dab.radius.max(1e-4);
        let h = r * dab.aspect.clamp(1e-3, 1.0);
        let (w, ht) = (picture.width() as i64, picture.height() as i64);
        let wet = dab.wet.clamp(0.0, 1.0);
        let attack = dab.attack.clamp(0.0, 1.0);
        let mut px = Vec::with_capacity(n * n);
        for j in 0..n {
            let v = -1.0 + (2 * j + 1) as f32 / n as f32;
            for i in 0..n {
                let u = -1.0 + (2 * i + 1) as f32 / n as f32;
                let (x, y) = (dab.x + cos * u * r - sin * v * h, dab.y + sin * u * r + cos * v * h);
                let (xi, yi) = (x.floor() as i64, y.floor() as i64);
                let under = if xi >= 0 && yi >= 0 && xi < w && yi < ht {
                    to_linear(picture.pixel(xi as u32, yi as u32))
                } else {
                    [0.0; 4]
                };
                let taken = match &self.patch {
                    // the first: what is under it, as it is
                    None => under,
                    // a smudge mixes what it held with what is under it
                    Some(held) if self.smearing => mix(under, held.at(u, v), wet),
                    // a wet brush lays what it picks up over what it held
                    Some(held) => {
                        let picked = scaled(under, 1.0 - wet);
                        sum(picked, scaled(held.at(u, v), 1.0 - picked[3]))
                    }
                };
                px.push(mix(taken, self.reservoir, attack));
            }
        }
        Patch { n, px }
    }

    /// Lays the stamps one pen sample gave on `target` (the second brush's left out): renews the
    /// patch at the last of them, then mixes it into the picture under each at `strength` (0..1).
    /// Returns the pixels changed.
    pub(crate) fn lay(
        &mut self,
        target: &mut Raster,
        look: &Look,
        dabs: &[Dab],
        strength: f32,
        keep_alpha: bool,
    ) -> IRect {
        let dabs: Vec<&Dab> =
            dabs.iter().filter(|d| !d.second && d.x.is_finite() && d.y.is_finite() && d.radius.is_finite()).collect();
        let Some(last) = dabs.last() else { return IRect::EMPTY };
        let after = self.renew(target, look, last);
        let before = self.patch.take().unwrap_or_else(|| after.clone());
        let n = dabs.len() as f32;
        let mut changed = IRect::EMPTY;
        for (i, dab) in dabs.iter().enumerate() {
            let t = ((i + 1) as f32 / n).powi(3);
            changed = changed.union(lay_one(target, look, dab, (&before, &after, t), strength, keep_alpha));
        }
        self.patch = Some(after);
        changed
    }
}

/// Mixes the patch (`before` going to `after` by `t`) into `target` under `dab`.
fn lay_one(
    target: &mut Raster,
    look: &Look,
    dab: &Dab,
    (before, after, t): (&Patch, &Patch, f32),
    strength: f32,
    keep_alpha: bool,
) -> IRect {
    let k0 = strength.clamp(0.0, 1.0) * dab.flow.max(0.0);
    if k0 <= 0.0 {
        return IRect::EMPTY;
    }
    let reach = look.reach(dab.radius).max(0.5);
    let area = IRect::new(
        (dab.x - reach).floor() as i32,
        (dab.y - reach).floor() as i32,
        (dab.x + reach).ceil() as i32 + 1,
        (dab.y + reach).ceil() as i32 + 1,
    )
    .intersect(target.bounds());
    let (sin, cos) = dab.angle.sin_cos();
    let grain = look.stamp_grain().filter(|_| dab.grain_depth > 0.0);
    let cell = look.cell(dab);
    let colour_at = |u: f32, v: f32| mix(before.at(u, v), after.at(u, v), t);
    let mut changed = IRect::EMPTY;
    for (tx, ty) in target.tiles_in(area) {
        let (ox, oy) = ((tx * TILE) as i32, (ty * TILE) as i32);
        let part = area.intersect(IRect::new(ox, oy, ox + TILE as i32, oy + TILE as i32));
        // nothing to lay in an empty tile from a clear patch, and a locked transparency keeps a clear
        // tile clear
        if target.tile(tx, ty).is_none() {
            let carries = (part.y0..part.y1).any(|y| {
                (part.x0..part.x1).any(|x| {
                    let (u, v) = local(dab, (cos, sin), x as f32 + 0.5 - dab.x, y as f32 + 0.5 - dab.y);
                    colour_at(u, v)[3] > 0.0
                })
            });
            if !carries || keep_alpha {
                continue;
            }
        }
        let Some(tile) = target.tile_mut(tx, ty) else { continue };
        for y in part.y0..part.y1 {
            let py = y as f32 + 0.5;
            for x in part.x0..part.x1 {
                let px = x as f32 + 0.5;
                let (dx, dy) = (px - dab.x, py - dab.y);
                let mut c = look.coverage(dab, cell.as_deref(), cos, sin, dx, dy);
                if c <= 0.0 {
                    continue;
                }
                let (u, v) = local(dab, (cos, sin), dx, dy);
                c = dab.gradated(c, (u + 1.0) / 2.0);
                if let Some(g) = grain {
                    let (gx, gy) = look.stamp_grain_point(g, dab, (cos, sin), px, py);
                    c = crate::brush::blend::grain(look.grain_mode(), c, look.grain_at(g, gx, gy), dab.grain_depth);
                }
                c = dab.bled(c);
                let k = (c * k0).min(1.0);
                if k <= 0.0 {
                    continue;
                }
                let at = (((y - oy) as u32 * TILE + (x - ox) as u32) * 4) as usize;
                let Some(out) = tile.px.get_mut(at..at + 4).and_then(|p| <&mut [u8; 4]>::try_from(p).ok()) else {
                    continue;
                };
                let was = to_linear(*out);
                let colour = colour_at(u, v);
                let now = if keep_alpha {
                    // the paint over the picture made opaque, then its alpha laid back on
                    let a = was[3];
                    if a <= 0.0 {
                        continue;
                    }
                    let paint = scaled(colour, k);
                    let opaque = sum(paint, scaled(scaled(was, 1.0 / a), 1.0 - paint[3]));
                    let [r, g, b, _] = scaled(opaque, a);
                    [r, g, b, a]
                } else {
                    mix(was, colour, k)
                };
                *out = to_bytes(now);
            }
        }
        changed = changed.union(part);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::BrushSettings;

    fn dab(x: f32, wet: f32, attack: f32) -> Dab {
        Dab { wet, attack, ..Dab::round(x, 10.0, 5.0) }
    }

    /// Blue on the left (x < 20), clear beyond.
    fn picture() -> Raster {
        let mut r = Raster::new(80, 20);
        r.paste(0, 0, 20, 20, &[0, 0, 255, 255].repeat(400));
        r
    }

    #[test]
    fn a_smudge_mixes_its_pick_up_and_a_wet_brush_lays_it_over() {
        let look = Look::of(&BrushSettings::new_brush());
        // the patch taken up over the blue, then laid half wet over the clear
        let after = |mut mix: WetMix| {
            let mut layer = picture();
            mix.lay(&mut layer, &look, &[dab(10.0, 0.5, 0.0)], 1.0, false);
            mix.lay(&mut layer, &look, &[dab(50.0, 0.5, 0.0)], 1.0, false);
            layer.pixel(50, 10)
        };
        // a smudge keeps half of what it held: half see-through blue
        let smudged = after(WetMix::smudge());
        assert!(smudged[3].abs_diff(128) <= 1 && smudged[2].abs_diff(128) <= 1, "{smudged:?}");
        // a wet brush picks up nothing from the clear and keeps all it held
        assert_eq!(after(WetMix::brush(Rgba::BLACK)), [0, 0, 255, 255]);
    }

    #[test]
    fn the_attack_pulls_the_patch_toward_the_brushs_colour_in_linear_light() {
        let look = Look::of(&BrushSettings::new_brush());
        let mut layer = Raster::new(40, 20);
        let mut mix = WetMix::brush(Rgba::from_rgb_hex(0xFF0000));
        // the first stamp takes up the clear and pulls half way to red: red at half alpha
        mix.lay(&mut layer, &look, &[dab(10.0, 0.0, 0.5)], 1.0, false);
        let p = layer.pixel(10, 10);
        assert!(p[3].abs_diff(128) <= 1 && p[0].abs_diff(128) <= 1 && p[1] == 0, "{p:?}");
        // a whole attack: the brush's own colour
        let mut mix = WetMix::brush(Rgba::from_rgb_hex(0x00FF00));
        mix.lay(&mut layer, &look, &[dab(30.0, 0.0, 1.0)], 1.0, false);
        assert_eq!(layer.pixel(30, 10), [0, 255, 0, 255]);
    }

    #[test]
    fn a_pen_samples_stamps_go_from_the_old_patch_to_the_new() {
        let look = Look::of(&BrushSettings::new_brush());
        let mut layer = picture();
        let mut mix = WetMix::smudge();
        mix.lay(&mut layer, &look, &[dab(10.0, 1.0, 0.0)], 1.0, false);
        // a dry smudge renewed at the last of four stamps over the clear takes up the clear; the
        // stamps go from the blue it held to that: 1/64, 1/8, 27/64 and all of the way
        let stamps: Vec<Dab> = [30.0, 40.0, 50.0, 60.0].iter().map(|&x| dab(x, 0.0, 0.0)).collect();
        mix.lay(&mut layer, &look, &stamps, 1.0, false);
        let alphas: Vec<u8> = [30, 40, 50, 60].iter().map(|&x| layer.pixel(x, 10)[3]).collect();
        for (got, want) in alphas.iter().zip([251u8, 223, 147, 0]) {
            assert!(got.abs_diff(want) <= 1, "{alphas:?}");
        }
        // stamps of the second brush and stamps that aren't numbers are left out
        let mut l2 = picture();
        let odd = [Dab { second: true, ..dab(50.0, 1.0, 0.0) }, Dab::round(f32::NAN, 1.0, 3.0)];
        assert!(WetMix::smudge().lay(&mut l2, &look, &odd, 1.0, false).is_empty());
        assert_eq!(l2, picture());
    }

    #[test]
    fn colours_go_to_linear_light_and_back_unchanged() {
        for p in [[0, 0, 0, 0], [255, 255, 255, 255], [128, 64, 32, 255], [60, 30, 10, 128], [10, 200, 90, 200]] {
            let back = to_bytes(to_linear(p));
            for k in 0..4 {
                assert!(back[k].abs_diff(p[k]) <= 1, "{p:?} {back:?}");
            }
        }
    }
}
