"""phase_lines.py <label> [--skip S] [--min-draws N]: (engineer T) meter-line values of a VICTORY_AB run split by A/B
phase (bit 0 off / 1 on of the first switch), from the 'A/B phase N bits B' lines (printed at each phase's end) and
the 1-s meter lines' timestamps: frame time per phase (the phase lines), the texture refresh thread time, the told
path's counts, the texture readbacks' lock wait; per-arm means and paired differences (each on phase against the mean
of its two off neighbours) with their standard error."""
import argparse
import re
import statistics as st
from datetime import datetime, timedelta

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip', type=float, default=90)
ap.add_argument('--min-draws', type=float, default=2500)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
ts = re.compile(r'^(\S+?)Z ')
phase_re = re.compile(r'A/B phase (\d+) bits (\d+) on \[.*?\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws a frame')
METERS = {
    'texture refresh thread-ms': re.compile(r'texture refreshes per frame, all threads: ([\d.]+) ms'),
    'texture asking ms': re.compile(r'texture refreshes per frame, all threads: [\d.]+ ms, of them [\d.]+ ms waiting for a texture another thread is refreshing, ([\d.]+) ms asking'),
    'told: looks': re.compile(r'textures told \(VICTORY_TEX_TOLD, engineer T\), mode \d, per frame: looks ([\d.]+)'),
    'told: hashed': re.compile(r'HASHED ([\d.]+) \('),
    'told: hashed MiB': re.compile(r'HASHED [\d.]+ \(([\d.]+) MiB'),
    'told: passed over': re.compile(r'`1`: passed over ([\d.]+)'),
    'told: read on a tell': re.compile(r'read on a tell ([\d.]+)'),
    'told: net': re.compile(r'safety net ([\d.]+) \('),
    'told: net FOUND': re.compile(r'FOUND (\d+)'),
    "told: tells' own ms": re.compile(r"the tells' own time ~([\d.]+) thread-ms"),
    'same-bytes looks MiB': re.compile(r"uploads' same-bytes looks [\d.]+ \(([\d.]+) MiB"),
}
# (VICTORY_REFCLASS=1) the textures class by stage: thread-ms (all threads) and on the submitting thread
for stage, key in (('in front of the steps', 'front'), ('between the steps', 'between'), ('the last refreshes', 'last'), ('elsewhere', 'else')):
    METERS[f'refclass {key}: textures thread-ms'] = re.compile(r'refresh classes \(VICTORY_REFCLASS=1\), ' + stage + r', per frame: .*?\[textures\] parts [\d.]+ \(took nothing [\d.]+\), ([\d.]+) thread-ms')
    METERS[f'refclass {key}: textures submit-ms'] = re.compile(r'refresh classes \(VICTORY_REFCLASS=1\), ' + stage + r', per frame: .*?\[textures\] parts [\d.]+ \(took nothing [\d.]+\), [\d.]+ thread-ms \(([\d.]+) on the submitting thread\)')
    METERS[f'refclass {key}: textures parts'] = re.compile(r'refresh classes \(VICTORY_REFCLASS=1\), ' + stage + r', per frame: .*?\[textures\] parts ([\d.]+)')
start = None
phases = []
vals = {k: [] for k in METERS}
with open(f'{RUNS}/bench-{a.label}/stderr.log', encoding='utf-8', errors='replace') as f:
    for line in f:
        line = ansi.sub('', line)
        m = ts.match(line)
        if not m:
            continue
        t = datetime.fromisoformat(m.group(1)[:26])
        start = start or t
        p = phase_re.search(line)
        if p:
            phases.append(dict(n=int(p.group(1)), bits=int(p.group(2)) & 1, frames=int(p.group(3)), mean=float(p.group(4)),
                               median=float(p.group(5)), p90=float(p.group(6)), draws=int(p.group(7)), end=t))
            continue
        told_line = 'textures told (VICTORY_TEX_TOLD' in line
        for k, r in METERS.items():
            if (k.startswith('told') or k.startswith('same-bytes')) and not told_line:
                continue
            mm = r.search(line)
            if mm:
                vals[k].append((t, float(mm.group(1))))
# phase start = previous phase's end
for i, p in enumerate(phases):
    p['start'] = phases[i - 1]['end'] if i else p['end'] - timedelta(seconds=20)
ok = [p for p in phases if (p['start'] - start).total_seconds() >= a.skip and p['draws'] >= a.min_draws]
print(f"{a.label}: {len(phases)} phases, {len(ok)} kept (after {a.skip:.0f} s, >= {a.min_draws:.0f} draws): "
      f"off {sum(1 for p in ok if not p['bits'])}, on {sum(1 for p in ok if p['bits'])}")
for p in ok:
    for k in METERS:
        xs = [v for (t, v) in vals[k] if p['start'] < t <= p['end']]
        p[k] = st.mean(xs) if xs else float('nan')


def paired(key):
    d = []
    idx = {p['n']: p for p in ok}
    for p in ok:
        if not p['bits']:
            continue
        nb = [idx.get(p['n'] - 1), idx.get(p['n'] + 1)]
        nb = [q for q in nb if q and not q['bits'] and q[key] == q[key]]
        if nb and p[key] == p[key]:
            d.append(p[key] - st.mean(q[key] for q in nb))
    if len(d) < 2:
        return None
    return st.mean(d), st.stdev(d) / len(d) ** 0.5, len(d)


rows = ['mean', 'median', 'p90', 'draws'] + list(METERS)
print(f"{'':32s} {'off':>9s} {'on':>9s} {'paired d':>9s} {'se':>6s}  n")
for k in rows:
    off = [p[k] for p in ok if not p['bits'] and p[k] == p[k]]
    on = [p[k] for p in ok if p['bits'] and p[k] == p[k]]
    if not off and not on:
        continue
    pr = paired(k)
    print(f"{k:32s} {st.mean(off) if off else float('nan'):9.3f} {st.mean(on) if on else float('nan'):9.3f} "
          + (f"{pr[0]:+9.3f} {pr[1]:6.3f} {pr[2]:2d}" if pr else ''))
