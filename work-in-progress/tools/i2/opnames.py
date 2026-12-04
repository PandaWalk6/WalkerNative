"""(Engineer I2) python opnames.py <label> [<regex>] : over every frame-N-ops.txt of a capture run, the programs named
(the 'names [...]' field), how many listings hold each and the frames; filtered by <regex> if given."""
import re, sys, glob, collections
R = 'E:/crash/victory-scarlett-5080-runs'
lab = sys.argv[1]
flt = re.compile(sys.argv[2], re.I) if len(sys.argv) > 2 else None
rx = re.compile(r'names \[([^\]]*)\]')
seen = collections.defaultdict(set)
n = 0
for f in sorted(glob.glob(f'{R}/captures-{lab}/frame-*-ops.txt')):
    fr = int(re.search(r'frame-(\d+)-ops', f).group(1))
    n += 1
    for ln in open(f, encoding='utf-8', errors='replace'):
        m = rx.search(ln)
        if m:
            for name in m.group(1).split(', '):
                if not flt or flt.search(name):
                    seen[name].add(fr)
print(f'{lab}: {n} listings, {len(seen)} programs' + (f' matching {sys.argv[2]}' if flt else ''))
for name, frs in sorted(seen.items(), key=lambda x: -len(x[1]))[:80]:
    print(f'{len(frs):3} {name[:110]}  frames {min(frs)}..{max(frs)}')
