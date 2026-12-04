"""(Engineer TH2) runcheck.py <label>: the house checks of a run, read from its log: "left out hook" lines (any voids
the run), the card check's THE BUG counts, the told check's stale-range windows, ERROR lines, device removal; then
the medians of the "bind native" and "bind moved" lines (gameplay: lines after the first 1 s THIN line with >= 20,000
calls), and THIN's wall in translation per 1k list calls (median of the 1 s lines with >= 20,000 calls)."""
import re, sys, statistics

R = 'E:/crash/victory-scarlett-5080-runs'
label = sys.argv[1]
lines = open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace').read().splitlines()
hook = [l for l in lines if 'left out hook' in l]
bug = [int(m.group(1)) for l in lines if 'card check' in l for m in [re.search(r'\(THE BUG, 0 is the goal\) (\d+)', l)] if m]
stale = [int(m.group(1)) for l in lines for m in [re.search(r'stale ranges (\d+)', l)] if m]
err = [l for l in lines if ' ERROR ' in l]
removed = [l for l in lines if 'removed' in l.lower() and 'device' in l.lower() and ('ERROR' in l or 'WARN' in l)]
print(f'{label}: "left out hook" {len(hook)}; card check THE BUG nonzero in {sum(1 for b in bug if b)} of {len(bug)} lines; '
      f'told check stale>0 in {sum(1 for s in stale if s)} of {len(stale)} windows; ERROR {len(err)}; device removal lines {len(removed)}')
for l in (hook + err)[:5]:
    print('   ', l[:240])
rx_thin = re.compile(r'list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms')
per1k, game_from = [], None
for i, l in enumerate(lines):
    m = rx_thin.search(l)
    if m and int(m.group(1)) >= 20000:
        per1k.append(float(m.group(2)) / int(m.group(1)) * 1000)
        if game_from is None:
            game_from = i
if per1k:
    print(f'THIN wall in translation per 1k calls: median {statistics.median(per1k):.2f} over {len(per1k)} lines')
num = re.compile(r'([A-Za-z][^;:]*?) (-?[\d.]+)(?=[;,)]| \(|$)')
def med_line(tag):
    rows = [l for l in lines[game_from or 0:] if tag in l]
    if not rows:
        return
    vals = {}
    for l in rows:
        body = l.split(tag, 1)[1]
        for k, v in num.findall(body):
            vals.setdefault(k.strip()[-60:], []).append(float(v))
    print(f'{tag.strip()}: {len(rows)} lines, medians: ' + '; '.join(f'{k} {statistics.median(v):.0f}' for k, v in vals.items() if len(v) == len(rows)))
med_line('bind moved (engineer TH2')
