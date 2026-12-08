"""The bars' icons: the tools, the right bar, the top bar and the editor menu."""

import math

from shapely.affinity import scale
from shapely.geometry import LineString, Polygon

from shapes import (U, arc_points, arrow, blob_points, capsule, cut, dashes, diagonal, disc, frame, head, icon,
                    knock, line, loop, mirror_x, poly, pt, rbox, ring, taper, tri, turn)


@icon('Burger', idea='three rounded bars, the middle one shorter')
def burger(w):
    return U(capsule((3, 5), (21, 5), w), capsule((3, 12), (15, 12), w), capsule((3, 19), (21, 19), w))


@icon('Pointer', idea='a cross of four arrows pointing out from the middle: moving a layer')
def pointer(w):
    stem = 0.75 * w
    out = []
    for deg in (0, 90, 180, 270):
        tip = pt(12, 12, 10, deg)
        out.append(capsule((12, 12), pt(12, 12, 6.5, deg), stem))
        out.append(head(tip, deg, 4.6, 3.4, 0.5))
    return U(*out)


@icon('Selection', idea='marching ants round a pebble: a dashed, gently uneven loop')
def selection(w):
    return dashes(blob_points(), True, 2.6, 1.9, w)


@icon('Brush', idea='a flat brush on the diagonal: a square-cut block of bristles, a crimped ferrule and a tapering handle')
def brush(w):
    bristles = poly([(0, -3.6), (6.8, -4.0), (6.8, 4.0), (0, 3.6)], 0.35)
    ferrule = cut(poly([(7.8, -4.0), (12.4, -2.8), (12.4, 2.8), (7.8, 4.0)], 0.4),
                  capsule((10.1, -5), (10.1, 5), 0.01), gap=0.45)
    handle = taper((13.6, 0), (26.6, 0), 1.9, 0.9)
    return diagonal(U(bristles, ferrule, handle), (1.4, 22.4))


@icon('Eraser', idea='an eraser standing on its worn end, leaning right, its top in a sleeve, a rubbed-out line beside it')
def eraser(w):
    rubber = poly([(7.0, 11.4), (17.0, 11.4), (17.0, 15.4), (15.0, 18.4), (9.0, 18.4), (7.0, 15.4)], 1.2)
    sleeve = rbox(7.0, 3.0, 17.0, 10.0, 1.0)
    body = turn(U(rubber, sleeve), 24, (12, 18.4))
    trail = dashes([(2.5, 21.5), (12.5, 21.5)], False, 2.2, 1.6, 1.8)
    return U(body, trail)


@icon('Smudge', idea='a smear: a round blob of paint drawn out into three tapering streaks')
def smudge(w):
    c = (15.5, 8.5)
    out = [disc(c[0], c[1], 5.2)]
    for off, length, r0 in ((-3.4, 10.5, 1.5), (0.0, 14.0, 2.0), (3.4, 11.5, 1.5)):
        a = pt(c[0], c[1], off, 45)
        b = pt(a[0], a[1], length, 135)
        out.append(taper(a, b, r0, 0.55))
    return U(*out)


@icon('Fill', idea='a rounded box half full of paint, its surface a wave')
def fill(w):
    box_ = frame(4, 4, 20, 20, 2.0, 2.4)
    surface = [(x, 12.5 + 1.3 * math.sin((x - 4) / 16 * 2 * math.pi)) for x in [4 + i * 0.5 for i in range(33)]]
    paint = Polygon(surface + [(20, 21), (4, 21)]).intersection(rbox(4, 4, 20, 20, 2.4))
    return U(box_, paint)


@icon('Pipette', idea='a solid dropper on the diagonal, its bulb up to the right, a drop falling from its tip')
def pipette(w):
    tube = taper((3.0, 0), (11.5, 0), 0.55, 1.6)
    collar = rbox(12.4, -2.8, 14.6, 2.8, 0.6)
    bulb = U(rbox(15.4, -2.2, 19.5, 2.2, 0.5), disc(19.8, 0, 2.6))
    drop = turn(U(disc(0, 0, 1.6), tri((-1.55, -0.45), (1.55, -0.45), (0, -3.3), 0.2)), 45, (0, 0))
    shape = diagonal(U(tube, collar, bulb), (3.0, 21.0))
    from shapely.affinity import translate
    return U(shape, translate(drop, 3.4, 21.0 + 0.2))


@icon('Text', idea='a plain capital T with a text cursor beside it')
def text(w):
    t = U(rbox(2.5, 3.5, 15.5, 6.3, 0.6), rbox(7.6, 3.5, 10.4, 20.5, 0.6))
    cursor = U(capsule((19.5, 4.5), (19.5, 19.5), 1.6), capsule((17.6, 4.2), (21.4, 4.2), 1.4),
               capsule((17.6, 19.8), (21.4, 19.8), 1.4))
    return U(t, cursor)


@icon('Path', idea='an arch between two square points, a handle drawn up from the left one to a round knob')
def path(w):
    arch = line(arc_points(12, 20.5, 8.5, 180, 360, 40), 2.0)
    ends = U(rbox(0.6, 17.6, 6.4, 23.4, 0.6), rbox(17.6, 17.6, 23.4, 23.4, 0.6))
    handle = U(capsule((3.5, 20.5), (3.5, 6.0), 1.3), disc(3.5, 4.2, 2.3))
    return knock(U(arch, handle), ends, gap=0.7)


@icon('Layers', idea='three sheets fanned up to the right, the front one solid, the ones behind fainter')
def layers(w):
    def sheet(dx, dy):
        return rbox(2 + dx, 9 + dy, 15 + dx, 22 + dy, 1.6)
    front, middle, back = sheet(0, 0), sheet(3.5, -3.5), sheet(7, -7)
    gap = 1.1
    return [(back.difference(middle.buffer(gap)), 0.45), (middle.difference(front.buffer(gap)), 0.7), (front, 1.0)]


@icon('Properties', idea='a dial: a ring with its pointer turned up to the right and ticks round its top')
def properties(w):
    c = (12, 13.5)
    out = [ring(c[0], c[1], 6.2, w), capsule(c, pt(c[0], c[1], 3.6, -55), w), disc(c[0], c[1], w * 0.9)]
    for deg in (-210, -165, -120, -75, -30):
        out.append(capsule(pt(c[0], c[1], 9.3, deg), pt(c[0], c[1], 10.6, deg), w))
    return U(*out)


@icon('Trash', idea='a bin with its lid tipped up off it to the right')
def trash(w):
    body = loop([(5, 9.5), (19, 9.5), (17.6, 21.5), (6.4, 21.5)], w)
    stripe = capsule((12, 13), (12, 18.2), w)
    lid = turn(U(capsule((4.6, 6.2), (19.4, 6.2), w), line([(9.6, 6.2), (9.6, 3.6), (14.4, 3.6), (14.4, 6.2)], w)),
               14, (19.4, 6.2))
    return U(body, stripe, lid)


def u_turn_arrow(mirror):
    """Josh's arrow, as he drew it on a 216-unit grid, put on the 24 grid: a line 20 thick with round
    ends runs right along the bottom, turns up round a half circle and runs back left to a
    triangular head pointing back, its corners rounded as if stroked 20 wide."""
    k = 24 / 216
    cx, cy, r = 139.0, 124.5, 50.5
    turn_ = [(cx + r * math.cos(a), cy + r * math.sin(a)) for a in (math.radians(90 - 180 * i / 64) for i in range(65))]
    stroke = LineString([(42.0, 175.0), *turn_, (82.0, 74.0)]).buffer(10.0, quad_segs=16)
    tip = Polygon([(28.0, 74.0), (80.0, 43.0), (80.0, 105.0)]).buffer(10.0, quad_segs=16)
    shape = scale(U(stroke, tip), k, k, origin=(0, 0))
    return mirror_x(shape) if mirror else shape


@icon('Undo', idea='Josh\'s U-turn arrow: a line along the bottom turning up round a half circle and back to a head pointing back')
def undo(w):
    return u_turn_arrow(False)


@icon('Redo', idea='the Undo arrow mirrored, its head pointing forward')
def redo(w):
    return u_turn_arrow(True)


@icon('Fullscreen', idea='the four corners of a frame')
def fullscreen(w):
    a, b, k = 3.5, 20.5, 6.0
    return U(line([(a, a + k), (a, a), (a + k, a)], w), line([(b - k, a), (b, a), (b, a + k)], w),
             line([(b, b - k), (b, b), (b - k, b)], w), line([(a + k, b), (a, b), (a, b - k)], w))


@icon('Help', idea='a question mark in a ring')
def help_(w):
    hook = arc_points(12, 9.6, 3.3, 190, 395, 24)
    mark = line(hook + [(12, 13.6), (12, 15.0)], w)
    return U(ring(12, 12, 9.2, w), mark, disc(12, 17.9, w * 0.75))


@icon('Guides', idea='a frame crossed by two dashed guides, one across and one down')
def guides(w):
    return U(frame(3, 3, 21, 21, w, 1.4),
             dashes([(3, 9.5), (21, 9.5)], False, 2.0, 1.6, w * 0.8, cap='flat'),
             dashes([(14.5, 3), (14.5, 21)], False, 2.0, 1.6, w * 0.8, cap='flat'))


@icon('Ruler', idea='a set square: a right triangle with a triangular window and marks cut in along its foot')
def ruler(w):
    tri_ = poly([(2.5, 2.5), (21.5, 21.5), (2.5, 21.5)], 0.8)
    window = Polygon([(6.4, 11.6), (12.6, 17.8), (6.4, 17.8)])
    marks = [capsule((x, 21.6), (x, 19.4), 0.01) for x in (8.5, 12.5, 16.5)]
    return cut(cut(tri_, window, gap=0.0), *marks, gap=0.5)


@icon('FlipAcross', 'FlipDown', idea={'FlipAcross': 'a two-headed arrow across a dashed upright axis',
                                       'FlipDown': 'a two-headed arrow down across a dashed level axis'})
def flip(w, name):
    shape = U(dashes([(12, 2.5), (12, 21.5)], False, 2.2, 1.6, w * 0.8, cap='flat'))
    arrows = U(arrow((12, 12), (2.5, 12), w, 4.2, 3.4), arrow((12, 12), (21.5, 12), w, 4.2, 3.4))
    out = knock(shape, arrows, gap=0.8)
    return out if name == 'FlipAcross' else turn(out, 90)


@icon('ClearSelection', idea='the selection\'s dashed pebble struck through')
def clear_selection(w):
    ants = dashes(blob_points(), True, 2.6, 1.9, w)
    slash = capsule((4.5, 19.5), (19.5, 4.5), w)
    return knock(ants, slash, gap=0.9)
