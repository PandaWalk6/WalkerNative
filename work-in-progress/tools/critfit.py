"""python critfit.py <label> [--lo 2500] [--hi 1e9]: median frame ms of A/B phases vs kdraws + bit0 + bit1 + bit0*bit1 + phase index, with standard errors."""
import re, sys, argparse, numpy as np
ap = argparse.ArgumentParser(); ap.add_argument("label"); ap.add_argument("--lo", type=float, default=2500); ap.add_argument("--hi", type=float, default=1e9)
a = ap.parse_args()
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
P = [tuple(float(x) for x in m.groups()) for m in map(rx.search, open(f'E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log', errors='replace')) if m]
P = [p for p in P if a.lo <= p[6] <= a.hi and p[4] < 150 and p[2] >= 100]
for inter in (False, True):
    X = np.array([[1, p[6] / 1000, int(p[1]) & 1, (int(p[1]) >> 1) & 1] + ([int(p[1]) == 3] if inter else []) + [i] for i, p in enumerate(P)], float)
    y = np.array([p[4] for p in P])
    c, *_ = np.linalg.lstsq(X, y, rcond=None); r = y - X @ c; s2 = r @ r / max(1, len(y) - X.shape[1])
    se = np.sqrt(np.diag(s2 * np.linalg.pinv(X.T @ X)))
    names = ["const", "kdraw", "bit0", "bit1"] + (["bit0*bit1"] if inter else []) + ["phase"]
    print(("with" if inter else "no") + " interaction: " + "  ".join(f"{n} {v:+.2f} (se {e:.2f})" for n, v, e in zip(names, c, se)) + f"  sd {np.sqrt(s2):.2f} n {len(y)}")
# Paired: each phase with bit0 on against the mean of its two neighbours with bit0 off (single-switch runs),
# draw difference corrected with the fitted kdraw slope; pairs whose draws differ by more than 15 % listed apart.
Pall = [tuple(float(x) for x in m.groups()) for m in map(rx.search, open(f'E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log', errors='replace')) if m]
Pall = [p for p in Pall if p[4] < 150 and p[2] >= 100 and p[6] >= 1000]
slope = c[1]
d_all, d_like = [], []
for i in range(1, len(Pall) - 1):
    on, l, r = Pall[i], Pall[i - 1], Pall[i + 1]
    if int(on[1]) & 1 and not int(l[1]) & 1 and not int(r[1]) & 1 and (int(on[1]) >> 1) == (int(l[1]) >> 1) == (int(r[1]) >> 1):
        md = (l[6] + r[6]) / 2
        d = on[4] - (l[4] + r[4]) / 2 - slope * (on[6] - md) / 1000
        d_all.append(d)
        if abs(on[6] - md) / md < 0.15 and abs(l[6] - r[6]) / md < 0.3:
            d_like.append(d)
for name, d in (("paired (draw-corrected), all", d_all), ("paired, like-for-like draws", d_like)):
    if d:
        d = np.array(d); print(f"{name}: mean {d.mean():+.2f} ms, median {np.median(d):+.2f}, sd {d.std(ddof=1) if len(d) > 1 else 0:.2f}, n {len(d)}, faster {int((d < 0).sum())}/{len(d)}")
