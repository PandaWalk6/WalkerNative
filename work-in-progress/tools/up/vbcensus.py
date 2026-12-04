# vbcensus.py <label> [--skip N] (engineer U4): the VICTORY_VB_CENSUS lines of a run, averaged over the lines after
# the first N (default 24 = 2 min of 5-s lines): per kind and class, binds, MiB and refresh-call ms a frame; plus the
# samples' address ranges outside the arena and the section. Reads only.
import re, sys, collections
label = sys.argv[1]
skip = int(sys.argv[sys.argv.index('--skip') + 1]) if '--skip' in sys.argv else 24
path = f'E:/crash/victory-scarlett-5080-runs/bench-{label}/stderr.log'
lines = [l for l in open(path, encoding='utf-8', errors='replace') if 'vertex and index binds census (VICTORY_VB_CENSUS=1, engineer U4), per frame' in l]
use = lines[skip:]
tot = collections.defaultdict(lambda: [0.0, 0.0, 0.0])
kinds = collections.defaultdict(lambda: [0.0, 0.0, 0.0])
samples = collections.Counter()
for l in use:
    for kind, body in re.findall(r'(vertex buffers|index buffers) [\d.]+ a frame \([\d.]+ MiB, refresh calls [\d.]+ ms\): \[([^\]]*)\]', l):
        for cls, n, mib, ms in re.findall(r'([^;\[]+?) ([\d.]+) \(([\d.]+) MiB, ([\d.]+) ms\)', body):
            t = tot[(kind, cls.strip())]
            t[0] += float(n); t[1] += float(mib); t[2] += float(ms)
            k = kinds[kind]
            k[0] += float(n); k[1] += float(mib); k[2] += float(ms)
    m = re.search(r'samples outside the arena and the section \[(.*)\]', l)
    if m:
        for s in re.findall(r'(VB|IB) ([^,]+?) (0x[0-9a-f]+)\+(0x[0-9a-f]+) \((\d+)\)', m.group(1)):
            samples[(s[0], s[1], s[2][:6])] += 1
n = max(len(use), 1)
print(f'{label}: census lines {len(lines)}, used {len(use)} (after the first {skip})')
for kind, (b, mib, ms) in kinds.items():
    print(f'  {kind}: {b / n:.1f} binds a frame, {mib / n:.3f} MiB, refresh calls {ms / n:.3f} ms')
for (kind, cls), (b, mib, ms) in sorted(tot.items()):
    print(f'    {kind:15s} {cls:40s} {b / n:8.1f} binds {mib / n:8.3f} MiB {ms / n:7.3f} ms')
print('  sample address prefixes (kind, class, first 4 hex digits of the address): lines seen')
for k, c in samples.most_common(12):
    print(f'    {k}: {c}')
