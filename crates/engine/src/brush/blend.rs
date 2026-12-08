//! Blend modes: how a value or colour on top (`s`) combines with the one under it (`b`), each
//! part 0..1, by the formulas layers are laid with (see `blending`), and the brush-only height modes.

use super::BlendMode;

/// One channel of a separable mode (the layers' formulas, clamped). The component modes (hue,
/// saturation, colour, luminosity) need all three channels: for a single value they act as Normal.
pub fn channel(mode: BlendMode, b: f32, s: f32) -> f32 {
    let (b, s) = (b.clamp(0.0, 1.0), s.clamp(0.0, 1.0));
    let v = match mode {
        BlendMode::Normal | BlendMode::Erase => s,
        BlendMode::DarkerColor => b.min(s),
        BlendMode::LighterColor => b.max(s),
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity => s,
        // a height map: the top value lowers what is under it below its middle
        BlendMode::Height => b * (2.0 * s).min(1.0),
        BlendMode::LinearHeight => b + s - 0.5,
        m => crate::blending::channel(m, b, s),
    };
    v.clamp(0.0, 1.0)
}

/// A stamp's (or stroke's) coverage `a` with the grain `g` bitten into it `depth` deep by the
/// grain's blend mode: Multiply keeps it as far as the grain is light, Subtract takes the grain's
/// lightness away, Darken keeps the darker of the two, the burns, dodge, overlay and hard mix as
/// their names say, and the height modes keep it where it stands above the grain; any other mode
/// leaves it as it is.
pub fn grain(mode: BlendMode, a: f32, g: f32, depth: f32) -> f32 {
    let (a, g) = (a.clamp(0.0, 1.0), g.clamp(0.0, 1.0));
    let d = if depth.is_finite() { depth.clamp(0.0, 1.0) } else { 0.0 };
    let over = |v: f32, under: f32| if under > 1e-6 { v / under } else { 1.0 };
    let v = match mode {
        BlendMode::Multiply => a * (1.0 - d + d * g),
        BlendMode::Subtract => a - d * g,
        BlendMode::Darken => a + (a.min(g) - a) * d,
        BlendMode::Overlay => a + (g - 0.5) * d * (1.0 - (2.0 * a - 1.0).abs()),
        BlendMode::ColorDodge => over(a, 1.0 - d * g),
        BlendMode::ColorBurn => 1.0 - over(1.0 - a, 1.0 - (1.0 - g) * d),
        BlendMode::LinearBurn => a + (g - 1.0) * d,
        BlendMode::HardMix => 3.0 * a - 2.0 * (1.0 - d * g),
        BlendMode::LinearHeight => (10.0 * a * d * g).max(10.0 * a * d - g),
        BlendMode::Height => 12.5 * a * d - g,
        _ => a,
    };
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

/// The dual brush's coverage where the first brush covers `p` and the second `s`, combined by the
/// second brush's mode: Multiply, Darken, Lighten, the burns, dodge, overlay, hard mix, difference,
/// subtract, divide and linear height by their own rules; any other mode (Normal) the two together.
pub fn dual(mode: BlendMode, p: f32, s: f32) -> f32 {
    let (p, s) = (p.clamp(0.0, 1.0), s.clamp(0.0, 1.0));
    let v = match mode {
        BlendMode::Darken => p.min(s),
        BlendMode::Multiply => p * s,
        BlendMode::ColorBurn if p >= 1.0 => 1.0,
        BlendMode::ColorBurn => 1.0 - (1.0 - p) / s.max(0.1),
        BlendMode::LinearBurn => p + s - 1.0,
        BlendMode::Lighten => p.max(s),
        BlendMode::ColorDodge if s >= 1.0 => 1.0,
        BlendMode::ColorDodge => p / (1.0 - s),
        BlendMode::Overlay if p < 0.5 => 2.0 * p * s,
        BlendMode::Overlay => 1.0 - 2.0 * (1.0 - p) * (1.0 - s),
        BlendMode::HardMix => channel(BlendMode::HardMix, p, s),
        BlendMode::Difference => (s - p).abs(),
        BlendMode::Subtract => p - s,
        BlendMode::Divide if s <= 0.0 => 1.0,
        BlendMode::Divide => p / s,
        BlendMode::LinearHeight => 2.0 * p.powf(0.8) - 1.5 * s * (1.0 - p).powf(0.1),
        _ => p + s - p * s,
    };
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

/// A colour (straight, 0..1) blended onto the colour under it (the layers' formulas, clamped).
pub fn colour(mode: BlendMode, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    match mode {
        BlendMode::Hue
        | BlendMode::Saturation
        | BlendMode::Color
        | BlendMode::Luminosity
        | BlendMode::DarkerColor
        | BlendMode::LighterColor => crate::blending::mix(mode, b, s).map(|v| v.clamp(0.0, 1.0)),
        m => [channel(m, b[0], s[0]), channel(m, b[1], s[1]), channel(m, b[2], s[2])],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_common_modes_blend_as_defined() {
        assert_eq!(channel(BlendMode::Multiply, 0.5, 0.5), 0.25);
        assert_eq!(channel(BlendMode::Screen, 0.5, 0.5), 0.75);
        assert_eq!(channel(BlendMode::Add, 0.7, 0.7), 1.0);
        assert_eq!(channel(BlendMode::Subtract, 0.7, 0.2), 0.5);
        assert_eq!(channel(BlendMode::Difference, 0.2, 0.7), 0.5);
        assert_eq!(channel(BlendMode::Overlay, 0.25, 1.0), 0.5);
        assert_eq!(channel(BlendMode::Normal, f32::NAN, 0.3), 0.3);
    }

    #[test]
    fn grain_bites_by_its_mode_and_depth() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        // multiply and linear burn: white grain keeps the stamp, black takes it, half depth half
        for m in [BlendMode::Multiply, BlendMode::LinearBurn] {
            assert!(near(grain(m, 0.8, 1.0, 1.0), 0.8) && grain(m, 0.8, 0.0, 1.0) == 0.0, "{m:?}");
        }
        assert!(near(grain(BlendMode::Multiply, 0.8, 0.0, 0.5), 0.4));
        assert!(near(grain(BlendMode::LinearBurn, 0.8, 0.0, 0.5), 0.3));
        // subtract takes the grain's lightness away: white takes the stamp, black keeps it
        assert_eq!(grain(BlendMode::Subtract, 0.8, 1.0, 1.0), 0.0);
        assert!(near(grain(BlendMode::Subtract, 0.8, 0.0, 1.0), 0.8));
        assert!(near(grain(BlendMode::Subtract, 0.8, 0.5, 0.5), 0.55));
        // darken: the darker; overlay: mid coverage moved most; normal: nothing
        assert!(near(grain(BlendMode::Darken, 0.8, 0.3, 0.5), 0.55));
        assert!(
            near(grain(BlendMode::Overlay, 0.5, 1.0, 1.0), 1.0) && near(grain(BlendMode::Overlay, 1.0, 0.0, 1.0), 1.0)
        );
        assert!(near(grain(BlendMode::Normal, 0.8, 0.0, 1.0), 0.8));
        // the height modes: full coverage stands above any grain, a little only above a dark one
        assert_eq!(grain(BlendMode::Height, 1.0, 1.0, 1.0), 1.0);
        assert!(near(grain(BlendMode::Height, 0.1, 0.5, 1.0), 0.75) && grain(BlendMode::Height, 0.04, 0.5, 1.0) == 0.0);
        assert!(near(grain(BlendMode::LinearHeight, 0.1, 0.5, 1.0), 0.5));
        // no depth: as it was
        assert!(near(grain(BlendMode::Multiply, 0.7, 0.0, 0.0), 0.7));
    }

    #[test]
    fn the_dual_brush_combines_by_the_second_brushs_mode() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(near(dual(BlendMode::Normal, 0.5, 0.5), 0.75));
        assert!(near(dual(BlendMode::Multiply, 0.5, 0.4), 0.2));
        assert!(near(dual(BlendMode::Darken, 0.5, 0.4), 0.4) && near(dual(BlendMode::Lighten, 0.5, 0.4), 0.5));
        assert!(near(dual(BlendMode::Subtract, 0.5, 0.2), 0.3) && dual(BlendMode::Subtract, 0.2, 0.5) == 0.0);
        assert!(near(dual(BlendMode::LinearBurn, 0.7, 0.6), 0.3) && near(dual(BlendMode::Difference, 0.2, 0.7), 0.5));
        assert_eq!((dual(BlendMode::ColorDodge, 0.3, 1.0), dual(BlendMode::Divide, 0.3, 0.0)), (1.0, 1.0));
        assert!(near(dual(BlendMode::ColorBurn, 0.5, 0.05), 0.0));
        assert!(near(dual(BlendMode::Overlay, 0.25, 0.5), 0.25) && near(dual(BlendMode::Overlay, 0.75, 0.5), 0.75));
    }

    #[test]
    fn component_modes_take_the_parts_they_name() {
        let red = [1.0, 0.0, 0.0];
        let grey = [0.5, 0.5, 0.5];
        // a grey's colour over red: grey with red's brightness (the red stays where it was)
        let lum = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        let c = colour(BlendMode::Luminosity, red, grey);
        assert!((lum(c) - 0.5).abs() < 1e-3);
        let c = colour(BlendMode::Color, grey, red);
        assert!(c[0] > c[1] && (lum(c) - 0.5).abs() < 1e-3);
    }
}
