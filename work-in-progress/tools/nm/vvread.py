"""vvread.py (engineer NM1): read a VICTORY_VIEWS_VERIFY run's 'views verify' and 'views writer' lines.

    python vvread.py <label>

Prints: the since-start counts at the end (MISSES physical / virtual / no class, races, holds, untold; physical: new since
the look, slack, TRUE); every 5-s line where the TRUE / slack / new-since-look counts moved, with seconds since the first
line (so the walking and driving parts of the route can be told apart); the means of the per-frame values; the TRUE /
PHYSICAL samples; the writer trap's last RUN line. Light: one pass over the run's stderr.log.
"""
import re
import sys

L = sys.argv[1]
P = f"E:/crash/victory-scarlett-5080-runs/bench-{L}/stderr.log"
TS = re.compile(r"^(\d{4}-\d\d-\d\dT(\d\d):(\d\d):(\d\d\.\d+))Z")
SINCE = re.compile(
    r"since the start: MISSES physical (\d+) virtual (\d+) no class (\d+), races (\d+), holds (\d+), untold (\d+); "
    r"physical: new since the look (\d+), slack (\d+), TRUE (\d+)(.*)$")
NUM = re.compile(r"(-?\d+(?:\.\d+)?)")
KEYS = ["MISSES physical", "virtual", "no class", "races", "holds", "untold", "phys new", "phys slack", "TRUE"]


def secs(m):
    return int(m.group(2)) * 3600 + int(m.group(3)) * 60 + float(m.group(4))


t0 = None
prev = None
rows = []
means = None
n = 0
writer_last = None
samples = []
with open(P, encoding="utf-8", errors="replace") as f:
    for line in f:
        if "views writer (U3)" in line:
            writer_last = line.strip()
            continue
        if "views verify (VICTORY_VIEWS_VERIFY=1), per frame" not in line:
            continue
        m = TS.match(line)
        t = secs(m) if m else 0.0
        if t0 is None:
            t0 = t
        s = SINCE.search(line)
        if not s:
            continue
        v = [int(s.group(i)) for i in range(1, 10)]
        tail = s.group(10).strip()
        if tail:
            samples.append((t - t0, tail))
        head = line[line.index("per frame:"):s.start()]
        nums = [float(x) for x in NUM.findall(head)]
        if means is None:
            means = [0.0] * len(nums)
        if len(nums) == len(means):
            means = [a + b for a, b in zip(means, nums)]
            n += 1
        if prev is None or v[6:9] != prev[6:9] or v[0] != prev[0]:
            rows.append((t - t0, v))
        prev = v

print(f"{L}: {n} lines over {rows[-1][0] if rows else 0:.0f} s")
if prev:
    print("since the start (end): " + ", ".join(f"{k} {x}" for k, x in zip(KEYS, prev)))
print("\nmoves of physical misses / new-since-look / slack / TRUE (s since first line):")
for t, v in rows:
    print(f"  {t:6.0f} s  phys {v[0]:6d}  new {v[6]:5d}  slack {v[7]:5d}  TRUE {v[8]:5d}")
if means:
    print("\nmeans of the per-frame values (in the line's order):")
    print("  " + " ".join(f"{x / n:.3g}" for x in means))
print(f"\nsamples ({len(samples)} lines with samples):")
for t, s in samples[:40]:
    print(f"  {t:6.0f} s  {s[:700]}")
print("\nwriter trap, last line:")
print("  " + (writer_last[:3000] if writer_last else "none"))
