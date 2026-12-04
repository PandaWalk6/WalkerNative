"""lineattr.py <label|trace.bin> [--bench <label>] [--warm-epoch E | --warm-made N] [--json out] [--detail N]

(Engineer S1, the line) Attribution of LONG frames to what the one submitting thread waited for, from a
VICTORY_CRIT_TRACE file (`crittrace.rs`), the run's log (pipeline events) and its present trace (QPC -> UTC).

A frame is the submitting thread's present job to the next (as `crittrace.py`). The submitting thread is the only
server of the line, so a frame = its busy time (jobs, bookkeeping between them) + its idle stretches. Each idle stretch
is given to what ENDED it, the way the line is woken:
  translate  the first submission the line unfolded after the stretch had a recording translated to its end inside
             the stretch (the last of its recordings to be done is "the blocking list"); split by what that list was
             doing during the stretch: a piece queued for a free translating thread, a piece being translated (on a
             processor / off it, from the thread's cycles), nothing handed yet (title still writing it), between pieces
  title      the line was empty, or the submission unfolded was put in the line inside the stretch
  other      anything else (a fence or memory value met, a poll)
The submitting thread's busy time is split by stage (its "submit: ..." spans, as crittrace.py).

Frames are flagged by pipeline events in the log in the frame or the one before: a pipeline made ("host [mesh ]pipeline
shaders="), draws dropped ("begin to be dropped"), a first bind, a library save. Warm = after the last frame-rate line
with more than --warm-made pipelines being made (default 5, W's rule), or after --warm-epoch (UTC seconds).
Reads only.
"""
import argparse
import bisect
import collections
import csv
import datetime as dt
import glob
import json
import os
import re
import sys

import numpy as np

RUNS = 'E:/crash/victory-scarlett-5080-runs'
DT = np.dtype([('t0', '<u8'), ('t1', '<u8'), ('a', '<u8'), ('b', '<u8'), ('c', '<u8'), ('tid', '<u4'), ('kind', '<u2'), ('pad', '<u2')])
K = dict(LIST_BEGIN=1, LIST_CLOSE=2, HAND=3, SUB_PUSH=4, SUB_REC=5, TPRESENT=6, ROOM=7, DRAIN=8, FRAME_WAIT=9, TOKEN=10,
         FRAME=12, CHUNK=20, PIECE=24, IDLE=30, JOB=32, UNFOLD=34, SPAN=35, SENT=36)
PIECE_NAMES = ['draws', 'dispatches', 'indirect', 'pipelines', 'tables/root args', 'copies', 'barriers', 'other']
IDLE_REASON = {0: 'empty line', 1: 'lists not translated', 2: 'fence wait', 3: 'value wait', 4: 'run at head',
               5: 'other', 6: 'present at head', 7: 'signal at head'}
EPS = 0.05  # ms


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('run')
    ap.add_argument('--bench', help='bench label (log, present trace) if it differs from the trace name')
    ap.add_argument('--warm-epoch', type=float)
    ap.add_argument('--warm-made', type=int, default=5)
    ap.add_argument('--json')
    ap.add_argument('--dump-title', help='(Q1) write every idle stretch with its cause and title threads here')
    ap.add_argument('--detail', type=int, default=25)
    ap.add_argument('--bits', type=int)
    ap.add_argument('--max-events', type=int, default=0, help='read only the first N events (a quick test)')
    args = ap.parse_args()
    path = args.run if os.path.exists(args.run) else f'{RUNS}/serial-traces/{args.run}.bin'
    label = args.bench or os.path.basename(path).replace('.bin', '')
    bench = f'{RUNS}/bench-{label}'

    names = {'S': {}, 'T': {}}
    freq = 10_000_000
    rate = 3395.9
    with open(path + '.names.txt', encoding='utf-8', errors='replace') as f:
        for line in f:
            p = line.rstrip('\n').split('\t')
            if p[0] == 'F':
                freq, rate = int(p[1]), float(p[2])
            elif p[0] == 'S':
                names['S'][int(p[1], 16)] = p[3]
            elif p[0] == 'T':
                names['T'][int(p[1])] = p[2]
    n = (os.path.getsize(path) - 8) // DT.itemsize
    if args.max_events:
        n = min(n, args.max_events)
    ev = np.memmap(path, dtype=DT, mode='r', offset=8, shape=(n,))
    kind = np.array(ev['kind'])
    print(f'{path}: {n:,} events', flush=True)

    def take(k):
        idx = np.nonzero(kind == K[k])[0]
        return np.array(ev[idx])

    E = {k: take(k) for k in K}
    del kind
    T0 = int(E['JOB']['t0'].min())

    def ms(t):
        return (t.astype(np.float64) - T0) * 1000.0 / freq

    # ---- the submitting thread
    jobs = E['JOB']
    SUBMIT = collections.Counter(jobs['tid'].tolist()).most_common(1)[0][0]
    jobs = jobs[jobs['tid'] == SUBMIT]
    jobs = jobs[np.argsort(jobs['t0'])]
    j0, j1, jkind = ms(jobs['t0']), ms(jobs['t1']), (jobs['a'] & 0xff).astype(int)
    jcyc = jobs['c'].astype(np.float64) / rate / 1000.0
    pres = np.nonzero(jkind == 3)[0]
    F_end = j1[pres]
    F_frame = jobs['b'][pres].astype(np.int64)
    idl = E['IDLE']
    idl = idl[idl['tid'] == SUBMIT]
    idl = idl[np.argsort(idl['t0'])]
    i0, i1 = ms(idl['t0']), ms(idl['t1'])
    ireason, iitems = (idl['a'] & 0xff).astype(int), (idl['a'] >> 8).astype(int)
    iwhat = idl['b'].astype(np.int64)
    unf = E['UNFOLD']
    unf = unf[unf['tid'] == SUBMIT]
    unf = unf[np.argsort(unf['t0'])]
    u_t, u_rec = ms(unf['t0']), unf['a'].astype(np.int64)
    # stage spans (as crittrace.py): a span right under the job's own, or a top span that is not "the line: ..."
    sp = E['SPAN']
    sp = sp[sp['tid'] == SUBMIT]
    order = np.lexsort((-sp['t1'].astype(np.int64), sp['t0'].astype(np.int64)))
    sp = sp[order]
    s0, s1 = ms(sp['t0']), ms(sp['t1'])
    snm = [names['S'].get(int(a), '?').replace('submit: ', '') for a in sp['a']]
    stage_s, stage_e, stage_l = [], [], []
    stack = []
    for k in range(len(sp)):
        while stack and s1[stack[-1]] <= s0[k] + 1e-9:
            stack.pop()
        nm = snm[k]
        if (not stack and not nm.startswith('the line:')) or len(stack) == 1:
            stage_s.append(s0[k]); stage_e.append(s1[k]); stage_l.append(nm)
        stack.append(k)
    stage_s, stage_e = np.array(stage_s), np.array(stage_e)
    print(f'submitting thread {SUBMIT}: {len(jobs):,} jobs, {len(pres):,} presents, {len(idl):,} idle stretches, '
          f'{len(stage_s):,} stage spans', flush=True)

    # ---- recordings
    ch = E['CHUNK']
    ch = ch[np.lexsort((ch['t0'], ch['a']))]
    c_rec = ch['a'].astype(np.int64)
    c_t0, c_t1 = ms(ch['t0']), ms(ch['t1'])
    c_tid = ch['tid'].astype(np.int64)
    c_calls = (ch['b'] & 0xffffffff).astype(np.int64)
    c_words = ((ch['b'] >> 32) & 0x3fffffff).astype(np.int64)
    c_here = ((ch['b'] >> 62) & 1).astype(bool)
    c_closed = ((ch['b'] >> 63) & 1).astype(bool)
    c_cpu = ch['c'].astype(np.float64) / rate / 1000.0
    hd = E['HAND']
    hd = hd[np.lexsort((hd['t0'], hd['a']))]
    h_rec, h_t = hd['a'].astype(np.int64), ms(hd['t0'])
    lb = E['LIST_BEGIN']
    lb = lb[np.argsort(lb['a'])]
    lb_rec, lb_t, lb_tid, lb_kind = lb['a'].astype(np.int64), ms(lb['t0']), lb['tid'].astype(np.int64), lb['b'].astype(np.int64)
    lc = E['LIST_CLOSE']
    lc = lc[np.argsort(lc['a'])]
    lc_rec, lc_t = lc['a'].astype(np.int64), ms(lc['t0'])
    thin_tids = set(c_tid[~c_here].tolist())
    print(f'{len(ch):,} pieces translated ({int((~c_here).sum()):,} by {len(thin_tids)} translating threads), '
          f'{len(lb):,} recordings begun', flush=True)
    # (VICTORY_CRIT_PIECES) what each piece held, and long spans on the translating threads
    pc = E['PIECE']
    pc_rec = (pc['a'] & ((1 << 63) - 1)).astype(np.int64)
    pc_hi = (pc['a'] >> 63).astype(bool)
    po = np.lexsort((ms(pc['t0']) if len(pc) else np.array([]), pc_rec)) if len(pc) else np.array([], dtype=np.int64)
    pc_rec, pc_hi, pc_t, pc_b = pc_rec[po], pc_hi[po], (ms(pc['t0'])[po] if len(pc) else np.array([])), pc['b'][po]
    sp_all = E['SPAN']
    thin_sp = sp_all[np.isin(sp_all['tid'], np.array(sorted(thin_tids), dtype=np.uint32))] if len(sp_all) else sp_all
    tsp = {}
    for t_ in thin_tids:
        s_ = thin_sp[thin_sp['tid'] == t_]
        o_ = np.argsort(s_['t0'])
        s_ = s_[o_]
        tsp[t_] = (ms(s_['t0']), ms(s_['t1']), [names['S'].get(int(a), '?') for a in s_['a']])
    print(f'pieces described (VICTORY_CRIT_PIECES): {int((~pc_hi).sum()):,}; long spans on translating threads: {len(thin_sp):,}', flush=True)

    def slice_of(arr, r):
        a = np.searchsorted(arr, r, 'left')
        b = np.searchsorted(arr, r, 'right')
        return a, b

    def one(arr, vals, r, default=np.nan):
        a, b = slice_of(arr, r)
        return vals[a] if b > a else default

    # submissions
    sr = E['SUB_REC']
    sub_recs = collections.defaultdict(list)
    for s_, r_ in zip(sr['a'].tolist(), sr['b'].tolist()):
        sub_recs[s_].append(r_)
    spu = E['SUB_PUSH']
    sub_push = {int(a): (float(t), int(b) & 0xffffffff, int(b) >> 32, int(tid)) for a, b, t, tid in
                zip(spu['a'], spu['b'], ms(spu['t0']), spu['tid'])}
    first_rec_subs = collections.defaultdict(list)
    for s_, rs in sub_recs.items():
        if rs:
            first_rec_subs[rs[0]].append(s_)
    queues = collections.Counter(v[2] for v in sub_push.values())
    qname = {q: f'Q{i}' for i, (q, _) in enumerate(queues.most_common())}
    print('queues by submissions: ' + ', '.join(f'{qname[q]}={q:#x} {c}' for q, c in queues.most_common()), flush=True)
    title_tids = collections.Counter(lb_tid.tolist())
    tname = {t: f'T{i}' for i, (t, _) in enumerate(title_tids.most_common())}

    def rec_info(r):
        a, b = slice_of(c_rec, r)
        ha, hb = slice_of(h_rec, r)
        info = dict(rec=int(r), pieces=b - a, calls=int(c_calls[a:b].sum()), words=int(c_words[a:b].sum()),
                    begin=float(one(lb_rec, lb_t, r)), close=float(one(lc_rec, lc_t, r)),
                    rec_tid=int(one(lb_rec, lb_tid, r, -1)), list_kind=int(one(lb_rec, lb_kind, r, -1)),
                    wall=float((c_t1[a:b] - c_t0[a:b]).sum()), cpu=float(c_cpu[a:b].sum()),
                    done=float(c_t1[a:b][c_closed[a:b]].max()) if c_closed[a:b].any() else np.nan,
                    threads=sorted(set(c_tid[a:b].tolist())), here=bool(c_here[a:b].any()))
        info['pieces_t'] = list(zip(c_t0[a:b].tolist(), c_t1[a:b].tolist(), c_tid[a:b].tolist(), c_cpu[a:b].tolist(),
                                    c_calls[a:b].tolist()))
        info['hands'] = h_t[ha:hb].tolist()
        # what its pieces held (VICTORY_CRIT_PIECES), and the long spans inside them
        counts = np.zeros(8, dtype=np.int64)
        pa, pb = slice_of(pc_rec, r)
        for q in range(pa, pb):
            v = int(pc_b[q])
            part = [(v >> (16 * j)) & 0xffff for j in range(4)]
            if pc_hi[q]:
                counts[4:] += part
            else:
                counts[:4] += part
        info['counts'] = counts.tolist() if pb > pa else None
        spans = collections.Counter()
        for p0, p1, tid, *_ in info['pieces_t']:
            if tid in tsp:
                s0_, s1_, nm_ = tsp[tid]
                ia = np.searchsorted(s0_, p0 - 1e-6, 'left')
                ib = np.searchsorted(s0_, p1 + 1e-6, 'right')
                for q in range(ia, ib):
                    if s1_[q] <= p1 + 1e-3:
                        spans[nm_[q]] += s1_[q] - s0_[q]
        info['spans'] = dict(spans)
        info['named'] = slow_named.get(int(r), [])[:3]
        return info

    # per translating thread: its pieces in time order (who holds the threads while a needed list is queued)
    rec_sub = {}
    for s_, rs in sub_recs.items():
        for r_ in rs:
            if r_ not in rec_sub or (s_ in sub_push and sub_push[s_][0] < sub_push.get(rec_sub[r_], (1e18,))[0]):
                rec_sub[r_] = s_
    by_tid = {}
    for t_ in thin_tids:
        m_ = c_tid == t_
        o_ = np.argsort(c_t0[m_])
        by_tid[t_] = (c_t0[m_][o_], c_t1[m_][o_], c_rec[m_][o_])

    def holders(t, needed_push):
        """What each translating thread does at time t: (rec, piece ms, how urgent its list is against the needed one)."""
        out = []
        for t_, (a0, a1, ar) in by_tid.items():
            k = np.searchsorted(a0, t, 'right') - 1
            if k < 0 or a1[k] < t:
                out.append(('idle', 0.0))
                continue
            r_ = int(ar[k])
            s_ = rec_sub.get(r_)
            pt = sub_push[s_][0] if s_ in sub_push else None
            if pt is None or pt > t:
                kind_ = 'a list not submitted yet'
            elif pt > needed_push:
                kind_ = 'a list submitted after the needed one'
            else:
                kind_ = 'a list submitted before the needed one'
            out.append((kind_, float(a1[k] - a0[k])))
        return out

    def state_split(info, s, e):
        """What the list did during [s, e]: queued, translating (on / off a processor), not handed yet, between."""
        out = collections.Counter()
        pcs = info['pieces_t']
        hands = info['hands']
        segs = []
        prev_end = -1e18
        for k, (p0, p1, tid, cpu, calls) in enumerate(pcs):
            h = hands[k] if k < len(hands) else p0
            ready = max(h, prev_end)
            if p0 > ready:
                segs.append((ready, p0, 'queued for a translating thread' if ready >= h else 'between pieces'))
            if k > 0 and h > prev_end:
                segs.append((prev_end, h, 'nothing handed (title writing)'))
            on = min(1.0, cpu / (p1 - p0)) if p1 > p0 else 1.0
            segs.append((p0, p1, ('translating', on)))
            prev_end = p1
        for a_, b_, lab in segs:
            lo, hi = max(a_, s), min(b_, e)
            if hi > lo:
                if isinstance(lab, tuple):
                    out['translating, on a processor'] += (hi - lo) * lab[1]
                    out['translating, off a processor'] += (hi - lo) * (1 - lab[1])
                else:
                    out[lab] += hi - lo
        covered = sum(out.values())
        if e - s - covered > EPS:
            out['outside its pieces'] += e - s - covered
        return out

    # ---- UTC of the trace (present trace: QPC -> UTC)
    utc_of = None
    try:
        pid = open(f'{bench}/game.pid', encoding='utf-8-sig').read().strip()
        made = os.path.getctime(bench)
        best = None
        for pth in glob.glob(f'{RUNS}/frame-meter/native-present-{pid}-*.csv'):
            start = int(os.path.basename(pth).rsplit('-', 1)[1].split('.')[0]) / 1e9
            if start >= made - 30 and (best is None or start < best[0]):
                best = (start, pth)
        if best:
            with open(best[1], newline='') as fh:
                rd = csv.reader(fh)
                next(rd)
                row = next(rd)
                q0, f0 = int(row[4]), float(row[5])
            start = best[0]
            utc_of = lambda t_ms: start + ((t_ms * freq / 1000.0 + T0) - q0) / f0
    except OSError:
        pass
    if utc_of is None:
        sys.exit('no present trace to place the trace on the clock')

    # ---- log events
    ansi = re.compile(r'\x1b\[[0-9;]*m')
    rx = {'made': re.compile(r'host (mesh )?pipeline shaders='), 'dropped': re.compile(r'begin to be dropped'),
          'first bind': re.compile(r'first bind'), 'saved': re.compile(r'host pipeline library saved')}
    rxl = re.compile(r'fps, ([\d.]+) ms/frame.*?(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')
    rxp = re.compile(r'A/B phase (\d+) bits (\d+) on')
    rxs = re.compile(r'slow piece \(VICTORY_CRIT_PIECES\): recording (\d+) kind (\d+), ([\d.]+) ms, ([\d.]+) on a processor, (\d+) calls.*?; set before it: (.*?); set in it: (.*)$')
    slow_named = collections.defaultdict(list)
    evs = collections.defaultdict(list)
    lines_made = []
    phases = []
    with open(f'{bench}/stderr.log', encoding='utf-8', errors='replace') as fh:
        for raw in fh:
            if len(raw) < 30 or raw[4] != '-':
                continue
            line = ansi.sub('', raw)
            try:
                t = ts(line)
            except ValueError:
                continue
            m = rxl.search(line)
            if m:
                lines_made.append((t, int(m.group(4)), int(m.group(3))))
                continue
            m = rxp.search(line)
            if m:
                phases.append((t, int(m.group(1)), int(m.group(2))))
                continue
            if 'slow piece (VICTORY_CRIT_PIECES)' in line:
                m = rxs.search(line.rstrip())
                if m:
                    slow_named[int(m.group(1))].append(dict(ms=float(m.group(3)), cpu=float(m.group(4)), calls=int(m.group(5)),
                                                            before=m.group(6), set=m.group(7)))
                continue
            for k, r in rx.items():
                if r.search(line):
                    evs[k].append(t)
    for k in evs:
        evs[k].sort()
    warm = args.warm_epoch
    if warm is None:
        hot = [t for t, mk, dr in lines_made if mk > args.warm_made]
        warm = max(hot) if hot else (lines_made[0][0] if lines_made else 0)
    print('log: ' + ', '.join(f'{k} {len(v)}' for k, v in evs.items()) + f'; warm from {dt.datetime.fromtimestamp(warm, dt.timezone.utc):%H:%M:%S} UTC '
          f'(last frame line with more than {args.warm_made} being made)', flush=True)
    # check the clock: A/B phase lines against the bits in the trace's FRAME events
    fr = E['FRAME']
    if len(phases) > 2 and len(fr):
        ft, fb = ms(fr['t0']), fr['b'].astype(int)
        ch_t = [utc_of(ft[k]) for k in range(1, len(fb)) if fb[k] != fb[k - 1]]
        offs = []
        for t, _, _ in phases:
            if ch_t:
                k = min(range(len(ch_t)), key=lambda q: abs(ch_t[q] - t))
                offs.append(t - ch_t[k])
        if offs:
            print(f'clock check: A/B phase lines minus the trace\'s bit changes placed on the clock: median {1000 * np.median(offs):.0f} ms, '
                  f'p10 {1000 * np.percentile(offs, 10):.0f}, p90 {1000 * np.percentile(offs, 90):.0f}', flush=True)
        frame_bits = dict(zip(fr['a'].astype(np.int64).tolist(), fb.tolist()))
    else:
        frame_bits = {}

    def count_ev(k, a, b):
        v = evs.get(k, [])
        return bisect.bisect_right(v, b) - bisect.bisect_left(v, a)

    # ---- waits: idle stretches joined across the fruitless looks between them (the line polls every 1 ms while it
    # stands at something), each given to what ended it
    W = []  # (start, end, reason of the first stretch, entries in the line at its start, cause, blocking rec or -1, sub)
    k = 0
    nI = len(i0)
    while k < nI:
        s, e, reason, items = i0[k], i1[k], ireason[k], iitems[k]
        m = k + 1
        while m < nI:
            nj = np.searchsorted(j0, e - 1e-6, 'left')
            nu = np.searchsorted(u_t, e - 1e-6, 'left')
            nxt = min(j0[nj] if nj < len(j0) else 1e18, u_t[nu] if nu < len(u_t) else 1e18)
            if i0[m] - e < 0.3 and i0[m] <= nxt:
                e = i1[m]
                m += 1
            else:
                break
        k = m
        nj = np.searchsorted(j0, e - 1e-6, 'left')
        next_job = j0[nj] if nj < len(j0) else 1e18
        nu = np.searchsorted(u_t, e - 1e-6, 'left')
        cause, blk, sub = ('title: empty line' if reason == 0 else 'other: ' + IDLE_REASON.get(reason, '?')), -1, -1
        if nu < len(u_t) and u_t[nu] <= next_job + EPS and u_t[nu] - e < 2.0:
            r1 = int(u_rec[nu])
            subs = [s_ for s_ in first_rec_subs.get(r1, []) if s_ in sub_push and sub_push[s_][0] <= u_t[nu] + EPS]
            if subs:
                sub = max(subs, key=lambda s_: sub_push[s_][0])
                pt = sub_push[sub][0]
                recs = sub_recs[sub]
                dones = []
                for r in recs:
                    ca, cb = slice_of(c_rec, r)
                    dd = c_t1[ca:cb][c_closed[ca:cb]]
                    dones.append(dd.max() if len(dd) else -1e18)
                kmax = int(np.argmax(dones))
                if dones[kmax] > s - EPS:
                    cause, blk = 'translate', int(recs[kmax])
                elif pt > s - EPS:
                    cause = 'title: submission put in the line'
                else:
                    cause = 'other: unfolded, ready before'
        W.append((s, e, reason, items, cause, blk, sub))
    # (Engineer Q1) every idle stretch with its cause, clock and the title threads behind it, for the run-state join
    if args.dump_title:
        dump = dict(T0=T0, freq=freq, submit=int(SUBMIT), thin=sorted(int(t) for t in thin_tids),
                    rec_threads=sorted(set(int(t) for t in lb_tid.tolist())), stretches=[])
        for (s_, e_, reason_, items_, cause_, blk_, sub_) in W:
            nu_ = np.searchsorted(u_t, e_ - 1e-6, 'left')
            rnext = int(u_rec[nu_]) if nu_ < len(u_rec) else -1
            sref = sub_ if sub_ >= 0 else (max(first_rec_subs.get(rnext, [-1])) if rnext >= 0 else -1)
            recs_ = sub_recs.get(sref, []) if sref >= 0 else []
            rtids = sorted(set(int(one(lb_rec, lb_tid, r_, -1)) for r_ in recs_))
            pusher = sub_push[sref][3] if sref in sub_push else -1
            calls_ = 0
            for r_ in recs_:
                ca_, cb_ = slice_of(c_rec, r_)
                calls_ += int(c_calls[ca_:cb_].sum())
            qn_ = qname.get(sub_push[sref][2], '?') if sref in sub_push else '?'
            kinds_ = sorted(set(int(one(lb_rec, lb_kind, r_, -1)) for r_ in recs_))
            dump['stretches'].append([float(s_), float(e_), cause_, int(sref), rtids, int(pusher), int(blk_), len(recs_), calls_, qn_, kinds_])
        with open(args.dump_title, 'w') as f_:
            json.dump(dump, f_)
        print(f'dumped {len(W):,} stretches to {args.dump_title}', flush=True)
    w_s = np.array([w[0] for w in W])
    w_e = np.array([w[1] for w in W])
    print(f'{len(W):,} waits (idle stretches joined across fruitless looks)', flush=True)
    cc = collections.Counter()
    for w in W:
        cc[w[4]] += w[1] - w[0]
    print('  all waits, ms by cause: ' + ', '.join(f'{c} {v:,.0f}' for c, v in cc.most_common()), flush=True)

    # ---- the title's own waits (any title thread), merged per kind: what the title did while the line waited for it
    def merged(iv):
        iv = sorted(iv)
        out = []
        for a_, b_ in iv:
            if out and a_ <= out[-1][1]:
                out[-1][1] = max(out[-1][1], b_)
            else:
                out.append([a_, b_])
        return np.array([o[0] for o in out]), np.array([o[1] for o in out])

    tw = {}
    for k_, nm_ in (('TOKEN', 'its GPU token N-1'), ('FRAME_WAIT', 'its frame pacing'), ('ROOM', 'room in the line'), ('DRAIN', 'a drain')):
        e_ = E[k_]
        tw[nm_] = merged(list(zip(ms(e_['t0']).tolist(), ms(e_['t1']).tolist())))
    e_ = E['TPRESENT']
    tw['its present (the one before sent)'] = merged(list(zip((ms(e_['t1']) - e_['b'].astype(np.float64) / 1e6).tolist(), ms(e_['t1']).tolist())))

    def overlap(kind_, a, b):
        s0_, s1_ = tw[kind_]
        if not len(s0_):
            return 0.0
        i_ = np.searchsorted(s1_, a, 'right')
        j_ = np.searchsorted(s0_, b, 'left')
        return float(sum(min(s1_[z], b) - max(s0_[z], a) for z in range(i_, j_) if min(s1_[z], b) > max(s0_[z], a)))

    # ---- per frame
    rows = []
    for q in range(2, len(F_end)):
        fs, fe = F_end[q - 1], F_end[q]
        dur = fe - fs
        u_fs, u_fe = utc_of(fs), utc_of(fe)
        if u_fe < warm + 3:
            continue
        frame = int(F_frame[q])
        bits = frame_bits.get(frame, frame_bits.get(frame - 1, 0))
        if args.bits is not None and bits != args.bits:
            continue
        u_prev = utc_of(F_end[q - 2])
        flags = {k: count_ev(k, u_prev, u_fe) for k in ('made', 'dropped', 'first bind', 'saved')}
        row = dict(frame=frame, ts=float(fs), te=float(fe), dur=float(dur), bits=bits, flags=flags, utc=u_fe)
        # waits inside the frame (clipped)
        a = np.searchsorted(w_e, fs, 'right')
        b = np.searchsorted(w_s, fe, 'left')
        idle = collections.Counter()
        tr_split = collections.Counter()
        blockers = collections.Counter()
        blocker_info = {}
        waiting_entries = []
        tit = collections.Counter()
        for k in range(a, b):
            ws, we, reason, items, cause, r, sub = W[k]
            s, e = max(ws, fs), min(we, fe)
            if e <= s:
                continue
            if cause.startswith('title'):
                for kind_ in tw:
                    tit[kind_] += overlap(kind_, s, e)
            if cause == 'translate':
                if r not in blocker_info:
                    blocker_info[r] = rec_info(r)
                    blocker_info[r]['sub'] = sub
                    blocker_info[r]['queue'] = qname.get(sub_push[sub][2], '?')
                    blocker_info[r]['sub_lists'] = len(sub_recs[sub])
                    blocker_info[r]['pushed'] = sub_push[sub][0]
                blockers[r] += e - s
                tr_split += state_split(blocker_info[r], s, e)
                waiting_entries.append(int(items))
            idle[cause] += e - s
        # busy by stage
        busy = dur - sum(idle.values())
        sa = np.searchsorted(stage_e, fs, 'right')
        sb = np.searchsorted(stage_s, fe, 'left')
        stages = collections.Counter()
        for k in range(sa, sb):
            lo, hi = max(stage_s[k], fs), min(stage_e[k], fe)
            if hi > lo:
                stages[stage_l[k]] += hi - lo
        ja = np.searchsorted(j1, fs, 'right')
        jb = np.searchsorted(j0, fe, 'left')
        jw = float(sum(min(j1[k], fe) - max(j0[k], fs) for k in range(ja, jb)))
        jc = float(sum(jcyc[k] * max(0.0, min(j1[k], fe) - max(j0[k], fs)) / max(1e-9, j1[k] - j0[k]) for k in range(ja, jb)))
        row.update(idle=dict(idle), busy=float(busy), jobs_wall=jw, jobs_cpu=jc, stages=dict(stages), tr_split=dict(tr_split),
                   blockers={int(r): float(v) for r, v in blockers.items()}, waiting=waiting_entries, title_waits=dict(tit))
        if blockers:
            r = max(blockers, key=blockers.get)
            bi = blocker_info[r]
            # its longest stretch queued for a thread inside the frame: who held the six threads then
            best_q = None
            prev_end = -1e18
            for (p0, p1, *_), h in zip(bi['pieces_t'], bi['hands']):
                ready = max(h, prev_end)
                lo_, hi_ = max(ready, fs), min(p0, fe)
                if hi_ - lo_ > 0.5 and (best_q is None or hi_ - lo_ > best_q[1] - best_q[0]):
                    best_q = (lo_, hi_)
                prev_end = p1
            held_by = holders((best_q[0] + best_q[1]) / 2, bi['pushed']) if best_q else None
            row['top'] = dict(rec=int(r), held=float(blockers[r]), calls=bi['calls'], pieces=bi['pieces'], wall=bi['wall'],
                              cpu=bi['cpu'], rec_thread=tname.get(bi['rec_tid'], '?'), list_kind=bi['list_kind'],
                              queue=bi['queue'], sub_lists=bi['sub_lists'], recorded=bi['close'] - bi['begin'],
                              tail=bi['done'] - bi['close'], pushed_to_done=bi['done'] - bi['pushed'],
                              threads=len(bi['threads']), here=bi['here'],
                              backlog_at_close=sum(p1 - max(p0, bi['close']) for p0, p1, *_ in bi['pieces_t'] if p1 > bi['close']),
                              entries_waiting=max(waiting_entries) if waiting_entries else 0,
                              queued=sum(max(0.0, p[0] - max(h, (bi['pieces_t'][i - 1][1] if i else -1e18)))
                                         for i, (p, h) in enumerate(zip(bi['pieces_t'], bi['hands']))),
                              counts=bi['counts'], spans=bi['spans'], named=bi['named'], held_by=held_by,
                              queued_stretch=(best_q[1] - best_q[0]) if best_q else 0.0,
                              pieces_t=[(round(p0 - bi['begin'], 2), round(p1 - p0, 2), int(tid), round(cpu, 2), int(cl))
                                        for p0, p1, tid, cpu, cl in bi['pieces_t']],
                              hands=[round(h - bi['begin'], 2) for h in bi['hands']])
        rows.append(row)
    print(f'frames kept (warm): {len(rows):,}', flush=True)
    report(rows, args, thin_tids, tname)
    # ---- long pieces in the warm part: how many, where in their list, on a processor or not
    if rows:
        w0, w1 = rows[0]['ts'], rows[-1]['te']
        sel_ = (c_t1 > w0) & (c_t1 <= w1)
        wall = (c_t1 - c_t0)[sel_]
        cpu = c_cpu[sel_]
        recs = c_rec[sel_]
        minutes = (w1 - w0) / 60000.0
        print(f'\nPIECES in the warm part ({minutes:.1f} min): {int(sel_.sum()):,}; wall median {np.median(wall):.2f} ms, p99 {pct(wall, 99):.2f}, p99.9 {pct(wall, 99.9):.1f}')
        # index of each piece within its recording (pieces are sorted by recording, then start)
        first_idx = np.zeros(len(c_rec), dtype=np.int64)
        starts = np.r_[0, np.nonzero(np.diff(c_rec))[0] + 1]
        for a_, b_ in zip(starts, np.r_[starts[1:], len(c_rec)]):
            first_idx[a_:b_] = np.arange(b_ - a_)
        idx = first_idx[sel_]
        for lo in (5, 10, 20, 40):
            m_ = wall > lo
            if m_.any():
                print(f'  over {lo:>2} ms: {int(m_.sum()):5d} ({m_.sum() / minutes:.1f} a minute); on a processor {100 * cpu[m_].sum() / wall[m_].sum():.0f} %; '
                      f'first piece of its list {100 * (idx[m_] == 0).mean():.0f} %; calls median {np.median(c_calls[sel_][m_]):.0f}; '
                      f'recordings with one {len(set(recs[m_].tolist()))}')
        # what is inside the pieces over 10 ms (long spans, VICTORY_CRIT_PIECES)
        if tsp and any(len(v[0]) for v in tsp.values()):
            m_ = wall > 10
            ii = np.nonzero(sel_)[0][m_]
            inside = collections.Counter()
            covered = 0.0
            for q in ii:
                p0, p1, tid = c_t0[q], c_t1[q], int(c_tid[q])
                if tid not in tsp:
                    continue
                s0_, s1_, nm_ = tsp[tid]
                ia = np.searchsorted(s0_, p0 - 1e-6, 'left')
                ib = np.searchsorted(s0_, p1 + 1e-6, 'right')
                top = []
                for z in range(ia, ib):
                    if s1_[z] <= p1 + 1e-3:
                        inside[nm_[z]] += s1_[z] - s0_[z]
                        top.append((s0_[z], s1_[z]))
                # outermost cover (spans nest)
                top.sort()
                end = -1e18
                for a_, b_ in top:
                    if b_ > end:
                        covered += b_ - max(a_, end)
                        end = b_
            tot = float((c_t1[ii] - c_t0[ii]).sum())
            print(f'  inside the {len(ii)} pieces over 10 ms ({tot:.0f} ms in all; covered by long spans {100 * covered / max(1e-9, tot):.0f} %), '
                  'long spans summed (nested ones count again): ' + ', '.join(f'{k} {v:.0f} ms' for k, v in inside.most_common(12)))
        if slow_named:
            fam = collections.Counter()
            fam_ms = collections.Counter()
            for r_, L in slow_named.items():
                for nm in L:
                    if nm['ms'] >= 10:
                        key = nm['before'].split(' + ')[0][:70] if nm['set'] in ('[]', '') else nm['set'][:70]
                        fam[key] += 1
                        fam_ms[key] += nm['ms']
            print('  slow pieces of 10 ms and more named in the log (whole run), by the program set in or before them: '
                  + '; '.join(f'{k} x{fam[k]} ({fam_ms[k]:.0f} ms)' for k, _ in fam_ms.most_common(10)))
    if args.json:
        with open(args.json, 'w') as fh:
            json.dump(dict(rows=rows, warm=warm, label=label), fh, default=lambda o: o.item() if hasattr(o, 'item') else str(o))


def pct(v, p):
    return float(np.percentile(v, p)) if len(v) else float('nan')


def report(rows, args, thin_tids, tname):
    d = np.array([r['dur'] for r in rows])
    print(f'\nWARM FRAMES {len(d)}: median {np.median(d):.1f}, mean {d.mean():.1f}, p99 {pct(d, 99):.1f}, longest {d.max():.0f}; '
          f'>35 {100 * (d > 35).mean():.2f} %, >50 {100 * (d > 50).mean():.2f} %, >100 {100 * (d > 100).mean():.3f} %')
    clean = lambda r: not (r['flags']['made'] or r['flags']['dropped'])
    clean2 = lambda r: clean(r) and not r['flags']['first bind'] and not r['flags']['saved']
    for name, f in [('<= 35 ms', lambda x: x <= 35), ('35-50 ms', lambda x: 35 < x <= 50), ('50-100 ms', lambda x: 50 < x <= 100),
                    ('> 100 ms', lambda x: x > 100)]:
        R = [r for r in rows if f(r['dur'])]
        if not R:
            continue
        Rc = [r for r in R if clean(r)]
        Rc2 = [r for r in R if clean2(r)]
        print(f'\n== {name}: {len(R)} frames; without a pipeline made or drops begun in it or the one before: {len(Rc)}; '
              f'also without a first bind or a library save: {len(Rc2)}')
        for tag, S in [('all', R), ('no pipeline made', Rc)]:
            if not S:
                continue
            m = len(S)
            idle = collections.Counter()
            split = collections.Counter()
            stages = collections.Counter()
            for r in S:
                idle.update(r['idle'])
                split.update(r['tr_split'])
                stages.update(r['stages'])
            print(f'  [{tag}] {m} frames, mean {np.mean([r["dur"] for r in S]):.1f} ms: submitting thread busy '
                  f'{np.mean([r["busy"] for r in S]):.1f} (jobs {np.mean([r["jobs_wall"] for r in S]):.1f} wall, '
                  f'{np.mean([r["jobs_cpu"] for r in S]):.1f} on a processor); idle '
                  + ', '.join(f'{k} {v / m:.1f}' for k, v in sorted(idle.items(), key=lambda x: -x[1])))
            if split:
                print('     the blocking lists during the idle: ' + ', '.join(f'{k} {v / m:.1f}' for k, v in sorted(split.items(), key=lambda x: -x[1])))
            print('     busy by stage: ' + ', '.join(f'{k} {v / m:.1f}' for k, v in sorted(stages.items(), key=lambda x: -x[1])[:8]))
            tops = [r['top'] for r in S if 'top' in r]
            if tops:
                print(f'     the most-waited list per frame ({len(tops)} frames have one): held median {np.median([t["held"] for t in tops]):.1f} ms '
                      f'(p90 {pct([t["held"] for t in tops], 90):.1f}); its calls median {np.median([t["calls"] for t in tops]):.0f} '
                      f'(p90 {pct([t["calls"] for t in tops], 90):.0f}); its translation wall median {np.median([t["wall"] for t in tops]):.1f} '
                      f'(p90 {pct([t["wall"] for t in tops], 90):.1f}), on a processor {100 * sum(t["cpu"] for t in tops) / max(1e-9, sum(t["wall"] for t in tops)):.0f} %; '
                      f'pushed -> translated median {np.median([t["pushed_to_done"] for t in tops]):.1f}; close -> done (tail) median {np.median([t["tail"] for t in tops]):.1f}; '
                      f'queued median {np.median([t["queued"] for t in tops]):.1f}')
                print('       by queue: ' + ', '.join(f'{k} {v}' for k, v in collections.Counter(t['queue'] for t in tops).most_common())
                      + '; by recording thread: ' + ', '.join(f'{k} {v}' for k, v in collections.Counter(t['rec_thread'] for t in tops).most_common(8))
                      + '; by list kind: ' + ', '.join(f'{k} {v}' for k, v in collections.Counter(t['list_kind'] for t in tops).most_common()))
    # the once-a-second meter lines on the submitting thread ("the frame meter" stage)
    fm = np.array([r['stages'].get('the frame meter', 0.0) for r in rows])
    big = fm > 5
    print(f'\n"the frame meter" (the per-second meter lines, on the submitting thread): over 5 ms in {int(big.sum())} warm frames '
          f'(median {np.median(fm[big]) if big.any() else 0:.1f} ms there); of the frames over 50 ms {int((big & (d > 50)).sum())} '
          f'of {int((d > 50).sum())}, over 100 ms {int((big & (d > 100)).sum())} of {int((d > 100).sum())}')
    # classes of long frames: what holds the time past a usual frame
    usual = [r for r in rows if r['dur'] <= 35 and clean(r)]
    b0 = float(np.median([r['busy'] for r in usual])) if usual else 28.0
    print(f'\nCLASSES of warm frames over 50 / 100 ms (usual frames <= 35 ms: submitting thread busy median {b0:.1f} ms). '
          'Each frame goes to the largest of: its busy time past that median, its waits for a translation, the title, other.')

    def klass(r):
        tr = r['idle'].get('translate', 0.0)
        ti = sum(v for k, v in r['idle'].items() if k.startswith('title'))
        ot = sum(v for k, v in r['idle'].items() if k.startswith('other'))
        bx = max(0.0, r['busy'] - b0)
        big = max(('busy', bx), ('translate', tr), ('title', ti), ('other', ot), key=lambda x: x[1])
        if big[0] == 'busy' and r['stages'].get('the frame meter', 0.0) >= 0.5 * bx:
            return 'busy: the per-second meter lines' + (' (pipeline frame)' if not clean(r) else '')
        if big[0] != 'translate':
            return big[0] + (' (pipeline frame)' if not clean(r) else '')
        t = r.get('top')
        sp = r['tr_split']
        q = sp.get('queued for a translating thread', 0.0)
        on = sp.get('translating, on a processor', 0.0)
        off = sp.get('translating, off a processor', 0.0)
        nh = sp.get('outside its pieces', 0.0) + sp.get('nothing handed (title writing)', 0.0)
        tag = 'translate'
        if not clean(r):
            tag += ' (pipeline frame)'
        if q >= max(on, off, nh):
            return tag + ': queued for a free translating thread'
        if t and t['held'] >= 0.6 * tr:
            one = 'one list'
        else:
            one = 'several lists'
        if t and t['pieces_t']:
            one += ' (a piece over 20 ms)' if max(p[1] for p in t['pieces_t']) > 20 else ' (no piece over 20 ms)'
        if off > on:
            return f'{tag}: {one}, off a processor'
        if nh > on:
            return f'{tag}: {one}, not yet written by the title'
        return f'{tag}: {one}, on a processor'

    for lo, hi in ((50, 100), (100, 1e9)):
        R = [r for r in rows if lo < r['dur'] <= hi]
        if not R:
            continue
        C = collections.defaultdict(list)
        for r in R:
            C[klass(r)].append(r)
        print(f'  frames {lo}-{hi if hi < 1e9 else "up"} ms: {len(R)}')
        for k, S in sorted(C.items(), key=lambda kv: -len(kv[1])):
            m = len(S)
            line = (f'    {k}: {m} frames, mean {np.mean([r["dur"] for r in S]):.0f} ms; busy {np.mean([r["busy"] for r in S]):.1f}, '
                    f'waits for translation {np.mean([r["idle"].get("translate", 0) for r in S]):.1f}, title {np.mean([sum(v for kk, v in r["idle"].items() if kk.startswith("title")) for r in S]):.1f}')
            tops = [r['top'] for r in S if 'top' in r]
            if tops and k.startswith('translate'):
                line += (f'; the list held median {np.median([t["held"] for t in tops]):.1f} ms, {np.median([t["calls"] for t in tops]):.0f} calls, '
                         f'{np.median([t["pieces"] for t in tops]):.0f} pieces, translation {np.median([t["wall"] for t in tops]):.1f} ms wall / '
                         f'{np.median([t["cpu"] for t in tops]):.1f} on a processor, longest piece {np.median([max(p[1] for p in t["pieces_t"]) for t in tops]):.1f} ms, '
                         f'close -> done {np.median([t["tail"] for t in tops]):.1f}; queues ' + ','.join(f'{a}:{b}' for a, b in collections.Counter(t['queue'] for t in tops).most_common())
                         + '; recorded on ' + ','.join(f'{a}:{b}' for a, b in collections.Counter(t['rec_thread'] for t in tops).most_common(4)))
                spn = collections.Counter()
                cnt = np.zeros(8)
                nc = 0
                for t in tops:
                    spn.update(t.get('spans') or {})
                    if t.get('counts'):
                        cnt += np.array(t['counts'])
                        nc += 1
                if spn:
                    line += '; long spans in those lists a frame: ' + ', '.join(f'{a} {v / len(tops):.1f}' for a, v in spn.most_common(5))
                if nc:
                    line += '; their calls (mean): ' + ', '.join(f'{nm} {c / nc:.0f}' for nm, c in zip(PIECE_NAMES, cnt))
            if k.startswith('title') or 'not yet written' in k:
                tws = collections.Counter()
                for r in S:
                    tws.update(r.get('title_waits') or {})
                line += ('; while the line waited for the title, the title (any thread) waited for: '
                         + ', '.join(f'{a} {v / m:.1f}' for a, v in tws.most_common()))
            if k.startswith('busy'):
                st = collections.Counter()
                for r in S:
                    st.update(r['stages'])
                line += '; stages ' + ', '.join(f'{a} {v / m:.1f}' for a, v in st.most_common(5))
            print(line)

    # while the needed list was queued for a thread: what the six translating threads were doing
    for lo, hi in ((35, 50), (50, 100), (100, 1e9)):
        H = [r['top'] for r in rows if lo < r['dur'] <= hi and clean(r) and 'top' in r and r['top'].get('held_by')]
        if not H:
            continue
        kinds = collections.Counter()
        longp = collections.Counter()
        n_ = 0
        for t in H:
            for kind_, pms in t['held_by']:
                kinds[kind_] += 1
                n_ += 1
                if pms > 5:
                    longp[kind_] += 1
        print(f'  frames {lo}-{hi if hi < 1e9 else "up"} ms whose most-waited list was queued for a thread (>0.5 ms): {len(H)}; '
              f'the six threads at the middle of that stretch: ' + ', '.join(f'{k} {100 * v / n_:.0f} %' for k, v in kinds.most_common())
              + '; of the slots, inside a piece of over 5 ms: ' + ', '.join(f'{k} {100 * v / n_:.0f} %' for k, v in longp.most_common()))

    # the longest clean frames in detail
    long_clean = sorted([r for r in rows if r['dur'] > 50 and clean(r)], key=lambda r: -r['dur'])
    print(f'\n== the {min(args.detail, len(long_clean))} longest warm frames without a pipeline made (of {len(long_clean)} over 50 ms)')
    for r in long_clean[:args.detail]:
        idle = ', '.join(f'{k} {v:.0f}' for k, v in sorted(r['idle'].items(), key=lambda x: -x[1]))
        st = ', '.join(f'{k} {v:.0f}' for k, v in sorted(r['stages'].items(), key=lambda x: -x[1])[:3])
        print(f'  frame {r["frame"]} {r["dur"]:.0f} ms bits {r["bits"]} flags {r["flags"]}: busy {r["busy"]:.0f} ({st}); idle {idle}')
        if 'top' in r:
            t = r['top']
            print(f'     list {t["rec"]} held {t["held"]:.0f}: {t["queue"]}, {t["sub_lists"]} lists in its submission, recorded on {t["rec_thread"]} '
                  f'kind {t["list_kind"]}, {t["calls"]} calls in {t["pieces"]} pieces on {t["threads"]} thread(s); translation {t["wall"]:.1f} ms wall, '
                  f'{t["cpu"]:.1f} on a processor; queued {t["queued"]:.1f}; recorded over {t["recorded"]:.1f}, close -> done {t["tail"]:.1f}, pushed -> done {t["pushed_to_done"]:.1f}; '
                  f'translation left at its close {t["backlog_at_close"]:.1f} ms; entries in the line behind/beside it {t["entries_waiting"]}')
            print('       split during the idle: ' + ', '.join(f'{k} {v:.1f}' for k, v in sorted(r['tr_split'].items(), key=lambda x: -x[1])))
            big = sorted(t['pieces_t'], key=lambda p: -p[1])[:4]
            print('       longest pieces (start after begin, ms, thread, on a processor ms, calls): ' + '; '.join(str(p) for p in big))
            if t.get('counts'):
                print('       its calls: ' + ', '.join(f'{nm} {c}' for nm, c in zip(PIECE_NAMES, t['counts'])))
            if t.get('spans'):
                print('       long spans inside its pieces (ms): ' + ', '.join(f'{k} {v:.1f}' for k, v in sorted(t['spans'].items(), key=lambda x: -x[1])[:6]))
            for nm in t.get('named') or []:
                print(f'       slow piece named in the log: {nm["ms"]:.1f} ms ({nm["cpu"]:.1f} on a processor), {nm["calls"]} calls; set before it: {nm["before"][:120]}; set in it: {nm["set"][:200]}')


if __name__ == '__main__':
    main()
