"""(Engineer TH) rowsplit.py <rows.json> [calls thresholds k...]: the critical path of crittrace.py --json rows split by
the frame's translated list calls (default bands: <40k, 40-55k, >=55k): frames, frame ms, share of the path by group,
translation's causes, THIN processor-ms a frame and per 1k calls, busy processors."""
import json, sys, collections
import numpy as np
rows = json.load(open(sys.argv[1]))['rows']
cuts = [float(x) * 1000 for x in sys.argv[2:]] or [40000, 55000]
edges = [0] + cuts + [1e12]


def grp(c):
    if "host's Present" in c or 'the frame meter' in c:
        return 'card/present'
    for p in ('title', 'translate', 'submit', 'card', 'wake'):
        if c.startswith(p + ':'):
            return p if p != 'card' else 'card/present'
    return 'other'


for lo, hi in zip(edges, edges[1:]):
    band = [r for r in rows if lo <= r['calls'] < hi]
    if not band:
        continue
    n = len(band)
    tot = collections.Counter()
    for r in band:
        for c, v in r['causes'].items():
            if not (c.startswith('__') or c.startswith('@')):
                tot[c] += v
    grand = sum(tot.values())
    g = collections.Counter()
    for c, v in tot.items():
        g[grp(c)] += v
    calls = np.mean([r['calls'] for r in band])
    thin_cpu = np.mean([r['thin_cpu'] for r in band])
    bc = [r['busy_cpus'] for r in band if r['busy_cpus'] == r['busy_cpus']]
    print(f'calls {lo / 1000:.0f}k-{hi / 1000:.0f}k: {n} frames, frame mean {np.mean([r["dur"] for r in band]):.1f} ms, '
          f'{calls / 1000:.1f}k calls; THIN {thin_cpu:.1f} processor-ms ({thin_cpu / calls * 1000:.2f} per 1k); busy {np.mean(bc):.1f}')
    print('   path: ' + ', '.join(f'{k} {100 * v / grand:.1f} % ({v / n:.2f} ms)' for k, v in g.most_common()))
    tr = [(c, v) for c, v in tot.items() if c.startswith('translate:')]
    print('   translation: ' + ', '.join(f'{c[len("translate: "):]} {v / n:.2f} ms' for c, v in sorted(tr, key=lambda x: -x[1])))
