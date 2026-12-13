#!/usr/bin/env python3
"""Draw the bird cage, upright and going over, as vectors.

    tools/draw_cage.py

A cage is rods and rings, so it is drawn from its shape (the proportions and
the falling poses of the painted one) rather than traced: one model, tipped
over, keeps its size and its bars in every pose. Writes
assets/modern/rooms/aviary/cage_*.svg, each pose's far side and near side
(the bird is drawn between them), whose width and height are world
units. Needs only python3.
"""

from math import cos, pi, radians, sin
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "assets/modern/rooms/aviary"

# The upright cage's height in world units.
HEIGHT = 30.0
# The cage, in drawing units: the radius of its wall, the heights of the two
# rings on it, and where its domed bars meet under the cap.
RADIUS = 300
TOP_RING, LOW_RING = 478, 156
CAP, CAP_RADIUS = 730, 80
# How much of a level circle's depth shows: it is seen from a little above.
LOOK_DOWN = 0.17
# Where the bars stand, in degrees round from the front.
FRONT_BARS = (-74, -47, -23, 0, 23, 47, 74)
BACK_BARS = (-150, -127, 127, 150, 180)
# The door's sides, round from the front, and its heights.
DOOR = (-22, 22)
DOOR_HEIGHTS = (105, 420)
# How far round an open door's cage has turned.
OPEN_TURN = 30
# Each pose's lean (degrees, to the right) and how far its door has swung.
POSES = {
    "closed": (0, 0),
    "tip_1": (-7, 110),
    "tip_2": (15, 160),
    "tip_3": (23, 170),
    "tip_4": (90, 165),
}

EDGE = "#3b2410"
WOOD, WOOD_LIGHT = "#8a5a34", "#b98555"


class Cage:
    def __init__(self, lean, swing):
        self.lean = radians(lean)
        self.swing = swing
        # lying down, its round ends show a little, as the painted one's do
        self.turn = LOOK_DOWN * max(0.0, sin(self.lean))
        self.body = []
        self.points = []

    def see(self, x, h, z):
        """The point `x` across, `h` up and `z` towards us, on the page."""
        c, s = cos(self.lean), sin(self.lean)
        across = x * c + h * s + z * self.turn
        down = x * s - h * c + z * LOOK_DOWN
        return across, down

    def round(self, angle, h, radius=RADIUS):
        a = radians(angle)
        return self.see(radius * sin(a), h, radius * cos(a))

    def note(self, points, margin):
        for x, y in points:
            self.points += [(x - margin, y - margin), (x + margin, y + margin)]

    def line(self, points, width, fill, shine=True, closed=False):
        """A rod through `points`: its outline, its metal and its shine."""
        self.note(points, width / 2 + 4)
        d = "M" + "L".join(f"{x:.1f},{y:.1f}" for x, y in points) + ("Z" if closed else "")
        common = f'd="{d}" fill="none" stroke-linecap="round" stroke-linejoin="round"'
        self.body.append(f'<path {common} stroke="{EDGE}" stroke-width="{width + 8}"/>')
        self.body.append(f'<path {common} stroke="{fill}" stroke-width="{width}"/>')
        if shine:
            self.body.append(
                f'<path {common} stroke="#fbe6a8" stroke-opacity="0.55" '
                f'stroke-width="{width * 0.28:.1f}" '
                f'transform="translate({-width * 0.18:.1f} {-width * 0.18:.1f})"/>'
            )

    def shape(self, points, fill, edge=8):
        self.note(points, edge / 2)
        d = "M" + "L".join(f"{x:.1f},{y:.1f}" for x, y in points) + "Z"
        self.body.append(
            f'<path d="{d}" fill="{fill}" stroke="{EDGE}" stroke-width="{edge}" '
            'stroke-linejoin="round"/>'
        )

    def arc(self, h, first, last, radius=RADIUS):
        return [self.round(first + (last - first) * i / 40, h, radius) for i in range(41)]

    def bar(self, angle):
        """From the tray up the wall, then over the dome to the cap."""
        up = [self.round(angle, 6), self.round(angle, TOP_RING)]
        for i in range(1, 17):
            t = pi / 2 * (1 - i / 16)
            radius = CAP_RADIUS * 0.6 + (RADIUS - CAP_RADIUS * 0.6) * sin(t)
            up.append(self.round(angle, TOP_RING + (CAP - TOP_RING) * cos(t), radius))
        return up

    def tray(self):
        rim = [self.round(a, 0, 308) for a in range(0, 360, 5)]
        foot = [self.round(a, -48, 322) for a in range(0, 360, 5)]
        self.shape(hull(rim + foot), "url(#band)")
        self.shape(rim, "url(#floor)", 7)
        self.line([self.round(a, -44, 320) for a in range(-92, 93, 4)], 6, "url(#gold)", False)

    def perch(self):
        ends = [self.round(-55, 165, 260), self.round(70, 190, 260)]
        self.line(ends, 36, WOOD, False)
        (x0, y0), (x1, y1) = ends
        self.body.append(
            f'<path d="M{x0:.1f},{y0 - 8:.1f}L{x1:.1f},{y1 - 8:.1f}" stroke="{WOOD_LIGHT}" '
            'stroke-width="9" stroke-linecap="round" fill="none"/>'
        )
        self.body.append(
            f'<circle cx="{x0:.1f}" cy="{y0:.1f}" r="18" fill="{WOOD_LIGHT}" '
            f'stroke="{EDGE}" stroke-width="5"/>'
        )

    def door(self):
        """Hinged on its right, swinging out."""
        # as it goes over, the cage turns its door our way round the side
        a, b = (radians(v + (OPEN_TURN if self.swing else 0)) for v in DOOR)
        hinge = (RADIUS * sin(b), RADIUS * cos(b))
        latch = (RADIUS * sin(a), RADIUS * cos(a))
        dx, dz = latch[0] - hinge[0], latch[1] - hinge[1]
        t = radians(self.swing)
        end = (hinge[0] + dx * cos(t) + dz * sin(t), hinge[1] - dx * sin(t) + dz * cos(t))
        low, high = DOOR_HEIGHTS

        def at(share, h):
            x = hinge[0] + (end[0] - hinge[0]) * share
            z = hinge[1] + (end[1] - hinge[1]) * share
            if self.swing == 0:
                z += 26  # it bulges with the wall
            return self.see(x, h, z)

        for share in (0.33, 0.67):
            self.line([at(share, low), at(share, high)], 9, "url(#gold)")
        self.line([at(0, low), at(1, low), at(1, high), at(0, high)], 16, "url(#gold)", True, True)
        middle = (low + high) / 2
        self.line([at(0.86, middle), at(1.08, middle)], 20, "url(#gold)")
        for h in (low + 45, high - 45):
            self.line([at(-0.02, h - 16), at(-0.02, h + 16)], 14, "url(#gold)")

    def top(self):
        dome = []
        for h, radius in ((CAP - 6, 84), (CAP + 26, 70), (CAP + 48, 40), (CAP + 56, 8)):
            dome += [self.round(a, h, radius) for a in range(0, 360, 10)]
        self.shape(hull(dome), "url(#cap)")
        self.line([self.round(a, CAP - 4, 84) for a in range(-90, 91, 6)], 7, "url(#gold)")
        x, y = self.see(0, CAP + 74, 0)
        self.note([(x, y)], 30)
        self.body.append(
            f'<circle cx="{x:.1f}" cy="{y:.1f}" r="25" fill="url(#knob)" '
            f'stroke="{EDGE}" stroke-width="7"/>'
        )
        cx, cy = self.see(0, CAP + 140, 0)
        ring = [(cx + 48 * cos(a / 20 * pi), cy + 48 * sin(a / 20 * pi)) for a in range(40)]
        self.line(ring, 17, "url(#gold)", True, True)

    def draw(self):
        # the far side, dimmer and thinner
        self.line(self.arc(TOP_RING, 90, 270), 11, "#8d6a39", False)
        self.line(self.arc(LOW_RING, 90, 270), 11, "#8d6a39", False)
        self.tray()
        for angle in BACK_BARS:
            self.line(self.bar(angle), 8, "#96713c", False)
        self.perch()
        # the near side, apart: the bird goes between the two
        self.far = len(self.body)
        for angle in FRONT_BARS:
            self.line(self.bar(angle), 12, "url(#gold)")
        self.line(self.arc(LOW_RING, -92, 92), 17, "url(#gold)")
        self.door()
        self.line(self.arc(TOP_RING, -92, 92), 19, "url(#gold)")
        self.line(self.arc(3, -92, 92, 308), 10, "url(#gold)")
        self.top()

    def svg(self, scale, body):
        """A page of the cage holding `body`, the same size for any."""
        xs, ys = zip(*self.points)
        left, top = min(xs), min(ys)
        wide, high = max(xs) - left, max(ys) - top

        def across(name, stops):
            """A blend across the cage, whichever way it lies."""
            (x0, y0), (x1, y1) = self.see(-330, 350, 0), self.see(330, 350, 0)
            return (
                f'<linearGradient id="{name}" gradientUnits="userSpaceOnUse" '
                f'x1="{x0:.1f}" y1="{y0:.1f}" x2="{x1:.1f}" y2="{y1:.1f}">'
                + "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in stops)
                + "</linearGradient>"
            )

        def lit(name, light, dark):
            return (
                f'<radialGradient id="{name}" cx="0.35" cy="0.3" r="0.8">'
                f'<stop offset="0" stop-color="{light}"/>'
                f'<stop offset="1" stop-color="{dark}"/></radialGradient>'
            )

        defs = (
            across("gold", ((0, "#a8742f"), (0.3, "#eac576"), (0.6, "#cf9c4c"), (1, "#99672a")))
            + across("band", ((0, "#9a682b"), (0.3, "#f4d488"), (0.55, "#cc9645"), (1, "#8a5a24")))
            + across("floor", ((0, "#80562a"), (0.45, "#b0803e"), (1, "#75491f")))
            + lit("cap", "#f6da92", "#a06d2c")
            + lit("knob", "#f9e2a0", "#96642a")
        )
        return (
            '<svg xmlns="http://www.w3.org/2000/svg" '
            f'width="{wide * scale:.2f}" height="{high * scale:.2f}" '
            f'viewBox="{left:.1f} {top:.1f} {wide:.1f} {high:.1f}">'
            f"<defs>{defs}</defs>{''.join(body)}</svg>\n"
        )


def hull(points):
    """The points round the outside."""
    points = sorted(set(points))

    def half(points):
        out = []
        for p in points:
            while len(out) > 1 and (out[-1][0] - out[-2][0]) * (p[1] - out[-2][1]) <= (
                out[-1][1] - out[-2][1]
            ) * (p[0] - out[-2][0]):
                out.pop()
            out.append(p)
        return out[:-1]

    return half(points) + half(points[::-1])


def main():
    cages = {name: Cage(*pose) for name, pose in POSES.items()}
    for cage in cages.values():
        cage.draw()
    ys = [y for _, y in cages["closed"].points]
    scale = HEIGHT / (max(ys) - min(ys))
    for name, cage in cages.items():
        for side, body in (("back", cage.body[: cage.far]), ("front", cage.body[cage.far :])):
            (OUT / f"cage_{name}_{side}.svg").write_text(cage.svg(scale, body))


if __name__ == "__main__":
    main()
