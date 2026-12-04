"""abstab.py <label> [--skip-phases N]: frame-time stability of a same-run A/B, per arm (engineer CC).

Uses fault-sites\\tools\\stability.py's loader (the present trace every run writes) and the run's A/B phase lines
("A/B phase N bits B on [...]", logged at each phase's end) to give each present interval to its phase; phases before
N (default 3: menus and loading) and intervals within 1 s of a phase boundary are left out. Per arm (bit 0 / bit 1):
frames, median, mean, p95, p99, p99.9, longest, share over 35 / 42 / 50 / 100 ms, share within 2 ms of the median;
and per phase pair the p99 and the share over 35 and 50 ms, on minus the mean of its two off neighbours."""
import argparse
import datetime as dt
import os
import re
import sys

sys.path.insert(0, os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')))
import stability as st  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip-phases', type=int, default=3)
a = ap.parse_args()
r = st.load(a.label, skip=0)
start = None
# times: rebuild absolute times of each interval's end from r['at'] (seconds after the trace's start)
path = r['path']
t0 = int(os.path.basename(path).rsplit('-', 1)[1].split('.')[0]) / 1e9
ivs = [(t0 + at, v) for at, v in zip(r['at'], r['iv'])]
ansi = re.compile(r'\x1b\[[0-9;]*m')
rx = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits (\d+) on')
ends = []
with open(os.path.join(st.RUNS, 'bench-' + a.label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
    for line in fh:
        m = rx.match(ansi.sub('', line))
        if m:
            t = dt.datetime.fromisoformat(m.group(1)[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
            ends.append((t, int(m.group(2)), int(m.group(3))))
phases = []
prev = None
for t, n, b in ends:
    if prev is not None:
        phases.append((prev, t, n, b & 1))
    prev = t
by_phase = {}
for t, v in ivs:
    for lo, hi, n, b in phases:
        if lo + 1.0 <= t <= hi - 1.0:
            if n >= a.skip_phases:
                by_phase.setdefault(n, (b, []))[1].append(v)
            break


def stats(vals):
    s = sorted(vals)
    n = len(s)
    if n < 20:
        return None
    med = st.pct(s, 50)
    over = lambda x: 100.0 * sum(1 for v in s if v > x) / n
    return dict(n=n, median=med, mean=sum(s) / n, p95=st.pct(s, 95), p99=st.pct(s, 99), p999=st.pct(s, 99.9), max=s[-1],
                o35=over(35), o42=over(42), o50=over(50), o100=over(100), steady=100.0 * sum(1 for v in s if abs(v - med) <= 2) / n)


print(f'{a.label}: {len(by_phase)} phases from phase {a.skip_phases} on')
print(f'{"arm":6s} {"frames":>7s} {"median":>7s} {"mean":>7s} {"p95":>7s} {"p99":>7s} {"p99.9":>7s} {"max":>7s} {">35%":>6s} {">42%":>6s} {">50%":>6s} {">100%":>6s} {"steady%":>7s}')
for b in (0, 1):
    vals = [v for n, (bb, vs) in by_phase.items() if bb == b for v in vs]
    d = stats(vals)
    if d:
        print(f'{b:6d} {d["n"]:7d} {d["median"]:7.1f} {d["mean"]:7.1f} {d["p95"]:7.1f} {d["p99"]:7.1f} {d["p999"]:7.1f} {d["max"]:7.0f} '
              f'{d["o35"]:6.2f} {d["o42"]:6.2f} {d["o50"]:6.2f} {d["o100"]:6.3f} {d["steady"]:7.1f}')
# paired: each on phase against the mean of its two off neighbours
keys = sorted(by_phase)
dp99, d35, d50 = [], [], []
for i, n in enumerate(keys):
    b, vs = by_phase[n]
    if b != 1 or i == 0 or i == len(keys) - 1:
        continue
    l, rr = by_phase[keys[i - 1]], by_phase[keys[i + 1]]
    if l[0] != 0 or rr[0] != 0:
        continue
    s_on, s_l, s_r = stats(vs), stats(l[1]), stats(rr[1])
    if not (s_on and s_l and s_r):
        continue
    dp99.append(s_on['p99'] - (s_l['p99'] + s_r['p99']) / 2)
    d35.append(s_on['o35'] - (s_l['o35'] + s_r['o35']) / 2)
    d50.append(s_on['o50'] - (s_l['o50'] + s_r['o50']) / 2)


def msd(x):
    if len(x) < 2:
        return float('nan'), float('nan')
    m = sum(x) / len(x)
    sd = (sum((v - m) ** 2 for v in x) / (len(x) - 1)) ** 0.5
    return m, sd / len(x) ** 0.5


for name, x in (('p99 ms', dp99), ('share > 35 ms (points)', d35), ('share > 50 ms (points)', d50)):
    m, se = msd(x)
    print(f'paired on - off, {name}: {m:+.2f} (se {se:.2f}, n {len(x)})')
