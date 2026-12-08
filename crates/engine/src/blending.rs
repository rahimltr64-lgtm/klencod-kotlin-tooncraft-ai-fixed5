//! How what a layer shows meets what is under it: its blend mode (one of the brush modes, by the
//! file's number, or a container's Pass Through) and the mixing of one premultiplied colour onto
//! another.
//!
//! Mixing is source-over with blending: the top colour is first moved toward the mode's result by
//! how opaque the colour under it is, then laid over it as usual, so over nothing every mode is
//! plain Normal. Colours are mixed as they are stored (no linearising).

use crate::brush::BlendMode;

/// A layer's or row's blend mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Mode(BlendMode),
    /// A row's or group's: its layers meet what is under it each with its own mode (while it is
    /// at full opacity); a picture's (from a file): Normal.
    PassThrough,
}

/// What a pixel or vector layer starts as.
pub const NORMAL: Blend = Blend::Mode(BlendMode::Normal);

/// Pass Through's number in files.
const PASS_THROUGH_RAW: i64 = 200;

impl Blend {
    /// Its number in files.
    pub fn raw(self) -> i64 {
        match self {
            Blend::Mode(m) => m.raw(),
            Blend::PassThrough => PASS_THROUGH_RAW,
        }
    }

    /// The mode of a file's number; none for one that isn't a layer's.
    pub fn from_raw(v: i64) -> Option<Blend> {
        match v {
            PASS_THROUGH_RAW => Some(Blend::PassThrough),
            0..=28 => Some(Blend::Mode(BlendMode::from_raw(v))),
            _ => None,
        }
    }

    /// The mode it is laid with (Pass Through as Normal).
    pub fn mode(self) -> BlendMode {
        match self {
            Blend::Mode(m) => m,
            Blend::PassThrough => BlendMode::Normal,
        }
    }

    pub fn is_pass_through(self) -> bool {
        self == Blend::PassThrough
    }

    pub fn label(self) -> &'static str {
        match self {
            Blend::Mode(m) => m.label(),
            Blend::PassThrough => "Pass Through",
        }
    }

    /// The picker's groups, each under its heading: Pass Through first in the first one when the
    /// layer takes it (rows, groups, vector layers).
    pub fn groups(pass_through: bool) -> Vec<(&'static str, Vec<Blend>)> {
        BlendMode::GROUPS
            .iter()
            .enumerate()
            .map(|(i, (title, modes))| {
                let mut list: Vec<Blend> = modes.iter().map(|m| Blend::Mode(*m)).collect();
                if i == 0 && pass_through {
                    list.insert(0, Blend::PassThrough);
                }
                (*title, list)
            })
            .collect()
    }
}

/// Luminosity as the component modes weigh it.
fn luma(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Luminosity as Darker and Lighter Color weigh it.
fn luma_coarse(c: [f32; 3]) -> f32 {
    0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// `c` brought back into 0..1 keeping its luminosity.
fn clip_colour(c: [f32; 3]) -> [f32; 3] {
    let l = luma(c);
    let lo = c[0].min(c[1]).min(c[2]);
    let hi = c[0].max(c[1]).max(c[2]);
    let mut out = c;
    if lo < 0.0 && l - lo > 1e-7 {
        out = out.map(|v| l + (v - l) * l / (l - lo));
    }
    if hi > 1.0 && hi - l > 1e-7 {
        out = out.map(|v| l + (v - l) * (1.0 - l) / (hi - l));
    }
    out
}

fn with_luma(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - luma(c);
    clip_colour(c.map(|v| v + d))
}

fn saturation(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn with_saturation(c: [f32; 3], s: f32) -> [f32; 3] {
    let hi = c[0].max(c[1]).max(c[2]);
    let lo = c[0].min(c[1]).min(c[2]);
    if hi - lo <= 0.0 {
        return [0.0; 3];
    }
    c.map(|v| (v - lo) * s / (hi - lo))
}

/// One channel of a separable mode: `s` on top of `b`, straight 0..1. Color Burn, Vivid Light's
/// darkening half and Divide are left unclamped (their result is clamped once mixed).
pub fn channel(mode: BlendMode, b: f32, s: f32) -> f32 {
    let screen = |b: f32, s: f32| s + b - s * b;
    let burn = |b: f32, s: f32| {
        if b >= 1.0 {
            1.0
        } else if s <= 0.0 {
            0.0
        } else {
            1.0 - (1.0 - b) / s
        }
    };
    let dodge = |b: f32, s: f32| {
        if b <= 0.0 {
            0.0
        } else if s >= 1.0 {
            1.0
        } else {
            (b / (1.0 - s)).min(1.0)
        }
    };
    let hard =
        |b: f32, s: f32| if s > 0.5 { (1.0 - 2.0 * (1.0 - s) * (1.0 - b)).max(0.0) } else { (2.0 * s * b).min(1.0) };
    match mode {
        BlendMode::Darken => b.min(s),
        BlendMode::Multiply => b * s,
        BlendMode::ColorBurn => burn(b, s),
        BlendMode::LinearBurn => (s + b - 1.0).max(0.0),
        BlendMode::Lighten => b.max(s),
        BlendMode::Screen => screen(b, s),
        BlendMode::ColorDodge => dodge(b, s),
        BlendMode::Add => (s + b).min(1.0),
        BlendMode::Overlay => hard(s, b),
        BlendMode::SoftLight => {
            let b = b.min(1.0);
            if s <= 0.5 { b - (1.0 - 2.0 * s) * b * (1.0 - b) } else { b + (2.0 * s - 1.0) * (b.max(0.0).sqrt() - b) }
        }
        BlendMode::HardLight => hard(b, s),
        BlendMode::VividLight => {
            if s <= 0.5 {
                if s <= 0.0 {
                    0.0
                } else if b >= 1.0 {
                    1.0
                } else {
                    (1.0 - (1.0 - b) / (2.0 * s)).min(1.0)
                }
            } else if s >= 1.0 {
                1.0
            } else if b <= 0.0 {
                0.0
            } else {
                (b / (2.0 * (1.0 - s))).min(1.0)
            }
        }
        BlendMode::LinearLight => (b + 2.0 * s - 1.0).clamp(0.0, 1.0),
        BlendMode::PinLight => {
            let a = 2.0 * s - 1.0;
            if a > b {
                a
            } else if a < b && 2.0 * s > b {
                b
            } else {
                2.0 * s
            }
        }
        BlendMode::HardMix => {
            let t = s + b;
            if t < 1.0 {
                0.0
            } else if t > 1.0 {
                1.0
            } else {
                b
            }
        }
        BlendMode::Difference => (s - b).abs(),
        BlendMode::Exclusion => (s + b - 2.0 * s * b).min(1.0),
        BlendMode::Subtract => (b - s).max(0.0),
        BlendMode::Divide => {
            if b <= 0.0 {
                0.0
            } else if s <= 0.0 {
                1.0
            } else {
                b / s
            }
        }
        _ => s,
    }
}

/// A mode's colour for `s` (straight, 0..1) on top of `b`: the separable modes channel by channel,
/// the others on the whole colour.
pub fn mix(mode: BlendMode, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    match mode {
        BlendMode::Hue => with_luma(with_saturation(s, saturation(b)), luma(b)),
        BlendMode::Saturation => with_luma(with_saturation(b, saturation(s)), luma(b)),
        BlendMode::Color => with_luma(s, luma(b)),
        BlendMode::Luminosity => with_luma(b, luma(s)),
        BlendMode::DarkerColor => {
            if luma_coarse(s) < luma_coarse(b) {
                s
            } else {
                b
            }
        }
        BlendMode::LighterColor => {
            if luma_coarse(s) < luma_coarse(b) {
                b
            } else {
                s
            }
        }
        m => [channel(m, b[0], s[0]), channel(m, b[1], s[1]), channel(m, b[2], s[2])],
    }
}

/// `source` laid over `backdrop` by `mode` (both premultiplied, 0..1). Erase takes the source's
/// coverage away; Height and Linear Height (brush grain modes) lay as Normal.
pub fn blend_pixel(backdrop: [f32; 4], source: [f32; 4], mode: BlendMode) -> [f32; 4] {
    let (sa, ba) = (source[3].clamp(0.0, 1.0), backdrop[3].clamp(0.0, 1.0));
    let over = || {
        let keep = 1.0 - sa;
        [source[0] + backdrop[0] * keep, source[1] + backdrop[1] * keep, source[2] + backdrop[2] * keep, sa + ba * keep]
    };
    match mode {
        BlendMode::Normal | BlendMode::Height | BlendMode::LinearHeight => over(),
        BlendMode::Erase => backdrop.map(|v| v * (1.0 - sa)),
        _ if sa <= 0.0 => backdrop,
        _ if ba <= 0.0 => source,
        _ => {
            let cs = [source[0] / sa, source[1] / sa, source[2] / sa];
            let cb = [backdrop[0] / ba, backdrop[1] / ba, backdrop[2] / ba];
            let b = mix(mode, cb, cs);
            let ao = sa + ba * (1.0 - sa);
            let t = sa / ao.max(1e-8);
            let mut out = [0.0, 0.0, 0.0, ao];
            for k in 0..3 {
                let (s, b, d) = (
                    cs.get(k).copied().unwrap_or(0.0),
                    b.get(k).copied().unwrap_or(0.0),
                    cb.get(k).copied().unwrap_or(0.0),
                );
                let mixed = (1.0 - ba) * s + ba * b;
                if let Some(o) = out.get_mut(k) {
                    *o = (t * mixed + (1.0 - t) * d).clamp(0.0, 1.0) * ao;
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn modes_keep_the_files_numbers_and_pass_through_is_200() {
        assert_eq!(Blend::from_raw(0), Some(NORMAL));
        assert_eq!(Blend::from_raw(3), Some(Blend::Mode(BlendMode::Multiply)));
        assert_eq!(Blend::from_raw(200), Some(Blend::PassThrough));
        assert_eq!(Blend::from_raw(201), None);
        assert_eq!(Blend::from_raw(-1), None);
        assert_eq!(Blend::PassThrough.raw(), 200);
        assert_eq!(Blend::Mode(BlendMode::Luminosity).raw(), 26);
        assert_eq!(Blend::PassThrough.mode(), BlendMode::Normal);
        let groups = Blend::groups(true);
        assert_eq!(groups.len(), 6);
        assert_eq!(groups[0], ("NORMAL", vec![Blend::PassThrough, NORMAL]));
        assert_eq!(Blend::groups(false)[0].1, vec![NORMAL]);
        assert_eq!(groups.iter().map(|g| g.1.len()).sum::<usize>(), 27);
    }

    #[test]
    fn over_nothing_every_mode_is_the_source_and_over_opaque_its_formula() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let half_grey = [0.25, 0.25, 0.25, 0.5];
        for m in BlendMode::ALL {
            if m != BlendMode::Erase {
                assert!(close(blend_pixel([0.0; 4], half_grey, m), half_grey), "{m:?}");
            }
        }
        // grey 0.5 multiplied onto opaque red: half the red
        assert!(close(blend_pixel(red, [0.5, 0.5, 0.5, 1.0], BlendMode::Multiply), [0.5, 0.0, 0.0, 1.0]));
        // at half strength: halfway between red and the multiplied red
        assert!(close(blend_pixel(red, [0.25, 0.25, 0.25, 0.5], BlendMode::Multiply), [0.75, 0.0, 0.0, 1.0]));
        // screen of white: white
        assert!(close(blend_pixel(red, [1.0; 4], BlendMode::Screen), [1.0; 4]));
        // erase takes the source's coverage away
        assert!(close(blend_pixel(red, [0.0, 0.0, 0.0, 0.5], BlendMode::Erase), [0.5, 0.0, 0.0, 0.5]));
        // nothing on top: the backdrop
        assert!(close(blend_pixel(red, [0.0; 4], BlendMode::Difference), red));
    }

    #[test]
    fn soft_light_takes_the_square_root_branch_and_components_weigh_by_0_299() {
        // white soft light over a 4 % grey: the square root, 0.2
        assert!((channel(BlendMode::SoftLight, 0.04, 1.0) - 0.2).abs() < 1e-6);
        assert!((luma([1.0, 0.0, 0.0]) - 0.299).abs() < 1e-6);
        // Luminosity keeps the backdrop's colour at the top's brightness
        let c = mix(BlendMode::Luminosity, [1.0, 0.0, 0.0], [0.5, 0.5, 0.5]);
        assert!((luma(c) - 0.5).abs() < 1e-3);
        // ties: Lighter Color takes the top, Darker Color the backdrop; Hard Mix at the sum 1, the backdrop
        assert_eq!(mix(BlendMode::LighterColor, [0.2; 3], [0.2; 3]), [0.2; 3]);
        assert_eq!(channel(BlendMode::HardMix, 0.3, 0.7), 0.3);
        // Color Burn and Divide aren't clamped before mixing
        assert!(channel(BlendMode::ColorBurn, 0.1, 0.2) < 0.0);
        assert!(channel(BlendMode::Divide, 0.8, 0.4) > 1.0);
    }
}
