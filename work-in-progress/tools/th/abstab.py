"""(Engineer TH2) abstab.py <label> <switch> [--skip-phase S] [--min-draws D]: stability.py's figures PER ARM of a
same-run A/B (VICTORY_AB=<seconds>,<switch>,...): each present interval goes to the phase it falls in (the phase
ends at its "A/B phase N bits B on [...]" line and began at the previous one), the first S seconds of every phase
(default 3) left out, phases with fewer than D draws a frame (default 2000) left out. The arm is ON when <switch>
is in the phase's "on [...]" list. Also prints each arm's phase count and the mean of the phase medians.
Reads only."""
import os, re, sys, datetime as dt
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

args = [a for a in sys.argv[1:]]
label, switch = args[0], args[1]
skip = float(args[args.index('--skip-phase') + 1]) if '--skip-phase' in args else 3.0
min_draws = int(args[args.index('--min-draws') + 1]) if '--min-draws' in args else 2000
R = stability.RUNS
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
phases = []
prev = None
for line in open(os.path.join(R, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace'):
    if 'A/B phase' not in line:
        continue
    m = rx.search(line)
    if not m:
        continue
    t = dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
    if prev is not None:
        on = switch in [s.strip() for s in m.group(3).split(',')]
        phases.append((prev, t, on, int(m.group(8)), float(m.group(6))))
    prev = t
r = stability.load(label)
# the present times: rebuild from the intervals (r['at'] is seconds after the trace start of each interval's end)
start_guess = None
for path in [r['path']]:
    start_guess = int(os.path.basename(path).rsplit('-', 1)[1].split('.')[0]) / 1e9
arms = {True: [], False: []}
meds = {True: [], False: []}
for (b, e, on, draws, med) in phases:
    if draws < min_draws:
        continue
    meds[on].append(med)
    for at, iv in zip(r['at'], r['iv']):
        t = start_guess + at
        if b + skip <= t - iv / 1000.0 and t <= e:
            arms[on].append((at, iv))
for on in (False, True):
    d = stability.describe({'iv': [v for _, v in arms[on]], 'at': [a for a, _ in arms[on]]})
    n = len(meds[on])
    mm = sum(meds[on]) / n if n else float('nan')
    if d is None:
        print(f'{switch} {"ON " if on else "off"}: too few frames')
        continue
    print(f'{switch} {"ON " if on else "off"}: phases {n}, mean of phase medians {mm:.2f} ms | frames {d["n"]}, median {d["median"]:.1f}, '
          f'mean {d["mean"]:.1f}, p95 {d["p95"]:.1f}, p99 {d["p99"]:.1f}, p99.9 {d["p999"]:.1f}, max {d["max"]:.0f}; '
          f'>35 {d["o35"]:.1f} %, >42 {d["o42"]:.1f} %, >50 {d["o50"]:.1f} %, >100 {d["o100"]:.2f} %; steady {d["steady"]:.1f} %; '
          f'hitches {len(d["hitches"])}')
