use super::*;
use crate::camera::Camera;
use crate::easing::Easing;
use crate::effects::{Effect, PARALLAX};
use crate::export::render::{Resampling, frame};
use crate::group_loop::RowTime;
use crate::keyframes::{KeyValue, POINT, POSITION};
use crate::project::{AnimationLayer, Project};
use crate::projfile::FileIds;

fn parallax(id: u64, depth: f32) -> Effect {
    let mut e = Effect::new(id, PARALLAX);
    e.kind = EffectKind::Parallax { depth };
    e
}

/// A 200 x 100 scene: the camera framing the canvas, panned 100 px right over frames 1 to 11, over
/// row "A" holding one layer.
fn scene() -> (Project, Clip) {
    let mut p = Project::new("p", 200, 100, 24);
    let mut cam = p.new_camera_row((200, 100));
    let c = cam.keyframes.channel_mut(POSITION, POINT).unwrap();
    for (f, x) in [(0, 100.0), (10, 200.0)] {
        let at = KeyValue::Point { at: Vec2::new(x, 50.0), inward: Vec2::ZERO, outward: Vec2::ZERO };
        c.set(f, at, &Easing::default());
    }
    let mut clip = p.scenes[0].clone();
    clip.layers[0].name = "A".to_owned();
    clip.layers.insert(0, cam);
    clip.settle_groups();
    (p, clip)
}

/// Where row `r`'s first drawing's layer `l` lands on the canvas at scene frame `f` (its origin),
/// effects shown or not.
fn at(clip: &Clip, r: usize, l: usize, f: u32, shown: bool) -> Vec2 {
    let row = &clip.layers[r];
    let layer = &row.drawings[0].layers[l];
    let local = i64::from(f) - i64::from(row.drawings[0].start);
    let a = row.world_at(layer, &RowTime::plain(f), local, clip.fps, shown).apply(Vec2::ZERO);
    let b = row.world_of(layer, f, local, clip.fps, shown).apply(Vec2::ZERO);
    assert!((a - b).length() < 1e-4, "{a:?} {b:?}");
    a
}

fn near(a: Vec2, b: Vec2) -> bool {
    (a - b).length() < 1e-3
}

#[test]
fn a_layer_moves_with_the_camera_by_its_depth() {
    let (_, mut clip) = scene();
    // no parallax anywhere: nothing reads the camera
    assert!(clip.parallax_camera().is_none());
    assert!(near(at(&clip, 1, 0, 11, true), Vec2::ZERO));
    // the row at half depth: half the camera's 100 px; depth 1 the whole of it (it stays put in the
    // camera's view); at frame 1 the camera is where it started: nothing
    clip.layers[1].effects.push(parallax(9, 0.5));
    clip.settle_groups();
    assert!(near(at(&clip, 1, 0, 11, true), Vec2::new(50.0, 0.0)));
    assert!(near(at(&clip, 1, 0, 6, true), Vec2::new(25.0, 0.0)));
    assert!(near(at(&clip, 1, 0, 1, true), Vec2::ZERO));
    clip.layers[1].effects[0] = parallax(9, 1.0);
    clip.settle_groups();
    assert!(near(at(&clip, 1, 0, 11, true), Vec2::new(100.0, 0.0)));
    // effects hidden: nothing; the effect hidden: nothing
    assert!(near(at(&clip, 1, 0, 11, false), Vec2::ZERO));
    clip.layers[1].effects[0].visible = false;
    clip.settle_groups();
    assert!(near(at(&clip, 1, 0, 11, true), Vec2::ZERO));
    assert!(clip.parallax_camera().is_none() && clip.holds_parallax());
}

#[test]
fn depths_add_up_along_a_chain_and_rows_in_a_group_ride_on_the_group() {
    let (mut p, mut clip) = scene();
    // the row at 0.5, a group of layers at 0.2 holding a layer at 0.3: 1.0 for that layer
    clip.layers[1].effects.push(parallax(1, 0.5));
    let mut g = p.new_layer_group("G");
    g.effects.push(parallax(2, 0.2));
    let mut inner = p.new_drawing_layer("in");
    inner.depth = 1;
    inner.effects.push(parallax(3, 0.3));
    let d = &mut clip.layers[1].drawings[0];
    d.layers.insert(0, inner);
    d.layers.insert(0, g);
    clip.settle_groups();
    // top first: G, in, Layer 1
    assert!(near(at(&clip, 1, 1, 11, true), Vec2::new(100.0, 0.0)));
    assert!(near(at(&clip, 1, 0, 11, true), Vec2::new(70.0, 0.0)));
    assert!(near(at(&clip, 1, 2, 11, true), Vec2::new(50.0, 0.0)));
    // a row inside a group of rows: its own depth isn't used, the group's is
    let mut group = p.new_row_group("Rows");
    group.effects.push(parallax(4, 0.25));
    let mut row: AnimationLayer = clip.layers.remove(1);
    row.depth = 1;
    clip.layers.insert(1, group);
    clip.layers.insert(2, row);
    clip.settle_groups();
    assert!(near(at(&clip, 2, 2, 11, true), Vec2::new(25.0, 0.0)));
    assert!(near(at(&clip, 2, 1, 11, true), Vec2::new(75.0, 0.0)));
    let t = RowTime::plain(11);
    assert!(near(clip.layers[2].space_at(&t, true).apply(Vec2::ZERO), Vec2::new(25.0, 0.0)));
    assert!(near(clip.layers[1].group_matrix_at(11, true).apply(Vec2::ZERO), Vec2::new(25.0, 0.0)));
    assert!(near(clip.layers[1].group_matrix_at(11, false).apply(Vec2::ZERO), Vec2::ZERO));
}

#[test]
fn the_offset_is_where_the_cameras_map_lands_less_its_origin() {
    let (_, mut clip) = scene();
    clip.layers[1].effects.push(parallax(1, 1.0));
    // zoomed out twice about its middle without moving: its map's move is (-100, -50)
    clip.layers[0].keyframes = Default::default();
    clip.layers[0].transform.scale = Vec2::new(2.0, 2.0);
    clip.settle_groups();
    assert!(near(at(&clip, 1, 0, 1, true), Vec2::new(-100.0, -50.0)));
    // the origin reset there: nothing moves
    if let Some(c) = clip.layers[0].camera.as_mut() {
        c.parallax_origin = Vec2::new(-100.0, -50.0);
    }
    clip.settle_groups();
    assert!(near(at(&clip, 1, 0, 1, true), Vec2::ZERO));
    // the camera's own parallax counts for nothing; no camera, nothing moves
    let (_, mut clip) = scene();
    clip.layers[0].effects.push(parallax(1, 1.0));
    clip.settle_groups();
    assert!(clip.parallax_camera().is_none());
    let (_, mut clip) = scene();
    clip.layers[1].effects.push(parallax(1, 1.0));
    clip.layers.remove(0);
    clip.settle_groups();
    assert!(clip.parallax_camera().is_none() && near(at(&clip, 0, 0, 11, true), Vec2::ZERO));
}

#[test]
fn a_far_layer_stays_put_in_exports_through_the_camera() {
    let (_, mut clip) = scene();
    let blue = [0, 0, 255, 255];
    clip.layers[1].drawings[0].length = 11;
    clip.layers[1].drawings[0].layers[0].pixels.paste(20, 20, 10, 10, &blue.repeat(100));
    let shot =
        |clip: &Clip, f: u32| frame(clip, &FileIds::default(), f, (200, 100), 200, 100, Resampling::Standard, 2048);
    let px = |b: &[u8], x: usize, y: usize| {
        let i = (y * 200 + x) * 4;
        [b[i], b[i + 1], b[i + 2], b[i + 3]]
    };
    // without parallax the camera pans off the block: by frame 11 it shows 100 px further left
    assert_eq!(px(&shot(&clip, 11), 25, 25), [255, 255, 255, 255]);
    // at depth 1 it stays where it was in the camera's picture
    clip.layers[1].effects.push(parallax(1, 1.0));
    clip.settle_groups();
    for f in [1, 6, 11] {
        let b = shot(&clip, f);
        assert_eq!((px(&b, 25, 25), px(&b, 35, 25)), (blue, [255, 255, 255, 255]), "frame {f}");
    }
}

#[test]
fn the_card_shows_for_any_parallax_and_the_camera_keeps_its_noise() {
    let (_, mut clip) = scene();
    assert!(!clip.holds_parallax());
    clip.layers[1].drawings[0].layers[0].effects.push(parallax(1, 0.0));
    assert!(clip.holds_parallax());
    // a depth of 0 moves nothing, so nothing reads the camera
    clip.settle_groups();
    assert!(clip.parallax_camera().is_none());
    // the camera's Noise moves its map, so it moves the parallax too
    clip.layers[1].effects.push(parallax(2, 1.0));
    let mut noise = Effect::new(3, crate::effects::NOISE);
    if let EffectKind::Noise { target, min, max, .. } = &mut noise.kind {
        *target = crate::keyframes::POSITION_X.to_owned();
        (*min, *max) = (7.0, 7.0);
    }
    clip.layers[0].effects.push(noise);
    clip.settle_groups();
    assert!(near(at(&clip, 1, 0, 1, true), Vec2::new(7.0, 0.0)));
    let cam = Camera::new(200, 100);
    assert_eq!(cam.parallax_origin, Vec2::ZERO);
}
