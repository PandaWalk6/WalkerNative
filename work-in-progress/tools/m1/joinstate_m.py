"""(Engineer M1: a copy of Q1's joinstate.py reading m1\runcpu-<label>.npz and m1\stretches- and attr-<label>.json) joinstate.py <label>: the run-state samples (runstate.py) against the line's idle stretches
(lineattr_q1.py --dump-title / --json). Question: while the submitting thread waited for the TITLE, were the title's
recording threads on a processor (working) or ready and not run (starved), and who ran instead?

Inputs: tools\\q1\\runstate-<label>.npz, tools\\q1\\stretches-<label>.json, tools\\q1\\attr-<label>.json. Reads only.
"""
import collections
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
STATES = ['Init', 'Ready', 'Running', 'Standby', 'Term', 'Wait', 'Transition', 'DeferredReady', 'Gate', 'SwapWait']
REASONS = ('Executive FreePage PageIn PoolAlloc DelayExec Suspended UserRequest WrExecutive WrFreePage WrPageIn '
           'WrPoolAlloc WrDelayExec WrSuspended WrUserRequest WrEventPair WrQueue WrLpcReceive WrLpcReply '
           'WrVirtualMemory WrPageOut WrRendezvous WrKeyedEvent WrTerminated WrProcessInSwap WrCpuRateControl '
           'WrCalloutStack WrKernel WrResource WrPushLock WrMutex WrQuantumEnd WrDispatchInt WrPreempted '
           'WrYieldExecution WrFastMutex WrGuardedMutex WrRundown WrAlertByThreadId WrDeferredPreempt '
           'WrPhysicalFault WrIoRing WrMdlCache').split()


def group(name):
    for g in ('victory-list', 'victory-submit', 'victory-wide', 'victory-relay', 'victory-records', 'victory-under',
              'victory-pipelines', 'victory-land', 'victory-heap-sync', 'victory-aside', 'victory-views', 'dstorage',
              'uploads ahead'):
        if name.startswith(g):
            return g
    if name.startswith('victory') or name in ('native-present-trace', 'main'):
        return 'victory-other'
    return None


def code_name(c):
    s, r = int(c) // 64, int(c) % 64
    st = STATES[s] if s < len(STATES) else str(s)
    if st == 'Running':
        return 'Running'
    if st in ('Ready', 'Standby', 'DeferredReady'):
        return 'Ready (' + (REASONS[r] if r < len(REASONS) else str(r)) + ')'
    return st + ' (' + (REASONS[r] if r < len(REASONS) else str(r)) + ')'


def main():
    label = sys.argv[1]
    z = np.load(os.path.join(HERE, f'runcpu-{label}.npz'))
    d = json.load(open(os.path.join(HERE, f'stretches-{label}.json')))
    a = json.load(open(os.path.join(HERE, f'attr-{label}.json')))
    T0, freq = d['T0'], d['freq']
    qms = (z['qpc'].astype(np.float64) - T0) * 1000.0 / freq
    S, P = z['states'], z['prio']
    tids = [int(t) for t in z['tids']]
    names = [str(n) for n in z['names']]
    col = {t: i for i, t in enumerate(tids)}
    ncpu = int(z['ncpu'])
    idle = z['idle'].astype(np.float64)
    print(f'{label}: {len(qms):,} samples at {len(qms) / float(z["wall_s"]):.0f} Hz over {float(z["wall_s"]):.0f} s; '
          f'sampler {float(z["own_cpu_s"]) / float(z["wall_s"]):.3f} processors; {len(tids)} threads')
    rec = [t for t in d['rec_threads'] if t in col]
    grp = {}
    for t, n in zip(tids, names):
        g = group(n)
        if t == d['submit']:
            g = 'victory-submit'
        if t in d['thin']:
            g = 'victory-list'
        grp[t] = g if g else ('title: recording' if t in d['rec_threads'] else 'title: other')
    gcols = collections.defaultdict(list)
    for t, g in grp.items():
        gcols[g].append(col[t])
    print('recording threads (LIST_BEGIN): ' + ', '.join(f'{t} "{names[col[t]]}"' for t in rec))

    # frames: lineattr's class (largest of busy past the median, translate, title, other)
    rows = a['rows']
    med_busy = float(np.median([r['busy'] for r in rows]))

    def cls(r):
        ti = sum(v for k, v in r['idle'].items() if k.startswith('title'))
        tr = r['idle'].get('translate', 0.0)
        ot = sum(v for k, v in r['idle'].items() if k.startswith('other'))
        return max((('busy', r['busy'] - med_busy), ('translate', tr), ('title', ti), ('other', ot)), key=lambda x: x[1])[0]

    def band(dur):
        return '<= 35' if dur <= 35 else ('35-50' if dur <= 50 else ('50-100' if dur <= 100 else '> 100'))

    fr = sorted((r['ts'], r['te'], band(r['dur']), cls(r)) for r in rows)
    fs = np.array([f[0] for f in fr])
    w0, w1 = fs[0], fr[-1][1]
    st = d['stretches']
    sets = collections.defaultdict(list)  # key -> list of (sample index, stretch)
    for x in st:
        s_, e_, cause = x[0], x[1], x[2]
        if not cause.startswith('title') or e_ < w0 or s_ > w1:
            continue
        k = int(np.searchsorted(fs, s_, 'right')) - 1
        if k < 0 or fr[k][1] < s_:
            continue
        b_, c_ = fr[k][2], fr[k][3]
        i0, i1 = np.searchsorted(qms, s_, 'left'), np.searchsorted(qms, e_, 'right')
        key = f'{b_} frames classed {c_}' if b_ in ('50-100', '> 100') else f'{b_} frames (any class)'
        for i in range(i0, i1):
            sets[key].append((i, x))
            sets['all title waits in warm frames'].append((i, x))
    warm = np.nonzero((qms >= w0) & (qms <= w1))[0]

    def busy_at(i, half=4):
        lo, hi = max(0, i - half), min(len(qms) - 1, i + half)
        dt = (qms[hi] - qms[lo]) * 1e4  # 100 ns units
        return ncpu - (idle[hi] - idle[lo]) / dt if dt > 0 else float('nan')

    def report(key, items):
        idx = [i for i, _ in items]
        n = len(idx)
        if not n:
            return
        print(f'\n== {key}: {n} samples in {len(set(id(x) for _, x in items))} stretches')
        # the threads that recorded the submission that ended the wait (else its pusher)
        c = collections.Counter()
        prio = collections.Counter()
        for i, x in items:
            th = [t for t in x[4] if t in col] or ([x[5]] if x[5] in col else [])
            for t in th:
                c[code_name(S[i, col[t]])] += 1.0 / len(th)
                prio[int(P[i, col[t]])] += 1.0 / len(th)
        tot = sum(c.values()) or 1.0
        if c:
            print('  the late submission\'s recording thread(s): ' + ', '.join(f'{k} {100 * v / tot:.0f} %' for k, v in c.most_common(8))
              + f'; priority {", ".join(f"{p}: {100 * v / tot:.0f} %" for p, v in prio.most_common(3))}')
        # the title thread that puts the submission in the line (the one whose call the line waited for)
        pc, pw, pp = collections.Counter(), collections.Counter(), collections.Counter()
        for i, x in items:
            if x[5] in col:
                nm = code_name(S[i, col[x[5]]])
                pc[nm.split(' ')[0]] += 1
                pw[nm] += 1
                pp[x[5]] += 1
        if pc:
            tp = sum(pc.values())
            print('  the submitting title thread (' + ', '.join(f'{t} "{names[col[t]]}" {v}' for t, v in pp.most_common(3)) + '): '
                  + ', '.join(f'{k} {100 * v / tp:.0f} %' for k, v in pc.most_common()) + '; in detail: '
                  + ', '.join(f'{k} {100 * v / tp:.0f} %' for k, v in pw.most_common(6)))
        # per group: threads Running / Ready on average
        out = []
        for g in sorted(gcols, key=lambda g_: (not g_.startswith('title'), g_)):
            cs = gcols[g]
            sub = S[np.array(idx)][:, cs]
            stt = sub // 64
            run = float((stt == 2).sum(1).mean())
            rdy = float(np.isin(stt, (1, 3, 7)).sum(1).mean())
            pr = collections.Counter(P[np.array(idx)][:, cs][stt == 2].tolist()).most_common(1)
            out.append(f'{g} {run:.2f} run / {rdy:.2f} ready' + (f' (prio {pr[0][0]})' if pr else ''))
        print('  threads on average: ' + '; '.join(out))
        tr = S[np.array(idx)][:, [col[t] for t in rec]] // 64
        print(f'  the six recording threads together: {float((tr == 2).sum(1).mean()):.2f} running, '
              f'{float(np.isin(tr, (1, 3, 7)).sum(1).mean()):.2f} ready, {float((tr == 5).sum(1).mean()):.2f} waiting')
        allg = S[np.array(idx)] // 64
        ours = [col[t] for t, g in grp.items() if not g.startswith('title')]
        print(f'  the game: {float((allg == 2).sum(1).mean()):.2f} threads running ({float((allg[:, ours] == 2).sum(1).mean()):.2f} ours), '
              f'{float(np.isin(allg, (1, 3, 7)).sum(1).mean()):.2f} ready; machine busy (+-160 ms) {np.nanmean([busy_at(i) for i in idx]):.1f} of {ncpu}')
        # what the late recording threads waited for when waiting
        wr = collections.Counter()
        for i, x in items:
            for t in ([t for t in x[4] if t in col] or ([x[5]] if x[5] in col else [])):
                nm = code_name(S[i, col[t]])
                if nm.startswith('Wait'):
                    wr[nm] += 1
        if wr:
            print('  their waits: ' + ', '.join(f'{k} {v}' for k, v in wr.most_common(6)))
        q = collections.Counter(x[9] for _, x in items)
        print('  the late submissions: queue ' + ', '.join(f'{k} {v}' for k, v in q.most_common(5)) +
              f'; lists median {np.median([x[7] for _, x in items]):.0f}, calls median {np.median([x[8] for _, x in items]):.0f}')

    for key in sorted(sets, key=lambda k_: (k_.startswith('all'), k_)):
        report(key, sets[key])
    pus = collections.Counter(x[5] for _, x in sets.get('all title waits in warm frames', []))
    p0 = pus.most_common(1)[0][0] if pus else -1
    report('baseline: every warm sample (the usual submitting title thread shown)',
           [(i, [0, 0, '', -1, [], p0, -1, 0, 0, '?', []]) for i in warm])


if __name__ == '__main__':
    main()
