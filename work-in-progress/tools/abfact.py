"""(Engineer T5) Factorial same-run A/B: VICTORY_AB=<s>,<A>,<B>,... puts every combination of the switches in turn.
Per gameplay phase (draws >= MIN): frame median, THIN ms a frame and per 1k list calls (1 s lines inside the phase,
first 3 s left out). Each metric is fitted as intercept + k*kdraws + one term per switch (+ phase order for drift),
by least squares; coefficients with standard errors.
usage: abfact.py <stderr.log> [min draws, default 2000] [first phase, default 3]"""
import re, sys, statistics
from datetime import datetime
import numpy as np

path = sys.argv[1]
min_draws = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
first_phase = int(sys.argv[3]) if len(sys.argv) > 3 else 3
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
ph_re = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
switches = None
phases, thin, newt = [], [], []
for line in open(path, encoding='utf-8', errors='replace'):
    m = ts_re.match(line)
    if not m:
        continue
    t = datetime.fromisoformat(m.group(1)).timestamp()
    if switches is None and 'VICTORY_AB' in line and 'A/B' in line and 'switches' in line:
        pass
    p = ph_re.search(line)
    if p:
        phases.append((t, int(p.group(1)), int(p.group(2)), float(p.group(6)), int(p.group(8)), p.group(3)))
        continue
    if 'list calls translated by threads of ours per frame' in line:
        q = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', line)
        if q:
            thin.append((t, float(q.group(2)), int(q.group(1))))
    elif 'bind native (VICTORY_BIND_NATIVE=1' in line:
        q = re.search(r'\(ON\): new ([\d.]+)', line)
        if q:
            newt.append((t, float(q.group(1))))
# the switch names: from the env of the run
env = open(path.replace('stderr.log', 'env.txt'), encoding='utf-8', errors='replace').read()
ab = re.search(r'VICTORY_AB=([^;\r\n]+)', env).group(1).split(',')[1:]
print('switches', ab)
rows, prev = [], None
for t, idx, bits, med, draws, on in phases:
    start = prev if prev is not None else t - 20
    prev = t
    th = [x for x in thin if start + 3 <= x[0] <= t]
    nt = [x[1] for x in newt if start + 3 <= x[0] <= t]
    if draws < min_draws or not th or idx < first_phase:
        continue
    ms = statistics.median(x[1] for x in th)
    calls = statistics.median(x[2] for x in th)
    rows.append([1.0, draws / 1000, *[(bits >> i) & 1 for i in range(len(ab))], idx, med, ms, ms / calls * 1000,
                 statistics.mean(nt) if nt else float('nan')])
R = np.array(rows)
k = 2 + len(ab) + 1
X = R[:, :k]
print(f'{len(R)} gameplay phases (draws >= {min_draws}); kdraws median {np.median(R[:, 1]):.2f}')
for col, name in ((k, 'frame median ms'), (k + 1, 'THIN ms/frame'), (k + 2, 'THIN ms per 1k calls'), (k + 3, 'new tables/frame')):
    y = R[:, col]
    ok = ~np.isnan(y)
    Xo, yo = X[ok], y[ok]
    if len(yo) <= k:
        continue
    c, res, *_ = np.linalg.lstsq(Xo, yo, rcond=None)
    r = yo - Xo @ c
    s2 = r @ r / (len(yo) - k)
    se = np.sqrt(np.diag(s2 * np.linalg.inv(Xo.T @ Xo)))
    terms = ' '.join(f'{n} {c[2 + i]:+.3f} (se {se[2 + i]:.3f})' for i, n in enumerate(ab))
    print(f'{name:22s}: {terms} | kdraws {c[1]:+.3f} phase {c[k - 1]:+.4f} resid sd {np.sqrt(s2):.3f} n {len(yo)}')
