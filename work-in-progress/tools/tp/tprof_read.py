"""tprof_read.py <label> [--from S] [--to S] [--skip-window A-B ...]   (engineer TP1, 2026-12-03)

Averages the VICTORY_TPROF lines of bench-<label>\\stderr.log (seconds since the first TPROF line; windows left out,
e.g. the sampler's) and prints:
  1. translation by kind of call: calls a frame, us a call, thread-ms a frame, share; kernel us a call (sampled every
     8th call of the kinds that record host commands, the empty-pair bias taken off) and kernel thread-ms a frame;
  2. the parts inside calls (bind, indirect, tables, prepare, D3D12 calls);
  3. the census of repeats against the frame before (the last line: it is cumulative);
  4. the THIN meter's own lines in the same window (calls, ms, lists, pieces) for the total to check against.
Each line is about one second; the mean is over lines.
"""
import re, sys, argparse, collections, datetime
ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--from', dest='t0', type=float, default=60.0)
ap.add_argument('--to', dest='t1', type=float, default=1e9)
ap.add_argument('--skip-window', action='append', default=[])
args = ap.parse_args()
skips = [tuple(float(x) for x in s.split('-')) for s in args.skip_window]
path = f'E:/crash/victory-scarlett-5080-runs/bench-{args.label}/stderr.log'
TS = re.compile(r'^(\S+?)Z\s+\w+\s+\S+: (.*)$')
ITEM = re.compile(r'^(.*?) ([\d.]+)/f ([-\d.eNaninf]+) us ([\d.]+) ms(?: \[kernel ([\d.]+) user ([\d.]+) us/call of (\d+)\])?$')
PITEM = re.compile(r'^(.*?) ([\d.]+)/f(?: ([-\d.eNaninf]+) us ([\d.]+) ms)?(?: \[kernel ([\d.]+) ms\])?$')
start = None
calls = collections.defaultdict(list)
heads = []
parts = collections.defaultdict(list)
thin = []
repeats = None
nlines = 0
def inwin(t):
    return args.t0 <= t <= args.t1 and not any(a <= t <= b for a, b in skips)
for l in open(path, errors='replace'):
    if 'TPROF' not in l and 'list calls translated by threads of ours' not in l:
        continue
    l = re.sub(r'\x1b\[[0-9;]*m', '', l.rstrip('\n'))
    m = TS.match(l)
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)).timestamp()
    text = m.group(2)
    if start is None and text.startswith('TPROF'):
        start = t
    if start is None:
        continue
    s = t - start
    if text.startswith('TPROF repeats'):
        repeats = text
        continue
    if not inwin(s):
        continue
    if text.startswith('TPROF calls by kind'):
        hm = re.match(r'TPROF calls by kind per frame \(counter ([\d.]+) MHz\): all ([\d.]+) ms in ([\d.]+) calls, pieces ([\d.]+); meter\'s own ([\d.]+) ms; empty kernel pairs (\d+) \(([\d.]+) kernel ([\d.]+) user us each\); (.*)$', text)
        if not hm:
            continue
        nlines += 1
        heads.append([float(hm.group(i)) for i in range(1, 9)])
        seen = set()
        for it in hm.group(9).split('; '):
            im = ITEM.match(it)
            if not im:
                continue
            nm = im.group(1)
            seen.add(nm)
            calls[nm].append((float(im.group(2)), float(im.group(4)), float(im.group(5) or 0), float(im.group(6) or 0), int(im.group(7) or 0)))
    elif text.startswith('TPROF parts'):
        for it in text[len('TPROF parts per frame: '):].split('; '):
            im = PITEM.match(it)
            if im:
                parts[im.group(1)].append((float(im.group(2)), float(im.group(4) or 0), float(im.group(5) or 0)))
    elif 'list calls translated by threads of ours' in text:
        nums = [float(x) for x in re.findall(r'[\d.]+', text.split('(VICTORY_THIN):')[1])]
        thin.append(nums[:5])
if not nlines:
    sys.exit('no TPROF lines in the window')
H = [sum(h[i] for h in heads) / len(heads) for i in range(8)]
emp_k = sum(h[6] * h[5] for h in heads) / max(1, sum(h[5] for h in heads))
print(f'{args.label}: {nlines} TPROF lines (seconds {args.t0:.0f}-{min(args.t1, 9e8):.0f} after the first, left out {skips}); counter {H[0]:.0f} MHz')
print(f'all calls {H[2]:.0f} a frame, {H[1]:.1f} thread-ms a frame (rows below), pieces {H[3]:.0f}; the meter\'s own work {H[4]:.2f} ms a frame (outside the rows); '
      f'empty kernel pairs: {emp_k:.3f} us kernel each (taken off the samples)')
if thin:
    T = [sum(x[i] for x in thin) / len(thin) for i in range(5)]
    print(f'THIN meter in the window: {T[0]:.0f} calls in {T[1]:.1f} ms (all threads), {T[2]:.1f} lists, {T[3]:.1f} pieces')
n = nlines
rows = []
for nm, v in calls.items():
    cpf = sum(x[0] for x in v) / n
    mpf = sum(x[1] for x in v) / n
    ks = sum(x[4] for x in v)
    kus = (sum(x[2] * x[4] for x in v) / ks - emp_k) if ks else None
    uus = (sum(x[3] * x[4] for x in v) / ks) if ks else None
    rows.append((mpf, nm, cpf, kus, uus, ks))
rows.sort(reverse=True)
tot = sum(r[0] for r in rows)
print(f'\n1. BY KIND OF CALL (thread-ms a frame summed over the rows: {tot:.1f})')
print(f'   {"kind":40} {"calls/f":>8} {"us/call":>8} {"ms/f":>7} {"share":>6} {"kern us/call":>12} {"kern ms/f":>9} {"sampled":>8}')
for mpf, nm, cpf, kus, uus, ks in rows:
    kms = kus * cpf / 1000 if kus is not None else None
    print(f'   {nm:40} {cpf:8.0f} {1000 * mpf / max(cpf, 1e-9):8.2f} {mpf:7.2f} {100 * mpf / tot:5.1f}% '
          + (f'{kus:12.2f} {kms:9.2f} {ks:8d}' if kus is not None else ''))
print('\n2. PARTS INSIDE CALLS (counted / a frame, us each, thread-ms a frame)')
for nm, v in sorted(parts.items(), key=lambda kv: -sum(x[1] for x in kv[1])):
    c = sum(x[0] for x in v) / n
    m = sum(x[1] for x in v) / n
    # (Counts under one a frame print as 0 in the log; per event then the mean of the lines' own us is not known.)
    each = f'{1000 * m / c:8.2f} us' if c >= 0.5 else '   (rare)  '
    kk = sum(x[2] for x in v) / n
    print(f'   {nm:78} {c:8.2f} ' + (f'{each} {m:7.2f} ms' if m else '') + (f'  kernel {kk:.2f} ms' if kk else ''))
print('\n3. REPEATS (cumulative, last line):')
print('   ' + (repeats or 'none'))
