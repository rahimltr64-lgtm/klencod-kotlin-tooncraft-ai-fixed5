"""Cuts the take into the README's videos: each logged span played at its own speed (menus close
to real time so they can be read, repeats a little faster, drawing about 2.5x, the idle time
between spans cut down), the take's P3 colours made sRGB, the spans joined into the full MP4; and
the same spans again a further `faster` times quicker for the animated WebP, except the playback,
which always runs at its own speed so the animation is seen as it is. Where the screen holds still
inside a span (the script reading the screen), a moment is kept and the rest goes by quickly.

The video starts once the New Project sheet is open (the projects screen behind it is not shown),
and the setup spans (the pen's calibration) are cut out.

usage: python -I edit_take.py <take dir> <offset s> <out dir> [faster]
"""
import json
import os
import subprocess
import sys

take, offset, out = sys.argv[1], float(sys.argv[2]), sys.argv[3]
faster = float(sys.argv[4]) if len(sys.argv) > 4 else 1.6
os.makedirs(out, exist_ok=True)
j = json.load(open(os.path.join(take, "take.json"), encoding="utf-8"))
# the log's clock against the video's: the log starts when animate_hop was imported
shift = j["t0"] - j["rec_start"] + offset
segs = sorted(j["segments"], key=lambda s: s["start"])
seen = {}
REAL = ("playing", "loop")


def speed(s):
    kind, label = s["kind"], s["label"]
    if kind == "draw":
        return 2.5
    family = label.split(" ")[0]
    n = seen.get(family, 0)
    seen[family] = n + 1
    if label in REAL:
        return 1.0
    if family == "colour":
        return 1.3 if n < 2 else 2.0
    if family == "brush":
        return 1.3
    if family in ("next", "fill", "first"):
        return 1.6 if n < 2 else 2.4
    if family in ("name", "fps", "create", "timeline", "add", "hold", "pick", "onion", "scrub", "flip"):
        return 1.2
    if family == "undo":
        return 1.0
    return 1.5


plan = []
t = None
for s in segs:
    if s["label"] == "new project":
        continue
    a, b = s["start"] + shift, s["end"] + shift
    if s["kind"] == "setup":
        # cut out whole (the pen's calibration): the next span follows straight on
        t = b
        continue
    if t is None:
        t = a
    if a > t + 0.05:
        plan.append((t, a, 6.0, "idle"))
    plan.append((max(a, t), b, speed(s), s["label"]))
    t = b
plan.append((t, t + 1.5, 1.0, "end hold"))

# The screen held still inside a span (the script reading the screen, waiting on a menu): past a
# moment to take it in, the rest goes by quickly. Each frame's change is measured on a small grey
# copy of the take.
FPS_PROBE = 20
STILL_KEEP = 0.6     # a still screen kept at the span's own speed this long
STILL_SPEED = 8.0    # and the rest of it this many times faster


def changes():
    w, h = 96, 60
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", os.path.join(take, "take.mp4"), "-vf",
                          f"fps={FPS_PROBE},scale={w}:{h},format=gray", "-f", "rawvideo", "-"],
                         check=True, capture_output=True).stdout
    n = len(raw) // (w * h)
    out, prev = [], None
    for i in range(n):
        frame = raw[i * w * h:(i + 1) * w * h]
        out.append(0 if prev is None else sum(abs(a - b) for a, b in zip(frame[::7], prev[::7])))
        prev = frame
    return out


diff = changes()


def still(t):
    i = int(t * FPS_PROBE)
    return 0 <= i < len(diff) and diff[i] < 40


def split(a, b, sp, label):
    """A span cut where the screen holds still for long: its still tails sped up."""
    if label in REAL or label == "end hold" or label == "idle":
        return [(a, b, sp, label)]
    out, t, run0 = [], a, None
    step = 1 / FPS_PROBE
    x = a
    while x < b:
        if still(x):
            run0 = x if run0 is None else run0
        else:
            if run0 is not None and x - run0 > STILL_KEEP + 0.2:
                cut0 = run0 + STILL_KEEP
                out.append((t, cut0, sp, label))
                out.append((cut0, x, max(sp, STILL_SPEED), label + " (still)"))
                t = x
            run0 = None
        x += step
    if run0 is not None and b - run0 > STILL_KEEP + 0.2:
        out.append((t, run0 + STILL_KEEP, sp, label))
        out.append((run0 + STILL_KEEP, b, max(sp, STILL_SPEED), label + " (still)"))
    else:
        out.append((t, b, sp, label))
    return out


plan = [piece for span in plan for piece in split(*span)]

colour = "colorspace=all=bt709:iprimaries=smpte432:itrc=srgb:ispace=bt709:irange=tv"


# The take at a constant 30 frames a second, in sRGB and at the video's size, once: screenrecord
# writes a frame only when the screen changes, and a cut of that would run on to its next frame.
cfr = os.path.join(out, "cfr.mp4")
if not os.path.exists(cfr):
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", os.path.join(take, "take.mp4"),
                    "-vf", f"fps=30,{colour},scale=1600:1000:flags=lanczos,format=yuv420p",
                    "-an", "-c:v", "libx264", "-crf", "14", "-preset", "veryfast", "-g", "15", cfr], check=True)


def cut(name, factor):
    parts = []
    for i, (a, b, sp, label) in enumerate(plan):
        sp = sp if label in REAL or label == "end hold" else sp * factor
        if (b - a) / sp < 0.05:
            continue
        part = os.path.join(out, f"{name}_{i:03d}.mp4")
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", f"{a:.3f}", "-to", f"{b:.3f}", "-i", cfr,
                        "-vf", f"setpts=(PTS-STARTPTS)/{sp},fps=30,format=yuv420p",
                        "-an", "-c:v", "libx264", "-crf", "16", "-preset", "veryfast", part], check=True)
        parts.append(part)
    listing = os.path.join(out, f"{name}.txt")
    with open(listing, "w", encoding="utf-8") as f:
        for p in parts:
            f.write(f"file '{os.path.abspath(p)}'\n")
    joined = os.path.join(out, f"{name}.mp4")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", listing,
                    "-c:v", "libx264", "-crf", "23", "-preset", "slow", "-pix_fmt", "yuv420p", "-movflags", "+faststart", joined],
                   check=True)
    for p in parts:
        os.remove(p)
    total = sum((b - a) / (sp if label in REAL or label == "end hold" else sp * factor) for a, b, sp, label in plan)
    print(name, "about", round(total, 1), "s")


cut("demo_full", 1.0)
cut("demo_fast", faster)
