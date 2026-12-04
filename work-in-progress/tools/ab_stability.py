"""ab_stability.py <label> [--made-max 5] [--drop 0] (engineer T): stability.py's figures per arm of a same-run A/B,
from the present trace, on the WARM phases only (CC's rule as cc/warmfit.py: the phases after the last one whose
frame-rate lines show more than --made-max pipelines being made). Per phase: frames, median, p99, share over 35 / 50 /
100 ms; per arm the pooled figures; and each on phase against the mean of its off neighbours (paired, with the
standard error). --drop leaves out the first N s of every phase (the burst at a phase's start)."""
import argparse
import datetime as dt
import os
import re
import statistics as st
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import stability  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--made-max', type=int, default=5)
ap.add_argument('--drop', type=float, default=0.0)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
rxp = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
rxm = re.compile(r'^(\S+)Z .*INFO victory_gpu::host: [\d.]+ fps, .*?\((\d+) being made\)')


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


P, made = [], []
for line in open(os.path.join(stability.RUNS, f'bench-{a.label}', 'stderr.log'), encoding='utf-8', errors='replace'):
    line = ansi.sub('', line)
    m = rxp.match(line)
    if m:
        P.append(dict(end=ts(m.group(1)), n=int(m.group(2)), bit=int(m.group(3)) & 1, draws=int(m.group(8))))
        continue
    m = rxm.match(line)
    if m:
        made.append((ts(m.group(1)), int(m.group(2))))
prev = None
for p in P:
    p['start'] = prev if prev is not None else p['end'] - 20
    p['made'] = max([mm for t, mm in made if p['start'] < t <= p['end']], default=-1)
    prev = p['end']
warm_from = 0
for i, p in enumerate(P):
    if p['made'] > a.made_max:
        warm_from = i + 1
W = [p for p in P[warm_from:] if p['draws'] >= 1000]
r = stability.load(a.label, skip=0)
first = os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]
t0 = int(first) / 1e9
pres = [(t0 + at, iv) for at, iv in zip(r['at'], r['iv'])]


def figs(iv):
    s = sorted(iv)
    n = len(s)
    if n < 20:
        return None
    return dict(n=n, median=stability.pct(s, 50), p99=stability.pct(s, 99), o35=100 * sum(v > 35 for v in s) / n,
                o50=100 * sum(v > 50 for v in s) / n, o100=sum(v > 100 for v in s))


for p in W:
    p['iv'] = [iv for t, iv in pres if p['start'] + a.drop < t <= p['end']]
    p['f'] = figs(p['iv'])
print(f"{a.label}: {len(P)} phases, warm from phase {W[0]['n'] if W else '-'} (CC's rule, more than {a.made_max} being made); "
      f"first {a.drop:.0f} s of each phase dropped")
print(f"  {'phase':>5s} {'arm':>3s} {'frames':>6s} {'median':>6s} {'p99':>6s} {'>35%':>6s} {'>50%':>6s} {'>100':>4s}")
for p in W:
    f = p['f']
    if f:
        print(f"  {p['n']:5d} {'on' if p['bit'] else 'off':>3s} {f['n']:6d} {f['median']:6.1f} {f['p99']:6.1f} {f['o35']:6.1f} {f['o50']:6.1f} {f['o100']:4d}")
for bit, name in ((0, 'off'), (1, 'on')):
    iv = [v for p in W if p['bit'] == bit for v in p['iv']]
    f = figs(iv)
    if f:
        print(f"  pooled {name:3s}: {f['n']} frames, median {f['median']:.1f}, p99 {f['p99']:.1f}, over 35 ms {f['o35']:.1f} %, "
              f"over 50 ms {f['o50']:.1f} %, over 100 ms {f['o100']} frames")
idx = {p['n']: p for p in W if p['f']}
for key in ('median', 'p99', 'o35', 'o50'):
    d = []
    for p in W:
        if not p['bit'] or not p['f']:
            continue
        nb = [q for q in (idx.get(p['n'] - 1), idx.get(p['n'] + 1)) if q and not q['bit']]
        if nb:
            d.append(p['f'][key] - st.mean(q['f'][key] for q in nb))
    if len(d) >= 2:
        print(f"  paired on - off {key:6s} {st.mean(d):+7.2f} (se {st.stdev(d) / len(d) ** 0.5:.2f}, n {len(d)}, lower {sum(v < 0 for v in d)})")
