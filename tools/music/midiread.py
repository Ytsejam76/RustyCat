"""Minimal MIDI reader: prints tracks' notes as (beat, length, name)."""
import struct, sys
NAMES = ['C','C#','D','D#','E','F','F#','G','G#','A','A#','B']
def vlq(b, i):
    v = 0
    while True:
        c = b[i]; i += 1; v = (v << 7) | (c & 0x7F)
        if not c & 0x80: return v, i
def read(path):
    b = open(path, 'rb').read()
    assert b[:4] == b'MThd'
    fmt, ntrk, div = struct.unpack('>HHH', b[8:14])
    i = 14; tracks = []
    for _ in range(ntrk):
        assert b[i:i+4] == b'MTrk'
        ln = struct.unpack('>I', b[i+4:i+8])[0]; j = i + 8; end = j + ln; i = end
        t = 0; run = None; on = {}; notes = []; meta = []
        while j < end:
            d, j = vlq(b, j); t += d
            st = b[j]
            if st == 0xFF:
                typ = b[j+1]; l, k = vlq(b, j+2); meta.append((t, typ, b[k:k+l])); j = k + l; continue
            if st in (0xF0, 0xF7):
                l, k = vlq(b, j+1); j = k + l; continue
            if st & 0x80: run = st; j += 1
            ev = run & 0xF0; ch = run & 0x0F
            if ev in (0xC0, 0xD0): data = b[j:j+1]; j += 1
            else: data = b[j:j+2]; j += 2
            if ev == 0x90 and data[1] > 0: on[(ch, data[0])] = (t, data[1])
            elif ev in (0x80, 0x90):
                if (ch, data[0]) in on:
                    s, v = on.pop((ch, data[0])); notes.append((s, t - s, ch, data[0], v))
            elif ev == 0xC0: meta.append((t, 'program', ch, data[0]))
        tracks.append((sorted(notes), meta))
    return div, tracks
def name(n): return f"{NAMES[n % 12]}{n // 12 - 1}"
if __name__ == '__main__':
    div, tracks = read(sys.argv[1]); limit = float(sys.argv[2]) if len(sys.argv) > 2 else 1e9
    print('division', div)
    for k, (notes, meta) in enumerate(tracks):
        print('track', k, 'notes', len(notes), [m for m in meta if m[1] in (0x51, 0x58, 0x59, 'program') or (isinstance(m[1], int) and m[1] == 3)][:6])
        for s, l, ch, n, v in notes:
            if s / div >= limit: break
            print(f"  {s/div:7.3f} +{l/div:5.3f} ch{ch} {name(n)}")
