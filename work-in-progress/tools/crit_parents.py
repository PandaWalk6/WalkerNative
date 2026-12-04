"""crit_parents.py <label> [--bits B] [--skip S]: for spans on the submitting thread, total ms a frame by (parent, span)
(the immediate enclosing span), to place nested work such as "work spread over threads" in its stage."""
import argparse, collections, os, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import crittrace as ct

ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('--bits', type=int); ap.add_argument('--skip', type=float, default=60)
ap.add_argument('--top', type=int, default=40)
a = ap.parse_args()
path = a.run if os.path.exists(a.run) else f'{ct.RUNS}/serial-traces/{a.run}.bin'
ev, names, meta = ct.load(path)
ev = ev[ev['kind'] != 0]
T0 = int(ev['t0'][0]); f = meta['freq']
t0 = (ev['t0'].astype(np.float64) - T0) * 1000 / f
t1 = np.where(ev['t1'] > 0, (ev['t1'].astype(np.float64) - T0) * 1000 / f, t0)
jobs = np.nonzero(ev['kind'] == 32)[0]
SUB = collections.Counter(ev['tid'][jobs].tolist()).most_common(1)[0][0]
bits = {int(ev['a'][i]): int(ev['b'][i]) for i in np.nonzero(ev['kind'] == 12)[0]}
pres = sorted([i for i in jobs if ev['tid'][i] == SUB and int(ev['a'][i]) & 0xff == 3], key=lambda i: t1[i])
# frames kept: by bits and skip
keep = []
for n in range(1, len(pres)):
    s, e = t1[pres[n - 1]], t1[pres[n]]
    fr = int(ev['b'][pres[n]])
    if e / 1000 < a.skip or e - s > 150:
        continue
    if a.bits is not None and bits.get(fr, bits.get(fr - 1, 0)) != a.bits:
        continue
    keep.append((s, e))
ks = np.array([k[0] for k in keep]); ke = np.array([k[1] for k in keep])
sp = [i for i in np.nonzero(ev['kind'] == 35)[0] if ev['tid'][i] == SUB]
sp.sort(key=lambda i: (t0[i], -t1[i]))
stack = []
tot = collections.defaultdict(float)
for i in sp:
    while stack and t1[stack[-1]] <= t0[i] + 1e-9:
        stack.pop()
    parent = names['S'].get(int(ev['a'][stack[-1]]), '?') if stack else '(job)'
    nm = names['S'].get(int(ev['a'][i]), '?')
    mid = (t0[i] + t1[i]) / 2
    k = np.searchsorted(ke, mid)
    if k < len(ks) and ks[k] < mid <= ke[k]:
        tot[(parent, nm)] += t1[i] - t0[i]
    stack.append(i)
n = len(keep)
print(f'{n} frames')
for (p, nm), v in sorted(tot.items(), key=lambda kv: -kv[1])[:a.top]:
    print(f'{v / n:7.2f} ms  {nm:55}  in  {p}')
