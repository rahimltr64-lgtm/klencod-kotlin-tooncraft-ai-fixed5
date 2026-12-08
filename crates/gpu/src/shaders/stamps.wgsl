// A batch of brush stamps laid on a stroke's coverage mask, tile by tile: one invocation a pixel,
// taking the stamps that reach its tile in their order, each adding its flow toward its cap as the
// processor's stamps do (the same steps in the same order, so the mask comes out within a level of
// the processor's). Each stamp's coverage is its shape (the exact round, its drawn cell, the
// shape's picture filtered or read hard), flipped and inverted as the brush says, faded across its
// turn, its grain bitten in by the grain's blend mode, its edge bled.

struct Look {
    // bit 0 inverted, 1 flipped across, 2 flipped down, 3 anti-aliased, 4 grain inverted
    flags: u32,
    // the grain picture's side, its side on the canvas (its tile times its scale) and its tile
    grain_side: u32,
    grain_tile: f32,
    grain_source: f32,
    brightness: f32,
    contrast: f32,
    // how the grain bites (see `grain_blend`)
    grain_mode: u32,
    // the shape picture's side
    picture_side: u32,
    tiles: u32,
    _a: u32,
    _b: u32,
    _c: u32,
}

// a stamp's 24 words (see the engine's `paint::STAMP_WORDS`)
struct Stamp {
    x: f32,
    y: f32,
    radius: f32,
    aspect: f32,
    cos_: f32,
    sin_: f32,
    flow: f32,
    cap: f32,
    gradation: f32,
    bleed_lo: f32,
    bleed_hi: f32,
    grain_depth: f32,
    grain_movement: f32,
    round_edge: f32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    // 0 the exact round, 1 its drawn cell, 2 the shape's picture filtered, 3 read hard
    kind: u32,
    cell_at: u32,
    cell_n: u32,
    hard_n: u32,
    small: f32,
    grain_on: u32,
}

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var<storage, read> stamps: array<Stamp>;
// per tile: its top left pixel
@group(0) @binding(2) var<storage, read> origins: array<vec2<i32>>;
// per tile: where its stamps start in `order` and how many
@group(0) @binding(3) var<storage, read> lists: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> order: array<u32>;
@group(0) @binding(5) var<storage, read_write> masks: array<f32>;
// bytes, four to a word: the shape's picture, the grain's, the cells' bordered squares
@group(0) @binding(6) var<storage, read> picture: array<u32>;
@group(0) @binding(7) var<storage, read> grain: array<u32>;
@group(0) @binding(8) var<storage, read> cells: array<u32>;

const TILE: u32 = 64u;

fn byte_of(word: u32, i: u32) -> f32 {
    return f32((word >> ((i & 3u) * 8u)) & 255u) / 255.0;
}

fn picture_at(i: u32) -> f32 {
    return byte_of(picture[i >> 2u], i);
}

fn grain_at_byte(i: u32) -> f32 {
    return byte_of(grain[i >> 2u], i);
}

fn cell_at(i: u32) -> f32 {
    return byte_of(cells[i >> 2u], i);
}

// a round stamp's coverage `dist` from its middle, its edge at `radius` (no fall-off)
fn dab_coverage(dist: f32, radius: f32) -> f32 {
    var r = radius;
    var scale = 1.0;
    if (radius < 0.5) {
        r = 0.5;
        let d = max(radius * 2.0, 0.0);
        scale = d * d;
    }
    let edge = clamp(r - dist + 0.5, 0.0, 1.0);
    return edge * scale;
}

// a stamp's drawn cell (`n` pixels a clear one round them) at (`u`, `v`), between its pixels
fn cell_sample(s: Stamp, u: f32, v: f32) -> f32 {
    let n = f32(s.cell_n);
    let side = i32(s.cell_n) + 2;
    let x = u * n + 0.5;
    let y = v * n + 0.5;
    let x0 = floor(x);
    let y0 = floor(y);
    let fx = x - x0;
    let fy = y - y0;
    let i = i32(x0);
    let j = i32(y0);
    var p = array<f32, 4>(0.0, 0.0, 0.0, 0.0);
    for (var k = 0; k < 4; k = k + 1) {
        let ii = i + (k & 1);
        let jj = j + (k >> 1u);
        if (ii >= 0 && jj >= 0 && ii < side && jj < side) {
            p[k] = cell_at(s.cell_at + u32(jj * side + ii));
        }
    }
    let top = p[0] + (p[1] - p[0]) * fx;
    let bottom = p[2] + (p[3] - p[2]) * fx;
    return top + (bottom - top) * fy;
}

// the shape's picture at (`u`, `v`), filtered, clear outside it
fn picture_sample(u: f32, v: f32) -> f32 {
    let n = max(look.picture_side, 1u);
    if (u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0) {
        return 0.0;
    }
    if (n == 1u) {
        return picture_at(0u);
    }
    let x = u * f32(n) - 0.5;
    let y = v * f32(n) - 0.5;
    let x0 = floor(x);
    let y0 = floor(y);
    let fx = x - x0;
    let fy = y - y0;
    let last = i32(n) - 1;
    let i0 = clamp(i32(x0), 0, last);
    let i1 = clamp(i32(x0) + 1, 0, last);
    let j0 = clamp(i32(y0), 0, last);
    let j1 = clamp(i32(y0) + 1, 0, last);
    let a = picture_at(u32(j0) * n + u32(i0));
    let b = picture_at(u32(j0) * n + u32(i1));
    let c = picture_at(u32(j1) * n + u32(i0));
    let d = picture_at(u32(j1) * n + u32(i1));
    let top = a + (b - a) * fx;
    let bottom = c + (d - c) * fx;
    return top + (bottom - top) * fy;
}

// the shape's picture read hard for a stamp drawn `n` whole pixels across
fn hard_sample(n: u32, u: f32, v: f32) -> f32 {
    if (!(u >= 0.0 && u < 1.0) || !(v >= 0.0 && v < 1.0)) {
        return 0.0;
    }
    let side = max(look.picture_side, 1u);
    let nf = f32(n);
    let pu = min(u32(u * nf), n - 1u);
    let pv = min(u32(v * nf), n - 1u);
    let iu = min(u32((f32(pu) + 0.5) * f32(side) / nf), side - 1u);
    let iv = min(u32((f32(pv) + 0.5) * f32(side) / nf), side - 1u);
    return picture_at(iv * side + iu);
}

// the grain at (`u`, `v`) across its picture, filtered, repeating
fn grain_sample(u: f32, v: f32) -> f32 {
    let n = max(look.grain_side, 1u);
    if (n == 1u) {
        return grain_at_byte(0u);
    }
    let x = u * f32(n) - 0.5;
    let y = v * f32(n) - 0.5;
    let x0 = floor(x);
    let y0 = floor(y);
    let fx = x - x0;
    let fy = y - y0;
    let ni = i32(n);
    let i0 = ((i32(x0) % ni) + ni) % ni;
    let j0 = ((i32(y0) % ni) + ni) % ni;
    let i1 = select(i0 + 1, 0, i0 + 1 == ni);
    let j1 = select(j0 + 1, 0, j0 + 1 == ni);
    let a = grain_at_byte(u32(j0 * ni + i0));
    let b = grain_at_byte(u32(j0 * ni + i1));
    let c = grain_at_byte(u32(j1 * ni + i0));
    let d = grain_at_byte(u32(j1 * ni + i1));
    let top = a + (b - a) * fx;
    let bottom = c + (d - c) * fx;
    return top + (bottom - top) * fy;
}

// the grain's value at (`x`, `y`) (pixels of its own size): inverted, brightened, its contrast
fn grain_value(x: f32, y: f32) -> f32 {
    var g = grain_sample(x / look.grain_tile, y / look.grain_tile);
    if ((look.flags & 16u) != 0u) {
        g = 1.0 - g;
    }
    g = clamp(g + look.brightness, 0.0, 1.0);
    let k = 259.0 / 255.0;
    let c = clamp(look.contrast, -1.0, 1.0);
    return clamp((g - 0.5) * k * (1.0 + c) / (k - c) + 0.5, 0.0, 1.0);
}

fn over(v: f32, under: f32) -> f32 {
    if (under > 1e-6) {
        return v / under;
    }
    return 1.0;
}

// coverage `a` with the grain `g` bitten in `depth` deep by the grain's blend mode
fn grain_blend(a0: f32, g0: f32, depth: f32) -> f32 {
    let a = clamp(a0, 0.0, 1.0);
    let g = clamp(g0, 0.0, 1.0);
    let d = clamp(depth, 0.0, 1.0);
    var v = a;
    switch look.grain_mode {
        case 1u: { v = a * (1.0 - d + d * g); }
        case 2u: { v = a - d * g; }
        case 3u: { v = a + (min(a, g) - a) * d; }
        case 4u: { v = a + (g - 0.5) * d * (1.0 - abs(2.0 * a - 1.0)); }
        case 5u: { v = over(a, 1.0 - d * g); }
        case 6u: { v = 1.0 - over(1.0 - a, 1.0 - (1.0 - g) * d); }
        case 7u: { v = a + (g - 1.0) * d; }
        case 8u: { v = 3.0 * a - 2.0 * (1.0 - d * g); }
        case 9u: { v = max(10.0 * a * d * g, 10.0 * a * d - g); }
        case 10u: { v = 12.5 * a * d - g; }
        default: { v = a; }
    }
    return clamp(v, 0.0, 1.0);
}

// stamp `s`'s coverage at (`dx`, `dy`) from its middle, before its grain
fn coverage(s: Stamp, dx: f32, dy: f32) -> f32 {
    let r = max(s.radius, 1e-4);
    let aspect = clamp(s.aspect, 1e-3, 1.0);
    var u = (dx * s.cos_ + dy * s.sin_) / r;
    var v = (-dx * s.sin_ + dy * s.cos_) / (r * aspect);
    if ((look.flags & 2u) != 0u) {
        u = -u;
    }
    if ((look.flags & 4u) != 0u) {
        v = -v;
    }
    let inside = abs(u) <= 1.0 && abs(v) <= 1.0;
    var c = 0.0;
    switch s.kind {
        case 1u: { c = cell_sample(s, (u + 1.0) / 2.0, (v + 1.0) / 2.0) * s.small; }
        case 2u: { c = picture_sample((u + 1.0) / 2.0, (v + 1.0) / 2.0) * s.small; }
        case 3u: { c = hard_sample(s.hard_n, (u + 1.0) / 2.0, (v + 1.0) / 2.0) * s.small; }
        default: {
            if (aspect < 1.0) {
                c = dab_coverage(sqrt(u * u + v * v) * r * aspect, s.round_edge * aspect);
            } else {
                c = dab_coverage(sqrt(dx * dx + dy * dy), s.round_edge);
            }
        }
    }
    if ((look.flags & 1u) != 0u) {
        c = select(0.0, 1.0 - c, inside);
    }
    if ((look.flags & 8u) != 0u) {
        return c;
    }
    return select(0.0, 1.0, c >= 0.5);
}

@compute @workgroup_size(64, 1, 1)
fn lay(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    let tile = group.x;
    if (tile >= look.tiles) {
        return;
    }
    let row = group.y;
    let col = local.x;
    let origin = origins[tile];
    let x = origin.x + i32(col);
    let y = origin.y + i32(row);
    let px = f32(x) + 0.5;
    let py = f32(y) + 0.5;
    let at = tile * TILE * TILE + row * TILE + col;
    var m = masks[at];
    let list = lists[tile];
    for (var k = 0u; k < list.y; k = k + 1u) {
        let s = stamps[order[list.x + k]];
        if (x < s.x0 || x >= s.x1 || y < s.y0 || y >= s.y1) {
            continue;
        }
        // at the cap already: nothing this stamp adds changes it
        if (m >= s.cap) {
            continue;
        }
        let dx = px - s.x;
        let dy = py - s.y;
        var c = coverage(s, dx, dy);
        if (c <= 0.0) {
            continue;
        }
        // faded across its turn
        if (s.gradation > 0.0) {
            let across = clamp(((dx * s.cos_ + dy * s.sin_) / max(s.radius, 1e-4) + 1.0) / 2.0, 0.0, 1.0);
            c = c * (1.0 - s.gradation * across * across * (3.0 - 2.0 * across));
        }
        // its grain bitten in, where the grain moves with the canvas as far as the stamp says
        if (s.grain_on != 0u) {
            let r = max(s.radius, 1e-4);
            let gu = ((dx * s.cos_ + dy * s.sin_) / r + 1.0) / 2.0;
            let gv = ((-dx * s.sin_ + dy * s.cos_) / r + 1.0) / 2.0;
            let mv = clamp(s.grain_movement, 0.0, 1.0);
            let gx = (1.0 - mv) * gu * look.grain_source + mv * px;
            let gy = (1.0 - mv) * gv * look.grain_source + mv * py;
            c = grain_blend(c, grain_value(gx, gy), s.grain_depth);
        }
        // its edge bled
        if (!(s.bleed_lo <= 0.0 && s.bleed_hi >= 1.0)) {
            c = clamp((c - s.bleed_lo) / max(s.bleed_hi - s.bleed_lo, 1e-6), 0.0, 1.0);
        }
        let add = min(c * s.flow, 1.0);
        let now = min(add + m * (1.0 - add), max(m, s.cap));
        if (add <= 0.0 || now <= m) {
            continue;
        }
        m = now;
    }
    masks[at] = m;
}
