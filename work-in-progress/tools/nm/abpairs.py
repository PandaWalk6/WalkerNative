"""abpairs.py (engineer NM1): a one-switch same-run A/B (VICTORY_AB=<s>,SWITCH) read by its 'A/B phase' lines alone: each
ON phase against the mean of its two OFF neighbours (median and mean frame ms), phases under --min-draws draws a frame or
before --skip phases left out; mean difference, standard error, and how many ON phases were faster. Reads only.
    python abpairs.py <label> <SWITCH> [--min-draws 2000] [--skip 6]
"""
import re
import statistics as st
import sys

L, SW = sys.argv[1], sys.argv[2]
a = sys.argv[3:]
MIN = int(a[a.index("--min-draws") + 1]) if "--min-draws" in a else 2000
SKIP = int(a[a.index("--skip") + 1]) if "--skip" in a else 6
R = re.compile(r"A/B phase (\d+) bits \d+ on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws")
ph = {}
with open(f"E:/crash/victory-scarlett-5080-runs/bench-{L}/stderr.log", encoding="utf-8", errors="replace") as f:
    for line in f:
        if "A/B phase" not in line:
            continue
        m = R.search(line)
        if not m:
            continue
        on = SW in re.split(r"[,\s]+", m.group(2))
        ph[int(m.group(1))] = (on, float(m.group(5)), float(m.group(4)), float(m.group(6)), int(m.group(7)))
for k, name in ((1, "median"), (2, "mean"), (3, "p90")):
    d = []
    for i, (on, *v) in ph.items():
        if not on or i < SKIP or v[3] < MIN:
            continue
        nb = [ph[j] for j in (i - 1, i + 1) if j in ph and not ph[j][0] and ph[j][4] >= MIN]
        if len(nb) < 2:
            continue
        d.append(v[k - 1] - sum(n[k] for n in nb) / len(nb))
    if len(d) > 1:
        print(f"{L} {SW} {name}: ON minus its OFF neighbours {st.mean(d):+.2f} ms (se {st.stdev(d) / len(d) ** 0.5:.2f}), "
              f"{sum(x < 0 for x in d)} of {len(d)} ON phases faster")
