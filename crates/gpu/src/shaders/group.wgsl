// A group laid onto the canvas: the group as its layers made it (a texture the canvas's size, pixel
// for pixel), kept where its mask covers (a masked group: its base alone; or where it doesn't, turned
// inside out), at its opacity, coloured by its tint if any; laid over what is under it (`fs_group`)
// or, with a blend mode, onto a copy of it (`fs_group_blend`). `fs_opaque` writes a picture's colours
// opaque (black where it has none): a shown base under its run. Premultiplied in and out.

struct LayerParams {
    // rgb: the tint; a: 1 to tint
    tint: vec4<f32>,
    // x: the group's opacity; z: 1 to keep it where its mask isn't; w: 1 when it has a mask
    opacity: vec4<f32>,
    back: vec4<f32>,
    back_move: vec4<f32>,
    area: vec4<f32>,
    // x: the blend mode's number; w: 1 for the processor's sums (the group's colour rounded to
    // bytes before it is laid), 2 for them inside another group
    mode: vec4<f32>,
    clip: vec4<f32>,
};

@group(0) @binding(0) var group_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: LayerParams;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var backdrop_tex: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

// The group's colour at target pixel `q`, masked, tinted and at its opacity.
fn group_colour(q: vec2<i32>) -> vec4<f32> {
    if (params.mode.w > 0.5) {
        let g = group_bytes(q);
        if (params.mode.w < 1.5 && g.a <= 0.0) {
            return vec4<f32>(0.0);
        }
        return g / 255.0;
    }
    var c = textureLoad(group_tex, q, 0);
    if (params.opacity.w > 0.5) {
        let m = textureLoad(mask_tex, q, 0).a;
        c = c * select(m, 1.0 - m, params.opacity.z > 0.5);
    }
    if (params.tint.a > 0.5) {
        c = vec4<f32>(params.tint.rgb * c.a, c.a);
    }
    return c * params.opacity.x;
}

// With the processor's sums: the group's colour at `q` in bytes, as the processor makes it (each
// step rounded): kept where its mask covers (each byte by the mask's coverage), else tinted and at
// its opacity.
fn group_bytes(q: vec2<i32>) -> vec4<f32> {
    var g = bytes_of(textureLoad(group_tex, q, 0));
    if (params.opacity.w > 0.5) {
        let a = bytes_of(textureLoad(mask_tex, q, 0)).a / 255.0;
        g = round_bytes(g * select(a, 1.0 - a, params.opacity.z > 0.5));
    }
    if (params.tint.a > 0.5 || params.opacity.x < 1.0) {
        var c = g / 255.0;
        if (params.tint.a > 0.5) {
            c = vec4<f32>(params.tint.rgb * c.a, c.a);
        }
        g = round_bytes(c * params.opacity.x * 255.0);
    }
    return g;
}

@fragment
fn fs_group(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return group_colour(vec2<i32>(floor(p.xy)));
}

@fragment
fn fs_group_blend(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let q = vec2<i32>(floor(p.xy));
    if (params.mode.w > 0.5) {
        let under = bytes_of(textureLoad(backdrop_tex, q, 0));
        // (a group's `mode.y` is always 0: see `apart`)
        let z = bitcast<u32>(params.mode.y);
        return lay_bytes(under, group_bytes(q), 1.0, u32(params.mode.x), params.mode.w > 1.5, z) / 255.0;
    }
    return blend_onto(textureLoad(backdrop_tex, q, 0), group_colour(q), u32(params.mode.x));
}

@fragment
fn fs_opaque(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(group_tex, vec2<i32>(floor(p.xy)), 0);
    if (params.mode.w > 0.5 && c.a > 0.0) {
        // (the processor's: each colour over the coverage, rounded)
        let b = bytes_of(c);
        return vec4<f32>(round_bytes(vec4<f32>((b.rgb / 255.0) / (b.a / 255.0) * 255.0, 255.0)).rgb / 255.0, 1.0);
    }
    if (c.a > 0.0) {
        return vec4<f32>(c.rgb / c.a, 1.0);
    }
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
