"""The effects' icons: one for each kind of effect, in the Add Effect page's list and on the Effects
card's rows."""

import math

from shapes import U, arc_points, arrow, capsule, cut, disc, frame, head, icon, line, poly, pt, rbox, ring, turn


@icon('EffectBlur', idea='a solid dot in two soft halos, each larger and fainter')
def effect_blur(w):
    return [(disc(12, 12, 10), 0.35), (disc(12, 12, 7.4), 0.65), (disc(12, 12, 4.6), 1.0)]


@icon('EffectShadow', idea='a rounded square with a fainter copy of it behind, down and to the right')
def effect_shadow(w):
    front = rbox(3, 3, 15.5, 15.5, 2.0)
    back = cut(rbox(8.5, 8.5, 21, 21, 2.0), front, gap=1.2)
    return [(back, 0.45), (front, 1.0)]


@icon('EffectPixelate', idea='a disc built of square blocks, its edge in steps')
def effect_pixelate(w):
    n = 8
    cell = 20 / n
    blocks = []
    for j in range(n):
        for i in range(n):
            cx, cy = 2 + (i + 0.5) * cell, 2 + (j + 0.5) * cell
            if math.hypot(cx - 12, cy - 12) < 10.2:
                x0, y0 = 2 + i * cell, 2 + j * cell
                blocks.append(rbox(x0 + 0.3, y0 + 0.3, x0 + cell - 0.3, y0 + cell - 0.3, 0.25))
    return U(*blocks)


@icon('EffectChromaKey', idea='three bars of colour, the middle one taken out to an outline')
def effect_chroma_key(w):
    return U(rbox(2.5, 3, 7.5, 21, 1.0), frame(10 + w / 2, 3 + w / 2, 14 - w / 2, 21 - w / 2, w, 0.8),
             rbox(16.5, 3, 21.5, 21, 1.0))


@icon('EffectAdjustments', idea='two arrows side by side, one pointing up and one down: values turned up and down')
def effect_adjustments(w):
    return U(arrow((7.5, 20.5), (7.5, 3.5), w, 5.4, 4.2), arrow((16.5, 3.5), (16.5, 20.5), w, 5.4, 4.2))


@icon('EffectSharpness', idea='a sparkle: four sharp points round a middle, the upright ones longer')
def effect_sharpness(w):
    points = []
    for k in range(8):
        r = (10 if k % 4 == 0 else 7.2) if k % 2 == 0 else 2.2
        points.append(pt(12, 12, r, -90 + 45 * k))
    return poly(points, 0.3)


@icon('EffectHalftone', idea='dots in three rows, growing from small at the left to large at the right')
def effect_halftone(w):
    dots = []
    for i, r in enumerate((0.9, 1.5, 2.1, 2.8)):
        x = 3.5 + i * 5.6
        for y in (5, 12, 19):
            dots.append(disc(x, y, r))
    return U(*dots)


@icon('EffectTurbulence', idea='three wavy lines one above another, each wave set off from the one above')
def effect_turbulence(w):
    def wave(y, phase):
        return [(x / 4, y + 2.0 * math.sin(x / 4 * 0.85 + phase)) for x in range(10, 88)]
    return U(*(line(wave(y, p), w) for y, p in ((5.5, 0.0), (12, 1.6), (18.5, 3.2))))


@icon('EffectNoise', idea='a jagged line wandering up and down at random')
def effect_noise(w):
    ys = [13, 7, 15, 10, 18, 5, 14, 9, 16, 11]
    return line([(2.5 + i * 19 / 9, y) for i, y in enumerate(ys)], w)


@icon('EffectOrient', idea='an arrow following a curved path, turned along it')
def effect_orient(w):
    path = arc_points(4, 21, 15.5, -90, 0, 24)[::-1]
    path = [(2.5 + (21 - y), x - 1.5) for x, y in path]
    body = line(path[:-4], w)
    end, before = path[-1], path[-4]
    deg = math.degrees(math.atan2(end[1] - before[1], end[0] - before[0]))
    return U(body, head(end, deg, 5.6, 4.2), disc(path[0][0], path[0][1], w * 0.9))


@icon('EffectSpin', idea='a pinwheel: four pointed blades swept round a middle')
def effect_spin(w):
    blade = poly([(12, 12)] + arc_points(12, 12, 9.8, -90, -38, 16), 0.4)
    return cut(U(*(turn(blade, 90 * k) for k in range(4))), disc(12, 12, 1.3), gap=0.0)


@icon('EffectParallax', idea='a near square in front of a fainter far one, a two-headed arrow under them')
def effect_parallax(w):
    near = rbox(2.5, 4.5, 12.5, 14.5, 1.4)
    far = cut(rbox(10, 2.5, 21.5, 12, 1.4), near, gap=1.2)
    mid = (12, 19.5)
    arrows = U(arrow(mid, (2.5, 19.5), w, 4.0, 3.0), arrow(mid, (21.5, 19.5), w, 4.0, 3.0))
    return [(far, 0.45), (U(near, arrows), 1.0)]


@icon('EffectBones', idea='a rig: two bones joined at a round joint, bent at it')
def effect_bones(w):
    joint = (9, 9)
    return U(line([(3.5, 20.5), joint, (20.5, 6)], w), disc(*joint, 2.8), disc(3.5, 20.5, 1.9), disc(20.5, 6, 1.9))


@icon('EffectMesh', idea='a hexagon split into six triangles from its middle, a dot at every point')
def effect_mesh(w):
    corners = [pt(12, 12, 9.4, -90 + 60 * k) for k in range(6)]
    edges = [line([corners[k], corners[(k + 1) % 6]], w * 0.8) for k in range(6)]
    spokes = [line([(12, 12), c], w * 0.8) for c in corners]
    dots = [disc(x, y, w * 1.2) for x, y in corners + [(12, 12)]]
    return U(*edges, *spokes, *dots)


@icon('EffectPerspective', idea='a road running back: two sides meeting toward the top, dashes up its middle')
def effect_perspective(w):
    sides = U(line([(2.5, 21), (10.2, 3)], w), line([(21.5, 21), (13.8, 3)], w))
    middle = [capsule((12, y0), (12, y1), w * (0.6 + 0.04 * y0)) for y0, y1 in ((17, 20.5), (10.5, 13.5), (5.2, 7.2))]
    return U(sides, *middle)


@icon('EffectWarp', idea='a square outline bent into a wave: its top and bottom sides wavy')
def effect_warp(w):
    def edge(y, sign):
        return [(x / 4, y + sign * 1.8 * math.sin((x / 4 - 3) / 18 * 2 * math.pi)) for x in range(12, 85)]
    top, bottom = edge(4.5, 1), edge(19.5, 1)
    outline = top + bottom[::-1]
    return line(outline + [outline[0]], w)


@icon('EffectStroke', idea='a solid disc with a ring round it, a gap between')
def effect_stroke(w):
    return U(disc(12, 12, 5.2), ring(12, 12, 9.4 - w / 2, w))
