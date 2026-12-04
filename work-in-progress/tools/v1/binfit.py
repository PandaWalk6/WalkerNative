"""Per 5 s bin: hitch time (frames > 100 ms, time over 33.4) split into with/without a pipeline in or just before,
regressed on upload MB by cause. Scratch analysis for card-memory.md."""
import bisect
import os
import sys

sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\v1')
sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools')
import cardmem  # noqa
import stability  # noqa
import datetime as dt
import json

label = sys.argv[1]
rec = cardmem.parse(label)
res = json.load(open(os.path.join(cardmem.RUNS, 'bench-' + label, 'result.json'), encoding='utf-8-sig'))
anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
r = stability.load(label, skip=0)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
ends = [start + a for a in r['at']]
iv = r['iv']
pipes = sorted([t for t, _ in rec['pipe']] + [t for t, _ in rec['xlate']])
rows = []
prev = None
for t, u in rec['up']:
    if prev is None:
        prev = t
        continue
    a, b = prev, t
    prev = t
    if b < anchor:
        continue
    i0, i1 = bisect.bisect_right(ends, a), bisect.bisect_right(ends, b)
    hp = hn = 0.0
    np_ = nn = 0
    base = 0.0
    for e, v in zip(ends[i0:i1], iv[i0:i1]):
        if v <= 100:
            base += max(0.0, v - 33.4)
            continue
        s0 = e - v / 1000
        k = bisect.bisect_right(pipes, e + 0.05) - bisect.bisect_left(pipes, s0 - 0.05)
        if k:
            hp += v - 33.4
            np_ += 1
        else:
            hn += v - 33.4
            nn += 1
    rows.append(dict(s=round(b - anchor), again=u[5], first=u[7], other=u[13], up=u[1], again_n=u[4],
                     hp=hp, hn=hn, np=np_, nn=nn, base=base, frames=i1 - i0))
ys = [x['hn'] for x in rows]
feats = ['again', 'first', 'other']
beta, r2 = cardmem.lstsq([[x[k] for k in feats] for x in rows], ys)
tot = lambda k: sum(x[k] for x in rows)
print(f'{label}: {len(rows)} warm bins; hitch time no pipeline {tot("hn")/1000:.1f} s ({tot("nn")} frames), with pipeline '
      f'{tot("hp")/1000:.1f} s ({tot("np")}), sub-100 ms excess {tot("base")/1000:.1f} s')
for k in feats + ['up', 'again_n']:
    print(f'  corr(no-pipeline hitch time, {k}) = {cardmem.corr([x[k] for x in rows], ys):+.2f}; corr(no-pipeline hitch count, {k}) = '
          f'{cardmem.corr([x[k] for x in rows], [x["nn"] for x in rows]):+.2f}; corr(sub-100 excess, {k}) = '
          f'{cardmem.corr([x[k] for x in rows], [x["base"] for x in rows]):+.2f}')
if beta:
    print('  fit no-pipeline hitch ms ~ ' + ' + '.join(f'{c:.2f}*{k}MB' for c, k in zip(beta[1:], feats)) + f' + {beta[0]:.0f}; R2 {r2:.2f}')
    for c, k in zip(beta[1:], feats):
        print(f'    put on {k}: {c * tot(k) / 1000:.1f} s = {100 * c * tot(k) / max(1, tot("hn")):.0f} % of no-pipeline hitch time')
beta2, r22 = cardmem.lstsq([[x['up']] for x in rows], ys)
print(f'  fit on all upload MB: {beta2[1]:.2f} ms per MB + {beta2[0]:.0f}; R2 {r22:.2f}; put on uploads {beta2[1]*tot("up")/1000:.1f} s '
      f'({100*beta2[1]*tot("up")/max(1,tot("hn")):.0f} %); made-again share of upload MB {100*tot("again")/max(1,tot("up")):.1f} % -> '
      f'{beta2[1]*tot("again")/1000:.1f} s')
# bins ranked by made-again MB: top quarter vs bottom quarter at similar first MB
rs = sorted(rows, key=lambda x: x['again'])
q = len(rs) // 4
for name, xs in (('lowest quarter made-again', rs[:q]), ('highest quarter made-again', rs[-q:])):
    n = len(xs)
    print(f'  {name}: made-again {sum(x["again"] for x in xs)/n:.0f} MB/bin, first {sum(x["first"] for x in xs)/n:.0f}, '
          f'other {sum(x["other"] for x in xs)/n:.0f}; no-pipeline hitch ms/bin {sum(x["hn"] for x in xs)/n:.0f}, '
          f'count/bin {sum(x["nn"] for x in xs)/n:.2f}, sub-100 excess ms/bin {sum(x["base"] for x in xs)/n:.0f}')
