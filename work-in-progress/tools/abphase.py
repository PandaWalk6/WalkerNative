"""python abphase.py <stderr.log> [--min-draws 3000] [--skip 1.2] [--pairs] [--dump on|off|both] [--pattern RX ...]

Splits a VICTORY_AB run's meter lines by phase. A phase ends at its "A/B phase N bits B ..." line; it began
<phase seconds> before (taken from the spacing of those lines). A meter line is put in a phase when the
window it sums lies wholly inside the phase: 1 s lines (the frame-rate-line meters logged every second)
must come at least --skip s after the phase began; 5 s lines (copystat and others logged every 5 s, known
by their spacing) at least 5 s + a little after it began. Lines logged per mode (the ledger's "mode 0" /
"mode 1" lines) are kept apart by their mode instead.

Prints, per phase: on/off, frames, mean ms, draws, and the key numbers of the submit chain; with --pairs,
on-minus-off of each on phase and the mean of its two off neighbours; with --dump, every meter line of the
chosen side averaged over the phases kept (like meters.py), on and off side by side when 'both'."""
import sys, re, datetime, collections, argparse, statistics

ap = argparse.ArgumentParser()
ap.add_argument("log")
ap.add_argument("--min-draws", type=float, default=3000)
ap.add_argument("--max-draws", type=float, default=1e9)
ap.add_argument("--skip", type=float, default=1.2)
ap.add_argument("--pairs", action="store_true")
ap.add_argument("--dump", default="")
ap.add_argument("--from-phase", type=int, default=0)
ap.add_argument("--to-phase", type=int, default=10**9)
ap.add_argument("--csv", default="")
args = ap.parse_args()

TS = re.compile(r"^(\d{4}-\d\d-\d\dT[\d:.]+)Z\s+\w+\s+(\S+): (.*)$")
NUM = re.compile(r"-?\d+(?:\.\d+)?")
PH = re.compile(r"A/B phase (\d+) bits (\d+) on \[(.*?)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws a frame")


def t_of(s):
    return datetime.datetime.fromisoformat(s).timestamp()


rows = []  # (t, target, text)
ANSI = re.compile(r"\x1b\[[0-9;]*m")
for l in open(args.log, errors="replace"):
    m = TS.match(ANSI.sub("", l.rstrip("\n")))
    if m:
        rows.append((t_of(m.group(1)), m.group(2), m.group(3)))

phases = []
for t, tg, x in rows:
    m = PH.search(x)
    if m:
        phases.append(dict(n=int(m.group(1)), bits=int(m.group(2)), on=m.group(3), frames=int(m.group(4)), mean=float(m.group(5)),
                           median=float(m.group(6)), p90=float(m.group(7)), draws=float(m.group(8)), end=t))
gaps = [b["end"] - a["end"] for a, b in zip(phases, phases[1:])]
plen = statistics.median(gaps)
for p in phases:
    p["begin"] = p["end"] - plen

# Which meter shapes come every 5 s rather than every 1 s: median spacing of the shape.
shape_of = lambda x: NUM.sub("#", x)[:200]
seen = collections.defaultdict(list)
for t, tg, x in rows:
    seen[shape_of(x)].append(t)
period = {}
for s, ts in seen.items():
    if len(ts) >= 4:
        d = sorted(b - a for a, b in zip(ts, ts[1:]))
        period[s] = d[len(d) // 2]
    else:
        period[s] = 5.0
MODE = re.compile(r"\bmode (\d) \(0 off, 1 on")
DEMODE = re.compile(r"\(D and E's mode (\d)\)")

import bisect
ends = [p["end"] for p in phases]


def phase_at(t):
    i = bisect.bisect_left(ends, t)
    return phases[i] if i < len(phases) else None


per = collections.defaultdict(lambda: collections.OrderedDict())  # phase n -> shape -> [count, sums, text]
moded = collections.defaultdict(lambda: collections.OrderedDict())  # bits -> shape -> ...
for t, tg, x in rows:
    if PH.search(x):
        continue
    p = phase_at(t)
    if p is None:
        continue
    s = shape_of(x)
    mm = MODE.search(x) or DEMODE.search(x)
    vals = [float(v) for v in NUM.findall(x)]
    if mm and ("ledger mode" in x or "D and E's mode" in x):
        # The line sums its mode's frames itself: keep by mode, over the phases kept.
        key = int(mm.group(1))
        e = moded[key].setdefault((tg, s), [0, None, x, 0.0])
        lo = args.min_draws <= p["draws"] <= args.max_draws and args.from_phase <= p["n"] <= args.to_phase
        if lo:
            e[0] += 1
            e[1] = vals if e[1] is None else [a + b for a, b in zip(e[1], vals)] if len(e[1]) == len(vals) else e[1]
        continue
    w = period.get(s, 5.0)
    w = 1.0 if w < 2.5 else 5.0
    if t - p["begin"] < (args.skip if w == 1.0 else 5.0 + 0.6):
        continue
    e = per[p["n"]].setdefault((tg, s), [0, None, x])
    if e[1] is not None and len(e[1]) != len(vals):
        continue
    e[0] += 1
    e[1] = vals if e[1] is None else [a + b for a, b in zip(e[1], vals)]


def mean_line(e):
    n, sums, text = e[0], e[1], e[2]
    it = iter(f"{v / n:.4g}" for v in sums)
    return NUM.sub(lambda _: next(it, "?"), text)


def get(n, rx, idx):
    """Mean of number idx of the line matching rx in phase n."""
    for (tg, s), e in per[n].items():
        if re.search(rx, e[2]):
            return e[1][idx] / e[0] if e[0] and idx < len(e[1]) else None
    return None


KEYS = [
    ("worked", r"^submissions prepared by a thread of ours", 4),
    ("title@present", r"^submissions prepared by a thread of ours", 6),
    ("watch", r"^preparing per frame, the submitting thread", 0),
    ("find", r"^preparing per frame, the submitting thread", 1),
    ("under", r"^preparing per frame, the submitting thread", 2),
    ("steps", r"^preparing per frame, the submitting thread", 3),
    ("refr", r"^preparing per frame, the submitting thread", 4),
    ("fills", r"^preparing per frame, the submitting thread", 11),
    ("cardcp", r"^preparing per frame, the submitting thread", 13),
    ("send", r"^preparing per frame, the submitting thread", 14),
    ("flights", r"^preparing per frame, the submitting thread", 17),
    ("heapend", r"^preparing per frame, the submitting thread", 19),
    ("thin_ms", r"^list calls translated by threads of ours", 1),
    ("cardidle", r"^the card's clock per frame", 0),
    ("idle_bhnd", r"^the card's clock per frame", 2),
    ("relay", r"^the relay per frame", 5),
    ("asks", r"^asking about title memory per frame", 0),
    ("askMB", r"^asking about title memory per frame", 1),
    ("askms", r"^asking about title memory per frame", 2),
    ("texref", r"^texture refreshes per frame", 0),
    ("heappass", r"^the pass over the heap's views per frame", 0),
    ("closewait", r"^the pass over the heap's views per frame", 3),
]


def keyvals(n):
    out = {}
    for name, rx, idx in KEYS:
        out[name] = get(n, rx, idx)
    # "asking about title memory" numbers: N askings, M MB, T ms, pages, 4 (KiB), refused, holes, ... guards wait, protections
    for (tg, s), e in per[n].items():
        if re.search(r"^asking about title memory per frame", e[2]):
            m = re.search(r"([\d.]+) ms waiting for the guards, ([\d.]+) ms changing protections", mean_line(e))
            if m:
                out["guardw"], out["protect"] = float(m.group(1)), float(m.group(2))
    return out


kept = [p for p in phases if args.min_draws <= p["draws"] <= args.max_draws and args.from_phase <= p["n"] <= args.to_phase]
print(f"phase length {plen:.1f} s, {len(phases)} phases, {len(kept)} kept (draws {args.min_draws:.0f}..{args.max_draws:.0f})")
cols = [k[0] for k in KEYS] + ["guardw", "protect"]
print("phase on frames  mean   draws " + " ".join(f"{c:>9}" for c in cols))
table = []
for p in kept:
    kv = keyvals(p["n"])
    table.append((p, kv))
    print(f"{p['n']:5d} {p['bits']:2d} {p['frames']:6d} {p['mean']:6.1f} {p['draws']:6.0f} " +
          " ".join(f"{kv.get(c):9.2f}" if kv.get(c) is not None else f"{'-':>9}" for c in cols))
if args.csv:
    with open(args.csv, "w") as f:
        f.write("phase,bits,frames,mean,median,draws," + ",".join(cols) + "\n")
        for p, kv in table:
            f.write(f"{p['n']},{p['bits']},{p['frames']},{p['mean']},{p['median']},{p['draws']}," + ",".join("" if kv.get(c) is None else f"{kv[c]:.3f}" for c in cols) + "\n")

if args.pairs:
    byn = {p["n"]: (p, kv) for p, kv in table}
    diffs = collections.defaultdict(list)
    print("\non phase vs mean of its off neighbours (both kept):")
    for p, kv in table:
        if p["bits"] != 1:
            continue
        nb = [byn.get(p["n"] - 1), byn.get(p["n"] + 1)]
        nb = [x for x in nb if x]
        if len(nb) < 2:
            continue
        d = {"mean": p["mean"] - sum(x[0]["mean"] for x in nb) / 2, "draws": p["draws"] - sum(x[0]["draws"] for x in nb) / 2}
        for c in cols:
            if kv.get(c) is not None and all(x[1].get(c) is not None for x in nb):
                d[c] = kv[c] - sum(x[1][c] for x in nb) / 2
        for k, v in d.items():
            diffs[k].append(v)
        print(f"  {p['n']:4d}: frame {d['mean']:+6.2f} ms, draws {d['draws']:+6.0f}, worked {d.get('worked', float('nan')):+6.2f}, "
              f"watch {d.get('watch', float('nan')):+6.2f}, steps {d.get('steps', float('nan')):+6.2f}, title@present {d.get('title@present', float('nan')):+6.2f}")
    if diffs:
        print(f"\n{len(diffs['mean'])} pairs; mean (median) on-minus-off:")
        for k, v in diffs.items():
            print(f"  {k:>13}: {sum(v) / len(v):+7.2f}  ({statistics.median(v):+7.2f})  faster/smaller in {sum(1 for x in v if x < 0)}/{len(v)}")

if args.dump:
    sides = {"on": [1], "off": [0], "both": [0, 1]}[args.dump]
    for b in sides:
        agg = collections.OrderedDict()
        for p, kv in table:
            if p["bits"] != b:
                continue
            for k, e in per[p["n"]].items():
                a = agg.setdefault(k, [0, None, e[2]])
                if a[1] is not None and len(a[1]) != len(e[1]):
                    continue
                a[0] += e[0]
                a[1] = list(e[1]) if a[1] is None else [x + y for x, y in zip(a[1], e[1])]
        print(f"\n===== side bits={b} ({'on' if b else 'off'}): meter lines averaged over kept phases =====")
        for k, a in agg.items():
            print(f"[n={a[0]}] {mean_line(a)}")
        print(f"--- lines logged per mode (mode {b}), over kept phases ---")
        for k, a in moded.get(b, {}).items():
            if a[0]:
                print(f"[n={a[0]}] {mean_line(a)}")
