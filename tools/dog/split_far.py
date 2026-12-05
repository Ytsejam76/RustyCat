"""Cut frame 1 of the bulldog walk sheet into layers for the rig.

    python3 ../../tools/dog/split_far.py   (in art/dog; reads frame1.svg, renders f1_4x.png)
 -> layers.json: [{"part": "far_hind"|"far_front"|"main", "fill": "#..", "subs": [[[x,y]*3n], ...]}]
    every sub is a closed cubic Bezier loop: anchor, handle, handle, anchor, ...

The far legs go on layers of their own, behind everything else, so the near
legs can cross over them; main is the rest of the drawing with the far legs
cut away. Each far leg also gets a navy stump above its top, hidden behind
the body until the leg swings.
"""
import json, sys
sys.path.append(str(__import__('pathlib').Path(__file__).resolve().parents[2] / 'scratch/venv/lib/python3.14/site-packages'))
import numpy as np, cv2
from PIL import Image
from scipy import ndimage
from lxml import etree
from svgpathtools import parse_path, Line, CubicBezier, QuadraticBezier
import shapely
from shapely.geometry import Polygon, MultiPolygon
from shapely.ops import unary_union

X0, Y0, S = 20, 50, 4.0         # f1_4x.png: source unit (x, y) -> pixel ((x-X0)*S, (y-Y0)*S)
FAR = {'far_hind': (118, 262, 230, 356), 'far_front': (296, 238, 410, 358)}
LEG = np.array([59, 79, 102])
STUMP = 26                      # how far each far leg's stump reaches up (units)
DROP = {'white'}                # the gaps between the legs, painted as shapes


def cubics(path):
    """Closed loops of cubic segments, as flat lists [p0, c1, c2, p1, c1, c2, ...]."""
    loops = []
    for sub in path.continuous_subpaths():
        pts = []
        for seg in sub:
            if isinstance(seg, Line):
                a, b = seg.start, seg.end
                c = [a, a + (b - a) / 3, a + 2 * (b - a) / 3]
            elif isinstance(seg, QuadraticBezier):
                a, q, b = seg.start, seg.control, seg.end
                c = [a, a + 2 / 3 * (q - a), b + 2 / 3 * (q - b)]
            elif isinstance(seg, CubicBezier):
                c = [seg.start, seg.control1, seg.control2]
            else:
                raise ValueError(seg)
            pts += [[z.real, z.imag] for z in c]
        if sub[-1].end != sub[0].start:
            a, b = sub[-1].end, sub[0].start
            pts += [[z.real, z.imag] for z in (a, a + (b - a) / 3, a + 2 * (b - a) / 3)]
        loops.append(pts)
    return loops


def sample(loop, n=8):
    out = []
    k = len(loop) // 3
    for j in range(k):
        p0, c1, c2 = (np.array(loop[3 * j + i]) for i in range(3))
        p3 = np.array(loop[(3 * j + 3) % len(loop)])
        for t in np.linspace(0, 1, n, endpoint=False):
            u = 1 - t
            out.append(u ** 3 * p0 + 3 * u * u * t * c1 + 3 * u * t * t * c2 + t ** 3 * p3)
    return out


def area(loops):
    g = None
    for lp in loops:
        pts = sample(lp)
        if len(pts) < 3:
            continue
        p = shapely.make_valid(Polygon(pts))
        g = p if g is None else g.symmetric_difference(p)
    return g


def poly_loops(g):
    """Shapely area -> straight-edged loops in the same cubic format."""
    loops = []
    geoms = g.geoms if hasattr(g, 'geoms') else [g]
    for p in geoms:
        if not isinstance(p, Polygon) or p.area < 2.0:
            continue
        for ring in [p.exterior, *p.interiors]:
            c = np.array(ring.coords)[:-1]
            lp = []
            for i in range(len(c)):
                a, b = c[i], c[(i + 1) % len(c)]
                n = max(1, int(np.ceil(np.linalg.norm(b - a) / 2.0)))   # short edges bend with the rig
                for k in range(n):
                    p, q = a + (b - a) * k / n, a + (b - a) * (k + 1) / n
                    lp += [list(p), list(p + (q - p) / 3), list(p + 2 * (q - p) / 3)]
            loops.append(lp)
    return loops


def mask_to_area(m):
    cs, hier = cv2.findContours(m.astype(np.uint8), cv2.RETR_CCOMP, cv2.CHAIN_APPROX_SIMPLE)
    g = None
    for c in cs:
        if len(c) < 3:
            continue
        pts = [(x / S + X0, y / S + Y0) for x, y in c[:, 0, :]]
        p = shapely.make_valid(Polygon(pts))
        g = p if g is None else g.symmetric_difference(p)
    return g.simplify(0.3)


def main():
    import subprocess, os
    if not os.path.exists('f1_4x.png'):
        subprocess.run(['inkscape', 'frame1.svg', '-o', 'f1_4x.png', '-w', '1800'], check=True, capture_output=True)
    rgba = np.asarray(Image.open('f1_4x.png').convert('RGBA')).astype(int)
    im, alpha = rgba[..., :3], rgba[..., 3] > 128
    white = (im.min(2) > 235) | ~alpha
    ink = alpha & ((np.abs(im - [13, 22, 39]).sum(2) < 60) | (np.abs(im - [2, 5, 11]).sum(2) < 40))
    legfill = (np.abs(im - LEG).sum(2) < 40)
    stripe = np.abs(im - [117, 135, 157]).sum(2) < 30     # the far legs' light rim
    boxes, core = {}, {}
    for name, (x0, y0, x1, y1) in FAR.items():
        box = np.zeros(im.shape[:2], bool)
        box[int((y0 - Y0) * S):int((y1 - Y0) * S), int((x0 - X0) * S):int((x1 - X0) * S)] = True
        m = legfill & box
        lab, n = ndimage.label(m)
        m = lab == 1 + np.argmax(ndimage.sum(m, lab, range(1, n + 1)))
        m |= stripe & ndimage.binary_dilation(m, iterations=int(5 * S)) & box
        m = ndimage.binary_closing(m, iterations=6)
        m = ndimage.binary_fill_holes(m)
        boxes[name], core[name] = box, m
    other = alpha & ~white & ~ink & ~legfill & ~np.logical_or.reduce(list(core.values()))  # body, near legs
    near_other = ndimage.binary_dilation(other, iterations=int(3.5 * S))
    far, stump = {}, {}
    for name in FAR:
        box, m = boxes[name], core[name]
        m = ndimage.binary_dilation(m, iterations=int(3.2 * S)) & box
        # the leg's own outline: ink around it that doesn't border the body or a near leg
        m |= ndimage.binary_dilation(m, iterations=int(4 * S)) & (ink | white) & ~near_other & box
        up = m.copy()
        for k in range(1, int(STUMP * S)):
            up[:-k] |= m[k:]
        up = ndimage.binary_erosion(up & alpha & ~white, iterations=int(1.5 * S))   # the stump stays inside the drawing
        far[name] = mask_to_area(m).buffer(1.5)
        stump[name] = mask_to_area(up).buffer(0)

    root = etree.parse('frame1.svg').getroot()
    out = []
    for name in FAR:
        out.append({'part': name, 'fill': '#3B4F66', 'subs': poly_loops(stump[name])})
    farall = unary_union(list(far.values()))
    main, whole = [], []
    kids = [p for p in root if p.get('d')]
    # a white shape is background showing through: cut it out of what lies below it
    holes = [(i, area(cubics(parse_path(p.get('d'))))) for i, p in enumerate(kids) if p.get('fill') in DROP]
    for i, p in enumerate(kids):
        fill = p.get('fill')
        if fill in DROP:
            continue
        loops = cubics(parse_path(p.get('d')))
        g = area(loops)
        above = [h for j, h in holes if j > i and g is not None and h.intersects(g)]
        if above:
            g = g.difference(unary_union(above)).buffer(-1.0).buffer(1.0)  # no slivers along the holes
            loops = poly_loops(g)
        if g is None or g.is_empty:
            continue
        whole.append({'part': 'main', 'fill': fill, 'subs': loops})
        if not g.intersects(farall):
            main.append({'part': 'main', 'fill': fill, 'subs': loops})
            continue
        for name, f in far.items():
            if g.within(f):
                out.append({'part': name, 'fill': fill, 'subs': loops})
                break
        else:
            for name, f in far.items():
                inside = g.intersection(f.buffer(0.8)).buffer(-0.6).buffer(0.6)   # a little under main: no seam; no slivers
                if not inside.is_empty and inside.area > 0.5:
                    out.append({'part': name, 'fill': fill, 'subs': poly_loops(inside)})
            rest = g.difference(farall).buffer(-0.8).buffer(0.8)
            if not rest.is_empty and rest.area > 0.5:
                main.append({'part': 'main', 'fill': fill, 'subs': poly_loops(rest)})
    out += main
    json.dump(out, open('layers.json', 'w'))
    # every path whole (the white holes taken out of what they lie on), and where
    # the far legs are, for cut_dog.py
    json.dump(whole, open('layers_all.json', 'w'))
    big = lambda g: max(getattr(g, 'geoms', [g]), key=lambda q: q.area)
    json.dump({k: {'leg': [list(c) for c in big(far[k]).exterior.coords],
                   'with_stump': [list(c) for c in big(stump[k].union(far[k])).exterior.coords]}
               for k in far}, open('far.json', 'w'))
    print({k: sum(1 for L in out if L['part'] == k) for k in ('far_hind', 'far_front', 'main')})


if __name__ == '__main__':
    main()
