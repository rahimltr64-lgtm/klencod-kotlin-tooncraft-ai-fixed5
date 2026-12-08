use super::*;
use crate::easing::Easing;
use crate::group_loop::RowTime;
use crate::keyframes::{KeyValue, POINT, POSITION};
use crate::project::{Drawing, Project};

/// Keys `row`'s position at frames (from 0) on the scene's frames.
fn key_moves(row: &mut AnimationLayer, keys: &[(i64, Vec2)]) {
    if let Some(c) = row.keyframes.channel_mut(POSITION, POINT) {
        for (f, at) in keys {
            c.set(*f, KeyValue::Point { at: *at, inward: Vec2::ZERO, outward: Vec2::ZERO }, &Easing::default());
        }
    }
}

#[test]
fn the_lists_take_rows_in_and_out_as_the_reference_keeps_them() {
    let mut h = Hierarchy::default();
    assert!(h.is_empty() && !h.contains(1));
    // 1 a root; 2 and 3 under it (3 above 2); 4 under 3
    h.add(1, None, 0);
    h.add(2, Some(1), 0);
    h.add(3, Some(1), 9);
    h.add(4, Some(3), 0);
    assert_eq!((h.roots.clone(), h.children_of(1).to_vec()), (vec![1], vec![2, 3]));
    assert_eq!((h.parent_of(4), h.parent_of(1)), (Some(3), None));
    assert_eq!((h.ancestors(4), h.ancestors(1)), (vec![1, 3], vec![]));
    assert_eq!(h.descendants(1), vec![2, 3, 4]);
    assert!(h.would_loop(1, 4) && h.would_loop(3, 3) && !h.would_loop(4, 2));
    // shown: the last root first, each parent above its children, the last child first
    assert_eq!(h.shown(), vec![(1, 0), (3, 1), (4, 2), (2, 1)]);
    assert_eq!(h.items(), vec![1, 2, 3, 4]);
    // taken out keeping its children: 3's list stays with it, out of everyone's sight
    let mut k = h.clone();
    k.remove_keeping_children(3);
    assert_eq!((k.children_of(1).to_vec(), k.children_of(3).to_vec()), (vec![2], vec![4]));
    assert_eq!(k.parent_of(3), None);
    // taken out with what is under it
    let mut w = h.clone();
    w.remove_with_children(3);
    assert_eq!(w.items(), vec![1, 2]);
    w.remove_with_children(1);
    assert!(w.is_empty());
    // a file's ids that aren't rows: a missing parent takes its list (4 isn't made a root)
    let mut s = h.clone();
    s.sanitize(|id| id != 3);
    assert_eq!((s.roots.clone(), s.items()), (vec![1], vec![1, 2]));
    assert!(!s.contains(4));
    // copies: links over the new ids, those without one gone
    let r = h.remapped(|id| (id != 2).then_some(id + 10));
    assert_eq!(
        (r.roots.clone(), r.children_of(11).to_vec(), r.children_of(13).to_vec()),
        (vec![11], vec![13], vec![14])
    );
}

/// A scene 200 × 100: a transform layer "T" (top), a row "R" holding one drawing over frames 1–10
/// with a pixel layer at its own place, the parent "P" (a row whose drawing over frames 1–5 has
/// its bottom layer moved down 30), the camera at the bottom.
fn scene() -> (Project, [Id; 4]) {
    let mut p = Project::new("h", 200, 100, 24);
    let mut t = p.new_transform_row((200, 100));
    t.transform.position = Vec2::new(100.0, 0.0);
    let mut r = p.new_animation_layer("R");
    r.drawings = vec![p.new_drawing(1, 10)];
    let mut parent = p.new_animation_layer("P");
    let mut d = p.new_drawing(1, 5);
    if let Some(l) = d.layers.first_mut() {
        l.transform.position = Vec2::new(0.0, 30.0);
    }
    parent.drawings = vec![d];
    let camera = p.new_camera_row((200, 100));
    let ids = [t.id, r.id, parent.id, camera.id];
    p.scenes[0].layers = vec![t, r, parent, camera];
    p.scenes[0].settle_groups();
    (p, ids)
}

/// Where row `i`'s first drawing's first layer puts its origin at scene frame `frame`.
fn origin(c: &Clip, i: usize, frame: u32) -> Vec2 {
    let row = &c.layers[i];
    let d: &Drawing = &row.drawings[0];
    let local = i64::from(frame) - i64::from(d.start);
    row.world_of(&d.layers[0], frame, local, c.fps, true).apply(Vec2::ZERO)
}

#[test]
fn a_row_parented_to_a_transform_layer_follows_its_keyed_place() {
    let (mut p, [t, r, ..]) = scene();
    let c = &mut p.scenes[0];
    assert_eq!(origin(c, 1, 1), Vec2::ZERO);
    c.hierarchy.add(t, None, 0);
    c.hierarchy.add(r, Some(t), 0);
    c.settle_groups();
    assert_eq!(origin(c, 1, 1), Vec2::new(100.0, 0.0));
    // the transform layer keyed: 100 → 200 across over frames 1–11, the row along with it
    key_moves(&mut c.layers[0], &[(0, Vec2::new(100.0, 0.0)), (10, Vec2::new(200.0, 0.0))]);
    c.settle_groups();
    assert!((origin(c, 1, 6) - Vec2::new(150.0, 0.0)).length() < 1e-3, "{:?}", origin(c, 1, 6));
    // turned a quarter about its pivot (its origin): the row's origin turns round it too
    c.layers[0].keyframes.channels.clear();
    c.layers[0].transform.rotation = std::f32::consts::FRAC_PI_2;
    c.settle_groups();
    let m = c.layers[1].space_at(&RowTime::plain(1), true);
    assert!((m.apply(Vec2::new(10.0, 0.0)) - Vec2::new(100.0, 10.0)).length() < 1e-3);
    // taken out of the hierarchy: back where it was
    c.hierarchy.remove_keeping_children(r);
    c.settle_groups();
    assert_eq!(origin(c, 1, 1), Vec2::ZERO);
}

#[test]
fn a_row_of_drawings_as_a_parent_moves_its_children_by_its_bottom_layer() {
    let (mut p, [_, r, parent, _]) = scene();
    let c = &mut p.scenes[0];
    c.hierarchy.add(parent, None, 0);
    c.hierarchy.add(r, Some(parent), 0);
    c.settle_groups();
    // P's drawing (frames 1–5) has its layer 30 down; past it P shows nothing and moves nothing
    assert_eq!(origin(c, 1, 3), Vec2::new(0.0, 30.0));
    assert_eq!(origin(c, 1, 8), Vec2::ZERO);
}

#[test]
fn the_hierarchy_wins_over_groups_and_a_group_in_it_carries_its_members() {
    let (mut p, [t, r, ..]) = scene();
    let mut g = p.new_row_group("G");
    g.transform.position = Vec2::new(0.0, 50.0);
    let c = &mut p.scenes[0];
    // G (moved 50 down) holding R
    c.layers.insert(1, g);
    c.layers[2].depth = 1;
    c.settle_groups();
    let g = c.layers[1].id;
    assert_eq!(origin(c, 2, 1), Vec2::new(0.0, 50.0));
    // R parented to T: it follows T, not G
    c.hierarchy.add(t, None, 0);
    c.hierarchy.add(r, Some(t), 0);
    c.settle_groups();
    assert_eq!(origin(c, 2, 1), Vec2::new(100.0, 0.0));
    // G parented to T instead: R rides on G, G on T
    c.hierarchy.remove_keeping_children(r);
    c.hierarchy.add(g, Some(t), 0);
    c.settle_groups();
    assert_eq!(origin(c, 2, 1), Vec2::new(100.0, 50.0));
    assert_eq!(c.layers[1].group_matrix_at(1, true).apply(Vec2::ZERO), Vec2::new(100.0, 50.0));
    // a root inside a group follows nothing at all
    c.hierarchy = Hierarchy::default();
    c.hierarchy.add(r, None, 0);
    c.settle_groups();
    assert_eq!(origin(c, 2, 1), Vec2::ZERO);
}

#[test]
fn the_camera_follows_its_parent_and_children_take_their_roots_parallax() {
    let (mut p, [t, r, _, camera]) = scene();
    let c = &mut p.scenes[0];
    c.hierarchy.add(t, None, 0);
    c.hierarchy.add(camera, Some(t), 0);
    c.settle_groups();
    let cam = &c.layers[3];
    let own = crate::camera::matrix_at(&cam.transform, &cam.keyframes, 1).apply(Vec2::ZERO);
    let m = c.camera_with(1, true).map(|(_, m)| m.apply(Vec2::ZERO));
    assert_eq!(m, Some(own + Vec2::new(100.0, 0.0)));
    // the camera panned 100 right at frame 11: a root T of depth 0.5 shifts its child R by 50
    let (mut p, [t, r2, _, camera]) = scene();
    let _ = r;
    let c = &mut p.scenes[0];
    let at = c.layers[3].transform.position;
    key_moves(&mut c.layers[3], &[(0, at), (10, at + Vec2::new(100.0, 0.0))]);
    let mut fx = crate::effects::Effect::new(p.new_id(), crate::effects::PARALLAX);
    if let crate::effects::EffectKind::Parallax { depth } = &mut fx.kind {
        *depth = 0.5;
    }
    let c = &mut p.scenes[0];
    c.layers[0].effects.push(fx);
    c.hierarchy.add(t, None, 0);
    c.hierarchy.add(r2, Some(t), 0);
    c.settle_groups();
    let _ = camera;
    assert!((origin(c, 1, 11) - Vec2::new(150.0, 0.0)).length() < 1e-3, "{:?}", origin(c, 1, 11));
    assert_eq!(origin(c, 1, 1), Vec2::new(100.0, 0.0));
}

#[test]
fn a_moved_row_keeps_its_place_under_its_new_parent() {
    // the row at (40, 20) turned an eighth; its new parent moved (100, 0) and doubled
    let like = Transform { position: Vec2::new(40.0, 20.0), rotation: 0.785, ..Transform::default() };
    let world = like.matrix();
    let parent = Transform { position: Vec2::new(100.0, 0.0), scale: Vec2::new(2.0, 2.0), ..Transform::default() };
    let t = kept_in(world, parent.matrix(), Vec2::ZERO, &like).unwrap();
    let back = t.matrix().then(parent.matrix());
    for p in [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(0.0, 7.0)] {
        assert!((back.apply(p) - world.apply(p)).length() < 1e-3);
    }
    assert!((t.position - Vec2::new(-30.0, 10.0)).length() < 1e-4 && (t.scale - Vec2::new(0.5, 0.5)).length() < 1e-5);
    assert!((t.rotation - 0.785).abs() < 1e-5);
    // a parent that squashes everything flat keeps nothing
    let flat = Affine { a: 0.0, b: 0.0, c: 0.0, d: 0.0, e: 0.0, f: 0.0 };
    assert!(kept_in(world, flat, Vec2::ZERO, &like).is_none());
}

#[test]
fn a_transform_layer_s_keys_lengthen_the_scene_as_the_camera_s_do() {
    let mut p = Project::new("h", 200, 100, 24);
    let mut t = p.new_transform_row((200, 100));
    let mut r = p.new_animation_layer("R");
    r.drawings = vec![p.new_drawing(1, 10)];
    p.scenes[0].layers = vec![t.clone(), r.clone()];
    // no keys: it counts as reaching frame 1, the row's ten frames decide
    assert_eq!(p.scenes[0].last_frame(0), 1);
    assert_eq!(p.scenes[0].length(), 10);
    // a key kept at frame 39 (frame 40 on the timeline) makes the scene 39 frames long, as kept
    key_moves(&mut t, &[(0, Vec2::ZERO), (39, Vec2::new(50.0, 0.0))]);
    p.scenes[0].layers = vec![t, r.clone()];
    assert_eq!(p.scenes[0].last_frame(0), 39);
    assert_eq!(p.scenes[0].length(), 39);
    // a plain row's keys don't count
    let mut plain = p.new_animation_layer("K");
    plain.drawings = vec![p.new_drawing(1, 2)];
    key_moves(&mut plain, &[(0, Vec2::ZERO), (59, Vec2::ZERO)]);
    p.scenes[0].layers = vec![plain, r];
    assert_eq!(p.scenes[0].length(), 10);
}

#[test]
fn a_new_transform_layer_has_a_square_box_round_its_origin() {
    let t = TransformLayer::new((1920, 1080));
    assert_eq!(t.bounds, [-216.0, -216.0, 432.0, 432.0]);
    assert_eq!(t.corners(), [-216.0, -216.0, 216.0, 216.0]);
}

#[test]
fn a_duplicated_clip_s_hierarchy_links_its_own_copies() {
    let (mut p, [t, r, ..]) = scene();
    let mut clip = p.scenes[0].clone();
    clip.id = p.new_id();
    clip.hierarchy.add(t, None, 0);
    clip.hierarchy.add(r, Some(t), 0);
    p.symbols.push(crate::symbol::Symbol { clip: clip.clone().into(), width: 200, height: 100 });
    let copy = p.duplicate_symbol(clip.id).unwrap();
    let c = &p.symbol(copy).unwrap().clip;
    let (t2, r2) = (c.layers[0].id, c.layers[1].id);
    assert!(t2 != t && r2 != r);
    assert_eq!(c.hierarchy.roots, [t2]);
    assert_eq!(c.hierarchy.children_of(t2), [r2]);
    // the copy's row follows the copy of the transform layer (100 across)
    assert_eq!(origin(c, 1, 1), Vec2::new(100.0, 0.0));
}

#[test]
fn copies_link_under_their_parents_copy_or_their_parent_and_roots_follow_the_lists() {
    let (mut p, [t, r, parent, _]) = scene();
    let c = &mut p.scenes[0];
    c.hierarchy.add(t, None, 0);
    c.hierarchy.add(r, Some(t), 0);
    c.hierarchy.add(parent, Some(t), 1);
    // a copy of r alone (id 900): under t, at the end
    c.link_copies(&[(r, 900)], |o| if o == r { Some(t) } else { None }, |_, _| None);
    assert_eq!(c.hierarchy.children_of(t), [r, parent, 900]);
    // t and r copied together (901, 902): r's copy under t's copy, which becomes a root on top
    c.link_copies(&[(t, 901), (r, 902)], |o| if o == r { Some(t) } else { None }, |_, p| (p == t).then_some(901));
    assert_eq!(c.hierarchy.children_of(901), [902]);
    assert_eq!(c.hierarchy.roots, [t, 901]);
    // a parent the scene hasn't: nothing linked
    c.link_copies(&[(r, 903)], |_| Some(77_777), |_, _| None);
    assert!(!c.hierarchy.contains(903));
    // a deleted row takes its subtree out
    c.drop_from_hierarchy(&[t]);
    assert!(!c.hierarchy.contains(r) && !c.hierarchy.contains(900) && c.hierarchy.roots == [901]);
}
