//! Floor, rounding to a byte and remainders worked out with plain arithmetic, giving what the
//! standard ones give to the bit. Where the processor has no instructions for them (x86-64's
//! baseline has none for floor and rounding; no processor has one for a remainder) the standard
//! ones call into the system's maths library, which the effects' loops over every pixel feel.

/// Floats from this size on are whole.
const WHOLE: f32 = 8_388_608.0;

/// `v.floor()`.
pub(super) fn floor(v: f32) -> f32 {
    // zero keeps its sign; whole floats, the infinities and not-a-number stay as they are
    if v == 0.0 || v.is_nan() || v.abs() >= WHOLE {
        return v;
    }
    let t = v as i32 as f32;
    if t > v { t - 1.0 } else { t }
}

/// `v.round() as u8`, for `v` from 0 to 255 (anything else as that gives it: below 0 and
/// not-a-number 0, above 255 255).
pub(super) fn round_byte(v: f32) -> u8 {
    if v.is_nan() || v < 0.0 {
        return 0;
    }
    if v >= 255.0 {
        return 255;
    }
    // whole part and the rest, both exact below 256; halves go up
    let t = v as u32;
    (t + u32::from(v - t as f32 >= 0.5)) as u8
}

/// `v.rem_euclid(1.0)`.
pub(super) fn rem_one(v: f32) -> f32 {
    if v.is_nan() || v.abs() >= WHOLE {
        return v.rem_euclid(1.0);
    }
    // `v % 1.0`: the part past the whole, exact, with `v`'s sign
    let r = v - v as i32 as f32;
    let r = if r == 0.0 { 0.0f32.copysign(v) } else { r };
    if r < 0.0 { r + 1.0 } else { r }
}

/// `v.rem_euclid(6.0)`.
pub(super) fn rem_six(v: f32) -> f32 {
    // `v % 6.0`, exact: below 6 it is `v`, from 6 to 12 `v − 6`
    let r = if (0.0..6.0).contains(&v) {
        v
    } else if (6.0..12.0).contains(&v) {
        v - 6.0
    } else {
        v % 6.0
    };
    if r < 0.0 { r + 6.0 } else { r }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Floats the cases are tried on: zeros, halves, the edges of whole floats, the infinities,
    /// not-a-number and a sweep of every 4093rd bit pattern.
    fn floats() -> impl Iterator<Item = f32> {
        let edges = [
            0.0,
            -0.0,
            0.5,
            -0.5,
            0.499_999_97,
            1.0,
            -1.0,
            254.5,
            254.499_98,
            255.0,
            255.5,
            1.5,
            -1.5,
            2.5,
            WHOLE,
            -WHOLE,
            WHOLE - 0.5,
            -(WHOLE - 0.5),
            6.0,
            12.0,
            -6.0,
            5.999_999_5,
            11.999_999,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            f32::MIN_POSITIVE,
            -f32::MIN_POSITIVE,
            1.0e-45,
        ];
        edges.into_iter().chain((0..=u32::MAX).step_by(4093).map(f32::from_bits))
    }

    fn same(a: f32, b: f32) -> bool {
        a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
    }

    #[test]
    fn they_give_what_the_standard_ones_give_to_the_bit() {
        let mut n = 0;
        for v in floats() {
            assert!(same(floor(v), v.floor()), "floor {v:e}: {} vs {}", floor(v), v.floor());
            assert!(same(rem_one(v), v.rem_euclid(1.0)), "rem 1 {v:e}: {} vs {}", rem_one(v), v.rem_euclid(1.0));
            assert!(same(rem_six(v), v.rem_euclid(6.0)), "rem 6 {v:e}: {} vs {}", rem_six(v), v.rem_euclid(6.0));
            assert_eq!(round_byte(v), v.round() as u8, "round {v:e}");
            n += 1;
        }
        // every value a byte's rounding sees in the chain: 0 to 255 in steps of a 255th of a 255th
        for k in 0..=255 * 255 {
            let v = k as f32 / 255.0;
            assert_eq!(round_byte(v * 255.0), (v * 255.0).round() as u8);
            assert_eq!(round_byte(v), v.round() as u8);
        }
        assert!(n > 1_000_000);
    }
}
