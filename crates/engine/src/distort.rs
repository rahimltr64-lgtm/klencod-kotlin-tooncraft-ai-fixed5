//! Pictures drawn through maps that aren't affine: a perspective (a box's four corners moved
//! anywhere) and a warp (a grid of points over the box, each moved), drawn by cutting the box
//! into a fine mesh of triangles and filling each where the map takes its corners.

use crate::geom::{IRect, Vec2};
use crate::raster::Raster;
use crate::transform::sample;

/// The map taking the unit square's corners (0, 0), (1, 0), (1, 1), (0, 1) to `quad`'s, as a
/// 3 × 3 matrix row by row (`x = (h0·u + h1·v + h2) / w`, `y = (h3·u + h4·v + h5) / w`,
/// `w = h6·u + h7·v + h8`); none when three corners lie on a line.
pub fn square_to_quad(quad: [Vec2; 4]) -> Option<[f64; 9]> {
    let [p0, p1, p2, p3] = quad.map(|p| (f64::from(p.x), f64::from(p.y)));
    let (sx, sy) = (p0.0 - p1.0 + p2.0 - p3.0, p0.1 - p1.1 + p2.1 - p3.1);
    let (dx1, dy1) = (p1.0 - p2.0, p1.1 - p2.1);
    let (dx2, dy2) = (p3.0 - p2.0, p3.1 - p2.1);
    let den = dx1 * dy2 - dx2 * dy1;
    let (g, h) = if sx.abs() < 1e-12 && sy.abs() < 1e-12 {
        // a parallelogram: affine
        (0.0, 0.0)
    } else {
        if den.abs() < 1e-12 {
            return None;
        }
        ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den)
    };
    let m = [
        p1.0 - p0.0 + g * p1.0,
        p3.0 - p0.0 + h * p3.0,
        p0.0,
        p1.1 - p0.1 + g * p1.1,
        p3.1 - p0.1 + h * p3.1,
        p0.1,
        g,
        h,
        1.0,
    ];
    let det =
        m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]);
    (det.abs() > 1e-12 && m.iter().all(|v| v.is_finite())).then_some(m)
}

/// Where the matrix `m` of [`square_to_quad`] takes `(u, v)`.
pub fn apply_quad(m: &[f64; 9], u: f64, v: f64) -> Vec2 {
    let w = m[6] * u + m[7] * v + m[8];
    let w = if w.abs() < 1e-12 { 1e-12f64.copysign(w) } else { w };
    Vec2::new(((m[0] * u + m[1] * v + m[2]) / w) as f32, ((m[3] * u + m[4] * v + m[5]) / w) as f32)
}

/// The inverse of a 3 × 3 matrix given row by row, none when it is singular.
fn invert3(m: &[f64; 9]) -> Option<[f64; 9]> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let (ca, cb, cc) = (e * i - f * h, -(d * i - f * g), d * h - e * g);
    let det = a * ca + b * cb + c * cc;
    if !det.is_finite() || det.abs() < 1e-18 {
        return None;
    }
    let k = 1.0 / det;
    Some([
        ca * k,
        -(b * i - c * h) * k,
        (b * f - c * e) * k,
        cb * k,
        (a * i - c * g) * k,
        -(a * f - c * d) * k,
        cc * k,
        -(a * h - b * g) * k,
        (a * e - b * d) * k,
    ])
}

/// A perspective over a box: each of its corners moved by an offset in fractions of the box (top
/// left, top right, bottom left, bottom right, as a project keeps them), the picture mapped so that
/// straight lines stay straight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Perspective {
    pub offsets: [Vec2; 4],
}

/// How far each turn round a perspective's corners must go clockwise for it to be taken.
pub const VALID_TURN: f32 = 0.01;

/// The box's corners in fractions of it, in the order a perspective's offsets go.
pub const CORNERS: [Vec2; 4] = [Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0)];

impl Perspective {
    pub fn is_flat(&self) -> bool {
        self.offsets.iter().all(|o| *o == Vec2::ZERO)
    }

    /// Where corner `k` (in the offsets' order) goes, in fractions of the box.
    pub fn corner(&self, k: usize) -> Vec2 {
        let base = CORNERS.get(k).copied().unwrap_or(Vec2::ZERO);
        base + self.offsets.get(k).copied().unwrap_or(Vec2::ZERO)
    }

    fn matrix(&self) -> Option<[f64; 9]> {
        square_to_quad([self.corner(0), self.corner(1), self.corner(3), self.corner(2)])
    }

    /// Whether its corners make a quad it can map the box onto: going round them (top left, top
    /// right, bottom right, bottom left) every turn is clockwise on the screen by more than a
    /// hundredth (twice the area of each corner's triangle, in fractions of the box squared).
    pub fn is_valid(&self) -> bool {
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| self.corner(k));
        let turns = [(a, b, d), (b, d, c), (d, c, a), (c, a, b)];
        turns.iter().all(|&(p, q, r)| (q - p).cross(r - p) > VALID_TURN)
    }

    /// Where the box's point `p` (fractions of it) goes, in fractions of the box.
    pub fn at(&self, p: Vec2) -> Vec2 {
        if self.is_flat() {
            return p;
        }
        match self.matrix() {
            Some(m) => apply_quad(&m, f64::from(p.x), f64::from(p.y)),
            None => p,
        }
    }

    /// The box's point that goes to `q` (fractions of the box), none when the corners fold the
    /// box flat.
    pub fn back(&self, q: Vec2) -> Option<Vec2> {
        if self.is_flat() {
            return Some(q);
        }
        let m = invert3(&self.matrix()?)?;
        let p = apply_quad(&m, f64::from(q.x), f64::from(q.y));
        p.is_finite().then_some(p)
    }
}

/// The warp grid's points across (and down).
pub const WARP_SIDE: usize = 4;
/// Where a point dragged to the front of a warp sits, and how much the others in front of it
/// move back each time one more comes to the front.
pub const WARP_FRONT: f32 = -0.2;
pub const WARP_SQUEEZE: f32 = 0.9;

/// A warp over a box: a 4 × 4 grid of points at its thirds (across, then down), each moved by an
/// offset in fractions of the box; the picture follows the smooth surface they pull it into (a
/// cubic Bézier patch: the corner points lie on it, the others only pull). Each point's depth
/// decides which part shows where the picture folds over itself (the smaller in front).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    pub offsets: [Vec2; 16],
    pub depths: [f32; 16],
    /// The depth was set by hand (not by dragging the point to the front).
    pub custom: [bool; 16],
}

impl Default for Warp {
    fn default() -> Warp {
        Warp { offsets: [Vec2::ZERO; 16], depths: [0.0; 16], custom: [false; 16] }
    }
}

/// The cubic Bernstein weights at `t`.
fn bernstein(t: f32) -> [f32; 4] {
    let s = 1.0 - t;
    [s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t]
}

/// The weight of warp point `k` at the box's point `(u, v)`.
fn weight(k: usize, bu: &[f32; 4], bv: &[f32; 4]) -> f32 {
    bu.get(k % WARP_SIDE).copied().unwrap_or(0.0) * bv.get(k / WARP_SIDE).copied().unwrap_or(0.0)
}

impl Warp {
    pub fn is_flat(&self) -> bool {
        self.offsets.iter().all(|o| *o == Vec2::ZERO)
    }

    /// Where point `k` (across, then down) is, in fractions of the box.
    pub fn point(&self, k: usize) -> Vec2 {
        let (i, j) = (k % WARP_SIDE, k / WARP_SIDE);
        Vec2::new(i as f32 / 3.0, j as f32 / 3.0) + self.offsets.get(k).copied().unwrap_or(Vec2::ZERO)
    }

    /// Where the box's point `p` (fractions of it) goes, in fractions of the box.
    pub fn at(&self, p: Vec2) -> Vec2 {
        if self.is_flat() {
            return p;
        }
        let (bu, bv) = (bernstein(p.x), bernstein(p.y));
        let mut out = p;
        for (k, o) in self.offsets.iter().enumerate() {
            out = out + *o * weight(k, &bu, &bv);
        }
        out
    }

    /// How far back the box's point `p` lies (0.5 where every point has no depth).
    pub fn depth(&self, p: Vec2) -> f32 {
        let (bu, bv) = (bernstein(p.x), bernstein(p.y));
        0.5 + self.depths.iter().enumerate().map(|(k, d)| weight(k, &bu, &bv) * d).sum::<f32>()
    }

    /// Whether every point lies at the same depth.
    pub fn level(&self) -> bool {
        self.depths.iter().all(|d| *d == 0.0)
    }

    /// Point `k` is being dragged: unless its depth was set by hand, it comes to the front (the
    /// points already there moving back a little).
    pub fn bring_to_front(&mut self, k: usize) {
        if self.custom.get(k).copied().unwrap_or(true) {
            return;
        }
        if self.depths.iter().enumerate().any(|(i, d)| i != k && *d == WARP_FRONT) {
            for d in &mut self.depths {
                *d *= WARP_SQUEEZE;
            }
        }
        if let Some(d) = self.depths.get_mut(k) {
            *d = WARP_FRONT;
        }
    }

    /// Point `k`'s depth set by hand to `z` (the points already there moving back a little first).
    pub fn set_depth(&mut self, k: usize, z: f32) {
        if self.depths.iter().enumerate().any(|(i, d)| i != k && *d == z) {
            for d in &mut self.depths {
                *d *= WARP_SQUEEZE;
            }
        }
        if let (Some(d), Some(c)) = (self.depths.get_mut(k), self.custom.get_mut(k)) {
            (*d, *c) = (z, true);
        }
    }

    /// The box's point (fractions of it, before the warp) that shows at `q` (fractions of the box,
    /// where the warp puts things): found on the warp's drawing grid, the one in front where the
    /// picture folds over itself; none off the picture.
    pub fn hit(&self, q: Vec2) -> Option<Vec2> {
        let n = WARP_GRID;
        let uv = |i: u32, j: u32| Vec2::new(i as f32 / n as f32, j as f32 / n as f32);
        let mut best: Option<(f32, Vec2)> = None;
        for j in 0..n {
            for i in 0..n {
                let c = [uv(i, j), uv(i + 1, j), uv(i + 1, j + 1), uv(i, j + 1)];
                let [c0, c1, c2, c3] = c.map(|p| (p, self.at(p)));
                for [(ua, pa), (ub, pb), (ud, pd)] in [[c0, c1, c2], [c0, c2, c3]] {
                    let area = (pb - pa).cross(pd - pa);
                    if !area.is_finite() || area.abs() < 1e-12 {
                        continue;
                    }
                    let wb = (q - pa).cross(pd - pa) / area;
                    let wd = (pb - pa).cross(q - pa) / area;
                    let wa = 1.0 - wb - wd;
                    if wa < -1e-6 || wb < -1e-6 || wd < -1e-6 {
                        continue;
                    }
                    let p = ua * wa + ub * wb + ud * wd;
                    let z = self.depth(p);
                    if best.is_none_or(|(bz, _)| z < bz) {
                        best = Some((z, p));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }
}

/// The cells of the grid a warp is drawn through (and hit on), across and down.
pub const WARP_GRID: u32 = 20;

/// How much each warp point follows a drag of the picture that started at the box's point `start`
/// (fractions of it, before the warp), across then down: the inner four always, by
/// `6 · (1 − r)⁴`; a side's two middle points only when the drag starts in that side's outer third,
/// by `4 · (1 − r)³`; a corner only when it starts in the corner's third both ways, by
/// `5 · (1 − r)²`; `r` being the point's distance from `start`, each times `f`, from 0.2 at the
/// box's rim to 1 at its middle. A point that doesn't follow weighs 0.
pub fn surface_weights(start: Vec2) -> [f32; 16] {
    let (u, v) = (start.x, start.y);
    let f = 0.2 + 1.6 * (u.min(1.0 - u) + v.min(1.0 - v)) / 2.0;
    let (left, right) = (u <= 0.33, u >= 0.66);
    let (top, bottom) = (v <= 0.33, v >= 0.66);
    let mut out = [0.0; 16];
    for (k, w) in out.iter_mut().enumerate() {
        let (i, j) = (k % WARP_SIDE, k / WARP_SIDE);
        let r = start.distance(Vec2::new(i as f32 / 3.0, j as f32 / 3.0));
        let near = (1.0 - r).max(0.0);
        let edge_i = i == 0 || i == 3;
        let edge_j = j == 0 || j == 3;
        let side_ok = |first: bool, on_first: bool, on_last: bool| if first { on_first } else { on_last };
        *w = match (edge_i, edge_j) {
            (false, false) => f * 6.0 * near.powi(4),
            (true, true) => {
                if side_ok(i == 0, left, right) && side_ok(j == 0, top, bottom) {
                    f * 5.0 * near.powi(2)
                } else {
                    0.0
                }
            }
            (true, false) => {
                if side_ok(i == 0, left, right) {
                    f * 4.0 * near.powi(3)
                } else {
                    0.0
                }
            }
            (false, true) => {
                if side_ok(j == 0, top, bottom) {
                    f * 4.0 * near.powi(3)
                } else {
                    0.0
                }
            }
        };
    }
    out
}

/// A perspective and a warp together: the warp first, in fractions of the box, then the
/// perspective.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Distortion {
    pub perspective: Perspective,
    pub warp: Warp,
}

impl Distortion {
    pub fn is_flat(&self) -> bool {
        self.perspective.is_flat() && self.warp.is_flat()
    }

    /// Where the box's point `p` (fractions of it) goes, in fractions of the box.
    pub fn at(&self, p: Vec2) -> Vec2 {
        self.perspective.at(self.warp.at(p))
    }

    /// The box's point `(u, v)` (fractions of box `bounds`) where the distortion puts it, in the
    /// box's own coordinates.
    pub fn place(&self, bounds: [f32; 4], u: f32, v: f32) -> Vec2 {
        let [x0, y0, x1, y1] = bounds;
        let q = self.at(Vec2::new(u, v));
        Vec2::new(x0 + q.x * (x1 - x0), y0 + q.y * (y1 - y0))
    }

    /// The box round where the distortion puts the warp's points (the box's corners among them),
    /// in the box's own coordinates.
    pub fn reach(&self, bounds: [f32; 4]) -> [f32; 4] {
        let [x0, y0, x1, y1] = bounds;
        let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for k in 0..16 {
            let q = self.perspective.at(self.warp.point(k));
            let p = Vec2::new(x0 + q.x * (x1 - x0), y0 + q.y * (y1 - y0));
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
        if b.iter().all(|v| v.is_finite()) { b } else { bounds }
    }
}

/// `src`'s part in `bounds` (its own coordinates, `[x0, y0, x1, y1]`) drawn into a clear picture of
/// `width` × `height` where `map` takes each point `(u, v)` of the box (0..1 across and down),
/// blended between pixels (or the nearest with `nearest`). The box is cut into `cells` (across,
/// down) quads of two triangles each, reaching a pixel past the box so its edge fades as the
/// picture's does. With `depth`, the quads are laid back to front by the depth at their middles
/// (the larger behind), each over what is there, so a picture folded over itself shows its front.
pub fn place_mesh(
    src: &Raster,
    bounds: [f32; 4],
    map: impl Fn(f32, f32) -> Vec2,
    (width, height): (u32, u32),
    nearest: bool,
    cells: (u32, u32),
    depth: Option<&dyn Fn(f32, f32) -> f32>,
) -> Raster {
    let mut out = Raster::new(width, height);
    let [x0, y0, x1, y1] = bounds;
    let (bw, bh) = (x1 - x0, y1 - y0);
    if !(bw > 0.0 && bh > 0.0) || !bounds.iter().all(|v| v.is_finite()) {
        return out;
    }
    let (nx, ny) = (cells.0.clamp(1, 1024), cells.1.clamp(1, 1024));
    // a pixel's margin round the box, in the box's units
    let (mu, mv) = (1.0 / bw, 1.0 / bh);
    let uv =
        |i: u32, j: u32| (-mu + (1.0 + 2.0 * mu) * i as f32 / nx as f32, -mv + (1.0 + 2.0 * mv) * j as f32 / ny as f32);
    let grid: Vec<(Vec2, Vec2)> = (0..=ny)
        .flat_map(|j| (0..=nx).map(move |i| (i, j)))
        .map(|(i, j)| {
            let (u, v) = uv(i, j);
            (Vec2::new(x0 + u * bw, y0 + v * bh), map(u, v))
        })
        .collect();
    if !grid.iter().all(|(_, d)| d.is_finite()) {
        return out;
    }
    // what the mesh covers, cut to the picture
    let (mut lo, mut hi) = (Vec2::new(f32::INFINITY, f32::INFINITY), Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY));
    for (_, d) in &grid {
        lo = Vec2::new(lo.x.min(d.x), lo.y.min(d.y));
        hi = Vec2::new(hi.x.max(d.x), hi.y.max(d.y));
    }
    let clamp = |v: f32| v.clamp(-1.0e7, 1.0e7) as i32;
    let reach = IRect::new(clamp(lo.x.floor()), clamp(lo.y.floor()), clamp(hi.x.ceil()), clamp(hi.y.ceil()))
        .intersect(out.bounds());
    if reach.is_empty() {
        return out;
    }
    let (rw, rh) = (reach.width() as usize, reach.height() as usize);
    let mut buf = vec![0u8; rw * rh * 4];
    let mut order: Vec<(u32, u32)> = (0..ny).flat_map(|j| (0..nx).map(move |i| (i, j))).collect();
    if let Some(depth) = depth {
        let z = |&(i, j): &(u32, u32)| depth((i as f32 + 0.5) / nx as f32, (j as f32 + 0.5) / ny as f32);
        order.sort_by(|a, b| z(b).total_cmp(&z(a)));
    }
    let id = |i: u32, j: u32| j * (nx + 1) + i;
    let corner = |k: u32| grid.get(k as usize).copied().map(|(s, d)| Corner { id: k, source: s, shown: d });
    for (i, j) in order {
        let (Some(a), Some(b), Some(c), Some(d)) =
            (corner(id(i, j)), corner(id(i + 1, j)), corner(id(i + 1, j + 1)), corner(id(i, j + 1)))
        else {
            continue;
        };
        for tri in [[a, b, c], [a, c, d]] {
            fill_triangle(src, tri, nearest, reach, &mut buf);
        }
    }
    out.paste(reach.x0, reach.y0, rw as u32, rh as u32, &buf);
    out
}

/// A mesh corner: its number in the mesh, where it is in the source, where it shows.
#[derive(Clone, Copy)]
struct Corner {
    id: u32,
    source: Vec2,
    shown: Vec2,
}

/// The side of the edge from `a` to `b` that `p` lies on (positive: left of it as seen going
/// from `a` to `b` on a y-down picture), worked out the same way whichever way round the edge is
/// given, so two triangles sharing it agree to the bit.
fn edge(a: Corner, b: Corner, p: Vec2) -> f32 {
    let (lo, hi, flip) = if a.id < b.id { (a, b, false) } else { (b, a, true) };
    let v = (hi.shown - lo.shown).cross(p - lo.shown);
    if flip { -v } else { v }
}

/// Lays triangle `tri` over `buf` (the picture's part `reach`): each pixel whose middle lies in it
/// (one on an edge two triangles share belongs to just one of them) takes the source's pixel
/// there, over what is already there.
fn fill_triangle(src: &Raster, tri: [Corner; 3], nearest: bool, reach: IRect, buf: &mut [u8]) {
    let [c0, c1, c2] = tri;
    let area = (c1.shown - c0.shown).cross(c2.shown - c0.shown);
    if !area.is_finite() || area.abs() < 1e-9 {
        return;
    }
    let sign = area.signum();
    let (d0, d1, d2) = (c0.shown, c1.shown, c2.shown);
    let lo = Vec2::new(d0.x.min(d1.x).min(d2.x), d0.y.min(d1.y).min(d2.y));
    let hi = Vec2::new(d0.x.max(d1.x).max(d2.x), d0.y.max(d1.y).max(d2.y));
    let box_ = IRect::new(lo.x.floor() as i32, lo.y.floor() as i32, hi.x.ceil() as i32 + 1, hi.y.ceil() as i32 + 1)
        .intersect(reach);
    let rw = reach.width() as usize;
    // a pixel on an edge goes to the triangle that runs along it from its lower-numbered corner
    let inside = |v: f32, from: Corner, to: Corner| {
        let v = v * sign;
        v > 0.0 || (v == 0.0 && (from.id < to.id) == (sign > 0.0))
    };
    for y in box_.y0..box_.y1 {
        for x in box_.x0..box_.x1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let (e0, e1, e2) = (edge(c1, c2, p), edge(c2, c0, p), edge(c0, c1, p));
            if !(inside(e0, c1, c2) && inside(e1, c2, c0) && inside(e2, c0, c1)) {
                continue;
            }
            let (w0, w1, w2) = (e0 / area, e1 / area, e2 / area);
            let q = c0.source * w0 + c1.source * w1 + c2.source * w2;
            let s = sample(src, q.x, q.y, nearest);
            if s[3] <= 0.0 {
                continue;
            }
            let k = ((y - reach.y0) as usize * rw + (x - reach.x0) as usize) * 4;
            if let Some(dst) = buf.get_mut(k..k + 4) {
                let keep = 1.0 - s[3] / 255.0;
                for (d, v) in dst.iter_mut().zip(s) {
                    *d = (v + f32::from(*d) * keep).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// How many cells a mesh needs across and down so each shows no larger than about `cell`
/// pixels, for a box whose corners show at `corners` and whose own size is `size`.
pub fn mesh_cells(size: (f32, f32), shown: [Vec2; 4], cell: f32) -> (u32, u32) {
    let [a, b, c, d] = shown;
    let across = a.distance(b).max(d.distance(c)).max(size.0);
    let down = a.distance(d).max(b.distance(c)).max(size.1);
    let n = |v: f32| ((v / cell.max(1.0)).ceil() as u32).clamp(1, 512);
    (n(across), n(down))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::TILE;

    fn close(a: Vec2, b: Vec2) -> bool {
        a.distance(b) < 1e-3
    }

    #[test]
    fn the_square_goes_to_the_quad_corner_by_corner_and_straight_lines_stay_straight() {
        let quad = [Vec2::new(10.0, 20.0), Vec2::new(110.0, 0.0), Vec2::new(130.0, 90.0), Vec2::new(0.0, 70.0)];
        let m = square_to_quad(quad).unwrap();
        for (k, (u, v)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().enumerate() {
            assert!(close(apply_quad(&m, u, v), quad[k]), "{k}");
        }
        // the middle of the top edge lies on the top edge, but a perspective moves it off the
        // edge's middle; the diagonals' crossing is where (½, ½) goes
        let top = apply_quad(&m, 0.5, 0.0);
        assert!((top - quad[0]).cross(quad[1] - quad[0]).abs() < 1e-2);
        let mid = apply_quad(&m, 0.5, 0.5);
        assert!((mid - quad[0]).cross(quad[2] - quad[0]).abs() < 1e-2);
        assert!((mid - quad[1]).cross(quad[3] - quad[1]).abs() < 1e-2);
        // a parallelogram is affine: the middle is the corners' mean
        let para = [Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(15.0, 10.0), Vec2::new(5.0, 10.0)];
        let m = square_to_quad(para).unwrap();
        assert!(close(apply_quad(&m, 0.5, 0.5), Vec2::new(7.5, 5.0)));
        // three corners in a line: none
        let flat = [Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
        assert!(square_to_quad(flat).is_none());
    }

    fn square(at: (u32, u32), side: u32) -> Raster {
        let mut r = Raster::new(128, 128);
        for y in at.1..at.1 + side {
            for x in at.0..at.0 + side {
                if let Some(t) = r.tile_mut(x / TILE, y / TILE) {
                    let k = (((y % TILE) * TILE + x % TILE) * 4) as usize;
                    t.px[k..k + 4].copy_from_slice(&[255, 0, 0, 255]);
                }
            }
        }
        r
    }

    #[test]
    fn a_perspective_takes_back_where_it_put_a_point() {
        let mut p = Perspective::default();
        assert!(p.is_flat());
        p.offsets = [Vec2::new(0.1, 0.0), Vec2::new(0.0, 0.2), Vec2::new(-0.1, 0.1), Vec2::new(0.3, 0.3)];
        // the corners go where their offsets say (top left, top right, bottom left, bottom right)
        assert!(close(p.at(Vec2::new(0.0, 1.0)), Vec2::new(-0.1, 1.1)));
        assert!(close(p.at(Vec2::new(1.0, 1.0)), Vec2::new(1.3, 1.3)));
        let q = p.at(Vec2::new(0.3, 0.6));
        assert!(close(p.back(q).unwrap(), Vec2::new(0.3, 0.6)));
    }

    #[test]
    fn the_warp_is_a_bezier_patch_of_its_points_offsets() {
        let mut w = Warp::default();
        assert!(w.is_flat() && w.level());
        // flat: the points at the thirds and the box's points where they were
        assert_eq!(w.point(5), Vec2::new(1.0 / 3.0, 1.0 / 3.0));
        assert_eq!(w.at(Vec2::new(0.4, 0.7)), Vec2::new(0.4, 0.7));
        // a corner point moved: the corner follows it all the way, the middle by an eighth of
        // an eighth (B0(½)² = 1/64)
        w.offsets[0] = Vec2::new(-0.64, 0.0);
        assert!(close(w.at(Vec2::new(0.0, 0.0)), Vec2::new(-0.64, 0.0)));
        assert!(close(w.at(Vec2::new(0.5, 0.5)), Vec2::new(0.49, 0.5)));
        // an inner point pulls the surface without it passing through the point
        let mut w = Warp::default();
        w.offsets[5] = Vec2::new(0.0, 0.3);
        let at = w.at(Vec2::new(1.0 / 3.0, 1.0 / 3.0));
        assert!(at.y > 1.0 / 3.0 && at.y < 1.0 / 3.0 + 0.3);
        // dragged points come to the front, the one before moving back
        w.bring_to_front(5);
        assert_eq!(w.depths[5], WARP_FRONT);
        w.bring_to_front(6);
        assert_eq!(w.depths[6], WARP_FRONT);
        assert!((w.depths[5] - WARP_FRONT * WARP_SQUEEZE).abs() < 1e-6);
        assert!(w.depth(Vec2::new(0.4, 0.4)) < 0.5);
        // a depth set by hand stays
        w.custom[7] = true;
        w.depths[7] = 0.2;
        w.bring_to_front(7);
        assert_eq!(w.depths[7], 0.2);
    }

    #[test]
    fn depths_set_by_hand_and_points_hit_on_the_picture() {
        let mut w = Warp::default();
        w.set_depth(3, 0.2);
        assert_eq!((w.depths[3], w.custom[3]), (0.2, true));
        // another to the same depth: the first moves back a little
        w.set_depth(4, 0.2);
        assert!((w.depths[3] - 0.18).abs() < 1e-6 && w.depths[4] == 0.2);
        // a flat warp: each point of the box is where it shows
        let w = Warp::default();
        let p = w.hit(Vec2::new(0.3, 0.7)).unwrap();
        assert!(close(p, Vec2::new(0.3, 0.7)));
        assert!(w.hit(Vec2::new(1.2, 0.5)).is_none());
        // every point a quarter right: what shows at 0.5 came from 0.25
        let w = Warp { offsets: [Vec2::new(0.25, 0.0); 16], ..Default::default() };
        assert!(close(w.hit(Vec2::new(0.5, 0.5)).unwrap(), Vec2::new(0.25, 0.5)));
        assert!(w.hit(Vec2::new(0.1, 0.5)).is_none());
    }

    #[test]
    fn a_drag_of_the_picture_moves_its_points_by_their_weights() {
        // from the middle: f = 1; the inner points (r = √2 / 6 = 0.2357) by 6 · 0.7643⁴ = 2.047;
        // the sides' and corners' none (the middle isn't in an outer third)
        let w = surface_weights(Vec2::new(0.5, 0.5));
        for k in [5, 6, 9, 10] {
            assert!((w[k] - 2.047).abs() < 1e-3, "{k}: {}", w[k]);
        }
        for k in [0, 1, 2, 3, 4, 7, 8, 11, 12, 13, 14, 15] {
            assert_eq!(w[k], 0.0, "{k}");
        }
        // from the top left corner's third, (0.1, 0.1): f = 0.2 + 1.6 · 0.1 = 0.36; the corner
        // (r = 0.1414) by 0.36 · 5 · 0.8586² = 1.327; the top side's and left side's middles (point
        // 1: r = 0.2539) by 0.36 · 4 · 0.7461³ = 0.5982; the right and bottom ones still
        let w = surface_weights(Vec2::new(0.1, 0.1));
        assert!((w[0] - 1.327).abs() < 1e-3, "{}", w[0]);
        assert!((w[1] - 0.5982).abs() < 1e-3 && (w[4] - 0.5982).abs() < 1e-3, "{} {}", w[1], w[4]);
        assert_eq!((w[3], w[12], w[15], w[7], w[13]), (0.0, 0.0, 0.0, 0.0, 0.0));
        assert!(w[5] > 0.0 && w[10] > 0.0 && w[5] > w[10]);
    }

    #[test]
    fn a_folded_mesh_shows_its_front() {
        // left half red, right half blue, the right half folded back over the left
        let mut src = Raster::new(128, 128);
        for (x0, px) in [(0u32, [255u8, 0, 0, 255]), (20, [0, 0, 255, 255])] {
            for y in 0..40 {
                for x in x0..x0 + 20 {
                    if let Some(t) = src.tile_mut(x / TILE, y / TILE) {
                        let k = (((y % TILE) * TILE + x % TILE) * 4) as usize;
                        t.px[k..k + 4].copy_from_slice(&px);
                    }
                }
            }
        }
        let b = [0.0, 0.0, 40.0, 40.0];
        let fold = |u: f32, v: f32| Vec2::new(40.0 * if u < 0.5 { u } else { 1.0 - u }, 40.0 * v);
        let right_front = |u: f32, _v: f32| if u < 0.5 { 1.0 } else { 0.0 };
        let left_front = |u: f32, _v: f32| if u < 0.5 { 0.0 } else { 1.0 };
        let out = place_mesh(&src, b, fold, (128, 128), true, (20, 20), Some(&right_front));
        assert_eq!(out.pixel(10, 20), [0, 0, 255, 255]);
        let out = place_mesh(&src, b, fold, (128, 128), true, (20, 20), Some(&left_front));
        assert_eq!(out.pixel(10, 20), [255, 0, 0, 255]);
    }

    #[test]
    fn a_mesh_with_its_corners_unmoved_draws_the_picture_as_it_was() {
        let src = square((20, 30), 40);
        let (d, b) = (Distortion::default(), [20.0, 30.0, 60.0, 70.0]);
        let out = place_mesh(&src, b, |u, v| d.place(b, u, v), (128, 128), true, (8, 8), None);
        for (x, y) in [(20, 30), (59, 69), (40, 50)] {
            assert_eq!(out.pixel(x, y), [255, 0, 0, 255], "{x}, {y}");
        }
        for (x, y) in [(19, 30), (60, 50), (40, 70), (40, 29)] {
            assert_eq!(out.pixel(x, y)[3], 0, "{x}, {y}");
        }
    }

    #[test]
    fn a_mesh_draws_the_picture_where_its_corners_went() {
        let src = square((0, 0), 40);
        // the box's right side pulled out to x 100 and its bottom left corner down to y 80
        let b = [0.0, 0.0, 40.0, 40.0];
        let mut d = Distortion::default();
        d.perspective.offsets = [Vec2::ZERO, Vec2::new(1.5, 0.0), Vec2::new(0.0, 1.0), Vec2::new(1.5, 0.0)];
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| d.place(b, u, v));
        let want = [Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(100.0, 40.0), Vec2::new(0.0, 80.0)];
        assert!(corners.iter().zip(want).all(|(a, b)| close(*a, b)), "{corners:?}");
        let cells = mesh_cells((40.0, 40.0), corners, 8.0);
        let out = place_mesh(&src, b, |u, v| d.place(b, u, v), (128, 128), false, cells, None);
        assert_eq!(out.pixel(95, 20), [255, 0, 0, 255]);
        assert_eq!(out.pixel(5, 70), [255, 0, 0, 255]);
        assert_eq!(out.pixel(95, 50)[3], 0);
        assert_eq!(out.pixel(110, 20)[3], 0);
    }
}
