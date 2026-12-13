#!/usr/bin/env python3
"""Trace the dancing cats painting into the vector art of the modern look.

    tools/trace_dancers.py SHEET [POSE=FRAME ...]

SHEET is a painting of a pair of cats in twelve poses (four across, three
down) on a plain green page. A FRAME is a larger painting of one pose on its
own, on the same green: it is traced instead of that pose's cell, and fitted
to the size and place the cell has. Writes assets/modern/dancers/dancer_PP.svg,
whose width and height are world units. All pages are one size, with the pair
in the middle across and the floor near the foot, so a jump stays a jump.

The painting is redrawn, not copied: one spline round each cat, flat colours,
the drawn lines on top and one curve for each whisker. An iris is too small in
the sheet to be traced, so every eye is drawn anew. Needs numpy, scipy,
Pillow and OpenCV.
"""

import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image
from scipy import ndimage
from scipy.interpolate import splev, splprep

OUT = Path(__file__).resolve().parent.parent / "assets/modern/dancers"
ACROSS, DOWN = 4, 3
# How many times larger than the painting it is traced: the sheet, a frame.
ENLARGE_SHEET, ENLARGE_FRAME = 8, 3
# The height of a standing cat in world units (the game's dancers are 35 high,
# its rows 36 apart), and the room left around the pages' cats.
HEIGHT, MARGIN = 33.0, 4

# Smoothing of a shape's edge, the least area traced, how loosely the splines
# follow, the pixels between the points they follow, and what turns how much
# within how many pixels to be a corner (all in traced pixels).
SOFT, SPECK = 3.0, 40
SLACK, EVERY, TURN, REACH = 2.2, 4, 55.0, 14
INK = (58, 34, 56)
OUTLINE = 8
# The flat colours of the drawing, the white second.
FILLS = (
    (192, 191, 196), (162, 158, 169), (230, 227, 226), (233, 168, 163),
    (80, 192, 203), (66, 145, 165), (198, 82, 182), (158, 62, 154),
    (132, 46, 142), (104, 36, 78), (222, 120, 136),
)
# A drawn iris, half across and half high, in traced pixels, and how much
# wider and higher the white of the eye is.
IRIS_X, IRIS_Y = 50, 58
WHITE_X, WHITE_Y = 1.45, 1.18


def corners(p):
    if len(p) < 4 * REACH:
        return []
    a = p - np.roll(p, REACH, 0)
    b = np.roll(p, -REACH, 0) - p
    cross = a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]
    turn = np.degrees(np.abs(np.arctan2(cross, (a * b).sum(1))))
    top = ndimage.maximum_filter1d(turn, 2 * REACH + 1, mode="wrap")
    found = []
    for i in np.flatnonzero((turn > TURN) & (turn >= top)):
        if not found or i - found[-1] > REACH:
            found.append(int(i))
    return found


def beziers(p, closed):
    """A smoothing spline through `p`, as its start and cubic pieces."""
    if closed:
        p = np.vstack([p, p[:1]])
    p = p[np.append(True, np.abs(np.diff(p, axis=0)).sum(1) > 0)]
    if len(p) < 5:
        return p[0], [(q, q, q) for q in p[1:]]
    w = np.ones(len(p))
    if not closed:
        w[[0, -1]] = 50.0
    spline, _ = splprep(p.T, w=w, k=3, s=len(p) * SLACK**2, per=closed)
    knots = np.unique(np.clip(spline[0], 0, 1))
    at = np.array(splev(knots, spline)).T
    slope = np.array(splev(knots, spline, der=1)).T
    out = []
    for n in range(len(knots) - 1):
        third = (knots[n + 1] - knots[n]) / 3
        out.append((at[n] + slope[n] * third, at[n + 1] - slope[n + 1] * third, at[n + 1]))
    return at[0], out


def outline(edge):
    """A closed outline as path data, splined from corner to corner."""
    edge = edge.astype(float)
    cuts = corners(edge)
    if not cuts:
        runs = [(edge[::EVERY], True)]
    else:
        runs = []
        for n, first in enumerate(cuts):
            last = cuts[(n + 1) % len(cuts)]
            stop = last + 1 if last > first else last + len(edge) + 1
            run = edge[np.arange(first, stop) % len(edge)]
            keep = np.unique(np.append(np.arange(0, len(run), EVERY), len(run) - 1))
            runs.append((run[keep], False))
    d = ""
    for points, closed in runs:
        start, pieces = beziers(points, closed)
        d = d or f"M{start[0]:.0f} {start[1]:.0f}"
        d += "".join(
            f"C{a[0]:.0f} {a[1]:.0f} {b[0]:.0f} {b[1]:.0f} {c[0]:.0f} {c[1]:.0f}"
            for a, b, c in pieces
        )
    return d + "Z"


def shapes(mask):
    found, _ = cv2.findContours(np.uint8(mask), cv2.RETR_LIST, cv2.CHAIN_APPROX_NONE)
    return "".join(
        outline(c[:, 0]) for c in found if cv2.contourArea(c) >= SPECK and len(c) >= 8
    )


def disc(n):
    return cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (n, n))


def smooth(mask, sigma=SOFT, level=0.5):
    return cv2.GaussianBlur(np.float32(mask), (0, 0), sigma) > level


def big(mask, least):
    """The mask without its blobs smaller than `least`."""
    _, labels, stats, _ = cv2.connectedComponentsWithStats(np.uint8(mask), connectivity=8)
    keep = stats[:, cv2.CC_STAT_AREA] >= least
    keep[0] = False
    return keep[labels]


def layer(mask, colour):
    d = shapes(mask)
    hexa = "".join(f"{int(v):02x}" for v in colour)
    return f'<path fill="#{hexa}" fill-rule="evenodd" d="{d}"/>' if d else ""


def whiskers(hairs, enlarge):
    """Each hair as one curve, through its two ends and its middle."""
    n, labels = cv2.connectedComponents(np.uint8(hairs), connectivity=8)
    out = ""
    for k in range(1, n):
        ys, xs = np.nonzero(labels == k)
        if len(xs) < 80:
            continue
        points = np.stack([xs, ys], 1).astype(float)
        mid = points.mean(0)
        _, _, axes = np.linalg.svd(points - mid, full_matrices=False)
        along = (points - mid) @ axes[0]
        length = along.max() - along.min()
        if length < 4 * enlarge or length < 5 * ((points - mid) @ axes[1]).std():
            continue
        middle = (along.min() + along.max()) / 2
        ends = (along.min() + length * 0.04, middle, along.max() - length * 0.04)
        at = [points[np.abs(along - v) < length * 0.08].mean(0) for v in ends]
        if any(np.isnan(q).any() for q in at):
            continue
        a, m, b = at
        if abs(b[0] - a[0]) < 1.4 * abs(b[1] - a[1]):
            continue
        c = 2 * m - (a + b) / 2
        # light, not dark: the game's page is black
        out += (
            '<path fill="none" stroke="#c9c6cf" stroke-width="7" stroke-linecap="round" '
            f'd="M{a[0]:.0f} {a[1]:.0f}Q{c[0]:.0f} {c[1]:.0f} {b[0]:.0f} {b[1]:.0f}"/>'
        )
    return out


def in_fur(large, cx, cy, rx, ry):
    """Whether there is fur and white about this spot, as about an eye (and
    not about a purple cuff)."""
    yy, xx = np.ogrid[: large.shape[0], : large.shape[1]]
    far = np.hypot((xx - cx) / rx, (yy - cy) / ry)
    ring = large[(far > 1.2) & (far < 2.2)].astype(int)
    return ((ring.max(1) - ring.min(1) < 30) & (ring.max(1) > 140)).mean() >= 0.4


def find_eyes(iris, large, body):
    """Where the painted irises, small as they are, show."""
    n, marks, stats, centres = cv2.connectedComponentsWithStats(np.uint8(iris))
    top, foot = np.nonzero(body.any(1))[0][[0, -1]]
    found = []
    for i in range(1, n):
        x, y, w, h, area = stats[i]
        # small round blobs, on the face
        if not (500 < area < 30000 and max(w, h) < 24 * ENLARGE_SHEET):
            continue
        if not 0.15 < (centres[i][1] - top) / (foot - top) < 0.55:
            continue
        cx, cy = x + w / 2, y + h - IRIS_Y
        if not in_fur(large, cx, cy, IRIS_X, IRIS_Y):
            continue
        # (one iris can show as two pieces)
        if not any(abs(cx - u) < 1.7 * IRIS_X and abs(cy - v) < IRIS_Y for u, v in found):
            found.append((cx, cy))
    return sorted(found)


def whites(found):
    """The white of each eye, as ellipses: it reaches further outwards, away
    from the cat's other eye."""
    out = []
    for cx, cy in found:
        other = [u for u, v in found if 0 < abs(u - cx) < 8 * IRIS_X and abs(v - cy) < 2 * IRIS_Y]
        outward = np.sign(cx - other[0]) if other else 0
        out.append((cx + outward * 0.2 * IRIS_X, cy, WHITE_X * IRIS_X, WHITE_Y * IRIS_Y))
    return out


def drawn_eyes(found):
    """Each eye whole: its white, lid, iris and glints."""
    ink = "".join(f"{v:02x}" for v in INK)
    out = ""
    for (cx, cy), (wx, wy, rx, ry) in zip(found, whites(found)):
        out += (
            f'<ellipse cx="{wx:.0f}" cy="{wy:.0f}" rx="{rx:.0f}" ry="{ry:.0f}" '
            f'fill="#f2f0f1" stroke="#{ink}" stroke-width="7"/>'
        )
        for dx, dy, size, fill in (
            (0, 0, 1.08, "#3a2238"),
            (0, 0.02, 0.89, "#9c3aaa"),
            (0, -0.08, 0.57, "#32123e"),
            (-0.3, -0.34, 0.3, "#ffffff"),
            (0.34, 0.38, 0.14, "#ffffff"),
        ):
            out += (
                f'<ellipse cx="{cx + dx * IRIS_X:.0f}" cy="{cy + dy * IRIS_Y:.0f}" '
                f'rx="{size * IRIS_X:.0f}" ry="{size * IRIS_Y:.0f}" fill="{fill}"/>'
            )
        # the lid, over the top of the eye
        out += (
            f'<path fill="none" stroke="#{ink}" stroke-width="20" stroke-linecap="round" '
            f'd="M{wx - rx:.0f} {wy - 0.1 * ry:.0f}C{wx - rx:.0f} {wy - 1.35 * ry:.0f} '
            f'{wx + rx:.0f} {wy - 1.35 * ry:.0f} {wx + rx:.0f} {wy - 0.1 * ry:.0f}"/>'
        )
    return out


def darken_mouths(pick, lines, body):
    """Nothing light inside a mouth: what the mouth's lines close in is dark,
    but for the tongue. A muzzle is found between its two blushes."""
    white, blush, dark, tongue = 2, 3, 9, 10
    top, foot = np.nonzero(body.any(1))[0][[0, -1]]
    n, _, stats, centres = cv2.connectedComponentsWithStats(np.uint8(pick == blush))
    cheeks = [
        complex(*centres[i])
        for i in range(1, n)
        if 1200 < stats[i, cv2.CC_STAT_AREA] < 14000
        and 0.25 < (centres[i][1] - top) / (foot - top) < 0.65
    ]
    walls = cv2.dilate(np.uint8(lines), disc(7)) > 0
    n, marks, stats, centres = cv2.connectedComponentsWithStats(
        np.uint8(body & ~walls), connectivity=4
    )
    height, width = lines.shape
    for a in cheeks:
        for b in cheeks:
            apart = abs(b - a)
            if not (b.real > a.real and 180 < apart < 460):
                continue
            if abs(b.imag - a.imag) > 0.35 * apart:
                continue
            down = (b - a) / apart * 1j
            mouth = (a + b) / 2 + down * 0.1 * apart
            yy, xx = np.ogrid[:height, :width]
            zone = np.hypot((xx - mouth.real) / (0.26 * apart), (yy - mouth.imag) / (0.24 * apart)) < 1
            # (two paws' pads are no cheeks: a muzzle is white between them)
            if (pick[zone & ~lines] == white).mean() < 0.2:
                continue
            parts = []
            for i in range(1, n):
                at = complex(*centres[i]) - mouth
                below = (at * down.conjugate()).real
                if stats[i, cv2.CC_STAT_AREA] > 0.1 * apart**2 or abs(at) > 0.22 * apart:
                    continue
                if below >= -0.08 * apart:
                    parts.append((below, i))
            for below, i in parts:
                inside = (cv2.dilate(np.uint8(marks == i), disc(9)) > 0) & ~lines
                # the tongue lies lowest: nothing above it is pink
                lowest = below > max(parts)[0] - 0.04 * apart
                pink = inside & ((pick == blush) | (pick == tongue)) & lowest
                pick[inside] = dark
                pick[pink] = tongue


def trace(art, mine, page, enlarge):
    """The cats of `art` marked by `mine`, as SVG, with the corner of the
    painting its coordinates start from."""
    ys, xs = np.nonzero(mine)
    x0, y0, x1, y1 = xs.min() - 4, ys.min() - 4, xs.max() + 5, ys.max() + 5
    near_cats = cv2.dilate(np.uint8(mine), disc(41))[y0:y1, x0:x1]
    mine = mine[y0:y1, x0:x1]
    # what is not the cats is made line-dark, so no green bleeds into the edge
    crop = art[y0:y1, x0:x1].copy()
    crop[~mine] = INK
    crop = cv2.bilateralFilter(crop, 5, 30, 3)
    size = ((x1 - x0) * enlarge, (y1 - y0) * enlarge)
    large = cv2.resize(crop, size, interpolation=cv2.INTER_CUBIC)
    cover = cv2.resize(np.float32(mine), size, interpolation=cv2.INTER_CUBIC)
    # the body, without the hairs that stick out of it
    body = cv2.morphologyEx(np.uint8(smooth(cover, 2.0, 0.45)), cv2.MORPH_OPEN, disc(33))
    body = smooth(body)

    # whiskers are too thin for the green cut: what is darker than the page,
    # on the face (the upper half of a cat)
    dark = np.float32(art[y0:y1, x0:x1, 1] < page[1] - 45) * near_cats
    dark = smooth(cv2.resize(dark, size, interpolation=cv2.INTER_CUBIC), 1.5, 0.4)
    hairs = dark & ~(cv2.dilate(np.uint8(body), disc(23)) > 0)
    top, foot = np.nonzero(body.any(1))[0][[0, -1]]
    hairs[int(top + 0.55 * (foot - top)) :] = False
    hairs[: int(top + 0.2 * (foot - top))] = False

    # the drawn lines: dark, or darker than what is around them
    value = large.max(2)
    hat = cv2.morphologyEx(value, cv2.MORPH_BLACKHAT, disc(33))
    lines = (value < 105) | ((hat > 50) & (value < 170))
    # irises are dark too, but a clear purple
    c = large.astype(int)
    iris = (c[..., 2] > 100) & (c[..., 0] > 80) & (c[..., 2] - c[..., 1] > 55)
    iris = cv2.morphologyEx(np.uint8(iris), cv2.MORPH_OPEN, disc(17))
    eyes = find_eyes(iris, large, body)
    # the whole of each eye is drawn anew, so nothing is traced under it
    eyeballs = np.zeros(body.shape, np.uint8)
    for x, y, rx, ry in whites(eyes):
        cv2.ellipse(eyeballs, (int(x), int(y)), (int(rx) + 4, int(ry) + 4), 0, 0, 360, 1, -1)
        # (further below, where the painted lower lid would show as a ring)
        low = (int(rx) + 52, int(ry) + 44)
        cv2.ellipse(eyeballs, (int(x), int(y)), low, 0, 0, 180, 1, -1)
    # (the outline all round, so that no colour shows between it and the edge)
    rim = body & ~(cv2.erode(np.uint8(body), disc(15)) > 0)
    lines = big(smooth((lines & body) | rim, 2.5), 120)

    # colours, told apart away from the lines and then grown in under them
    near = np.stack([((large.astype(np.float32) - c) ** 2).sum(2) for c in FILLS]).argmin(0)
    sure = body & ~(cv2.dilate(np.uint8(lines), disc(23)) > 0)
    say = np.stack(
        [cv2.GaussianBlur(np.float32((near == n) & sure), (0, 0), 4) for n in range(len(FILLS))]
    )
    pick = say.argmax(0)
    known = sure & (say.max(0) > 0.3)
    keep = known.copy()
    for n, colour in enumerate(FILLS):
        this = (pick == n) & known
        # slivers (soft edges mixing) are taken by their neighbours
        broad = cv2.morphologyEx(np.uint8(this), cv2.MORPH_OPEN, disc(11)) > 0
        keep &= ~(this & ~big(broad, 150 if min(colour) > 200 else 450))
    _, (iy, ix) = ndimage.distance_transform_edt(~keep, return_indices=True)
    pick = pick[iy, ix]

    darken_mouths(pick, lines, body)
    # (a highlight on a forehead would be a white blob by itself)
    top, foot = np.nonzero(body.any(1))[0][[0, -1]]
    brow = pick[: int(top + 0.22 * (foot - top))]
    brow[brow == 2] = 0
    lines &= eyeballs == 0
    pick[eyeballs > 0] = 0
    # pinholes between lines are closed (but not teeth and glints, white)
    holes = body & ~lines
    lines |= holes & ~big(holes, 500) & (pick != 2) & (eyeballs == 0)

    d = shapes(body)
    ink = "".join(f"{v:02x}" for v in INK)
    out = (
        f'<path fill="#c0bfc4" stroke="#{ink}" stroke-width="{OUTLINE * 2}" '
        f'stroke-linejoin="round" d="{d}"/>'
    )
    # each colour spreads a little under its neighbours, so that smoothing
    # them one by one leaves no gaps between
    for n, colour in enumerate(FILLS[1:], 1):
        out += layer(smooth(cv2.dilate(np.uint8(pick == n), disc(11))) & body, colour)
    out += (
        f'<path fill="none" stroke="#{ink}" stroke-width="{OUTLINE}" '
        f'stroke-linejoin="round" d="{d}"/>'
    )
    out += layer(lines, INK) + drawn_eyes(eyes) + whiskers(hairs, enlarge)
    return out, (x0, y0)


def painting(path):
    """The painting, its page colour and where it has cats."""
    art = np.array(Image.open(path).convert("RGB"))
    page = np.median(art[:30].reshape(-1, 3), 0)
    r, g, b = (art[..., n].astype(int) for n in range(3))
    ink = (np.abs(art.astype(int) - page).max(2) > 45) & ~((g > r + 35) & (g > b + 20))
    return art, page, big(ink, 60)


def box(mask):
    ys, xs = np.nonzero(mask)
    return xs.min(), ys.min(), xs.max() + 1, ys.max() + 1


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    frames = {int(a.split("=", 1)[0]): a.split("=", 1)[1] for a in sys.argv[2:]}
    art, page, ink = painting(sys.argv[1])
    high, wide = ink.shape[0] // DOWN, ink.shape[1] // ACROSS
    # every blob belongs to the cell its middle is in
    labels, n = ndimage.label(ink, np.ones((3, 3)))
    cell_of = [-1] + [
        int(y // high) * ACROSS + int(x // wide)
        for y, x in ndimage.center_of_mass(ink, labels, range(1, n + 1))
    ]
    cells = np.array(cell_of)[labels]
    boxes = [box(cells == k) for k in range(ACROSS * DOWN)]
    # each row of the sheet stands on one floor
    floors = [max(b[3] for b in boxes[r * ACROSS :][:ACROSS]) for r in range(DOWN)]

    poses = []
    for k, (left, top, right, bottom) in enumerate(boxes):
        centre, floor = (left + right) / 2, floors[k // ACROSS]
        if k + 1 in frames:
            large, green, cats = painting(frames[k + 1])
            drawing, (x0, y0) = trace(large, cats, green, ENLARGE_FRAME)
            fl, _, fr, fb = box(cats)
            # as wide as the cell's pair, over the same middle and feet
            fit = (right - left) / (fr - fl)
            at = (fit * (x0 - (fl + fr) / 2), bottom - floor + fit * (y0 - fb))
            scale = fit / ENLARGE_FRAME
        else:
            drawing, (x0, y0) = trace(art, cells == k, page, ENLARGE_SHEET)
            at = (x0 - centre, y0 - floor)
            scale = 1 / ENLARGE_SHEET
        poses.append(
            f'<g transform="translate({at[0]:.2f} {at[1]:.2f}) scale({scale:.5f})">{drawing}</g>'
        )

    # one page for all: the widest and tallest pose, about the floor
    half = max((b[2] - b[0]) / 2 for b in boxes) + MARGIN
    above = max(floors[k // ACROSS] - b[1] for k, b in enumerate(boxes)) + MARGIN
    unit = HEIGHT / (boxes[0][3] - boxes[0][1])
    OUT.mkdir(exist_ok=True)
    for k, pose in enumerate(poses, 1):
        (OUT / f"dancer_{k:02d}.svg").write_text(
            '<svg xmlns="http://www.w3.org/2000/svg" '
            f'width="{2 * half * unit:.2f}" height="{(above + MARGIN) * unit:.2f}" '
            f'viewBox="{-half:.0f} {-above:.0f} {2 * half:.0f} {above + MARGIN:.0f}">'
            f"{pose}</svg>\n"
        )
    print(
        f"page {2 * half * unit:.2f} x {(above + MARGIN) * unit:.2f}, "
        f"below the floor {MARGIN * unit:.2f}, "
        f"pair {max(b[2] - b[0] for b in boxes) * unit:.2f} wide at most, "
        f"cats {(boxes[0][2] - boxes[0][0]) * unit / 4:.2f} from the middle"
    )


if __name__ == "__main__":
    main()
