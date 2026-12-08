//! Our brushes from before the stock sets: the five collections the library started with, kept
//! whole (same ids, names and settings) and shipped together in the Legacy collection, after the
//! stock sets. A library kept by an earlier version still names these collections; see
//! [`super::BrushLibrary::load`].

use tooncraft_engine::brush::{BlendMode, BrushMode, BrushSettings, GrainMode};

use super::Collection;
use crate::icons::Icon;

fn brush(id: &str, name: &str, f: impl FnOnce(&mut BrushSettings)) -> BrushSettings {
    let mut b = BrushSettings::new_brush();
    b.id = format!("tooncraft.brush.{id}");
    name.clone_into(&mut b.name);
    b.default_size = 0.1;
    f(&mut b);
    b
}

/// The five collections as they shipped, in their order.
pub(super) fn collections() -> Vec<Collection> {
    let sketching = vec![
        brush("pencil", "Pencil", |b| {
            b.shape = "tooncraft.texture.shape.chalk".into();
            b.grain = "tooncraft.texture.grain.paper".into();
            b.grain_mode = GrainMode::PerStroke;
            b.grain_scale = 0.5;
            b.max_size = 30.0;
            b.default_size = 0.15;
            b.spacing = 0.08;
            b.size_pressure = 0.5;
            b.flow_pressure = 0.7;
        }),
        brush("soft_pencil", "Soft Pencil", |b| {
            b.shape = "tooncraft.texture.shape.soft_round".into();
            b.grain = "tooncraft.texture.grain.paper".into();
            b.grain_mode = GrainMode::PerStroke;
            b.max_size = 60.0;
            b.default_size = 0.2;
            b.flow = 0.6;
            b.flow_pressure = 0.8;
            b.size_pressure = 0.3;
        }),
        brush("crayon", "Crayon", |b| {
            b.shape = "tooncraft.texture.shape.chalk".into();
            b.grain = "tooncraft.texture.grain.canvas".into();
            b.grain_mode = GrainMode::PerStroke;
            b.grain_scale = 0.4;
            b.grain_contrast = 0.3;
            b.max_size = 80.0;
            b.default_size = 0.2;
            b.size_pressure = 0.3;
        }),
        brush("charcoal", "Charcoal", |b| {
            b.shape = "tooncraft.texture.shape.charcoal".into();
            b.grain = "tooncraft.texture.grain.fibre".into();
            b.grain_mode = GrainMode::PerStroke;
            b.grain_scale = 0.6;
            b.rotation_behaviour = 1.0;
            b.max_size = 120.0;
            b.default_size = 0.25;
            b.flow_pressure = 0.6;
        }),
    ];
    let inking = vec![
        brush("fine_liner", "Fine Liner", |b| {
            b.max_size = 30.0;
            b.default_size = 0.15;
            b.smoothing = 0.25;
        }),
        brush("brush_pen", "Brush Pen", |b| {
            b.max_size = 60.0;
            b.default_size = 0.25;
            b.size_pressure = 1.0;
            b.smoothing = 0.3;
            b.spacing = 0.05;
        }),
        brush("marker", "Marker", |b| {
            b.shape = "tooncraft.texture.shape.flat_tip".into();
            b.base_rotation = 45f32.to_radians();
            b.max_size = 100.0;
            b.default_size = 0.3;
            b.max_opacity = 0.8;
            b.spacing = 0.03;
        }),
        brush("dry_ink", "Dry Ink", |b| {
            b.grain = "tooncraft.texture.grain.noise".into();
            b.grain_depth = 0.55;
            b.grain_scale = 0.3;
            b.size_pressure = 0.7;
            b.max_size = 80.0;
            b.default_size = 0.25;
        }),
    ];
    let painting = vec![
        brush("hard_round", "Hard Round", |_| {}),
        brush("pressure_round", "Pressure Round", |b| b.size_pressure = 0.8),
        brush("soft_round", "Soft Round", |b| {
            b.shape = "tooncraft.texture.shape.mist".into();
            b.flow = 0.3;
            b.flow_pressure = 0.5;
            b.default_size = 0.2;
        }),
        brush("bristle", "Bristle Brush", |b| {
            b.shape = "tooncraft.texture.shape.bristles".into();
            b.rotation_behaviour = 1.0;
            b.grain = "tooncraft.texture.grain.canvas".into();
            b.grain_depth = 0.4;
            b.size_pressure = 0.4;
            b.spacing = 0.04;
            b.default_size = 0.15;
        }),
        brush("sponge", "Sponge", |b| {
            b.shape = "tooncraft.texture.shape.chalk".into();
            b.grain = "tooncraft.texture.grain.sponge".into();
            b.grain_mode = GrainMode::PerStroke;
            b.scatter = 0.3;
            b.rotation_jitter = 1.0;
            b.flow = 0.7;
            b.spacing = 0.2;
            b.default_size = 0.2;
        }),
        brush("splatter", "Splatter", |b| {
            b.shape = "tooncraft.texture.shape.splatter".into();
            b.scatter = 2.0;
            b.stamp_count = 3.0;
            b.size_jitter = 0.6;
            b.rotation_jitter = 1.0;
            b.spacing = 0.6;
            b.default_size = 0.15;
        }),
    ];
    let vector = vec![
        brush("vector_pen", "Vector Pen", |b| {
            b.mode = BrushMode::VectorStroke;
            b.size_pressure = 0.6;
            b.max_size = 40.0;
            b.default_size = 0.25;
        }),
        brush("vector_fill", "Vector Fill", |b| {
            b.mode = BrushMode::VectorShape;
            b.size_pressure = 0.3;
            b.max_size = 60.0;
            b.default_size = 0.25;
        }),
    ];
    let texture = vec![
        brush("leaves", "Leaves", |b| {
            b.shape = "tooncraft.texture.shape.leaf".into();
            b.scatter = 1.5;
            b.rotation_jitter = 1.0;
            b.size_jitter = 0.5;
            b.hue_jitter = 0.08;
            b.brightness_jitter = 0.2;
            b.spacing = 0.6;
            b.default_size = 0.1;
        }),
        brush("stars", "Stars", |b| {
            b.shape = "tooncraft.texture.shape.star".into();
            b.scatter = 2.0;
            b.size_jitter = 0.7;
            b.rotation_jitter = 1.0;
            b.spacing = 1.0;
            b.default_size = 0.08;
        }),
        brush("stipple", "Stipple", |b| {
            b.shape = "tooncraft.texture.shape.speckle".into();
            b.grain = "tooncraft.texture.grain.stipple".into();
            b.scatter = 0.5;
            b.rotation_jitter = 1.0;
            b.spacing = 0.3;
            b.default_size = 0.15;
        }),
        brush("wet_blend", "Wet Blend", |b| {
            b.shape = "tooncraft.texture.shape.soft_round".into();
            b.wetness = 0.7;
            b.flow = 0.5;
            b.load = 0.8;
            b.default_size = 0.2;
        }),
        brush("two_tone", "Two Tone", |b| {
            b.colour_jitter = 0.6;
            b.size_pressure = 0.5;
            b.spacing = 0.15;
            b.default_size = 0.15;
        }),
        brush("carved", "Carved", |b| {
            let mut kept = None;
            b.set_dual(true, &mut kept);
            if let Some(d) = b.dual.as_mut() {
                d.shape = "tooncraft.texture.shape.splatter".into();
                d.scatter = 0.6;
                d.rotation_jitter = 1.0;
                d.spacing = 0.3;
            }
            b.relative_dual_size = 1.4;
            b.dual_blend_mode = BlendMode::Multiply;
            b.size_pressure = 0.4;
            b.default_size = 0.2;
        }),
    ];
    let collection = |id: &str, name: &str, icon: Icon, brushes: Vec<BrushSettings>| Collection {
        id: format!("tooncraft.brushes.{id}"),
        name: name.to_owned(),
        icon,
        brushes,
    };
    vec![
        collection("sketching", "Sketching", Icon::CollectionPencil, sketching),
        collection("inking", "Inking", Icon::CollectionNib, inking),
        collection("painting", "Painting", Icon::CollectionBrush, painting),
        collection("vector", "Vector", Icon::CollectionVector, vector),
        collection("texture", "Texture", Icon::CollectionTexture, texture),
    ]
}
