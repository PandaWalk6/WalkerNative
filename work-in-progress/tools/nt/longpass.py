# longpass.py (engineer NT1, 2026-12-03): the 'texmap long pass' / 'texmap long bake' lines of a run (VICTORY_TEX_MAP=1:
# every texture pass inside a list over 50 ms), by kind and A/B phase: how many, how long, and what their slots took.
# usage: python longpass.py <label> [<switch>]   (from victory-scarlett-5080-runs; <switch>: split by its A/B phase)
import re, sys, datetime as dt
from collections import defaultdict

label = sys.argv[1]
switch = sys.argv[2] if len(sys.argv) > 2 else None
PASS = re.compile(r"texmap long pass: (\w+ pass) ([\d.]+) ms on thread (\w), frame (\d+), (\d+) due, (\d+) walked, served (\w+); slots ([\d.]+) ms; what came of them \(count,ms\):(.*?)(?: \|\| whole call ([\d.]+) ms, upkeep before the walk ([\d.]+) ms, the longest slot ([\d.]+) ms \((\w+) due for (\w+)\))?$")
BAKE = re.compile(r"texmap long bake: ([\d.]+) ms on thread (\w), frame (\d+): flush ([\d.]+), pass ([\d.]+), the card's run waited for ([\d.]+)")
PH = re.compile(r"A/B phase (\d+) bits (\d+) on \[([^\]]*)\]")
ITEM = re.compile(r"(\w+)=(\d+),([\d.]+)")

lines = open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace").read().splitlines()
# phase of a line: the A/B phase line comes at the END of its phase, so a line belongs to the next phase line after it
phase_at = []
for i, l in enumerate(lines):
    m = PH.search(l)
    if m:
        on = switch is not None and switch in m.group(3).replace(",", " ").split()
        phase_at.append((i, on))
def phase_of(i):
    for j, on in phase_at:
        if j >= i:
            return "ON" if on else "off"
    return "?"

stats = defaultdict(lambda: {"n": 0, "ms": [], "items": defaultdict(lambda: [0, 0.0]), "why": defaultdict(lambda: [0, 0.0])})
bakes = defaultdict(list)
for i, l in enumerate(lines):
    m = PASS.search(l)
    if m:
        key = (m.group(1), phase_of(i) if switch else "-")
        s = stats[key]
        s["n"] += 1
        # ntex-5 on: the whole call (with the upkeep before the walk); earlier builds: the walk only.
        s["ms"].append(float(m.group(10)) if m.group(10) else float(m.group(2)))
        if m.group(10):
            s.setdefault("upkeep", []).append(float(m.group(11)))
            s.setdefault("top", []).append((float(m.group(12)), m.group(13), m.group(14)))
        what, _, why = m.group(9).partition("| due for:")
        for k, c, ms in ITEM.findall(what):
            s["items"][k][0] += int(c); s["items"][k][1] += float(ms)
        for k, c, ms in ITEM.findall(why):
            s["why"][k][0] += int(c); s["why"][k][1] += float(ms)
        continue
    m = BAKE.search(l)
    if m:
        bakes[phase_of(i) if switch else "-"].append([float(x) for x in (m.group(1), m.group(4), m.group(5), m.group(6))])
for (kind, ph), s in sorted(stats.items()):
    v = sorted(s["ms"])
    n = len(v)
    print(f"== {kind} phase {ph}: {n} passes over 50 ms; median {v[n // 2]:.1f}, max {v[-1]:.1f}; over 100 ms {sum(1 for x in v if x > 100)}, over 150 ms {sum(1 for x in v if x > 150)}")
    if s.get("upkeep"):
        u = sorted(s["upkeep"])
        t = sorted(s["top"])
        print(f"   upkeep before the walk: median {u[len(u) // 2]:.1f} ms, max {u[-1]:.1f}, {sum(u):.0f} ms in all; the longest single slot: median {t[len(t) // 2][0]:.1f} ms, max {t[-1][0]:.1f} ({t[-1][1]} due for {t[-1][2]})")
    tot = sum(x for x in v)
    print(f"   all their slots, by what came of them (count, ms, share of the passes' {tot:.0f} ms):")
    for k, (c, ms) in sorted(s["items"].items(), key=lambda kv: -kv[1][1]):
        print(f"      {k:16} {c:8d} {ms:9.1f} ms {ms / tot * 100:5.1f} %  ({ms / max(c, 1) * 1000:.0f} us each)")
    print("   by why due:")
    for k, (c, ms) in sorted(s["why"].items(), key=lambda kv: -kv[1][1]):
        print(f"      {k:16} {c:8d} {ms:9.1f} ms {ms / tot * 100:5.1f} %")
for ph, b in sorted(bakes.items()):
    n = len(b)
    w = sorted(x[0] for x in b)
    print(f"== bakes over 50 ms phase {ph}: {n}; median {w[n // 2]:.1f}, max {w[-1]:.1f}; flush {sum(x[1] for x in b):.0f} ms, pass {sum(x[2] for x in b):.0f} ms, card run {sum(x[3] for x in b):.0f} ms in all")
