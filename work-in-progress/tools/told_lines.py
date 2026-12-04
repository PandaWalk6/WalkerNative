"""told_lines.py <label> [--skip S] [--mode M]: the 'textures told' lines of a run (engineer T), averaged over the
windows after S seconds (default 60) whose mode is M (default: any): looks, hashes, changes by writer, untold (named,
summed), what `1` passes over, tells by source; plus the readbacks' mapping-lock wait lines."""
import argparse
import collections
import re
import sys
from datetime import datetime

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip', type=float, default=60)
ap.add_argument('--mode', type=int, default=None)
a = ap.parse_args()
path = f'{RUNS}/bench-{a.label}/stderr.log'
ansi = re.compile(r'\x1b\[[0-9;]*m')
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
num = r'([\d.]+)'
L = re.compile(
    r'textures told \(VICTORY_TEX_TOLD, engineer T\), mode (\d), per frame: looks ' + num + r' \(first reads ' + num +
    r'(?: by who wrote their pages \[(.*?)\])?(?:, read once alone by who wrote their pages \[(.*?)\])?, movie planes ' + num + r', watched ' + num + r', view ' + num + r'; ' + num + r" ms on the tells' look\); "
    r'HASHED ' + num + r' \(' + num + r' MiB: the guard said written ' + num + r', its turn/young/hot ' + num +
    r', forced by a tell ' + num + r', partly mapped ' + num + r'\); CHANGED ' + num + r' \(' + num +
    r' MiB\) by who told: \[(.*?)\](?: \(told through another view of the page only ' + num + r'\))?; UNTOLD ' + num + r' \(' + num + r' MiB\) \[(.*?)\]; told but the same ' + num +
    r'; told while discovery did not look ' + num + r' \(of ' + num + r' not looked at\); `1` would pass over ' + num +
    r' hashed for nothing \(' + num + r' MiB\); `1`: passed over ' + num + r', read on a tell ' + num + r' \(' + num +
    r' MiB\), safety net ' + num + r' \(' + num + r' MiB\) FOUND (\d+), back to the guard (\d+); '
    r"uploads' same-bytes looks " + num + r' \(' + num + r' MiB; the tells could answer ' + num +
    r', of them wrong (\d+)\); tells a frame by source: \[(.*?)\]; DirectStorage requests ' + num + r' \(' + num +
    r' MiB in all\); tells through a page shown twice ' + num + r' \((?:views looked up ' + num + r', )?stamped at other views ' + num + r', queued ' +
    num + r'\); title faults noted ' + num + r"; leaves (\d+)(?:; the tells' own time ~" + num + r' thread-ms)?')
F = ['mode', 'looks', 'first', 'first_by', 'once_by', 'movie', 'watched', 'view', 'look_ms', 'hashed', 'hashed_mib', 'h_guard', 'h_blind',
     'h_forced', 'h_partial', 'changed', 'changed_mib', 'by', 'via_only', 'untold', 'untold_mib', 'named', 'told_same',
     'told_unasked', 'not_looked', 'would_pass', 'would_pass_mib', 'passed', 'read_told', 'read_told_mib', 'net',
     'net_mib', 'net_found', 'demoted', 'unch', 'unch_mib', 'unch_told', 'unch_wrong', 'tells', 'ds_req', 'ds_mib',
     'twice', 'looked_up', 'expanded', 'queued', 'faults', 'leaves', 'tell_ms']
W = re.compile(r"texture readbacks' wait for the mapping lock .*?submitting thread ([\d.]+) ms in ([\d.]+) waits \(frames with a landing (\d+), the worst \[(.*?)\] ms\), other threads ([\d.]+) ms in ([\d.]+)")
FPS = re.compile(r'(\d+\.\d) fps')
item = re.compile(r'(.+?) ([\d.]+) \(([\d.]+) MiB\)')
tell_item = re.compile(r"(.+?) ([\d.]+) \(([\d.]+) MiB where textures live; (\d+) in all\)")
named_item = re.compile(r'(0x[0-9a-f]+)\+(0x[0-9a-f]+) x(\d+)( partly mapped)? code \[(.*?)\]')

start = None
rows = []
waits = []
untold = collections.defaultdict(lambda: [0, 0, False, set()])
with open(path, encoding='utf-8', errors='replace') as f:
    for line in f:
        line = ansi.sub('', line)
        m = ts_re.match(line)
        if not m:
            continue
        t = datetime.fromisoformat(m.group(1)[:26])
        if start is None:
            start = t
        el = (t - start).total_seconds()
        if el < a.skip:
            continue
        m = L.search(line)
        if m:
            d = dict(zip(F, m.groups()))
            if a.mode is not None and int(d['mode']) != a.mode:
                continue
            d['t'] = el
            rows.append(d)
            for n in named_item.finditer(d['named']):
                u = untold[n.group(1)]
                u[0] = int(n.group(2), 16)
                u[1] += int(n.group(3))
                u[2] = u[2] or bool(n.group(4))
                u[3].update(x for x in n.group(5).split(' ') if x)
            continue
        m = W.search(line)
        if m:
            waits.append((el, float(m.group(1)), float(m.group(2)), int(m.group(3)), [float(x) for x in m.group(4).split(', ') if x], float(m.group(5)), float(m.group(6))))

if not rows:
    print('no lines'); sys.exit(1)
n = len(rows)
print(f'{a.label}: {n} windows after {a.skip:.0f} s (modes {sorted(set(r["mode"] for r in rows))}), {rows[0]["t"]:.0f}-{rows[-1]["t"]:.0f} s')
nums = [k for k in F if k not in ('by', 'named', 'tells', 'mode', 'first_by', 'once_by')]
mean = {k: sum(float(r[k] or 0) for r in rows) / n for k in nums}
for k in nums:
    print(f'  {k:16s} {mean[k]:10.3f}')
by = collections.defaultdict(lambda: [0.0, 0.0])
for r in rows:
    for it in item.finditer(r['by']):
        by[it.group(1).strip(', ')][0] += float(it.group(2)) / n
        by[it.group(1).strip(', ')][1] += float(it.group(3)) / n
print('  changed by who told (per frame, MiB):')
tot = sum(v[1] for v in by.values()) or 1
for k, v in sorted(by.items(), key=lambda x: -x[1][1]):
    print(f'    {k:28s} {v[0]:8.3f} {v[1]:8.3f} MiB ({100 * v[1] / tot:5.1f} %)')
for key, title in (('first_by', 'first reads (kept staging)'), ('once_by', 'first reads of textures read once alone')):
    fb = collections.defaultdict(lambda: [0.0, 0.0])
    for r in rows:
        for it in item.finditer(r[key] or ''):
            fb[it.group(1).strip(', ')][0] += float(it.group(2)) / n
            fb[it.group(1).strip(', ')][1] += float(it.group(3)) / n
    print(f'  {title} by who wrote their pages (per frame, MiB):')
    tot = sum(v[1] for v in fb.values()) or 1
    for k, v in sorted(fb.items(), key=lambda x: -x[1][1]):
        print(f'    {k:28s} {v[0]:8.3f} {v[1]:8.3f} MiB ({100 * v[1] / tot:5.1f} %)')
tells = collections.defaultdict(lambda: [0.0, 0.0, 0.0])
for r in rows:
    for it in tell_item.finditer(r['tells']):
        k = it.group(1).strip(', ')
        tells[k][0] += float(it.group(2)) / n
        tells[k][1] += float(it.group(3)) / n
        tells[k][2] += float(it.group(4)) / n
print('  tells per frame by source (where textures live: n, MiB; in all: n):')
for k, v in sorted(tells.items(), key=lambda x: -x[1][1]):
    print(f'    {k:28s} {v[0]:8.1f} {v[1]:8.3f} MiB {v[2]:10.0f}')
print(f'  UNTOLD windows with any: {sum(1 for r in rows if float(r["untold"]) > 0)} of {n}; FOUND by the net: {sum(int(r["net_found"]) for r in rows)}')
for at, (ln, k, part, rips) in sorted(untold.items(), key=lambda x: -x[1][1] * x[1][0])[:30]:
    print(f'    {at}+{ln:#x} x{k}{" partly mapped" if part else ""} code {sorted(rips)}')
if waits:
    w = len(waits)
    worst = sorted((x for r in waits for x in r[4]), reverse=True)[:8]
    print(f'  readbacks mapping-lock wait: submitting thread {sum(r[1] for r in waits) / w:.3f} ms/frame mean over {w} windows, '
          f'waits {sum(r[2] for r in waits) / w:.1f}/frame; worst frames {worst} ms; other threads {sum(r[5] for r in waits) / w:.3f} ms/frame')
