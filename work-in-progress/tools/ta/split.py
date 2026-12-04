# (Engineer D1) Sums the "texture pass split" lines (VICTORY_TEX_AHEAD_SPLIT=1) of a run's stderr.log by pass kind.
#   python -I split.py <stderr.log> [--from HH:MM:SS (UTC, the warm start)] [--over MS (only passes this long)]
import re, sys, argparse
from collections import defaultdict

ap = argparse.ArgumentParser()
ap.add_argument('log')
ap.add_argument('--from', dest='start', default='')
ap.add_argument('--over', type=float, default=0.0)
a = ap.parse_args()
head = re.compile(r'^\S+T(\d\d:\d\d:\d\d)\.\d+Z .*texture pass split \(VICTORY_TEX_AHEAD_SPLIT\): (\w+ pass) frame (\d+), ([\d.]+) ms, (\d+) of (\d+) due slots walked, prints ahead (\w+): (.*)$')
part = re.compile(r'([a-z ]+?) ([\d.]+)(?: \((\d+)(?: chunks)?\))?(?:;|$)')
sums = defaultdict(lambda: defaultdict(float))
for line in open(a.log, encoding='utf-8', errors='replace'):
    if 'texture pass split' not in line:
        continue
    m = head.match(line.strip())
    if not m:
        continue
    t, kind, frame, total, walked, due, ahead, rest = m.groups()
    if a.start and t < a.start:
        continue
    total = float(total)
    if total < a.over:
        continue
    s = sums[kind]
    s['passes'] += 1
    s['total ms'] += total
    s['walked'] += int(walked)
    s['due'] += int(due)
    s['longest'] = max(s['longest'], total)
    for p in part.finditer(rest):
        name, ms, n = p.group(1).strip(), float(p.group(2)), p.group(3)
        s[name + ' ms'] += ms
        if n:
            s[name + ' n'] += int(n)
for kind, s in sums.items():
    n = s['passes']
    print(f"{kind}: {int(n)} passes over 10 ms ({a.start or 'whole run'}{', over %g ms' % a.over if a.over else ''}): "
          f"{s['total ms']/1e3:.2f} s in all, {s['total ms']/max(n,1):.1f} ms each, longest {s['longest']:.1f}; "
          f"slots walked {s['walked']/max(n,1):.0f} of {s['due']/max(n,1):.0f} due a pass")
    for k in sorted(s):
        if k.endswith(' ms') and k != 'total ms':
            name = k[:-3]
            cnt = s.get(name + ' n', 0)
            print(f"   {name:34s} {s[k]/1e3:7.2f} s ({100*s[k]/max(s['total ms'],1):4.1f} %)" + (f", {cnt/max(n,1):.0f} a pass, {1e3*s[k]/cnt:.1f} us each" if cnt else ''))
