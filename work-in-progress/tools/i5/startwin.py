"""(I5) startwin.py <label> [<label> ...] [--from 0] [--to 120]: frame times from the present trace (r3\\commonwin's
present()) in the window scene_at + from .. scene_at + to, as PC1's start table (startup-pipelines.md 4): frames,
mean, median, p99, longest, frames over 100 / 250 / >= 500 ms, and which capture frames fell in the window. Reads only.
"""
import os
import re
import sys

sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\r3')
from commonwin import present, pct  # noqa: E402

args = sys.argv[1:]
lo = float(args[args.index('--from') + 1]) if '--from' in args else 0.0
hi = float(args[args.index('--to') + 1]) if '--to' in args else 120.0
labels = [a for i, a in enumerate(args) if not a.startswith('--') and (i == 0 or not args[i - 1].startswith('--'))]
for lab in labels:
    bench, rows, anchor = present(lab)
    env = open(os.path.join(bench, 'env.txt'), encoding='utf-8-sig').read()
    caps = set()
    if re.search(r'^VICTORY_CAPTURE=', env, re.M):
        m = re.search(r'^VICTORY_CAPTURE_FRAMES=(.*)$', env, re.M)
        caps = {int(x) for x in m.group(1).split(',') if x.strip().isdigit()} if m else set()
    iv = [((t1 - t0) * 1000, f1) for (f0, t0), (f1, t1) in zip(rows, rows[1:]) if anchor + lo <= t1 < anchor + hi]
    ms = [m for m, _ in iv]
    if not ms:
        print(f'{lab}: no frames in the window')
        continue
    incap = sorted(f for _, f in iv if f in caps)
    print(f'{lab} [{lo:.0f}..{hi:.0f} s from scene_at]: {len(ms)} frames (title {iv[0][1]}..{iv[-1][1]}), mean {sum(ms)/len(ms):.1f}, '
          f'median {pct(ms, 50):.1f}, p99 {pct(ms, 99):.1f}, longest {max(ms):.0f} ms; >100 {sum(m > 100 for m in ms)}, '
          f'>250 {sum(m > 250 for m in ms)}, >=500 {sum(m >= 500 for m in ms)}; capture frames inside: {incap or "none"}')
