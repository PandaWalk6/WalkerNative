"""meters.py <label> [--from S] [--to S] [--all]   (ST1, 2026-12-03; reads only)

The run's five-second meters, one row per five-second line (the fps line's times), beside the frames of that interval
from the present trace (longest, frames over 100 ms): to see which meter moves with the stutters. Seconds are after the
first present. Columns:
  long/n100   longest frame (ms) and frames over 100 ms in the interval
  fps         the fps line
  roomMB      texture copies let go for room in the last 5 s (resource housekeeping), sweeps = room-rule sweeps so far
  againMB     made again in the last 5 s
  poolW       pool placements: us waiting for the pool lock / longest placement under it (us)
  mapMax      texture page mappings: a call's max us / queue wait max us / fence signal max us / most in a 33 ms window us
  upl         uploads by cause, last 5 s: uploads / MB / made again after let go
  swMax       the longest look for textures to let go so far (ms)
  card        the longest wait for the card since the last line (ms)
  heapTx      the heap views pass's textures per frame, the most of the 1-s lines in the interval (ms)
  refr        texture refreshes per frame all threads, the most of the 1-s lines (ms)
  binds       first binds of pipelines in the interval; pend = pipelines pending at the line
  walkW       tex_par: the walk's waits for a helper in the interval (ms)
  ahead       uploads ahead: the longest from asking to there so far (ms)
"""
import bisect
import re
import sys

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

R = {
    'fps': re.compile(r'victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame'),
    'room': re.compile(r'let go for room (\d+) MB \((\d+) MB in the last 5 s\), made again (\d+) MB \((\d+) MB in the last 5 s\).*?room rule let go (\d+) \((\d+) MB\) in (\d+) sweeps'),
    'pool': re.compile(r'placements took (\d+) us under the lock \(longest (\d+) us, new blocks included\), (\d+) us waiting for it'),
    'map': re.compile(r'texture page mappings \(mapping thread\) in the last 5 s: jobs queued (\d+), done (\d+); (\d+) calls of (\d+) pages, (\d+) us in the calls.*?a call p50 (\d+) us max (\d+) us; waiting in the queue p50 (\d+) us max (\d+) us; fence signal p50 (\d+) us max (\d+) us.*?the most in a 33 ms window (\d+) us'),
    'upl': re.compile(r'uploads by cause, last 5 s: (\d+) uploads (\d+) MB; bake \d+ \(\d+ MB\); made again after let go (\d+) \((\d+) MB\)'),
    'sw': re.compile(r'looks for textures to let go, ([\d.]+) ms each, the longest ([\d.]+)'),
    'card': re.compile(r'the longest since the last line: ([\d.]+) ms'),
    'heap': re.compile(r"the pass over the heap's views per frame: ([\d.]+) ms looking at slots, ([\d.]+) their copies' spans and refreshes, ([\d.]+) textures"),
    'refr': re.compile(r'texture refreshes per frame, all threads: ([\d.]+) ms'),
    'bind': re.compile(r'first bind pipeline='),
    'pend': re.compile(r'pipelines pending: (\d+) distinct \((\d+) asked for by a draw; oldest (\d+) s\).*?made in the last ([\d.]+) frames: (\d+)'),
    'walk': re.compile(r'the walk waited for a helper (\d+) times, ([\d.]+) ms in all'),
    'ahead': re.compile(r'textures uploaded ahead of the lists .*?the longest (\d+); (\d+) turned down, (\d+) waited for by lists'),
}


def main(argv):
    label = argv[0]
    a = float(argv[argv.index('--from') + 1]) if '--from' in argv else -1e9
    b = float(argv[argv.index('--to') + 1]) if '--to' in argv else 1e9
    start, times, _ = su.presents(label)
    ft = [t - start for t in times]
    rows = []
    cur = {'binds': 0, 'heapTx': 0.0, 'refr': 0.0}
    last = {}
    with open('E:/crash/victory-scarlett-5080-runs/bench-%s/stderr.log' % label, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            if 'victory_gpu' not in line:
                continue
            t = su.logtime(line)
            if t is None:
                continue
            s = t - start
            for k, rx in R.items():
                m = rx.search(line)
                if not m:
                    continue
                g = m.groups()
                if k == 'bind':
                    cur['binds'] += 1
                elif k == 'heap':
                    cur['heapTx'] = max(cur['heapTx'], float(g[2]))
                elif k == 'refr':
                    cur['refr'] = max(cur['refr'], float(g[0]))
                elif k == 'room':
                    cur['roomMB'] = int(g[1])
                    cur['againMB'] = int(g[3])
                    cur['sweeps'] = int(g[6])
                elif k == 'pool':
                    cur['poolW'] = '%d/%d' % (int(g[2]), int(g[1]))
                elif k == 'map':
                    cur['mapMax'] = '%d/%d/%d/%d' % (int(g[6]), int(g[8]), int(g[10]), int(g[11]))
                    cur['mapUs'] = int(g[4])
                elif k == 'upl':
                    cur['upl'] = '%s/%s/%s' % (g[0], g[1], g[2])
                elif k == 'sw':
                    cur['swMax'] = g[1]
                elif k == 'card':
                    cur['card'] = g[0]
                elif k == 'pend':
                    cur['pend'] = g[0]
                elif k == 'walk':
                    w = float(g[1])
                    cur['walkW'] = '%.0f' % (w - last.get('walk', w))
                    last['walk'] = w
                elif k == 'ahead':
                    cur['ahead'] = g[0]
                elif k == 'fps':
                    cur['fps'] = g[0]
                    cur['t'] = s
                    rows.append(cur)
                    cur = {'binds': 0, 'heapTx': 0.0, 'refr': 0.0}
    print('%7s %5s %4s %5s %6s %6s %4s %11s %24s %15s %5s %5s %6s %5s %5s %4s %5s %5s' % (
        'to s', 'long', 'n100', 'fps', 'roomMB', 'again', 'swps', 'poolW', 'mapMax(call/q/fence/33ms)', 'upl n/MB/again', 'swMax', 'card',
        'heapTx', 'refr', 'binds', 'pend', 'walkW', 'ahead'))
    prev = None
    for r in rows:
        t = r['t']
        if prev is not None and a <= t <= b + 5:
            i0, i1 = bisect.bisect_right(ft, prev), bisect.bisect_right(ft, t)
            iv = [(ft[i] - ft[i - 1]) * 1000 for i in range(max(1, i0), i1)]
            lg = max(iv) if iv else 0
            n100 = sum(1 for v in iv if v > 100)
            if '--all' in argv or True:
                print('%7.1f %5.0f %4d %5s %6s %6s %4s %11s %24s %15s %5s %5s %6.1f %5.1f %5d %4s %5s %5s' % (
                    t, lg, n100, r.get('fps', ''), r.get('roomMB', ''), r.get('againMB', ''), r.get('sweeps', ''), r.get('poolW', ''),
                    r.get('mapMax', ''), r.get('upl', ''), r.get('swMax', ''), r.get('card', ''), r['heapTx'], r['refr'], r['binds'],
                    r.get('pend', ''), r.get('walkW', ''), r.get('ahead', '')))
        prev = t


if __name__ == '__main__':
    main(sys.argv[1:])
