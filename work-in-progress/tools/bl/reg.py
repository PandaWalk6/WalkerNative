import json, sys
import numpy as np
lab = sys.argv[1]
d = json.load(open(f'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/sl/attr-{lab}.json'))
X, y, seen = [], [], set()
for r in d['rows']:
    t = r.get('top')
    if not t or not t.get('counts') or t['rec'] in seen: continue
    if sum((t.get('spans') or {}).values()) > 0.2: continue
    if max(p[1] for p in t['pieces_t']) > 4: continue
    seen.add(t['rec'])
    c = t['counts']
    X.append([c[0]+c[1], c[2], c[3], c[4], c[5]+c[6]+c[7], 1.0]); y.append(t['cpu'])
X, y = np.array(X, float), np.array(y, float)
b, *_ = np.linalg.lstsq(X, y, rcond=None)
names = ['draw+dispatch', 'indirect', 'pipeline bind', 'table/root arg', 'copy+barrier+other', 'per list']
print(lab, 'lists', len(y), 'cpu ms mean', y.mean().round(2), ' R2', round(1 - ((y - X @ b) ** 2).sum() / ((y - y.mean()) ** 2).sum(), 3))
for n, v in zip(names, b): print(f'  {n:20s} {1000*v:8.2f} us each' if n != 'per list' else f'  {n:20s} {v:8.3f} ms')
m = X[(X[:,1] >= 700)].mean(0)
print('  big-list mean counts', m[:5].round(0), ' -> ms by kind', (m * b)[:6].round(2))
# without tables (collinear check)
X2 = X[:, [0,1,2,4,5]]
b2, *_ = np.linalg.lstsq(X2, y, rcond=None)
print('  no table term:', dict(zip(['draw+disp','indirect','pipeline','copy+barrier+other','per list'], (b2*1000).round(2))))
