#!/usr/bin/env python3
"""Write the original's rhythmic in-game "music" as MIDI files.

    python3 tools/music/beeper_to_midi.py cat.exe art/music

This is not a melody sheet. While the cat plays, the game runs a small
generator on the PC speaker (CS:5A90.. in the original, `SoundService::tick`
here), whose rhythm comes from tables in the data segment:

  * a step every 3 BIOS ticks in the alley (mode 0), 2 in the rooms (mode 1);
  * 8 steps make a pattern: a byte of the pattern table, one bit a step,
    most significant first; a beep sounds where the bit is set;
  * which of the table's patterns comes next follows a counter and a
    accumulator that the game's random generator moves along;
  * the pitch comes from an 8-note table the pattern walks, or, now and then,
    from a random start swept down a step at a time.

Every beep is a few milliseconds of tone (0.4 ms to 3.4 ms), a pitched tick.
The generator is random, so no two runs are the same: this ports it, runs it
with the game's own random generator from its seed, and writes what it
played. Run another stretch of it with --skip. The dog's entrance (a random
warble for 12 ticks, then a rising chirp of 7 tones, again and again) is
written the same way, one call of the routine a tick.

A beat is 6 ticks (182 BPM), as in the title melody (sheet_to_midi.py): an
alley step is an eighth note, a room step an eighth-note triplet. The beeps
are written half a step long, to be heard.

Writes alley_beat.mid, rooms_beat.mid and dog_entrance.mid, and the alley's
beeps as a list, alley_beat_beeps.txt. To hear the beat as the game plays it,
the game's own speaker code turns that list into alley_beat.wav:

    cargo test --release render_alley_beat_wav -- --ignored
"""
import math
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from sheet_to_midi import PPQ, UNIT, meta, midi, track  # noqa: E402

SEED = 0xFA59  # the game's random generator at the start
PATTERNS = 40  # patterns to write for the alley and the rooms
PROGRAM = 115  # woodblock
GAP = 0.5      # the length of a beep, in steps


def load(exe):
    at = exe.find(struct.pack('<6H', 0, 384, 407, 431, 457, 484))
    if at < 0:
        sys.exit('the note table is not in this executable')
    base = at - 0x5324

    def byte(a):
        return exe[base + a]

    def word(a):
        return struct.unpack('<H', exe[base + a:base + a + 2])[0]

    return byte, word


class Random:
    """CS:2DFD: the game's generator, 16 bits."""

    def __init__(self, state=SEED):
        self.state = state

    def next(self):
        tv = self.state
        th = (tv >> 8) & 0xFF
        tv = (tv >> 1) | ((((tv & 0xFF) ^ th) >> 1) & 1) << 15
        self.state = tv
        return tv

    def masked(self, mask):
        return self.next() & mask

    def byte(self):
        return self.masked(0xFF)


def hz(divisor):
    return 1193182 / divisor


def pitch(divisor):
    return max(0, min(127, round(69 + 12 * math.log2(hz(divisor) / 440))))


def beeper(byte, word, mode, firings, rnd, skip):
    """Run the ambient beeper `firings` times (after `skip`): the divisor
    played at each firing and how long (in PIT counts), or None where it was
    silent. A port of
    SoundService::tick for modes 0 and 1."""
    threshold = word(0x59F2 + 2 * mode)
    gate_a, gate_b = byte(0x59FA + mode), byte(0x59FC + mode)
    inc, limit = byte(0x5A0A + mode), byte(0x5A0C + mode)
    pattern_at = word(0x59FE + 2 * mode)
    seq = [word(0x5A44 + 2 * i) for i in range(8)]
    primary, alt = word(0x5A02 + 2 * mode), word(0x5A06 + 2 * mode)
    cursor, phase, accum = 0x80, 0, 0
    divisor, ramp, hold, seq_ptr = 0x500, True, 0, word(0x5A54)
    out = []
    for n in range(skip + firings):
        next_ptr = (seq_ptr + 2) & 0xFFFF
        seq_div = seq[(next_ptr & 0xE) >> 1]
        length = primary  # in PIT counts: 1193182 a second
        if cursor & 1:
            length = 4096
            cursor = 0x80
            phase += 1
            masked = phase & gate_a
            if masked == 0:
                accum += inc
                if rnd.byte() <= limit:
                    hold = rnd.masked(7)
                else:
                    val = rnd.byte() << 1
                    ramp = bool(val & 2)
                    if ramp:
                        val += 0x300
                    divisor = val
            phase = masked | (accum & gate_b)
        else:
            cursor >>= 1
        if ramp:
            divisor = 0x500 if divisor <= 0xC8 else divisor - 0x19
        else:
            divisor, seq_ptr = seq_div, next_ptr
        played = None
        if byte(0x59C2 + pattern_at + phase) & cursor:
            played = (divisor, length)
        elif hold:
            hold -= 1
            played = (divisor, alt)
        if n >= skip:
            out.append(played)
    return threshold, out


def beat_midi(threshold, steps, title):
    step = threshold * UNIT  # MIDI ticks in a step
    ev = [(0, 0, meta(0x03, b'Beeper')), (0, 1, bytes([0xC0, PROGRAM]))]
    for i, beep in enumerate(steps):
        if beep is None or not 0 < beep[0] < 0x10000:
            continue
        divisor = beep[0]
        start = i * step
        ev.append((start, 3, bytes([0x90, pitch(divisor), 100])))
        ev.append((start + round(step * GAP), 2, bytes([0x80, pitch(divisor), 0])))
    return midi([ev], title)


def write_beeps(path, threshold, steps):
    """The alley's beeps as lines of "second, divisor, PIT counts", for the
    game's own speaker code to play (see the ignored test
    `render_alley_beat_wav` in src/sound/pcspeaker.rs)."""
    step = threshold / 18.2065  # seconds
    with open(path, 'w') as f:
        for i, beep in enumerate(steps):
            if beep is not None and 0 < beep[0] < 0x10000:
                f.write(f'{i * step:.6f} {beep[0]} {beep[1]}\n')


def dog(rnd, chirps=10):
    """The dog's entrance, a call of the routine a tick: tones of
    (first tick, ticks, divisor)."""
    out, t = [], 0
    mask, stride, divider = 0x000F, 1, 1
    for tick in range(12):  # the warm-up: 12 ticks
        divider = (divider - 1) & 0xFF
        if divider:
            continue
        divider = 2
        if rnd.masked(0xF) > 4:
            stride += 1
        if stride & 1:
            mask += 7
        out.append((tick, 2, rnd.masked(mask & 0x1FFF) + 400))
    t = 12
    pitch_mask = 0x01FF
    for _ in range(7 * chirps):
        out.append((t, 1, (pitch_mask & 0x1FF) + 0xC8))
        pitch_mask = (pitch_mask - 0x4B) & 0xFFFF
        t += 1
    return out


def dog_midi(tones):
    ev = [(0, 0, meta(0x03, b'Dog')), (0, 1, bytes([0xC0, 80]))]  # square lead
    for tick, ticks, divisor in tones:
        p = pitch(divisor)
        ev.append((tick * UNIT, 3, bytes([0x90, p, 100])))
        ev.append(((tick + ticks) * UNIT, 2, bytes([0x80, p, 0])))
    return midi([ev], 'Alley Cat dog entrance')


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    skip = 0
    for a in sys.argv[1:]:
        if a.startswith('--skip='):
            skip = int(a.split('=')[1])
    if len(args) != 2:
        sys.exit(__doc__)
    exe = Path(args[0]).read_bytes()
    out = Path(args[1])
    out.mkdir(parents=True, exist_ok=True)
    byte, word = load(exe)
    for mode, name in ((0, 'alley_beat'), (1, 'rooms_beat')):
        rnd = Random()
        threshold, steps = beeper(byte, word, mode, PATTERNS * 8, rnd, skip)
        (out / f'{name}.mid').write_bytes(beat_midi(
            threshold, steps, f'Alley Cat {name.replace("_", " ")}'))
        if mode == 0:
            write_beeps(out / 'alley_beat_beeps.txt', threshold, steps)
        played = sum(s is not None for s in steps)
        print(f'{name}: a step every {threshold} ticks, {len(steps)} steps, '
              f'{played} beeps, {len(steps) * threshold / 18.2065:.1f} s')
    tones = dog(Random())
    (out / 'dog_entrance.mid').write_bytes(dog_midi(tones))
    print(f'dog_entrance: {len(tones)} tones, '
          f'{(tones[-1][0] + 1) / 18.2065:.1f} s')


if __name__ == '__main__':
    main()
