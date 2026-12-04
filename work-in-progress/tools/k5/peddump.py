"""(K5) peddump.py: reads ped-dumps.txt of a VICTORY_PED_DUMP run (planes-15, commit 9d66fdd).

  python peddump.py frames <label> [lo hi]          per captured frame: ped draws, buffers, offsets (summary)
  python peddump.py draws  <label> <frame>          every ped draw of one frame, decoded
  python peddump.py spans  <label> <lo> <hi>        door4 shape frames against clean ones: offsets, spans, overlaps
  python peddump.py raw    <label> <frame> [n]      the raw lines of one frame (first n)

The ped mesh shaders (MS_VS_PedTransformPreSkinD_*) take the mesh's place from the word at +0x54 of the 128-byte
record Srv8:s1+0: low 24 bits x 16 = byte offset; bits 24-25 zero = Srv285:s0+672 (the 50 MiB skinning output),
else Srv284:s0+264; bit 29 = 12 bytes a vertex, else bit 28 = 4, else 8; a 32-byte head at the offset.
"""
import sys, os, re, collections, struct

R = 'E:/crash/victory-scarlett-5080-runs/'
HEAD = re.compile(r'^id=(\d+) frame=(\d+) presented=(\d+) op_frame=(-?\d+) list=(\S+) (indirect|mesh|draw) (\d+) at (\S+) pipe=(.*) submitted_at=(\d+)$')


def parse(label):
    out, seen = [], set()
    for line in open(R + 'captures-%s/ped-dumps.txt' % label, encoding='utf-8', errors='replace'):
        line = line.rstrip('\n')
        parts = line.split(' || ')
        first = parts[0].split(' | ')
        m = HEAD.match(first[0])
        if not m:
            continue
        d = dict(id=int(m.group(1)), frame=int(m.group(2)), presented=int(m.group(3)), op_frame=int(m.group(4)),
                 list=m.group(5), how=m.group(6), count=int(m.group(7)), at=m.group(8), pipe=m.group(9),
                 submitted=int(m.group(10)), views={}, reads={})
        if d['id'] in seen:          # a list submitted again runs its deferred steps again
            continue
        seen.add(d['id'])
        for v in first[1:]:
            tag, _, what = v.partition(' ')
            d['views'][tag] = what
        for r in parts[1:]:
            m2 = re.match(r'(\S+) (0x[0-9a-f]+) = (.*)$', r)
            if m2:
                d['reads'][m2.group(1)] = (int(m2.group(2), 16), [int(w, 16) for w in m2.group(3).split()])
        d['short'] = short(d['pipe'])
        decode(d)
        out.append(d)
    return out


def short(pipe):
    m = re.search(r'(MS\w*?_VS_\w+?)(?:_Wrapped)?,', pipe + ',')
    names = re.findall(r'(M[A-Z]*_VS_[A-Za-z_]+?_[0-9a-f]{8})', pipe)
    return names[0] if names else pipe[-60:]


def buf(what):
    m = re.match(r'buf (0x[0-9a-f]+)\+(0x[0-9a-f]+)', what or '')
    return (int(m.group(1), 16), int(m.group(2), 16)) if m else None


def at(dd, place):
    """The entry whose tag ends with ':<place>' (registers differ between programs; slot+offset do not)."""
    for k, v in dd.items():
        if k.endswith(':' + place):
            return v
    return None


def decode(d):
    rec = at(d['reads'], 's1+0')
    d['w54'] = None
    if rec and len(rec[1]) > 21 and 'PreSkinD' in d['short']:
        w = rec[1][21]
        d['w54'] = w
        d['off'] = (w & 0xffffff) << 4
        d['sel'] = (w >> 24) & 3
        d['stride'] = 12 if w & (1 << 29) else (4 if w & (1 << 28) else 8)
        d['bufview'] = buf(at(d['views'], 's0+672' if d['sel'] == 0 else 's0+264'))
    d['b285'] = buf(at(d['views'], 's0+672'))
    d['b284'] = buf(at(d['views'], 's0+264'))
    cb = at(d['reads'], 's1+48')
    d['xform'] = [struct.unpack('<f', struct.pack('<I', w))[0] for w in cb[1]] if cb else None


def frames_cmd(label, lo=None, hi=None):
    ds = parse(label)
    by = collections.defaultdict(list)
    for d in ds:
        by[d['op_frame']].append(d)
    bufs = collections.Counter((d['short'], d.get('bufview')) for d in ds)
    print('%s: %d ped draw lines, %d frames' % (label, len(ds), len(by)))
    print('buffers read (program, (address, size)) over the run:')
    for (p, b), n in bufs.most_common(20):
        print('  %6d  %-48s %s' % (n, p, '-' if b is None else '%#x+%#x' % b))
    for f in sorted(by):
        if lo is not None and not (lo <= f <= hi):
            continue
        L = by[f]
        c = collections.Counter(d['short'] for d in L)
        print('%5d: %3d draws  %s' % (f, len(L), ', '.join('%s %d' % kv for kv in c.most_common())))


def draws_cmd(label, frame):
    for d in parse(label):
        if d['op_frame'] != frame:
            continue
        x = d['xform']
        pos = ('(%.2f %.2f %.2f | %.2f %.2f %.2f)' % (x[3], x[7], x[11], x[12], x[13], x[14])) if x and len(x) >= 16 else ''
        if d['w54'] is not None:
            print('id=%d %-44s %s %d sel=%d off=%#09x stride=%2d w54=%08x buf=%s rec=%s %s' % (
                d['id'], d['short'], d['how'], d['count'], d['sel'], d['off'], d['stride'], d['w54'],
                '-' if d['bufview'] is None else '%#x+%#x' % d['bufview'],
                ' '.join('%x' % w for w in at(d['reads'], 's1+0')[1][:32]), pos))
        else:
            print('id=%d %-44s %s %d (no +0x54 record) %s' % (d['id'], d['short'], d['how'], d['count'], pos))


def raw_cmd(label, frame, n=3):
    k = 0
    for line in open(R + 'captures-%s/ped-dumps.txt' % label, encoding='utf-8', errors='replace'):
        if ' op_frame=%d ' % frame in line:
            print(line.rstrip()[:6000])
            print()
            k += 1
            if k >= n:
                break


def spans_cmd(label, lo, hi):
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    import k2read
    fs, shapes = k2read.door(label, lo, hi)
    ds = parse(label)
    by = collections.defaultdict(list)
    for d in ds:
        if d['w54'] is not None:
            by[d['op_frame']].append(d)
    print('frames in span %d, shape frames %d, frames with ped dump lines %d' % (len(fs), len(shapes), sum(1 for f in fs if f in by)))
    for f in fs:
        L = sorted(by.get(f, []), key=lambda d: (d['sel'], d['off']))
        # overlaps of [off, next draw's off) are not knowable without vertex counts; report equal offsets and order
        same = collections.Counter((d['sel'], d['off']) for d in L)
        dup = sum(n - 1 for n in same.values() if n > 1)
        print('%5d %s draws=%3d distinct offsets=%3d repeated=%2d  offsets: %s' % (
            f, 'SHAPE' if f in shapes else '     ', len(L), len(same), dup,
            ' '.join('%d:%x' % (d['sel'], d['off']) for d in L[:40])))


if __name__ == '__main__':
    cmd, label = sys.argv[1], sys.argv[2]
    a = [int(x) for x in sys.argv[3:]]
    {'frames': lambda: frames_cmd(label, *a), 'draws': lambda: draws_cmd(label, *a), 'spans': lambda: spans_cmd(label, *a),
     'raw': lambda: raw_cmd(label, *a)}[cmd]()
