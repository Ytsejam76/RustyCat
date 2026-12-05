"""Key the gaits (dogwalk.py) on the dog rig, an action each ("walk", "trot"):
frames 1..LOOP, cycling. The walk is left as the rig's active action.

    flatpak run org.blender.Blender -b --python $PWD/tools/dog/walk_dog.py -- \\
        $PWD/art/dog/dog_rig.blend $PWD/art/dog/dog_walk.blend

Every bone gets a key on every frame (location and rotation), so the walk can
be reworked by hand in Blender afterwards; the keys cycle.
"""
import sys
from pathlib import Path
import bpy
import numpy as np
from mathutils import Matrix

sys.path.insert(0, str(Path(__file__).resolve().parent))
from dogwalk import GAITS, Walk, bone_names

SRC, DST = Path(sys.argv[-2]).resolve(), Path(sys.argv[-1]).resolve()
LOOP = 24
bpy.ops.wm.open_mainfile(filepath=str(SRC))
scene = bpy.context.scene
rig = bpy.data.objects['DogRig']


def blender(M):
    """A pose matrix in drawing units (y down) as a 4x4 in armature space."""
    a, b, tx = M[0]
    c, d, ty = M[1]
    return Matrix(((a, -b, 0, tx / 100), (-c, d, 0, -ty / 100), (0, 0, 1, 0), (0, 0, 0, 1)))


ORDER = ['root'] + bone_names()     # parents first


def key(gait):
    walk = Walk(str(SRC.parent / 'parts.json'), gait)
    drops = walk.drops(LOOP)
    if rig.animation_data:
        rig.animation_data.action = None
    for f in range(1, LOOP + 1):
        M = walk.pose((f - 1) / LOOP, drops[f - 1])
        for name in ORDER:
            pb = rig.pose.bones[name]
            if name in M:
                pb.matrix = blender(M[name]) @ pb.bone.matrix_local
            else:
                pb.matrix_basis = Matrix.Identity(4)
            bpy.context.view_layer.update()
        for pb in rig.pose.bones:
            pb.keyframe_insert('location', frame=f)
            pb.keyframe_insert('rotation_quaternion', frame=f)
    act = rig.animation_data.action
    act.name = gait
    act.use_fake_user = True
    # how far the dog goes per cycle for its paws to stay put (units)
    act['travel'] = walk.travel
    fcs = act.fcurves if hasattr(act, 'fcurves') else [
        fc for l in act.layers for s in l.strips for cb in s.channelbags for fc in cb.fcurves]
    for fc in fcs:
        for k in fc.keyframe_points:
            k.interpolation = 'BEZIER'
            k.handle_left_type = k.handle_right_type = 'AUTO_CLAMPED'
        if not any(m.type == 'CYCLES' for m in fc.modifiers):
            fc.modifiers.new('CYCLES')
    return act


actions = {g: key(g) for g in GAITS}
rig.animation_data.action = actions['walk']
scene.frame_start, scene.frame_end = 1, LOOP
bpy.ops.wm.save_as_mainfile(filepath=str(DST))
print('saved', DST)
