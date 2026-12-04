"""(Engineer T5) Same-run A/B of any switch named in VICTORY_AB: per phase the frame median, draws, THIN ms a
frame and per 1k list calls (1 s lines), bind counters (bind native / bind t5 / upload pool lines inside the phase),
then pairs (each ON phase against the mean of its OFF neighbours, gameplay phases only) with mean, standard error
and count of ON-faster pairs.

usage: bindab5.py <stderr.log> <SWITCH> [min draws, default 2000] [first phase counted in pairs, default 0]"""
import re, sys, statistics
from datetime import datetime

path, switch = sys.argv[1], sys.argv[2]
min_draws = int(sys.argv[3]) if len(sys.argv) > 3 else 2000
first_phase = int(sys.argv[4]) if len(sys.argv) > 4 else 0
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')


def ts(line):
    m = ts_re.match(line)
    return datetime.fromisoformat(m.group(1)).timestamp() if m else None


def num(pat, line):
    m = re.search(pat, line)
    return float(m.group(1)) if m else float('nan')


phases, thin, bind = [], [], []
with open(path, 'r', encoding='utf-8', errors='replace') as f:
    for line in f:
        if 'victory_gpu::ab: A/B phase' in line:
            m = re.search(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws', line)
            if m:
                phases.append((ts(line), int(m.group(1)), switch in m.group(3).split(', ') or switch in m.group(3), int(m.group(4)), float(m.group(6)), int(m.group(8))))
        elif 'list calls translated by threads of ours per frame' in line:
            m = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', line)
            if m:
                thin.append((ts(line), float(m.group(2)), int(m.group(1))))
        elif 'bind native (VICTORY_BIND_NATIVE=1' in line:
            bind.append((ts(line), 'new', num(r'\(ON\): new ([\d.]+)', line)))
            bind.append((ts(line), 'found', num(r'same title table ([\d.]+)', line) + num(r'at another ([\d.]+)', line)))
            bind.append((ts(line), 'slots', num(r'slots made in new tables ([\d.]+)', line)))
        elif 'bind t5 (engineer T5)' in line:
            bind.append((ts(line), 'direct', num(r'title.s slots ([\d.]+)', line)))
            bind.append((ts(line), 'keyed', num(r'keyed by the slots read ([\d.]+)', line)))
        elif 'upload pool (VICTORY_UPLOAD_POOL' in line:
            bind.append((ts(line), 'up_ms', num(r'([\d.]+) ms in HostList::upload', line)))
            bind.append((ts(line), 'up_taken', num(r'taken from the pool ([\d.]+)', line)))
        elif 'round22 thin ' in line or 'round22 thin(' in line:
            pass

print(f"{len(phases)} phases, {len(thin)} THIN lines, {len(bind)} counter values; switch {switch}")
rows, prev = [], None
for end, idx, on, frames, med, draws in phases:
    start = prev if prev is not None else end - 20
    prev = end
    t = [x for x in thin if start + 3 <= x[0] <= end]
    row = dict(idx=idx, on=on, frames=frames, med=med, draws=draws,
               thin=statistics.median(x[1] for x in t) if t else float('nan'),
               calls=statistics.median(x[2] for x in t) if t else float('nan'))
    row['per1k'] = row['thin'] / row['calls'] * 1000 if t and row['calls'] else float('nan')
    for k in ['new', 'found', 'slots', 'direct', 'keyed', 'up_ms', 'up_taken']:
        v = [x[2] for x in bind if x[1] == k and start + 2 <= x[0] <= end and x[2] == x[2]]
        row[k] = statistics.mean(v) if v else float('nan')
    rows.append(row)
    print(f"phase {idx:3d} {'ON ' if on else 'off'} {frames:4d} fr median {med:6.1f} ms draws {draws:5d} THIN {row['thin']:6.1f} ms/fr "
          f"{row['per1k']:5.2f}/1k calls ({row['calls']:6.0f}) | new {row['new']:6.0f} found {row['found']:6.0f} slots {row['slots']:6.0f} "
          f"direct {row['direct']:6.0f} keyed {row['keyed']:6.0f} upload {row['up_ms']:5.2f} ms taken {row['up_taken']:5.1f}")


def summary(name, d):
    if len(d) < 2:
        return f"{name}: n={len(d)}"
    m, sd = statistics.mean(d), statistics.stdev(d)
    return f"{name}: mean {m:+.3f} se {sd / len(d) ** 0.5:.3f} (n {len(d)}, ON lower in {sum(1 for x in d if x < 0)})"


print(f"\npairs (ON - mean of neighbouring OFF), draws >= {min_draws}:")
diffs = {k: [] for k in ['med', 'thin', 'per1k', 'new', 'slots']}
for i, r in enumerate(rows):
    if not r['on'] or r['draws'] < min_draws or r['idx'] < first_phase:
        continue
    nb = [rows[j] for j in (i - 1, i + 1) if 0 <= j < len(rows) and not rows[j]['on'] and rows[j]['draws'] >= min_draws]
    if not nb:
        continue
    for k in diffs:
        o = [x[k] for x in nb if x[k] == x[k]]
        if r[k] == r[k] and o:
            diffs[k].append(r[k] - statistics.mean(o))
for k, d in diffs.items():
    print('  ' + summary(k, d) + (f"; median {statistics.median(d):+.3f}" if d else ''))
