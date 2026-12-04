"""(I5) outside.py <label> [...] [--from 20]: the other processes' load beside a run, from th\\machine-<label>.txt
(machine.ps1, 60-s samples): mean / max "outside the game" processors over the samples from scene_at + from to the
game's end; the build locks seen; and the run's pipelines-at-play.txt line. Reads only.
"""
import datetime as dt
import json
import os
import re
import sys

RUNS = r'E:\crash\victory-scarlett-5080-runs'
args = sys.argv[1:]
lo = float(args[args.index('--from') + 1]) if '--from' in args else 20.0
labels = [a for i, a in enumerate(args) if not a.startswith('--') and (i == 0 or not args[i - 1].startswith('--'))]
for lab in labels:
    res = json.load(open(os.path.join(RUNS, 'bench-' + lab, 'result.json'), encoding='utf-8-sig'))
    scene = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').astimezone()
    day = scene.date()
    vals, locks = [], set()
    p = os.path.join(RUNS, 'fault-sites', 'tools', 'th', f'machine-{lab}.txt')
    for ln in open(p, encoding='utf-8-sig'):
        m = re.match(r'(\d\d:\d\d:\d\d) all processes .*?outside the game [\d,]+ \(([\d.]+)\);.*?build locks: (.*)$', ln)
        if not m:
            continue
        t = dt.datetime.combine(day, dt.time.fromisoformat(m.group(1))).astimezone()
        if (t - scene).total_seconds() < lo:
            continue
        vals.append(float(m.group(2)))
        if m.group(3).strip() != 'none':
            locks.add(m.group(3).strip())
    pap = os.path.join(RUNS, 'bench-' + lab, 'pipelines-at-play.txt')
    pl = open(pap, encoding='utf-8-sig').read().strip() if os.path.exists(pap) else 'no pipelines-at-play.txt'
    print(f'{lab}: outside the game {sum(vals)/len(vals):.2f} processors mean, {max(vals):.1f} max ({len(vals)} samples); '
          f'build locks {sorted(locks) or "none"}\n    {pl}')
