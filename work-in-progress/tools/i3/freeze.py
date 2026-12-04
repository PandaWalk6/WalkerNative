"""(Engineer I3) python freeze.py <label> [<min ms>=400] : present intervals over <min ms> in a run's present trace,
with the guest frame, the second of the run and the wall-clock UTC of the present before and after the gap.
Wall clock = the trace file's start stamp (unix ns in its name) + QPC offset from the first present (as stability.py)."""
import csv, datetime as dt, glob, os, sys
R = 'E:/crash/victory-scarlett-5080-runs'
lab = sys.argv[1]
lim = float(sys.argv[2]) if len(sys.argv) > 2 else 400.0
bench = f'{R}/bench-{lab}'
pid = open(f'{bench}/game.pid', encoding='utf-8-sig').read().strip()
made = os.path.getctime(bench)
best = None
for p in glob.glob(f'{R}/frame-meter/native-present-{pid}-*.csv'):
    st = int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9
    if st >= made - 30 and (best is None or st < best[0]):
        best = (st, p)
st, path = best
rows = []
with open(path, newline='') as fh:
    rd = csv.reader(fh); next(rd)
    q0 = None
    for r in rd:
        if len(r) < 6:
            continue
        q, f = int(r[4]), float(r[5])
        q0 = q if q0 is None else q0
        rows.append((int(r[3]), st + (q - q0) / f))
def u(t):
    return dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime('%H:%M:%S.%f')[:-3]
print(f'{lab}: trace {os.path.basename(path)}, {len(rows)} presents, first {u(rows[0][1])} UTC')
for (fa, ta), (fb, tb) in zip(rows, rows[1:]):
    d = (tb - ta) * 1000
    if d >= lim:
        print(f'  {d:7.0f} ms  guest frame {fa}->{fb}  at {tb - st:6.1f} s  present before {u(ta)}  after {u(tb)} UTC')
