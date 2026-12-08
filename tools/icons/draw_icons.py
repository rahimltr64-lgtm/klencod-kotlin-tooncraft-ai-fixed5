"""Draws ToonCraft's own interface icons from plain geometry (docs/icons/STYLE_GUIDE.md) and puts them
in place: an SVG master per icon (assets/icons/tooncraft/<name>.svg, on a 24-unit grid), and its
outline, scaled into its slot (assets/icons/slots.tsv: the box its ink fills in the core's 50-unit
icon box, and the weight of its lines there), in crates/core/src/icons/drawn.rs, which both apps
paint.
Needs shapely. Run from anywhere:

    python tools/icons/draw_icons.py
"""

import importlib
import os
import sys

from shapely.affinity import scale, translate
from shapely.geometry import GeometryCollection, MultiPolygon, Polygon
from shapely.ops import unary_union

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from shapes import ICONS  # noqa: E402

# the drawings, each file registering its icons on ICONS
SETS = ['icons_bar', 'icons_timeline', 'icons_panels', 'icons_tools', 'icons_paths', 'icons_effects']

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
MASTERS = os.path.join(ROOT, 'assets', 'icons', 'tooncraft')
SLOTS = os.path.join(ROOT, 'assets', 'icons', 'slots.tsv')
DRAWN = os.path.join(ROOT, 'crates', 'core', 'src', 'icons', 'drawn.rs')

# The weight solid icons' lines take, in grid units.
SOLID_LINE = 2.0

# --- placing them -------------------------------------------------------------------------------


def parts_of(drawn):
    """A drawing's parts as [(shape, alpha)], back to front, nothing empty."""
    if isinstance(drawn, list):
        parts = [(s, a) for s, a in drawn]
    else:
        parts = [(drawn, 1.0)]
    return [(s.buffer(0), a) for s, a in parts if s is not None and not s.is_empty]


def bounds(parts):
    return unary_union([s for s, _ in parts]).bounds


def read_slots():
    slots = {}
    with open(SLOTS, encoding='utf-8') as f:
        for row in f:
            if row.startswith('#') or row.startswith('name\t') or not row.strip():
                continue
            name, x0, y0, x1, y1, weight = row.rstrip('\n').split('\t')[:6]
            slots[name] = (float(x0), float(y0), float(x1), float(y1), float(weight))
    return slots


def place(name, slot):
    """The icon's parts in the 50-unit box, its drawing fitted to the slot's ink box (keeping its
    proportions, centred), its lines as heavy as the slot's weight; and the drawing on the grid."""
    fn, _ = ICONS[name]
    x0, y0, x1, y1, weight = slot
    w = SOLID_LINE
    for _ in range(6):
        parts = parts_of(fn(w))
        bx0, by0, bx1, by1 = bounds(parts)
        s = min((x1 - x0) / (bx1 - bx0), (y1 - y0) / (by1 - by0))
        if weight <= 0:
            break
        nw = weight / s
        if abs(nw - w) < 1e-3:
            break
        w = nw
    parts = parts_of(fn(w))
    bx0, by0, bx1, by1 = bounds(parts)
    s = min((x1 - x0) / (bx1 - bx0), (y1 - y0) / (by1 - by0))
    ox = x0 + ((x1 - x0) - (bx1 - bx0) * s) / 2 - bx0 * s
    oy = y0 + ((y1 - y0) - (by1 - by0) * s) / 2 - by0 * s
    placed = [(translate(scale(p, s, s, origin=(0, 0)), ox, oy), a) for p, a in parts]
    return placed, parts


def polygons(shape):
    if isinstance(shape, Polygon):
        return [shape]
    if isinstance(shape, (MultiPolygon, GeometryCollection)):
        return [p for g in shape.geoms for p in polygons(g)]
    return []


def rings(shape, tolerance):
    """The shape's outlines (each polygon's outside and holes), simplified, without their closing
    point."""
    out = []
    for p in polygons(shape.simplify(tolerance, preserve_topology=True)):
        for ring_ in [p.exterior, *p.interiors]:
            coords = list(ring_.coords)[:-1]
            if len(coords) >= 3:
                out.append(coords)
    return out


def svg_path(shape, tolerance=0.01):
    d = []
    for coords in rings(shape, tolerance):
        d.append('M' + 'L'.join(f'{x:.3f} {y:.3f}'.replace('.000', '') for x, y in coords) + 'Z')
    return ''.join(d)


def master_svg(name, idea, parts):
    body = []
    for shape, alpha in parts:
        opacity = '' if alpha >= 1 else f' fill-opacity="{alpha:g}"'
        body.append(f'  <path d="{svg_path(shape)}" fill="#fff" fill-rule="evenodd"{opacity}/>')
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">\n'
            f'  <!-- {name}: {idea}. ToonCraft contributors, original work, MIT OR Apache-2.0 -->\n'
            + '\n'.join(body) + '\n</svg>\n')


def num(v):
    s = f'{v:.2f}'.rstrip('0').rstrip('.')
    if s in ('-0', ''):
        s = '0'
    return s if '.' in s else s + '.0'


def rust_parts(parts):
    out = []
    for shape, alpha in parts:
        pts, ends = [], []
        for coords in rings(shape, 0.02):
            for x, y in coords:
                pts.append(num(x))
                pts.append(num(y))
            ends.append(str(len(pts) // 2))
        if pts:
            out.append(f'Part {{ alpha: {num(alpha)}, ends: &[{", ".join(ends)}], points: &[{", ".join(pts)}] }}')
    return out


def main():
    slots = read_slots()
    missing = [n for n in slots if n not in ICONS]
    extra = [n for n in ICONS if n not in slots]
    if missing or extra:
        raise SystemExit(f'no drawing for {missing}; no slot for {extra}')
    os.makedirs(MASTERS, exist_ok=True)
    for old in os.listdir(MASTERS):
        if old.endswith('.svg') and old[:-4] not in slots:
            os.remove(os.path.join(MASTERS, old))
    arms = []
    for name, slot in slots.items():
        placed, on_grid = place(name, slot)
        idea = ICONS[name][1]
        with open(os.path.join(MASTERS, f'{name}.svg'), 'w', encoding='utf-8', newline='') as f:
            f.write(master_svg(name, idea, on_grid))
        body = ',\n            '.join(rust_parts(placed))
        arms.append(f'        // {idea}\n        Icon::{name} => &[\n            {body},\n        ],')
    os.makedirs(os.path.dirname(DRAWN), exist_ok=True)
    with open(DRAWN, 'w', encoding='utf-8', newline='') as f:
        f.write('//! The icons\' outlines in the 50-unit box: written by tools/icons/draw_icons.py from its drawings\n'
                '//! (masters in assets/icons/tooncraft, slots in assets/icons/slots.tsv); don\'t edit by hand.\n\n'
                '#![cfg_attr(rustfmt, rustfmt_skip)]\n\n'
                'use super::Icon;\n\n'
                '/// One part of an icon: closed outlines (`points` as x, y pairs; each outline ends at the\n'
                '/// point counted in `ends`) filled by the even-odd rule, in the icon\'s colour at `alpha`.\n'
                'pub(super) struct Part {\n'
                '    pub alpha: f32,\n'
                '    pub ends: &\'static [u16],\n'
                '    pub points: &\'static [f32],\n'
                '}\n\n'
                '/// Every icon, in the slots\' order.\n'
                '#[cfg(test)]\n'
                'pub(super) const ALL: &[Icon] = &[\n'
                + ''.join(f'    Icon::{n},\n' for n in slots) +
                '];\n\n'
                '/// The parts of `icon`, back to front.\n'
                'pub(super) fn parts(icon: Icon) -> &\'static [Part] {\n'
                '    match icon {\n'
                + '\n'.join(arms) + '\n'
                '    }\n'
                '}\n')
    print(f'{len(slots)} icons drawn')


def load():
    for name in SETS:
        importlib.import_module(name)


if __name__ == '__main__':
    load()
    main()
