# frameline.py (lead): the five-second frame line's parts per run, and how the slow intervals differ.
# usage: python frameline.py <label> [<label> ...]   (from victory-scarlett-5080-runs)
import re, sys, statistics as st

RX = re.compile(
    r"([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; "
    r"([\d.]+) on the GPU; ([\d.]+) copying back.*?(\d+) draws/frame, dropped (\d+) without.*?passes ([\d.]+) ms;.*?(\d+) waiting")
NAMES = ["fps", "frame ms", "preparing", "copies ms", "copies MB", "textures ms", "textures MB", "on GPU", "copy back",
         "draws", "dropped", "texture pass ms", "textures waiting"]

def med(v):
    return st.median(v) if v else 0

for label in sys.argv[1:]:
    rows = []
    with open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        for l in f:
            m = RX.search(l)
            if m:
                rows.append([float(x) for x in m.groups()])
    rows = rows[len(rows) // 5:]  # leave the loading fifth out
    rows.sort(key=lambda r: r[1])
    n = len(rows)
    fast, slow = rows[: n // 3], rows[-(n // 3):]
    print(f"== {label}: {n} five-second intervals; column order: all / fastest third / slowest third")
    for i, name in enumerate(NAMES):
        print(f"   {name:18} {med([r[i] for r in rows]):>9.1f} {med([r[i] for r in fast]):>9.1f} {med([r[i] for r in slow]):>9.1f}")
    rest = lambda rs: med([r[1] - r[2] - r[7] - r[8] for r in rs])
    print(f"   {'frame - prep - GPU - back':18} {rest(rows):>9.1f} {rest(fast):>9.1f} {rest(slow):>9.1f}")
