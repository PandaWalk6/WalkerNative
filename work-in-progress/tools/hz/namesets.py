"""(Engineer H, haze study) namesets.py <captures dir> <setA frames lo-hi> <setB frames lo-hi> [<setC lo-hi>]: the union of
program names (hash suffixes cut) over the ops listings of each frame range, and for each name how many listings of
each range hold it, the draw count per listing (sum of draw instances is not parsed: ops), and the names found in one
range only. Listings without VICTORY_OPS_BY_RECORDING hold part of a frame, so a union over many frames is used."""
import glob, os, re, sys
from collections import Counter, defaultdict
d = sys.argv[1]
ranges = []
for a in sys.argv[2:]:
    lo, hi = (int(x) for x in a.split('-'))
    ranges.append((lo, hi))
files = {}
for p in glob.glob(os.path.join(d, 'frame-*-ops.txt')):
    m = re.search(r'frame-(\d+)-ops\.txt$', p)
    files[int(m.group(1))] = p
per = []
for lo, hi in ranges:
    fr = sorted(f for f in files if lo <= f <= hi)
    cnt = Counter()
    ops = Counter()
    for f in fr:
        seen = set()
        for line in open(files[f], encoding='utf-8', errors='replace'):
            m = re.match(r'\d+ list 0x[0-9a-f]+ .*? names \[([^\]]*)\]', line)
            if m:
                n = re.sub(r'_[0-9a-f]{6,}\b', '', m.group(1))
                n = re.sub(r'\d+$', '#', n)  # numbered families (Gather_Classified_7) together
                ops[n] += 1
                seen.add(n)
        for n in seen:
            cnt[n] += 1
    per.append((lo, hi, fr, cnt, ops))
for lo, hi, fr, cnt, ops in per:
    print(f'range {lo}-{hi}: {len(fr)} listings, {len(cnt)} names')
allnames = set().union(*[set(p[3]) for p in per])
def row(n):
    return '  '.join(f'{p[3][n]:>3}/{len(p[2]):<3} {p[4][n] / max(1, p[3][n]):6.1f}' for p in per)
print('\nnames in ONE range only (listings holding it / listings, ops per holding listing):')
for i, p in enumerate(per):
    only = sorted(n for n in p[3] if all(n not in q[3] for j, q in enumerate(per) if j != i))
    print(f'-- only in {p[0]}-{p[1]} ({len(only)}):')
    for n in sorted(only, key=lambda n: -p[3][n]):
        print(f'   {row(n)}  {n}')
print('\nnames whose share of listings differs most (in range 2 vs range 1):')
a, b = per[0], per[1]
diff = []
for n in allnames:
    fa = a[3][n] / max(1, len(a[2])); fb = b[3][n] / max(1, len(b[2]))
    diff.append((fb - fa, n))
for dv, n in sorted(diff, reverse=True)[:40]:
    print(f'   {dv:+.2f}  {row(n)}  {n}')
