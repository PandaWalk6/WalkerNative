# movecost.py (lead, 2026-12-03): what grows when the player moves. Per run: medians of the five-second meters
# (all / fastest third / slowest third by frame time), for a moving run against a standing one.
# usage: python movecost.py <label> [<label> ...]   (from victory-scarlett-5080-runs)
import re, sys, statistics as st

FRAME = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; "
                   r"([\d.]+) on the GPU; ([\d.]+) copying back.*?(\d+) draws/frame.*?passes ([\d.]+) ms;")
HEAP = re.compile(r"the pass over the heap's views per frame: ([\d.]+) ms looking at slots, ([\d.]+) their copies' spans and refreshes, ([\d.]+) textures;.*?([\d.]+) ms waited for at the lists' close")
REFR = re.compile(r"texture refreshes per frame, all threads: ([\d.]+) ms")
SUBM = re.compile(r"preparing per frame, the submitting thread: ([\d.]+) ms asking the write watch.*?([\d.]+) in the lists' steps \(refreshes ([\d.]+) in (\d+) flushes of (\d+)")
ACCT = re.compile(r"frame account per frame:.*?([\d.]+) ms from the last submission to the present call; lists reset in ([\d.]+) ms; the process ran (\d+) ms user \+ (\d+) ms kernel")
QUEUE = re.compile(r"textures picked by index, the queue: (\d+) slots, (\d+) of them due")
MADE = re.compile(r"host copies the title fills: (\d+) alive.*?(\d+) let go \d+ MB and (\d+) made again")

NAMES = ["frame ms", "preparing", "copies ms", "copies MB", "textures ms (frame line)", "texture pass ms (frame line)", "draws",
         "heap pass: looking at slots", "heap pass: copies' spans", "heap pass: textures (thread-ms)", "heap pass: waited at lists' close",
         "texture refreshes, all threads", "submit: write watch", "submit: lists' steps", "submit: refreshes", "refresh count",
         "last submission -> present", "lists reset", "process CPU ms a frame", "texture queue: due"]

def med(v):
    return st.median(v) if v else float("nan")

for label in sys.argv[1:]:
    rows = []
    cur = None
    made = []
    with open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        for l in f:
            m = FRAME.search(l)
            if m:
                if cur and len(cur) == len(NAMES):
                    rows.append(cur)
                g = [float(x) for x in m.groups()]
                cur = [g[1], g[2], g[3], g[4], g[5], g[10], g[9]] + [float("nan")] * (len(NAMES) - 7)
                continue
            if cur is None:
                continue
            m = HEAP.search(l)
            if m:
                cur[7:11] = [float(x) for x in m.groups()]
            m = REFR.search(l)
            if m:
                cur[11] = float(m.group(1))
            m = SUBM.search(l)
            if m:
                cur[12], cur[13], cur[14], cur[15] = float(m.group(1)), float(m.group(2)), float(m.group(3)), float(m.group(5))
            m = ACCT.search(l)
            if m:
                cur[16], cur[17], cur[18] = float(m.group(1)), float(m.group(2)), float(m.group(3)) + float(m.group(4))
            m = QUEUE.search(l)
            if m:
                cur[19] = float(m.group(2))
            m = MADE.search(l)
            if m:
                made.append((int(m.group(2)), int(m.group(3))))
    rows = rows[len(rows) // 5:]
    rows.sort(key=lambda r: r[0])
    n = len(rows)
    fast, slow = rows[: n // 3], rows[-(n // 3):]
    print(f"== {label}: {n} five-second intervals; all / fastest third / slowest third")
    for i, name in enumerate(NAMES):
        col = lambda rs: med([r[i] for r in rs if r[i] == r[i]])
        print(f"   {name:36} {col(rows):>9.1f} {col(fast):>9.1f} {col(slow):>9.1f}")
    if made:
        print(f"   host texture copies let go {made[-1][0]:,} and made again {made[-1][1]:,} by the end")
