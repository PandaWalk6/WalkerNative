"""commonwin.py <label> [<label> ...] [--last-frame 6500] [--warm 20] (engineer R3)

A timing pair's COMMON WINDOW: from the scored start (result.json "scene_at") + --warm seconds to title frame
--last-frame (default 6500). Past that frame the S prison save's frame-keyed inputs (VICTORY_KEYS_FRAME=6510-...)
land at different game moments in the two arms and they play different content (r3-t1-off/on: draws a frame part
after about 214 s), so whole-run figures compare different scenes.

Per label, over the window: frame time from the present trace (median, mean, p95, p99, share over 35 / 50 ms,
share within 2 ms of the median, hitches over 100 ms, longest, gaps over 500 ms); processors from cpu-samples.csv
(cpusample.py, if it ran: the game's processors busy and processor-ms a frame, the machine's of 16); and the medians of
the log's THIN line (translation threads, ms a frame) and the submit-preparing thread ("that thread worked") within
the window. Reads only.
"""
import csv
import datetime as dt
import glob
import json
import os
import re
import statistics as st
import sys

RUNS = r'E:\crash\victory-scarlett-5080-runs'


def present(lab):
    bench = os.path.join(RUNS, 'bench-' + lab)
    pid = open(os.path.join(bench, 'game.pid'), encoding='utf-8-sig').read().strip()
    made = os.path.getctime(bench)
    best = None
    for p in glob.glob(os.path.join(RUNS, 'frame-meter', f'native-present-{pid}-*.csv')):
        s0 = int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9
        if s0 >= made - 30 and (best is None or s0 < best[0]):
            best = (s0, p)
    s0, p = best
    q0, rows = None, []
    for r in csv.DictReader(open(p)):
        q = int(r['ReturnQPC'])
        q0 = q if q0 is None else q0
        rows.append((int(r['GuestFrame']), s0 + (q - q0) / int(r['QPCFrequency'])))
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    return bench, rows, anchor


def pct(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(p / 100 * len(v)))]


def main(argv):
    last = int(argv[argv.index('--last-frame') + 1]) if '--last-frame' in argv else 6500
    warm = float(argv[argv.index('--warm') + 1]) if '--warm' in argv else 20
    labels = [a for i, a in enumerate(argv) if not a.startswith('--') and (i == 0 or argv[i - 1] not in ('--last-frame', '--warm'))]
    for lab in labels:
        bench, rows, anchor = present(lab)
        iv = [((t1 - t0) * 1000, t1) for (f0, t0), (f1, t1) in zip(rows, rows[1:]) if t1 >= anchor + warm and f1 <= last]
        ms = [x[0] for x in iv]
        t_from, t_to = iv[0][1], iv[-1][1]
        med = st.median(ms)
        print(f'{lab} common window (scored start + {warm:.0f} s .. title frame {last}; {t_to - t_from:.0f} s, {len(ms)} frames): '
              f'median {med:.1f}, mean {st.mean(ms):.2f}, p95 {pct(ms, 95):.1f}, p99 {pct(ms, 99):.1f}, over 35 ms {100 * sum(m > 35 for m in ms) / len(ms):.1f} %, '
              f'over 50 ms {100 * sum(m > 50 for m in ms) / len(ms):.2f} %, steady {100 * sum(abs(m - med) <= 2 for m in ms) / len(ms):.1f} %, '
              f'hitches over 100 ms {sum(m > 100 for m in ms)}, longest {max(ms):.0f} ms, gaps over 500 ms {sum(m > 500 for m in ms)}')
        cs_path = os.path.join(bench, 'cpu-samples.csv')
        cpu = 'no cpu-samples.csv'
        if os.path.exists(cs_path):
            cs = [l.strip().split(',') for l in open(cs_path)][1:]
            cs = [(float(t), float(g), float(i), int(p)) for t, g, i, p in cs]
            w = [r for r in cs if t_from <= r[0] <= t_to]
            game = (w[-1][1] - w[0][1]) / (w[-1][0] - w[0][0])
            mach = w[0][3] - (w[-1][2] - w[0][2]) / (w[-1][0] - w[0][0])
            cpu = f'the game {game:.2f} processors ({game * st.mean(ms):.0f} processor-ms a frame), the machine {mach:.2f} of {w[0][3]}'
        thin, sub = [], []
        for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
            m = re.match(r'(\S+)Z', ln)
            if not m:
                continue
            try:
                t = dt.datetime.fromisoformat(m.group(1) + '+00:00').timestamp()
            except ValueError:
                continue
            if not (t_from <= t <= t_to):
                continue
            x = re.search(r'\(VICTORY_THIN\): \d+ in ([\d.]+) ms', ln)
            if x:
                thin.append(float(x.group(1)))
            x = re.search(r'submissions prepared by a thread of ours, per frame .*? that thread worked ([\d.]+) ms', ln)
            if x:
                sub.append(float(x.group(1)))
        med_or = lambda v: f'{st.median(v):.1f}' if v else 'n/a'
        print(f'   {cpu}; translation threads (THIN) {med_or(thin)} ms a frame, submit-preparing thread {med_or(sub)} ms a frame')


if __name__ == '__main__':
    main(sys.argv[1:])
