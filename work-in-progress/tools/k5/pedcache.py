"""(K5) pedcache.py <label>: one pass over captures-<label>/ped-dumps.txt into a compact pickle (K5's scratchpad):
per ped draw: id, op_frame, program, how/count, the 128-byte record (s1+0), the 64-byte world records (s1+40),
the buffers at s0+672 / s0+264 and the texture views (address or resource). Then peddump-style questions run fast."""
import sys, re, pickle, os
R = 'E:/crash/victory-scarlett-5080-runs/'
OUT = 'C:/Users/leeri/AppData/Local/Temp/claude/fb699e07c2c4e92a/ec9691c1-06b8-4fc4-8680-04ab365b1229/scratchpad/k5/'
HEAD = re.compile(r'^id=(\d+) frame=(\d+) presented=(\d+) op_frame=(-?\d+) list=(\S+) (indirect|mesh|draw) (\d+) at (\S+) pipe=(.*) submitted_at=(\d+)$')
NAME = re.compile(r'(M[A-Z]*_VS_[A-Za-z_]+?_[0-9a-f]{8})')
BUF = re.compile(r'buf (0x[0-9a-f]+)\+(0x[0-9a-f]+)')


def main(label):
    rows, seen = [], set()
    for line in open(R + 'captures-%s/ped-dumps.txt' % label, encoding='utf-8', errors='replace'):
        parts = line.rstrip('\n').split(' || ')
        first = parts[0].split(' | ')
        m = HEAD.match(first[0])
        if not m or int(m.group(1)) in seen:
            continue
        seen.add(int(m.group(1)))
        n = NAME.search(m.group(9))
        d = dict(id=int(m.group(1)), op=int(m.group(4)), prog=n.group(1) if n else m.group(9)[-50:], how=m.group(6),
                 count=int(m.group(7)), sub=int(m.group(10)), pres=int(m.group(3)), list=m.group(5))
        tex = []
        for v in first[1:]:
            tag, _, what = v.partition(' ')
            place = tag.split(':', 1)[-1]
            if place in ('s0+672', 's0+264'):
                b = BUF.match(what)
                d[place] = (int(b.group(1), 16), int(b.group(2), 16)) if b else None
            elif ' dim 3 ' in what or ' dim 4 ' in what or ' flags ' in what:
                tex.append((place, what.split(' at ')[-1] if ' at ' in what else what.split(' of ')[-1], what.split(' layout')[0].split(' dim ')[-1] if ' dim ' in what else what.split(' flags')[0]))
        d['tex'] = tex
        for r in parts[1:]:
            tag, _, rest = r.partition(' ')
            place = tag.split(':', 1)[-1]
            if place in ('s1+0', 's1+40', 's1+8', 's1+56'):
                words = rest.split(' = ', 1)[-1].split()
                d[place] = [int(w, 16) for w in words]
        rows.append(d)
    os.makedirs(OUT, exist_ok=True)
    pickle.dump(rows, open(OUT + 'ped-%s.pkl' % label, 'wb'))
    print(label, len(rows), 'draws ->', OUT + 'ped-%s.pkl' % label)


if __name__ == '__main__':
    main(sys.argv[1])
