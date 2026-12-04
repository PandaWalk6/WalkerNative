"""spans.py <label> [--bits B] [--skip-s S]: VICTORY_CARD_SPANS lines of a run (engineer CC): per 1-s window the
submissions, their summed working time, the idle time between them, the longest one; given as distributions over the
windows (median, p90, p99, max) per arm, and, for each present interval over 100 ms (the present trace), the window it
fell in: that window's longest submission and idle time (is the hitch on the card, or not)."""
import argparse
import datetime as dt
import os
import re
import sys

sys.path.insert(0, os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')))
import stability as st  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip-s', type=float, default=150)
ap.add_argument('--from-epoch', type=float, default=0)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
rxs = re.compile(r"^(\S+)Z .*the card's own stamps per frame: ([\d.]+) submissions, working ([\d.]+) ms, idle between them ([\d.]+) ms, the longest ([\d.]+) ms")
rxp = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits (\d+) on')
rxf = re.compile(r'^(\S+)Z .*INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame')
# cardcopy-7 on: each frame's own figures (working, longest idle gap, longest submission)
rxb = re.compile(r"^(\S+)Z .*the card's own stamps by frame \(engineer CC\), \d+ frames: working ms \[([^\]]*)\]; longest idle gap ms \[([^\]]*)\]; longest submission ms \[([^\]]*)\]")
wins, ends, first, byf = [], [], None, []


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


with open(os.path.join(st.RUNS, 'bench-' + a.label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
    for line in fh:
        line = ansi.sub('', line)
        m = rxs.match(line)
        if m:
            wins.append((ts(m.group(1)), float(m.group(2)), float(m.group(3)), float(m.group(4)), float(m.group(5))))
            continue
        m = rxp.match(line)
        if m:
            ends.append((ts(m.group(1)), int(m.group(3)) & 1))
            continue
        m = rxb.match(line)
        if m:
            cols = [[float(x) for x in g.split()] for g in m.groups()[1:]]
            for w_, g_, l_ in zip(*cols):
                byf.append((ts(m.group(1)), w_, g_, l_))
            continue
        if first is None and rxf.match(line):
            first = ts(rxf.match(line).group(1))
if not wins:
    raise SystemExit('no VICTORY_CARD_SPANS lines')
t_from = max((first or wins[0][0]) + a.skip_s, a.from_epoch)


def arm(t):
    # A window line is of submissions stamped ~1.4 s earlier (read back a ring of 512 submissions later) over the
    # second before it: a line belongs to phase N only from 3 s after phase N-1's end line to phase N's end line.
    prev = None
    for te, b in ends:
        if t <= te:
            if prev is None or t >= prev + 3.0:
                return b
            return None
        prev = te
    return None if ends else 0


def dist(x):
    s = sorted(x)
    if not s:
        return 'n 0'
    return f'median {st.pct(s, 50):.1f}, p90 {st.pct(s, 90):.1f}, p99 {st.pct(s, 99):.1f}, max {s[-1]:.1f} (n {len(s)})'


for b in ((0, 1) if ends else (0,)):
    w = [x for x in wins if x[0] >= t_from and arm(x[0]) == b]
    print(f'{a.label} arm {b}: windows {len(w)}')
    print(f'  submissions a frame: {dist([x[1] for x in w])}')
    print(f'  working ms a frame (sum of submissions): {dist([x[2] for x in w])}')
    print(f'  idle between ms a frame: {dist([x[3] for x in w])}')
    print(f'  longest submission in the window, ms: {dist([x[4] for x in w])}')
    print(f'  working + idle ms a frame (the card\'s frame): {dist([x[2] + x[3] for x in w])}')
    f = [x for x in byf if x[0] >= t_from and arm(x[0]) == b]
    if f:
        print(f'  BY FRAME ({len(f)} frames): working ms {dist([x[1] for x in f])}')
        print(f'    longest idle gap ms {dist([x[2] for x in f])}')
        print(f'    longest submission ms {dist([x[3] for x in f])}')
# hitches from the present trace
try:
    r = st.load(a.label, skip=0)
    t0 = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
    hitches = [(t0 + at, v) for at, v in zip(r['at'], r['iv']) if v > 100 and t0 + at >= t_from]
except SystemExit as e:
    hitches = []
    print(e)
print(f'present intervals over 100 ms after {a.skip_s:.0f} s: {len(hitches)}')
for t, v in sorted(hitches, key=lambda h: -h[1])[:15]:
    w = min(wins, key=lambda x: abs(x[0] - t))
    # the window line is logged at the end of its second
    w = next((x for x in wins if x[0] >= t), w)
    print(f'  {v:6.0f} ms at {dt.datetime.utcfromtimestamp(t).strftime("%H:%M:%S")}Z: its window: {w[1]:.1f} submissions, working {w[2]:.1f} ms, idle {w[3]:.1f} ms, longest submission {w[4]:.1f} ms')
