"""python abtrans.py <stderr.log> [--min-draws 3000]
Phase effects of a VICTORY_AB run: the 1 s meters of the submitting thread ("that thread worked", the
title's wait at presents, the asking stage, the lists' steps) by the second of the phase they cover,
averaged over the phases kept, for each side. Shows whether a switch costs something right after it
changes (stamp-everything bursts, guards given back) and how much of a 5 s phase that would spoil."""
import re, sys, datetime, collections, argparse, statistics

ap = argparse.ArgumentParser(); ap.add_argument("log"); ap.add_argument("--min-draws", type=float, default=3000)
args = ap.parse_args()
ANSI = re.compile(r"\x1b\[[0-9;]*m")
TS = re.compile(r"^(\S+?)Z\s+\w+\s+\S+: (.*)$")
PH = re.compile(r"A/B phase (\d+) bits (\d+) .*?: (\d+) frames, mean ([\d.]+) ms.*?(\d+) draws a frame")
SUB = re.compile(r"^submissions prepared by a thread of ours.*?that thread worked ([\d.]+) ms; threads of the title waited [\d.]+ ms for room in the line, ([\d.]+) ms at presents")
PREP = re.compile(r"^preparing per frame, the submitting thread: ([\d.]+) ms asking the write watch \(([\d.]+) of them finding what to ask\), ([\d.]+) putting the title's bytes under flights' writes, ([\d.]+) in the lists' steps")
rows = []
for l in open(args.log, errors="replace"):
    m = TS.match(ANSI.sub("", l.rstrip("\n")))
    if m:
        rows.append((datetime.datetime.fromisoformat(m.group(1)).timestamp(), m.group(2)))
phases = []
for t, x in rows:
    m = PH.search(x)
    if m:
        phases.append((t, int(m.group(1)), int(m.group(2)), float(m.group(5))))
plen = statistics.median(b[0] - a[0] for a, b in zip(phases, phases[1:]))
acc = collections.defaultdict(lambda: collections.defaultdict(list))
import bisect
ends = [p[0] for p in phases]
for t, x in rows:
    i = bisect.bisect_left(ends, t)
    if i >= len(phases):
        continue
    end, n, bits, draws = phases[i]
    if draws < args.min_draws:
        continue
    sec = int((t - (end - plen)) // 1.0)  # the line at second s covers [s-1, s)
    m = SUB.search(x)
    if m:
        acc[(bits, sec)]["worked"].append(float(m.group(1))); acc[(bits, sec)]["title@present"].append(float(m.group(2)))
    m = PREP.search(x)
    if m:
        acc[(bits, sec)]["watch"].append(float(m.group(1))); acc[(bits, sec)]["find"].append(float(m.group(2)))
        acc[(bits, sec)]["steps"].append(float(m.group(4)))
print(f"phase length {plen:.1f} s; per-second 1 s meters (the line logged in second s covers s-1..s after the switch)")
keys = ["worked", "title@present", "watch", "find", "steps"]
for bits in sorted({k[0] for k in acc}):
    print(f"\nbits {bits}:  sec  n  " + "  ".join(f"{k:>13}" for k in keys))
    for sec in sorted(s for b, s in acc if b == bits):
        d = acc[(bits, sec)]
        print(f"         {sec:3d} {len(d['worked']):2d}  " + "  ".join(f"{statistics.mean(d[k]):13.2f}" if d[k] else f"{'-':>13}" for k in keys))
