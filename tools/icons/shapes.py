"""The shapes ToonCraft's icons are drawn from, on the 24-unit grid (docs/icons/STYLE_GUIDE.md), and
the table the drawings register in (`icon`). The drawings are in the icons_*.py files beside it;
tools/icons/draw_icons.py places them."""

import math

from shapely.affinity import rotate, scale, translate
from shapely.geometry import GeometryCollection, LineString, Point, Polygon, box
from shapely.ops import unary_union

# The narrowest knockout, in grid units.
MIN_GAP = 1.0
EMPTY = GeometryCollection()

# --- shapes on the 24 grid ----------------------------------------------------------------------


def pt(cx, cy, r, deg):
    """The point `r` from (cx, cy) at `deg` degrees (0 to the right, 90 down)."""
    a = math.radians(deg)
    return (cx + r * math.cos(a), cy + r * math.sin(a))


def arc_points(cx, cy, r, a0, a1, n=48, ry=None):
    """Points round a circle (or an ellipse `ry` tall) from `a0` to `a1` degrees."""
    ry = r if ry is None else ry
    return [(cx + r * math.cos(math.radians(a0 + (a1 - a0) * i / n)),
             cy + ry * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]


def line(points, w, cap='round'):
    """A line through `points`, `w` thick, round at its joins and (unless `cap` is 'flat') its ends."""
    return LineString(points).buffer(w / 2, quad_segs=8, cap_style=cap, join_style='round')


def capsule(a, b, w):
    """A straight line from a to b, `w` thick, with round ends."""
    return line([a, b], w)


def loop(points, w):
    """A closed outline through `points`, `w` thick."""
    return Polygon(points).exterior.buffer(w / 2, quad_segs=8, join_style='round')


def disc(cx, cy, r):
    return Point(cx, cy).buffer(r, quad_segs=12)


def ring(cx, cy, r, w):
    """A circle's outline (its line's middle `r` out), `w` thick."""
    return disc(cx, cy, r + w / 2).difference(disc(cx, cy, max(0.01, r - w / 2)))


def ellipse(cx, cy, rx, ry):
    """A solid ellipse."""
    return scale(Point(cx, cy).buffer(1, quad_segs=16), rx, ry)


def soft(shape, r=0.5):
    """`shape` with its outer corners rounded by r."""
    return shape.buffer(-r, quad_segs=8).buffer(r, quad_segs=8)


def rbox(x0, y0, x1, y1, r=1.0):
    """A solid rectangle, its corners rounded by r."""
    if r <= 0:
        return box(x0, y0, x1, y1)
    return box(x0 + r, y0 + r, x1 - r, y1 - r).buffer(r, quad_segs=8)


def frame(x0, y0, x1, y1, w, r=1.0):
    """A rectangle's outline (its line's middle on the edges given), `w` thick, rounded by r."""
    h = w / 2
    outer = rbox(x0 - h, y0 - h, x1 + h, y1 + h, r + h)
    inner = rbox(x0 + h, y0 + h, x1 - h, y1 - h, max(0.0, r - h))
    return outer.difference(inner)


def poly(points, r=0.5):
    """A solid polygon, its corners rounded by r."""
    shape = Polygon(points).buffer(0)
    return soft(shape, r) if r > 0 else shape


def tri(a, b, c, r=0.5):
    return poly([a, b, c], r)


def head(tip, deg, length, half, r=0.4):
    """A solid arrow head with its tip at `tip`, pointing `deg` degrees, `length` long and `half`
    wide each side of its line."""
    back = pt(tip[0], tip[1], length, deg + 180)
    return tri(tip, pt(back[0], back[1], half, deg + 90), pt(back[0], back[1], half, deg - 90), r)


def arrow(a, b, w, length=None, half=None):
    """A line from a to b, `w` thick, with a solid head at b."""
    length = length if length is not None else max(2.2 * w, 3.2)
    half = half if half is not None else max(1.5 * w, 2.4)
    deg = math.degrees(math.atan2(b[1] - a[1], b[0] - a[0]))
    end = pt(b[0], b[1], length * 0.6, deg + 180)
    return unary_union([capsule(a, end, w), head(b, deg, length, half)])


def chevron_mark(cx, cy, size, deg, w):
    """A chevron (an open arrow head) `size` long each arm, its point at (cx, cy), pointing `deg`."""
    a = pt(cx, cy, size, deg + 135)
    b = pt(cx, cy, size, deg - 135)
    return line([a, (cx, cy), b], w)


def dashes(points, closed, dash, gap_len, w, cap='round'):
    """`points` (closed or not) drawn as dashes `dash` long with gaps `gap_len`, `w` thick."""
    path = LineString(points + [points[0]]) if closed else LineString(points)
    total = path.length
    count = max(1, round(total / (dash + gap_len)))
    step = total / count
    out = []
    for k in range(count):
        s0 = k * step
        s1 = s0 + step - gap_len
        seg = [path.interpolate(s0)]
        t = s0
        while True:
            t += 0.25
            if t >= s1:
                break
            seg.append(path.interpolate(t))
        seg.append(path.interpolate(s1))
        out.append(LineString([(p.x, p.y) for p in seg]).buffer(w / 2, quad_segs=6, cap_style=cap, join_style='round'))
    return unary_union(out)


def cut(shape, *cutters, gap=MIN_GAP):
    """`shape` with each of `cutters` cut out, widened by `gap` each side."""
    holes = unary_union([c.buffer(gap, quad_segs=8) if gap > 0 else c for c in cutters])
    return shape.difference(holes)


def knock(shape, *front, gap=MIN_GAP):
    """`shape` with the `front` shapes on it, a gap `gap` wide round them."""
    fronts = unary_union(front)
    return unary_union([shape.difference(fronts.buffer(gap, quad_segs=8)), fronts])


def U(*shapes):
    return unary_union([s for s in shapes if s is not None and not s.is_empty])


def mirror_x(shape, cx=12.0):
    return scale(shape, -1, 1, origin=(cx, 12))


def mirror_y(shape, cy=12.0):
    return scale(shape, 1, -1, origin=(12, cy))


def turn(shape, deg, origin=(12, 12)):
    return rotate(shape, deg, origin=origin)


def move(shape, dx, dy):
    return translate(shape, dx, dy)


def taper(a, b, r0, r1):
    """A line from a to b that narrows from `r0` each side at a to `r1` at b, round at both ends."""
    return unary_union([Point(a).buffer(r0, quad_segs=8), Point(b).buffer(r1, quad_segs=8)]).convex_hull


def diagonal(shape, tip=(2.5, 21.5)):
    """A drawing made along +x (its writing end at x = 0) turned to run up and to the right from
    `tip`, as the style guide lays long tools."""
    return translate(rotate(shape, -45, origin=(0, 0)), tip[0], tip[1])


def blob_points(cx=12.0, cy=12.0, r=8.5, n=96):
    """A pebble: a closed, gently uneven round outline (the selection's shape)."""
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n
        rr = r * (1 + 0.10 * math.sin(2 * a + 0.6) + 0.06 * math.cos(3 * a))
        pts.append((cx + rr * math.cos(a), cy + rr * 0.86 * math.sin(a)))
    return pts


# --- the drawings -------------------------------------------------------------------------------

# name -> (draw(w) -> shape or [(shape, alpha)], idea)
ICONS = {}


def icon(*names, idea):
    """Registers a drawing for `names`, with its idea in words (one per name, as a dict, when one
    function draws several; it then takes the name as its second argument)."""
    def register(fn):
        for name in names:
            words = idea[name] if isinstance(idea, dict) else idea
            if len(names) == 1:
                ICONS[name] = (fn, words)
            else:
                ICONS[name] = ((lambda w, n=name: fn(w, n)), words)
        return fn
    return register
