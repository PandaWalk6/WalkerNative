# critmeter.py (lead): medians of the VICTORY_CRIT_METER line per run (the loading fifth left out).
# usage: python critmeter.py <label> [<label> ...]   (from victory-scarlett-5080-runs)
import re, sys, statistics as st

RX = re.compile(
    r"submitting thread jobs ([\d.]+) ms wall, ([\d.]+) on a processor \(([\d.]+) off\), ([\d.]+) jobs; its whole loop ([\d.]+) wall "
    r"([\d.]+) on a processor, idle in the line ([\d.]+); translating chunks ([\d.]+) thread-ms wall, ([\d.]+) on a processor "
    r"\(([\d.]+) off\), (\d+) chunks")
NAMES = ["submit jobs wall", "submit on a processor", "submit off", "jobs", "frame (its whole loop)", "loop on a processor",
         "submit idle in the line", "translation thread-ms wall", "translation on a processor", "translation off", "chunks"]

rows = {}
for label in sys.argv[1:]:
    v = []
    threads = "?"
    with open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        for l in f:
            m = RX.search(l)
            if m:
                v.append([float(x) for x in m.groups()])
    try:
        with open(f"bench-{label}/env.txt", encoding="utf-8", errors="replace") as f:
            for l in f:
                if l.startswith("VICTORY_THIN_THREADS="):
                    threads = l.strip().split("=")[1]
    except OSError:
        pass
    v = v[len(v) // 5:]
    rows[label] = ([st.median(c) for c in zip(*v)] if v else [0] * len(NAMES), len(v), threads)

labels = list(rows)
print(f"{'median per frame':30}" + "".join(f"{l[-22:]:>24}" for l in labels))
for i, n in enumerate(NAMES):
    print(f"{n:30}" + "".join(f"{rows[l][0][i]:>24.1f}" for l in labels))
print(f"{'translation threads':30}" + "".join(f"{rows[l][2]:>24}" for l in labels))
print(f"{'translation busy share':30}" + "".join(
    (f"{rows[l][0][7] / (float(rows[l][2]) * rows[l][0][4]) * 100:>23.0f}%" if rows[l][2] != '?' and rows[l][0][4] else f"{'?':>24}") for l in labels))
print(f"{'lines':30}" + "".join(f"{rows[l][1]:>24}" for l in labels))
