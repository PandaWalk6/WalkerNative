"""(Engineer NT1) ab150.py <label> <switch> [--skip-phase S] [--min-draws D] [--no-captures]: abstab.py's arms of a
same-run A/B, with the frames over 100 / 150 / 250 ms per arm (count and per 1,000 frames) beside the median, mean and
p99. Same phase rule as abstab.py (first S seconds of each phase left out, phases under D draws a frame left out).
--no-captures: frames within 0.5 s of a capture are left out (a capture makes a frame over 150 ms most times:
capcost.py on nt-map2-x-city, 15 of 22). Reads only."""
import os, re, sys, datetime as dt
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

args = sys.argv[1:]
label, switch = args[0], args[1]
skip = float(args[args.index('--skip-phase') + 1]) if '--skip-phase' in args else 3.0
min_draws = int(args[args.index('--min-draws') + 1]) if '--min-draws' in args else 2000
R = stability.RUNS
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
phases, prev = [], None
caps = []
for line in open(os.path.join(R, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace'):
    if '--no-captures' in args and 'frame saved path=' in line:
        caps.append(dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp())
        continue
    if 'A/B phase' not in line:
        continue
    m = rx.search(line)
    if not m:
        continue
    t = dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
    if prev is not None:
        on = switch in m.group(3).replace(',', ' ').split()
        phases.append((prev, t, on, int(m.group(8))))
    prev = t
r = stability.load(label)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
arms = {True: [], False: []}
count = {True: 0, False: 0}
for (b, e, on, draws) in phases:
    if draws < min_draws:
        continue
    count[on] += 1
    for at, iv in zip(r['at'], r['iv']):
        t = start + at
        if b + skip <= t - iv / 1000.0 and t <= e:
            if caps and any(abs(t - c) <= 0.5 for c in caps):
                continue
            arms[on].append(iv)
for on in (False, True):
    v = sorted(arms[on])
    n = len(v)
    if n < 100:
        print(f'{switch} {"ON " if on else "off"}: too few frames')
        continue
    q = lambda p: v[min(n - 1, int(p * n))]
    over = {k: sum(1 for x in v if x > k) for k in (100, 150, 250)}
    print(f'{switch} {"ON " if on else "off"}: phases {count[on]}, frames {n}, median {q(0.5):.1f}, mean {sum(v) / n:.1f}, p99 {q(0.99):.1f}, '
          f'max {v[-1]:.0f}; >100 ms {over[100]} ({over[100] * 1000 / n:.1f}/1000), >150 ms {over[150]} ({over[150] * 1000 / n:.2f}/1000), '
          f'>250 ms {over[250]} ({over[250] * 1000 / n:.2f}/1000)')
