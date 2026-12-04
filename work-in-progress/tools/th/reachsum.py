"""(Engineer TH) reachsum.py <stderr.log>: the table root CBV reach counters of a thin-3 run: the REACH part of the
'bind native' lines (median / max a frame, and when SHORTER was non-zero), and the 'bind reach by program' lines
gathered over the run (each program+descriptor: lines seen in, binds a frame summed over lines, bytes bound, reach)."""
import re, sys, statistics, collections
path = sys.argv[1]
looked, computed, short, kb, padded, when = [], [], [], [], [], []
progs = collections.defaultdict(lambda: [0, 0.0, 1 << 32, 0, ''])
rx = re.compile(r'REACH \(engineer TH, VICTORY_BIND_CBV_REACH (\w+)\): root CBVs looked at ([\d.]+), read at a computed place ([\d.]+), '
                r'bound SHORTER than the program reads ([\d.]+) \(([\d.]+) KB of zeros lacking\), given a padded copy ([\d.]+)')
for line in open(path, encoding='utf-8', errors='replace'):
    m = rx.search(line)
    if m:
        looked.append(float(m.group(2))); computed.append(float(m.group(3))); short.append(float(m.group(4)))
        kb.append(float(m.group(5))); padded.append(float(m.group(6)))
        if float(m.group(4)) > 0:
            when.append((line[11:19], float(m.group(4))))
    if 'bind reach by program' in line:
        body = line.split('): ', 1)[1] if '): ' in line else ''
        for item in body.strip().split(' | '):
            m2 = re.match(r'(\S*) (\S+) d(\d+): ([\d.]+) a frame, bound (\d+)-(\d+) B, read to (\S+)', item.strip())
            if not m2:
                continue
            key = (m2.group(1), m2.group(2), int(m2.group(3)))
            p = progs[key]
            p[0] += 1; p[1] += float(m2.group(4)); p[2] = min(p[2], int(m2.group(5))); p[3] = max(p[3], int(m2.group(6))); p[4] = m2.group(7)
med = lambda v: statistics.median(v) if v else float('nan')
print(f'{path}: {len(looked)} bind native lines with REACH')
if looked:
    print(f'  a frame, median (max): looked at {med(looked):.0f} ({max(looked):.0f}), computed {med(computed):.0f} ({max(computed):.0f}), '
          f'SHORTER {med(short):.1f} ({max(short):.1f}), KB lacking {med(kb):.2f} ({max(kb):.2f}), padded {med(padded):.1f} ({max(padded):.1f})')
    print(f'  lines with SHORTER > 0: {len(when)}; first {when[:6]}; last {when[-3:]}')
print(f'  programs named ({len(progs)}):')
for (name, h, k), (lines, rate, lo, hi, reach) in sorted(progs.items(), key=lambda kv: -kv[1][1])[:40]:
    print(f'    {name or "?":48} {h} d{k}: in {lines} lines, {rate:.1f} binds a frame summed, bound {lo}-{hi} B, read to {reach}')
