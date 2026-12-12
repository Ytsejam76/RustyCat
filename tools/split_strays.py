"""Cut the stray cats' traced sheets (cats rising over a ledge) into one SVG
per frame.

    python3 tools/split_strays.py OUT_DIR [--sheets DIR]

The sheets are pictures on a green background: a 4 x 4 grid, in order, of the
sixteen frames of a cat pulling itself up on its paws (played backwards it
hides again), with the black line it pulls up on, the rim of the bin. Each
NAME.jpg comes with its trace, NAME.svg (see trace_cats.sh).

Every shape of the trace goes to the cell its middle lies in. Each frame is
clipped to take the line out everywhere but where a paw or an arm crosses it
(found in the picture), and gets the body's darkening down into the bin and
the paws' shadow on the rim. Names are NAME_N.svg, N counting from 1.

Needs Pillow.
"""
import argparse
import re
import sys
from pathlib import Path

from PIL import Image, ImageChops

sys.path.insert(0, str(Path(__file__).parent))
from split_cuddle import subpaths  # noqa: E402

SHEETS = {
    'image_1b7e5d40': 'maine',
    'image_38ebf358': 'ginger',
    'image_465b3e23': 'tortie',
    'image_5f540b16': 'silver',
    'image_6150af49': 'calico',
    'image_63e30e0c': 'tabby',
    'image_75254021': 'brindle',
    'image_b64918ba': 'tuxedo',
    'image_bd256a24': 'patches',
}
CELL = (336, 189)               # a frame's cell, in the sheet's pixels
LEDGE = 146                     # where the line is put on a frame's page
MIDDLE = 168                    # and its middle
SPAN = 295.0                    # this many pixels make WIDTH game pixels
WIDTH = 32.0
PAWS = 8.0                      # game pixels of page below the line
UNIT = SPAN / WIDTH             # sheet pixels to a game pixel


def difference(im, colour):
    """How far each pixel is from `colour` (the widest channel)."""
    r, g, b = ImageChops.difference(im, Image.new('RGB', im.size, colour)).split()
    return ImageChops.lighter(ImageChops.lighter(r, g), b)


def find_line(cell, bg):
    """The ledge line's first and last row and its middle column."""
    px = cell.load()
    dark = [sum(1 for x in range(cell.width) if sum(px[x, y]) < 200) for y in range(cell.height)]
    best = max(range(cell.height), key=dark.__getitem__)
    assert dark[best] > cell.width // 3, 'no line in this cell'
    y0 = y1 = best
    while dark[y0 - 1] > dark[best] // 2:
        y0 -= 1
    while dark[y1 + 1] > dark[best] // 2:
        y1 += 1
    ink = [x for x in range(cell.width) if sum(px[x, best]) < 200]
    return y0, y1, (ink[0] + ink[-1]) / 2


def measure(sheet, col, row, bg):
    """In one cell: how to move its trace onto a frame's page, where the paws
    cross the line, and half the line's thickness."""
    cell = sheet.crop((col * CELL[0], row * CELL[1], (col + 1) * CELL[0], (row + 1) * CELL[1]))
    y0, y1, middle = find_line(cell, bg)
    ledge = row * CELL[1] + (y0 + y1) / 2
    half = (y1 - y0) // 2
    dx, dy = MIDDLE - (col * CELL[0] + middle), LEDGE - ledge
    far = difference(cell, sheet.getpixel((col * CELL[0] + 2, row * CELL[1] + 2)))
    under = y1 + 3
    paws = []
    for x in range(cell.width):
        if far.getpixel((x, under)) < 70:
            continue
        at = x + col * CELL[0] + dx
        # the arms are either side of the middle; what dips below the line
        # there (the chest, in the bin) goes with the line
        if abs(at - MIDDLE) < 2 * UNIT:
            continue
        if paws and at - paws[-1][1] <= 3:
            paws[-1][1] = at + 1
        else:
            paws.append([at, at + 1])
    paws = [(a, b) for a, b in paws if b - a > 0.7 * UNIT]
    return (dx, dy), paws, half


def read_trace(svg):
    """The trace's shapes, bottom first: (colour, subpaths)."""
    shapes = []
    for tag in re.findall(r'<path\b[^>]*>', svg.read_text()):
        d = re.search(r'\sd="([^"]*)"', tag)[1]
        colour = re.search(r'fill:\s*(#[0-9a-fA-F]{6})|fill="(#[0-9a-fA-F]{6})"', tag)
        shapes.append(((colour[1] or colour[2]) if colour else '#000000', subpaths(d)))
    return shapes


def numbers(values):
    """Path numbers from whole tenths, as short as they can be written."""
    out = ''
    for v in values:
        t = f'{v / 10:.1f}'.removesuffix('.0')
        t = t.replace('0.', '.', 1) if t.startswith(('0.', '-0.')) else t
        out += t if not out or t.startswith('-') else ' ' + t
    return out


def written(sub, move):
    """A subpath moved by `move`, its curves and lines relative (from whole
    tenths, so rounding does not add up)."""
    d, last = '', (0, 0)
    for cmd, pts in sub:
        at = [(round((x + move[0]) * 10), round((y + move[1]) * 10)) for x, y in pts]
        if cmd == 'Z':
            d += 'z'
        elif cmd == 'M':
            d += 'M' + numbers(at[0])
        else:
            d += cmd.lower() + numbers([v - last[i] for p in at for i, v in enumerate(p)])
        last = at[-1] if at else last
    return d


def cell_of(shapes, col, row, move):
    """The part of `shapes` in a cell, moved onto the frame's page."""
    mine = []
    for fill, subs in shapes:
        d = ''
        for sub in subs:
            xs = [p[0] for _, pts in sub for p in pts]
            ys = [p[1] for _, pts in sub for p in pts]
            x, y = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
            if (int(x // CELL[0]), int(y // CELL[1])) != (col, row):
                continue
            if (max(xs) - min(xs)) * (max(ys) - min(ys)) < 6:
                continue    # a speck
            d += written(sub, move)
        if d:
            mine.append((fill, d))
    return mine


def frame(shapes, paws, half):
    """The frame's SVG: the traced cat, darkening down into the bin, and its
    paws' shadow on the rim."""
    x0, tall = MIDDLE - SPAN / 2, LEDGE + PAWS * UNIT
    page = f'x="{x0:.1f}" y="0" width="{SPAN:.1f}" height="{tall:.1f}"'
    once = ''.join(f'<path id="a{i}" d="{d}"/>' for i, (_, d) in enumerate(shapes))
    ink = ''.join(f'<use href="#a{i}" fill="{f}"/>' for i, (f, _) in enumerate(shapes))
    clip = ''.join(f'<use href="#a{i}"/>' for i in range(len(shapes)))
    defs = (once + f'<clipPath id="cat">{clip}</clipPath>'
            f'<linearGradient id="inbin" gradientUnits="userSpaceOnUse" x1="0" y1="{LEDGE - 5 * UNIT:.1f}" '
            f'x2="0" y2="{LEDGE}"><stop offset="0" stop-color="#000" stop-opacity="0"/>'
            '<stop offset="1" stop-color="#000" stop-opacity="0.4"/></linearGradient>'
            '<radialGradient id="spare"><stop offset="0.65" stop-color="#000"/>'
            '<stop offset="1" stop-color="#000" stop-opacity="0"/></radialGradient>'
            f'<mask id="inside" maskUnits="userSpaceOnUse" {page}><rect {page} fill="#fff"/>'
            + ''.join(f'<ellipse cx="{(a + b) / 2:.1f}" cy="{LEDGE}" rx="{(b - a) / 2 * 1.4:.1f}" '
                      f'ry="{4 * UNIT:.1f}" fill="url(#spare)"/>' for a, b in paws)
            + '</mask>')
    shadow = ''
    for i, (a, b) in enumerate(paws):
        defs += (f'<clipPath id="hang{i}"><rect x="{a - UNIT:.1f}" y="{LEDGE + half + 3}" '
                 f'width="{b - a + 2 * UNIT:.1f}" height="{tall - LEDGE - half - 3:.1f}"/></clipPath>')
        shadow += (f'<g clip-path="url(#hang{i})"><g clip-path="url(#cat)">'
                   f'<rect {page} fill="#000"/></g></g>')
    top = LEDGE - half - 2
    cut = (f'<rect x="{x0:.1f}" y="0" width="{SPAN:.1f}" height="{top}"/>'
           + ''.join(f'<rect x="{a:.1f}" y="{top}" width="{b - a:.1f}" height="{tall - top:.1f}"/>'
                     for a, b in paws))
    defs += f'<clipPath id="cut">{cut}</clipPath>'
    under = (f'<g transform="translate({0.5 * UNIT:.1f} {0.9 * UNIT:.1f})" opacity="0.35">'
             f'{shadow}</g>')
    dark = (f'<g clip-path="url(#cat)"><g mask="url(#inside)"><rect x="{x0:.1f}" y="{LEDGE - 5 * UNIT:.1f}" '
            f'width="{SPAN:.1f}" height="{5 * UNIT:.1f}" fill="url(#inbin)"/></g></g>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x0:.1f} 0 {SPAN:.1f} {tall:.1f}" '
            f'width="{WIDTH}" height="{tall * WIDTH / SPAN:.2f}"><defs>{defs}</defs>'
            f'{under}<g clip-path="url(#cut)">{ink}{dark}</g></svg>\n')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('out')
    ap.add_argument('--sheets', default=str(Path.home() / 'Downloads/Alley/Main/Better'))
    a = ap.parse_args()
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    for file, name in SHEETS.items():
        sheet = Image.open(Path(a.sheets) / f'{file}.jpg').convert('RGB')
        shapes = read_trace(Path(a.sheets) / f'{file}.svg')
        bg = sheet.getpixel((2, 2))
        for n in range(16):
            col, row = n % 4, n // 4
            move, paws, half = measure(sheet, col, row, bg)
            (out / f'{name}_{n + 1}.svg').write_text(frame(cell_of(shapes, col, row, move), paws, half))
        print(name, 16, flush=True)


if __name__ == '__main__':
    main()
