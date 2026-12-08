"""The panels' and pages' icons: the projects screen, the brush library and editor, the colour picker,
the menus' actions, Settings and Export."""

import math

from shapely.geometry import Polygon

from shapes import (U, arc_points, arrow, capsule, cut, diagonal, disc, ellipse, frame, head, icon, knock, line, poly,
                    pt, rbox, ring, taper, tri, turn)


@icon('Grid', idea='four solid squares, two by two')
def grid(w):
    s, g = 8.0, 2.6
    a, b = 3.7, 3.7 + s + g
    return U(*[rbox(x, y, x + s, y + s, 1.6) for x in (a, b) for y in (a, b)])


@icon('List', idea='three rows, each a small square and a bar')
def list_(w):
    out = []
    for y in (5, 12, 19):
        out.append(rbox(2.6, y - 2.2, 7, y + 2.2, 0.8))
        out.append(capsule((10.6, y), (21.4, y), w * 1.2))
    return U(*out)


def folder(x0, y0, x1, y1, tab_right=False):
    """A solid folder: its back with a tab up at the left (or right), the front over it."""
    tw = (x1 - x0) * 0.42
    lip = 2.4
    if tab_right:
        back = poly([(x1, y0 + lip), (x1, y0), (x1 - tw + 1.0, y0), (x1 - tw - 1.4, y0 + lip)], 0.6)
    else:
        back = poly([(x0, y0 + lip), (x0, y0), (x0 + tw - 1.0, y0), (x0 + tw + 1.4, y0 + lip)], 0.6)
    return U(back, rbox(x0, y0 + lip - 0.6, x1, y1, 1.4))


@icon('AddFolder', idea='a folder with a plus cut out of its front')
def add_folder(w):
    plus = U(capsule((12, 10.4), (12, 17.6), 1.6), capsule((8.4, 14), (15.6, 14), 1.6))
    return cut(folder(2.5, 4.5, 21.5, 20.5), plus, gap=0.0)


@icon('Search', idea='a magnifying glass: a ring and a heavier handle down to the right')
def search(w):
    return U(ring(10, 10, 6.4, w), capsule((14.8, 14.8), (20.6, 20.6), w * 1.7))


# the projects grid's folder, back and front drawn to the cell's measured proportions (40 by 31.5
# with the tab, the front 24.25 tall)
FOLDER_K = 24 / 50


@icon('FolderBack', idea='a folder\'s back, its tab up at the left with a sloping edge')
def folder_back(w):
    k = FOLDER_K
    tab = poly([(5 * k, 12.6 * k), (5 * k, 9.25 * k), (16.5 * k, 9.25 * k), (20.6 * k, 12.6 * k)], 0.5)
    body = rbox(5 * k, 12.0 * k, 45 * k, 40.75 * k, 1.6 * k)
    return U(tab, body)


@icon('FolderFront', idea='a folder\'s front, a rounded panel')
def folder_front(w):
    k = FOLDER_K
    return rbox(5 * k, 16.5 * k, 45 * k, 40.75 * k, 1.6 * k)


@icon('Damaged', idea='a page, its corner folded, a jagged crack cut down through it')
def damaged(w):
    page = poly([(4.5, 2.5), (14.6, 2.5), (19.5, 7.4), (19.5, 21.5), (4.5, 21.5)], 1.0)
    fold = Polygon([(13.6, 2), (20, 2), (20, 8.4), (13.6, 8.4)])
    corner = poly([(15.4, 3.2), (18.8, 6.6), (15.4, 6.6)], 0.3)
    crack = line([(9.6, 2.0), (12.2, 7.2), (9.0, 11.6), (12.8, 15.6), (10.4, 22.0)], 1.5, cap='flat')
    return U(cut(page, fold, crack, gap=0.0), corner.difference(crack.buffer(0.1)))


@icon('CollectionPencil', idea='a pencil on the diagonal: its point, a band, its body and an eraser')
def collection_pencil(w):
    tip = cut(tri((0, 0), (5.2, -2.7), (5.2, 2.7), 0.3), Polygon([(-1, -3), (1.9, -3), (1.9, 3), (-1, 3)]), gap=0.0)
    lead = tri((0, 0), (1.7, -0.9), (1.7, 0.9), 0.15)
    body = rbox(5.9, -2.7, 19.6, 2.7, 0.4)
    eraser = rbox(20.4, -2.7, 24.6, 2.7, 1.2)
    return diagonal(U(tip, lead, body, eraser), (2.0, 22.0))


@icon('CollectionNib', idea='an ink bottle, a label cut across it, a drop beside its neck')
def collection_nib(w):
    bottle = rbox(3.5, 10, 17.5, 21.5, 2.6)
    neck = rbox(7.2, 5.5, 13.8, 10.6, 0.7)
    label = rbox(6.4, 14, 14.6, 17.6, 0.5)
    drop = U(disc(19.6, 9.0, 2.1), tri((17.6, 8.4), (21.6, 8.4), (19.6, 3.6), 0.2))
    return U(cut(U(bottle, neck), label, gap=0.0), drop)


@icon('CollectionBrush', idea='a round brush on the diagonal, its bristles swelling to a point')
def collection_brush(w):
    bristles = U(disc(4.6, 0, 2.7), tri((0, 0), (4.6, -2.7), (4.6, 2.7), 0.2), rbox(4.6, -2.7, 7.4, 2.7, 0.3))
    ferrule = rbox(8.2, -2.4, 11.8, 2.4, 0.4)
    handle = taper((12.6, 0), (25.6, 0), 1.7, 1.0)
    return diagonal(U(bristles, ferrule, handle), (1.8, 22.2))


@icon('CollectionVector', idea='a bold wave, round at its ends')
def collection_vector(w):
    pts = [(3 + 18 * t, 12 - 6.2 * math.sin(2 * math.pi * t)) for t in [i / 48 for i in range(49)]]
    return line(pts, max(w * 1.6, 2.4))


@icon('CollectionTexture', idea='a tile cut through by diagonal hatching')
def collection_texture(w):
    tile = rbox(3, 3, 21, 21, 2.2)
    stripes = [capsule((d - 20, 20 + 0), (d, 0), 0.01) for d in range(4, 46, 4)]
    return cut(tile, *stripes, gap=0.65)


@icon('TabStroke', idea='a stroke\'s dabs: dots in a row along a wave')
def tab_stroke(w):
    return U(*[disc(3.2 + 17.6 * t, 12 - 5.6 * math.sin(2 * math.pi * t), 1.75) for t in [k / 7 for k in range(8)]])


@icon('TabShape', idea='a circle, a square and a triangle')
def tab_shape(w):
    return U(disc(7.2, 7.4, 4.6), rbox(13.2, 3, 21.4, 11.2, 1.0), tri((5.6, 21.2), (12, 13.6), (18.4, 21.2), 0.8))


@icon('TabGrain', idea='a paper\'s grain: a rounded square scattered with specks of a few sizes')
def tab_grain(w):
    specks = [(7, 7, 1.4), (12.6, 6.2, 0.9), (17, 8.4, 1.6), (8.6, 12.6, 0.9), (13.8, 12.2, 1.6), (6.6, 17.2, 1.6),
              (11.6, 17.4, 1.0), (17.2, 16.4, 1.1)]
    return U(frame(3, 3, 21, 21, w, 2.0), *[disc(x, y, r) for x, y, r in specks])


@icon('TabScatter', idea='dabs flung out round a big one, smaller as they go')
def tab_scatter(w):
    dabs = [(11, 13, 3.6), (18.4, 7.4, 2.2), (4.6, 7.0, 1.9), (18.6, 18.0, 1.8), (5.2, 19.2, 1.5), (12.4, 3.6, 1.2),
            (21.2, 12.6, 1.0), (2.8, 13.2, 1.0), (12.2, 21.0, 1.0)]
    return U(*[disc(x, y, r) for x, y, r in dabs])


@icon('TabSize', idea='a small dot and a large one standing on a line')
def tab_size(w):
    return U(disc(5.6, 16.4, 2.4), disc(15.4, 12.6, 6.2), capsule((2.5, 21.5), (21.5, 21.5), w))


@icon('TabOpacity', idea='a square, its left half solid and its right half checkered')
def tab_opacity(w):
    out = [frame(3, 3, 21, 21, w, 1.6), rbox(3, 3, 12, 21, 0.0).intersection(rbox(3, 3, 21, 21, 1.6))]
    s = 18 / 4
    for j in range(4):
        for i in range(2):
            if (i + j) % 2 == 0:
                out.append(rbox(12 + i * s, 3 + j * s, 12 + (i + 1) * s, 3 + (j + 1) * s, 0.0))
    return U(*out).intersection(rbox(3 - w, 3 - w, 21 + w, 21 + w, 1.6 + w))


@icon('TabRotation', idea='an angle: two arms from a point, an arc with a head between them')
def tab_rotation(w):
    o = (4, 19.5)
    arms = U(line([(21, 19.5), o, pt(o[0], o[1], 17.5, -52)], w))
    sweep = line(arc_points(o[0], o[1], 10.5, -4, -40, 16), w)
    return U(arms, sweep, head(pt(o[0], o[1], 10.5, -50), -50 - 90, 4.0, 3.0, 0.3))


@icon('TabDualBrush', idea='two dabs overlapping, their overlap cut away')
def tab_dual(w):
    a, b = disc(8.4, 12, 6.2), disc(15.6, 12, 6.2)
    both = a.intersection(b)
    return U(a, b).difference(both.buffer(0.6))


def drop(cx, cy, r):
    """A drop of paint, its point up."""
    return U(disc(cx, cy, r), tri((cx - r * 0.97, cy - r * 0.25), (cx + r * 0.97, cy - r * 0.25), (cx, cy - r * 2.2), 0.3))


@icon('TabWetMix', idea='two drops, a small one beside a large one')
def tab_wet(w):
    return U(drop(14.5, 15.0, 6.0), drop(5.4, 12.4, 3.0))


@icon('TabColour', idea='three overlapping circles, their edges cut through each other')
def tab_colour(w):
    c = [(12, 7.6), (7.4, 15.4), (16.6, 15.4)]
    discs = [disc(x, y, 5.8) for x, y in c]
    edges = U(*[d.exterior.buffer(0.55) for d in discs])
    return U(*discs).difference(edges.difference(U(*discs).exterior.buffer(0.6)))


@icon('TabGeneral', idea='a name tag: its hole and two lines of writing')
def tab_general(w):
    tag = poly([(2.5, 12), (7.4, 5.2), (21.5, 5.2), (21.5, 18.8), (7.4, 18.8)], 1.2)
    marks = [disc(7.2, 12, 1.5), capsule((11, 10), (18.2, 10), 1.4), capsule((11, 14.2), (16, 14.2), 1.4)]
    return cut(tag, *marks, gap=0.0)


@icon('ColourClassic', idea='a colour field with its picker ring near a corner, a hue bar under it')
def colour_classic(w):
    field = cut(rbox(3, 3, 21, 16, 1.4), ring(15.4, 7.6, 2.4, 1.2), gap=0.0)
    return U(field, rbox(3, 18.2, 21, 21.4, 1.0))


@icon('ColourWheel', idea='a ring cut into six pieces round a solid middle')
def colour_wheel(w):
    rim = ring(12, 12, 8.2, 3.6)
    gaps = [capsule((12, 12), pt(12, 12, 12, 30 + 60 * k), 0.01) for k in range(6)]
    return U(cut(rim, *gaps, gap=0.6), disc(12, 12, 3.2))


@icon('ColourValues', idea='three upright sliders, each knob at its own height')
def colour_values(w):
    out = []
    for x, y in ((5, 15), (12, 7.5), (19, 12.5)):
        out.append(capsule((x, 3), (x, 21), w * 0.7))
        out.append(disc(x, y, 2.7))
    return knock(U(*[o for o in out if o.area < 10]), *[o for o in out if o.area >= 10], gap=0.7)


@icon('ColourPalettes', idea='a painter\'s palette, its thumb hole and three paints cut out')
def colour_palettes(w):
    board = ellipse(12, 12, 10, 8.6)
    notch = disc(21.2, 16.6, 3.2)
    holes = [disc(15.8, 14.6, 1.9), disc(7.4, 9.6, 1.8), disc(12.4, 7.0, 1.8), disc(7.2, 14.8, 1.8)]
    return cut(board.difference(notch), *holes, gap=0.0)


@icon('ActionSelect', idea='a tick cut out of a disc')
def action_select(w):
    return cut(disc(12, 12, 10), line([(7, 12.4), (10.6, 15.8), (17.2, 8.6)], 2.2), gap=0.0)


@icon('ActionRename', idea='a text field: a rounded box, a cursor standing in it')
def action_rename(w):
    box_ = frame(2.5, 6.5, 21.5, 17.5, w, 2.2)
    cursor = U(capsule((9, 9.5), (9, 14.5), w), capsule((7.4, 9.2), (10.6, 9.2), w * 0.8), capsule((7.4, 14.8), (10.6, 14.8), w * 0.8))
    return U(box_, cursor)


@icon('ActionShare', idea='three dots joined by two lines, spreading to the right')
def action_share(w):
    a, b, c = (6.0, 12.0), (17.6, 5.2), (17.6, 18.8)
    links = U(capsule(a, b, w), capsule(a, c, w))
    return U(links, disc(*a, 3.1), disc(*b, 3.1), disc(*c, 3.1))


@icon('ActionImport', idea='a tray with an arrow coming down into it')
def action_import(w):
    tray = line([(3.5, 13.5), (3.5, 20.5), (20.5, 20.5), (20.5, 13.5)], w)
    return U(tray, arrow((12, 3), (12, 16.2), w, 5.0, 3.8))


@icon('ActionDuplicate', idea='two sheets, the front one solid with a plus cut out')
def action_duplicate(w):
    front = rbox(8.6, 8.6, 21, 21, 1.6)
    back = frame(3.6, 3.6, 15.4, 15.4, w, 1.4)
    plus = U(capsule((14.8, 11.6), (14.8, 18), 1.5), capsule((11.6, 14.8), (18, 14.8), 1.5))
    return knock(back, cut(front, plus, gap=0.0), gap=1.0)


@icon('ActionGroup', idea='a folder, its tab at the right, a pocket line cut along its front')
def action_group(w):
    return cut(folder(2.5, 4, 21.5, 20, tab_right=True), capsule((2, 9.6), (22, 9.6), 0.01), gap=0.5)


@icon('SettingsGeneral', idea='a gear: eight teeth round a hole')
def settings_general(w):
    teeth = [turn(rbox(10.4, 1.8, 13.6, 6.0, 0.6), 45 * k) for k in range(8)]
    return cut(U(disc(12, 12, 7.6), *teeth), disc(12, 12, 3.0), gap=0.0)


@icon('SettingsImport', idea='an arrow coming in from the left through an open door')
def settings_import(w):
    door = line([(11.5, 3.5), (20.5, 3.5), (20.5, 20.5), (11.5, 20.5)], w)
    return U(door, arrow((2.5, 12), (15.8, 12), w, 5.0, 3.8))


@icon('SettingsAppearance', idea='a disc half solid and half outline: light and dark')
def settings_appearance(w):
    half = Polygon(arc_points(12, 12, 9.4, 90, 270, 32))
    return U(ring(12, 12, 9.4, w), half)


@icon('SettingsGestures', idea='two fingertips spreading apart, an arrow out from each')
def settings_gestures(w):
    out = [disc(9.2, 14.8, 2.9), disc(14.8, 9.2, 2.9)]
    out.append(arrow((7.0, 17.0), (2.5, 21.5), w, 4.2, 3.0))
    out.append(arrow((17.0, 7.0), (21.5, 2.5), w, 4.2, 3.0))
    return U(*out)


@icon('SettingsKeyboard', idea='a keyboard: its keys and space bar cut out')
def settings_keyboard(w):
    board = rbox(2, 5.5, 22, 18.5, 2.0)
    keys = [rbox(4.4 + 3.2 * i, 7.9, 6.4 + 3.2 * i, 9.9, 0.3) for i in range(6)]
    keys += [rbox(5.8 + 3.2 * i, 11.1, 7.8 + 3.2 * i, 13.1, 0.3) for i in range(4)]
    keys.append(rbox(7.4, 14.4, 16.6, 16.2, 0.4))
    return cut(board, *keys, gap=0.0)


@icon('SettingsBackup', idea='stored copies: three flat drums stacked')
def settings_backup(w):
    out = []
    for k, y in enumerate((4.6, 10.8, 17.0)):
        drum = U(ellipse(12, y, 8.4, 2.6), rbox(3.6, y, 20.4, y + 3.2, 0.0), ellipse(12, y + 3.2, 8.4, 2.6))
        out.append(drum)
    shape = U(*out)
    rims = [line(arc_points(12, y + 3.2, 8.4, 0, 180, 24, ry=2.6), 0.01) for y in (4.6, 10.8)]
    return cut(shape, *rims, gap=0.55)


@icon('SettingsInfo', idea='a small i cut out of a disc')
def settings_info(w):
    i = U(disc(12, 7.2, 1.6), capsule((12, 10.8), (12, 17.2), 2.6))
    return cut(disc(12, 12, 10), i, gap=0.0)


@icon('SettingsPlugins', idea='a puzzle piece: a rounded square, a round knob out of its top and its right, a round notch in its left')
def settings_plugins(w):
    piece = U(rbox(4, 7.5, 16.5, 20, 1.6), disc(10.25, 7.5, 2.7), disc(16.5, 13.75, 2.7))
    return cut(piece, disc(4, 13.75, 2.3), gap=0.0)


@icon('Crop', idea='two crop marks, each corner running past the other')
def crop(w):
    return U(line([(6.5, 2.5), (6.5, 17.5), (21.5, 17.5)], w), line([(2.5, 6.5), (17.5, 6.5), (17.5, 21.5)], w))


@icon('ClearKeys', idea='a cross cut out of a disc')
def clear_keys(w):
    x = U(capsule((8.2, 8.2), (15.8, 15.8), 2.2), capsule((15.8, 8.2), (8.2, 15.8), 2.2))
    return cut(disc(12, 12, 10), x, gap=0.0)


@icon('ExportVideo', idea='a clapperboard: a board with its striped clapper raised')
def export_video(w):
    board = rbox(3, 9.6, 21, 21, 1.4)
    stripes = [capsule((x, 8), (x + 3.2, 12), 0.01) for x in (5.4, 10.4, 15.4)]
    clapper = turn(rbox(3, 4.6, 21, 8.0, 0.6), -12, (3.4, 8.0))
    return U(board, cut(clapper, *[turn(s_, -12, (3.4, 8.0)) for s_ in
                                    [capsule((x, 3.6), (x + 2.6, 9.0), 0.01) for x in (6.6, 11.6, 16.6)]], gap=0.6))


@icon('ExportGif', idea='a picture with a turning arrow at its corner: a picture that moves')
def export_gif(w):
    pic = picture(2.5, 2.5, 17.5, 15.5, w)
    c, r = (16.8, 16.8), 4.6
    track = line(arc_points(c[0], c[1], r, -60, 210, 32), w)
    turning = U(track, head(pt(c[0], c[1], r, 222), 222 + 90, 3.6, 2.8, 0.3))
    return knock(pic, turning, gap=1.0)


def picture(x0, y0, x1, y1, w):
    """A framed picture: a round hill and a sun over it."""
    sx, sy = x1 - x0, y1 - y0
    inside = rbox(x0, y0, x1, y1, 1.2)
    hill = disc(x0 + sx * 0.42, y1 + sy * 0.38, sy * 0.78).intersection(inside)
    return U(frame(x0, y0, x1, y1, w, 1.2), hill, disc(x0 + sx * 0.76, y0 + sy * 0.3, min(sx, sy) * 0.12))


@icon('ExportImage', idea='a picture: a round hill and a sun in a frame')
def export_image(w):
    return picture(3, 4, 21, 20, w)


@icon('ExportSequence', idea='three frames in a row on a strip')
def export_sequence(w):
    strip = frame(2.5, 6, 21.5, 18, w, 1.6)
    cells = [rbox(5.0 + 4.95 * k, 8.6, 8.9 + 4.95 * k, 15.4, 0.6) for k in range(3)]
    return U(strip, *cells)


@icon('ExportPsd', idea='a page with three bands across it, one above another')
def export_psd(w):
    page = poly([(4, 2.5), (15, 2.5), (20, 7.5), (20, 21.5), (4, 21.5)], 1.0)
    bands = [rbox(6.6, y, 17.4, y + 2.4, 0.6) for y in (9.4, 13.2, 17.0)]
    return cut(page, *bands, Polygon([(14.2, 2), (21, 2), (21, 8.6), (14.2, 8.6)]), gap=0.0).union(
        poly([(15.6, 2.8), (19.6, 6.8), (15.6, 6.8)], 0.3))


@icon('ExportProject', idea='a document, its corner folded, a play mark cut in it')
def export_project(w):
    page = poly([(4, 2.5), (14.6, 2.5), (20, 7.9), (20, 21.5), (4, 21.5)], 1.0)
    fold = Polygon([(13.6, 2), (21, 2), (21, 9.2), (13.6, 9.2)])
    corner = poly([(15.4, 3.2), (19.4, 7.2), (15.4, 7.2)], 0.3)
    play_ = tri((9.4, 11.2), (15.4, 14.8), (9.4, 18.4), 0.4)
    return U(cut(page, fold, play_, gap=0.0), corner)
