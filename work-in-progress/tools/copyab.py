"""python copyab.py <bench-dir> [--min-draws 3000] [--like 400] : copy-cost meters split by VICTORY_AB phase
(2026-11-29, copy-cost anatomy).

Every 5-s meter window (the lines copyfit.py reads; its PAT/NAMES are taken from that file) that lies wholly inside
one A/B phase (the phase's first 2 s left out) gets that phase's bits. Each ON phase (bit 0 set) is paired with the mean
of its OFF neighbours (phase number - 1 and + 1): the phase line's frame median/mean and every meter, ON - OFF.
"""
import re, sys, os, datetime, argparse, collections
import numpy as np

ap = argparse.ArgumentParser()
ap.add_argument("bench"); ap.add_argument("--min-draws", type=float, default=3000); ap.add_argument("--like", type=float, default=400)
ap.add_argument("--keys", default="frame_ms,draws,prep,copy_ms,copy_mb,refresh_ms,fills_ms,card_ms,ask_ms,refreshes,flushes,known_clean,walks,pages_walked,pages_taken,take_n,take_ms,take_mb,read_n,read_ms,read_mb,ask_n,ask_ms2,guard_n,guard_ms,kern_n,watches,watch_ms,checked_mb,unchanged_mb,tcopies,tcopy_mb,rsteps,subs,moves_ms")
args = ap.parse_args()
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "copyfit.py"), encoding="utf-8").read()
ns = {"re": re}
exec(src[src.index("ANSI = "):src.index("rows = []")], ns)
ANSI, TS, PAT, NAMES = ns["ANSI"], ns["TS"], ns["PAT"], ns["NAMES"]

frames, meters, phases = [], collections.defaultdict(list), []
for l in open(os.path.join(args.bench, "stderr.log"), encoding="utf-8", errors="replace"):
    l = ANSI.sub("", l)
    m = TS.match(l)
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
    text = m.group(3)
    for kind, rx in PAT.items():
        mm = rx.search(text)
        if not mm:
            continue
        if kind == "phase":
            g = mm.groups()
            phases.append(dict(t=t, n=int(g[0]), bits=int(g[1]), frames=float(g[3]), mean=float(g[4]), median=float(g[5]), p90=float(g[6]), pdraws=float(g[7])))
        else:
            vals = dict(zip(NAMES[kind].split(), (float(x) for x in mm.groups())))
            (frames if kind == "frame" else meters[kind]).append((t, vals))
        break
# phase k spans (end of phase k-1, end of phase k]
P = {}
for i, p in enumerate(phases):
    start = phases[i - 1]["t"] if i else p["t"] - 1e9
    P[p["n"]] = dict(p, start=start)
    P[p["n"]]["win"] = []
for t, v in meters["copies"]:
    for p in P.values():
        if p["start"] + 2.0 + 5.0 <= t <= p["t"]:
            row = dict(v)
            inside = [fv for ft, fv in frames if t - 5 < ft <= t]
            if inside:
                row["frame_ms"] = 1000 * len(inside) / sum(f["fps"] for f in inside)
                for k in ("prep", "copy_ms", "copy_mb", "draws"):
                    row[k] = sum(f[k] for f in inside) / len(inside)
            for kind in ("prep", "flush", "walks", "split", "wide"):
                near = [(abs(mt - t), mv) for mt, mv in meters[kind] if abs(mt - t) < 3.0]
                if near:
                    row.update(min(near, key=lambda x: x[0])[1])
            p["win"].append(row)
            break
keys = args.keys.split(",")
def pmean(p, k):
    xs = [w[k] for w in p["win"] if k in w]
    return float(np.mean(xs)) if xs else float("nan")
print(f"{len(phases)} phase lines; meter windows inside phases: {sum(len(p['win']) for p in P.values())}")
print("phase bits  frames  median   mean  pdraws  windows  " + " ".join(f"{k[:9]:>9s}" for k in keys[:12]))
for n in sorted(P):
    p = P[n]
    if p["pdraws"] < args.min_draws:
        continue
    print(f"{n:5d} {p['bits']:4d} {p['frames']:7.0f} {p['median']:7.1f} {p['mean']:6.1f} {p['pdraws']:7.0f} {len(p['win']):8d}  " + " ".join(f"{pmean(p, k):9.1f}" for k in keys[:12]))
pairs = []
for n in sorted(P):
    p = P[n]
    if not (p["bits"] & 1) or p["pdraws"] < args.min_draws:
        continue
    nb = [P[m] for m in (n - 1, n + 1) if m in P and not (P[m]["bits"] & 1) and P[m]["pdraws"] >= args.min_draws]
    if not nb:
        continue
    d = {"n": n, "median": p["median"] - np.mean([q["median"] for q in nb]), "mean": p["mean"] - np.mean([q["mean"] for q in nb]),
         "pdraws": p["pdraws"] - np.mean([q["pdraws"] for q in nb]), "on_draws": p["pdraws"]}
    for k in keys:
        a = pmean(p, k); b = np.nanmean([pmean(q, k) for q in nb]) if any(not np.isnan(pmean(q, k)) for q in nb) else float("nan")
        d[k] = a - b
        d["on_" + k] = a; d["off_" + k] = b
    pairs.append(d)
print(f"\n{len(pairs)} pairs (ON phase minus the mean of its OFF neighbours):")
for d in pairs:
    print(f"  phase {d['n']:3d}: median {d['median']:+6.2f}  mean {d['mean']:+6.2f}  draws {d['on_draws']:.0f} ({d['pdraws']:+.0f})  copies {d['copy_ms']:+6.2f} ms  refreshes {d['refreshes']:+7.0f}  walks {d['walks']:+6.0f}  asks {d['ask_n']:+6.0f}  take MB {d['take_mb']:+6.1f}  prep {d['prep']:+6.2f}")
def summary(sel, label):
    if not sel:
        return
    print(f"\n{label}: {len(sel)} pairs; ON faster in {sum(1 for d in sel if d['median'] < 0)}")
    for k in ["median", "mean", "pdraws"] + keys:
        v = np.array([d[k] for d in sel], dtype=float)
        on = np.array([d.get("on_" + k, np.nan) for d in sel], dtype=float)
        off = np.array([d.get("off_" + k, np.nan) for d in sel], dtype=float)
        print(f"  {k:14s} diff mean {np.nanmean(v):+9.2f}  median {np.nanmedian(v):+9.2f}   (ON {np.nanmean(on):9.2f}  OFF {np.nanmean(off):9.2f})")
summary(pairs, "all")
summary([d for d in pairs if abs(d["pdraws"]) <= args.like], f"like-for-like (draws within {args.like:.0f})")
