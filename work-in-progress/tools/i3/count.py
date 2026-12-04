"""(Engineer I3) python count.py <label> <HH:MM:SS.fff UTC> <HH:MM:SS.fff UTC> : presents in (from, to] of the run's
present trace (wall clock as freeze.py), to turn a 1-s block's "per frame" figure into a total."""
import csv, datetime as dt, glob, os, sys
R = 'E:/crash/victory-scarlett-5080-runs'
lab = sys.argv[1]
bench = f'{R}/bench-{lab}'
pid = open(f'{bench}/game.pid', encoding='utf-8-sig').read().strip()
made = os.path.getctime(bench)
best = None
for p in glob.glob(f'{R}/frame-meter/native-present-{pid}-*.csv'):
    st = int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9
    if st >= made - 30 and (best is None or st < best[0]):
        best = (st, p)
st, path = best
day = dt.datetime.fromtimestamp(st, dt.timezone.utc).replace(hour=0, minute=0, second=0, microsecond=0).timestamp()
def sec(h):
    x = h.split(':'); return day + float(x[0]) * 3600 + float(x[1]) * 60 + float(x[2])
a, b = sec(sys.argv[2]), sec(sys.argv[3])
n = 0
with open(path, newline='') as fh:
    rd = csv.reader(fh); next(rd); q0 = None
    for r in rd:
        if len(r) < 6:
            continue
        q, f = int(r[4]), float(r[5]); q0 = q if q0 is None else q0
        t = st + (q - q0) / f
        if a < t <= b:
            n += 1
print(f'{lab}: {n} presents in ({sys.argv[2]}, {sys.argv[3]}]')
