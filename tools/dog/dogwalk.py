"""The bulldog's walk: where every bone of the rig is, phase by phase.

Pure numpy, so Blender's own Python can use it (walk_dog.py keys it into
the .blend). Units are those of frame1.svg (y down); a bone's pose is a 3x3
affine matrix taking its rest points to their posed place.

The cycle is in place: a planted paw slides back `stride` units over the
`duty` share of the cycle, so the dog must travel stride / duty units per
cycle for its paws to stay put (Walk.travel).
"""
import json, math
import numpy as np

# How far a paw's stance is centred under its hip or shoulder (0: as drawn, 1: right under).
CENTRE = 0.8
# The gaits. stride: how far a planted paw slides back (units); duty: the share of
# the cycle a paw is on the ground; lift: how high a swinging paw rises; curl: how
# much a swinging paw folds back (radians); phase: when each paw lifts.
GAITS = {
    # lateral-sequence walk: near hind, near front, far hind, far front
    'walk': dict(stride=44.0, duty=0.62, lift={'front': 6.0, 'hind': 9.0}, curl=0.3,
                 phase={'near_hind': 0.0, 'near_front': 0.25, 'far_hind': 0.5, 'far_front': 0.75},
                 tail=0.22),
    # a brisk trot: diagonal pairs together (the front a touch late), paws down less
    # than half the time, a longer stride and a higher step
    'trot': dict(stride=52.0, duty=0.46, lift={'front': 11.0, 'hind': 12.0}, curl=0.45,
                 phase={'near_hind': 0.0, 'far_front': 0.04, 'far_hind': 0.5, 'near_front': 0.54},
                 tail=0.3),
    # a run (the game's dog covers a lot of ground): long strides, paws down
    # under a third of the time, the hind pair then the front pair landing
    # one just after the other, a high step
    'run': dict(stride=110.0, duty=0.3, lift={'front': 16.0, 'hind': 15.0}, curl=0.6,
                phase={'near_hind': 0.0, 'far_hind': 0.1, 'near_front': 0.45, 'far_front': 0.55},
                tail=0.35),
}
STRIDE, DUTY = GAITS['walk']['stride'], GAITS['walk']['duty']
LEGS = ('near_hind', 'near_front', 'far_hind', 'far_front')
SEGMENTS = ('upper', 'lower', 'paw')


def bone_names():
    return ['body', 'head', 'tail'] + [f'{s}.{leg}' for leg in LEGS for s in SEGMENTS]


def smooth(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def rot(a, c):
    """Rotation by a (radians; y down, so positive turns +x toward +y) about c."""
    cs, sn = math.cos(a), math.sin(a)
    cx, cy = c
    return np.array([[cs, -sn, cx - cs * cx + sn * cy], [sn, cs, cy - sn * cx - cs * cy], [0, 0, 1]])


def tr(dx, dy):
    return np.array([[1, 0, dx], [0, 1, dy], [0, 0, 1]], float)


def apply(M, p):
    return (M @ np.array([p[0], p[1], 1.0]))[:2]


def ang(v):
    return math.atan2(v[1], v[0])


class Walk:
    def __init__(self, parts_json, gait='walk'):
        self.g = GAITS[gait]
        self.travel = self.g['stride'] / self.g['duty']
        P = json.load(open(parts_json))['joints']
        self.body = P['body']
        self.head_pivot = P['head'][0]
        self.tail_pivot = P['tail'][0]
        self.legs = {}
        for leg in LEGS:
            j = {k: np.array(v, float) for k, v in P[leg].items()}
            j['kind'] = 'front' if leg.endswith('front') else 'hind'
            j['bend'] = -1      # elbow and hock: the joint is behind the leg's line
            j['C'] = np.array([j['A'][0], j['T'][1]])     # under the paw, on the ground
            self.legs[leg] = j

    def foot(self, name, ph):
        """Paw offset (dx, lift), its turn, and whether it is planted, at phase ph."""
        kind = self.legs[name]['kind']
        roll_max = 0.0 if kind == 'front' else 0.15
        g = self.g
        stride, duty = g['stride'], g['duty']
        u = (ph - g['phase'][name]) % 1.0
        if u < duty:
            s = u / duty
            return stride * (0.5 - s), 0.0, roll_max * smooth(s, 0.7, 1.0), True
        s = (u - duty) / (1 - duty)
        e = 0.5 - 0.5 * math.cos(math.pi * s)
        lift = g['lift'][kind] * math.sin(math.pi * s) ** 0.8
        curl = g['curl'] * math.sin(math.pi * min(1, s * 1.15)) ** 1.2
        return stride * (-0.5 + e), lift, roll_max * (1 - smooth(s, 0, 0.3)) + curl, False

    def targets(self, ph):
        out = {}
        for name, L in self.legs.items():
            dx, lift, roll, stance = self.foot(name, ph)
            # a planted paw turns about its toes, a swinging one about its middle
            base = L['T'] if stance else L['C']
            dx += CENTRE * (L['H'][0] - L['A'][0])
            pivot = base + np.array([dx, -lift])
            R = rot(roll, (0, 0))[:2, :2]
            out[name] = (pivot + R @ (L['A'] - base), roll)
        return out

    def need(self, ph):
        """How far each end of the body must come down for its planted paws."""
        t = self.targets(ph)
        need = {}
        for end in ('front', 'hind'):
            worst = 0.0
            for name, L in self.legs.items():
                if L['kind'] != end:
                    continue
                H, J, A = L['H'], L['J'], L['A']
                reach = 0.985 * (np.linalg.norm(J - H) + np.linalg.norm(A - J))
                Aw = t[name][0]
                dxh = Aw[0] - H[0]
                worst = min(worst, math.sqrt(max(reach ** 2 - dxh ** 2, 1)) - (Aw[1] - H[1]))
            need[end] = -worst
        return need['hind'], need['front']

    def drops(self, n):
        """The body's drop (hind, front) at n phases: smoothed, never less than needed."""
        needs = np.array([self.need(i / n) for i in range(n)])
        k = np.array([1, 4, 6, 4, 1], float)
        k /= k.sum()
        d = np.maximum.reduce([needs] + [np.roll(needs, s, 0) for s in (-1, 1)])
        d = sum(w * np.roll(d, s - 2, 0) for s, w in enumerate(k))
        return np.maximum(d, needs) + 1.0

    @staticmethod
    def ik(H, J, A, T, bend):
        a, b = np.linalg.norm(J - H), np.linalg.norm(A - J)
        d = np.clip(np.linalg.norm(T - H), abs(a - b) + 1e-3, a + b - 1e-3)
        c = np.clip((a * a + d * d - b * b) / (2 * a * d), -1, 1)
        base = ang(T - H)
        v = T - H
        J2 = None
        for sgn in (1, -1):
            cand = H + a * np.array([math.cos(base + sgn * math.acos(c)), math.sin(base + sgn * math.acos(c))])
            side = -(v[0] * (cand[1] - H[1]) - v[1] * (cand[0] - H[0]))  # > 0: joint ahead of H->T
            if J2 is None or side * bend > 0:
                J2 = cand
        t1 = ang(J2 - H) - ang(J - H)
        A2 = J2 + b * (T - J2) / max(np.linalg.norm(T - J2), 1e-6)
        t2 = ang(A2 - J2) - ang(A - J) - t1
        return t1, t2

    def pose(self, ph, drop):
        """Every bone's matrix at phase ph, the body down by drop (hind, front)."""
        targets = self.targets(ph)
        dh, df = drop
        xh = (self.legs['near_hind']['H'][0] + self.legs['far_hind']['H'][0]) / 2
        xf = (self.legs['near_front']['H'][0] + self.legs['far_front']['H'][0]) / 2
        pitch = math.atan2(df - dh, xf - xh)
        B = tr(0, (dh + df) / 2) @ rot(pitch, self.body[0])
        Binv = np.linalg.inv(B)
        M = {'body': B}
        # the head rides on the body (a nod of its own opens seams at the neck);
        # its bone is there to key one by hand
        M['head'] = B
        M['tail'] = B @ rot(self.g['tail'] * math.sin(2 * math.pi * ph), self.tail_pivot)
        for name, L in self.legs.items():
            Aw, roll = targets[name]
            t1, t2 = self.ik(L['H'], L['J'], L['A'], apply(Binv, Aw), L['bend'])
            U = B @ rot(t1, L['H'])
            Lo = U @ rot(t2, L['J'])
            # the paw: its turn is roll, whatever the leg above does
            M[f'upper.{name}'] = U
            M[f'lower.{name}'] = Lo
            M[f'paw.{name}'] = Lo @ rot(roll - (pitch + t1 + t2), L['A'])
        return M
