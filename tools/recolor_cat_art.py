"""Recolour cat art from the saturated blue style to the sitting cat's soft
teal palette (rims like #63B5D0, slate shading, near-black body).

    python3 tools/recolor_cat_art.py FILE.svg...

Every blue (hue 200-240) in fills, strokes and gradient stops is moved: the
hue to the sitting cat's teal, the saturation down (more so the darker it
is), the mid tones lighter so the rims read like the sitting cat's. Near
black stays near black, desaturated. Other colours (the cyan eyes, the pink
tongue) are left alone. Files are rewritten in place.
"""
import colorsys
import re
import sys

HEX = re.compile(r"#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b")


def teal(m):
    hx = m.group(1)
    if len(hx) == 3:
        hx = "".join(c * 2 for c in hx)
    r, g, b = (int(hx[i:i + 2], 16) / 255 for i in (0, 2, 4))
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    deg = h * 360
    if not 200 <= deg <= 240 or s < 0.05:
        return m.group(0)
    if l < 0.1:
        l2, s2 = l, min(s, 0.12)
    else:
        l2 = l if l < 0.25 else min(0.75, 0.25 + (l - 0.25) * 1.4)
        s2 = 0.22 + 0.32 * min(1.0, max(0.0, (l2 - 0.15) / 0.45))
    h2 = (195 if l2 > 0.45 else 204) / 360
    r, g, b = colorsys.hls_to_rgb(h2, l2, s2)
    return "#%02X%02X%02X" % (round(r * 255), round(g * 255), round(b * 255))


for f in sys.argv[1:]:
    s = open(f).read()
    open(f, "w").write(HEX.sub(teal, s))
print("recoloured", len(sys.argv) - 1, "files")
