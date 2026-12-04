"""(Engineer TH) bindline.py <stderr.log> [from HH:MM:SS] [to HH:MM:SS]: medians of the 'bind native' lines (5 s) and of THIN
per frame and per 1k list calls (the 1 s 'list calls translated ... ms (all threads)' lines), over a window."""
import re, sys, statistics
path = sys.argv[1]; t0 = sys.argv[2] if len(sys.argv) > 2 else '00:00:00'; t1 = sys.argv[3] if len(sys.argv) > 3 else '99:99:99'
F = {'stages': r'stages with table root CBVs ([\d.]+)', 'root set': r'ROOT CBVS set ([\d.]+)', 'from table': r'own snapshot ([\d.]+)',
     'fills': r'fills ([\d.]+)', 'ordered': r'ordered ([\d.]+)', 'live': r'live ([\d.]+)', 'zeros': r'zeros ([\d.]+)',
     'new': r'\(ON\): new ([\d.]+)', 'found same': r'same title table ([\d.]+)', 'found other': r'at another ([\d.]+)',
     'old new': r'\(OFF\): new ([\d.]+)', 'old found': r'\(OFF\): new [\d.]+, found again ([\d.]+)', 'slots': r'slots made in new tables ([\d.]+)',
     'cbv left out': r'constant buffers left out ([\d.]+)', 'card': r'brought by the card \(wc arena\) ([\d.]+)',
     'reach short': r'bound SHORTER than the program reads ([\d.]+)', 'reach computed': r'read at a computed place ([\d.]+)'}
vals = {k: [] for k in F}; thin = []; per1k = []; frames = []
for line in open(path, encoding='utf-8', errors='replace'):
    t = line[11:19]
    if not (t0 <= t <= t1):
        continue
    if 'bind native (VICTORY_BIND_NATIVE=1' in line:
        for k, p in F.items():
            m = re.search(p, line)
            if m:
                vals[k].append(float(m.group(1)))
    m = re.search(r'list calls translated[^:]*: (\d+) in ([\d.]+) ms \(all threads\)', line)
    if m:
        calls, ms = float(m.group(1)), float(m.group(2))
        if calls > 0:
            per1k.append(ms / calls * 1000)
    m = re.search(r'fps, ([\d.]+) ms/frame.*?(\d+) draws/frame', line)
    if m:
        frames.append((float(m.group(1)), int(m.group(2))))
med = lambda v: statistics.median(v) if v else float('nan')
print(f'{path} {t0}-{t1}: bind native lines {len(vals["new"])}')
for k, v in vals.items():
    if v:
        print(f'  {k:16} {med(v):10.0f}  (min {min(v):.0f} max {max(v):.0f})')
print(f'  THIN ms per 1k list calls (1 s lines): median {med(per1k):.3f} over {len(per1k)} lines')
if frames:
    print(f'  frame ms median {med([f[0] for f in frames]):.1f}, draws median {med([f[1] for f in frames]):.0f} over {len(frames)} lines')
