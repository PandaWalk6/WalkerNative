"""(Engineer M1) census.py <bench-label> [--from S] [--tail S] [--per-thread]: the machine-saturation table from
runcpu.py's samples (tools\\m1\\runcpu-<label>.npz) and the run's present trace.

Window: from the scored start (result.json scene_at) + --from (30) s to the last present - --tail (10) s.
Per group of threads: processor-ms a frame (kernel + user time over the window / presents in it) and of it kernel,
running / ready / waiting (threads on average, from the 25 Hz states), context switches a frame, usual priority.
Groups: ours by thread name; the title's by its pools' affinity masks (VICTORY_AFFINITY unset: the console masks), its
submitting thread (copystat's busiest 'thread N submitted' line), title-main; unnamed threads by the module their
Win32 start address is in (the NVIDIA driver, the D3D12 runtime, the system's pool...). Reads only.
"""
import collections
import csv
import datetime as dt
import glob
import json
import os
import re
import sys

import numpy as np

RUNS = r'E:\crash\victory-scarlett-5080-runs'
HERE = os.path.dirname(os.path.abspath(__file__))
OURS = ['victory-list', 'victory-submit', 'victory-wide', 'victory-relay', 'victory-late-wait', 'victory-land',
        'victory-under', 'victory-records', 'victory-views', 'victory-heap-sync', 'victory-aside', 'victory-bury',
        'victory-pipelines', 'dstorage', 'uploads ahead', 'victory XMA decoder', 'victory-meter', 'victory-log',
        'native-present-trace', 'victory-card-clock', 'victory texture pages', 'victory-pool-discard']
POOLS = {0xff: 'title: pool 0 (0xff)', 0x1f00: 'title: pool 1 = recorders (0x1f00)', 0x3fff: 'title: pool 2 (0x3fff)',
         0x2000: 'title: pool 3 (0x2000)'}


def arg(name, default):
    return float(sys.argv[sys.argv.index(name) + 1]) if name in sys.argv else default


def presents(label):
    bench = os.path.join(RUNS, 'bench-' + label)
    pid = open(os.path.join(bench, 'game.pid'), encoding='utf-8-sig').read().strip()
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    made = os.path.getctime(bench)
    best = None
    for path in glob.glob(os.path.join(RUNS, 'frame-meter', f'native-present-{pid}-*.csv')):
        start = int(os.path.basename(path).rsplit('-', 1)[1].split('.')[0]) / 1e9
        if start >= made - 30 and (best is None or start < best[0]):
            best = (start, path)
    start, path = best
    q = [int(r[4]) for r in csv.reader(open(path, newline='')) if len(r) >= 6 and r[4].isdigit()]
    return np.array(q, np.int64), start, anchor


def submitter(label):
    c = collections.Counter()
    pat = re.compile(r'thread (\d+) submitted ([\d.]+)x/frame')
    with open(os.path.join(RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
        for line in fh:
            if 'submitted' in line and 'x/frame' in line:
                m = pat.search(line)
                if m:
                    c[int(m.group(1))] += float(m.group(2))
    return c.most_common(1)[0][0] if c else -1


def main():
    label = sys.argv[1]
    z = np.load(os.path.join(HERE, f'runcpu-{label}.npz'))
    f = float(z['freq'])
    Q, S, P = z['qpc'], z['states'], z['prio']
    tids = [int(t) for t in z['tids']]
    names = [str(n) for n in z['names']]
    starts = [int(s) for s in z['start']]
    mods = []
    for m in z['mods']:
        a, b, c = str(m).rsplit('|', 2)
        mods.append((a, int(b), int(c)))
    exe = next((m for m in mods if m[0].lower() == 'victory.exe'), None)

    def module_of(addr):
        for n_, b_, s_ in mods:
            if b_ <= addr < b_ + s_:
                return n_
        return '?' if addr else '(none)'

    pq, start, anchor = presents(label)
    q_from = pq[0] + (anchor - start + arg('--from', 30.0)) * f
    q_to = pq[-1] - arg('--tail', 10.0) * f
    frames = int(((pq >= q_from) & (pq < q_to)).sum()) - 1
    span = (q_to - q_from) / f
    iv = np.diff(pq[(pq >= q_from) & (pq < q_to)]) / f * 1000
    # samples and time samples in the window
    win = np.nonzero((Q >= q_from) & (Q < q_to))[0]
    cat = z['cpu_at']
    ci = np.nonzero((Q[cat] >= q_from) & (Q[cat] < q_to))[0]
    c0, c1 = ci[0], ci[-1]
    dt_c = (Q[cat[c1]] - Q[cat[c0]]) / f
    fr_c = frames * dt_c / span  # frames within the time samples' own span
    KT, UT, CS = z['kt'], z['ut'], z['cs']
    # a thread that ends inside the window keeps its last value (0 after): use the max over the window
    kt = KT[c0:c1 + 1].max(0) - KT[c0]
    ut = UT[c0:c1 + 1].max(0) - UT[c0]
    cs = CS[c0:c1 + 1].max(0) - CS[c0]
    born = KT[c0] + UT[c0] + CS[c0] == 0  # not there yet at the window's start
    kt[born] = KT[c0:c1 + 1, born].max(0)
    ut[born] = UT[c0:c1 + 1, born].max(0)
    cs[born] = CS[c0:c1 + 1, born].max(0)
    # affinity: the most common nonzero mask in the window
    A, AT = z['aff'], z['aff_at']
    ai = [i for i, s_ in enumerate(AT) if q_from <= Q[s_] < q_to] or list(range(len(AT)))
    aff = []
    for c in range(len(tids)):
        v = [int(A[i, c]) for i in ai if int(A[i, c])]
        aff.append(collections.Counter(v).most_common(1)[0][0] if v else 0)
    sub = submitter(label)

    def group(i):
        n, t = names[i], tids[i]
        for g in OURS:
            if n.startswith(g):
                return 'ours: ' + g
        if n.startswith('victory') or n == 'main':
            return 'ours: other named'
        if n == 'title-main':
            return 'title: title-main'
        if t == sub:
            return 'title: submitting thread'
        mod = module_of(starts[i])
        if aff[i] in POOLS:  # only the title narrows its threads (ours never are; affinity.rs)
            return POOLS[aff[i]]
        if mod.lower() == 'victory.exe':
            rva = starts[i] - exe[1] if exe else 0
            return f'unnamed, starts in victory.exe +{rva:#x}' + (f' (mask {aff[i]:#x})' if aff[i] != 0xffff else '')
        return f'unnamed, starts in {mod}' + (n and f' "{n}"')

    G = collections.defaultdict(list)
    for i in range(len(tids)):
        G[group(i)].append(i)
    st = S[win] // 64
    rows = []
    for g, cols in G.items():
        c = np.array(cols)
        run = float((st[:, c] == 2).sum(1).mean())
        rdy = float(np.isin(st[:, c], (1, 3, 7)).sum(1).mean())
        wt = float((st[:, c] == 5).sum(1).mean())
        pr = collections.Counter(P[win][:, c][st[:, c] == 2].tolist()).most_common(1)
        cpu = (kt[c] + ut[c]).sum() / 1e4 / fr_c
        rows.append((g, len(cols), cpu, kt[c].sum() / 1e4 / fr_c, run, rdy, wt, cs[c].sum() / fr_c, pr[0][0] if pr else -1))
    rows.sort(key=lambda r: (not r[0].startswith('title'), not r[0].startswith('ours'), -r[2]))
    idle = z['idle'].astype(np.float64)
    busy = int(z['ncpu']) - (idle[win[-1]] - idle[win[0]]) / ((Q[win[-1]] - Q[win[0]]) / f * 1e7)
    s_iv = np.sort(iv)
    print(f'{label}: window {span:.0f} s, {frames} frames, median {np.median(iv):.1f} ms, mean {iv.mean():.1f}, '
          f'p99 {np.percentile(iv, 99):.1f}, >35 {100 * (iv > 35).mean():.1f} %, >50 {100 * (iv > 50).mean():.1f} %, '
          f'>100 {100 * (iv > 100).mean():.2f} %; machine busy {busy:.2f} of {int(z["ncpu"])} '
          f'(= {busy * span * 1000 / frames:.0f} processor-ms a frame); sampler {float(z["own_cpu_s"]) / float(z["wall_s"]):.3f} '
          f'processors; title submitting thread {sub}')
    tot = sum(r[2] for r in rows)
    print(f'{"group":58s} {"n":>3s} {"cpu ms/f":>8s} {"kern":>6s} {"run":>5s} {"ready":>5s} {"wait":>5s} {"cs/f":>6s} prio')
    for r in rows:
        print(f'{r[0][:58]:58s} {r[1]:3d} {r[2]:8.1f} {r[3]:6.1f} {r[4]:5.2f} {r[5]:5.2f} {r[6]:5.2f} {r[7]:6.0f} {r[8]}')
    for pre in ('title', 'ours', 'unnamed'):
        sel = [r for r in rows if r[0].startswith(pre)]
        print(f'  sum {pre}: {sum(r[2] for r in sel):.1f} processor-ms a frame, running {sum(r[4] for r in sel):.2f}, '
              f'ready {sum(r[5] for r in sel):.2f}')
    print(f'  the game process: {tot:.1f} processor-ms a frame')
    if '--per-thread' in sys.argv:
        for g, cols in sorted(G.items()):
            for i in cols:
                c = np.array([i])
                print(f'    {g[:40]:40s} {tids[i]:6d} {names[i][:24]:24s} cpu {(kt[i] + ut[i]) / 1e4 / fr_c:7.2f} '
                      f'run {float((st[:, i] == 2).mean()):.2f} ready {float(np.isin(st[:, i], (1, 3, 7)).mean()):.2f} '
                      f'cs {cs[i] / fr_c:6.1f} mask {aff[i]:#x}')


if __name__ == '__main__':
    main()
