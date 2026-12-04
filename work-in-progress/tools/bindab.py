"""A/B phases of a VICTORY_BIND_SHARE run: frame median, draws, THIN ms a frame (1 s lines),
submit-thread "copies and fills" ms, and the bind native counters (5 s lines wholly in a phase)."""
import re, sys, statistics
from datetime import datetime

path = sys.argv[1]
switch = sys.argv[2] if len(sys.argv) > 2 else 'VICTORY_BIND_SHARE'
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
def ts(line):
    m = ts_re.match(line)
    return datetime.fromisoformat(m.group(1)).timestamp() if m else None

phases = []   # (end_ts, index, on, frames, median, draws)
thin = []     # (ts, ms a frame, calls)
fills = []    # (ts, copies and fills ms, lists' steps ms)
bind = []     # (ts, dict)
with open(path, 'r', encoding='utf-8', errors='replace') as f:
    for line in f:
        if 'victory_gpu::ab: A/B phase' in line:
            m = re.search(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws', line)
            if m:
                phases.append((ts(line), int(m.group(1)), switch in m.group(3), int(m.group(4)), float(m.group(6)), int(m.group(8))))
        elif 'list calls translated by threads of ours per frame' in line:
            m = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', line)
            if m:
                thin.append((ts(line), float(m.group(2)), int(m.group(1))))
        elif 'preparing per frame, the submitting thread' in line:
            m = re.search(r'([\d.]+) in the lists. steps .*?copies and fills ([\d.]+)', line)
            m2 = re.search(r'thread: ([\d.]+) ms asking', line)
            if m:
                fills.append((ts(line), float(m.group(2)), float(m.group(1))))
        elif 'bind native (VICTORY_BIND_NATIVE=1' in line:
            on = 'VICTORY_BIND_SHARE ON now' in line
            nums = {}
            for key, pat in [('stages', r'stages with table root CBVs ([\d.]+)'), ('set', r'ROOT CBVS set ([\d.]+)'),
                             ('fills', r'fills ([\d.]+), ordered'), ('zeros', r'zeros ([\d.]+)'),
                             ('new', r'\(ON\): new ([\d.]+)'), ('same', r'same title table ([\d.]+)'), ('moved', r'at another ([\d.]+)'),
                             ('old_new', r'\(OFF\): new ([\d.]+)'), ('old_found', r'found again ([\d.]+); slots'),
                             ('slots', r'slots made in new tables ([\d.]+)'), ('left', r'left out ([\d.]+)'),
                             ('shaders', r'table root CBVs (\d+) \(lowered')]:
                m = re.search(pat, line)
                nums[key] = float(m.group(1)) if m else float('nan')
            bind.append((ts(line), on, nums))

print(f"{len(phases)} phases, {len(thin)} THIN lines, {len(bind)} bind lines")
rows = []
prev = None
for p in phases:
    end, idx, on, frames, med, draws = p
    start = prev if prev is not None else end - 20
    prev = end
    t = [x[1] for x in thin if start + 3 <= x[0] <= end]
    fl = [x[1] for x in fills if start + 3 <= x[0] <= end]
    st = [x[2] for x in fills if start + 3 <= x[0] <= end]
    b = [x[2] for x in bind if start + 5 <= x[0] <= end]
    row = dict(idx=idx, on=on, frames=frames, med=med, draws=draws,
               thin=statistics.median(t) if t else float('nan'),
               fills=statistics.median(fl) if fl else float('nan'),
               steps=statistics.median(st) if st else float('nan'))
    for k in ['new', 'same', 'moved', 'old_new', 'old_found', 'slots', 'set', 'fills', 'left']:
        vals = [x[k] for x in b if x[k] == x[k]]
        row['b_' + k] = statistics.mean(vals) if vals else float('nan')
    rows.append(row)
    print(f"phase {idx:3d} {'ON ' if on else 'off'} {frames:4d} fr  median {med:6.1f} ms  draws {draws:5d}  THIN {row['thin']:6.1f} ms/fr  "
          f"submit steps {row['steps']:5.1f} fills {row['fills']:4.1f} | new {row['b_new']:6.0f} found {row['b_same']:5.0f}+{row['b_moved']:5.0f} "
          f"old new {row['b_old_new']:6.0f} found {row['b_old_found']:5.0f} slots {row['b_slots']:6.0f} rootCBV {row['b_set']:6.0f} rootfills {row['b_fills']:6.0f}")

# pairs: each ON phase against the mean of its OFF neighbours (gameplay: draws >= 2000)
print("\npairs (ON - mean of neighbouring OFF), draws >= 2000:")
d_med, d_thin = [], []
for i, r in enumerate(rows):
    if not r['on'] or r['draws'] < 2000:
        continue
    nb = [rows[j] for j in (i - 1, i + 1) if 0 <= j < len(rows) and not rows[j]['on'] and rows[j]['draws'] >= 2000]
    if not nb:
        continue
    om = statistics.mean(x['med'] for x in nb)
    ot = statistics.mean(x['thin'] for x in nb)
    od = statistics.mean(x['draws'] for x in nb)
    d_med.append(r['med'] - om); d_thin.append(r['thin'] - ot)
    print(f"  phase {r['idx']:3d}: frame {r['med']:.1f} vs {om:.1f} ({r['med']-om:+.1f})  THIN {r['thin']:.1f} vs {ot:.1f} ({r['thin']-ot:+.1f})  draws {r['draws']} vs {od:.0f}")
if d_med:
    print(f"  n {len(d_med)}: frame median of deltas {statistics.median(d_med):+.2f} ms (mean {statistics.mean(d_med):+.2f}, {sum(1 for x in d_med if x < 0)}/{len(d_med)} faster); "
          f"THIN median {statistics.median(d_thin):+.1f} thread-ms/frame (mean {statistics.mean(d_thin):+.1f})")
