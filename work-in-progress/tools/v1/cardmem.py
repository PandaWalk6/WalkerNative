"""cardmem.py (engineer V1, lane "card memory"): what is on the card over a run, from the lines every run already
writes, and the upload causes against the hitches of the same seconds. Reads only; changes nothing.

    python cardmem.py <label> [--table] [--bins] [--csv out.csv] [--every N]

--table  one row per memory dump (every 5 s; --every N keeps one in N): budget, raw use, net use (the room rule's), and
         every budget of ours that a line names, MB.
--bins   one row per "uploads by cause" line (the 5 s before it): uploads by cause, pipelines made, budget changes,
         room-rule let-go, and from the present trace frames, >50 ms, >100 ms, excess over 33.3 ms, longest.
Summary always: totals, correlations, and a least-squares split of the hitch time over the causes.

Lines used (victory_gpu, diagnostics build): resource "memory housekeeping: card ...", copystat "memory of textures",
"memory in blocks", "memory: ... private", "memory, more", pool "texture pages (VICTORY_PAGE_POOL", host "host copies in
the card's memory", sections "card memory by section", wcinplace "wc in place", host "video memory as the system counts
it, with the memory line", texture::cause "uploads by cause", host "the system changed the budget", host "textures from
the first level viewed", pipeline::host "host pipeline shaders=", "shader translated".
"""
import bisect
import csv
import datetime as dt
import json
import math
import os
import re
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))
sys.path.insert(0, os.path.join(RUNS, 'fault-sites', 'tools'))
import stability  # noqa: E402  (the present-trace loader)

ANSI = re.compile(r'\x1b\[[0-9;]*m')
TS = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z ')
N = r'(\d+)'
F = r'([\d.]+)'

PAT = {
    'hk': re.compile(r'memory housekeeping: card ' + N + r' MB in use \(' + N + r' MB counting free heap space\) of ' + N +
                     r' MB \(high ' + N + r' MB, low ' + N + r' MB\); texture copies alive ' + N + r' MB, let go for room ' +
                     N + r' MB \(' + N + r' MB in the last 5 s\), made again ' + N + r' MB \(' + N +
                     r' MB in the last 5 s\); windows ' + N + r' alive ' + N + r' MB, let go ' + N + r' MB; free RAM ' + N +
                     r' MB;.*?room rule let go ' + N + r' \(' + N + r' MB\) in ' + N + r' sweeps.*?texture blocks ' + N +
                     r' alive \(' + N + r' empty, ' + N + r' given back this run\).*?free space inside heaps ' + N + r' MB'),
    'tex': re.compile(r'memory of textures: ' + N + r' title textures have no host copy yet \(' + N +
                      r' MB of title memory\); host copies the host renders to or writes: ' + N + r' alive ' + N +
                      r' MB; host copies the title fills: ' + N + r' alive ' + N + r' MB \(' + N + r' of them placed\), ' +
                      N + r' let go ' + N + r' MB and ' + N + r' made again ' + N + r' MB since the start; ' + N +
                      r' host copies made in all; passes that made none for lack of room: ' + N),
    'blocks': re.compile(r'memory in blocks [^:]*: ' + N + r' MB of textures, ' + N + r' MB of their staging'),
    'pages': re.compile(r'texture pages \(VICTORY_PAGE_POOL=\d\): copies on pages ' + N + r' alive \(' + N + r' made\), ' + N +
                        r' pages alive \(' + N + r' MB;.*?heaps ' + N + r' \(' + N + r' MB; ' + N + r' empty\), free pages ' +
                        N + r' MB, resting ' + N + r' MB'),
    'mem': re.compile(r'copystat: memory: ' + N + r' MB private.*?host copies of title memory: ' + N + r' alive ' + N +
                      r' MB, of them ' + N + r' windows outside buffers ' + N + r' MB;.*?host textures: ' + N + r' alive ' +
                      N + r' MB,.*? ' + N + r' card buffers ' + N + r' MB'),
    'more': re.compile(r'twins of depth textures: ' + N + r' MB; host copies of placed textures whose title memory is not '
                       r'mapped any more \(estimate\): ' + N + r' MB, of them still shown by a descriptor slot ' + N + r' MB'),
    'cardcopies': re.compile(r"host copies in the card's memory: " + N + r' copies ' + N + r' MB, their bytes from before ' +
                             N + r' MB'),
    'sect': re.compile(r'card memory by section .*?members ' + N + r' \(' + N + r' alive,.*?, ' + N + r' MiB, sections ' + N +
                       r'.*?card tiles ' + N + r' \(' + N + r' MiB in ' + N + r' heaps'),
    'wc': re.compile(r'wc in place \(VICTORY_WC_INPLACE=1[^)]*\), per frame: IN PLACE ' + N + r' MiB'),
    'vm': re.compile(r"video memory as the system counts it, with the memory line: the card's own: budget " + N +
                     r' MB, in use ' + N + r' MB, ' + N + r' MB could still be reserved, ' + N +
                     r" MB reserved; the PC's shared with the card: budget " + N + r' MB, in use ' + N + r' MB'),
    'up': re.compile(r'uploads by cause, last 5 s: ' + N + r' uploads ' + N + r' MB; bake ' + N + r' \(' + N +
                     r' MB\); made again after let go ' + N + r' \(' + N + r' MB\); first ' + N + r' \(' + N +
                     r' MB\); partial growth ' + N + r' \(' + N + r' MB\); changed after upload ' + N + r' \(' + N +
                     r' MB\); other picked by index \(levels judged anew, waiting levels, staging gone\) ' + N + r' \(' + N +
                     r' MB\); draw read, changed by the check at a submission ' + N + r' \(' + N +
                     r' MB\); draw read, its staging buffer made anew ' + N + r' \(' + N + r' MB\)'),
    'pagesnet': re.compile(r'texture pages \(VICTORY_PAGE_POOL=\d\):.*?card raw ' + N + r' MB, net ' + N + r' MB, budget ' +
                           N + r' MB'),
    'budget': re.compile(r"changed the budget of the card's memory from " + N + r' MB to ' + N + r' MB \(frame ' + N + r'\)'),
    'levels': re.compile(r'textures from the first level viewed .*?since the start: ' + N +
                         r' host copies of the levels viewed alone \(' + N + r' MB on the card, ' + N +
                         r' MB of title memory whole\), ' + N + r' replaced by one with more levels.*? ' + N +
                         r' MB of texture blocks free; ' + N + r' looks for textures to let go, ' + F +
                         r' ms each, the longest ' + F),
    'madeby': re.compile(r'made again by who let the copy go, since the start: idle sweep ' + N + r' \(' + N +
                         r' MB\), room rule ' + N + r' \(' + N + r' MB\)'),
    'limits': re.compile(r'card buffer limits vram_budget_mb=(?:Some\()?' + N + r'\)? card_buffers_min_kb=' + N +
                         r' card_buffers_max_mb=' + N),
    'pipe': re.compile(r'host (mesh )?pipeline shaders='),
    'xlate': re.compile(r'shader translated'),
    'refused': re.compile(r'no card copy for a title buffer of ' + N + r' KiB'),
    'removed': re.compile(r'(?i)device.?removed|DXGI_ERROR_DEVICE|out of (card |video )?memory|E_OUTOFMEMORY'),
}


KEY = {'hk': 'memory housekeeping: card', 'tex': 'memory of textures', 'blocks': 'memory in blocks',
       'pages': 'texture pages (VICTORY_PAGE_POOL', 'pagesnet': 'texture pages (VICTORY_PAGE_POOL', 'mem': 'copystat: memory: ', 'more': 'twins of depth textures',
       'cardcopies': "host copies in the card's memory: ", 'sect': 'card memory by section', 'wc': 'wc in place (',
       'vm': 'with the memory line', 'up': 'uploads by cause', 'budget': 'changed the budget',
       'levels': 'textures from the first level viewed', 'madeby': 'made again by who', 'limits': 'card buffer limits',
       'pipe': 'pipeline shaders=', 'xlate': 'shader translated', 'refused': 'no card copy',
       'removed': ''}


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


def parse(label):
    path = os.path.join(RUNS, 'bench-' + label, 'stderr.log')
    rec = {k: [] for k in PAT}
    for raw in open(path, encoding='utf-8', errors='replace'):
        m = TS.match(raw)
        if not m:
            continue
        line = ANSI.sub('', raw)
        for k, rx in PAT.items():
            if KEY[k] not in line:
                continue
            g = rx.search(line)
            if g:
                t = ts(m.group(1))
                if k in ('pipe', 'xlate', 'removed'):
                    rec[k].append((t, line.strip()[:200] if k == 'removed' else None))
                else:
                    rec[k].append((t, [float(x) if x and '.' in x else int(x) if x and x.isdigit() else x
                                       for x in g.groups()]))
    return rec


def nearest(series, t, within=3.0):
    """The record of `series` ([(t, vals)], sorted) nearest to t, if within `within` s."""
    if not series:
        return None
    keys = [s[0] for s in series]
    i = bisect.bisect_left(keys, t)
    best = None
    for j in (i - 1, i):
        if 0 <= j < len(series) and abs(series[j][0] - t) <= within:
            if best is None or abs(series[j][0] - t) < abs(best[0] - t):
                best = series[j]
    return best[1] if best else None


def table(rec, t0, every=1):
    head = ['s', 'budget', 'raw', 'net', 'net%', 'raw%', 'texFill', 'targets', 'texBlocks', 'pageHeaps', 'pagesFree',
            'heapFree', 'cardCopies', 'sectTiles', 'wcArena', 'depthTwins', 'roomGone5s', 'madeAgain5s', 'sweeps',
            'shared', 'notMappedEst', 'hostTex']
    rows = []
    for i, (t, hk) in enumerate(rec['hk']):
        if i % every:
            continue
        net, raw, budget = hk[0], hk[1], hk[2]
        tex = nearest(rec['tex'], t)
        blocks = nearest(rec['blocks'], t)
        pages = nearest(rec['pages'], t)
        cc = nearest(rec['cardcopies'], t)
        sect = nearest(rec['sect'], t)
        wc = nearest(rec['wc'], t)
        more = nearest(rec['more'], t)
        vm = nearest(rec['vm'], t)
        mem = nearest(rec['mem'], t)
        rows.append([round(t - t0), budget, raw, net, round(100 * net / budget, 1) if budget else 0,
                     round(100 * raw / budget, 1) if budget else 0,
                     tex[5] if tex else '', tex[3] if tex else '', blocks[0] if blocks else '',
                     pages[5] if pages else '', pages[7] if pages else '', hk[20],
                     cc[1] if cc else '', sect[5] if sect else '', wc[0] if wc else '', more[0] if more else '',
                     hk[7], hk[9], hk[16], vm[5] if vm else '', more[1] if more else '',
                     mem[6] if mem else ''])
    return head, rows


def summary(rec, t0, anchor):
    """Warm medians and maxima of the table's columns, and the room rule's totals at the end."""
    head, rows = table(rec, t0, 1)
    warm = [r for r in rows if anchor is None or r[0] + t0 >= anchor]
    print('warm part, median / max of each column (MB; net% and raw% in % of the budget):')
    for i, h in enumerate(head[1:], 1):
        vals = sorted(r[i] for r in warm if r[i] != '')
        if vals:
            print(f'  {h:13s} median {vals[len(vals) // 2]:>8}  min {vals[0]:>8}  max {vals[-1]:>8}')
    # reserved-not-allocated estimate: housekeeping net less the page line's net (raw less texture room), same moment
    kept = []
    for t, hk in rec['hk']:
        if anchor is not None and t < anchor:
            continue
        p = nearest(rec['pagesnet'], t, 1.5)
        if p is None or abs(p[0] - hk[1]) > 64:
            continue
        kept.append(hk[0] - p[1])
    if kept:
        kept.sort()
        print(f'  room kept for what is not made yet (housekeeping net less the page line\'s net at the same raw use; '
              f'card copies of title buffers + render targets): median {kept[len(kept) // 2]} MB, min {kept[0]}, max '
              f'{kept[-1]} ({len(kept)} pairs)')
    last = rec['hk'][-1][1]
    print(f'end: let go for room {last[6]} MB in all, made again {last[8]} MB (host bytes), room rule let go {last[14]} copies '
          f'({last[15]} MB) in {last[16]} sweeps')
    if rec['madeby']:
        print('end: made again by who let go:', rec['madeby'][-1][1])
    if rec['levels']:
        print('end: levels viewed alone / replaced / looks:', rec['levels'][-1][1])


def bins(rec, label, t0):
    r = stability.load(label, skip=0)
    start = None
    # stability.load gives 'at' relative to the trace start; the trace start is in its file name (ns since 1970).
    start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
    times = [start + a for a in r['at']]
    ivs = r['iv']
    pipes = sorted(t for t, _ in rec['pipe'])
    xl = sorted(t for t, _ in rec['xlate'])
    bud = sorted(t for t, _ in rec['budget'])
    hk = rec['hk']
    out = []
    prev = None
    for t, u in rec['up']:
        if prev is None:
            prev = t
            continue
        a, b = prev, t
        prev = t
        i0, i1 = bisect.bisect_right(times, a), bisect.bisect_right(times, b)
        fr = ivs[i0:i1]
        if not fr:
            continue
        excess = sum(max(0.0, v - 33.4) for v in fr)
        over100 = sum(1 for v in fr if v > 100)
        over50 = sum(1 for v in fr if v > 50)
        npipe = bisect.bisect_right(pipes, b) - bisect.bisect_right(pipes, a)
        nxl = bisect.bisect_right(xl, b) - bisect.bisect_right(xl, a)
        nbud = bisect.bisect_right(bud, b) - bisect.bisect_right(bud, a)
        # room-rule let-go in this bin: the housekeeping line's "in the last 5 s" nearest to b
        h = nearest(hk, b, 3.0)
        room5 = h[7] if h else 0
        again5_hk = h[9] if h else 0
        out.append({
            's': round(b - t0), 'dur': round(b - a, 2), 'frames': len(fr), 'ms': round(sum(fr), 0),
            'over50': over50, 'over100': over100, 'excess': round(excess, 0), 'longest': round(max(fr), 0),
            'up_n': u[0], 'up_mb': u[1], 'again_n': u[4], 'again_mb': u[5], 'first_n': u[6], 'first_mb': u[7],
            'partial_mb': u[9], 'changed_mb': u[11], 'other_n': u[12], 'other_mb': u[13], 'drawchg_mb': u[15],
            'drawnew_mb': u[17], 'pipes': npipe, 'xlate': nxl, 'budget_moves': nbud, 'room_let_go_mb': room5,
            'hk_again_mb': again5_hk,
        })
    return out


def corr(x, y):
    n = len(x)
    if n < 3:
        return float('nan')
    mx, my = sum(x) / n, sum(y) / n
    sx = math.sqrt(sum((v - mx) ** 2 for v in x))
    sy = math.sqrt(sum((v - my) ** 2 for v in y))
    if sx == 0 or sy == 0:
        return float('nan')
    return sum((a - mx) * (b - my) for a, b in zip(x, y)) / (sx * sy)


def lstsq(X, y):
    """Ordinary least squares with an intercept, by the normal equations (small k). Returns coefs, r2."""
    n, k = len(X), len(X[0])
    A = [[1.0] + list(map(float, row)) for row in X]
    k += 1
    ata = [[sum(A[r][i] * A[r][j] for r in range(n)) for j in range(k)] for i in range(k)]
    aty = [sum(A[r][i] * y[r] for r in range(n)) for i in range(k)]
    # Gauss-Jordan
    M = [ata[i] + [aty[i]] for i in range(k)]
    for c in range(k):
        p = max(range(c, k), key=lambda r: abs(M[r][c]))
        M[c], M[p] = M[p], M[c]
        if abs(M[c][c]) < 1e-12:
            return None, float('nan')
        for r in range(k):
            if r != c:
                f = M[r][c] / M[c][c]
                M[r] = [a - f * b for a, b in zip(M[r], M[c])]
    beta = [M[i][k] / M[i][i] for i in range(k)]
    pred = [sum(b * a for b, a in zip(beta, row)) for row in A]
    my = sum(y) / n
    ss = sum((v - my) ** 2 for v in y)
    sr = sum((v - p) ** 2 for v, p in zip(y, pred))
    return beta, (1 - sr / ss) if ss else float('nan')


def main(argv):
    label = argv[0]
    rec = parse(label)
    res = {}
    rj = os.path.join(RUNS, 'bench-' + label, 'result.json')
    if os.path.exists(rj):
        res = json.load(open(rj, encoding='utf-8-sig'))
    anchor = None
    if res.get('scene_at'):
        anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    t0 = rec['hk'][0][0] if rec['hk'] else 0
    every = int(argv[argv.index('--every') + 1]) if '--every' in argv else 1
    print(f'{label}: {len(rec["hk"])} housekeeping lines, {len(rec["up"])} upload lines, {len(rec["budget"])} budget '
          f'changes, {len(rec["pipe"])} pipelines, scene_at {"%+.0f s" % (anchor - t0) if anchor else "-"} from the '
          f'first housekeeping line; device-removed/out-of-memory lines: {len(rec["removed"])}')
    if rec['limits']:
        print('card buffer limits:', rec['limits'][0][1])
    if '--summary' in argv:
        summary(rec, t0, anchor)
    if '--table' in argv:
        head, rows = table(rec, t0, every)
        print('\t'.join(head))
        for r in rows:
            print('\t'.join(str(c) for c in r))
    b = bins(rec, label, t0)
    warm = [x for x in b if anchor is None or x['s'] + t0 >= anchor]
    if '--bins' in argv:
        keys = list(b[0].keys())
        print('\t'.join(keys))
        for x in b:
            print('\t'.join(str(x[k]) for k in keys))
    if '--csv' in argv:
        out = argv[argv.index('--csv') + 1]
        with open(out, 'w', newline='') as fh:
            w = csv.DictWriter(fh, fieldnames=list(b[0].keys()))
            w.writeheader()
            w.writerows(b)
    tot = lambda k, xs=warm: sum(x[k] for x in xs)
    print(f'warm bins (from scene_at): {len(warm)}, {tot("ms") / 1000:.0f} s, frames {tot("frames")}, >50 ms '
          f'{tot("over50")}, >100 ms {tot("over100")}, excess over 33.4 ms {tot("excess") / 1000:.1f} s')
    print(f'  uploads {tot("up_n")} ({tot("up_mb")} MB): made again after let go {tot("again_n")} ({tot("again_mb")} MB), '
          f'first {tot("first_n")} ({tot("first_mb")} MB), other picked by index {tot("other_n")} ({tot("other_mb")} MB), '
          f'pipelines {tot("pipes")}, translations {tot("xlate")}, budget moves {tot("budget_moves")}')
    print(f'  all bins: uploads {tot("up_n", b)} ({tot("up_mb", b)} MB), made again after let go {tot("again_n", b)} '
          f'({tot("again_mb", b)} MB), first {tot("first_n", b)} ({tot("first_mb", b)} MB), other {tot("other_n", b)} '
          f'({tot("other_mb", b)} MB)')
    ys = [x['excess'] for x in warm]
    for k in ('again_mb', 'again_n', 'first_mb', 'other_mb', 'up_mb', 'pipes', 'xlate', 'budget_moves', 'room_let_go_mb'):
        xs = [x[k] for x in warm]
        print(f'  corr(excess, {k}) = {corr(xs, ys):+.2f};  corr(>100 ms, {k}) = {corr(xs, [x["over100"] for x in warm]):+.2f}')
    feats = ['again_mb', 'first_mb', 'other_mb', 'pipes']
    beta, r2 = lstsq([[x[k] for k in feats] for x in warm], ys)
    if beta:
        print('  least squares excess_ms ~ ' + ' + '.join(f'{c:.1f}*{k}' for c, k in zip(beta[1:], feats)) +
              f' + {beta[0]:.0f}; R2 {r2:.2f}')
        for c, k in zip(beta[1:], feats):
            print(f'    share of warm excess the fit puts on {k}: {100 * c * tot(k) / max(1, tot("excess")):.0f} %')
    # quiet vs busy bins of made-again
    q = [x for x in warm if x['again_mb'] == 0]
    z = [x for x in warm if x['again_mb'] > 0]
    for name, xs in (('no made-again', q), ('with made-again', z)):
        if xs:
            print(f'  bins {name}: {len(xs)}, excess per s {tot("excess", xs) / max(1, tot("ms", xs)):.3f}, '
                  f'>100 ms per 100 frames {100 * tot("over100", xs) / max(1, tot("frames", xs)):.2f}, pipelines per bin '
                  f'{tot("pipes", xs) / len(xs):.1f}, first MB per bin {tot("first_mb", xs) / len(xs):.0f}')


if __name__ == '__main__':
    main(sys.argv[1:])
