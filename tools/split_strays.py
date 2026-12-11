"""Split the stray cats' sheets (cats peeking over a ledge) into one SVG per frame.

    python3 tools/split_strays.py OUT_DIR [--sheets DIR]

Each sheet is one flat SVG of traced shapes (the first the green background),
laid out in a grid. Every shape goes to the cell its middle lies in. Each frame
is written on a page 32 units wide (the width of a bin) whose bottom is
PAWS units below the ledge the cat peeks over: the paws that hang over it stay.
The ledge's own line is left out. Names are NAME_N.svg, N counting from 1 in the order of the cycle
(up from the ears, then down again).
"""
import argparse
import re
import sys
from pathlib import Path

from lxml import etree

sys.path.insert(0, str(Path(__file__).parent))
from split_cuddle import bbox, subpaths  # noqa: E402

NS = '{http://www.w3.org/2000/svg}'
BG = (0x67, 0xE7, 0x81)         # the sheets' green
CREAM = '#e9e0d0'               # what a trace of its fringe becomes
WIDTH = 32.0                    # a bin's inside, in game pixels
PAWS = 8.0                      # game pixels kept below the ledge: paws hang over it
THIN = 4.0                      # a line this thin and long is the ledge itself: left out

# (sheet, name, [cells (x0, x1, y0, y1, ledge)])
def grid8(first_row):
    return [(c * 168, (c + 1) * 168, r * 189, (r + 1) * 189, r * 189 + 146)
            for r in (first_row, first_row + 1) for c in range(8)]

def strip10(y0, y1, ledge):
    return [(c * 134.4, (c + 1) * 134.4, y0, y1, ledge) for c in range(10)]

SHEETS = {
    'image.svg': [('tuxedo', grid8(0)), ('tabby', grid8(2))],
    'image (1).svg': [('calico', strip10(190, 385, 325)), ('brindle', strip10(540, 756, 673))],
}


def near_green(fill):
    h = fill[1:]
    if len(h) == 3:
        h = ''.join(ch * 2 for ch in h)
    if len(h) != 6:
        return False
    c = tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))
    return sum((a - b) ** 2 for a, b in zip(c, BG)) < 80 ** 2


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('out')
    ap.add_argument('--sheets', default=str(Path.home() / 'Downloads/Alley/Main'))
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    for sheet, cats in SHEETS.items():
        root = etree.parse(str(Path(a.sheets) / sheet)).getroot()
        grads = {g.get('id'): etree.tostring(g, encoding='unicode')
                 for g in root.iter(NS + 'linearGradient')}
        grads = {k: re.sub(r' xmlns(:\w+)?="[^"]*"', '', v) for k, v in grads.items()}
        # the paths in drawing order, the first (the background) left out;
        # a path with no fill is black
        items = []
        for p in list(root.iter(NS + 'path'))[1:]:
            x0, x1, y0, y1 = bbox(subpaths(p.get('d'))[0])
            if y1 - y0 < THIN and x1 - x0 > 60:
                continue
            fill = p.get('fill') or '#000000'
            if fill.startswith('#') and near_green(fill):
                fill = CREAM
            items.append((((x0 + x1) / 2, (y0 + y1) / 2), fill, p.get('d')))
        for name, cells in cats:
            for n, (x0, x1, y0, y1, ledge) in enumerate(cells, 1):
                mine = [(f, d) for (cx, cy), f, d in items if x0 <= cx < x1 and y0 <= cy < y1]
                used = {m for f, _ in mine for m in re.findall(r'url\(#([^)]*)\)', f)}
                defs = ''.join(grads[g] for g in sorted(used))
                body = ''.join(f'<path fill="{f}" d="{d}"/>' for f, d in mine)
                w = x1 - x0
                h = ledge - y0 + PAWS * w / WIDTH
                (out / f'{name}_{n}.svg').write_text(
                    f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x0:.1f} {y0:.1f} {w:.1f} {h:.1f}" '
                    f'width="{WIDTH}" height="{h * WIDTH / w:.2f}"><defs>{defs}</defs>{body}</svg>\n')
            print(name, len(cells))


if __name__ == '__main__':
    main()
