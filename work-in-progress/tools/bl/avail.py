"""B1: while a big Q0 list is translated after its close, what are the six translating threads doing?
Answers: how often a thread is free (idle, or on a list the line needs after this one), and how many big lists
(>= 3,000 calls) translate at once. Reads the existing trace and lineattr's json; reads only."""
import collections, json, os, sys
import numpy as np
RUNS = 'E:/crash/victory-scarlett-5080-runs'
lab = sys.argv[1]
STEP = 0.25  # ms between samples
DT = np.dtype([('t0', '<u8'), ('t1', '<u8'), ('a', '<u8'), ('b', '<u8'), ('c', '<u8'), ('tid', '<u4'), ('kind', '<u2'), ('pad', '<u2')])
K = dict(LIST_CLOSE=2, SUB_PUSH=4, SUB_REC=5, CHUNK=20)
path = f'{RUNS}/serial-traces/{lab}.bin'
freq = 10_000_000
for line in open(path + '.names.txt', encoding='utf-8', errors='replace'):
    p = line.rstrip('\n').split('\t')
    if p[0] == 'F': freq = int(p[1])
n = (os.path.getsize(path) - 8) // DT.itemsize
ev = np.memmap(path, dtype=DT, mode='r', offset=8, shape=(n,))
kind = np.array(ev['kind'])
E = {k: np.array(ev[np.nonzero(kind == v)[0]]) for k, v in K.items()}
del kind
ms = lambda t: t.astype(np.float64) * 1000.0 / freq
ch = E['CHUNK']
allrec = ch['a'].astype(np.int64)
calls_of = collections.Counter()
for r_, c_ in zip(allrec.tolist(), (ch['b'] & 0xffffffff).astype(np.int64).tolist()):
    calls_of[r_] += c_
here = ((ch['b'] >> 62) & 1).astype(bool)
ch = ch[~here]
c0, c1, ctid, crec = ms(ch['t0']), ms(ch['t1']), ch['tid'].astype(np.int64), ch['a'].astype(np.int64)
tids = sorted(set(ctid.tolist()))
lc = {int(a): float(t) for a, t in zip(E['LIST_CLOSE']['a'], ms(E['LIST_CLOSE']['t0']))}
push = {int(a): float(t) for a, t in zip(E['SUB_PUSH']['a'], ms(E['SUB_PUSH']['t0']))}
recpush = {}
for s, r in zip(E['SUB_REC']['a'].tolist(), E['SUB_REC']['b'].tolist()):
    if s in push and (r not in recpush or push[s] < recpush[r]): recpush[r] = push[s]
by = {}
for t in tids:
    m = ctid == t; o = np.argsort(c0[m])
    rr = crec[m][o]
    by[t] = (c0[m][o], c1[m][o], rr, np.array([recpush.get(int(x), np.inf) for x in rr]), np.array([calls_of[int(x)] for x in rr]))
rows = json.load(open(f'{RUNS}/fault-sites/tools/sl/attr-{lab}.json'))['rows']
out = collections.defaultdict(list)
for r in rows:
    if r['flags']['made'] or r['flags']['dropped']: continue
    t = r.get('top')
    if not t or t['calls'] < 3000 or max(p[1] for p in t['pieces_t']) >= 20: continue
    rec = t['rec']
    cls = '<=35' if r['dur'] <= 35 else '35-50' if r['dur'] <= 50 else '50-100' if r['dur'] <= 100 else '>100'
    m = crec == rec
    if not m.any() or rec not in lc: continue
    a, b = max(lc[rec], c0[m].min()), c1[m].max()
    if b - a < 1.0: continue
    ts = np.arange(a, b, STEP)
    bp = recpush.get(rec, np.inf)
    idle = np.zeros(len(ts)); own = np.zeros(len(ts)); later = np.zeros(len(ts)); earlier = np.zeros(len(ts)); bigs = np.zeros(len(ts))
    for tt, (s0, s1, sr, sp, sc) in by.items():
        k = np.searchsorted(s0, ts, 'right') - 1
        kk = np.maximum(k, 0)
        busy = (k >= 0) & (s1[kk] > ts)
        mine = busy & (sr[kk] == rec)
        other = busy & ~mine
        idle += ~busy; own += mine
        later += other & (sp[kk] > bp); earlier += other & (sp[kk] <= bp)
        bigs += busy & (sc[kk] >= 3000)
    out[cls].append(dict(w=b - a, own=own.mean(), idle=idle.mean(), later=later.mean(), earlier=earlier.mean(),
                         any_idle=(idle >= 1).mean(), any_free=((idle + later) >= 1).mean(), bigs=bigs.mean(),
                         bigs5=(bigs >= 5).mean(), bigs_max=bigs.max()))
print(f'{lab}: {len(tids)} translating threads. Window = a big most-waited Q0 list\'s translation after its close '
      f'(close or first piece -> last piece), sampled every {STEP} ms. Thread-equivalents of the six, mean over windows.')
for cls in ('<=35', '35-50', '50-100', '>100'):
    v = out.get(cls, [])
    if not v: continue
    g = lambda k: np.mean([x[k] for x in v])
    print(f'  {cls:7s} {len(v):5d} lists, window median {np.median([x["w"] for x in v]):5.1f} ms: on it {g("own"):.2f}, idle {g("idle"):.2f}, '
          f'on lists the line needs after it {g("later"):.2f}, before it {g("earlier"):.2f}')
    print(f'          a thread idle {100 * g("any_idle"):.0f} % of the time, idle or on a later list {100 * g("any_free"):.0f} %; '
          f'big lists translating at once (incl. it) mean {g("bigs"):.2f}, median of maxima {np.median([x["bigs_max"] for x in v]):.0f}, '
          f'5 or more {100 * g("bigs5"):.0f} % of the time')
