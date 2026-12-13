#!/usr/bin/env python3
"""Trace the sheet of grass and flowers into the alley's plants.

    tools/trace_plants.py grass.jpg atlas.json

Writes assets/modern/alley/plants/NAME.svg for each sprite the atlas names,
traced from the JPG (the drawings on a plain page). A plant's width and height
are its size in the game's world units.

Needs Inkscape 1.3 or later, and python3 with Pillow, numpy and scipy.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

PLANTS = Path(__file__).resolve().parent.parent / "assets/modern/alley/plants"
# The tallest plant's height in world units; the others keep their proportion.
TALLEST = 14.0
# Tracing: how much a plant is enlarged first, and into how many colours.
ENLARGE = 3
COLOURS = 12
# How far a pixel's colour is from the page's to be part of a drawing, and
# the least a piece of one covers (smaller ones are the JPG's noise).
INK = 70
SPECK = 12
# The kinds with pale petals: what their outlines enclose is theirs. In the
# others it is page showing through the leaves.
FLOWERING = ("wildflower", "mixed_clump")
# Tracing drops the lightest colour as the background: the drawing is kept
# darker than the white around it, and its colours restored afterwards.
DIMMED = 235


def plant(pixels, page, sprite):
    """The sprite's pixels and which of them are its drawing."""
    x, y = sprite["x"], sprite["y"]
    piece = pixels[y : y + sprite["height"], x : x + sprite["width"]]
    ink = np.abs(piece.astype(int) - page).max(2) > INK
    if sprite["name"].startswith(FLOWERING):
        ink = ndimage.binary_fill_holes(ink)
    labels, count = ndimage.label(ink, np.ones((3, 3)))
    sizes = ndimage.sum(ink, labels, range(1, count + 1))
    ink = np.isin(labels, 1 + np.flatnonzero(sizes >= SPECK))
    ys, xs = np.nonzero(ink)
    crop = (slice(ys.min(), ys.max() + 1), slice(xs.min(), xs.max() + 1))
    return piece[crop], ink[crop]


def trace(piece, ink, size, out, work, enlarge=ENLARGE, colours_wanted=COLOURS):
    """Trace the drawing into the SVG `out`, `size` world units."""
    h, w = ink.shape
    enlarged = (w * enlarge, h * enlarge)
    colours = np.array(Image.fromarray(piece).resize(enlarged, Image.BICUBIC))
    colours = (colours.astype(int) * DIMMED // 255).astype(np.uint8)
    cut = np.array(Image.fromarray(np.uint8(ink) * 255).resize(enlarged, Image.BICUBIC))
    colours[cut <= 127] = 255
    Image.fromarray(colours).save(work / "plant.png")
    subprocess.run(
        [
            "inkscape",
            "plant.png",
            f"--actions=select-all;object-trace:{colours_wanted},false,true,true,4,1.0,0.2;"
            "select-clear;select-by-element:image;delete;"
            "export-filename:plant.svg;export-plain-svg;export-do",
        ],
        cwd=work,
        check=True,
        capture_output=True,
        env=dict(os.environ, OMP_NUM_THREADS="1"),
    )
    svg = (work / "plant.svg").read_text()
    svg = re.sub(
        r"(fill:\s*#|fill=\"#)([0-9a-fA-F]{6})",
        lambda m: m[1]
        + "".join(
            f"{min(255, round(int(m[2][i:i + 2], 16) * 255 / DIMMED)):02x}"
            for i in (0, 2, 4)
        ),
        svg,
    )
    svg = re.sub(r"<defs[^>]*/>|<!--.*?-->\s*", "", svg, flags=re.S)
    # a tenth of an enlarged pixel is as fine as anyone sees
    svg = re.sub(
        r'(\sd=")([^"]*)',
        lambda m: m[1] + re.sub(r"-?\d+\.\d+", lambda n: f"{float(n[0]):.1f}", m[2]),
        svg,
    )
    for attribute, value in zip(("width", "height"), size):
        svg = re.sub(rf'\b{attribute}="[^"]*"', f'{attribute}="{value:.2f}"', svg, count=1)
    out.write_text(svg)


def main():
    jpg, atlas = sys.argv[1:3]
    pixels = np.array(Image.open(jpg).convert("RGB"))
    page = np.median(pixels.reshape(-1, 3), 0).astype(int)
    sprites = json.loads(Path(atlas).read_text())["sprites"]
    plants = [(s["name"], *plant(pixels, page, s)) for s in sprites]
    scale = TALLEST / max(ink.shape[0] for _, _, ink in plants)
    PLANTS.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        for name, piece, ink in plants:
            # the atlas is data from outside: a plain name only
            if not re.fullmatch(r"\w+", name):
                sys.exit(f"bad sprite name {name!r}")
            size = (ink.shape[1] * scale, ink.shape[0] * scale)
            trace(piece, ink, size, PLANTS / f"{name}.svg", Path(work))
            print(name, f"{size[0]:.1f} x {size[1]:.1f}")


if __name__ == "__main__":
    main()
