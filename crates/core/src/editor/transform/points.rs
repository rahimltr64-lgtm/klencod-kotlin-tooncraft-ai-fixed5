//! Several of a path layer's points edited together. With a path layer selected the selection
//! tool shows its points (none of them touchable) and, each time one of its strokes ends, makes the
//! points inside the selection the selected ones, in place of those before. With a selection that
//! holds two or more of them the transform tool frames the selected points alone: the box round
//! their anchors in the layer's own space, turning and scaling with the layer. Its moves, turns,
//! scales and flips move, turn, scale and mirror each selected point with its handles, keyed as the
//! path tool's edits are (the others stay); its handles scale about the opposite handle and turn
//! about its middle (both about the temporary pivot while that is on). In Perspective and Warp modes
//! the box's corners, or its warp grid's points, bend the selected points: each point is taken where
//! the bent box takes it, its handles by where their ends go (a warp first giving a straight piece's
//! ends handles at its thirds, so it bends). Every change is written from the points as the box
//! found them. A double tap on the box takes up the path tool. Letting the selection go lets the
//! points go too.

use tooncraft_engine::distort::Distortion;
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Id;
use tooncraft_engine::selection::Area;
use tooncraft_engine::transform::Transform;
use tooncraft_engine::vector::path::{PathPoint, Subpath};

use super::{Framed, Target, aabb, distorted, flipped, middle};
use crate::editor::Editor;
use crate::editor::Step;

/// The fewest selected points the transform tool frames by themselves (fewer: the layer).
pub const FEWEST_POINTS: usize = 2;
/// Two taps on the box this close in time (seconds) take up the path tool.
pub const DOUBLE_TAP: f64 = crate::editor::grid::DOUBLE_TAP_SECONDS;

/// The selected path layer the transform tool edits the points of: its index and id, the points
/// selected, and its runs as they show.
struct PointsTarget {
    index: usize,
    id: Id,
    picked: Vec<(usize, usize)>,
    runs: Vec<Subpath>,
}

/// The box round a path layer's selected points: the layer (its id), the points, the box (the
/// layer's space) and how the gesture has moved and bent it since, the path as the box found it,
/// and as it last left it (any other change makes the box again, upright round them).
#[derive(Clone, Debug, PartialEq)]
pub(in crate::editor) struct PointsBox {
    pub layer: Id,
    pub points: Vec<(usize, usize)>,
    pub bounds: [f32; 4],
    pub transform: Transform,
    pub distortion: Distortion,
    pub saved: Vec<Subpath>,
    pub left: Vec<Subpath>,
}

impl Editor {
    /// Path layer `i`'s runs as they show at the current frame (keys applied, before rounding and
    /// trimming).
    fn shown_runs(&self, i: usize) -> Option<Vec<Subpath>> {
        let l = self.current_drawing()?.layers.get(i)?;
        let art = l.path.as_ref()?;
        let (shape, ..) = art.keyed_at(&l.keyframes, self.local_frame().unwrap_or(0));
        Some(shape.subpaths)
    }

    /// The selection tool's marking: with a path layer selected and a selection (what is selected
    /// and the area being drawn, which adds unless the tool takes away), the points of the layer's
    /// path inside it become the selected points, in place of those before. Not an undo step.
    pub(in crate::editor) fn mark_selected_points(&mut self) {
        let Some(i) = self.editable_path() else { return };
        if !self.has_selection() {
            return;
        }
        let mut sel = self.sel.area.clone().unwrap_or_default();
        if let Some(open) = &self.sel.open {
            sel.areas.push(Area { shape: open.shape.clone(), additive: open.additive });
        }
        let (Some(runs), Some(world)) = (self.shown_runs(i), self.drawing_layer_world(i)) else { return };
        let mut points = Vec::new();
        for (s, sub) in runs.iter().enumerate() {
            for (p, q) in sub.points.iter().enumerate() {
                if sel.contains(world.apply(q.at)) {
                    points.push((s, p));
                }
            }
        }
        if self.selected_on(i) != points.as_slice() {
            self.select_points(i, points);
            self.changed();
        }
    }

    /// The box round the selected layer's selected points while the transform tool edits them
    /// (a selection, a path layer, two or more of its points selected): kept while the path is as
    /// it left it, else made again round them.
    pub(super) fn points_framed(&mut self) -> Option<Framed> {
        let found = self.points_target();
        let Some(PointsTarget { index: i, id, picked, runs }) = found else {
            self.xf.points = None;
            return None;
        };
        let kept = self
            .xf
            .points
            .as_ref()
            .filter(|b| b.layer == id && b.points == picked && b.left == runs)
            .map(|b| (b.bounds, b.transform, b.distortion));
        let (bounds, mut transform, distortion) = match kept {
            Some(k) => k,
            None => {
                let anchors: Vec<Vec2> =
                    picked.iter().filter_map(|(s, p)| runs.get(*s)?.points.get(*p).map(|q| q.at)).collect();
                let b = aabb(&anchors);
                if anchors.len() < FEWEST_POINTS || !b.iter().all(|v| v.is_finite()) {
                    self.xf.points = None;
                    return None;
                }
                let t = Transform { auto_pivot: false, ..Transform::still_at(middle(b)) };
                self.xf.points = Some(PointsBox {
                    layer: id,
                    points: picked,
                    bounds: b,
                    transform: t,
                    distortion: Distortion::default(),
                    saved: runs.clone(),
                    left: runs,
                });
                (b, t, Distortion::default())
            }
        };
        // bent: the box round where the bend takes the box
        let bounds = if distortion.is_flat() { bounds } else { distortion.reach(bounds) };
        // without the temporary pivot it turns and scales about its middle
        if !self.sel.temporary_pivot {
            transform = transform.with_pivot(middle(bounds));
        }
        let parent = self.drawing_layer_world(i)?.then(self.view.to_screen());
        Some(Framed {
            bounds,
            pivot: transform.pivot_point(),
            parent,
            full: transform.matrix().then(parent),
            was: transform,
            lift: false,
            target: None,
            multi: false,
            points: true,
            cut: false,
            peg: false,
        })
    }

    /// The selected path layer whose selected points the transform tool edits: its index and id,
    /// the points, and its runs as they show.
    fn points_target(&self) -> Option<PointsTarget> {
        self.sel.area.as_ref()?;
        let Some(Target::Layer(i)) = self.transform_target() else { return None };
        let l = self.current_drawing()?.layers.get(i)?;
        if !l.is_path() {
            return None;
        }
        let picked = self.selected_on(i).to_vec();
        if picked.len() < FEWEST_POINTS {
            return None;
        }
        Some(PointsTarget { index: i, id: l.id, picked, runs: self.shown_runs(i)? })
    }

    /// Whether the transform tool edits the selected points now.
    pub fn transforms_points(&self) -> bool {
        self.tool == crate::editor::Tool::Pointer && self.points_target().is_some()
    }

    /// The layer whose points the box holds, left out of what snapping pulls to.
    pub(super) fn points_skip(&self) -> Vec<Id> {
        self.xf.points.as_ref().map(|b| vec![b.layer]).unwrap_or_default()
    }

    /// Keeps the box as moved to `t`, the path as it is now.
    pub(super) fn keep_points(&mut self, t: Transform) {
        let Some(id) = self.xf.points.as_ref().map(|b| b.layer) else { return };
        let runs = self
            .current_drawing()
            .and_then(|d| d.layers.iter().position(|l| l.id == id))
            .and_then(|i| self.shown_runs(i));
        if let (Some(b), Some(runs)) = (self.xf.points.as_mut(), runs) {
            b.transform = t;
            b.left = runs;
        }
    }

    /// The box moved to `new` (from `_was`): each selected point (and its handles) written again
    /// from where the box found it (a moved pivot moves none).
    pub(super) fn apply_points(&mut self, _was: &Transform, new: &Transform, pivot_only: bool) {
        let Some(b) = self.xf.points.clone() else { return };
        if !pivot_only {
            self.place_points(&b, *new, b.distortion);
        }
        self.keep_points(*new);
    }

    /// The box bent by `d` (its move kept): the selected points written again.
    pub(super) fn bend_points(&mut self, d: Distortion) {
        let Some(b) = self.xf.points.clone() else { return };
        self.place_points(&b, b.transform, d);
        if let Some(pb) = self.xf.points.as_mut() {
            pb.distortion = d;
        }
        self.keep_points(b.transform);
    }

    /// The box's selected points where the box moved by `t` and bent by `dist` takes them from
    /// where it found them, their handles by where their ends go, keyed as the path tool's edits
    /// are. Whether anything changed.
    fn place_points(&mut self, b: &PointsBox, t: Transform, dist: Distortion) -> bool {
        let Some(i) = self.current_drawing().and_then(|dr| dr.layers.iter().position(|l| l.id == b.layer)) else {
            return false;
        };
        let (m, bounds) = (t.matrix(), b.bounds);
        let bent = tooncraft_engine::vector::cut::bent(
            &b.saved,
            |x: Vec2| m.apply(distorted(bounds, &dist, x)),
            !dist.warp.is_flat(),
        );
        let moved: Vec<(usize, usize, PathPoint)> =
            b.points.iter().filter_map(|&(s, p)| Some((s, p, *bent.get(s)?.points.get(p)?))).collect();
        let keying = self.opacity_keying();
        self.edit_layer(i, |l| crate::editor::path_tool::set_points(&keying, l, &moved))
    }

    /// Flips the selected points across (or up and down) the screen's line through the box's
    /// middle (its temporary pivot while that is on), their handles mirrored. One undo step.
    pub(super) fn flip_points(&mut self, across: bool) -> bool {
        let Some(f) = self.framed().filter(|f| f.points) else { return false };
        let Some(b) = self.xf.points.clone() else { return false };
        let Some(back) = f.parent.inverse() else { return false };
        let c = f.full.apply(f.pivot);
        let mirror = if across {
            Affine { a: -1.0, e: 2.0 * c.x, ..Affine::IDENTITY }
        } else {
            Affine { d: -1.0, f: 2.0 * c.y, ..Affine::IDENTITY }
        };
        let d = f.parent.then(mirror).then(back);
        let boxed = Transform { position: d.apply(f.was.position), ..flipped(f.was, f.parent, across) };
        self.step(Step::Flip, |e| {
            let changed = e.place_points(&b, boxed, b.distortion);
            e.points_settled(b.layer);
            e.keep_points(boxed);
            changed
        })
    }

    /// The transform tool put down, or another layer selected: when the box moved the points, the
    /// selection goes (the points with it).
    pub(in crate::editor) fn commit_points(&mut self) {
        self.commit_cut();
        self.xf.points_tap = None;
        if self.xf.points.take().is_some_and(|b| !b.transform.is_identity()) {
            self.clear_selection();
        }
    }

    /// After the points moved: the layer's pivot follows its content, and the groups holding it.
    pub(super) fn points_settled(&mut self, id: Id) {
        if let Some(l) = self.current_drawing_mut().and_then(|d| d.layers.iter_mut().find(|l| l.id == id)) {
            l.settle_pivot();
        }
        self.recentre_holders(id);
        self.forget_symbol_pictures();
    }
}

#[cfg(test)]
#[path = "points_tests.rs"]
mod tests;
