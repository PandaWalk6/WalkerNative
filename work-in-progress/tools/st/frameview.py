"""frameview.py <trace-or-slice.bin> <label> <from_s> <to_s> [--min-ms M] [--threads]   (ST1, 2026-12-03; reads only)

Everything the VICTORY_CRIT_TRACE file says about a stretch of a run, thread by thread, for reading a stutter by eye
(times in seconds after the run's first present; the trace's clock is the present trace's QueryPerformanceCounter):
  presents      the frames in the stretch from the present trace (the user-visible frame times)
  submit        the submitting thread: its jobs, idle stretches (with what the line's head stood at and WHAT ENDED
                each one: the next thing the thread did, e.g. a list's unfold after its translation), its spans
                (nested), each at least M ms
  title         each title thread's events (token, present and pacing waits, pushes, lists begun / closed) and the
                gaps between them of at least M ms (time inside the title or inside our calls, which the trace
                does not name)
  translate     pieces of at least M ms (list, wall / processor ms, calls, closed, what the piece held) and the
                long spans of ours inside them (VICTORY_CRIT_PIECES)
  other         relay waits / landings, helpers' jobs and spans of other threads of at least M ms
  system        busy logical processors over the stretch (GetSystemTimes at the submitting thread's presents)
"""
import bisect
import collections
import sys

import numpy as np

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct  # noqa: E402
import stutters as su  # noqa: E402
import traceslice as ts_  # noqa: E402

K = ct.K
K.update(REF_PART=22, CARD_CLASS=23, PIECE=24)
KN = {v: k for k, v in K.items()}
JOB_KIND = ct.JOB_KIND
IDLE_REASON = ct.IDLE_REASON


def main(argv):
    path, label, a, b = argv[0], argv[1], float(argv[2]), float(argv[3])
    min_ms = float(argv[argv.index('--min-ms') + 1]) if '--min-ms' in argv else 3.0
    ev, names, meta = ct.load(path)
    ev = ev[ev['kind'] != K['TEST']]
    q0, freq = ts_.first_qpc(label)
    rate = meta['rate']
    s0 = (ev['t0'].astype(np.int64) - q0) / freq
    s1 = np.where(ev['t1'] > 0, (ev['t1'].astype(np.int64) - q0) / freq, s0)
    kind, tid, A, B, C = ev['kind'], ev['tid'], ev['a'], ev['b'], ev['c']
    tname = lambda t: names['T'].get(int(t), str(int(t)))
    sname = lambda i: names['S'].get(int(A[i]), '?')
    jobs = np.nonzero(kind == K['JOB'])[0]
    SUBMIT = collections.Counter(tid[jobs].tolist()).most_common(1)[0][0]
    title_tids = set(tid[np.isin(kind, [K['TOKEN'], K['TPRESENT'], K['SUB_PUSH'], K['LIST_BEGIN'], K['ROOM'], K['DRAIN'], K['FRAME_WAIT']])].tolist())
    chunks = np.nonzero(kind == K['CHUNK'])[0]
    thin_tids = set(tid[chunks[((B[chunks] >> 62) & 1) == 0]].tolist())
    ms = lambda x: x * 1000.0
    inwin = (s1 >= a) & (s0 <= b)

    # ---- presents
    start, times, _ = su.presents(label)
    ft = [t - start for t in times]
    print(f'=== {label} {a:.3f}..{b:.3f} s (trace {path}); submitting thread {SUBMIT} ({tname(SUBMIT)}); title threads '
          + ', '.join(f'{t} ({tname(t)})' for t in sorted(title_tids)) + f'; translating {len(thin_tids)}')
    i0, i1 = bisect.bisect_left(ft, a), bisect.bisect_right(ft, b)
    fr = [(ft[i], (ft[i] - ft[i - 1]) * 1000) for i in range(max(1, i0), i1)]
    print('presents (end s: ms): ' + ', '.join(f'{e:.3f}: {d:.0f}' for e, d in fr))

    # ---- recordings: close time, chunks
    rec_close = collections.defaultdict(list)
    for i in np.nonzero(kind == K['LIST_CLOSE'])[0]:
        rec_close[int(A[i])].append(s0[i])
    rec_begin = collections.defaultdict(list)
    for i in np.nonzero(kind == K['LIST_BEGIN'])[0]:
        rec_begin[int(A[i])].append((s0[i], int(tid[i])))
    rec_chunks = collections.defaultdict(list)
    for i in chunks:
        rec_chunks[int(A[i])].append(i)
    pieces = {}
    pi = np.nonzero(kind == K['PIECE'])[0]
    for i in pi:
        pieces.setdefault((int(tid[i]), int(A[i]) & ((1 << 63) - 1)), []).append(i)

    # submissions and their recordings (SUB_REC: a = submission, b = recording; put by the title)
    sub_of_rec = {}
    recs_of_sub = collections.defaultdict(list)
    for i in np.nonzero(kind == K['SUB_REC'])[0]:
        sub_of_rec[int(B[i])] = int(A[i])
        recs_of_sub[int(A[i])].append(int(B[i]))

    def gate_of(first_rec, t_unfold):
        """The recording of the unfolded submission whose translation ended last before the unfold: what it waited for."""
        sub = sub_of_rec.get(first_rec)
        if sub is None:
            return None
        best = None
        for r in recs_of_sub[sub]:
            cs = [i for i in rec_chunks.get(r, []) if s1[i] <= t_unfold + 0.001]
            if cs:
                e = max(s1[i] for i in cs)
                if best is None or e > best[1]:
                    best = (r, e)
        return (sub, len(recs_of_sub[sub]), best)

    def rec_story(r, until):
        cs = sorted([i for i in rec_chunks.get(r, []) if s1[i] <= until + 0.001], key=lambda i: s0[i])
        bg = [x for x in rec_begin.get(r, []) if x[0] <= until]
        cl = [x for x in rec_close.get(r, []) if x <= until + 0.001]
        if not cs:
            return f'rec {r}: no pieces seen'
        work = sum(s1[i] - s0[i] for i in cs)
        calls = sum(int(B[i]) & 0xffffffff for i in cs)
        last = cs[-1]
        thr = collections.Counter(tname(tid[i]) for i in cs)
        longest = max(cs, key=lambda i: s1[i] - s0[i])
        txt = (f'rec {r}: begun {bg[-1][0]:.3f} by {tname(bg[-1][1]) if bg else "?"}, ' if bg else f'rec {r}: ') + \
              (f'closed by the title {cl[-1]:.3f}, ' if cl else 'close not seen, ') + \
              f'last piece ended {s1[last]:.3f} ({ms(s1[last] - cl[-1]) if cl else float("nan"):.1f} ms after the close); ' \
              f'{len(cs)} pieces, {ms(work):.1f} ms of translation, {calls} calls; longest piece {ms(s1[longest] - s0[longest]):.1f} ms ' \
              f'on {tname(tid[longest])} ({s0[longest]:.3f}-{s1[longest]:.3f}); threads {dict(thr)}'
        return txt

    # ---- submitting thread
    print(f'\n--- submitting thread ({tname(SUBMIT)}): jobs, idles and spans of at least {min_ms} ms (nested by containment)')
    sub_idx = np.nonzero((tid == SUBMIT) & inwin & np.isin(kind, [K['JOB'], K['IDLE'], K['SPAN'], K['UNFOLD'], K['SENT']]))[0]
    all_sub = np.nonzero(tid == SUBMIT)[0]
    all_sub = all_sub[np.argsort(s0[all_sub], kind='stable')]
    sub_s0 = s0[all_sub]
    items = sorted(sub_idx, key=lambda i: (s0[i], -s1[i]))
    stack = []
    for i in items:
        d = ms(s1[i] - s0[i])
        while stack and s1[stack[-1]] <= s0[i] + 1e-9:
            stack.pop()
        depth = len(stack)
        if kind[i] in (K['JOB'], K['IDLE'], K['SPAN']):
            stack.append(i)
        if kind[i] == K['UNFOLD']:
            continue
        if kind[i] == K['SENT']:
            continue
        if d < min_ms:
            continue
        ind = '  ' * depth
        if kind[i] == K['JOB']:
            print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms {ind}JOB {JOB_KIND.get(int(A[i]) & 0xff, "?")} (on a processor {C[i] / rate / 1000.0:.1f} ms)')
        elif kind[i] == K['SPAN']:
            print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms {ind}{sname(i)}')
        elif kind[i] == K['IDLE']:
            reason = int(A[i]) & 0xff
            n_items = int(A[i]) >> 8
            what = int(B[i])
            # what ended it: the next events of this thread after the idle's end
            k = bisect.bisect_left(sub_s0, s1[i] - 1e-6)
            nxt = []
            for j in all_sub[k:k + 12]:
                if j == i:
                    continue
                if kind[j] == K['UNFOLD']:
                    nxt.append(f'UNFOLD rec {int(A[j])} ({int(B[j])} lists) at {s0[j]:.3f}')
                elif kind[j] == K['JOB']:
                    nxt.append(f'JOB {JOB_KIND.get(int(A[j]) & 0xff, "?")} {s0[j]:.3f}')
                elif kind[j] == K['SPAN']:
                    nxt.append(f'span "{sname(j)}" {s0[j]:.3f}')
                if len(nxt) >= 3:
                    break
            print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms {ind}IDLE head: {IDLE_REASON.get(reason, reason)} (what {what}, {n_items} in the line); then: ' + '; '.join(nxt))
            for j in all_sub[k:k + 12]:
                if kind[j] == K['UNFOLD'] and s0[j] - s1[i] < 0.005:
                    print(f'      {rec_story(int(A[j]), s0[j])}')
                    break
            if reason == 1 and what:
                print(f'      head list: {rec_story(what, s1[i])}')

    # ---- the submitting thread's idles merged (a head that stands at something the CPU may write is looked at again
    # every millisecond: `queue\behind.rs` serve(), wait_timeout(1 ms), so one long idle is many short IDLE events)
    idl = np.nonzero((tid == SUBMIT) & inwin & (kind == K['IDLE']))[0]
    idl = idl[np.argsort(s0[idl])]
    runs = []
    for i in idl:
        if runs and s0[i] - runs[-1][1] < 0.0005:
            runs[-1][1] = max(runs[-1][1], s1[i])
            runs[-1][2].append(i)
        else:
            runs.append([s0[i], s1[i], [i]])
    print(f'\n--- submitting thread: idle stretches merged (gaps under 0.5 ms joined), at least {min_ms} ms')
    for r0, r1, members in runs:
        if ms(r1 - r0) < min_ms:
            continue
        reasons = collections.Counter(IDLE_REASON.get(int(A[i]) & 0xff, '?') for i in members)
        heads = collections.Counter(int(B[i]) for i in members if int(A[i]) & 0xff == 1)
        idle_ms = sum(s1[i] - s0[i] for i in members) * 1000
        k = bisect.bisect_left(sub_s0, r1 - 1e-6)
        nxt = []
        for j in all_sub[k:k + 15]:
            if kind[j] == K['IDLE']:
                continue
            if kind[j] == K['UNFOLD']:
                nxt.append(f'UNFOLD rec {int(A[j])} ({int(B[j])} lists) at {s0[j]:.3f}')
            elif kind[j] == K['JOB']:
                nxt.append(f'JOB {JOB_KIND.get(int(A[j]) & 0xff, "?")} {s0[j]:.3f}')
            elif kind[j] == K['SPAN']:
                nxt.append(f'span "{sname(j)}" {s0[j]:.3f}')
            if len(nxt) >= 3:
                break
        print(f'  {r0:.3f}-{r1:.3f} {ms(r1 - r0):7.1f} ms  ({len(members)} idle events, {idle_ms:.1f} ms of them idle) head stood at: '
              f'{dict(reasons)}; lists not translated: {dict(heads.most_common(3))}; then: ' + '; '.join(nxt))
        for j in all_sub[k:k + 15]:
            if kind[j] == K['UNFOLD'] and s0[j] - r1 < 0.005:
                g = gate_of(int(A[j]), s0[j])
                if g and g[2]:
                    print(f'      the unfolded submission {g[0]} ({g[1]} lists): its last list translated was rec {g[2][0]} '
                          f'(ended {g[2][1]:.3f}, {ms(s0[j] - g[2][1]):.1f} ms before the unfold)')
                    print(f'      {rec_story(g[2][0], s0[j])}')
                else:
                    print(f'      {rec_story(int(A[j]), s0[j])}')
                break
        for h, _ in heads.most_common(2):
            if h:
                print(f'      head list: {rec_story(h, r1)}')

    # ---- title threads
    for t in sorted(title_tids):
        idx = np.nonzero((tid == t) & inwin)[0]
        if not len(idx):
            continue
        idx = idx[np.argsort(s0[idx], kind='stable')]
        cnt = collections.Counter(KN.get(int(kind[i]), str(kind[i])) for i in idx)
        print(f'\n--- title thread {t} ({tname(t)}): {dict(cnt)}')
        last_end = None
        last_what = None
        for i in idx:
            k_ = int(kind[i])
            d = ms(s1[i] - s0[i])
            nm = KN.get(k_, str(k_))
            if last_end is not None and ms(s0[i] - last_end) >= min_ms:
                print(f'  {last_end:.3f}-{s0[i]:.3f} {ms(s0[i] - last_end):7.1f} ms   (no event: inside the title or our calls; after {last_what}, before {nm})')
            if k_ in (K['TOKEN'], K['ROOM'], K['DRAIN'], K['FRAME_WAIT']) and d >= min_ms / 3:
                print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms   {nm}' + (f' token {int(A[i])}' if k_ == K['TOKEN'] else ''))
            elif k_ == K['TPRESENT']:
                print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms   title present (frame {int(A[i])}; waited {int(B[i]) / 1e6:.1f} ms for the previous to be sent)')
            elif k_ == K['FRAME']:
                print(f'  {s0[i]:.3f}            frame {int(A[i])} ended (A/B bits {int(B[i])})')
            last_end = max(last_end or s1[i], s1[i]) if k_ not in (K['FRAME'],) else max(last_end or s0[i], s0[i])
            last_what = nm

    # ---- translating threads
    print(f'\n--- translating threads: pieces of at least {min_ms} ms and long spans of ours in them')
    tr = np.nonzero(inwin & np.isin(tid, list(thin_tids)) & np.isin(kind, [K['CHUNK'], K['SPAN']]))[0]
    tr = tr[np.argsort(s0[tr], kind='stable')]
    for i in tr:
        d = ms(s1[i] - s0[i])
        if d < min_ms:
            continue
        if kind[i] == K['CHUNK']:
            r = int(A[i])
            cpu = C[i] / rate / 1000.0
            closed = bool(int(B[i]) >> 63)
            held = ''
            ps = pieces.get((int(tid[i]), r), [])
            after = [j for j in ps if s0[j] >= s1[i] - 1e-6 and s0[j] - s1[i] < 0.002]
            if len(after) >= 2:
                w1, w2 = int(B[after[0]]), int(B[after[1]])
                f = lambda w, k: (w >> (16 * k)) & 0xffff
                held = f' [draws {f(w1, 0)}, dispatches {f(w1, 1)}, indirect {f(w1, 2)}, pipelines set {f(w1, 3)}, tables {f(w2, 0)}, copies {f(w2, 1)}, barriers {f(w2, 2)}, other {f(w2, 3)}]'
            print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms  {tname(tid[i]):16} piece of rec {r}: {int(B[i]) & 0xffffffff} calls, on a processor {cpu:.1f} ms{" CLOSED" if closed else ""}{held}')
        else:
            print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms  {tname(tid[i]):16}   span: {sname(i)}')
    inline = np.nonzero(inwin & (kind == K['CHUNK']) & (((B >> 62) & 1) == 1))[0]
    big_inline = [i for i in inline if ms(s1[i] - s0[i]) >= min_ms]
    if big_inline:
        print('  pieces translated at the title\'s call (on title threads):')
        for i in big_inline:
            print(f'  {s0[i]:.3f}-{s1[i]:.3f} {ms(s1[i] - s0[i]):7.1f} ms  {tname(tid[i])} rec {int(A[i])}')

    # ---- other threads
    print(f'\n--- other threads: relay, helpers, spans (at least {min_ms} ms)')
    oth = np.nonzero(inwin & ~np.isin(tid, list(thin_tids | title_tids | {SUBMIT})) & np.isin(kind, [K['SPAN'], K['RELAY_WAIT'], K['RELAY_LAND'], K['WIDE_JOB'], K['JOB'], K['IDLE']]))[0]
    oth = oth[np.argsort(s0[oth], kind='stable')]
    for i in oth:
        d = ms(s1[i] - s0[i])
        if d < min_ms:
            continue
        nm = sname(i) if kind[i] == K['SPAN'] else KN.get(int(kind[i]), str(kind[i]))
        extra = f' fence {int(A[i])}' if kind[i] in (K['RELAY_WAIT'], K['RELAY_LAND']) else ''
        print(f'  {s0[i]:.3f}-{s1[i]:.3f} {d:7.1f} ms  {tname(tid[i]):18} {nm}{extra}')

    # ---- events per thread in the stretch
    print('\n--- events in the stretch by thread and kind')
    by = collections.defaultdict(collections.Counter)
    for i in np.nonzero(inwin)[0]:
        by[int(tid[i])][KN.get(int(kind[i]), str(kind[i]))] += 1
    for t, c in sorted(by.items(), key=lambda kv: -sum(kv[1].values()))[:25]:
        print(f'  {tname(t):22} {sum(c.values()):7d}  {dict(c.most_common(6))}')

    # ---- system
    sy = np.nonzero(kind == K['SYS'])[0]
    sy = sy[np.argsort(s0[sy])]
    st, idle_, all_ = s0[sy], A[sy].astype(np.float64), B[sy].astype(np.float64)
    k0, k1 = np.searchsorted(st, [a, b])
    if k1 > k0 + 1:
        print('\n--- busy logical processors between the submitting thread\'s presents:')
        out = []
        for k in range(max(1, k0), min(k1, len(st))):
            dt = (st[k] - st[k - 1]) * 1e7
            if dt > 0:
                out.append(f'{st[k]:.3f}: {((all_[k] - all_[k - 1]) - (idle_[k] - idle_[k - 1])) / dt:.1f}')
        print('  ' + ', '.join(out))


if __name__ == '__main__':
    main(sys.argv[1:])
