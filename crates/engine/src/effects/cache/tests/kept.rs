//! Pictures made for frames out of sight kept and shown again without being made again, within a
//! budget of memory; what changed made again.

use std::time::Instant;

use super::super::*;
use crate::effects;
use crate::project::Project;

/// A project `side` pixels a side with one row of `frames` drawings, a frame each, a block in a
/// place of its own on each; with a blur on each drawing's layer (`on_layers`) or on the row.
fn flipbook(side: u32, frames: u32, on_layers: bool) -> Project {
    let mut p = Project::new("t", side, side, 24);
    let mut drawings = Vec::new();
    for f in 1..=frames {
        let mut d = p.new_drawing(f, 1);
        let at = (f as i32 * 7) % (side as i32 / 2);
        d.layers[0].pixels.paste(
            at,
            at,
            side / 3,
            side / 4,
            &[200, 100, 50, 255].repeat((side / 3 * (side / 4)) as usize),
        );
        if on_layers {
            let mut blur = Effect::new(p.new_id(), effects::GAUSSIAN_BLUR);
            blur.kind = EffectKind::GaussianBlur { radius: 6.0, clip_to_bounds: false };
            d.layers[0].effects.push(blur);
        }
        drawings.push(d);
    }
    let clip = &mut p.scenes[0];
    clip.layers[0].drawings = drawings;
    if !on_layers {
        let blur = Effect::new(p.new_id(), effects::GAUSSIAN_BLUR);
        p.scenes[0].layers[0].effects.push(blur);
    }
    p
}

/// The pictures shown on frames 1 to `frames` of `clip`, by the cache brought up to date for each.
fn played(cache: &mut EffectCache, clip: &Clip, frames: u32) -> Vec<Option<Raster>> {
    (1..=frames)
        .map(|f| {
            cache.update(clip, f, 2048, &FileIds::default());
            let row = &clip.layers[0];
            let shown = row.drawings.iter().find(|d| d.covers(f)).map(|d| d.layers[0].id);
            cache.get(row.id).or_else(|| shown.and_then(|id| cache.get(id))).cloned()
        })
        .collect()
}

#[test]
fn a_scene_played_again_shows_the_pictures_kept_without_making_them_again() {
    for on_layers in [true, false] {
        let mut p = flipbook(96, 6, on_layers);
        let mut cache = EffectCache::default();
        let first = played(&mut cache, &p.scenes[0], 6);
        assert_eq!(cache.made, 6, "on the layers: {on_layers}");
        assert!(first.iter().all(Option::is_some));
        assert!(cache.kept_bytes() > 0);
        // played again: the same pictures, none made
        assert_eq!(played(&mut cache, &p.scenes[0], 6), first);
        assert_eq!(cache.made, 6);
        // the same as a cache of its own makes them
        assert_eq!(played(&mut EffectCache::default(), &p.scenes[0], 6), first);
        // a drawing changed while out of sight: made again, the others kept
        p.scenes[0].layers[0].drawings[2].layers[0].pixels.paste(40, 40, 8, 8, &[255; 256]);
        let again = played(&mut cache, &p.scenes[0], 6);
        assert_eq!(cache.made, 7);
        assert_ne!(again[2], first[2]);
        assert_eq!(again[..2], first[..2]);
        assert_eq!(again[3..], first[3..]);
        assert_eq!(again, played(&mut EffectCache::default(), &p.scenes[0], 6));
        // a drawing deleted: its kept pictures let go of
        let before = cache.kept_bytes();
        p.scenes[0].layers[0].drawings.truncate(4);
        played(&mut cache, &p.scenes[0], 4);
        assert!(cache.kept_bytes() < before, "{} then {before}", cache.kept_bytes());
    }
}

#[test]
fn kept_pictures_stay_within_their_budget_keeping_those_kept_first() {
    let mut p = flipbook(96, 10, true);
    let one = {
        let mut c = EffectCache::default();
        played(&mut c, &p.scenes[0], 2);
        c.kept_bytes()
    };
    // room for three pictures and a half
    let mut cache = EffectCache::with_budget(one * 7 / 2);
    let first = played(&mut cache, &p.scenes[0], 10);
    assert!(cache.kept_bytes() <= one * 7 / 2);
    assert_eq!(cache.made, 10);
    // played round and round, at least three pictures each time round are shown without being
    // made (those kept first, not the last ones kept, which would leave none), the same pictures
    for round in 1..=3 {
        let made = cache.made;
        assert_eq!(played(&mut cache, &p.scenes[0], 10), first);
        assert!(cache.kept_bytes() <= one * 7 / 2);
        assert!(cache.made - made <= 7, "round {round}: {} made", cache.made - made);
    }
    // a smaller budget lets go of more at once; none keeps nothing
    cache.set_budget(one);
    assert!(cache.kept_bytes() <= one);
    cache.set_budget(0);
    assert_eq!(cache.kept_bytes(), 0);
    // a drawing's settings keyed: each frame's own picture kept for it
    let id = p.new_id();
    let mut blur = Effect::new(id, effects::GAUSSIAN_BLUR);
    let ch = blur.keyframes.channel_mut("ra", crate::keyframes::FLOAT).unwrap();
    ch.set(0, crate::keyframes::KeyValue::Float(2.0), &crate::easing::Easing::default());
    ch.set(3, crate::keyframes::KeyValue::Float(8.0), &crate::easing::Easing::default());
    let held = &mut p.scenes[0].layers[0];
    held.drawings.truncate(1);
    held.drawings[0].length = 4;
    held.drawings[0].layers[0].effects = vec![blur];
    let mut cache = EffectCache::default();
    let first = played(&mut cache, &p.scenes[0], 4);
    assert_eq!(cache.made, 4);
    assert_eq!(played(&mut cache, &p.scenes[0], 4), first);
    assert_eq!(cache.made, 4);
}

/// A project `side` pixels a side with one row of three drawings, `frames` / 3 frames each, a
/// block in a place of its own on each, the row blurred by a radius keyed from 2 on the first frame
/// to 8 on the last (so each frame's picture is its own).
fn keyed_row(side: u32, frames: u32) -> Project {
    let mut p = flipbook(side, 3, false);
    let row = &mut p.scenes[0].layers[0];
    for (k, d) in row.drawings.iter_mut().enumerate() {
        (d.start, d.length) = (1 + k as u32 * frames / 3, frames / 3);
    }
    let blur = &mut row.effects[0];
    blur.kind = EffectKind::GaussianBlur { radius: 2.0, clip_to_bounds: false };
    let ch = blur.keyframes.channel_mut("ra", crate::keyframes::FLOAT).unwrap();
    ch.set(0, crate::keyframes::KeyValue::Float(2.0), &crate::easing::Easing::default());
    ch.set(i64::from(frames) - 1, crate::keyframes::KeyValue::Float(8.0), &crate::easing::Easing::default());
    p
}

#[test]
fn a_rows_keyed_blur_is_made_once_for_each_frame_and_played_again_from_what_was_kept() {
    let p = keyed_row(96, 12);
    let clip = &p.scenes[0];
    let mut cache = EffectCache::default();
    let first = played(&mut cache, clip, 12);
    // a picture of its own each frame
    assert_eq!(cache.made, 12);
    assert!(first.windows(2).all(|w| w[0] != w[1]));
    // round twice more: nothing made, the same pictures, those a cache of its own makes
    for _ in 0..2 {
        assert_eq!(played(&mut cache, clip, 12), first);
        assert_eq!(cache.made, 12);
    }
    assert_eq!(played(&mut EffectCache::default(), clip, 12), first);
    assert!(cache.kept_bytes() <= KEPT_BYTES);
    // a key moved: every frame's radius changes, so each is made again once, then kept again
    let mut q = p.clone();
    let ch = q.scenes[0].layers[0].effects[0].keyframes.channel_mut("ra", crate::keyframes::FLOAT).unwrap();
    ch.set(11, crate::keyframes::KeyValue::Float(12.0), &crate::easing::Easing::default());
    let again = played(&mut cache, &q.scenes[0], 12);
    assert_eq!(cache.made, 12 + 11);
    assert_eq!(again[0], first[0]);
    assert_eq!(played(&mut cache, &q.scenes[0], 12), again);
    assert_eq!(cache.made, 12 + 11);
}

#[test]
fn over_its_budget_a_keyed_blur_lets_go_of_the_frames_furthest_ahead() {
    let p = keyed_row(96, 12);
    let clip = &p.scenes[0];
    let one = {
        let mut c = EffectCache::default();
        played(&mut c, clip, 2);
        c.kept_bytes()
    };
    // room for about four of the twelve
    let budget = one * 9 / 2;
    let mut cache = EffectCache::with_budget(budget);
    let first = played(&mut cache, clip, 12);
    assert_eq!(cache.made, 12);
    for round in 1..=3 {
        let made = cache.made;
        // frame by frame within the budget, those kept first shown again first
        let mut fresh = Vec::new();
        for f in 1..=12 {
            let before = cache.made;
            cache.update(clip, f, 2048, &FileIds::default());
            assert!(cache.kept_bytes() <= budget, "round {round}, frame {f}");
            assert_eq!(cache.get(clip.layers[0].id), first[f as usize - 1].as_ref());
            if cache.made > before {
                fresh.push(f);
            }
        }
        // the frames kept are the ones the loop comes to first
        assert!(fresh.len() <= 12 - 4, "round {round}: {fresh:?} made again");
        assert!(fresh.windows(2).all(|w| w[1] == w[0] + 1) && fresh.first() != Some(&1), "{fresh:?}");
        assert_eq!(cache.made - made, fresh.len());
    }
}

#[test]
fn pictures_set_aside_while_effects_are_hidden_show_nothing_and_come_back_when_played_again() {
    let p = keyed_row(96, 12);
    let clip = &p.scenes[0];
    let mut cache = EffectCache::default();
    let first = played(&mut cache, clip, 12);
    let kept = cache.kept_bytes();
    cache.set_aside();
    // nothing shown; the frame shown last kept with the others
    assert!(cache.get(clip.layers[0].id).is_none());
    assert!(cache.kept_bytes() > kept);
    assert_eq!(played(&mut cache, clip, 12), first);
    assert_eq!(cache.made, 12);
    // set aside within the budget too
    let mut small = EffectCache::with_budget(kept / 3);
    played(&mut small, clip, 12);
    small.set_aside();
    assert!(small.kept_bytes() <= kept / 3);
}

/// A scene of twelve whole 2048² drawings, each blurred by 20: played the first time each frame's
/// picture is made; played again, each is shown as kept. Measured by hand in release.
#[test]
#[ignore = "a measurement, run by hand in release"]
fn a_scene_of_blurred_2048_drawings_plays_again_from_what_was_kept() {
    let mut p = Project::new("t", 2048, 2048, 24);
    let mut drawings = Vec::new();
    for f in 1..=12u32 {
        let mut d = p.new_drawing(f, 1);
        d.layers[0].pixels = crate::effects::perf::discs(2048);
        d.layers[0].pixels.paste(f as i32 * 50, 100, 200, 200, &[255; 200 * 200 * 4]);
        let blur = Effect::new(p.new_id(), effects::GAUSSIAN_BLUR);
        d.layers[0].effects.push(blur);
        drawings.push(d);
    }
    p.scenes[0].layers[0].drawings = drawings;
    let clip = &p.scenes[0];
    let mut cache = EffectCache::default();
    let mut times = Vec::new();
    for round in 0..2 {
        let start = Instant::now();
        for f in 1..=12 {
            cache.update(clip, f, 2048, &FileIds::default());
        }
        times.push(start.elapsed().as_secs_f64() * 1000.0 / 12.0);
        println!("round {round}: {:.1} ms a frame, {} MB kept", times[round], cache.kept_bytes() >> 20);
    }
    assert!(times[1] * 20.0 < times[0], "{times:?}");
}
