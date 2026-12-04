"""(Engineer T5) Factorial same-run A/B (VICTORY_AB with several switches): per switch, the phase pairs that differ in
that switch only (phase i with the bit clear, phase i + 2^bit with it set), gameplay phases with draws within 15 % of
each other; mean ON - OFF and standard error of THIN ms per 1k list calls, THIN thread-ms a frame, frame median, and
the new tables / slots made of the 'bind native' line.
usage: abpairs.py <stderr.log> [first phase, default 3] [min draws, default 2000]"""
import re, sys, statistics
from datetime import datetime

path = sys.argv[1]
first = int(sys.argv[2]) if len(sys.argv) > 2 else 3
min_draws = int(sys.argv[3]) if len(sys.argv) > 3 else 2000
env = open(path.replace('stderr.log', 'env.txt'), encoding='utf-8', errors='replace').read()
names = re.search(r'VICTORY_AB=([^;\r\n]+)', env).group(1).split(',')[1:]
ts = lambda l: datetime.fromisoformat(l[:26]).timestamp()
ph, thin, nat = [], [], []
for l in open(path, encoding='utf-8', errors='replace'):
    m = re.search(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws', l)
    if m:
        ph.append((ts(l), int(m.group(1)), int(m.group(2)), float(m.group(5)), int(m.group(7))))
    elif 'list calls translated by threads of ours per frame' in l:
        q = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', l)
        if q:
            thin.append((ts(l), float(q.group(2)), int(q.group(1))))
    elif 'bind native (VICTORY_BIND_NATIVE=1' in l:
        q = re.search(r'\(ON\): new ([\d.]+).*slots made in new tables ([\d.]+)', l)
        if q:
            nat.append((ts(l), float(q.group(1)), float(q.group(2))))
rows, prev = {}, None
for t, i, b, med, dr in ph:
    s = prev if prev else t - 20
    prev = t
    th = [x for x in thin if s + 3 <= x[0] <= t]
    na = [x for x in nat if s + 2 <= x[0] <= t]
    if not th or dr < min_draws or i < first:
        continue
    ms = statistics.median(x[1] for x in th)
    c = statistics.median(x[2] for x in th)
    rows[i] = dict(bits=b, per1k=ms / c * 1000, thin=ms, frame=med, draws=dr,
                   new=statistics.mean(x[1] for x in na) if na else float('nan'),
                   slots=statistics.mean(x[2] for x in na) if na else float('nan'))
se = lambda v: statistics.stdev(v) / len(v) ** 0.5 if len(v) > 1 else float('nan')
for bit, n in enumerate(names):
    d = {k: [] for k in ['per1k', 'thin', 'frame', 'new', 'slots']}
    for i, r in rows.items():
        if r['bits'] >> bit & 1:
            continue
        j = i + (1 << bit)
        if j in rows and rows[j]['bits'] == r['bits'] | (1 << bit) and abs(rows[j]['draws'] - r['draws']) / r['draws'] < 0.15:
            for k in d:
                if rows[j][k] == rows[j][k] and r[k] == r[k]:
                    d[k].append(rows[j][k] - r[k])
    print(f"{n}: pairs {len(d['per1k'])}")
    for k, v in d.items():
        if v:
            print(f"  {k:6s} {statistics.mean(v):+9.3f} se {se(v):7.3f} (ON lower in {sum(x < 0 for x in v)} of {len(v)})")
