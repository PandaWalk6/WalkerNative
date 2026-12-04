"""(Engineer NT1, 2026-12-04) abbits.py <label> [--skip-phase S] [--min-draws D] [--keep-captures]: ab150.py by the
COMBINATION of switches on in each VICTORY_AB phase (a run with two or more switches), from the native present times
(stability.load): phases, frames, median, mean, p95, p99, max, the share over 100 ms and the frames over 150 / 250 ms
per 1,000. Frames within 0.5 s of a capture are left out unless --keep-captures. Same phase rule as abstab.py / ab150.py
(first S seconds of each phase left out, default 3; phases under D draws a frame left out, default 2000). Reads only."""
import os, re, sys, datetime as dt
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

args = sys.argv[1:]
label = args[0]
skip = float(args[args.index('--skip-phase') + 1]) if '--skip-phase' in args else 3.0
min_draws = int(args[args.index('--min-draws') + 1]) if '--min-draws' in args else 2000
keep_caps = '--keep-captures' in args
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
stamp = lambda line: dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
phases, prev, caps = [], None, []
for line in open(os.path.join(stability.RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace'):
    if 'frame saved path=' in line:
        caps.append(stamp(line))
        continue
    if 'A/B phase' not in line:
        continue
    m = rx.search(line)
    if not m:
        continue
    t = stamp(line)
    if prev is not None:
        on = ' '.join(sorted(s.replace('VICTORY_', '') for s in m.group(3).replace(',', ' ').split())) or '(none)'
        phases.append((prev, t, on, int(m.group(8))))
    prev = t
r = stability.load(label)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
arms, count = {}, {}
for (b, e, on, draws) in phases:
    if draws < min_draws:
        continue
    count[on] = count.get(on, 0) + 1
    v = arms.setdefault(on, [])
    for at, iv in zip(r['at'], r['iv']):
        t = start + at
        if b + skip <= t - iv / 1000.0 and t <= e:
            if not keep_caps and any(abs(t - c) <= 0.5 for c in caps):
                continue
            v.append(iv)
print(f'{label}: native present times by the switches on in the phase; captures {"kept" if keep_caps else "left out"}')
for on in sorted(arms, key=lambda k: (k != '(none)', k)):
    v = sorted(arms[on])
    n = len(v)
    if n < 100:
        print(f'  [{on}]: too few frames')
        continue
    q = lambda p: v[min(n - 1, int(p * n))]
    over = {k: sum(1 for x in v if x > k) for k in (100, 150, 250)}
    print(f'  [{on}]: phases {count[on]}, frames {n}, median {q(0.5):.1f}, mean {sum(v) / n:.1f}, p95 {q(0.95):.1f}, '
          f'p99 {q(0.99):.1f}, max {v[-1]:.0f}; over 100 ms {over[100] * 100 / n:.2f} %, over 150 ms '
          f'{over[150] * 1000 / n:.2f}/1000, over 250 ms {over[250] * 1000 / n:.2f}/1000')
