"""Records the take: turns on the screen's touch dots (so each tap shows), starts screenrecord on
the tablet, animates Hop with animate_hop (which logs each span), stops the recording and pulls it,
writes the log with the recording's start time on the same clock, and puts the touch dots back as
they were.

usage: python -I record_take.py <out dir>
"""
import json
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drive as d  # noqa: E402

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
touches = d.sh("settings get system show_touches").strip()
d.sh("settings put system show_touches 1")
d.sh(f"rm -f {d.REMOTE}/take.mp4")
pre = [d.ADB] + (["-s", d.SERIAL] if d.SERIAL else [])
rec = subprocess.Popen(pre + ["shell", "screenrecord", "--size", "1920x1200", "--bit-rate", "16M",
                              "--time-limit", "0", f"{d.REMOTE}/take.mp4"])
rec_start = time.time()
time.sleep(2.0)
import animate_hop as a  # noqa: E402  (its clock starts here)

try:
    for name in a.STAGES:
        t = time.time()
        a.STAGES[name]()
        print(f"{name}: {time.time() - t:.1f} s", flush=True)
finally:
    time.sleep(1.5)
    d.sh("pkill -INT screenrecord")
    rec.wait(timeout=30)
    time.sleep(2.0)
    d.adb("pull", f"{d.REMOTE}/take.mp4", os.path.join(out, "take.mp4"))
    with open(os.path.join(out, "take.json"), "w", encoding="utf-8") as f:
        json.dump({"rec_start": rec_start, "t0": a.T0, "segments": a.LOG}, f, indent=1)
    if touches in ("", "null", "0"):
        d.sh("settings put system show_touches 0; settings delete system show_touches")
    else:
        d.sh(f"settings put system show_touches {touches}")
    print("saved", flush=True)
