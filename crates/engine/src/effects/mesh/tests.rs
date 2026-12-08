use serde_json::json;

use super::*;
use crate::keyframes::{FLOAT, KeyValue};

fn square_and_middle() -> Mesh {
    Mesh {
        points: vec![
            Vec2::new(400.0, 300.0),
            Vec2::new(620.0, 300.0),
            Vec2::new(620.0, 520.0),
            Vec2::new(400.0, 520.0),
            Vec2::new(512.0, 410.0),
        ],
        ..Mesh::default()
    }
}

/// The triangles as sorted triples, sorted.
fn tris(m: &Mesh) -> Vec<Triangle> {
    let mut t: Vec<Triangle> = m.triangles().map(|t| sorted(t.map(|i| i as u32))).collect();
    t.sort_unstable();
    t
}

#[test]
fn a_cut_triangle_packs_into_one_number_and_back_as_the_file_has_it() {
    // 2 + 3 · 256 + 4 · 65536
    assert_eq!(pack([2, 3, 4]), 262_914);
    assert_eq!(unpack(262_914), [2, 3, 4]);
    // a number past 255 doesn't come back whole: only its lowest byte is read (as the app reads it)
    assert_eq!(unpack(pack([1, 2, 300])), sorted([1, 2, 300 & 0xFF]));
    assert_eq!(channel(true, 4), "cx,4");
    assert_eq!(channel_point("cy,12"), Some((false, 12)));
    assert_eq!(channel_point("cx,1,2"), None);
    assert_eq!(channel_point("bx,1"), None);
}

#[test]
fn the_record_reads_and_writes_as_the_app_keeps_it() {
    let v = json!({
        "cp": [[400, 300], [620, 300], [620, 520], [400, 520], [512, 410]],
        "i": [4, 0, 1, 4, 1, 2, 4, 3, 0],
        "dT": [262_914]
    });
    let m = Mesh::read(&v);
    assert_eq!(m.points.len(), 5);
    assert_eq!(m.points[4], Vec2::new(512.0, 410.0));
    assert_eq!(m.indices, vec![4, 0, 1, 4, 1, 2, 4, 3, 0]);
    assert_eq!(m.deleted, vec![[2, 3, 4]]);
    // written back: the same keys and values
    let keys = m.keys();
    let get = |k: &str| keys.iter().find(|(key, _)| *key == k).and_then(|(_, v)| v.clone());
    // whole numbers written whole, as the file has them
    assert_eq!(get("cp"), Some(json!([[400, 300], [620, 300], [620, 520], [400, 520], [512, 410]])));
    assert_eq!(get("i"), Some(json!([4, 0, 1, 4, 1, 2, 4, 3, 0])));
    assert_eq!(get("dT"), Some(json!([262_914])));
    // a new mesh writes none of them, and reads back empty
    assert!(Mesh::default().keys().iter().all(|(_, v)| v.is_none()));
    assert_eq!(Mesh::read(&json!({})), Mesh::default());
    // a triangle naming a point it doesn't have is passed by
    let bad = Mesh { indices: vec![0, 1, 9, 0, 1, 2], ..square_and_middle() };
    assert_eq!(bad.triangles().collect::<Vec<_>>(), vec![[0, 1, 2]]);
}

#[test]
fn the_points_are_laid_in_delaunay_triangles_less_those_cut() {
    // a square and its middle: four triangles round the middle
    let mut m = square_and_middle();
    m.triangulate();
    assert_eq!(tris(&m), vec![[0, 1, 4], [0, 3, 4], [1, 2, 4], [2, 3, 4]]);
    assert!(m.draws());
    // one cut away stays away when laid again
    m.deleted.push([2, 3, 4]);
    m.triangulate();
    assert_eq!(tris(&m), vec![[0, 1, 4], [0, 3, 4], [1, 2, 4]]);
    // under three points: no triangles, nothing drawn
    let mut two = Mesh { points: vec![Vec2::ZERO, Vec2::new(1.0, 0.0)], ..Mesh::default() };
    two.triangulate();
    assert!(two.indices.is_empty() && !two.draws());
}

#[test]
fn a_point_taken_away_takes_its_keys_and_cut_triangles_and_renumbers_the_rest() {
    let mut m = square_and_middle();
    m.deleted = vec![[2, 3, 4], [0, 1, 3]];
    let mut keys = Keyframes::default();
    for (id, v) in [("cx,1", 1.0), ("cx,2", 2.0), ("cy,4", 4.0)] {
        keys.channel_mut(id, FLOAT).unwrap().set(0, KeyValue::Float(v), &crate::easing::Easing::default());
    }
    m.delete_point(&mut keys, 1);
    assert_eq!(m.points.len(), 4);
    // (0, 1, 3) touched point 1: forgotten; (2, 3, 4) renumbered to (1, 2, 3)
    assert_eq!(m.deleted, vec![[1, 2, 3]]);
    // point 1's keys gone, point 2's now point 1's, point 4's now point 3's
    let ids: Vec<&str> = keys.channels.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, vec!["cx,1", "cy,3"]);
    assert_eq!(keys.float_at("cx,1", 0), Some(2.0));
}

#[test]
fn keys_move_the_points_where_they_show() {
    let m = square_and_middle();
    let mut keys = Keyframes::default();
    let e = crate::easing::Easing::default();
    let ch = keys.channel_mut("cx,4", FLOAT).unwrap();
    ch.set(0, KeyValue::Float(512.0), &e);
    ch.set(12, KeyValue::Float(560.0), &e);
    let shown = m.shown(&keys, 6);
    // halfway between the keys (a straight mix), y where it rests
    assert!((shown[4].x - 536.0).abs() < 1e-3 && shown[4].y == 410.0);
    assert_eq!(shown[0], m.points[0]);
}

#[test]
fn a_stroke_cuts_the_triangles_it_crosses_and_the_points_left_alone_go() {
    // a 3 × 3 grid of points, each row 30 further left (so every cell splits one way: along
    // its shorter diagonal, from its top left corner): the top left corner in two triangles
    let mut m = Mesh {
        points: (0..9)
            .map(|k| Vec2::new((k % 3) as f32 * 100.0 - (k / 3) as f32 * 30.0, (k / 3) as f32 * 100.0))
            .collect(),
        ..Mesh::default()
    };
    m.triangulate();
    let before = m.triangles().count();
    assert_eq!(before, 8);
    let mut keys = Keyframes::default();
    // a short stroke inside the corner's right triangle cuts that one alone
    let shown = m.points.clone();
    assert!(m.cut(&mut keys, &shown, Vec2::new(10.0, 5.0), Vec2::new(15.0, 6.0)));
    assert_eq!(m.triangles().count(), 7);
    assert_eq!(m.points.len(), 9);
    // a stroke in its other triangle cuts that: the corner point no longer in any triangle goes,
    // and the hole stays open
    let shown = m.points.clone();
    assert!(m.cut(&mut keys, &shown, Vec2::new(0.0, 20.0), Vec2::new(0.0, 40.0)));
    assert_eq!(m.points.len(), 8);
    assert!(!m.points.contains(&Vec2::ZERO));
    let covered = |m: &Mesh, p: Vec2| {
        m.triangles().any(|t| {
            let [a, b, c] = t.map(|i| m.points[i]);
            let s = |u: Vec2, v: Vec2| (v - u).cross(p - u);
            let (d0, d1, d2) = (s(a, b), s(b, c), s(c, a));
            (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
        })
    };
    assert!(!covered(&m, Vec2::new(20.0, 20.0)), "the hole stays open");
    assert!(covered(&m, Vec2::new(105.0, 150.0)));
    // a stroke touching nothing cuts nothing
    let shown = m.points.clone();
    assert!(!m.cut(&mut keys, &shown, Vec2::new(500.0, 500.0), Vec2::new(600.0, 600.0)));
}

#[test]
fn a_stroke_meets_a_triangle_by_crossing_it_or_lying_in_it() {
    let t = [Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
    assert!(segment_meets_triangle(Vec2::new(1.0, 1.0), Vec2::new(2.0, 2.0), t));
    assert!(segment_meets_triangle(Vec2::new(-5.0, 3.0), Vec2::new(15.0, 3.0), t));
    assert!(!segment_meets_triangle(Vec2::new(8.0, 8.0), Vec2::new(20.0, 20.0), t));
    assert_eq!(Mesh::nearest(&t, Vec2::new(9.0, 1.0), 2.0), Some(1));
    assert_eq!(Mesh::nearest(&t, Vec2::new(5.0, 5.0), 2.0), None);
}
