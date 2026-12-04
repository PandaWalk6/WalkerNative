"""waitlog.py <label> [--made-max 5] (engineer W): reads a VICTORY_WAIT_LOG run's stderr.log (WAITLOG lines) on its warm
part (after the last frame-rate line with more than --made-max pipelines being made). Prints:
 1. per frame class (<= 60 ms, 60-100, > 100): frames, mean length, mean held ms a frame by cause (all holds, any length);
 2. per frame class: the held waits over the log limit released in those frames, by what released them, count and ms,
    and their split (title / translate / behind / card) from the writer's times;
 3. shapes, totals, forced follow-ups, and the 15 longest holds."""
import argparse
import collections
import datetime as dt
import re

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--made-max', type=int, default=5)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
rx_t = re.compile(r'^(\S+)Z ')
rx_made = re.compile(r'INFO victory_gpu::host: [\d.]+ fps, .*?\((\d+) being made\)')
rx_frame = re.compile(r'WAITLOG frame (\d+) ([\d.]+) ms held: (.*) \(ms\); waits held (\d+), longest ([\d.]+) ms')
rx_held = re.compile(r'WAITLOG held ([\d.]+) ms #(\d+) by (\w+) frame (\d+)->(\d+) .*?; writer: (.*)$')
rx_rel = re.compile(r'reached the line ([-+?\d.]+) ms, translated ([-+?\d.]+) ms, (?:at its queue.s head ([-+?\d.]+) ms, )?went ([-+?\d.]+) ms')


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


lines = []
warm = 0.0
start = None
for raw in open(f'E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log', encoding='utf-8', errors='replace'):
    line = ansi.sub('', raw.rstrip('\n'))
    m = rx_t.match(line)
    if not m:
        continue
    try:
        t = ts(m.group(1))
    except ValueError:
        continue
    if start is None:
        start = t
    mm = rx_made.search(line)
    if mm and int(mm.group(1)) > a.made_max:
        warm = t
    if 'WAITLOG' in line:
        lines.append((t, line[line.index('WAITLOG'):]))
print(f'{a.label}: {len(lines)} WAITLOG lines; warm from epoch {warm:.1f} = {warm - (start or warm):.0f} s after the first log line '
      f'(last frame-rate line with more than {a.made_max} pipelines being made)')

frames = {}
for t, l in lines:
    m = rx_frame.match(l)
    if m and t > warm + 3:
        causes = {k: float(v) for k, v in re.findall(r'(\w+) ([\d.]+)', m.group(3))}
        frames[int(m.group(1))] = (float(m.group(2)), causes, int(m.group(4)), float(m.group(5)))


def cls(ms):
    return '<=60' if ms <= 60 else ('60-100' if ms <= 100 else '>100')


CAUSES = ['forced', 'title', 'translate', 'behind', 'turn', 'card', 'cpu']
by = collections.defaultdict(list)
for n, f in frames.items():
    by[cls(f[0])].append(f)
print('\n1. held ms a frame by cause (all holds), warm frames')
print(f'{"class":>7} {"frames":>7} {"mean ms":>8} ' + ' '.join(f'{c:>9}' for c in CAUSES) + f' {"total":>7} {"held/fr":>7}')
for c in ['<=60', '60-100', '>100']:
    fs = by[c]
    if not fs:
        continue
    k = len(fs)
    sums = [sum(f[1].get(x, 0) for f in fs) / k for x in CAUSES]
    print(f'{c:>7} {k:>7} {sum(f[0] for f in fs) / k:>8.1f} ' + ' '.join(f'{s:>9.1f}' for s in sums) + f' {sum(sums):>7.1f} {sum(f[2] for f in fs) / k:>7.1f}')

print('\n2. held waits over the log limit, by the class of the frame they were released in')
held = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, 0.0, [0.0, 0.0, 0.0, 0.0, 0.0]]))
begin = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, 0.0]))
longest = []
for t, l in lines:
    m = rx_held.match(l)
    if not m or t <= warm + 3:
        continue
    ms, rel_frame, how, writer = float(m.group(1)), int(m.group(5)) + 1, m.group(3), m.group(6)
    f = frames.get(rel_frame)
    c = cls(f[0]) if f else 'nofr'
    e = held[c][how]
    e[0] += 1
    e[1] += ms
    r = rx_rel.search(writer)
    if how == 'forced':
        state = 'forced'
    elif not r:
        state = 'no writer of ours'
    else:
        e0, d0, h0, g0 = [float(x) if x not in ('?', None) else None for x in r.groups()]
        h0 = g0 if h0 is None else h0
        state = ('not yet given to the line' if (e0 or 0) > 0 else 'in translation' if (d0 or 0) > 0
                 else 'behind an earlier part of its own queue' if h0 > 0 else 'at its queue head, line busy' if g0 > 0 else 'on the card')
    begin[c][state][0] += 1
    begin[c][state][1] += ms
    if r:
        g = r.groups()
        # Head time unknown ('?': the writer went joined behind its queue's head, never a head itself): counted as
        # behind, as the frame lines count it.
        g = (g[0], g[1], g[2] if g[2] not in (None, '?') else g[3], g[3])
        e_, d_, h_, g_ = [min(ms, max(0.0, float(x))) if x != '?' else 0.0 for x in g]
        d_ = max(d_, e_)
        g_ = max(g_, d_)
        h_ = min(max(h_, d_), g_)
        for i, s in enumerate([e_, d_ - e_, h_ - d_, g_ - h_, ms - g_]):
            e[2][i] += s
    longest.append((ms, rel_frame, f[0] if f else -1, l[:420]))
for c in ['<=60', '60-100', '>100', 'nofr']:
    if c not in held:
        continue
    k = len(by[c]) or 1
    print(f'  frames {c} ({len(by[c])} frames):')
    for how, (n, ms, seg) in sorted(held[c].items(), key=lambda x: -x[1][1]):
        split = ' '.join(f'{s}={v:.0f}' for s, v in zip(['title', 'translate', 'behind', 'turn', 'send'], seg)) if any(seg) else ''
        print(f'    {how:>8}: {n:>5} waits, {ms:>9.1f} ms ({ms / k:.2f} ms a frame)  {split}')

print('\n3. shapes / totals / forced follow-ups')
shapes = [l for t, l in lines if l.startswith('WAITLOG shape')]
for l in shapes[:6]:
    print('  ' + l[:300])
if shapes:
    print('  last: ' + [l for l in shapes if l.startswith('WAITLOG shapes:')][-1][:600] if any(l.startswith('WAITLOG shapes:') for l in shapes) else '')
tot = collections.Counter()
secs = 0.0
for t, l in lines:
    m = re.match(r'WAITLOG second: recorded (\d+), met at once (\d+), held (\d+), forced (\d+), over limit (\d+), held ([\d.]+) ms \(([\d.]+) s\)', l)
    if m and t > warm + 3:
        for i, k in enumerate(['recorded', 'at_once', 'held', 'forced', 'over']):
            tot[k] += int(m.group(i + 1))
        tot['held_ms'] += float(m.group(6))
        secs += float(m.group(7))
if secs:
    print(f'  warm {secs:.0f} s, per second: ' + ', '.join(f'{k} {v / secs:.1f}' for k, v in tot.items()))
fol = [l for t, l in lines if l.startswith('WAITLOG forced #') and t > warm + 3]
print(f'  forced follow-ups (a part of ours wrote there after the force): {len(fol)}')
for l in fol[:5]:
    print('    ' + l[:300])
print('\n15 longest holds (ms, frame, frame ms):')
for ms, fr, fl, l in sorted(longest, reverse=True)[:15]:
    print(f'  {ms:.1f} {fr} {fl:.1f} | {l}')
