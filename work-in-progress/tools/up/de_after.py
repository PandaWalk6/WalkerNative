# de_after.py <label> [--from S] (engineer U2): sums the `ledger DE_AFTER` verify lines of bench-<label>\stderr.log
# (VICTORY_DE_AFTER=verify, upload hooks). Reads only. --from: skip lines before S seconds of the log's 5-s lines.
import re, sys, argparse, collections
ap = argparse.ArgumentParser(); ap.add_argument('label'); ap.add_argument('--from', dest='frm', type=int, default=0)
a = ap.parse_args()
path = f'E:/crash/victory-scarlett-5080-runs/bench-{a.label}/stderr.log'
ansi = re.compile(r'\x1b\[[0-9;]*m')
B = ['0', '1', '2', '3', '4-6', '7-16', '17+']
def hist(s):
    return [float(x) for x in re.findall(r'(?:^|, )(?:0|1|2|3|4-6|7-16|17\+) ([\d.]+)', s)]
tot = collections.Counter(); age = [0.0] * 7; late = [0.0] * 7; back = [0.0] * 7; n = 0; frames = 0
sites = collections.Counter(); after_sites = collections.Counter()
for line in open(path, encoding='utf-8', errors='replace'):
    if 'ledger DE_AFTER (mode 2' not in line:
        continue
    line = ansi.sub('', line)
    n += 1
    if n * 5 <= a.frm:
        continue
    m = re.search(r'last 5 s, (\d+) frames: MISSES (\d+) B in (\d+) runs \(allocation age at the take, drains: ([^)]*)\); of them in the used span '
                  r'of their entry.s current copy \(its frame still being filled\) (\d+) B in (\d+) runs, the rest \(AFTER ITS FRAME: copy flipped away '
                  r'or outside the used span\) (\d+) B in (\d+) runs; missed pieces later written back after \(drains from the miss\): ([^;]*); never '
                  r'written back (\d+); the takes. changed runs that met the set (\d+) \((\d+) B compared byte by byte\); runs not checkable \(taken '
                  r'without a compare\) (\d+) B; E ring allocations into the set ([\d.]+) a frame \(([\d.]+) KiB\); written back \(KiB a frame\) after '
                  r'drains ([^;]*); superseded unwritten ([\d.]+) KiB a frame, aged out \(\d+ drains\) ([\d.]+); set now (\d+) pieces \(([\d.]+) KiB\); '
                  r'tells after the bytes left out inside the thread.s last block, pushed for this check ([\d.]+) a frame \(([\d.]+) KiB, (\d+) lost', line)
    if not m:
        continue
    g = m.groups(); f = int(g[0]); frames += f
    for k, i in [('miss B', 1), ('miss runs', 2), ('cur B', 4), ('cur runs', 5), ('after B', 6), ('after runs', 7), ('missed never', 9),
                 ('met runs', 10), ('met B', 11), ('unchecked B', 12), ('lost', 22)]:
        tot[k] += int(g[i])
    for k, i in [('into a frame', 13), ('into KiB', 14), ('superseded KiB', 16), ('aged KiB', 17), ('only a frame', 20), ('only KiB', 21)]:
        tot[k] += float(g[i]) * f
    for h, s in [(age, g[3]), (late, g[8]), (back, g[15])]:
        for i, x in enumerate(hist(s)[:7]):
            h[i] += x * (f if h is back else 1)
    for s in re.findall(r'\[AFTER ITS FRAME\] [^;]*?allocated by (title 0x[0-9a-f]+|[^ ]+ [^ ]+)', line):
        after_sites[s] += 1
    for s in re.findall(r'\[frame still filled\] [^;]*?allocated by (title 0x[0-9a-f]+)', line):
        sites[s] += 1
F = max(frames, 1)
print(f'{a.label}: {n} DE_AFTER lines, {frames} frames summed (from {a.frm} s)')
print(f"MISSES {tot['miss B']/F/1024:.1f} KiB a frame in {tot['miss runs']/F:.0f} runs; in the current copy's used span {tot['cur B']/F/1024:.1f} KiB "
      f"({tot['cur runs']/F:.0f} runs); AFTER ITS FRAME {tot['after B']/F:.0f} B a frame ({tot['after runs']/F:.1f} runs), total {tot['after B']} B in {tot['after runs']} runs")
print('  allocation age at the take (runs, drains ' + ', '.join(B) + '): ' + ', '.join(f'{x:.0f}' for x in age))
print('  missed pieces written back after (drains from the miss): ' + ', '.join(f'{b} {x:.0f}' for b, x in zip(B, late)) + f"; never: {tot['missed never']}")
print(f"  changed runs that met the set {tot['met runs']/F:.0f} a frame ({tot['met B']/F/1024:.0f} KiB compared); not checkable {tot['unchecked B']} B")
print(f"E ring allocations into the set {tot['into a frame']/F:.0f} a frame ({tot['into KiB']/F:.0f} KiB); written back (KiB a frame) after drains " +
      ', '.join(f'{b} {x/F:.1f}' for b, x in zip(B, back)) + f"; superseded unwritten {tot['superseded KiB']/F:.1f} KiB a frame, aged out {tot['aged KiB']/F:.1f}")
print(f"tells left out inside the last block, pushed for the check: {tot['only a frame']/F:.0f} a frame ({tot['only KiB']/F:.0f} KiB), lost {tot['lost']}")
mn = kp = kpk = 0.0; k = 0
for line in open(path, encoding='utf-8', errors='replace'):
    m = re.search(r'last 5 s, (\d+) frames: MISSES.*MISSED THEN NEVER WRITTEN BACK (\d+) B; kept sites .*?\) ([\d.]+) a frame \(([\d.]+) KiB\)', line)
    if not m:
        continue
    k += 1
    if k * 5 <= a.frm:
        continue
    mn += int(m.group(2)); kp += float(m.group(3)) * int(m.group(1)); kpk += float(m.group(4)) * int(m.group(1))
if k:
    print(f'(uploads-3) MISSED THEN NEVER WRITTEN BACK, all sites outside the kept list: {mn:.0f} B over the run; kept sites: {kp/F:.0f} allocations a frame ({kpk/F:.0f} KiB)')
bysite = collections.defaultdict(lambda: [0] * 7); sf = 0
SITE = re.compile(r'site (title 0x[0-9a-f]+|\S+) alloc (\d+) never (\d+) miss (\d+) missafter (\d+) missnever (\d+) missback (\d+) missback7 (\d+)')
k = 0
for line in open(path, encoding='utf-8', errors='replace'):
    if 'ledger DE_AFTER verify by allocation site' not in line:
        continue
    k += 1
    if k * 5 <= a.frm:
        continue
    sf += int(re.search(r'last 5 s, (\d+) frames', line).group(1))
    for m in SITE.finditer(ansi.sub('', line)):
        for i in range(7):
            bysite[m.group(1)][i] += int(m.group(2 + i))
if bysite:
    S = max(sf, 1)
    print(f'by allocation site ({len(bysite)} sites seen in the top 16 of a line; KiB a frame over {sf} frames): '
          'alloc, never written back, missed, missed after its frame, missed then never, missed then written back (7+ drains late)')
    for s, v in sorted(bysite.items(), key=lambda kv: -(kv[1][1] + kv[1][2]))[:20]:
        print(f'  {s}: alloc {v[0]/S/1024:.1f}, never {v[1]/S/1024:.1f}, miss {v[2]/S/1024:.1f}, after-frame {v[3]/S:.0f} B, '
              f'miss-then-never {v[4]/S/1024:.1f}, miss-then-back {v[5]/S/1024:.1f} ({v[6]/S/1024:.1f})')
    t = [sum(v[i] for v in bysite.values()) / S / 1024 for i in range(7)]
    print(f'  all listed: alloc {t[0]:.0f}, never {t[1]:.1f}, miss {t[2]:.1f}, miss-then-never {t[4]:.1f}, miss-then-back {t[5]:.1f} ({t[6]:.1f})')
print('sample sites, AFTER ITS FRAME: ' + ', '.join(f'{s} x{c}' for s, c in after_sites.most_common(10)))
print('sample sites, frame still filled: ' + ', '.join(f'{s} x{c}' for s, c in sites.most_common(10)))
