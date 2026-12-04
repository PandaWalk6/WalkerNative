"""pair.py <off label> <on label> [--slope MS_PER_KDRAW] [--skip-s S]: a whole-run pair (engineer CC), read from the logs
and present traces only. Per run, over the 1-s frame-rate lines from the scored start (result.json scene_at) plus S
seconds (default 0): median ms/frame and draws/frame, block medians (30-s blocks) for a within-run standard error;
the barrier counters (copystat: groups' waits, buffers' waits, indirect commands bounded, the experiment); the card
spans (VICTORY_CARD_SPANS) as distributions over the windows; stability.py's figures. Then on - off, raw and
draw-corrected (slope default 1.59 ms per 1000 draws: critfit of cc-ab3-s-city)."""
import argparse
import datetime as dt
import json
import os
import re
import statistics as stt
import sys

sys.path.insert(0, os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')))
import stability as st  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument('off')
ap.add_argument('on')
ap.add_argument('--slope', type=float, default=1.59)
ap.add_argument('--skip-s', type=float, default=0)
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
rxf = re.compile(r'^(\S+)Z .*INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame')
rxb = re.compile(r'^(\S+)Z .*waits for every earlier shader write, per frame: (\d+) for the title\'s barrier groups, (\d+) for its barriers on buffers; (\d+) indirect commands bounded.*?barrier experiment (\d+)')
rxs = re.compile(r"^(\S+)Z .*the card's own stamps per frame: ([\d.]+) submissions, working ([\d.]+) ms, idle between them ([\d.]+) ms, the longest ([\d.]+) ms")
rxq = re.compile(r"^(\S+)Z .*the card's clock per frame: nothing of ours queued ([\d.]+) ms")


def ts(s):
    return dt.datetime.fromisoformat(s[:26]).replace(tzinfo=dt.timezone.utc).timestamp()


def pct(v, p):
    return st.pct(sorted(v), p)


def dist(v):
    if not v:
        return 'n 0'
    return f'median {pct(v, 50):.1f}, p90 {pct(v, 90):.1f}, p99 {pct(v, 99):.1f}, max {max(v):.1f} (n {len(v)})'


def read(label):
    bench = os.path.join(st.RUNS, 'bench-' + label)
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    t0 = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp() + a.skip_s
    fr, bar, sp, qc = [], [], [], []
    for line in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
        line = ansi.sub('', line)
        for rx, out in ((rxf, fr), (rxb, bar), (rxs, sp), (rxq, qc)):
            m = rx.match(line)
            if m:
                t = ts(m.group(1))
                if t >= t0:
                    out.append((t,) + tuple(float(x) for x in m.groups()[1:]))
                break
    return res, t0, fr, bar, sp, qc


R = {}
for label in (a.off, a.on):
    res, t0, fr, bar, sp, qc = read(label)
    ms = [x[2] for x in fr]
    dr = [x[3] for x in fr]
    # 30-s block medians of the present intervals (the present trace), from the scored start + skip
    blocks = {}
    try:
        pr = st.load(label)
        a0 = pr['at'][0] if pr['at'] else 0
        for at, v in zip(pr['at'], pr['iv']):
            if at - a0 >= a.skip_s:
                blocks.setdefault(int((at - a0 - a.skip_s) // 30), []).append(v)
    except SystemExit:
        pass
    bm = [stt.median(v) for v in blocks.values() if len(v) >= 200]
    se = stt.stdev(bm) / len(bm) ** 0.5 if len(bm) > 1 else float('nan')
    R[label] = dict(ms=stt.median(ms), draws=stt.median(dr), se=se, nb=len(bm))
    print(f'== {label}: complete {res.get("complete")}, exit {res.get("game_exit_code")}, exe {os.path.basename(os.path.dirname(res.get("executable", "?")))}; result frame_ms {res.get("frame_ms")}, draws {res.get("draws")}')
    print(f'  frame-rate lines from the scored start + {a.skip_s:.0f} s: {len(fr)}; median {R[label]["ms"]:.2f} ms/frame, median draws {R[label]["draws"]:.0f}; present-trace 30-s block medians: mean {stt.mean(bm) if bm else float("nan"):.2f}, se {se:.2f} ({len(bm)} blocks)')
    if bar:
        print(f'  barrier counters per frame (median of lines): groups\' waits {stt.median([x[1] for x in bar]):.0f}, buffers\' waits {stt.median([x[2] for x in bar]):.0f}, indirect commands bounded {stt.median([x[3] for x in bar]):.0f}, experiment {stt.median([x[4] for x in bar]):.0f}')
    if sp:
        print(f'  card spans: submissions a frame {dist([x[1] for x in sp])}')
        print(f'    working ms a frame: {dist([x[2] for x in sp])}')
        print(f'    idle between ms a frame: {dist([x[3] for x in sp])}')
        print(f'    working + idle: {dist([x[2] + x[3] for x in sp])}')
        print(f'    longest submission in the window: {dist([x[4] for x in sp])}')
    if qc:
        print(f'  queue clock, nothing of ours queued ms a frame: {dist([x[1] for x in qc])}')
    try:
        d = st.describe(st.load(label))
        if d:
            print(f'  stability (scored start on): frames {d["n"]}, median {d["median"]:.1f}, mean {d["mean"]:.1f}, p95 {d["p95"]:.1f}, p99 {d["p99"]:.1f}, p99.9 {d["p999"]:.1f}, longest {d["max"]:.0f}; >35 {d["o35"]:.2f} %, >42 {d["o42"]:.2f} %, >50 {d["o50"]:.2f} %, >100 {d["o100"]:.3f} %, steady {d["steady"]:.1f} %, hitches {len(d["hitches"])}')
    except SystemExit as e:
        print(f'  stability: {e}')
o, n = R[a.off], R[a.on]
raw = n['ms'] - o['ms']
corr = raw - a.slope * (n['draws'] - o['draws']) / 1000
se = (o['se'] ** 2 + n['se'] ** 2) ** 0.5
print(f'on - off: raw {raw:+.2f} ms/frame, draws {n["draws"] - o["draws"]:+.0f}, draw-corrected {corr:+.2f} (slope {a.slope} ms per 1000 draws); within-run se {se:.2f} (block medians; run-to-run variation not in it)')
