// The canvas on the screen: the composite's corners carried by the view (canvas pixels to screen
// pixels), its picture sampled smooth when small and crisp when large. Premultiplied. The
// composite covers the page and what shows past it, from its corner on the canvas; its texture
// may be larger than it.

struct Display {
    // the view's linear part: a, b, c, d
    m: vec4<f32>,
    // the view's move e, f; the composite's corner on the canvas
    t: vec4<f32>,
    // the composite's width and height; how far across its texture they reach
    size: vec4<f32>,
    // the screen's width and height
    screen: vec4<f32>,
};

@group(0) @binding(0) var canvas: texture_2d<f32>;
@group(0) @binding(1) var canvas_sampler: sampler;
@group(0) @binding(2) var<uniform> d: Display;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_display(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u));
    let p = d.t.zw + uv * d.size.xy;
    let s = vec2<f32>(d.m.x * p.x + d.m.z * p.y + d.t.x, d.m.y * p.x + d.m.w * p.y + d.t.y);
    var out: Out;
    out.pos = vec4<f32>(s.x / d.screen.x * 2.0 - 1.0, 1.0 - s.y / d.screen.y * 2.0, 0.0, 1.0);
    out.uv = uv * d.size.zw;
    return out;
}

@fragment
fn fs_display(in: Out) -> @location(0) vec4<f32> {
    return textureSample(canvas, canvas_sampler, in.uv);
}
