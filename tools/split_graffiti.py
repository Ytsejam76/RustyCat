"""Group the fence's graffiti into pieces, so the game can scatter them.

    scratch/venv/bin/python -I tools/split_graffiti.py GRAFFITI.svg OUT.svg

The graffiti layer is a flat list of shapes. Shapes whose boxes touch (within
PAD page units) belong to one piece. Each piece goes into a group
`graffiti-N` (left to right), on the same page and in the same drawing order,
so the file still looks exactly as drawn.
"""

import sys

from lxml import etree
from svgpathtools import parse_path

NS = "{http://www.w3.org/2000/svg}"
PAD = 12.0

src, out = sys.argv[1:3]
tree = etree.parse(src)
root = tree.getroot()
shapes = []
for p in root.iter(NS + "path"):
    assert not p.get("transform"), "shapes with transforms aren't handled"
    x0, x1, y0, y1 = parse_path(p.get("d")).bbox()
    shapes.append((p, [x0, x1, y0, y1]))


def near(a, b):
    return not (a[0] > b[1] + PAD or a[1] < b[0] - PAD or a[2] > b[3] + PAD or a[3] < b[2] - PAD)


# Union-find over touching boxes.
parent = list(range(len(shapes)))


def find(i):
    while parent[i] != i:
        parent[i] = parent[parent[i]]
        i = parent[i]
    return i


for i in range(len(shapes)):
    for j in range(i + 1, len(shapes)):
        if near(shapes[i][1], shapes[j][1]):
            parent[find(i)] = find(j)
pieces = {}
for i, (_, b) in enumerate(shapes):
    pieces.setdefault(find(i), []).append(i)
order = sorted(pieces.values(), key=lambda idx: min(shapes[i][1][0] for i in idx))
piece_of = {i: n for n, idx in enumerate(order) for i in idx}
groups = [etree.Element(NS + "g", id=f"graffiti-{n}") for n in range(len(order))]
first = {}
for i, (p, _) in enumerate(shapes):  # document order within each piece
    n = piece_of[i]
    if n not in first:
        first[n] = p
        p.addprevious(groups[n])
    p.getparent().remove(p)
    groups[n].append(p)
tree.write(out, xml_declaration=True, encoding="UTF-8")
for n, idx in enumerate(order):
    b = [min(shapes[i][1][0] for i in idx), max(shapes[i][1][1] for i in idx),
         min(shapes[i][1][2] for i in idx), max(shapes[i][1][3] for i in idx)]
    print(f"graffiti-{n}: {len(idx)} shapes, x {b[0]:.0f}-{b[1]:.0f}, y {b[2]:.0f}-{b[3]:.0f}")
