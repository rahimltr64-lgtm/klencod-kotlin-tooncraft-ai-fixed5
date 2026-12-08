"""The path tool's icons: point kinds, shapes, open and closed paths, and a stroke's alignment, caps
and joins."""

from shapely.geometry import LineString

from shapes import U, arc_points, disc, frame, icon, knock, line, rbox, ring

# a stroke's band in the stroke pictures, faint behind the path's line
BAND = 0.4


def square_point(x, y, half=2.6):
    return rbox(x - half, y - half, x + half, y + half, 0.5)


@icon('PointCorner', idea='two lines meeting in a sharp point, a square on the point')
def point_corner(w):
    return knock(line([(3, 20.5), (12, 6.5), (21, 20.5)], w), square_point(12, 6.5), gap=0.7)


def point_with_handles(w, a, b):
    """A curve through a square point at (12, 12), its handles out to `a` and `b`, a dot on each end."""
    curve = line(arc_points(12, 26, 14, 212, 328, 32), w)
    handles = U(line([a, (12, 12), b], w * 0.7), disc(a[0], a[1], 1.9), disc(b[0], b[1], 1.9))
    return knock(knock(curve, handles, gap=0.6), square_point(12, 12), gap=0.7)


@icon('PointSymmetric', idea='a curve through a square point, its handles out the same length each side')
def point_symmetric(w):
    return point_with_handles(w, (2.5, 12), (21.5, 12))


@icon('PointAsymmetric', idea='a curve through a square point, its handles in line, one short and one long')
def point_asymmetric(w):
    return point_with_handles(w, (7, 12), (21.5, 12))


@icon('PointDisconnected', idea='a curve through a square point, its handles bent apart')
def point_disconnected(w):
    return point_with_handles(w, (4, 4.5), (21, 8.5))


@icon('ShapeEllipse', idea='a circle\'s outline')
def shape_ellipse(w):
    return ring(12, 12, 9.4, w)


@icon('ShapeRectangle', idea='a square\'s outline, its corners sharp')
def shape_rectangle(w):
    return frame(3, 3, 21, 21, w, 0.3)


@icon('ShapeRounded', idea='a square\'s outline, its corners well rounded')
def shape_rounded(w):
    return frame(3, 3, 21, 21, w, 5.5)


@icon('OpenPath', idea='a loop broken at its top, a square point on each loose end')
def open_path(w):
    a, b = arc_points(12, 13, 8.4, -62, 242, 48)[0], arc_points(12, 13, 8.4, -62, 242, 48)[-1]
    arc = line(arc_points(12, 13, 8.4, -62, 242, 48), w)
    return knock(arc, square_point(*a, 2.3), square_point(*b, 2.3), gap=0.6)


@icon('ClosePath', idea='a closed loop with a square point on it')
def close_path(w):
    return knock(ring(12, 13, 8.4, w), square_point(12, 4.6, 2.3), gap=0.6)


def alignment(w, inside, outside):
    """A square path (thin) with a point at each corner, its stroke's band from `inside` within it to
    `outside` beyond it."""
    a, b = 6.0, 18.0
    outer = rbox(a - outside, a - outside, b + outside, b + outside, 0.0)
    band = outer.difference(rbox(a + inside, a + inside, b - inside, b - inside, 0.0))
    path = frame(a, a, b, b, w * 0.7, 0.0)
    points = U(*[square_point(x, y, 1.5) for x in (a, b) for y in (a, b)])
    return [(band, BAND), (U(path, points), 1.0)]


@icon('AlignInside', idea='a square path with its stroke\'s band lying inside it')
def align_inside(w):
    return alignment(w, 4.5, 0.0)


@icon('AlignCenter', idea='a square path with its stroke\'s band lying across it')
def align_center(w):
    return alignment(w, 2.4, 2.4)


@icon('AlignOutside', idea='a square path with its stroke\'s band lying outside it')
def align_outside(w):
    return alignment(w, 0.0, 4.5)


def cap(w, kind):
    """A path ending at a point, its stroke's band stopping there, rounded past it or squared past it."""
    end = (14.5, 12)
    path = LineString([(2.5, 12), end])
    style = {'butt': 'flat', 'round': 'round', 'square': 'square'}[kind]
    band = path.buffer(5.0, quad_segs=12, cap_style=style).difference(rbox(-10, 0, 2.5, 24, 0.0))
    marks = U(line([(2.5, 12), end], w * 0.7, cap='flat'), disc(end[0], end[1], 1.9))
    return [(band, BAND), (marks, 1.0)]


@icon('CapButt', idea='a path\'s end: its stroke stopping square at the end point')
def cap_butt(w):
    return cap(w, 'butt')


@icon('CapRound', idea='a path\'s end: its stroke rounded past the end point')
def cap_round(w):
    return cap(w, 'round')


@icon('CapSquare', idea='a path\'s end: its stroke squared off past the end point')
def cap_square(w):
    return cap(w, 'square')


def join(w, kind):
    """A path turning a corner, its stroke's two legs meeting in a point, round or cut off."""
    corner = (8.5, 8.5)
    path = LineString([(8.5, 22), corner, (22, 8.5)])
    style = {'miter': 'mitre', 'round': 'round', 'bevel': 'bevel'}[kind]
    band = path.buffer(5.0, quad_segs=12, cap_style='flat', join_style=style, mitre_limit=5)
    marks = U(line([(8.5, 22), corner, (22, 8.5)], w * 0.7, cap='flat'), disc(corner[0], corner[1], 1.9))
    return [(band, BAND), (marks, 1.0)]


@icon('JoinMiter', idea='a corner whose stroke\'s outside meets in a point')
def join_miter(w):
    return join(w, 'miter')


@icon('JoinRound', idea='a corner whose stroke\'s outside is rounded')
def join_round(w):
    return join(w, 'round')


@icon('JoinBevel', idea='a corner whose stroke\'s outside is cut off')
def join_bevel(w):
    return join(w, 'bevel')
