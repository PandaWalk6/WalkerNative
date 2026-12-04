"""(Engineer RT1) The log gates of ray-tracing runs (readiness study 6.3; ray-tracing-work.md), read from stderr.log.

    python -I rtgate.py <label> [<label> ...]

Per run: the in-place arena's address and the rays line about the directory; the builder running / resting; host
pipelines made and loaded (the last "all made" and "since the start" lines) and the first time pending reached 0;
Resolve dispatches dropped; title memory by address (pages with no copy per frame, results brought back, faults in
all: first, median, max over the 10-s lines); fault lines naming 0x1fffff0000; left out hook, ERROR lines other than
the in-place per-frame line, device-removed lines, panics. Reads only.
"""
import re
import statistics as st
import sys

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ansi = re.compile(r'\x1b\[[0-9;]*m')
ts = re.compile(r'^\d{4}-\d\d-\d\dT(\d\d:\d\d:\d\d)')
mem = re.compile(r'title memory by address: (\d+) pages \((\d+) MB\) in (\d+) arenas.*?per frame (\d+) dispatches that read, '
                 r'(\d+) that build, ([\d.]+) pages that had no copy, ([\d.]+) pages turned down, ([\d.]+) results brought back'
                 r'.*?faults in all (\d+)')
madeall = re.compile(r'host pipelines all made made=(\d+) loaded=(\d+)')
since = re.compile(r'host pipelines since the start[^\n]*')
pend = re.compile(r'pipelines pending: (\d+)')
resolve = re.compile(r'CS_RaytracingResolve: dispatches run ([\d.]+) dropped ([\d.]+), indirect run ([\d.]+) dropped ([\d.]+)')


def summary(xs):
    return '-' if not xs else f'first {xs[0]:g} median {st.median(xs):g} max {max(xs):g} last {xs[-1]:g} (n={len(xs)})'


for label in sys.argv[1:]:
    path = f'{RUNS}/bench-{label}/stderr.log'
    out = {'arena': None, 'rays_dir': None, 'builder_runs': 0, 'rests': 0, 'madeall': None, 'since': None,
           'pending0': None, 'hook': 0, 'errors': 0, 'removed': 0, 'panics': 0, 'f1f': 0, 'resolve': []}
    nocopy, back, faults, held, build = [], [], [], [], []
    errs = {}
    first_t = None
    try:
        f = open(path, encoding='utf-8', errors='replace')
    except FileNotFoundError:
        print(label, 'no stderr.log')
        continue
    for raw in f:
        line = ansi.sub('', raw)
        m = ts.match(line)
        t = m.group(1) if m else None
        if t and first_t is None:
            first_t = t
        if 'wc in place: ON' in line:
            c = re.search(r'cpu=(0x[0-9a-f]+)', line)
            out['arena'] = c.group(1) if c else '?'
        elif 'wc in place: VICTORY_WC_INPLACE=1 not taken' in line:
            out['arena'] = 'NOT TAKEN: ' + line.split('not taken:')[1].strip()[:200]
        if 'wc in place with ray tracing on' in line:
            out['rays_dir'] = ('INSIDE' if 'inside the directory' in line and 'outside' not in line else 'OUTSIDE')
        if 'structure builder runs' in line:
            out['builder_runs'] += 1
        if 'rests' in line and 'builder' in line:
            out['rests'] += 1
        mm = madeall.search(line)
        if mm:
            out['madeall'] = (t, int(mm.group(1)), int(mm.group(2)))
        ms = since.search(line)
        if ms:
            out['since'] = (t, ms.group(0)[:220])
        mp = pend.search(line)
        if mp and int(mp.group(1)) == 0 and out['pending0'] is None:
            out['pending0'] = t
        mr = resolve.search(line)
        if mr:
            out['resolve'].append(float(mr.group(4)))
        me = mem.search(line)
        if me:
            held.append(int(me.group(1)))
            build.append(int(me.group(5)))
            nocopy.append(float(me.group(6)))
            back.append(float(me.group(8)))
            faults.append(int(me.group(9)))
        if '0x1fffff0000' in line:
            out['f1f'] += 1
        if 'left out hook' in line:
            out['hook'] += 1
        if ' ERROR ' in line and 'wc in place (VICTORY_WC_INPLACE=1, round 28B), per frame' not in line:
            out['errors'] += 1
            key = line[28:140]
            errs[key] = errs.get(key, 0) + 1
        low = line.lower()
        if 'device_removed' in low or 'device removed' in low or 'device was removed' in low or 'dxgi_error' in low:
            out['removed'] += 1
        if 'panicked' in low:
            out['panics'] += 1
    print(f'=== {label} (log from {first_t})')
    print(f"  in-place arena: {out['arena']}; rays line: {out['rays_dir']}")
    print(f"  builder runs lines {out['builder_runs']}, rest lines {out['rests']}")
    print(f"  last 'all made': {out['madeall']}; first pending 0 at {out['pending0']}")
    print(f"  since the start: {out['since']}")
    print(f"  Resolve indirect dropped per line: {summary(out['resolve'])}")
    print(f'  by address: pages held {summary(held)}')
    print(f'  by address: build dispatches/frame {summary(build)}')
    print(f'  by address: pages with no copy/frame {summary(nocopy)}')
    print(f'  by address: results brought back/frame {summary(back)}')
    print(f'  by address: faults in all {summary(faults)}')
    print(f"  0x1fffff0000 lines {out['f1f']}; left out hook {out['hook']}; other ERROR {out['errors']}; "
          f"device removed {out['removed']}; panics {out['panics']}")
    for k, v in sorted(errs.items(), key=lambda kv: -kv[1])[:8]:
        print(f'    ERROR x{v}: {k}')
