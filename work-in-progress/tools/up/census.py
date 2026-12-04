"""census.py <label> [--made-max N] [--skip S] (engineer U1, upload hooks): what the submitting thread still spends on
copying and discovering, from a run's own meter lines (no trace needed), over WARM windows only.

A meter line is kept when (a) it is at least --skip seconds (default 60) after the scene start (the first frame line
with >= 1000 draws, as the bench's scoring) and (b) every one-second frame line in the 6 s before it had at most
--made-max pipelines being made (default 0). Medians over the kept lines (means in brackets for the frame line).

Prints: the frame line; the submitting thread's stages ("preparing per frame"); the card-copy stage; the step meter;
the told path's cost and the ledger's drains; discovery by class (kernel askings, guard faults); the refresh classes
in front of the steps and the card stage's sends by class (VICTORY_REFCLASS=1); the pool pull; texture refreshes;
the relay (read-backs, on its own thread); the A/B phase lines (frame time per 20-s phase, warm ones marked).
"""
import argparse
import bisect
import datetime as dt
import re
import statistics as st

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--made-max', type=int, default=0)
ap.add_argument('--skip', type=float, default=60)
a = ap.parse_args()
path = f'E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log'
ansi = re.compile(r'\x1b\[[0-9;]*m')
N = r'([\d.]+)'


def ts(line):
    return dt.datetime.fromisoformat(line[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


FRAME = re.compile(N + r' fps, ' + N + r' ms/frame \(' + N + r' preparing: copies ' + N + r' ms ' + N + r' MB, textures ' + N +
                   r' ms ' + N + r' MB; ' + N + r' on the GPU; ' + N + r' copying back ' + N + r' MB\), (\d+) draws/frame, dropped (\d+) '
                   r'without a host pipeline \((\d+) being made\)')
FRAME_F = ['fps', 'ms', 'preparing', 'copies_ms', 'copies_mb', 'tex_ms', 'tex_mb', 'gpu', 'back_ms', 'back_mb', 'draws', 'dropped', 'made']

KINDS = {
    'stages': (re.compile(r'preparing per frame, the submitting thread: ' + N + r' ms asking the write watch \(' + N +
                          r' of them finding what to ask\), ' + N + r" putting the title's bytes under flights' writes, " + N +
                          r" in the lists' steps \(refreshes " + N + r' in ' + N + r' flushes of (\d+), (\d+) of them known to copy nothing'
                          r'.*?copies and fills ' + N + r'.*?\), ' + N + r' snapshots, ' + N + r" for copies in the card's memory, " + N +
                          r' sending the lists.*?ahead of these ' + N + r' waiting for the submission lock, ' + N +
                          r' planning steps done on the card, ' + N + r' waiting for flights'),
               ['asking', 'finding (drain)', 'under flights', "lists' steps", 'refreshes', 'flushes', 'refresh steps', 'known nothing',
                'copies and fills', 'snapshots', 'card copies', 'sending', 'submission lock', 'card steps planning', 'waiting for flights']),
    'card stage': (re.compile(r"copies in the card's memory per frame, the submitting thread: (\d+) calls, (\d+) copies with changes, (\d+) ranges;"
                              r'\s+gathered ' + N + r' ms, twins made ' + N + r', bytes taken ' + N + r', sends and hash passes recorded ' + N +
                              r', compare planned and recorded ' + N),
                   ['calls', 'copies changed', 'ranges', 'gathered', 'twins', 'taken (memcpy)', 'recorded', 'compare']),
    'steps': (re.compile(r'fills noted for the batch: ' + N + r' in [\d.]+ ms.*?moved ' + N + r' KB.*?host steps: ' + N + r' in ' + N +
                         r' ms \(refreshes/fills first ' + N + r'\).*?planes: ' + N + r' in ' + N + r' ms.*?preludes with card fills: ' + N + r' in ' + N +
                         r' ms.*?preludes without: ' + N + r' in ' + N + r' ms.*?the tail \(last fills, fills. check\): ' + N + r' in ' + N +
                         r' ms.*?run_deferred whole: ' + N + r' in ' + N + r' ms.*?refresh steps of host copies \(batched\): ' + N + r' in ' + N +
                         r' ms; refresh steps of title memory in place \(skipped\): ' + N + r' in ' + N + r' ms; fills noted \(ticks\): ' + N +
                         r' in ' + N + r' ms; ledger::ffx_unskip in Batch::add: ' + N + r' in ' + N + r' ms'),
              ['fills n', 'fills KB', 'host steps n', 'host steps ms', '  of it fills/refreshes flushed', 'planes n', 'planes ms',
               'preludes w/ card fills n', 'ms', 'preludes w/o n', 'ms ', 'tail n', 'tail ms', 'run_deferred n', 'run_deferred ms',
               'refresh steps n', 'refresh steps ms', 'in-place skipped n', 'in-place ms', 'fill ticks n', 'fill ticks ms', 'ffx_unskip n',
               'ffx_unskip ms']),
    'told cost': (re.compile(r'told cost \(round 19\).*?cut-outs\) ' + N + r', told::tick and feed ' + N + r", the drain's own rest \(rings, segments, wide\) " + N +
                             r', the ledger net ' + N + r", the copies' told path \([^)]*\) " + N + r', the told check ' + N + r'; in all ' + N),
                  ['outside', 'tick+feed', 'drain rest', 'net', "copies' told path", 'told check', 'all']),
    'ledger': (re.compile(r'ledger mode 1 \(0 off, 1 on, 2 verify\), \d+ frames, per frame: ' + N + r' drains; (\d+) entries taken from the rings \((\d+) a drain; (\d+) copies not pushed'
                          r'.*?' + N + r' KiB new; drains ' + N + r' ms each, ' + N + r' ms a frame.*?copies: (\d+) refreshes took, ' + N + r' views read segments, ' + N +
                          r' KiB read as told, ' + N + r' KiB of it differed.*?submitting thread in ledger code ' + N + r' ms a frame'),
               ['drains', 'ring entries', 'a drain', 'not pushed', 'KiB new', 'ms each', 'drain ms', 'refreshes took', 'views read', 'KiB read as told',
                'KiB differed', 'submit thread in ledger code ms']),
    'discovery': (re.compile(r'discovery \(round 26\).*?kernel askings ' + N + r' \(' + N + r' MiB asked\), guard faults ' + N + r', blocks made read-only ' + N +
                             r'; by class.*?wc ' + N + r'/' + N + r'/' + N + r'/' + N + r', cached GPU memory ' + N + r'/' + N + r'/' + N + r'/' + N +
                             r', own ' + N + r'/' + N + r'/' + N + r'/' + N + r', D/E holes ' + N + r'/' + N + r'/' + N + r'/' + N +
                             r', pool ' + N + r'/' + N + r'/' + N + r'/' + N + r', D/E ' + N + r'/' + N + r'/' + N + r'/' + N +
                             r', views ' + N + r'/' + N + r'/' + N + r'/' + N + r', descriptors ' + N + r'/' + N + r'/' + N + r'/' + N +
                             r', elsewhere ' + N + r'/' + N + r'/' + N + r'/' + N + r'; the nets \(not counted above\): ' + N + r' kernel askings \(' + N + r' MiB\)'),
                  ['askings', 'MiB', 'guard faults', 'blocks ro'] + [f'{c} {k}' for c in ['wc', 'cached', 'own', 'D/E holes', 'pool', 'D/E', 'views', 'descriptors', 'elsewhere']
                                                                   for k in ['ask', 'MiB', 'faults', 'blocks']] + ['nets askings', 'nets MiB']),
    'D/E tells by producer (wide)': (re.compile(r'ledger wide mode 1 \(0 off, 1 on, 2 verify\), \d+ frames, per frame: ranges told by others (\d+) \(' + N +
                                                r' KiB\), the flush helper (\d+) \(' + N + r' KiB\), the ring (\d+) \(' + N + r' KiB\), memcpy/memmove/memset (\d+) \(' + N +
                                                r' KiB\), the index builder (\d+) \(' + N + r' KiB\), the list writer (\d+) \(' + N + r' KiB\).*?segments (\d+) runs a drain \(' + N +
                                                r' KiB\), ' + N + r' ms a frame publishing; copies: (\d+) refreshes took, ' + N + r' KiB read as told, ' + N +
                                                r' KiB of it differed and went up in (\d+) runs.*?' + N + r" ms in the copies' ledger path \(all threads\), submitting thread " + N),
                                     ['others n', 'KiB', 'CLWB n', 'CLWB KiB', 'ring (alloc) n', 'ring KiB', 'memcpy n', 'memcpy KiB', 'index n', 'index KiB',
                                      'list n', 'list KiB', 'seg runs/drain', 'seg KiB/drain', 'publishing ms', 'refreshes took', 'KiB read as told', 'KiB differed',
                                      'runs up', "copies' path thread-ms", 'of it submit ms']),
    'pool submit tell': (re.compile(r'submit tell \(VICTORY_LEDGER_SUBMIT_TELL=1, round 30\), \d+ frames, mode 1.*?per frame: (\d+) pool blocks into windows \(' + N +
                                    r' KiB\).*?PUBLISHED AT SUBMIT (\d+) blocks \(' + N + r' KiB\) in ' + N + r' joined runs'),
                         ['blocks', 'KiB', 'published blocks', 'KiB', 'joined runs']),
    'views journal': (re.compile(r'told views \(VICTORY_TOLD_VIEWS=1, round 15\), per frame: on now true; 4 KiB parts noted in the journal ' + N),
                      ['4K parts noted']),
    'askings (all threads)': (re.compile(r'asking about title memory per frame, all threads: (\d+) kernel askings over (\d+) MB \(' + N + r' ms, (\d+) pages'),
                              ['askings', 'MB', 'kernel ms', '4K pages found']),
    'texture refreshes': (re.compile(r'texture refreshes per frame, all threads: ' + N + r' ms, of them ' + N + r' ms waiting.*?, ' + N + r' ms asking the write watch'),
                          ['thread-ms', 'waiting', 'asking']),
    'pool pull': (re.compile(r'pool pull \(VICTORY_POOL_PULL=1, engineer R\), per frame: (\d+) runs, ' + N + r' MiB pulled.*?in ' + N + r' submissions \(recorded in ' + N + r' ms\)'),
                  ['runs', 'MiB', 'submissions', 'recorded ms']),
    'relay (read-backs, own thread)': (re.compile(r'the relay per frame \(VICTORY_RELAY=\d\): ' + N + r' flights landed in ' + N + r' landings.*?waited ' + N +
                                                  r' ms for the card with nothing to land and ' + N + r' ms for fetches.*?was ' + N + r' ms landing in all'),
                                       ['flights', 'landings', 'idle (card)', 'fetch waits', 'landing ms']),
}
RC_STAGE = re.compile(r'refresh classes \(VICTORY_REFCLASS=1\), in front of the steps, per frame: (.*)$')
RC_CLS = re.compile(r"\[([^\]]+)\] parts ([\d.]+) \(took nothing ([\d.]+)\), ([\d.]+) thread-ms \(([\d.]+) on the submitting thread\), asked ([\d.]+) MiB, taken ([\d.]+) MiB "
                    r"\(into copies in the card's memory ([\d.]+)\), told read ([\d.]+) MiB changed ([\d.]+), whole ([\d.]+) MiB, clean looks ([\d.]+) in ([\d.]+) ms")
RC_F = ['parts', 'nothing', 'thread-ms', 'submit-ms', 'asked MiB', 'taken MiB', 'into card MiB', 'told read MiB', 'changed MiB', 'whole MiB', 'clean n', 'clean ms']
RC_CARD = re.compile(r"refresh classes \(VICTORY_REFCLASS=1\), copies in the card's memory, per frame: what changed " + N + r' ms, taken ' + N + r', recorded ' + N +
                     r', compare ' + N + r', the rest of the stage ' + N + r'; sends by class: (.*)$')
RC_SEND = re.compile(r'\[([^\]]+)\] copies ([\d.]+), runs ([\d.]+) \(([\d.]+) MiB\), word pairs ([\d.]+) \(([\d.]+) MiB\)')
ABP = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')

frames, rows, rc, cards, phases = [], {k: [] for k in KINDS}, [], [], []
scene = None
with open(path, encoding='utf-8', errors='replace') as fh:
    for line in fh:
        line = ansi.sub('', line)
        if len(line) < 27 or line[4] != '-':
            continue
        m = FRAME.search(line)
        if m:
            t = ts(line)
            v = [float(x) for x in m.groups()]
            frames.append((t, v))
            if scene is None and v[10] >= 1000:
                scene = t
            continue
        if 'refresh classes' in line:
            m = RC_STAGE.search(line)
            if m:
                rc.append((ts(line), {c.group(1): [float(x) for x in c.groups()[1:]] for c in RC_CLS.finditer(m.group(1))}))
                continue
            m = RC_CARD.search(line)
            if m:
                cards.append((ts(line), [float(x) for x in m.groups()[:5]], {c.group(1): [float(x) for x in c.groups()[1:]] for c in RC_SEND.finditer(m.group(6))}))
                continue
        m = ABP.search(line)
        if m:
            phases.append((ts(line), [float(x) for x in m.groups()]))
            continue
        for k, (rx, _) in KINDS.items():
            m = rx.search(line)
            if m:
                rows[k].append((ts(line), [float(x) for x in m.groups()]))
                break

if scene is None:
    raise SystemExit('no scene (no frame line with 1000 draws)')
ft = [t for t, _ in frames]


def warm(t, span=6.0):
    if t < scene + a.skip:
        return False
    i, j = bisect.bisect_left(ft, t - span), bisect.bisect_right(ft, t)
    return j > i and all(frames[k][1][12] <= a.made_max for k in range(i, j))


def med(vals):
    return st.median(vals) if vals else float('nan')


wf = [v for t, v in frames if warm(t, 0.5)]
allf = [v for t, v in frames if t >= scene + a.skip]
print(f'{a.label}: scene at {dt.datetime.fromtimestamp(scene, dt.timezone.utc):%H:%M:%S} UTC; frame lines after +{a.skip:.0f} s: {len(allf)}, warm (<= {a.made_max} being made): {len(wf)}')
if wf:
    print('FRAME LINE (warm 1-s lines): median [mean]')
    for i, n in enumerate(FRAME_F):
        print(f'  {n:12} {med([v[i] for v in wf]):8.2f} [{st.mean(v[i] for v in wf):8.2f}]')
for k, (_, names) in KINDS.items():
    vs = [v for t, v in rows[k] if warm(t)]
    print(f'\n{k.upper()} ({len(vs)} warm lines of {len(rows[k])}): median')
    if not vs:
        continue
    print('  ' + '; '.join(f'{n} {med([v[i] for v in vs]):.2f}' for i, n in enumerate(names) if i < len(vs[0])))
rcw = [w for t, w in rc if warm(t)]
if rcw:
    n = len(rcw)
    classes = sorted({c for w in rcw for c in w}, key=lambda c: -sum(w.get(c, [0] * 12)[2] for w in rcw))
    print(f'\nREFRESH CLASSES in front of the steps ({n} warm 1-s lines of {len(rc)}): mean a frame')
    print('  class' + ' ' * 34 + ' | '.join(RC_F))
    for c in classes:
        g = [sum(w.get(c, [0] * 12)[i] for w in rcw) / n for i in range(12)]
        print(f'  {c:38} ' + ' | '.join(f'{x:.2f}' for x in g))
cw = [(p, s) for t, p, s in cards if warm(t)]
if cw:
    n = len(cw)
    p = [sum(x[0][i] for x in cw) / n for i in range(5)]
    print(f"\nCARD STAGE by part ({n} warm 1-s lines): what changed {p[0]:.2f} ms, taken {p[1]:.2f}, recorded {p[2]:.2f}, compare {p[3]:.2f}, the stage {p[4]:.2f}")
    classes = sorted({c for x in cw for c in x[1]}, key=lambda c: -sum(x[1].get(c, [0] * 5)[2] for x in cw))
    for c in classes:
        g = [sum(x[1].get(c, [0] * 5)[i] for x in cw) / n for i in range(5)]
        print(f'  sends {c:38} copies {g[0]:6.1f} runs {g[1]:6.0f} ({g[2]:6.2f} MiB) word pairs {g[3]:7.0f} ({g[4]:.3f} MiB)')
if phases:
    print('\nA/B PHASES (20 s): phase, frames, mean, median, p90, draws, warm?')
    for t, v in phases:
        print(f'  {int(v[0]):3d} {int(v[2]):5d} {v[3]:6.1f} {v[4]:6.1f} {v[5]:6.1f} {int(v[6]):5d} {"warm" if warm(t, 20.0) else "-"}')
    wp = [v for t, v in phases if warm(t, 20.0)]
    if wp:
        print(f'  warm phases: {len(wp)}; median of phase medians {med([v[4] for v in wp]):.1f} ms, of means {med([v[3] for v in wp]):.1f}, draws {med([v[6] for v in wp]):.0f}')
