import csv, sys, glob, statistics as st
for label in sys.argv[1:]:
    pid = open(f'bench-{label}/game.pid').read().strip()
    fs = sorted(glob.glob(f'frame-meter/native-present-{pid}-*.csv'), key=lambda p: -__import__("os").path.getmtime(p))
    rows = list(csv.DictReader(open(fs[0])))
    by = {}; allv = []
    for a, b in zip(rows, rows[1:]):
        if a['SwapChainAddress'] != b['SwapChainAddress'] or int(b['GuestFrame']) != int(a['GuestFrame']) + 1 or int(b['NativePresentSequence']) != int(a['NativePresentSequence']) + 1: continue
        g = int(b['GuestFrame'])
        if g < 3451: continue
        ms = 1000.0 * (int(b['ReturnQPC']) - int(a['ReturnQPC'])) / int(b['QPCFrequency'])
        by.setdefault(g % 64, []).append(ms); allv.append(ms)
    med = {r: st.median(v) for r, v in by.items()}
    top = sorted(med.items(), key=lambda x: -x[1])[:4]
    worst = top[0][0]; others = [x for r, v in by.items() if r != worst for x in v]
    w = by[worst]
    print(f'{label}: n {len(allv)}, median all {st.median(allv):.1f}; slot {worst}: median {st.median(w):.1f}, >50 {100*sum(x>50 for x in w)/len(w):.1f} %, >100 {100*sum(x>100 for x in w)/len(w):.1f} %; other slots: median {st.median(others):.1f}, >50 {100*sum(x>50 for x in others)/len(others):.2f} %, >100 {100*sum(x>100 for x in others)/len(others):.2f} %; top slots {[(r, round(m,1)) for r, m in top]}')
    m8 = {}
    for r, v in by.items():
        if r != worst: m8.setdefault(r % 8, []).extend(v)
    print('   by frame % 8 (worst slot left out):', {k: round(st.median(v), 1) for k, v in sorted(m8.items())})