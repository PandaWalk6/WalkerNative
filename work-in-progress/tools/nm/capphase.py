"""capphase.py (engineer NM1): which A/B phase each capture of a same-run A/B was taken in (by the capture file's write
time against the run's 'A/B phase' lines; a capture within 1 s of a phase change is marked 'edge').
    python capphase.py <label> <captures folder>
Reads only."""
import datetime as dt
import glob
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import medline as ml  # noqa: E402

label, folder = sys.argv[1], sys.argv[2]
with open(os.path.join(ml.RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
    lines = fh.readlines()
rx = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]')
ends = []
for l in lines:
    if 'A/B phase' in l:
        m = rx.search(l)
        t = ml.stamp(l)
        if m and t:
            ends.append((t, int(m.group(1)), int(m.group(2)), m.group(3)))
for path in sorted(glob.glob(os.path.join(folder, 'frame-*.png')), key=lambda p: int(re.findall(r'\d+', os.path.basename(p))[0])):
    t = os.path.getmtime(path)
    ph = next(((n, b, on, e) for (e, n, b, on) in ends if e >= t), None)
    if ph is None:
        print(f'{os.path.basename(path):18} after the last phase line')
        continue
    n, b, on, e = ph
    prev = max([x[0] for x in ends if x[0] < t], default=0)
    edge = ' (edge)' if e - t < 1 or t - prev < 1 else ''
    print(f'{os.path.basename(path):18} phase {n:3} bits {b} on [{on}]{edge}  {dt.datetime.fromtimestamp(t).strftime("%H:%M:%S")}')
