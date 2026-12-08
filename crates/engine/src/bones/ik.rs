//! IK: a bone given an IK target reaches its tail for the target bone's head, turning the bones
//! above it with it. Solved every frame over the keyed pose, never keyed itself.
//!
//! The chain is the bone and its parents up to (not taking in) one with another child IK follows
//! or one IK leaves alone; its top bone's head stays put. The chain is solved by reaching from the
//! target back to the top and from the top out to the target in turn (each bone keeping its
//! length), up to [`ITERATIONS`] times or until the tail is within the tolerance. A target out of
//! reach lengthens the bones as far as their Max IK Stretching lets them, sharing what is missing
//! by how much each may stretch; rotation limits hold each bone in on both passes.

use std::f32::consts::PI;

use super::Bones;
use super::pose::{Local, Placed, limited, place};
use crate::geom::Vec2;

/// The most reaching back and out a chain gets in a frame.
pub const ITERATIONS: usize = 40;
/// How near the tail has to come to the target, in the host's pixels; nearer on a clip whose
/// shorter side is at most `SMALL_SIDE`.
pub const TOLERANCE: f32 = 0.1;
pub const SMALL_TOLERANCE: f32 = 0.02;
pub const SMALL_SIDE: u32 = 31;
/// A chain that can't reach even stretched aims this many times its longest reach out, so it lies
/// straight toward the target.
const FAR_AIM: f32 = 2.0;
/// A chain with rotation limits caught short is nudged: its top bone turned this much more each
/// time (radians), up to `MOST_NUDGES` times, `NUDGE_GAP` reaches apart, when it stops getting
/// nearer (by less than `STALL` of its end bone's length while still `AWAY` of it from the target).
const NUDGE: f32 = 0.2;
const MOST_NUDGES: u32 = 30;
const NUDGE_GAP: usize = 3;
const STALL: f32 = 0.01;
const AWAY: f32 = 0.05;
/// Reaches after the nearest one before a target nearer the top than the tail ever came is
/// moved out to where the tail can come.
const INNER_WAIT: usize = 11;

/// How near the tail has to come on a clip of `size` pixels.
pub fn tolerance((w, h): (u32, u32)) -> f32 {
    if w.min(h) <= SMALL_SIDE { SMALL_TOLERANCE } else { TOLERANCE }
}

/// How many children of each bone IK follows (those it doesn't leave alone).
pub fn ik_children(rig: &Bones) -> Vec<usize> {
    let mut counts = vec![0; rig.bones.len()];
    for (i, b) in rig.bones.iter().enumerate() {
        if let Some(c) = b.parent_index(i).and_then(|p| counts.get_mut(p))
            && !b.constraints.ignored_by_ik
        {
            *c += 1;
        }
    }
    counts
}

/// The chain bone `end` turns, top first: `end` and its parents up to one with more than one
/// child IK follows, or that IK leaves alone (neither taken in).
pub fn chain(rig: &Bones, end: usize) -> Vec<usize> {
    let counts = ik_children(rig);
    let mut out = vec![end];
    let mut at = end;
    while let Some(p) = rig.bones.get(at).and_then(|b| b.parent_index(at)) {
        let stop = counts.get(p).is_none_or(|c| *c > 1) || rig.bones.get(p).is_none_or(|b| b.constraints.ignored_by_ik);
        if stop {
            break;
        }
        out.push(p);
        at = p;
    }
    out.reverse();
    out
}

/// The bones whose IK target lies on their own chain (the target a descendant of the chain's top,
/// or the top itself): reaching for it moves it.
pub fn feedback_loops(rig: &Bones) -> Vec<usize> {
    let n = rig.bones.len();
    let below = |top: usize, mut b: usize| loop {
        if b == top {
            return true;
        }
        match rig.bones.get(b).and_then(|x| x.parent_index(b)) {
            Some(p) => b = p,
            None => return false,
        }
    };
    (0..n)
        .filter(|&e| {
            let Some(t) = rig.bones.get(e).and_then(|b| b.ik_target_index(e, n)) else { return false };
            chain(rig, e).first().is_some_and(|&top| below(top, t))
        })
        .collect()
}

fn dir(a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    Vec2::new(c, s)
}

fn angle(v: Vec2) -> f32 {
    v.y.atan2(v.x)
}

/// Solves every IK chain of `rig` over `posed` (each bone's place as keyed; `locals` its keyed
/// values, limits applied), one after another in the order of their end bones: each chain's
/// bones placed as solved, and every bone below them that no chain placed put back on its parent.
pub fn solve(rig: &Bones, posed: &mut [Placed], locals: &[Local], tolerance: f32) {
    let n = rig.bones.len();
    let mut set = vec![false; n];
    for end in 0..n {
        let Some(target) = rig.bones.get(end).and_then(|b| b.ik_target_index(end, n)) else { continue };
        let Some(goal) = posed.get(target).map(|p| p.head) else { continue };
        let links = chain(rig, end);
        solve_chain(rig, &links, goal, posed, tolerance);
        for &i in &links {
            if let Some(s) = set.get_mut(i) {
                *s = true;
            }
        }
        // the bones under the chain follow it
        let from = links.first().copied().unwrap_or(n);
        for i in from..n {
            if set.get(i).copied().unwrap_or(true) {
                continue;
            }
            let (Some(b), Some(local)) = (rig.bones.get(i), locals.get(i)) else { continue };
            let p = place(b, i, *local, posed);
            if let Some(slot) = posed.get_mut(i) {
                *slot = p;
            }
        }
    }
}

/// The chain `links` (top first) solved to reach `goal` with its end bone's tail.
fn solve_chain(rig: &Bones, links: &[usize], goal: Vec2, posed: &mut [Placed], tolerance: f32) {
    let n = links.len();
    let Some(&top) = links.first() else { return };
    let bone = |k: usize| links.get(k).and_then(|&i| rig.bones.get(i));
    let at = |k: usize| links.get(k).and_then(|&i| posed.get(i)).copied();
    let Some(first) = at(0) else { return };
    let mut heads: Vec<Vec2> = (0..n).map(|k| at(k).map_or(first.head, |p| p.head)).collect();
    let mut angles: Vec<f32> = (0..n).map(|k| at(k).map_or(0.0, |p| p.rotation)).collect();
    let mut lengths: Vec<f32> = (0..n).map(|k| at(k).map_or(0.0, |p| p.length)).collect();
    // each bone as the stretch from its head to the next one's (the end bone as itself), with the
    // turn between that stretch and the bone
    let mut segs: Vec<f32> = Vec::with_capacity(n);
    let mut offsets: Vec<f32> = Vec::with_capacity(n);
    for k in 0..n {
        match heads.get(k + 1) {
            Some(&next) => {
                let d = next - heads.get(k).copied().unwrap_or(next);
                segs.push(d.length());
                offsets.push(super::pose::wrap(angle(d) - angles.get(k).copied().unwrap_or(0.0)));
            }
            None => {
                segs.push(lengths.get(k).copied().unwrap_or(0.0));
                offsets.push(0.0);
            }
        }
    }
    let anchor = first.head;
    let stretch = |k: usize| bone(k).map_or(1.0, |b| b.constraints.max_ik_stretching);
    let reach: f32 = segs.iter().sum();
    let most: f32 = segs.iter().enumerate().map(|(k, s)| s * stretch(k).max(1.0)).sum();
    let far = anchor.distance(goal);
    let limits = |k: usize| bone(k).and_then(|b| b.constraints.limits);
    let any_limits = (0..n).any(|k| limits(k).is_some());
    if far > reach && most > reach {
        // out of reach: each bone stretched by its share of what is missing
        let extra = (far - reach).min(most - reach);
        for k in 0..n {
            let f = 1.0 + extra * (stretch(k) - 1.0) / (most - reach);
            if let (Some(s), Some(l)) = (segs.get_mut(k), lengths.get_mut(k)) {
                *s *= f;
                *l *= f;
            }
        }
        if n == 1 && !any_limits {
            // one bone: laid straight at the target
            if let Some(p) = posed.get_mut(top) {
                p.rotation = angle(goal - anchor);
                p.length = lengths.first().copied().unwrap_or(p.length);
            }
            return;
        }
    }
    let mut aim =
        if far > most { anchor + (goal - anchor).normalized_or(Vec2::new(1.0, 0.0)) * (FAR_AIM * most) } else { goal };
    let end_length = lengths.last().copied().unwrap_or(0.0).abs();
    let seg = |k: usize, segs: &[f32]| segs.get(k).copied().unwrap_or(0.0);
    let off = |k: usize| offsets.get(k).copied().unwrap_or(0.0);
    let tail = |heads: &[Vec2], angles: &[f32], segs: &[f32]| {
        heads.last().copied().unwrap_or(anchor) + dir(angles.last().copied().unwrap_or(0.0)) * seg(n - 1, segs)
    };
    // the rotation the top bone's parent gives it (none past an independent rotation)
    let above = bone(0)
        .filter(|b| !b.constraints.independent_rotation)
        .and_then(|b| b.parent_index(top))
        .and_then(|p| posed.get(p))
        .map_or(0.0, |p| p.rotation);
    let rest_turn = |k: usize| bone(k).map_or(0.0, |b| b.rotation);
    let mut best = (f32::INFINITY, heads.clone(), angles.clone());
    let mut best_at = 0;
    let mut nudges = 0u32;
    let mut nudged_at: Option<usize> = None;
    let mut side: Option<f32> = None;
    let mut nearest_reach = f32::INFINITY;
    let mut moved_in = false;
    for it in 0..ITERATIONS {
        let effector = tail(&heads, &angles, &segs);
        let err = effector.distance(aim);
        if err < tolerance {
            break;
        }
        let mut nudge = 0.0;
        if any_limits {
            nearest_reach = nearest_reach.min(effector.distance(anchor));
            let stalled = err >= best.0 || (best.0 - err < STALL * end_length && err > AWAY * end_length);
            if err < best.0 {
                best = (err, heads.clone(), angles.clone());
                best_at = it;
            }
            if !moved_in && it >= best_at + INNER_WAIT && aim.distance(anchor) < nearest_reach {
                aim = anchor + (aim - anchor).normalized_or(Vec2::new(1.0, 0.0)) * nearest_reach;
                moved_in = true;
            }
            if stalled && nudges < MOST_NUDGES && nudged_at.is_none_or(|t| it >= t + NUDGE_GAP) {
                nudges += 1;
                nudged_at = Some(it);
                let s = *side.get_or_insert(if (effector - anchor).cross(aim - anchor) >= 0.0 { 1.0 } else { -1.0 });
                nudge = s * NUDGE * nudges as f32;
            }
        }
        // back from the target to the top
        let mut p = aim;
        for k in (0..n).rev() {
            let Some(&old) = heads.get(k) else { continue };
            let toward = (old - p).normalized_or(dir(angles.get(k).copied().unwrap_or(0.0) + off(k) + PI));
            let mut head = p + toward * seg(k, &segs);
            let mut a = angle(p - head) - off(k);
            if k + 1 < n
                && let Some(lim) = limits(k)
            {
                let base = angles.get(k + 1).copied().unwrap_or(0.0) - rest_turn(k + 1);
                a = limited(a, base, lim);
                head = p - dir(a + off(k)) * seg(k, &segs);
            }
            if let (Some(h), Some(r)) = (heads.get_mut(k), angles.get_mut(k)) {
                (*h, *r) = (head, a);
            }
            p = head;
        }
        // out from the top to the target
        if let Some(h) = heads.first_mut() {
            *h = anchor;
        }
        for k in 0..n {
            let head = heads.get(k).copied().unwrap_or(anchor);
            let next = heads.get(k + 1).copied().unwrap_or(aim);
            let mut a = angle(next - head) - off(k);
            if k == 0 {
                a += nudge;
            }
            if let Some(lim) = limits(k) {
                let parent = if k == 0 { above } else { angles.get(k - 1).copied().unwrap_or(0.0) };
                let parent = if bone(k).is_some_and(|b| b.constraints.independent_rotation) { 0.0 } else { parent };
                a = limited(a, parent + rest_turn(k), lim);
            }
            if let Some(r) = angles.get_mut(k) {
                *r = a;
            }
            if let Some(h) = heads.get_mut(k + 1) {
                *h = head + dir(a + off(k)) * seg(k, &segs);
            }
        }
    }
    if any_limits && tail(&heads, &angles, &segs).distance(aim) > best.0 {
        (heads, angles) = (best.1, best.2);
    }
    for (k, &i) in links.iter().enumerate() {
        if let (Some(p), Some(&head), Some(&a), Some(&l)) =
            (posed.get_mut(i), heads.get(k), angles.get(k), lengths.get(k))
        {
            *p = Placed { head, rotation: a, length: l };
        }
    }
}
