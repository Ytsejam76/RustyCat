# Bulldog art pipeline

Makes the bulldog's walk from frame 1 of the walk sheet (`art/dog/frame1.svg`).
Nothing here is needed to build the game. The cutting steps run with the
system Python 3 (numpy, scipy, shapely, opencv, Pillow, lxml) plus
`scratch/venv` for svgpathtools, and `inkscape` on the PATH. The Blender steps
run in Blender's own Python (flatpak), which needs absolute paths.

    cd art/dog
    # 1. find the far legs; every path whole, white holes taken out  -> layers_all.json, far.json
    python3 ../../tools/dog/split_far.py
    # 2. cut the pieces (parts.json: regions, cuts, limbs, joints)    -> pieces.json, dog_parts.svg
    python3 ../../tools/dog/cut_dog.py
    cd ../..
    R=$PWD
    # 3. the rig: a mesh per piece, bones, smooth weights             -> dog_rig.blend
    flatpak run org.blender.Blender -b --python $R/tools/dog/build_dog.py -- $R/art/dog/dog_rig.blend
    # 4. key the gaits (tools/dog/dogwalk.py), 24 frames each, cycling -> dog_walk.blend
    flatpak run org.blender.Blender -b --python $R/tools/dog/walk_dog.py -- \
        $R/art/dog/dog_rig.blend $R/art/dog/dog_walk.blend
    # 5. export SVG frames: the drawing's curves moved by the rig
    flatpak run org.blender.Blender -b --python $R/tools/dog/export_dog.py -- \
        --blend $R/art/dog/dog_walk.blend --out $R/scratch/dogwalk/bf [--frames 16] [--rest]

`dog_walk.blend` can be edited by hand in Blender (weights, keys); step 5
alone exports it again. Steps 3 and 4 rebuild it from scratch, losing
hand edits.

## How the pieces work
Pieces are drawn in the order of `parts.json` "order": the far legs and the
tail behind the body, then the near legs and the head over it. Each piece
keeps the drawing's paths whole and is drawn as a group clipped by its own
outline, which moves with the rig, so its edge blends into the identical
body beneath it without a seam.

- A near leg swings from the hip or shoulder. Its piece is its thigh or
  shoulder ("limbs") plus its free part (the drawing below its free line,
  "cuts"). Its weights fade into the body over `FREE_RAMP` inside the
  limb's inner edge, and the body gives the whole limb up. Where a limb
  borders background ("outside": beside the rump, the gap behind the front
  leg) its weights reach on out, so its outline there moves whole. A limb
  must overlap its free part (cut_dog.py stops otherwise).
- A far leg sits behind the body. The body gives up only the leg's free part,
  and a band of shade ("underlay") shows where the leg's top swings away.
- The head rides on the body: its bone is there to key a nod by hand.

The gaits in `dogwalk.py` (`GAITS`), keyed as one action each in the .blend:
"walk" (lateral sequence, paws down 62% of the cycle) and "trot" (brisk:
diagonal pairs, paws down 46%, longer stride, higher step). Export one with
`--action trot`. The cycles are in place: the dog must travel stride / duty
units per cycle for the paws to stay put (walk 71, trot 113; stored on each
action as "travel").
