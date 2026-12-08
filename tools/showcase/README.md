# The showcase

The README's demo (`docs/images/demo.webp`, `demo.mp4`) was made with these scripts on a Lenovo
Legion Tab (2560 x 1600, held sideways), with ToonCraft open on its projects screen. The screenshots
are screen captures of the project it made, turned into sRGB JPEGs by `to_srgb.py`.

- `penhid.py`: a virtual pen digitizer (tip, in range, X, Y and 12-bit pressure) for Android's `hid`
  shell command, and scripts of pen strokes with real timing.
- `drive.py`: the interface's places (measured on the tablet), taps by adb with a moment's look
  first, pen strokes and drags in screen pixels, the page's place on the screen with the timeline
  folded or open, and the pen's way round found at the start (`calibrate`).
- `human.py`: strokes as a hand makes them: eased speed with small changes of pace, a slight
  wobble, a little overshoot, pressure that rises and falls, lines cut into overlapping pieces, and
  pauses of varied length between moves.
- `animate_hop.py`: animates *Hop* from a new project at a person's pace: a background of hills, a
  sun and a sky; a blob drawn a frame at a time over the onion skin, with two lines drawn wrong and
  undone; a colour pass with the fill; then the frames flipped through, scrubbed and played. It
  logs each span as menu or drawing.
- `record_take.py`: records a take (screenrecord, with the screen's touch dots on so each tap
  shows) while `animate_hop.py` animates, with its log.
- `edit_take.py`: plays each logged span at its own speed (menus near real time, drawing about
  2.5x, the idle time cut down), turns P3 into sRGB, and joins them into the full video and a faster
  one for the WebP, where the playback stays at its own speed.
- `to_srgb.py`: the tablet's captures hold Display P3 values; this makes sRGB JPEGs for the web.

```sh
export ANDROID_SERIAL=<the tablet>
python record_take.py take                 # take/take.mp4 and take/take.json
python edit_take.py take 0 edit 1.6        # edit/demo_full.mp4 and edit/demo_fast.mp4
ffmpeg -i edit/demo_fast.mp4 -vf "fps=12,scale=960:-1:flags=lanczos" -c:v libwebp_anim -loop 0 -q:v 62 -compression_level 6 demo.webp
```

Notes from making it: the tablet lays the virtual pen on the screen one way or the other turned
half round, so a run finds out first (a short stroke, looked for, then undone); the timeline's
button shares the screen's corner with Lenovo's floating pen button when the timeline is folded,
so the timeline is opened by its key (T with Alt) and kept open; a press on the very edge of the
colour square misses it, so drags start a little inside; a tap on the brush already chosen opens
its menu; a fill needs a closed outline; and a tap on the frame ruler at the frame already shown opens
the ruler's menu, so the bar's start button takes the playhead back to frame 1.
