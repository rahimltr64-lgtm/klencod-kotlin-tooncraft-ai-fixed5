//! The outline of a brush's stamp, for the brush cursor: the edge of everything its tip's picture
//! covers at all (soft tips their whole reach), as closed loops round each part of it. A stamp of
//! radius 1 at the origin, unturned: its square from −1 to 1 each way, flipped as the brush flips
//! it. The picture is outlined as it is: its inversion and anti-aliasing (which change how the
//! stamp lays it) leave the outline alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::{BrushSettings, Dab};
use crate::geom::Vec2;
use crate::paint::Look;

/// The cells across the stamp's square the outline is traced on.
const CELLS: usize = 96;
/// Coverage above this counts (a level's half: what draws at all).
const AT_ALL: f32 = 0.5 / 255.0;
/// How many tips' outlines are kept.
const KEPT: usize = 16;

type Loops = Arc<Vec<Vec<Vec2>>>;

/// What decides a tip's outline: its picture and flips.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    shape: String,
    flip_x: bool,
    flip_y: bool,
}

fn kept() -> &'static Mutex<Vec<(Key, Loops)>> {
    static KEPT_OUTLINES: OnceLock<Mutex<Vec<(Key, Loops)>>> = OnceLock::new();
    KEPT_OUTLINES.get_or_init(|| Mutex::new(Vec::new()))
}

/// The outline of `brush`'s stamp as loops of points in its unit square (x across, y down, both
/// −1..1); none for the plain round tip, whose outline is its circle.
pub fn stamp_outline(brush: &BrushSettings) -> Option<Loops> {
    // the picture as it is
    let plain = BrushSettings { shape_inverted: false, anti_aliasing: true, ..brush.clone() };
    let look = Look::of(&plain);
    if look.is_round() {
        return None;
    }
    let key = Key { shape: brush.shape.clone(), flip_x: brush.shape_flip_x, flip_y: brush.shape_flip_y };
    if let Ok(list) = kept().lock()
        && let Some((_, loops)) = list.iter().find(|(k, _)| *k == key)
    {
        return Some(Arc::clone(loops));
    }
    let dab = Dab::round(0.0, 0.0, 1.0);
    let loops = Arc::new(trace(|x, y| {
        // the square's inside only (outside it the tip covers nothing)
        if x.abs() > 1.0 || y.abs() > 1.0 { 0.0 } else { look.coverage(&dab, None, 1.0, 0.0, x, y) }
    }));
    if let Ok(mut list) = kept().lock() {
        if list.len() >= KEPT {
            list.remove(0);
        }
        list.push((key, Arc::clone(&loops)));
    }
    Some(loops)
}

/// The loops round where `f` (over the square −1..1) is above [`AT_ALL`], traced on a grid of
/// [`CELLS`] cells across (marching squares, the crossings put where the values say), the grid
/// a cell wider each side so every loop closes.
fn trace(f: impl Fn(f32, f32) -> f32) -> Vec<Vec<Vec2>> {
    let n = CELLS + 2;
    let step = 2.0 / CELLS as f32;
    let place = |i: usize| -1.0 + (i as f32 - 1.0) * step;
    // the values at the grid's corners, row by row (the ring round the square outside)
    let ring = |i: usize, j: usize| i == 0 || j == 0 || i == n || j == n;
    let values: Vec<f32> = (0..=n)
        .flat_map(|j| (0..=n).map(move |i| (i, j)))
        .map(|(i, j)| if ring(i, j) { -AT_ALL } else { f(place(i), place(j)) - AT_ALL })
        .collect();
    let value = |i: usize, j: usize| values.get(j * (n + 1) + i).copied().unwrap_or(-AT_ALL);
    // a crossing on an edge: (cell corner, along x (true) or down y), where along it
    let crossing = |i: usize, j: usize, across: bool| -> Vec2 {
        let (a, b) = if across { (value(i, j), value(i + 1, j)) } else { (value(i, j), value(i, j + 1)) };
        let t = if (a - b).abs() > 1e-12 { (a / (a - b)).clamp(0.0, 1.0) } else { 0.5 };
        let p =
            if across { Vec2::new(place(i) + t * step, place(j)) } else { Vec2::new(place(i), place(j) + t * step) };
        // a tip covering its square to the edge is outlined on the edge
        Vec2::new(p.x.clamp(-1.0, 1.0), p.y.clamp(-1.0, 1.0))
    };
    // each cell's pieces, joining edges named (i, j, across)
    type Edge = (usize, usize, bool);
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for j in 0..n {
        for i in 0..n {
            let inside = |x: usize, y: usize| value(x, y) > 0.0;
            let (tl, tr, br, bl) = (inside(i, j), inside(i + 1, j), inside(i + 1, j + 1), inside(i, j + 1));
            let (top, right, bottom, left) = ((i, j, true), (i + 1, j, false), (i, j + 1, true), (i, j, false));
            // the edges a piece goes from and to, the inside kept on its right (loops run one way)
            let mut piece = |from: Edge, to: Edge| {
                next.insert(from, to);
            };
            match (tl, tr, br, bl) {
                (false, false, false, false) | (true, true, true, true) => {}
                (true, false, false, false) => piece(top, left),
                (false, true, false, false) => piece(right, top),
                (false, false, true, false) => piece(bottom, right),
                (false, false, false, true) => piece(left, bottom),
                (true, true, false, false) => piece(right, left),
                (false, true, true, false) => piece(bottom, top),
                (false, false, true, true) => piece(left, right),
                (true, false, false, true) => piece(top, bottom),
                (true, true, true, false) => piece(bottom, left),
                (true, true, false, true) => piece(right, bottom),
                (true, false, true, true) => piece(top, right),
                (false, true, true, true) => piece(left, top),
                // saddles: the middle says whether the two insides join
                (true, false, true, false) => {
                    let middle = (value(i, j) + value(i + 1, j) + value(i + 1, j + 1) + value(i, j + 1)) / 4.0 > 0.0;
                    if middle {
                        piece(top, right);
                        piece(bottom, left);
                    } else {
                        piece(top, left);
                        piece(bottom, right);
                    }
                }
                (false, true, false, true) => {
                    let middle = (value(i, j) + value(i + 1, j) + value(i + 1, j + 1) + value(i, j + 1)) / 4.0 > 0.0;
                    if middle {
                        piece(right, bottom);
                        piece(left, top);
                    } else {
                        piece(right, top);
                        piece(left, bottom);
                    }
                }
            }
        }
    }
    // the pieces walked into loops
    let mut loops = Vec::new();
    let mut starts: Vec<Edge> = next.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        if !next.contains_key(&start) {
            continue;
        }
        let mut lp = Vec::new();
        let mut at = start;
        while let Some(to) = next.remove(&at) {
            lp.push(crossing(at.0, at.1, at.2));
            at = to;
            if at == start {
                break;
            }
        }
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }
    loops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_traces_one_round_loop() {
        let loops = trace(|x, y| if x.hypot(y) < 0.5 { 1.0 } else { 0.0 });
        assert_eq!(loops.len(), 1);
        // every point on the circle within a cell
        assert!(loops[0].iter().all(|p| (p.length() - 0.5).abs() < 2.0 / CELLS as f32 + 1e-4));
        assert!(loops[0].len() > 40);
    }

    #[test]
    fn two_parts_and_a_hole_each_get_a_loop() {
        let parts = trace(|x, _| if (x + 0.5).abs() < 0.2 || (x - 0.5).abs() < 0.2 { 1.0 } else { 0.0 });
        assert_eq!(parts.len(), 2);
        let ring = trace(|x, y| if (0.3..0.7).contains(&x.hypot(y)) { 1.0 } else { 0.0 });
        assert_eq!(ring.len(), 2);
        // a tip filling its square right to the edge: the loop runs round the square
        let full = trace(|_, _| 1.0);
        assert_eq!(full.len(), 1);
        assert!(full[0].iter().all(|p| p.x.abs() <= 1.0 + 1e-4 && p.y.abs() <= 1.0 + 1e-4));
        assert!(full[0].iter().any(|p| (p.x - 1.0).abs() < 2.0 / CELLS as f32));
        assert!(trace(|_, _| 0.0).is_empty());
    }

    #[test]
    fn the_plain_round_tip_has_no_outline_of_its_own_and_others_are_kept() {
        let round = BrushSettings::new_brush();
        assert!(stamp_outline(&round).is_none());
        // inverted (or without anti-aliasing) its picture is outlined as it is: still none
        let mut inverted = round.clone();
        inverted.shape_inverted = true;
        inverted.anti_aliasing = false;
        assert!(stamp_outline(&inverted).is_none());
        // a pictured tip's is traced once and kept
        let mut chalk = round.clone();
        chalk.shape = "tooncraft.texture.shape.chalk".into();
        let loops = stamp_outline(&chalk).unwrap();
        assert!(!loops.is_empty());
        chalk.shape_inverted = true;
        assert!(Arc::ptr_eq(&loops, &stamp_outline(&chalk).unwrap()), "kept, not traced again");
    }

    fn span(loops: &[Vec<Vec2>]) -> (f32, f32, f32, f32) {
        loops.iter().flatten().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |(a, b, c, d), p| {
            (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y))
        })
    }

    #[test]
    fn a_pictured_tip_is_outlined_round_its_picture_flipped_as_the_brush_flips_it() {
        let mut flat = BrushSettings::new_brush();
        flat.shape = "tooncraft.texture.shape.flat_tip".into();
        let loops = stamp_outline(&flat).unwrap();
        assert_eq!(loops.len(), 1);
        // wide and low: across most of the square, about a third of it high
        let (x0, y0, x1, y1) = span(&loops);
        assert!(x0 < -0.8 && x1 > 0.8, "{x0} {x1}");
        assert!(y0 > -0.4 && y1 < 0.4 && y1 - y0 > 0.4, "{y0} {y1}");
        // the leaf points down its square; flipped, up
        let mut leaf = BrushSettings::new_brush();
        leaf.shape = "tooncraft.texture.shape.leaf".into();
        let (_, top, _, bottom) = span(&stamp_outline(&leaf).unwrap());
        leaf.shape_flip_y = true;
        let (_, ftop, _, fbottom) = span(&stamp_outline(&leaf).unwrap());
        assert!((top + fbottom).abs() < 0.05 && (bottom + ftop).abs() < 0.05, "{top} {bottom} / {ftop} {fbottom}");
        assert!((top + bottom).abs() > 0.1, "not even up and down: {top} {bottom}");
    }
}
