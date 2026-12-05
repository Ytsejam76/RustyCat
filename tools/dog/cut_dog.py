"""Cut the bulldog into the rig's pieces, and triangulate them for Blender.

    cd art/dog
    python3 ../../tools/dog/split_far.py   # frame1.svg -> layers.json (far legs apart)
    python3 ../../tools/dog/cut_dog.py     # layers.json + parts.json -> pieces.json, dog_parts.svg

Every piece keeps the drawing's paths that fall in its region (parts.json),
in the drawing's order. A piece over the body (legs, head) covers the body's
own copy of its top, which stays tied to the body; the body loses only each
piece's free part ("cuts"), so nothing shows twice when a leg swings.

pieces.json: {"order": [...], "pieces": {name: [{"fill", "subs", "tris"}]},
              "clips": {name: [loop, ...]}}
  subs: the layer's whole paths, closed cubic loops [anchor, handle, handle,
        anchor, ...] (units, y down); a piece is drawn as a group clipped by
        its clip loops (even-odd), so its edge has no seam over the body
  tris: the layer's area inside the piece, as triangles [[x, y] * 3, ...],
        for the rig's mesh
  clips: the region (a piece over the body) or everything but the cuts
         (the body); none for the far legs, which are cut already
  free: each near leg's free part (an outline): only that moves with the leg
"""
import json, sys
from pathlib import Path
sys.path.append(str(Path(__file__).resolve().parents[2] / 'scratch/venv/lib/python3.14/site-packages'))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import numpy as np
import shapely
import shapely.affinity
from shapely.geometry import Polygon, box
from shapely.ops import unary_union
from scipy.spatial import Delaunay
from split_far import area, poly_loops, mask_to_area, X0, Y0, S
import subprocess
from PIL import Image
from scipy import ndimage

EDGE = 2.5     # boundary sampling of the mesh (units)
GRID = 6.0     # interior points of the mesh (units)
MOST = 4.0     # longest curve piece the rig moves as one (units)
POLY_TOL = 0.08  # how far a moving piece's outlines may stray from the drawing's curves (units)
NEAR = 8.0     # a moving piece keeps its paths this far beyond its region (units)
FREE_MARGIN = 1.5   # around a leg's free part (units)
FAR_MARGIN = 3.0    # what the body gives up around a far leg's free part (units)
UNDERLAY = 20.0     # the shade under a leg's top reaches this far below its free line (units)
UNDERLAY_FILL = '#2B3A4E'
BELLY_BELOW = 6.0   # the belly shade reaches this far below a near leg's free line (units)
BELLY_FILL = '#5E6979'
CLIP_STEP = 1.5     # points along a moving piece's clip outline (units)


def triangles(g):
    """A fairly even triangulation of area g (for weights and the view)."""
    if g is None or g.is_empty:
        return []
    out = []
    for p in (g.geoms if hasattr(g, 'geoms') else [g]):
        if not isinstance(p, Polygon) or p.area < 0.5:
            continue
        pts = []
        for ring in [p.exterior, *p.interiors]:
            n = max(4, int(ring.length / EDGE))
            pts += [ring.interpolate(i / n, normalized=True).coords[0] for i in range(n)]
        x0, y0, x1, y1 = p.bounds
        inner = p.buffer(-GRID / 3)
        for x in np.arange(x0 + GRID / 2, x1, GRID):
            for y in np.arange(y0 + GRID / 2, y1, GRID):
                if inner.contains(shapely.Point(x, y)):
                    pts.append((x, y))
        pts = np.array(pts)
        if len(pts) < 3:
            continue
        tri = Delaunay(pts)
        prep = shapely.prepared.prep(p)
        for t in tri.simplices:
            c = pts[t].mean(0)
            if prep.contains(shapely.Point(*c)):
                out.append(pts[t].round(3).tolist())
    return out


def subdivide(loop, most=MOST):
    """The loop with each cubic split into pieces at most `most` units long, so the rig
    can bend a curve that runs from one bone's part onto another's."""
    out = []
    n = len(loop) // 3
    for j in range(n):
        p0, c1, c2 = (np.array(loop[3 * j + i], float) for i in range(3))
        p3 = np.array(loop[(3 * j + 3) % len(loop)], float)
        length = np.linalg.norm(c1 - p0) + np.linalg.norm(c2 - c1) + np.linalg.norm(p3 - c2)
        k = max(1, int(np.ceil(length / most)))
        seg = (p0, c1, c2, p3)
        for i in range(k, 0, -1):
            # split off the first 1/i of what is left (de Casteljau)
            t = 1.0 / i
            a, b, c, d = seg
            ab, bc, cd = a + (b - a) * t, b + (c - b) * t, c + (d - c) * t
            abc, bcd = ab + (bc - ab) * t, bc + (cd - bc) * t
            m = abc + (bcd - abc) * t
            out += [a.tolist(), ab.tolist(), abc.tolist()]
            seg = (m, bcd, cd, d)
    return out


def fine_area(loops):
    """The area of closed cubic loops, sampled every half unit or so."""
    g = None
    for lp in loops:
        pts = []
        k = len(lp) // 3
        for j in range(k):
            p0, c1, c2 = (np.array(lp[3 * j + i], float) for i in range(3))
            p3 = np.array(lp[(3 * j + 3) % len(lp)], float)
            n = max(4, int((np.linalg.norm(c1 - p0) + np.linalg.norm(c2 - c1) + np.linalg.norm(p3 - c2)) / 0.5))
            for t in np.linspace(0, 1, n, endpoint=False):
                u = 1 - t
                pts.append(u ** 3 * p0 + 3 * u * u * t * c1 + 3 * u * t * t * c2 + t ** 3 * p3)
        if len(pts) < 3:
            continue
        q = shapely.make_valid(Polygon(pts))
        g = q if g is None else g.symmetric_difference(q)
    return g


def poly_rings(g, most=MOST, tol=POLY_TOL):
    """The rings of area g as point loops: simplified (to within tol), then with
    points at most `most` apart, so the rig can bend them."""
    out = []
    if g is None or g.is_empty:
        return out
    g = g.simplify(tol)
    for p in (g.geoms if hasattr(g, 'geoms') else [g]):
        if not isinstance(p, Polygon) or p.area < 0.3:
            continue
        for ring in [p.exterior, *p.interiors]:
            c = np.array(ring.coords)[:-1]
            lp = []
            for i in range(len(c)):
                a, b = c[i], c[(i + 1) % len(c)]
                n = max(1, int(np.ceil(np.linalg.norm(b - a) / most)))
                lp += [(a + (b - a) * k / n).round(2).tolist() for k in range(n)]
            out.append(lp)
    return out


def ring_loops(g, step=3.0):
    """The rings of area g, as straight-edged cubic loops with points every few units
    (so the rig can bend them)."""
    out = []
    for p in (g.geoms if hasattr(g, 'geoms') else [g]):
        for ring in [p.exterior, *p.interiors]:
            n = max(4, int(ring.length / step))
            c = np.array([ring.interpolate(i / n, normalized=True).coords[0] for i in range(n)])
            lp = []
            for i in range(n):
                a, b = c[i], c[(i + 1) % n]
                lp += [a.tolist(), (a + (b - a) / 3).tolist(), (a + 2 * (b - a) / 3).tolist()]
            out.append(lp)
    return out


def main_alpha(layers):
    """Where the drawing (but the far legs) has paint, on f1_4x.png's grid."""
    def d(subs):
        out = []
        for s in subs:
            seg = ['M%.2f %.2f' % tuple(s[0])]
            for j in range(len(s) // 3):
                q = s[(3 * j + 3) % len(s)]
                seg.append('C%.2f %.2f %.2f %.2f %.2f %.2f' % (*s[3 * j + 1], *s[3 * j + 2], *q))
            out.append(' '.join(seg) + 'Z')
        return ' '.join(out)
    w, h = Image.open('f1_4x.png').size
    far = json.load(open('far.json'))
    body = ''.join(f'<path fill="#000" d="{d(L["subs"])}"/>' for L in layers)
    Path('main_only.svg').write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w / S}" height="{h / S}" '
        f'viewBox="{X0} {Y0} {w / S} {h / S}">{body}</svg>')
    subprocess.run(['inkscape', 'main_only.svg', '-o', 'main_only.png', '-w', str(w)], check=True, capture_output=True)
    alpha = np.asarray(Image.open('main_only.png').convert('RGBA'))[..., 3] > 100
    import cv2
    gone = np.zeros(alpha.shape, np.uint8)
    for v in far.values():       # the far legs aren't the near legs' business
        cv2.fillPoly(gone, [np.array([((x - X0) * S, (y - Y0) * S) for x, y in v['leg']], np.int32)], 1)
    return alpha & ~gone.astype(bool)


def main():
    layers = json.load(open('layers_all.json'))
    parts = json.load(open('parts.json'))
    regions = {k: shapely.make_valid(Polygon(v)) for k, v in parts['regions'].items()}
    far = json.load(open('far.json'))
    far_leg = {}
    for k, v in far.items():
        # behind the body: the leg, with a stump up into the body (hidden there)
        regions[k] = shapely.make_valid(Polygon(v['with_stump'])).buffer(FAR_MARGIN + 0.5)
        far_leg[k] = shapely.make_valid(Polygon(v['leg']))
    cuts, frees, free_parts = {}, {}, {}
    silhouette = unary_union([area(L['subs']) for L in layers[:1]])     # the outline layer: all of the dog
    body_area = silhouette.difference(unary_union([f.buffer(1.0) for f in far_leg.values()])).buffer(-0.5)
    alpha = main_alpha(layers)
    for k, v in parts['cuts'].items():
        below = shapely.make_valid(Polygon(v))
        if not isinstance(parts['joints'].get(k), dict):      # not a leg: as drawn
            cuts[k] = below.intersection(regions[k]) if k in regions else below
            continue
        if k in far_leg:
            # a far leg's free part: the leg (its own colour and outline) below the body
            free = far_leg[k].intersection(below)
            free = max(getattr(free, 'geoms', [free]), key=lambda q: q.area)
            # the body gives up a little more: the leg's outline reaches past its area
            cuts[k] = far_leg[k].buffer(FAR_MARGIN).intersection(below)
            # only the leg itself moves: the belly's bits in its piece stay put
            frees[k] = [list(c) for c in far_leg[k].exterior.coords]
            continue
        # a near leg's free part: the drawing below its free line, around its paw, and
        # a little more, so the leg's own outline goes with it
        inside = np.zeros(alpha.shape, np.uint8)
        pts = np.array([((x - X0) * S, (y - Y0) * S) for x, y in v], np.int32)
        import cv2
        cv2.fillPoly(inside, [pts], 1)
        lab, _ = ndimage.label(alpha & inside.astype(bool))
        ax, ay = parts['joints'][k]['A']
        free = ndimage.binary_fill_holes(lab == lab[int((ay - Y0) * S), int((ax - X0) * S)])
        free = mask_to_area(free).buffer(FREE_MARGIN)
        free = max(getattr(free, 'geoms', [free]), key=lambda g: g.area)
        free_parts[k] = free
        # The leg swings from the hip or shoulder: its thigh or shoulder (parts.json
        # "limbs") goes with it, fading into the body at its inner edge (build_dog.py).
        # It alone draws there, and a little further, where it no longer moves and
        # matches the body under it.
        far_here = unary_union([f.buffer(0.5) for f in far_leg.values()])
        # (not over a far leg: whatever it draws there would move with it)
        limb = shapely.make_valid(Polygon(parts['limbs'][k])).difference(far_here).union(free)
        limb = limb.buffer(3.0).buffer(-3.0)      # no slits where the two meet
        assert limb.geom_type == 'Polygon', f'{k}: its limb and free part must overlap (parts.json)'
        cuts[k] = limb.buffer(2.0)     # and the outline's soft edge
        regions[k] = limb.buffer(3.5)
        # for the weights: the limb, reaching on out below its free line, so the leg's
        # own outline there is deep inside and moves fully
        # it fades into the body only where it borders body: where it borders
        # background or a far leg, its weights reach on out
        not_body = limb.buffer(15).difference(body_area)
        ext = limb.union(not_body).union(free.buffer(15).intersection(below))
        if k in parts.get('outside', {}):
            ext = ext.union(shapely.make_valid(Polygon(parts['outside'][k])))
        ext = max(getattr(ext, 'geoms', [ext]), key=lambda g: g.area).buffer(1.0).buffer(-1.0)
        frees[k] = [list(c) for c in ext.exterior.coords]
    cut_all = unary_union(list(cuts.values()))
    # under each leg's top, where it meets the body, a band of shade: what shows
    # when the leg swings away from it (not the background)
    bands = []
    for k, v in parts['cuts'].items():
        if k not in far_leg:      # a near leg's thigh or shoulder covers its own top
            continue
        below = shapely.make_valid(Polygon(v))
        band = below.difference(shapely.affinity.translate(below, 0, UNDERLAY))
        bands.append(band.intersection(cuts[k]))
    silhouette = unary_union([area(L['subs']) for L in layers[:1]])     # the outline layer: all of the dog
    underlay = unary_union(bands).buffer(0.5).intersection(silhouette.buffer(-1.0))
    # under the belly, where a near leg's thigh or shoulder meets it: belly shade,
    # for when the leg swings away (only where the body is, and not on a limb's
    # outer side, whose outline moves with it)
    belly = []
    for k in frees:
        if k in far_leg:
            continue
        v = parts['cuts'][k]
        below = shapely.make_valid(Polygon(v))
        near_line = cuts[k].difference(shapely.affinity.translate(below, 0, BELLY_BELOW))
        # between the legs: in front of a hind leg, behind a front one
        hx = parts['joints'][k]['H'][0]
        side = box(hx, -1e3, 2e3, 2e3) if k.endswith('hind') else box(-1e3, -1e3, hx, 2e3)
        belly.append(near_line.intersection(side).intersection(silhouette.buffer(-1.0)))
    # only where the body itself is, not its legs
    legs_free_parts = unary_union(list(free_parts.values()))
    belly = unary_union(belly).intersection(body_area.difference(legs_free_parts))
    # the head doesn't cover a far leg where it swings
    for k in far_leg:
        regions['head'] = regions['head'].difference(cuts[k].buffer(1.0))
    pieces = {k: [] for k in parts['order']}
    far_all = unary_union([f.buffer(0.5) for f in far_leg.values()])

    def put(name, fill, loops, g):
        if name == 'body':       # the body doesn't bend: its curves stay as drawn
            pieces[name].append({'fill': fill, 'subs': loops, 'tris': triangles(g)})
            return
        # a moving piece: only what's near its region, as fine outlines
        near = fine_area(loops).intersection(regions[name].buffer(NEAR))
        polys = poly_rings(near)
        if polys:
            pieces[name].append({'fill': fill, 'poly': polys, 'tris': triangles(g)})

    for L in layers:
        g = area(L['subs'])
        if g is None or g.is_empty:
            continue
        if L['part'] != 'main':
            put(L['part'], L['fill'], L['subs'], g)
            continue
        own_far = next((k for k in far_leg if g.intersection(far_leg[k]).area > 0.9 * g.area), None)
        for name, r in regions.items():
            # a near leg doesn't draw a far leg's own paths (it would move them with it)
            if not g.intersects(r) or (own_far and name.startswith('near')):
                continue
            inside = g.intersection(r)
            if inside.is_empty or inside.area <= 0.5:
                continue
            far_part = g.intersection(far_all)
            if name.startswith('near') and L is layers[0] and not far_part.is_empty and far_part.area > 0.5:
                # the outline layer runs on round the far legs: the near leg draws it
                # without them, which would move with it (under the fills, the cut
                # doesn't show)
                mine = g.difference(far_all).buffer(-0.3).buffer(0.3)
                put(name, L['fill'], poly_loops(mine), inside.difference(far_all))
                continue
            put(name, L['fill'], L['subs'], inside)
        rest = g.difference(cut_all)
        if not rest.is_empty and rest.area > 0.5:
            put('body', L['fill'], L['subs'], rest)
    pieces['underlay'] = [{'fill': UNDERLAY_FILL, 'poly': poly_rings(underlay, 2.0), 'tris': triangles(underlay)}]
    if not belly.is_empty:
        pieces['underlay'].insert(0, {'fill': BELLY_FILL, 'poly': poly_rings(belly, 2.0), 'tris': triangles(belly)})
    order = ['underlay'] + parts['order']
    everything = box(-1e3, -1e3, 2e3, 2e3).difference(cut_all)
    clips = {k: poly_rings(r, CLIP_STEP) for k, r in regions.items()}
    clips['body'] = poly_rings(everything, 50.0)
    json.dump({'order': order, 'pieces': pieces, 'clips': clips, 'free': frees},
              open('pieces.json', 'w'))
    print({k: len(v) for k, v in pieces.items()})

    # the pieces as layers, for a look in Inkscape
    def pd(polys):
        return ' '.join('M' + ' L'.join('%.2f %.2f' % tuple(q) for q in lp) + 'Z' for lp in polys)

    def d(subs):
        out = []
        for s in subs:
            seg = ['M%.2f %.2f' % tuple(s[0])]
            for j in range(len(s) // 3):
                q = s[(3 * j + 3) % len(s)]
                seg.append('C%.2f %.2f %.2f %.2f %.2f %.2f' % (*s[3 * j + 1], *s[3 * j + 2], *q))
            out.append(' '.join(seg) + 'Z')
        return ' '.join(out)
    body = []
    for name in order:
        clip = ''
        if name in clips:
            body.append(f'<clipPath id="clip_{name}"><path clip-rule="evenodd" d="{pd(clips[name])}"/></clipPath>')
            clip = f' clip-path="url(#clip_{name})"'
        body.append(f'<g inkscape:groupmode="layer" inkscape:label="{name}" id="{name}"{clip}>')
        body += [f'<path fill="{L["fill"]}" d="{d(L["subs"]) if "subs" in L else pd(L["poly"])}"/>' for L in pieces[name]]
        body.append('</g>')
    Path('dog_parts.svg').write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" '
        'width="460" height="330" viewBox="20 40 460 330">\n' + '\n'.join(body) + '\n</svg>\n')


main()
