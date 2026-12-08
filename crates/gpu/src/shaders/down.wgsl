// The next smaller copy of the canvas: each pixel the average of the two by two below it.

@group(0) @binding(0) var src: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_down(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(src, 0)) - vec2<i32>(1, 1);
    let q = vec2<i32>(p.xy) * 2;
    let a = textureLoad(src, min(q, last), 0);
    let b = textureLoad(src, min(q + vec2<i32>(1, 0), last), 0);
    let c = textureLoad(src, min(q + vec2<i32>(0, 1), last), 0);
    let d = textureLoad(src, min(q + vec2<i32>(1, 1), last), 0);
    return (a + b + c + d) * 0.25;
}
