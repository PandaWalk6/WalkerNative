"""sectsum.py <label> [skip_s] : the VICTORY_SECTION_CARD 1-s/5-s lines of a run averaged after skip_s (default 120),
with the last line's since-the-start totals, and the frame lines' median (engineer R3)."""
import re
import sys
import statistics as st

label = sys.argv[1]
skip = float(sys.argv[2]) if len(sys.argv) > 2 else 120
path = rf"E:\crash\victory-scarlett-5080-runs\bench-{label}\stderr.log"
t0 = None
rows = []
last = None
gave = []
for ln in open(path, encoding="utf-8", errors="replace"):
    m = re.match(r"\d+-\d+-\d+T(\d+):(\d+):([\d.]+)Z", ln)
    if not m:
        continue
    t = int(m.group(1)) * 3600 + int(m.group(2)) * 60 + float(m.group(3))
    t0 = t if t0 is None else t0
    rel = (t - t0) % 86400
    if "GAVE UP" in ln:
        gave.append(ln.strip()[:300])
    if "card memory by section (VICTORY_SECTION_CARD=" not in ln:
        continue
    last = ln
    if rel < skip:
        continue
    keys = {
        'declared MiB': r"shader writes declared into members ([\d.]+) MiB",
        'declarations': r"MiB in ([\d.]+) declarations",
        'ahead MiB now': r"ahead pages now \d+ \((\d+) MiB\)",
        'windows over ahead': r"lock windows over ahead pages ([\d.]+)",
        'texture refreshes over ahead': r"texture refreshes over ahead pages ([\d.]+)",
        'texture pages': r"texture refreshes over ahead pages [\d.]+ \(([\d.]+) pages",
        'takes over ahead': r"refresh takes over ahead pages ([\d.]+)",
        'take pages': r"refresh takes over ahead pages [\d.]+ \(([\d.]+) pages",
        'pages landed': r"pages landed ([\d.]+)",
        'land ms': r"pages landed [\d.]+ \(([\d.]+) ms",
        'remapped pages': r"mapping changes under members ([\d.]+) pages",
        'lag refreshes': r"is in the air ([\d.]+) \(",
        'lag pages': r"is in the air [\d.]+ \(([\d.]+) pages",
        'lag pages written by itself': r"in the same submission ([\d.]+)[;)]",
        'lag pages bytes changed': r"BYTES CHANGED by the write in the air \(its piece fetched\) ([\d.]+) pages",
        'lag pages changed nothing': r"pages, changed nothing there ([\d.]+)\)",
        'same pages bytes changed': r"the write CHANGED BYTES there ([\d.]+) pages",
        'same pages changed nothing': r"pages, changed nothing ([\d.]+)\), window",
        'same-submission': r"in one submission ([\d.]+) \(",
        'same-submission pages': r"in one submission [\d.]+ \(([\d.]+) pages",
        'map ms': r"mapped in ([\d.]+) ms",
        'dwords sent KiB': r"DWORDS SENT BY TAKES ([\d.]+) KiB",
        'dword runs': r"DWORDS SENT BY TAKES [\d.]+ KiB in ([\d.]+) runs",
        'alike KiB': r"CPU sides kept alike ([\d.]+) KiB",
    }
    row = {}
    for k, rx in keys.items():
        mm = re.search(rx, ln)
        if mm:
            row[k] = float(mm.group(1))
    rows.append(row)
print(f"{label}: {len(rows)} lines after {skip:.0f} s")
if rows:
    for k in rows[0]:
        v = [r[k] for r in rows if k in r]
        print(f"  {k:32s} mean {st.mean(v):10.3f}  median {st.median(v):10.3f}  max {max(v):10.3f}")
if last:
    i = last.index("members ")
    print("last line:", last[last.index("card memory"):][:3000])
for g in gave[:5]:
    print("GAVE UP:", g)
