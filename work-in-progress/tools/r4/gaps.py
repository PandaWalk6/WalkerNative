"""gaps.py <label> [--min 100] [--warm 20] [--last-frame 6500] [--all] (engineer R4)

The long frames of a run's COMMON WINDOW (r3\\commonwin.py's window: the scored start + --warm s to title frame
--last-frame; --all: from the scored start + --warm to the end of the run). For each interval between presents over
--min ms: its end time (UTC, as the log writes it), the seconds since the scored start, the title frame. With
--min 500 or more, also the log lines written during the gap (WARN/ERROR first, then up to 12 others). Reads only.
"""
import csv
import datetime as dt
import glob
import json
import os
import sys

RUNS = r'E:\crash\victory-scarlett-5080-runs'


def arg(name, default):
    return float(sys.argv[sys.argv.index(name) + 1]) if name in sys.argv else default


def main():
    lab = sys.argv[1]
    mn, warm, last = arg('--min', 100), arg('--warm', 20), int(arg('--last-frame', 6500))
    whole = '--all' in sys.argv
    bench = os.path.join(RUNS, 'bench-' + lab)
    pid = open(os.path.join(bench, 'game.pid'), encoding='utf-8-sig').read().strip()
    made = os.path.getctime(bench)
    best = None
    for p in glob.glob(os.path.join(RUNS, 'frame-meter', f'native-present-{pid}-*.csv')):
        s0 = int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9
        if s0 >= made - 30 and (best is None or s0 < best[0]):
            best = (s0, p)
    s0, p = best
    q0, rows = None, []
    for r in csv.DictReader(open(p)):
        q = int(r['ReturnQPC'])
        q0 = q if q0 is None else q0
        rows.append((int(r['GuestFrame']), s0 + (q - q0) / int(r['QPCFrequency'])))
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    long = [(t0, t1, f1, (t1 - t0) * 1000) for (f0, t0), (f1, t1) in zip(rows, rows[1:])
            if t1 >= anchor + warm and (whole or f1 <= last) and (t1 - t0) * 1000 > mn]
    print(f'{lab}: {len(long)} intervals over {mn:.0f} ms ({"whole run" if whole else f"common window to frame {last}"})')
    big = [x for x in long if x[3] >= 500]
    logs = {}
    if big:
        for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
            if len(ln) < 28 or ln[4] != '-':
                continue
            try:
                t = dt.datetime.fromisoformat(ln[:26] + '+00:00').timestamp()
            except ValueError:
                continue
            for x in big:
                if x[0] - 0.05 <= t <= x[1] + 0.05:
                    logs.setdefault(x, []).append(ln.rstrip()[:260])
    for x in long:
        utc = dt.datetime.fromtimestamp(x[1], dt.timezone.utc).strftime('%H:%M:%S.%f')[:-3]
        print(f'  {x[3]:7.0f} ms ending {utc} UTC, {x[1] - anchor:6.1f} s after the scored start, title frame {x[2]}')
        if x in logs:
            ls = logs[x]
            hot = [l for l in ls if ' WARN ' in l or ' ERROR ' in l]
            rest = [l for l in ls if l not in hot]
            print(f'      {len(ls)} log lines in the gap ({len(hot)} WARN/ERROR):')
            for l in hot[:12] + rest[:12]:
                print('      ' + l)


if __name__ == '__main__':
    main()
