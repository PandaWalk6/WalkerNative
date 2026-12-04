"""gates.py <trace.bin> <label> [--over MS] [--idle-ms M]   (ST1, 2026-12-03; reads only)

Run-wide, for every frame of the present trace over --over ms (default 150): follows each long idle of the
submitting thread (its 1-ms idle looks merged, at least --idle-ms, default 30) to WHAT ENDED IT, as frameview.py does
for one stretch, instead of taking the head's label (the walker's "card: value wait" is mostly our own translation):
  the idle's end -> the next unfold of a submission (within 5 ms) -> the recording of that submission whose
  translation ended last -> its long pieces (>= 10 ms) -> the spans of ours inside them (>= 20 ms, same thread).
Each frame is then put in a class by the largest gate inside it:
  pipeline   the gating list's translation waited for a pipeline being made
  bake       ... ran the title's decoration bake (textures flushed / uploaded first / run on the card and waited for)
  texpass    ... ran the heap views pass's textures or the frame's early texture pass
  translate  the gating list was simply long to translate (no named span of ours over 20 ms in it)
  title      the idle's head was an empty line (the title had not given the next work)
  other      no unfold followed / not followed
and the submitting thread's own long spans in the frame (sweep, landings) are listed beside.
One pass over the whole file, memory-mapped in chunks; keeps <trace>.gates.npz beside it.
"""
import bisect
import collections
import os
import sys

import numpy as np

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct  # noqa: E402
import stutters as su  # noqa: E402
import traceslice as ts_  # noqa: E402

K = ct.K
DT = ts_.DT


def extract(path, freq):
    cache = path + '.gates.npz'
    if os.path.exists(cache):
        z = np.load(cache)
        return {k: z[k] for k in z.files}
    n = (os.path.getsize(path) - 8) // DT.itemsize
    ev = np.memmap(path, dtype=DT, mode='r', offset=8, shape=(n,))
    # the submitting thread: the thread with the most JOB events in the first chunk that has any
    parts = collections.defaultdict(list)
    step = 4 << 20
    submit = None
    ms10 = int(0.010 * freq)
    ms20 = int(0.020 * freq)
    for i in range(0, n, step):
        c = np.array(ev[i:i + step])
        k = c['kind']
        if submit is None:
            j = c[k == K['JOB']]
            if len(j):
                submit = collections.Counter(j['tid'].tolist()).most_common(1)[0][0]
        if submit is None:
            continue
        parts['idle'].append(c[(k == K['IDLE']) & (c['tid'] == submit)])
        parts['unfold'].append(c[k == K['UNFOLD']])
        parts['subrec'].append(c[k == K['SUB_REC']])
        ch = k == K['CHUNK']
        dur = c['t1'].astype(np.int64) - c['t0'].astype(np.int64)
        parts['close'].append(c[ch & ((c['b'] >> np.uint64(63)) == 1)])
        parts['long'].append(c[ch & (dur >= ms10)])
        parts['span'].append(c[(k == K['SPAN']) & (dur >= ms20)])
    out = {k: np.concatenate(v) for k, v in parts.items()}
    out['submit'] = np.array([submit])
    np.savez(cache, **out)
    return out


def main(argv):
    path, label = argv[0], argv[1]
    over = float(argv[argv.index('--over') + 1]) if '--over' in argv else 150.0
    idle_ms = float(argv[argv.index('--idle-ms') + 1]) if '--idle-ms' in argv else 30.0
    names = {}
    for line in open(path + '.names.txt', encoding='utf-8', errors='replace'):
        p = line.rstrip('\n').split('\t')
        if p[0] == 'S':
            names[int(p[1], 16)] = p[3]
    q0, freq = ts_.first_qpc(label)
    d = extract(path, freq)
    sec = lambda x: (x.astype(np.int64) - q0) / freq
    # idles merged
    idle = d['idle']
    idle = idle[np.argsort(idle['t0'])]
    i0, i1 = sec(idle['t0']), sec(idle['t1'])
    runs = []
    for k in range(len(idle)):
        reason = int(idle['a'][k]) & 0xff
        if runs and i0[k] - runs[-1][1] < 0.0005:
            runs[-1][1] = max(runs[-1][1], i1[k])
            runs[-1][3][reason] += i1[k] - i0[k]
        else:
            runs.append([i0[k], i1[k], 0, collections.Counter({reason: i1[k] - i0[k]})])
    # the run's head: what it stood at for most of its time (a run often begins with a moment of empty line)
    runs = [[r[0], r[1], r[3].most_common(1)[0][0]] for r in runs if (r[1] - r[0]) * 1000 >= idle_ms]
    unf = d['unfold']
    unf = unf[np.argsort(unf['t0'])]
    u_t = sec(unf['t0'])
    sub_of = {}
    recs_of = collections.defaultdict(list)
    for e in d['subrec']:
        sub_of[int(e['b'])] = int(e['a'])
        recs_of[int(e['a'])].append(int(e['b']))
    close_t = {}
    cl = d['close']
    for e, t in zip(cl, sec(cl['t1'])):
        r = int(e['a'])
        close_t.setdefault(r, []).append(t)
    long_by_rec = collections.defaultdict(list)
    lg = d['long']
    for e, a, b in zip(lg, sec(lg['t0']), sec(lg['t1'])):
        long_by_rec[int(e['a'])].append((a, b, int(e['tid'])))
    sp = d['span']
    sp_t0, sp_t1 = sec(sp['t0']), sec(sp['t1'])
    sp_nm = np.array([names.get(int(a), '?') for a in sp['a']])
    sp_tid = sp['tid'].astype(np.int64)
    submit = int(d['submit'][0])
    CLASS = [('pipeline', ['translate: waiting for a pipeline being made']),
             ('bake', ["translate: a bake's textures flushed", "translate: a bake draw's textures uploaded first",
                       "translate: a bake's uploads run on the card, waited for"]),
             ('texpass', ['the heap pass: textures', "translate: the frame's early texture pass"])]

    def gate(run):
        a, b, reason = run
        if reason == 0:
            return 'title', None
        k = bisect.bisect_left(u_t, b - 1e-4)
        if k >= len(u_t) or u_t[k] - b > 0.005:
            return 'other', None
        best = None
        for kk in range(k, min(k + 6, len(u_t))):
            if u_t[kk] - b > 0.005:
                break
            sub = sub_of.get(int(unf['a'][kk]))
            for r in recs_of.get(sub, []):
                for t in close_t.get(r, []):
                    if t <= u_t[kk] + 0.001 and (best is None or t > best[1]):
                        best = (r, t)
        if best is None:
            return 'other', None
        r, t_done = best
        named = collections.Counter()
        for (pa, pb, tid) in long_by_rec.get(r, []):
            if pb < a - 1.0 or pa > b + 0.01:
                continue
            m = (sp_tid == tid) & (sp_t0 >= pa - 1e-4) & (sp_t1 <= pb + 1e-4)
            for j in np.nonzero(m)[0]:
                ov = min(sp_t1[j], b) - max(sp_t0[j], a)
                if ov > 0:
                    named[sp_nm[j]] += ov * 1000
        for cname, members in CLASS:
            if sum(named.get(x, 0) for x in members) >= 20:
                return cname, (r, dict(named))
        return 'translate', (r, dict(named))

    start, times, _ = su.presents(label)
    ft = np.array([t - start for t in times])
    run_s = np.array([r[0] for r in runs])
    classes = collections.defaultdict(list)
    detail = []
    for i in range(1, len(ft)):
        dur = (ft[i] - ft[i - 1]) * 1000
        if dur <= over:
            continue
        a, b = ft[i - 1], ft[i]
        k0 = bisect.bisect_left(run_s, a - 0.6)
        inside = [r for r in runs[k0:k0 + 40] if r[1] > a and r[0] < b]
        got = collections.Counter()
        why = []
        for r in inside:
            g, info = gate(r)
            ov = (min(r[1], b) - max(r[0], a)) * 1000
            got[g] += ov
            why.append((g, round(ov), info[0] if info else None))
        own = (sp_tid == submit) & (sp_t1 > a) & (sp_t0 < b)
        own_named = collections.Counter()
        for j in np.nonzero(own)[0]:
            if sp_nm[j].startswith('submit:') or sp_nm[j].startswith('landed') or sp_nm[j].startswith('waiting for landings'):
                own_named[sp_nm[j]] += (min(sp_t1[j], b) - max(sp_t0[j], a)) * 1000
        c = got.most_common(1)[0][0] if got and got.most_common(1)[0][1] >= 0.3 * dur else ('submit-own' if own_named and max(own_named.values()) >= 0.3 * dur else 'unexplained')
        classes[c].append((b, dur))
        detail.append((b, dur, c, dict(got), dict(own_named), why[:4]))
    print(f'{label}: frames over {over:.0f} ms: {len(detail)}; class = the gate holding >= 30 % of the frame '
          f'(idles of the submitting thread followed to what ended them)')
    for c, fr in sorted(classes.items(), key=lambda kv: -len(kv[1])):
        dd = np.array([x[1] for x in fr])
        gp = sum(1 for x in fr if x[0] >= 52)
        print(f'  {c:12}: {len(fr):4d} frames ({gp} after the scored start), {dd.sum() / 1000:5.1f} s; over 300 ms {np.sum(dd > 300):3d}; '
              f'longest: ' + ', '.join(f'{x[1]:.0f}@{x[0]:.1f}' for x in sorted(fr, key=lambda x: -x[1])[:5]))
    if '--list' in argv:
        for b, dur, c, got, own, why in detail:
            print(f'  {b:8.2f} {dur:5.0f} ms {c:11} gates {{{", ".join(f"{k}: {v:.0f}" for k, v in got.items())}}} own {{{", ".join(f"{k}: {v:.0f}" for k, v in own.items())}}} {why}')


if __name__ == '__main__':
    main(sys.argv[1:])
