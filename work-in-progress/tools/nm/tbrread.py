"""tbrread.py (engineer NM1): a same-run A/B of VICTORY_TEXBACK_RANGED (VICTORY_AB=10,VICTORY_TEXBACK_RANGED) read per arm.
Reads only (stderr.log, the native present trace).
    python tbrread.py <label> [--skip-s 100] [--switch VICTORY_TEXBACK_RANGED]
1. Per arm, from the one-second lines inside the arm's phases (each phase's first 2 s left out): the relay's landing time,
   its wait for the card; the submitting thread's waiting for flights (preparing line); settles' 'title memory read' ms.
2. Per arm, summed over the run and divided by the arm's presented frames: texback's waits by arm (landing / making
   targets, submitting thread / others) and the mapping lock's reader waits by site and thread (VICTORY_MAP_LOCK_SITES).
3. Native frames per arm by phase draw count: phases binned by their draws a frame; in each bin each arm's native
   mean, p95, p99, frames over 50 and 100 ms (each phase's first 2 s left out).
4. The writers by site over the run (both arms together) and the remap meter's totals.
"""
import collections
import datetime as dt
import os
import re
import statistics as st
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

L = sys.argv[1]
a = sys.argv[2:]
SKIP = float(a[a.index('--skip-s') + 1]) if '--skip-s' in a else 100.0
SW = a[a.index('--switch') + 1] if '--switch' in a else 'VICTORY_TEXBACK_RANGED'
r = stability.load(L, skip=0)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
pres = list(zip(r['at'], r['iv']))


def ts(line):
    return dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp() - start


PH = re.compile(r'A/B phase (\d+) bits \d+ on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
RELAY = re.compile(r'that thread waited ([\d.]+) ms for the card with nothing to land .*?, and was ([\d.]+) ms landing in all')
PREP = re.compile(r'([\d.]+) waiting for flights, ')
SET = re.compile(r'settles, per frame, by what settled: .*?title memory read ([\d.]+)')
ARM = re.compile(r'ranged 0: landing: submitting thread ([\d.]+) ms in (\d+) \(longest ([\d.]+)\), other threads ([\d.]+) ms in (\d+) \(longest ([\d.]+)\); '
                 r'making targets: submitting thread ([\d.]+) ms in (\d+) \(longest ([\d.]+)\), other threads ([\d.]+) ms in (\d+) \(longest ([\d.]+)\); '
                 r'ranged 1: landing: submitting thread ([\d.]+) ms in (\d+) \(longest ([\d.]+)\), other threads ([\d.]+) ms in (\d+) \(longest ([\d.]+)\); '
                 r'making targets: submitting thread ([\d.]+) ms in (\d+) \(longest ([\d.]+)\), other threads ([\d.]+) ms in (\d+) \(longest ([\d.]+)\)')
SITE_R = re.compile(r'([\w.]+:\d+) (.+?) ranged (\d): (\d+) waits ([\d.]+) ms \(longest ([\d.]+), over 1 ms (\d+)\)')
SITE_W = re.compile(r'([\w.]+:\d+): (\d+) changes, waited for readers ([\d.]+) ms \(longest ([\d.]+)\), held ([\d.]+) ms \(longest ([\d.]+)\), (.+?) announced a change')
FINE = re.compile(r'last 5 s: (\d+) waits ([\d.]+) ms \(longest ([\d.]+) ms\)')

phases = []
prev_t = None
lines = collections.defaultdict(list)
arm_tot = [[0.0] * 24]
site_r = collections.defaultdict(lambda: [0, 0.0, 0.0, 0])
site_w = collections.defaultdict(lambda: [0, 0.0, 0.0, 0.0, 0.0])
longs = []
remap = []
with open(os.path.join(stability.RUNS, 'bench-' + L, 'stderr.log'), encoding='utf-8', errors='replace') as f:
    for line in f:
        if 'A/B phase' in line:
            m = PH.search(line)
            if m:
                t = ts(line)
                if prev_t is not None:
                    on = SW in [s for s in re.split(r'[,\s]+', m.group(2)) if s]
                    phases.append((prev_t, t, on, int(m.group(7))))
                prev_t = t
            continue
        if 'the relay per frame' in line:
            m = RELAY.search(line)
            if m:
                lines['relay'].append((ts(line), float(m.group(2)), float(m.group(1))))
        elif 'preparing per frame, the submitting thread' in line:
            m = PREP.search(line)
            if m:
                lines['flights'].append((ts(line), float(m.group(1))))
        elif 'settles, per frame, by what settled' in line:
            m = SET.search(line)
            if m:
                lines['settle'].append((ts(line), float(m.group(1))))
        elif 'mapping lock readers (VICTORY_MAP_LOCK_FINE' in line:
            m = FINE.search(line)
            if m:
                lines['fine'].append((ts(line), float(m.group(2))))
        elif "texture readbacks' waits for the mapping lock by arm" in line:
            m = ARM.search(line)
            if m and ts(line) >= SKIP:
                g = [float(x) for x in m.groups()]
                arm_tot[0] = [x + y for x, y in zip(arm_tot[0], g)]
        elif 'mapping lock by site (VICTORY_MAP_LOCK_SITES' in line:
            if ts(line) < SKIP:
                continue
            body = line.split('readers that waited, by site, thread and VICTORY_TEXBACK_RANGED arm: [', 1)[1]
            rd, rest = body.split(']; the longest waits over 1 ms: [', 1)
            lg, wr = rest.split(']; writers by site: [', 1)
            for m in SITE_R.finditer(rd):
                k = (m.group(1), m.group(2), int(m.group(3)))
                e = site_r[k]
                e[0] += int(m.group(4))
                e[1] += float(m.group(5))
                e[2] = max(e[2], float(m.group(6)))
                e[3] += int(m.group(7))
            for m in SITE_W.finditer(wr):
                e = site_w[m.group(1)]
                e[0] += int(m.group(2))
                e[1] += float(m.group(3))
                e[2] = max(e[2], float(m.group(4)))
                e[3] += float(m.group(5))
                e[4] = max(e[4], float(m.group(6)))
            # (Entries hold '; ' themselves: matched whole, each ends with its submission number.)
            for m in re.finditer(r'(\d+\.\d) ms ([\w.]+:\d+ \[.*?submission \d+)', lg):
                longs.append((float(m.group(1)), ts(line), m.group(0)))
        elif 'remap meter (VICTORY_REMAP_METER=1)' in line and ts(line) >= SKIP:
            remap.append(line.split('last 5 s: ', 1)[1].strip())

phases = [p for p in phases if p[0] >= SKIP]
frames = {False: 0, True: 0}
for b, e, on, d in phases:
    frames[on] += sum(1 for at, iv in pres if b <= at < e)


def arm_of(t, lead=2.0):
    """The arm of a line stamped t whose window is the second before it, if wholly inside a phase past its first `lead` s."""
    for b, e, on, d in phases:
        if b + lead + 1 <= t <= e:
            return on
    return None


print(f'{L}: {len(phases)} phases after {SKIP:.0f} s ({sum(p[2] for p in phases)} on); presented frames off {frames[False]}, on {frames[True]}')
print('\n1. one-second lines inside the phases (ms a frame), off -> ON:')
for k, idx, name in (('relay', 1, "the relay's landing in all"), ('relay', 2, "the relay's wait for the card with nothing to land"),
                     ('flights', 1, "the submitting thread's waiting for flights"), ('settle', 1, "settles' title memory read (ms)")):
    by = {False: [], True: []}
    for row in lines[k]:
        on = arm_of(row[0])
        if on is not None:
            by[on].append(row[idx])
    if by[False] and by[True]:
        print(f'  {name:55} {st.mean(by[False]):7.2f} -> {st.mean(by[True]):7.2f}   ({len(by[False])} / {len(by[True])} lines)')
print('\n2. texback waits by arm, summed after the skip, per presented frame of the arm (ms a frame; waits a frame; longest ms):')
g = arm_tot[0]
for arm, base in ((0, 0), (1, 12)):
    fr = frames[bool(arm)] or 1
    parts = []
    for i, name in enumerate(('landing, submitting thread', 'landing, other threads', 'making targets, submitting thread', 'making targets, other threads')):
        ms, n, lg = g[base + 3 * i], g[base + 3 * i + 1], g[base + 3 * i + 2]
        parts.append(f'{name} {ms / fr:.3f} ({n / fr:.2f}, {lg:.1f})')
    print(f'  ranged {arm}: ' + '; '.join(parts))
print('\n   mapping lock readers that waited, by site and thread, per presented frame of the arm (ms a frame; waits a frame; longest; over 1 ms):')
for k in sorted(site_r, key=lambda k: -site_r[k][1]):
    e = site_r[k]
    fr = frames[bool(k[2])] or 1
    print(f'  {k[0]:22} {k[1]:24} ranged {k[2]}: {e[1] / fr:7.3f} ms  {e[0] / fr:6.2f} waits  longest {e[2]:6.1f}  over 1 ms {e[3]}')
print('\n3. native frames per arm by phase draws (phase first 2 s left out):')
bins = ((0, 1500), (1500, 2000), (2000, 2500), (2500, 3000), (3000, 3500), (3500, 9999))
print(f'  {"draws":>11} {"arm":>4} {"phases":>6} {"frames":>6} {"mean":>6} {"p95":>6} {"p99":>6} {">50 %":>6} {">100 %":>7}')
for lo, hi in bins:
    for on in (False, True):
        iv = []
        n = 0
        for b, e, o, d in phases:
            if o == on and lo <= d < hi:
                n += 1
                iv += [v for at, v in pres if b + 2 <= at < e]
        if len(iv) < 30:
            continue
        s = sorted(iv)
        q = lambda p: s[min(len(s) - 1, int(p * len(s)))]
        print(f'  {lo:5d}-{hi:<5d} {"ON" if on else "off":>4} {n:6d} {len(iv):6d} {st.mean(iv):6.1f} {q(0.95):6.1f} {q(0.99):6.1f} '
              f'{100 * sum(v > 50 for v in iv) / len(iv):6.1f} {100 * sum(v > 100 for v in iv) / len(iv):7.2f}')
print('\n4. writers by site after the skip (both arms): changes; waited for readers ms (longest); held ms (longest):')
for k in sorted(site_w, key=lambda k: -site_w[k][0]):
    e = site_w[k]
    print(f'  {k:22} {e[0]:8d}  waited {e[1]:9.1f} ({e[2]:.1f})  held {e[3]:9.1f} ({e[4]:.1f})')
print('\n   the 12 longest reader waits over 1 ms:')
for us, t, x in sorted(longs, reverse=True)[:12]:
    print(f'  {t:6.0f} s  {x[:400]}')
print(f'\n   remap meter lines after the skip: {len(remap)}; the first: {remap[0][:600] if remap else "none"}')
