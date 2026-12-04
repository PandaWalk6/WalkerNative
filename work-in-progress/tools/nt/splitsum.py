# splitsum.py (engineer NT1): D1's per-step split lines (VICTORY_TEX_AHEAD_SPLIT=1: every texture pass over 10 ms) summed
# over a run, by pass kind: ms and count per step, and inside the uploads. Which step makes a long pass long.
# usage: python splitsum.py <label> [<switch>]   (from victory-scarlett-5080-runs; <switch>: apart by its A/B phase, the
# phase of a line being that of the next 'A/B phase' line, which ends its phase)
import re, sys
from collections import defaultdict
label = sys.argv[1]
switch = sys.argv[2] if len(sys.argv) > 2 else None
OUTER = re.compile(r"texture pass split \(VICTORY_TEX_AHEAD_SPLIT\): (\w+ pass) frame (\d+), ([\d.]+) ms, .*?steps: (.*)$")
INNER = re.compile(r"texture pass split, inside upload \(VICTORY_TEX_AHEAD_SPLIT\): (\w+ pass) frame (\d+); steps: (.*?); did:")
STEP = re.compile(r"(\w+):([\d.]+):(\d+)")
PH = re.compile(r"A/B phase (\d+) bits (\d+) on \[([^\]]*)\]")
lines = open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace").read().splitlines()
ends = [(i, switch in m.group(3).replace(",", " ").split()) for i, l in enumerate(lines) if switch and (m := PH.search(l))]
def arm(i):
    if not switch:
        return "all"
    for j, on in ends:
        if j >= i:
            return "ON" if on else "off"
    return "?"
outer = defaultdict(lambda: defaultdict(lambda: [0.0, 0]))
inner = defaultdict(lambda: defaultdict(lambda: [0.0, 0]))
passes = defaultdict(lambda: [0, 0.0, []])
for i, l in enumerate(lines):
    m = OUTER.search(l)
    if m:
        kind, ms = (arm(i), m.group(1)), float(m.group(3))
        p = passes[kind]; p[0] += 1; p[1] += ms
        steps = {k: (float(v), int(n)) for k, v, n in STEP.findall(m.group(4))}
        top = max(steps.items(), key=lambda kv: kv[1][0])
        p[2].append((ms, top[0], top[1][0]))
        for k, (v, n) in steps.items():
            outer[kind][k][0] += v; outer[kind][k][1] += n
        continue
    m = INNER.search(l)
    if m:
        for k, v, n in STEP.findall(m.group(3)):
            kind = (arm(i), m.group(1))
            inner[kind][k][0] += float(v); inner[kind][k][1] += int(n)
for kind, (n, ms, tops) in sorted(passes.items()):
    print(f"== {kind[0]} {kind[1]}: {n} passes over 10 ms, {ms:.0f} ms in all")
    for k, (v, c) in sorted(outer[kind].items(), key=lambda kv: -kv[1][0])[:10]:
        print(f"   {k:18} {v:9.0f} ms {v / ms * 100:5.1f} %  ({c} times, {v / max(c, 1) * 1000:.0f} us each)")
    print("   inside the uploads:")
    for k, (v, c) in sorted(inner[kind].items(), key=lambda kv: -kv[1][0])[:6]:
        print(f"      {k:15} {v:9.0f} ms ({c} times, {v / max(c, 1) * 1000:.0f} us each)")
    big = sorted(tops, reverse=True)[:5]
    print("   the five longest passes and their biggest step: " + "; ".join(f"{a:.0f} ms ({b} {c:.0f})" for a, b, c in big))
