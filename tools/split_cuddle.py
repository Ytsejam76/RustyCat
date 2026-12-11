"""Split the cuddle sheet (one SVG, 4 x 2 frames of 864 x 855) into one SVG per frame.

    python3 tools/split_cuddle.py SHEET.svg FRAME.png... OUT_DIR PREFIX
                                  [--blur 3] [--erode 6] [--page-height 34]

SHEET.svg is the sheet traced in stacked layers (each path a colour, the
lowest ones a page-sized rectangle with holes); FRAME.png are the eight
cut-outs it was traced from (in reading order), used only for their alpha:
the cut-out had a green halo and the trace has the green background, so each
frame is clipped to its silhouette, drawn in (a hair) smaller than the
cut-out. Every subpath goes to the frame its box is in; the page-sized
rectangles become one frame's. The layers are blurred a little (`--blur`,
in pixels of the sheet) so the steps between them blend, over a cream
underlay so the holes of the brightest layer are not clear.
"""
import argparse
import re
from pathlib import Path

import cv2
import numpy as np
from lxml import etree
from scipy import ndimage

COLS, ROWS, FW, FH = 4, 2, 864, 855
NS = 'http://www.w3.org/2000/svg'


def chaikin(pts):
    nxt = np.roll(pts, -1, axis=0)
    out = np.empty((len(pts) * 2, 2), np.float32)
    out[0::2] = 0.75 * pts + 0.25 * nxt
    out[1::2] = 0.25 * pts + 0.75 * nxt
    return out


def outline(mask):
    """The loops round `mask` as one smooth even-odd path, in pixels."""
    cs, _ = cv2.findContours(mask.astype(np.uint8), cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    parts = []
    for c in cs:
        if len(c) < 8 or abs(cv2.contourArea(c)) < 200:
            continue
        pts = cv2.approxPolyDP(c, 1.5, True)[:, 0, :].astype(np.float32) + 0.5
        pts = chaikin(chaikin(pts))
        parts.append('M' + ' L'.join(f'{x:.1f},{y:.1f}' for x, y in pts) + 'Z')
    return ''.join(parts)


def luma(hex_colour):
    r, g, b = (int(hex_colour[i:i + 2], 16) for i in (1, 3, 5))
    return 0.3 * r + 0.59 * g + 0.11 * b


def unfringe(hex_colour):
    """The cut-out's halo was traced as dark greens (the outlines at the edge).
    A dark colour that leans green gets its green pulled to the mean of red and
    blue: brown-grey or blue-black instead. Light greens (the eyes) stay."""
    r, g, b = (int(hex_colour[i:i + 2], 16) for i in (1, 3, 5))
    if luma(hex_colour) <= 115 and g > r + 2 and g > b + 2:
        g = min(g, (r + b) // 2 + 2)
    return f'#{r:02x}{g:02x}{b:02x}'


def light_green(hex_colour):
    r, g, b = (int(hex_colour[i:i + 2], 16) for i in (1, 3, 5))
    return luma(hex_colour) > 100 and g > r + 8 and g > b + 4


def centre(sub):
    x0, x1, y0, y1 = bbox(sub)
    return (x0 + x1) / 2, (y0 + y1) / 2


def edge_lines(mask, luma_map, width):
    """A stroke along each outer edge of `mask`: brown, and near-black where
    the edge is the dark cat's (drawn again under a clip of the dark parts).
    The stroke is `width` wide inside the frame's clip (the clip cuts it in
    half). Returns (svg of the strokes, svg of the dark clip path or '')."""
    cs, _ = cv2.findContours(mask.astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    d = []
    for c in cs:
        if len(c) < 8 or abs(cv2.contourArea(c)) < 400:
            continue
        pts = cv2.approxPolyDP(c, 2.0, True)[:, 0, :].astype(np.float32) + 0.5
        pts = chaikin(chaikin(chaikin(pts)))
        d.append('M' + ' L'.join(f'{x:.1f},{y:.1f}' for x, y in pts) + 'Z')
    d = ''.join(d)
    dark = ndimage.binary_opening((luma_map < 70) & mask, iterations=3)
    lab, n = ndimage.label(dark)
    if n:
        sizes = ndimage.sum(dark, lab, range(1, n + 1))
        dark = np.isin(lab, 1 + np.flatnonzero(sizes > 4000))
    body = ndimage.binary_fill_holes(ndimage.binary_closing(dark, iterations=5))
    body_edge = []
    bcs, _ = cv2.findContours(body.astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    for c in bcs:
        if len(c) < 8 or abs(cv2.contourArea(c)) < 4000:
            continue
        pts = cv2.approxPolyDP(c, 2.0, True)[:, 0, :].astype(np.float32) + 0.5
        pts = chaikin(chaikin(chaikin(pts)))
        body_edge.append('M' + ' L'.join(f'{x:.1f},{y:.1f}' for x, y in pts) + 'Z')
    dark = ndimage.binary_dilation(dark, iterations=8)
    dark_clip = outline(dark)
    stroke = lambda colour: (f'<path fill="none" stroke="{colour}" stroke-width="{width * 2}" '
                             f'stroke-linejoin="round" d="{d}"/>')
    lines = stroke('#6a5a50')
    if dark_clip:
        lines += f'<g clip-path="url(#k)">{stroke("#1b1e22")}</g>'
    if body_edge:
        # the dark cat's own edge, where it lies against the other cat
        lines += (f'<path fill="none" stroke="#1b1e22" stroke-width="{width * 1.2:.1f}" '
                  f'stroke-linejoin="round" d="{"".join(body_edge)}"/>')
    return lines, dark_clip


def num(v):
    return f'{v:.1f}'.rstrip('0').rstrip('.')


TOKEN = re.compile(r'([MmLlHhVvCcZz])|(-?\d*\.?\d+(?:[eE][-+]?\d+)?)')
ARGS = {'M': 2, 'L': 2, 'H': 1, 'V': 1, 'C': 6, 'Z': 0}


def subpaths(d):
    """The subpaths of path data using M L H V C Z (either case): each a
    list of ('M'|'L'|'C'|'Z', absolute points), as the sheet's tracer wrote it."""
    toks = [(m.group(1), m.group(2)) for m in TOKEN.finditer(d)]
    out, cur = [], None
    x = y = sx = sy = 0.0
    i = 0
    cmd = None
    while i < len(toks):
        if toks[i][0]:
            cmd = toks[i][0]
            i += 1
            if cmd in 'Zz':
                if cur is not None:
                    cur.append(('Z', []))
                    out.append(cur)
                    cur = None
                x, y = sx, sy
                continue
        up, rel = cmd.upper(), cmd.islower()
        n = ARGS[up]
        v = [float(t[1]) for t in toks[i:i + n]]
        i += n
        if up == 'M':
            if cur:
                out.append(cur)
            x, y = (x + v[0], y + v[1]) if rel else (v[0], v[1])
            sx, sy = x, y
            cur = [('M', [(x, y)])]
            cmd = 'l' if rel else 'L'      # further pairs are line-tos
        elif up == 'L':
            x, y = (x + v[0], y + v[1]) if rel else (v[0], v[1])
            cur.append(('L', [(x, y)]))
        elif up == 'H':
            x = x + v[0] if rel else v[0]
            cur.append(('L', [(x, y)]))
        elif up == 'V':
            y = y + v[0] if rel else v[0]
            cur.append(('L', [(x, y)]))
        elif up == 'C':
            pts = [(x + v[k], y + v[k + 1]) if rel else (v[k], v[k + 1]) for k in (0, 2, 4)]
            cur.append(('C', pts))
            x, y = pts[2]
    if cur:
        out.append(cur)
    return out


def bbox(sub):
    pts = [p for _, ps in sub for p in ps]
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return min(xs), max(xs), min(ys), max(ys)


def sample(sub, step=2.0):
    """The outline of a closed subpath as points `step` apart."""
    pts = []
    cur = sub[0][1][0]
    for c, ps in sub[1:]:
        if c == 'L':
            a, b = np.array(cur), np.array(ps[0])
            n = max(1, int(np.hypot(*(b - a)) / step))
            pts += [tuple(a + (b - a) * t / n) for t in range(n)]
            cur = ps[0]
        elif c == 'C':
            p0, p1, p2, p3 = (np.array(q) for q in (cur, *ps))
            n = max(2, int((np.hypot(*(p1 - p0)) + np.hypot(*(p2 - p1)) + np.hypot(*(p3 - p2))) / step))
            for i in range(n):
                t = i / n
                pts.append(tuple((1 - t) ** 3 * p0 + 3 * (1 - t) ** 2 * t * p1
                                 + 3 * (1 - t) * t ** 2 * p2 + t ** 3 * p3))
            cur = ps[2]
    return np.array(pts)


def smooth_d(sub, dx, dy, sigma):
    """A closed subpath, resampled and smoothed, as quadratic curves through
    every third sample's midpoints. Tiny ones are left as they are."""
    if not sub or sub[-1][0] != 'Z':
        return subpath_d(sub, dx, dy)
    pts = sample(sub)
    if len(pts) < 14:
        return subpath_d(sub, dx, dy)
    pts = ndimage.gaussian_filter1d(pts, sigma, axis=0, mode='wrap')
    pts = pts[::3] + (dx, dy)
    mid = 0.5 * (pts[-1] + pts[0])
    out = [f'M{num(mid[0])},{num(mid[1])}']
    for i in range(len(pts)):
        q, r = pts[i], 0.5 * (pts[i] + pts[(i + 1) % len(pts)])
        out.append(f'Q{num(q[0])},{num(q[1])} {num(r[0])},{num(r[1])}')
    return ''.join(out) + 'Z'


def subpath_d(sub, dx, dy):
    out = []
    for c, ps in sub:
        out.append(c + ' '.join(f'{num(x + dx)},{num(y + dy)}' for x, y in ps))
    return ''.join(out)


def best_shift(ref, m):
    """How far to move mask `m` (rows, columns) so that its lower half (the
    bodies, legs and tails: the part that stays put) lies over the reference's:
    the feet first, then a search round that."""
    def rows(mask):
        ys = np.flatnonzero(mask.any(axis=1))
        return ys.min(), ys.max()
    r_top, r_bot = rows(ref)
    _, m_bot = rows(m)
    half = lambda x: cv2.resize(x.astype(np.uint8), None, fx=0.5, fy=0.5, interpolation=cv2.INTER_NEAREST) > 0
    r = half(ref)
    cut = (r_top + (r_bot - r_top) // 2) // 2
    r[:cut] = False
    ms = half(m)
    dy0 = (r_bot - m_bot) // 2
    best = (-1.0, 0, dy0)
    for dy in range(dy0 - 10, dy0 + 11):
        for dx in range(-24, 25):
            sh = np.roll(np.roll(ms, dy, axis=0), dx, axis=1)
            sh[:cut] = False
            union = (r | sh).sum()
            score = (r & sh).sum() / union if union else 0.0
            if score > best[0]:
                best = (score, dx, dy)
    return best[1] * 2, best[2] * 2


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('sheet')
    ap.add_argument('args', nargs='+', help='eight frame PNGs, OUT_DIR, PREFIX')
    ap.add_argument('--blur', type=float, default=1.0, help='for the light layers (the shading)')
    ap.add_argument('--dark-blur', type=float, default=0.4, help='for the dark layers (lines, the black cat)')
    ap.add_argument('--dark', type=int, default=90, help='layers darker than this (luma) are the dark ones')
    ap.add_argument('--erode', type=int, default=3)
    ap.add_argument('--smooth', type=float, default=1.0, help='smoothing of every contour, in samples of 2 px (0: as traced)')
    ap.add_argument('--eyes', type=int, default=0, help='if set, light green pieces (the eyes are some) are kept only this far in from the edge; careful: dropping a hole fills it')
    ap.add_argument('--line', type=float, default=4.0, help='width of the outline along the edge')
    ap.add_argument('--page-height', type=float, default=0)
    a = ap.parse_args()
    *pngs, out_dir, prefix = a.args
    assert len(pngs) == COLS * ROWS, 'eight frame PNGs'

    # silhouettes; the frames sit at different heights in their cells, so each
    # is moved to lie over the first by its feet and body (`shifts`)
    raws, grays = [], []
    for f in pngs:
        im = cv2.imread(f, cv2.IMREAD_UNCHANGED)
        grays.append(cv2.cvtColor(im[:, :, :3], cv2.COLOR_BGR2GRAY))
        raws.append(ndimage.binary_opening(im[:, :, 3] > 127, iterations=1))
    shifts = [(0, 0)] + [best_shift(raws[0], m) for m in raws[1:]]
    print('shifts (x, y):', shifts)
    masks, lumas = [], []
    for raw, gray, (sx, sy) in zip(raws, grays, shifts):
        raw = ndimage.shift(raw.astype(np.uint8), (sy, sx), order=0) > 0
        lumas.append(ndimage.shift(gray, (sy, sx), order=0))
        m = ndimage.binary_erosion(raw, iterations=a.erode)
        masks.append(ndimage.gaussian_filter(m.astype(np.float32), 3.0) > 0.5)
    ys, xs = np.where(np.any(masks, axis=0))
    x0, x1, y0, y1 = xs.min() - 3, xs.max() + 4, ys.min() - 3, ys.max() + 4
    w, h = x1 - x0, y1 - y0

    depth = [ndimage.distance_transform_edt(m) for m in masks]

    # the layers, each subpath to its frame
    tree = etree.parse(a.sheet)
    layers = []   # (fill, [per frame list of d])
    for p in tree.getroot().iter(f'{{{NS}}}path'):
        fill = unfringe(re.search(r'fill:(#[0-9a-fA-F]{6})', p.get('style') or '').group(1))
        per = [[] for _ in range(COLS * ROWS)]
        subs = subpaths(p.get('d'))
        # a layer of the page-sized rectangle with holes keeps all its holes
        paged = any(bbox(sb)[1] - bbox(sb)[0] > FW * 1.5 for sb in subs)
        for sub in subs:
            xmin, xmax, ymin, ymax = bbox(sub)
            if xmax - xmin > FW * 1.5 or ymax - ymin > FH * 1.5:
                # the page-sized rectangle: every frame has its own
                for n in range(COLS * ROWS):
                    ox, oy = (n % COLS) * FW, (n // COLS) * FH
                    per[n].append(f'M{num(-x0 + shifts[n][0])},{num(-y0 + shifts[n][1])}h{FW}v{FH}h{-FW}Z')
                continue
            n = int((ymin + ymax) / 2 // FH) * COLS + int((xmin + xmax) / 2 // FW)
            ox, oy = (n % COLS) * FW, (n // COLS) * FH
            if a.eyes and light_green(fill) and not paged:
                cx, cy = centre(sub)
                ix, iy = int(cx - ox), int(cy - oy)
                small = xmax - xmin < 90 and ymax - ymin < 90
                if not (small and 0 <= ix < FW and 0 <= iy < FH and depth[n][iy, ix] > a.eyes):
                    continue
            tx, ty = -ox - x0 + shifts[n][0], -oy - y0 + shifts[n][1]
            per[n].append(smooth_d(sub, tx, ty, a.smooth) if a.smooth else subpath_d(sub, tx, ty))
        layers.append((fill, per))
        print(p.get('id'), fill, sum(len(q) for q in per), 'subpaths')

    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    pw, ph = (w, h) if not a.page_height else (a.page_height * w / h, a.page_height)
    for n in range(COLS * ROWS):
        clip = outline(masks[n][y0:y1, x0:x1])
        lines, dark_clip = edge_lines(masks[n][y0:y1, x0:x1], lumas[n][y0:y1, x0:x1], a.line)
        def paint(dark):
            return '\n'.join(f'<path fill="{fill}" d="{"".join(per[n])}"/>'
                             for fill, per in layers if per[n] and (luma(fill) <= a.dark) == dark)
        svg = (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" '
            f'width="{pw:.2f}" height="{ph:.2f}">\n'
            f'<defs><clipPath id="c"><path clip-rule="evenodd" d="{clip}"/></clipPath>\n'
            f'<clipPath id="k"><path clip-rule="evenodd" d="{dark_clip}"/></clipPath>\n'
            f'<filter id="l" x="-5%" y="-5%" width="110%" height="110%" '
            f'color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="{a.blur}"/></filter>\n'
            f'<filter id="d" x="-5%" y="-5%" width="110%" height="110%" '
            f'color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="{a.dark_blur}"/></filter></defs>\n'
            f'<g clip-path="url(#c)">\n'
            f'<g filter="url(#l)"><path fill="#e8d6c2" fill-rule="evenodd" d="{clip}"/>\n{paint(False)}</g>\n'
            f'<g filter="url(#d)">\n{paint(True)}\n</g>\n{lines}</g>\n</svg>\n')
        (out / f'{prefix}_{n + 1}.svg').write_text(svg)
        print(n + 1, len(svg) // 1024, 'KB')


if __name__ == '__main__':
    main()
