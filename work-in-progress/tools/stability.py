"""Frame-time STABILITY of finished runs, from the present trace every run already writes.

    python stability.py <label> [<label> ...] [--from-anchor | --skip SECONDS] [--csv]

The owner's rule (2026-12-01): a stable 30 fps matters as much as reaching 30 fps. So every timing report gives these
numbers beside the mean and median, for both arms of a comparison.

Source: <runs>\\frame-meter\\native-present-<pid>-<start ns>.csv (VICTORY_PRESENT_TRACE_DIR, on in every bench run):
one line per present with its QPC time. The run's process id is in bench-<label>\\game.pid and the start of the scored
part ("scene_at": the first 3D report of 1000+ draws, plus 60 s) in bench-<label>\\result.json.

Counted from the scored start to the last present (default), as intervals between consecutive presents:
  median, mean, p95, p99, p99.9, longest      ms
  over 35 / 42 / 50 / 100 ms                  share of frames (35 ms = clearly missed a 33.3 ms frame; 42 = 24 fps)
  hitches                                     frames over 100 ms, with the second of the run each one fell in
  steady                                      share of frames within 2 ms of the median (pacing evenness)
A same-run A/B alternates its switch every phase, so these whole-run figures mix both arms: use them for whole-run
pairs (-off / -on), picture runs and plain runs. Reads only; changes nothing.
"""
import csv
import datetime as dt
import glob
import json
import os
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..'))
METER = os.path.join(RUNS, 'frame-meter')


def pct(sorted_vals, p):
    if not sorted_vals:
        return float('nan')
    k = (len(sorted_vals) - 1) * p / 100.0
    lo = int(k)
    hi = min(lo + 1, len(sorted_vals) - 1)
    return sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * (k - lo)


def load(label, skip=None):
    bench = os.path.join(RUNS, 'bench-' + label)
    with open(os.path.join(bench, 'game.pid'), encoding='utf-8-sig') as fh:
        pid = fh.read().strip()
    res = {}
    rj = os.path.join(bench, 'result.json')
    if os.path.exists(rj):
        with open(rj, encoding='utf-8-sig') as fh:
            res = json.load(fh)
    anchor = None
    if res.get('scene_at'):
        try:
            anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
        except ValueError:
            anchor = None
    made = os.path.getctime(bench)
    best = None
    for path in glob.glob(os.path.join(METER, 'native-present-%s-*.csv' % pid)):
        start = int(os.path.basename(path).rsplit('-', 1)[1].split('.')[0]) / 1e9
        # the trace of THIS run: started after the bench folder was made, and the nearest such one
        if start >= made - 30 and (best is None or start < best[0]):
            best = (start, path)
    if best is None:
        raise SystemExit('%s: no present trace for process %s in %s' % (label, pid, METER))
    start, path = best
    times = []
    with open(path, newline='') as fh:
        rd = csv.reader(fh)
        next(rd, None)
        q0 = None
        for row in rd:
            if len(row) < 6:
                continue
            q = int(row[4])
            f = float(row[5])
            if q0 is None:
                q0 = q
            times.append(start + (q - q0) / f)
    if skip is not None:
        t_from = start + skip
        how = 'from %d s after the first present' % skip
    elif anchor is not None:
        t_from = anchor
        how = 'from the scored start (%d s after the first present)' % round(anchor - start)
    else:
        t_from = start + 120
        how = 'from 120 s after the first present (no scene_at in result.json)'
    kept = [t for t in times if t >= t_from]
    iv = [(b - a) * 1000.0 for a, b in zip(kept, kept[1:])]
    at = [b - start for a, b in zip(kept, kept[1:])]
    return {'label': label, 'how': how, 'iv': iv, 'at': at, 'complete': res.get('complete'), 'path': path}


def describe(r):
    iv = r['iv']
    if len(iv) < 50:
        return None
    s = sorted(iv)
    n = len(s)
    med = pct(s, 50)
    over = lambda x: 100.0 * sum(1 for v in s if v > x) / n
    hitches = [(a, v) for a, v in zip(r['at'], iv) if v > 100.0]
    return {
        'n': n, 'median': med, 'mean': sum(s) / n, 'p95': pct(s, 95), 'p99': pct(s, 99), 'p999': pct(s, 99.9),
        'max': s[-1], 'o35': over(35.0), 'o42': over(42.0), 'o50': over(50.0), 'o100': over(100.0),
        'steady': 100.0 * sum(1 for v in s if abs(v - med) <= 2.0) / n, 'hitches': hitches,
    }


def main(argv):
    labels = [a for a in argv if not a.startswith('--')]
    skip = None
    if '--skip' in argv:
        skip = int(argv[argv.index('--skip') + 1])
        labels = [a for a in labels if a != str(skip)]
    as_csv = '--csv' in argv
    if not labels:
        raise SystemExit(__doc__)
    head = ('label', 'frames', 'median', 'mean', 'p95', 'p99', 'p99.9', 'longest', '>35ms%', '>42ms%', '>50ms%',
            '>100ms%', 'steady%', 'hitches')
    rows = []
    notes = []
    for lb in labels:
        try:
            r = load(lb, skip)
        except (OSError, SystemExit) as e:
            notes.append('%s: %s' % (lb, e))
            continue
        d = describe(r)
        if d is None:
            notes.append('%s: fewer than 50 frames in the counted part (%s)' % (lb, r['how']))
            continue
        rows.append((lb, d['n'], '%.1f' % d['median'], '%.1f' % d['mean'], '%.1f' % d['p95'], '%.1f' % d['p99'],
                     '%.1f' % d['p999'], '%.0f' % d['max'], '%.2f' % d['o35'], '%.2f' % d['o42'], '%.2f' % d['o50'],
                     '%.3f' % d['o100'], '%.1f' % d['steady'], len(d['hitches'])))
        hs = ', '.join('%.0f ms at %d s' % (v, a) for a, v in sorted(d['hitches'], key=lambda x: -x[1])[:6])
        notes.append('%s: counted %s%s%s' % (lb, r['how'], '' if r['complete'] else '; RUN NOT MARKED COMPLETE',
                                              ('; longest: ' + hs) if hs else ''))
    if as_csv:
        print(','.join(head))
        for row in rows:
            print(','.join(str(c) for c in row))
    else:
        w = [max(len(str(x)) for x in col) for col in zip(head, *rows)] if rows else [len(h) for h in head]
        print('  '.join(str(h).ljust(w[i]) if i == 0 else str(h).rjust(w[i]) for i, h in enumerate(head)))
        for row in rows:
            print('  '.join(str(c).ljust(w[i]) if i == 0 else str(c).rjust(w[i]) for i, c in enumerate(row)))
    for nline in notes:
        print(nline)


if __name__ == '__main__':
    main(sys.argv[1:])
