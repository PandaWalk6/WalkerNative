"""(I5) xread.py <label> [...]: a check or pacing run read for the trial launcher, beside PB3's Series X table
(pipelines-ahead.md 5i). Over the scored part (scene_at + 60 s .. + 60 + the run's seconds), from the present trace
(r3\\commonwin's present()): frames, median, p99, p99.9, over 35 / 50 / 100 ms, hitches (> 100 ms), longest; the same
with the capture frames left out ("tight"); every frame >= 500 ms (seconds from scene_at, title frame, card-budget
change within 3 s before); the 1-s "card about N% busy" lines (median, max, and the max within 3 s of each freeze);
card-budget changes in the scored part; "left out hook", ERROR and device removed lines. Reads only.
"""
import datetime as dt
import json
import os
import re
import statistics as st
import sys

sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\r3')
from commonwin import present, pct  # noqa: E402


def ts(line):
    m = re.match(r'(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z', line)
    return dt.datetime.fromisoformat(m.group(1) + '+00:00').timestamp() if m else None


def stats(ms):
    return (f'{len(ms)} frames, median {st.median(ms):.1f}, p99 {pct(ms, 99):.1f}, p99.9 {pct(ms, 99.9):.1f}, '
            f'>35 {100 * sum(m > 35 for m in ms) / len(ms):.1f} %, >50 {100 * sum(m > 50 for m in ms) / len(ms):.1f} %, '
            f'>100 {100 * sum(m > 100 for m in ms) / len(ms):.2f} % ({sum(m > 100 for m in ms)} hitches), longest {max(ms):.0f}')


for lab in sys.argv[1:]:
    bench, rows, anchor = present(lab)
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    env = open(os.path.join(bench, 'env.txt'), encoding='utf-8-sig').read()
    secs = 600  # every I5 run is 600 s (result.json's samples are 5-s lines, not seconds)
    caps = set()
    if re.search(r'^VICTORY_CAPTURE=', env, re.M):
        m = re.search(r'^VICTORY_CAPTURE_FRAMES=(.*)$', env, re.M)
        caps = {int(x) for x in m.group(1).split(',') if x.strip().isdigit()} if m else set()
    lo, hi = anchor + 60, anchor + 60 + secs
    iv = [((t1 - t0) * 1000, t1, f1) for (f0, t0), (f1, t1) in zip(rows, rows[1:]) if lo <= t1 < hi]
    budgets, busy, hook, err, dev = [], [], 0, 0, 0
    for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
        if 'left out hook' in ln:
            hook += 1
        if 'ERROR' in ln:
            err += 1
        if 'device removed' in ln.lower():
            dev += 1
        if "changed the budget of the card's memory" in ln:
            t = ts(ln)
            if t:
                budgets.append((t, re.search(r'from (\d+) MB to (\d+) MB', ln).groups()))
        elif 'the card about' in ln:
            b = re.search(r'the card about (\d+)% busy', ln)
            t = ts(ln)
            if b and t:
                busy.append((t, int(b.group(1))))
    print(f'== {lab}: complete {res["complete"]}, exit {res["game_exit_code"]}, console {res["console"]}, '
          f'window {re.search(r"^VICTORY_WINDOW_MAX=(.*)$", env, re.M).group(1)}, fps {res["fps"]}, 1-s median {res["frame_ms"]} ms; '
          f'left out hook {hook}, ERROR {err}, device removed {dev}')
    print('  all frames:   ' + stats([x[0] for x in iv]))
    print('  tight (no capture frames): ' + stats([x[0] for x in iv if x[2] not in caps]))
    sb = [b for t, b in busy if lo <= t < hi]
    print(f'  card busy (1-s lines): median {st.median(sb) if sb else "-"} %, max {max(sb) if sb else "-"} %; '
          f'budget changes in the scored part {sum(lo <= t < hi for t, _ in budgets)}, whole run {len(budgets)}')
    for ms, t1, f1 in iv:
        if ms >= 500:
            near = [f'{a}->{b} MB at {t - t1:+.1f} s' for t, (a, b) in budgets if -3 <= t - t1 <= 1]
            bz = [b for t, b in busy if -3 <= t - t1 <= 1]
            print(f'  FREEZE {ms:.0f} ms at +{t1 - anchor:.0f} s (frame {f1}{", capture" if f1 in caps else ""}): '
                  f'card busy max {max(bz) if bz else "-"} % around it; budget changes {near or "none within 3 s"}')
