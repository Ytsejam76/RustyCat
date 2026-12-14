"""Cut a few presets out of a SoundFont 2 file into a small one.

    python3 tools/music/sf2_subset.py IN.sf2 OUT.sf2 BANK:PRESET[=BANK:PRESET] ...

A preset may be given another number in the small font: `8:80=0:80` takes
bank 8's preset 80 and calls it bank 0's.

Keeps the named presets, the instruments they use and the samples those use
(with any stereo partner), and only those samples' audio; every index and
offset is remapped. Used for the modern look's theme, which needs just a
piano and a double bass from FluidR3_GM (MIT licensed, Frank Wen).
"""
import struct
import sys

# record sizes in the pdta chunk
SIZES = {'phdr': 38, 'pbag': 4, 'pmod': 10, 'pgen': 4, 'inst': 22,
         'ibag': 4, 'imod': 10, 'igen': 4, 'shdr': 46}
GEN_INSTRUMENT, GEN_SAMPLE = 41, 53
PAD = 46                     # zero sample points after each sample, as the spec wants


def chunks(data):
    """The sub-chunks of a RIFF/LIST body: (id, body)."""
    i = 0
    while i + 8 <= len(data):
        cid = data[i:i + 4].decode('latin1')
        size = struct.unpack('<I', data[i + 4:i + 8])[0]
        yield cid, data[i + 8:i + 8 + size]
        i += 8 + size + (size & 1)


def lists(riff):
    out = {}
    for cid, body in chunks(riff[12:]):
        if cid == 'LIST':
            out[body[:4].decode('latin1')] = dict(chunks(body[4:]))
    return out


def records(blob, kind):
    n = SIZES[kind]
    return [blob[i:i + n] for i in range(0, len(blob), n)]


def chunk(cid, body):
    # SF2 chunks are even-sized (text ones too): pad within the size
    if len(body) & 1:
        body += b'\0'
    return cid.encode('latin1') + struct.pack('<I', len(body)) + body


def main():
    src, dst, *wanted = sys.argv[1:]
    number = lambda w: tuple(int(v) for v in w.split(':'))
    renamed = {number(w.split('=')[0]): number(w.split('=')[-1]) for w in wanted}
    wanted = list(renamed)
    riff = open(src, 'rb').read()
    L = lists(riff)
    info, sdta, pdta = L['INFO'], L['sdta'], L['pdta']
    smpl = sdta['smpl']
    R = {k: records(pdta[k], k) for k in SIZES}

    def u16(rec, at):
        return struct.unpack('<H', rec[at:at + 2])[0]

    # presets: name[20], preset, bank, bag index, library, genre, morph
    phdr = R['phdr']
    keep_presets = []
    for i, p in enumerate(phdr[:-1]):
        preset, bank = u16(p, 20), u16(p, 22)
        if (bank, preset) in wanted:
            keep_presets.append(i)
    if len(keep_presets) != len(wanted):
        sys.exit(f'found {len(keep_presets)} of {len(wanted)} presets')

    def bag_range(hdr, i, at):
        return range(u16(hdr[i], at), u16(hdr[i + 1], at))

    def gens_of(bags, gens, mods, b):
        return (range(u16(bags[b], 0), u16(bags[b + 1], 0)), range(u16(bags[b], 2), u16(bags[b + 1], 2)))

    # instruments used
    used_inst = []
    for p in keep_presets:
        for b in bag_range(phdr, p, 24):
            g, _ = gens_of(R['pbag'], R['pgen'], R['pmod'], b)
            for k in g:
                if u16(R['pgen'][k], 0) == GEN_INSTRUMENT:
                    i = u16(R['pgen'][k], 2)
                    if i not in used_inst:
                        used_inst.append(i)
    # samples used (with stereo partners)
    inst = R['inst']
    used_samp = []
    for i in used_inst:
        for b in bag_range(inst, i, 20):
            g, _ = gens_of(R['ibag'], R['igen'], R['imod'], b)
            for k in g:
                if u16(R['igen'][k], 0) == GEN_SAMPLE:
                    s = u16(R['igen'][k], 2)
                    if s not in used_samp:
                        used_samp.append(s)
    shdr = R['shdr']
    for s in list(used_samp):
        link, kind = u16(shdr[s], 42), u16(shdr[s], 44)
        if kind & 0x0E and link not in used_samp:      # right, left or linked: its partner too
            used_samp.append(link)

    # new sample data and headers
    new_smpl = bytearray()
    samp_map, new_shdr = {}, []
    for n, s in enumerate(used_samp):
        rec = shdr[s]
        name = rec[:20]
        start, end, ls, le, rate = struct.unpack('<IIIII', rec[20:40])
        pitch, corr, link, kind = rec[40], rec[41], u16(rec, 42), u16(rec, 44)
        base = len(new_smpl) // 2
        new_smpl += smpl[start * 2:end * 2] + b'\0' * (PAD * 2)
        samp_map[s] = n
        new_shdr.append([name, base, base + (end - start), base + (ls - start), base + (le - start),
                         rate, pitch, corr, link, kind])
    for r in new_shdr:
        r[8] = samp_map.get(r[8], 0)
    shdr_out = b''.join(r[0] + struct.pack('<IIIIIBBHH', *r[1:]) for r in new_shdr)
    shdr_out += b'EOS'.ljust(20, b'\0') + b'\0' * 26

    inst_map = {i: n for n, i in enumerate(used_inst)}

    def rebuild(headers, idx_list, bag_at, bags, gens, mods, gen_remap):
        """Headers, bags, gens and mods for the kept items, renumbered."""
        hdr_out, bag_out, gen_out, mod_out = [], [], [], []
        for i in idx_list:
            rec = bytearray(headers[i])
            struct.pack_into('<H', rec, bag_at, len(bag_out))
            hdr_out.append(bytes(rec))
            for b in bag_range(headers, i, bag_at):
                g, m = gens_of(bags, gens, mods, b)
                bag_out.append(struct.pack('<HH', len(gen_out), len(mod_out)))
                for k in g:
                    op, amt = u16(gens[k], 0), u16(gens[k], 2)
                    gen_out.append(struct.pack('<HH', op, gen_remap(op, amt)))
                mod_out += [mods[k] for k in m]
        return hdr_out, bag_out, gen_out, mod_out

    p_hdr, p_bag, p_gen, p_mod = rebuild(phdr, keep_presets, 24, R['pbag'], R['pgen'], R['pmod'],
                                         lambda op, a: inst_map[a] if op == GEN_INSTRUMENT else a)
    for n, rec in enumerate(p_hdr):
        bank, preset = renamed[u16(rec, 22), u16(rec, 20)]
        p_hdr[n] = rec[:20] + struct.pack('<HH', preset, bank) + rec[24:]
    i_hdr, i_bag, i_gen, i_mod = rebuild(inst, used_inst, 20, R['ibag'], R['igen'], R['imod'],
                                         lambda op, a: samp_map[a] if op == GEN_SAMPLE else a)
    # terminal records
    eop = bytearray(38); eop[:3] = b'EOP'; struct.pack_into('<H', eop, 24, len(p_bag))
    eoi = bytearray(22); eoi[:3] = b'EOI'; struct.pack_into('<H', eoi, 20, len(i_bag))
    p_bag.append(struct.pack('<HH', len(p_gen), len(p_mod)))
    i_bag.append(struct.pack('<HH', len(i_gen), len(i_mod)))
    p_gen.append(b'\0' * 4); i_gen.append(b'\0' * 4)
    p_mod.append(b'\0' * 10); i_mod.append(b'\0' * 10)

    pdta_out = b'pdta' + b''.join([
        chunk('phdr', b''.join(p_hdr) + bytes(eop)), chunk('pbag', b''.join(p_bag)),
        chunk('pmod', b''.join(p_mod)), chunk('pgen', b''.join(p_gen)),
        chunk('inst', b''.join(i_hdr) + bytes(eoi)), chunk('ibag', b''.join(i_bag)),
        chunk('imod', b''.join(i_mod)), chunk('igen', b''.join(i_gen)),
        chunk('shdr', shdr_out)])
    info_out = b'INFO' + b''.join(chunk(k, v) for k, v in info.items() if k in ('ifil', 'isng', 'INAM', 'ICOP', 'IENG'))
    info_out += chunk('ICMT', b'Cut from FluidR3_GM (Frank Wen, MIT license) for RustyCat.\0')
    sdta_out = b'sdta' + chunk('smpl', bytes(new_smpl))
    body = b'sfbk' + chunk('LIST', info_out) + chunk('LIST', sdta_out) + chunk('LIST', pdta_out)
    open(dst, 'wb').write(b'RIFF' + struct.pack('<I', len(body)) + body)
    print(f'{len(keep_presets)} presets, {len(used_inst)} instruments, {len(used_samp)} samples, '
          f'{len(new_smpl) // 1024} KB of audio')


main()
