//! Changing a path's points one by one, as the path tool does: a curve split at a point of it
//! (its shape kept), and a path layer's per-point keys and corner radii moved along when its
//! points are renumbered (a point put in, taken out, or a run turned to start elsewhere).

use std::collections::BTreeMap;

use super::path::{PathPoint, Subpath};
use super::path_layer::{PathArt, corner_channel, point_channel};
use crate::geom::Vec2;
use crate::keyframes::Keyframes;

/// The four points of piece `i` of run `sub` (from point `i` to the next, a closed run's last piece
/// back to its first): its ends and handles (a missing handle at its end).
pub fn segment(sub: &Subpath, i: usize) -> Option<[Vec2; 4]> {
    let n = sub.points.len();
    let pieces = if sub.closed { n } else { n.saturating_sub(1) };
    if i >= pieces {
        return None;
    }
    let a = sub.points.get(i)?;
    let b = sub.points.get((i + 1) % n)?;
    Some([a.at, a.outward.unwrap_or(a.at), b.inward.unwrap_or(b.at), b.at])
}

/// Whether piece `i` of `sub` is straight (neither end bends it).
pub fn is_straight(sub: &Subpath, i: usize) -> bool {
    let n = sub.points.len().max(1);
    let (Some(a), Some(b)) = (sub.points.get(i), sub.points.get((i + 1) % n)) else { return true };
    a.outward.is_none() && b.inward.is_none()
}

/// `sub` with a point put in on piece `i` at `t` (0..1 of its curve), the curve keeping its
/// shape: the new point comes right after point `i`, its handles and its neighbours' cut to the
/// two halves; on a straight piece it has none. None for a piece it hasn't.
pub fn split(sub: &Subpath, i: usize, t: f32) -> Option<Subpath> {
    let [p0, p1, p2, p3] = segment(sub, i)?;
    let t = t.clamp(0.0, 1.0);
    let n = sub.points.len();
    let mut out = sub.clone();
    if is_straight(sub, i) {
        out.points.insert(i + 1, PathPoint { at: p0.lerp(p3, t), inward: None, outward: None });
        return Some(out);
    }
    let (q0, q1, q2) = (p0.lerp(p1, t), p1.lerp(p2, t), p2.lerp(p3, t));
    let (r0, r1) = (q0.lerp(q1, t), q1.lerp(q2, t));
    let at = r0.lerp(r1, t);
    if let Some(a) = out.points.get_mut(i) {
        a.outward = Some(q0);
    }
    if let Some(b) = out.points.get_mut((i + 1) % n) {
        b.inward = Some(q2);
    }
    out.points.insert(i + 1, PathPoint { at, inward: Some(r0), outward: Some(r1) });
    Some(out)
}

/// Renumbers path layer `art`'s points' own keys (in `keys`) and corner radii: each `(run, point)`
/// goes where `to` says, or is dropped.
pub fn renumber(art: &mut PathArt, keys: &mut Keyframes, to: impl Fn(usize, usize) -> Option<(usize, usize)>) {
    let corners = std::mem::take(&mut art.corners);
    art.corners = corners.into_iter().filter_map(|((s, p), r)| Some((to(s, p)?, r))).collect::<BTreeMap<_, _>>();
    let mut kept = Vec::with_capacity(keys.channels.len());
    for mut c in std::mem::take(&mut keys.channels) {
        let renamed = if let Some((s, p)) = point_index(&c.id, "cp") {
            to(s, p).map(|(s, p)| point_channel(s, p))
        } else if let Some((s, p)) = point_index(&c.id, "cr") {
            to(s, p).map(|(s, p)| corner_channel(s, p))
        } else {
            Some(c.id.clone())
        };
        if let Some(id) = renamed {
            c.id = id;
            kept.push(c);
        }
    }
    keys.channels = kept;
}

/// The run and point a channel id of the form `<prefix>,run,point` names.
pub fn point_index(id: &str, prefix: &str) -> Option<(usize, usize)> {
    let rest = id.strip_prefix(prefix)?.strip_prefix(',')?;
    let (s, p) = rest.split_once(',')?;
    Some((s.parse().ok()?, p.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframes::{Channel, KeyValue};
    use crate::vector::path::cubic;

    fn curve() -> Subpath {
        Subpath {
            points: vec![
                PathPoint { at: Vec2::new(0.0, 0.0), inward: None, outward: Some(Vec2::new(0.0, 50.0)) },
                PathPoint { at: Vec2::new(100.0, 0.0), inward: Some(Vec2::new(100.0, 50.0)), outward: None },
                PathPoint::corner(100.0, 100.0),
            ],
            closed: false,
        }
    }

    #[test]
    fn splitting_a_curve_keeps_its_shape() {
        let before = curve();
        let after = split(&before, 0, 0.5).unwrap();
        assert_eq!(after.points.len(), 4);
        let [a, b, c, d] = segment(&before, 0).unwrap();
        let mid = after.points[1].at;
        assert!(mid.distance(cubic(a, b, c, d, 0.5)) < 1e-4);
        // each half runs along the old curve
        let [e, f, g, h] = segment(&after, 0).unwrap();
        assert!(cubic(e, f, g, h, 0.5).distance(cubic(a, b, c, d, 0.25)) < 1e-3);
        let [e, f, g, h] = segment(&after, 1).unwrap();
        assert!(cubic(e, f, g, h, 0.5).distance(cubic(a, b, c, d, 0.75)) < 1e-3);
        // a straight piece gets a point without handles, its neighbours untouched
        let after = split(&before, 1, 0.25).unwrap();
        assert_eq!(after.points[2], PathPoint::corner(100.0, 25.0));
        assert_eq!(after.points[1], before.points[1]);
        // a closed run's last piece goes back to its start
        let closed = Subpath { closed: true, ..before.clone() };
        assert_eq!(split(&closed, 2, 0.5).unwrap().points[3].at, Vec2::new(50.0, 50.0));
        assert!(split(&before, 2, 0.5).is_none());
    }

    #[test]
    fn renumbering_moves_keys_and_radii_and_drops_what_goes() {
        let mut art = PathArt { corners: BTreeMap::from([((0, 1), 5.0), ((0, 2), 7.0)]), ..PathArt::default() };
        let mut keys = Keyframes::default();
        for id in ["cp,0,1", "cr,0,2", "op", "cp,0,0"] {
            let mut c = Channel::new(id, 0);
            c.set(0, KeyValue::Float(1.0), &Default::default());
            keys.channels.push(c);
        }
        // point 0 taken out, the rest moving down one
        renumber(&mut art, &mut keys, |s, p| p.checked_sub(1).map(|p| (s, p)));
        assert_eq!(art.corners, BTreeMap::from([((0, 0), 5.0), ((0, 1), 7.0)]));
        let ids: Vec<&str> = keys.channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["cp,0,0", "cr,0,1", "op"]);
    }
}
