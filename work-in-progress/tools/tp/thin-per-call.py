"""thin-per-call.py (engineer TP1): translation thread-ms per call from the VICTORY_THIN meter lines of finished runs.

    python thin-per-call.py <label> [<label> ...]

Counts the meter lines from the run's scored start (result.json scene_at) to the end, and prints calls a frame,
thread-ms a frame and microseconds a call (sum of ms over sum of calls), plus the VICTORY_ settings that differ.
Reads only.
"""
import datetime as dt
import json
import os
import re
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))
LINE = re.compile(r'^(\S+Z) .*per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms \(all threads\), ([\d.]+) lists')


def env(label):
    out = {}
    with open(os.path.join(RUNS, 'bench-' + label, 'env.txt'), encoding='utf-8-sig', errors='replace') as fh:
        for ln in fh:
            ln = ln.strip()
            if ln.startswith('VICTORY_') and '=' in ln:
                k, v = ln.split('=', 1)
                out[k] = v
    return out


def one(label):
    bench = os.path.join(RUNS, 'bench-' + label)
    with open(os.path.join(bench, 'result.json'), encoding='utf-8-sig') as fh:
        res = json.load(fh)
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    calls = ms = lists = 0.0
    n = 0
    per = []
    with open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
        for ln in fh:
            if 'VICTORY_THIN' not in ln:
                continue
            m = LINE.match(ln)
            if not m:
                continue
            t = dt.datetime.strptime(m.group(1)[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(
                tzinfo=dt.timezone.utc).timestamp()
            if t < anchor:
                continue
            c, s, li = float(m.group(2)), float(m.group(3)), float(m.group(4))
            calls += c
            ms += s
            lists += li
            n += 1
            per.append(s)
    per.sort()
    med = per[len(per) // 2] if per else float('nan')
    print('%-16s lines %4d  calls/frame %7.0f  thread-ms/frame %6.1f (median line %6.1f)  us/call %5.2f  lists %5.1f'
          % (label, n, calls / max(n, 1), ms / max(n, 1), med, 1000.0 * ms / max(calls, 1), lists / max(n, 1)))


def main(labels):
    if not labels:
        raise SystemExit(__doc__)
    for lb in labels:
        one(lb)
    envs = [env(lb) for lb in labels]
    keys = sorted(set().union(*envs))
    for k in keys:
        vals = [e.get(k, '-') for e in envs]
        if len(set(vals)) > 1:
            print('  differs: %s = %s' % (k, ' | '.join(vals)))


if __name__ == '__main__':
    main(sys.argv[1:])
