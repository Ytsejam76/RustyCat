"""Split the stray cats' sheets (cats rising over a ledge) into one SVG per frame.

    python3 tools/split_strays.py OUT_DIR [--sheets DIR]

Each sheet is one flat SVG of traced shapes (the first the green background),
laid out in a 4 x 4 grid, in order: the sixteen frames of the cat coming up
(play them backwards to hide it again). The black line the cat peeks over is
the rim of the bin: everything above it is the cat out of the bin, what hangs
below it its paws over the front. The line is traced into the cat's own black
outline, so it is not dropped but masked away with the foot of the body.

Every shape goes to the cell its middle lies in. Each frame is written on a
page the width of the line, with its bottom PAWS (of 32) below it. The shading
is drawn into the file: the body darkening and fading into the bin, a rounded
top to each paw where it comes over the rim, and the paws' shadow. The paws
are the last frame's in every frame: the cat pulls itself up on them. Names are
NAME_N.svg, N counting from 1.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from lxml import etree
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from split_cuddle import bbox, subpaths  # noqa: E402

NS = '{http://www.w3.org/2000/svg}'
CREAM = '#e9e0d0'               # what a trace of its fringe becomes
WIDTH = 32.0                    # the line's length, in game pixels
PAWS = 8.0                      # game pixels kept below the ledge: paws hang over it
CELL = (336.0, 189.0)           # a frame's cell, in the sheet's units
LEDGE = 146.0                   # the line's middle, from its cell's top
LINE_X = (20.0, 315.0)          # the line's ends, from its cell's left

ARMS_FROM = 10                  # the first frame (from 0) with its arms out

SHEETS = {
    'image_286a4751.svg': 'tuxedo',
    'image_40326d3c.svg': 'calico',
    'image_8da822fd.svg': 'grey',
    'image_45f320.svg': 'tabby',
    'image_4034604a.svg': 'ginger',
}


def near_green(fill, bg):
    h = fill[1:]
    if len(h) == 3:
        h = ''.join(ch * 2 for ch in h)
    if len(h) != 6:
        return False
    c = tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))
    return sum((a - b) ** 2 for a, b in zip(c, bg)) < 80 ** 2


def render(sheet):
    """The sheet as a picture, a pixel to a unit."""
    with tempfile.TemporaryDirectory() as tmp:
        png = Path(tmp) / 'sheet.png'
        subprocess.run(['inkscape', str(sheet), '-o', str(png)], check=True, capture_output=True,
                       env={**os.environ, 'OMP_NUM_THREADS': '1'})
        with Image.open(png) as im:
            return im.convert('RGB')


def arm_spans(picture, bg, x0, x1, ledge, unit):
    """Where the arms cross the rim: (left, right) of each, just under the line."""
    y = round(ledge + 0.75 * unit)
    spans = []
    for x in range(int(x0), int(x1)):
        if sum((a - b) ** 2 for a, b in zip(picture.getpixel((x, y)), bg)) < 60 ** 2:
            continue
        if spans and x - spans[-1][1] <= 0.5 * unit:
            spans[-1][1] = x + 1
        else:
            spans.append([x, x + 1])
    return [(a, b) for a, b in spans if b - a > 1.5 * unit]


def gradient(name, colour, stops, at=None):
    """A gradient of one colour, `stops` of (offset, opacity): radial, or
    down the page between the two heights of `at`."""
    kind, attrs = 'radialGradient', ''
    if at:
        kind = 'linearGradient'
        attrs = f' gradientUnits="userSpaceOnUse" x1="0" y1="{at[0]:.1f}" x2="0" y2="{at[1]:.1f}"'
    return (f'<{kind} id="{name}"{attrs}>'
            + ''.join(f'<stop offset="{o}" stop-color="{colour}" stop-opacity="{a}"/>'
                      for o, a in stops)
            + f'</{kind}>')


def dome(a, b, ledge, unit):
    """The rounded top of a paw from `a` to `b` where it comes over the rim."""
    y, up = ledge + 0.75 * unit, ledge - 1.5 * unit
    return f'M{a:.1f} {y:.1f}C{a:.1f} {up:.1f} {b:.1f} {up:.1f} {b:.1f} {y:.1f}'


def outlines(shapes, tag):
    """The shapes' outlines written once (ids TAG0..), the drawing of them in
    their colours, and their uses as a clip."""
    once = ''.join(f'<path id="{tag}{i}" d="{d}"/>' for i, (_, _, d) in enumerate(shapes))
    ink = ''.join(f'<use href="#{tag}{i}" fill="{f}"/>' for i, (_, f, _) in enumerate(shapes))
    clip = ''.join(f'<use href="#{tag}{i}"/>' for i in range(len(shapes)))
    return once, ink, clip


def page_at(x0, x1, top, bottom):
    return f'x="{x0:.1f}" y="{top:.1f}" width="{x1 - x0:.1f}" height="{bottom - top:.1f}"'


def paw_layer(body, outline, arms, page, ledge, bottom, unit):
    """The paws hooked over the rim, from the frame `shapes`: their defs and
    drawing, in that frame's place on the sheet. `body` draws it, `outline`
    clips to it."""
    paws = []
    for a, b in arms:
        # the dome over the rim, then room for the toes, which spread wider
        y, pad = ledge + 0.75 * unit, 0.9 * unit
        paws.append(dome(a, b, ledge, unit)
                    + f'L{b + pad:.1f} {y + unit:.1f}V{bottom:.1f}H{a - pad:.1f}'
                    + f'V{y + unit:.1f}L{a:.1f} {y:.1f}Z')
    defs = (f'<clipPath id="pawcat">{outline}</clipPath>'
            + gradient('crest', '#fff', [(0, 0.5), (0.55, 0.25), (1, 0)])
            + gradient('toes', '#000', [(0, 0), (1, 0.35)], (ledge + 2 * unit, ledge + 7 * unit)))
    shadow, art, lines = '', '', ''
    for i, (a, b) in enumerate(arms):
        mid, half = (a + b) / 2, (b - a) / 2
        defs += f'<clipPath id="paw{i}"><path d="{paws[i]}"/></clipPath>'
        shadow += (f'<g clip-path="url(#paw{i})"><g clip-path="url(#pawcat)">'
                   f'<rect {page} fill="#000"/></g></g>')
        art += (f'<g clip-path="url(#paw{i})">{body}<g clip-path="url(#pawcat)">'
                f'<ellipse cx="{mid - 0.1 * half:.1f}" cy="{ledge + 0.1 * unit:.1f}" '
                f'rx="{half:.1f}" ry="{1.7 * unit:.1f}" fill="url(#crest)"/>'
                f'<rect x="{a:.1f}" y="{ledge + 2 * unit:.1f}" width="{b - a:.1f}" '
                f'height="{bottom - ledge - 2 * unit:.1f}" fill="url(#toes)"/></g></g>')
        lines += (f'<path d="{dome(a, b, ledge, unit)}" fill="none" stroke="#120d10" '
                  f'stroke-width="{0.2 * unit:.1f}" stroke-linecap="round"/>')
    shadow = (f'<g transform="translate({0.6 * unit:.1f} {1.1 * unit:.1f})" opacity="0.4">'
              f'{shadow}</g>')
    return defs, shadow + art + lines


def body_layer(body, outline, arms, x0, x1, top, ledge, bottom, unit):
    """The cat rising behind its paws: it fades into the bin, leaving no edge
    and no line along the rim. `arms` says where its arms reach down to the
    paws, if it is far enough out to show them."""
    page = page_at(x0, x1, top, bottom)
    middle = (x0 + x1) / 2
    limbs = []
    for a, b in arms:
        # solid from the shoulder (up and out) down into the paw
        out = -1 if (a + b) / 2 < middle else 1
        foot, head = ledge + 0.9 * unit, ledge - 7 * unit
        limbs.append(f'M{a:.1f} {foot:.1f}L{a + (out * 2.6 - 0.2) * unit:.1f} {head:.1f}'
                     f'L{b + (out * 2.6 + 0.2) * unit:.1f} {head:.1f}L{b:.1f} {foot:.1f}Z')
    defs = (f'<clipPath id="cat">{outline}</clipPath>'
            + gradient('body', '#fff', [(0, 1), (1, 0)], (ledge - 2 * unit, ledge - 0.3 * unit))
            + gradient('inbin', '#000', [(0, 0), (1, 0.6)], (ledge - 5 * unit, ledge - 0.3 * unit))
            + f'<mask id="seen" maskUnits="userSpaceOnUse" {page}>'
            f'<rect {page} fill="url(#body)"/>'
            + ''.join(f'<path d="{d}" fill="#fff"/>' for d in limbs)
            + f'</mask><mask id="inside" maskUnits="userSpaceOnUse" {page}>'
            f'<rect {page} fill="#fff"/>'
            + ''.join(f'<path d="{d}" fill="#000"/>' for d in limbs)
            + '</mask>')
    dark = (f'<g mask="url(#inside)"><rect x="{x0:.1f}" y="{ledge - 5 * unit:.1f}" '
            f'width="{x1 - x0:.1f}" height="{5 * unit:.1f}" fill="url(#inbin)"/></g>')
    return defs, f'<g mask="url(#seen)">{body}<g clip-path="url(#cat)">{dark}</g></g>'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('out')
    ap.add_argument('--sheets', default=str(Path.home() / 'Downloads/Alley/Main'))
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    for sheet, name in SHEETS.items():
        root = etree.parse(str(Path(a.sheets) / sheet)).getroot()
        grads = {g.get('id'): re.sub(r' xmlns(:\w+)?="[^"]*"', '', etree.tostring(g, encoding='unicode'))
                 for g in root.iter(NS + 'linearGradient')}
        # the paths in drawing order, the first (the background) left out;
        # a path with no fill is black
        paths = list(root.iter(NS + 'path'))
        bg = tuple(int(paths[0].get('fill')[i:i + 2], 16) for i in (1, 3, 5))   # the green
        items = []
        for p in paths[1:]:
            x0, x1, y0, y1 = bbox(subpaths(p.get('d'))[0])
            fill = p.get('fill') or '#000000'
            if fill.startswith('#') and near_green(fill, bg):
                fill = CREAM
            items.append(((x0, x1, y0, y1), fill, p.get('d')))
        picture = render(Path(a.sheets) / sheet)
        frames = []
        for n in range(16):
            col, row = n % 4, n // 4
            cx, cy = col * CELL[0], row * CELL[1]
            mine = [(b, f, d) for b, f, d in items
                    if cx <= (b[0] + b[1]) / 2 < cx + CELL[0] and cy <= (b[2] + b[3]) / 2 < cy + CELL[1]]
            frames.append((cx, cy, mine))
        # the paws every frame shows are the last one's, out on the rim
        px, py, paws = frames[-1]
        x0, x1 = px + LINE_X[0], px + LINE_X[1]
        w = x1 - x0
        unit = w / WIDTH
        tall = LEDGE + PAWS * unit
        arms = arm_spans(picture, bg, x0, x1, py + LEDGE, unit)
        paw_once, paw_ink, paw_clip = outlines(paws, 'p')
        paw_defs, paw_art = paw_layer(paw_ink, paw_clip, arms, page_at(x0, x1, py, py + tall),
                                      py + LEDGE, py + tall, unit)
        for n, (cx, cy, mine) in enumerate(frames):
            used = {m for _, f, _ in mine + paws for m in re.findall(r'url\(#([^)]*)\)', f)}
            defs = ''.join(grads[g] for g in sorted(used))
            once, ink, clip = outlines(mine, 'a')
            left = cx + LINE_X[0]
            reach = ([(a + cx - px, b + cx - px) for a, b in arms] if n >= ARMS_FROM else [])
            shade, cat = body_layer(ink, clip, reach, left, left + w, cy, cy + LEDGE,
                                    cy + tall, unit)
            (out / f'{name}_{n + 1}.svg').write_text(
                f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{left:.1f} {cy:.1f} {w:.1f} {tall:.1f}" '
                f'width="{WIDTH}" height="{tall * WIDTH / w:.2f}"><defs>{defs}{once}{paw_once}{shade}{paw_defs}</defs>'
                f'{cat}<g transform="translate({cx - px:.1f} {cy - py:.1f})">{paw_art}</g></svg>\n')
        print(name, 16)


if __name__ == '__main__':
    main()
