"""hitch.py <walk.json> [--bits B]: what the long frames ARE (engineer CC). Reads crittrace.py's --json rows (every
frame walked on the critical path, each moment given to one cause) and compares frames by length: usual (<= 60 ms),
60-100 ms, over 100 ms: per bin the mean ms a frame by cause group and the largest single causes, and the side
figures (the submitting thread's jobs wall / on a processor, its idle by reason, translation on a processor, the
system's busy processors, token / present / pacing waits)."""
import argparse
import collections
import json

ap = argparse.ArgumentParser()
ap.add_argument('walk')
ap.add_argument('--bits', type=int, default=None)
a = ap.parse_args()
d = json.load(open(a.walk))
rows = [r for r in d['rows'] if a.bits is None or r.get('bits') == a.bits]


def group_of(c):
    if "host's Present" in c or 'the frame meter' in c:
        return 'card/present'
    for g in ('title', 'translate', 'submit', 'card', 'wake'):
        if c.startswith(g + ':'):
            return 'card/present' if g == 'card' else g
    return 'other'


bins = [('usual <= 60 ms', lambda x: x <= 60), ('60-100 ms', lambda x: 60 < x <= 100), ('over 100 ms', lambda x: x > 100)]
for name, f in bins:
    R = [r for r in rows if f(r['dur'])]
    if not R:
        print(f'{name}: 0 frames')
        continue
    n = len(R)
    g, c = collections.defaultdict(float), collections.defaultdict(float)
    for r in R:
        for k, v in r['causes'].items():
            g[group_of(k)] += v / n
            c[k] += v / n
    side = {k: sum(r.get(k, 0.0) or 0.0 for r in R) / n for k in ('sub_jobs_wall', 'sub_jobs_cpu', 'sub_idle', 'thin_wall', 'thin_cpu', 'busy_cpus', 'token_wait', 'present_wait', 'pacing_wait', 'calls')}
    idle_by = collections.defaultdict(float)
    for r in R:
        for k, v in (r.get('sub_idle_by') or {}).items():
            idle_by[k] += v / n
    print(f'== {name}: {n} frames, mean {sum(r["dur"] for r in R) / n:.1f} ms')
    print('   by group: ' + ', '.join(f'{k} {v:.1f}' for k, v in sorted(g.items(), key=lambda x: -x[1])))
    print('   largest causes: ' + '; '.join(f'{k} {v:.1f}' for k, v in sorted(c.items(), key=lambda x: -x[1])[:10]))
    print('   side: ' + ', '.join(f'{k} {v:.1f}' for k, v in side.items()))
    print('   submitting thread idle by reason: ' + ', '.join(f'{k} {v:.1f}' for k, v in sorted(idle_by.items(), key=lambda x: -x[1])[:6]))
# the ten longest frames, one line each
print('== the ten longest frames')
for r in sorted(rows, key=lambda r: -r['dur'])[:10]:
    top = sorted(r['causes'].items(), key=lambda x: -x[1])[:4]
    print(f'   frame {r["frame"]} {r["dur"]:.0f} ms (bits {r.get("bits")}): ' + '; '.join(f'{k} {v:.0f}' for k, v in top)
          + f' | sub jobs {r.get("sub_jobs_wall", 0):.0f} wall {r.get("sub_jobs_cpu", 0):.0f} cpu, busy cpus {r.get("busy_cpus", float("nan")):.1f}')
