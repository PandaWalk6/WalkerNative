"""pieces.py <label> [--skip S] [--min-calls N]   (engineer TP1, 2026-12-03)

Reads a VICTORY_CRIT_TRACE file that was recorded with VICTORY_CRIT_PIECES (serial-traces/<label>.bin): every piece a
translating thread translated (CHUNK: wall, thread cycles, calls, words) with what it held (PIECE: draws, dispatches,
indirect executions, pipelines set, tables and root arguments, copies, barriers, other). Gives, over gameplay frames
(>= --min-calls translated calls a frame, after --skip seconds):
  1. translation per frame: pieces, calls, wall and on-processor thread-ms, by class of call (counts);
  2. a least-squares split of the pieces' processor time over the classes (us a call), with and without an intercept;
  3. the longest list of each frame: its calls by class, pieces, threads, ms, and when it closed against its work.
Read-only; prints to stdout.
"""
import sys, collections, argparse
import numpy as np
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip', type=float, default=60.0)
ap.add_argument('--min-calls', type=float, default=20000)
args = ap.parse_args()

K = ct.K
PIECE = 24
path = f'{ct.RUNS}/serial-traces/{args.label}.bin'
_, names, meta = None, None, None
meta = {}
span_names = {}
with open(path + '.names.txt', encoding='utf-8', errors='replace') as f:
    for line in f:
        q = line.rstrip('\n').split('\t')
        if q[0] == 'F':
            meta['freq'], meta['rate'] = int(q[1]), float(q[2])
        elif q[0] == 'S' and len(q) > 3:
            span_names[int(q[1], 16)] = q[3]
# Only the kinds used here, read through a memory map in slices (the file can be several GB).
import os
n_all = (os.path.getsize(path) - 8) // ct.DT.itemsize
mm = np.memmap(path, dtype=ct.DT, mode='r', offset=8, shape=(n_all,))
want = np.array([K['CHUNK'], PIECE, K['JOB'], K['LIST_CLOSE'], K['LIST_BEGIN'], K['SPAN']], dtype=np.uint16)
parts = []
first_t0 = None
STEP = 1 << 22
for s in range(0, n_all, STEP):
    blk = np.array(mm[s:s + STEP])
    blk = blk[blk['kind'] != K['TEST']]
    if first_t0 is None and len(blk):
        first_t0 = int(blk['t0'][0])
    parts.append(blk[np.isin(blk['kind'], want)])
ev = np.concatenate(parts)
del parts, mm
ev = ev[np.argsort(ev['t0'], kind='stable')]
T0 = first_t0
freq, rate = meta['freq'], meta['rate']
t0 = (ev['t0'].astype(np.float64) - T0) * 1000.0 / freq
t1 = np.where(ev['t1'] > 0, (ev['t1'].astype(np.float64) - T0) * 1000.0 / freq, t0)
kind, tid, A, B, C = ev['kind'], ev['tid'], ev['a'], ev['b'], ev['c']
print(f'{args.label}: {len(ev)} events, {t1.max() / 1000:.0f} s; counter {freq} Hz, cycles rate {rate}')

# frames: the submitting thread's presents
jobs = np.nonzero(kind == K['JOB'])[0]
SUBMIT = collections.Counter(tid[jobs].tolist()).most_common(1)[0][0]
pres = jobs[(tid[jobs] == SUBMIT) & ((A[jobs] & 0xff) == 3)]
pt = np.sort(t1[pres])

# pieces and what they held
ch = np.nonzero(kind == K['CHUNK'])[0]
ch = ch[((B[ch] >> 62) & 1) == 0]          # translated by our threads (not at the title's call)
pc = np.nonzero(kind == PIECE)[0]
print(f'pieces {len(ch)}, piece notes {len(pc)}')
# pair: per thread, the PIECE events right after each CHUNK (same recording)
by_tid = collections.defaultdict(list)
for i in np.concatenate([ch, pc]):
    by_tid[int(tid[i])].append(i)
cls = np.zeros((len(ev), 8), dtype=np.int32)   # filled only at CHUNK rows
have = np.zeros(len(ev), dtype=bool)
for t, idx in by_tid.items():
    idx = np.array(idx)
    idx = idx[np.argsort(t0[idx], kind='stable')]
    last = -1
    for i in idx:
        if kind[i] == K['CHUNK']:
            last = i
            continue
        if last < 0:
            continue
        rec = int(A[i]) & ((1 << 63) - 1)
        if rec != int(A[last]):
            continue
        b = int(B[i])
        part = [(b >> s) & 0xffff for s in (0, 16, 32, 48)]
        if int(A[i]) >> 63:
            cls[last, 4:8] = part
        else:
            cls[last, 0:4] = part
        have[last] = True
ch = ch[have[ch]]
print(f'pieces with notes {len(ch)}')
CLASS = ['draws', 'dispatches', 'indirect', 'pipelines set', 'tables/root args', 'copies', 'barriers', 'other']
wall = t1[ch] - t0[ch]
cpu = C[ch].astype(np.float64) / rate / 1000.0
calls = (B[ch] & 0xffffffff).astype(np.float64)
X = cls[ch].astype(np.float64)
end = t1[ch]

# gameplay frames
fidx = np.searchsorted(pt, end)            # piece belongs to the frame ending at the next present
nf = len(pt)
f_calls = np.bincount(fidx, weights=calls, minlength=nf + 1)[:nf]
keepf = (f_calls >= args.min_calls) & (pt >= args.skip * 1000.0)
keepf[0] = False
nkeep = int(keepf.sum())
kp = keepf[np.minimum(fidx, nf - 1)] & (fidx < nf)
print(f'frames {nf}, gameplay frames kept {nkeep}; pieces in them {int(kp.sum())}')
fd = np.diff(pt)
print(f'frame (kept) mean {np.mean(fd[keepf[1:]]):.2f} ms, median {np.median(fd[keepf[1:]]):.2f}')

print('\n1. PER FRAME (kept frames): pieces {:.0f}, calls {:.0f}, wall {:.1f} thread-ms, on a processor {:.1f} ({:.0f} %)'.format(
    kp.sum() / nkeep, calls[kp].sum() / nkeep, wall[kp].sum() / nkeep, cpu[kp].sum() / nkeep, 100 * cpu[kp].sum() / wall[kp].sum()))
print('   calls a frame by class: ' + ', '.join(f'{CLASS[j]} {X[kp, j].sum() / nkeep:.0f}' for j in range(8)))
print(f'   per call: wall {1000 * wall[kp].sum() / calls[kp].sum():.2f} us, on a processor {1000 * cpu[kp].sum() / calls[kp].sum():.2f} us')

print('\n2. LEAST SQUARES of a piece\'s processor ms on its calls by class (kept frames):')
y = cpu[kp]
Xk = X[kp]
for icpt in (False, True):
    M = np.hstack([Xk, np.ones((len(y), 1))]) if icpt else Xk
    coef, res, rk, sv = np.linalg.lstsq(M, y, rcond=None)
    pred = M @ coef
    r2 = 1 - np.sum((y - pred) ** 2) / np.sum((y - y.mean()) ** 2)
    print(f'   {"with" if icpt else "without"} an intercept (R^2 {r2:.3f}):')
    for j in range(8):
        share = coef[j] * Xk[:, j].sum() / y.sum()
        print(f'      {CLASS[j]:18} {1000 * coef[j]:8.2f} us a call  -> {coef[j] * Xk[:, j].sum() / nkeep:7.1f} thread-ms a frame ({100 * share:5.1f} %)')
    if icpt:
        print(f'      {"per piece":18} {1000 * coef[8]:8.2f} us a piece -> {coef[8] * len(y) / nkeep:7.1f} thread-ms a frame')
# Draw-like calls only (draws + dispatches + indirect) with the rest fixed small: the tables/pipelines are state writes.
D = Xk[:, 0] + Xk[:, 1] + Xk[:, 2]
for j, nm in ((0, 'draws'), (1, 'dispatches'), (2, 'indirect')):
    pass
M = np.stack([Xk[:, 0], Xk[:, 1], Xk[:, 2], Xk[:, 5], Xk[:, 6], Xk[:, 7] + Xk[:, 3] + Xk[:, 4], np.ones(len(y))], axis=1)
coef, *_ = np.linalg.lstsq(M, y, rcond=None)
lab = ['draws', 'dispatches', 'indirect', 'copies', 'barriers', 'state calls (tables, roots, pipelines, other)', 'per piece']
print('   grouped (state calls pooled):')
for j in range(len(lab)):
    tot = coef[j] * (M[:, j].sum()) / nkeep
    print(f'      {lab[j]:45} {1000 * coef[j]:8.2f} us  -> {tot:7.1f} thread-ms a frame')

print('\n3. THE LONGEST LIST OF EACH KEPT FRAME (sum of its pieces\' wall that ended in the frame):')
rec = A[ch].astype(np.int64)
# per (frame, recording)
key = fidx.astype(np.int64) * (1 << 32) + (rec & 0xffffffff)
order = np.argsort(key, kind='stable')
k_s = key[order]
starts = np.r_[0, np.nonzero(np.diff(k_s))[0] + 1]
ends = np.r_[starts[1:], len(k_s)]
rows = []
for s, e in zip(starts, ends):
    ii = order[s:e]
    f = int(fidx[ii[0]])
    if f >= nf or not keepf[f]:
        continue
    rows.append((f, int(rec[ii[0]]), wall[ii].sum(), cpu[ii].sum(), calls[ii].sum(), X[ii].sum(axis=0), len(ii), len(set(tid[ch[ii]].tolist())), t0[ch[ii]].min(), t1[ch[ii]].max()))
best = {}
lists_per_frame = collections.Counter()
sum_per_frame = collections.defaultdict(float)
for r in rows:
    lists_per_frame[r[0]] += 1
    sum_per_frame[r[0]] += r[2]
    if r[0] not in best or r[2] > best[r[0]][2]:
        best[r[0]] = r
bl = list(best.values())
w = np.array([r[2] for r in bl]); c = np.array([r[3] for r in bl]); n = np.array([r[4] for r in bl])
cx = np.array([r[5] for r in bl])
print(f'   frames {len(bl)}; lists a frame {np.mean(list(lists_per_frame.values())):.0f}; longest list: wall {np.mean(w):.2f} ms (median {np.median(w):.2f}, p90 {np.percentile(w, 90):.2f}), '
      f'on a processor {np.mean(c):.2f}, mean list {np.mean([sum_per_frame[f] / lists_per_frame[f] for f in best]):.2f} ms')
print(f'   its calls {np.mean(n):.0f} (median {np.median(n):.0f}); by class: ' + ', '.join(f'{CLASS[j]} {np.mean(cx[:, j]):.0f}' for j in range(8)))
print(f'   pieces {np.mean([r[6] for r in bl]):.1f}, threads {np.mean([r[7] for r in bl]):.2f}; us a call on a processor {1000 * c.sum() / n.sum():.2f}; '
      f'span first piece start -> last piece end {np.mean([r[9] - r[8] for r in bl]):.2f} ms')
# when it closed (LIST_CLOSE of its recording) against its translation
lc = np.nonzero(kind == K['LIST_CLOSE'])[0]
close_at = dict(zip(A[lc].astype(np.int64).tolist(), t0[lc].tolist()))
lb = np.nonzero(kind == K['LIST_BEGIN'])[0]
begin_at = dict(zip(A[lb].astype(np.int64).tolist(), t0[lb].tolist()))
left, rec_ms = [], []
for r in bl:
    ca = close_at.get(r[1]); ba = begin_at.get(r[1])
    if ca is None:
        continue
    left.append(r[9] - ca)
    if ba is not None:
        rec_ms.append(ca - ba)
if left:
    print(f'   title recording begin -> close {np.median(rec_ms):.2f} ms median; close -> its last piece done {np.median(left):.2f} ms median (p90 {np.percentile(left, 90):.2f})')
# distribution of the longest list's size by class over time (per 60 s)
print('   by minute (frames, longest list wall ms, calls, indirect, dispatches, pipelines set):')
mins = collections.defaultdict(list)
for r in bl:
    mins[int(pt[r[0]] / 60000)].append(r)
for m in sorted(mins):
    rr = mins[m]
    print(f'      {m:3d}: {len(rr):5d} {np.mean([x[2] for x in rr]):6.2f} {np.mean([x[4] for x in rr]):7.0f} {np.mean([x[5][2] for x in rr]):6.0f} {np.mean([x[5][1] for x in rr]):5.0f} {np.mean([x[5][3] for x in rr]):5.0f}')
# the top lists by mean size: what share of the frame's translation the longest holds
share = [best[f][2] / sum_per_frame[f] for f in best]
print(f'   the longest list holds {100 * np.mean(share):.1f} % of its frame\'s translation wall')

print('\n4. SPANS OF OURS ON THE TRANSLATING THREADS (recorded when >= VICTORY_CRIT_PIECES us), by name; nested spans are each counted:')
import bisect
thin_t = set(tid[ch].tolist())
sp = np.nonzero(kind == K['SPAN'])[0]
sp = sp[np.isin(tid[sp], list(thin_t))]
by_thread = collections.defaultdict(list)
for j, i in enumerate(ch):
    by_thread[int(tid[i])].append(j)
starts = {t: np.array([t0[ch[j]] for j in js]) for t, js in by_thread.items()}
span_frame = collections.defaultdict(float)
span_best = collections.defaultdict(float)
span_best_n = collections.Counter()
best_key = {(r[0], r[1]) for r in bl}
seen_best = collections.defaultdict(set)
for i in sp:
    t = int(tid[i]); js = by_thread.get(t)
    if not js:
        continue
    k = bisect.bisect_right(starts[t], t0[i]) - 1
    if k < 0:
        continue
    j = js[k]
    if t0[i] > t1[ch[j]]:
        continue
    f = int(fidx[j])
    if f >= nf or not keepf[f]:
        continue
    nm = span_names.get(int(A[i]), '?')
    d = t1[i] - t0[i]
    span_frame[nm] += d
    if (f, int(rec[j])) in best_key:
        span_best[nm] += d
        seen_best[nm].add(f)
for nm, v in sorted(span_frame.items(), key=lambda kv: -kv[1])[:25]:
    print(f'   {v / nkeep:7.2f} ms a frame (in the longest list {span_best[nm] / nkeep:6.2f} ms a frame, in {100 * len(seen_best[nm]) / nkeep:5.1f} % of the frames\' longest lists)  {nm}')
