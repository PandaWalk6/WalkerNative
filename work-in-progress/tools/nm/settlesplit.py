"""settlesplit.py (NM1): the 'submissions sent ahead' line's settles for title memory read, split by reader, per window."""
import datetime as dt, os, re, statistics as st, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability
L = sys.argv[1]
r = stability.load(L, skip=0)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
RX = re.compile(r'([\d.]+) ms waiting for the card in them; .*?title memory read ([\d.]+) \(by a buffer copy ([\d.]+), a fill of upload memory ([\d.]+), a texture ([\d.]+)\)')
ev = []
for line in open(os.path.join(stability.RUNS, 'bench-' + L, 'stderr.log'), encoding='utf-8', errors='replace'):
    if 'submissions sent ahead per frame' in line:
        m = RX.search(line)
        if m:
            t = dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp() - start
            ev.append((t, [float(x) for x in m.groups()]))
print(f'{L}: settles ("sent ahead" line), per frame; mean over the lines in the window')
for w0, w1 in ((400, 500), (600, 700)):
    xs = [g for t, g in ev if w0 < t <= w1]
    print(f'{w0}-{w1}: {len(xs)} lines; ms waiting for the card in settles {st.mean(g[0] for g in xs):.2f}; settles for title memory read '
          f'{st.mean(g[1] for g in xs):.2f} (buffer copy {st.mean(g[2] for g in xs):.2f}, fill of upload memory {st.mean(g[3] for g in xs):.2f}, '
          f'a texture {st.mean(g[4] for g in xs):.2f})')
