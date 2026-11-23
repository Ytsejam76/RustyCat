"""Bake each piece of cat art's scale into its SVG, so the modern look draws
every piece at one scale (CAT_SCALE): only the root's width and height
change; the viewBox keeps the drawing as it is.

    python3 tools/normalize_cat_art.py

The factors are those the renderer used per pose before (see the git
history of src/modern/cat.rs): the poses were sized against the old walk,
then everything grew so the walking cat's body is as long as the original
sprite's; the run matches the walk's head; the washing cat and the sitting cat
match the standing and walking cats' ink area; the hanging cat is sized to
28 game pixels tall. Run once: running it again would scale again.
"""
import re
from pathlib import Path

ART = Path(__file__).resolve().parent.parent / "assets/modern/cat"
CAT_SCALE = 0.108
GROW = 18.0 / 14.6
WALK = 0.78 * 175.5 / 746.0
FACTORS = {
    "jump_*.svg": GROW, "fall_*.svg": GROW,
    "stand.svg": GROW * 0.78,
    "cat_sitting.svg": 0.22 * 1.15,
    "hang_*.svg": 28.0 / 32.5,
    "cycles/walk/*.svg": GROW * WALK,
    "cycles/run/*.svg": GROW * WALK * 76.2 / 62.8,
    "cycles/idle/*.svg": GROW * 1.2 * 12.8 / (776.6 * CAT_SCALE),
}


def number(v):
    return float(re.match(r"[\d.]+", v).group(0))


done = 0
for pattern, k in FACTORS.items():
    for f in sorted(ART.glob(pattern)):
        s = f.read_text()
        head = re.search(r"<svg\b[^>]*>", s)
        tag = head.group(0)
        w = re.search(r'\swidth="([^"]+)"', tag)
        h = re.search(r'\sheight="([^"]+)"', tag)
        vb = re.search(r'\sviewBox="([^"]+)"', tag)
        if not vb:  # keep the drawing's own coordinates
            tag = tag.replace("<svg", f'<svg viewBox="0 0 {number(w.group(1))} {number(h.group(1))}"', 1)
        new = re.sub(r'\swidth="[^"]+"', f' width="{number(w.group(1)) * k:.4f}"', tag, count=1)
        new = re.sub(r'\sheight="[^"]+"', f' height="{number(h.group(1)) * k:.4f}"', new, count=1)
        f.write_text(s[:head.start()] + new + s[head.end():])
        done += 1
print("normalized", done, "files")
