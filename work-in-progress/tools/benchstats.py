"""Benchmark-style figures of finished runs, from the present trace (our own code; the definitions follow the
community "BM-v1" style of benchmark so our numbers can be set beside such tables).

    python benchstats.py <label> [<label> ...] [--seconds 300] [--warmup 0]

Window: from the first world frames (result.json "scene_at" minus 60 s, i.e. the first log report of 1000+ draws; our
log reports every 5 s, so this can be up to about 5 s late), plus --warmup seconds, for exactly --seconds of wall time.
No warm-up by default: that is the harsher convention.

Figures (iv = present-to-present intervals in ms, in order):
  avg fps      1000 * n / sum(iv)
  median fps   1000 / median(iv)
  1 % / 5 % low   k = ceil(n * p); 1000 * k / (sum of the k largest iv): the fps of the slowest 1 % / 5 % of frames
  min / max fps   over "1-second windows": add iv in order until the sum reaches 1000 ms, window fps =
                  count * 1000 / sum, reset; the partial window at the end is dropped
  time >= 12 fps  100 * sum(iv <= 83.33) / sum(iv): share of TIME, not of frames
  freezes      frames over 200 ms
  longest      the longest frame, ms
Reads only; changes nothing.
"""
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import stability  # noqa: E402  (our own module: the trace loader)


def figures(iv):
    n = len(iv)
    total = sum(iv)
    s = sorted(iv)
    med = stability.pct(s, 50)

    def low(p):
        k = max(1, math.ceil(n * p))
        return 1000.0 * k / sum(s[-k:])

    wins = []
    acc = 0.0
    cnt = 0
    for v in iv:
        acc += v
        cnt += 1
        if acc >= 1000.0:
            wins.append(cnt * 1000.0 / acc)
            acc = 0.0
            cnt = 0
    return {
        'n': n, 'seconds': total / 1000.0, 'avg': 1000.0 * n / total, 'median': 1000.0 / med, 'low1': low(0.01),
        'low5': low(0.05), 'min': min(wins) if wins else float('nan'), 'max': max(wins) if wins else float('nan'),
        't12': 100.0 * sum(v for v in iv if v <= 1000.0 / 12.0) / total, 'freezes': sum(1 for v in iv if v > 200.0),
        'longest': s[-1],
    }


def main(argv):
    seconds = 300.0
    warm = 0.0
    labels = []
    i = 0
    while i < len(argv):
        if argv[i] == '--seconds':
            seconds = float(argv[i + 1]); i += 2
        elif argv[i] == '--warmup':
            warm = float(argv[i + 1]); i += 2
        else:
            labels.append(argv[i]); i += 1
    if not labels:
        raise SystemExit(__doc__)
    head = ('label', 'frames', 'seconds', 'avg fps', 'median fps', '1% low', '5% low', 'min fps', 'max fps',
            'time>=12fps %', 'freezes>200ms', 'longest ms')
    rows = []
    notes = []
    for lb in labels:
        try:
            r = stability.load(lb)            # counted from scene_at (world + 60 s) if the run has one
            full = stability.load(lb, skip=0)  # every present of the run
        except (OSError, SystemExit) as e:
            notes.append('%s: %s' % (lb, e)); continue
        if not r['at'] or 'scored start' not in r['how']:
            notes.append('%s: no scene_at in result.json, cannot place the world start' % lb); continue
        world = r['at'][0] - 60.0 + warm          # seconds after the first present in the trace
        late = 0.0
        if world < 0:                             # the trace begins after the first 1000-draw report: start at its
            late = -world                         # first present and still take the full length
            world = 0.0
        iv = [v for a, v in zip(full['at'], full['iv']) if world <= a < world + seconds]
        if len(iv) < 300:
            notes.append('%s: only %d frames in the window' % (lb, len(iv))); continue
        f = figures(iv)
        short = '' if f['seconds'] >= seconds - 2 else ' (SHORT: the run ended early)'
        rows.append((lb, f['n'], '%.0f' % f['seconds'], '%.1f' % f['avg'], '%.1f' % f['median'], '%.1f' % f['low1'],
                     '%.1f' % f['low5'], '%.1f' % f['min'], '%.1f' % f['max'], '%.1f' % f['t12'], f['freezes'],
                     '%.0f' % f['longest']))
        notes.append('%s: window from %d s after the first present, %d s long%s%s' % (
            lb, round(world), round(f['seconds']), short,
            (' (the trace begins %d s after the first 1000-draw report: started at its first present)' % round(late)) if late else ''))
    w = [max(len(str(x)) for x in col) for col in zip(head, *rows)] if rows else [len(h) for h in head]
    print('  '.join(str(h).ljust(w[i]) if i == 0 else str(h).rjust(w[i]) for i, h in enumerate(head)))
    for row in rows:
        print('  '.join(str(c).ljust(w[i]) if i == 0 else str(c).rjust(w[i]) for i, c in enumerate(row)))
    for nl in notes:
        print(nl)


if __name__ == '__main__':
    main(sys.argv[1:])
