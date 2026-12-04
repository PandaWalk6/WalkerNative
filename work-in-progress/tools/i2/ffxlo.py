"""(Engineer I2) python ffxlo.py [since YYYY-MM-DD HH:MM] : for every bench-* run since then whose log has the told-FFX meter,
the told range [LO, HI) at the end of the run (from the last 3 MB of stderr.log), the run's frame ms (result.json), the
step meter's ffx_unskip ms a frame (if the build has it), and whether LO lies below 0x7_0000_0000 (inside the title's
buffer addresses)."""
import os, re, sys, json, glob, datetime, numpy as np
R = 'E:/crash/victory-scarlett-5080-runs'
since = datetime.datetime.strptime(' '.join(sys.argv[1:3]), '%Y-%m-%d %H:%M') if len(sys.argv) > 2 else datetime.datetime(2026, 11, 29)
rx = re.compile(r'old-path pages told in all in \[(0x[0-9a-f]+), (0x[0-9a-f]+)\)')
rxu = re.compile(r'ledger::ffx_unskip in Batch::add: ([\d.]+) in ([\d.]+) ms')
rows = []
for d in sorted(glob.glob(f'{R}/bench-*')):
    lf = os.path.join(d, 'stderr.log')
    if not os.path.exists(lf) or datetime.datetime.fromtimestamp(os.path.getmtime(lf)) < since:
        continue
    sz = os.path.getsize(lf)
    with open(lf, 'rb') as f:
        f.seek(max(0, sz - 3_000_000)); tail = f.read().decode('utf-8', 'replace')
    m = rx.findall(tail)
    if not m:
        continue
    lo, hi = (int(x, 16) for x in m[-1])
    if lo > hi:
        continue
    u = [float(b) for a, b in rxu.findall(tail) if float(a) >= 1000]
    try:
        r = json.load(open(os.path.join(d, 'result.json'), encoding='utf-8-sig'))
        fm = r.get('frame_ms'); con = r.get('console'); saves = 'ow' if 'mandy' in (r.get('settings', '') + str(r.get('saves', ''))) else ''
    except Exception:
        fm, con = None, None
    rows.append((os.path.basename(d)[6:], lo, hi, fm, con, np.median(u) if u else None, datetime.datetime.fromtimestamp(os.path.getmtime(lf))))
for lab, lo, hi, fm, con, u, t in sorted(rows, key=lambda x: x[6]):
    print(f'{t:%m-%d %H:%M} {lab:34} LO {lo:#014x} HI {hi:#014x} {"LOW" if lo < 0x7_0000_0000 else "   "} frame {fm if fm is not None else "-":>6} {con or "":9} unskip {"-" if u is None else f"{u:.2f} ms"}')
low = [r for r in rows if r[1] < 0x7_0000_0000]
print(f'{len(rows)} runs with the meter; LO below 0x7_0000_0000 in {len(low)}')
