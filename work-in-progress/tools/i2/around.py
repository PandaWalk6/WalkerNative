"""(Engineer I2) python around.py <label> <HH:MM:SS UTC> [<span s>] : distinct log messages (numbers masked) in the
window, with counts and the first text; and the largest gaps between consecutive log lines there."""
import re, sys, datetime, collections
R = 'E:/crash/victory-scarlett-5080-runs'
lab, hms = sys.argv[1], sys.argv[2]
span = float(sys.argv[3]) if len(sys.argv) > 3 else 4.0
rx = re.compile(r'^\d{4}-\d\d-\d\dT(\d\d):(\d\d):([\d.]+)Z\s+(\w+)\s+(.*)$')
h, m, s = (float(x) for x in hms.split(':'))
c = h * 3600 + m * 60 + s
g = collections.OrderedDict(); times = []
for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
    mm = rx.match(ln)
    if not mm:
        continue
    t = float(mm.group(1)) * 3600 + float(mm.group(2)) * 60 + float(mm.group(3))
    if abs(t - c) <= span / 2:
        times.append((t, mm.group(5)[:120]))
        k = (mm.group(4), re.sub(r'0x[0-9a-f]+|\d+(\.\d+)?', '#', mm.group(5))[:90])
        e = g.setdefault(k, [0, mm.group(5)[:400]]); e[0] += 1
for (lvl, k), (n, text) in g.items():
    print(f'{lvl} x{n}: {text}')
gaps = sorted(((b[0] - a[0], a) for a, b in zip(times, times[1:])), reverse=True)[:3]
for d, (t, text) in gaps:
    print(f'gap {d*1000:.0f} ms after {int(t//3600):02}:{int(t%3600//60):02}:{t%60:06.3f} {text}')
