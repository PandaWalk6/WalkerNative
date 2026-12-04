"""hitchsplit.py (engineer V1): the warm hitches of a run split by what the log shows in or just before them.

    python hitchsplit.py <label> [--over 100] [--pad 0.05]

A hitch is a present-to-present interval over --over ms (default 100) after scene_at (the scored start). For each, the
log's own lines inside [start - pad, end + pad] (pad default 0.05 s): a host pipeline made ("host pipeline shaders="),
a shader translated, draws "begin to be dropped", a budget change of the card's memory. The 5 s "uploads by cause" line
that covers the hitch gives the upload MB of its bin (made again after let go / first / other).
Hitches with no pipeline or translation in or just before them are the ones the upload side could explain at most.
Reads only.
"""
import bisect
import datetime as dt
import json
import os
import re
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))
sys.path.insert(0, os.path.join(RUNS, 'fault-sites', 'tools'))
import stability  # noqa: E402

TS = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z ')
UP = re.compile(r'uploads by cause, last 5 s: (\d+) uploads (\d+) MB; bake \d+ \(\d+ MB\); made again after let go (\d+) '
                r'\((\d+) MB\); first (\d+) \((\d+) MB\); partial growth \d+ \(\d+ MB\); changed after upload \d+ \(\d+ MB\); '
                r'other picked by index \(levels judged anew, waiting levels, staging gone\) (\d+) \((\d+) MB\)')
KINDS = {'pipe': 'pipeline shaders=', 'xlate': 'shader translated', 'drop': 'begin to be dropped',
         'budget': 'changed the budget of the card', 'sweep_hk': 'memory housekeeping: card'}


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


def main(argv):
    label = argv[0]
    over = float(argv[argv.index('--over') + 1]) if '--over' in argv else 100.0
    pad = float(argv[argv.index('--pad') + 1]) if '--pad' in argv else 0.05
    ev = {k: [] for k in KINDS}
    ups = []
    room = []  # (t, MB let go for room in the last 5 s)
    rx_room = re.compile(r'let go for room \d+ MB \((\d+) MB in the last 5 s\)')
    for raw in open(os.path.join(RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace'):
        m = TS.match(raw)
        if not m:
            continue
        for k, key in KINDS.items():
            if key in raw:
                t = ts(m.group(1))
                ev[k].append(t)
                if k == 'sweep_hk':
                    g = rx_room.search(raw)
                    if g:
                        room.append((t, int(g.group(1))))
        if 'uploads by cause' in raw:
            g = UP.search(raw)
            if g:
                ups.append((ts(m.group(1)), [int(x) for x in g.groups()]))
    for k in ev:
        ev[k].sort()
    res = json.load(open(os.path.join(RUNS, 'bench-' + label, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    r = stability.load(label, skip=0)
    start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
    ends = [start + a for a in r['at']]
    iv = r['iv']
    up_t = [u[0] for u in ups]

    def within(k, a, b):
        return bisect.bisect_right(ev[k], b) - bisect.bisect_left(ev[k], a)

    groups = {}
    warm_frames = 0
    warm_ms = 0.0
    for end, v in zip(ends, iv):
        if end < anchor:
            continue
        warm_frames += 1
        warm_ms += v
        if v <= over:
            continue
        a, b = end - v / 1000.0, end
        has_pipe = within('pipe', a - pad, b + pad) > 0 or within('xlate', a - pad, b + pad) > 0
        has_drop = within('drop', a - pad, b + pad) > 0
        has_budget = within('budget', a - 1.0, b + 1.0) > 0
        i = bisect.bisect_left(up_t, b)
        u = ups[i][1] if i < len(ups) else None
        again_mb = u[3] if u else 0
        key = ('pipeline/translation' if has_pipe else 'no pipeline') + (', drops' if has_drop else '')
        g = groups.setdefault(key, {'n': 0, 'excess': 0.0, 'budget': 0, 'again_bins': 0, 'up_mb': 0, 'again_mb': 0,
                                    'long': []})
        g['n'] += 1
        g['excess'] += v - 33.4
        g['budget'] += int(has_budget)
        g['again_bins'] += int(again_mb > 0)
        g['up_mb'] += u[1] if u else 0
        g['again_mb'] += again_mb
        g['long'].append(round(v))
    total_n = sum(g['n'] for g in groups.values())
    total_x = sum(g['excess'] for g in groups.values())
    print(f'{label}: warm {warm_frames} frames {warm_ms / 1000:.0f} s; hitches over {over:.0f} ms: {total_n}, their time '
          f'over 33.4 ms {total_x / 1000:.1f} s')
    for k, g in sorted(groups.items(), key=lambda x: -x[1]['n']):
        lo = sorted(g['long'])
        med = lo[len(lo) // 2]
        near500 = sum(1 for x in lo if 480 <= x <= 620)
        print(f'  {k:32s} {g["n"]:5d} ({100 * g["n"] / max(1, total_n):.0f} %), time over 33.4 ms {g["excess"] / 1000:6.1f} s '
              f'({100 * g["excess"] / max(1, total_x):.0f} %), median {med} ms, 480-620 ms {near500}, budget move within 1 s '
              f'{g["budget"]}, in a bin with made-again uploads {g["again_bins"]}, bins\' upload MB mean '
              f'{g["up_mb"] / g["n"]:.0f} (made again {g["again_mb"] / g["n"]:.0f})')


if __name__ == '__main__':
    main(sys.argv[1:])
