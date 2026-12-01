"""Cut a sheet of traced drawings (graffiti, litter) into one SVG per drawing.

    scratch/venv/bin/python -I tools/split_sheet.py SHEET.svg OUT_DIR PREFIX [--pad P] [--min M]

The sheet is a flat list of shapes. Shapes whose boxes come within PAD
(sheet units, default 4) of each other belong to one drawing, as a graffiti
and its drips do. Each drawing goes into OUT_DIR/PREFIX_NN.svg (numbered left
to right, top to bottom, in rows), its page cut to the drawing, in the
sheet's units and drawing order, with the gradients it uses. Drawings
smaller than MIN (sheet units, default 6) across and down are specks left
by the tracing and are skipped.
"""

import argparse
import copy
import os

from lxml import etree
from svgpathtools import parse_path

NS = "{http://www.w3.org/2000/svg}"

ap = argparse.ArgumentParser()
ap.add_argument("sheet")
ap.add_argument("out_dir")
ap.add_argument("prefix")
ap.add_argument("--pad", type=float, default=4.0)
ap.add_argument("--min", type=float, default=6.0)
args = ap.parse_args()

root = etree.parse(args.sheet).getroot()
ids = {el.get("id"): el for el in root.iter() if el.get("id")}
shapes = []
for p in root.iter(NS + "path"):
    assert not p.get("transform"), "shapes with transforms aren't handled"
    x0, x1, y0, y1 = parse_path(p.get("d")).bbox()
    shapes.append((p, [x0, x1, y0, y1]))

pad = args.pad
# Union-find over boxes that come near, swept along x to keep it quick.
parent = list(range(len(shapes)))


def find(i):
    while parent[i] != i:
        parent[i] = parent[parent[i]]
        i = parent[i]
    return i


order = sorted(range(len(shapes)), key=lambda i: shapes[i][1][0])
active = []
for i in order:
    a = shapes[i][1]
    active = [j for j in active if shapes[j][1][1] + pad >= a[0]]
    for j in active:
        b = shapes[j][1]
        if not (a[2] > b[3] + pad or a[3] < b[2] - pad):
            parent[find(i)] = find(j)
    active.append(i)

groups = {}
for i in range(len(shapes)):
    groups.setdefault(find(i), []).append(i)


def box(idx):
    return (min(shapes[i][1][0] for i in idx), max(shapes[i][1][1] for i in idx),
            min(shapes[i][1][2] for i in idx), max(shapes[i][1][3] for i in idx))


drawings = [sorted(idx) for idx in groups.values()
            if (lambda b: b[1] - b[0] >= args.min and b[3] - b[2] >= args.min)(box(idx))]
# In rows of about 60 units, left to right.
drawings.sort(key=lambda idx: (round(box(idx)[2] / 60), box(idx)[0]))
os.makedirs(args.out_dir, exist_ok=True)
for n, idx in enumerate(drawings, 1):
    x0, x1, y0, y1 = box(idx)
    svg = etree.Element(NS + "svg", nsmap={None: NS[1:-1]})
    svg.set("viewBox", f"{x0:.2f} {y0:.2f} {x1 - x0:.2f} {y1 - y0:.2f}")
    svg.set("width", f"{x1 - x0:.2f}")
    svg.set("height", f"{y1 - y0:.2f}")
    defs = etree.SubElement(svg, NS + "defs")
    for i in idx:
        p = copy.deepcopy(shapes[i][0])
        fill = p.get("fill") or ""
        if fill.startswith("url(#") and fill[5:-1] in ids:
            defs.append(copy.deepcopy(ids[fill[5:-1]]))
        svg.append(p)
    if not len(defs):
        svg.remove(defs)
    etree.ElementTree(svg).write(os.path.join(args.out_dir, f"{args.prefix}_{n:02d}.svg"),
                                 xml_declaration=True, encoding="UTF-8")
print(f"{len(shapes)} shapes, {len(drawings)} drawings")
