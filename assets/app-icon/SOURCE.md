# App icon

The app icon is the narwhal: a white narwhal with a glowing rainbow tusk on a #141414 tile,
drawn for ToonCraft by **drones14s** ([Instagram](https://www.instagram.com/drones14s/),
[TikTok](https://www.tiktok.com/@drones.14s)) and given to the project as its icon. Its two
pictures, `source/narwhal-tile.png` (the whole icon, square) and `source/narwhal-clear.png` (the
narwhal alone on a clear ground, placed as on the tile), both 1024 px, were made from the artist's
picture by taking out its flat ground. Every other file here and the Android launcher's layers
(`android/app/src/main/res/drawable-*dpi/ic_launcher_{background,foreground,monochrome}.png`) are
written from them by
[`tools/app-icon/make_icon.py`](../../tools/app-icon/make_icon.py) (Pillow):

```
python tools/app-icon/make_icon.py --tile assets/app-icon/source/narwhal-tile.png \
    --foreground assets/app-icon/source/narwhal-clear.png \n    --monochrome assets/app-icon/source/narwhal-mono.png --background '#141414'
```

Its inputs, all square, 1024 px:

- `--tile`: the whole icon, the mark on its ground (its corners are rounded by the script); the
  desktop, Windows, Linux and Mac icons are cut from it.
- `--foreground`: the mark alone on a clear ground, placed as on the tile; its whole square is shrunk
  onto the middle 66 of the adaptive icon's 108 units (every launcher's shape keeps that whole), so
  the mark keeps its place, for the launcher's foreground (and `tooncraft-mark.png`).
- `--monochrome` (optional): the mark's silhouette for themed launchers, placed as the foreground;
  without it, the foreground's own shape. The narwhal's is `source/narwhal-mono.png`: every pixel
  with any ink, the tusk's glow included, grown by 3 px so it stays whole at every launcher size. Either way it is made solid white.
- `--background` (optional): the launcher's background, a square picture to every edge or one
  colour (the narwhal's: the tile's #141414); without it, a fall from the tile's colour near its
  top to its colour near its bottom.

The script checks every layer before it writes anything (the background opaque to every edge, the
mark inside the middle 66 units and the circle a round launcher shows, standing out from the
background, the monochrome solid white). Run with no inputs, it draws its old placeholder (a ball
bouncing on an ink tile) instead.

| File | Used by |
|---|---|
| `tooncraft-1024.png` | the Mac app's icon (`packaging/macos/icns.py`) |
| `tooncraft-512.png` | the README |
| `tooncraft-256.png` | the desktop app's window icon |
| `tooncraft.ico` | the Windows `.exe` (`desktop/build.rs`) and its installer (`packaging/windows`) |
| `hicolor/<n>x<n>/apps/tooncraft.png` | the Linux packages' menu entry and window (`packaging/linux`) |
| `tooncraft-mark.png` | the mark alone, clear round it, for an About page or the project's page |

The Android app doesn't ship this folder (its assets leave out `app-icon`); its launcher icon is
the adaptive icon in `res/`, its middle 72 dp the tile shown here, its monochrome layer (which themed
launchers tint) the mark's shape made solid; the script checks every layer before it writes them.
