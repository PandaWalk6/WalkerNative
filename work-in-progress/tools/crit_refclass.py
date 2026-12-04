"""crit_refclass.py <label|path-to-crit.bin> [--skip S] [--frames N] [--bits B] [--json out]

(Engineer R, refresh-work.md) The submitting thread's two copy stages by class of title memory, from a
VICTORY_CRIT_TRACE file recorded with VICTORY_REFCLASS=1 (event kinds REF_PART 22, CARD_CLASS 23):

- "submit: refreshes ahead of writes": every moment of the stage on the submitting thread is given to
  - the class of the refresh part the submitting thread itself runs then, or
  - while it waits for (or spins beside) the helpers: the classes of the front's refresh parts running on other threads
    then, split equally (the stage's tail), or
  - its own steps outside parts: clean looks, the write-watch asking ahead, planning, other callers' jobs, waiting with
    no refresh part running anywhere.
- "submit: copies in the card's memory": its sub-spans (declared writes, what changed, taken, the list, the rest), and
  the sends by class (bytes, runs, word pairs); "taken" is shared out by bytes moved (word pairs at 8 bytes), "the list"
  by commands (runs + copies).
Frames: present to present on the submitting thread, after --skip s, <= 150 ms, >= 20,000 translated list calls; with
--frames N, N of them evenly spaced (the stage walk is slow in Python).
"""
import argparse
import bisect
import collections
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import crittrace as ct  # noqa: E402

NAMES = ["pool C (constants, per-draw tables)", "D/E (dynamic data, slabs; told)", "D/E holes (old path)", "wc arena",
         "own uploads", "streaming views", "descriptors A/B", "cached GPU memory (old path)", "FFX upload (told, whole)",
         "32 MiB below the pool", "elsewhere (old path)", "in place", "textures"]
STAGES = ["front", "steps", "last", "else"]
REF_PART, CARD_CLASS = 22, 23


def load_names(path):
    names = {'S': {}, 'T': {}}
    meta = {}
    with open(path + '.names.txt', encoding='utf-8', errors='replace') as fh:
        for line in fh:
            p = line.rstrip(chr(10)).split(chr(9))
            if p[0] == 'F':
                meta['freq'], meta['rate'] = int(p[1]), float(p[2])
            elif p[0] == 'S':
                names['S'][int(p[1], 16)] = p[3]
            elif p[0] == 'T':
                names['T'][int(p[1])] = p[2]
    return names, meta


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('run')
    ap.add_argument('--skip', type=float, default=60)
    ap.add_argument('--frames', type=int, default=1500)
    ap.add_argument('--bits', type=int, default=None)
    ap.add_argument('--min-calls', type=float, default=20000)
    ap.add_argument('--json')
    a = ap.parse_args()
    path = a.run if os.path.exists(a.run) else f'{ct.RUNS}/serial-traces/{a.run}.bin'
    names, meta = load_names(path)
    mm = np.memmap(path, dtype=ct.DT, mode='r', offset=8, shape=((os.path.getsize(path) - 8) // ct.DT.itemsize,))
    first_t = int(mm['t0'][0])
    lo_t = first_t + int((a.skip - 1) * meta['freq'])
    keep_ = (mm['t0'] >= lo_t) & (mm['kind'] != 0)
    ev = np.array(mm[keep_])
    del mm
    T0 = first_t
    f = meta['freq']
    t0 = (ev['t0'].astype(np.float64) - T0) * 1000.0 / f
    t1 = np.where(ev['t1'] > 0, (ev['t1'].astype(np.float64) - T0) * 1000.0 / f, t0)
    kind, tid, A, B, C = ev['kind'], ev['tid'], ev['a'], ev['b'], ev['c']
    jobs = np.nonzero(kind == 32)[0]
    SUB = collections.Counter(tid[jobs].tolist()).most_common(1)[0][0]
    bits = {int(A[i]): int(B[i]) for i in np.nonzero(kind == 12)[0]}
    pres = sorted([i for i in jobs if tid[i] == SUB and int(A[i]) & 0xff == 3], key=lambda i: t1[i])
    chunks = np.nonzero(kind == 20)[0]
    ce = t1[chunks]
    order = np.argsort(ce)
    ce = ce[order]
    cc = np.cumsum((B[chunks] & 0xffffffff)[order].astype(np.float64))

    def calls(ts, te):
        x, y = np.searchsorted(ce, [ts, te], side='right')
        return (cc[y - 1] if y > 0 else 0.0) - (cc[x - 1] if x > 0 else 0.0)

    frames = []
    for n in range(1, len(pres)):
        s, e = t1[pres[n - 1]], t1[pres[n]]
        fr = int(B[pres[n]])
        if e / 1000 < a.skip or e - s > 150 or e <= s:
            continue
        if a.bits is not None and bits.get(fr, bits.get(fr - 1, 0)) != a.bits:
            continue
        if calls(s, e) < a.min_calls:
            continue
        frames.append((s, e))
    if not frames:
        sys.exit('no frames kept')
    if a.frames and len(frames) > a.frames:
        idx = np.linspace(0, len(frames) - 1, a.frames).round().astype(int)
        frames = [frames[i] for i in sorted(set(idx.tolist()))]
    nF = len(frames)
    fs = np.array([x[0] for x in frames])
    fe = np.array([x[1] for x in frames])
    print(f'{path}: {len(pres)} presents, {nF} frames used; frame mean {np.mean(fe - fs):.2f} ms, median {np.median(fe - fs):.2f}')

    def frame_of(t):
        k = np.searchsorted(fe, t)
        return k if k < nF and fs[k] < t <= fe[k] else -1

    # ---- the submitting thread's spans (name, t0, t1)
    span_idx = [i for i in np.nonzero(kind == 35)[0] if tid[i] == SUB]
    span_idx.sort(key=lambda i: (t0[i], -t1[i]))
    sname = {i: names['S'].get(int(A[i]), '?') for i in span_idx}
    stages = collections.defaultdict(list)  # stage name -> [(s, e, frame)]
    inner = []  # spans inside stages, for the walks: (t0, t1, name)
    for i in span_idx:
        nm = sname[i]
        if nm.startswith('submit: '):
            k = frame_of((t0[i] + t1[i]) / 2)
            if k >= 0:
                stages[nm].append((t0[i], t1[i], k))
        else:
            inner.append((t0[i], t1[i], nm))
    inner.sort()
    inner_s = [x[0] for x in inner]

    print('\nSTAGES on the submitting thread (wall ms a frame):')
    for nm, segs in sorted(stages.items(), key=lambda kv: -sum(x[1] - x[0] for x in kv[1])):
        v = sum(x[1] - x[0] for x in segs) / nF
        if v >= 0.05:
            print(f'  {v:6.2f}  {nm}')

    # ---- refresh parts
    rp = np.nonzero(kind == REF_PART)[0]
    rcls = (A[rp] & 0xff).astype(int)
    rstage = ((A[rp] >> 8) & 0xf).astype(int)
    rcard = ((A[rp] >> 12) & 1).astype(int)
    rsub = ((A[rp] >> 13) & 1).astype(int)
    rt0, rt1 = t0[rp], t1[rp]
    rtid = tid[rp]
    rtaken = B[rp].astype(np.float64)
    rasked = C[rp].astype(np.float64)
    # parts in the frames used
    pf = np.searchsorted(fe, (rt0 + rt1) / 2)
    infr = (pf < nF)
    infr[infr] = fs[pf[infr]] < ((rt0 + rt1) / 2)[infr]
    print('\nREFRESH PARTS by stage and class (per frame, frames used): parts, thread-ms all threads (on the submitting thread), MiB taken (into card copies), MiB asked')
    tot = {}
    for st in range(4):
        for c in range(len(NAMES)):
            m = infr & (rstage == st) & (rcls == c)
            if not m.any():
                continue
            ms = np.sum(rt1[m] - rt0[m]) / nF
            ms_sub = np.sum((rt1[m] - rt0[m])[rsub[m] == 1]) / nF
            mb = np.sum(rtaken[m]) / nF / 2 ** 20
            mbc = np.sum(rtaken[m][rcard[m] == 1]) / nF / 2 ** 20
            ma = np.sum(rasked[m]) / nF / 2 ** 20
            tot[(st, c)] = dict(parts=int(m.sum()) / nF, ms=ms, ms_sub=ms_sub, mb=mb, mb_card=mbc, mb_asked=ma)
            print(f'  {STAGES[st]:5} {NAMES[c]:38} {m.sum() / nF:7.1f}  {ms:6.2f} ({ms_sub:5.2f})  {mb:7.2f} ({mbc:6.2f})  {ma:9.1f}')

    # ---- the front's walk
    front = stages.get('submit: refreshes ahead of writes', [])
    fr_parts = np.nonzero(rstage == 0)[0]
    order = np.argsort(rt0[fr_parts])
    fr_parts = fr_parts[order]
    fp_t0 = rt0[fr_parts]
    maxlen = float(np.max(rt1[fr_parts] - rt0[fr_parts])) if len(fr_parts) else 0.0
    walk = collections.defaultdict(float)
    for (s, e, k) in front:
        # parts overlapping [s, e]
        lo = bisect.bisect_left(fp_t0, s - maxlen)
        hi = bisect.bisect_right(fp_t0, e)
        mine, others = [], []
        for j in fr_parts[lo:hi]:
            x, y = rt0[j], rt1[j]
            if y <= s or x >= e:
                continue
            item = (max(x, s), min(y, e), NAMES[rcls[j]])
            (mine if rtid[j] == SUB else others).append(item)
        # submitting-thread spans inside [s, e]
        q = bisect.bisect_left(inner_s, s)
        sp = []
        while q < len(inner) and inner[q][0] < e:
            x, y, nm = inner[q]
            if y > s:
                sp.append((max(x, s), min(y, e), nm))
            q += 1
        bd = []
        for it in mine:
            bd.append((it[0], 1, 0, it[2], it[0]))
            bd.append((it[1], -1, 0, it[2], it[0]))
        for it in others:
            bd.append((it[0], 1, 1, it[2], it[0]))
            bd.append((it[1], -1, 1, it[2], it[0]))
        for it in sp:
            bd.append((it[0], 1, 2, it[2], it[0]))
            bd.append((it[1], -1, 2, it[2], it[0]))
        bd.sort(key=lambda b: (b[0], b[1]))
        act_m = collections.Counter()
        act_o = collections.Counter()
        act_s = []
        t = s
        k = 0
        nb = len(bd)
        while True:
            nxt = bd[k][0] if k < nb else e
            if nxt > t:
                y = min(nxt, e)
                d = y - t
                if d > 0:
                    if act_m:
                        walk['class: ' + next(iter(act_m))] += d
                    else:
                        top = max(act_s)[1] if act_s else ''
                        if top == "work spread: another caller's job, run here":
                            walk["other callers' jobs (relay landings) run here"] += d
                        elif act_o and top not in ('refreshes: clean looks here', 'refreshes: asking ahead'):
                            tot_n = sum(act_o.values())
                            for nm, v in act_o.items():
                                walk['class: ' + nm] += d * v / tot_n
                            walk['__tail'] += d
                        elif top == 'refreshes: clean looks here':
                            walk['clean looks (submitting thread)'] += d
                        elif top == 'refreshes: asking ahead':
                            walk['asking the write watch ahead'] += d
                        elif top.startswith('work spread: waiting'):
                            walk['waiting, no refresh part running (helpers busy, wake)'] += d
                        elif top.startswith('work spread') or top == 'refreshes of copies':
                            walk['in the parallel stage, outside parts (clean looks in jobs, job start/end)'] += d
                        else:
                            walk['planning and the rest (outside the parallel stage): ' + (top or '-')] += d
                t = y
            if k >= nb or t >= e:
                break
            tb, sgn, kd, lab, st0 = bd[k]
            if kd == 0:
                act_m[lab] += sgn
                if act_m[lab] <= 0:
                    del act_m[lab]
            elif kd == 1:
                act_o[lab] += sgn
                if act_o[lab] <= 0:
                    del act_o[lab]
            else:
                if sgn > 0:
                    act_s.append((st0, lab))
                else:
                    try:
                        act_s.remove((st0, lab))
                    except ValueError:
                        pass
            k += 1
    fsum = sum(v for k_, v in walk.items() if not k_.startswith('__'))
    print(f'\n"REFRESHES AHEAD OF WRITES": {fsum / nF:.2f} ms a frame walked ({len(front) / nF:.1f} fronts a frame); of the class time, '
          f'{walk["__tail"] / nF:.2f} ms with the submitting thread waiting for helpers (shared by the parts running then):')
    for k_, v in sorted(walk.items(), key=lambda kv: -kv[1]):
        if not k_.startswith('__') and v / nF >= 0.01:
            print(f'  {v / nF:6.2f} ms  {100 * v / max(fsum, 1e-9):5.1f} %  {k_}')

    # ---- the card stage
    card = stages.get("submit: copies in the card's memory", [])
    cwalk = collections.defaultdict(float)
    for (s, e, k) in card:
        q = bisect.bisect_left(inner_s, s)
        sp = []
        while q < len(inner) and inner[q][0] < e:
            x, y, nm = inner[q]
            if y > s:
                sp.append((max(x, s), min(y, e), nm))
            q += 1
        pts = sorted({s, e} | {p for it in sp for p in (it[0], it[1])})
        for x, y in zip(pts, pts[1:]):
            mid = (x + y) / 2
            s_ = [it for it in sp if it[0] <= mid < it[1] and it[2].startswith("copies in the card's memory")]
            top = min(s_, key=lambda it: it[1] - it[0])[2] if s_ else '(the stage outside its parts: settles, card checks, the compare planned)'
            cwalk[top] += y - x
    csum = sum(cwalk.values())
    print(f'\n"COPIES IN THE CARD\'S MEMORY": {csum / nF:.2f} ms a frame walked ({len(card) / nF:.1f} a frame):')
    for k_, v in sorted(cwalk.items(), key=lambda kv: -kv[1]):
        print(f'  {v / nF:6.2f} ms  {k_}')
    cc_ = np.nonzero(kind == CARD_CLASS)[0]
    ccf = np.searchsorted(fe, t0[cc_])
    keep = ccf < nF
    keep[keep] = fs[ccf[keep]] < t0[cc_][keep]
    cc_ = cc_[keep]
    per = collections.defaultdict(lambda: [0.0, 0.0, 0.0, 0.0])
    for i in cc_:
        p = per[int(A[i])]
        p[0] += float(B[i])
        p[1] += float(int(C[i]) & 0xffffffff)
        p[2] += float(int(C[i]) >> 32)
        p[3] += 1
    moved = sum(p[0] + 8 * p[2] for p in per.values())
    cmds = sum(p[1] + p[3] for p in per.values())
    taken = cwalk.get("copies in the card's memory: taken", 0.0)
    listed = cwalk.get("copies in the card's memory: the list", 0.0)
    print('  sends by class, per frame: MiB in runs, runs, word pairs; "taken" ms shared by bytes moved, "the list" ms by commands:')
    out_card = {}
    for c, p in sorted(per.items(), key=lambda kv: -kv[1][0]):
        sh_t = taken * (p[0] + 8 * p[2]) / max(moved, 1)
        sh_l = listed * (p[1] + p[3]) / max(cmds, 1)
        out_card[NAMES[c]] = dict(mb=p[0] / nF / 2 ** 20, runs=p[1] / nF, words=p[2] / nF, taken_ms=sh_t / nF, list_ms=sh_l / nF)
        print(f'    {NAMES[c]:38} {p[0] / nF / 2 ** 20:7.2f} MiB  {p[1] / nF:7.0f} runs  {p[2] / nF:8.0f} pairs   taken {sh_t / nF:5.2f} ms  list {sh_l / nF:5.2f} ms')
    if a.json:
        with open(a.json, 'w') as fo:
            json.dump(dict(frames=nF, stages={k_: sum(x[1] - x[0] for x in v) / nF for k_, v in stages.items()},
                           parts={f'{STAGES[k_[0]]}|{NAMES[k_[1]]}': v for k_, v in tot.items()},
                           front={k_: v / nF for k_, v in walk.items()}, card={k_: v / nF for k_, v in cwalk.items()},
                           card_class=out_card), fo, indent=1)


if __name__ == '__main__':
    main()
