"""Cut the spider room's art into the pieces the game loads.

    python3 tools/split_library.py [--art DIR]

DIR holds `image (1).svg`, the library with its three flower pots on the
bookcase, and `image.svg`, eight frames of the spider, 4 x 2. Written:

    assets/modern/rooms/library/room.svg     the library, the pots painted out
    assets/modern/rooms/library/pot_N.svg    each pot, on the room's page
    assets/modern/rooms/library/spider_N.svg each frame, the hourglass at the
                                             same place on every page

Needs Pillow, numpy, opencv and Inkscape (to see where the pots are).
"""
import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).parent))
from split_cuddle import subpaths  # noqa: E402

OUT = Path(__file__).parent.parent / 'assets/modern/rooms/library'
ROOM = (1280, 800)
# Each pot's box on the room's page; the last row is the bookcase's top.
POTS = [(760, 88, 840, 158), (888, 88, 966, 158), (1015, 88, 1096, 158)]
# The spiders' cells, and each frame's page about its hourglass.
CELL = 352
PAGE = (320, 310)
HOURGLASS = (160, 95)
BODY = '#343950'


def paths(text):
    """The file's paths: (tag, fill, subpaths)."""
    for tag in re.findall(r'<path\b[^>]*>', text):
        d = re.search(r'\sd="([^"]*)"', tag)
        if not d:
            continue
        fill = re.search(r'\sfill="([^"]*)"', tag)
        yield tag, fill[1] if fill else None, d[1]


def box(sub):
    xs = [p[0] for _, pts in sub for p in pts]
    ys = [p[1] for _, pts in sub for p in pts]
    return min(xs), min(ys), max(xs), max(ys)


def gradients(text, body):
    """The gradients `body` uses, and those they take their stops from."""
    every = {re.search(r'\sid="([^"]*)"', g)[1]: g for g in re.findall(
        r'<(?:linear|radial)Gradient\b(?:[^>]*/>|.*?</(?:linear|radial)Gradient>)', text, re.S)}
    wanted, found = re.findall(r'url\(#([^)]*)\)', body), {}
    while wanted:
        name = wanted.pop()
        if name in every and name not in found:
            found[name] = every[name]
            wanted += re.findall(r'href="#([^"]*)"', every[name])
    return ''.join(found.values())


def page(view, width, height, defs, body):
    return ('<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
            'xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" '
            'xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" '
            f'viewBox="{view}" width="{width}" height="{height}"><defs>{defs}</defs>{body}</svg>\n')


def silhouette(picture, pot):
    """The pot's outline: what differs from the wall either side of it."""
    x0, y0, x1, y1 = pot
    part = picture[y0:y1, x0:x1].astype(np.float32)
    left, right = picture[y0:y1, x0 - 3].astype(np.float32), picture[y0:y1, x1 + 2].astype(np.float32)
    t = np.linspace(0, 1, x1 - x0)[None, :, None]
    wall = left[:, None] * (1 - t) + right[:, None] * t
    mask = (np.abs(part - wall).max(axis=2) > 55).astype(np.uint8)
    mask = cv2.morphologyEx(np.pad(mask, 3), cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))
    outlines, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    c = max(outlines, key=cv2.contourArea)
    return 'M' + 'L'.join(f'{p[0][0] + x0 - 3} {min(p[0][1] + y0 - 3, y1)}' for p in c) + 'Z'


def colour(rgb):
    return '#' + ''.join(f'{int(v):02x}' for v in rgb)


def library(art):
    source = art / 'image (1).svg'
    text = source.read_text()
    with tempfile.TemporaryDirectory() as tmp:
        png = Path(tmp) / 'room.png'
        subprocess.run(['inkscape', str(source), f'--export-width={ROOM[0]}',
                        f'--export-filename={png}'], check=True, capture_output=True)
        picture = np.array(Image.open(png).convert('RGB'))

    inner = text[text.index('>', text.index('<svg')) + 1:text.rindex('</svg>')]
    patches, defs = '', ''
    for n, pot in enumerate(POTS):
        x0, y0, x1, y1 = pot
        outline = silhouette(picture, pot)
        # the wall, a row at a time, running from its colour on the left to
        # that on the right
        rows = ''
        for y in range(y0 - 3, y1):
            g = f'wall{n}_{y}'
            defs += (f'<linearGradient id="{g}"><stop offset="0" stop-color="{colour(picture[y, x0 - 3])}"/>'
                     f'<stop offset="1" stop-color="{colour(picture[y, x1 + 2])}"/></linearGradient>')
            rows += f'<rect x="{x0 - 3}" y="{y}" width="{x1 - x0 + 6}" height="1.5" fill="url(#{g})"/>'
        patches += rows

        mine = ''
        for tag, _, d in paths(text):
            if 'sodipodi:type' in tag:
                continue
            for sub in subpaths(d):
                a, b, c, e = box(sub)
                if a < x1 and c > x0 and b < y1 and e > y0:
                    mine += tag
                    break
        clip = f'<clipPath id="only"><path d="{outline}"/></clipPath>'
        (OUT / f'pot_{n + 1}.svg').write_text(
            page(f'0 0 {ROOM[0]} {ROOM[1]}', *ROOM, gradients(text, mine) + clip,
                 f'<g clip-path="url(#only)">{mine}</g>'))
    (OUT / 'room.svg').write_text(
        page(f'0 0 {ROOM[0]} {ROOM[1]}', *ROOM, '', inner + f'<defs>{defs}</defs>{patches}'))


def greenish(value):
    r, g, b = (int(value[i:i + 2], 16) for i in (1, 3, 5))
    return g > r + 20 and g > b + 8


def red(value):
    r, g, b = (int(value[i:i + 2], 16) for i in (1, 3, 5))
    return r > 180 and g < 90 and b < 110


def spiders(art):
    text = (art / 'image.svg').read_text()
    # the green of the background left in the trace takes the body's colour
    text = re.sub(r'((?:fill|stop-color)=")(#[0-9a-fA-F]{6})',
                  lambda m: m[1] + (BODY if greenish(m[2]) else m[2]), text)
    cells = [[] for _ in range(8)]
    for _, fill, d in paths(text):
        mine = [''] * 8
        for sub in subpaths(d):
            a, b, c, e = box(sub)
            n = int((b + e) / 2 // CELL) * 4 + int((a + c) / 2 // CELL)
            mine[n] += written(sub)
        for n, part in enumerate(mine):
            if part:
                cells[n].append((fill or '#000000', part))
    for n, shapes in enumerate(cells):
        marks = [box(s) for f, d in shapes if f.startswith('#') and red(f) for s in subpaths(d)]
        big = max(marks, key=lambda m: (m[2] - m[0]) * (m[3] - m[1]))
        x = (big[0] + big[2]) / 2 - HOURGLASS[0]
        y = (big[1] + big[3]) / 2 - HOURGLASS[1]
        body = ''.join(f'<path fill="{f}" d="{d}"/>' for f, d in shapes)
        (OUT / f'spider_{n + 1}.svg').write_text(
            page(f'{x:.1f} {y:.1f} {PAGE[0]} {PAGE[1]}', *PAGE, gradients(text, body), body))


def written(sub):
    """A subpath as path data, to a tenth."""
    out = ''
    for cmd, pts in sub:
        out += cmd + ' '.join(f'{x:.1f} {y:.1f}' for x, y in pts)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--art', default=str(Path.home() / 'Downloads/Alley/Spider'))
    art = Path(ap.parse_args().art)
    OUT.mkdir(parents=True, exist_ok=True)
    library(art)
    spiders(art)


if __name__ == '__main__':
    main()
