#!/usr/bin/env bash
# Trace the cat sheets (green background) into SVGs with Inkscape's command
# line: multicolour, stacked, background removed, no blur.
#
#   tools/trace_cats.sh OUT_DIR SHEET.jpg [SHEET.jpg ...]
#
# Needs Inkscape 1.3 or later, and python3 with Pillow. SCANS (number of
# colours, 24 to 32 is good) can be set in the environment.
#
# Inkscape's "remove background" drops the lightest colour, whatever it is. So
# the green is first turned pure white and the cat kept a little darker than
# that (its colours are restored in the SVG afterwards).
set -euo pipefail

SCANS=${SCANS:-32}

[ $# -ge 2 ] || { echo "usage: $0 OUT_DIR SHEET.jpg..." >&2; exit 2; }
out=$1
shift
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

for sheet in "$@"; do
    name=$(basename "${sheet%.*}")
    svg="$out/$name.svg"
    python3 - "$sheet" "$tmp/keyed.png" <<'PY'
import sys
from PIL import Image, ImageChops, ImageDraw, ImageFilter

im = Image.open(sys.argv[1]).convert('RGB')
bg = im.getpixel((2, 2))
w, h = im.size
# how far each pixel is from the background's colour (the widest channel)
r, g, b = ImageChops.difference(im, Image.new('RGB', im.size, bg)).split()
far = ImageChops.lighter(ImageChops.lighter(r, g), b)
# background: what is near its colour and joins the border, and any pocket
# that is very near it
near = far.point(lambda v: 255 if v < 100 else 0)
for x in range(0, w, 8):
    for seed in ((x, 0), (x, h - 1)):
        if near.getpixel(seed) == 255:
            ImageDraw.floodfill(near, seed, 128)
outer = near.point(lambda v: 255 if v == 128 else 0)
# pockets must be almost exactly the background's colour: eyes are green too
mask = ImageChops.lighter(outer, far.point(lambda v: 255 if v < 22 else 0))
# take the green cast off the rim of the cat
rim = outer.filter(ImageFilter.MaxFilter(5))
R, G, B = im.split()
G = Image.composite(ImageChops.darker(G, ImageChops.lighter(R, B)), G, rim)
cat = Image.merge('RGB', (R, G, B)).point(lambda v: v * 235 // 255)
cat.paste((255, 255, 255), mask=mask)
cat.save(sys.argv[2])
PY
    # object-trace: scans, smooth (blur), stacked, remove background,
    # speckles, smooth corners, optimize. Then the picture is deleted.
    OMP_NUM_THREADS=1 inkscape "$tmp/keyed.png" --actions="select-all;\
object-trace:$SCANS,false,true,true,4,1.0,0.2;\
select-clear;select-by-element:image;delete;\
export-filename:$svg;export-plain-svg;export-do" >/dev/null 2>&1
    # the colours back to their own brightness
    python3 - "$svg" <<'PY'
import re
import sys

path = sys.argv[1]
text = open(path).read()
text = re.sub(r'(fill:\s*#|fill="#)([0-9a-fA-F]{6})', lambda m: m[1] + ''.join(
    f'{min(255, round(int(m[2][i:i + 2], 16) * 255 / 235)):02x}' for i in (0, 2, 4)), text)
open(path, 'w').write(text)
PY
    echo "$svg: $(grep -c '<path' "$svg") colour layers"
done
