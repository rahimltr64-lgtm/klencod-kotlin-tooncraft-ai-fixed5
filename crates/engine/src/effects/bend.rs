//! Pictures carried by triangles: each triangle of a picture drawn where its corners have gone,
//! what lies inside it carried along. A warp draws through a fine grid of them over its smooth
//! patch, a mesh through its own.

use std::ops::Range;

use super::render::Img;
use crate::distort::{Perspective, Warp};
use crate::geom::Vec2;

/// A triangle of a picture: its corners' numbers (shared corners share a number, so a pixel on a
/// shared edge goes to one of the two), where they are in the picture it is taken from and where
/// they show, and how far back it lies (the larger is drawn first, under the others).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub ids: [u32; 3],
    pub from: [Vec2; 3],
    pub to: [Vec2; 3],
    pub depth: f32,
}

/// The side of the edge from corner `a` to `b` that `p` lies on, worked out the same way
/// whichever way round the edge is given (from its lower-numbered corner), so two triangles
/// sharing it agree to the bit.
fn edge((ia, a): (u32, Vec2), (ib, b): (u32, Vec2), p: Vec2) -> f32 {
    if ia < ib { (b - a).cross(p - a) } else { -(a - b).cross(p - b) }
}

/// `src` drawn through `tris` onto a clear picture of `w` × `h`, its pixel (0, 0) at `origin` in
/// the triangles' `to` space (their `from` space being `src`'s own pixels). Each pixel whose middle
/// lies in a triangle takes `src` there (mixed from the four pixels round it; past its edges the
/// edge pixels with `clamp`, else clear) over what is already there; triangles are laid back to
/// front by their depth. Large pictures are drawn in bands of rows shared among threads, each band
/// laying every triangle that reaches it.
pub fn draw(src: &Img, tris: &[Tri], (w, h): (usize, usize), origin: Vec2, clamp: bool) -> Img {
    let mut out = Img::new(w, h);
    let mut order: Vec<&Tri> = tris.iter().filter(|t| t.from.iter().chain(&t.to).all(|p| p.is_finite())).collect();
    order.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let w = out.w;
    super::render::in_bands(&mut out.px, w, &|y0, band| {
        let rows = y0..y0 + band.len() / w.max(1);
        for t in &order {
            fill(src, t, origin, clamp, (band, w, rows.clone()));
        }
    });
    out
}

/// Lays triangle `t` over the rows `rows` of a picture `w` wide (`band` holding those rows).
fn fill(src: &Img, t: &Tri, origin: Vec2, clamp: bool, (band, w, rows): (&mut [[f32; 4]], usize, Range<usize>)) {
    let to = t.to.map(|p| p - origin);
    let c = |k: usize| (t.ids.get(k).copied().unwrap_or(0), to.get(k).copied().unwrap_or(Vec2::ZERO));
    let (c0, c1, c2) = (c(0), c(1), c(2));
    let area = edge(c0, c1, c2.1);
    if !area.is_finite() || area.abs() < 1e-9 {
        return;
    }
    let sign = area.signum();
    // a pixel on an edge goes to the triangle that runs along it from its lower-numbered corner
    let inside = |v: f32, from: u32, to: u32| {
        let v = v * sign;
        v > 0.0 || (v == 0.0 && (from < to) == (sign > 0.0))
    };
    let lo = Vec2::new(
        to.iter().map(|p| p.x).fold(f32::INFINITY, f32::min),
        to.iter().map(|p| p.y).fold(f32::INFINITY, f32::min),
    );
    let hi = Vec2::new(
        to.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max),
        to.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max),
    );
    let x0 = lo.x.floor().max(0.0) as usize;
    let y0 = (lo.y.floor().max(0.0) as usize).max(rows.start);
    let x1 = (hi.x.ceil() + 1.0).clamp(0.0, w as f32) as usize;
    let y1 = ((hi.y.ceil() + 1.0).max(0.0) as usize).min(rows.end);
    let [f0, f1, f2] = t.from;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let (e0, e1, e2) = (edge(c1, c2, p), edge(c2, c0, p), edge(c0, c1, p));
            if !(inside(e0, c1.0, c2.0) && inside(e1, c2.0, c0.0) && inside(e2, c0.0, c1.0)) {
                continue;
            }
            let q = f0 * (e0 / area) + f1 * (e1 / area) + f2 * (e2 / area);
            let s = src.bilinear(q.x, q.y, clamp);
            if s[3] <= 0.0 {
                continue;
            }
            if let Some(d) = band.get_mut((y - rows.start) * w + x) {
                let keep = 1.0 - s[3];
                for (o, v) in d.iter_mut().zip(s) {
                    *o = v + *o * keep;
                }
            }
        }
    }
}

/// The cells of the grid a warp is drawn through, across and down.
pub const WARP_CELLS: u32 = 20;

/// The triangles drawing a picture whose box is `b` (`[x0, y0, x1, y1]`, the picture's own
/// pixels) through `warp`: a `WARP_CELLS` × `WARP_CELLS` grid over the box, each cell two
/// triangles, shown where the warp's patch takes its corners (nothing past the patch); where its
/// points' depths differ each cell lies at the depth of its middle.
pub fn warp_tris(warp: &Warp, b: [f32; 4]) -> Vec<Tri> {
    let [x0, y0, x1, y1] = b;
    let (bw, bh) = (x1 - x0, y1 - y0);
    if !(bw > 0.0 && bh > 0.0) || !b.iter().all(|v| v.is_finite()) {
        return Vec::new();
    }
    let n = WARP_CELLS;
    let uv = |i: u32, j: u32| Vec2::new(i as f32 / n as f32, j as f32 / n as f32);
    let place = |q: Vec2| Vec2::new(x0 + q.x * bw, y0 + q.y * bh);
    let level = warp.level();
    let mut out = Vec::with_capacity((n * n * 2) as usize);
    for j in 0..n {
        for i in 0..n {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let ids = corners.map(|(a, b)| b * (n + 1) + a);
            let from = corners.map(|(a, b)| place(uv(a, b)));
            let to = corners.map(|(a, b)| place(warp.at(uv(a, b))));
            let depth = if level { 0.0 } else { warp.depth(uv(i, j).lerp(uv(i + 1, j + 1), 0.5)) };
            for k in [[0, 1, 2], [0, 2, 3]] {
                out.push(Tri {
                    ids: k.map(|c| ids.get(c).copied().unwrap_or(0)),
                    from: k.map(|c| from.get(c).copied().unwrap_or(Vec2::ZERO)),
                    to: k.map(|c| to.get(c).copied().unwrap_or(Vec2::ZERO)),
                    depth,
                });
            }
        }
    }
    out
}

/// Box `b` (`[x0, y0, x1, y1]`) cut into a 20 × 20 grid of triangles carried where perspective `p`
/// puts them (none when its corners don't make a quad it can map onto).
pub fn perspective_tris(p: &Perspective, b: [f32; 4]) -> Vec<Tri> {
    let [x0, y0, x1, y1] = b;
    let (bw, bh) = (x1 - x0, y1 - y0);
    if !(bw > 0.0 && bh > 0.0) || !b.iter().all(|v| v.is_finite()) || !p.is_valid() {
        return Vec::new();
    }
    let n = WARP_CELLS;
    let uv = |i: u32, j: u32| Vec2::new(i as f32 / n as f32, j as f32 / n as f32);
    let place = |q: Vec2| Vec2::new(x0 + q.x * bw, y0 + q.y * bh);
    let mut out = Vec::with_capacity((n * n * 2) as usize);
    for j in 0..n {
        for i in 0..n {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let ids = corners.map(|(a, b)| b * (n + 1) + a);
            let from = corners.map(|(a, b)| place(uv(a, b)));
            let to = corners.map(|(a, b)| place(p.at(uv(a, b))));
            for k in [[0, 1, 2], [0, 2, 3]] {
                out.push(Tri {
                    ids: k.map(|c| ids.get(c).copied().unwrap_or(0)),
                    from: k.map(|c| from.get(c).copied().unwrap_or(Vec2::ZERO)),
                    to: k.map(|c| to.get(c).copied().unwrap_or(Vec2::ZERO)),
                    depth: 0.0,
                });
            }
        }
    }
    out
}

/// The box round where `tris` show, as whole pixels (none when there are none).
pub fn reach(tris: &[Tri]) -> Option<[f32; 4]> {
    let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for p in tris.iter().flat_map(|t| t.to).filter(|p| p.is_finite()) {
        b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
    }
    b.iter().all(|v| v.is_finite()).then(|| [b[0].floor(), b[1].floor(), b[2].ceil(), b[3].ceil()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(w: usize, h: usize, rgba: [f32; 4]) -> Img {
        Img { w, h, px: vec![rgba; w * h] }
    }

    /// A rectangle `[x0, y0, x1, y1]` of the source as two triangles, shown moved by `by`.
    fn quad(r: [f32; 4], by: Vec2) -> Vec<Tri> {
        let [x0, y0, x1, y1] = r;
        let p = [Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)];
        let tri = |i: [usize; 3]| Tri {
            ids: i.map(|k| k as u32),
            from: i.map(|k| p[k]),
            to: i.map(|k| p[k] + by),
            depth: 0.0,
        };
        vec![tri([0, 1, 2]), tri([0, 2, 3])]
    }

    #[test]
    fn triangles_carry_what_lies_inside_them_and_share_their_edges() {
        // a half-clear red block, carried 5 right: every pixel once (a shared diagonal drawn by
        // one triangle only, so it isn't laid twice)
        let src = block(10, 10, [0.5, 0.0, 0.0, 0.5]);
        let out = draw(&src, &quad([0.0, 0.0, 10.0, 10.0], Vec2::new(5.0, 0.0)), (20, 10), Vec2::ZERO, false);
        for y in 0..10 {
            for x in 0..20 {
                let p = out.px[y * 20 + x];
                if (6..14).contains(&x) && (1..9).contains(&y) {
                    assert!((p[3] - 0.5).abs() < 1e-5, "{x}, {y}: {p:?}");
                }
                if !(5..15).contains(&x) {
                    assert_eq!(p[3], 0.0, "{x}, {y}");
                }
            }
        }
        // the picture's origin: the same carried picture on one placed 5 further left
        let moved =
            draw(&src, &quad([0.0, 0.0, 10.0, 10.0], Vec2::new(5.0, 0.0)), (10, 10), Vec2::new(5.0, 0.0), false);
        assert!((moved.px[4 * 10 + 4][3] - 0.5).abs() < 1e-5);
        assert_eq!(reach(&quad([0.0, 0.0, 10.0, 10.0], Vec2::new(5.5, 0.0))), Some([5.0, 0.0, 16.0, 10.0]));
    }

    #[test]
    fn the_nearer_triangle_shows_where_two_overlap() {
        let red = block(4, 4, [1.0, 0.0, 0.0, 1.0]);
        let mut tris = quad([0.0, 0.0, 4.0, 4.0], Vec2::ZERO);
        let mut far = quad([0.0, 0.0, 4.0, 4.0], Vec2::ZERO);
        for t in &mut far {
            t.depth = 1.0;
            t.ids = t.ids.map(|i| i + 10);
        }
        // the far pair taken from a blue picture's place: the red pair (depth 0) drawn over it
        let mut src = red.clone();
        src.px.extend(vec![[0.0, 0.0, 1.0, 1.0]; 16]);
        src.h = 8;
        for t in &mut far {
            t.from = t.from.map(|p| p + Vec2::new(0.0, 4.0));
        }
        tris.extend(far);
        let out = draw(&src, &tris, (4, 4), Vec2::ZERO, false);
        assert_eq!(out.px[5], [1.0, 0.0, 0.0, 1.0]);
    }
}
