// The selection's hatching over the screen: wherever the selection doesn't cover, light or dark
// stripes (whichever stands out against what is under them) drift slowly across the screen. The
// stripes run in screen space: their phase grows 600 across the target's width and 200 down its
// height and moves 3 a second; each is a sine's crest raised to 0.3 (wide bands, narrow gaps).
// Premultiplied out, drawn over the target.

struct Hatch {
    // the map back from the screen to the canvas: a, b, c, d
    back: vec4<f32>,
    // its move e, f; the composite's corner on the canvas
    back_t: vec4<f32>,
    // the composite's width and height; how far across its texture they reach
    size: vec4<f32>,
    // the screen's width and height; the seconds; the hatching's strength
    screen: vec4<f32>,
    // the colour round the canvas (as the target encodes it)
    surround: vec4<f32>,
    // the map from the canvas into the mask's pixels: a, b, c, d; its move e, f, and its texture's
    // corner in its pixels (it covers only its painted tiles)
    mask: vec4<f32>,
    mask_t: vec4<f32>,
};

@group(0) @binding(0) var canvas: texture_2d<f32>;
@group(0) @binding(1) var canvas_sampler: sampler;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var<uniform> h: Hatch;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

// How much of the canvas point q the selection covers (none off the mask).
fn covered(q: vec2<f32>) -> f32 {
    let m = vec2<f32>(h.mask.x * q.x + h.mask.z * q.y + h.mask_t.x, h.mask.y * q.x + h.mask.w * q.y + h.mask_t.y);
    let size = vec2<i32>(textureDimensions(mask_tex));
    let i = vec2<i32>(floor(m)) - vec2<i32>(i32(h.mask_t.z), i32(h.mask_t.w));
    if (i.x < 0 || i.y < 0 || i.x >= size.x || i.y >= size.y) {
        return 0.0;
    }
    return textureLoad(mask_tex, i, 0).a;
}

@fragment
fn fs_hatch(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    // the canvas point under this pixel
    let q = vec2<f32>(h.back.x * p.x + h.back.z * p.y + h.back_t.x, h.back.y * p.x + h.back.w * p.y + h.back_t.y);
    // what shows there: the composite over the surround
    let uv = (q - h.back_t.zw) / h.size.xy;
    let zoom = length(vec2<f32>(h.back.x, h.back.y));
    let lod = max(log2(max(zoom, 1e-6)), 0.0);
    let s = textureSampleLevel(canvas, canvas_sampler, uv * h.size.zw, lod);
    let inside = uv.x >= 0.0 && uv.y >= 0.0 && uv.x <= 1.0 && uv.y <= 1.0;
    let shown = select(vec4<f32>(0.0), s, inside);
    let under = shown.rgb + h.surround.rgb * (1.0 - shown.a);
    let luma = dot(under, vec3<f32>(0.299, 0.587, 0.114));
    // white on dark, black on light
    let c = 1.0 - round(clamp(luma, 0.0, 1.0));
    let uvs = p.xy / h.screen.xy;
    let stripe = pow(max(sin(600.0 * uvs.x + 200.0 * uvs.y + 3.0 * h.screen.z), 0.0), 0.3);
    let a = (1.0 - covered(q)) * (0.2 + 0.1 * c) * stripe * h.screen.w;
    return vec4<f32>(vec3<f32>(c) * a, a);
}
