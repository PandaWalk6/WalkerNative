"""medline.py (engineer NM1, 2026-12-03): the five-second meter lines of a run, each number replaced by its median over
the scored part of the run (from result.json's scene_at, i.e. the first 3D report of 1000+ draws plus 60 s; or, without
it, 60 s after the first frame line with >= 2000 draws). Lines are matched by a substring; a line kind whose numbers
change in count between windows is reported per count. Reads only.

    python medline.py <label> "<substring>" ["<substring>" ...] [--arm on|off --switch NAME] [--p 50] [--width 0]

--arm/--switch: only windows inside A/B phases where NAME was on (or off) (the 'A/B phase N bits B on [...]' lines).
"""
import datetime as dt
import json
import os
import re
import statistics as st
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))
NUM = re.compile(r'(?<![\w.])-?\d+(?:\.\d+)?(?![\w])')
FRAME = re.compile(r'([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame')
PHASE = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]')


def stamp(line):
    try:
        return dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
    except ValueError:
        return None


def scored_start(label, lines):
    rj = os.path.join(RUNS, 'bench-' + label, 'result.json')
    if os.path.exists(rj):
        with open(rj, encoding='utf-8-sig') as fh:
            res = json.load(fh)
        if res.get('scene_at'):
            try:
                return dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
            except ValueError:
                pass
    for l in lines:
        m = FRAME.search(l)
        if m and int(m.group(3)) >= 2000:
            t = stamp(l)
            if t:
                return t + 60
    return 0


def phases(lines, switch):
    """(begin, end, on) of each A/B phase: a phase ends at its own line."""
    out, prev = [], None
    for l in lines:
        if 'A/B phase' not in l:
            continue
        m = PHASE.search(l)
        t = stamp(l)
        if not m or t is None:
            continue
        if prev is not None:
            out.append((prev, t, switch in [s.strip() for s in m.group(3).split(',')]))
        prev = t
    return out


def main():
    a = sys.argv[1:]
    label = a[0]
    opts = {}
    subs = []
    i = 1
    while i < len(a):
        if a[i].startswith('--'):
            opts[a[i][2:]] = a[i + 1]
            i += 2
        else:
            subs.append(a[i])
            i += 1
    p = float(opts.get('p', 50))
    with open(os.path.join(RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
        lines = fh.readlines()
    t0 = scored_start(label, lines)
    arm = opts.get('arm')
    ph = phases(lines, opts['switch']) if arm else []
    for sub in subs:
        groups = {}
        for l in lines:
            if sub not in l:
                continue
            t = stamp(l)
            if t is None or t < t0:
                continue
            if arm:
                inside = [on for (b, e, on) in ph if b + 2 <= t <= e]
                if not inside or inside[0] != (arm == 'on'):
                    continue
            body = l[27:].rstrip()
            nums = NUM.findall(body)
            groups.setdefault(len(nums), []).append((body, [float(x) for x in nums]))
        if not groups:
            print(f'[{sub}] no lines')
            continue
        for n, rows in sorted(groups.items(), key=lambda kv: -len(kv[1])):
            cols = list(zip(*[r[1] for r in rows]))
            def q(c):
                s = sorted(c)
                k = (len(s) - 1) * p / 100.0
                lo = int(k)
                hi = min(lo + 1, len(s) - 1)
                return s[lo] + (s[hi] - s[lo]) * (k - lo)
            meds = [q(c) for c in cols]
            it = iter(meds)
            tmpl = rows[-1][0]
            out = NUM.sub(lambda m: f'{next(it):.4g}', tmpl)
            print(f'[{len(rows)} windows] {out}')
            if len(groups) > 1:
                break


if __name__ == '__main__':
    main()
