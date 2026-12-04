"""(Engineer I2) python runcmp.py <label> ... : per run, over the gameplay phases (>= 3000 draws): phase median frame
ms, the process's CPU per frame (user+kernel, 'frame account' lines) and as busy processors (CPU ms / frame ms), the
list calls translated per frame and their thread ms, pipelines pending lines, and per-second wall clock span."""
import re, sys, numpy as np
R = 'E:/crash/victory-scarlett-5080-runs'
rxp = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
rxa = re.compile(r'^(\S+)Z .*frame account per frame: .*?the process ran (\d+) ms user \+ (\d+) ms kernel')
rxt = re.compile(r'^(\S+)Z .*list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms \(all threads\)')
rxpp = re.compile(r'pipelines pending: (\d+) distinct')
rxmk = re.compile(r'pipelines? (?:made|created)[^\d]*(\d+)')
for lab in sys.argv[1:]:
    ph, acc, thn, pend = [], [], [], []
    for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
        m = rxp.search(ln)
        if m:
            ph.append((m.group(1), int(m.group(2)), float(m.group(6)), int(m.group(8)), int(m.group(4)))); continue
        m = rxa.search(ln)
        if m:
            acc.append((m.group(1), int(m.group(2)), int(m.group(3)))); continue
        m = rxt.search(ln)
        if m:
            thn.append((m.group(1), int(m.group(2)), float(m.group(3)))); continue
        m = rxpp.search(ln)
        if m:
            pend.append(int(m.group(1)))
    g = [p for p in ph if p[3] >= 3000 and p[2] < 150 and p[4] >= 100]
    if not g:
        print(lab, 'no gameplay phases'); continue
    t0 = g[0][0]
    # gameplay window: lines after the first gameplay phase's start (approx: its end time minus 20 s)
    a = [x for x in acc if x[0] >= t0]
    t = [x for x in thn if x[0] >= t0 and x[1] >= 20000]
    fm = float(np.median([p[2] for p in g]))
    cpu = np.median([x[1] + x[2] for x in a]) if a else float('nan')
    ker = np.median([x[2] for x in a]) if a else float('nan')
    print(f'{lab}: {len(g)} phases, frame median {fm:.1f} ms at {np.median([p[3] for p in g]):.0f} draws; '
          f'process CPU/frame median {cpu:.0f} ms (kernel {ker:.0f}) = {cpu / fm:.1f} busy processors at that frame; '
          f'list calls/frame {np.median([x[1] for x in t]) if t else 0:.0f} in {np.median([x[2] for x in t]) if t else 0:.1f} thread-ms; '
          f'pending pipelines max {max(pend) if pend else 0}')
