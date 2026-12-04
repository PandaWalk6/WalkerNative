"""tx_burst.py <label> [--skip S] [--drop 0,2,5] (engineer T): the frames of a VICTORY_AB run's critical-path trace
(the rows crit_ab.py writes to serial-traces/<label>.ab.json) by A/B phase, with the first N seconds of every phase
dropped (N from --drop): per phase the frame time (median, mean), translated calls, busy logical processors, the
title's and the submitting thread's time on the path; then each on phase against the mean of its off neighbours,
the frame corrected for the difference in calls with the slope fitted over all kept frames, with standard errors."""
import argparse
import json
import statistics as st

import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip', type=float, default=150)
ap.add_argument('--drop', default='0,2,5')
ap.add_argument('--min-calls', type=float, default=20000)
a = ap.parse_args()
rows = json.load(open(f'E:/crash/victory-scarlett-5080-runs/serial-traces/{a.label}.ab.json'))['rows']
rows.sort(key=lambda r: r['ts'])
t0 = rows[0]['ts']


def grp(r, prefix):
    return sum(v for k, v in r['causes'].items() if k.startswith(prefix) and not k.startswith('@'))


# phases: runs of equal bits
phases = []
for r in rows:
    if phases and phases[-1]['bits'] == r['bits'] and r['ts'] - phases[-1]['rows'][-1]['te'] < 2000:
        phases[-1]['rows'].append(r)
    else:
        phases.append(dict(bits=r['bits'], rows=[r]))
for drop in [float(x) for x in a.drop.split(',')]:
    ph = []
    for p in phases:
        start = p['rows'][0]['ts']
        if (start - t0) / 1000 < a.skip:
            continue
        rs = [r for r in p['rows'] if r['ts'] - start >= drop * 1000 and r['calls'] >= a.min_calls and r['dur'] <= 150]
        if len(rs) < 50:
            continue
        ph.append(dict(bits=p['bits'] & 1, n=len(rs), med=st.median(r['dur'] for r in rs), mean=st.mean(r['dur'] for r in rs),
                       calls=st.mean(r['calls'] for r in rs), busy=st.mean(r.get('busy_cpus', 0) for r in rs),
                       title=st.mean(grp(r, 'title:') for r in rs), submit=st.mean(grp(r, 'submit:') for r in rs),
                       idx=len(ph)))
    allr = [r for p in phases if (p['rows'][0]['ts'] - t0) / 1000 >= a.skip for r in p['rows']
            if r['calls'] >= a.min_calls and r['dur'] <= 150]
    x = np.array([r['calls'] / 1000 for r in allr]); y = np.array([r['dur'] for r in allr])
    slope = np.polyfit(x, y, 1)[0]
    out = {k: [] for k in ('med', 'mean', 'medc', 'busy', 'title', 'submit')}
    for i, p in enumerate(ph):
        if not p['bits']:
            continue
        nb = [q for q in (ph[i - 1] if i else None, ph[i + 1] if i + 1 < len(ph) else None) if q and not q['bits']]
        if not nb:
            continue
        m = lambda k: st.mean(q[k] for q in nb)
        out['med'].append(p['med'] - m('med'))
        out['mean'].append(p['mean'] - m('mean'))
        out['medc'].append(p['med'] - m('med') - slope * (p['calls'] - m('calls')) / 1000)
        out['busy'].append(p['busy'] - m('busy'))
        out['title'].append(p['title'] - m('title'))
        out['submit'].append(p['submit'] - m('submit'))
    print(f"{a.label}: first {drop:.0f} s of each phase dropped; {sum(1 for p in ph if not p['bits'])} off, "
          f"{sum(1 for p in ph if p['bits'])} on phases; frame ms per 1,000 calls {slope:.3f}")
    for k, d in out.items():
        if len(d) >= 2:
            print(f"   {k:7s} on - off {st.mean(d):+7.3f} (se {st.stdev(d) / len(d) ** 0.5:.3f}, n {len(d)}, lower {sum(1 for v in d if v < 0)})")
