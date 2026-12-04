"""critframes.py <slice.bin> <label> <from_s> <to_s> [--over MS] [--top N]   (ST1, 2026-12-03; reads only)

Runs the walker (fault-sites\\tools\\crittrace.py) on a trace slice with no frame left out (--max-ms 5000,
--min-calls 0) and prints, for each walked frame ending in [from, to] (seconds after the run's first present) and
longer than --over ms (default 100), where its time went: the walker's causes and the submitting thread's stages.
Caution (the lead, 2026-12-03): the walker calls the submitting thread's idle at a "value wait" head "card: value
wait"; on Series X that idle mostly ends when one of OUR lists is translated. frameview.py shows what ended each idle.
"""
import json
import os
import subprocess
import sys

import numpy as np

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
import crittrace as ct  # noqa: E402
import traceslice as ts_  # noqa: E402


def main(argv):
    path, label, a, b = argv[0], argv[1], float(argv[2]), float(argv[3])
    over = float(argv[argv.index('--over') + 1]) if '--over' in argv else 100.0
    top = int(argv[argv.index('--top') + 1]) if '--top' in argv else 10
    out = path + '.walk.json'
    walker = 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/crittrace.py'
    r = subprocess.run([sys.executable, walker, path, '--max-ms', '5000', '--min-calls', '0', '--json', out],
                       capture_output=True, text=True)
    print(r.stdout[-3000:])
    if r.returncode != 0:
        print(r.stderr[-3000:])
        return
    ev, names, meta = ct.load(path)
    ev = ev[ev['kind'] != ct.K['TEST']]
    T0 = int(ev['t0'][0])
    q0, freq = ts_.first_qpc(label)
    off = (T0 - q0) / freq  # seconds after the first present of the slice's time 0
    rows = json.load(open(out))['rows']
    for row in rows:
        te = row['te'] / 1000.0 + off
        ts = row['ts'] / 1000.0 + off
        if te < a or ts > b or row['dur'] < over:
            continue
        causes = {k: v for k, v in row['causes'].items() if not k.startswith('__') and not k.startswith('@')}
        stages = {k[len('@stage: '):]: v for k, v in row['causes'].items() if k.startswith('@')}
        print(f'\n-- frame {row["frame"]}: {ts:.3f}-{te:.3f} s, {row["dur"]:.1f} ms (walked; A/B bits {row["bits"]}); '
              f'translation {row["thin_wall"]:.0f} thread-ms, lists {row["lists"]}, longest list {row["list_max"]:.1f} ms; '
              f'submit jobs {row["sub_jobs_wall"]:.1f} ms wall / {row["sub_jobs_cpu"]:.1f} on a processor; idle {row["sub_idle"]:.1f} '
              f'{ {k: round(v, 1) for k, v in row["sub_idle_by"].items()} }; title token wait {row["token_wait"]:.1f}, present wait '
              f'{row["present_wait"]:.1f}, pacing {row["pacing_wait"]:.1f}; busy processors {row["busy_cpus"]:.1f}')
        for k, v in sorted(causes.items(), key=lambda kv: -kv[1])[:top]:
            print(f'     {v:7.1f} ms  {k}')
        print('   submitting thread on the path, by stage:')
        for k, v in sorted(stages.items(), key=lambda kv: -kv[1])[:6]:
            print(f'     {v:7.1f} ms  {k}')
        if row['recs']:
            rr = sorted(row['recs'].items(), key=lambda kv: -kv[1])[:3]
            print('   lists on the path: ' + ', '.join(f'rec {k} {v:.1f} ms' for k, v in rr))
    print(f'(the walk is kept in {out})')


if __name__ == '__main__':
    main(sys.argv[1:])
