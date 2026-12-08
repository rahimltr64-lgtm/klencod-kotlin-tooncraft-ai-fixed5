//! Colours: sRGB with straight alpha, and the premultiplied bytes the pixels keep.

/// A colour in sRGB, straight (not premultiplied) alpha, each part 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);
    pub const TRANSPARENT: Rgba = Rgba::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Rgba {
        Rgba { r, g, b, a }
    }

    /// An opaque colour from `0xRRGGBB`.
    pub fn from_rgb_hex(hex: u32) -> Rgba {
        let part = |shift: u32| ((hex >> shift) & 0xFF) as f32 / 255.0;
        Rgba::new(part(16), part(8), part(0), 1.0)
    }

    /// Each part kept within 0..1 (not a number counts as 0).
    pub fn clamped(self) -> Rgba {
        let c = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        Rgba::new(c(self.r), c(self.g), c(self.b), c(self.a))
    }

    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a, ..self }
    }

    /// The colour as premultiplied bytes, as pixels keep it.
    pub fn premultiplied_bytes(self) -> [u8; 4] {
        let c = self.clamped();
        let byte = |v: f32| (v * 255.0).round() as u8;
        [byte(c.r * c.a), byte(c.g * c.a), byte(c.b * c.a), byte(c.a)]
    }

    /// An opaque colour from hue `h` (degrees), saturation `s` and brightness `v` (0..1).
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Rgba {
        let h = if h.is_finite() { h.rem_euclid(360.0) } else { 0.0 } / 60.0;
        let s = if s.is_finite() { s.clamp(0.0, 1.0) } else { 0.0 };
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let c = v * s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        Rgba::new(r + m, g + m, b + m, 1.0)
    }

    /// Hue (degrees, 0 for greys), saturation and brightness (0..1).
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let c = self.clamped();
        let max = c.r.max(c.g).max(c.b);
        let min = c.r.min(c.g).min(c.b);
        let d = max - min;
        let h = if d <= 0.0 {
            0.0
        } else if max == c.r {
            60.0 * ((c.g - c.b) / d).rem_euclid(6.0)
        } else if max == c.g {
            60.0 * ((c.b - c.r) / d + 2.0)
        } else {
            60.0 * ((c.r - c.g) / d + 4.0)
        };
        let s = if max <= 0.0 { 0.0 } else { d / max };
        (h, s, max)
    }

    /// `0xRRGGBB`, alpha left out.
    pub fn rgb_hex(self) -> u32 {
        let c = self.clamped();
        let byte = |v: f32| u32::from((v * 255.0).round() as u8);
        (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
    }
}

/// sRGB's transfer to linear light, and back.
pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// Linear sRGB to the OKLab space (L, a, b), and back.
fn to_oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// The colour share `t` of the way from `a` to `b`, mixed in OKLab (alpha mixed straight).
pub fn mix_oklab(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let lin = |c: Rgba| [srgb_to_linear(c.r), srgb_to_linear(c.g), srgb_to_linear(c.b)];
    let (p, q) = (to_oklab(lin(a.clamped())), to_oklab(lin(b.clamped())));
    let m = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
    let [r, g, bl] = from_oklab(m).map(|v| linear_to_srgb(v.clamp(0.0, 1.0)));
    Rgba::new(r, g, bl, a.a + (b.a - a.a) * t).clamped()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        assert_eq!(Rgba::from_hsv(0.0, 1.0, 1.0).rgb_hex(), 0xFF0000);
        assert_eq!(Rgba::from_hsv(120.0, 1.0, 1.0).rgb_hex(), 0x00FF00);
        assert_eq!(Rgba::from_hsv(240.0, 1.0, 0.5).rgb_hex(), 0x000080);
        assert_eq!(Rgba::from_hsv(360.0, 0.0, 1.0).rgb_hex(), 0xFFFFFF);
        let (h, s, v) = Rgba::from_rgb_hex(0x5AC431).to_hsv();
        assert_eq!(Rgba::from_hsv(h, s, v).rgb_hex(), 0x5AC431);
        assert_eq!(Rgba::BLACK.to_hsv(), (0.0, 0.0, 0.0));
    }

    #[test]
    fn hex_round_trips_and_premultiplies() {
        let c = Rgba::from_rgb_hex(0xE5432B);
        assert_eq!(c.rgb_hex(), 0xE5432B);
        assert_eq!(c.with_alpha(0.5).premultiplied_bytes(), [115, 34, 22, 128]);
        assert_eq!(Rgba::new(f32::NAN, 2.0, -1.0, 1.0).premultiplied_bytes(), [0, 255, 0, 255]);
    }

    #[test]
    fn oklab_mixes_end_at_their_colours_and_keep_greys_grey() {
        let (red, blue) = (Rgba::from_rgb_hex(0xFF0000), Rgba::from_rgb_hex(0x0000FF));
        assert_eq!(mix_oklab(red, blue, 0.0).rgb_hex(), 0xFF0000);
        assert_eq!(mix_oklab(red, blue, 1.0).rgb_hex(), 0x0000FF);
        let grey = mix_oklab(Rgba::BLACK, Rgba::WHITE, 0.5);
        assert!((grey.r - grey.g).abs() < 1e-3 && (grey.g - grey.b).abs() < 1e-3);
        // halfway in OKLab's lightness: darker than halfway in sRGB's numbers
        assert!(grey.r > 0.3 && grey.r < 0.5, "{grey:?}");
        let half = mix_oklab(red.with_alpha(0.0), red, 0.5);
        assert!((half.a - 0.5).abs() < 1e-6);
    }
}
