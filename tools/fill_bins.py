"""Darken the inside of the empty bins and drop some litter in it, in the SVGs.

    python3 tools/fill_bins.py

Draws into assets/modern/bins (a group with id "inside", replaced if it is
there already). The litter is the thrown objects' own drawings.
"""
import os
import re
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw

BINS = Path(__file__).parent.parent / 'assets/modern/bins'
THROWN = BINS.parent / 'thrown'
# each empty bin and its litter: (drawing, across, down, size, turn), across
# and down from the mouth's middle in its half widths and half heights
EMPTY = {
    'short_1': [('tin-can', -0.55, -0.1, 0.55, -30), ('banana-peel', 0.55, 0.0, 0.5, 15)],
    'short_2': [('fishbone', -0.5, 0.05, 0.6, 20), ('milk-bottle', 0.55, -0.1, 0.55, 65)],
    'short_3': [('old-boot', -0.55, -0.05, 0.55, 25), ('tin-can', 0.6, 0.05, 0.45, 50)],
    'tall_4': [('banana-peel', -0.55, 0.0, 0.55, -20), ('fishbone', 0.5, 0.05, 0.6, -35)],
}
WIDE = 1000     # the width the bin is rendered at to find its mouth


def mouth(path):
    """The mouth's middle and half sizes, in the drawing's units: the patch of
    one colour under the top of the bin."""
    with tempfile.TemporaryDirectory() as tmp:
        png = Path(tmp) / 'bin.png'
        subprocess.run(['inkscape', str(path), '-b', '#00ff00', '-o', str(png), '-w', str(WIDE)],
                       check=True, capture_output=True, env={**os.environ, 'OMP_NUM_THREADS': '1'})
        im = Image.open(png).convert('RGB')
    seed = (WIDE // 2, WIDE // 10)
    ImageDraw.floodfill(im, seed, (255, 0, 255), thresh=18)
    px = im.load()
    hit = Image.new('1', im.size)
    hit.putdata([1 if px[x, y] == (255, 0, 255) else 0 for y in range(im.height) for x in range(im.width)])
    x0, y0, x1, y1 = hit.getbbox()
    k = 100.0 / WIDE
    return (x0 + x1) / 2 * k, (y0 + y1) / 2 * k, (x1 - x0) / 2 * k, (y1 - y0) / 2 * k


def main():
    for name, litter in EMPTY.items():
        path = BINS / f'{name}.svg'
        svg = re.sub(r'<g id="inside">.*</g><!--inside-->', '', path.read_text(), flags=re.S)
        path.write_text(svg)
        cx, cy, rx, ry = mouth(path)
        assert 25 < rx < 50 and 3 < ry < 16, (name, cx, cy, rx, ry)
        pieces = ''
        for thing, across, down, size, turn in litter:
            art = (THROWN / f'{thing}.svg').read_text()
            inner = art[art.index('>', art.index('<svg')) + 1:art.rindex('</svg>')]
            side = size * rx
            x, y = cx + across * rx, cy + down * ry
            pieces += (f'<g transform="translate({x:.2f} {y:.2f}) rotate({turn}) '
                       f'scale({side / 128:.4f}) translate(-64 -64)">{inner}</g>')
        hole = f'cx="{cx:.2f}" cy="{cy:.2f}" rx="{rx:.2f}" ry="{ry:.2f}"'
        group = (
            '<g id="inside">'
            '<defs><linearGradient id="depth" x1="0" y1="0" x2="0" y2="1">'
            '<stop offset="0" stop-color="#1c1e2a"/><stop offset="1" stop-color="#07080d"/>'
            f'</linearGradient><clipPath id="hole"><ellipse {hole}/></clipPath></defs>'
            f'<ellipse {hole} fill="url(#depth)"/>'
            f'<g clip-path="url(#hole)">{pieces}<ellipse {hole} fill="#07080d" opacity="0.45"/></g>'
            '</g><!--inside-->')
        end = svg.rindex('</svg>')
        path.write_text(svg[:end] + group + svg[end:])
        print(name, f'mouth {cx:.1f},{cy:.1f} {rx:.1f}x{ry:.1f}')


if __name__ == '__main__':
    main()
