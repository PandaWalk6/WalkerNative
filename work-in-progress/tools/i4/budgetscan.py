r"""(Engineer I4) python budgetscan.py [--since 'YYYY-MM-DD HH:MM'] [--gap 500] [--near 10] [labels...]

For each finished bench run (result.json; default: folders made since --since, local time): present gaps of --gap ms
or more after the scored start (present trace, as r3\commonwin.py reads it), and every "the system changed the
budget of the card's memory" line. Prints the runs that have either, the gaps with the budget lines within --near s
of them, and the budget lines. Reads only.
"""
import datetime as dt
import glob
import os
import re
import sys

sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\r3')
from commonwin import present  # noqa: E402

R = r'E:\crash\victory-scarlett-5080-runs'
RX = re.compile(r"^(\S+)Z .*the system changed the budget of the card's memory from (\d+) MB to (\d+) MB \(frame (\d+)\)")


def opt(name, default):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default


since = dt.datetime.strptime(opt('--since', '2026-11-30 12:00'), '%Y-%m-%d %H:%M').timestamp()
gap_ms, near, after = float(opt('--gap', 500)), float(opt('--near', 10)), float(opt('--after', 0))
labels = [a for i, a in enumerate(sys.argv[1:], 1) if not a.startswith('--') and sys.argv[i - 1] not in ('--since', '--gap', '--near', '--after')]
if not labels:
    labels = sorted((os.path.getctime(d), os.path.basename(d)[6:]) for d in glob.glob(os.path.join(R, 'bench-*'))
                    if os.path.getctime(d) >= since and os.path.exists(os.path.join(d, 'result.json')))
    labels = [l for _, l in labels]
u = lambda t: dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime('%H:%M:%S.%f')[:-3]
tot = dict(runs=0, gaps=0, gap_runs=0, bud_runs=0, both=0)
for lab in labels:
    try:
        bench, rows, anchor = present(lab)
    except Exception as e:  # no present trace / no scene_at
        print(f'{lab}: skipped ({type(e).__name__})')
        continue
    tot['runs'] += 1
    gaps = [(f0, t0, t1) for (f0, t0), (f1, t1) in zip(rows, rows[1:]) if t0 >= anchor + after and (t1 - t0) * 1000 >= gap_ms]
    bud = []
    for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
        if 'changed the budget' in ln:
            m = RX.match(ln)
            if m:
                t = dt.datetime.fromisoformat(m.group(1) + '+00:00').timestamp()
                bud.append((t, int(m.group(2)), int(m.group(3)), int(m.group(4))))
    if not gaps and not bud:
        continue
    tot['gaps'] += len(gaps)
    tot['gap_runs'] += bool(gaps)
    tot['bud_runs'] += bool(bud)
    tot['both'] += bool(gaps and bud)
    late = [b for b in bud if b[0] >= anchor]
    print(f'\n{lab}: {len(gaps)} gaps >= {gap_ms:.0f} ms after the scored start; budget changes {len(bud)} ({len(late)} after the scored start)')
    for f0, t0, t1 in gaps:
        hit = [b for b in bud if t0 - near <= b[0] <= t1 + near]
        hs = '; '.join(f'{u(b[0])} ({b[0] - t0:+.1f} s) {b[1]}->{b[2]} MB' for b in hit) or 'none'
        print(f'  gap {1000 * (t1 - t0):.0f} ms after frame {f0} at {u(t0)} UTC (+{t0 - anchor:.0f} s): budget lines within {near:.0f} s: {hs}')
    if bud:
        print('  budget lines: ' + ', '.join(f'{u(b[0])} (+{b[0] - anchor:.0f} s) {b[1]}->{b[2]}' for b in bud[:14]) + (' ...' if len(bud) > 14 else ''))
print(f'\n{tot["runs"]} runs read; with gaps: {tot["gap_runs"]} ({tot["gaps"]} gaps); with budget changes: {tot["bud_runs"]}; with both: {tot["both"]}')
