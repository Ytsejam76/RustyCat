"""Build dog_rig.blend: the cut-out bulldog, rigged.

    flatpak run org.blender.Blender -b --python tools/dog/build_dog.py -- art/dog/dog_rig.blend

(the pieces and parts are read from the .blend's folder)

Dog space: frame1.svg units (y down). Blender: X = x/100, Y = -y/100, the
pieces stacked along +Z in drawing order (seen from +Z by an orthographic
camera). One mesh per piece, a colour layer per material at its own depth;
the export deforms the drawing's own curves with these meshes' weights, so
weights painted here are what the frames get.
"""
import json, math, sys
from pathlib import Path
import bpy, bmesh
import numpy as np
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from dogwalk import LEGS, SEGMENTS

OUT = Path(sys.argv[-1]).resolve()
import os
os.chdir(OUT.parent)
PIECES = json.load(open('pieces.json'))
PARTS = json.load(open('parts.json'))
J = PARTS['joints']

# Where weights hand over from one bone to the next (units, either side of
# the joint): hip/shoulder, knee/wrist, ankle. A near leg's top, above the
# hip less its blend, stays with the body it is drawn over.
BLEND = {'near': (10, 8, 12), 'far': (8, 8, 6)}
FREE_RAMP = 14.0     # a near leg's thigh or shoulder fades into the body over this much inside its edge
FAR_RAMP = 3.0       # a far leg hands over to the body just outside its outline
HEAD_EDGE = 14.0      # the head's piece hands over to the body this close to its edge


def bl(x, y, z=0.0):
    return Vector((x / 100.0, -y / 100.0, z))


def hexlin(h):
    h = h.lstrip('#')
    if len(h) != 6:
        return [0.5, 0.5, 0.5]
    c = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    return [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c]


MATS = {}


def material(fill):
    if fill in MATS:
        return MATS[fill]
    m = bpy.data.materials.new(fill)
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    em = nt.nodes.new('ShaderNodeEmission')
    out = nt.nodes.new('ShaderNodeOutputMaterial')
    r, g, b = hexlin(fill)
    em.inputs['Color'].default_value = (r, g, b, 1)
    nt.links.new(em.outputs[0], out.inputs['Surface'])
    m.diffuse_color = (r, g, b, 1)
    MATS[fill] = m
    return m


def build_piece(name, zbase):
    bm = bmesh.new()
    mats = []
    for li, L in enumerate(PIECES['pieces'][name]):
        if not L['tris']:
            continue
        mi = len(mats)
        mats.append(material(L['fill']))
        z = zbase + li * 0.0004
        verts = {}
        for t in L['tris']:
            vs = []
            for x, y in t:
                k = (round(x, 2), round(y, 2))
                if k not in verts:
                    verts[k] = bm.verts.new(bl(x, y, z))
                vs.append(verts[k])
            try:
                f = bm.faces.new(vs)
                f.material_index = mi
            except ValueError:
                pass
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    for m in mats:
        me.materials.append(m)
    return bpy.data.objects.new(name, me)


bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
coll = bpy.data.collections.new('Dog_Parts')
scene.collection.children.link(coll)
objs = {}
for i, name in enumerate(PIECES['order']):
    ob = build_piece(name, i * 0.1)
    coll.objects.link(ob)
    objs[name] = ob

# ------------------------------------------------------------------ armature
arm = bpy.data.armatures.new('DogRig')
arm.display_type = 'STICK'
rig = bpy.data.objects.new('DogRig', arm)
scene.collection.objects.link(rig)
rig.show_in_front = True
bpy.context.view_layer.objects.active = rig
bpy.ops.object.mode_set(mode='EDIT')
eb = arm.edit_bones
ZB = 1.0


def bone(name, a, b, parent=None, connect=False):
    e = eb.new(name)
    e.head = bl(a[0], a[1], ZB)
    e.tail = bl(b[0], b[1], ZB)
    e.roll = 0
    if parent:
        e.parent = eb[parent]
        e.use_connect = connect
    return e


bone('root', (200, 372), (300, 372))
bone('body', *J['body'], 'root')
bone('head', *J['head'], 'body')
bone('tail', *J['tail'], 'body')
for leg in LEGS:
    j = J[leg]
    bone(f'upper.{leg}', j['H'], j['J'], 'body')
    bone(f'lower.{leg}', j['J'], j['A'], f'upper.{leg}', True)
    bone(f'paw.{leg}', j['A'], j['T'], f'lower.{leg}', True)
bpy.ops.object.mode_set(mode='OBJECT')
for pb in rig.pose.bones:
    pb.rotation_mode = 'QUATERNION'

# ------------------------------------------------------------------ weights


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def points(ob):
    return np.array([(v.co.x * 100, -v.co.y * 100) for v in ob.data.vertices])


def set_weights(ob, W):
    """W: {bone: weights per vertex}."""
    for b, w in W.items():
        g = ob.vertex_groups.get(b) or ob.vertex_groups.new(name=b)
        for i in np.nonzero(w > 1e-4)[0]:
            g.add([int(i)], float(w[i]), 'REPLACE')


def poly_sdist(p, poly):
    """Signed distance from points p (n, 2) to a polygon (positive inside)."""
    poly = np.array(poly, float)
    d = np.full(len(p), np.inf)
    inside = np.zeros(len(p), bool)
    for i in range(len(poly)):
        a, b = poly[i], poly[(i + 1) % len(poly)]
        ab = b - a
        if ab @ ab < 1e-12:
            continue
        t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
        d = np.minimum(d, np.linalg.norm(p - (a + t[:, None] * ab), axis=1))
        cond = (a[1] > p[:, 1]) != (b[1] > p[:, 1])
        xin = a[0] + (p[:, 1] - a[1]) * ab[0] / np.where(ab[1] == 0, 1e-9, ab[1])
        inside ^= cond & (p[:, 0] < xin)
    return np.where(inside, d, -d)


def chain(p, pts, bones, blend, by_height=False):
    """Smooth weights along a chain of joints pts (bones[i] spans pts[i]..pts[i+1]):
    each point takes the arc length of its closest point on the chain, and the
    bones hand over within +-blend[j] of each inner joint."""
    P = np.array(pts, float)
    seg = np.diff(P, axis=0)
    ln = np.linalg.norm(seg, axis=1)
    cum = np.r_[0, np.cumsum(ln)]
    if by_height:
        # a leg is about upright: where a point is along it goes by its height,
        # which varies smoothly across a wide paw (the nearest bone wouldn't)
        s = np.interp(p[:, 1], P[:, 1], cum)
    else:
        best_d = np.full(len(p), np.inf)
        s = np.zeros(len(p))
        for i in range(len(seg)):
            t = np.clip(((p - P[i]) @ seg[i]) / ln[i] ** 2, 0, 1)
            d = np.linalg.norm(P[i] + t[:, None] * seg[i] - p, axis=1)
            closer = d < best_d
            best_d = np.where(closer, d, best_d)
            s = np.where(closer, cum[i] + t * ln[i], s)
    W = {}
    acc = np.ones(len(p))
    for j, b in enumerate(bones):
        f = smooth((s - (cum[j + 1] - blend[j])) / (2 * blend[j])) if j < len(bones) - 1 else 0.0
        W[b] = acc * (1 - f)
        acc = acc * f
    return W


for name in ('body', 'underlay'):
    if name in objs:
        set_weights(objs[name], {'body': np.ones(len(objs[name].data.vertices))})
hp = points(objs['head'])
h = smooth(poly_sdist(hp, PARTS['regions']['head']) / HEAD_EDGE)
set_weights(objs['head'], {'head': h, 'body': 1 - h})
# the tail is behind the body: all of it swings
set_weights(objs['tail'], {'tail': np.ones(len(objs['tail'].data.vertices))})
for leg in LEGS:
    j = J[leg]
    p = points(objs[leg])
    above = (j['H'][0], j['H'][1] - 40)
    W = chain(p, [above, j['H'], j['J'], j['A'], j['T']],
              ['body'] + [f'{s}.{leg}' for s in SEGMENTS], BLEND[leg.split('_')[0]], by_height=(leg == 'near_hind'))
    if leg in PIECES.get('free', {}):
        # a near leg: it moves with its thigh or shoulder, which fades into the
        # body over FREE_RAMP inside its edge
        d = poly_sdist(p, PIECES["free"][leg])
        # a far leg: its own drawing moves, from just outside its outline on
        f = smooth(d / FREE_RAMP) if leg.startswith('near') else smooth((d + FAR_RAMP) / FAR_RAMP)
        for b in W:
            W[b] = W[b] * f if b != 'body' else 1 - (1 - W[b]) * f
    set_weights(objs[leg], W)

for ob in objs.values():
    ob.parent = rig
    md = ob.modifiers.new('Armature', 'ARMATURE')
    md.object = rig

# ------------------------------------------------------------------ camera
cam_data = bpy.data.cameras.new('SideCam')
cam_data.type = 'ORTHO'
cam_data.ortho_scale = 4.8
cam = bpy.data.objects.new('SideCam', cam_data)
cam.location = (2.5, -2.05, 20)
scene.collection.objects.link(cam)
scene.camera = cam
scene.render.resolution_x, scene.render.resolution_y = 1380, 990
scene.frame_start, scene.frame_end = 1, 24
scene.render.fps = 24
bpy.ops.wm.save_as_mainfile(filepath=str(OUT))
print('saved', OUT)
