//! What is selected, and how a selection holds edits in. A selection is a list of areas drawn
//! freehand, as rectangles or as ellipses (canvas pixels), each adding to what is selected or
//! taking from it, in the order drawn; it can be inverted and given a soft edge. It is made into a
//! mask (coverage 0..1 in a picture's alpha) wherever it is needed: over the canvas for the
//! hatching, in a layer's own pixels to lift, cut or hold an edit in.
//!
//! Making the mask: with no areas yet, or inverted, everything starts selected, else nothing; each
//! area in turn then selects what it covers when it adds (or, inverted, when it takes), else
//! unselects it, so later areas win where they overlap; last, a soft edge blurs the whole mask by
//! half its width. An edit made with a selection keeps, at each pixel, the mask's share of its
//! change and the rest of what was there.

use std::sync::Arc;

use crate::geom::{Affine, IRect, Vec2};
use crate::raster::{Raster, TILE, TILE_BYTES, Tile};
use crate::vector::scan::{self, FillRule};

/// The widest soft edge, canvas pixels.
pub const MAX_SOFT_EDGE: f32 = 200.0;

/// An area's outline.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A closed outline through these points (the last joined back to the first).
    Freehand(Vec<Vec2>),
    /// The rectangle between two corners, `[x0, y0, x1, y1]` (either way round).
    Rect([f32; 4]),
    /// The ellipse inside the rectangle between two corners.
    Ellipse([f32; 4]),
}

/// The most points an ellipse's outline takes, and the fewest.
const ELLIPSE_MOST: usize = 720;
const ELLIPSE_FEWEST: usize = 16;

impl Shape {
    /// The outline as points (canvas pixels), closed.
    pub fn outline(&self) -> Vec<Vec2> {
        match self {
            Shape::Freehand(points) => points.iter().copied().filter(|p| p.is_finite()).collect(),
            Shape::Rect(r) => {
                let [x0, y0, x1, y1] = sorted(*r);
                vec![Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)]
            }
            Shape::Ellipse(r) => ellipse_outline(*r),
        }
    }

    /// Whether it has no area to cover (a tap: a point, a line, a box without width).
    pub fn is_degenerate(&self) -> bool {
        match self {
            Shape::Freehand(points) => points.iter().filter(|p| p.is_finite()).count() < 3,
            Shape::Rect(r) | Shape::Ellipse(r) => {
                let [x0, y0, x1, y1] = sorted(*r);
                !(x1 - x0 > 0.0 && y1 - y0 > 0.0)
            }
        }
    }
}

/// `[x0, y0, x1, y1]` with each pair in order (not numbers: nothing).
fn sorted(r: [f32; 4]) -> [f32; 4] {
    if !r.iter().all(|v| v.is_finite()) {
        return [0.0; 4];
    }
    let [a, b, c, d] = r;
    [a.min(c), b.min(d), a.max(c), b.max(d)]
}

/// Points round the ellipse inside `r`, close enough that no chord strays a tenth of a pixel
/// from the curve.
pub fn ellipse_outline(r: [f32; 4]) -> Vec<Vec2> {
    let [x0, y0, x1, y1] = sorted(r);
    let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    if !(rx > 0.0 && ry > 0.0) {
        return Vec::new();
    }
    let centre = Vec2::new(x0 + rx, y0 + ry);
    // a chord of angle θ on radius R strays R·(1 − cos(θ/2)) from the arc
    let big = rx.max(ry);
    let step = 2.0 * (1.0 - 0.1 / big).clamp(-1.0, 1.0).acos();
    let n = if step > 0.0 { (std::f32::consts::TAU / step).ceil() as usize } else { ELLIPSE_MOST };
    let n = n.clamp(ELLIPSE_FEWEST, ELLIPSE_MOST);
    (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            Vec2::new(centre.x + rx * a.cos(), centre.y + ry * a.sin())
        })
        .collect()
}

/// An area of a selection: a shape that adds to what is selected, or takes from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub shape: Shape,
    pub additive: bool,
}

/// A selection: its areas in the order drawn, whether it is inverted, its soft edge (canvas
/// pixels, 0..[`MAX_SOFT_EDGE`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub areas: Vec<Area>,
    pub inverted: bool,
    pub soft_edge: f32,
}

impl Selection {
    /// A selection of one area that adds.
    pub fn of(shape: Shape) -> Selection {
        Selection { areas: vec![Area { shape, additive: true }], ..Selection::default() }
    }

    /// Whether canvas point `p` is selected, as a path's points are tested: the last area whose
    /// outline holds it decides (selected when it adds, unless the selection is inverted); in
    /// none, selected only when the selection is inverted. The soft edge plays no part.
    pub fn contains(&self, p: Vec2) -> bool {
        if !p.is_finite() {
            return false;
        }
        match self.areas.iter().rev().find(|a| shape_holds(&a.shape, p)) {
            Some(a) => a.additive != self.inverted,
            None => self.inverted,
        }
    }

    /// The mask in a picture of `width` × `height` pixels, where `map` takes canvas pixels to the
    /// picture's (the soft edge scaled with it).
    pub fn mask(&self, map: Affine, width: u32, height: u32) -> Raster {
        let mut m = Raster::new(width, height);
        if self.inverted || self.areas.is_empty() {
            fill_all(&mut m);
        }
        for a in &self.areas {
            lay(&mut m, &a.shape, map, a.additive != self.inverted);
        }
        let soft = if self.soft_edge.is_finite() { self.soft_edge.clamp(0.0, MAX_SOFT_EDGE) } else { 0.0 };
        if soft > 0.0 {
            soften(&mut m, soft * 0.5 * map.scale_factor());
        }
        m.drop_clear_tiles();
        m
    }
}

/// Whether `shape`'s outline holds point `p`: its box first, then winding round it (nonzero, as
/// the mask is filled); a shape with no area holds nothing.
fn shape_holds(shape: &Shape, p: Vec2) -> bool {
    if shape.is_degenerate() {
        return false;
    }
    let outline = shape.outline();
    let (mut lo, mut hi) = (Vec2::new(f32::INFINITY, f32::INFINITY), Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY));
    for q in &outline {
        lo = Vec2::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = Vec2::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    if p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y {
        return false;
    }
    let mut winding = 0i32;
    let n = outline.len();
    for (k, a) in outline.iter().enumerate() {
        let Some(b) = outline.get((k + 1) % n) else { continue };
        let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
        if a.y <= p.y {
            if b.y > p.y && side > 0.0 {
                winding += 1;
            }
        } else if b.y <= p.y && side < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

/// Selects everything in `m` (one shared full tile everywhere).
fn fill_all(m: &mut Raster) {
    let full =
        Arc::new(Tile { px: vec![255u8; TILE_BYTES].into_boxed_slice(), version: crate::raster::next_version() });
    let (cols, rows) = m.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            m.set_tile(tx, ty, Some(full.clone()));
        }
    }
}

/// Lays `shape` into mask `m` through `map`: selecting what it covers (`select`), else
/// unselecting it, smooth at its edge.
fn lay(m: &mut Raster, shape: &Shape, map: Affine, select: bool) {
    if shape.is_degenerate() {
        return;
    }
    let outline: Vec<Vec2> = shape.outline().into_iter().map(|p| map.apply(p)).collect();
    let cov = scan::coverage(&[outline], FillRule::NonZero, m.bounds());
    let r = cov.rect;
    if r.is_empty() {
        return;
    }
    for (tx, ty) in m.tiles_in(r) {
        // unselecting where nothing is selected changes nothing
        if !select && m.tile(tx, ty).is_none() {
            continue;
        }
        let (ox, oy) = ((tx * TILE) as i32, (ty * TILE) as i32);
        let part = r.intersect(IRect::new(ox, oy, ox + TILE as i32, oy + TILE as i32));
        let Some(tile) = m.tile_mut(tx, ty) else { continue };
        for y in part.y0..part.y1 {
            for x in part.x0..part.x1 {
                let c = cov.at(x, y).clamp(0.0, 1.0);
                if c <= 0.0 {
                    continue;
                }
                let at = (((y - oy) as u32 * TILE + (x - ox) as u32) * 4) as usize;
                if let Some(px) = tile.px.get_mut(at..at + 4) {
                    let was = f32::from(px.get(3).copied().unwrap_or(0)) / 255.0;
                    let v = if select { was + c * (1.0 - was) } else { was * (1.0 - c) };
                    px.fill((v * 255.0).round().clamp(0.0, 255.0) as u8);
                }
            }
        }
    }
}

/// Above this radius (pixels) the soft edge is worked out on a smaller picture and scaled back up.
const SOFT_DIRECT: f32 = 8.0;

/// Blurs mask `m` by `radius` pixels: across, then down, each pixel taking the ones up to `radius`
/// away on each side, weighted as a bell whose spread is the radius, itself counted once.
fn soften(m: &mut Raster, radius: f32) {
    if !(radius.is_finite() && radius > 0.0) {
        return;
    }
    let (w, h) = (m.width() as usize, m.height() as usize);
    // the coverage as a plane, shrunk by `k` for a wide edge
    let k = if radius > SOFT_DIRECT { (radius / SOFT_DIRECT).floor().max(1.0) as usize } else { 1 };
    let (sw, sh) = (w.div_ceil(k), h.div_ceil(k));
    let mut plane = vec![0.0f32; sw * sh];
    for (i, v) in plane.iter_mut().enumerate() {
        let (sx, sy) = (i % sw, i / sw);
        let (mut sum, mut n) = (0.0f32, 0u32);
        for y in sy * k..((sy + 1) * k).min(h) {
            for x in sx * k..((sx + 1) * k).min(w) {
                sum += f32::from(m.pixel(x as u32, y as u32)[3]);
                n += 1;
            }
        }
        *v = if n > 0 { sum / n as f32 / 255.0 } else { 0.0 };
    }
    let r = radius / k as f32;
    let reach = r.ceil() as usize;
    // the weights by distance, the middle's 1
    let mut weights = vec![1.0f32];
    weights.extend((1..=reach).map(|d| {
        let t = d as f32 / r;
        if t > 1.0 { 0.0 } else { (-t * t / 2.0).exp() / std::f32::consts::TAU.sqrt() }
    }));
    let total: f32 = weights.first().copied().unwrap_or(1.0) + 2.0 * weights.iter().skip(1).sum::<f32>();
    let at = |p: &[f32], x: isize, y: isize| -> f32 {
        let x = x.clamp(0, sw as isize - 1) as usize;
        let y = y.clamp(0, sh as isize - 1) as usize;
        p.get(y * sw + x).copied().unwrap_or(0.0)
    };
    let pass = |src: &[f32], across: bool| -> Vec<f32> {
        let mut out = vec![0.0f32; sw * sh];
        for (i, o) in out.iter_mut().enumerate() {
            let (x, y) = ((i % sw) as isize, (i / sw) as isize);
            let mut s = 0.0;
            for (d, wgt) in weights.iter().enumerate() {
                let d = d as isize;
                s += if d == 0 {
                    at(src, x, y) * wgt
                } else if across {
                    (at(src, x - d, y) + at(src, x + d, y)) * wgt
                } else {
                    (at(src, x, y - d) + at(src, x, y + d)) * wgt
                };
            }
            *o = s / total;
        }
        out
    };
    let blurred = pass(&pass(&plane, true), false);
    // back at full size, blended between the small picture's pixels
    let sample = |x: usize, y: usize| -> f32 {
        if k == 1 {
            return blurred.get(y * sw + x).copied().unwrap_or(0.0);
        }
        let fx = (x as f32 + 0.5) / k as f32 - 0.5;
        let fy = (y as f32 + 0.5) / k as f32 - 0.5;
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as isize, y0 as isize);
        let top = at(&blurred, x0, y0) * (1.0 - tx) + at(&blurred, x0 + 1, y0) * tx;
        let bottom = at(&blurred, x0, y0 + 1) * (1.0 - tx) + at(&blurred, x0 + 1, y0 + 1) * tx;
        top * (1.0 - ty) + bottom * ty
    };
    let mut out = Raster::new(m.width(), m.height());
    let (cols, rows) = out.grid();
    let mut block = vec![0u8; TILE_BYTES];
    for ty in 0..rows {
        for tx in 0..cols {
            let mut ink = false;
            for (i, px) in block.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = ((tx * TILE) as usize + i % TILE as usize, (ty * TILE) as usize + i / TILE as usize);
                let v = if x < w && y < h { (sample(x, y) * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
                *px = [v; 4];
                ink |= v > 0;
            }
            if ink && let Some(t) = out.tile_mut(tx, ty) {
                t.px.copy_from_slice(&block);
            }
        }
    }
    *m = out;
}

/// Holds an edit in by `mask` (a picture of the same size whose alpha is the coverage): inside
/// `rect`, each pixel of `after` keeps the mask's share of its change from `before`.
pub fn hold_in(after: &mut Raster, before: &Raster, mask: &Raster, rect: IRect) {
    if (after.width(), after.height()) != (before.width(), before.height())
        || (mask.width(), mask.height()) != (after.width(), after.height())
    {
        return;
    }
    for (tx, ty) in after.tiles_in(rect) {
        // nothing selected here: as it was
        let Some(m) = mask.tile(tx, ty) else {
            after.set_tile(tx, ty, before.tile(tx, ty));
            continue;
        };
        if m.px.as_chunks::<4>().0.iter().all(|p| p[3] == 255) {
            continue;
        }
        let was = before.tile(tx, ty);
        if after.tile(tx, ty).is_none() && was.is_none() {
            continue;
        }
        let Some(tile) = after.tile_mut(tx, ty) else { continue };
        let was = was.as_ref().map(|t| t.px.as_chunks::<4>().0);
        for (i, (p, k)) in tile.px.as_chunks_mut::<4>().0.iter_mut().zip(m.px.as_chunks::<4>().0).enumerate() {
            let k = i32::from(k[3]);
            let b = was.and_then(|w| w.get(i)).copied().unwrap_or([0; 4]);
            for (o, b) in p.iter_mut().zip(b) {
                // b + (o − b)·k, rounded
                let v = i32::from(b) * 255 + (i32::from(*o) - i32::from(b)) * k;
                *o = ((v + 127) / 255).clamp(0, 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(m: &Raster, x: u32, y: u32) -> u8 {
        m.pixel(x, y)[3]
    }

    #[test]
    fn a_point_is_held_by_the_last_area_round_it_and_inverting_flips_it() {
        let p = |x: f32, y: f32| Vec2::new(x, y);
        let mut s = Selection::of(Shape::Rect([0.0, 0.0, 10.0, 10.0]));
        assert!(s.contains(p(5.0, 5.0)) && !s.contains(p(15.0, 5.0)));
        // a later area taking away wins where they overlap
        s.areas.push(Area { shape: Shape::Ellipse([4.0, 4.0, 8.0, 8.0]), additive: false });
        assert!(!s.contains(p(6.0, 6.0)) && s.contains(p(1.0, 1.0)));
        // a lasso round a point (nonzero winding, either way round)
        s.areas.push(Area { shape: Shape::Freehand(vec![p(20.0, 0.0), p(30.0, 0.0), p(25.0, 10.0)]), additive: true });
        assert!(s.contains(p(25.0, 4.0)) && !s.contains(p(21.0, 9.0)));
        // inverted: what no area holds is selected, the rest the other way
        s.inverted = true;
        assert!(s.contains(p(50.0, 50.0)) && !s.contains(p(1.0, 1.0)) && s.contains(p(6.0, 6.0)));
        // a tap's area holds nothing; not a number: nothing
        let tap = Selection::of(Shape::Freehand(vec![p(3.0, 3.0)]));
        assert!(!tap.contains(p(3.0, 3.0)));
        assert!(!s.contains(p(f32::NAN, 0.0)));
    }

    fn area(shape: Shape, additive: bool) -> Area {
        Area { shape, additive }
    }

    #[test]
    fn an_ellipse_outline_stays_on_its_curve_and_inside_its_box() {
        let pts = ellipse_outline([10.0, 20.0, 110.0, 70.0]);
        assert!(pts.len() >= ELLIPSE_FEWEST && pts.len() <= ELLIPSE_MOST);
        for p in &pts {
            let (u, v) = ((p.x - 60.0) / 50.0, (p.y - 45.0) / 25.0);
            assert!((u * u + v * v - 1.0).abs() < 1e-3);
        }
        assert!(ellipse_outline([5.0, 5.0, 5.0, 40.0]).is_empty());
        // corners given either way round make the same box
        assert_eq!(Shape::Rect([40.0, 30.0, 10.0, 0.0]).outline()[0], Vec2::new(10.0, 0.0));
        assert!(Shape::Freehand(vec![Vec2::new(1.0, 1.0)]).is_degenerate());
        assert!(Shape::Rect([3.0, 3.0, 3.0, 9.0]).is_degenerate());
    }

    #[test]
    fn areas_add_and_take_away_in_order_with_smooth_edges() {
        let mut s = Selection::of(Shape::Rect([10.0, 10.0, 60.0, 60.0]));
        let m = s.mask(Affine::IDENTITY, 100, 100);
        assert_eq!((alpha(&m, 10, 10), alpha(&m, 59, 59), alpha(&m, 9, 30), alpha(&m, 60, 30)), (255, 255, 0, 0));
        // half a pixel covered at a half-pixel edge
        let h = Selection::of(Shape::Rect([2.5, 2.0, 10.0, 10.0])).mask(Affine::IDENTITY, 20, 20);
        assert_eq!(alpha(&h, 2, 5), 128);
        // an ellipse taken from the middle, then a smaller square added back inside it
        s.areas.push(area(Shape::Ellipse([25.0, 25.0, 45.0, 45.0]), false));
        s.areas.push(area(Shape::Rect([33.0, 33.0, 37.0, 37.0]), true));
        let m = s.mask(Affine::IDENTITY, 100, 100);
        assert_eq!((alpha(&m, 28, 35), alpha(&m, 35, 35), alpha(&m, 15, 15)), (0, 255, 255));
        // twice the size through the map
        let m = s.mask(Affine::scale(2.0), 200, 200);
        assert_eq!((alpha(&m, 56, 70), alpha(&m, 70, 70), alpha(&m, 30, 30), alpha(&m, 130, 130)), (0, 255, 255, 0));
    }

    #[test]
    fn no_areas_select_everything_and_a_shape_that_covers_nothing_selects_nothing() {
        let all = Selection::default().mask(Affine::IDENTITY, 100, 70);
        assert_eq!((alpha(&all, 0, 0), alpha(&all, 99, 69)), (255, 255));
        // a tap: a one-point outline
        let tap = Selection::of(Shape::Freehand(vec![Vec2::new(40.0, 40.0)])).mask(Affine::IDENTITY, 100, 70);
        assert!(tap.is_clear());
    }

    #[test]
    fn inverting_swaps_what_is_selected_and_what_each_area_does() {
        let mut s = Selection::of(Shape::Rect([10.0, 10.0, 30.0, 30.0]));
        s.inverted = true;
        let m = s.mask(Affine::IDENTITY, 64, 64);
        assert_eq!((alpha(&m, 20, 20), alpha(&m, 50, 50)), (0, 255));
        // an area added to an inverted selection unselects
        s.areas.push(area(Shape::Rect([40.0, 40.0, 60.0, 60.0]), true));
        let m = s.mask(Affine::IDENTITY, 64, 64);
        assert_eq!((alpha(&m, 50, 50), alpha(&m, 35, 35)), (0, 255));
    }

    #[test]
    fn a_soft_edge_fades_across_its_width_and_keeps_the_middle() {
        let mut s = Selection::of(Shape::Rect([0.0, 0.0, 100.0, 200.0]));
        s.soft_edge = 40.0;
        let m = s.mask(Affine::IDENTITY, 200, 200);
        // half the edge's width each side of the line: from full well inside to none well outside
        assert_eq!(alpha(&m, 50, 100), 255);
        assert!(alpha(&m, 85, 100) > 200);
        let at_line = f32::from(alpha(&m, 99, 100)) / 255.0;
        assert!((0.45..0.6).contains(&at_line), "{at_line}");
        assert!(alpha(&m, 115, 100) < 60 && alpha(&m, 115, 100) > 0);
        assert_eq!(alpha(&m, 125, 100), 0);
        // never rising across the edge
        let row: Vec<u8> = (80..125).map(|x| alpha(&m, x, 100)).collect();
        assert!(row.windows(2).all(|p| p[0] >= p[1]));
        // a wide edge (worked out smaller) lands near the same
        s.soft_edge = 120.0;
        let m = s.mask(Affine::IDENTITY, 200, 200);
        let at_line = f32::from(alpha(&m, 99, 100)) / 255.0;
        assert!((0.4..0.65).contains(&at_line), "{at_line}");
        assert_eq!(alpha(&m, 199, 100), 0);
    }

    #[test]
    fn an_edit_held_in_keeps_the_mask_s_share_of_its_change() {
        let mut before = Raster::new(80, 10);
        before.paste(0, 0, 80, 10, &[0, 0, 255, 255].repeat(800));
        let mut after = before.clone();
        after.paste(0, 0, 80, 10, &[255, 0, 0, 255].repeat(800));
        let mut mask = Raster::new(80, 10);
        mask.paste(0, 0, 20, 10, &[255; 4].repeat(200));
        mask.paste(20, 0, 10, 10, &[128; 4].repeat(100));
        let all = after.bounds();
        hold_in(&mut after, &before, &mask, all);
        assert_eq!(after.pixel(5, 5), [255, 0, 0, 255]);
        assert_eq!(after.pixel(25, 5), [128, 0, 127, 255]);
        // where the mask is clear, or has no tile at all: as before
        assert_eq!(after.pixel(40, 5), [0, 0, 255, 255]);
        assert_eq!(after.pixel(70, 5), [0, 0, 255, 255]);
    }
}
