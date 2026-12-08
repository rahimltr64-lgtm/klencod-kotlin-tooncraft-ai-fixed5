"""The timeline's and the rows' icons: playback, onion skin, the rows' markers and badges, sound."""

import math

from shapely.geometry import Polygon

from shapes import (U, arc_points, capsule, chevron_mark, cut, dashes, disc, frame, head, icon, knock, line, mirror_x,
                    move, poly, pt, rbox, tri, turn)


@icon('PreviousFrame', 'NextFrame', idea={'PreviousFrame': 'a bar and a triangle pointing back to it',
                                          'NextFrame': 'a triangle pointing on to a bar'})
def step(w, name):
    shape = U(rbox(3, 3, 6.2, 21, 1.2), tri((8.2, 12), (21, 3.6), (21, 20.4), 1.0))
    return shape if name == 'PreviousFrame' else mirror_x(shape)


@icon('Onion', idea='a ball and two fainter ghosts of it trailing up to the left: the frames before')
def onion(w):
    front = disc(14.8, 16.6, 5.4)
    middle = disc(10.6, 10.9, 4.6)
    back = disc(7.2, 6.2, 3.9)
    gap = 1.0
    return [(back.difference(middle.buffer(gap)), 0.35), (middle.difference(front.buffer(gap)), 0.65), (front, 1.0)]


def peg_bar():
    return U(disc(7, 5.2, 1.6), capsule((10.4, 5.2), (13.6, 5.2), 3.2), disc(17, 5.2, 1.6))


@icon('PegsOn', 'PegsOff', idea={'PegsOn': 'out of pegs: a sheet slipped off a peg bar\'s three pegs, turned aside',
                                 'PegsOff': 'on its pegs: a sheet hung straight on a peg bar\'s three pegs'})
def pegs(w, name):
    sheet = frame(4, 5.2, 20, 21, w, 1.2)
    if name == 'PegsOff':
        return knock(sheet, peg_bar(), gap=0.9)
    return U(peg_bar(), turn(move(sheet, 0, 1.2), 14, (20, 22.2)))


@icon('Loop', idea='a round-cornered track with one arrow head running right along its top')
def loop_(w):
    track = Polygon(rbox(3, 6.5, 21, 18.5, 5.0).exterior.coords)
    outline = track.exterior.buffer(w / 2, quad_segs=8)
    opening = Polygon([(10.5, 2), (17.5, 2), (17.5, 10), (10.5, 10)])
    return U(outline.difference(opening), head((19.2, 6.5), 0, 5.0, 3.6, 0.5))


@icon('FastReverse', 'FastForward', idea={'FastReverse': 'two triangles pointing back, nose to tail',
                                          'FastForward': 'two triangles pointing on, nose to tail'})
def fast(w, name):
    shape = U(tri((2, 4.5), (12.4, 12), (2, 19.5), 0.9), tri((11.6, 4.5), (22, 12), (11.6, 19.5), 0.9))
    return shape if name == 'FastForward' else mirror_x(shape)


@icon('Play', idea='a triangle pointing on, its corners rounded')
def play(w):
    return tri((5, 2.5), (21.5, 12), (5, 21.5), 1.2)


@icon('Pause', idea='two upright bars with rounded corners')
def pause(w):
    return U(rbox(5, 3, 10.2, 21, 1.4), rbox(13.8, 3, 19, 21, 1.4))


@icon('Eject', 'UnEject', idea={'Eject': 'the timeline\'s drawer, two rows in it, a chevron over it pointing up',
                                'UnEject': 'the timeline\'s drawer, two rows in it, a chevron over it pointing down'})
def drawer(w, name):
    box = U(frame(3, 12.5, 21, 21, 2.0, 1.4), capsule((6.5, 15.6), (17.5, 15.6), 1.6), capsule((6.5, 18.2), (13, 18.2), 1.6))
    if name == 'Eject':
        mark = chevron_mark(12, 3.2, 6.0, -90, 2.6)
    else:
        mark = chevron_mark(12, 8.6, 6.0, 90, 2.6)
    return U(box, mark)


@icon('Add', idea='a plus, its arms round at their ends')
def add(w):
    return U(capsule((12, 3), (12, 21), w), capsule((3, 12), (21, 12), w))


@icon('Magnet', idea='an upright horseshoe magnet, its poles up and their tips cut off')
def magnet(w):
    r = 5.6
    u = line([(12 - r, 3.5)] + arc_points(12, 13.5, r, 180, 0, 32) + [(12 + r, 3.5)], w, cap='flat')
    tips = capsule((2, 7.6), (22, 7.6), 0.01)
    return cut(u, tips, gap=0.55)


@icon('Hierarchy', idea='a little chart: one box above two, joined by a fork')
def hierarchy(w):
    top = rbox(8.5, 2.5, 15.5, 8.5, 1.0)
    left = rbox(2.5, 15.5, 9.5, 21.5, 1.0)
    right = rbox(14.5, 15.5, 21.5, 21.5, 1.0)
    fork = U(line([(12, 8.5), (12, 12)], w, cap='flat'), line([(6, 15.5), (6, 12), (18, 12), (18, 15.5)], w, cap='flat'))
    return U(top, left, right, fork)


@icon('Keyframe', idea='a diamond with rounded corners')
def keyframe(w):
    return poly([(12, 2.5), (21.5, 12), (12, 21.5), (2.5, 12)], 1.2)


def almond(w):
    upper = arc_points(12, 21.5, 13.6, 230.5, 309.5, 24)
    lower = arc_points(12, 2.5, 13.6, 50.5, 129.5, 24)
    return Polygon(upper + lower)


@icon('Eye', idea='an almond outline with a solid pupil, a glint cut out of it')
def eye(w):
    lids = almond(w).exterior.buffer(w / 2, quad_segs=8)
    pupil = cut(disc(12, 12, 3.9), disc(13.5, 10.6, 0.75), gap=0.0)
    return U(lids, pupil)


@icon('EyeClosed', idea='a closed eye: the lid\'s curve with four lashes under it')
def eye_closed(w):
    lid = line(arc_points(12, 2.5, 13.6, 50.5, 129.5, 24), w)
    lashes = []
    for x, lean in ((5.4, -0.9), (9.8, -0.3), (14.2, 0.3), (18.6, 0.9)):
        y = 2.5 + math.sqrt(13.6 ** 2 - (x - 12) ** 2)
        lashes.append(capsule((x, y + w * 0.4), (x + lean * 1.8, y + 3.0), w * 0.8))
    return U(lid, *lashes)


@icon('Disclosure', idea='a small triangle pointing right')
def disclosure(w):
    return tri((7, 4), (17.5, 12), (7, 20), 1.0)


@icon('DisclosureClosed', 'DisclosureOpen', idea={'DisclosureClosed': 'a triangle pointing right, rounded',
                                                  'DisclosureOpen': 'a triangle pointing down, rounded'})
def folding(w, name):
    shape = tri((6, 3), (19, 12), (6, 21), 1.4)
    return shape if name == 'DisclosureClosed' else turn(shape, 90)


@icon('Chevron', idea='a chevron pointing right')
def chevron(w):
    return chevron_mark(15.5, 12, 7.5, 0, w)


@icon('More', idea='three dots in a row')
def more(w):
    return U(disc(4, 12, 2.4), disc(12, 12, 2.4), disc(20, 12, 2.4))


@icon('Cross', idea='a cross, its arms round at their ends')
def cross(w):
    return U(capsule((4, 4), (20, 20), w), capsule((20, 4), (4, 20), w))


@icon('Curves', idea='an easing: an S rising from a point at the lower left to one at the upper right, over a base line')
def curves(w):
    s = [(4 + 16 * t, 18.5 - 13 * (3 * t * t - 2 * t * t * t)) for t in [i / 40 for i in range(41)]]
    base = dashes([(2.5, 21.5), (21.5, 21.5)], False, 1.6, 1.4, w * 0.8)
    return U(line(s, w), disc(4, 18.5, 1.6 + w * 0.3), disc(20, 5.5, 1.6 + w * 0.3), base)


@icon('Tick', idea='a tick, its ends round')
def tick(w):
    return line([(4, 12.8), (9.4, 18), (20, 6)], w)


@icon('Back', idea='a chevron pointing left')
def back(w):
    return chevron_mark(9, 12, 7.5, 180, w)


def padlock(x0, y0, x1, y1, w):
    """A padlock: a solid body from (x0, y0) to (x1, y1) with a keyhole cut, its shackle above."""
    cx = (x0 + x1) / 2
    r = (x1 - x0) * 0.3
    shackle = line([(cx - r, y0)] + arc_points(cx, y0 - r * 0.9, r, 180, 360, 24) + [(cx + r, y0)], w, cap='flat')
    body = rbox(x0, y0, x1, y1, 1.6)
    hole = U(disc(cx, y0 + (y1 - y0) * 0.42, (x1 - x0) * 0.1), capsule((cx, y0 + (y1 - y0) * 0.42), (cx, y0 + (y1 - y0) * 0.72), (x1 - x0) * 0.09))
    return U(shackle, cut(body, hole, gap=0.0))


@icon('LockClosed', idea='a closed padlock, a keyhole cut in its body')
def lock(w):
    return padlock(4.5, 10.5, 19.5, 21.5, max(w, 2.2))


@icon('LockOpen', idea='an open padlock: its shackle lifted off the body and swung open at the right')
def lock_open(w):
    x0, y0, x1, y1 = 4.5, 10.5, 19.5, 21.5
    w = max(w, 2.2)
    cx = (x0 + x1) / 2
    r = (x1 - x0) * 0.3
    # the shackle raised: its left leg down into the body, its right leg ending in the air
    top = y0 - 3.0
    shackle = line([(cx - r, y0)] + arc_points(cx, top - r * 0.9, r, 180, 360, 24) + [(cx + r, top + 0.6)], w, cap='flat')
    body = rbox(x0, y0, x1, y1, 1.6)
    hole = U(disc(cx, y0 + (y1 - y0) * 0.42, (x1 - x0) * 0.1), capsule((cx, y0 + (y1 - y0) * 0.42), (cx, y0 + (y1 - y0) * 0.72), (x1 - x0) * 0.09))
    return U(shackle, cut(body, hole, gap=0.0))


@icon('Focus', idea='a dot in the middle of four corner brackets, as a viewfinder frames it')
def focus(w):
    k = 6.0
    corners = []
    for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        cx, cy = 12 + sx * 8.5, 12 + sy * 8.5
        corners.append(line([(cx, cy - sy * k), (cx, cy), (cx - sx * k, cy)], w))
    return U(*corners, disc(12, 12, 3.2))


@icon('AlphaLock', idea='a checkerboard of see-through squares with a small padlock in front of its corner')
def alpha_lock(w):
    checks = []
    for j in range(3):
        for i in range(3):
            if (i + j) % 2 == 0:
                checks.append(rbox(2.5 + i * 5.2, 2.5 + j * 5.2, 7.2 + i * 5.2, 7.2 + j * 5.2, 0.5))
    lock_ = padlock(12.2, 14.6, 21.5, 21.5, 1.9)
    return knock(U(*checks), lock_, gap=1.0)


def anchor(w, scale_=1.0):
    """A square point with its handle laid through it, round at the handle's ends."""
    k = scale_
    handle = U(capsule((12 - 7.5 * k, 12 + 4.6 * k), (12 + 7.5 * k, 12 - 4.6 * k), 1.6 * k),
               disc(12 - 7.5 * k, 12 + 4.6 * k, 2.1 * k), disc(12 + 7.5 * k, 12 - 4.6 * k, 2.1 * k))
    point = rbox(12 - 3.4 * k, 12 - 3.4 * k, 12 + 3.4 * k, 12 + 3.4 * k, 0.6 * k)
    return knock(handle, point, gap=0.8 * k)


@icon('BadgeVector', idea='a square point with its handle laid through it')
def badge_vector(w):
    return anchor(w)


@icon('BadgeSymbol', idea='a five-pointed star, its points rounded')
def badge_symbol(w):
    pts = [pt(12, 12.8, 10 if k % 2 == 0 else 4.4, -90 + 36 * k) for k in range(10)]
    return poly(pts, 0.7)


@icon('Camera', idea='a camcorder: a rounded body, its lens flaring out to the right, a light on top')
def camera(w):
    body = rbox(2, 7.5, 15.2, 18.5, 2.0)
    lens = poly([(16.4, 10.8), (22, 7.5), (22, 18.5), (16.4, 14.2)], 0.7)
    light = disc(5.2, 4.8, 1.5)
    return U(cut(body, disc(5.6, 11, 0.8), gap=0.0), lens, light)


def folder(x0, y0, x1, y1, tab=0.4):
    """A solid folder: its back with a tab up at the left, and the front over it."""
    tw = (x1 - x0) * tab
    back = poly([(x0, y0 + 2.6), (x0, y0), (x0 + tw - 1.2, y0), (x0 + tw + 1.2, y0 + 2.6)], 0.6)
    body = rbox(x0, y0 + 2.0, x1, y1, 1.4)
    return U(back, body)


@icon('BadgeVectorGroup', idea='a folder with the vector point and handle cut through it')
def badge_vector_group(w):
    return cut(folder(2.5, 3.5, 21.5, 20.5), move(anchor(w, 0.62), 0, 1.2), gap=0.0)


@icon('BadgePixel', idea='a staircase of square pixels, three steps up to the right')
def badge_pixel(w):
    s, g = 5.2, 1.2
    cells = [(0, 2), (1, 2), (2, 2), (1, 1), (2, 1), (2, 0)]
    return U(*[rbox(2.4 + i * (s + g), 2.4 + j * (s + g), 2.4 + i * (s + g) + s, 2.4 + j * (s + g) + s, 0.5)
               for i, j in cells])


@icon('ClippingMask', idea='a paper clip, standing')
def clipping_mask(w):
    pts = [(7.4, 9.0), (7.4, 16.4)] + arc_points(9.4, 16.4, 2.0, 180, 0, 16) + [(11.4, 5.2)] \
        + arc_points(8.9, 5.2, 2.5, 0, -180, 16) + [(6.4, 18.0)] + arc_points(9.4, 18.0, 3.0, 180, 0, 16) + [(12.4, 9.5)]
    return line(pts, w)


@icon('Mask', idea='a stencil: a square with a round window cut out of it')
def mask(w):
    return cut(rbox(3, 3, 21, 21, 1.8), disc(12, 12, 5.6), gap=0.0)


def speaker():
    return U(rbox(2.5, 8.6, 7.4, 15.4, 0.8), poly([(6.4, 8.8), (12.6, 3.8), (12.6, 20.2), (6.4, 15.2)], 0.7))


@icon('SoundOn', idea='a speaker with two waves of sound')
def sound_on(w):
    return U(speaker(), line(arc_points(12.6, 12, 4.2, -45, 45, 16), w), line(arc_points(12.6, 12, 8.2, -48, 48, 20), w))


@icon('SoundOff', idea='a speaker with a small cross beside it')
def sound_off(w):
    return U(speaker(), capsule((15.6, 8.6), (21, 15.4), w), capsule((21, 8.6), (15.6, 15.4), w))


@icon('Audio', idea='seven bars of a sound wave, tall in the middle')
def audio(w):
    heights = [3.0, 7.0, 11.0, 17.0, 11.0, 7.0, 3.0]
    return U(*[capsule((3 + 3 * k, 12 - h / 2), (3 + 3 * k, 12 + h / 2), 1.9) for k, h in enumerate(heights)])


@icon('Microphone', idea='a microphone: a rounded head, the cup round it and its stand')
def microphone(w):
    head_ = rbox(8.4, 2.5, 15.6, 15, 3.6)
    cup = line(arc_points(12, 11, 6.6, 0, 180, 24), w)
    stand = U(capsule((12, 17.6), (12, 21.2), w), capsule((8.2, 21.4), (15.8, 21.4), w))
    return U(head_, cup, stand)


@icon('Stop', idea='a square, its corners rounded')
def stop(w):
    return rbox(4, 4, 20, 20, 2.0)


@icon('HierarchyArrow', idea='an arrow going down and turning right')
def hierarchy_arrow(w):
    path = [(5.5, 3.5), (5.5, 13.5)] + arc_points(10.5, 13.5, 5.0, 180, 90, 12) + [(15.5, 18.5)]
    return U(line(path, w), head((21.5, 18.5), 0, 5.4, 3.8, 0.5))


@icon('Linked', 'Unlinked', idea={'Linked': 'two links of a chain hooked through each other',
                                  'Unlinked': 'two links of a chain lying apart'})
def link(w, name):
    if name == 'Unlinked':
        return U(frame(1.5, 8.5, 10.2, 15.5, w, 3.5), frame(13.8, 8.5, 22.5, 15.5, w, 3.5))
    left = frame(2.5, 8.5, 13.6, 15.5, w, 3.5)
    right = frame(10.4, 8.5, 21.5, 15.5, w, 3.5)
    # the right link passes over the left one at the top, under it at the bottom
    over_top = right.intersection(rbox(8, 2, 13, 11, 0.0))
    over_bottom = left.intersection(rbox(11, 13, 16, 22, 0.0))
    return U(left.difference(over_top.buffer(0.7)), right.difference(over_bottom.buffer(0.7)), over_top, over_bottom)
