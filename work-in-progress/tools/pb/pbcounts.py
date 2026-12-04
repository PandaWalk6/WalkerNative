"""(Engineer PB) pbcounts.py <label> [<label> ...]: pipelines built in play, from a finished run's log. Reads only.

Play starts 5 s before result.json's "scene_at" (the first 5-s report of 1000+ draws, UTC as the log). Per run:
  made / loaded / blobs   host pipelines since the start at the end (pipes-ahead's line; else the last
                          "host pipelines all made" and the static sampler lines)
  in play                 made after play start, and per 5-s line after it (the first 12 lines)
  at play start           the pending line nearest before: pending, slow lane length, workers busy
  first play line         draws dropped per frame for want of a host pipeline, pipelines being made
  first 15 s of play      distinct pipelines whose draws began to be dropped
  left out hook           count of "left out hook" lines (the house rule: grep every run)
"""
import datetime as dt
import json
import re
import sys

R = 'E:/crash/victory-scarlett-5080-runs'
since2 = re.compile(r'made=(\d+)\s+loaded=(\d+)\s+blobs=(\d+)')
pend = re.compile(r'pipelines pending: (\d+) distinct .*?queue: screen (\d+) asked (\d+) early (\d+) slow (\d+), workers busy (\d+) of (\d+)')
frame = re.compile(r'(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')
begin = re.compile(r'begin to be dropped \(no host pipeline yet\) frame=(\d+)')
stat = re.compile(r'pipelines with static samplers since the start .*?: (\d+) loaded from the library .*?, (\d+) made,')


def when(line):
    try:
        return dt.datetime.strptime(line[:19], '%Y-%m-%dT%H:%M:%S')
    except ValueError:
        return None


for label in sys.argv[1:]:
    d = f'{R}/bench-{label}'
    try:
        res = json.load(open(f'{d}/result.json', encoding='utf-8-sig'))
        scene = dt.datetime.strptime(res['scene_at'][:19], '%m/%d/%Y %H:%M:%S')
    except Exception as e:  # noqa: BLE001
        print(label, 'no scene_at:', e)
        scene = None
    counts = []  # (time, made, loaded, blobs)
    statics = []  # (time, static-sampler pipelines made)
    last_pend = None
    first_frame = None
    began = set()
    hooks = 0
    for line in open(f'{d}/stderr.log', encoding='utf-8', errors='replace'):
        if 'left out hook' in line:
            hooks += 1
        t = when(line)
        if t is None:
            continue
        if 'host pipelines since the start' in line:
            m = since2.search(line)
            if m:
                counts.append((t, *map(int, m.groups())))
        m = stat.search(line)
        if m:
            statics.append((t, int(m.group(2))))
        if scene is None:
            continue
        m = pend.search(line)
        if m and t <= scene - dt.timedelta(seconds=5):
            last_pend = (t, *map(int, m.groups()))
        m = frame.search(line)
        if m and t >= scene and first_frame is None:
            first_frame = (t, *map(int, m.groups()))
        m = begin.search(line)
        if m and scene - dt.timedelta(seconds=5) <= t <= scene + dt.timedelta(seconds=10):
            began.add(line.split('pipeline=', 1)[-1].split(' state=')[0])
    print(f'== {label}  (play from {scene} UTC)')
    if counts:
        end = counts[-1]
        print(f'  end: made {end[1]}, loaded {end[2]}, from blobs {end[3]}')
        if scene:
            before = [c for c in counts if c[0] <= scene - dt.timedelta(seconds=5)]
            base = before[-1] if before else (scene, 0, 0, 0)
            print(f'  in play: made {end[1] - base[1]}, loaded {end[2] - base[2]}, from blobs {end[3] - base[3]}')
            sb = [c for c in statics if c[0] <= scene - dt.timedelta(seconds=5)]
            s0 = sb[-1][1] if sb else 0
            s1 = statics[-1][1] if statics else 0
            print(f'  in play: static-sampler made {s1 - s0}, other made {end[1] - base[1] - (s1 - s0)}')
            after = [c for c in counts if c[0] > scene - dt.timedelta(seconds=5)]
            steps, prev = [], base
            for c in after[:12]:
                steps.append(c[1] - prev[1])
                prev = c
            print(f'  made per 5-s line after play start (first 12): {steps}')
    else:
        print('  (no "host pipelines since the start" line: not a pipes-ahead build)')
    if last_pend:
        print(f'  at play start ({last_pend[0]:%H:%M:%S}): pending {last_pend[1]}, slow lane {last_pend[5]}, '
              f'asked {last_pend[3]}, early {last_pend[4]}, workers busy {last_pend[6]} of {last_pend[7]}')
    if first_frame:
        print(f'  first play line ({first_frame[0]:%H:%M:%S}): {first_frame[2]} draws/frame dropped without a host '
              f'pipeline, {first_frame[3]} being made ({first_frame[1]} draws/frame)')
    print(f'  pipelines whose draws began to be dropped in the first 15 s of play: {len(began)}')
    print(f'  left out hook lines: {hooks}')

# Stalls of 0.5 s or more (present to present, from the scored start as stability.py counts): count and total.
sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools')
try:
    import stability
    for label in sys.argv[1:]:
        try:
            r = stability.load(label)
            big = [v for v in r['iv'] if v >= 500]
            print(f'== {label}: stalls >= 0.5 s: {len(big)}, {sum(big) / 1000:.1f} s in all (of {len(r["iv"])} frames)')
        except Exception as e:  # noqa: BLE001
            print(f'== {label}: stalls not read: {e}')
except ImportError as e:
    print('stability.py not importable:', e)
