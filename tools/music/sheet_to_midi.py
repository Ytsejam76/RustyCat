#!/usr/bin/env python3
"""Write the original title melody, read from cat.exe, as MIDI files.

    python3 tools/music/sheet_to_midi.py cat.exe art/music

The game plays its melody from a sheet of 845 bytes, one per timer tick
(18.2065 a second): a byte is an offset into a table of 52 PIT divisors (the
note), 0 switches the speaker off for that tick, 0x66 ends it. With one tone
at a time, two voices are faked by alternating their notes every tick.

Two files are written:

  title_theme_original.mid  what a musician would write: a note lasts until
      the next one (at most a beat), and a stretch that alternates two notes
      every tick becomes two voices, each note held. Melody on channel 1, the
      alternating upper or lower voice on channel 2. Piano.
  title_theme_literal.mid   the speaker as it plays: every non-zero byte a note
      of exactly one tick, on one channel, with a square lead.

A beat is 6 ticks (182 BPM): the notes fall on its triplets (2 ticks), which
is its swing. A tick is 80 of the 480 MIDI ticks of a quarter note.

The table is tuned about 16 cents flat of A = 440; notes are the nearest
semitone.
"""
import math
import struct
import sys
from pathlib import Path

TICKS_A_SECOND = 1193182 / 65536  # the PC's timer interrupt
TICKS_A_BEAT = 6
PPQ = 480
UNIT = PPQ // TICKS_A_BEAT  # MIDI ticks in a game tick
END = 0x66
MELODY_AT = 0x68  # the sheet, from the start of the divisor table


def read_sheet(exe):
    table = struct.pack('<6H', 0, 384, 407, 431, 457, 484)
    at = exe.find(table)
    if at < 0:
        sys.exit('the note table is not in this executable')
    divisors = struct.unpack('<52H', exe[at:at + 104])
    sheet = []
    for b in exe[at + MELODY_AT:]:
        if b == END:
            break
        sheet.append(b)
    pitch = {}
    for offset in range(2, 104, 2):
        hz = 1193182 / divisors[offset // 2]
        pitch[offset] = round(69 + 12 * math.log2(hz / 440))
    return sheet, pitch


def vlq(n):
    out = [n & 0x7F]
    while n >> 7:
        n >>= 7
        out.append((n & 0x7F) | 0x80)
    return bytes(reversed(out))


def track(events):
    """events: (time, order, bytes) -> a track chunk."""
    data = bytearray()
    last = 0
    for time, _, body in sorted(events, key=lambda e: (e[0], e[1])):
        data += vlq(time - last) + body
        last = time
    data += vlq(0) + b'\xff\x2f\x00'
    return b'MTrk' + struct.pack('>I', len(data)) + bytes(data)


def meta(kind, payload):
    return bytes([0xFF, kind, len(payload)]) + payload


def midi(tracks, title):
    tempo = round(1e6 * TICKS_A_BEAT / TICKS_A_SECOND)
    first = [
        (0, 0, meta(0x03, title.encode())),
        (0, 1, meta(0x51, struct.pack('>I', tempo)[1:])),
        (0, 2, meta(0x58, bytes([4, 2, 24, 8]))),
    ]
    chunks = [track(first)] + [track(t) for t in tracks]
    head = b'MThd' + struct.pack('>IHHH', 6, 1, len(chunks), PPQ)
    return head + b''.join(chunks)


def channel_track(name, channel, program, notes):
    """notes: (start tick, end tick, midi pitch)."""
    ev = [(0, 0, meta(0x03, name.encode())),
          (0, 1, bytes([0xC0 | channel, program]))]
    for start, end, pitch in notes:
        ev.append((start * UNIT, 3, bytes([0x90 | channel, pitch, 96])))
        ev.append((end * UNIT, 2, bytes([0x80 | channel, pitch, 0])))
    return ev


def runs(sheet):
    """Stretches of consecutive non-zero ticks: (first tick, bytes)."""
    out, t = [], 0
    while t < len(sheet):
        if sheet[t]:
            s = t
            while t < len(sheet) and sheet[t]:
                t += 1
            out.append((s, sheet[s:t]))
        else:
            t += 1
    return out


def pieces(start, run, pitch):
    """Split a stretch into (first tick, bytes, two voices?): where the notes
    keep jumping far (7 semitones or more) for 4 or more in a row, a low voice
    and a high voice are taking turns every tick."""
    far = [False] + [abs(pitch[run[i]] - pitch[run[i - 1]]) >= 7
                     for i in range(1, len(run))]
    marked = [False] * len(run)
    i = 1
    while i < len(run):
        if far[i]:
            j = i
            while j < len(run) and far[j]:
                j += 1
            if j - i >= 3:  # 3 jumps join 4 notes
                for k in range(i - 1, j):
                    marked[k] = True
            i = j
        else:
            i += 1
    out, k = [], 0
    while k < len(run):
        j = k
        while j < len(run) and marked[j] == marked[k]:
            j += 1
        out.append((start + k, run[k:j], marked[k]))
        k = j
    return out


def musical(sheet, pitch):
    """(melody notes, second voice notes), as (start, end, pitch)."""
    items = []  # (tick, byte) of the single melody line
    voices = []  # ([lower notes], [upper notes]) of alternating stretches
    second = []
    all_pieces = [p for start, run in runs(sheet) for p in pieces(start, run, pitch)]
    for start, run, poly in all_pieces:
        if not poly:
            items += [(start + i, b) for i, b in enumerate(run)]
            continue
        lines = [[(start + i, b) for i, b in enumerate(run) if i % 2 == k]
                 for k in (0, 1)]
        # The lower line carries the melody.
        mean = [sum(pitch[b] for _, b in line) / len(line) for line in lines]
        low, high = (0, 1) if mean[0] <= mean[1] else (1, 0)
        voices.append(lines[low])
        for line, out in ((lines[low], 'melody'), (lines[high], 'second')):
            # Equal notes in a row are one held note, to a step past the last.
            held = []
            for tick, b in line:
                if held and held[-1][2] == b and tick - held[-1][1] <= 2:
                    held[-1][1] = tick
                else:
                    held.append([tick, tick, b])
            notes = [(s, e + 2, pitch[b]) for s, e, b in held]
            if out == 'melody':
                items += [('held', n) for n in notes]
            else:
                second += notes
    # The melody line: single ticks last to the next one, at most a beat.
    singles = sorted((i for i in items if i[0] != 'held'), key=lambda i: i[0])
    held = [i[1] for i in items if i[0] == 'held']
    onsets = sorted([t for t, _ in singles] + [h[0] for h in held])
    melody = []
    for tick, b in singles:
        later = [o for o in onsets if o > tick]
        end = min(later[0] if later else tick + TICKS_A_BEAT, tick + TICKS_A_BEAT)
        melody.append((tick, end, pitch[b]))
    melody += held
    return sorted(melody), sorted(second)


def literal(sheet, pitch):
    return [(t, t + 1, pitch[b]) for t, b in enumerate(sheet) if b]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    exe = Path(sys.argv[1]).read_bytes()
    out = Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    sheet, pitch = read_sheet(exe)
    melody, second = musical(sheet, pitch)
    (out / 'title_theme_original.mid').write_bytes(midi([
        channel_track('Melody', 0, 0, melody),
        channel_track('Second voice', 1, 0, second),
    ], 'Alley Cat title melody'))
    (out / 'title_theme_literal.mid').write_bytes(midi([
        channel_track('PC speaker', 0, 80, literal(sheet, pitch)),
    ], 'Alley Cat title melody, as the speaker plays it'))
    secs = len(sheet) / TICKS_A_SECOND
    print(f'{len(sheet)} ticks, {secs:.1f} s; {len(melody)} melody notes, '
          f'{len(second)} in the second voice, {len(literal(sheet, pitch))} '
          'speaker notes')


if __name__ == '__main__':
    main()
