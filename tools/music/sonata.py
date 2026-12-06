"""A ragtime in sonata form, D major, piano and double bass, loopable: the
modern look's title music.

First subject: the theme of theme-midi-midi.midi (its first 10 bars, an
octave up). Second subject: a syncopated tune in A major.

    python3 tools/music/sonata.py art/music/theme-midi-midi.midi \
        assets/modern/music/title_sonata.mid

Render it to listen with the game's sound font:

    fluidsynth -ni -F out.wav assets/modern/music/theme.sf2 \
        assets/modern/music/title_sonata.mid
"""
import os
import struct
import sys

from midiread import read

BEAT = 480
TEMPO_BPM = 176
NAMES = {'C': 0, 'D': 2, 'E': 4, 'F': 5, 'G': 7, 'A': 9, 'B': 11}


def n(s):
    """'C#5' -> MIDI number."""
    base = NAMES[s[0]]
    i = 1
    while i < len(s) and s[i] in '#b':
        base += 1 if s[i] == '#' else -1
        i += 1
    return base + 12 * (int(s[i:]) + 1)


# Chords: root pitch class and intervals.
QUALITY = {
    '': (0, 4, 7), 'm': (0, 3, 7), '7': (0, 4, 7, 10), 'm7': (0, 3, 7, 10),
    'maj7': (0, 4, 7, 11), '6': (0, 4, 7, 9), 'dim7': (0, 3, 6, 9),
    'aug': (0, 4, 8),
}


def chord(sym):
    """'F#7' -> (root pc, pcs). A bass note after '/' is ignored here."""
    sym = sym.split('/')[0]
    root = NAMES[sym[0]]
    q = sym[1:]
    if q[:1] in ('#', 'b'):
        root += 1 if q[0] == '#' else -1
        q = q[1:]
    root %= 12
    return root, [(root + i) % 12 for i in QUALITY[q]]


def bass_of(sym):
    if '/' in sym:
        return NAMES[sym.split('/')[1][0]] + (1 if sym.split('/')[1][1:2] == '#' else 0)
    return chord(sym)[0]


def nearest(pc, around, lo, hi):
    """The pitch of class `pc` nearest `around`, within lo..hi."""
    cands = [p for p in range(lo, hi + 1) if p % 12 == pc]
    return min(cands, key=lambda p: abs(p - around))


class Score:
    def __init__(self):
        self.parts = {'rh': [], 'lh': [], 'bass': []}
        self.bar = 0  # the current bar (0-based)

    def add(self, part, beat, dur, pitch, vel):
        """A note at absolute `beat` (from the piece's start)."""
        if dur <= 0:
            return
        self.parts[part].append((beat, dur, pitch, vel))

    def at(self, beat_in_bar, bar=None):
        return (self.bar if bar is None else bar) * 4 + beat_in_bar


S = Score()

# ---------------------------------------------------------------- ornaments


def grace(part, t, pitch, dur, vel, below=None):
    """A grace note just before the beat, then the note."""
    g = pitch - (below if below is not None else 1)
    S.add(part, t - 0.08, 0.08, g, vel - 15)
    S.add(part, t, dur, pitch, vel)


def mordent(part, t, pitch, dur, vel, upper=True, step=2):
    """Note, neighbour, note (quick), then held."""
    q = min(0.08, dur / 4)
    S.add(part, t, q, pitch, vel)
    S.add(part, t + q, q, pitch + (step if upper else -step), vel - 10)
    S.add(part, t + 2 * q, dur - 2 * q, pitch, vel)


def trill(part, t, pitch, dur, vel, step=2, speed=1 / 6, end_turn=True):
    """Alternate with the upper neighbour for `dur` beats."""
    k = 0
    x = t
    stop = t + dur - (2 * speed if end_turn else 0)
    while x + speed <= stop + 1e-6:
        S.add(part, x, speed, pitch + (step if k % 2 else 0), vel - (8 if k % 2 else 0))
        x += speed
        k += 1
    if end_turn:
        S.add(part, x, speed, pitch - 1, vel - 8)
        S.add(part, x + speed, t + dur - x - speed, pitch, vel)


def run(part, t, pitches, step, vel, last=None):
    """Notes `step` beats apart."""
    for i, p in enumerate(pitches):
        d = last if (last and i == len(pitches) - 1) else step
        S.add(part, t + i * step, d, p, vel)


def scale_pcs(key_pc, minor=False):
    steps = (0, 2, 4, 5, 7, 9, 11)
    return [(key_pc + s) % 12 for s in steps]


def scale_run(start, end, key_pc):
    """Diatonic notes from `start` to `end` (either way), both included."""
    pcs = set(scale_pcs(key_pc))
    up = end >= start
    out = [start]
    p = start
    while p != end:
        p += 1 if up else -1
        if p % 12 in pcs or p == end:
            out.append(p)
    return out


# ------------------------------------------------------------ accompaniment


class Voices:
    """The counter-line's last pitch, kept across bars."""
    tenor = n('A3')
    inner_last = None


def accompany(bar, chords, bass='two', lh='stride', mel=None, vel=1.0, nxt=None):
    """Accompany `bar` (absolute) over `chords`: [(beat, beats, symbol)].

    bass: 'two' (roots on 1 and 3, a walk-up on the 4th), 'walk'
    (quarters), 'pedal:A1' (repeated eighths), 'none'.
    More bass: 'tresillo' (3+3+2), 'charleston' (on 1 and the and of 2),
    'stop' (stop-time: one short hit on 1), 'push' (two-feel, the next
    chord anticipated on the and of 4: `nxt`).
    lh: 'stride' (counter-line on 1 and 3, chords on 2 and 4), 'sparse'
    (chords on 2 and 4 only), 'hab' (3+3+2), 'charleston', 'stop',
    'hemiola' (chords every three sixteenths, across the beat), 'none'.
    mel: the melody's pitches in the bar, to move the counter-line against.
    """
    t0 = bar * 4

    def chord_at(b):
        for s, l, sym in chords:
            if s <= b < s + l:
                return sym
        return chords[-1][2]

    # The double bass.
    if bass.startswith('pedal'):
        p = n(bass.split(':')[1])
        for k in range(8):
            S.add('bass', t0 + k * 0.5, 0.42, p, int((92 if k % 2 == 0 else 78) * vel))
    elif bass == 'two':
        for b in (0, 2):
            sym = chord_at(b)
            root = bass_of(sym)
            p = nearest(root, n('D2'), n('E1'), n('D3'))
            if b == 2 and chord_at(0) == sym:
                fifth = (chord(sym)[0] + 7) % 12
                p = nearest(fifth, n('A1'), n('E1'), n('D3'))
            S.add('bass', t0 + b, 0.9, p, int(96 * vel))
    elif bass == 'walk':
        nxt_sym = chords[-1][2]
        for b in range(4):
            sym = chord_at(b)
            r, pcs = chord(sym)
            if b == 0:
                p = nearest(bass_of(sym), n('D2'), n('E1'), n('D3'))
            elif b == 3:
                # A chromatic step into the next bar's root (guessed as the
                # same chord's root when unknown).
                target = nearest(r, Voices.walk_last, n('E1'), n('D3'))
                p = target + (1 if Voices.walk_last > target else -1)
            else:
                cand = [nearest(pc, Voices.walk_last + (2 if b == 1 else 3), n('E1'), n('D3')) for pc in pcs]
                p = min(cand, key=lambda x: abs(x - (Voices.walk_last + 3)))
            Voices.walk_last = p
            S.add('bass', t0 + b, 0.85, p, int(90 * vel))

    elif bass == 'tresillo':
        sym = chord_at(0)
        root = nearest(bass_of(sym), n('D2'), n('E1'), n('D3'))
        fifth = nearest((chord(sym)[0] + 7) % 12, root + 5, n('E1'), n('D3'))
        for b, p in ((0, root), (1.5, root), (3, fifth)):
            S.add('bass', t0 + b, 0.7 if b < 3 else 0.9, p, int((98 if b == 0 else 88) * vel))
    elif bass == 'charleston':
        sym = chord_at(0)
        root = nearest(bass_of(sym), n('D2'), n('E1'), n('D3'))
        S.add('bass', t0, 0.9, root, int(98 * vel))
        S.add('bass', t0 + 1.5, 0.45, root + 7 if root + 7 <= n('D3') else root - 5, int(88 * vel))
        sym2 = chord_at(2)
        S.add('bass', t0 + 2, 0.9, nearest(bass_of(sym2), root, n('E1'), n('D3')), int(92 * vel))
        S.add('bass', t0 + 3.5, 0.45, nearest((chord(sym2)[0] + 7) % 12, root, n('E1'), n('D3')), int(84 * vel))
    elif bass == 'stop':
        S.add('bass', t0, 0.4, nearest(bass_of(chord_at(0)), n('D2'), n('E1'), n('D3')), int(104 * vel))
    elif bass == 'push':
        for b in (0, 2):
            sym = chord_at(b)
            p = nearest(bass_of(sym), n('D2'), n('E1'), n('D3'))
            S.add('bass', t0 + b, 0.9 if b == 0 else 1.4, p, int(96 * vel))
        if nxt:
            S.add('bass', t0 + 3.5, 0.5, nearest(bass_of(nxt), n('D2'), n('E1'), n('D3')), int(100 * vel))

    # The piano's left hand.
    if lh == 'charleston':
        for b, ln in ((0, 0.9), (1.5, 0.4)):
            r, pcs = chord(chord_at(b))
            for p in sorted({nearest(pc, n('A3'), n('F3'), n('F4')) for pc in pcs})[:3]:
                S.add('lh', t0 + b, ln, p, int(68 * vel))
        for b in (2, 3.5):
            r, pcs = chord(chord_at(b))
            for p in sorted({nearest(pc, n('A3'), n('F3'), n('F4')) for pc in pcs})[:3]:
                S.add('lh', t0 + b, 0.4, p, int(62 * vel))
    elif lh == 'stop':
        r, pcs = chord(chord_at(0))
        for p in sorted({nearest(pc, n('A3'), n('F3'), n('F4')) for pc in pcs}):
            S.add('lh', t0, 0.4, p, int(80 * vel))
    elif lh == 'hemiola':
        k = 0
        while k * 0.75 < 4 - 1e-6:
            b = k * 0.75
            r, pcs = chord(chord_at(b))
            for p in sorted({nearest(pc, n('B3'), n('G3'), n('G4')) for pc in pcs[1:]})[:2]:
                S.add('lh', t0 + b, 0.3, p, int((70 if k % 2 == 0 else 58) * vel))
            k += 1
    if lh in ('stride', 'counter'):
        for b in (0, 2):
            sym = chord_at(b)
            r, pcs = chord(sym)
            # Contrary to the melody: when it goes up, the tenor goes down.
            want = Voices.tenor
            if mel and len(mel) > 1:
                want += -2 if mel[-1] > mel[0] else 2
            cand = [nearest(pc, want, n('E3'), n('E4')) for pc in pcs if pc != r] or [nearest(r, want, n('E3'), n('E4'))]
            p = min(cand, key=lambda x: abs(x - want))
            Voices.tenor = p
            S.add('lh', t0 + b, 0.95, p, int(70 * vel))
    if lh in ('stride', 'sparse'):
        for b in (1, 3):
            sym = chord_at(b)
            r, pcs = chord(sym)
            # A close voicing above the tenor: the chord's colour tones.
            vo = sorted({nearest(pc, n('G4') - 3, n('F#4') - 4, n('E5') - 3) for pc in pcs[1:]})
            for p in vo[:3]:
                S.add('lh', t0 + b, 0.35, p, int(60 * vel))
    elif lh == 'hab':
        for b in (0, 1.5, 3):
            sym = chord_at(b)
            r, pcs = chord(sym)
            vo = sorted({nearest(pc, n('A3'), n('E3'), n('E4')) for pc in pcs})
            for p in vo[:3]:
                S.add('lh', t0 + b, 0.4, p, int(66 * vel))


Voices.walk_last = n('D2')

# ------------------------------------------------------- melody rhythms


def syncopate(mel):
    """Ragtime anticipation: a longer note due on beat 1 or 3 comes half a
    beat early, taking it from the note before."""
    out = [list(x) for x in sorted(mel)]
    for i in range(1, len(out)):
        t, l, p = out[i]
        pt, pl, pp = out[i - 1]
        on_strong = abs((t % 2)) < 1e-6
        if on_strong and l >= 0.75 and pl >= 0.75 and abs(pt + pl - t) < 1e-6:
            out[i - 1][1] = pl - 0.5
            out[i][0] = t - 0.5
            out[i][1] = l + 0.5
    return [tuple(x) for x in out]


def dotted(mel):
    """Even eighths on the beat become long-short pairs."""
    out = [list(x) for x in sorted(mel)]
    for i in range(len(out) - 1):
        t, l, p = out[i]
        t2, l2, p2 = out[i + 1]
        if abs(l - 0.5) < 1e-6 and abs(l2 - 0.5) < 1e-6 and abs(t % 1) < 1e-6 and abs(t2 - t - 0.5) < 1e-6:
            out[i][1] = 0.75
            out[i + 1][0] = t + 0.75
            out[i + 1][1] = 0.25
    return [tuple(x) for x in out]


RHYTHMS = {'straight': lambda m: m, 'syncopate': syncopate, 'dotted': dotted}

# ------------------------------------------------------------- the subjects


def subject_one(theme_path):
    """The first 10 bars of the theme (beats 0..40), an octave up:
    [(beat, beats, pitch)]."""
    div, tracks = read(theme_path)
    notes = [x for notes, _ in tracks for x in notes]
    out = []
    for s, l, ch, p, v in notes:
        b = s / div
        if b >= 40:
            break
        out.append((b, l / div, p + 12))
    return out


# Its harmony in D, per bar: [(beat in bar, beats, chord)].
S1_CHORDS = [
    [(0, 2, 'D7'), (2, 2, 'G')],
    [(0, 3, 'G'), (3, 1, 'A7')],
    [(0, 2, 'D7'), (2, 2, 'G')],
    [(0, 4, 'A7')],
    [(0, 2, 'D7'), (2, 2, 'G')],
    [(0, 2, 'G'), (2, 1, 'E7'), (3, 1, 'A7')],
    [(0, 2, 'D7'), (2, 2, 'G')],
    [(0, 2, 'D/F#'), (2, 2, 'A7')],
    [(0, 2, 'D7'), (2, 2, 'G')],
    [(0, 2, 'G'), (2, 2, 'A7')],
]

# The second subject, in A: [(beat in bar, beats, note)] per bar.
S2 = [
    [(0, .5, 'C#5'), (.5, .25, 'E5'), (.75, .75, 'A5'), (1.5, .5, 'G#5'), (2, .5, 'A5'), (2.5, .5, 'B5'), (3, 1, 'C#6')],
    [(0, .25, 'B5'), (.25, .25, 'C#6'), (.5, .5, 'B5'), (1, .5, 'A5'), (1.5, .75, 'F#5'), (2.25, .25, 'E5'), (2.5, 1.5, 'C#5')],
    [(0, .5, 'D5'), (.5, .25, 'E5'), (.75, .75, 'G#5'), (1.5, .5, 'B5'), (2, .5, 'D6'), (2.5, .5, 'C#6'), (3, 1, 'B5')],
    [(0, .75, 'A5'), (.75, .25, 'E5'), (1, .5, 'C#5'), (1.5, .5, 'A4'), (2, 2, 'E5')],
    [(0, .5, 'F#5'), (.5, .25, 'A5'), (.75, .75, 'D6'), (1.5, .5, 'C#6'), (2, .5, 'D6'), (2.5, .5, 'E6'), (3, 1, 'F#6')],
    [(0, .5, 'F#6'), (.5, .5, 'C6'), (1, .5, 'A5'), (1.5, .5, 'F#5'), (2, 1, 'D#5'), (3, 1, 'F#5')],
    [(0, .5, 'E5'), (.5, .5, 'A5'), (1, 1, 'C#6'), (2, .5, 'A#5'), (2.5, .5, 'C#6'), (3, 1, 'E6')],
    [(0, .5, 'D#6'), (.5, .5, 'B5'), (1, .5, 'F#5'), (1.5, .5, 'A5'), (2, .5, 'G#5'), (2.5, .5, 'E5'), (3, .5, 'D5'), (3.5, .5, 'B4')],
]
S2_END = [(0, .5, 'E5'), (.5, .5, 'C#6'), (1, .25, 'B5'), (1.25, .25, 'C#6'), (1.5, .5, 'B5'), (2, 2, 'A5')]
S2_CHORDS = [
    [(0, 4, 'A')], [(0, 4, 'A')], [(0, 4, 'E7')], [(0, 4, 'A')],
    [(0, 4, 'D')], [(0, 4, 'D#dim7')], [(0, 2, 'A/E'), (2, 2, 'F#7')], [(0, 2, 'B7'), (2, 2, 'E7')],
]
S2_END_CHORDS = [(0, 2, 'E7'), (2, 2, 'A')]


def transpose_chords(chords, k):
    names = ['C', 'C#', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B']

    def one(sym):
        parts = sym.split('/')
        out = []
        for i, s in enumerate(parts):
            r = NAMES[s[0]]
            rest = s[1:]
            if rest[:1] in ('#', 'b'):
                r += 1 if rest[0] == '#' else -1
                rest = rest[1:]
            out.append(names[(r + k) % 12] + rest)
        return '/'.join(out)

    return [[(s, l, one(c)) for s, l, c in bar] for bar in chords]


def melody_pitches(notes, bar):
    return [p for b, l, p in notes if bar * 4 <= b < bar * 4 + 4]


# --------------------------------------------------------------- the piece

def place_subject_one(theme, start_bar, k=0, octave=0, style='plain', vel=92, tag=True,
                      grooves=None, rhythm='straight'):
    """Subject one from `start_bar`, transposed `k`, in `style`:
    plain, octaves (RH doubled an octave down, mordents), virtuoso (long
    notes filled with runs, LH in canon)."""
    shift = k + 12 * octave
    chords = transpose_chords(S1_CHORDS, k)
    key = (2 + k) % 12
    for i, bar_chords in enumerate(chords):
        bar = start_bar + i
        mel = [(b + start_bar * 4, l, p + shift) for b, l, p in theme if i * 4 <= b < i * 4 + 4]
        mel = RHYTHMS[rhythm](mel)
        if grooves:
            gb, gl = grooves[i % len(grooves)]
        else:
            gb, gl = ('two', 'stride') if style != 'virtuoso' else ('walk', 'sparse')
        nxt = chords[i + 1][0][2] if i + 1 < len(chords) else None
        accompany(bar, bar_chords, bass=gb, lh=gl, mel=[p for _, _, p in mel], nxt=nxt)
        for j, (t, l, p) in enumerate(mel):
            if style == 'octaves':
                if l >= 0.9:
                    mordent('rh', t, p, l, vel, upper=True, step=2 if (p + 2) % 12 in scale_pcs(key) else 1)
                else:
                    S.add('rh', t, l, p, vel)
                S.add('rh', t, l, p - 12, vel - 18)
            elif style == 'virtuoso' and l >= 1.25:
                # Hold briefly, then a run up the chord and back.
                S.add('rh', t, 0.5, p, vel)
                r, pcs = chord(next(c for s, ln, c in bar_chords if s <= (t - bar * 4) % 4 < s + ln) if bar_chords else 'D')
                arp = sorted({nearest(pc, p + 7, p, p + 14) for pc in pcs})
                notes = (arp + arp[::-1][1:])[: int((l - 0.5) / (1 / 6))]
                run('rh', t + 0.5, notes, 1 / 6, vel - 10)
            elif l >= 1.4 and style == 'plain' and j % 3 == 0:
                grace('rh', t, p, l, vel)
            else:
                S.add('rh', t, l, p, vel)
            # An inner voice a third or sixth below on the longer notes.
            if l >= 0.9 and style != 'virtuoso':
                r, pcs = chord(next((c for s, ln, c in bar_chords if s <= (t - bar * 4) < s + ln), bar_chords[0][2]))
                inner = [x for x in range(p - 9, p - 2) if x % 12 in pcs]
                if inner:
                    S.add('rh', t, l * 0.9, max(inner), vel - 26)
        if style == 'virtuoso':
            # The left hand imitates the subject, a beat late, two octaves
            # down: a canon.
            for t, l, p in mel:
                if t + 1 < (bar + 1) * 4 + 0.01:
                    S.add('lh', t + 1, min(l, 0.9), p - 24, 72)
    if tag:
        tb = start_bar + 10
        # The cadence: Em7 A7 | D, with a run down to the tonic.
        tag_ch = transpose_chords([[(0, 2, 'Em7'), (2, 2, 'A7')], [(0, 4, 'D')]], k)
        accompany(tb, tag_ch[0], mel=None)
        accompany(tb + 1, tag_ch[1], mel=None)
        top = n('B5') + shift if octave <= 0 else n('B5') + k
        grace('rh', tb * 4, top, 1, vel, below=2)
        run('rh', tb * 4 + 1, [top - 2, top - 3, top - 5], 0.5, vel - 6)
        trill('rh', tb * 4 + 2.5, top - 7 + 2, 1.5, vel - 6, step=1, speed=1 / 8)
        run('rh', (tb + 1) * 4, scale_run(n('A5') + k + 12 * min(octave, 0), n('D5') + k + 12 * min(octave, 0), key), 0.25, vel - 4, last=2.25)
        return tb + 2
    return start_bar + 10


def place_subject_two(start_bar, k=0, ornate=False, end=False, rhythm='straight', vel=90, bass='two', lh='stride',
                      grooves=None, bars=8):
    chords = transpose_chords(S2_CHORDS, k)
    for i in range(bars):
        bar = start_bar + i
        notes = S2[i]
        bar_chords = chords[i]
        if end and i == 7:
            notes = S2_END
            bar_chords = transpose_chords([S2_END_CHORDS], k)[0]
        mel = [(bar * 4 + b, l, n(p) + k) for b, l, p in notes]
        if rhythm == 'triplets':
            # The same notes, re-timed in triplet eighths (the last one held
            # to the bar's end): a rhythmic change.
            step = 1 / 3
            mel = [(bar * 4 + j * step, step if j < len(mel) - 1 else 4 - j * step, p)
                   for j, (_, _, p) in enumerate(mel)]
        elif rhythm in RHYTHMS:
            mel = RHYTHMS[rhythm](mel)
        gb, gl = grooves[i % len(grooves)] if grooves else (bass, lh)
        nxt = chords[i + 1][0][2] if i + 1 < len(chords) else None
        accompany(bar, bar_chords, bass=gb, lh=gl, mel=[p for _, _, p in mel], nxt=nxt)
        for j, (t, l, p) in enumerate(mel):
            if ornate and l >= 0.9 and j % 2 == 0:
                mordent('rh', t, p, l, vel, upper=False, step=1)
            elif ornate and l >= 0.7:
                grace('rh', t, p, l, vel, below=2)
            else:
                S.add('rh', t, l, p, vel)
            if ornate and l >= 0.45 and j % 2 == 1:
                # A sixth below: a second voice in the right hand.
                r, pcs = chord(bar_chords[0][2] if len(bar_chords) == 1 or (t - bar * 4) < bar_chords[1][0] else bar_chords[1][2])
                inner = [x for x in range(p - 10, p - 2) if x % 12 in pcs]
                if inner:
                    S.add('rh', t, l * 0.9, max(inner), vel - 24)
    return start_bar + bars


def build(theme_path):
    theme = subject_one(theme_path)
    bar = 0

    def exposition(bar, second):
        """The exposition from `bar`; the second time round its grooves and
        rhythms change."""
        # The vamp (also where the loop comes back to).
        vamp = [[(0, 4, 'D')], [(0, 2, 'D'), (2, 2, 'A7')]]
        for i, ch in enumerate(vamp):
            if second:
                accompany(bar + i, ch, bass='tresillo', lh='charleston')
            else:
                accompany(bar + i, ch)
        run('rh', bar * 4 + 1, [n('F#5'), n('A5'), n('D6')], 0.5, 80)
        grace('rh', bar * 4 + 3, n('F#6'), 1, 84)
        run('rh', (bar + 1) * 4, [n('E6'), n('C#6'), n('A5'), n('G5'), n('E5'), n('C#5')], 0.5, 80, last=1)
        bar += 2

        if second:
            # Charleston, then two bars of stop-time, pushed changes, the
            # tresillo.
            grooves = [('charleston', 'charleston')] * 4 + [('stop', 'stop')] * 2 + \
                [('push', 'stride')] * 2 + [('tresillo', 'hab')] * 2
            bar = place_subject_one(theme, bar, style='plain', grooves=grooves)
        else:
            bar = place_subject_one(theme, bar, style='plain')

        # Transition to A: D D/C# | Bm B7 | E7 | E7, the right hand climbing.
        trans = [[(0, 2, 'D'), (2, 2, 'D/C#')], [(0, 2, 'Bm'), (2, 2, 'B7')], [(0, 4, 'E7')], [(0, 4, 'E7')]]
        seq = [n('F#5'), n('A5'), n('D6'), n('C#6'), n('D6'), n('F#6'), n('E6'), n('D6')]
        for i, ch in enumerate(trans):
            if second:
                accompany(bar + i, ch, bass='walk' if i >= 2 else 'charleston', lh='hemiola' if i < 2 else 'sparse')
            else:
                accompany(bar + i, ch, bass='walk' if i >= 2 else 'two')
        if second:
            # The climb in dotted rhythm.
            run('rh', bar * 4, seq[:4], 0.5, 86)
            for j2, p2 in enumerate(seq[4:]):
                t2 = bar * 4 + 2 + (j2 // 2) + (0.75 if j2 % 2 else 0)
                S.add('rh', t2, 0.7 if j2 % 2 == 0 else 0.25, p2, 86)
        else:
            run('rh', bar * 4, seq, 0.5, 86)
        run('rh', (bar + 1) * 4, [n('D6'), n('B5'), n('F#5'), n('B5'), n('D#6'), n('F#6'), n('A6'), n('F#6')], 0.5, 86)
        run('rh', (bar + 2) * 4, [n('E6'), n('D6'), n('B5'), n('G#5'), n('E5'), n('G#5'), n('B5'), n('D6'),
                                 n('E6'), n('G#6'), n('B6'), n('D7')], 1 / 3, 84)
        trill('rh', (bar + 3) * 4, n('B6'), 2, 82, step=1)
        run('rh', (bar + 3) * 4 + 2, [n('A6'), n('G#6'), n('F#6'), n('E6'), n('D6'), n('C#6'), n('B5'), n('G#5')], 0.25, 80)
        bar += 4

        # The second subject, twice: the second time ornamented, ending in A.
        if second:
            bar = place_subject_two(bar, rhythm='syncopate',
                                    grooves=[('tresillo', 'charleston'), ('tresillo', 'charleston'),
                                             ('push', 'stride'), ('stop', 'stop')])
            bar = place_subject_two(bar, ornate=True, end=True, rhythm='dotted',
                                    grooves=[('two', 'hemiola'), ('two', 'hemiola'), ('walk', 'sparse'), ('walk', 'sparse'),
                                             ('charleston', 'charleston'), ('charleston', 'charleston'),
                                             ('push', 'stride'), ('two', 'stride')])
        else:
            bar = place_subject_two(bar)
            bar = place_subject_two(bar, ornate=True, end=True)

        # Closing: A E7 | A, broken octaves.
        accompany(bar, [(0, 2, 'A'), (2, 2, 'E7')], bass='charleston' if second else 'two')
        accompany(bar + 1, [(0, 4, 'A')], bass='stop' if second else 'two', lh='stop' if second else 'stride')
        for j2, p2 in enumerate([n('A5'), n('C#6'), n('E6'), n('A6'), n('G#6'), n('E6'), n('D6'), n('B5')]):
            S.add('rh', bar * 4 + j2 * 0.5, 0.45, p2, 84)
            S.add('rh', bar * 4 + j2 * 0.5 + 0.25, 0.2, p2 - 12, 70)
        mordent('rh', (bar + 1) * 4, n('A5'), 2, 88)
        S.add('rh', (bar + 1) * 4, 2, n('E5'), 66)
        S.add('rh', (bar + 1) * 4, 2, n('C#5'), 62)
        return bar + 2

    # Exposition, and its repeat, varied.
    bar = exposition(bar, second=False)
    bar = exposition(bar, second=True)

    # Development. Subject one in F, virtuoso, the left hand in canon.
    dev_start = bar
    bar = place_subject_one([x for x in theme if x[0] < 16], bar, k=3, octave=0, style='virtuoso', tag=False)
    bar = dev_start + 4
    # Then in Bb, a fourth higher still.
    place_subject_one([x for x in theme if x[0] < 16], bar, k=-4, octave=0, style='virtuoso', tag=False,
                      grooves=[('stop', 'stop'), ('charleston', 'charleston'), ('stop', 'stop'), ('tresillo', 'hab')])
    bar += 4

    # Subject two in Bb, in triplets over a 3+3+2 accompaniment.
    bar = place_subject_two(bar, k=1, rhythm='triplets', lh='hab', bass='walk', bars=4)

    # The double bass solo, in G: G | G | C | C#dim7 | G/D | E7 | A7 | D7.
    solo_ch = [[(0, 4, 'G')], [(0, 4, 'G')], [(0, 4, 'C')], [(0, 4, 'C#dim7')],
               [(0, 4, 'G/D')], [(0, 4, 'E7')], [(0, 4, 'A7')], [(0, 4, 'D7')]]
    solo = [
        # The first subject's head, in G, then its own answers.
        [(0, 1, 'F3'), (1, 1, 'F3'), (2, 1, 'E3'), (3, 1, 'E3')],
        [(0, .5, 'D3'), (.667, .333, 'E3'), (1, .5, 'D3'), (1.667, .75, 'C3'), (2.667, .333, 'B2'), (3, .333, 'C3'), (3.333, .333, 'D3'), (3.667, .333, 'E3')],
        [(0, .75, 'G3'), (.75, .25, 'E3'), (1, .5, 'C3'), (1.5, .5, 'E3'), (2, .333, 'G3'), (2.333, .333, 'A3'), (2.667, .333, 'G3'), (3, 1, 'E3')],
        [(0, .5, 'C#3'), (.5, .5, 'E3'), (1, .5, 'G3'), (1.5, .5, 'A#3'), (2, 1, 'A3'), (3, .5, 'G3'), (3.5, .5, 'E3')],
        [(0, .5, 'D3'), (.5, .25, 'B2'), (.75, .25, 'D3'), (1, .5, 'G3'), (1.5, .5, 'B3'), (2, .75, 'D4'), (2.75, .25, 'B3'), (3, 1, 'G3')],
        [(0, .333, 'E3'), (.333, .333, 'G#3'), (.667, .333, 'B3'), (1, .5, 'D4'), (1.5, .5, 'B3'), (2, .5, 'G#3'), (2.5, .5, 'E3'), (3, 1, 'D3')],
        [(0, .5, 'C#3'), (.5, .5, 'E3'), (1, .5, 'A3'), (1.5, .5, 'C#4'), (2, .25, 'E4'), (2.25, .25, 'C#4'), (2.5, .25, 'A3'), (2.75, .25, 'G3'), (3, .5, 'E3'), (3.5, .5, 'C#3')],
        [(0, 1, 'D3'), (1, .5, 'F#3'), (1.5, .5, 'A3'), (2, .5, 'C4'), (2.5, .5, 'A3'), (3, .5, 'F#3'), (3.5, .5, 'D3')],
    ]
    for chorus in range(2):
        for i in range(8):
            b = bar + chorus * 8 + i
            accompany(b, solo_ch[i], bass='none',
                      lh=('stop' if i % 4 < 2 else 'charleston') if chorus == 0 else ('hemiola' if i % 2 == 0 else 'sparse'),
                      vel=0.85)
            for j, (t, l, p) in enumerate(solo[i]):
                # Written as the bass sounds, an octave below the names.
                pitch = n(p) - 12
                if chorus == 0:
                    if l >= 0.9 and j == 0:
                        grace('bass', b * 4 + t, pitch, l * 0.95, 100, below=1)  # a slide into it
                    else:
                        S.add('bass', b * 4 + t, l * 0.95, pitch, 98)
                else:
                    # The second chorus, virtuoso: each note turned round its
                    # upper neighbour in triplets, the long ones trilled.
                    if l >= 0.9:
                        trill('bass', b * 4 + t, pitch, l, 98, step=2, speed=1 / 3, end_turn=False)
                    elif l >= 0.5:
                        run('bass', b * 4 + t, [pitch, pitch + 2, pitch], l / 3, 96)
                    else:
                        S.add('bass', b * 4 + t, l * 0.95, pitch, 98)
            # The piano answers the bass at the end of every other bar.
            if i % 2 == 1:
                r, pcs = chord(solo_ch[i][0][2])
                arp = sorted({nearest(pc, n('D6'), n('G5'), n('G6')) for pc in pcs})
                run('rh', b * 4 + 3, arp[:3], 1 / 3, 70)
    bar += 16

    # Retransition: subject one's head in canon in E (E A | E A), then the
    # dominant pedal on A with a trill.
    head = [x for x in theme if x[0] < 8]
    for rep in range(2):
        b0 = bar + rep * 2
        for i, ch in enumerate([[(0, 2, 'E7'), (2, 2, 'A')], [(0, 2, 'A'), (2, 2, 'E7')]]):
            accompany(b0 + i, ch, bass='walk', lh='none')
        for t, l, p in head:
            S.add('rh', b0 * 4 + t, l, p + 2 + 12 * rep, 88)   # in E (+2 from D)
            S.add('lh', b0 * 4 + t + 2, min(l, 1.5), p + 2 - 12, 74)  # the answer, two beats on
    bar += 4
    for i in range(4):
        b = bar + i
        accompany(b, [(0, 4, 'A7')], bass='pedal:A1', lh='sparse', vel=0.9 + 0.05 * i)
    trill('rh', bar * 4, n('E6'), 8, 84, step=2, speed=1 / 8)
    run('rh', (bar + 2) * 4, [n('G6'), n('E6'), n('C#6'), n('A5'), n('G5'), n('E5'), n('C#5'), n('A4'),
                             n('C#5'), n('E5'), n('G5'), n('A5'), n('C#6'), n('E6'), n('G6'), n('A6')], 0.25, 86)
    run('rh', (bar + 3) * 4, [n('G6'), n('F#6'), n('E6'), n('D6'), n('C#6'), n('B5'), n('A5'), n('G5'),
                             n('F#5'), n('E5'), n('D5'), n('C#5')], 1 / 3, 88)
    bar += 4

    # Recapitulation: subject one in D, in octaves with mordents.
    bar = place_subject_one(theme, bar, style='octaves', vel=94,
                            grooves=[('two', 'stride')] * 4 + [('push', 'charleston')] * 2 +
                            [('stop', 'stop')] + [('tresillo', 'hab')] + [('push', 'stride')] * 2)
    # A short bridge staying in D: Bm7 E7 | Em7 A7.
    accompany(bar, [(0, 2, 'Bm7'), (2, 2, 'E7')])
    accompany(bar + 1, [(0, 2, 'Em7'), (2, 2, 'A7')])
    run('rh', bar * 4, [n('D6'), n('C#6'), n('B5'), n('A5'), n('G#5'), n('B5'), n('D6'), n('F#6')], 0.5, 84)
    run('rh', (bar + 1) * 4, [n('G6'), n('E6'), n('B5'), n('G5'), n('A5'), n('C#6'), n('E6'), n('G6')], 0.5, 84)
    bar += 2
    # Subject two in D (down a fifth), ornamented, ending in D.
    bar = place_subject_two(bar, k=-7, ornate=True, end=True, rhythm='syncopate',
                            grooves=[('charleston', 'charleston'), ('tresillo', 'stride'), ('push', 'stride'), ('stop', 'stop'),
                                     ('two', 'hemiola'), ('two', 'hemiola'), ('push', 'charleston'), ('two', 'stride')])

    # Coda: D D7 | G G#dim7 | D/A B7 | Em7 A7: a last run up to the
    # leading note, and the loop's vamp resolves it.
    coda = [[(0, 2, 'D'), (2, 2, 'D7')], [(0, 2, 'G'), (2, 2, 'G#dim7')],
            [(0, 2, 'D/A'), (2, 2, 'B7')], [(0, 2, 'Em7'), (2, 2, 'A7')]]
    for i, ch in enumerate(coda):
        accompany(bar + i, ch, bass='walk')
    run('rh', bar * 4, scale_run(n('D5'), n('D7'), 2), 2 / 7 * 4 / 4, 86)
    for j, p in enumerate([n('B6'), n('G6'), n('D6'), n('B5'), n('G#5'), n('B5'), n('D6'), n('F6')]):
        S.add('rh', (bar + 1) * 4 + j * 0.5, 0.45, p, 84)
    grace('rh', (bar + 2) * 4, n('F#6'), 1.5, 90)
    mordent('rh', (bar + 2) * 4 + 2, n('D#6'), 2, 86, upper=False, step=1)
    run('rh', (bar + 3) * 4, [n('E6'), n('D6'), n('B5'), n('G5'), n('A5'), n('B5'), n('C#6'), n('D6'),
                             n('E6'), n('F#6'), n('G6'), n('C#6')], 1 / 3, 86)
    # The bass's last step leads up to the loop's first D.
    last = bar + 3
    S.parts['bass'] = [x for x in S.parts['bass'] if not (last * 4 + 3 <= x[0] < (last + 1) * 4)]
    S.add('bass', last * 4 + 3, 0.9, n('C#2'), 92)
    bar += 4
    return bar


# -------------------------------------------------------------------- MIDI

def vlq(v):
    out = [v & 0x7F]
    v >>= 7
    while v:
        out.append(0x80 | (v & 0x7F))
        v >>= 7
    return bytes(reversed(out))


def track(events, end_tick, name):
    """events: (tick, order, bytes). Ends exactly at `end_tick`."""
    data = b'\x00\xFF\x03' + vlq(len(name)) + name.encode()
    events = sorted(events)
    last = 0
    for tick, _, ev in events:
        data += vlq(tick - last) + ev
        last = tick
    data += vlq(end_tick - last) + b'\xFF\x2F\x00'
    return b'MTrk' + struct.pack('>I', len(data)) + data


def write(path, bars):
    end = bars * 4 * BEAT
    tempo = 60_000_000 // TEMPO_BPM
    t0 = [(0, 0, b'\xFF\x51\x03' + tempo.to_bytes(3, 'big')),
          (0, 0, b'\xFF\x58\x04\x04\x02\x18\x08'),
          (0, 0, b'\xFF\x59\x02\x02\x00')]  # D major
    out = [track(t0, end, 'Alley Cat Sonata (rag)')]
    setup = {'rh': (0, 0, 'Piano right hand'), 'lh': (1, 0, 'Piano left hand'), 'bass': (2, 32, 'Double bass')}
    for part, (ch, prog, name) in setup.items():
        ev = [(0, 0, bytes([0xC0 | ch, prog]))]
        for beat, dur, pitch, vel in S.parts[part]:
            a = max(0, round(beat * BEAT))
            b = min(end, round((beat + dur) * BEAT))
            if b <= a or a >= end:
                continue
            pitch = max(0, min(127, pitch))
            vel = max(1, min(127, int(vel)))
            ev.append((a, 2, bytes([0x90 | ch, pitch, vel])))
            ev.append((b, 1, bytes([0x80 | ch, pitch, 0])))
        out.append(track(ev, end, name))
    with open(path, 'wb') as f:
        f.write(b'MThd' + struct.pack('>IHHH', 6, 1, len(out), BEAT) + b''.join(out))


if __name__ == '__main__':
    bars = build(sys.argv[1])
    write(sys.argv[2], bars)
    secs = bars * 4 * 60 / TEMPO_BPM
    print(f"{bars} bars, {secs // 60:.0f}:{secs % 60:02.0f}")
