# knownsum.py (engineer NT1, 2026-12-04): the 'textures known' lines (VICTORY_TEX_KNOWN) and the textures' tells census
# ('textures told ... read once alone by who wrote their pages [...]', 'tells a frame by source [...]') over a run:
# means a frame over every 5 s line (all of the run, or --skip N lines first), the misses summed.
# usage: python knownsum.py <label> [--skip N]   (from victory-scarlett-5080-runs)
import re, sys
from collections import defaultdict

label = sys.argv[1]
skip = int(sys.argv[sys.argv.index("--skip") + 1]) if "--skip" in sys.argv else 0
SITE = re.compile(r"(recheck looks|new prints|same-bytes looks|refresh hashes \(turn/young/hot\)): asked ([\d.]+), not eligible ([\d.]+), told ([\d.]+), quiet ([\d.]+) \(([\d.]+) MB\), MISSES (\d+) \(total\), net ([\d.]+) found (\d+)")
FIRST = re.compile(r"read once alone by who wrote their pages \[([^\]]*)\]")
KEPT = re.compile(r"first reads ([\d.]+) by who wrote their pages \[([^\]]*)\]")
WHO = re.compile(r"([A-Za-z ]+?) ([\d.]+) \(([\d.]+) MiB\)")
SRC = re.compile(r"tells a frame by source: \[([^\]]*)\]")
SRCI = re.compile(r"([A-Za-z ]+?) ([\d.]+) \(([\d.]+) MiB where textures live; (\d+) in all\)")
known = []
told = []
for l in open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace"):
    if "textures known (VICTORY_TEX_KNOWN" in l:
        known.append(SITE.findall(l))
    elif "textures told (VICTORY_TEX_TOLD" in l:
        told.append(l)
known = known[skip:]
n = len(known)
print(f"== {label}: {n} 'textures known' lines (5 s each)")
acc = defaultdict(lambda: [0.0] * 6)
miss = defaultdict(int)
for line in known:
    for site, asked, no, tld, quiet, mb, misses, net, found in line:
        a = acc[site]
        for i, v in enumerate((asked, no, tld, quiet, mb, net)):
            a[i] += float(v)
        miss[site] += int(misses) + int(found)
for site, a in acc.items():
    print(f"   {site:34} a frame: asked {a[0] / n:6.1f}, not eligible {a[1] / n:6.1f}, told {a[2] / n:6.1f}, quiet {a[3] / n:6.1f} ({a[4] / n:5.2f} MB); misses + net finds over the run: {miss[site]}")
told = told[skip:]
m = len(told)
once = defaultdict(lambda: [0.0, 0.0])
src = defaultdict(lambda: [0.0, 0.0, 0.0])
for l in told:
    f = FIRST.search(l)
    if f:
        for who, c, mib in WHO.findall(f.group(1)):
            once[who.strip()][0] += float(c); once[who.strip()][1] += float(mib)
    s = SRC.search(l)
    if s:
        for who, c, mib, alln in SRCI.findall(s.group(1)):
            e = src[who.strip()]; e[0] += float(c); e[1] += float(mib); e[2] += float(alln)
print(f"   textures read once (picked by index), by who last wrote their pages, a frame ({m} lines):")
for who, (c, mib) in sorted(once.items(), key=lambda kv: -kv[1][0]):
    print(f"      {who:24} {c / m:7.2f} textures ({mib / m:6.2f} MiB)")
print("   tells a frame by source (where textures live / in all):")
for who, (c, mib, alln) in sorted(src.items(), key=lambda kv: -kv[1][2]):
    print(f"      {who:24} {c / m:7.2f} ({mib / m:6.2f} MiB) / {alln / m:8.1f} in all")
