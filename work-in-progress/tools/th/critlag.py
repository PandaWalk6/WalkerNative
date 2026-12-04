"""(Engineer TH) critlag.py <label|crit.bin> [--skip S] [--bits B]: how far translation runs behind the title, from a
VICTORY_CRIT_TRACE file: per recording, the title's close of the list -> the end of its last translated piece
(median / p90 / p99 / max), and the pieces' queueing (handed -> begun on a translating thread). Lists closed in the
first S seconds are left out. With --bits, only recordings closed in A/B phases with those bits (title frame's bits).
"""
import argparse, collections, os, sys
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import crittrace as ct

ap = argparse.ArgumentParser()
ap.add_argument('run'); ap.add_argument('--skip', type=float, default=60); ap.add_argument('--bits', type=int, default=None)
a = ap.parse_args()
path = a.run if os.path.exists(a.run) else f'{ct.RUNS}/serial-traces/{a.run}.bin'
ev, names, meta = ct.load(path)
freq = meta['freq']
ev = ev[ev['kind'] != ct.K['TEST']]
T0 = int(ev['t0'][0])
t0 = (ev['t0'].astype(np.float64) - T0) * 1000.0 / freq
t1 = np.where(ev['t1'] > 0, (ev['t1'].astype(np.float64) - T0) * 1000.0 / freq, t0)
kind, A, B = ev['kind'], ev['a'], ev['b']
sel = lambda k: np.nonzero(kind == ct.K[k])[0]

# A/B bits by time: FRAME events (title frame, bits)
fr = sel('FRAME')
fr_t = t0[fr]; fr_b = B[fr].astype(np.int64)


def bits_at(t):
    i = np.searchsorted(fr_t, t, side='right') - 1
    return int(fr_b[i]) if i >= 0 else -1


close = {}
for i in sel('LIST_CLOSE'):
    close[int(A[i])] = t0[i]
done = {}
chunks = sel('CHUNK')
for i in chunks:
    if int(B[i]) >> 63:
        done[int(A[i])] = t1[i]
hand = collections.defaultdict(list)
for i in sel('HAND'):
    hand[int(A[i])].append(t0[i])
lag = []
for r, tc in close.items():
    if tc < a.skip * 1000 or r not in done:
        continue
    if a.bits is not None and bits_at(tc) != a.bits:
        continue
    lag.append(done[r] - tc)
lag = np.array(lag)
# queueing of pieces: a piece's start minus its hand (same recording, in order)
q = []
by_rec = collections.defaultdict(list)
for i in chunks:
    by_rec[int(A[i])].append(t0[i])
for r, starts in by_rec.items():
    hs = sorted(hand.get(r, []))
    starts = sorted(starts)
    if not hs or r not in close or close[r] < a.skip * 1000:
        continue
    for h, s in zip(hs, starts):
        if s >= h:
            q.append(s - h)
q = np.array(q)
span_s = (t0[-1] - a.skip * 1000) / 1000
print(f'{path}: lists closed after {a.skip:.0f} s and translated: {len(lag)} ({len(lag) / max(span_s, 1):.0f} a second)')
if len(lag):
    print('a list: closed -> translated, ms: median {:.2f}, p90 {:.2f}, p99 {:.2f}, max {:.1f}; mean {:.2f}'.format(
        np.median(lag), np.percentile(lag, 90), np.percentile(lag, 99), lag.max(), lag.mean()))
    print('  lists translated more than 20 / 33 ms after their close: {:.1f} % / {:.1f} %'.format(
        100 * np.mean(lag > 20), 100 * np.mean(lag > 33.3)))
if len(q):
    print('a piece: handed -> begun on a translating thread, ms: median {:.3f}, p90 {:.2f}, p99 {:.2f}, max {:.1f}'.format(
        np.median(q), np.percentile(q, 90), np.percentile(q, 99), q.max()))
