"""Binding rewrite step 2c: per run, medians of the 1 s lines (after `skip` s, windows with >= `min_calls` list calls):
THIN thread-ms and calls, submit steps / copies and fills, bind native tables and slots, bind placed root SRVs and
slots left out, raw twins made; and the last bind placed line's totals (translations, places kept off, by lowering line).
usage: bindplaced.py [--skip S] [--min-calls N] <run dir>..."""
import json, re, sys, statistics
from datetime import datetime

ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
args = sys.argv[1:]
skip, min_calls = 60.0, 2000
while args and args[0].startswith('--'):
    if args[0] == '--skip':
        skip = float(args[1])
    elif args[0] == '--min-calls':
        min_calls = int(args[1])
    args = args[2:]

def num(pat, line):
    m = re.search(pat, line)
    return float(m.group(1)) if m else None

NATIVE = {'new tables': r'\(ON\): new ([\d.]+)', 'found same': r'found again at the same title table ([\d.]+)',
          'found other': r'at another ([\d.]+); made', 'old new': r'\(OFF\): new ([\d.]+)',
          'slots made': r'slots made in new tables ([\d.]+)', 'cbvs left out': r'constant buffers left out ([\d.]+)',
          'root cbvs set': r'ROOT CBVS set ([\d.]+)'}
PLACED = {'srv stages': r'stages with table root SRVs ([\d.]+);', 'root srvs set': r'ROOT SRVS set ([\d.]+)',
          'srv same': r'ROOT SRVS set [\d.]+, same as before ([\d.]+)', 'on copy': r"on the view's host copy ([\d.]+)",
          'on fill': r'on a fill ([\d.]+)', 'zeros': r'zeros ([\d.]+) \(', 'srv slots left out': r'slots left out of new tables ([\d.]+)',
          'direct not mirrored': r'direct entries not mirrored ([\d.]+)'}

for d in args:
    try:
        r = json.load(open(d + '/result.json', encoding='utf-8-sig'))
    except OSError:
        r = {}
    rows, t0, last_placed = {}, None, None
    cur = {}
    for line in open(d + '/stderr.log', encoding='utf-8', errors='replace'):
        m = ts_re.match(line)
        if not m:
            continue
        t = datetime.fromisoformat(m.group(1)).timestamp()
        if 'list calls translated by threads of ours per frame' in line:
            mm = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', line)
            if mm:
                t0 = t if t0 is None else t0
                cur = {'calls': float(mm.group(1)), 'THIN ms': float(mm.group(2))}
                rows[round(t - t0)] = cur
        elif t0 is None:
            continue
        elif 'preparing per frame, the submitting thread' in line:
            mm = re.search(r'([\d.]+) in the lists. steps .*?copies and fills ([\d.]+)', line)
            if mm:
                cur['submit in lists'] = float(mm.group(1))
                cur['copies+fills'] = float(mm.group(2))
        elif 'bind native (' in line:
            for k, p in NATIVE.items():
                v = num(p, line)
                if v is not None:
                    cur[k] = v
        elif 'bind placed (' in line:
            last_placed = line
            for k, p in PLACED.items():
                v = num(p, line)
                if v is not None:
                    cur[k] = v
        elif 'raw twins of buffer views made per frame' in line:
            v = num(r'\): ([\d.]+)', line)
            if v is not None:
                cur['twins made'] = v
    keys = ['fps', 'frame_ms', 'samples', 'complete']
    print(d.rstrip('/\\').split('/')[-1].split('\\')[-1], {k: r.get(k) for k in keys})
    sel = [v for (s, v) in rows.items() if s >= skip and v.get('calls', 0) >= min_calls]
    print(f'  windows {len(sel)} (>= {skip:.0f} s, >= {min_calls} calls)')
    names = ['calls', 'THIN ms', 'submit in lists', 'copies+fills', 'twins made'] + list(NATIVE) + list(PLACED)
    out = []
    for k in names:
        vs = [v[k] for v in sel if k in v]
        if vs:
            out.append(f'{k} {statistics.median(vs):.1f}')
    print('  median: ' + '; '.join(out))
    if last_placed:
        i = last_placed.find('shaders with table root SRVs')
        print('  last bind placed: ' + last_placed[i:].strip())
