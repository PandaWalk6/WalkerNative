"""(Engineer M1: a copy of Q1's pair.py reading m1\run-<label>.out and m1\runcpu-<label>.npz) pair.py cut <off> <on> | stats <off> <on>: a whole-run pair read on the same seconds.

cut:   S = the later of the two arms' scored starts (seconds after each arm's first present), E = the shorter run's
       last present; prints "S E warm_epoch_off warm_epoch_on" (UTC epochs of first present + S, for lineattr).
stats: per arm, frames whose present falls in [S, E] after its first present: median, p99, shares over 35/50/100 ms,
       hitches, longest; the 1-s/5-s meter medians in the same window (translation threads, the submitting thread's
       work, the title's wait at presents); other processes' load (th\\machine-<label>.txt); run.ps1's PIPELINES AT
       PLAY line; and, from runstate-<label>.npz with the recording threads read from the crit trace, the recorders'
       running vs ready threads. Reads only.
"""
import collections
import datetime as dt
import json
import os
import re
import statistics as st
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.path.dirname(HERE)
RUNS = os.path.dirname(os.path.dirname(TOOLS))
sys.path.insert(0, TOOLS)
import stability  # noqa: E402


def arm(label):
    r = stability.load(label, skip=0)
    start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
    res = json.load(open(os.path.join(RUNS, 'bench-' + label, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    return r, start, anchor - start


def cut(a, b):
    (ra, sa, oa), (rb, sb, ob) = arm(a), arm(b)
    S = int(max(oa, ob)) + 1
    E = int(min(ra['at'][-1], rb['at'][-1]))
    return S, E, sa + S, sb + S


def pct(v, p):
    v = sorted(v)
    k = (len(v) - 1) * p / 100.0
    lo = int(k)
    hi = min(lo + 1, len(v) - 1)
    return v[lo] + (v[hi] - v[lo]) * (k - lo)


def recorders(label):
    DT = np.dtype([('t0', '<u8'), ('t1', '<u8'), ('a', '<u8'), ('b', '<u8'), ('c', '<u8'), ('tid', '<u4'), ('kind', '<u2'), ('pad', '<u2')])
    p = os.path.join(RUNS, 'serial-traces', label + '.bin')
    n = (os.path.getsize(p) - 8) // DT.itemsize
    ev = np.array(np.memmap(p, dtype=DT, mode='r', offset=8 + DT.itemsize * (n // 2), shape=(min(2000000, n // 2),)))
    lb = collections.Counter(ev['tid'][ev['kind'] == 1].tolist()).most_common(8)
    sp = collections.Counter(ev['tid'][ev['kind'] == 4].tolist()).most_common(1)
    return [t for t, c in lb if c > 1000], (sp[0][0] if sp else -1)


def stats(a, b):
    S, E, _, _ = cut(a, b)
    print(f'common window: {S} .. {E} s after each arm\'s first present')
    for label in (a, b):
        r, start, off = arm(label)
        iv = [v for v, t in zip(r['iv'], r['at']) if S <= t <= E]
        hit = [(round(t), round(v)) for v, t in zip(r['iv'], r['at']) if S <= t <= E and v > 100]
        n = len(iv)
        print(f'\n== {label}: {n} frames; median {st.median(iv):.1f}, mean {st.mean(iv):.1f}, p99 {pct(iv, 99):.1f}, '
              f'p99.9 {pct(iv, 99.9):.1f}, longest {max(iv):.0f}; >35 {100 * sum(v > 35 for v in iv) / n:.2f} %, '
              f'>50 {100 * sum(v > 50 for v in iv) / n:.2f} %, >100 {100 * sum(v > 100 for v in iv) / n:.3f} % ({len(hit)} hitches); '
              f'steady (within 2 ms of the median) {100 * sum(abs(v - st.median(iv)) <= 2 for v in iv) / n:.1f} %')
        t0, t1 = start + S, start + E
        thin, sub, tw, card = [], [], [], []
        for ln in open(os.path.join(RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace'):
            m = re.match(r'(\d+-\d+-\d+T\d+:\d+:[\d.]+)Z', ln)
            if not m:
                continue
            tt = dt.datetime.fromisoformat(m.group(1)[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
            if not (t0 <= tt <= t1):
                continue
            x = re.search(r'\(VICTORY_THIN\): (\d+) in ([\d.]+) ms', ln)
            if x:
                thin.append(float(x.group(2)))
            x = re.search(r'that thread worked ([\d.]+) ms; threads of the title waited ([\d.]+) ms for room in the line, ([\d.]+) ms at presents', ln)
            if x:
                sub.append(float(x.group(1)))
                tw.append(float(x.group(3)))
            x = re.search(r"nothing of ours queued ([\d.]+) ms \(the card about (\d+)% busy", ln)
            if x:
                card.append(float(x.group(2)))
        print(f'  meter medians: translation threads {st.median(thin):.1f} ms a frame (all six), submitting thread worked '
              f'{st.median(sub):.1f} ms, the title waited at presents {st.median(tw):.1f} ms, card busy {st.median(card):.0f} %')
        mf = os.path.join(TOOLS, 'th', f'machine-{label}.txt')
        if os.path.exists(mf):
            out = [int(x.replace(',', '')) for x in re.findall(r'outside the game ([\d,]+) \(', open(mf, encoding='utf-8-sig').read())]
            game = [int(x.replace(',', '')) for x in re.findall(r'; game ([\d,]+) \(', open(mf, encoding='utf-8-sig').read())]
            if out:
                print(f'  machine.ps1: outside the game {st.mean(out[2:-1]) / 1000:.2f} processors (minutes 3..last-1), the game '
                      f'{st.mean(game[2:-1]) / 1000:.2f}')
        ro = os.path.join(HERE, f'run-{label}.out')
        if os.path.exists(ro):
            for ln in open(ro, encoding='utf-8', errors='replace'):
                if 'PIPELINES AT PLAY' in ln or 'COLD' in ln:
                    print('  ' + ln.strip()[:240])
        z_ = os.path.join(HERE, f'runcpu-{label}.npz')
        if os.path.exists(z_):
            z = np.load(z_)
            rec, pusher = recorders(label)
            col = {int(t): i for i, t in enumerate(z['tids'])}
            q = z['qpc']
            f = float(z['freq'])
            # the sampler's clock is QPC; map the window by the present trace's QPC (first present = start)
            sel = np.arange(len(q))
            s_ = (q - q[0]) / f
            sel = sel[(s_ > 0.25 * s_[-1]) & (s_ < 0.95 * s_[-1])]
            S_ = z['states'][sel] // 64
            rc = [col[t] for t in rec if t in col]
            run = (S_[:, rc] == 2).sum(1)
            rdy = np.isin(S_[:, rc], (1, 3, 7)).sum(1)
            ours = [i for i, nm in enumerate(z['names']) if str(nm).startswith('victory')]
            idle = z['idle'].astype(float)
            busy = 16 - (idle[sel[-1]] - idle[sel[0]]) / ((q[sel[-1]] - q[sel[0]]) / f * 1e7)
            ps = S_[:, col[pusher]] if pusher in col else None
            print(f'  run state ({len(sel)} samples, middle of the run): the {len(rc)} recording threads {run.mean():.2f} running / '
                  f'{rdy.mean():.2f} ready (ready share of their non-waiting time {100 * rdy.sum() / max(1, rdy.sum() + run.sum()):.0f} %); '
                  f'the title submit thread {pusher}: running {100 * (ps == 2).mean():.0f} %, ready {100 * np.isin(ps, (1, 3, 7)).mean():.0f} %; '
                  f'ours running {(S_[:, ours] == 2).sum(1).mean():.2f}, ready {np.isin(S_[:, ours], (1, 3, 7)).sum(1).mean():.2f}; '
                  f'the game ready {np.isin(S_, (1, 3, 7)).sum(1).mean():.2f}; machine {busy:.2f} of 16; sampler {float(z["own_cpu_s"]) / float(z["wall_s"]):.2f}')


if __name__ == '__main__':
    if sys.argv[1] == 'cut':
        print(*cut(sys.argv[2], sys.argv[3]))
    else:
        stats(sys.argv[2], sys.argv[3])
