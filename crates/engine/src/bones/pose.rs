//! Where a rig's bones are: at rest, and at a frame of the host layer (their keys, held in by
//! their rotation limits), each placed in the host layer's space from its parent's place; and
//! each bone's map from where it rests to where it is, which bends what it pulls.

use std::f32::consts::{PI, TAU};

use super::{Bone, Bones, LENGTH, ROTATION, X, Y, channel, ik};
use crate::geom::{Affine, Vec2};
use crate::keyframes::Keyframes;

/// A bone placed in the host layer's space: its head, its rotation (radians, clockwise on the
/// y-down canvas) and its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub head: Vec2,
    pub rotation: f32,
    pub length: f32,
}

impl Placed {
    /// The bone's frame: `(u, v)` goes `u` lengths along the bone from its head and `v` pixels
    /// square to it.
    pub fn frame(&self) -> Affine {
        let (s, c) = self.rotation.sin_cos();
        Affine { a: c * self.length, b: s * self.length, c: -s, d: c, e: self.head.x, f: self.head.y }
    }

    /// Where its tail is.
    pub fn tail(&self) -> Vec2 {
        let (s, c) = self.rotation.sin_cos();
        self.head + Vec2::new(c, s) * self.length
    }
}

/// A bone's own values, in its parent's frame (as its rest values are kept).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub position: Vec2,
    pub rotation: f32,
    pub length: f32,
}

impl Local {
    /// Its rest values.
    pub fn rest(b: &Bone) -> Local {
        Local { position: b.position, rotation: b.rotation, length: b.length }
    }

    /// Its values at frame `frame` of the host layer: each keyed one from its keys, the others
    /// at rest (keys hold the values themselves, not changes to the rest values).
    pub fn at(b: &Bone, i: usize, keys: &Keyframes, frame: i64) -> Local {
        let at = |name: &str, rest: f32| keys.float_at(&channel(name, i), frame).unwrap_or(rest);
        Local {
            position: Vec2::new(at(X, b.position.x), at(Y, b.position.y)),
            rotation: at(ROTATION, b.rotation),
            length: at(LENGTH, b.length),
        }
    }
}

/// `a` turned into `[−π, π)`.
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Rotation `rotation` held within limits `(min, max)` of the rest rotation `rest`: one outside
/// them, and outside their arc a whole turn round, goes to the nearer end (the upper on a tie).
pub fn limited(rotation: f32, rest: f32, (min, max): (f32, f32)) -> f32 {
    let (lo, hi) = (rest + min, rest + min.max(max));
    if (lo..=hi).contains(&rotation) || (rotation - lo).rem_euclid(TAU) <= hi - lo {
        return rotation;
    }
    if wrap(rotation - lo).abs() < wrap(rotation - hi).abs() { lo } else { hi }
}

/// Bone `i` (`b`) placed from its values `local`, the bones before it placed in `placed`: on its
/// parent's frame, turning with it unless its rotation is independent; else where its values say.
pub fn place(b: &Bone, i: usize, local: Local, placed: &[Placed]) -> Placed {
    match b.parent_index(i).and_then(|p| placed.get(p)) {
        Some(parent) => Placed {
            head: parent.frame().apply(local.position),
            rotation: local.rotation + if b.constraints.independent_rotation { 0.0 } else { parent.rotation },
            length: local.length,
        },
        None => Placed { head: local.position, rotation: local.rotation, length: local.length },
    }
}

/// Each bone's values at frame `frame` of the host layer, its rotation held in its limits.
fn limited_locals(rig: &Bones, keys: &Keyframes, frame: i64) -> Vec<Local> {
    rig.bones
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let mut local = Local::at(b, i, keys, frame);
            if let Some(limits) = b.constraints.limits {
                local.rotation = limited(local.rotation, b.rotation, limits);
            }
            local
        })
        .collect()
}

/// Every bone placed as its keys put it at frame `frame` (held in by its limits, each on its
/// parent so placed), before IK reaches for anything.
pub fn keyed(rig: &Bones, keys: &Keyframes, frame: i64) -> Vec<Placed> {
    let locals = limited_locals(rig, keys, frame);
    placed_all(rig, |i, b| locals.get(i).copied().unwrap_or_else(|| Local::rest(b)))
}

/// Every bone of `rig` placed from the values `local` gives it, in order.
fn placed_all(rig: &Bones, local: impl Fn(usize, &Bone) -> Local) -> Vec<Placed> {
    let mut placed = Vec::with_capacity(rig.bones.len());
    for (i, b) in rig.bones.iter().enumerate() {
        let p = place(b, i, local(i, b), &placed);
        placed.push(p);
    }
    placed
}

/// A rig's bones at rest and as posed, and what each one's pull does.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub rest: Vec<Placed>,
    pub posed: Vec<Placed>,
    /// Each bone's map from where it rests to where it is (its posed frame after the inverse of
    /// its rest frame); none for a bone resting with no length, which pulls nothing.
    pub skinning: Vec<Option<Affine>>,
    /// The longest rest length, which the pulls' distances are measured against.
    pub longest: f32,
}

impl Pose {
    /// The rig at rest (as the bone tool shows it with effects hidden): posed where it rests.
    pub fn rest(rig: &Bones) -> Pose {
        let rest = placed_all(rig, |_, b| Local::rest(b));
        Pose::of(rig, rest.clone(), rest)
    }

    /// The rig at frame `frame` of the host layer, keyed by `keys` (the effect's): each bone's
    /// keyed values, its rotation held in its limits, placed on its parent as posed, then its IK
    /// chains solved (to the usual tolerance).
    pub fn at(rig: &Bones, keys: &Keyframes, frame: i64) -> Pose {
        Pose::at_within(rig, keys, frame, ik::TOLERANCE)
    }

    /// [`Pose::at`] with IK reaching to within `tolerance` pixels.
    pub fn at_within(rig: &Bones, keys: &Keyframes, frame: i64, tolerance: f32) -> Pose {
        let rest = placed_all(rig, |_, b| Local::rest(b));
        let locals = limited_locals(rig, keys, frame);
        let mut posed = placed_all(rig, |i, b| locals.get(i).copied().unwrap_or_else(|| Local::rest(b)));
        ik::solve(rig, &mut posed, &locals, tolerance);
        Pose::of(rig, rest, posed)
    }

    fn of(rig: &Bones, rest: Vec<Placed>, posed: Vec<Placed>) -> Pose {
        let skinning = rest
            .iter()
            .zip(&posed)
            .map(|(r, p)| r.frame().inverse().map(|back| back.then(p.frame())).filter(|m| m.is_finite()))
            .collect();
        Pose { rest, posed, skinning, longest: rig.longest() }
    }
}
