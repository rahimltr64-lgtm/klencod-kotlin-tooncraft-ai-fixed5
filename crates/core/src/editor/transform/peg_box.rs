//! The box round an onion skin's neighbour out of its pegs. With a neighbour picked from the onion
//! skin's popover the transform tool frames it: the box round what its layers show (where its
//! layers' transforms put it, before its out-of-peg transform), shown through that transform, with
//! the corner and edge handles and the turning knob. A drag in or round the box moves the
//! neighbour, a handle scales it about the opposite handle (both ways in Uniform mode, each way in
//! Freeform), the knob turns it about the box's middle, snapping pulls as for a layer, and the flips
//! mirror it about the box's middle. What moves is the neighbour's out-of-peg transform, written
//! straight in: none of it is an undo step. A neighbour with nothing painted has no box: a drag
//! anywhere moves it.

use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::transform::Transform;

use super::{Framed, content_bounds, middle};
use crate::editor::Editor;

/// The box round a neighbour out of its pegs: its distance, its content's box on the canvas, its
/// out-of-peg transform as the box found it, how the gesture has moved the box since, and the
/// transform as it last left it (any other change makes the box again, upright round it).
#[derive(Clone, Debug, PartialEq)]
pub(in crate::editor) struct PegBox {
    pub distance: i32,
    pub bounds: [f32; 4],
    pub found: Affine,
    pub transform: Transform,
    pub left: Affine,
}

impl Editor {
    /// The neighbour at `distance` on the selected row as it shows at the current frame: its
    /// visible layers' content on the canvas (where their transforms put it), boxed; none when
    /// nothing of it is painted or it isn't shown.
    fn neighbour_bounds(&mut self, distance: i32) -> Option<[f32; 4]> {
        // (the content boxes' cache taken out while the clip is read)
        let mut cache = std::mem::take(&mut self.xf.bounds);
        let found = self.neighbour_box_with(distance, &mut cache);
        self.xf.bounds = cache;
        found
    }

    fn neighbour_box_with(
        &self,
        distance: i32,
        cache: &mut std::collections::HashMap<tooncraft_engine::project::Id, (u64, tooncraft_engine::geom::IRect)>,
    ) -> Option<[f32; 4]> {
        let clip = self.clip()?;
        let row = clip.layers.get(self.layer)?;
        let ghost = self.onion.ghosts(row, self.frame, clip.length()).into_iter().find(|g| g.distance == distance)?;
        let d = row.drawings.get(ghost.drawing)?;
        let local = (i64::from(self.frame) - i64::from(d.start)).clamp(0, i64::from(d.length.max(1)) - 1);
        let shown = u32::try_from(i64::from(d.start) + local).unwrap_or(d.start);
        let mut corners = Vec::new();
        for l in d.layers.iter().filter(|l| l.visible && !l.is_group()) {
            let r = content_bounds(cache, l);
            if r.is_empty() {
                continue;
            }
            let m = row.world_of(l, shown, local, clip.fps, false);
            let (x0, y0, x1, y1) = (r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32);
            corners.extend([(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| m.apply(Vec2::new(x, y))));
        }
        let b = super::aabb(&corners);
        (b.iter().all(|v| v.is_finite()) && b[2] > b[0] && b[3] > b[1]).then_some(b)
    }

    /// The box round the neighbour the transform tool moves out of its pegs (kept while its
    /// transform is as the box left it, else made again upright round it); none when it has
    /// nothing painted, or no neighbour is picked.
    pub(super) fn peg_framed(&mut self) -> Option<Framed> {
        let Some(d) = self.peg_edited() else {
            self.xf.peg = None;
            return None;
        };
        let peg = self.onion.peg(d)?;
        let kept = self.xf.peg.as_ref().filter(|b| b.distance == d && b.left == peg).cloned();
        let b = match kept {
            Some(b) => b,
            None => {
                let Some(bounds) = self.neighbour_bounds(d) else {
                    self.xf.peg = None;
                    return None;
                };
                let b = PegBox {
                    distance: d,
                    bounds,
                    found: peg,
                    transform: Transform { auto_pivot: false, ..Transform::still_at(middle(bounds)) },
                    left: peg,
                };
                self.xf.peg = Some(b.clone());
                b
            }
        };
        // it turns and scales about its middle
        let transform = b.transform.with_pivot(middle(b.bounds));
        let parent = b.found.then(self.view.to_screen());
        Some(Framed {
            bounds: b.bounds,
            pivot: transform.pivot_point(),
            parent,
            full: transform.matrix().then(parent),
            was: transform,
            lift: false,
            target: None,
            multi: false,
            points: false,
            cut: false,
            peg: true,
        })
    }

    /// The box moved to `t`: the neighbour's out-of-peg transform written from it (the box's move
    /// before the transform it found).
    pub(super) fn apply_peg(&mut self, t: &Transform) {
        let Some(b) = self.xf.peg.clone() else { return };
        let peg = t.matrix().then(b.found);
        self.onion.set_peg(b.distance, Some(peg));
        if let Some(kept) = self.xf.peg.as_mut() {
            kept.transform = *t;
            kept.left = peg;
        }
        self.changed();
    }

    /// Flips the neighbour across (or up and down) the screen's line through its box's middle.
    /// Not an undo step.
    pub(super) fn flip_peg(&mut self, across: bool) -> bool {
        let Some(f) = self.peg_framed() else { return false };
        let Some(d) = self.peg_edited() else { return false };
        let Some(peg) = self.onion.peg(d) else { return false };
        let screen = self.view.to_screen();
        let Some(back) = screen.inverse() else { return false };
        let c = f.full.apply(f.pivot);
        let mirror = if across {
            Affine { a: -1.0, e: 2.0 * c.x, ..Affine::IDENTITY }
        } else {
            Affine { d: -1.0, f: 2.0 * c.y, ..Affine::IDENTITY }
        };
        self.onion.set_peg(d, Some(peg.then(screen).then(mirror).then(back)));
        self.xf.peg = None;
        self.changed();
        true
    }
}

#[cfg(test)]
#[path = "peg_box_tests.rs"]
mod tests;
