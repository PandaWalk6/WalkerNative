"""framevents.py <label> <warm epoch> (engineer W): for warm frames by class (<=60, 60-100, >100 ms), the share whose
interval or the one before holds (a) "first bind", (b) "shader translated", (c) a host pipeline made ("host [mesh ]pipeline
shaders="), (d) "host pipeline library saved", (e) "begin to be dropped". Frame times: the WAITLOG frame lengths summed,
placed on the log's clock by the WAITLOG held lines (a wait released while presented()=B lies in frame B+1)."""
import bisect
import collections
import datetime as dt
import re
import sys

label, warm = sys.argv[1], float(sys.argv[2])
ansi = re.compile(r'\x1b\[[0-9;]*m')
rx_t = re.compile(r'^(\S+)Z ')
kinds = {'a first bind': re.compile(r'"?first bind'), 'b shader translated': re.compile(r'shader translated'),
         'c pipeline made': re.compile(r'host (mesh )?pipeline shaders='), 'd library saved': re.compile(r'host pipeline library saved'),
         'e drops begin': re.compile(r'begin to be dropped')}
ev = collections.defaultdict(list)
saves = []
lens, held = {}, []
for raw in open(f'E:/crash/victory-scarlett-5080-runs/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    line = ansi.sub('', raw)
    m = rx_t.match(line)
    if not m:
        continue
    try:
        t = dt.datetime.fromisoformat(m.group(1)[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
    except ValueError:
        continue
    if 'WAITLOG frame ' in line:
        f = re.search(r'WAITLOG frame (\d+) ([\d.]+) ms', line)
        lens[int(f.group(1))] = float(f.group(2)) / 1000
        continue
    if 'WAITLOG held ' in line:
        f = re.search(r'frame \d+->(\d+)', line)
        held.append((t, int(f.group(1))))
        continue
    for k, rx in kinds.items():
        if rx.search(line):
            ev[k].append(t)
            if k.startswith('d'):
                b = re.search(r'bytes=(\d+)', line)
                saves.append((t, int(b.group(1)) if b else -1))
ks = sorted(lens)
E, acc = {}, 0.0
for k in ks:
    acc += lens[k]
    E[k] = acc
# Offset per held line: E(B) + o <= t <= E(B+1) + o.
los, his = [], []
for t, b in held:
    if b in E and b + 1 in E:
        los.append(t - E[b + 1])
        his.append(t - E[b])
lo, hi = max(los), min(his)
o = (lo + hi) / 2 if lo <= hi else sorted(l + h for l, h in zip(los, his))[len(los) // 2] / 2
print(f'{label}: {len(ks)} frames, offset window {1000 * (hi - lo):.1f} ms wide ({"consistent" if lo <= hi else "INCONSISTENT, median used"})')
for k in ev:
    ev[k].sort()


def count(k, a, b):
    return bisect.bisect_right(ev[k], b) - bisect.bisect_left(ev[k], a)


cls = lambda ms: '<=60' if ms <= 0.060 else ('60-100' if ms <= 0.100 else '>100')
n = collections.Counter()
hit = collections.defaultdict(collections.Counter)
for k in ks:
    if k - 2 not in E or E[k - 1] + o < warm + 3:
        continue
    c = cls(lens[k])
    n[c] += 1
    a, b = E[k - 2] + o, E[k] + o
    for kind in kinds:
        if count(kind, a, b):
            hit[c][kind] += 1
print('share of warm frames whose interval or the one before holds each (frames):')
for c in ['<=60', '60-100', '>100']:
    print(f'  {c:>7} ({n[c]:>5}): ' + ', '.join(f'{kind} {100 * hit[c][kind] / max(1, n[c]):.1f}%' for kind in kinds))
w = [(t, b) for t, b in saves if t > warm]
print(f'library saves in the warm part: {len(w)}: ' + ', '.join(f'{(t - warm):.0f}s {b / 1e6:.1f}MB' for t, b in w[:12]))
ok = sum(1 for t, b in held if b in E and b + 1 in E and E[b] + o <= t <= E[b + 1] + o)
print(f'mapping check: {ok} of {len(held)} held releases fall in their frame; off by <=5 ms: '
      f'{sum(1 for t, b in held if b in E and b + 1 in E and E[b] + o - 0.005 <= t <= E[b + 1] + o + 0.005)}')
print('frames > 100 ms: frame, ms, events in it or the one before (a b c d e), nearest first bind before its end (ms):')
fb = ev['a first bind']
for k in ks:
    if k - 2 in E and E[k - 1] + o >= warm + 3 and lens[k] > 0.100:
        a, b = E[k - 2] + o, E[k] + o
        i = bisect.bisect_right(fb, b) - 1
        print(f'  {k} {1000 * lens[k]:.0f} ' + ' '.join(str(count(kind, a, b)) for kind in kinds) + f' | {1000 * (b - fb[i]):.0f}' if i >= 0 else '')
