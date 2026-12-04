"""abmeters.py (engineer NM1): the counters of a same-run A/B per arm of one switch (VICTORY_AB phases): means over the
one-second windows inside the arm's phases (the first 2 s of each phase left out) of
  - the submitting thread's work (crit meter: jobs wall / on a processor / idle in the line),
  - its preparing split (the 'preparing per frame' line: asking, lists' steps, refreshes, card copies, waiting for flights),
  - the waits for flights by kind ('waited for flights' lines; ms a frame summed over kinds),
  - VICTORY_IP_COPY_OUT's counters, the in-place front skip, and the refresh classes' clean looks.
Reads only.   python abmeters.py <label> <switch>
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import medline as ml  # noqa: E402

label, switch = sys.argv[1], sys.argv[2]
with open(os.path.join(ml.RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace') as fh:
    lines = fh.readlines()
t0 = ml.scored_start(label, lines)
ph = ml.phases(lines, switch)


def arm_of(t):
    for (b, e, on) in ph:
        if b + 2 <= t <= e:
            return on
    return None


CRIT = re.compile(r"submitting thread jobs ([\d.]+) ms wall, ([\d.]+) on a processor .*?idle in the line ([\d.]+)")
PREP = re.compile(r"the submitting thread: ([\d.]+) ms asking the write watch \(([\d.]+) of them finding what to ask\), ([\d.]+) putting .*? ([\d.]+) in the lists' steps \(refreshes ([\d.]+) in .*? ([\d.]+) for copies in the card's memory, ([\d.]+) sending the lists.*? ([\d.]+) waiting for flights")
WAIT = re.compile(r"waited for flights, per frame: ([\d.]+) ms in ([\d.]+) waits for (.*?) \+")
OUT = re.compile(r"title copies out of the in-place arena into host copies, per frame \(VICTORY_IP_COPY_OUT is (\w+)\): by the card out of the arena ([\d.]+) \(([\d.]+) KB\), through upload memory read on the CPU at submission ([\d.]+) \(([\d.]+) KB\); by destination: \[(.*)\]")
SKIP = re.compile(r"VICTORY_IP_SKIP_FRONT=1, integration\): steps of title memory in place left out ([\d.]+) a frame")
INPLACE = re.compile(r"in front of the steps, per frame: .*?\[in place\] parts [\d.]+ \(took nothing [\d.]+\), [\d.]+ thread-ms \([\d.]+ on the submitting thread\), .*?clean looks ([\d.]+) in ([\d.]+) ms")

acc = {True: {}, False: {}}
dest = {True: {}, False: {}}
seconds = {True: set(), False: set()}


def add(arm, key, v):
    d = acc[arm].setdefault(key, [0.0, 0])
    d[0] += v
    d[1] += 1


for l in lines:
    t = ml.stamp(l)
    if t is None or t < t0:
        continue
    arm = arm_of(t)
    if arm is None:
        continue
    sec = int(t)
    m = CRIT.search(l)
    if m:
        for k, v in zip(['submit jobs wall', 'submit on a processor', 'submit idle in the line'], m.groups()):
            add(arm, k, float(v))
    m = PREP.search(l)
    if m:
        seconds[arm].add(sec)
        for k, v in zip(['prep: asking (incl. gathering)', 'prep: gathering', 'prep: flights bytes', "prep: lists' steps (front+steps+last)",
                         'prep: refresh flushes', 'prep: card copies', 'prep: sending', 'prep: waiting for flights'], m.groups()):
            add(arm, k, float(v))
    m = WAIT.search(l)
    if m:
        k = 'waits: ' + m.group(3)
        add(arm, k, float(m.group(1)))
    m = OUT.search(l)
    if m:
        add(arm, 'copy out: by the card', float(m.group(2)))
        add(arm, 'copy out: through upload', float(m.group(4)))
        for part in m.group(6).split('; '):
            if part:
                dest[arm][part.split(' ')[0] + ' ' + part.split(' ')[1]] = dest[arm].get(part.split(' ')[0] + ' ' + part.split(' ')[1], 0) + 1
    m = SKIP.search(l)
    if m:
        add(arm, 'front skip: in-place steps left out', float(m.group(1)))
    m = INPLACE.search(l)
    if m:
        add(arm, 'refclass: in-place clean looks', float(m.group(1)))
        add(arm, 'refclass: in-place clean-look ms', float(m.group(2)))

print(f'{label}: arm of {switch} (means a window; "waits:" summed over windows / windows of the preparing line)')
keys = sorted(set(acc[True]) | set(acc[False]))
for k in keys:
    row = []
    for arm in (False, True):
        s, n = acc[arm].get(k, [0.0, 0])
        if k.startswith('waits:'):
            n = max(len(seconds[arm]), 1)
        row.append(s / n if n else float('nan'))
    print(f'{k[:70]:72} off {row[0]:8.3f}   ON {row[1]:8.3f}')
print('destinations seen (windows):', {('ON' if a else 'off'): d for a, d in dest.items()})
