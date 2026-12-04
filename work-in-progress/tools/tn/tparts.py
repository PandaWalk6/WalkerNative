"""(Engineer TN1) tparts.py <label> [--after HH:MM:SS] [--top N]: medians of TP1's "TPROF parts per frame" and "TPROF
calls by kind per frame" lines (VICTORY_TPROF=1) over a run's gameplay lines (all-calls time >= 100 ms a frame), the
largest first: ms a frame, calls a frame, us a call. Reads only."""
import re, sys, statistics as st
R = 'E:/crash/victory-scarlett-5080-runs'
args = sys.argv[1:]
label = args[0]
after = args[args.index('--after') + 1] if '--after' in args else None
top = int(args[args.index('--top') + 1]) if '--top' in args else 40
RX = re.compile(r'^(.*?) (\d+)/f ([\d.]+) us ([\d.]+) ms')
RX_ALL = re.compile(r'all ([\d.]+) ms in (\d+) calls')
kinds, parts = {}, {}
n_k = n_p = 0
ok = False
for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    if 'TPROF ' not in line:
        continue
    if after and line[11:19] < after:
        continue
    if 'TPROF calls by kind per frame' in line:
        m = RX_ALL.search(line)
        ok = bool(m) and float(m.group(1)) >= 100.0
        if not ok:
            continue
        n_k += 1
        target = kinds
    elif 'TPROF parts per frame' in line:
        if not ok:
            continue
        n_p += 1
        target = parts
    else:
        continue
    body = line.split('per frame', 1)[1]
    body = body.split(': ', 1)[1] if ': ' in body else body
    for item in body.split('; '):
        m = RX.match(item.strip())
        if m:
            target.setdefault(m.group(1).strip(), []).append((int(m.group(2)), float(m.group(3)), float(m.group(4))))
for name, table, n in (('KINDS', kinds, n_k), ('PARTS', parts, n_p)):
    print(f'{label} {name} ({n} lines): median ms a frame, calls a frame, us a call')
    rows = sorted(((st.median(v[2] for v in vals), st.median(v[0] for v in vals), st.median(v[1] for v in vals), k)
                   for k, vals in table.items()), reverse=True)
    for ms, calls, us, k in rows[:top]:
        print(f'  {ms:8.2f} ms  {calls:7.0f}/f  {us:8.2f} us  {k}')
