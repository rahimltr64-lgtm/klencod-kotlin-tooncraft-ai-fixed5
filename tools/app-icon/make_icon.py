"""Writes every size of ToonCraft's app icon the apps, their installers and the repository use,
from one drawing. Needs Pillow. Run from anywhere:

    python tools/app-icon/make_icon.py
    python tools/app-icon/make_icon.py --tile TILE.png --foreground FOREGROUND.png \\
        [--monochrome MONOCHROME.png] [--background BACKGROUND.png | --background '#RRGGBB']

The app's icon, the narwhal, is written from its two pictures in assets/app-icon/source (the command
in assets/app-icon/SOURCE.md). With no inputs the script draws its old placeholder (`draw`: a ball
bouncing, its earlier places faint as onion skin shows them). Given pictures rendered elsewhere
(`rendered`), it takes them:
- `--tile`: the whole icon, square (1024 px), the mark on its ground; its corners are rounded here as
  the placeholder's tile is (the desktop, Windows, Linux and Mac icons are cut from it);
- `--foreground`: the mark alone on a clear ground, square (1024 px), placed as on the tile; its
  whole square is shrunk onto the adaptive icon's middle 66 units (which every launcher's shape keeps
  whole), the mark keeping its place on the tile, for the launcher's foreground layer (and the mark
  alone, `tooncraft-mark.png`);
- `--monochrome` (optional): the mark's silhouette, placed as the foreground; else the foreground's
  own shape; either way made solid white (themed launchers tint it);
- `--background` (optional): the launcher's background layer, a square picture out to every edge or
  one colour; else a fall from the tile's own colour near its top to that near its bottom.
Every file below follows, and the apps and packages pick them up from where they are.

`draw` paints the Android adaptive icon's whole square, 108 units across (launchers show about its
middle 72, cut round or rounded, and keep the middle 66 whole), as three layers: the background
(opaque, out to every edge), the foreground (the mark, clear round it) and the monochrome (the
mark's shape in white, which themed icons tint). The rest is cut from those: the tile the desktop
shows is the middle 72 units of the background and foreground together, on a rounded square.

Every layer is checked before anything is written (`check`), so that the icon shows on any
launcher: the background opaque to every edge, the mark inside the middle 66 units and standing out
from the background, and the monochrome solid (a themed launcher tints its shape alone, so a faint
part would all but vanish there): wherever the drawing gives it ink at all it is made whole white,
its edges kept smooth.

Writes:
- assets/app-icon/tooncraft-1024.png, tooncraft-512.png, tooncraft-256.png: the tile (the README;
  the Mac app's icon, made from the 1024 one by packaging/macos/icns.py; the desktop window's icon,
  the 256 one).
- assets/app-icon/tooncraft.ico: the tile at every size Windows shows (the .exe and its installer).
- assets/app-icon/hicolor/<n>x<n>/apps/tooncraft.png: the tile at the sizes Linux desktops look up
  for the app's menu entry and window (copied as they are into the packages' share/icons/).
- assets/app-icon/tooncraft-mark.png: the mark alone, clear round it, 1024 px across (for an About
  page, the project's page and the like).
- android/app/src/main/res/drawable-<density>dpi/ic_launcher_background.png,
  ic_launcher_foreground.png and ic_launcher_monochrome.png: the adaptive icon's layers (108 dp)
  at each density, which res/mipmap-anydpi/ic_launcher.xml puts together (the app's only launcher
  icon: from Android 8 every launcher, file manager and installer puts the adaptive icon together,
  and the app needs Android 9).

The same drawing always writes the same bytes, so running it again changes nothing in git.
"""

import argparse
import os

from PIL import Image, ImageChops, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
ICONS = os.path.join(ROOT, 'assets', 'app-icon')
RES = os.path.join(ROOT, 'android', 'app', 'src', 'main', 'res')

# The adaptive icon's square in units, the part of it the tile shows, and the pixels a unit is
# drawn at (shrunk after, which smooths every edge): the tile's 72 units are then 1,440 px, past
# the largest size written.
UNITS = 108
TILE_UNITS = 72
PX = 20
S = UNITS * PX
# the tile's corners, in units of its 72 (a fifth of its side and a little more)
TILE_RADIUS = 16

# Android's densities and their pixels a dp
DENSITIES = [('mdpi', 1), ('hdpi', 1.5), ('xhdpi', 2), ('xxhdpi', 3), ('xxxhdpi', 4)]
TILE_PNGS = (1024, 512, 256)
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
HICOLOR = (16, 24, 32, 48, 64, 128, 256, 512)
MARK = 1024


def u(v):
    """`v` units in pixels on the drawing."""
    return v * PX


def ellipse(layer, cx, cy, rx, ry, fill):
    """An ellipse round (`cx`, `cy`), its radii `rx` and `ry`, in units, on its own clear layer
    composited over `layer` (so a translucent fill blends with what is under it)."""
    shape = Image.new('RGBA', layer.size, (0, 0, 0, 0))
    ImageDraw.Draw(shape).ellipse((u(cx - rx), u(cy - ry), u(cx + rx), u(cy + ry)), fill=fill)
    layer.alpha_composite(shape)


def bar(layer, x0, x1, y, thick, fill):
    """A level bar with round ends from `x0` to `x1` at height `y`, `thick` across, in units."""
    shape = Image.new('RGBA', layer.size, (0, 0, 0, 0))
    ImageDraw.Draw(shape).rounded_rectangle(
        (u(x0), u(y - thick / 2), u(x1), u(y + thick / 2)), radius=u(thick / 2), fill=fill)
    layer.alpha_composite(shape)


# ---- the drawing ---------------------------------------------------------------------------------
# A placeholder, until the app's icon is chosen. Everything in units of the 108-unit square, the
# mark inside the middle 66 (within 33 of (54, 54)).

INK_TOP = (24, 24, 30)
INK_BOTTOM = (14, 14, 18)
BALL = (255, 138, 61)
GROUND = (88, 88, 104)
# the ball's three places, earliest first: its middle, radii and how strongly it shows (the two
# before the last faint, as onion skin shows the drawings before)
BALLS = [((36, 38), (8, 8), 0.28), ((50, 48), (8, 8), 0.55), ((64, 62.5), (11, 9), 1.0)]
GROUND_Y = 73


def draw():
    """The icon's three layers, each S x S (RGBA): background, foreground and monochrome."""
    background = Image.new('RGBA', (S, S))
    # a soft fall from a lighter ink at the top to a darker one at the bottom
    column = Image.new('RGBA', (1, S))
    for y in range(S):
        t = y / (S - 1)
        column.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(INK_TOP, INK_BOTTOM)) + (255,))
    background.paste(column.resize((S, S), Image.NEAREST))

    foreground = Image.new('RGBA', (S, S), (0, 0, 0, 0))
    bar(foreground, 38, 80, GROUND_Y, 3, GROUND + (255,))
    for (cx, cy), (rx, ry), strength in BALLS:
        ellipse(foreground, cx, cy, rx, ry, BALL + (round(255 * strength),))
    # the last ball's shine
    (cx, cy), (rx, ry), _ = BALLS[-1]
    ellipse(foreground, cx - rx * 0.38, cy - ry * 0.42, rx * 0.3, ry * 0.22, (255, 255, 255, 90))
    return background, foreground, solid(foreground)


# ---- pictures rendered elsewhere ------------------------------------------------------------------


def opened(path):
    """The picture at `path` (RGBA), refused unless it is square."""
    picture = Image.open(path).convert('RGBA')
    if picture.size[0] != picture.size[1]:
        raise SystemExit(f'{path} is {picture.size[0]} x {picture.size[1]}: it must be square')
    return picture


def onto_safe_zone(picture):
    """`picture` (square, placed as on the tile) on an S x S clear layer, its whole square shrunk onto
    the middle SAFE_UNITS units."""
    side = round(u(SAFE_UNITS))
    out = Image.new('RGBA', (S, S), (0, 0, 0, 0))
    out.paste(picture.resize((side, side), Image.LANCZOS), ((S - side) // 2, (S - side) // 2))
    return out


def tile_background(tile):
    """An S x S background falling from the tile's colour near its top to its colour near its bottom
    (each the mean over a band across its middle, clear pixels left out)."""
    w = tile.size[0]

    def band(y0, y1):
        crop = tile.crop((w * 3 // 10, y0, w * 7 // 10, y1))
        px = [p for p in crop.getdata() if p[3] >= 250]
        if not px:
            raise SystemExit('the tile is clear at its top or bottom: give a --background')
        return tuple(round(sum(p[i] for p in px) / len(px)) for i in range(3))

    top, bottom = band(w * 3 // 100, w * 7 // 100), band(w * 93 // 100, w * 97 // 100)
    column = Image.new('RGBA', (1, S))
    for y in range(S):
        t = y / (S - 1)
        column.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)) + (255,))
    return column.resize((S, S), Image.NEAREST)


def rendered(args):
    """The icon's three layers (each S x S), its tile and the mark alone from the pictures given (see
    the module's notes)."""
    tile = opened(args.tile)
    if tile.size[0] < 512:
        raise SystemExit(f'{args.tile} is {tile.size[0]} px across: give one of 512 px or more (1024)')
    mark = opened(args.foreground)
    foreground = onto_safe_zone(mark)
    shape = onto_safe_zone(opened(args.monochrome)) if args.monochrome else foreground
    if args.background is None:
        background = tile_background(tile)
    elif args.background.startswith('#') and len(args.background) == 7:
        rgb = tuple(int(args.background[i:i + 2], 16) for i in (1, 3, 5))
        background = Image.new('RGBA', (S, S), rgb + (255,))
    else:
        background = opened(args.background).resize((S, S), Image.LANCZOS)
    return background, foreground, solid(shape), rounded(tile), mark


# ---- the checks ----------------------------------------------------------------------------------

# A pixel of the mark is one with at least this much alpha; the monochrome is whole white wherever
# the mark's ink reaches this far (its smoothed edges, thinner, scaled up to the same share).
INK = 16
# The mark keeps inside the middle this many units, which every launcher's shape leaves whole, and
# within the circle the roundest shows (the middle 72 across).
SAFE_UNITS = 66
ROUND_UNITS = 72
# How far apart (0..255, by luminance) the mark's ink and the background under it must be on average.
CONTRAST = 60


def solid(layer):
    """`layer`'s shape whole white: full alpha wherever it has ink at all (its edges, under INK,
    scaled up to the same share of full)."""
    alpha = layer.getchannel('A').point(lambda a: 255 if a >= INK else round(a * 255 / INK))
    out = Image.new('RGBA', layer.size, (255, 255, 255, 0))
    out.putalpha(alpha)
    return out


def luminance(rgb):
    r, g, b = rgb[:3]
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def check(background, foreground, monochrome, tile=None):
    """The reasons the layers (and a tile given) aren't as every launcher needs them (none: they
    are)."""
    trouble = []
    if tile is not None:
        w = tile.size[0]
        if tile.getpixel((w // 2, w // 2))[3] < 255:
            trouble.append('the tile is not opaque in its middle')
    if background.getchannel('A').getextrema()[0] < 255:
        trouble.append('the background has clear pixels')
    box = foreground.getchannel('A').point(lambda a: 255 if a >= INK else 0).getbbox()
    if box is None:
        trouble.append('the foreground has no mark')
    else:
        lo, hi = u((UNITS - SAFE_UNITS) / 2), u((UNITS + SAFE_UNITS) / 2)
        if box[0] < lo or box[1] < lo or box[2] > hi or box[3] > hi:
            trouble.append(f'the mark {box} reaches past the middle {SAFE_UNITS} units ({lo}..{hi})')
        # whole on a round launcher: no ink past the circle it shows (every half unit)
        reach, mid = u(ROUND_UNITS / 2), S / 2
        alpha = foreground.getchannel('A')
        for y in range(box[1], box[3], PX // 2):
            for x in range(box[0], box[2], PX // 2):
                if alpha.getpixel((x, y)) >= INK and (x + 0.5 - mid) ** 2 + (y + 0.5 - mid) ** 2 > reach ** 2:
                    trouble.append(f'the mark reaches past the middle {ROUND_UNITS} units\' circle at ({x}, {y})')
                    break
            else:
                continue
            break
        # the mark's ink against the background under it (every half unit)
        diff, count = 0.0, 0
        for y in range(box[1], box[3], PX // 2):
            for x in range(box[0], box[2], PX // 2):
                f = foreground.getpixel((x, y))
                if f[3] >= 128:
                    diff += abs(luminance(f) - luminance(background.getpixel((x, y))))
                    count += 1
        if count and diff / count < CONTRAST:
            trouble.append(f'the mark stands out from the background by {diff / count:.0f} on average')
    mono = monochrome.getchannel('A')
    if mono.getbbox() is None:
        trouble.append('the monochrome is empty')
    # solid: wherever the mark has ink the monochrome is whole, nowhere faint
    faint = sum(1 for f, m in zip(foreground.getchannel('A').getdata(), mono.getdata()) if f >= INK and m < 255)
    if faint:
        trouble.append(f'the monochrome is faint at {faint} pixels where the mark has ink')
    if any(p[:3] != (255, 255, 255) for p in monochrome.getdata() if p[3] > 0):
        trouble.append('the monochrome is not white')
    return trouble


# ---- the files -----------------------------------------------------------------------------------


def middle(layer):
    """The tile's part of a layer: its middle TILE_UNITS of UNITS."""
    edge = (UNITS - TILE_UNITS) // 2 * PX
    return layer.crop((edge, edge, S - edge, S - edge))


def rounded(picture):
    """`picture` cut to the tile's rounded square (its corners TILE_RADIUS of TILE_UNITS)."""
    side = picture.size[0]
    mask = Image.new('L', (side, side), 0)
    radius = side * TILE_RADIUS / TILE_UNITS
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, side - 1, side - 1), radius=radius, fill=255)
    out = picture.copy()
    out.putalpha(ImageChops.multiply(picture.getchannel('A'), mask))
    return out


def save(image, path, size):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    image.resize((size, size), Image.LANCZOS).save(path, optimize=True)
    return os.path.relpath(path, ROOT).replace(os.sep, '/')


def main():
    parser = argparse.ArgumentParser(description='Writes every size of the app icon (see the notes at the top).')
    parser.add_argument('--tile', help='the whole icon, square, the tile with the mark (1024 px)')
    parser.add_argument('--foreground', help='the mark alone on a clear ground, square (1024 px)')
    parser.add_argument('--monochrome', help="the mark's silhouette (else the foreground's shape)")
    parser.add_argument('--background', help="the launcher's background: a square picture or '#RRGGBB'")
    args = parser.parse_args()
    if bool(args.tile) != bool(args.foreground):
        parser.error('--tile and --foreground go together')
    if not args.tile and (args.monochrome or args.background):
        parser.error('--monochrome and --background go with --tile and --foreground')
    if args.tile:
        background, foreground, monochrome, tile, mark = rendered(args)
    else:
        background, foreground, monochrome = draw()
        whole = background.copy()
        whole.alpha_composite(foreground)
        tile = rounded(middle(whole))
        mark = middle(foreground)
    trouble = check(background, foreground, monochrome, tile)
    if trouble:
        raise SystemExit('the icon is not fit for every launcher: ' + '; '.join(trouble))
    written = []

    for size in TILE_PNGS:
        written.append(save(tile, os.path.join(ICONS, f'tooncraft-{size}.png'), size))
    ico = os.path.join(ICONS, 'tooncraft.ico')
    tile.resize((256, 256), Image.LANCZOS).save(ico, sizes=[(n, n) for n in ICO_SIZES])
    written.append(os.path.relpath(ico, ROOT).replace(os.sep, '/'))
    for size in HICOLOR:
        written.append(save(tile, os.path.join(ICONS, 'hicolor', f'{size}x{size}', 'apps', 'tooncraft.png'), size))
    written.append(save(mark, os.path.join(ICONS, 'tooncraft-mark.png'), MARK))

    for bucket, scale in DENSITIES:
        size = round(UNITS * scale)
        for name, layer in (('background', background), ('foreground', foreground), ('monochrome', monochrome)):
            written.append(save(layer, os.path.join(RES, f'drawable-{bucket}', f'ic_launcher_{name}.png'), size))

    for path in written:
        print('wrote', path)


if __name__ == '__main__':
    main()
