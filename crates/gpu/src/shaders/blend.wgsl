// Blend modes: a premultiplied colour laid onto another by a mode (the file's numbers), as the
// engine's `blending` lays them: the top colour moved toward the mode's result by how opaque the
// colour under it is, then laid over it. Prepended to the shaders that lay layers with a mode.

// A texel's channels as the bytes they hold (0 to 255).
fn bytes_of(c: vec4<f32>) -> vec4<f32> {
    return floor(c * 255.0 + vec4<f32>(0.5));
}

// Sums on bytes (0 to 255) rounded to bytes as the processor rounds them: a half goes up.
fn round_bytes(v: vec4<f32>) -> vec4<f32> {
    let w = floor(v);
    return clamp(select(w, w + vec4<f32>(1.0), v - w >= vec4<f32>(0.5)), vec4<f32>(0.0), vec4<f32>(255.0));
}

// `v` as it is (`z` is always 0), passed where no compiler can see through: a product passed
// through it is rounded on its own, never fused with the sum it goes into (the processor rounds
// each step).
fn apart(v: vec4<f32>, z: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(bitcast<vec4<u32>>(v) ^ vec4<u32>(z));
}

fn apart1(v: f32, z: u32) -> f32 {
    return bitcast<f32>(bitcast<u32>(v) ^ z);
}

// Picture `s` (bytes) laid onto `d` (bytes) at opacity `o` with mode `m` by the processor's sums,
// in bytes: nothing laid where `s` has no coverage (in a group, with the normal mode, only where it
// has nothing at all), an opaque pixel at full strength its own, else each channel the upper's at
// the opacity and the lower's at what the upper leaves; another mode's sums on colours (0 to 1).
// `z` is 0 (see [`apart`]).
fn lay_bytes(d: vec4<f32>, s: vec4<f32>, o: f32, m: u32, in_group: bool, z: u32) -> vec4<f32> {
    let nothing = select(s.a <= 0.0, all(s <= vec4<f32>(0.0)), in_group && m == 0u);
    if (nothing) {
        return d;
    }
    if (m != 0u) {
        return round_bytes(blend_onto(d / 255.0, s / 255.0 * o, m) * 255.0);
    }
    if (s.a >= 255.0 && o >= 1.0) {
        return s;
    }
    let keep = 1.0 - apart1(s.a / 255.0 * o, z);
    return round_bytes(apart(s * o, z) + apart(d * keep, z));
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn luma_coarse(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.30, 0.59, 0.11));
}

fn clip_colour(c: vec3<f32>) -> vec3<f32> {
    let l = luma(c);
    let lo = min(min(c.r, c.g), c.b);
    let hi = max(max(c.r, c.g), c.b);
    var out = c;
    if (lo < 0.0 && l - lo > 1e-7) {
        out = vec3<f32>(l) + (out - vec3<f32>(l)) * l / (l - lo);
    }
    if (hi > 1.0 && hi - l > 1e-7) {
        out = vec3<f32>(l) + (out - vec3<f32>(l)) * (1.0 - l) / (hi - l);
    }
    return out;
}

fn with_luma(c: vec3<f32>, l: f32) -> vec3<f32> {
    return clip_colour(c + vec3<f32>(l - luma(c)));
}

fn saturation(c: vec3<f32>) -> f32 {
    return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}

fn with_saturation(c: vec3<f32>, s: f32) -> vec3<f32> {
    let hi = max(max(c.r, c.g), c.b);
    let lo = min(min(c.r, c.g), c.b);
    if (hi - lo <= 0.0) {
        return vec3<f32>(0.0);
    }
    return (c - vec3<f32>(lo)) * s / (hi - lo);
}

fn hard(b: f32, s: f32) -> f32 {
    if (s > 0.5) {
        return max(1.0 - 2.0 * (1.0 - s) * (1.0 - b), 0.0);
    }
    return min(2.0 * s * b, 1.0);
}

// One channel of a separable mode `m`: `s` on top of `b`.
fn channel(m: u32, b: f32, s: f32) -> f32 {
    switch m {
        case 2u: { return min(b, s); }
        case 3u: { return b * s; }
        case 4u: {
            if (b >= 1.0) { return 1.0; }
            if (s <= 0.0) { return 0.0; }
            return 1.0 - (1.0 - b) / s;
        }
        case 5u: { return max(s + b - 1.0, 0.0); }
        case 7u: { return max(b, s); }
        case 8u: { return s + b - s * b; }
        case 9u: {
            if (b <= 0.0) { return 0.0; }
            if (s >= 1.0) { return 1.0; }
            return min(b / (1.0 - s), 1.0);
        }
        case 10u: { return min(s + b, 1.0); }
        case 12u: { return hard(s, b); }
        case 13u: {
            let bb = min(b, 1.0);
            if (s <= 0.5) { return bb - (1.0 - 2.0 * s) * bb * (1.0 - bb); }
            return bb + (2.0 * s - 1.0) * (sqrt(max(bb, 0.0)) - bb);
        }
        case 14u: { return hard(b, s); }
        case 15u: {
            if (s <= 0.5) {
                if (s <= 0.0) { return 0.0; }
                if (b >= 1.0) { return 1.0; }
                return min(1.0 - (1.0 - b) / (2.0 * s), 1.0);
            }
            if (s >= 1.0) { return 1.0; }
            if (b <= 0.0) { return 0.0; }
            return min(b / (2.0 * (1.0 - s)), 1.0);
        }
        case 16u: { return clamp(b + 2.0 * s - 1.0, 0.0, 1.0); }
        case 17u: {
            let a = 2.0 * s - 1.0;
            if (a > b) { return a; }
            if (a < b && 2.0 * s > b) { return b; }
            return 2.0 * s;
        }
        case 18u: {
            let t = s + b;
            if (t < 1.0) { return 0.0; }
            if (t > 1.0) { return 1.0; }
            return b;
        }
        case 19u: { return abs(s - b); }
        case 20u: { return min(s + b - 2.0 * s * b, 1.0); }
        case 21u: { return max(b - s, 0.0); }
        case 22u: {
            if (b <= 0.0) { return 0.0; }
            if (s <= 0.0) { return 1.0; }
            return b / s;
        }
        default: { return s; }
    }
}

// The mode's colour for straight `s` on top of straight `b`.
fn mix_mode(m: u32, b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch m {
        case 6u: { return select(b, s, luma_coarse(s) < luma_coarse(b)); }
        case 11u: { return select(s, b, luma_coarse(s) < luma_coarse(b)); }
        case 23u: { return with_luma(with_saturation(s, saturation(b)), luma(b)); }
        case 24u: { return with_luma(with_saturation(b, saturation(s)), luma(b)); }
        case 25u: { return with_luma(s, luma(b)); }
        case 26u: { return with_luma(b, luma(s)); }
        default: { return vec3<f32>(channel(m, b.r, s.r), channel(m, b.g, s.g), channel(m, b.b, s.b)); }
    }
}

// `src` laid over `dst` (both premultiplied) by mode `m`.
fn blend_onto(dst: vec4<f32>, src: vec4<f32>, m: u32) -> vec4<f32> {
    let sa = clamp(src.a, 0.0, 1.0);
    let ba = clamp(dst.a, 0.0, 1.0);
    if (m == 0u || m == 27u || m == 28u) {
        return src + dst * (1.0 - sa);
    }
    if (m == 1u) {
        return dst * (1.0 - sa);
    }
    if (sa <= 0.0) {
        return dst;
    }
    if (ba <= 0.0) {
        return src;
    }
    let cs = src.rgb / sa;
    let cb = dst.rgb / ba;
    let mixed = (1.0 - ba) * cs + ba * mix_mode(m, cb, cs);
    let ao = sa + ba * (1.0 - sa);
    let t = sa / max(ao, 1e-8);
    let co = clamp(t * mixed + (1.0 - t) * cb, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(co * ao, ao);
}
