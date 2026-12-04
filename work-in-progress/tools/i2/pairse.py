"""(Engineer I) python pairse.py <label>=<0|1> ... : pairfit.py's fit (phase median ~ kdraws + switch + phase index,
phases >= 3000 draws, < 150 ms, >= 100 frames) with standard errors; per-run medians; per-pair differences of run
medians (pairs = consecutive off/on labels in the order given); share of phases at the title's 33.3 ms pacing."""
import re, sys, numpy as np
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
PACE = 34.0
rows, runs = [], []
for a in sys.argv[1:]:
    lab, v = a.rsplit('=', 1)
    P = [tuple(float(x) for x in m.groups()) for m in map(rx.search, open(f'E:/crash/victory-scarlett-5080-runs/bench-{lab}/stderr.log', encoding='utf-8', errors='replace')) if m]
    P = [p for p in P if p[6] >= 3000 and p[4] < 150 and p[2] >= 100]
    med = float(np.median([p[4] for p in P])); dr = float(np.median([p[6] for p in P]))
    pace = sum(1 for p in P if p[4] <= PACE)
    runs.append((lab, int(v), med, dr, len(P), pace, float(np.mean([p[4] for p in P]))))
    print(f'{lab} (={v}): {len(P)} phases, median of phase medians {med:.1f} ms (mean {runs[-1][6]:.1f}) at {dr:.0f} draws; at pacing (<= {PACE}) {pace}/{len(P)}')
    for i, p in enumerate(P):
        rows.append((1, p[6] / 1000, float(v), i, p[4], p[3], p[5]))
R = np.array(rows); X = R[:, :4]
for col, n in ((4, 'median'), (5, 'mean'), (6, 'p90')):
    y = R[:, col]
    c, *_ = np.linalg.lstsq(X, y, rcond=None); r = y - X @ c; s2 = r @ r / (len(y) - X.shape[1])
    se = np.sqrt(np.diag(s2 * np.linalg.pinv(X.T @ X)))
    print(f'{n:6} = {c[0]:.1f} + {c[1]:.2f}*kdraws {c[2]:+.2f} (se {se[2]:.2f})*switch {c[3]:+.3f}*phase   sd {np.sqrt(s2):.2f} n {len(y)}')
off = [r for r in runs if r[1] == 0]; on = [r for r in runs if r[1] == 1]
d = [b[2] - a[2] for a, b in zip(off, on)]
if d:
    d = np.array(d)
    print(f'per-pair run-median differences (on - off): {", ".join(f"{x:+.1f}" for x in d)}; mean {d.mean():+.2f}' + (f' se {d.std(ddof=1)/np.sqrt(len(d)):.2f}' if len(d) > 1 else ''))
for name, g in (('off', off), ('on', on)):
    if g:
        print(f'{name}: phases at pacing {sum(r[5] for r in g)}/{sum(r[4] for r in g)} ({100*sum(r[5] for r in g)/max(1,sum(r[4] for r in g)):.0f} %); run medians {", ".join(f"{r[2]:.1f}" for r in g)}')
