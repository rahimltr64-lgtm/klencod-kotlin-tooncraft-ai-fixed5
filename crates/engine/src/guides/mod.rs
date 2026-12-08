//! Drawing guides and the ruler: a project's grid, isometric grid, perspective, ellipse, rectangle
//! or symmetry guide (one shown at a time, each kind keeping its own settings) and its ruler, kept
//! in the project file as the app keeps them (`meta_d` row `gS`).
//!
//! Positions are canvas pixels; rotations radians.

pub mod assist;
pub mod lines;
pub mod shapes;
pub mod symmetry;

use serde_json::{Map, Value, json};

use crate::colour::Rgba;
use crate::geom::Vec2;
use crate::projfile::json::{bool_at, get, i64_at, num};

/// How many guide kinds there are (each keeps its settings).
pub const KINDS: usize = 6;
/// A guide's opacity unless changed (the perspective guide's is [`PERSPECTIVE_OPACITY`]).
pub const DEFAULT_OPACITY: f32 = 0.15;
pub const PERSPECTIVE_OPACITY: f32 = 0.2;
/// The grid's and the isometric grid's spacing when made (pixels).
pub const DEFAULT_GRID_SIZE: i64 = 60;
/// The ruler's band width and shape size when made (pixels).
pub const DEFAULT_RULER_WIDTH: f32 = 100.0;
pub const DEFAULT_RULER_SHAPE: f32 = 100.0;
/// The ruler's colour unless changed.
pub const DEFAULT_RULER_COLOUR: Rgba = Rgba::new(0.88, 0.88, 0.88, 0.4);
/// The perspective guide's three vanishing points' colours when made.
pub const PERSPECTIVE_COLOURS: [Rgba; 3] =
    [Rgba::new(0.94, 0.27, 0.16, 1.0), Rgba::new(0.3, 0.69, 0.69, 1.0), Rgba::new(0.8, 0.65, 0.08, 1.0)];

/// The kinds of guide, in the file's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GuideKind {
    #[default]
    Grid,
    Isometric,
    Perspective,
    Ellipse,
    Rectangle,
    Symmetry,
}

impl GuideKind {
    pub const ALL: [GuideKind; KINDS] = [
        GuideKind::Grid,
        GuideKind::Isometric,
        GuideKind::Perspective,
        GuideKind::Ellipse,
        GuideKind::Rectangle,
        GuideKind::Symmetry,
    ];

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: i64) -> Option<GuideKind> {
        usize::try_from(code).ok().and_then(|i| GuideKind::ALL.get(i).copied())
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// Its settings' key in the guides' record.
    fn record(self) -> &'static str {
        match self {
            GuideKind::Grid => "grS",
            GuideKind::Isometric => "isS",
            GuideKind::Perspective => "peS",
            GuideKind::Ellipse => "elS",
            GuideKind::Rectangle => "reS",
            GuideKind::Symmetry => "syS",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GuideKind::Grid => "Grid",
            GuideKind::Isometric => "Isometric",
            GuideKind::Perspective => "Perspective",
            GuideKind::Ellipse => "Ellipse",
            GuideKind::Rectangle => "Rectangle",
            GuideKind::Symmetry => "Symmetry",
        }
    }
}

/// How many vanishing points the perspective guide has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PerspectiveMode {
    #[default]
    OnePoint,
    TwoPoint,
    ThreePoint,
}

impl PerspectiveMode {
    pub const ALL: [PerspectiveMode; 3] =
        [PerspectiveMode::OnePoint, PerspectiveMode::TwoPoint, PerspectiveMode::ThreePoint];

    pub fn from_code(code: i64) -> Option<PerspectiveMode> {
        usize::try_from(code).ok().and_then(|i| PerspectiveMode::ALL.get(i).copied())
    }

    pub fn points(self) -> usize {
        self as usize + 1
    }

    pub fn label(self) -> &'static str {
        match self {
            PerspectiveMode::OnePoint => "One Point",
            PerspectiveMode::TwoPoint => "Two Point",
            PerspectiveMode::ThreePoint => "Three Point",
        }
    }
}

/// How the symmetry guide repeats a stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SymmetryMode {
    #[default]
    Mirror,
    Quadrant,
    Octagon,
}

impl SymmetryMode {
    pub const ALL: [SymmetryMode; 3] = [SymmetryMode::Mirror, SymmetryMode::Quadrant, SymmetryMode::Octagon];

    pub fn from_code(code: i64) -> Option<SymmetryMode> {
        usize::try_from(code).ok().and_then(|i| SymmetryMode::ALL.get(i).copied())
    }

    /// How many axes it has.
    pub fn axes(self) -> usize {
        match self {
            SymmetryMode::Mirror => 1,
            SymmetryMode::Quadrant => 2,
            SymmetryMode::Octagon => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SymmetryMode::Mirror => "Mirror",
            SymmetryMode::Quadrant => "Quadrant",
            SymmetryMode::Octagon => "Octagon",
        }
    }
}

/// The ruler's shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RulerKind {
    #[default]
    Line,
    Ellipse,
    Rectangle,
}

impl RulerKind {
    pub const ALL: [RulerKind; 3] = [RulerKind::Line, RulerKind::Ellipse, RulerKind::Rectangle];

    pub fn from_code(code: i64) -> Option<RulerKind> {
        usize::try_from(code).ok().and_then(|i| RulerKind::ALL.get(i).copied())
    }

    pub fn label(self) -> &'static str {
        match self {
            RulerKind::Line => "Line",
            RulerKind::Ellipse => "Ellipse",
            RulerKind::Rectangle => "Rectangle",
        }
    }
}

/// One kind of guide's settings (every kind has them all; each uses its own).
#[derive(Clone, Debug, PartialEq)]
pub struct GuideSettings {
    /// The grids' spacing (pixels).
    pub size: i64,
    pub perspective: PerspectiveMode,
    pub opacity: f32,
    /// The grids' origin, the first vanishing point, the shapes' and the symmetry's middle.
    pub origin: Vec2,
    /// The second and third vanishing points.
    pub origin2: Vec2,
    pub origin3: Vec2,
    pub rotation: f32,
    /// The ellipse's and the rectangle's whole width and height.
    pub shape_size: Vec2,
    /// The lines' colour (the perspective guide's: one a vanishing point).
    pub colours: [Rgba; 3],
    /// The symmetry turns its copies round its middle instead of mirroring them.
    pub rotational: bool,
    pub symmetry: SymmetryMode,
    /// Keys we don't know, written back as read.
    others: Map<String, Value>,
}

const SETTINGS_KEYS: [&str; 13] = ["s", "pM", "op", "o", "o2", "o3", "r", "sS", "c", "c2", "c3", "rS", "sM"];

impl GuideSettings {
    /// What a missing record or key reads as.
    fn missing() -> GuideSettings {
        GuideSettings {
            size: 1,
            perspective: PerspectiveMode::OnePoint,
            opacity: DEFAULT_OPACITY,
            origin: Vec2::ZERO,
            origin2: Vec2::ZERO,
            origin3: Vec2::ZERO,
            rotation: 0.0,
            shape_size: Vec2::ZERO,
            colours: [Rgba::BLACK; 3],
            rotational: false,
            symmetry: SymmetryMode::Mirror,
            others: Map::new(),
        }
    }

    /// A kind's settings as the app makes them for a canvas of `canvas` pixels.
    pub fn new(kind: GuideKind, canvas: (u32, u32)) -> GuideSettings {
        let (w, h) = (canvas.0 as f32, canvas.1 as f32);
        let middle = Vec2::new(w * 0.5, h * 0.5);
        let base = GuideSettings::missing();
        match kind {
            GuideKind::Grid | GuideKind::Isometric => GuideSettings { size: DEFAULT_GRID_SIZE, ..base },
            GuideKind::Perspective => GuideSettings {
                perspective: PerspectiveMode::TwoPoint,
                opacity: PERSPECTIVE_OPACITY,
                origin: Vec2::new(w * 0.2, h * 0.5),
                origin2: Vec2::new(w * 0.8, h * 0.5),
                origin3: Vec2::new(w * 0.5, h * 0.8),
                colours: PERSPECTIVE_COLOURS,
                ..base
            },
            GuideKind::Ellipse | GuideKind::Rectangle => {
                let r = w.min(h) * 0.3;
                GuideSettings { origin: middle, shape_size: Vec2::new(r, r), ..base }
            }
            GuideKind::Symmetry => GuideSettings { origin: middle, rotation: std::f32::consts::FRAC_PI_2, ..base },
        }
    }

    /// The settings from their record; missing keys as the app reads them.
    pub fn read(v: &Value) -> GuideSettings {
        let d = GuideSettings::missing();
        GuideSettings {
            size: i64_at(v, "s").unwrap_or(d.size),
            perspective: i64_at(v, "pM").and_then(PerspectiveMode::from_code).unwrap_or_default(),
            opacity: float(v, "op").unwrap_or(d.opacity),
            origin: point(v, "o"),
            origin2: point(v, "o2"),
            origin3: point(v, "o3"),
            rotation: float(v, "r").unwrap_or(0.0),
            shape_size: point(v, "sS"),
            colours: [rgb(v, "c"), rgb(v, "c2"), rgb(v, "c3")],
            rotational: bool_at(v, "rS").unwrap_or(false),
            symmetry: i64_at(v, "sM").and_then(SymmetryMode::from_code).unwrap_or_default(),
            others: others(v, &SETTINGS_KEYS),
        }
    }

    /// The record as the app writes it: each key left out while it holds what a missing key reads as.
    pub fn json(&self) -> Value {
        let mut m = self.others.clone();
        put(&mut m, "s", (self.size != 1).then(|| json!(self.size)));
        put(&mut m, "pM", (self.perspective != PerspectiveMode::OnePoint).then(|| json!(self.perspective as u8)));
        put(&mut m, "op", (self.opacity != DEFAULT_OPACITY).then(|| num(self.opacity)));
        for (key, p) in [("o", self.origin), ("o2", self.origin2), ("o3", self.origin3), ("sS", self.shape_size)] {
            put(&mut m, key, (p != Vec2::ZERO).then(|| pair(p)));
        }
        put(&mut m, "r", (self.rotation != 0.0).then(|| num(self.rotation)));
        for (key, c) in ["c", "c2", "c3"].into_iter().zip(self.colours) {
            put(&mut m, key, (c.with_alpha(1.0) != Rgba::BLACK).then(|| rgb_json(c)));
        }
        put(&mut m, "rS", self.rotational.then_some(Value::Bool(true)));
        put(&mut m, "sM", (self.symmetry != SymmetryMode::Mirror).then(|| json!(self.symmetry as u8)));
        Value::Object(m)
    }
}

/// A project's guides and ruler.
#[derive(Clone, Debug, PartialEq)]
pub struct Guides {
    /// The chosen guide shows (and helps drawing).
    pub enabled: bool,
    pub ruler_enabled: bool,
    pub kind: GuideKind,
    pub ruler_kind: RulerKind,
    /// Each kind's settings, in [`GuideKind::ALL`]'s order.
    pub settings: [GuideSettings; KINDS],
    pub ruler_origin: Vec2,
    pub ruler_rotation: f32,
    pub ruler_shape_size: Vec2,
    pub ruler_line_width: f32,
    pub ruler_colour: Rgba,
    /// Strokes follow the guide (Drawing Assist).
    pub assist: bool,
    others: Map<String, Value>,
}

const STATE_KEYS: [&str; 16] =
    ["gE", "rE", "gT", "rT", "grS", "isS", "peS", "elS", "reS", "syS", "rO", "rR", "rSS", "rLW", "rC", "aD"];

impl Guides {
    /// Guides as a new project has them: all off, each kind set up for a canvas of `canvas`.
    pub fn new(canvas: (u32, u32)) -> Guides {
        Guides {
            enabled: false,
            ruler_enabled: false,
            kind: GuideKind::Grid,
            ruler_kind: RulerKind::Line,
            settings: GuideKind::ALL.map(|k| GuideSettings::new(k, canvas)),
            ruler_origin: Vec2::ZERO,
            ruler_rotation: 0.0,
            ruler_shape_size: Vec2::new(DEFAULT_RULER_SHAPE, DEFAULT_RULER_SHAPE),
            ruler_line_width: DEFAULT_RULER_WIDTH,
            ruler_colour: DEFAULT_RULER_COLOUR,
            assist: true,
            others: Map::new(),
        }
    }

    /// The guides from their record (`gS`); none unless it is an object. A kind's missing
    /// settings are set up for `canvas` (the app refuses such a record; we keep what we can).
    pub fn read(v: &Value, canvas: (u32, u32)) -> Option<Guides> {
        if !v.is_object() {
            return None;
        }
        let settings = GuideKind::ALL.map(|k| match get(v, k.record()) {
            Some(s) if s.is_object() => GuideSettings::read(s),
            _ => GuideSettings::new(k, canvas),
        });
        Some(Guides {
            enabled: bool_at(v, "gE").unwrap_or(false),
            ruler_enabled: bool_at(v, "rE").unwrap_or(false),
            kind: i64_at(v, "gT").and_then(GuideKind::from_code).unwrap_or_default(),
            ruler_kind: i64_at(v, "rT").and_then(RulerKind::from_code).unwrap_or_default(),
            settings,
            ruler_origin: point(v, "rO"),
            ruler_rotation: float(v, "rR").unwrap_or(0.0),
            ruler_shape_size: get(v, "rSS")
                .and_then(pair_of)
                .unwrap_or(Vec2::new(DEFAULT_RULER_SHAPE, DEFAULT_RULER_SHAPE)),
            ruler_line_width: float(v, "rLW").unwrap_or(DEFAULT_RULER_WIDTH),
            ruler_colour: get(v, "rC").filter(|c| c.is_object()).map_or(DEFAULT_RULER_COLOUR, rgba),
            assist: bool_at(v, "aD").unwrap_or(true),
            others: others(v, &STATE_KEYS),
        })
    }

    /// The record as the app writes it: the six settings always, the rest left out while it holds
    /// what a missing key reads as.
    pub fn json(&self) -> Value {
        let mut m = self.others.clone();
        put(&mut m, "gE", self.enabled.then_some(Value::Bool(true)));
        put(&mut m, "rE", self.ruler_enabled.then_some(Value::Bool(true)));
        put(&mut m, "gT", (self.kind != GuideKind::Grid).then(|| json!(self.kind.code())));
        put(&mut m, "rT", (self.ruler_kind != RulerKind::Line).then(|| json!(self.ruler_kind as u8)));
        for (k, s) in GuideKind::ALL.iter().zip(&self.settings) {
            m.insert(k.record().to_owned(), s.json());
        }
        put(&mut m, "rO", (self.ruler_origin != Vec2::ZERO).then(|| pair(self.ruler_origin)));
        put(&mut m, "rR", (self.ruler_rotation != 0.0).then(|| num(self.ruler_rotation)));
        let shape = self.ruler_shape_size;
        put(&mut m, "rSS", (shape != Vec2::new(DEFAULT_RULER_SHAPE, DEFAULT_RULER_SHAPE)).then(|| pair(shape)));
        put(&mut m, "rLW", (self.ruler_line_width != DEFAULT_RULER_WIDTH).then(|| num(self.ruler_line_width)));
        put(&mut m, "rC", (self.ruler_colour != DEFAULT_RULER_COLOUR).then(|| rgba_json(self.ruler_colour)));
        put(&mut m, "aD", (!self.assist).then_some(Value::Bool(false)));
        Value::Object(m)
    }

    /// The chosen kind's settings.
    pub fn selected(&self) -> &GuideSettings {
        let [grid, iso, persp, ellipse, rect, sym] = &self.settings;
        match self.kind {
            GuideKind::Grid => grid,
            GuideKind::Isometric => iso,
            GuideKind::Perspective => persp,
            GuideKind::Ellipse => ellipse,
            GuideKind::Rectangle => rect,
            GuideKind::Symmetry => sym,
        }
    }

    pub fn selected_mut(&mut self) -> &mut GuideSettings {
        let [grid, iso, persp, ellipse, rect, sym] = &mut self.settings;
        match self.kind {
            GuideKind::Grid => grid,
            GuideKind::Isometric => iso,
            GuideKind::Perspective => persp,
            GuideKind::Ellipse => ellipse,
            GuideKind::Rectangle => rect,
            GuideKind::Symmetry => sym,
        }
    }
}

fn put(m: &mut Map<String, Value>, key: &str, v: Option<Value>) {
    match v {
        Some(v) => {
            m.insert(key.to_owned(), v);
        }
        None => {
            m.remove(key);
        }
    }
}

fn others(v: &Value, known: &[&str]) -> Map<String, Value> {
    v.as_object()
        .map(|m| m.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

fn float(v: &Value, key: &str) -> Option<f32> {
    let x = get(v, key)?.as_f64()? as f32;
    x.is_finite().then_some(x)
}

fn pair_of(v: &Value) -> Option<Vec2> {
    let a = v.as_array()?;
    let (x, y) = (a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32);
    let p = Vec2::new(x, y);
    p.is_finite().then_some(p)
}

fn point(v: &Value, key: &str) -> Vec2 {
    get(v, key).and_then(pair_of).unwrap_or(Vec2::ZERO)
}

fn pair(p: Vec2) -> Value {
    json!([num(p.x), num(p.y)])
}

fn part(v: &Value, key: &str, d: f32) -> f32 {
    get(v, key).and_then(Value::as_f64).map_or(d, |x| x as f32)
}

fn rgb(v: &Value, key: &str) -> Rgba {
    get(v, key)
        .filter(|c| c.is_object())
        .map_or(Rgba::BLACK, |c| Rgba::new(part(c, "r", 0.0), part(c, "g", 0.0), part(c, "b", 0.0), 1.0).clamped())
}

fn rgba(c: &Value) -> Rgba {
    Rgba::new(part(c, "r", 0.0), part(c, "g", 0.0), part(c, "b", 0.0), part(c, "a", 1.0)).clamped()
}

fn rgb_json(c: Rgba) -> Value {
    let c = c.clamped();
    json!({"r": num(c.r), "g": num(c.g), "b": num(c.b)})
}

fn rgba_json(c: Rgba) -> Value {
    let c = c.clamped();
    json!({"r": num(c.r), "g": num(c.g), "b": num(c.b), "a": num(c.a)})
}

#[cfg(test)]
mod tests;
