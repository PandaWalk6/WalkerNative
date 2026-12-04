import json, sys
import numpy as np
lab = sys.argv[1]
d = json.load(open(f'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/sl/attr-{lab}.json'))
rows = [r for r in d['rows'] if not (r['flags']['made'] or r['flags']['dropped'])]
def tr(r, k): return r['tr_split'].get(k, 0.0)
def trans(r): return tr(r, 'translating, on a processor') + tr(r, 'translating, off a processor')
def big(r):
    t = r.get('top')
    return bool(t) and t['calls'] >= 3000 and max(p[1] for p in t['pieces_t']) < 20
def split(K, cost=0.3):
    return lambda r: max(0.0, trans(r) * (1 - 1 / K) - cost * (K - 1)) if big(r) else 0.0
def earlier(r):
    # (d) the big list's pieces never wait for a thread before the line needs it: it finishes earlier by its queued time, at most the line's translate wait
    if not big(r): return 0.0
    return min(r['idle'].get('translate', 0.0), r['top']['queued'])
opts = {
    'today (LINE_FIRST on)': lambda r: 0.0,
    'B: big lists split in 2': split(2),
    'B: big lists split in 3': split(3),
    'B: big lists split in 4': split(4),
    'C: every translation 5 % cheaper': lambda r: 0.05 * trans(r),
    'C: every translation 23 % cheaper': lambda r: 0.23 * trans(r),
    'd: big list never queued (age order)': earlier,
    'B2 + C5': lambda r: split(2)(r) + 0.05 * trans(r) * (0.5 if big(r) else 1),
    'B3 + C5 + d': lambda r: min(r['idle'].get('translate', 0.0), split(3)(r) + 0.05 * trans(r) * ((1/3) if big(r) else 1) + earlier(r)),
    'big lists translated in 0 ms': lambda r: trans(r) + tr(r, 'queued for a translating thread') if big(r) else 0.0,
    'all translation waits gone': lambda r: r['idle'].get('translate', 0.0),
}
n = len(rows)
print(f'{lab}: {n} warm frames without a pipeline made; frames whose most-waited list is a big Q0 list: {sum(big(r) for r in rows)}')
print(f'{"option":40} {"p99":>6} {"<=35":>6} {"35-50":>6} {"50-100":>7} {">100":>6}  per 1,000 warm frames; longest')
for name, f in opts.items():
    v = np.array([max(r['dur'] - f(r), min(r['dur'], 33.3)) for r in rows])
    c = [(v <= 35).sum(), ((v > 35) & (v <= 50)).sum(), ((v > 50) & (v <= 100)).sum(), (v > 100).sum()]
    print(f'{name:40} {np.percentile(v, 99):6.1f} ' + ' '.join(f'{1000 * x / n:6.1f}' for x in c) + f'  {v.max():6.0f}')
