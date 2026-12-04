"""warmfit.py <label> [--made-max 0]: a same-run A/B of a COLD folder (engineer CC). Lists each A/B phase with its arm,
frames, median, draws and the most pipelines "being made" in its frame-rate lines; keeps the phases from the first one
after which no phase has more than --made-max being made (the warm part), and gives critfit's paired estimate on them
only: each on phase against the mean of its two off neighbours, draw-corrected by the fitted ms-per-kdraw slope;
with the phases kept per arm."""
import argparse
import datetime as dt
import re

import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--made-max', type=int, default=0)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
rxp = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
rxm = re.compile(r'^(\S+)Z .*INFO victory_gpu::host: [\d.]+ fps, .*?\((\d+) being made\)')


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


P, made = [], []
for line in open(f'E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log', encoding='utf-8', errors='replace'):
    line = ansi.sub('', line)
    m = rxp.match(line)
    if m:
        P.append(dict(t=ts(m.group(1)), n=int(m.group(2)), bit=int(m.group(3)) & 1, frames=int(m.group(4)), median=float(m.group(6)),
                      draws=int(m.group(8))))
        continue
    m = rxm.match(line)
    if m:
        made.append((ts(m.group(1)), int(m.group(2))))
prev = None
for p in P:
    lo = prev if prev is not None else p['t'] - 20
    p['made'] = max([mm for t, mm in made if lo < t <= p['t']], default=-1)
    prev = p['t']
warm_from = 0
for i, p in enumerate(P):
    if p['made'] > a.made_max:
        warm_from = i + 1
print(f'{a.label}: {len(P)} phases; the last with more than {a.made_max} being made: phase {P[warm_from - 1]["n"] if warm_from else "-"}')
print(f'warm_from_phase={P[warm_from]["n"] if warm_from < len(P) else -1} warm_from_epoch={P[warm_from - 1]["t"] if warm_from else 0:.1f}')
for p in P:
    print(f'  phase {p["n"]:3d} bit {p["bit"]} {p["frames"]:4d} frames, median {p["median"]:6.1f} ms, {p["draws"]:5d} draws, most being made {p["made"]}{"" if P.index(p) >= warm_from else "  (left out)"}')
W = [p for p in P[warm_from:] if p['frames'] >= 100 and p['median'] < 150 and p['draws'] >= 1000]
print(f'kept: {len(W)} phases, {sum(1 for p in W if p["bit"] == 0)} off and {sum(1 for p in W if p["bit"] == 1)} on')
if len(W) < 4:
    raise SystemExit('too few warm phases')
X = np.array([[1, p['draws'] / 1000, p['bit'], i] for i, p in enumerate(W)], float)
y = np.array([p['median'] for p in W])
c, *_ = np.linalg.lstsq(X, y, rcond=None)
r = y - X @ c
s2 = r @ r / max(1, len(y) - X.shape[1])
se = np.sqrt(np.diag(s2 * np.linalg.pinv(X.T @ X)))
print('fit: ' + '  '.join(f'{n} {v:+.2f} (se {e:.2f})' for n, v, e in zip(['const', 'kdraw', 'bit0', 'phase'], c, se)) + f'  sd {np.sqrt(s2):.2f} n {len(y)}')
d = []
for i in range(1, len(W) - 1):
    on, l, rr = W[i], W[i - 1], W[i + 1]
    if on['bit'] == 1 and l['bit'] == 0 and rr['bit'] == 0 and l['n'] + 1 == on['n'] == rr['n'] - 1:
        md = (l['draws'] + rr['draws']) / 2
        d.append(on['median'] - (l['median'] + rr['median']) / 2 - c[1] * (on['draws'] - md) / 1000)
if d:
    d = np.array(d)
    print(f'paired (draw-corrected), warm: mean {d.mean():+.2f} ms (se {d.std(ddof=1) / len(d) ** 0.5 if len(d) > 1 else float("nan"):.2f}), median {np.median(d):+.2f}, n {len(d)}, faster {int((d < 0).sum())}/{len(d)}')
