"""(Engineer I3) python blockdiff.py <label> <HH:MM:SS.fff UTC from> <HH:MM:SS.fff UTC to> [<ratio>=3] [<min abs>=5]
Compares every log message (numbers masked = its key) that falls in the window [from, to + 1.5 s] with the same key's
values in the 60 s before the window (median per number position). Prints numbers that grew by <ratio>x and by at least
<min abs>, and keys that appear in the window but never in the 60 s before (new messages). Reads only."""
import re, sys, statistics, collections
R = 'E:/crash/victory-scarlett-5080-runs'
lab, a, b = sys.argv[1], sys.argv[2], sys.argv[3]
ratio = float(sys.argv[4]) if len(sys.argv) > 4 else 3.0
mina = float(sys.argv[5]) if len(sys.argv) > 5 else 5.0
rx = re.compile(r'^\d{4}-\d\d-\d\dT(\d\d):(\d\d):([\d.]+)Z\s+(\w+)\s+(.*)$')
num = re.compile(r'0x[0-9a-f]+|-?\d+(?:\.\d+)?')
def sec(h):
    x = h.split(':'); return float(x[0]) * 3600 + float(x[1]) * 60 + float(x[2])
t0, t1 = sec(a), sec(b) + 1.5
before = collections.defaultdict(list); inwin = []
for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
    m = rx.match(ln)
    if not m:
        continue
    t = float(m.group(1)) * 3600 + float(m.group(2)) * 60 + float(m.group(3))
    if t < t0 - 60 or t > t1:
        continue
    msg = m.group(5)
    key = (m.group(4), num.sub('#', msg))
    vals = num.findall(msg)
    if t < t0:
        before[key].append(vals)
    else:
        inwin.append((t, key, vals, msg))
for t, key, vals, msg in inwin:
    stamp = f'{int(t//3600):02}:{int(t%3600//60):02}:{t%60:06.3f}'
    if key not in before:
        print(f'{stamp} NEW {key[0]}: {msg[:600]}')
        continue
    rows = [r for r in before[key] if len(r) == len(vals)]
    if not rows:
        continue
    out = []
    words = num.split(msg)
    for i, v in enumerate(vals):
        if v.startswith('0x'):
            continue
        try:
            x = float(v); med = statistics.median(float(r[i]) for r in rows)
        except ValueError:
            continue
        if x - med >= mina and (med <= 0 or x / med >= ratio):
            ctx = words[i + 1][:60] if i + 1 < len(words) else ''
            pre = words[i][-50:]
            out.append(f'[{pre.strip()}] {med:g} -> {x:g} [{ctx.strip()}]')
    if out:
        print(f'{stamp} {key[1][:90]}')
        for o in out:
            print('     ' + o)
