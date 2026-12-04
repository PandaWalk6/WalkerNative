"""stutters.py <label> [--over MS] [--group S] [--top N] [--window S] [--log]   (ST1, 2026-12-03; reads only)

The longest frames of a finished run from its present trace (as stability.py reads it), grouped into stutter EVENTS
(frames within --group seconds of each other are one event), the worst --top events by their longest frame, each with
its wall-clock time (UTC, as in stderr.log), seconds after the first present, the A/B phase then (from the log's
"A/B phase" lines) and, with --log, the log lines within --window seconds of it.
"""
import bisect
import csv
import datetime as dt
import glob
import json
import os
import re
import sys

RUNS = 'E:/crash/victory-scarlett-5080-runs'


def presents(label):
    bench = os.path.join(RUNS, 'bench-' + label)
    with open(os.path.join(bench, 'game.pid'), encoding='utf-8-sig') as fh:
        pid = fh.read().strip()
    made = os.path.getctime(bench)
    best = None
    for path in glob.glob(os.path.join(RUNS, 'frame-meter', 'native-present-%s-*.csv' % pid)):
        start = int(os.path.basename(path).rsplit('-', 1)[1].split('.')[0]) / 1e9
        if start >= made - 30 and (best is None or start < best[0]):
            best = (start, path)
    start, path = best
    times = []
    with open(path, newline='') as fh:
        rd = csv.reader(fh)
        next(rd, None)
        q0 = None
        for row in rd:
            if len(row) < 6:
                continue
            q, f = int(row[4]), float(row[5])
            if q0 is None:
                q0 = q
            times.append(start + (q - q0) / f)
    return start, times, path


def logtime(line):
    try:
        return dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
    except ValueError:
        return None


def utc(t):
    return dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime('%H:%M:%S.%f')[:-3]


def main(argv):
    label = argv[0]
    over = float(argv[argv.index('--over') + 1]) if '--over' in argv else 150.0
    group = float(argv[argv.index('--group') + 1]) if '--group' in argv else 2.0
    top = int(argv[argv.index('--top') + 1]) if '--top' in argv else 3
    window = float(argv[argv.index('--window') + 1]) if '--window' in argv else 6.0
    skip = float(argv[argv.index('--skip') + 1]) if '--skip' in argv else None
    start, times, path = presents(label)
    res = json.load(open(os.path.join(RUNS, 'bench-' + label, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp() if res.get('scene_at') else start + 120
    t_from = start + skip if skip is not None else anchor
    print(f'{label}: present trace {os.path.basename(path)}; first present {utc(start)} UTC; scored from +{t_from - start:.0f} s; '
          f'{len(times)} presents, last at +{times[-1] - start:.0f} s')
    iv = [(times[i] - times[i - 1], times[i - 1], times[i]) for i in range(1, len(times)) if times[i - 1] >= t_from]
    s = sorted(x[0] for x in iv)
    med = s[len(s) // 2] * 1000
    print(f'  frames counted {len(iv)}, median {med:.1f} ms; over 100 ms: {sum(1 for x in s if x > 0.1)}; over {over:.0f} ms: {sum(1 for x in s if x > over / 1000)}')
    long_ = [x for x in iv if x[0] * 1000 > over]
    long_.sort(key=lambda x: x[2])
    events = []
    for x in long_:
        if events and x[1] - events[-1][-1][2] <= group:
            events[-1].append(x)
        else:
            events.append([x])
    # A/B phases from the log
    log = os.path.join(RUNS, 'bench-' + label, 'stderr.log')
    phases = []
    lines = []
    with open(log, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            if 'A/B phase' in line:
                t = logtime(line)
                if t:
                    phases.append((t, line.strip()[27:]))
            if '--log' in argv:
                lines.append(line.rstrip('\n'))
    pt = [p[0] for p in phases]

    def phase_at(t):
        # a phase's line is logged at its END (ab.rs): the phase under way at t is the first line after t
        k = bisect.bisect_right(pt, t)
        if k >= len(phases):
            return '(after the last A/B line)'
        since = t - (phases[k - 1][0] if k > 0 else float('nan'))
        return '%s  [this frame began %.1f s into the phase]' % (phases[k][1].split('ab: ')[-1], since)

    ev_sorted = sorted(events, key=lambda e: -max(x[0] for x in e))
    print(f'  {len(events)} events with a frame over {over:.0f} ms (frames within {group} s = one event); worst {top}:')
    for n, e in enumerate(ev_sorted[:top], 1):
        worst = max(e, key=lambda x: x[0])
        total = sum(x[0] for x in e)
        # all frames over 60 ms within the event span +- group
        a, b = e[0][1] - group, e[-1][2] + group
        near = [x for x in iv if x[2] >= a and x[1] <= b and x[0] > 0.06]
        print(f'\nEVENT {n}: worst frame {worst[0] * 1000:.0f} ms ending at +{worst[2] - start:.2f} s ({utc(worst[1])} -> {utc(worst[2])} UTC); '
              f'{len(e)} frames over {over:.0f} ms, {total * 1000:.0f} ms in them')
        print('  frames over 60 ms within %.0f s: ' % group + ', '.join(f'{x[0] * 1000:.0f} ms @+{x[2] - start:.2f}' for x in near))
        print('  A/B phase then: ' + phase_at(worst[1]))
        if '--log' in argv:
            print('  --- log lines from %.0f s before to %.0f s after:' % (window, window))
            for line in lines:
                t = logtime(line)
                if t is None or t < worst[1] - window:
                    continue
                if t > worst[2] + window:
                    break
                mark = '>>' if worst[1] <= t <= worst[2] else '  '
                print(f'  {mark} {t - worst[1]:+7.3f} {line[11:23]} {line[27:]}')


if __name__ == '__main__':
    main(sys.argv[1:])
