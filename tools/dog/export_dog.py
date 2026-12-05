"""Export the dog's walk from the .blend as SVG frames.

    flatpak run org.blender.Blender -b --python $PWD/tools/dog/export_dog.py -- \\
        --blend $PWD/art/dog/dog_walk.blend --out $PWD/scratch/dogwalk/blend_frames [--frames 16] [--action trot]

The drawing's own curves are moved by the rig: each control point takes the
skin weights of the nearest vertices of its piece's mesh (so weights painted
in Blender count) and the bone matrices of the frame; a handle moves with its
anchor. Each piece is a group clipped by its own (moved) outline, so a piece
blends into the body under it without a seam.
"""
import json, sys
from pathlib import Path
import bpy
import numpy as np
from mathutils.kdtree import KDTree

A = sys.argv
BLEND = Path(A[A.index('--blend') + 1]).resolve()
OUT = Path(A[A.index('--out') + 1]).resolve()
FRAMES = int(A[A.index('--frames') + 1]) if '--frames' in A else 16
GAIT = A[A.index('--action') + 1] if '--action' in A else 'walk'
VIEWBOX = (20, 40, 460, 330)

bpy.ops.wm.open_mainfile(filepath=str(BLEND))
scene = bpy.context.scene
rig = bpy.data.objects['DogRig']
if '--action' in A:    # a gait other than the active one ("trot")
    act = bpy.data.actions[A[A.index('--action') + 1]]
    rig.animation_data.action = act
    if hasattr(act, 'slots') and act.slots:
        rig.animation_data.action_slot = act.slots[0]
if '--rest' in A:      # the rig at rest, to check the cut and the weights alone
    rig.animation_data_clear()
    for pb in rig.pose.bones:
        pb.matrix_basis.identity()
DATA = json.load(open(BLEND.parent / 'pieces.json'))
# the drawing's gradients (gradients.svg: taken from the walk sheet), as they are
GRADIENTS = (BLEND.parent / 'gradients.svg').read_text() if (BLEND.parent / 'gradients.svg').exists() else ''
bones = [b.name for b in rig.data.bones]
bidx = {b: i for i, b in enumerate(bones)}
LOOP = scene.frame_end - scene.frame_start + 1


def follow(subs):
    """For every point of the loops, the index of the anchor it moves with."""
    src, base = [], 0
    for s in subs:
        n = len(s) // 3
        for j in range(n):
            src += [base + 3 * j, base + 3 * j, base + 3 * ((j + 1) % n)]
        base += len(s)
    return np.array(src, int)


def piece_weights(name):
    ob = bpy.data.objects[name]
    me = ob.data
    kd = KDTree(len(me.vertices))
    for v in me.vertices:
        kd.insert((v.co.x * 100, -v.co.y * 100, 0), v.index)
    kd.balance()
    gname = {g.index: g.name for g in ob.vertex_groups}
    vw = np.zeros((len(me.vertices), len(bones)))
    for v in me.vertices:
        for g in v.groups:
            if gname[g.group] in bidx:
                vw[v.index, bidx[gname[g.group]]] = g.weight
    s = vw.sum(1, keepdims=True)
    vw[:, bidx['body']] += (s[:, 0] == 0)
    vw /= np.maximum(vw.sum(1, keepdims=True), 1e-9)

    def weights(subs, poly=False):
        pts = np.array([p for s in subs for p in s], float)
        src = np.arange(len(pts)) if poly else follow(subs)
        W = np.zeros((len(pts), len(bones)))
        for i in np.unique(src):
            near = kd.find_n((pts[i][0], pts[i][1], 0), 4)
            ws = np.array([1.0 / (d + 0.5) for _, _, d in near])
            W[i] = (ws[:, None] * vw[[j for _, j, _ in near]]).sum(0) / ws.sum()
        return pts, W[src]
    return weights


items = []    # (piece, kind 'path'|'clip', fill, subs, pts, W)
for name in DATA['order']:
    weights = piece_weights(name)
    if name in DATA['clips']:
        pts, W = weights(DATA['clips'][name], True)
        items.append((name, 'clip', None, ('poly', DATA['clips'][name]), pts, W))
    for L in DATA['pieces'][name]:
        if 'poly' in L:
            pts, W = weights(L['poly'], True)
            items.append((name, 'path', L['fill'], ('poly', L['poly']), pts, W))
        else:
            pts, W = weights(L['subs'])
            items.append((name, 'path', L['fill'], ('cubic', L['subs']), pts, W))


def d_of(shape, Q):
    kind, subs = shape
    out, k = [], 0
    if kind == 'poly':
        for s in subs:
            q = Q[k:k + len(s)]
            k += len(s)
            out.append('M' + 'L'.join('%.1f %.1f' % tuple(p) for p in q) + 'Z')
        return ''.join(out)
    for s in subs:
        q = Q[k:k + len(s)]
        k += len(s)
        seg = ['M%.1f %.1f' % tuple(q[0])]
        for j in range(len(q) // 3):
            seg.append('C%.1f %.1f %.1f %.1f %.1f %.1f' % (*q[3 * j + 1], *q[3 * j + 2], *q[(3 * j + 3) % len(q)]))
        out.append(''.join(seg) + 'Z')
    return ''.join(out)


OUT.mkdir(parents=True, exist_ok=True)
for fi in range(FRAMES):
    t = scene.frame_start + fi * LOOP / FRAMES
    scene.frame_set(int(t), subframe=t - int(t))
    M = np.array([np.array(rig.matrix_world @ rig.pose.bones[b].matrix @ rig.data.bones[b].matrix_local.inverted())
                  for b in bones])
    defs, body = [], []
    open_piece = None
    for name, kind, fill, subs, pts, W in items:
        P = np.c_[pts[:, 0] / 100, -pts[:, 1] / 100, np.zeros(len(pts)), np.ones(len(pts))]
        Q = np.einsum('pb,bij,pj->pi', W, M, P)
        Q = np.c_[Q[:, 0] * 100, -Q[:, 1] * 100]
        if name != open_piece:
            if open_piece is not None:
                body.append('</g>')
            open_piece = name
            body.append(f'<g id="{name}">')
        if kind == 'clip':
            # the body's clip has holes (the legs' free parts); a moving piece's outline
            # may fold over itself at a bent joint, which must not punch a hole
            rule = 'evenodd' if name == 'body' else 'nonzero'
            defs.append(f'<clipPath id="clip_{name}"><path clip-rule="{rule}" d="{d_of(subs, Q)}"/></clipPath>')
            body[-1] = f'<g id="{name}" clip-path="url(#clip_{name})">'
        else:
            body.append(f'<path fill="{fill}" d="{d_of(subs, Q)}"/>')
    body.append('</g>')
    vb = VIEWBOX
    (OUT / f'dog_{GAIT}_{fi + 1:02d}.svg').write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{vb[2]}" height="{vb[3]}" '
        f'viewBox="{" ".join(map(str, vb))}">\n<defs>\n' + GRADIENTS + '\n'.join(defs) + '\n</defs>\n'
        + '\n'.join(body) + '\n</svg>\n')
print('wrote', FRAMES, 'frames to', OUT)
