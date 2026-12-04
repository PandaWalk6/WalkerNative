"""crit_fit2.py <label> [--skip S]: a two-switch VICTORY_AB run with the crit trace on: per A/B phase, the frame and the
critical path's parts; fitted as  metric ~ const + k*kcalls + bit0 + bit1 + phase index, with standard errors.
Also the like-for-like comparison: each phase against the phases of the same 4-cycle (bit0: 1-0 and 3-2, bit1: 2-0
and 3-1), calls-corrected with the fitted slope."""
import argparse, json, os, subprocess, sys, collections
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('--skip', type=float, default=60); ap.add_argument('--min-calls', type=float, default=20000)
ap.add_argument('--reuse', action='store_true')
a = ap.parse_args()
here = os.path.dirname(os.path.abspath(__file__))
out = f'E:/crash/victory-scarlett-5080-runs/serial-traces/{a.run}.rows.json'
if not (a.reuse and os.path.exists(out)):
    subprocess.run([sys.executable, os.path.join(here, 'crittrace.py'), a.run, '--skip', str(a.skip), '--min-calls', str(a.min_calls), '--json', out],
                   check=True, stdout=subprocess.DEVNULL)
rows = json.load(open(out))['rows']


def grp(c):
    for p in ('title:', 'translate:', 'submit:', 'card:', 'wake:'):
        if c.startswith(p):
            return p[:-1]
    return 'other'


phases = []
for r in rows:
    if phases and phases[-1]['bits'] == r['bits'] and r['ts'] - phases[-1]['te'] < 1000:
        phases[-1]['rows'].append(r); phases[-1]['te'] = r['te']
    else:
        phases.append(dict(bits=r['bits'], rows=[r], te=r['te']))
keep = []
for p in phases:
    rs = [r for r in p['rows'] if r['calls'] >= a.min_calls]
    if len(rs) < 100:
        continue
    s = collections.defaultdict(float)
    for r in rs:
        for c, v in r['causes'].items():
            if c.startswith('@'):
                s[c[1:]] += v
            elif not c.startswith('__'):
                s['group: ' + grp(c)] += v
                s[c] += v
    n = len(rs)
    m = {k: v / n for k, v in s.items()}
    m['frame mean'] = float(np.mean([r['dur'] for r in rs]))
    m['frame median'] = float(np.median([r['dur'] for r in rs]))
    m['kcalls'] = float(np.mean([r['calls'] for r in rs])) / 1000
    m['submit idle'] = float(np.mean([r['sub_idle'] for r in rs]))
    m['submit jobs cpu'] = float(np.mean([r['sub_jobs_cpu'] for r in rs]))
    m['busy cpus'] = float(np.nanmean([r['busy_cpus'] for r in rs]))
    keep.append(dict(bits=p['bits'], m=m, n=n))
print(f'{a.run}: {len(keep)} phases kept (>= 100 gameplay frames)')
X = np.array([[1, p['m']['kcalls'], p['bits'] & 1, (p['bits'] >> 1) & 1, i] for i, p in enumerate(keep)], float)
keys = ['frame median', 'frame mean', 'group: submit', 'group: card', 'group: translate', 'group: title', 'submit idle', 'submit jobs cpu', 'busy cpus']
stagekeys = sorted({k for p in keep for k in p['m'] if k.startswith('stage:')}, key=lambda k: -np.mean([p['m'].get(k, 0) for p in keep]))[:10]
extra = ['submit: work spread: another caller\'s job, run here', 'submit: work spread: waiting for the helpers', 'submit: work spread: a job of its own, run here',
         'submit: resetting a host list']
print(f'{"metric":58} {"mean":>7} {"bit0":>7} {"se":>5} {"bit1":>7} {"se":>5}  per kcall')
for k in keys + stagekeys + extra:
    y = np.array([p['m'].get(k, 0.0) for p in keep])
    if np.all(y == 0):
        continue
    c, *_ = np.linalg.lstsq(X, y, rcond=None)
    r = y - X @ c
    s2 = r @ r / max(1, len(y) - X.shape[1])
    se = np.sqrt(np.diag(s2 * np.linalg.pinv(X.T @ X)))
    print(f'{k[:58]:58} {y.mean():7.2f} {c[2]:+7.2f} {se[2]:5.2f} {c[3]:+7.2f} {se[3]:5.2f}  {c[1]:+.3f}')
# like-for-like within each 4-cycle
by = collections.defaultdict(list)
for i, p in enumerate(keep):
    by[i // 4].append(p)
d0, d1 = [], []
c_all, *_ = np.linalg.lstsq(X, np.array([p['m']['frame median'] for p in keep]), rcond=None)
slope = c_all[1]
for cyc in by.values():
    b = {p['bits']: p for p in cyc}
    adj = lambda x, y: (x['m']['frame median'] - y['m']['frame median']) - slope * (x['m']['kcalls'] - y['m']['kcalls'])
    if 1 in b and 0 in b: d0.append(adj(b[1], b[0]))
    if 3 in b and 2 in b: d0.append(adj(b[3], b[2]))
    if 2 in b and 0 in b: d1.append(adj(b[2], b[0]))
    if 3 in b and 1 in b: d1.append(adj(b[3], b[1]))
for nm, d in (('bit0', d0), ('bit1', d1)):
    if len(d) > 1:
        print(f'within-cycle {nm}: mean {np.mean(d):+.2f} ms, median {np.median(d):+.2f}, se {np.std(d, ddof=1) / np.sqrt(len(d)):.2f}, n {len(d)}, faster {sum(x < 0 for x in d)}/{len(d)}')
