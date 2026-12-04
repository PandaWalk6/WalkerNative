"""python poolrun.py <label> ...  : one line per whole bench run (worker-pool experiment).

Gameplay window = from the start of the first A/B phase line with >= 3000 draws to the end of the last one
(phases are 20 s; VICTORY_AB=20,VICTORY_NOOP_PHASE). Prints: phases kept, median of phase medians, median draws,
mean of phase p90s; the worst 1-s frame-rate line (ms/frame) and how many 1-s lines were over 60 ms; seconds from
the first log line to result.json's scene_at (time to gameplay); averages over the window of the crit meter
(submit jobs wall / CPU, its whole loop wall / CPU, idle; THIN wall / CPU), the THIN line's thread-ms, the
behind line's 'worked', and the pool meter (title workers' CPU ms per pool, credit waits, processors busy);
counts of audio underrun / starvation lines and of WARN/ERROR lines naming the pools."""
import re, sys, json, datetime, statistics as st

PH = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
TS = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
FPS = re.compile(r'victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame')
CRIT = re.compile(r'submitting thread jobs ([\d.]+) ms wall, ([\d.]+) on a processor .*?its whole loop ([\d.]+) wall ([\d.]+) on a processor, idle in the line ([\d.]+); translating chunks ([\d.]+) thread-ms wall, ([\d.]+) on a processor')
THIN = re.compile(r'list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms')
WORKED = re.compile(r'that thread worked ([\d.]+) ms')
POOL = re.compile(r'pool 0 ([\d.]+) ms \((\d+) threads\), pool 1 ([\d.]+) ms \((\d+)\), pool 3 ([\d.]+) ms \((\d+)\), pool 2 ([\d.]+) ms \((\d+)\), all ([\d.]+) ms; credit waits ([\d.]+) a frame, ([\d.]+) ms, out-of-credit kicks ([\d.]+); processors busy: this process ([\d.]+), the machine ([\d.]+)')


def t(line):
    m = TS.match(line)
    return datetime.datetime.fromisoformat(m.group(1)[:26]) if m else None


def avg(rows, k):
    v = [r[k] for r in rows]
    return st.mean(v) if v else float('nan')


for lab in sys.argv[1:]:
    d = f'E:/crash/victory-scarlett-5080-runs/bench-{lab}'
    L = open(f'{d}/stderr.log', encoding='utf-8', errors='replace').read().splitlines()
    first = next(t(l) for l in L if t(l))
    phases = []
    for l in L:
        m = PH.search(l)
        if m:
            p = tuple(float(x) for x in m.groups())
            phases.append((t(l), p))
    keep = [(ts, p) for ts, p in phases if p[6] >= 3000 and p[4] < 150 and p[2] >= 100]
    if not keep:
        print(f'{lab}: no gameplay phases'); continue
    lo = keep[0][0] - datetime.timedelta(seconds=20)
    hi = keep[-1][0]
    win = [l for l in L if (x := t(l)) and lo <= x <= hi]
    fps = [(float(m.group(2)), int(m.group(3))) for l in win if (m := FPS.search(l))]
    fps = [f for f in fps if f[1] >= 1000]
    crit = [tuple(float(x) for x in m.groups()) for l in win if (m := CRIT.search(l))]
    thin = [tuple(float(x) for x in m.groups()) for l in win if (m := THIN.search(l))]
    worked = [(float(m.group(1)),) for l in win if (m := WORKED.search(l))]
    pool = [tuple(float(x) for x in m.groups()) for l in win if (m := POOL.search(l))]
    try:
        r = json.load(open(f'{d}/result.json', encoding='utf-8-sig'))
        sa = datetime.datetime.strptime(r['scene_at'][:19], '%m/%d/%Y %H:%M:%S')
        load = (sa - first.replace(microsecond=0)).total_seconds()
    except Exception:
        load = float('nan')
    under = sum(1 for l in L if re.search(r'underrun|starv', l, re.I))
    warn = sum(1 for l in L if ('WARN' in l[:40] or 'ERROR' in l[:40]) and 'pool' in l.lower())
    med = st.median(p[4] for _, p in keep)
    dr = st.median(p[6] for _, p in keep)
    p90 = st.mean(p[5] for _, p in keep)
    worst = max((f[0] for f in fps), default=float('nan'))
    over = sum(1 for f in fps if f[0] > 60)
    print(f'{lab}: {len(keep)} ph, median {med:.1f} ms @ {dr:.0f} draws, p90 {p90:.1f}; worst 1s {worst:.1f} ms, >60ms {over}/{len(fps)}; '
          f'to gameplay {load:.0f} s; submit jobs {avg(crit,0):.1f}/{avg(crit,1):.1f} cpu, loop {avg(crit,2):.1f}/{avg(crit,3):.1f}, idle {avg(crit,4):.1f}; '
          f'THIN {avg(crit,5):.0f}/{avg(crit,6):.0f} cpu thread-ms, line {avg(thin,1):.0f}; worked {avg(worked,0):.1f}; '
          f'title workers p0 {avg(pool,0):.1f} p1 {avg(pool,2):.1f} p3 {avg(pool,4):.1f} p2 {avg(pool,6):.1f} all {avg(pool,8):.1f} ms; '
          f'credit {avg(pool,9):.2f}/f {avg(pool,10):.3f} ms kicks {avg(pool,11):.2f}; busy proc {avg(pool,12):.1f} machine {avg(pool,13):.1f}; '
          f'underrun lines {under}, pool warns {warn}')
