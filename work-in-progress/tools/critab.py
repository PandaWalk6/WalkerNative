"""python critab.py <bench-label> [--sched <npz>] [--min-draws 2500] [--skip 1.5]
Per A/B phase: bits, frames, median ms, draws, the submit thread's worked (behind line), THIN in translation,
and the crit meter (VICTORY_CRIT_METER) line averaged over the 1 s lines wholly inside the phase. Then per bits
value: mean of phase medians, and a regression of the median on kdraws + one dummy per switch bit.
With --sched: the scheduler census (schedstate.py npz) split by phase bits: running/ready/waiting per group."""
import re, sys, datetime, argparse, collections, statistics
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument("label")
ap.add_argument("--sched", default="")
ap.add_argument("--min-draws", type=float, default=2500)
ap.add_argument("--skip", type=float, default=1.5)
ap.add_argument("--max-ms", type=float, default=150)
a = ap.parse_args()
log = f"E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log"
TS = re.compile(r"^(\d{4}-\d\d-\d\dT[\d:.]+)Z\s+\w+\s+(\S+): (.*)$")
PH = re.compile(r"A/B phase (\d+) bits (\d+) on \[(.*?)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws a frame")
CRIT = re.compile(r"crit meter per frame.*?jobs ([\d.]+) ms wall, ([\d.]+) on a processor \(([-\d.]+) off\), ([\d.]+) jobs; its whole loop ([\d.]+) wall ([\d.]+) on a processor, idle in the line ([\d.]+); translating chunks ([\d.]+) thread-ms wall, ([\d.]+) on a processor \(([-\d.]+) off\), (\d+) chunks")
BEH = re.compile(r"that thread worked ([\d.]+) ms; threads of the title waited ([\d.]+) ms for room in the line, ([\d.]+) ms at presents")
SUBS = re.compile(r"submissions prepared by a thread of ours, per frame \(VICTORY_ASYNC_SUBMIT\): ([\d.]+) in .*?; ([\d.]+) of the submissions were prepared together")
THIN = re.compile(r"list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms")
FPS = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame")
CARD = re.compile(r"the card's clock per frame: nothing of ours queued ([\d.]+) ms")
ANSI = re.compile(r"\x1b\[[0-9;]*m")
rows, phases = [], []
for l in open(log, errors="replace"):
    m = TS.match(ANSI.sub("", l.rstrip("\n")))
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
    txt = m.group(3)
    p = PH.search(txt)
    if p:
        phases.append((t, int(p.group(1)), int(p.group(2)), int(p.group(4)), float(p.group(5)), float(p.group(6)), float(p.group(7)), int(p.group(8))))
        continue
    x = SUBS.search(txt)
    if x:
        rows.append((t, "subs", [float(v) for v in x.groups()]))
    for name, rx in (("crit", CRIT), ("beh", BEH), ("thin", THIN), ("fps", FPS), ("card", CARD)):
        x = rx.search(txt)
        if x:
            rows.append((t, name, [float(v) for v in x.groups()]))
            break
if len(phases) < 2:
    print("no phases"); sys.exit()
plen = statistics.median([b[0] - a_[0] for a_, b in zip(phases, phases[1:])])
print(f"phase length {plen:.1f} s, {len(phases)} phases")
out = []
hdr = f"{'ph':>3} {'bits':>4} {'frm':>4} {'median':>6} {'draws':>6} {'worked':>6} {'thin':>6} {'thin%':>5} {'jobsW':>6} {'jobsCPU':>7} {'loopW':>6} {'idle':>5} {'thinW':>6} {'thinCPU':>7} {'card_idle':>9} {'subs':>5} {'join':>5}"
print(hdr)
for (t, n, bits, frames, mean, med, p90, draws) in phases:
    t0 = t - plen
    sel = collections.defaultdict(list)
    for (tt, name, v) in rows:
        if t0 + a.skip + 1.0 <= tt <= t:
            sel[name].append(v)
    av = {k_: np.mean(np.array(v), axis=0) for k_, v in sel.items()}
    c = av.get("crit"); b = av.get("beh"); th = av.get("thin"); cd = av.get("card"); fp = av.get("fps")
    frame = fp[1] if fp is not None else mean
    thin_ms = th[1] if th is not None else float("nan")
    r = dict(ph=n, bits=bits, frames=frames, med=med, mean=mean, draws=draws, worked=b[0] if b is not None else np.nan,
             thin=thin_ms, thinpct=thin_ms / 4 / frame if th is not None else np.nan,
             jobsW=c[0] if c is not None else np.nan, jobsC=c[1] if c is not None else np.nan, loopW=c[4] if c is not None else np.nan,
             idle=c[6] if c is not None else np.nan, thinW=c[7] if c is not None else np.nan, thinC=c[8] if c is not None else np.nan,
             card=cd[0] if cd is not None else np.nan, t0=t0, t1=t,
             subs=av["subs"][0] if "subs" in av else np.nan, joined=av["subs"][1] if "subs" in av else np.nan)
    out.append(r)
    print(f"{n:3d} {bits:4d} {frames:4d} {med:6.1f} {draws:6d} {r['worked']:6.1f} {r['thin']:6.1f} {r['thinpct']:5.2f} {r['jobsW']:6.1f} {r['jobsC']:7.1f} {r['loopW']:6.1f} {r['idle']:5.1f} {r['thinW']:6.1f} {r['thinC']:7.1f} {r['card']:9.1f} {r['subs']:5.1f} {r['joined']:5.1f}")
keep = [r for r in out if r["draws"] >= a.min_draws and r["med"] < a.max_ms and r["frames"] >= 100]
print(f"\nkept {len(keep)} phases (draws >= {a.min_draws}, median < {a.max_ms})")
by = collections.defaultdict(list)
for r in keep:
    by[r["bits"]].append(r)
for bits in sorted(by):
    rs = by[bits]
    f = lambda k_: np.nanmean([r[k_] for r in rs])
    print(f"bits {bits}: n {len(rs)}  median {f('med'):.2f}  draws {f('draws'):.0f}  worked {f('worked'):.1f}  thin% {f('thinpct'):.2f}  jobs wall/cpu {f('jobsW'):.1f}/{f('jobsC'):.1f}  thin wall/cpu {f('thinW'):.1f}/{f('thinC'):.1f}  idle {f('idle'):.1f}  subs {f('subs'):.1f} joined {f('joined'):.1f}  card idle {f('card'):.1f}")
nb = max(1, max(r["bits"] for r in keep).bit_length()) if keep else 0
if keep and nb:
    X = np.array([[1, r["draws"] / 1000] + [(r["bits"] >> i) & 1 for i in range(nb)] + [j] for j, r in enumerate(keep)], float)
    for col in ("med", "mean"):
        y = np.array([r[col] for r in keep])
        cf, *_ = np.linalg.lstsq(X, y, rcond=None)
        res = y - X @ cf
        dof = max(1, len(y) - X.shape[1])
        s2 = res @ res / dof
        cov = s2 * np.linalg.pinv(X.T @ X)
        se = np.sqrt(np.diag(cov))
        terms = " ".join(f"{cf[2 + i]:+.2f}(se {se[2 + i]:.2f})*bit{i}" for i in range(nb))
        print(f"{col}: {cf[0]:.1f} + {cf[1]:.2f}*kdraws {terms} {cf[-1]:+.3f}*phase   sd {np.sqrt(s2):.2f} n {len(y)}")
if a.sched:
    z = np.load(a.sched)
    T, M, names = z["t"], z["states"], z["names"]
    def grp(nm):
        for g in ("victory-submit", "victory-list", "victory-wide", "victory-relay", "victory-land", "victory-heap-sync", "victory-aside"):
            if nm.startswith(g):
                return g
        return "victory-other" if nm.startswith("victory") else "title"
    groups = collections.defaultdict(list)
    for i, nm in enumerate(names):
        groups[grp(str(nm))].append(i)
    for bits in sorted(by):
        mask = np.zeros(len(T), bool)
        for r in by[bits]:
            mask |= (T >= r["t0"] + a.skip) & (T <= r["t1"])
        if not mask.any():
            continue
        line = []
        for g in ("victory-submit", "victory-list", "victory-wide", "victory-relay", "title"):
            C = M[mask][:, groups[g]].ravel()
            C = C[C != 65535]
            st = C // 64
            k_ = len(groups[g]) if g != "title" else 1
            nthreads = len(C) / mask.sum()
            line.append(f"{g} run {np.mean(st == 2) * nthreads:.2f} rdy {np.mean(np.isin(st, (1, 3, 7))) * nthreads:.2f} wait {np.mean(st == 5) * nthreads:.2f}")
        print(f"sched bits {bits} ({mask.sum()} samples): " + " | ".join(line))
