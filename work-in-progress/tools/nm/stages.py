"""stages.py (engineer NM1): the critical path of a walked trace (crittrace.py --json) per frame: groups, the
submitting thread's stages ('@stage: ...'), and its innermost spans. Optionally only frames of given A/B bits.

    python stages.py <crittrace json> [--bits B] [--top N]
Reads only; light (the json, not the trace)."""
import json
import statistics as st
import sys

a = sys.argv[1:]
path = a[0]
bits = int(a[a.index('--bits') + 1]) if '--bits' in a else None
top = int(a[a.index('--top') + 1]) if '--top' in a else 40
d = json.load(open(path))
rows = [r for r in d['rows'] if bits is None or r.get('bits') == bits]
n = len(rows)
durs = [r['dur'] for r in rows]
print(f'{path}: frames {n}, frame mean {st.mean(durs):.2f} ms, median {st.median(durs):.2f}')
groups, stages, spans = {}, {}, {}
for r in rows:
    for k, v in r['causes'].items():
        if k.startswith('@stage'):
            stages[k] = stages.get(k, 0) + v
        elif k.startswith('__'):
            groups[k] = groups.get(k, 0) + v
        else:
            spans[k] = spans.get(k, 0) + v
            g = k.split(':')[0]
            groups['=' + g] = groups.get('=' + g, 0) + v
print('-- groups (ms a frame)')
for k, v in sorted(groups.items(), key=lambda kv: -kv[1]):
    print(f'{v / n:8.2f}  {k}')
print('-- the submitting thread on the path, by stage (ms a frame)')
tot = 0
for k, v in sorted(stages.items(), key=lambda kv: -kv[1]):
    tot += v / n
    print(f'{v / n:8.2f}  {k}')
print(f'{tot:8.2f}  (sum of stages)')
print(f'-- innermost causes, top {top} (ms a frame)')
for k, v in sorted(spans.items(), key=lambda kv: -kv[1])[:top]:
    print(f'{v / n:8.2f}  {k}')
