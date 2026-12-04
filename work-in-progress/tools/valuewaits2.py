# valuewaits2.py (lead, 2026-12-03): for each run of value-wait idle of the submitting thread, what happened around its end.
import sys, collections
import numpy as np
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct
label = sys.argv[1]
skip = 60.0
ev, names, meta = ct.load(f'{ct.RUNS}/serial-traces/{label}.bin')
K = ct.K
ev = ev[ev['kind'] != K['TEST']]
T0 = int(ev['t0'][0])
ms = lambda t: (t.astype(np.float64) - T0) * 1000.0 / meta['freq']
t0 = ms(ev['t0']); t1 = np.where(ev['t1'] > 0, ms(ev['t1']), t0)
kind, tid, A, B = ev['kind'], ev['tid'], ev['a'], ev['b']
keep = t0 >= skip * 1000.0
jobs = np.nonzero(kind == K['JOB'])[0]
SUBMIT = collections.Counter(tid[jobs].tolist()).most_common(1)[0][0]
nframes = max(1, int(np.sum((kind == K['JOB']) & keep & ((A & 0xff) == 3))))
idle = np.nonzero((kind == K['IDLE']) & keep & (tid == SUBMIT) & ((A & 0xff) == 3))[0]
idle = idle[np.argsort(t0[idle])]
runs = []
for i in idle:
    if runs and t0[i] - runs[-1][1] < 0.05:
        runs[-1][1] = t1[i]; runs[-1][2] += t1[i] - t0[i]
    else:
        runs.append([t0[i], t1[i], t1[i] - t0[i]])
def ends(k, sel=None):
    idx = np.nonzero(kind == K[k])[0] if sel is None else sel
    return np.sort(t1[idx])
def starts(k):
    idx = np.nonzero(kind == K[k])[0]
    return np.sort(t0[idx])
chunk_e = ends('CHUNK'); push = ends('SUB_PUSH'); told = ends('TOLD'); land = ends('RELAY_LAND'); unfold = starts('UNFOLD'); close = ends('LIST_CLOSE'); tok = ends('TOKEN')
sub_jobs = jobs[tid[jobs] == SUBMIT]; sub_jobs = sub_jobs[np.argsort(t0[sub_jobs])]; job_s = t0[sub_jobs]
def before(ts, t, w): 
    j = np.searchsorted(ts, t + 0.02) - 1
    return j >= 0 and ts[j] >= t - w
def after(ts, t, w):
    j = np.searchsorted(ts, t - 0.02)
    return j < len(ts) and ts[j] <= t + w
cnt = collections.Counter(); tot = collections.Counter(); nextjob = collections.Counter()
for a, b, dur in runs:
    if dur < 1.0:
        key = '(runs under 1 ms)'
    else:
        parts = []
        if before(told, b, 1.2): parts.append('value told <=1.2 ms before')
        if before(land, b, 1.2): parts.append('relay landing <=1.2 ms before')
        if before(chunk_e, b, 0.3): parts.append('a translated piece ended <=0.3 ms before')
        if after(unfold, b, 0.3): parts.append('lists unfolded right after')
        if before(push, b, 0.3): parts.append('title push <=0.3 ms before')
        if before(tok, b, 1.2): parts.append('title token wait ended <=1.2 ms before')
        key = ' + '.join(parts) if parts else 'none of these'
        j = np.searchsorted(job_s, b - 0.02)
        if j < len(job_s) and job_s[j] <= b + 0.3:
            nextjob[ct.JOB_KIND.get(int(A[sub_jobs[j]]) & 0xff, '?')] += dur
        else:
            nextjob['(no job within 0.3 ms)'] += dur
    cnt[key] += 1; tot[key] += dur
print(f'{label}: {nframes} frames; value-wait idle {sum(tot.values()) / nframes:.2f} ms a frame in {len(runs) / nframes:.1f} runs a frame')
for k, v in tot.most_common(14):
    print(f'  {v / nframes:6.2f} ms  {cnt[k] / nframes:5.2f}/frame  {k}')
print('the job the submitting thread starts when a run of >= 1 ms ends (ms a frame of the idle before it):')
for k, v in nextjob.most_common():
    print(f'  {v / nframes:6.2f}  {k}')
