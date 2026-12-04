# valuewaits.py (lead, 2026-12-03): what ends the submitting thread's value waits in a VICTORY_CRIT_TRACE file.
# usage: python valuewaits.py <label> [--skip S]
# Consecutive idle stretches at a value wait (bookkeeping of < 0.05 ms between them) are one "run". For each run:
# its length, and what happened in the 0.2 ms before it ended: a value told (relay / fence), a relay landing, a title
# push, a title token wait ending - or nothing recorded (then a CPU write of the title's is the likely cause).
import sys, collections
import numpy as np
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct

label = sys.argv[1]
skip = float(sys.argv[sys.argv.index('--skip') + 1]) if '--skip' in sys.argv else 60.0
ev, names, meta = ct.load(f'{ct.RUNS}/serial-traces/{label}.bin')
K = ct.K
ev = ev[ev['kind'] != K['TEST']]
T0 = int(ev['t0'][0])
ms = lambda t: (t.astype(np.float64) - T0) * 1000.0 / meta['freq']
t0 = ms(ev['t0'])
t1 = np.where(ev['t1'] > 0, ms(ev['t1']), t0)
kind, tid, A, B = ev['kind'], ev['tid'], ev['a'], ev['b']
keep = t0 >= skip * 1000.0

idle = np.nonzero((kind == K['IDLE']) & keep)[0]
reasons = collections.Counter()
for i in idle:
    reasons[ct.IDLE_REASON.get(int(A[i]) & 0xff, str(int(A[i]) & 0xff))] += t1[i] - t0[i]
presents = np.nonzero((kind == K['JOB']) & keep & ((A & 0xff) == 3))[0]
nframes = max(1, len(presents))
print(f'{label}: {nframes} presents after {skip:.0f} s; idle of the submitting thread, ms a frame, by what the head stood at:')
for r, v in reasons.most_common():
    print(f'   {r:24} {v / nframes:7.2f}')

vw = idle[(A[idle] & 0xff) == 3]
order = np.argsort(t0[vw])
vw = vw[order]
runs = []
for i in vw:
    if runs and t0[i] - runs[-1][1] < 0.05:
        runs[-1][1] = t1[i]
        runs[-1][2] += t1[i] - t0[i]
        runs[-1][3] += 1
    else:
        runs.append([t0[i], t1[i], t1[i] - t0[i], 1])
print(f'value-wait runs: {len(runs)} ({len(runs) / nframes:.1f} a frame), {sum(r[2] for r in runs) / nframes:.2f} ms a frame; '
      f'stretches {len(vw)} ({len(vw) / nframes:.1f} a frame)')

def times(k):
    idx = np.nonzero(kind == K[k])[0]
    return np.sort(t1[idx]), idx[np.argsort(t1[idx])]

told_t, told_i = times('TOLD')
land_t, _ = times('RELAY_LAND')
push_t, _ = times('SUB_PUSH')
tok_t, _ = times('TOKEN')
sent_t, _ = times('SENT')

def near(ts, t, back=0.2, fwd=0.02):
    j = np.searchsorted(ts, t + fwd) - 1
    return j >= 0 and ts[j] >= t - back

cause = collections.Counter()
cause_ms = collections.Counter()
told_addr = collections.Counter()
buckets = collections.Counter()
for a, b, dur, n in runs:
    if near(told_t, b):
        c = 'a value told just before (card / relay / fence)'
        j = np.searchsorted(told_t, b + 0.02) - 1
        told_addr[int(A[told_i[j]])] += dur
    elif near(land_t, b):
        c = 'a relay landing just before'
    elif near(push_t, b):
        c = 'a title submission pushed just before'
    elif near(tok_t, b):
        c = 'a title token wait ended just before'
    else:
        c = 'nothing recorded (title CPU write, or the 1 ms poll)'
    cause[c] += 1
    cause_ms[c] += dur
    buckets['< 0.2 ms' if dur < 0.2 else '0.2-1 ms' if dur < 1 else '1-4 ms' if dur < 4 else '4-10 ms' if dur < 10 else '>= 10 ms'] += dur
print('what ended each run (ms a frame, runs a frame):')
for c, v in cause_ms.most_common():
    print(f'   {v / nframes:7.2f} ms  {cause[c] / nframes:5.1f}  {c}')
print('run length (share of the value-wait time):')
tot = sum(buckets.values()) or 1
for k in ['< 0.2 ms', '0.2-1 ms', '1-4 ms', '4-10 ms', '>= 10 ms']:
    print(f'   {k:10} {buckets[k] / tot * 100:5.1f} %')
print('addresses told at the end of runs (ms a frame held):')
for at, v in told_addr.most_common(6):
    print(f'   {at:#x}  {v / nframes:6.2f}')
# Was the card busy during the waits? Time between a SENT and the next RELAY_LAND overlapping each run is not known
# here; give instead how long before each run's end the last send was.
gaps = []
for a, b, dur, n in runs:
    j = np.searchsorted(sent_t, b) - 1
    if j >= 0 and dur >= 1:
        gaps.append((b - sent_t[j], dur))
if gaps:
    g = np.array(gaps)
    print(f'runs of >= 1 ms: {len(g)} ({len(g) / nframes:.2f} a frame); median time from the last send to the run\'s end {np.median(g[:, 0]):.2f} ms; '
          f'share of them whose last send was BEFORE the run began: {np.mean(g[:, 0] > g[:, 1]) * 100:.0f} %')
