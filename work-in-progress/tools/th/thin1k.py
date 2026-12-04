import re, sys, statistics, os
# median THIN wall-in-translation per 1k list calls over 1 s lines with >= MIN calls, after SKIP lines
R = re.compile(r"list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms")
MIN = int(os.environ.get("MIN", "20000"))
for label in sys.argv[1:]:
    d = label if os.path.isdir(label) else f"E:/crash/victory-scarlett-5080-runs/bench-{label}"
    vals = []; calls = []; ms = []
    with open(os.path.join(d, "stderr.log"), encoding="utf-8", errors="replace") as f:
        for line in f:
            m = R.search(line)
            if m:
                c = int(m.group(1)); t = float(m.group(2))
                if c >= MIN:
                    vals.append(t / c * 1000); calls.append(c); ms.append(t)
    env = open(os.path.join(d, "env.txt"), encoding="utf-8", errors="replace").read() if os.path.exists(os.path.join(d, "env.txt")) else ""
    flags = [k for k in ("VICTORY_BIND_NATIVE", "VICTORY_TOLD_CHECK", "VICTORY_CARD_CHECK", "VICTORY_AB", "VICTORY_THIN_KEEP", "VICTORY_HASH_WORDS", "VICTORY_LEDGER_CHECK") if k in env]
    if vals:
        print(f"{label}: lines {len(vals)}, calls med {statistics.median(calls):.0f}, ms med {statistics.median(ms):.1f}, per1k med {statistics.median(vals):.2f} ; {flags}")
    else:
        print(f"{label}: no lines; {flags}")
