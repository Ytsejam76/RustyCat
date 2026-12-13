#!/usr/bin/env python3
"""Trace the sheets of stone slabs, seen from above, into the alley's pavement.

    tools/trace_slabs.py whole.jpg earthy.jpg

Each sheet holds separate slabs on a plain page. Writes
assets/modern/alley/slabs/KIND_N.svg, KIND being whole or earthy (broken, the
breaks filled with earth), the slabs numbered along the rows. A slab's width and height are in the sheet's
pixels: the game lays it over a cell of its floor, whatever its size.

Needs what trace_plants.py needs.
"""

import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

from trace_plants import INK, SPECK, trace

SLABS = Path(__file__).resolve().parent.parent / "assets/modern/alley/slabs"
# Tracing: how much a slab is enlarged first, and into how many colours.
ENLARGE = 2
COLOURS = 12
# A slab and its loose stones are no further apart than twice this, in the
# sheet's pixels; two slabs are.
REACH = 14


def slabs(sheet):
    """Each slab of the sheet: its pixels and which of them are drawn."""
    pixels = np.array(Image.open(sheet).convert("RGB"))
    # from the border: the slabs cover more of the sheet than the page does
    border = np.concatenate([pixels[0], pixels[-1], pixels[:, 0], pixels[:, -1]])
    page = np.median(border, 0).astype(int)
    ink = np.abs(pixels.astype(int) - page).max(2) > INK
    labels, count = ndimage.label(ink, np.ones((3, 3)))
    sizes = ndimage.sum(ink, labels, range(1, count + 1))
    ink = np.isin(labels, 1 + np.flatnonzero(sizes >= SPECK))
    groups, _ = ndimage.label(ndimage.binary_dilation(ink, iterations=REACH))
    boxes = ndimage.find_objects(groups)
    # along the rows: by the row a slab's middle is in, then across
    height = max(b[0].stop - b[0].start for b in boxes)
    order = sorted(
        range(len(boxes)),
        key=lambda i: ((boxes[i][0].start + boxes[i][0].stop) // 2 // height, boxes[i][1].start),
    )
    for i in order:
        mine = ink & (groups == i + 1)
        ys, xs = np.nonzero(mine)
        crop = (slice(ys.min(), ys.max() + 1), slice(xs.min(), xs.max() + 1))
        yield pixels[crop], mine[crop]


def main():
    SLABS.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        for kind, sheet in zip(("whole", "earthy"), sys.argv[1:3], strict=True):
            for n, (piece, ink) in enumerate(slabs(sheet), 1):
                size = ink.shape[::-1]
                out = SLABS / f"{kind}_{n}.svg"
                trace(piece, ink, size, out, Path(work), ENLARGE, COLOURS)
                print(out.name, size, out.stat().st_size // 1024, "KB")


main()
