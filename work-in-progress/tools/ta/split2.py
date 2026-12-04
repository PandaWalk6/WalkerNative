# (Engineer D1) Sums the texture pass split lines of texahead-2 and later (VICTORY_TEX_AHEAD_SPLIT=1) by pass kind.
#   python -I split2.py <stderr.log> [--from HH:MM:SS (UTC)] [--over MS] [--under MS] [--par on|off|verify]
# (Engineer D2) --par: only the passes of that VICTORY_TEX_PASS_PAR arm (texpar-1 and later lines say it).
import re, argparse
from collections import defaultdict

ap = argparse.ArgumentParser()
ap.add_argument('log')
ap.add_argument('--from', dest='start', default='')
ap.add_argument('--over', type=float, default=0.0)
ap.add_argument('--under', type=float, default=1e9)
ap.add_argument('--par', default='')
a = ap.parse_args()
A = re.compile(r'T(\d\d:\d\d:\d\d)\.\d+Z .*texture pass split \(VICTORY_TEX_AHEAD_SPLIT\): (\w+ pass) frame (\d+), ([\d.]+) ms, (\d+) of (\d+) due slots walked, prints ahead \w+(?:, par (\w+))?; steps:(.*)$')
B = re.compile(r'texture pass split, inside upload \(VICTORY_TEX_AHEAD_SPLIT\): (\w+ pass) frame (\d+); steps:(.*); did:(.*); causes:(.*)$')
S = defaultdict(lambda: defaultdict(float))
keep = set()
for line in open(a.log, encoding='utf-8', errors='replace'):
    if 'texture pass split' not in line:
        continue
    line = line.strip()
    m = A.search(line)
    if m:
        t, kind, frame, total, walked, due, par, steps = m.groups()
        total = float(total)
        ok = (not a.start or t >= a.start) and a.over <= total < a.under and (not a.par or (par or 'off') == a.par)
        if not ok:
            continue
        keep.add((kind, frame))
        s = S[kind]
        s['passes'] += 1
        s['total'] += total
        s['walked'] += int(walked)
        s['longest'] = max(s['longest'], total)
        for tok in steps.split():
            name, ms, n = tok.split(':')
            s['step ' + name] += float(ms)
            s['n ' + name] += int(n)
        continue
    m = B.search(line)
    if m:
        kind, frame, subs, did, causes = m.groups()
        if (kind, frame) not in keep:
            continue
        s = S[kind]
        for tok in subs.split():
            name, ms, n = tok.split(':')
            s['sub ' + name] += float(ms)
            s['subn ' + name] += int(n)
        for tok in did.split():
            name, n = tok.split(':')
            s['did ' + name] += int(n)
        for tok in causes.split():
            name, n, mb = tok.split(':')
            s['cause ' + name] += int(n)
            s['causemb ' + name] += float(mb)
for kind, s in S.items():
    n = max(s['passes'], 1)
    tot = s['total']
    print(f"{kind}{' (par ' + a.par + ')' if a.par else ''}: {int(s['passes'])} passes ({a.start or 'whole run'}, {a.over:g} <= ms < {a.under:g}): {tot/1e3:.2f} s, "
          f"{tot/n:.1f} ms each, longest {s['longest']:.1f}; {s['walked']/n:.0f} slots walked a pass")
    print("  steps (s, % of the passes' time, per pass, us each):")
    for k in sorted([k for k in s if k.startswith('step ')], key=lambda k: -s[k]):
        name = k[5:]
        cnt = s['n ' + name]
        print(f"    {name:18s} {s[k]/1e3:7.2f} s {100*s[k]/max(tot,1e-9):5.1f} %  {cnt/n:7.0f} a pass  {1e3*s[k]/max(cnt,1):8.1f} us")
    up = s.get('step upload', 0.0)
    print(f"  inside upload ({up/1e3:.2f} s; % of upload):")
    for k in sorted([k for k in s if k.startswith('sub ')], key=lambda k: -s[k]):
        name = k[4:]
        cnt = s['subn ' + name]
        print(f"    {name:18s} {s[k]/1e3:7.2f} s {100*s[k]/max(up,1e-9):5.1f} %  {cnt/n:7.0f} a pass  {1e3*s[k]/max(cnt,1):8.1f} us")
    print("  did (a pass): " + ', '.join(f"{k[4:]} {s[k]/n:.1f}" for k in s if k.startswith('did ')))
    print("  causes (a pass, MB a pass): " + ', '.join(f"{k[6:]} {s[k]/n:.1f} ({s['causemb ' + k[6:]]/n:.1f})" for k in s if k.startswith('cause ')))
