"""(Engineer RT3) the rays log gates of one bench run, read from its stderr.log.

    python gates.py <label>

Counts: ERROR lines, "left out hook", device removed, panics; the builder line; first "pipelines pending: 0";
the last "host pipelines since the start" (made / loaded / blobs); Resolve dropped (last line); per-frame "pages that
had no copy" from the 10-s memory lines (median, max); "faults in all" (last) against the budget; fault lines with
0x1fffff0000. Reads only.
"""
import re
import statistics as st
import sys

R = 'E:/crash/victory-scarlett-5080-runs/'


def main():
    label = sys.argv[1]
    n = dict(error=0, hook=0, removed=0, panic=0, far=0, nocopy_lines=0)
    first = {}
    last = {}
    nocopy = []
    for line in open(R + 'bench-%s/stderr.log' % label, encoding='utf-8', errors='replace'):
        t = line[:27]
        if ' ERROR ' in line:
            n['error'] += 1
            if 'error' not in first:
                first['error'] = line.strip()[:300]
        if 'left out hook' in line:
            n['hook'] += 1
        if re.search(r'device.removed|DEVICE_REMOVED|DeviceRemoved', line):
            n['removed'] += 1
        if 'panicked' in line:
            n['panic'] += 1
        if 'structure builder runs' in line and 'builder' not in first:
            first['builder'] = line.strip()[:200]
        if 'pipelines pending: 0 distinct' in line and 'pending0' not in first:
            first['pending0'] = t
        if 'host pipelines since the start' in line:
            m = re.search(r'made=(\d+) loaded=(\d+) blobs=(\d+)', line)
            if m:
                last['pipes'] = (t, m.group(0))
        if 'CS_RaytracingResolve:' in line:
            m = re.search(r'CS_RaytracingResolve: dispatches run ([\d.]+) dropped ([\d.]+), indirect run ([\d.]+) dropped ([\d.]+)', line)
            if m:
                last['resolve'] = (t, m.group(0))
        if 'pages that had no copy,' in line:
            m = re.search(r'([\d.]+) pages that had no copy,', line)
            if m:
                nocopy.append(float(m.group(1)))
        if 'faults in all' in line:
            m = re.search(r'faults in all (\d+)(; in-place pages given for faults \d+)?', line)
            last['faults'] = (t, m.group(0) if m else line.strip()[-200:])
        if 'had no copy' in line and '0x1fffff0000' in line:
            n['far'] += 1
        if 'had no copy (those accesses' in line:
            n['nocopy_lines'] += 1
    print(label)
    print('ERROR %(error)d, left out hook %(hook)d, device removed %(removed)d, panicked %(panic)d' % n)
    if 'error' in first:
        print('  first ERROR:', first['error'])
    print('builder:', first.get('builder', 'NOT SEEN'))
    print('first pending 0:', first.get('pending0', 'never'))
    print('host pipelines (last):', last.get('pipes'))
    print('Resolve (last):', last.get('resolve'))
    if nocopy:
        print('pages with no copy a frame (10-s lines): n %d, median %.1f, max %.1f' % (len(nocopy), st.median(nocopy), max(nocopy)))
    print('faults (last):', last.get('faults'))
    print('fault lines %d, with 0x1fffff0000 %d' % (n['nocopy_lines'], n['far']))


if __name__ == '__main__':
    main()
