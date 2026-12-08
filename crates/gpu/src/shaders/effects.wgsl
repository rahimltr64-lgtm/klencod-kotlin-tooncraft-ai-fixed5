// Effects run over a symbol frame's composite, each a pass from one texture into another, doing
// the processor's sums on the same bytes (premultiplied throughout): the colour adjustments pixel
// by pixel, and the pixelate over the box round what is painted, which two passes find first (each
// row's painted span, then the box of the spans) and keep in a texture the pixelate reads.

struct Fx {
    // adjustments: hue, saturation, brightness, contrast; pixelate: the cell's side, the pivot
    a: vec4<f32>,
    // the picture's width and height in the textures (from their top left corners)
    size: vec4<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var bounds: texture_2d<f32>;
@group(0) @binding(2) var<uniform> fx: Fx;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

// a whole number below 65536 as two bytes (the low one first), and back
fn two_bytes(v: i32) -> vec2<f32> {
    return vec2<f32>(f32(v & 255), f32((v >> 8u) & 255)) / 255.0;
}

fn from_bytes(v: vec2<f32>) -> i32 {
    return i32(round(v.x * 255.0)) + i32(round(v.y * 255.0)) * 256;
}

// each row's painted span: its first painted pixel and one past its last (none: the first past
// the last)
@fragment
fn fs_rows(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let y = i32(p.y);
    let w = i32(fx.size.x);
    var first = w;
    var past = 0;
    for (var x = 0; x < w; x++) {
        if (textureLoad(src, vec2<i32>(x, y), 0).a > 0.0) {
            first = min(first, x);
            past = x + 1;
        }
    }
    return vec4<f32>(two_bytes(first), two_bytes(past));
}

// the box round every row's span (`src` the rows' spans): its top left corner in the first pixel,
// one past its bottom right in the second (nothing painted: the first past the second)
@fragment
fn fs_box(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let h = i32(fx.size.y);
    var lo = vec2<i32>(65535, 65535);
    var hi = vec2<i32>(0, 0);
    for (var y = 0; y < h; y++) {
        let row = textureLoad(src, vec2<i32>(0, y), 0);
        let first = from_bytes(row.xy);
        let past = from_bytes(row.zw);
        if (past > first) {
            lo = min(lo, vec2<i32>(first, y));
            hi = max(hi, vec2<i32>(past, y + 1));
        }
    }
    if (i32(p.x) == 0) {
        return vec4<f32>(two_bytes(lo.x), two_bytes(lo.y));
    }
    return vec4<f32>(two_bytes(hi.x), two_bytes(hi.y));
}

// the whole part of n / c, exactly (c a whole number): the quotient set right where the division
// rounded it past a whole number
fn whole_cells(n: f32, c: f32) -> f32 {
    var k = floor(n / c);
    if ((k + 1.0) * c <= n) {
        k += 1.0;
    }
    if (k * c > n) {
        k -= 1.0;
    }
    return k;
}

// pixelate: within the box round what is painted, each pixel shows the pixel at its cell's corner
// (cells a.x a side, laid from the box's corner moved back by the pivot's share of what the cells
// overhang the box by; a corner past the box shows the box's edge)
@fragment
fn fs_pixelate(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let q = vec2<i32>(p.xy);
    let lo_bytes = textureLoad(bounds, vec2<i32>(0, 0), 0);
    let hi_bytes = textureLoad(bounds, vec2<i32>(1, 0), 0);
    let lo = vec2<i32>(from_bytes(lo_bytes.xy), from_bytes(lo_bytes.zw));
    let hi = vec2<i32>(from_bytes(hi_bytes.xy), from_bytes(hi_bytes.zw));
    if (q.x < lo.x || q.y < lo.y || q.x >= hi.x || q.y >= hi.y) {
        return textureLoad(src, q, 0);
    }
    let size = hi - lo;
    let cell = max(i32(fx.a.x), 1);
    let c = f32(cell);
    let over = vec2<f32>(vec2<i32>(cell, cell) - size % vec2<i32>(cell, cell)) * fx.a.yz;
    let n = vec2<f32>(q - lo) + vec2<f32>(0.5, 0.5) + over;
    let corner = vec2<f32>(whole_cells(n.x, c), whole_cells(n.y, c)) * c;
    let shown = clamp(vec2<i32>(corner), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
    return textureLoad(src, lo + shown, 0);
}

// hue (0..1), saturation and brightness of a colour, and back
fn to_hsb(c: vec3<f32>) -> vec3<f32> {
    let e = 1.0e-10;
    var p = vec4<f32>(c.g, c.b, 0.0, -1.0 / 3.0);
    if (c.g < c.b) {
        p = vec4<f32>(c.b, c.g, -1.0, 2.0 / 3.0);
    }
    var q = vec4<f32>(c.r, p.y, p.z, p.x);
    if (c.r < p.x) {
        q = vec4<f32>(p.x, p.y, p.w, c.r);
    }
    let d = q.x - min(q.w, q.y);
    return vec3<f32>(abs(q.z + (q.w - q.y) / (6.0 * d + e)), d / (q.x + e), q.x);
}

fn hsb_part(hsb: vec3<f32>, k: f32) -> f32 {
    // (6 h + k is under 12: its remainder by 6)
    var t = 6.0 * hsb.x + k;
    if (t >= 6.0) {
        t -= 6.0;
    }
    let x = abs(t - 3.0) - 1.0;
    return hsb.z * (1.0 + (clamp(x, 0.0, 1.0) - 1.0) * hsb.y);
}

fn from_hsb(hsb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(hsb_part(hsb, 0.0), hsb_part(hsb, 4.0), hsb_part(hsb, 2.0));
}

// adjustments: the hue turned by a.x (turns), then the saturation (about the luma), brightness
// and contrast (about the middle) changed by a.y, a.z and a.w, on the colour without its alpha
fn adjusted(v: vec4<f32>) -> vec4<f32> {
    let a = v.a;
    var c = v.rgb / max(a, 1.0 / 8388608.0);
    if (fx.a.x != 0.0) {
        let hsb = to_hsb(c);
        c = from_hsb(vec3<f32>(fract(hsb.x + fx.a.x), hsb.y, hsb.z));
    }
    let l = dot(c, vec3<f32>(0.2125, 0.7154, 0.0721));
    c = vec3<f32>(l) + (c - vec3<f32>(l)) * (1.0 + fx.a.y);
    c = clamp(c + vec3<f32>(fx.a.z), vec3<f32>(0.0), vec3<f32>(1.0));
    if (fx.a.w != 0.0) {
        c = (c - vec3<f32>(0.5)) * (1.0 + fx.a.w) + vec3<f32>(0.5);
    }
    return vec4<f32>(c * a, a);
}

// premultiplied, no colour above its alpha; to bytes with halves up, as the processor rounds
fn to_bytes(v: vec4<f32>) -> vec4<f32> {
    let a = clamp(v.a, 0.0, 1.0);
    let rgb = clamp(v.rgb, vec3<f32>(0.0), vec3<f32>(a));
    return floor(vec4<f32>(rgb, a) * 255.0 + vec4<f32>(0.5)) / 255.0;
}

@fragment
fn fs_adjust(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return to_bytes(adjusted(textureLoad(src, vec2<i32>(p.xy), 0)));
}

// A perspective or a warp: the picture drawn through triangles laid over the box round what is
// painted. Each corner comes with where it shows, in fractions of that box, and its triangle's
// map from where a pixel shows to where it is taken from (fractions of the box too).

struct BendCorner {
    @location(0) to: vec2<f32>,
    @location(1) across: vec3<f32>,
    @location(2) down: vec3<f32>,
}

struct Bent {
    @builtin(position) at: vec4<f32>,
    @location(0) @interpolate(flat) across: vec3<f32>,
    @location(1) @interpolate(flat) down: vec3<f32>,
}

// the box round what is painted: its top left corner, and one past its bottom right
fn painted_box() -> vec4<f32> {
    let lo = textureLoad(bounds, vec2<i32>(0, 0), 0);
    let hi = textureLoad(bounds, vec2<i32>(1, 0), 0);
    return vec4<f32>(vec4<i32>(from_bytes(lo.xy), from_bytes(lo.zw), from_bytes(hi.xy), from_bytes(hi.zw)));
}

@vertex
fn vs_bend(c: BendCorner) -> Bent {
    let painted = painted_box();
    var o: Bent;
    o.across = c.across;
    o.down = c.down;
    // nothing painted: nothing shows (every corner in one place)
    let size = max(painted.zw - painted.xy, vec2<f32>(0.0));
    let p = painted.xy + c.to * size;
    o.at = vec4<f32>(p.x / fx.size.x * 2.0 - 1.0, 1.0 - p.y / fx.size.y * 2.0, 0.0, 1.0);
    return o;
}

// a pixel of a bend's triangle: the picture where the triangle's map takes the pixel's middle,
// mixed from the four pixels round there (past the box's edges, its edge pixels), as the
// processor mixes it; laid over what the triangles behind it drew
@fragment
fn fs_bend(i: Bent) -> @location(0) vec4<f32> {
    let painted = painted_box();
    let size = painted.zw - painted.xy;
    let shows = vec3<f32>((i.at.xy - painted.xy) / size, 1.0);
    let taken = vec2<f32>(dot(i.across, shows), dot(i.down, shows)) * size - vec2<f32>(0.5);
    let whole = floor(taken);
    let t = taken - whole;
    let lo = vec2<i32>(painted.xy);
    let hi = vec2<i32>(painted.zw) - vec2<i32>(1, 1);
    let q0 = clamp(lo + vec2<i32>(whole), lo, hi);
    let q1 = clamp(lo + vec2<i32>(whole) + vec2<i32>(1, 1), lo, hi);
    let a = textureLoad(src, q0, 0);
    let b = textureLoad(src, vec2<i32>(q1.x, q0.y), 0);
    let c = textureLoad(src, vec2<i32>(q0.x, q1.y), 0);
    let d = textureLoad(src, q1, 0);
    let top = a + (b - a) * t.x;
    let bottom = c + (d - c) * t.x;
    let v = top + (bottom - top) * t.y;
    if (v.a <= 0.0) {
        discard;
    }
    return to_bytes(v);
}

// A group's picture worked on at full size (drawn that large in bytes): its sums are kept as
// they are from pass to pass, as the processor keeps them, and rounded to bytes once at the end.

// made a little smaller (a.x input pixels to one across, a.y down, of an input size.xy big): each
// pixel the sum of the input pixels it covers (the end ones in part), shared by how many
@fragment
fn fs_shrink(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let q = floor(p.xy);
    let k = fx.a.xy;
    let last = vec2<i32>(fx.size.xy) - vec2<i32>(1, 1);
    let lo = q * k;
    let hi = (q + vec2<f32>(1.0, 1.0)) * k;
    var sum = vec4<f32>(0.0);
    var y = floor(lo.y);
    for (var j = 0; j < 4 && y < hi.y; j++) {
        var row = vec4<f32>(0.0);
        var x = floor(lo.x);
        for (var i = 0; i < 4 && x < hi.x; i++) {
            let at = min(vec2<i32>(i32(x), i32(y)), last);
            row += textureLoad(src, at, 0) * max(min(hi.x, x + 1.0) - max(lo.x, x), 0.0);
            x += 1.0;
        }
        sum += (row / k.x) * max(min(hi.y, y + 1.0) - max(lo.y, y), 0.0);
        y += 1.0;
    }
    return sum / k.y;
}

// the adjustments, left as they come out
@fragment
fn fs_adjust_work(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return adjusted(textureLoad(src, vec2<i32>(p.xy), 0));
}

// pixelate over the whole picture: each pixel shows the pixel its column and its row show, as
// the processor works them out (`bounds` holds them: the columns' in its first row, the rows' in
// its second, each a whole number in two bytes)
@fragment
fn fs_pixelate_map(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let q = vec2<i32>(p.xy);
    let x = from_bytes(textureLoad(bounds, vec2<i32>(q.x, 0), 0).xy);
    let y = from_bytes(textureLoad(bounds, vec2<i32>(q.y, 1), 0).xy);
    return textureLoad(src, vec2<i32>(x, y), 0);
}

// brought back to the layer's pixels, across and then down: each the average of the a.x working
// pixels it covers along the axis (clear past the picture's a.y of them)
fn averaged(q: vec2<i32>, along: vec2<i32>) -> vec4<f32> {
    let s = fx.a.x;
    let n = dot(q, along);
    let lo = f32(n) * s;
    let hi = f32(n + 1) * s;
    let end = min(hi, fx.a.y);
    let fixed = q - along * n;
    var at = max(floor(lo), 0.0);
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 8192 && at < end; i++) {
        sum += textureLoad(src, fixed + along * i32(at), 0) * max(min(hi, at + 1.0) - max(lo, at), 0.0);
        at += 1.0;
    }
    return sum / s;
}

@fragment
fn fs_average_x(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return averaged(vec2<i32>(p.xy), vec2<i32>(1, 0));
}

// (drawn into the frame's own picture from size.zw of it on)
@fragment
fn fs_average_y(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return to_bytes(averaged(vec2<i32>(p.xy) - vec2<i32>(fx.size.zw), vec2<i32>(0, 1)));
}
