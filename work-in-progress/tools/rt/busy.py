"""(Engineer RT3) card busy and the slow-frame share by 100-s stretch for one run, in cost.py's window.

    python busy.py <label> <from UTC HH:MM:SS> <to UTC HH:MM:SS>

Card busy: mean of "the card about N% busy" over the 1-s lines in the window. Reads only.
"""
import re
import sys

R = 'E:/crash/victory-scarlett-5080-runs/'
label, lo, hi = sys.argv[1:4]
busy, idle = [], []
for line in open(R + 'bench-%s/stderr.log' % label, encoding='utf-8', errors='replace'):
    if 'the card about' not in line:
        continue
    t = line[11:19]
    if not (lo <= t <= hi):
        continue
    m = re.search(r'nothing of ours queued ([\d.]+) ms \(the card about (\d+)% busy', line)
    if m:
        idle.append(float(m.group(1)))
        busy.append(float(m.group(2)))
if busy:
    print('%s: card busy %.1f %% (idle %.1f ms a frame), %d lines' % (label, sum(busy) / len(busy), sum(idle) / len(idle), len(busy)))
else:
    print('%s: no card lines in %s-%s' % (label, lo, hi))
