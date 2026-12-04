"""(Engineer I2) python prepcmp.py <label> ... : per run, medians over the gameplay lines (after the first phase with
>= 3000 draws) of the submitting thread's 'preparing per frame' stages, the process's CPU per frame (user / kernel), and
the kernel askings of the write watch."""
import re, sys, numpy as np
R = 'E:/crash/victory-scarlett-5080-runs'
rxp = re.compile(r'^(\S+)Z .*A/B phase \d+ bits \d+ on \[[^\]]*\]: (\d+) frames, mean [\d.]+ ms, median ([\d.]+), p90 [\d.]+, (\d+) draws')
rxprep = re.compile(r'^(\S+)Z .*preparing per frame, the submitting thread: ([\d.]+) ms asking the write watch .*?, ([\d.]+) putting the title.s bytes under flights. writes, ([\d.]+) in the lists. steps \(refreshes ([\d.]+) in .*?copies and fills ([\d.]+).*?\), ([\d.]+) snapshots, ([\d.]+) for copies in the card.s memory, ([\d.]+) sending the lists')
rxacc = re.compile(r'^(\S+)Z .*the process ran (\d+) ms user \+ (\d+) ms kernel')
rxask = re.compile(r'^(\S+)Z .*asking about title memory per frame, all threads: (\d+) kernel askings over (\d+) MB \(([\d.]+) ms.*?([\d.]+) ms changing protections')
names = ['ask', 'flights', 'steps', 'refresh', 'copies+fills', 'snap', 'card copies', 'send']
for lab in sys.argv[1:]:
    ph, prep, acc, ask = [], [], [], []
    for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
        m = rxp.search(ln)
        if m:
            ph.append((m.group(1), int(m.group(4)))); continue
        m = rxprep.search(ln)
        if m:
            prep.append((m.group(1), [float(x) for x in m.groups()[1:]])); continue
        m = rxacc.search(ln)
        if m:
            acc.append((m.group(1), int(m.group(2)), int(m.group(3)))); continue
        m = rxask.search(ln)
        if m:
            ask.append((m.group(1), int(m.group(2)), int(m.group(3)), float(m.group(4)), float(m.group(5))))
    g = [p for p in ph if p[1] >= 3000]
    if not g:
        print(lab, 'no gameplay'); continue
    t0 = g[0][0]
    P = np.array([v for t, v in prep if t >= t0])
    A = np.array([(u, k) for t, u, k in acc if t >= t0])
    K = np.array([v[1:] for v in ask if v[0] >= t0])
    print(f'{lab}: preparing (median ms a frame) ' + ', '.join(f'{n} {np.median(P[:, i]):.1f}' for i, n in enumerate(names)) +
          f'; process CPU user {np.median(A[:, 0]):.0f} kernel {np.median(A[:, 1]):.0f} ms a frame; askings {np.median(K[:, 0]):.0f} '
          f'({np.median(K[:, 1]):.0f} MB, {np.median(K[:, 2]):.1f} ms), protections {np.median(K[:, 3]):.1f} ms')
