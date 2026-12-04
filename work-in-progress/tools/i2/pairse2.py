"""(Engineer I2) python pairse2.py <label>=<0|1>[:drop=<a>-<b>] ... : engineer I's pairse.py fit (phase median ~ kdraws +
switch + phase number; phases >= 3000 draws, < 150 ms, >= 100 frames) with phases <a>..<b> (A/B phase numbers, as the
run's log numbers them) left out of that run; the phase regressor is the log's phase number, so runs stay aligned.
Pairs = consecutive off/on labels in the order given."""
import re, sys, numpy as np
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
PACE = 34.0
rows, runs = [], []
for a in sys.argv[1:]:
    spec, _, opt = a.partition(':')
    lab, v = spec.rsplit('=', 1)
    drop = set()
    if opt.startswith('drop='):
        lo, hi = (int(x) for x in opt[5:].split('-'))
        drop = set(range(lo, hi + 1))
    P = [tuple(float(x) for x in m.groups()) for m in map(rx.search, open(f'E:/crash/victory-scarlett-5080-runs/bench-{lab}/stderr.log', encoding='utf-8', errors='replace')) if m]
    P = [p for p in P if p[6] >= 3000 and p[4] < 150 and p[2] >= 100 and int(p[0]) not in drop]
    med = float(np.median([p[4] for p in P])); dr = float(np.median([p[6] for p in P]))
    pace = sum(1 for p in P if p[4] <= PACE)
    runs.append((lab, int(v), med, dr, len(P), pace))
    print(f'{lab} (={v}{", dropped phases " + opt[5:] if drop else ""}): {len(P)} phases, median of phase medians {med:.1f} ms at {dr:.0f} draws; at pacing {pace}/{len(P)}')
    for p in P:
        rows.append((1, p[6] / 1000, float(v), p[0], p[4], p[3], p[5]))
R = np.array(rows); X = R[:, :4]
for col, n in ((4, 'median'), (5, 'mean'), (6, 'p90')):
    y = R[:, col]
    c, *_ = np.linalg.lstsq(X, y, rcond=None); r = y - X @ c; s2 = r @ r / (len(y) - X.shape[1])
    se = np.sqrt(np.diag(s2 * np.linalg.pinv(X.T @ X)))
    print(f'{n:6} = {c[0]:.1f} + {c[1]:.2f}*kdraws {c[2]:+.2f} (se {se[2]:.2f})*switch {c[3]:+.3f}*phase   sd {np.sqrt(s2):.2f} n {len(y)}')
off = [r for r in runs if r[1] == 0]; on = [r for r in runs if r[1] == 1]
d = np.array([b[2] - a[2] for a, b in zip(off, on)])
if len(d):
    print(f'per-pair run-median differences (on - off): {", ".join(f"{x:+.1f}" for x in d)}; mean {d.mean():+.2f}' + (f' se {d.std(ddof=1)/np.sqrt(len(d)):.2f}' if len(d) > 1 else ''))
for name, g in (('off', off), ('on', on)):
    if g:
        print(f'{name}: phases at pacing {sum(r[5] for r in g)}/{sum(r[4] for r in g)} ({100*sum(r[5] for r in g)/max(1,sum(r[4] for r in g)):.0f} %); run medians {", ".join(f"{r[2]:.1f}" for r in g)}')
