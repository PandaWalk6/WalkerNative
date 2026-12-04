"""(Engineer I2) python window.py <label> <seconds after the first log line> [<span s>] : the log lines in that window
(UTC stamps), grouped by their first 110 characters after the level, with counts; WARN/ERROR lines first."""
import re, sys, datetime, collections
R = 'E:/crash/victory-scarlett-5080-runs'
lab, at = sys.argv[1], float(sys.argv[2])
span = float(sys.argv[3]) if len(sys.argv) > 3 else 6.0
rx = re.compile(r'^(\d{4}-\d\d-\d\dT[\d:.]+)Z\s+(\w+)\s+(.*)$')
t0 = None
groups = collections.OrderedDict()
for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
    m = rx.match(ln)
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)[:26]).timestamp()
    t0 = t0 or t
    if at - span / 2 <= t - t0 <= at + span / 2:
        key = (m.group(2), re.sub(r'0x[0-9a-f]+|\d+(\.\d+)?', '#', m.group(3))[:110])
        g = groups.setdefault(key, [0, m.group(1)[11:23], m.group(3)[:300]])
        g[0] += 1
for (lvl, k), (n, first, text) in sorted(groups.items(), key=lambda x: (x[0][0] not in ('WARN', 'ERROR'), x[1][1])):
    if lvl in ('WARN', 'ERROR') or n <= 3:
        print(f'{first} {lvl} x{n}: {text}')
