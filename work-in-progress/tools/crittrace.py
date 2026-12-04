"""crittrace.py <label|path-to-crit.bin> [--skip S] [--until S] [--bits B] [--max-ms M] [--min-calls N] [--json out]

Reads a VICTORY_CRIT_TRACE file (serial-stages investigation, `fault-sites\\serial-stages.md`) and walks the
critical path backwards from each present (the submitting thread's end of the Present job) to the one before:
every moment of the frame is given to one cause:

  title      the title's own work (recording, its threads), its frame pacing
  translate  a list being translated (the long pole), a piece queued for a free translating thread
  submit     the submitting thread's own work, by its innermost span ("submit: ..." stages and what nests in them)
  card       the card running what was sent, the relay landing it, the host's Present, fence waits
  wake       a thread released but not yet running (ready, not on a processor)

and summarises over the frames: shares, the longest list against the mean, the submitting thread's work by phase,
on-processor time against wall time, and the system's busy processors.
"""
import argparse
import bisect
import collections
import json
import os
import sys

import numpy as np

DT = np.dtype([('t0', '<u8'), ('t1', '<u8'), ('a', '<u8'), ('b', '<u8'), ('c', '<u8'), ('tid', '<u4'), ('kind', '<u2'), ('pad', '<u2')])
K = dict(WIDE_JOB=21, TEST=0, LIST_BEGIN=1, LIST_CLOSE=2, HAND=3, SUB_PUSH=4, SUB_REC=5, TPRESENT=6, ROOM=7, DRAIN=8, FRAME_WAIT=9,
         TOKEN=10, TOLD=11, FRAME=12, CHUNK=20, IDLE=30, JOB=32, UNFOLD=34, SPAN=35, SENT=36, SYS=37, RELAY_WAIT=40,
         RELAY_LAND=41, MARK=50)
JOB_KIND = {1: 'run', 2: 'joined', 3: 'present', 4: 'signal', 5: 'wait'}
IDLE_REASON = {0: 'empty line', 1: 'lists not translated', 2: 'fence wait', 3: 'value wait', 4: 'run at head',
               5: 'other', 6: 'present at head', 7: 'signal at head'}
RUNS = 'E:/crash/victory-scarlett-5080-runs'
EPS = 0.03  # ms: closer than this counts as "at once"


def load(path):
    names = {'S': {}, 'T': {}, 'K': {}}
    meta = {}
    with open(path + '.names.txt', encoding='utf-8', errors='replace') as f:
        for line in f:
            p = line.rstrip('\n').split('\t')
            if p[0] == 'F':
                meta['freq'], meta['rate'] = int(p[1]), float(p[2])
            elif p[0] == 'C':
                meta['emit_ns'], meta['cycles_ns'] = float(p[2]), float(p[4])
            elif p[0] == 'S':
                names['S'][int(p[1], 16)] = p[3]
            elif p[0] == 'T':
                names['T'][int(p[1])] = p[2]
    raw = np.fromfile(path, dtype=np.uint8)
    n = (len(raw) - 8) // DT.itemsize
    ev = np.frombuffer(raw[8:8 + n * DT.itemsize].tobytes(), dtype=DT)
    return ev, names, meta


class Segs:
    """Non-overlapping labelled segments of one thread, innermost label wins; lookup by time."""

    def __init__(self, items):
        # items: (t0, t1, label, depth) - depth larger = more inner
        pts = []
        for i, (a, b, lab, d) in enumerate(items):
            if b > a:
                pts.append((a, 1, d, i))
                pts.append((b, 0, d, i))
        pts.sort(key=lambda x: (x[0], x[1]))
        active = {}
        out = []
        last = None
        for t, kind, d, i in pts:
            if last is not None and t > last and active:
                top = max(active.items(), key=lambda kv: (kv[1][0], kv[1][1]))[0]
                lab = items[top][2]
                if out and out[-1][2] == lab and abs(out[-1][1] - last) < 1e-9:
                    out[-1][1] = t
                else:
                    out.append([last, t, lab])
            if kind == 1:
                active[i] = (d, items[i][0])
            else:
                active.pop(i, None)
            last = t
        self.s = [o[0] for o in out]
        self.e = [o[1] for o in out]
        self.l = [o[2] for o in out]

    def at(self, t):
        """The segment containing the instant just before t (index or -1)."""
        i = bisect.bisect_left(self.s, t) - 1
        if i >= 0 and self.e[i] >= t - 1e-9 and self.s[i] < t:
            return i
        return -1

    def prev_end(self, t):
        """Index of the last segment ending at or before t."""
        i = bisect.bisect_right(self.e, t + 1e-9) - 1
        return i


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('run')
    ap.add_argument('--skip', type=float, default=0, help='seconds of the trace left out at its start')
    ap.add_argument('--until', type=float, default=1e9)
    ap.add_argument('--bits', type=int, default=None, help='only frames of this A/B phase bits')
    ap.add_argument('--max-ms', type=float, default=150)
    ap.add_argument('--min-calls', type=float, default=20000, help='frames with fewer translated list calls are left out (menus, loading)')
    ap.add_argument('--json')
    ap.add_argument('--frames', type=int, default=0, help='print this many frames walked, in full')
    args = ap.parse_args()
    path = args.run
    if not os.path.exists(path):
        path = f'{RUNS}/serial-traces/{args.run}.bin'
    ev, names, meta = load(path)
    freq, rate = meta['freq'], meta['rate']
    ev = ev[ev['kind'] != K['TEST']]
    T0 = int(ev['t0'][0])
    ms = lambda t: (t.astype(np.float64) - T0) * 1000.0 / freq
    t0 = ms(ev['t0'])
    t1 = np.where(ev['t1'] > 0, ms(ev['t1']), t0)
    kind, tid, A, B, C = ev['kind'], ev['tid'], ev['a'], ev['b'], ev['c']

    def sel(k):
        return np.nonzero(kind == K[k])[0]

    jobs = sel('JOB')
    if len(jobs) == 0:
        sys.exit('no submit jobs in the trace')
    SUBMIT = collections.Counter(tid[jobs].tolist()).most_common(1)[0][0]
    chunks = sel('CHUNK')
    thin_tids = set(tid[chunks[(B[chunks] >> 62) & 1 == 0]].tolist())
    relay_tids = set(tid[np.concatenate([sel('RELAY_WAIT'), sel('RELAY_LAND')])].tolist())
    render_tids = set(tid[sel('TOKEN')].tolist())

    # ---- the submitting thread: jobs, idles, spans -> labelled segments
    items = []
    for i in jobs:
        if tid[i] != SUBMIT:
            continue
        items.append((t0[i], t1[i], 'submit: job ' + JOB_KIND.get(int(A[i]) & 0xff, '?') + ' (outside spans)', 1))
    idles = [i for i in sel('IDLE') if tid[i] == SUBMIT]
    for i in idles:
        items.append((t0[i], t1[i], ('IDLE', int(i)), 1))
    for i in sel('SPAN'):
        if tid[i] != SUBMIT:
            continue
        items.append((t0[i], t1[i], 'submit: ' + names['S'].get(int(A[i]), '?').replace('submit: ', ''), 2 + 0))
    # spans nest: deeper ones start later and end earlier; use start time as the tie-break (later start = inner)
    sub = Segs(items)
    # the stage layer: each span's ancestor right under the job's own span ("the line: ..."), i.e. the "submit: ..."
    # stage it belongs to; segments of it give the phase of any moment of the submitting thread
    sp = sorted([i for i in sel('SPAN') if tid[i] == SUBMIT], key=lambda i: (t0[i], -t1[i]))
    stack, stage_items = [], []
    for i in sp:
        while stack and t1[stack[-1]] <= t0[i] + 1e-9:
            stack.pop()
        nm = names['S'].get(int(A[i]), '?')
        if len(stack) == 0 and not nm.startswith('the line:'):
            stage_items.append((t0[i], t1[i], 'stage: ' + nm.replace('submit: ', ''), 2))
        elif len(stack) == 1:
            stage_items.append((t0[i], t1[i], 'stage: ' + nm.replace('submit: ', ''), 2))
        stack.append(i)
    for i in jobs:
        if tid[i] == SUBMIT:
            stage_items.append((t0[i], t1[i], 'stage: job ' + JOB_KIND.get(int(A[i]) & 0xff, '?') + ' (outside stages)', 1))
    stage = Segs(stage_items)

    # presents (frame boundaries) on the submitting thread
    pres = [i for i in jobs if tid[i] == SUBMIT and (int(A[i]) & 0xff) == 3]
    pres.sort(key=lambda i: t1[i])
    F = [(t1[i], int(B[i]), i) for i in pres]

    # A/B bits per title frame
    bits_of = {}
    for i in sel('FRAME'):
        bits_of[int(A[i])] = int(B[i])
    marks = sel('MARK')

    # recordings: chunks, hands, close, submission
    rec_chunks = collections.defaultdict(list)
    for i in chunks:
        rec_chunks[int(A[i])].append(i)
    for r in rec_chunks:
        rec_chunks[r].sort(key=lambda i: t0[i])
    rec_hands = collections.defaultdict(list)
    for i in sel('HAND'):
        rec_hands[int(A[i])].append(i)
    rec_close = {}
    for i in sel('LIST_CLOSE'):
        rec_close[int(A[i])] = t0[i]
    rec_begin = {}
    for i in sel('LIST_BEGIN'):
        rec_begin[int(A[i])] = (t0[i], int(tid[i]))
    rec_done = {}
    for r, cs in rec_chunks.items():
        for i in cs:
            if B[i] >> 63:
                rec_done[r] = (t1[i], i)

    # title pushes (submissions and presents put in the line)
    push_t = sorted([t0[i] for i in sel('SUB_PUSH')] + [t0[i] for i in sel('TPRESENT')])
    # title releases: waits on us / the card that ended
    rel = []  # (end, kind, index)
    for k in ('TOKEN', 'TPRESENT', 'ROOM', 'DRAIN', 'FRAME_WAIT'):
        for i in sel(k):
            wait = (t1[i] - t0[i]) if k != 'TPRESENT' else int(B[i]) / 1e6
            if wait > EPS:
                rel.append((t1[i], k, int(i)))
    rel.sort()
    rel_t = [r[0] for r in rel]
    # tells (title told a value), sends, relay
    ours = {t for t, nm in names['T'].items() if nm.startswith('victory')} | {SUBMIT} | relay_tids
    told = np.array([i for i in sel('TOLD') if int(tid[i]) in ours], dtype=np.int64)
    told_t = t0[told] if len(told) else np.array([])
    sent = sel('SENT')
    sent_by_fence = {}
    for i in sent:
        sent_by_fence[int(A[i]) & ((1 << 63) - 1)] = i
    rwaits = sorted(sel('RELAY_WAIT'), key=lambda i: t1[i])
    rwait_end = [t1[i] for i in rwaits]
    rlands = sorted(sel('RELAY_LAND'), key=lambda i: t0[i])
    rland_s = [t0[i] for i in rlands]

    # the submitting thread's jobs, for on-processor shares of critical segments
    sjobs = sorted([i for i in jobs if tid[i] == SUBMIT], key=lambda i: t0[i])
    sjob_s = [t0[i] for i in sjobs]

    def cpu_ratio_submit(a, b):
        k = bisect.bisect_right(sjob_s, (a + b) / 2) - 1
        if k >= 0:
            i = sjobs[k]
            if t1[i] >= (a + b) / 2 and t1[i] > t0[i]:
                return min(1.0, C[i] / rate / 1000.0 / (t1[i] - t0[i]))
        return float('nan')

    def walk(t_end, t_stop, trace=None):
        """Critical path from t_end back to t_stop: {cause: ms}, {recording: ms}."""
        out = collections.defaultdict(float)
        recs = collections.defaultdict(float)
        where = ('submit', None)
        t = t_end
        guard = 0

        def give(cause, a, b, rec=None):
            a = max(a, t_stop)
            if b > a:
                out[cause] += b - a
                if rec is not None:
                    recs[rec] += b - a
                if cause.startswith('submit:'):
                    # the stage (phase) this piece of the submitting thread's time belongs to
                    q = a
                    while q < b - 1e-9:
                        js = stage.at(q + 1e-6)
                        if js < 0:
                            out['@stage: line bookkeeping'] += b - q
                            break
                        e_ = min(b, stage.e[js])
                        out['@' + stage.l[js]] += e_ - q
                        q = e_
                    r_ = cpu_ratio_submit(a, b)
                    if r_ == r_:
                        out['__sub_cpu'] += (b - a) * r_
                        out['__sub_timed'] += b - a
                if trace is not None:
                    trace.append((round(a, 3), round(b, 3), cause, rec))

        while t > t_stop + 1e-6 and guard < 100000:
            guard += 1
            kind_, x = where
            if kind_ == 'submit':
                j = sub.at(t)
                if j < 0:
                    # between segments: the line's own bookkeeping on our thread
                    k = sub.prev_end(t)
                    s = sub.e[k] if k >= 0 else t_stop
                    give('submit: line bookkeeping', s, t)
                    t = s
                    continue
                lab = sub.l[j]
                s = max(sub.s[j], t_stop)
                if isinstance(lab, tuple):  # idle
                    i = lab[1]
                    reason = int(A[i]) & 0xff
                    what = int(B[i])
                    if reason == 1 and what in rec_done and rec_done[what][0] <= t + EPS:
                        td = rec_done[what][0]
                        if td >= s:
                            give('wake: submitting thread after translation', td, t)
                            t = td
                            where = ('rec', what)
                            continue
                        give('wake: submitting thread after translation', s, t)
                        t = s
                        continue
                    if reason == 1:
                        give('translate: list not translated (pending)', s, t)
                        t = s
                        continue
                    if reason == 0:
                        k = bisect.bisect_right(push_t, t + EPS) - 1
                        if k >= 0 and push_t[k] >= s - EPS:
                            tp = min(push_t[k], t)
                            give('wake: submitting thread after the title put work in the line', tp, t)
                            t = tp
                            where = ('title', None)
                            continue
                        give('title: nothing in the line', s, t)
                        t = s
                        where = ('title', None)
                        continue
                    give('card: ' + IDLE_REASON.get(reason, 'idle'), s, t)
                    t = s
                    continue
                give(lab, s, t)
                t = s
                continue
            if kind_ == 'rec':
                r = x
                cs = rec_chunks.get(r, [])
                # the piece running at t (or the last that ended by t)
                k = -1
                for q in range(len(cs) - 1, -1, -1):
                    if t0[cs[q]] < t - 1e-9:
                        k = q
                        break
                if k < 0:
                    where = ('title', None)
                    continue
                i = cs[k]
                if t1[i] < t - EPS:
                    # between pieces: was the piece handed late (title) or waiting for a thread?
                    give('translate: list waiting between pieces', t1[i], t, r)
                    t = t1[i]
                    continue
                cb = t0[i]
                if t1[i] > cb and not (B[i] >> 62) & 1:
                    out['__thin_cpu'] += (t - max(cb, t_stop)) * min(1.0, C[i] / rate / 1000.0 / (t1[i] - cb))
                    out['__thin_timed'] += t - max(cb, t_stop)
                give('translate: a list being translated', cb, t, r)
                t = cb
                if t <= t_stop:
                    break
                # what it began after
                if k > 0 and cb - t1[cs[k - 1]] < EPS and tid[cs[k - 1]] == tid[i]:
                    continue  # the same thread went on with the next piece
                hands = rec_hands.get(r, [])
                hts = [t0[h] for h in hands if t0[h] <= cb + 1e-9]
                h = max(hts) if hts else None
                if h is None:
                    where = ('title', None)
                    continue
                prev_end = t1[cs[k - 1]] if k > 0 else -1e18
                ready_at = max(h, prev_end)
                if cb - ready_at > EPS:
                    give('translate: queued for a free translating thread', ready_at, cb, r)
                    t = ready_at
                if ready_at == h:
                    where = ('title', ('recording', r))
                else:
                    give('translate: list waiting between pieces', ready_at, t, r)
                    t = ready_at
                continue
            if kind_ == 'title':
                k = bisect.bisect_right(rel_t, t + 1e-9) - 1
                if k < 0 or rel[k][0] <= t_stop:
                    give('title: work', t_stop, t)
                    t = t_stop
                    break
                end, rk, i = rel[k]
                give('title: work', end, t)
                t = end
                if t <= t_stop:
                    break
                if rk == 'FRAME_WAIT':
                    give('title: frame pacing wait', t0[i], t)
                    t = t0[i]
                    continue
                if rk == 'TOKEN':
                    # what told it: the last tell before the wait ended
                    q = bisect.bisect_right(told_t, t + 1e-9) - 1
                    if q >= 0 and told_t[q] >= t0[i] - EPS:
                        tt = told_t[q]
                        give('wake: title after its GPU token was told', tt, t)
                        t = tt
                        who = int(tid[told[q]])
                        if who in relay_tids:
                            where = ('relay', None)
                        elif who == SUBMIT:
                            where = ('submit', None)
                        else:
                            where = ('card', None)
                        continue
                    give('card: title waits for GPU token (teller not seen)', t0[i], t)
                    t = t0[i]
                    continue
                # a present / room / drain wait released by the submitting thread
                where = ('submit', None)
                continue
            if kind_ == 'relay':
                q = bisect.bisect_right(rland_s, t + 1e-9) - 1
                if q < 0:
                    where = ('card', None)
                    continue
                li = rlands[q]
                l0 = t0[li]
                give('card: relay landing (copy back, tells)', l0, t)
                t = l0
                # the card reached the landing's flights: the relay's wait just before
                w = bisect.bisect_right(rwait_end, t + EPS) - 1
                fence = int(A[li])
                si = sent_by_fence.get(fence)
                if w >= 0 and rwait_end[w] >= t - 0.5:
                    we = rwait_end[w]
                    give('wake: relay after the card', we, t)
                    t = we
                if si is not None and t1[si] < t:
                    give('card: running what was sent', t1[si], t)
                    t = t1[si]
                    where = ('submit', None)
                    continue
                where = ('card', None)
                continue
            if kind_ == 'card':
                give('card: other', t_stop, t)
                t = t_stop
                break
        return out, recs

    # ---- frames
    rows = []
    walked = 0
    # translated list calls by the end of each piece, to leave out non-gameplay frames before walking them
    _ce = np.sort(t1[chunks]) if len(chunks) else np.array([])
    _cc = np.cumsum((B[chunks] & 0xffffffff)[np.argsort(t1[chunks])].astype(np.float64)) if len(chunks) else np.array([])

    def calls_in(ts, te):
        if not len(_ce):
            return 0.0
        a_, b_ = np.searchsorted(_ce, [ts, te], side='right')
        return float((_cc[b_ - 1] if b_ > 0 else 0.0) - (_cc[a_ - 1] if a_ > 0 else 0.0))

    for n in range(1, len(F)):
        te, frame, pi = F[n]
        ts = F[n - 1][0]
        dur = te - ts
        if te / 1000 < args.skip or te / 1000 > args.until or dur > args.max_ms or dur <= 0:
            continue
        b = bits_of.get(frame, bits_of.get(frame - 1, 0))
        if args.bits is not None and b != args.bits:
            continue
        if calls_in(ts, te) < args.min_calls:
            continue
        tr = [] if walked < args.frames else None
        out, recs = walk(te, ts, tr)
        if tr is not None:
            walked += 1
            print(f'--- frame {frame} {dur:.2f} ms')
            for seg in reversed(tr):
                print('   ', seg)
        rows.append(dict(frame=frame, ts=ts, te=te, dur=dur, bits=b, causes=dict(out), recs=dict(recs)))

    # per-frame side statistics: translation work, submit cycles, title waits, system busy
    def in_frame(idx, ts, te):
        tt = t1[idx]
        return idx[(tt > ts) & (tt <= te)]

    fs = np.array([r['ts'] for r in rows])
    fe = np.array([r['te'] for r in rows])
    order_c = np.argsort(t1[chunks])
    ch_sorted = chunks[order_c]
    ch_end = t1[ch_sorted]
    sysv = sel('SYS')
    sys_t, sys_idle, sys_all = t0[sysv], A[sysv].astype(np.float64), B[sysv].astype(np.float64)
    tok = sel('TOKEN')
    tpr = sel('TPRESENT')
    fw = sel('FRAME_WAIT')
    sub_jobs = np.array([i for i in jobs if tid[i] == SUBMIT])
    wj = sel('WIDE_JOB')
    wj = wj[np.argsort(t1[wj])] if len(wj) else wj
    wj_end = t1[wj] if len(wj) else np.array([])
    sub_idle = np.array(idles)
    for r in rows:
        ts, te = r['ts'], r['te']
        a, b = bisect.bisect_right(ch_end, ts), bisect.bisect_right(ch_end, te)
        cs = ch_sorted[a:b]
        thin = cs[(B[cs] >> 62) & 1 == 0]
        r['thin_wall'] = float(np.sum(t1[thin] - t0[thin]))
        r['thin_cpu'] = float(np.sum(C[thin]) / rate / 1000.0)
        r['calls'] = float(np.sum(B[cs] & 0xffffffff))
        # per-list translation (pieces ending in the frame, by recording)
        per = collections.defaultdict(float)
        for i in thin:
            per[int(A[i])] += t1[i] - t0[i]
        r['lists'] = len(per)
        r['list_max'] = max(per.values()) if per else 0.0
        r['list_mean'] = float(np.mean(list(per.values()))) if per else 0.0
        jj = sub_jobs[(t1[sub_jobs] > ts) & (t1[sub_jobs] <= te)]
        r['sub_jobs_wall'] = float(np.sum(t1[jj] - t0[jj]))
        r['sub_jobs_cpu'] = float(np.sum(C[jj]) / rate / 1000.0)
        ii = sub_idle[(t1[sub_idle] > ts) & (t1[sub_idle] <= te)] if len(sub_idle) else sub_idle
        r['sub_idle'] = float(np.sum(t1[ii] - t0[ii])) if len(ii) else 0.0
        idle_by = collections.defaultdict(float)
        for i in ii:
            idle_by[IDLE_REASON.get(int(A[i]) & 0xff, '?')] += t1[i] - t0[i]
        r['sub_idle_by'] = dict(idle_by)
        if len(wj):
            a_, b_ = np.searchsorted(wj_end, [ts, te])
            w = wj[a_:b_]
            r['wide_wall'] = float(np.sum(t1[w] - t0[w]))
            r['wide_cpu'] = float(np.sum(C[w]) / rate / 1000.0)
            r['wide_jobs'] = len(w)
        k = tok[(t1[tok] > ts) & (t1[tok] <= te)]
        r['token_wait'] = float(np.sum(t1[k] - t0[k]))
        k = tpr[(t1[tpr] > ts) & (t1[tpr] <= te)]
        r['present_wait'] = float(np.sum(B[k]) / 1e6)
        k = fw[(t1[fw] > ts) & (t1[fw] <= te)]
        r['pacing_wait'] = float(np.sum(t1[k] - t0[k]))
        q = np.searchsorted(sys_t, [ts, te])
        if q[1] > q[0] and q[0] > 0:
            i0, i1 = q[0] - 1, q[1] - 1
            dall = sys_all[i1] - sys_all[i0]
            didle = sys_idle[i1] - sys_idle[i0]
            dt = (sys_t[i1] - sys_t[i0]) * 1e4  # 100 ns units
            r['busy_cpus'] = float((dall - didle) / dt) if dt > 0 else float('nan')
        else:
            r['busy_cpus'] = float('nan')
    keep = [r for r in rows if r['calls'] >= args.min_calls]
    print(f'{path}: {len(F)} presents traced, {len(rows)} frames walked, {len(keep)} kept (>= {args.min_calls:.0f} list calls, <= {args.max_ms} ms)')
    print(f'trace cost (measured at start): an event {meta.get("emit_ns", 0):.0f} ns, a cycle count {meta.get("cycles_ns", 0):.0f} ns')
    if not keep:
        return
    report(keep, ev, SUBMIT, t0, t1, kind, tid, names, meta, args)


GROUPS = [
    ('title', lambda c: c.startswith('title:')),
    ('translate', lambda c: c.startswith('translate:')),
    ('submit', lambda c: c.startswith('submit:')),
    ('card/present', lambda c: c.startswith('card:') or 'host\'s Present' in c),
    ('wake (ready, not running)', lambda c: c.startswith('wake:')),
]


def group_of(c):
    if "host's Present" in c or 'the frame meter' in c:
        return 'card/present'
    for g, f in GROUPS:
        if f(c):
            return g
    return 'other'


def report(rows, ev, SUBMIT, t0, t1, kind, tid, names, meta, args):
    n = len(rows)
    durs = np.array([r['dur'] for r in rows])
    print(f'frames {n}: mean {durs.mean():.2f} ms, median {np.median(durs):.2f}, p90 {np.percentile(durs, 90):.2f}; '
          f'list calls a frame {np.mean([r["calls"] for r in rows]):.0f}')
    tot = collections.defaultdict(float)
    hid = collections.defaultdict(float)
    for r in rows:
        for c, v in r['causes'].items():
            if c.startswith('__') or c.startswith('@'):
                hid[c] += v
            else:
                tot[c] += v
    grand = sum(tot.values())
    g = collections.defaultdict(float)
    for c, v in tot.items():
        g[group_of(c)] += v
    print('\nCRITICAL PATH by group (share of frame time; ms a frame):')
    for k, v in sorted(g.items(), key=lambda kv: -kv[1]):
        print(f'  {k:30} {100 * v / grand:5.1f} %  {v / n:6.2f} ms')
    print('\nCRITICAL PATH by cause (>= 0.05 ms a frame):')
    for c, v in sorted(tot.items(), key=lambda kv: -kv[1]):
        if v / n >= 0.05:
            print(f'  {100 * v / grand:5.1f} %  {v / n:6.2f} ms  [{group_of(c)}] {c}')
    st = {k[len('@stage: '):]: v for k, v in hid.items() if k.startswith('@')}
    if st:
        sall = sum(st.values())
        print('\nSUBMITTING THREAD ON THE PATH, by stage (ms a frame; share of the frame):')
        for k, v in sorted(st.items(), key=lambda kv: -kv[1]):
            if v / n >= 0.05:
                print(f'  {v / n:6.2f} ms  {100 * v / grand:5.1f} %  {k}')
    if hid.get('__sub_timed'):
        print(f"\n  submitting thread on the path: {hid['__sub_timed'] / n:.2f} ms a frame, on a processor {100 * hid['__sub_cpu'] / hid['__sub_timed']:.0f} %"
              f" (the rest: waits inside its jobs, or ready and not run)")
    if hid.get('__thin_timed'):
        print(f"  translation on the path: {hid['__thin_timed'] / n:.2f} ms a frame, on a processor {100 * hid['__thin_cpu'] / hid['__thin_timed']:.0f} %")
    # longest list
    crit_list = [max(r['recs'].values()) if r['recs'] else 0.0 for r in rows]
    print('\nTRANSLATION: per frame, lists translated {:.0f}; THIN wall {:.1f} thread-ms, on a processor {:.1f} ({:.0f} %); '
          'longest list {:.2f} ms vs mean list {:.3f} ms; the most critical-path time any ONE list held: mean {:.2f} ms, p90 {:.2f}'.format(
              np.mean([r['lists'] for r in rows]), np.mean([r['thin_wall'] for r in rows]), np.mean([r['thin_cpu'] for r in rows]),
              100 * np.sum([r['thin_cpu'] for r in rows]) / max(1e-9, np.sum([r['thin_wall'] for r in rows])),
              np.mean([r['list_max'] for r in rows]), np.mean([r['list_mean'] for r in rows]), np.mean(crit_list), np.percentile(crit_list, 90)))
    print('SUBMIT THREAD: per frame, jobs {:.2f} ms wall, {:.2f} on a processor ({:.0f} %); idle {:.2f} ms: {}'.format(
        np.mean([r['sub_jobs_wall'] for r in rows]), np.mean([r['sub_jobs_cpu'] for r in rows]),
        100 * np.sum([r['sub_jobs_cpu'] for r in rows]) / max(1e-9, np.sum([r['sub_jobs_wall'] for r in rows])),
        np.mean([r['sub_idle'] for r in rows]),
        ', '.join(f'{k} {v / n:.2f}' for k, v in sorted(collections.Counter({k: sum(r['sub_idle_by'].get(k, 0) for r in rows) for k in IDLE_REASON.values()}).items(), key=lambda kv: -kv[1]) if v > 0)))
    if 'wide_wall' in rows[0]:
        print('WIDE HELPERS: per frame, {:.0f} jobs, {:.2f} thread-ms wall, {:.2f} on a processor ({:.0f} %)'.format(
            np.mean([r.get('wide_jobs', 0) for r in rows]), np.mean([r.get('wide_wall', 0) for r in rows]), np.mean([r.get('wide_cpu', 0) for r in rows]),
            100 * np.sum([r.get('wide_cpu', 0) for r in rows]) / max(1e-9, np.sum([r.get('wide_wall', 0) for r in rows]))))
    print('TITLE WAITS: per frame, token wait {:.2f} ms, present wait {:.2f} ms, pacing wait {:.2f} ms'.format(
        np.mean([r['token_wait'] for r in rows]), np.mean([r['present_wait'] for r in rows]), np.mean([r['pacing_wait'] for r in rows])))
    bc = [r['busy_cpus'] for r in rows if r['busy_cpus'] == r['busy_cpus']]
    if bc:
        print(f'SYSTEM: busy logical processors {np.mean(bc):.1f} of 16 (median {np.median(bc):.1f})')
    # trace cost: events a frame by thread role
    span_s = t0[0]
    if args.json:
        with open(args.json, 'w') as f:
            json.dump(dict(rows=rows, total={k: v / n for k, v in tot.items()}, groups={k: v / n for k, v in g.items()}), f)


if __name__ == '__main__':
    main()
