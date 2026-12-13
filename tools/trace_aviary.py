#!/usr/bin/env python3
"""Trace the bird cage room's paintings into its vectors.

    tools/trace_aviary.py FOLDER

FOLDER holds the paintings (see the names below): the room by moonlight, and
the sheet of the bird on a flat green page (tools/draw_cage.py draws its
cage). Writes
assets/modern/rooms/aviary/*.svg, whose width and height are world units.

The bird's poses share one scale, so it never changes size, and each is put
on a page of one size with its anchor in the middle: flying, the middle of
its body, found from its eye, so only its wings move; sitting, its feet.

Needs what trace_plants.py needs.
"""

import re
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

import trace_plants
from trace_plants import trace

OUT = Path(__file__).resolve().parent.parent / "assets/modern/rooms/aviary"

ROOM = "image_8df4c929.jpg"
BIRDS = "image_62c241.jpg"

# The room's painting is reshaped onto the game's screen: its back wall's
# sides, ceiling and floor lines (in shares of the painting) go to the
# original's (in world units), and its furniture lands on the game's.
ACROSS = ((0, 78 / 640, 562 / 640, 1), (0, 16, 304, 320))
DOWN = ((0, 118 / 360, 272 / 360, 1), (0, 56, 152, 200))
# The room's objects are traced; its ceiling, walls, floor and their light are
# gradients of the painting's own colours, so they blend without bands.
# Pixels to the world unit the objects are traced at, and their colours.
ROOM_DETAIL = 4
OBJECT_COLOURS = 14
# How near in colour to the wall or floor beside it a pixel is left out,
# how deep into a polygon at most (traced pixels), and how dark (the sum of
# its red, green and blue) an outline is.
ALIKE = 16
SLACK = 5
OUTLINE = 165
# The colours of what is traced: dimmed this far while tracing, so that the
# whites of the eyes stay apart from the page, which tracing drops.
DIM = 205

# Where things are in the painting (its pixels, 1344 by 756).
LEFT, RIGHT, CEILING, FLOOR, SKIRT = 163, 1181, 247, 571, 586
SURFACES = {
    "ceiling": [(0, 0), (1344, 0), (1344, 88), (RIGHT, CEILING), (LEFT, CEILING), (0, 88)],
    "back": [(LEFT, CEILING), (RIGHT, CEILING), (RIGHT, FLOOR), (LEFT, FLOOR)],
    "left": [(0, 88), (LEFT, CEILING), (LEFT, FLOOR), (0, 733)],
    "right": [(RIGHT, CEILING), (1344, 88), (1344, 733), (RIGHT, FLOOR)],
    "floor": [(0, 733), (LEFT, FLOOR), (RIGHT, FLOOR), (1344, 733), (1344, 756), (0, 756)],
}
# Where each surface's colours are read: columns across by rows down.
GRIDS = {
    "ceiling": ((8, 90, 170, 260, 370, 500, 670, 840, 980, 1090, 1180, 1260, 1336),
                (10, 80, 140, 195, 238)),
    "back": ((180, 240, 330, 450, 560, 670, 780, 880, 990, 1090, 1165),
             (256, 310, 350, 415, 470, 500, 540, 564)),
    "left": ((8, 50, 90, 125, 155), (110, 200, 290, 360, 400, 460, 540, 610, 700)),
    "right": ((1190, 1220, 1260, 1300, 1336), (110, 200, 300, 400, 500, 600, 700)),
    "floor": ((10, 90, 180, 270, 360, 450, 540, 660, 780, 870, 970, 1060, 1150, 1250, 1334),
              (578, 605, 640, 680, 715, 748)),
}


def chair(x):
    """A chair seen as the two by the window, its back's left edge at `x`."""
    d = x - 875
    return [(u + d, v) for u, v in [
        (875, 540), (879, 521), (890, 507), (908, 500), (925, 502), (940, 514),
        (947, 533), (950, 560), (949, 606), (943, 612), (943, 626), (942, 663),
        (932, 663), (931, 630), (915, 637), (914, 688), (904, 688), (903, 642),
        (851, 642), (850, 684), (841, 684), (840, 626), (852, 619), (877, 607),
        (875, 575)]]


def ellipse(cx, cy, rx, ry):
    return [(cx + rx * np.cos(a), cy + ry * np.sin(a)) for a in np.linspace(0, 2 * np.pi, 48)]


def box(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


# What is traced, each from the polygons that cover it.
OBJECTS = {
    "lamp": [
        [(170, 439), (205, 436), (240, 439), (247, 446), (249, 497), (234, 501), (216, 498),
         (198, 502), (180, 498), (161, 499), (161, 448)],
        box(196, 498, 213, 648), box(217, 498, 229, 529), ellipse(203, 657, 32, 12),
        ellipse(203, 647, 14, 7),
    ],
    "chair": [[
        (302, 540), (305, 520), (315, 506), (330, 499), (346, 500), (361, 508), (371, 522),
        (374, 545), (374, 605), (413, 607), (421, 613), (421, 627), (414, 631), (414, 670),
        (405, 670), (404, 633), (387, 637), (386, 691), (376, 691), (375, 638), (347, 638),
        (347, 665), (338, 665), (337, 637), (319, 635), (319, 684), (309, 684), (308, 631),
        (308, 620), (302, 578)]],
    "table": [
        ellipse(655, 577, 100, 20), box(561, 580, 574, 683), box(585, 590, 596, 634),
        box(715, 590, 726, 634), box(733, 580, 745, 686), box(566, 585, 744, 599),
    ],
    "chair_2": [chair(875)],
    "chair_3": [chair(1017)],
    "portrait": [box(414, 355, 476, 421)],
    "flower": [box(492, 333, 542, 392)],
    "cat_picture": [box(490, 408, 568, 468)],
    "sprig": [box(708, 346, 762, 415)],
    "boat": [box(774, 392, 823, 447)],
    "window": [
        box(859, 348, 1109, 362), box(869, 358, 928, 444), box(1039, 358, 1099, 444),
        box(926, 358, 1041, 429),
    ],
}
# How far from the page's colour a drawing's pixel is, and how much greener
# than it is red and blue a pixel of the page is.
INK = 45
GREEN = (35, 20)
# World units to a painting's pixel, for the bird.
BIRD_SCALE = 0.044
# The poses on the bird's sheet, along its rows: sitting, then flying.
SITTING = ("sit", "sing", "hop", "look")
FLYING = ("up", "level", "down")
# From a flying bird's eye to the middle of its body (painting pixels).
EYE_TO_BODY = (-60, 50)


def pieces(sheet):
    """Each drawing on the sheet, along its rows: its box, which pixels of
    it are drawn, and its pixels."""
    pixels = np.array(Image.open(sheet).convert("RGB")).astype(int)
    border = np.concatenate([pixels[0], pixels[-1], pixels[:, 0], pixels[:, -1]])
    page = np.median(border, 0)
    r, g, b = pixels[..., 0], pixels[..., 1], pixels[..., 2]
    ink = (np.abs(pixels - page).max(2) > INK) & ~((g > r + GREEN[0]) & (g > b + GREEN[1]))
    groups, _ = ndimage.label(ndimage.binary_dilation(ink, iterations=3))
    found = []
    for i, box in enumerate(ndimage.find_objects(groups), 1):
        mine = ink & (groups == i)
        if mine.sum() < 1500:
            continue
        ys, xs = np.nonzero(mine)
        crop = (slice(ys.min(), ys.max() + 1), slice(xs.min(), xs.max() + 1))
        found.append((crop, mine[crop], pixels[crop].astype(np.uint8)))
    lower = pixels.shape[0] // 2
    found.sort(key=lambda p: ((p[0][0].start + p[0][0].stop) // 2 > lower, p[0][1].start))
    return found


def eye(ink, pixels):
    """The middle of the bird's eye: its largest solid dark patch."""
    dark = ink & (pixels[..., 0] < 100) & (pixels[..., 1] < 75) & (pixels[..., 2] < 65)
    # the outlines are thinner than the eye
    solid = ndimage.binary_opening(dark, iterations=4)
    labels, count = ndimage.label(solid)
    sizes = ndimage.sum(solid, labels, range(1, count + 1))
    ys, xs = np.nonzero(labels == 1 + np.argmax(sizes))
    return xs.mean(), ys.mean()


def feet(ink):
    """The middle of what the bird stands on: its lowest rows."""
    ys, xs = np.nonzero(ink)
    low = ys >= ys.max() - 12
    return xs[low].mean(), ys.max()


def bird(folder, work):
    found = pieces(folder / BIRDS)
    assert len(found) == 8, f"{len(found)} poses on the bird's sheet"
    poses = []
    for name, (_, ink, pixels) in zip(SITTING, found[:4]):
        poses.append((name, ink, pixels, feet(ink)))
    for name, (_, ink, pixels) in zip(FLYING, found[4:7]):
        x, y = eye(ink, pixels)
        poses.append((name, ink, pixels, (x + EYE_TO_BODY[0], y + EYE_TO_BODY[1])))
    # half a page that holds every pose about its anchor
    half = [0, 0]
    for _, ink, _, (ax, ay) in poses:
        h, w = ink.shape
        half = [max(half[0], ax, w - ax), max(half[1], ay, h - ay)]
    half = [int(np.ceil(v)) + 1 for v in half]
    for name, ink, pixels, (ax, ay) in poses:
        page = np.full((2 * half[1], 2 * half[0], 3), 255, np.uint8)
        drawn = np.zeros(page.shape[:2], bool)
        x, y = half[0] - round(ax), half[1] - round(ay)
        h, w = ink.shape
        page[y : y + h, x : x + w] = pixels
        drawn[y : y + h, x : x + w] = ink
        size = (2 * half[0] * BIRD_SCALE, 2 * half[1] * BIRD_SCALE)
        trace(page, drawn, size, OUT / f"bird_{name}.svg", work, 2, 12)


def warp(x, y):
    """A point of the painting, in the world."""
    w, h = 1344, 756
    return (
        float(np.interp(x / w, ACROSS[0], ACROSS[1])),
        float(np.interp(y / h, DOWN[0], DOWN[1])),
    )


def points(polygon):
    return " ".join(f"{x:.2f},{y:.2f}" for x, y in (warp(*p) for p in polygon))


def reshaped(painting):
    """The painting on the game's screen, `ROOM_DETAIL` pixels to the unit."""
    w, h = painting.size
    out = Image.new("RGB", (320 * ROOM_DETAIL, 200 * ROOM_DETAIL))
    xs = list(zip(ACROSS[0], ACROSS[1]))
    ys = list(zip(DOWN[0], DOWN[1]))
    for (u0, x0), (u1, x1) in zip(xs, xs[1:]):
        for (v0, y0), (v1, y1) in zip(ys, ys[1:]):
            to = tuple(v * ROOM_DETAIL for v in (x0, y0, x1, y1))
            part = painting.resize(
                (to[2] - to[0], to[3] - to[1]), Image.LANCZOS, (u0 * w, v0 * h, u1 * w, v1 * h)
            )
            out.paste(part, to[:2])
    return out


def mask_of(polygons, size, place=lambda p: p):
    mask = Image.new("L", size)
    for polygon in polygons:
        ImageDraw.Draw(mask).polygon([place(p) for p in polygon], fill=255)
    return np.array(mask) > 0


def colour(pixels, free, x, y):
    """The painting's colour around (`x`, `y`), but for its objects: wide
    enough across to even the wallpaper's stripes out."""
    for reach in (24, 48, 96, 192):
        rows = slice(max(0, y - 5), y + 6)
        cols = slice(max(0, x - reach), x + reach + 1)
        found = pixels[rows, cols][free[rows, cols]]
        if len(found) > 60:
            break
    r, g, b = np.median(found, 0).astype(int)
    return f"#{r:02x}{g:02x}{b:02x}"


def surface(name, pixels, free, defs):
    """The surface filled with its grid of colours, each blending into the
    next both ways."""
    columns, rows = GRIDS[name]
    polygon = SURFACES[name]
    xs, ys = zip(*(warp(*p) for p in polygon))
    left, top = min(xs), min(ys)
    wide, high = max(xs) - left, max(ys) - top
    rect = f'x="{left:.2f}" y="{top:.2f}" width="{wide:.2f}" height="{high:.2f}"'
    defs.append(f'<clipPath id="{name}"><polygon points="{points(polygon)}"/></clipPath>')
    body = [f'<g clip-path="url(#{name})">']
    x0, x1 = warp(columns[0], 0)[0], warp(columns[-1], 0)[0]
    for j, row in enumerate(rows):
        stops = "".join(
            f'<stop offset="{(warp(x, 0)[0] - x0) / (x1 - x0):.4f}" '
            f'stop-color="{colour(pixels, free, x, row)}"/>'
            for x in columns
        )
        defs.append(
            f'<linearGradient id="{name}{j}" gradientUnits="userSpaceOnUse" '
            f'x1="{x0:.2f}" y1="0" x2="{x1:.2f}" y2="0">{stops}</linearGradient>'
        )
        if j == 0:
            body.append(f'<rect {rect} fill="url(#{name}{j})"/>')
            continue
        # this row's colours fade in from the row above's
        above, at = warp(0, rows[j - 1])[1], warp(0, row)[1]
        defs.append(
            f'<linearGradient id="{name}{j}a" gradientUnits="userSpaceOnUse" '
            f'x1="0" y1="{above:.2f}" x2="0" y2="{at:.2f}">'
            f'<stop offset="0" stop-color="white" stop-opacity="0"/>'
            f'<stop offset="1" stop-color="white"/></linearGradient>'
            f'<mask id="{name}{j}m" maskUnits="userSpaceOnUse" {rect}>'
            f'<rect {rect} fill="url(#{name}{j}a)"/></mask>'
        )
        body.append(f'<rect {rect} fill="url(#{name}{j})" mask="url(#{name}{j}m)"/>')
    return body + ["</g>"]


def wallpaper(name, columns):
    """The stripes and their little flowers, down the wall `name`."""
    body = [f'<g clip-path="url(#{name})">']
    for x, wide in columns:
        for offset, width, ink, opacity in (
            (-0.42, 0.16, "#1d2a14", 0.17),
            (-0.20, 0.07, "#f1f2c8", 0.10),
            (0.13, 0.07, "#f1f2c8", 0.10),
            (0.26, 0.16, "#1d2a14", 0.17),
        ):
            at = x + offset * wide
            body.append(
                f'<polygon points="{points(box(at, 0, at + width * wide, 756))}" '
                f'fill="{ink}" fill-opacity="{opacity}"/>'
            )
        for y in range(100, 740, 34):
            for dy, rx, ry in ((0, 0.10, 8), (13, 0.055, 4), (-13, 0.055, 4)):
                cy = y + dy
                diamond = [(x, cy - ry), (x + rx * wide, cy), (x, cy + ry), (x - rx * wide, cy)]
                body.append(
                    f'<polygon points="{points(diamond)}" fill="#f1f2c8" fill-opacity="0.11"/>'
                )
    return body + ["</g>"]


def glow(defs, name, x, y, rx, ry, ink, opacity, clip=None):
    """A soft pool of light or shade."""
    (cx, cy), (ex, _), (_, ey) = warp(x, y), warp(x + rx, y), warp(x, y + ry)
    rx, ry = max(ex - cx, 1.0), max(ey - cy, 1.0)
    defs.append(
        f'<radialGradient id="{name}"><stop offset="0" stop-color="{ink}" '
        f'stop-opacity="{opacity}"/><stop offset="0.55" stop-color="{ink}" '
        f'stop-opacity="{opacity * 0.55:.3f}"/><stop offset="1" stop-color="{ink}" '
        f'stop-opacity="0"/></radialGradient>'
    )
    clip = f' clip-path="url(#{clip})"' if clip else ""
    return (
        f'<ellipse cx="{cx:.2f}" cy="{cy:.2f}" rx="{rx:.2f}" ry="{ry:.2f}" '
        f'fill="url(#{name})"{clip}/>'
    )


def line(a, b, width, ink="#2b231c", opacity=1.0):
    (x0, y0), (x1, y1) = warp(*a), warp(*b)
    return (
        f'<line x1="{x0:.2f}" y1="{y0:.2f}" x2="{x1:.2f}" y2="{y1:.2f}" stroke="{ink}" '
        f'stroke-width="{width}" stroke-opacity="{opacity}" stroke-linecap="round"/>'
    )


def trimmed(pixels, mask):
    """`mask` without the wall or floor its polygons took in at their edges:
    from outside, in through what looks like the nearest pixel there, no
    deeper than the polygons' slack and never through a dark outline."""
    even = ndimage.median_filter(pixels, (3, 3, 1)).astype(int)
    # the nearest pixel a little way outside
    outside = ~ndimage.binary_dilation(mask, iterations=2)
    _, (ys, xs) = ndimage.distance_transform_edt(~outside, return_indices=True)
    alike = np.abs(even - even[ys, xs]).max(2) < ALIKE
    edge = mask & ~ndimage.binary_erosion(mask, iterations=SLACK)
    through = edge & alike & (even.sum(2) > OUTLINE)
    spill = ndimage.binary_propagation(~mask, mask=~mask | through)
    return mask & ~spill


def traced(name, polygons, picture, work):
    """The object's own paths, placed where it stands."""
    place = lambda p: tuple(v * ROOM_DETAIL for v in warp(*p))
    mask = trimmed(np.array(picture), mask_of(polygons, picture.size, place))
    ys, xs = np.nonzero(mask)
    crop = (slice(ys.min(), ys.max() + 1), slice(xs.min(), xs.max() + 1))
    piece, ink = np.array(picture)[crop], mask[crop]
    out = work / f"{name}.svg"
    trace(piece, ink, (1, 1), out, work, 2, OBJECT_COLOURS)
    svg = out.read_text()
    paths = re.findall(r"<path\b.*?/>", svg, re.S)
    paths = [re.sub(r'\s+id="[^"]*"', "", p) for p in paths]
    return (
        f'<g transform="translate({xs.min() / ROOM_DETAIL:.2f} {ys.min() / ROOM_DETAIL:.2f}) '
        f'scale({1 / (2 * ROOM_DETAIL):.5f})">' + "".join(paths) + "</g>"
    )


def room(folder, work):
    painting = Image.open(folder / ROOM).convert("RGB")
    pixels = np.array(painting)
    free = ~mask_of([p for o in OBJECTS.values() for p in o], painting.size)
    defs, body = [], []
    for name in SURFACES:
        body += surface(name, pixels, free, defs)

    # the wallpaper: its stripes closer together as the side walls go back
    body += wallpaper("back", [(x, 46) for x in range(190, 1181, 46)])
    body += wallpaper("left", [(x, w) for x, w in ((14, 42), (52, 36), (85, 31), (114, 27), (141, 24))])
    body += wallpaper("right", [(1344 - x, w) for x, w in ((14, 42), (52, 36), (85, 31), (114, 27), (141, 24))])

    # light on the walls: the lamp's and the moon's
    body.append(glow(defs, "lamp_high", 62, 390, 92, 96, "#ffd787", 0.42, "left"))
    body.append(glow(defs, "lamp_low", 112, 545, 96, 84, "#ffd787", 0.5, "left"))
    body.append(glow(defs, "lamp_back", 205, 470, 150, 170, "#ffcf7a", 0.28, "back"))
    defs.append(
        f'<linearGradient id="moon" gradientUnits="userSpaceOnUse" x1="0" '
        f'y1="{warp(0, 430)[1]:.2f}" x2="0" y2="{warp(0, 586)[1]:.2f}">'
        f'<stop offset="0" stop-color="#bfe0ff" stop-opacity="0.26"/>'
        f'<stop offset="1" stop-color="#bfe0ff" stop-opacity="0.02"/></linearGradient>'
    )
    body.append(
        f'<polygon points="{points([(930, 430), (1038, 430), (1110, 571), (848, 571)])}" '
        f'fill="url(#moon)" clip-path="url(#back)"/>'
    )

    # the skirting boards
    for board in (
        box(LEFT, FLOOR, RIGHT, SKIRT),
        [(0, 733), (LEFT, FLOOR), (LEFT, SKIRT), (0, 756)],
        [(1344, 733), (RIGHT, FLOOR), (RIGHT, SKIRT), (1344, 756)],
    ):
        x = int(np.clip(np.mean([p[0] for p in board]), 80, 1260))
        y = int(np.mean([p[1] for p in board]))
        body.append(f'<polygon points="{points(board)}" fill="{colour(pixels, free, x, min(y, 578))}"/>')

    # the floor's planks: their seams, and a few ends
    for y, ends in (
        (603, (330, 610, 930, 1180)),
        (628, (190, 500, 790, 1070)),
        (660, (360, 690, 1010, 1260)),
        (696, (120, 520, 860, 1150)),
        (736, (300, 700, 1040)),
    ):
        reach = (y - FLOOR) * (LEFT / (733 - FLOOR))
        body.append(line((LEFT - reach, y), (RIGHT + reach, y), 0.45, "#2a140b", 0.55))
        body.append(line((LEFT - reach, y + 3), (RIGHT + reach, y + 3), 0.3, "#f0b878", 0.16))
        for x in ends:
            body.append(line((x, y), (x - (672 - x) * 0.04, y + 22), 0.4, "#2a140b", 0.45))

    # what the furniture shades
    for n, (x, y, rx, ry, a) in enumerate((
        (203, 662, 70, 20, 0.45), (362, 682, 80, 26, 0.45), (655, 672, 135, 34, 0.55),
        (895, 684, 80, 24, 0.45), (1037, 684, 80, 24, 0.45),
    )):
        body.append(glow(defs, f"shade{n}", x, y, rx, ry, "#140a08", a))

    # where the surfaces meet
    for a, b in (
        ((LEFT, CEILING), (RIGHT, CEILING)), ((0, 88), (LEFT, CEILING)),
        ((1344, 88), (RIGHT, CEILING)), ((LEFT, CEILING), (LEFT, FLOOR)),
        ((RIGHT, CEILING), (RIGHT, FLOOR)), ((LEFT, FLOOR), (RIGHT, FLOOR)),
        ((0, 733), (LEFT, FLOOR)), ((1344, 733), (RIGHT, FLOOR)),
    ):
        body.append(line(a, b, 0.55))
    # the lamp's cord
    (x0, y0), (x1, y1), (x2, y2), (x3, y3) = (warp(*p) for p in ((180, 660), (140, 648), (130, 668), (97, 655)))
    body.append(
        f'<path d="M{x0:.2f},{y0:.2f}C{x1:.2f},{y1:.2f} {x2:.2f},{y2:.2f} {x3:.2f},{y3:.2f}" '
        f'fill="none" stroke="#2b1d14" stroke-width="0.6"/>'
    )

    picture = reshaped(painting)
    for name, polygons in OBJECTS.items():
        body.append(traced(name, polygons, picture, work))
    body.append(glow(defs, "shade_light", 205, 468, 62, 52, "#ffdf9a", 0.3))

    (OUT / "room.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200" viewBox="0 0 320 200">'
        + "<defs>" + "".join(defs) + "</defs>" + "".join(body) + "</svg>\n"
    )


def main():
    trace_plants.DIMMED = DIM
    folder = Path(sys.argv[1])
    OUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        for part in (room, bird):
            part(folder, Path(work))
    for path in sorted(OUT.glob("*.svg")):
        print(path.name, path.stat().st_size // 1024, "KB")


if __name__ == "__main__":
    main()
