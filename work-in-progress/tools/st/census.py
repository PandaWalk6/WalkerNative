"""census.py <trace.bin> <label> [--min-span-ms M] [--over MS]   (ST1, 2026-12-03; reads only)

One pass over a whole VICTORY_CRIT_TRACE file (memory-mapped, in chunks): every span of ours of at least M ms
(default 20) is kept (to <trace>.spans.npy beside it, reused when present), and every frame of the present trace over
--over ms (default 100) is put in one class by what overlapped it:
  pipeline   a translating thread waited for a pipeline being made ("translate: waiting for a pipeline being made",
             pipeline\\make.rs wait()) for at least 100 ms inside the frame
  bake       the title's decoration bake: its textures flushed / uploaded first / run on the card and waited for
  sweep      the submitting thread's sweep ("submit: the sweep", host.rs sweep()) of at least 30 ms
  texpass    the heap views pass's textures / the frame's early texture pass, a span of at least 50 ms
  other      none of these
Then the classes' frames, their time, and the frames over 150 / 300 ms.
"""
import collections
import os
import sys

import numpy as np

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct  # noqa: E402
import stutters as su  # noqa: E402
import traceslice as ts_  # noqa: E402

DT = ts_.DT


def spans(path, min_ms, freq):
    cache = path + '.spans%d.npy' % int(min_ms)
    if os.path.exists(cache):
        return np.load(cache)
    n = (os.path.getsize(path) - 8) // DT.itemsize
    ev = np.memmap(path, dtype=DT, mode='r', offset=8, shape=(n,))
    keep = []
    step = 4 << 20
    lim = int(min_ms * freq / 1000)
    for i in range(0, n, step):
        c = np.array(ev[i:i + step])
        m = (c['kind'] == ct.K['SPAN']) & (c['t1'] > c['t0']) & ((c['t1'] - c['t0']) >= lim)
        if m.any():
            keep.append(c[m])
    out = np.concatenate(keep) if keep else np.zeros(0, dtype=DT)
    np.save(cache, out)
    return out


def main(argv):
    path, label = argv[0], argv[1]
    min_ms = float(argv[argv.index('--min-span-ms') + 1]) if '--min-span-ms' in argv else 20.0
    over = float(argv[argv.index('--over') + 1]) if '--over' in argv else 100.0
    names = {'S': {}, 'T': {}}
    for line in open(path + '.names.txt', encoding='utf-8', errors='replace'):
        p = line.rstrip('\n').split('\t')
        if p[0] == 'S':
            names['S'][int(p[1], 16)] = p[3]
        elif p[0] == 'T':
            names['T'][int(p[1])] = p[2]
    q0, freq = ts_.first_qpc(label)
    sp = spans(path, min_ms, freq)
    s0 = (sp['t0'].astype(np.int64) - q0) / freq
    s1 = (sp['t1'].astype(np.int64) - q0) / freq
    nm = np.array([names['S'].get(int(a), '?') for a in sp['a']])
    print(f'{path}: {len(sp)} spans of at least {min_ms} ms')
    cnt = collections.Counter()
    tot = collections.Counter()
    for k in range(len(sp)):
        cnt[nm[k]] += 1
        tot[nm[k]] += (s1[k] - s0[k]) * 1000
    for k, v in sorted(tot.items(), key=lambda kv: -kv[1])[:20]:
        print(f'  {v:9.0f} ms in {cnt[k]:5d}  {k}')
    groups = {
        'pipeline': (['translate: waiting for a pipeline being made'], 100.0),
        'bake': (["translate: a bake's textures flushed", "translate: a bake draw's textures uploaded first",
                  "translate: a bake's uploads run on the card, waited for"], 30.0),
        'sweep': (['submit: the sweep'], 30.0),
        'texpass': (['the heap pass: textures', "translate: the frame's early texture pass"], 50.0),
    }
    start, times, _ = su.presents(label)
    ft = np.array([t - start for t in times])
    res = json_anchor = None
    iv = np.diff(ft) * 1000
    ends = ft[1:]
    begins = ft[:-1]
    sel = np.nonzero(iv > over)[0]
    cls = collections.OrderedDict((g, []) for g in list(groups) + ['other'])
    for i in sel:
        a, b = begins[i], ends[i]
        got = None
        for g, (members, least) in groups.items():
            m = np.isin(nm, members) & (s1 > a) & (s0 < b)
            if m.any():
                ov = np.minimum(s1[m], b) - np.maximum(s0[m], a)
                if ov.max() * 1000 >= least:
                    got = g
                    break
        cls[got or 'other'].append((b, iv[i]))
    print(f'\nframes over {over:.0f} ms in the run (all of it, from the first present): {len(sel)}')
    for g, fr in cls.items():
        if not fr:
            print(f'  {g:9}: none')
            continue
        d = np.array([x[1] for x in fr])
        print(f'  {g:9}: {len(fr):4d} frames, {d.sum() / 1000:6.1f} s in them; over 150 ms {np.sum(d > 150):3d}, over 300 ms {np.sum(d > 300):3d}; '
              f'longest: ' + ', '.join(f'{x[1]:.0f}@{x[0]:.1f}' for x in sorted(fr, key=lambda x: -x[1])[:6]))


if __name__ == '__main__':
    main(sys.argv[1:])
