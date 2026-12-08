"""Makes scripted pen strokes, drags and taps read as a person's: strokes that start and end
slowly, a slight wobble, a little overshoot, pressure that rises and falls, lines sketched in
overlapping pieces, and pauses of varied length between moves.
"""
import math
import random

rng = random.Random(11)


def smooth_noise(n, amp, scale=18):
    """n values of a smooth wobble, about +-amp."""
    knots = [rng.uniform(-1, 1) for _ in range(n // scale + 3)]
    out = []
    for i in range(n):
        t = i / scale
        k = int(t)
        f = t - k
        f = f * f * (3 - 2 * f)
        out.append(amp * (knots[k] * (1 - f) + knots[k + 1] * f))
    return out


def resample(path, step):
    """Points along a polyline `path` [(x, y, p)], about `step` px apart."""
    out = [path[0]]
    carry = 0.0
    for (x0, y0, p0), (x1, y1, p1) in zip(path, path[1:]):
        seg = math.hypot(x1 - x0, y1 - y0)
        if seg == 0:
            continue
        d = step - carry
        while d <= seg:
            t = d / seg
            out.append((x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, p0 + (p1 - p0) * t))
            d += step
        carry = seg - (d - step)
    if out[-1][:2] != path[-1][:2]:
        out.append(path[-1])
    return out


def overshoot(path, start=0.0, end=10.0):
    """`path` run on past its ends along its own direction by `start` and `end` px."""
    if len(path) < 2:
        return path
    out = list(path)
    if end > 0:
        (x0, y0, _), (x1, y1, p1) = path[-2], path[-1]
        d = math.hypot(x1 - x0, y1 - y0) or 1.0
        out.append((x1 + (x1 - x0) / d * end, y1 + (y1 - y0) / d * end, p1 * 0.5))
    if start > 0:
        (x0, y0, p0), (x1, y1, _) = path[0], path[1]
        d = math.hypot(x1 - x0, y1 - y0) or 1.0
        out.insert(0, (x0 - (x1 - x0) / d * start, y0 - (y1 - y0) / d * start, p0 * 0.5))
    return out


def stroke(path, seconds, wobble=1.4, taper_in=0.12, taper_out=0.18, step=3, over=0.0):
    """A person's version of `path`: (points, per-point delays in ms). The speed eases in and out
    (slow at the ends), the line wobbles a little across, the pressure rises at the start and
    falls at the end, and with `over` the line runs a few px past its end."""
    if over:
        path = overshoot(path, 0.0, over)
    pts = resample(path, step)
    n = len(pts)
    if n < 2:
        return pts, [16] * n
    wob = smooth_noise(n, wobble)
    out = []
    for i, (x, y, p) in enumerate(pts):
        a, b = pts[max(0, i - 1)], pts[min(n - 1, i + 1)]
        dx, dy = b[0] - a[0], b[1] - a[1]
        ln = math.hypot(dx, dy) or 1.0
        nx, ny = -dy / ln, dx / ln
        t = i / (n - 1)
        rise = min(1.0, t / taper_in) if taper_in else 1.0
        fall = min(1.0, (1 - t) / taper_out) if taper_out else 1.0
        shape = (0.35 + 0.65 * math.sin(math.pi / 2 * rise)) * (0.3 + 0.7 * math.sin(math.pi / 2 * fall))
        out.append((x + nx * wob[i], y + ny * wob[i], max(0.04, min(1.0, p * shape))))
    # time per point: an eased speed, slower at both ends, with small changes of pace
    pace = smooth_noise(n, 0.25, scale=12)
    weights = [(1.0 + pace[i]) / (0.35 + math.sin(math.pi * (i + 0.5) / n)) for i in range(n)]
    total = sum(weights)
    dts = [max(3, int(round(seconds * 1000 * w / total))) for w in weights]
    return out, dts


def pieces(path, n, overlap=0.08):
    """`path` cut into `n` pieces that overlap a little, the way a line is sketched in parts."""
    m = len(path)
    if n <= 1 or m < 4:
        return [path]
    out = []
    for k in range(n):
        a = max(0, int((k / n - overlap) * m))
        b = min(m, int(((k + 1) / n + overlap) * m) + 1)
        out.append(path[a:b])
    return out


def ease(t):
    """Smooth in and out, 0..1."""
    return t * t * (3 - 2 * t)


def drag_path(a, b, seconds, arc=0.0, step_ms=12):
    """A finger's drag from a to b: (points, delays). It speeds up and slows down, bows a little
    off the straight line, and settles at the end."""
    n = max(4, int(seconds * 1000 / step_ms))
    (x0, y0), (x1, y1) = a, b
    dx, dy = x1 - x0, y1 - y0
    ln = math.hypot(dx, dy) or 1.0
    nx, ny = -dy / ln, dx / ln
    wob = smooth_noise(n + 1, 1.2, scale=10)
    pts = []
    for i in range(n + 1):
        t = ease(i / n)
        bow = arc * math.sin(math.pi * t)
        pts.append((x0 + dx * t + nx * (bow + wob[i]), y0 + dy * t + ny * (bow + wob[i]), 0.5))
    pts.append((x1, y1, 0.5))
    return pts, [step_ms] * len(pts)


def pause(lo=0.25, hi=0.7):
    return rng.uniform(lo, hi)


def jitter(x, y, r=6):
    """A tap lands near, not on, a button's middle."""
    return x + rng.uniform(-r, r), y + rng.uniform(-r, r)
