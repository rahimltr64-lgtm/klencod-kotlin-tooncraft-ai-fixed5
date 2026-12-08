//! The Perspective effect on the canvas: with a Perspective effect selected in the Effects card the
//! transform tool is in Perspective mode on it, showing the quad its corners make (where its keys
//! put them at the frame) over the layer, with a handle at each corner and in the middle of each
//! side.
//!
//! A corner's handle goes where the finger is (snapped with the magnet on); a side's handle moves
//! both corners of that side by as much as their middle moved. A quad that would fold over itself
//! (or go flat) isn't taken. Every change turns effects on and shows the effect, and goes through
//! the keyframe rules for each corner's two channels: a channel with keys gets a key at the frame,
//! every one does in keyframe mode with Automatically Add Keyframes on, else the plain offsets
//! change. Each press is one undo step. Bones never move it.
//!
//! Picking Perspective mode on a layer without a selection selects its Perspective effect, or asks
//! whether to add one (or, on a pixel layer, to bend its pixels once instead).

use crate::editor::Step;
use tooncraft_engine::distort::{CORNERS, Perspective};
use tooncraft_engine::effects::{EffectKind, perspective};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::KeyValue;

use super::transform::{GizmoPoint, HANDLE, SNAP_DISTANCE, ScalingMode, Targets, TransformGizmo, guide_x, guide_y};
use super::warp_effect::WarpHost;
use super::{Editor, Snapshot, Tool};

/// A press reaches a handle this far round it (interface units).
const HIT_PADDING: f32 = 12.0;
/// A press moving less than this (interface units) is a tap.
const TAP_SLOP: f32 = 10.0;
/// Shown once a perspective effect has been added from the alert.
pub const ADDED_NOTICE: &str = "Added a perspective effect";

/// The handles, as places on the box (fractions): the corners and the sides' middles, going round
/// from the top left.
pub const HANDLES: [(f32, f32); 8] =
    [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (0.0, 0.5)];

/// The corners (in the offsets' order) handle `(u, v)` moves: its own, or its side's two.
pub(super) fn moved_by((u, v): (f32, f32)) -> Vec<usize> {
    (0..4)
        .filter(|&k| {
            let c = CORNERS.get(k).copied().unwrap_or(Vec2::ZERO);
            (u == 0.5 || c.x == u) && (v == 0.5 || c.y == v)
        })
        .collect()
}

/// Where handle `h` shows on `p`'s box (fractions): its corner, or the middle of its side's corners.
pub fn handle_at(p: &Perspective, h: (f32, f32)) -> Vec2 {
    let ks = moved_by(h);
    let n = ks.len().max(1) as f32;
    ks.iter().fold(Vec2::ZERO, |s, &k| s + p.corner(k)) * (1.0 / n)
}

/// `p` with handle `h` taken to `to` (fractions of the box): its corner there, or its side's two
/// corners moved by as much as their middle moved; none when the quad would fold or go flat.
pub fn moved(p: &Perspective, h: (f32, f32), to: Vec2) -> Option<Perspective> {
    let delta = to - handle_at(p, h);
    let mut out = *p;
    for k in moved_by(h) {
        if let Some(o) = out.offsets.get_mut(k) {
            *o = *o + delta;
        }
    }
    (out.offsets.iter().all(|o| o.is_finite()) && out.is_valid()).then_some(out)
}

#[derive(Clone, Debug)]
struct PerspectiveDrag {
    host: WarpHost,
    handle: (f32, f32),
    from: Vec2,
    moved: bool,
    before: Snapshot,
    start: Perspective,
}

/// The press under way on the Perspective effect.
#[derive(Clone, Debug, Default)]
pub(crate) struct PerspectiveEffectState {
    drag: Option<PerspectiveDrag>,
}

impl Editor {
    /// The Perspective effect the Effects card has selected on the layer shown (the selected
    /// drawing layer's, else its row's).
    pub(crate) fn perspective_host(&self) -> Option<WarpHost> {
        let id = self.effect_pick?;
        let holds = |row: bool| {
            self.effect_list(row)
                .is_some_and(|l| l.iter().any(|e| e.id == id && matches!(e.kind, EffectKind::Perspective(_))))
        };
        [false, true].into_iter().find(|&row| holds(row)).map(|row| WarpHost { row, effect: id })
    }

    /// Whether the transform tool works on the selected Perspective effect now.
    pub(super) fn perspective_effect_editing(&self) -> bool {
        self.tool == Tool::Pointer
            && self.xf.scaling == ScalingMode::Perspective
            && self.perspective_host().is_some()
            && !self.bends_paths()
            && self.selection_lift_target().is_none()
    }

    /// A Perspective effect was selected: what the selection lifted drops and the selection goes,
    /// the transform tool is picked in Perspective mode.
    pub(super) fn perspective_picked(&mut self) {
        if self.perspective_host().is_none() {
            return;
        }
        if self.has_selection() {
            self.clear_selection();
        }
        self.pick_tool(Tool::Pointer);
        self.xf.scaling = ScalingMode::Perspective;
        self.changed();
    }

    /// The perspective as the canvas shows it at the frame (its keys in; flat while it or effects
    /// are hidden).
    fn perspective_shown(&self, host: WarpHost) -> Option<Perspective> {
        let e = self.effect_list(host.row)?.iter().find(|e| e.id == host.effect)?;
        if !e.visible || !self.effects_shown() {
            return Some(Perspective::default());
        }
        match e.at(self.effect_frame(host.row)) {
            EffectKind::Perspective(p) => Some(p),
            _ => None,
        }
    }

    /// The gizmo while the transform tool works on the selected Perspective effect: the quad its
    /// corners make, a handle at each corner and side.
    pub(super) fn perspective_effect_gizmo(&self) -> Option<TransformGizmo> {
        let host = self.perspective_host()?;
        let p = self.perspective_shown(host)?;
        let b = self.warp_box(host)?;
        let to = self.warp_to_screen(host)?;
        let density = self.viewport.density.max(1e-3);
        let place = |q: Vec2| {
            let s = to.apply(Vec2::new(b[0] + q.x * (b[2] - b[0]), b[1] + q.y * (b[3] - b[1])));
            GizmoPoint { x: s.x / density, y: s.y / density }
        };
        let corners: Vec<GizmoPoint> = [0, 1, 3, 2].iter().map(|&k| place(p.corner(k))).collect();
        let handles = HANDLES.iter().map(|&h| place(handle_at(&p, h))).collect();
        let first = corners.first().copied().unwrap_or(GizmoPoint { x: 0.0, y: 0.0 });
        let guides = self
            .xf
            .guides
            .iter()
            .map(|(a, c)| super::transform::GizmoLine {
                x0: a.x / density,
                y0: a.y / density,
                x1: c.x / density,
                y1: c.y / density,
            })
            .collect();
        Some(TransformGizmo {
            corners,
            handles,
            stem: first,
            rotation: first,
            pivot: None,
            dimmed: false,
            guides,
            angle: None,
            path: Vec::new(),
            path_keys: Vec::new(),
            path_key_picked: None,
            path_knobs: Vec::new(),
            box_shown: true,
            rotation_shown: false,
            warp_points: Vec::new(),
            warp_lines: Vec::new(),
        })
    }

    // ---- presses ----

    pub(super) fn perspective_effect_pressing(&self) -> bool {
        self.pf.drag.is_some()
    }

    /// The transform tool goes down at screen point `at` on the selected Perspective effect: on a
    /// handle it takes it. False anywhere else.
    pub(super) fn perspective_effect_begin(&mut self, at: Vec2) -> bool {
        let Some(host) = self.perspective_host() else { return false };
        let editable = self.clip().and_then(|c| c.layers.get(self.layer)).is_some_and(|r| !r.locked && r.visible)
            && (host.row
                || self
                    .current_drawing()
                    .and_then(|d| d.layers.get(self.selected_drawing_layer()))
                    .is_some_and(|l| !l.locked && l.visible));
        if self.playing() || !editable {
            return false;
        }
        let (Some(p), Some(b), Some(to)) =
            (self.perspective_shown(host), self.warp_box(host), self.warp_to_screen(host))
        else {
            return false;
        };
        let reach = (HANDLE / 2.0 + HIT_PADDING) * self.reach_density();
        let screen = |q: Vec2| to.apply(Vec2::new(b[0] + q.x * (b[2] - b[0]), b[1] + q.y * (b[3] - b[1])));
        let Some(handle) = HANDLES
            .iter()
            .map(|&h| (h, screen(handle_at(&p, h))))
            .filter(|(_, s)| (at.x - s.x).abs() <= reach && (at.y - s.y).abs() <= reach)
            .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
            .map(|(h, _)| h)
        else {
            return false;
        };
        self.pf.drag =
            Some(PerspectiveDrag { host, handle, from: at, moved: false, before: self.snapshot(), start: p });
        self.changed();
        true
    }

    /// The press goes on to screen point `at`: the handle goes under the finger (snapped with the
    /// magnet on); each move starts again from the perspective as the press found it.
    pub(super) fn perspective_effect_to(&mut self, at: Vec2) {
        let density = self.viewport.density.max(1e-3);
        let Some(drag) = self.pf.drag.as_mut() else { return };
        if !drag.moved && at.distance(drag.from) < TAP_SLOP * density {
            return;
        }
        drag.moved = true;
        let drag = drag.clone();
        self.xf.guides.clear();
        let mut finger = at;
        if self.xf.snapping {
            let targets = self.snap_targets_beside();
            let reach = SNAP_DISTANCE * density;
            if let Some((d, t, _)) = Targets::nearest(&targets.xs, &[finger.x], reach) {
                finger.x += d;
                self.xf.guides.push(guide_x(finger.x, t, (finger.y, finger.y)));
            }
            if let Some((d, t, _)) = Targets::nearest(&targets.ys, &[finger.y], reach) {
                finger.y += d;
                self.xf.guides.push(guide_y(finger.y, t, (finger.x, finger.x)));
            }
        }
        let Some(now) = self.on_warp_box(drag.host, finger) else { return };
        let Some(p) = moved(&drag.start, drag.handle, now) else {
            self.changed();
            return;
        };
        self.project = drag.before.project.clone();
        self.write_perspective(drag.host, &p);
        self.changed();
    }

    /// The press ends: a drag becomes one undo step.
    pub(super) fn perspective_effect_end(&mut self) {
        let Some(drag) = self.pf.drag.take() else { return };
        self.xf.guides.clear();
        if drag.moved && self.project != drag.before.project {
            self.record_step(Step::Perspective, drag.before);
            self.merging = None;
        }
        self.changed();
    }

    /// The press is called off: the perspective goes back.
    pub(super) fn perspective_effect_cancel(&mut self) {
        if let Some(drag) = self.pf.drag.take() {
            self.xf.guides.clear();
            if drag.moved {
                self.restore(drag.before);
            }
            self.changed();
        }
    }

    /// Writes perspective `p` into the effect: the effect shown and effects turned on; each
    /// corner's channels keyed by the keyframe rules, else its plain offset.
    fn write_perspective(&mut self, host: WarpHost, p: &Perspective) -> bool {
        let local = self.effect_frame(host.row);
        let adds = self.auto_keys && self.keyframe_mode;
        let first = self.first_frame_key;
        let easing = self.default_easing.clone();
        self.effects_enabled = true;
        let Some(e) = self.effect_list_mut(host.row).and_then(|l| l.iter_mut().find(|e| e.id == host.effect)) else {
            return false;
        };
        e.visible = true;
        let EffectKind::Perspective(plain) = &e.kind else { return false };
        let rest = *plain;
        let mut out = rest;
        for (i, o) in p.offsets.iter().enumerate() {
            let was = rest.offsets.get(i).copied().unwrap_or(Vec2::ZERO);
            for (x, v, base) in [(true, o.x, was.x), (false, o.y, was.y)] {
                let id = perspective::channel(x, i);
                let keyed = e.keyframes.channel(&id).is_some_and(|c| !c.keys.is_empty());
                if keyed || adds {
                    let base = first.then_some(KeyValue::Float(base));
                    super::keys::key(&mut e.keyframes, &id, local, KeyValue::Float(v), &easing, base);
                } else if let Some(slot) = out.offsets.get_mut(i) {
                    if x {
                        slot.x = v;
                    } else {
                        slot.y = v;
                    }
                }
            }
        }
        e.kind = EffectKind::Perspective(out);
        true
    }

    /// Perspective mode picked with no selection: the layer's Perspective effect (the selected one,
    /// else its first) is selected; without one the alert asks what to do. Whether the mode is on.
    pub(super) fn pick_perspective_mode(&mut self) -> bool {
        let existing = self.effect_list(false).and_then(|l| {
            let found = || l.iter().filter(|e| matches!(e.kind, EffectKind::Perspective(_)));
            found().find(|e| Some(e.id) == self.effect_pick).or_else(|| found().next()).map(|e| e.id)
        });
        match existing {
            Some(id) => {
                self.set_effect_pick(Some(id));
                self.perspective_picked();
                true
            }
            None => {
                self.wf.asking = Some(ScalingMode::Perspective);
                self.changed();
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
