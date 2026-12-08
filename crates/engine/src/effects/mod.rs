//! Layer effects: filters and layer styles drawn over a layer's own pixels (blurs, shadows,
//! outlines, colour changes), and modifiers that change one of its properties as frames go by.
//!
//! A layer keeps its effects in order; they run first to last, each on what the one before made,
//! and the layer's opacity and blending come after them all (see [`render`]). Each effect is a
//! layer record of its own in the project file, listed by the layer carrying it; its settings
//! can have keyframes like any layer property, under the channel ids below.

pub mod bend;
mod blur;
mod cache;
mod floats;
pub mod mesh;
pub mod modifiers;
#[cfg(test)]
mod perf;
pub mod perspective;
#[cfg(test)]
mod plain;
#[cfg(test)]
mod quick_tests;
pub mod render;
mod shrunk;
mod stroke;
pub mod timeline;
pub mod timing;
pub mod turbulence;
pub mod warp;

pub use cache::{EffectCache, KEPT_BYTES};
pub use timeline::TimelineEntry;
pub use timing::{EffectTime, Owner as EffectOwner};

use serde_json::{Map, Value, json};

use crate::bones::Bones;
use crate::colour::Rgba;
use crate::distort::{Perspective, Warp};
use crate::geom::Vec2;
use crate::keyframes::{FLOAT, INT, Keyframes, RGB, RGBA};
use crate::project::Id;
use crate::projfile::json::{bool_at, f64_at, get, i64_at, int, num, number, str_at};

/// The record kinds (the file's layer `type`) of each effect.
pub const GAUSSIAN_BLUR: i64 = 100;
pub const DROP_SHADOW: i64 = 101;
pub const PIXELATE: i64 = 102;
pub const CHROMA_KEY: i64 = 103;
pub const ADJUSTMENTS: i64 = 104;
pub const SHARPNESS: i64 = 105;
pub const HALFTONE: i64 = 106;
pub const NOISE: i64 = 120;
pub const PERSPECTIVE: i64 = 121;
/// A rig of bones ([`crate::bones`]).
pub const BONES: i64 = 122;
pub const MESH: i64 = 123;
pub const WARP: i64 = 124;
pub const ORIENT: i64 = 125;
pub const SPIN: i64 = 126;
pub const PARALLAX: i64 = 127;
pub const STROKE: i64 = 128;
pub const TURBULENT_DISPLACE: i64 = 129;

/// Whether a record of kind `kind` is an effect.
pub fn is_effect(kind: i64) -> bool {
    (GAUSSIAN_BLUR..=HALFTONE).contains(&kind) || (NOISE..=TURBULENT_DISPLACE).contains(&kind)
}

/// An effect's name as the app first gives it.
pub fn default_name(kind: i64) -> &'static str {
    match kind {
        GAUSSIAN_BLUR => "Gaussian Blur",
        DROP_SHADOW => "Drop Shadow",
        PIXELATE => "Pixelate",
        CHROMA_KEY => "Chroma Key",
        ADJUSTMENTS => "Adjustments",
        SHARPNESS => "Sharpness",
        HALFTONE => "Halftone",
        NOISE => "Noise",
        PERSPECTIVE => "Perspective",
        BONES => "Bones",
        MESH => "Mesh",
        WARP => "Warp",
        ORIENT => "Orient Along Motion Path",
        SPIN => "Spin",
        PARALLAX => "Parallax",
        STROKE => "Stroke",
        TURBULENT_DISPLACE => "Turbulent Displace",
        _ => "Effect",
    }
}

/// The key colour a new chroma key takes out: a studio green, 8-bit (0, 177, 64).
pub const CHROMA_GREEN: Rgba = Rgba::new(0.0, 177.0 / 255.0, 64.0 / 255.0, 1.0);

/// Where a stroke runs against the layer's edge, as the file numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeAlign {
    Inside = 0,
    Center = 1,
    Outside = 2,
}

impl StrokeAlign {
    fn from_file(v: i64) -> StrokeAlign {
        match v {
            0 => StrokeAlign::Inside,
            1 => StrokeAlign::Center,
            _ => StrokeAlign::Outside,
        }
    }
}

/// How a modifier's value changes its property, as the file numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Replace = 0,
    Add = 1,
    Multiply = 2,
}

impl Operation {
    fn from_file(v: i64) -> Operation {
        match v {
            0 => Operation::Replace,
            2 => Operation::Multiply,
            _ => Operation::Add,
        }
    }
}

/// What an effect does, with its settings (as plain values; keys may change some over time).
#[derive(Clone, Debug, PartialEq)]
pub enum EffectKind {
    /// Radius in layer pixels; Clip to Bounds keeps the blur inside the layer's own rectangle.
    GaussianBlur { radius: f32, clip_to_bounds: bool },
    /// The layer's silhouette in `colour` at `opacity`, blurred by `radius` and moved by `offset`
    /// (down and right positive), under the layer; in global space the offset and radius keep
    /// their size and direction on the canvas whatever the layer's transform.
    DropShadow { radius: f32, colour: Rgba, opacity: f32, offset: Vec2, global: bool },
    /// Square cells of `cell_size` pixels, the grid anchored across the layer by `pivot` (0..1).
    Pixelate { cell_size: i64, pivot: Vec2 },
    /// Takes out colours near `colour`: fully within `threshold`, fading over the last
    /// `feathering` share of it.
    ChromaKey { colour: Rgba, threshold: f32, feathering: f32 },
    /// Hue (0..1 of a turn), saturation, brightness and contrast (-1..1 each).
    Adjustments { hue: f32, saturation: f32, brightness: f32, contrast: f32 },
    /// 0..1.
    Sharpness { amount: f32 },
    /// Black dots in a grid of `size` pixels turned by `rotation` (radians), as big as the colour
    /// under them is dark and opaque; `bleed` (0..1) lets the darkest reach the cell's corners.
    Halftone { size: f32, rotation: f32, bleed: f32 },
    /// Each pixel taken from a little way off along a smooth random field (see [`turbulence`]).
    TurbulentDisplace(turbulence::Turbulence),
    /// A random value in `min..max` each frame (the same for a frame each time), from `seed`,
    /// changing the property `target` (a channel id) by `operation`.
    Noise { target: String, operation: Operation, min: f32, max: f32, seed: i64 },
    /// An outline `width` pixels wide in `colour`.
    Stroke { width: f32, align: StrokeAlign, colour: Rgba, anti_alias: bool },
    /// Turns the layer `speed` full turns a second.
    Spin { speed: f32, clockwise: bool },
    /// 0..1.
    Parallax { depth: f32 },
    /// Turns the layer to the way its motion path heads (see [`modifiers`]).
    Orient,
    /// A rig of bones bending the layer (see [`crate::bones`]).
    Bones(Bones),
    /// A grid of points bending the picture (see [`warp`]).
    Warp(Warp),
    /// Triangles between points carrying the picture (see [`mesh`]).
    Mesh(mesh::Mesh),
    /// The picture's corners moved, straight lines kept straight (see [`perspective`]).
    Perspective(Perspective),
    /// A kind whose settings we don't use: it changes nothing, and its record is kept as it was
    /// read.
    Other { kind: i64 },
}

impl EffectKind {
    /// A new effect of record kind `kind` with the settings the app starts it with.
    pub fn new(kind: i64) -> EffectKind {
        match kind {
            GAUSSIAN_BLUR => EffectKind::GaussianBlur { radius: 20.0, clip_to_bounds: false },
            DROP_SHADOW => EffectKind::DropShadow {
                radius: 20.0,
                colour: Rgba::BLACK,
                opacity: 0.6,
                offset: Vec2::new(20.0, 20.0),
                global: true,
            },
            PIXELATE => EffectKind::Pixelate { cell_size: 20, pivot: Vec2::new(0.5, 0.5) },
            CHROMA_KEY => EffectKind::ChromaKey { colour: CHROMA_GREEN, threshold: 0.12, feathering: 0.2 },
            ADJUSTMENTS => EffectKind::Adjustments { hue: 0.0, saturation: 0.0, brightness: 0.0, contrast: 0.0 },
            SHARPNESS => EffectKind::Sharpness { amount: 0.2 },
            HALFTONE => EffectKind::Halftone { size: 10.0, rotation: 0.0, bleed: 0.7 },
            TURBULENT_DISPLACE => EffectKind::TurbulentDisplace(turbulence::Turbulence::default()),
            NOISE => EffectKind::Noise {
                target: crate::keyframes::POSITION_Y.to_owned(),
                operation: Operation::Add,
                min: -10.0,
                max: 10.0,
                seed: 0,
            },
            STROKE => {
                EffectKind::Stroke { width: 5.0, align: StrokeAlign::Outside, colour: Rgba::BLACK, anti_alias: true }
            }
            SPIN => EffectKind::Spin { speed: 1.0, clockwise: true },
            PARALLAX => EffectKind::Parallax { depth: 0.0 },
            ORIENT => EffectKind::Orient,
            BONES => EffectKind::Bones(Bones::default()),
            WARP => EffectKind::Warp(Warp::default()),
            MESH => EffectKind::Mesh(mesh::Mesh::default()),
            PERSPECTIVE => EffectKind::Perspective(Perspective::default()),
            k => EffectKind::Other { kind: k },
        }
    }

    /// The record kind the file gives it.
    pub fn file_kind(&self) -> i64 {
        match self {
            EffectKind::GaussianBlur { .. } => GAUSSIAN_BLUR,
            EffectKind::DropShadow { .. } => DROP_SHADOW,
            EffectKind::Pixelate { .. } => PIXELATE,
            EffectKind::ChromaKey { .. } => CHROMA_KEY,
            EffectKind::Adjustments { .. } => ADJUSTMENTS,
            EffectKind::Sharpness { .. } => SHARPNESS,
            EffectKind::Halftone { .. } => HALFTONE,
            EffectKind::TurbulentDisplace(_) => TURBULENT_DISPLACE,
            EffectKind::Noise { .. } => NOISE,
            EffectKind::Stroke { .. } => STROKE,
            EffectKind::Spin { .. } => SPIN,
            EffectKind::Parallax { .. } => PARALLAX,
            EffectKind::Orient => ORIENT,
            EffectKind::Bones(_) => BONES,
            EffectKind::Warp(_) => WARP,
            EffectKind::Mesh(_) => MESH,
            EffectKind::Perspective(_) => PERSPECTIVE,
            EffectKind::Other { kind } => *kind,
        }
    }

    /// Whether it draws (rather than changing a property, or nothing).
    pub fn draws(&self) -> bool {
        matches!(
            self,
            EffectKind::GaussianBlur { .. }
                | EffectKind::DropShadow { .. }
                | EffectKind::Pixelate { .. }
                | EffectKind::ChromaKey { .. }
                | EffectKind::Adjustments { .. }
                | EffectKind::Sharpness { .. }
                | EffectKind::Halftone { .. }
                | EffectKind::TurbulentDisplace(_)
                | EffectKind::Stroke { .. }
                | EffectKind::Warp(_)
                | EffectKind::Mesh(_)
                | EffectKind::Perspective(_)
        )
    }

    /// Whether its settings leave the picture as it is, so the chain passes it by.
    pub fn is_identity(&self) -> bool {
        match self {
            EffectKind::GaussianBlur { radius, .. } => !positive(*radius),
            EffectKind::Adjustments { hue, saturation, brightness, contrast } => {
                [hue, saturation, brightness, contrast].iter().all(|v| **v == 0.0)
            }
            EffectKind::Stroke { width, colour, .. } => !positive(*width) || !positive(colour.a),
            EffectKind::Sharpness { amount } => *amount == 0.0,
            EffectKind::Pixelate { cell_size, .. } => *cell_size < 1,
            EffectKind::Halftone { size, .. } => !positive(*size),
            EffectKind::TurbulentDisplace(t) => t.is_identity(),
            EffectKind::Warp(w) => w.is_flat(),
            // under three points or without a triangle the picture passes as it is
            EffectKind::Mesh(m) => !m.draws(),
            // a perspective folding the picture flat (or worse) draws nothing different
            EffectKind::Perspective(p) => p.is_flat() || !p.is_valid(),
            k => !k.draws(),
        }
    }

    /// The channels its settings can be keyed on: id and kind of value, as the file has them.
    pub fn channels(&self) -> &'static [(&'static str, u8)] {
        match self {
            EffectKind::GaussianBlur { .. } => &[("ra", FLOAT)],
            EffectKind::DropShadow { .. } => {
                &[("ra", FLOAT), ("co", RGB), ("op", FLOAT), ("os.x", FLOAT), ("os.y", FLOAT)]
            }
            EffectKind::Pixelate { .. } => &[("cs", INT)],
            EffectKind::ChromaKey { .. } => &[("co", RGB), ("t", FLOAT), ("f", FLOAT)],
            EffectKind::Adjustments { .. } => &[("h", FLOAT), ("sa", FLOAT), ("b", FLOAT), ("c", FLOAT)],
            EffectKind::Sharpness { .. } => &[("sh", FLOAT)],
            EffectKind::Halftone { .. } => &[("cs", FLOAT), ("ro", FLOAT), ("bl", FLOAT)],
            EffectKind::TurbulentDisplace(_) => &[("i", FLOAT), ("s", FLOAT), ("o.x", FLOAT), ("o.y", FLOAT)],
            EffectKind::Noise { .. } => &[("min", FLOAT), ("max", FLOAT)],
            EffectKind::Stroke { .. } => &[("sw", FLOAT), ("co", RGBA)],
            EffectKind::Spin { .. } => &[("sp", FLOAT)],
            // a rig's channels are each bone's (`bones::channel`), a warp's, a mesh's and a
            // perspective's each point's (`warp::channel`, `mesh::channel`, `perspective::channel`)
            EffectKind::Parallax { .. }
            | EffectKind::Orient
            | EffectKind::Bones(_)
            | EffectKind::Warp(_)
            | EffectKind::Mesh(_)
            | EffectKind::Perspective(_)
            | EffectKind::Other { .. } => &[],
        }
    }

    /// The channels of its points (a warp's, a mesh's or a perspective's: each point's x then y,
    /// a warp's across then down), the timeline's Control Points row; none for other kinds.
    pub fn point_channels(&self) -> Option<Vec<String>> {
        let both = |f: &dyn Fn(bool) -> String| [f(true), f(false)];
        Some(match self {
            EffectKind::Warp(_) => (0..crate::distort::WARP_SIDE * crate::distort::WARP_SIDE)
                .flat_map(|k| {
                    let (i, j) = (k % crate::distort::WARP_SIDE, k / crate::distort::WARP_SIDE);
                    both(&|x| warp::channel(x, i, j))
                })
                .collect(),
            EffectKind::Mesh(m) => (0..m.points.len()).flat_map(|i| both(&|x| mesh::channel(x, i))).collect(),
            EffectKind::Perspective(_) => (0..4).flat_map(|i| both(&|x| perspective::channel(x, i))).collect(),
            _ => return None,
        })
    }

    /// The plain value of point channel `id` (see [`EffectKind::point_channels`]): what it holds
    /// where it has no keys.
    pub fn point_value(&self, id: &str) -> Option<f32> {
        let mut parts = id.split(',');
        let x = match parts.next()? {
            "cx" => true,
            "cy" => false,
            _ => return None,
        };
        let i: usize = parts.next()?.parse().ok()?;
        let j: Option<usize> = parts.next().map(str::parse).transpose().ok()?;
        let pick = |v: Vec2| if x { v.x } else { v.y };
        match (self, j) {
            (EffectKind::Warp(w), Some(j)) if i < crate::distort::WARP_SIDE && j < crate::distort::WARP_SIDE => {
                w.offsets.get(j * crate::distort::WARP_SIDE + i).copied().map(pick)
            }
            (EffectKind::Mesh(m), None) => m.points.get(i).copied().map(pick),
            (EffectKind::Perspective(p), None) => p.offsets.get(i).copied().map(pick),
            _ => None,
        }
    }

    /// Reads the settings of a record of kind `kind`; a missing key takes its default.
    fn read(kind: i64, v: &Value) -> EffectKind {
        let f = |key: &str, d: f32| f64_at(v, key).map_or(d, |x| x as f32);
        let b = |key: &str, d: bool| bool_at(v, key).unwrap_or(d);
        let pair = |key: &str, d: Vec2| {
            let a = get(v, key).and_then(Value::as_array);
            let at = |i: usize| a.and_then(|a| a.get(i)).and_then(number).map(|x| x as f32);
            match (at(0), at(1)) {
                (Some(x), Some(y)) => Vec2::new(x, y),
                _ => d,
            }
        };
        let colour = |key: &str, d: Rgba| get(v, key).map_or(d, |c| colour_of(c, d));
        match EffectKind::new(kind) {
            EffectKind::GaussianBlur { radius, clip_to_bounds } => {
                EffectKind::GaussianBlur { radius: f("r", radius), clip_to_bounds: b("cB", clip_to_bounds) }
            }
            EffectKind::DropShadow { radius, colour: c, opacity, offset, global } => EffectKind::DropShadow {
                radius: f("r", radius),
                colour: colour("c", c).with_alpha(1.0),
                opacity: f("op", opacity),
                offset: pair("os", offset),
                global: b("gs", global),
            },
            EffectKind::Pixelate { cell_size, pivot } => EffectKind::Pixelate {
                cell_size: get(v, "cs").and_then(int).unwrap_or(cell_size),
                pivot: pair("pv", pivot),
            },
            EffectKind::ChromaKey { colour: c, threshold, feathering } => EffectKind::ChromaKey {
                colour: colour("co", c).with_alpha(1.0),
                threshold: f("t", threshold),
                feathering: f("f", feathering),
            },
            EffectKind::Adjustments { .. } => EffectKind::Adjustments {
                hue: f("h", 0.0),
                saturation: f("s", 0.0),
                brightness: f("b", 0.0),
                contrast: f("c", 0.0),
            },
            EffectKind::Sharpness { amount } => EffectKind::Sharpness { amount: f("sh", amount) },
            EffectKind::Halftone { size, rotation, bleed } => {
                EffectKind::Halftone { size: f("cs", size), rotation: f("ro", rotation), bleed: f("bl", bleed) }
            }
            EffectKind::TurbulentDisplace(_) => EffectKind::TurbulentDisplace(turbulence::Turbulence::read(v)),
            EffectKind::Noise { target, operation, min, max, seed } => EffectKind::Noise {
                target: str_at(v, "t").map_or(target, str::to_owned),
                operation: i64_at(v, "op").map_or(operation, Operation::from_file),
                min: f("min", min),
                max: f("max", max),
                seed: i64_at(v, "s").unwrap_or(seed),
            },
            EffectKind::Stroke { width, align, colour: c, anti_alias } => EffectKind::Stroke {
                width: f("w", width),
                align: i64_at(v, "a").map_or(align, StrokeAlign::from_file),
                colour: colour("c", c),
                anti_alias: b("aA", anti_alias),
            },
            EffectKind::Spin { speed, clockwise } => {
                EffectKind::Spin { speed: f("s", speed), clockwise: b("c", clockwise) }
            }
            EffectKind::Parallax { depth } => EffectKind::Parallax { depth: f("d", depth) },
            EffectKind::Bones(_) => EffectKind::Bones(Bones::read(v)),
            EffectKind::Warp(_) => EffectKind::Warp(warp::read(v)),
            EffectKind::Mesh(_) => EffectKind::Mesh(mesh::Mesh::read(v)),
            EffectKind::Perspective(_) => EffectKind::Perspective(perspective::read(v)),
            other => other,
        }
    }

    /// Its settings' keys as the file writes them, each with its value, or none where the file
    /// leaves it out (a default it omits).
    pub fn keys(&self) -> Vec<(&'static str, Option<Value>)> {
        let pair = |p: Vec2| Some(json!([num(p.x), num(p.y)]));
        let when = |keep: bool, v: Value| keep.then_some(v);
        let unless_zero = |x: f32| when(x != 0.0, num(x));
        match self {
            EffectKind::GaussianBlur { radius, clip_to_bounds } => {
                vec![("r", Some(num(*radius))), ("cB", when(*clip_to_bounds, json!(true)))]
            }
            EffectKind::DropShadow { radius, colour, opacity, offset, global } => vec![
                ("r", Some(num(*radius))),
                ("c", Some(rgb_json(*colour))),
                ("op", Some(num(*opacity))),
                ("os", pair(*offset)),
                ("gs", when(!*global, json!(false))),
            ],
            EffectKind::Pixelate { cell_size, pivot } => vec![("cs", Some(json!(cell_size))), ("pv", pair(*pivot))],
            EffectKind::ChromaKey { colour, threshold, feathering } => {
                vec![("co", Some(rgb_json(*colour))), ("t", Some(num(*threshold))), ("f", Some(num(*feathering)))]
            }
            EffectKind::Adjustments { hue, saturation, brightness, contrast } => vec![
                ("h", unless_zero(*hue)),
                ("s", unless_zero(*saturation)),
                ("b", unless_zero(*brightness)),
                ("c", unless_zero(*contrast)),
            ],
            EffectKind::Sharpness { amount } => vec![("sh", Some(num(*amount)))],
            EffectKind::Halftone { size, rotation, bleed } => {
                vec![("cs", Some(num(*size))), ("ro", Some(num(*rotation))), ("bl", Some(num(*bleed)))]
            }
            EffectKind::TurbulentDisplace(t) => t.keys(),
            EffectKind::Noise { target, operation, min, max, seed } => vec![
                ("t", Some(json!(target))),
                ("op", Some(json!(*operation as i64))),
                ("min", Some(num(*min))),
                ("max", Some(num(*max))),
                ("s", Some(json!(seed))),
            ],
            EffectKind::Stroke { width, align, colour, anti_alias } => vec![
                ("w", Some(num(*width))),
                ("a", Some(json!(*align as i64))),
                ("c", Some(rgba_json(*colour))),
                ("aA", when(!*anti_alias, json!(false))),
            ],
            EffectKind::Spin { speed, clockwise } => {
                vec![("s", Some(num(*speed))), ("c", when(!*clockwise, json!(false)))]
            }
            EffectKind::Parallax { depth } => vec![("d", Some(num(*depth)))],
            EffectKind::Bones(rig) => rig.keys(),
            EffectKind::Warp(w) => warp::keys(w),
            EffectKind::Mesh(m) => m.keys(),
            EffectKind::Perspective(p) => perspective::keys(p),
            EffectKind::Orient | EffectKind::Other { .. } => Vec::new(),
        }
    }
}

/// Whether `v` is a number above zero (not a number isn't).
pub(crate) fn positive(v: f32) -> bool {
    v > 0.0
}

/// A colour from `{"r","g","b"}` or `{"r","g","b","a"}` (0..1 each); missing parts from `d`.
fn colour_of(v: &Value, d: Rgba) -> Rgba {
    let part = |k: &str, d: f32| f64_at(v, k).map_or(d, |x| x as f32);
    Rgba::new(part("r", d.r), part("g", d.g), part("b", d.b), part("a", d.a)).clamped()
}

fn rgb_json(c: Rgba) -> Value {
    let c = c.clamped();
    json!({"r": num(c.r), "g": num(c.g), "b": num(c.b)})
}

fn rgba_json(c: Rgba) -> Value {
    let c = c.clamped();
    json!({"r": num(c.r), "g": num(c.g), "b": num(c.b), "a": num(c.a)})
}

/// One effect on a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: Id,
    pub name: String,
    /// A hidden effect is passed by.
    pub visible: bool,
    pub kind: EffectKind,
    /// Its settings' keys, at the carrying layer's frames.
    pub keyframes: Keyframes,
}

impl Effect {
    /// A new effect of record kind `kind`, named and set as the app starts one.
    pub fn new(id: Id, kind: i64) -> Effect {
        Effect {
            id,
            name: default_name(kind).to_owned(),
            visible: true,
            kind: EffectKind::new(kind),
            keyframes: Keyframes::default(),
        }
    }

    /// The effect a record of kind `kind` holds.
    pub fn read(id: Id, kind: i64, v: &Value) -> Effect {
        Effect {
            id,
            name: str_at(v, "Na").map_or_else(|| default_name(kind).to_owned(), str::to_owned),
            visible: bool_at(v, "Vi").unwrap_or(true),
            kind: EffectKind::read(kind, v),
            keyframes: Keyframes::read(get(v, "K")),
        }
    }

    /// A new record for it, carried by the layer `host` (both UUIDs), dated `now`: the common
    /// layer keys (visibility only when hidden), then its settings.
    pub fn json(&self, uuid: &str, host: &str, now: &str) -> Value {
        let mut m = Map::new();
        m.insert("V".into(), json!(3));
        m.insert("Id".into(), json!(uuid));
        m.insert("LI".into(), json!(host));
        m.insert("Na".into(), json!(self.name));
        if !self.visible {
            m.insert("Vi".into(), json!(false));
        }
        m.insert("LD".into(), json!(now));
        if !self.keyframes.is_empty() {
            m.insert("K".into(), self.keyframes.json());
        }
        for (k, v) in self.kind.keys() {
            if let Some(v) = v {
                m.insert(k.into(), v);
            }
        }
        Value::Object(m)
    }

    /// Its settings at `frame` (the carrying layer's own: from 0 at its drawing's first frame):
    /// keyed ones from their keys, then kept within what the app allows.
    pub fn at(&self, frame: i64) -> EffectKind {
        self.kind.keyed(&self.keyframes, frame)
    }
}

impl EffectKind {
    /// These settings at `frame` as keys `k` give them, kept within what the app allows (see
    /// [`Effect::at`]).
    pub fn keyed(&self, k: &Keyframes, frame: i64) -> EffectKind {
        let fl = |id: &str, plain: f32| k.float_at(id, frame).unwrap_or(plain);
        let rgb = |id: &str, plain: Rgba| k.channel(id).and_then(|c| c.colour_at(frame)).unwrap_or(plain);
        let finite = |v: f32, d: f32| if v.is_finite() { v } else { d };
        match self {
            EffectKind::GaussianBlur { radius, clip_to_bounds } => EffectKind::GaussianBlur {
                radius: finite(fl("ra", *radius), 0.0).clamp(0.0, 1000.0),
                clip_to_bounds: *clip_to_bounds,
            },
            EffectKind::DropShadow { radius, colour, opacity, offset, global } => EffectKind::DropShadow {
                radius: finite(fl("ra", *radius), 0.0).clamp(0.0, 1000.0),
                colour: rgb("co", *colour).with_alpha(1.0),
                opacity: finite(fl("op", *opacity), 0.0).clamp(0.0, 1.0),
                offset: Vec2::new(
                    finite(fl("os.x", offset.x), 0.0).clamp(-100_000.0, 100_000.0),
                    finite(fl("os.y", offset.y), 0.0).clamp(-100_000.0, 100_000.0),
                ),
                global: *global,
            },
            EffectKind::Pixelate { cell_size, pivot } => {
                // an int channel: mixed as a float, then cut toward zero
                let cs = k.float_at("cs", frame).map_or(*cell_size, |v| finite(v, 0.0).trunc() as i64);
                EffectKind::Pixelate { cell_size: cs.max(0), pivot: *pivot }
            }
            EffectKind::ChromaKey { colour, threshold, feathering } => EffectKind::ChromaKey {
                colour: rgb("co", *colour).with_alpha(1.0),
                threshold: finite(fl("t", *threshold), 0.0),
                feathering: finite(fl("f", *feathering), 0.0),
            },
            EffectKind::Adjustments { hue, saturation, brightness, contrast } => EffectKind::Adjustments {
                hue: finite(fl("h", *hue), 0.0),
                saturation: finite(fl("sa", *saturation), 0.0),
                brightness: finite(fl("b", *brightness), 0.0),
                contrast: finite(fl("c", *contrast), 0.0),
            },
            EffectKind::Sharpness { amount } => EffectKind::Sharpness { amount: finite(fl("sh", *amount), 0.0) },
            EffectKind::Halftone { size, rotation, bleed } => EffectKind::Halftone {
                size: finite(fl("cs", *size), 0.0),
                rotation: finite(fl("ro", *rotation), 0.0),
                bleed: finite(fl("bl", *bleed), 0.0),
            },
            // its keyed settings, then the field's phase for the frame
            EffectKind::TurbulentDisplace(t) => {
                let keyed = turbulence::Turbulence {
                    intensity: finite(fl("i", t.intensity), 0.0),
                    size: finite(fl("s", t.size), t.size),
                    offset: Vec2::new(finite(fl("o.x", t.offset.x), 0.0), finite(fl("o.y", t.offset.y), 0.0)),
                    ..t.clone()
                };
                EffectKind::TurbulentDisplace(keyed.clamped().at_frame(frame))
            }
            EffectKind::Noise { target, operation, min, max, seed } => EffectKind::Noise {
                target: target.clone(),
                operation: *operation,
                min: finite(fl("min", *min), 0.0),
                max: finite(fl("max", *max), 0.0),
                seed: *seed,
            },
            EffectKind::Stroke { width, align, colour, anti_alias } => EffectKind::Stroke {
                width: finite(fl("sw", *width), 0.0).max(0.0),
                align: *align,
                colour: rgb("co", *colour),
                anti_alias: *anti_alias,
            },
            EffectKind::Spin { speed, clockwise } => {
                EffectKind::Spin { speed: finite(fl("sp", *speed), 0.0), clockwise: *clockwise }
            }
            EffectKind::Warp(w) => EffectKind::Warp(warp::at(w, k, frame)),
            EffectKind::Mesh(m) => EffectKind::Mesh(mesh::Mesh { shown: m.shown(k, frame), ..m.clone() }),
            EffectKind::Perspective(p) => EffectKind::Perspective(perspective::at(p, k, frame)),
            other => other.clone(),
        }
    }
}

/// The effects of `list` that draw at `frame`, in order: shown, and changing something there.
pub fn drawn_at(list: &[Effect], frame: i64) -> Vec<EffectKind> {
    list.iter().filter(|e| e.visible && e.kind.draws()).map(|e| e.at(frame)).filter(|k| !k.is_identity()).collect()
}

#[cfg(test)]
mod tests;
