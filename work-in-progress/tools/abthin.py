"""python abthin.py <bench dir> <thinprof.json> [--min-draws 3000] [--skip 5] [--like 300]

For a VICTORY_AB run sampled by thinprof.py (time bins): the phases (from the "A/B phase N bits B" lines), their mean
frame ms and draws, ON-minus-OFF pairs (each ON phase against the mean of its OFF neighbours; "like" pairs differ by
fewer than --like draws), and the sampler windows of each side (skipping --skip s after a phase began), printed as
--windows strings for thinan.py. Per phase also THIN's busy/idle/wait shares from the samples."""
import sys, re, json, datetime, argparse, collections, statistics

ap = argparse.ArgumentParser()
ap.add_argument("bench"); ap.add_argument("prof")
ap.add_argument("--min-draws", type=float, default=3000); ap.add_argument("--skip", type=float, default=5.0)
ap.add_argument("--like", type=float, default=300)
args = ap.parse_args()
PH = re.compile(r"^(\S+?)Z\s+\w+\s+\S+: A/B phase (\d+) bits (\d+) on \[(.*?)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws a frame")
P = json.load(open(args.prof))
t_start = P["time_start"]; bin_s = P["bin_s"]; wall = P["wall_s"]
phases = []
for l in open(f"{args.bench}/stderr.log", errors="replace"):
    m = PH.match(re.sub(r"\x1b\[[0-9;]*m", "", l))
    if m:
        te = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
        phases.append({"n": int(m.group(2)), "bits": int(m.group(3)), "end": te, "frames": int(m.group(5)), "mean": float(m.group(6)),
                       "median": float(m.group(7)), "draws": int(m.group(9))})
for i, ph in enumerate(phases):
    ph["start"] = phases[i - 1]["end"] if i else ph["end"] - 20
# Per phase sampler shares (bins wholly inside the phase after the skip).
focus = {t for t, i in P["threads"].items() if i.get("focus")}
WAITS = None
bins = collections.defaultdict(lambda: [0, 0])
for t, fr, c, b in P["stacks"]:
    if str(t) in focus:
        bins[b][0] += c
def phase_bins(ph):
    a = ph["start"] - t_start + args.skip; z = ph["end"] - t_start
    out = [b for b in range(int(wall / bin_s) + 1) if b * bin_s >= a - 1e-6 and (b + 1) * bin_s <= z + 1e-6 and (b + 1) * bin_s <= wall + 1e-6]
    return out
print(f"{'ph':>3} {'bits':>4} {'mean ms':>8} {'median':>7} {'draws':>6}  sampler bins")
win = {0: [], 1: []}
for ph in phases:
    pb = phase_bins(ph)
    mark = ""
    if ph["draws"] >= args.min_draws and pb:
        win[ph["bits"]].extend((b * bin_s, (b + 1) * bin_s) for b in pb)
        mark = "*"
    print(f"{ph['n']:3d} {ph['bits']:4d} {ph['mean']:8.1f} {ph['median']:7.1f} {ph['draws']:6d}  {pb}{mark}")
print("\nON phases (bits 1) against the mean of their OFF neighbours (>= min draws):")
d_all, d_like = [], []
for i, ph in enumerate(phases):
    if ph["bits"] != 1 or ph["draws"] < args.min_draws:
        continue
    nb = [phases[j] for j in (i - 1, i + 1) if 0 <= j < len(phases) and phases[j]["bits"] == 0 and phases[j]["draws"] >= args.min_draws]
    if not nb:
        continue
    off = statistics.mean(x["mean"] for x in nb); offd = statistics.mean(x["draws"] for x in nb)
    d = ph["mean"] - off
    like = abs(ph["draws"] - offd) < args.like
    d_all.append(d)
    if like:
        d_like.append(d)
    print(f"  phase {ph['n']:2d}: ON {ph['mean']:6.1f} ms @ {ph['draws']} draws, OFF {off:6.1f} @ {offd:.0f}: {d:+6.2f} ms{'  (like)' if like else ''}")
if d_all:
    print(f"  all {len(d_all)}: mean {statistics.mean(d_all):+.2f} ms, {sum(1 for x in d_all if x < 0)} of {len(d_all)} ON faster")
if d_like:
    print(f"  like-for-like {len(d_like)}: mean {statistics.mean(d_like):+.2f} ms")
for bits in (0, 1):
    w = win[bits]
    # Merge adjacent bins.
    merged = []
    for a, b in sorted(w):
        if merged and abs(merged[-1][1] - a) < 1e-6:
            merged[-1][1] = b
        else:
            merged.append([a, b])
    print(f"\n--windows for bits {bits}: " + ",".join(f"{a:g}-{b:g}" for a, b in merged))
