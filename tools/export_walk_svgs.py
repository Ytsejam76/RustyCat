#!/usr/bin/env python3
"""Export the rigged cat's walk cycle as one pure-vector SVG per frame.

    blender -b assets/modern/cat/rig/cat_walk.blend --python tools/export_walk_svgs.py
    (or: python3 tools/export_walk_svgs.py, with the `bpy` module installed)

The rig's 24-frame loop is sampled FRAMES times (sub-frames in between), so
the game keeps its 32-frame walk. Every mesh part is drawn per material as
filled outlines (the boundary of its triangles, fill-rule evenodd), farthest
layer first, in the same drawing coordinates as the original cat art (1 unit
= 1 pixel of the 1168x880 reference, y down). All frames share one page
(VIEWBOX), its bottom on the ground; WIDTH sets the scale the game expects
(WALK_ART_SCALE = WIDTH / viewBox width).

Writes assets/modern/cat/cycles/walk/cat_walk_cycle_NN.svg.
"""
import math
import sys
from collections import defaultdict
from pathlib import Path

import bpy

ROOT = Path(__file__).resolve().parent.parent
BLEND = ROOT / "assets/modern/cat/rig/cat_walk.blend"
OUT = ROOT / "assets/modern/cat/cycles/walk"
FRAMES = 32
LOOP = 24                     # the rig's cycle length in frames (1..24, 25 = 1)
GROUND_Y = 764.0              # drawing y of the ground the paws stand on
VIEWBOX = (108.0, 15.0, 1140.0, 755.0)   # holds every frame, tail swing included
WIDTH = 257.9036             # VIEWBOX width x WALK_ART_SCALE (0.2262312): same scale as before
HEIGHT = 170.8046
# The rig faces left; the game wants every cycle facing right (it mirrors
# the art itself when the cat walks left), so the export mirrors x inside
# the same viewBox.
FACE_RIGHT = True
MIRROR_X = 2 * VIEWBOX[0] + VIEWBOX[2]


def lin_to_srgb(c):
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


def colour(mat):
    c = None
    if mat.node_tree:
        for n in mat.node_tree.nodes:
            if n.type == "EMISSION":
                c = n.inputs["Color"].default_value
                break
    if c is None:
        c = mat.diffuse_color
    return "#%02x%02x%02x" % tuple(round(max(0, min(1, lin_to_srgb(c[i]))) * 255) for i in range(3))


def loops_of(faces):
    """Boundary loops of a set of polygons (lists of vertex indices)."""
    count = defaultdict(int)
    for f in faces:
        for i in range(len(f)):
            a, b = f[i], f[(i + 1) % len(f)]
            count[(min(a, b), max(a, b))] += 1
    nxt = defaultdict(list)
    for (a, b), n in count.items():
        if n == 1:
            nxt[a].append(b)
            nxt[b].append(a)
    used = set()
    loops = []
    for start in list(nxt):
        for first in nxt[start]:
            if (min(start, first), max(start, first)) in used:
                continue
            loop = [start]
            prev, cur = start, first
            used.add((min(prev, cur), max(prev, cur)))
            while cur != start:
                loop.append(cur)
                cand = [v for v in nxt[cur] if (min(cur, v), max(cur, v)) not in used]
                if not cand:
                    break
                prev, cur = cur, cand[0]
                used.add((min(prev, cur), max(prev, cur)))
            if len(loop) > 2:
                loops.append(loop)
    return loops


def frame_svg(scene, rig):
    to_rig = rig.matrix_world.inverted()
    dg = bpy.context.evaluated_depsgraph_get()
    groups = []
    for ob in scene.objects:
        if ob.type != "MESH" or ob.hide_render:
            continue
        ev = ob.evaluated_get(dg)
        me = ev.to_mesh()
        pts = []
        depth = []
        for v in me.vertices:
            w = ob.matrix_world @ v.co
            r = to_rig @ w
            x = r.x * 100.0
            pts.append((MIRROR_X - x if FACE_RIGHT else x, -r.y * 100.0))
            depth.append(w.y)
        by_mat = defaultdict(list)
        for p in me.polygons:
            by_mat[p.material_index].append(list(p.vertices))
        for mi, faces in by_mat.items():
            mat = ob.material_slots[mi].material if mi < len(ob.material_slots) else None
            if mat is None:
                continue
            vs = {i for f in faces for i in f}
            d = sum(depth[i] for i in vs) / len(vs)
            path = []
            for loop in loops_of(faces):
                path.append("M" + " L".join("%.1f %.1f" % pts[i] for i in loop) + "Z")
            groups.append((d, ob.name, colour(mat), " ".join(path)))
        ev.to_mesh_clear()
    groups.sort(key=lambda g: -g[0])          # farthest (largest y) first
    body = "\n".join(
        f'  <path id="{name}_{i}" fill="{col}" fill-rule="evenodd" d="{d}"/>'
        for i, (_, name, col, d) in enumerate(groups))
    vb = " ".join("%g" % x for x in VIEWBOX)
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="{vb}">\n'
            f"{body}\n</svg>\n")


def main():
    if bpy.data.filepath != str(BLEND) and BLEND.exists() and not bpy.data.filepath:
        bpy.ops.wm.open_mainfile(filepath=str(BLEND))
    blend = sys.argv[sys.argv.index("--blend") + 1] if "--blend" in sys.argv else None
    if blend:
        bpy.ops.wm.open_mainfile(filepath=blend)
    out = Path(sys.argv[sys.argv.index("--out") + 1]) if "--out" in sys.argv else OUT
    out.mkdir(parents=True, exist_ok=True)
    scene = bpy.context.scene
    rig = bpy.data.objects["CatRig"]
    for i in range(FRAMES):
        t = 1 + i * LOOP / FRAMES
        scene.frame_set(int(t), subframe=t - int(t))
        (out / f"cat_walk_cycle_{i + 1:02d}.svg").write_text(frame_svg(scene, rig))
    print("wrote", FRAMES, "frames to", out)


main()
