// The export's smoothing: each pass's drawing (bytes, premultiplied) added to the running sums
// (whole numbers a channel), then the sums' nearest whole share of the passes taken, as the
// processor averages its drawings.

struct SmoothParams {
    // where the pass's texture starts in the frame's pixels (it covers only where its pictures
    // reach), whether this is the first pass, and how many passes there are
    offset: vec2<i32>,
    first: u32,
    count: u32,
};

@group(0) @binding(0) var pass_tex: texture_2d<f32>;
@group(0) @binding(1) var sums_tex: texture_2d<u32>;
@group(0) @binding(2) var<uniform> params: SmoothParams;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

// The pass's bytes at frame pixel `at`: clear past its texture.
fn pass_bytes(at: vec2<i32>) -> vec4<u32> {
    let t = at - params.offset;
    let size = vec2<i32>(textureDimensions(pass_tex));
    if (t.x < 0 || t.y < 0 || t.x >= size.x || t.y >= size.y) {
        return vec4<u32>(0u);
    }
    let c = clamp(textureLoad(pass_tex, t, 0), vec4<f32>(0.0), vec4<f32>(1.0));
    return vec4<u32>(round(c * 255.0));
}

@fragment
fn fs_add(@builtin(position) p: vec4<f32>) -> @location(0) vec4<u32> {
    let at = vec2<i32>(floor(p.xy));
    let c = pass_bytes(at);
    if (params.first == 1u) {
        return c;
    }
    return textureLoad(sums_tex, at, 0) + c;
}

@fragment
fn fs_mean(@builtin(position) p: vec4<f32>) -> @location(0) vec4<u32> {
    let at = vec2<i32>(floor(p.xy));
    let n = max(params.count, 1u);
    let s = textureLoad(sums_tex, at, 0);
    return min((s + vec4<u32>(n / 2u)) / vec4<u32>(n), vec4<u32>(255u));
}
