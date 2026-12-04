"""maplock2.py (engineer NM1): at similar draw counts, do the seconds with more mapping-lock reader waits also show the
submitting thread waiting longer for flights, and a slower native frame? Reads only.
    python maplock2.py <label>
Per 5-s report line ('N fps ... D draws/frame'): the native presents of the 5 s before it (fps, mean ms, over 50 ms),
the 'mapping lock readers' line nearest in time (ms summed over threads), the means over the same 5 s of the submitting
thread's 'waiting for flights' (preparing line), the settles' 'title memory read', and texback's other threads' lock
waits. Lines binned by draws a frame; in each bin the halves below / above the bin's median lock wait are compared.
"""
import datetime as dt
import os
import re
import statistics as st
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

L = sys.argv[1]
r = stability.load(L, skip=0)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
pres = list(zip(r['at'], r['iv']))
FPS = re.compile(r'victory_gpu::host: ([\d.]+) fps, [\d.]+ ms/frame .*?, (\d+) draws/frame')
FINE = re.compile(r'last 5 s: (\d+) waits ([\d.]+) ms')
PREP = re.compile(r'([\d.]+) waiting for flights, ')
SET = re.compile(r'settles, per frame, by what settled: .*?title memory read ([\d.]+)')
TB = re.compile(r'other threads ([\d.]+) ms in')
ev = {k: [] for k in ('fps', 'fine', 'prep', 'set', 'tb')}
with open(os.path.join(stability.RUNS, 'bench-' + L, 'stderr.log'), encoding='utf-8', errors='replace') as f:
    for line in f:
        for k, rx, key in (('fps', FPS, ' fps, '), ('fine', FINE, 'mapping lock readers'), ('prep', PREP, 'preparing per frame, the submitting'),
                           ('set', SET, 'settles, per frame'), ('tb', TB, "readbacks' wait for the mapping lock")):
            if key in line:
                m = rx.search(line)
                if m:
                    t = dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp() - start
                    ev[k].append((t, [float(x) for x in m.groups()]))
                break
rows = []
for t, (fps, draws) in ev['fps']:
    if t < 120:
        continue
    iv = [v for at, v in pres if t - 5 <= at < t]
    if len(iv) < 20:
        continue
    near = min(ev['fine'], key=lambda e: abs(e[0] - t))
    if abs(near[0] - t) > 3:
        continue
    lock_ms = near[1][1] / len(iv)

    def m(k, i=0):
        xs = [g[i] for tt, g in ev[k] if t - 5 < tt <= t]
        return st.mean(xs) if xs else float('nan')
    rows.append(dict(t=t, draws=draws, fps=len(iv) / (sum(iv) / 1000), mean=st.mean(iv), o50=100 * sum(v > 50 for v in iv) / len(iv),
                     lock=lock_ms, flights=m('prep'), settle=m('set'), tb=m('tb')))
print(f'{L}: {len(rows)} five-second lines after 120 s')
print(f'{"draws":>11} {"half":>5} {"n":>3} {"lock ms/fr":>10} {"texback oth":>11} {"flights":>8} {"settle rd":>9} {"native fps":>10} {"mean ms":>8} {">50 %":>6}')
for lo, hi in ((1500, 2000), (2000, 2500), (2500, 3000), (3000, 3500), (3500, 4500)):
    b = sorted([x for x in rows if lo <= x['draws'] < hi], key=lambda x: x['lock'])
    if len(b) < 4:
        continue
    h = len(b) // 2
    for name, part in (('low', b[:h]), ('high', b[h:])):
        def mm(k):
            return st.mean(x[k] for x in part)
        print(f'{lo:5d}-{hi:<5d} {name:>5} {len(part):3d} {mm("lock"):10.2f} {mm("tb"):11.2f} {mm("flights"):8.2f} {mm("settle"):9.2f} '
              f'{mm("fps"):10.1f} {mm("mean"):8.1f} {mm("o50"):6.1f}')
