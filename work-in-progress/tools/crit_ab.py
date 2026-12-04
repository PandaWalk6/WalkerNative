"""crit_ab.py <label> [--skip S] [--min-calls N]: crittrace.py for A/B bits 0 and 1 of one run, side by side:
frame time, the critical path by group and by submitting-thread stage, and paired phase differences (each phase
against the mean of its two neighbours) of frame time and of each stage."""
import argparse, json, os, subprocess, sys, collections
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('--skip', type=float, default=60); ap.add_argument('--min-calls', type=float, default=20000)
a = ap.parse_args()
here = os.path.dirname(os.path.abspath(__file__))
out = f'E:/crash/victory-scarlett-5080-runs/serial-traces/{a.run}.ab.json'
subprocess.run([sys.executable, os.path.join(here, 'crittrace.py'), a.run, '--skip', str(a.skip), '--min-calls', str(a.min_calls),
                '--json', out], check=True, stdout=subprocess.DEVNULL)
rows = json.load(open(out))['rows']
rows = [r for r in rows if r['calls'] >= a.min_calls]


def grp(c):
    for p in ('title:', 'translate:', 'submit:', 'card:', 'wake:'):
        if c.startswith(p):
            return p[:-1]
    return 'other'


# phases: runs of consecutive frames with the same bits
phases = []
for r in rows:
    if phases and phases[-1]['bits'] == r['bits'] and r['ts'] - phases[-1]['te'] < 500:
        phases[-1]['rows'].append(r); phases[-1]['te'] = r['te']
    else:
        phases.append(dict(bits=r['bits'], rows=[r], te=r['te']))
phases = [p for p in phases if len(p['rows']) >= 100]


def summ(rs):
    s = collections.defaultdict(float)
    for r in rs:
        for c, v in r['causes'].items():
            if c.startswith('@'):
                s[c[1:]] += v
            elif not c.startswith('__'):
                s['group: ' + grp(c)] += v
                s[c] += v
        s['frame'] += r['dur']
        s['calls'] += r['calls']
    n = len(rs)
    return {k: v / n for k, v in s.items()}


for p in phases:
    p['s'] = summ(p['rows'])
    p['median'] = float(np.median([r['dur'] for r in p['rows']]))
keys = sorted({k for p in phases for k in p['s']})
# paired: each on phase against the mean of its neighbours (both off)
diffs = collections.defaultdict(list)
for i in range(1, len(phases) - 1):
    on, l, r = phases[i], phases[i - 1], phases[i + 1]
    if on['bits'] & 1 and not l['bits'] & 1 and not r['bits'] & 1:
        for k in keys + ['median']:
            if k == 'median':
                diffs[k].append(on['median'] - (l['median'] + r['median']) / 2)
            else:
                diffs[k].append(on['s'].get(k, 0) - (l['s'].get(k, 0) + r['s'].get(k, 0)) / 2)
allb = {b: summ([r for p in phases if p['bits'] == b for r in p['rows']]) for b in (0, 1)}
print(f'{a.run}: {len(phases)} phases ({sum(1 for p in phases if p["bits"] & 1)} on), pairs {len(diffs["median"])}')
print(f'{"":58} {"off":>8} {"on":>8} {"paired d":>9} {"se":>6}')
order = ['frame', 'median', 'calls'] + [k for k in keys if k.startswith('group:')] + sorted([k for k in keys if k.startswith('stage:')], key=lambda k: -allb[0].get(k, 0)) + \
        sorted([k for k in keys if not k.startswith(('group:', 'stage:', 'frame', 'calls'))], key=lambda k: -allb[0].get(k, 0))[:25]
for k in order:
    d = diffs.get(k, [])
    off_v = allb[0].get(k, float('nan')) if k != 'median' else np.median([p['median'] for p in phases if not p['bits'] & 1])
    on_v = allb[1].get(k, float('nan')) if k != 'median' else np.median([p['median'] for p in phases if p['bits'] & 1])
    if k not in ('frame', 'median', 'calls') and max(abs(off_v), abs(on_v)) < 0.1:
        continue
    m = np.mean(d) if d else float('nan')
    se = np.std(d, ddof=1) / np.sqrt(len(d)) if len(d) > 1 else float('nan')
    print(f'{k[:58]:58} {off_v:8.2f} {on_v:8.2f} {m:+9.2f} {se:6.2f}')
