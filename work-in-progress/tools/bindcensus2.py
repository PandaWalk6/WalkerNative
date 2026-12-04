"""Medians of the 'bind census 2' lines (1 s), windows with >= MIN new tables a frame."""
import re, sys, statistics
path, minimum = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 2000
n = r'([\d.]+)'
pat = re.compile(r'kept by what they hold ' + n + r' \(' + n + r' slots\); .*?describe ' + n + r' % \(slots ' + n + r' %\), keyed by the records without placed buffer views ' + n + r' % \(slots ' + n + r' %\), and by that key made before in the same list ' + n + r' % \(slots ' + n + r' %\); tables holding a placed buffer view ' + n + r' % \(slots ' + n + r' %\); slots by kind: placed buffer ' + n + r', other placed ' + n + r', buffer ' + n + r', texture ' + n + r', other ' + n + r', none ' + n)
names = ['new', 'slots', 'desc%', 'descS%', 'noplaced_other%', 'noplacedS_other%', 'noplaced_same%', 'noplacedS_same%', 'withplaced%', 'withplacedS%', 'k_placedbuf', 'k_otherplaced', 'k_buffer', 'k_texture', 'k_other', 'k_none']
rows = []
for line in open(path, encoding='utf-8', errors='replace'):
    if 'bind census 2 (' in line:
        m = pat.search(line)
        if m:
            v = [float(x) for x in m.groups()]
            if v[0] >= minimum:
                rows.append(v)
print(len(rows), 'windows')
for i, name in enumerate(names):
    col = [r[i] for r in rows]
    print(f"{name:18s} median {statistics.median(col):9.1f}  min {min(col):9.1f}  max {max(col):9.1f}")
