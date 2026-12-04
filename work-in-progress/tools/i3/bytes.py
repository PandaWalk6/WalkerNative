"""(Engineer I3) python bytes.py <label> <HH:MM:SS.fff UTC of the present after the freeze> : what our submissions moved,
per frame, in the 1-s block that holds the freeze and the 3 before it, against the run's median over the blocks
from +100 s; and the 5-s texture lines holding it. Reads only."""
import re, sys, json, statistics, datetime as dt
R = 'E:/crash/victory-scarlett-5080-runs'
lab, at = sys.argv[1], sys.argv[2]
r = json.load(open(f'{R}/bench-{lab}/result.json', encoding='utf-8-sig'))
s0 = dt.datetime.strptime(r['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
ONE = {
    'sent up MB': r"bytes of submissions' own sent up per frame \(VICTORY_SEND_OWN\): ([\d.]+) MB",
    'pulled MiB': r'pool pull \(VICTORY_POOL_PULL=1, engineer R\), per frame: \d+ runs, ([\d.]+) MiB pulled',
    'landed MB': r'landed per frame: .*? with a new byte \(([\d.]+) MB\)',
    'card-copy ranges': r"copies in the card's memory per frame, the submitting thread: \d+ calls, \d+ copies with changes, (\d+) ranges",
    'arena consts MiB': r'constants in the wc arena [\d.]+ \(([\d.]+) MiB\)',
    'refresh MB': r'root SRVs as one-view tables: [\d.]+ steps, ([\d.]+) MB',
    'subs/frame': r'submissions sent ahead per frame: ([\d.]+) in',
}
FIVE = {
    'uploads (5 s)': r'uploads by cause, last [\d.]+ s: (\d+) uploads ([\d.]+) MB',
    'frame textures MB/f': r'ms/frame \(.*?textures [\d.]+ ms ([\d.]+) MB',
    'frame copies MB/f': r'ms/frame \([\d.]+ preparing: copies [\d.]+ ms ([\d.]+) MB',
}
day = dt.datetime.fromtimestamp(s0, dt.timezone.utc).replace(hour=0, minute=0, second=0, microsecond=0).timestamp()
h = at.split(':'); t_at = day + float(h[0]) * 3600 + float(h[1]) * 60 + float(h[2])
one = {k: [] for k in ONE}; five = {k: [] for k in FIVE}
for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
    if not ln.startswith('20'):
        continue
    for d, src in ((one, ONE), (five, FIVE)):
        for k, p in src.items():
            m = re.search(p, ln)
            if m:
                t = dt.datetime.fromisoformat(ln[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
                d[k].append((t, tuple(float(x) for x in m.groups())))
print(f'{lab}: freeze ends {at}')
for k, rows in one.items():
    base = [v[0] for t, v in rows if t - s0 >= 100]
    med = statistics.median(base) if base else float('nan')
    near = [(t, v[0]) for t, v in rows if t_at - 3.6 <= t <= t_at + 0.5]
    print(f'  {k:18} median {med:8.2f} | ' + '  '.join(f'{dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime("%S.%f")[:6]}: {v:.2f}' for t, v in near))
for k, rows in five.items():
    base = [v for t, v in rows if t - s0 >= 100]
    med = tuple(statistics.median(x[i] for x in base) for i in range(len(base[0]))) if base else ()
    near = [(t, v) for t, v in rows if t_at - 1 <= t <= t_at + 5.5]
    print(f'  {k:18} median {med} | ' + '  '.join(f'{dt.datetime.fromtimestamp(t, dt.timezone.utc).strftime("%M:%S")}: {v}' for t, v in near))
