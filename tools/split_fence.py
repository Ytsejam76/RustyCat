"""Cut the fence's planks out of the title backdrop, so the game can shuffle them.

    scratch/venv/bin/python -I tools/split_fence.py BACKDROP.svg OUT_BACKDROP.svg OUT_FENCE.svg

The backdrop is a flat list of traced shapes. A plank is one tall shape whose
top is in the fence's top band; its grain, outline and nail shapes are the
smaller shapes in the fence band whose middle lies across it. Each plank goes
into OUT_FENCE.svg as a group `plank-NN` (left to right), its board shape
`plank-NN-board`, on the same page and in the same drawing order; everything
else stays in OUT_BACKDROP.svg, but for its black page-sized base. Drawn
one over the other on black, the two look exactly like the original.
"""

import copy
import sys

from lxml import etree
from svgpathtools import parse_path

NS = "{http://www.w3.org/2000/svg}"
TOP_BAND = (360.0, 410.0)  # where plank tops are
FENCE_BAND = (355.0, 612.0)  # top of the planks to the pavement

src, out_backdrop, out_fence = sys.argv[1:4]
tree = etree.parse(src)
root = tree.getroot()
paths = []
for p in root.iter(NS + "path"):
    try:
        x0, x1, y0, y1 = parse_path(p.get("d")).bbox()
    except Exception:
        continue
    assert not p.get("transform"), "shapes with transforms aren't handled"
    paths.append((p, x0, x1, y0, y1))

planks = sorted(((p, x0, x1) for p, x0, x1, y0, y1 in paths
                 if TOP_BAND[0] <= y0 <= TOP_BAND[1] and y1 > 500), key=lambda t: t[1])
width = sum(x1 - x0 for _, x0, x1 in planks) / len(planks)
owner = {id(p): i for i, (p, _, _) in enumerate(planks)}
for p, x0, x1, y0, y1 in paths:
    if id(p) in owner or not (y0 >= FENCE_BAND[0] and y1 <= FENCE_BAND[1]) or x1 - x0 > width * 1.2:
        continue
    mid = (x0 + x1) / 2
    for i, (_, px0, px1) in enumerate(planks):
        if px0 <= mid <= px1:
            owner[id(p)] = i
            break

fence = copy.deepcopy(root)
for el in list(fence):
    if etree.QName(el).localname not in ("defs",):
        fence.remove(el)
groups = [etree.SubElement(fence, NS + "g", id=f"plank-{i:02d}") for i in range(len(planks))]
for i, (p, _, _) in enumerate(planks):
    p.set("id", f"plank-{i:02d}-board")  # the board itself: its top is the plank's top
for p, *_ in paths:  # document order: each plank's shapes keep their stacking
    i = owner.get(id(p))
    if i is not None:
        p.getparent().remove(p)
        groups[i].append(p)
etree.ElementTree(fence).write(out_fence, xml_declaration=True, encoding="UTF-8")
# The black page-sized base under everything: the game fills the scene black
# itself, so the buildings can be backed by a stretched copy (title.rs).
w, h = (float(v) for v in root.get("viewBox").split()[2:])
for p, x0, x1, y0, y1 in paths:
    if x1 - x0 >= w * 0.99 and y1 - y0 >= h * 0.99 and p.getparent() is not None:
        p.getparent().remove(p)
tree.write(out_backdrop, xml_declaration=True, encoding="UTF-8")
moved = sum(len(g) for g in groups)
print(f"{len(planks)} planks, average width {width:.1f}; {moved} shapes moved to the fence, "
      f"{len(paths) - moved} left in the backdrop")
