"""checks.py <label> : told check gate and samples, card check K classes by place per frame (engineer R3)."""
import re
import sys
import collections

lab = sys.argv[1]
L = open(rf'E:\crash\victory-scarlett-5080-runs\bench-{lab}\stderr.log', encoding='utf-8', errors='replace').read().splitlines()
gate = collections.Counter()
samples = []
for ln in L:
    m = re.search(r"told check gate \(round 34\), last [\d.]+ frames: (PASS|FAIL) = stale ranges (\d+)", ln)
    if m:
        gate[m.group(1)] += 1
    if "told check (VICTORY_TOLD_CHECK=1, round 19)" in ln and "stale ranges 0 " not in ln:
        samples.append(ln[:30] + " " + ln[ln.index("first:"):][:900])
print(f"{lab}: told check gate {dict(gate)}")
for s in samples[:8]:
    print("  ", s)
fr = 0
places = collections.defaultdict(lambda: [0] * 8)
bug = 0
for ln in L:
    m = re.search(r"card check \(VICTORY_CARD_CHECK=1, round 20\), last (\d+) frames", ln)
    if not m:
        continue
    fr += int(m.group(1))
    for p, *v in re.findall(r"([A-Za-z/0-9 ,()]+?) \[K1 (\d+) in (\d+) pieces, K2 (\d+) in (\d+) pieces, K3 (\d+) in (\d+) pieces, K4 (\d+) in (\d+) pieces\]", ln):
        p = p.strip().lstrip(';').strip()
        for i in range(8):
            places[p][i] += int(v[i])
    b = re.search(r"THE BUG, 0 is the goal\) (\d+)", ln)
    if b:
        bug += int(b.group(1))
print(f"card check over {fr} frames, THE BUG {bug}; per frame words / pieces:")
for p, v in sorted(places.items()):
    if sum(v):
        print(f"  {p:40s} K1 {v[0]/fr:9.1f}/{v[1]/fr:6.3f}  K2 {v[2]/fr:7.1f}/{v[3]/fr:6.3f}  K3 {v[4]/fr:7.1f}/{v[5]/fr:6.3f}  K4 {v[6]/fr:6.1f}/{v[7]/fr:6.3f}")
