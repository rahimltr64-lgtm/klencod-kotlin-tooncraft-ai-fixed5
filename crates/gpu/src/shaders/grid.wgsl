// The background grid round the canvas: squares fixed on the screen, `period` target pixels a
// side, each line the last `width` pixels of its square from the target's top left, in the
// line colour (as the target encodes it); elsewhere the cleared surround stays. Drawn before the
// canvas, which covers it.

struct Grid {
    // period, width, unused, unused
    lines: vec4<f32>,
    colour: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Grid;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_grid(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let period = max(g.lines.x, 1.0);
    let edge = 1.0 - g.lines.y / period;
    let f = fract(pos.xy / period);
    if (f.x <= edge && f.y <= edge) {
        discard;
    }
    return g.colour;
}
