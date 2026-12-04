"""Baseline runs: result.json frame figures, THIN thread-ms a frame and submit steps (1 s lines, after skip s)."""
import json, re, sys, statistics
from datetime import datetime
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
for d in sys.argv[1:]:
    r = json.load(open(d + '/result.json', encoding='utf-8-sig'))
    thin, steps, fills, draws = [], [], [], []
    t0 = None
    for line in open(d + '/stderr.log', encoding='utf-8', errors='replace'):
        m = ts_re.match(line)
        if not m:
            continue
        t = datetime.fromisoformat(m.group(1)).timestamp()
        if 'list calls translated by threads of ours per frame' in line:
            mm = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', line)
            if mm:
                if t0 is None:
                    t0 = t
                thin.append((t - t0, float(mm.group(2))))
        elif 'preparing per frame, the submitting thread' in line:
            mm = re.search(r'([\d.]+) in the lists. steps .*?copies and fills ([\d.]+)', line)
            if mm and t0 is not None:
                steps.append((t - t0, float(mm.group(1)), float(mm.group(2))))
    keys = ['fps', 'frame_ms', 'samples', 'complete', 'forced_shutdown', 'buffer_ms', 'texture_ms']
    print(d.split('/')[-1], {k: r.get(k) for k in keys})
    for lo, hi in [(60, 200), (200, 330), (330, 460)]:
        th = [v for (t, v) in thin if lo <= t < hi]
        st = [v for (t, v, _) in steps if lo <= t < hi]
        fi = [v for (t, _, v) in steps if lo <= t < hi]
        if th:
            print(f"   {lo:3d}-{hi:3d}s THIN {statistics.median(th):6.1f} thread-ms/frame  submit steps {statistics.median(st) if st else float('nan'):5.1f}  fills {statistics.median(fi) if fi else float('nan'):4.1f}  (n {len(th)})")
    # frame summary lines, if any
