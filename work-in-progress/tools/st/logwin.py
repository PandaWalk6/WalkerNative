"""logwin.py <label> <t_from> <t_to> [--grep RE] [--shapes] [--max N] [--cut N]   (ST1, 2026-12-03; reads only)

Log lines of bench-<label>\\stderr.log between two times given in seconds after the first present (as stutters.py and
stability.py count them). --grep keeps lines matching a regular expression. --shapes instead counts message SHAPES
(numbers replaced by #) in the window against their rate over the whole run, rarest-and-most-over-represented first:
what appears only near an event.
"""
import collections
import datetime as dt
import re
import sys

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

NUM = re.compile(r'0x[0-9a-fA-F]+|\d+(\.\d+)?')


def shape(msg):
    return NUM.sub('#', msg)[:160]


def main(argv):
    label = argv[0]
    a, b = float(argv[1]), float(argv[2])
    rx = re.compile(argv[argv.index('--grep') + 1]) if '--grep' in argv else None
    most = int(argv[argv.index('--max') + 1]) if '--max' in argv else 400
    cut = int(argv[argv.index('--cut') + 1]) if '--cut' in argv else 400
    start, times, _ = su.presents(label)
    log = 'E:/crash/victory-scarlett-5080-runs/bench-%s/stderr.log' % label
    whole = collections.Counter()
    win = collections.Counter()
    first_at = {}
    shown = 0
    t_first = t_last = None
    with open(log, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            t = su.logtime(line)
            if t is None:
                continue
            s = t - start
            msg = line[27:].rstrip('\n')
            if '--shapes' in argv:
                sh = shape(msg)
                whole[sh] += 1
                if sh not in first_at:
                    first_at[sh] = s
                if a <= s <= b:
                    win[sh] += 1
                if t_first is None:
                    t_first = s
                t_last = s
                continue
            if s < a:
                continue
            if s > b:
                break
            if rx and not rx.search(msg):
                continue
            print(f'{s:9.3f} {msg[:cut]}')
            shown += 1
            if shown >= most:
                print('... (--max reached)')
                break
    if '--shapes' in argv:
        span = max(1e-9, t_last - t_first)
        rows = []
        for sh, n in win.items():
            expect = whole[sh] * (b - a) / span
            rows.append((n / max(expect, 1e-9), n, whole[sh], first_at[sh], sh))
        rows.sort(key=lambda r: (-r[0], -r[1]))
        print(f'window {a:.1f}-{b:.1f} s: {sum(win.values())} lines, {len(win)} shapes; over-represented first (x = in window / expected):')
        for ratio, n, w, f, sh in rows[:most]:
            print(f'  x{ratio:7.1f}  {n:5d} of {w:6d} (first at {f:7.1f} s)  {sh}')


if __name__ == '__main__':
    main(sys.argv[1:])
