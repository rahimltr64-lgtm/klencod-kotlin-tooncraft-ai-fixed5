"""Animates "Hop" in ToonCraft on the tablet at a person's pace, for the README's demo: a new
project at 12 fps; a background of hills, a sun and a sky; then a blob that hops, drawn a frame at
a time over the onion skin (Add Drawing after each), coloured in a second pass, flipped through,
scrubbed and played back.

Strokes ease in and out with a wobble, a little overshoot and real pressure, outlines go down in
overlapping pieces, two lines are drawn wrong and undone, and every tap comes after a moment's
look. Each span of time is logged as "menu" or "draw" so the video can play menus near real time,
drawing faster, and cut the idle time between.

usage: python -I animate_hop.py <segments.json> [stage ...]
"""
import colorsys
import contextlib
import json
import math
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive as d  # noqa: E402
import human  # noqa: E402

LOG = []
T0 = time.time()


@contextlib.contextmanager
def seg(kind, label=""):
    t = time.time() - T0
    yield
    LOG.append({"kind": kind, "start": round(t, 3), "end": round(time.time() - T0, 3), "label": label})


def hold(lo, hi=None):
    time.sleep(lo if hi is None else human.rng.uniform(lo, hi))


# --- the interface, at a person's pace ----------------------------------------------------------

# the hue the colour popover's strip was last left at, and the timeline's rows shown (0: folded)
state = {"hue": 0.0, "rows": 2}


def bar(name):
    """A button of the bar under the canvas, wherever the timeline has put the bar."""
    return d.BAR_X[name], d.bar_y(state["rows"])


def at_page(x, y):
    return d.cv(x, y, state["rows"])


def slide(track, frac, label, seconds=0.8):
    """Drags a top-bar slider's thumb from where it is to `frac` of its track."""
    x0, x1, y = track
    at = d.thumb_x(track)
    to = x0 + frac * (x1 - x0)
    with seg("menu", label):
        hold(0.25, 0.5)
        d.pen_drag((at, y), (to, y), seconds, arc=4)
        hold(0.3, 0.5)


def colour_open():
    return d.wait_for("Recent", tries=3) is not None


def pick(hexcode, label, swatch=None):
    """Opens the colour popover and picks a colour: the hue thumb dragged round, then the thumb in
    the square dragged to it (or a palette swatch tapped), lets it be seen, closes the popover."""
    r, g, b = (int(hexcode[i:i + 2], 16) / 255 for i in (0, 2, 4))
    h, s, v = colorsys.rgb_to_hsv(r, g, b)
    with seg("menu", f"colour {label}"):
        d.tap(*d.COLOUR, wait=0.9)
        if not colour_open():
            d.tap(*d.COLOUR, wait=0.9)
        if swatch is not None:
            d.tap(d.basic_x(swatch), d.BASIC_Y, wait=0.9, look=(0.5, 0.9))
        else:
            # the thumbs start where the current colour has them
            ch, cs, cv = d.current_colour()
            if cs > 0.12 and cv > 0.12:
                state["hue"] = ch
            hy = d.HUE[2]
            d.pen_drag((d.hue_x(state["hue"]), hy), (d.hue_x(h * 360), hy), 0.75, arc=3)
            state["hue"] = h * 360
            d.pen_drag(d.sv_xy(cs, cv, inset=14), d.sv_xy(s, v, inset=4), 0.85, arc=25)
            hold(0.3, 0.5)
            # missed? a second, small drag onto it, as a hand corrects (the popover opened again
            # first if the miss closed it)
            if d.wait_for("Recent", tries=1) is None:
                d.tap(*d.COLOUR, wait=0.9)
            nh, ns, nv = d.current_colour()
            if d.wait_for("Recent", tries=1) is not None and (abs(ns - s) > 0.12 or abs(nv - v) > 0.12):
                tx, ty = d.sv_xy(s, v, inset=4)
                d.pen_drag((tx - 30, ty + 20), (tx, ty), 0.4, arc=4)
            hold(0.4, 0.7)
        d.tap(*d.COLOUR, wait=0.6)


def tool(name, label=None):
    with seg("menu", label or f"tool {name}"):
        d.tap(d.TOOL_X, d.TOOLS[name], wait=0.6)


def library_open(tries=3):
    return d.wait_for("Edit Brush", tries=tries) is not None


def brush(set_name, brush_name, tried=None):
    """Opens the brush library (the brush tool tapped again), looks through a set, scrolls a
    little, tries a brush there, then picks the one wanted and closes the library. (A tap on the
    brush already chosen opens its menu, so the one tried first is never the one in hand.)"""
    with seg("menu", f"brush {brush_name}"):
        d.tap(d.TOOL_X, d.TOOLS["brush"], wait=0.9)
        if not library_open():
            d.tap(d.TOOL_X, d.TOOLS["brush"], wait=0.9)
        tree = d.ui()
        if tried:
            at = d.find(tried[0], tree)
            if at:
                d.tap(*at, wait=0.9, look=(0.4, 0.8))
                # a look down the set's brushes and back up, and one tried
                d.pen_drag((760, 1200), (760, 720), 0.7, arc=10, wait=0.8)
                d.pen_drag((760, 720), (760, 1180), 0.6, arc=-8, wait=0.6)
                at = d.find(tried[1])
                if at:
                    d.tap(at[0] + 200, at[1] - 60, wait=0.9, look=(0.5, 0.9))
                if not library_open(tries=2):
                    d.tap(d.TOOL_X, d.TOOLS["brush"], wait=0.9)
                tree = d.ui()
        at = d.find(set_name, tree)
        if at:
            d.tap(*at, wait=0.9, look=(0.4, 0.8))
        at = d.find(brush_name)
        if at:
            # the brush's row: its preview stroke above its name
            d.tap(at[0] + 200, at[1] - 60, wait=0.9, look=(0.5, 0.9))
        hold(0.4, 0.7)
        if library_open(tries=1):
            d.tap(d.TOOL_X, d.TOOLS["brush"], wait=0.6)


def undo(label="undo"):
    with seg("menu", label):
        hold(0.5, 0.9)
        d.tap(*d.UNDO, wait=0.7, look=(0.2, 0.4))


def timeline_open(tries=3):
    return d.wait_for("Background", tries=tries) is not None


def row_y(index):
    """The y of the timeline's row `index` from the top, the timeline open."""
    return d.bar_y(state["rows"]) + d.ROW0_DY + d.ROW_H * index


# --- strokes ------------------------------------------------------------------------------------

def play(strokes, label):
    """strokes: [(page path, seconds, options for human.stroke)], played as one pen session with a
    person's pauses between."""
    pen = d.Pen()
    for i, (path, seconds, opts) in enumerate(strokes):
        pts, dts = human.stroke(d.cvp(path, state["rows"]), seconds, **opts)
        pen.stroke(pts, dts=dts, hover_ms=int(human.rng.uniform(110, 260)))
        if i < len(strokes) - 1:
            pen.pause(int(human.pause(0.2, 0.75) * 1000))
    local = os.path.join(d.WORK, "pen.json")
    pen.s.write(local)
    d.adb("push", local, f"{d.REMOTE}/pen.json")
    with seg("draw", label):
        d.sh(f"hid {d.REMOTE}/pen.json")


def arc(cx, cy, rx, ry, a0, a1, p=0.8, n=None):
    """An elliptical arc from angle a0 to a1 (degrees, clockwise on the screen from the right)."""
    n = n or max(8, int(abs(a1 - a0) / 4))
    return [(cx + rx * math.cos(math.radians(a)), cy + ry * math.sin(math.radians(a)), p)
            for a in [a0 + (a1 - a0) * i / n for i in range(n + 1)]]


def ground_y(x):
    return 880 - 95 * math.exp(-((x - 230) / 300) ** 2) - 120 * math.exp(-((x - 1720) / 330) ** 2)


SUN = (1540, 215, 88)
CX = 930
# the hop: (bottom of the blob, half width, half height), a frame each at 12 fps
HOP = [(878, 200, 108), (826, 132, 184), (610, 140, 170), (450, 150, 150), (400, 154, 148),
       (476, 146, 160), (676, 130, 182), (878, 160, 138)]


def blob(base, rx, ry, start, sketch=1.0):
    """The blob's lines: its outline in three overlapping pieces, two eyes and a smile."""
    cy = base - ry
    s = start
    out = [
        (arc(CX, cy, rx, ry, s, s + 150, 0.85), 0.6 * sketch, dict(over=8, wobble=1.4)),
        (arc(CX, cy, rx, ry, s + 138, s + 262, 0.85), 0.55 * sketch, dict(over=7, wobble=1.4)),
        (arc(CX, cy, rx, ry, s + 250, s + 372, 0.85), 0.55 * sketch, dict(over=6, wobble=1.3)),
    ]
    ey = cy - 0.22 * ry
    for ex in (-0.34 * rx, 0.30 * rx):
        out.append(([(CX + ex, ey - 0.13 * ry, 0.95), (CX + ex + 1.5, ey + 0.11 * ry, 0.95)], 0.17,
                    dict(taper_in=0.25, taper_out=0.25, wobble=0.4)))
    out.append((arc(CX - 0.02 * rx, cy + 0.12 * ry, 0.30 * rx, 0.20 * ry, 25, 155, 0.75), 0.34,
                dict(wobble=0.8, over=3)))
    return out


# --- the animation ------------------------------------------------------------------------------

def new_project():
    with seg("menu", "new project"):
        hold(0.8)
        d.tap(*d.NEW_PROJECT, wait=1.6)
        if not d.wait_for("Create"):
            d.tap(*d.NEW_PROJECT, wait=1.6)
    with seg("menu", "name"):
        d.tap(1280, 300, wait=0.8)
        d.key("KEYCODE_CTRL_LEFT", "KEYCODE_A", wait=0.4)
        d.type_text("Hop", wait=0.7)
        d.key("KEYCODE_BACK", wait=0.8)
    with seg("menu", "fps"):
        # the FPS slider runs 1 to 60 across x 896..1666; from 24 down to 12 with a finger (the
        # pen's way round is only found once the editor is open)
        hold(0.4, 0.7)
        d.sh(f"input swipe 1196 588 {896 + 770 * 11 / 59:.0f} 588 900")
        hold(0.8)
    with seg("menu", "create"):
        at = d.find("Create") or (1397, 1389)
        d.tap(*at, wait=2.8)
        # the timeline open from the start (its key: its folded button shares a corner with the
        # tablet's pen button)
        if not timeline_open(tries=1):
            d.key("KEYCODE_ALT_LEFT", "KEYCODE_T", wait=1.0)
    state["rows"] = 2
    with seg("setup", "calibrate"):
        # the pen's way round, with the brush in hand: a stroke near the page's top middle, whose
        # half-turned twin falls in the gap under the page, then undone
        d.tap(d.TOOL_X, d.TOOLS["brush"], wait=0.6, look=(0.05, 0.1))
        if d.wait_for("Edit Brush", tries=1):
            d.tap(d.TOOL_X, d.TOOLS["brush"], wait=0.6, look=(0.05, 0.1))
        x0, y0, x1, y1 = d.canvas_rect(state["rows"])
        gap = (y1 + d.bar_y(state["rows"]) - d.AREA_GAP) / 2
        turned = d.calibrate((1280, 1600 - gap), d.UNDO)
        print("pen turned half round:", turned, flush=True)


def background():
    brush("Paint", "Tapered Round", tried=("Sketch", "HB Pencil"))
    slide(d.SIZE_TRACK, 0.10, "size")
    pick("3F8A4E", "hill line")
    # the hills' line, sketched in three overlapping pieces from beyond the left edge to beyond the
    # right; the middle piece first goes astray and is undone
    xs = list(range(-80, 2001, 12))
    line = [(x, ground_y(x), 0.8) for x in xs]
    parts = human.pieces(line, 3, overlap=0.05)
    play([(parts[0], 1.3, dict(over=4, wobble=1.6))], "hills 1")
    stray = [(x, y - 30 - 16 * math.sin((x - parts[1][0][0]) / 160), p) for x, y, p in parts[1]]
    play([(stray, 1.1, dict(over=4, wobble=1.8))], "hills 2 astray")
    undo()
    play([(parts[1], 1.25, dict(over=4, wobble=1.5)), (parts[2], 1.3, dict(over=6, wobble=1.6))], "hills 2 3")
    # the sun: a circle in two pieces, then filled with its own colour
    pick("EBAA13", "sun", swatch=2)
    cx, cy, r = SUN
    play([(arc(cx, cy, r, r, 200, 395), 0.75, dict(over=2, wobble=1.0)),
          (arc(cx, cy, r, r, 380, 572), 0.65, dict(over=2, wobble=1.0))], "sun")
    tool("fill")
    with seg("menu", "fill sun"):
        d.tap(*at_page(cx, cy), wait=0.9)
    pick("8CD46E", "grass")
    with seg("menu", "fill grass"):
        d.tap(*at_page(960, 1010), wait=1.0)
    pick("BFE6FB", "sky")
    with seg("menu", "fill sky"):
        d.tap(*at_page(420, 300), wait=1.0)


def rows():
    """Adds a row for the blob, holds the background for eight frames, picks the new row's first
    drawing and turns on the onion skin."""
    with seg("menu", "add row"):
        d.tap(*d.ADD_ROW, wait=0.9)
        at = d.wait_for("Layer", tries=3)
        d.tap(*(at or (180, 1388)), wait=1.0, look=(0.4, 0.7))
    state["rows"] = 3
    with seg("menu", "hold background"):
        # the background's drawing (row 1) picked, then held on for seven more frames
        d.tap(d.frame_x(1), row_y(1), wait=0.8)
        for _ in range(7):
            d.tap(*d.EXTEND, wait=0.55, look=(0.1, 0.25), r=4)
        hold(0.5)
    with seg("menu", "pick row"):
        d.tap(d.frame_x(1), row_y(0), wait=0.8)
    with seg("menu", "onion skin"):
        d.tap(*bar("onion"), wait=0.8)


def lines():
    pick("2E2440", "line")
    tool("brush")
    slide(d.SIZE_TRACK, 0.11, "size")
    starts = [200, 195, 210, 200, 190, 205, 200, 195]
    for k, (base, rx, ry) in enumerate(HOP):
        strokes = blob(base, rx, ry, starts[k], sketch=human.rng.uniform(0.9, 1.15))
        if k == 3:
            # a smile drawn too low and wide, undone and drawn again
            play(strokes[:5], f"frame {k + 1}")
            cy = base - ry
            wrong = (arc(CX, cy + 0.38 * ry, 0.45 * rx, 0.22 * ry, 15, 165, 0.75), 0.36, dict(wobble=0.9))
            play([wrong], f"frame {k + 1} astray")
            undo()
            play(strokes[5:], f"frame {k + 1} smile")
        else:
            play(strokes, f"frame {k + 1}")
        if k < len(HOP) - 1:
            with seg("menu", "add drawing"):
                d.tap(*d.ADD_DRAWING, wait=0.8, look=(0.35, 0.75))


def colours():
    pick("FF8A3D", "blob")
    tool("fill")
    with seg("menu", "first frame"):
        d.tap(*bar("start"), wait=0.8)
    for k, (base, rx, ry) in enumerate(HOP):
        with seg("menu", f"fill {k + 1}"):
            d.tap(*at_page(CX + 0.1 * rx, base - 0.45 * ry), wait=0.55, look=(0.25, 0.5), r=4)
        if k < len(HOP) - 1:
            with seg("menu", "next frame"):
                d.tap(*bar("next"), wait=0.5, look=(0.15, 0.35))


def playback():
    with seg("menu", "flip"):
        for name in ["prev", "prev", "prev", "next", "next", "next"]:
            d.tap(*bar(name), wait=0.35, look=(0.12, 0.3))
    with seg("menu", "scrub"):
        y = d.bar_y(state["rows"]) + d.RULER_DY
        d.pen_drag((d.frame_x(8), y), (d.frame_x(1), y), 1.6, arc=0, hold_ms=150, wait=0.3)
        d.pen_drag((d.frame_x(1), y), (d.frame_x(8), y), 1.3, arc=0, hold_ms=100, wait=0.5)
    with seg("menu", "loop"):
        d.tap(*bar("onion"), wait=0.6)
        d.tap(*bar("loop"), wait=0.6)
        d.tap(*bar("play"), wait=2.6)
    with seg("menu", "playing"):
        # the timeline folded while it plays, for the whole canvas
        d.tap(d.FOLD_X, d.bar_y(state["rows"]), wait=0.4)
        state["rows"] = 0
        hold(5.5)
        d.tap(*bar("play"), wait=1.2)


STAGES = {"new": new_project, "background": background, "rows": rows, "lines": lines, "colours": colours,
          "playback": playback}

if __name__ == "__main__":
    out = sys.argv[1]
    try:
        for name in (sys.argv[2:] or list(STAGES)):
            t = time.time()
            STAGES[name]()
            print(f"{name}: {time.time() - t:.1f} s", flush=True)
    finally:
        with open(out, "w", encoding="utf-8") as f:
            json.dump({"t0": T0, "segments": LOG}, f, indent=1)
