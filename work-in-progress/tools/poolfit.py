"""python poolfit.py <label>=<config> ...   (config 'base' = the baseline; worker-pool experiment)

Whole-run comparison over the A/B phase lines (20 s phases). Kept: phases with >= 3000 draws and >= 100 frames,
except the first such phase of each run (the streaming-in transition, reported apart as 'transition').
Fit: phase median ms = one intercept per phase index (phases 2..14: the replay's scenes line up by time) + b*kdraws + one dummy per non-base config (least squares, standard errors).
Baseline spread: the same fit with one dummy per baseline run (first baseline = reference): the run effects'
range and sd at like draws. Also per run: kept phases, median of phase medians, median draws, transition mean ms."""
import re, sys, numpy as np

rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
runs = []
for a in sys.argv[1:]:
    lab, cfg = a.rsplit('=', 1)
    P = [tuple(float(x) for x in m.groups()) for m in map(rx.search, open(f'E:/crash/victory-scarlett-5080-runs/bench-{lab}/stderr.log', encoding='utf-8', errors='replace')) if m]
    P = [p for p in P if p[6] >= 3000 and p[2] >= 100 and p[0] <= 14]
    trans, P = P[0], P[1:]
    runs.append((lab, cfg, P, trans))
    print(f'{lab:12} {cfg:8} {len(P):2} phases, median {np.median([p[4] for p in P]):5.1f} ms @ {np.median([p[6] for p in P]):5.0f} draws, '
          f'p90 {np.mean([p[5] for p in P]):5.1f}; transition {trans[3]:5.1f} ms mean @ {trans[6]:.0f}')


def fit(keyf, ref):
    keys = sorted({keyf(r) for r in runs} - {ref})
    ph = sorted({int(p[0]) for r in runs for p in r[2]})
    X, y = [], []
    for r in runs:
        for p in r[2]:
            # one intercept per phase index (the replay's scene), plus draws, plus the dummies
            X.append([float(int(p[0]) == q) for q in ph] + [p[6] / 1000] + [float(keyf(r) == k) for k in keys]); y.append(p[4])
    X, y = np.array(X), np.array(y)
    c, *_ = np.linalg.lstsq(X, y, rcond=None)
    res = y - X @ c
    s2 = res @ res / max(1, len(y) - X.shape[1])
    se = np.sqrt(np.diag(s2 * np.linalg.pinv(X.T @ X)))
    k0 = len(ph) - 1  # c[k0 + 1] = draws slope, c[k0 + 2:] = dummies
    return keys, np.concatenate([[0.0], c[k0:]]), np.concatenate([[0.0], se[k0:]]), np.sqrt(s2), len(y)


keys, c, se, sd, n = fit(lambda r: r[1], 'base')
print(f'fit: median = phase intercepts + {c[2]:.2f}*kdraws (se {se[2]:.2f}); phase sd {sd:.2f}, n {n}')
for i, k in enumerate(keys):
    print(f'  {k:8} {c[3 + i]:+6.2f} ms (se {se[3 + i]:.2f})')
base = [r for r in runs if r[1] == 'base']
if len(base) > 1:
    sub = runs
    runs = base
    keys, c, se, sd, n = fit(lambda r: r[0], base[0][0])
    eff = np.array([0.0] + list(c[3:]))
    print(f'baseline runs at like draws (vs {base[0][0]}): ' + ', '.join(f'{r[0]} {e:+.2f}' for r, e in zip(base, eff))
          + f'; range {eff.max() - eff.min():.2f}, sd {eff.std(ddof=1):.2f} ms')
    runs = sub
