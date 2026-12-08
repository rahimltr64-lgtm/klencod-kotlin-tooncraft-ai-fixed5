//! The smudge on vector art: it pushes the points near the brush along the way the brush went.
//! Each step goes from one brush stamp to a later one; every point within reach of the later
//! stamp moves along the step by as much as the step times how far inside the reach it is times
//! the brush's strength times [`PUSH`] (so a larger brush pushes harder, a point at the reach's
//! edge not at all). A point's handles move by their own nearness and then keep how they met at
//! the point: lined up and as long as each other (mirrored), lined up (each its own length), or
//! free. Points out of reach are left as they are, handles and all. Colours never change.

use crate::geom::Vec2;
use crate::vector::path::{PathPoint, Subpath};

/// How hard a step pushes: a point at the stamp's middle moves the step times this times the reach
/// (pixels) times the strength.
pub const PUSH: f32 = 0.002;
/// Two handles turned less than this from straight across (radians) are lined up, and lengths
/// within this share of each other are as long.
pub const LINED_UP: f32 = 0.05;
pub const SAME_LENGTH: f32 = 0.01;

/// How a point's two handles meet at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meeting {
    Mirrored,
    LinedUp,
    Free,
}

fn turned_round(v: Vec2) -> Vec2 {
    Vec2::ZERO - v
}

fn meeting(p: &PathPoint) -> Meeting {
    let (Some(i), Some(o)) = (p.inward, p.outward) else { return Meeting::Free };
    let (a, b) = (i - p.at, o - p.at);
    let (la, lb) = (a.length(), b.length());
    if la <= 1e-6 || lb <= 1e-6 {
        return Meeting::Free;
    }
    // the angle between the outward handle and the inward one turned round
    let back = turned_round(a);
    let turn = back.cross(b).atan2(back.dot(b)).abs();
    if turn >= LINED_UP {
        return Meeting::Free;
    }
    if (la - lb).abs() <= SAME_LENGTH * la.max(lb) { Meeting::Mirrored } else { Meeting::LinedUp }
}

/// Where `q` goes for a step `step` from a stamp at `centre` reaching `reach`, at `strength`.
fn moved(q: Vec2, centre: Vec2, step: Vec2, reach: f32, strength: f32) -> Vec2 {
    let inside = (reach - q.distance(centre)).max(0.0);
    q + step * (inside * strength * PUSH)
}

/// One step of the smudge over `subpaths`: from the stamp before to the one at `centre` (its size
/// `reach`, the step `step`, all in the paths' own space) at `strength` (0..1). Whether any point
/// moved.
pub fn push(subpaths: &mut [Subpath], centre: Vec2, step: Vec2, reach: f32, strength: f32) -> bool {
    let ok = |v: f32| v.is_finite();
    if !(ok(centre.x) && ok(centre.y) && ok(step.x) && ok(step.y) && ok(reach) && ok(strength)) {
        return false;
    }
    let strength = strength.clamp(0.0, 1.0);
    if reach <= 0.0 || strength <= 0.0 || step.length() <= 0.0 {
        return false;
    }
    let mut any = false;
    for sub in subpaths {
        for p in &mut sub.points {
            if p.at.distance(centre) >= reach {
                continue;
            }
            let how = meeting(p);
            let at = moved(p.at, centre, step, reach, strength);
            let inward = p.inward.map(|h| moved(h, centre, step, reach, strength) - at);
            let outward = p.outward.map(|h| moved(h, centre, step, reach, strength) - at);
            let (inward, outward) = match (how, inward, outward) {
                (Meeting::Mirrored, Some(i), Some(o)) => {
                    let half = (o - i) * 0.5;
                    (Some(turned_round(half)), Some(half))
                }
                (Meeting::LinedUp, Some(i), Some(o)) => {
                    let way = (o.normalized_or(Vec2::ZERO) - i.normalized_or(Vec2::ZERO)).normalized_or(Vec2::ZERO);
                    if way == Vec2::ZERO {
                        (Some(i), Some(o))
                    } else {
                        (Some(way * -i.length()), Some(way * o.length()))
                    }
                }
                _ => (inward, outward),
            };
            *p = PathPoint { at, inward: inward.map(|v| at + v), outward: outward.map(|v| at + v) };
            any = true;
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> Vec<Subpath> {
        vec![Subpath { points: (0..=10).map(|i| PathPoint::corner(i as f32 * 10.0, 50.0)).collect(), closed: false }]
    }

    #[test]
    fn a_step_pushes_the_points_in_reach_along_it_by_their_nearness() {
        // a stamp 40 across at (50, 50), the brush moved 10 down, at full strength
        let mut paths = line();
        assert!(push(&mut paths, Vec2::new(50.0, 50.0), Vec2::new(0.0, 10.0), 40.0, 1.0));
        let ys: Vec<f32> = paths[0].points.iter().map(|p| p.at.y).collect();
        // the middle point moves 10 × 40 × 0.002 = 0.8; one 30 away 10 × 10 × 0.002 = 0.2; at
        // 40 and past nothing; across, nothing
        assert!((ys[5] - 50.8).abs() < 1e-5, "{ys:?}");
        assert!((ys[4] - 50.6).abs() < 1e-5 && (ys[6] - 50.6).abs() < 1e-5);
        assert!((ys[2] - 50.2).abs() < 1e-5 && (ys[8] - 50.2).abs() < 1e-5);
        assert!(ys[1] == 50.0 && ys[9] == 50.0 && ys[0] == 50.0);
        assert!(paths[0].points.iter().enumerate().all(|(i, p)| p.at.x == i as f32 * 10.0));
        // a larger brush pushes harder: 500 across moves the middle the whole step
        let mut paths = line();
        push(&mut paths, Vec2::new(50.0, 50.0), Vec2::new(0.0, 10.0), 500.0, 1.0);
        assert!((paths[0].points[5].at.y - 60.0).abs() < 1e-4);
        // half the strength, half as far
        let mut paths = line();
        push(&mut paths, Vec2::new(50.0, 50.0), Vec2::new(0.0, 10.0), 40.0, 0.5);
        assert!((paths[0].points[5].at.y - 50.4).abs() < 1e-5);
    }

    #[test]
    fn handles_move_by_their_own_nearness_and_keep_how_they_met() {
        let point = |inward: Vec2, outward: Vec2| PathPoint {
            at: Vec2::new(50.0, 50.0),
            inward: Some(Vec2::new(50.0, 50.0) + inward),
            outward: Some(Vec2::new(50.0, 50.0) + outward),
        };
        let run = |p: PathPoint| vec![Subpath { points: vec![p], closed: false }];
        // mirrored handles, the stamp beside the point: still mirrored, turned with the push
        let mut paths = run(point(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 0.0)));
        assert!(push(&mut paths, Vec2::new(60.0, 50.0), Vec2::new(0.0, 10.0), 40.0, 1.0));
        let p = paths[0].points[0];
        let (i, o) = (p.inward.unwrap() - p.at, p.outward.unwrap() - p.at);
        assert!((i + o).length() < 1e-4, "{i:?} {o:?}");
        assert!(o.y != 0.0, "the handles turned with the push");
        // lined up but of their own lengths: still lined up, each its own length as pushed (10.002
        // and 30.001 here)
        let mut paths = run(point(Vec2::new(-10.0, 0.0), Vec2::new(30.0, 0.0)));
        push(&mut paths, Vec2::new(70.0, 50.0), Vec2::new(0.0, 10.0), 40.0, 1.0);
        let p = paths[0].points[0];
        let (i, o) = (p.inward.unwrap() - p.at, p.outward.unwrap() - p.at);
        assert!((i.length() - 10.0).abs() < 0.01 && (o.length() - 30.0).abs() < 0.01, "{i:?} {o:?}");
        assert!(i.normalized_or(Vec2::ZERO).dot(o.normalized_or(Vec2::ZERO)) < -0.9999);
        // a corner's free handles each follow their own push
        let mut paths = run(point(Vec2::new(-20.0, 0.0), Vec2::new(0.0, -20.0)));
        push(&mut paths, Vec2::new(50.0, 50.0), Vec2::new(10.0, 0.0), 40.0, 1.0);
        let p = paths[0].points[0];
        assert!((p.at.x - 50.8).abs() < 1e-5);
        assert!((p.outward.unwrap().x - 50.4).abs() < 1e-5 && (p.inward.unwrap().x - 30.4).abs() < 1e-5);
    }

    #[test]
    fn a_point_out_of_reach_keeps_its_handles_even_if_they_reach_in() {
        let p = PathPoint { at: Vec2::new(100.0, 0.0), inward: Some(Vec2::new(55.0, 0.0)), outward: None };
        let mut paths = vec![Subpath { points: vec![p], closed: false }];
        assert!(!push(&mut paths, Vec2::new(50.0, 0.0), Vec2::new(0.0, 10.0), 40.0, 1.0));
        assert_eq!(paths[0].points[0], p);
    }

    #[test]
    fn no_step_no_reach_no_strength_or_numbers_that_arent_any_push_nothing() {
        for (step, reach, strength) in [
            (Vec2::ZERO, 40.0, 1.0),
            (Vec2::new(0.0, 10.0), 0.0, 1.0),
            (Vec2::new(0.0, 10.0), 40.0, 0.0),
            (Vec2::new(f32::NAN, 10.0), 40.0, 1.0),
            (Vec2::new(0.0, 10.0), f32::INFINITY, 1.0),
        ] {
            let mut paths = line();
            assert!(!push(&mut paths, Vec2::new(50.0, 50.0), step, reach, strength));
            assert_eq!(paths, line());
        }
    }
}
