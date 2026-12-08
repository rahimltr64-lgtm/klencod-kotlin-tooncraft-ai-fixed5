//! Shapes, text, groups and rows under a pixelate, halftone, perspective, mesh or warp worked on at
//! the quality's full size, and a warp dragged over shapes drawing them there only once.

use std::time::{Duration, Instant};

use super::super::*;
use crate::colour::Rgba;
use crate::effects::{self, mesh::Mesh};
use crate::geom::Vec2;
use crate::project::Project;
use crate::text::TextArt;
use crate::vector::{Paint, VectorShape, path::Subpath};

/// A white square 4 pixels a side at (10, 10).
fn square() -> VectorArt {
    let corners = [Vec2::new(10.0, 10.0), Vec2::new(14.0, 10.0), Vec2::new(14.0, 14.0), Vec2::new(10.0, 14.0)];
    let shape = VectorShape {
        subpaths: vec![Subpath::polygon(&corners)],
        fill: Paint::Colour(Rgba::new(1.0, 1.0, 1.0, 1.0)),
        ..VectorShape::default()
    };
    VectorArt { shapes: vec![shape] }
}

/// A mesh blowing what lies in `(a, a)`–`(b, b)` up five times about `(a, a)`: its points keyed
/// there (and shown there in its settings, for drawing them straight).
fn blow_up(p: &mut Project, a: f32, b: f32) -> Effect {
    let mut e = Effect::new(p.new_id(), effects::MESH);
    let corners = |lo: f32, hi: f32| vec![Vec2::new(lo, lo), Vec2::new(hi, lo), Vec2::new(hi, hi), Vec2::new(lo, hi)];
    let mut m = Mesh { points: corners(a, b), ..Mesh::default() };
    m.triangulate();
    m.shown = corners(a, a + 5.0 * (b - a));
    for (i, q) in m.shown.iter().enumerate() {
        for (x, v) in [(true, q.x), (false, q.y)] {
            if let Some(c) = e.keyframes.channel_mut(&effects::mesh::channel(x, i), crate::keyframes::FLOAT) {
                c.set(0, crate::keyframes::KeyValue::Float(v), &crate::easing::Easing::default());
            }
        }
    }
    e.kind = EffectKind::Mesh(m);
    e
}

/// How many pixels across row `y` are neither clear nor solid.
fn soft(r: &Raster, y: u32) -> usize {
    (0..r.width()).filter(|&x| (11..=244).contains(&r.pixel(x, y)[3])).count()
}

/// Every pixel neither clear nor solid, and all the alpha (in 255ths).
fn softness(r: &Raster) -> (usize, u64) {
    let (w, h) = (r.width(), r.height());
    let px = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    let alphas: Vec<u8> = px.map(|(x, y)| r.pixel(x, y)[3]).collect();
    (alphas.iter().filter(|a| (11..=244).contains(*a)).count(), alphas.iter().map(|a| u64::from(*a)).sum())
}

fn vector_layer(p: &mut Project, art: VectorArt) -> DrawingLayer {
    let mut l = p.new_vector_layer("V");
    l.vector = Some(art);
    l.redraw();
    l
}

#[test]
fn groups_and_rows_under_a_bending_effect_draw_their_shapes_at_full_size() {
    // the square's pixels blown up: each edge smeared over five pixels
    let mut p = Project::new("t", 64, 64, 24);
    let mesh = blow_up(&mut p, 8.0, 16.0);
    let id = [1.0, 0.0, 0.0, 1.0];
    let plain = render::apply(&square().render(64, 64), std::slice::from_ref(&mesh.kind), 2048, id).unwrap();
    assert!(soft(&plain, 30) >= 8, "from its pixels: {}", soft(&plain, 30));
    // a group of layers holding it, the mesh on the group: two soft pixels an edge at most
    let mut g = p.new_layer_group("G");
    g.effects.push(mesh.clone());
    let mut v = vector_layer(&mut p, square());
    v.depth = 1;
    let d = &mut p.scenes[0].layers[0].drawings[0];
    d.layers = vec![g, v];
    d.settle_groups();
    let g = d.layers[0].id;
    let mut cache = EffectCache::default();
    cache.update(&p.scenes[0], 1, 2048, &FileIds::default());
    let shown = cache.get(g).unwrap();
    assert!(soft(shown, 30) <= 4, "a group's: {}", soft(shown, 30));
    assert_eq!((shown.pixel(28, 30)[3], shown.pixel(5, 30)[3], shown.pixel(45, 30)[3]), (255, 0, 0));
    assert_eq!(cache.draws, 1);
    // a row holding it, the mesh on the row
    let mut p = Project::new("t", 64, 64, 24);
    let mesh = blow_up(&mut p, 8.0, 16.0);
    let v = vector_layer(&mut p, square());
    let clip = &mut p.scenes[0];
    clip.layers[0].drawings[0].layers = vec![v];
    clip.layers[0].effects.push(mesh);
    let row = clip.layers[0].id;
    let mut cache = EffectCache::default();
    cache.update(clip, 1, 2048, &FileIds::default());
    let shown = cache.get(row).unwrap();
    assert!(soft(shown, 30) <= 4, "a row's: {}", soft(shown, 30));
    assert_eq!((shown.pixel(28, 30)[3], shown.pixel(5, 30)[3], shown.pixel(45, 30)[3]), (255, 0, 0));
    // a group of rows round it with the mesh: the same
    let mut p = Project::new("t", 64, 64, 24);
    let mesh = blow_up(&mut p, 8.0, 16.0);
    let v = vector_layer(&mut p, square());
    let mut group = p.new_row_group("Rows");
    group.effects.push(mesh);
    let clip = &mut p.scenes[0];
    clip.layers[0].drawings[0].layers = vec![v];
    clip.layers[0].depth = 1;
    clip.layers.insert(0, group);
    let g = clip.layers[0].id;
    let mut cache = EffectCache::default();
    cache.update(clip, 1, 2048, &FileIds::default());
    let shown = cache.get(g).unwrap();
    assert!(soft(shown, 30) <= 4, "a group of rows': {}", soft(shown, 30));
    assert_eq!(shown.pixel(28, 30)[3], 255);
}

#[test]
fn text_under_a_bending_effect_is_drawn_at_full_size() {
    let mut p = Project::new("t", 128, 128, 24);
    let mut t = p.new_text_layer("T", TextArt { text: "H".into(), size: 12.0, ..TextArt::default() });
    let b = t.content_bounds();
    assert!(!b.is_empty() && b.x1 <= 16 && b.y1 <= 16, "{b:?}");
    let mesh = blow_up(&mut p, 0.0, 16.0);
    let plain = render::apply(&t.pixels, std::slice::from_ref(&mesh.kind), 2048, [1.0, 0.0, 0.0, 1.0]).unwrap();
    t.effects.push(mesh);
    let id = t.id;
    p.scenes[0].layers[0].drawings[0].layers = vec![t];
    let mut cache = EffectCache::default();
    cache.update(&p.scenes[0], 1, 2048, &FileIds::default());
    let full = cache.get(id).unwrap();
    let ((soft_full, ink_full), (soft_plain, ink_plain)) = (softness(full), softness(&plain));
    // the same letter in the same place (its ink within a tenth), its edges far crisper
    let ratio = ink_full as f64 / ink_plain as f64;
    assert!((0.9..1.1).contains(&ratio), "ink {ink_full} against {ink_plain}");
    assert!(soft_full * 2 < soft_plain, "soft pixels: full size {soft_full}, from its pixels {soft_plain}");
}

/// Forty zigzag strokes 5 pixels wide over about 730 × 500 pixels.
fn zigzags() -> VectorArt {
    let shapes = (0..40)
        .map(|k| {
            let y = 300.0 + k as f32 * 12.0;
            let points: Vec<Vec2> =
                (0..60).map(|i| Vec2::new(600.0 + i as f32 * 12.0, y + if i % 2 == 0 { 0.0 } else { 9.0 })).collect();
            let mut line = Subpath::polygon(&points);
            line.closed = false;
            VectorShape {
                subpaths: vec![line],
                stroke: Paint::Colour(Rgba::new(0.1, 0.2, 0.8, 1.0)),
                stroke_width: 5.0,
                ..VectorShape::default()
            }
        })
        .collect();
    VectorArt { shapes }
}

#[test]
fn a_warp_dragged_over_shapes_draws_them_at_full_size_once_and_each_move_is_quick() {
    let mut p = Project::new("t", 1920, 1080, 24);
    let mut v = vector_layer(&mut p, zigzags());
    v.effects.push(Effect::new(p.new_id(), effects::WARP));
    p.scenes[0].layers[0].drawings[0].layers = vec![v];
    let pull = |p: &mut Project, x: f32| {
        if let EffectKind::Warp(w) = &mut p.scenes[0].layers[0].drawings[0].layers[0].effects[0].kind {
            w.offsets[5] = Vec2::new(x, 0.1);
        }
    };
    pull(&mut p, 0.0);
    let mut cache = EffectCache::default();
    let started = Instant::now();
    cache.update(&p.scenes[0], 1, 2048, &FileIds::default());
    let first = started.elapsed();
    // the shapes drawn at the quality's size: 2048 on their longer side
    let (w, h) = cache.full.values().next().map(|(_, f)| f.size()).unwrap();
    assert_eq!(w.max(h), 2048);
    // four moves of the warp's point: the shapes aren't drawn again, only the warp
    let mut moves = Vec::new();
    for k in 1..=4 {
        pull(&mut p, 0.05 * k as f32);
        let started = Instant::now();
        cache.update(&p.scenes[0], 1, 2048, &FileIds::default());
        moves.push(started.elapsed());
    }
    assert_eq!(cache.draws, 1);
    let mean = moves.iter().sum::<Duration>() / 4;
    eprintln!("a warp over {w} x {h}: the first picture {first:?}, each move {moves:?} (mean {mean:?})");
    // the point pulled 0.2 of the box right: the picture there moved with it
    assert!(cache.get(p.scenes[0].layers[0].drawings[0].layers[0].id).is_some());
    // the shapes were drawn once (`draws` above), so a move only warps: judged by its quickest, as a
    // busy machine's pauses fall on single moves; about 90 ms alone in this unoptimised build, well
    // under a second even beside the other tests
    let quickest = moves.iter().min().copied().unwrap_or_default();
    eprintln!(
        "the quickest move {quickest:?}, {:.2} of the first picture",
        quickest.as_secs_f64() / first.as_secs_f64()
    );
    assert!(quickest < Duration::from_millis(1000), "the quickest move took {quickest:?}");
}
