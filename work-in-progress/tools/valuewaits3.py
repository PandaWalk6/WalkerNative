# valuewaits3.py (lead, 2026-12-03): the list whose translation ends each long "value wait" idle of the submitting
# thread: was the title still recording it (title-bound), or was translation behind the title (translation-bound)?
# usage: python valuewaits3.py <label>      (trace in serial-traces\<label>.bin; the first 60 s are left out)
import sys, collections
import numpy as np
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct

label = sys.argv[1]
ev, names, meta = ct.load(f'{ct.RUNS}/serial-traces/{label}.bin')
K = ct.K
ev = ev[ev['kind'] != K['TEST']]
T0 = int(ev['t0'][0])
ms = lambda t: (t.astype(np.float64) - T0) * 1000.0 / meta['freq']
t0 = ms(ev['t0'])
t1 = np.where(ev['t1'] > 0, ms(ev['t1']), t0)
kind, tid, A, B = ev['kind'], ev['tid'], ev['a'], ev['b']
keep = t0 >= 60000.0
jobs = np.nonzero(kind == K['JOB'])[0]
SUBMIT = collections.Counter(tid[jobs].tolist()).most_common(1)[0][0]
nframes = max(1, int(np.sum((kind == K['JOB']) & keep & ((A & 0xff) == 3))))
idle = np.nonzero((kind == K['IDLE']) & keep & (tid == SUBMIT) & ((A & 0xff) == 3))[0]
idle = idle[np.argsort(t0[idle])]
runs = []
for i in idle:
    if runs and t0[i] - runs[-1][1] < 0.05:
        runs[-1][1] = t1[i]
        runs[-1][2] += t1[i] - t0[i]
    else:
        runs.append([t0[i], t1[i], t1[i] - t0[i]])
chunks = np.nonzero(kind == K['CHUNK'])[0]
closing = chunks[(B[chunks] >> 63) == 1]
closing = closing[np.argsort(t1[closing])]
closing_t = t1[closing]
rec_chunks = collections.defaultdict(list)
for i in chunks:
    rec_chunks[int(A[i])].append(i)
closes = collections.defaultdict(list)
for i in np.nonzero(kind == K['LIST_CLOSE'])[0]:
    closes[int(A[i])].append(t0[i])
begins = collections.defaultdict(list)
for i in np.nonzero(kind == K['LIST_BEGIN'])[0]:
    begins[int(A[i])].append(t0[i])
unfold = np.sort(t0[np.nonzero(kind == K['UNFOLD'])[0]])

S = collections.Counter()
n = 0
lags, spans, works, calls, recs, gaps = [], [], [], [], [], []
for a, b, dur in runs:
    if dur < 1.0:
        S['runs under 1 ms'] += dur
        continue
    j = np.searchsorted(unfold, b - 0.02)
    if not (j < len(unfold) and unfold[j] <= b + 0.3):
        S['no unfold after (not a translation release)'] += dur
        continue
    j = np.searchsorted(closing_t, b + 0.02) - 1
    if j < 0 or closing_t[j] < b - 0.5:
        S['unfold after, but no list-closing piece just before'] += dur
        continue
    c = closing[j]
    rec = int(A[c])
    tc = [t for t in closes.get(rec, []) if t <= b + 0.02]
    tb = [t for t in begins.get(rec, []) if t <= b + 0.02]
    first = (tb[-1] if tb else a - 200) - 0.05
    cs = [i for i in rec_chunks[rec] if t1[i] <= b + 0.02 and t0[i] >= first]
    if not tc or not cs:
        S['gating list without a close event'] += dur
        continue
    close_t = tc[-1]
    S['idle while the title was still recording the gating list'] += max(0.0, min(b, close_t) - a)
    S['idle after the title closed it (translation catching up)'] += max(0.0, b - max(a, close_t))
    n += 1
    lags.append(t1[c] - close_t)
    works.append(sum(t1[i] - t0[i] for i in cs))
    calls.append(sum(int(B[i]) & 0xffffffff for i in cs))
    spans.append(t1[c] - min(t0[i] for i in cs))
    recs.append(close_t - tb[-1] if tb else float('nan'))
    gaps.append(spans[-1] - works[-1])

print(f'{label}: {nframes} frames; long value-wait runs matched to a gating list: {n} ({n / nframes:.2f} a frame)')
for k, v in S.most_common():
    print(f'  {v / nframes:6.2f} ms a frame  {k}')
if n:
    q = lambda v, p: float(np.nanpercentile(np.array(v, dtype=float), p))
    print(f'the gating list (median / p90): calls {q(calls, 50):.0f} / {q(calls, 90):.0f}; the title recorded it in {q(recs, 50):.1f} / {q(recs, 90):.1f} ms; '
          f'translation work {q(works, 50):.1f} / {q(works, 90):.1f} ms over a span of {q(spans, 50):.1f} / {q(spans, 90):.1f} ms '
          f'(span - work {q(gaps, 50):.1f} / {q(gaps, 90):.1f}); translation finished {q(lags, 50):.2f} / {q(lags, 90):.2f} ms after the title closed it')
    print(f'per call: {np.sum(works) / max(1, np.sum(calls)) * 1000:.2f} us of translation; {np.nansum(recs) / max(1, np.sum(calls)) * 1000:.2f} us of the title recording span')
