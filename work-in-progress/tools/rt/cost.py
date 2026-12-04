"""(Engineer RT2) A rays off/on cost pair cut at the same seconds after each arm's first present.

    python -I cost.py <off label> <on label> [<from s> <to s>]

Present times from frame-meter\\native-present-<pid>-<start ns>.csv (absolute: start + QPC delta, as stability.py).
Without <from> <to>: from 60 s after the later of the ON arm's "structure builder runs" line and both arms' first
"pipelines pending: 0", to 5 s before the earlier arm's last present. Per arm: frames, median, mean, p95, p99, longest,
share over 35 / 50 / 100 ms; and the window in UTC for rtwin.py-style meter means (printed). Reads only.
"""
import csv
import datetime as dt
import glob
import os
import re
import statistics as st
import sys

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ansi = re.compile(r'\x1b\[[0-9;]*m')
ts = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')


def presents(label):
    pid = open(f'{RUNS}/bench-{label}/game.pid', encoding='utf-8-sig').read().strip()
    made = os.path.getctime(f'{RUNS}/bench-{label}')
    best = None
    for path in glob.glob(f'{RUNS}/frame-meter/native-present-{pid}-*.csv'):
        start = int(os.path.basename(path).rsplit('-', 1)[1].split('.')[0]) / 1e9
        if start >= made - 30 and (best is None or start < best[0]):
            best = (start, path)
    start, path = best
    out, q0 = [], None
    with open(path, newline='') as fh:
        rd = csv.reader(fh)
        next(rd, None)
        for row in rd:
            if len(row) < 6:
                continue
            q, f = int(row[4]), float(row[5])
            q0 = q if q0 is None else q0
            out.append(start + (q - q0) / f)
    return out


def first_line(label, needle):
    for raw in open(f'{RUNS}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        line = ansi.sub('', raw)
        if needle in line:
            m = ts.match(line)
            if m:
                return dt.datetime.fromisoformat(m.group(1)).replace(tzinfo=dt.timezone.utc).timestamp()
    return None


def utc(t):
    return dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime('%H:%M:%S')


off, on = sys.argv[1], sys.argv[2]
P = {l: presents(l) for l in (off, on)}
if len(sys.argv) > 4:
    lo, hi = float(sys.argv[3]), float(sys.argv[4])
else:
    marks = []
    b = first_line(on, 'the ray-tracing structure builder runs')
    if b:
        marks.append(b - P[on][0])
    for l in (off, on):
        p0 = None
        for raw in open(f'{RUNS}/bench-{l}/stderr.log', encoding='utf-8', errors='replace'):
            line = ansi.sub('', raw)
            if re.search(r'pipelines pending: 0 distinct', line):
                m = ts.match(line)
                p0 = dt.datetime.fromisoformat(m.group(1)).replace(tzinfo=dt.timezone.utc).timestamp()
                break
        if p0:
            marks.append(p0 - P[l][0])
    lo = max(marks) + 60 if marks else 120
    hi = min(P[l][-1] - P[l][0] for l in P) - 5
print(f'window: {lo:.0f} s to {hi:.0f} s after each arm\'s first present')
for l in (off, on):
    t = P[l]
    kept = [x for x in t if t[0] + lo <= x <= t[0] + hi]
    iv = sorted((b - a) * 1000 for a, b in zip(kept, kept[1:]))
    n = len(iv)
    q = lambda p: iv[min(n - 1, int(n * p))]
    share = lambda ms: 100.0 * sum(x > ms for x in iv) / n
    print(f'{l}: {n} frames, median {st.median(iv):.1f} ms, mean {st.mean(iv):.1f}, p95 {q(0.95):.1f}, p99 {q(0.99):.1f}, '
          f'longest {iv[-1]:.0f}; over 35 ms {share(35):.1f} %, over 50 ms {share(50):.2f} %, over 100 ms {share(100):.2f} % '
          f'({sum(x > 100 for x in iv)} frames); UTC {utc(t[0] + lo)}-{utc(t[0] + hi)}')
