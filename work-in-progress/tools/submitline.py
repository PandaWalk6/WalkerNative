# submitline.py (lead): medians of the submitting thread's per-frame breakdown line, per run.
# usage: python submitline.py <label> [<label> ...]   (from victory-scarlett-5080-runs)
import re, sys, statistics as st

PARTS = [
    ("write watch", r"([\d.]+) ms asking the write watch"),
    ("  finding what to ask", r"\(([\d.]+) of them finding"),
    ("bytes under flights", r"([\d.]+) putting the title's bytes"),
    ("lists' steps", r"([\d.]+) in the lists' steps"),
    ("  refreshes", r"refreshes ([\d.]+) in"),
    ("  flushes", r"in (\d+) flushes of"),
    ("  refresh count", r"flushes of (\d+)"),
    ("  copies and fills", r"copies and fills ([\d.]+)"),
    ("snapshots", r"([\d.]+) snapshots"),
    ("copies in card memory", r"([\d.]+) for copies in the card's memory"),
    ("sending the lists", r"([\d.]+) sending the lists"),
    ("wait submission lock", r"([\d.]+) waiting for the submission lock"),
    ("planning card steps", r"([\d.]+) planning steps"),
    ("waiting for flights", r"([\d.]+) waiting for flights"),
]
TOP = ["write watch", "bytes under flights", "lists' steps", "snapshots", "copies in card memory",
       "sending the lists", "wait submission lock", "planning card steps", "waiting for flights"]

rows = {}
for label in sys.argv[1:]:
    vals = {n: [] for n, _ in PARTS}
    with open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        lines = [l for l in f if "preparing per frame, the submitting thread" in l]
    lines = lines[len(lines) // 5:]  # leave the loading fifth out
    for l in lines:
        for n, rx in PARTS:
            m = re.search(rx, l)
            if m:
                vals[n].append(float(m.group(1)))
    rows[label] = {n: (st.median(v), sorted(v)[int(len(v) * 0.9)]) if v else (0, 0) for n, v in vals.items()}
    rows[label]["_n"] = len(lines)

labels = list(rows)
print(f"{'part (median / p90, ms a frame)':34}" + "".join(f"{l[:26]:>28}" for l in labels))
for n, _ in PARTS:
    print(f"{n:34}" + "".join(f"{rows[l][n][0]:>18.1f} /{rows[l][n][1]:>7.1f}" for l in labels))
print(f"{'SUM of top-level parts (median)':34}" + "".join(f"{sum(rows[l][n][0] for n in TOP):>18.1f}         " for l in labels))
print(f"{'lines':34}" + "".join(f"{rows[l]['_n']:>18}         " for l in labels))
