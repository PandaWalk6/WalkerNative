"""census.py <label> : the section census lines of a run (engineer R3)."""
import re
import sys

label = sys.argv[1]
path = rf"E:\crash\victory-scarlett-5080-runs\bench-{label}\stderr.log"
lines = open(path, encoding="utf-8", errors="replace").read().splitlines()
t0 = None
maps = []
blocks = []
cur = None
other = {"remap": [], "sections": [], "frame": []}
for ln in lines:
    m = re.match(r"(\d+-\d+-\d+T(\d+):(\d+):([\d.]+))Z", ln)
    if not m:
        continue
    t = int(m.group(2)) * 3600 + int(m.group(3)) * 60 + float(m.group(4))
    if t0 is None:
        t0 = t
    rel = t - t0
    if rel < 0:
        rel += 86400
    if "section census (R3): the title's GPU-view mapping calls" in ln:
        nums = [float(x) for x in re.findall(r"[-\d.]+(?=[,;:)]|$)", ln.split("calls per frame", 1)[1])]
        maps.append((rel, ln.split("calls per frame", 1)[1].strip()))
    elif "section census (R3) over" in ln:
        cur = [(rel, ln[ln.index("section census"):])]
        blocks.append(cur)
    elif "section census (R3) group" in ln or "section census (R3) copies sharing" in ln:
        if cur is not None:
            cur.append((rel, ln[ln.index("section census"):]))
    elif "remap meter (VICTORY_REMAP_METER=1)" in ln:
        other["remap"].append((rel, ln[ln.index("remap meter"):]))
    elif "in place census, section" in ln:
        other["sections"].append(ln[ln.index("census, section"):])
print(f"{label}: {len(maps)} mapping lines, {len(blocks)} census blocks, {len(other['remap'])} remap lines, {len(other['sections'])} section lines")
print("--- mapping lines after 90 s (time: text) ---")
for rel, txt in maps:
    if rel > 90:
        print(f"{rel:6.0f} {txt[:260]}")
print("--- remap meter, every 6th after 90 s ---")
for i, (rel, txt) in enumerate(other["remap"]):
    if rel > 90 and i % 6 == 0:
        print(f"{rel:6.0f} {txt[:400]}")
which = [int(x) for x in sys.argv[2:]] or [len(blocks) - 1]
for w in which:
    if not blocks:
        break
    print(f"--- census block {w} of {len(blocks)} ---")
    for rel, txt in blocks[w]:
        print(f"{rel:6.0f} {txt}")
        print()
print("--- sections (inplace census, last listing, by size) ---")
seen = {}
for s in other["sections"]:
    m = re.match(r"census, section (0x[0-9a-f]+) of (\d+) MB, (\w+)", s)
    if m:
        seen[m.group(1)] = (int(m.group(2)), m.group(3))
sizes = sorted(seen.values(), key=lambda v: -v[0])
print(f"{len(seen)} sections, {sum(v[0] for v in seen.values())} MB; biggest: {sizes[:25]}")
