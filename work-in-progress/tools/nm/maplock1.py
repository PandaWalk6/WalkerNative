"""maplock1.py (engineer NM1): the mapping lock's reader waits of one run by window of time after the first native present,
beside native frame figures and the per-thread meters that say WHO waited. Reads only (stderr.log, the present trace).
    python maplock1.py <label> [--win 400-500,600-700] [--step 50]
Per window:
  native fps, frames over 50 ms;
  'mapping lock readers' (VICTORY_MAP_LOCK_FINE): waits, ms summed over threads, longest, changes (= the title's mapping
     calls that announced a writer), per presented frame;
  texture readbacks' wait for the mapping lock (texback::land, a WHOLE-address reader): the submitting thread's ms a frame
     and other threads' (mean of the lines' per-frame values);
  texture refreshes' wait for title memory to hold still (texture.rs's ranged reader): ms a frame, all threads;
  the submitting thread's preparing line: asking, lists' steps, waiting for flights, the heaps' records (ms a frame);
  settles: title memory read (the submitting thread waiting for landings that read title memory), ms a frame.
"""
import datetime as dt
import os
import re
import statistics as st
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

L = sys.argv[1]
a = sys.argv[2:]
WIN = [(float(x.split('-')[0]), float(x.split('-')[1])) for x in (a[a.index('--win') + 1] if '--win' in a else '400-500,600-700').split(',')]
STEP = float(a[a.index('--step') + 1]) if '--step' in a else 0
r = stability.load(L, skip=0)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
pres = [(at, iv) for at, iv in zip(r['at'], r['iv'])]
if STEP:
    end = max(at for at, _ in pres)
    WIN = [(x, x + STEP) for x in [i * STEP for i in range(int(end // STEP) + 1)]]

FINE = re.compile(r'last 5 s: (\d+) waits ([\d.]+) ms \(longest ([\d.]+) ms\), (\d+) without waiting, (\d+) tries refused; changes (\d+)')
TB = re.compile(r'submitting thread ([\d.]+) ms in ([\d.]+) waits \(frames with a landing (\d+), the worst \[([^\]]*)\] ms\), other threads ([\d.]+) ms in ([\d.]+)')
TR = re.compile(r'texture refreshes per frame, all threads: ([\d.]+) ms, of them ([\d.]+) ms waiting for a texture another thread is refreshing, ([\d.]+) ms asking the write watch and the guards, ([\d.]+) ms waiting for title memory to hold still')
PREP = re.compile(r'preparing per frame, the submitting thread: ([\d.]+) ms asking the write watch .*?, ([\d.]+) in the lists. steps .*? ([\d.]+) waiting for flights, ([\d.]+) the heaps. records and what is swept; at the end ([\d.]+) waiting for the heaps')
SET = re.compile(r'settles, per frame, by what settled: .*?title memory read ([\d.]+)')

ev = {k: [] for k in ('fine', 'tb', 'tr', 'prep', 'set')}
with open(os.path.join(stability.RUNS, 'bench-' + L, 'stderr.log'), encoding='utf-8', errors='replace') as f:
    for line in f:
        k = None
        if 'mapping lock readers' in line:
            k, m = 'fine', FINE.search(line)
        elif "readbacks' wait for the mapping lock" in line:
            k, m = 'tb', TB.search(line)
        elif 'texture refreshes per frame, all threads' in line:
            k, m = 'tr', TR.search(line)
        elif 'preparing per frame, the submitting thread' in line:
            k, m = 'prep', PREP.search(line)
        elif 'settles, per frame, by what settled' in line:
            k, m = 'set', SET.search(line)
        if not k or not m:
            continue
        t = dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp() - start
        ev[k].append((t, m.groups()))


def mean(xs):
    return st.mean(xs) if xs else float('nan')


print(f'{L}: times after the first native present ({r["path"]})')
print(f'{"window s":>10} {"fps":>5} {">50%":>5} | {"lock waits/fr":>13} {"ms/fr":>6} {"longest":>7} {"changes/fr":>10} | '
      f'{"texback sub ms":>14} {"texback oth ms":>14} {"worst sub":>9} | {"texref hold":>11} | {"prep ask":>8} {"steps":>6} '
      f'{"flights":>7} {"heaps":>6} | {"settle read":>11}')
for w0, w1 in WIN:
    iv = [iv for at, iv in pres if w0 <= at < w1]
    if len(iv) < 10:
        continue
    fps = len(iv) / (sum(iv) / 1000)
    o50 = 100 * sum(v > 50 for v in iv) / len(iv)
    fi = [g for t, g in ev['fine'] if w0 < t <= w1 + 0.01]
    n = len(iv)
    lw = sum(int(g[0]) for g in fi) / n
    lms = sum(float(g[1]) for g in fi) / n
    llong = max((float(g[2]) for g in fi), default=0)
    ch = sum(int(g[5]) for g in fi) / n
    tb = [g for t, g in ev['tb'] if w0 < t <= w1]
    tbs, tbo = mean([float(g[0]) for g in tb]), mean([float(g[4]) for g in tb])
    worst = max((float(x) for g in tb for x in g[3].split(',') if x.strip()), default=0)
    tr = [g for t, g in ev['tr'] if w0 < t <= w1]
    trh = mean([float(g[3]) for g in tr])
    pr = [g for t, g in ev['prep'] if w0 < t <= w1]
    pa, ps, pf, ph = (mean([float(g[i]) for g in pr]) for i in (0, 1, 2, 3))
    se = [g for t, g in ev['set'] if w0 < t <= w1]
    sr = mean([float(g[0]) for g in se])
    print(f'{w0:4.0f}-{w1:<5.0f} {fps:5.1f} {o50:5.1f} | {lw:13.2f} {lms:6.2f} {llong:7.1f} {ch:10.1f} | {tbs:14.3f} {tbo:14.3f} '
          f'{worst:9.1f} | {trh:11.3f} | {pa:8.2f} {ps:6.2f} {pf:7.2f} {ph:6.2f} | {sr:11.3f}')
