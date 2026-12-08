"""Drives ToonCraft on a tablet (landscape, 2560 x 1600) for the showcase: adb taps for buttons,
and pen strokes and drags with pressure through a virtual HID pen (penhid.py, Android's `hid`).
The positions are measured on a Lenovo Legion Tab; set ANDROID_SERIAL to pick the device.
"""
import os
import re
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.dont_write_bytecode = True
# the pen scripts are written here before they are pushed to the tablet
WORK = os.path.join(tempfile.gettempdir(), "tooncraft-showcase")
os.makedirs(WORK, exist_ok=True)
import human  # noqa: E402
from penhid import Script  # noqa: E402

ADB = os.environ.get("ADB", "adb")
SERIAL = os.environ.get("ANDROID_SERIAL")
REMOTE = os.environ.get("SHOWCASE_DIR", "/data/local/tmp/showcase")
W, H = 2560, 1600


# How the virtual pen's axes lie on the landscape screen. The tablet takes it as an external
# device and lays it on the screen one way or the other turned half round (it has changed between
# runs), so `calibrate` finds out at the start of each run.
PEN_TURNED = {"value": False}


def screen_to_pen(x, y):
    """A screen point as the digitizer's (X, Y), each 0..1."""
    if PEN_TURNED["value"]:
        return y / H, 1.0 - x / W
    return 1.0 - y / H, x / W


def adb(*args, check=True):
    pre = [ADB] + (["-s", SERIAL] if SERIAL else [])
    return subprocess.run(pre + list(args), check=check, capture_output=True, text=True).stdout


def sh(cmd):
    return adb("shell", cmd)


def tap(x, y, wait=0.5, look=(0.2, 0.55), r=6):
    """A person's tap: a moment to find the button, then a short press near its middle."""
    time.sleep(human.pause(*look))
    jx, jy = human.jitter(x, y, r)
    sh(f"input swipe {int(jx)} {int(jy)} {int(jx)} {int(jy)} {int(human.rng.uniform(55, 110))}")
    time.sleep(wait)


def key(*codes, wait=0.4):
    sh("input keycombination " + " ".join(codes) if len(codes) > 1 else f"input keyevent {codes[0]}")
    time.sleep(wait)


def type_text(text, wait=0.4):
    """Types `text` a letter at a time, at a typing pace."""
    for ch in text:
        sh(f"input text {ch}")
        time.sleep(human.rng.uniform(0.08, 0.22))
    time.sleep(wait)


class Pen:
    """Collects pen strokes in screen pixels, then plays them in one `hid` run."""

    def __init__(self):
        self.s = Script(map_xy=screen_to_pen)

    def stroke(self, pts, dts=None, hover_ms=None, step_ms=8):
        self.s.stroke(pts, step_ms, dts=dts, hover_ms=hover_ms)
        return self

    def pause(self, ms):
        self.s.delay(ms)
        return self

    def play(self, name="pen"):
        local = os.path.join(WORK, f"{name}.json")
        self.s.write(local)
        adb("push", local, f"{REMOTE}/{name}.json")
        sh(f"hid {REMOTE}/{name}.json")


def pen_drag(a, b, seconds=0.8, arc=0.0, hold_ms=120, wait=0.4):
    """A drag with the pen (a slider's thumb, the colour square, the timeline): eased, bowed a
    little, held a moment at the start so the control takes it."""
    pts, dts = human.drag_path(a, b, seconds, arc)
    pts = [pts[0]] * max(1, hold_ms // 12) + pts
    dts = [12] * max(1, hold_ms // 12) + dts
    Pen().stroke(pts, dts=dts, hover_ms=int(human.rng.uniform(90, 200))).play("drag")
    time.sleep(wait)


def ui():
    """The screen's interface tree, as uiautomator dumps it."""
    for _ in range(3):
        out = sh(f"uiautomator dump {REMOTE}/u.xml >/dev/null 2>&1; cat {REMOTE}/u.xml")
        if "<hierarchy" in out:
            return out
        time.sleep(0.4)
    return ""


def wait_for(text, tries=4, gap=0.5):
    """The centre of the node whose text is `text`, looked for a few times while the screen
    settles, or None."""
    for _ in range(tries):
        at = find(text)
        if at:
            return at
        time.sleep(gap)
    return None


def find(text, tree=None):
    """The centre of the first node whose text is `text`, or None."""
    m = re.search(r'text="' + re.escape(text) + r'"[^>]*?bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', tree or ui())
    if not m:
        return None
    x0, y0, x1, y1 = map(int, m.groups())
    return (x0 + x1) // 2, (y0 + y1) // 2


# --- the interface, in screen pixels -------------------------------------------------------------

TOOLS = {"pointer": 158, "selection": 265, "brush": 371, "eraser": 477, "smudge": 587, "fill": 688,
         "pipette": 797, "text": 902, "path": 1008}
TOOL_X = 52
COLOUR, LAYERS, PROPERTIES = (2506, 158), (2506, 266), (2506, 371)
UNDO, REDO = (2506, 881), (2506, 987)
SIZE_TRACK = (1474, 1911, 52)                     # x from (smallest), x to (largest), y
OPACITY_TRACK = (1976, 2413, 52)
PROJECTS, LIBRARY, ACTIONS = (119, 53), (303, 53), (483, 53)
NEW_PROJECT = (2506, 52)                          # the projects screen's "+"

# the bar under the canvas: its y with the timeline folded (0), or open over 2 or 3 rows (the
# Background row counted); each row more moves it up by a row's height
BAR_FOLDED = 1546
BAR_OPEN_3 = 1071
ROW_H = 106
# its buttons: the previous and next frame, the onion skin, the loop, the start, play, the end
BAR_X = {"prev": 52, "next": 158, "onion": 612, "loop": 719, "start": 1173, "play": 1282, "end": 1386}


def bar_y(rows):
    return BAR_FOLDED if rows == 0 else BAR_OPEN_3 + ROW_H * (3 - rows)


# the timeline open: the frame ruler and the rows sit under the bar; frame k's column. Folded, its
# button shares the screen's corner with the tablet's pen button, so it is opened by its key (T
# with Alt); open, its button sits at the bar's right end.
FOLD_X = 2506
RULER_DY = 85
ROW0_DY = 170
CELL_W = 170
CELL_X0 = 554
TIMELINE_BUTTONS_Y = 1554
ADD_ROW = (46, 1554)
ADD_DRAWING = (1931, 1554)
EXTEND = (2443, 1554)


def frame_x(k):
    return CELL_X0 + CELL_W * (k - 1)


# --- the canvas: 1920 x 1080 projects, fitted above the bar ----------------------------------------

PROJECT = (1920, 1080)
AREA_TOP = 104       # the canvas's area runs from under the top bar to just above the bar
AREA_GAP = 53
MARGIN = 108         # and the page sits this far inside it, top and bottom


def canvas_rect(rows=0):
    """The page's rectangle on the screen with the timeline folded (0) or open over `rows`."""
    top, bottom = AREA_TOP, bar_y(rows) - AREA_GAP
    h = bottom - top - 2 * MARGIN
    w = h * PROJECT[0] / PROJECT[1]
    cy = (top + bottom) / 2
    return 1280 - w / 2, cy - h / 2, 1280 + w / 2, cy + h / 2


def cv(x, y, rows=0):
    """A point on the page (project pixels) as a point on the screen."""
    x0, y0, x1, y1 = canvas_rect(rows)
    return x0 + x * (x1 - x0) / PROJECT[0], y0 + y * (y1 - y0) / PROJECT[1]


def cvp(path, rows=0):
    """A page path [(x, y, p)] on the screen."""
    return [(*cv(x, y, rows), p) for x, y, p in path]


# the colour popover: the square's thumb runs over the whole square, the hue thumb inside the strip
SV = (1574, 2382, 190, 862)        # x from (grey) to (full), y top (bright) to (dark)
HUE = (1594, 2362, 914)            # the hue thumb: x from (red) to (red again), y
SWATCH = (1616, 116)               # the current colour
BASIC_Y = 1256                     # the Basic palette's first row; its swatches across


def basic_x(i):
    return 1614 + 80.8 * i


def hue_x(h):
    x0, x1, _ = HUE
    return x0 + (x1 - x0) * (h % 360) / 360


def sv_xy(s, v, inset=0.0):
    """A colour's place in the square; with `inset`, kept that many px inside its edges (a press
    on the very edge can miss the square)."""
    x0, x1, y0, y1 = SV
    x, y = x0 + s * (x1 - x0), y0 + (1 - v) * (y1 - y0)
    return min(max(x, x0 + inset), x1 - inset), min(max(y, y0 + inset), y1 - inset)


# --- reading the screen -------------------------------------------------------------------------

P3_TO_SRGB = ((1.2249, -0.2247, 0.0), (-0.0420, 1.0419, 0.0), (-0.0197, -0.0786, 1.0979))


def capture():
    """The screen as a PIL image (the tablet's captures hold Display P3 values)."""
    import io

    from PIL import Image
    pre = [ADB] + (["-s", SERIAL] if SERIAL else [])
    png = subprocess.run(pre + ["exec-out", "screencap", "-p"], check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGB")


def p3_to_srgb(c):
    def dec(v):
        return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4

    def enc(v):
        v = min(1.0, max(0.0, v))
        return v * 12.92 if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055

    lin = [dec(v / 255) for v in c]
    return tuple(enc(sum(m * l for m, l in zip(row, lin))) for row in P3_TO_SRGB)


def current_colour():
    """The colour popover's current colour (its swatch, top left) as (hue degrees, s, v)."""
    import colorsys
    h, s, v = colorsys.rgb_to_hsv(*p3_to_srgb(capture().getpixel(SWATCH)))
    return h * 360, s, v


def thumb_x(track, im=None):
    """Where a top-bar slider's thumb is: the middle of the bright run just above the track,
    where only the thumb's disc reaches."""
    x0, x1, y = track
    im = im or capture()
    lit = [x for x in range(x0 - 30, x1 + 30) if sum(im.getpixel((x, y - 16))) > 600]
    return (lit[0] + lit[-1]) / 2 if lit else (x0 + x1) / 2


def calibrate(at, undo_at):
    """Finds which way round the pen lies: a short stroke at `at` (a point on the page whose
    half-turned twin falls on empty ground beside it), then a look at whether it drew there; the
    stroke is undone. Needs the brush in hand and an empty page."""
    x, y = at
    PEN_TURNED["value"] = False
    before = capture().crop((int(x) - 40, int(y) - 20, int(x) + 40, int(y) + 20))
    Pen().stroke([(x - 25 + i * 2.5, y, 0.8) for i in range(21)], step_ms=10, hover_ms=120).play("calib")
    time.sleep(0.6)
    after = capture().crop((int(x) - 40, int(y) - 20, int(x) + 40, int(y) + 20))
    changed = sum(abs(a - b) for pa, pb in zip(before.getdata(), after.getdata()) for a, b in zip(pa, pb))
    PEN_TURNED["value"] = changed < 2000
    sh(f"input tap {int(undo_at[0])} {int(undo_at[1])}")
    time.sleep(0.6)
    return PEN_TURNED["value"]
