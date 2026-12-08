// One pass of a Gaussian blur over premultiplied RGBA floats: across the rows or down the
// columns, the edge pixels repeated past the picture's edges. Each output is the sum, from zero
// and in the weights' order, of the pixels the weights cover times their weights.

struct Pass {
    width: u32,
    height: u32,
    // the weights reach this many pixels before and after
    reach: u32,
    // 1: across the rows; 0: down the columns
    across: u32,
}

@group(0) @binding(0) var<uniform> pass_: Pass;
@group(0) @binding(1) var<storage, read> weights: array<f32>;
@group(0) @binding(2) var<storage, read> src: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> dst: array<vec4<f32>>;

@compute @workgroup_size(64, 1, 1)
fn blur(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = id.x;
    let y = id.y;
    if (x >= pass_.width || y >= pass_.height) {
        return;
    }
    let taps = arrayLength(&weights);
    let last_x = i32(pass_.width) - 1;
    let last_y = i32(pass_.height) - 1;
    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    for (var k = 0u; k < taps; k = k + 1u) {
        let o = i32(k) - i32(pass_.reach);
        var sx = i32(x);
        var sy = i32(y);
        if (pass_.across == 1u) {
            sx = clamp(sx + o, 0, last_x);
        } else {
            sy = clamp(sy + o, 0, last_y);
        }
        sum = sum + src[u32(sy) * pass_.width + u32(sx)] * weights[k];
    }
    dst[y * pass_.width + x] = sum;
}
