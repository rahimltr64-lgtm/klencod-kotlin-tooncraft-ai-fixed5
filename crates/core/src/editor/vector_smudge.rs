//! The smudge tool on vector content: a vector layer's shapes, or a vector group's path layers (the
//! group chosen, or a path layer in it), pushed along the way the brush goes (see
//! [`tooncraft_engine::vector::smudge`]). The brush lays its stamps as it would paint (its size,
//! spacing and smoothing); each time at least two more have been laid since the last push, the
//! points near the newest are pushed along the way from the stamp pushed last to it, by the
//! brush's strength. In a group every path layer that isn't locked is pushed (what is in a hidden
//! group left out); with Settings' Only Smudge Selected Path Layers, unless the group itself is
//! chosen, only the path layers selected. A path layer whose points are keyed is left as it is. A
//! stroke is one undo step.

use tooncraft_engine::brush::stroke::Colours;
use tooncraft_engine::brush::{Sample, StrokeBuilder};
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::groups;
use tooncraft_engine::project::{DrawingLayer, Id};
use tooncraft_engine::vector::smudge::push;

use super::{Editor, Snapshot, Step};

/// A smudge stroke over vector content under way.
pub(crate) struct VectorSmudge {
    builder: StrokeBuilder,
    /// The stamps laid so far: each one's middle (canvas pixels) and size (its narrower side).
    marks: Vec<(Vec2, f32)>,
    /// The stamp the last push went to (none before the first batch).
    last: Option<usize>,
    /// The layers pushed: each one's id, the map from the canvas into its own space and how much
    /// that map scales.
    targets: Vec<(Id, Affine, f32)>,
    strength: f32,
    before: Snapshot,
    changed: bool,
}

/// What the smudge pushes in group `g` of `layers`: every path layer in it at any depth that isn't
/// locked (hidden ones too; what is inside a hidden group left out); with Only Smudge Selected
/// Path Layers (`only`: the layers selected), unless the group itself is selected, only the
/// selected path layers.
pub(super) fn smudged_in_group(layers: &[DrawingLayer], g: usize, only: Option<&[Id]>) -> Vec<usize> {
    let chosen = |k: usize| layers.get(k).is_some_and(|l| only.is_some_and(|ids| ids.contains(&l.id)));
    let whole = only.is_none() || chosen(g);
    let mut out = Vec::new();
    let mut k = g + 1;
    let end = groups::block_end(layers, g);
    while k < end {
        let Some(l) = layers.get(k) else { break };
        if l.is_group() {
            k = if l.visible { k + 1 } else { groups::block_end(layers, k) };
            continue;
        }
        if l.is_path() && !l.locked && (whole || chosen(k)) && !super::paths::points_keyed(l) {
            out.push(k);
        }
        k += 1;
    }
    out
}

impl Editor {
    /// The layers (of the current drawing) a smudge stroke would push now: the chosen vector
    /// layer's shapes, or a vector group's path layers (see [`smudged_in_group`]); none when the
    /// chosen layer holds no vectors, or nothing there can be pushed.
    pub(super) fn vector_smudge_targets(&self) -> Option<Vec<usize>> {
        let row = self.clip()?.layers.get(self.layer)?;
        if !row.visible || row.locked || !row.holds_drawings() || row.sound {
            return None;
        }
        let d = self.current_drawing()?;
        let k = self.selected_drawing_layer();
        let l = d.layers.get(k)?;
        if l.vector.is_some() {
            return (l.visible && !l.locked).then(|| vec![k]);
        }
        let g = if l.is_group() && d.is_vector_group(k) {
            k
        } else if l.is_path() {
            groups::parent(&d.layers, k).filter(|g| d.layers.get(*g).is_some_and(DrawingLayer::is_group))?
        } else {
            return None;
        };
        let mut chosen = self.secondary_layers.clone();
        chosen.push(l.id);
        let only = self.only_smudge_paths.then_some(chosen.as_slice());
        let targets = smudged_in_group(&d.layers, g, only);
        (!targets.is_empty()).then_some(targets)
    }

    /// A smudge stroke goes down at screen point `at` on vector content (`targets`, from
    /// [`Editor::vector_smudge_targets`]).
    pub(super) fn vector_smudge_begin(&mut self, at: Vec2, pressure: f32, targets: Vec<usize>) -> bool {
        let mut maps = Vec::with_capacity(targets.len());
        for k in targets {
            let Some(id) = self.current_drawing().and_then(|d| d.layers.get(k)).map(|l| l.id) else { continue };
            let Some(world) = self.drawing_layer_world(k) else { continue };
            let Some(back) = world.inverse() else { continue };
            maps.push((id, back, back.scale_factor()));
        }
        if maps.is_empty() {
            return false;
        }
        let brush = self.stroke_brush();
        let size = brush.size_px(self.brush_size());
        let colours = Colours { primary: self.colour, secondary: self.secondary };
        self.strokes = self.strokes.wrapping_add(1);
        let builder = StrokeBuilder::new(&brush, size, colours, self.strokes).by_finger(self.finger);
        self.vsmudge = Some(Box::new(VectorSmudge {
            builder,
            marks: Vec::new(),
            last: None,
            targets: maps,
            strength: self.brush_strength(),
            before: self.snapshot(),
            changed: false,
        }));
        self.vector_smudge_to(at, pressure);
        true
    }

    pub(super) fn vector_smudging(&self) -> bool {
        self.vsmudge.is_some()
    }

    /// The smudge stroke goes on to screen point `at`: its new stamps laid, and the points pushed
    /// once at least two have come since the last push.
    pub(super) fn vector_smudge_to(&mut self, at: Vec2, pressure: f32) {
        let Some(p) = self.view.screen_to_canvas(at) else { return };
        let time = self.pen_time;
        let Some(vs) = self.vsmudge.as_mut() else { return };
        let dabs = vs.builder.add(Sample { time, ..Sample::new(p.x, p.y, pressure) });
        for d in dabs.iter().filter(|d| !d.second) {
            let size = 2.0 * d.radius * d.aspect.clamp(0.0, 1.0);
            vs.marks.push((Vec2::new(d.x, d.y), size));
        }
        self.vector_smudge_push();
    }

    /// Pushes the points from the stamp pushed last to the newest, once at least two have come
    /// since (the first batch only marks where the pushes start).
    fn vector_smudge_push(&mut self) {
        let Some(vs) = self.vsmudge.as_mut() else { return };
        let Some(newest) = vs.marks.len().checked_sub(1) else { return };
        let Some(last) = vs.last else {
            vs.last = Some(newest);
            return;
        };
        if newest < last + 2 {
            return;
        }
        let (Some(&(to, size)), Some(&(from, _))) = (vs.marks.get(newest), vs.marks.get(last)) else { return };
        vs.last = Some(newest);
        let strength = vs.strength;
        let targets = vs.targets.clone();
        let mut moved = false;
        if let Some(d) = self.current_drawing_mut() {
            for (id, back, scale) in targets {
                let Some(l) = d.layers.iter_mut().find(|l| l.id == id) else { continue };
                let (centre, step, reach) = (back.apply(to), back.apply(to) - back.apply(from), size * scale);
                let mut any = false;
                if let Some(art) = l.vector.as_mut() {
                    for shape in &mut art.shapes {
                        any |= push(&mut shape.subpaths, centre, step, reach, strength);
                    }
                } else if let Some(path) = l.path.as_mut() {
                    any = push(&mut path.shape.subpaths, centre, step, reach, strength);
                }
                if any {
                    l.redraw();
                    moved = true;
                }
            }
        }
        if moved {
            if let Some(vs) = self.vsmudge.as_mut() {
                vs.changed = true;
            }
            self.changed();
        }
    }

    /// The smudge stroke lifts: one undo step if it moved anything.
    pub(super) fn vector_smudge_end(&mut self) {
        let Some(mut vs) = self.vsmudge.take() else { return };
        let tail = vs.builder.finish();
        let more = tail.iter().filter(|d| !d.second).count();
        for d in tail.iter().filter(|d| !d.second) {
            vs.marks.push((Vec2::new(d.x, d.y), 2.0 * d.radius * d.aspect.clamp(0.0, 1.0)));
        }
        self.vsmudge = Some(vs);
        if more > 0 {
            self.vector_smudge_push();
        }
        let Some(vs) = self.vsmudge.take() else { return };
        if vs.changed {
            self.record_step(Step::SmudgeStroke, vs.before);
        }
        self.changed();
    }

    /// The smudge stroke is called off: what it pushed goes back.
    pub(super) fn vector_smudge_cancel(&mut self) {
        if let Some(vs) = self.vsmudge.take() {
            if vs.changed {
                self.restore(vs.before);
            }
            self.changed();
        }
    }
}

#[cfg(test)]
#[path = "vector_smudge_tests.rs"]
mod tests;
