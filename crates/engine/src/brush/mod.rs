//! Brushes: every setting of the brush editor's eleven tabs, kept per brush, and the stamps a
//! brush lays along a stroke.
//!
//! - [`BrushSettings`] is a brush: its numbers ([`Setting`]), switches ([`Switch`]) and choices
//!   (mode, blend modes, shape and grain pictures), each within its measured range.
//! - [`stroke`] turns a pen's samples into stamps (dabs) by those settings.
//! - [`textures`] makes the shape and grain pictures (our own, drawn in code).
//! - [`blend`] blends two values or colours by a blend mode.
//! - [`file`] reads and writes a brush and a collection as JSON.
//! - [`imports`] takes in brush files made for other painting apps.

pub mod abr;
pub mod atlas;
pub mod blend;
pub mod file;
pub mod footprint;
pub mod imports;
pub mod pack;
#[cfg(test)]
mod replay;
pub mod smoothing;
pub mod stroke;
pub mod textures;

pub use stroke::{Dab, Outside, OutsideEngine, Sample, StrokeBuilder, dab_coverage, pressure_factor};

/// What a brush draws: pixels, or vector shapes or strokes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BrushMode {
    #[default]
    Pixel,
    VectorShape,
    VectorStroke,
}

impl BrushMode {
    pub const ALL: [BrushMode; 3] = [BrushMode::Pixel, BrushMode::VectorShape, BrushMode::VectorStroke];

    pub fn raw(self) -> i64 {
        match self {
            BrushMode::Pixel => 0,
            BrushMode::VectorShape => 1,
            BrushMode::VectorStroke => 2,
        }
    }

    pub fn from_raw(v: i64) -> BrushMode {
        match v {
            1 => BrushMode::VectorShape,
            2 => BrushMode::VectorStroke,
            _ => BrushMode::Pixel,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BrushMode::Pixel => "Pixel",
            BrushMode::VectorShape => "Vector Shape",
            BrushMode::VectorStroke => "Vector Stroke",
        }
    }
}

/// How two colours combine: the stroke over the picture, the grain over a stamp, the second
/// brush over the first. The numbers are the file's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlendMode {
    #[default]
    Normal,
    Erase,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    Add,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
    Height,
    LinearHeight,
}

impl BlendMode {
    /// Every mode, in the file's order.
    pub const ALL: [BlendMode; 29] = [
        BlendMode::Normal,
        BlendMode::Erase,
        BlendMode::Darken,
        BlendMode::Multiply,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::DarkerColor,
        BlendMode::Lighten,
        BlendMode::Screen,
        BlendMode::ColorDodge,
        BlendMode::Add,
        BlendMode::LighterColor,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::HardLight,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::HardMix,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Subtract,
        BlendMode::Divide,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
        BlendMode::Height,
        BlendMode::LinearHeight,
    ];

    /// The picker's groups, each under its heading.
    pub const GROUPS: [(&'static str, &'static [BlendMode]); 6] = [
        ("NORMAL", &[BlendMode::Normal]),
        (
            "DARKEN",
            &[
                BlendMode::Darken,
                BlendMode::Multiply,
                BlendMode::ColorBurn,
                BlendMode::LinearBurn,
                BlendMode::DarkerColor,
            ],
        ),
        (
            "LIGHTEN",
            &[BlendMode::Lighten, BlendMode::Screen, BlendMode::ColorDodge, BlendMode::Add, BlendMode::LighterColor],
        ),
        (
            "OVERLAY",
            &[
                BlendMode::Overlay,
                BlendMode::SoftLight,
                BlendMode::HardLight,
                BlendMode::VividLight,
                BlendMode::LinearLight,
                BlendMode::PinLight,
                BlendMode::HardMix,
            ],
        ),
        ("INVERSION", &[BlendMode::Difference, BlendMode::Exclusion, BlendMode::Subtract, BlendMode::Divide]),
        ("COMPONENT", &[BlendMode::Hue, BlendMode::Saturation, BlendMode::Color, BlendMode::Luminosity]),
    ];

    pub fn raw(self) -> i64 {
        BlendMode::ALL.iter().position(|m| *m == self).map_or(0, |i| i as i64)
    }

    /// The mode of a file's number (Normal for one we don't know).
    pub fn from_raw(v: i64) -> BlendMode {
        usize::try_from(v).ok().and_then(|i| BlendMode::ALL.get(i)).copied().unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            BlendMode::Normal => "Normal",
            BlendMode::Erase => "Erase",
            BlendMode::Darken => "Darken",
            BlendMode::Multiply => "Multiply",
            BlendMode::ColorBurn => "Color Burn",
            BlendMode::LinearBurn => "Linear Burn",
            BlendMode::DarkerColor => "Darker Color",
            BlendMode::Lighten => "Lighten",
            BlendMode::Screen => "Screen",
            BlendMode::ColorDodge => "Color Dodge",
            BlendMode::Add => "Add",
            BlendMode::LighterColor => "Lighter Color",
            BlendMode::Overlay => "Overlay",
            BlendMode::SoftLight => "Soft Light",
            BlendMode::HardLight => "Hard Light",
            BlendMode::VividLight => "Vivid Light",
            BlendMode::LinearLight => "Linear Light",
            BlendMode::PinLight => "Pin Light",
            BlendMode::HardMix => "Hard Mix",
            BlendMode::Difference => "Difference",
            BlendMode::Exclusion => "Exclusion",
            BlendMode::Subtract => "Subtract",
            BlendMode::Divide => "Divide",
            BlendMode::Hue => "Hue",
            BlendMode::Saturation => "Saturation",
            BlendMode::Color => "Color",
            BlendMode::Luminosity => "Luminosity",
            BlendMode::Height => "Height",
            BlendMode::LinearHeight => "Linear Height",
        }
    }
}

/// Where the grain sits: on each stamp (moving with it by the movement) or over the whole stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GrainMode {
    #[default]
    PerStamp,
    PerStroke,
}

/// A vector stroke's ends and corners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineCap {
    Butt,
    #[default]
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineJoin {
    Miter,
    #[default]
    Round,
    Bevel,
}

/// The texture ids a new brush starts with: a hard round shape and a plain (all white) grain.
pub const ROUND_SHAPE: &str = "tooncraft.texture.shape.hard_round";
pub const PLAIN_GRAIN: &str = "tooncraft.texture.grain.plain";

/// A brush: every setting of the brush editor's tabs.
#[derive(Clone, Debug, PartialEq)]
pub struct BrushSettings {
    pub id: String,
    pub name: String,
    /// When the brush was last changed (ISO 8601), if known.
    pub modified: Option<String>,
    // Stroke
    pub mode: BrushMode,
    pub spacing: f32,
    pub fall_off: f32,
    pub smoothing: f32,
    pub show_gap: bool,
    pub catch_up: bool,
    pub adjust_with_speed: bool,
    pub blend_mode: BlendMode,
    pub draw_behind: bool,
    pub anti_aliasing: bool,
    pub pixel_perfect: bool,
    pub gamma_correct: bool,
    pub auto_fill: bool,
    pub vector_smoothing: f32,
    pub line_cap: LineCap,
    pub line_join: LineJoin,
    // Shape
    pub shape: String,
    pub shape_inverted: bool,
    pub shape_flip_x: bool,
    pub shape_flip_y: bool,
    // Grain
    pub grain: String,
    pub grain_mode: GrainMode,
    pub grain_inverted: bool,
    pub grain_movement: f32,
    pub grain_scale: f32,
    pub grain_blend_mode: BlendMode,
    pub grain_brightness: f32,
    pub grain_contrast: f32,
    pub grain_depth: f32,
    pub grain_depth_jitter: f32,
    pub grain_depth_pressure: f32,
    pub grain_depth_tilt: f32,
    pub grain_depth_speed: f32,
    // Scatter
    pub scatter: f32,
    pub scatter_all_directions: bool,
    pub scatter_pressure: f32,
    pub stamp_count: f32,
    pub stamp_count_jitter: f32,
    pub stamp_count_pressure: f32,
    // Size
    pub size_jitter: f32,
    pub size_pressure: f32,
    pub size_tilt: f32,
    pub size_speed: f32,
    pub size_roll: f32,
    pub size_compression: bool,
    pub size_tilt_stretch: bool,
    pub size_tilt_shift: bool,
    pub min_size: f32,
    pub max_size: f32,
    pub default_size: f32,
    /// The second brush's size against the first's.
    pub relative_dual_size: f32,
    // Opacity: the flow card, then the opacity card
    pub flow: f32,
    pub flow_jitter: f32,
    pub flow_pressure: f32,
    pub flow_tilt: f32,
    pub flow_speed: f32,
    pub flow_roll: f32,
    pub opacity_pressure: f32,
    pub gradation_tilt: f32,
    pub bleed_tilt: f32,
    pub min_opacity: f32,
    pub max_opacity: f32,
    // Rotation
    pub rotation_jitter: f32,
    pub random_base_rotation: bool,
    /// Radians, 0..2π.
    pub base_rotation: f32,
    pub rotation_behaviour: f32,
    pub rotation_roll: f32,
    // Wet mix
    pub wetness: f32,
    pub wetness_pressure: f32,
    pub wetness_jitter: f32,
    pub attack: f32,
    pub attack_pressure: f32,
    pub attack_tilt: f32,
    pub attack_roll: f32,
    pub attack_jitter: f32,
    pub load: f32,
    pub clean_after_stroke: bool,
    pub load_after_stroke: bool,
    // Colour dynamics
    pub colour_jitter: f32,
    pub colour_pressure: f32,
    pub hue_jitter: f32,
    pub saturation_jitter: f32,
    pub brightness_jitter: f32,
    // General
    /// Radians, 0..π/2.
    pub tilt_threshold: f32,
    pub roll_from_start: bool,
    /// The second brush, when the dual brush is on, and how its stamps combine with the first's.
    pub dual: Option<Box<BrushSettings>>,
    pub dual_blend_mode: BlendMode,
    /// Keys of the brush's file we don't read, kept to be written back.
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for BrushSettings {
    fn default() -> BrushSettings {
        BrushSettings::new_brush()
    }
}

impl BrushSettings {
    /// A new brush, as the library's "New Brush" makes it.
    pub fn new_brush() -> BrushSettings {
        BrushSettings {
            id: String::new(),
            name: "Unnamed".to_owned(),
            modified: None,
            mode: BrushMode::Pixel,
            spacing: 0.1,
            fall_off: 0.0,
            smoothing: 0.1,
            show_gap: false,
            catch_up: true,
            adjust_with_speed: true,
            blend_mode: BlendMode::Normal,
            draw_behind: false,
            anti_aliasing: true,
            pixel_perfect: false,
            gamma_correct: false,
            auto_fill: false,
            vector_smoothing: 0.05,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            shape: ROUND_SHAPE.to_owned(),
            shape_inverted: false,
            shape_flip_x: false,
            shape_flip_y: false,
            grain: PLAIN_GRAIN.to_owned(),
            grain_mode: GrainMode::PerStamp,
            grain_inverted: false,
            grain_movement: 1.0,
            grain_scale: 1.0,
            grain_blend_mode: BlendMode::Multiply,
            grain_brightness: 0.0,
            grain_contrast: 0.0,
            grain_depth: 1.0,
            grain_depth_jitter: 0.0,
            grain_depth_pressure: 0.0,
            grain_depth_tilt: 0.0,
            grain_depth_speed: 0.0,
            scatter: 0.0,
            scatter_all_directions: true,
            scatter_pressure: 0.0,
            stamp_count: 1.0,
            stamp_count_jitter: 0.0,
            stamp_count_pressure: 0.0,
            size_jitter: 0.0,
            size_pressure: 0.0,
            size_tilt: 0.0,
            size_speed: 0.0,
            size_roll: 0.0,
            size_compression: false,
            size_tilt_stretch: false,
            size_tilt_shift: false,
            min_size: 1.0,
            max_size: 512.0,
            default_size: 0.25,
            relative_dual_size: 1.0,
            flow: 1.0,
            flow_jitter: 0.0,
            flow_pressure: 0.0,
            flow_tilt: 0.0,
            flow_speed: 0.0,
            flow_roll: 0.0,
            opacity_pressure: 0.0,
            gradation_tilt: 0.0,
            bleed_tilt: 0.0,
            min_opacity: 0.0,
            max_opacity: 1.0,
            rotation_jitter: 0.0,
            random_base_rotation: false,
            base_rotation: 0.0,
            rotation_behaviour: 0.0,
            rotation_roll: 0.0,
            wetness: 0.0,
            wetness_pressure: 0.0,
            wetness_jitter: 0.0,
            attack: 0.5,
            attack_pressure: 0.0,
            attack_tilt: 0.0,
            attack_roll: 0.0,
            attack_jitter: 0.0,
            load: 1.0,
            clean_after_stroke: true,
            load_after_stroke: true,
            colour_jitter: 0.0,
            colour_pressure: 0.0,
            hue_jitter: 0.0,
            saturation_jitter: 0.0,
            brightness_jitter: 0.0,
            tilt_threshold: 22f32.to_radians(),
            roll_from_start: false,
            dual: None,
            dual_blend_mode: BlendMode::Multiply,
            extra: serde_json::Map::new(),
        }
    }

    /// The size a size slider position (0..1) gives, in whole pixels, between the brush's least
    /// and greatest size.
    pub fn size_px(&self, slider: f32) -> f32 {
        let lo = self.min_size.clamp(1.0, 5000.0);
        let hi = self.max_size.clamp(lo, 5000.0);
        let t = if slider.is_finite() { slider.clamp(0.0, 1.0) } else { 0.0 };
        (lo + t * (hi - lo)).round().max(1.0)
    }

    /// The slider position that gives `px` pixels.
    pub fn slider_for_px(&self, px: f32) -> f32 {
        let lo = self.min_size.clamp(1.0, 5000.0);
        let hi = self.max_size.clamp(lo, 5000.0);
        if hi - lo < 1e-6 || !px.is_finite() { 0.0 } else { ((px - lo) / (hi - lo)).clamp(0.0, 1.0) }
    }

    /// Every number brought into its range (not-a-number to its default), and the second brush
    /// with it.
    pub fn clamped(mut self) -> BrushSettings {
        let fresh = BrushSettings::new_brush();
        for s in Setting::ALL {
            let v = s.get(&self);
            s.set(&mut self, if v.is_finite() { v } else { s.get(&fresh) });
        }
        if self.max_size < self.min_size {
            self.max_size = self.min_size;
        }
        self.dual = self.dual.map(|d| Box::new(d.clamped()));
        self
    }

    /// Turns the second brush on (a fresh one, or the one kept from before) or off.
    pub fn set_dual(&mut self, on: bool, kept: &mut Option<Box<BrushSettings>>) {
        if on && self.dual.is_none() {
            let second = kept.take().unwrap_or_else(|| {
                let mut b = BrushSettings::new_brush();
                b.pixel_perfect = true;
                Box::new(b)
            });
            self.dual = Some(second);
        } else if !on && let Some(d) = self.dual.take() {
            *kept = Some(d);
        }
    }
}

/// Each setting's field: its value, or a place to change it.
macro_rules! fields {
    ($s:expr, $b:expr, $t:ty, ref) => {
        match $s {
            Setting::Spacing => $b.spacing,
            Setting::FallOff => $b.fall_off,
            Setting::Smoothing => $b.smoothing,
            Setting::VectorSmoothing => $b.vector_smoothing,
            Setting::GrainMovement => $b.grain_movement,
            Setting::GrainScale => $b.grain_scale,
            Setting::GrainBrightness => $b.grain_brightness,
            Setting::GrainContrast => $b.grain_contrast,
            Setting::GrainDepth => $b.grain_depth,
            Setting::GrainDepthJitter => $b.grain_depth_jitter,
            Setting::GrainDepthPressure => $b.grain_depth_pressure,
            Setting::GrainDepthTilt => $b.grain_depth_tilt,
            Setting::GrainDepthSpeed => $b.grain_depth_speed,
            Setting::Scatter => $b.scatter,
            Setting::ScatterPressure => $b.scatter_pressure,
            Setting::StampCount => $b.stamp_count,
            Setting::StampCountJitter => $b.stamp_count_jitter,
            Setting::StampCountPressure => $b.stamp_count_pressure,
            Setting::SizeJitter => $b.size_jitter,
            Setting::SizePressure => $b.size_pressure,
            Setting::SizeTilt => $b.size_tilt,
            Setting::SizeSpeed => $b.size_speed,
            Setting::SizeRoll => $b.size_roll,
            Setting::MinSize => $b.min_size,
            Setting::MaxSize => $b.max_size,
            Setting::DefaultSize => $b.default_size,
            Setting::RelativeDualSize => $b.relative_dual_size,
            Setting::Flow => $b.flow,
            Setting::FlowJitter => $b.flow_jitter,
            Setting::FlowPressure => $b.flow_pressure,
            Setting::FlowTilt => $b.flow_tilt,
            Setting::FlowSpeed => $b.flow_speed,
            Setting::FlowRoll => $b.flow_roll,
            Setting::OpacityPressure => $b.opacity_pressure,
            Setting::GradationTilt => $b.gradation_tilt,
            Setting::BleedTilt => $b.bleed_tilt,
            Setting::MinOpacity => $b.min_opacity,
            Setting::MaxOpacity => $b.max_opacity,
            Setting::RotationJitter => $b.rotation_jitter,
            Setting::BaseRotation => $b.base_rotation,
            Setting::RotationBehaviour => $b.rotation_behaviour,
            Setting::RotationRoll => $b.rotation_roll,
            Setting::Wetness => $b.wetness,
            Setting::WetnessPressure => $b.wetness_pressure,
            Setting::WetnessJitter => $b.wetness_jitter,
            Setting::Attack => $b.attack,
            Setting::AttackPressure => $b.attack_pressure,
            Setting::AttackTilt => $b.attack_tilt,
            Setting::AttackRoll => $b.attack_roll,
            Setting::AttackJitter => $b.attack_jitter,
            Setting::Load => $b.load,
            Setting::ColourJitter => $b.colour_jitter,
            Setting::ColourPressure => $b.colour_pressure,
            Setting::HueJitter => $b.hue_jitter,
            Setting::SaturationJitter => $b.saturation_jitter,
            Setting::BrightnessJitter => $b.brightness_jitter,
            Setting::TiltThreshold => $b.tilt_threshold,
        }
    };
    ($s:expr, $b:expr, $t:ty, mut) => {
        match $s {
            Setting::Spacing => &mut $b.spacing,
            Setting::FallOff => &mut $b.fall_off,
            Setting::Smoothing => &mut $b.smoothing,
            Setting::VectorSmoothing => &mut $b.vector_smoothing,
            Setting::GrainMovement => &mut $b.grain_movement,
            Setting::GrainScale => &mut $b.grain_scale,
            Setting::GrainBrightness => &mut $b.grain_brightness,
            Setting::GrainContrast => &mut $b.grain_contrast,
            Setting::GrainDepth => &mut $b.grain_depth,
            Setting::GrainDepthJitter => &mut $b.grain_depth_jitter,
            Setting::GrainDepthPressure => &mut $b.grain_depth_pressure,
            Setting::GrainDepthTilt => &mut $b.grain_depth_tilt,
            Setting::GrainDepthSpeed => &mut $b.grain_depth_speed,
            Setting::Scatter => &mut $b.scatter,
            Setting::ScatterPressure => &mut $b.scatter_pressure,
            Setting::StampCount => &mut $b.stamp_count,
            Setting::StampCountJitter => &mut $b.stamp_count_jitter,
            Setting::StampCountPressure => &mut $b.stamp_count_pressure,
            Setting::SizeJitter => &mut $b.size_jitter,
            Setting::SizePressure => &mut $b.size_pressure,
            Setting::SizeTilt => &mut $b.size_tilt,
            Setting::SizeSpeed => &mut $b.size_speed,
            Setting::SizeRoll => &mut $b.size_roll,
            Setting::MinSize => &mut $b.min_size,
            Setting::MaxSize => &mut $b.max_size,
            Setting::DefaultSize => &mut $b.default_size,
            Setting::RelativeDualSize => &mut $b.relative_dual_size,
            Setting::Flow => &mut $b.flow,
            Setting::FlowJitter => &mut $b.flow_jitter,
            Setting::FlowPressure => &mut $b.flow_pressure,
            Setting::FlowTilt => &mut $b.flow_tilt,
            Setting::FlowSpeed => &mut $b.flow_speed,
            Setting::FlowRoll => &mut $b.flow_roll,
            Setting::OpacityPressure => &mut $b.opacity_pressure,
            Setting::GradationTilt => &mut $b.gradation_tilt,
            Setting::BleedTilt => &mut $b.bleed_tilt,
            Setting::MinOpacity => &mut $b.min_opacity,
            Setting::MaxOpacity => &mut $b.max_opacity,
            Setting::RotationJitter => &mut $b.rotation_jitter,
            Setting::BaseRotation => &mut $b.base_rotation,
            Setting::RotationBehaviour => &mut $b.rotation_behaviour,
            Setting::RotationRoll => &mut $b.rotation_roll,
            Setting::Wetness => &mut $b.wetness,
            Setting::WetnessPressure => &mut $b.wetness_pressure,
            Setting::WetnessJitter => &mut $b.wetness_jitter,
            Setting::Attack => &mut $b.attack,
            Setting::AttackPressure => &mut $b.attack_pressure,
            Setting::AttackTilt => &mut $b.attack_tilt,
            Setting::AttackRoll => &mut $b.attack_roll,
            Setting::AttackJitter => &mut $b.attack_jitter,
            Setting::Load => &mut $b.load,
            Setting::ColourJitter => &mut $b.colour_jitter,
            Setting::ColourPressure => &mut $b.colour_pressure,
            Setting::HueJitter => &mut $b.hue_jitter,
            Setting::SaturationJitter => &mut $b.saturation_jitter,
            Setting::BrightnessJitter => &mut $b.brightness_jitter,
            Setting::TiltThreshold => &mut $b.tilt_threshold,
        }
    };
}

/// Each switch's field: its value, or a place to change it.
macro_rules! switches {
    ($s:expr, $b:expr, ref) => {
        match $s {
            Switch::ShowGap => $b.show_gap,
            Switch::CatchUp => $b.catch_up,
            Switch::AdjustWithSpeed => $b.adjust_with_speed,
            Switch::DrawBehind => $b.draw_behind,
            Switch::AntiAliasing => $b.anti_aliasing,
            Switch::PixelPerfect => $b.pixel_perfect,
            Switch::GammaCorrect => $b.gamma_correct,
            Switch::AutoFill => $b.auto_fill,
            Switch::ShapeInverted => $b.shape_inverted,
            Switch::ShapeFlipX => $b.shape_flip_x,
            Switch::ShapeFlipY => $b.shape_flip_y,
            Switch::GrainInverted => $b.grain_inverted,
            Switch::ScatterAllDirections => $b.scatter_all_directions,
            Switch::SizeCompression => $b.size_compression,
            Switch::SizeTiltStretch => $b.size_tilt_stretch,
            Switch::SizeTiltShift => $b.size_tilt_shift,
            Switch::RandomBaseRotation => $b.random_base_rotation,
            Switch::CleanAfterStroke => $b.clean_after_stroke,
            Switch::LoadAfterStroke => $b.load_after_stroke,
            Switch::RollFromStart => $b.roll_from_start,
        }
    };
    ($s:expr, $b:expr, mut) => {
        match $s {
            Switch::ShowGap => &mut $b.show_gap,
            Switch::CatchUp => &mut $b.catch_up,
            Switch::AdjustWithSpeed => &mut $b.adjust_with_speed,
            Switch::DrawBehind => &mut $b.draw_behind,
            Switch::AntiAliasing => &mut $b.anti_aliasing,
            Switch::PixelPerfect => &mut $b.pixel_perfect,
            Switch::GammaCorrect => &mut $b.gamma_correct,
            Switch::AutoFill => &mut $b.auto_fill,
            Switch::ShapeInverted => &mut $b.shape_inverted,
            Switch::ShapeFlipX => &mut $b.shape_flip_x,
            Switch::ShapeFlipY => &mut $b.shape_flip_y,
            Switch::GrainInverted => &mut $b.grain_inverted,
            Switch::ScatterAllDirections => &mut $b.scatter_all_directions,
            Switch::SizeCompression => &mut $b.size_compression,
            Switch::SizeTiltStretch => &mut $b.size_tilt_stretch,
            Switch::SizeTiltShift => &mut $b.size_tilt_shift,
            Switch::RandomBaseRotation => &mut $b.random_base_rotation,
            Switch::CleanAfterStroke => &mut $b.clean_after_stroke,
            Switch::LoadAfterStroke => &mut $b.load_after_stroke,
            Switch::RollFromStart => &mut $b.roll_from_start,
        }
    };
}

/// Every number a brush has, with its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Setting {
    Spacing,
    FallOff,
    Smoothing,
    VectorSmoothing,
    GrainMovement,
    GrainScale,
    GrainBrightness,
    GrainContrast,
    GrainDepth,
    GrainDepthJitter,
    GrainDepthPressure,
    GrainDepthTilt,
    GrainDepthSpeed,
    Scatter,
    ScatterPressure,
    StampCount,
    StampCountJitter,
    StampCountPressure,
    SizeJitter,
    SizePressure,
    SizeTilt,
    SizeSpeed,
    SizeRoll,
    MinSize,
    MaxSize,
    DefaultSize,
    RelativeDualSize,
    Flow,
    FlowJitter,
    FlowPressure,
    FlowTilt,
    FlowSpeed,
    FlowRoll,
    OpacityPressure,
    GradationTilt,
    BleedTilt,
    MinOpacity,
    MaxOpacity,
    RotationJitter,
    BaseRotation,
    RotationBehaviour,
    RotationRoll,
    Wetness,
    WetnessPressure,
    WetnessJitter,
    Attack,
    AttackPressure,
    AttackTilt,
    AttackRoll,
    AttackJitter,
    Load,
    ColourJitter,
    ColourPressure,
    HueJitter,
    SaturationJitter,
    BrightnessJitter,
    TiltThreshold,
}

impl Setting {
    pub const ALL: [Setting; 57] = [
        Setting::Spacing,
        Setting::FallOff,
        Setting::Smoothing,
        Setting::VectorSmoothing,
        Setting::GrainMovement,
        Setting::GrainScale,
        Setting::GrainBrightness,
        Setting::GrainContrast,
        Setting::GrainDepth,
        Setting::GrainDepthJitter,
        Setting::GrainDepthPressure,
        Setting::GrainDepthTilt,
        Setting::GrainDepthSpeed,
        Setting::Scatter,
        Setting::ScatterPressure,
        Setting::StampCount,
        Setting::StampCountJitter,
        Setting::StampCountPressure,
        Setting::SizeJitter,
        Setting::SizePressure,
        Setting::SizeTilt,
        Setting::SizeSpeed,
        Setting::SizeRoll,
        Setting::MinSize,
        Setting::MaxSize,
        Setting::DefaultSize,
        Setting::RelativeDualSize,
        Setting::Flow,
        Setting::FlowJitter,
        Setting::FlowPressure,
        Setting::FlowTilt,
        Setting::FlowSpeed,
        Setting::FlowRoll,
        Setting::OpacityPressure,
        Setting::GradationTilt,
        Setting::BleedTilt,
        Setting::MinOpacity,
        Setting::MaxOpacity,
        Setting::RotationJitter,
        Setting::BaseRotation,
        Setting::RotationBehaviour,
        Setting::RotationRoll,
        Setting::Wetness,
        Setting::WetnessPressure,
        Setting::WetnessJitter,
        Setting::Attack,
        Setting::AttackPressure,
        Setting::AttackTilt,
        Setting::AttackRoll,
        Setting::AttackJitter,
        Setting::Load,
        Setting::ColourJitter,
        Setting::ColourPressure,
        Setting::HueJitter,
        Setting::SaturationJitter,
        Setting::BrightnessJitter,
        Setting::TiltThreshold,
    ];

    /// The setting's least and greatest value.
    pub fn range(self) -> (f32, f32) {
        use Setting::*;
        match self {
            Spacing => (0.0, 2.0),
            Scatter => (0.0, 10.0),
            GrainScale => (0.1, 10.0),
            StampCount => (1.0, 10.0),
            MinSize | MaxSize => (1.0, 5000.0),
            RelativeDualSize => (0.001, 5.0),
            Flow => (0.01, 1.0),
            BaseRotation => (0.0, std::f32::consts::TAU),
            TiltThreshold => (0.0, std::f32::consts::FRAC_PI_2),
            // the controls that can work either way
            GrainBrightness | GrainContrast | GrainDepthPressure | GrainDepthSpeed | ScatterPressure
            | StampCountPressure | SizePressure | SizeSpeed | SizeRoll | FlowPressure | FlowSpeed | FlowRoll
            | OpacityPressure | RotationBehaviour | WetnessPressure | AttackPressure | AttackRoll => (-1.0, 1.0),
            _ => (0.0, 1.0),
        }
    }

    /// Whether the setting runs both ways from 0 (its slider sits at the middle at 0).
    pub fn bipolar(self) -> bool {
        self.range().0 < 0.0
    }

    pub fn get(self, b: &BrushSettings) -> f32 {
        fields!(self, b, f32, ref)
    }

    /// Sets the setting, kept within its range (whole numbers for sizes and the stamp count);
    /// a value that isn't a number changes nothing.
    pub fn set(self, b: &mut BrushSettings, v: f32) {
        if !v.is_finite() {
            return;
        }
        let (lo, hi) = self.range();
        let mut v = v.clamp(lo, hi);
        if matches!(self, Setting::MinSize | Setting::MaxSize | Setting::StampCount) {
            v = v.round();
        }
        *self.slot(b) = v;
    }

    fn slot(self, b: &mut BrushSettings) -> &mut f32 {
        fields!(self, b, f32, mut)
    }
}

/// Every on/off a brush has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    ShowGap,
    CatchUp,
    AdjustWithSpeed,
    DrawBehind,
    AntiAliasing,
    PixelPerfect,
    GammaCorrect,
    AutoFill,
    ShapeInverted,
    ShapeFlipX,
    ShapeFlipY,
    GrainInverted,
    ScatterAllDirections,
    SizeCompression,
    SizeTiltStretch,
    SizeTiltShift,
    RandomBaseRotation,
    CleanAfterStroke,
    LoadAfterStroke,
    RollFromStart,
}

impl Switch {
    pub const ALL: [Switch; 20] = [
        Switch::ShowGap,
        Switch::CatchUp,
        Switch::AdjustWithSpeed,
        Switch::DrawBehind,
        Switch::AntiAliasing,
        Switch::PixelPerfect,
        Switch::GammaCorrect,
        Switch::AutoFill,
        Switch::ShapeInverted,
        Switch::ShapeFlipX,
        Switch::ShapeFlipY,
        Switch::GrainInverted,
        Switch::ScatterAllDirections,
        Switch::SizeCompression,
        Switch::SizeTiltStretch,
        Switch::SizeTiltShift,
        Switch::RandomBaseRotation,
        Switch::CleanAfterStroke,
        Switch::LoadAfterStroke,
        Switch::RollFromStart,
    ];

    pub fn get(self, b: &BrushSettings) -> bool {
        switches!(self, b, ref)
    }

    pub fn set(self, b: &mut BrushSettings, on: bool) {
        *self.slot(b) = on;
    }

    fn slot(self, b: &mut BrushSettings) -> &mut bool {
        switches!(self, b, mut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_brush_has_the_measured_defaults() {
        let b = BrushSettings::new_brush();
        assert_eq!((b.name.as_str(), b.max_size, b.min_size, b.default_size), ("Unnamed", 512.0, 1.0, 0.25));
        assert!((b.tilt_threshold.to_degrees() - 22.0).abs() < 1e-4);
        assert!(!b.show_gap && b.catch_up && b.adjust_with_speed);
        assert_eq!((b.grain_blend_mode, b.attack, b.load, b.stamp_count), (BlendMode::Multiply, 0.5, 1.0, 1.0));
    }

    #[test]
    fn settings_stay_in_their_ranges() {
        let mut b = BrushSettings::new_brush();
        Setting::Spacing.set(&mut b, 5.0);
        Setting::Flow.set(&mut b, 0.0);
        Setting::SizePressure.set(&mut b, -3.0);
        Setting::MaxSize.set(&mut b, 99.6);
        Setting::StampCount.set(&mut b, 3.4);
        Setting::Scatter.set(&mut b, f32::NAN);
        assert_eq!((b.spacing, b.flow, b.size_pressure, b.max_size, b.stamp_count), (2.0, 0.01, -1.0, 100.0, 3.0));
        assert_eq!(b.scatter, 0.0);
        assert!(Setting::GrainContrast.bipolar() && !Setting::SizeJitter.bipolar());
        for s in Setting::ALL {
            let (lo, hi) = s.range();
            let v = s.get(&BrushSettings::new_brush());
            assert!(v >= lo && v <= hi, "{s:?} {v}");
        }
    }

    #[test]
    fn sizes_follow_the_brush_range() {
        let mut b = BrushSettings::new_brush();
        assert_eq!(b.size_px(0.1), 52.0);
        b.min_size = 10.0;
        b.max_size = 20.0;
        assert_eq!((b.size_px(0.0), b.size_px(1.0), b.size_px(f32::NAN)), (10.0, 20.0, 10.0));
        assert!((b.slider_for_px(15.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_dual_brush_comes_back_as_it_was() {
        let mut b = BrushSettings::new_brush();
        let mut kept = None;
        b.set_dual(true, &mut kept);
        if let Some(d) = b.dual.as_mut() {
            d.spacing = 0.5;
        }
        b.set_dual(false, &mut kept);
        assert!(b.dual.is_none() && kept.is_some());
        b.set_dual(true, &mut kept);
        assert_eq!(b.dual.as_ref().map(|d| d.spacing), Some(0.5));
    }

    #[test]
    fn blend_modes_keep_the_files_numbers() {
        assert_eq!(BlendMode::from_raw(3), BlendMode::Multiply);
        assert_eq!(BlendMode::Subtract.raw(), 21);
        assert_eq!(BlendMode::LinearHeight.raw(), 28);
        assert_eq!(BlendMode::from_raw(200), BlendMode::Normal);
        assert_eq!(BlendMode::GROUPS.iter().map(|g| g.1.len()).sum::<usize>(), 26);
    }
}
