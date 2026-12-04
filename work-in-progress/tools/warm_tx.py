"""warm_tx.py <label> [--made-max 5] [--min-calls 20000] (engineer T): a same-run A/B read on its WARM phases only, by
CC's rule (fault-sites/tools/cc/warmfit.py): keep the phases after the last one whose frame-rate lines show more than
--made-max pipelines being made. On those phases, from the critical-path trace's rows
(serial-traces/<label>.ab.json, as tx_burst.py):
  - the frame median, each on phase against the mean of its off neighbours (adjacent phase numbers), raw and
    corrected for the difference in translated calls with the slope fitted over the kept frames (first 0 and 2 s of
    every phase dropped);
  - the title's and the submitting thread's time on the path, and the stage "refreshes ahead of writes" on the path.
The draw-corrected figure on the same phases is warmfit.py's (run it alongside). The meters' textures class on the
same phases: phase_lines.py <label> --skip <the printed warm start>.
"""
import argparse
import json
import re
import statistics as st
from datetime import datetime

import numpy as np

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--made-max', type=int, default=5)
ap.add_argument('--min-calls', type=float, default=20000)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
rxp = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
rxm = re.compile(r'^(\S+)Z .*INFO victory_gpu::host: [\d.]+ fps, .*?\((\d+) being made\)')
rxt = re.compile(r'^(\S+)Z ')


def ts(s):
    return datetime.fromisoformat(s[:26]).timestamp()


P, made, first = [], [], None
for line in open(f'{RUNS}/bench-{a.label}/stderr.log', encoding='utf-8', errors='replace'):
    line = ansi.sub('', line)
    if first is None:
        m = rxt.match(line)
        if m:
            try:
                first = ts(m.group(1))
            except ValueError:
                pass
    m = rxp.match(line)
    if m:
        P.append(dict(end=ts(m.group(1)), n=int(m.group(2)), bit=int(m.group(3)) & 1, frames=int(m.group(4)),
                      median=float(m.group(6)), draws=int(m.group(8))))
        continue
    m = rxm.match(line)
    if m:
        made.append((ts(m.group(1)), int(m.group(2))))
prev = None
for p in P:
    lo = prev if prev is not None else p['end'] - 20
    p['made'] = max([mm for t, mm in made if lo < t <= p['end']], default=-1)
    p['start'] = lo
    prev = p['end']
warm_from = 0
for i, p in enumerate(P):
    if p['made'] > a.made_max:
        warm_from = i + 1
W = P[warm_from:]
if not W:
    raise SystemExit(f'{a.label}: no warm phases')
warm_start = W[0]['start'] - first
print(f"{a.label}: {len(P)} phases; last with more than {a.made_max} being made: "
      f"{P[warm_from - 1]['n'] if warm_from else '-'}; warm from phase {W[0]['n']} at {warm_start:.0f} s after the log's first line "
      f"(phase_lines.py --skip {warm_start - 1:.0f})")
print('  being made by phase: ' + ' '.join(f"{p['n']}{'*' if p['bit'] else ''}:{p['made']}" for p in P))

# The trace's phases (runs of equal bits), aligned to the log's phases by their ends.
rows = json.load(open(f'{RUNS}/serial-traces/{a.label}.ab.json'))['rows']
rows.sort(key=lambda r: r['ts'])
tp = []
for r in rows:
    if tp and tp[-1]['bits'] == r['bits'] and r['ts'] - tp[-1]['rows'][-1]['te'] < 2000:
        tp[-1]['rows'].append(r)
    else:
        tp.append(dict(bits=r['bits'] & 1, rows=[r]))
for q in tp:
    q['end'] = q['rows'][-1]['te'] / 1000
# offset = log time - trace time: the candidate (a pairwise end difference) that matches the most trace phases to a
# log phase of the same bit within 1.5 s
diffs = sorted({round(p['end'] - q['end'], 1) for p in P for q in tp[:-1] if p['bit'] == q['bits']})


def score(o):
    return sum(1 for q in tp if any(p['bit'] == q['bits'] and abs(p['end'] - (q['end'] + o)) < 1.5 for p in P))


off = max(diffs, key=score)
for p in P:
    m = [q for q in tp if abs(p['end'] - (q['end'] + off)) < 1.5 and q['bits'] == p['bit']]
    p['trace'] = m[0] if m else None
matched = sum(1 for p in P if p['trace'])
print(f"  trace: {len(tp)} phases, {matched} matched to the log's (offset {off:.2f} s); trace phases (end + offset - first "
      f"log line, bit, rows): " + ' '.join(f"{q['end'] + off - first:.0f}/{q['bits']}/{len(q['rows'])}" for q in tp))
print('  log phases (end - first log line, bit): ' + ' '.join(f"{p['end'] - first:.0f}/{p['bit']}" for p in P))
print(f"  warm start in the trace's own seconds (crit_refclass.py --skip): TRACE_SKIP {W[0]['start'] - off + 1:.0f}; "
      f"from the trace's first row (tx_burst.py --skip): BURST_SKIP {W[0]['start'] - off - rows[0]['ts'] / 1000 + 1:.0f}")


def grp(r, prefix):
    return sum(v for k, v in r['causes'].items() if k.startswith(prefix) and not k.startswith('@'))


def stage(r, name):
    return r['causes'].get(f'@stage: {name}', 0.0)


for drop in (0.0, 2.0, 5.0):
    kept = []
    for p in W:
        q = p['trace']
        if not q:
            continue
        t0 = q['rows'][0]['ts']
        rs = [r for r in q['rows'] if r['ts'] - t0 >= drop * 1000 and r['calls'] >= a.min_calls and r['dur'] <= 150]
        if len(rs) < 50:
            continue
        kept.append(dict(n=p['n'], bit=p['bit'], rs=rs, med=st.median(r['dur'] for r in rs), calls=st.mean(r['calls'] for r in rs),
                         title=st.mean(grp(r, 'title:') for r in rs), submit=st.mean(grp(r, 'submit:') for r in rs),
                         ahead=st.mean(stage(r, 'refreshes ahead of writes') for r in rs)))
    allr = [r for k in kept for r in k['rs']]
    x = np.array([r['calls'] / 1000 for r in allr])
    y = np.array([r['dur'] for r in allr])
    slope = np.polyfit(x, y, 1)[0] if len(allr) > 10 else 0.0
    idx = {k['n']: k for k in kept}
    out = {k: [] for k in ('frame median', 'frame, calls-corrected', 'title on the path', 'submitting thread on the path', 'stage: refreshes ahead of writes')}
    for k in kept:
        if not k['bit']:
            continue
        nb = [idx.get(k['n'] - 1), idx.get(k['n'] + 1)]
        nb = [q for q in nb if q and not q['bit']]
        if not nb:
            continue
        mean = lambda key: st.mean(q[key] for q in nb)
        out['frame median'].append(k['med'] - mean('med'))
        out['frame, calls-corrected'].append(k['med'] - mean('med') - slope * (k['calls'] - mean('calls')) / 1000)
        out['title on the path'].append(k['title'] - mean('title'))
        out['submitting thread on the path'].append(k['submit'] - mean('submit'))
        out['stage: refreshes ahead of writes'].append(k['ahead'] - mean('ahead'))
    print(f"  warm, first {drop:.0f} s of each phase dropped: kept {sum(1 for k in kept if not k['bit'])} off and "
          f"{sum(1 for k in kept if k['bit'])} on phases; {slope:.3f} ms per 1,000 calls")
    for name, d in out.items():
        if len(d) >= 2:
            print(f"    {name:34s} on - off {st.mean(d):+7.3f} (se {st.stdev(d) / len(d) ** 0.5:.3f}, n {len(d)}, lower {sum(1 for v in d if v < 0)})")
        else:
            print(f"    {name:34s} too few pairs ({len(d)})")
