"""phasefit.py (engineer NM1): a same-run A/B of two switches (VICTORY_AB=<s>,A,B) read by its one-second meters: per A/B
phase, the mean of each metric over the phase's one-second lines (its first 2 s left out), then a least-squares fit
    metric ~ const + bitA + bitB + k * (thousand draws a frame) + phase index
over the phases (>= --min-draws draws a frame), with standard errors; and the frame median / mean of each phase (from
its 'A/B phase' line) fitted the same way. Reads only.
    python phasefit.py <label> [--min-draws 2000] [--skip-phases 2]
"""
import os
import re
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import medline as ml  # noqa: E402

a = sys.argv[1:]
label = a[0]
min_draws = float(a[a.index('--min-draws') + 1]) if '--min-draws' in a else 2000
skip_phases = int(a[a.index('--skip-phases') + 1]) if '--skip-phases' in a else 2
with open(os.path.join(ml.RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
    lines = fh.readlines()
PH = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
phases = []
prev = None
for l in lines:
    if 'A/B phase' not in l:
        continue
    m = PH.search(l)
    t = ml.stamp(l)
    if not m or t is None:
        continue
    if prev is not None:
        phases.append(dict(b=prev, e=t, n=int(m.group(1)), bits=int(m.group(2)), frames=int(m.group(4)), mean=float(m.group(5)),
                           median=float(m.group(6)), p90=float(m.group(7)), draws=float(m.group(8))))
    prev = t

METRICS = {
    'submit jobs wall (crit meter)': (re.compile(r'submitting thread jobs ([\d.]+) ms wall'), 1),
    'submit on a processor': (re.compile(r'submitting thread jobs [\d.]+ ms wall, ([\d.]+) on a processor'), 1),
    'submit idle in the line': (re.compile(r'idle in the line ([\d.]+)'), 1),
    'prep: asking incl. gathering': (re.compile(r'the submitting thread: ([\d.]+) ms asking the write watch'), 1),
    "prep: lists' steps (front+steps+last)": (re.compile(r"([\d.]+) in the lists' steps \(refreshes"), 1),
    'prep: refresh flushes': (re.compile(r"in the lists' steps \(refreshes ([\d.]+) in"), 1),
    'prep: card copies': (re.compile(r"([\d.]+) for copies in the card's memory, [\d.]+ sending"), 1),
    'prep: waiting for flights': (re.compile(r'planning steps done on the card, ([\d.]+) waiting for flights'), 1),
    'flushed parts known clean': (re.compile(r'flushes of [\d.]+, ([\d.]+) of them known to copy nothing'), 1),
    'flushed parts': (re.compile(r'in [\d.]+ flushes of ([\d.]+),'), 1),
}
vals = {k: [[] for _ in phases] for k in METRICS}
for l in lines:
    t = ml.stamp(l)
    if t is None:
        continue
    for i, p in enumerate(phases):
        if p['b'] + 2 <= t <= p['e']:
            for k, (rx, _) in METRICS.items():
                m = rx.search(l)
                if m:
                    vals[k][i].append(float(m.group(1)))
            break
use = [i for i, p in enumerate(phases) if i >= skip_phases and p['draws'] >= min_draws]
print(f'{label}: {len(phases)} phases, {len(use)} used (>= {min_draws:.0f} draws, first {skip_phases} left out); bits used: '
      + ', '.join(f'{b}: {sum(1 for i in use if phases[i]["bits"] == b)}' for b in range(4)))


def fit(y, idx):
    X = np.array([[1.0, phases[i]['bits'] & 1, (phases[i]['bits'] >> 1) & 1, phases[i]['draws'] / 1000.0, i / 100.0] for i in idx])
    y = np.array(y)
    beta, res, rank, _ = np.linalg.lstsq(X, y, rcond=None)
    r = y - X @ beta
    dof = max(len(y) - X.shape[1], 1)
    s2 = float(r @ r) / dof
    cov = s2 * np.linalg.pinv(X.T @ X)
    se = np.sqrt(np.diag(cov))
    return beta, se


print(f'{"metric (per frame)":42}{"mean":>9}{"bit0 (se)":>18}{"bit1 (se)":>18}{"k/kdraw":>10}')
for k in ['median', 'mean', 'p90']:
    idx = use
    beta, se = fit([phases[i][k] for i in idx], idx)
    print(f'{"frame " + k + " (A/B line)":42}{np.mean([phases[i][k] for i in idx]):9.2f}{beta[1]:10.2f} ({se[1]:4.2f}){beta[2]:10.2f} ({se[2]:4.2f}){beta[3]:10.2f}')
for k in METRICS:
    idx = [i for i in use if vals[k][i]]
    if len(idx) < 8:
        continue
    y = [float(np.mean(vals[k][i])) for i in idx]
    beta, se = fit(y, idx)
    print(f'{k:42}{np.mean(y):9.2f}{beta[1]:10.2f} ({se[1]:4.2f}){beta[2]:10.2f} ({se[2]:4.2f}){beta[3]:10.2f}')
