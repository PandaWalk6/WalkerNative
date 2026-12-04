"""rare.py <label> <t> [<t> ...] [--win S] [--rare N] [--cut N]   (ST1, 2026-12-03; reads only)

For each time t (seconds after the first present): the log lines within +-win s whose message SHAPE (numbers as #) is
rare in the run (at most N lines of it in the whole log), plus the 1-s texture lines (the heap views pass, texture
refreshes): what happened near a stutter that does not happen all the time.
"""
import collections
import re
import sys

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

NUM = re.compile(r'0x[0-9a-fA-F]+|[0-9a-f]{16}|\d+(\.\d+)?')
ONESEC = re.compile(r"the pass over the heap's views per frame|texture refreshes per frame, all threads")


def main(argv):
    label = argv[0]
    ts = [float(x) for x in argv[1:] if not x.startswith('--') and re.match(r'^-?[\d.]+$', x)]
    win = float(argv[argv.index('--win') + 1]) if '--win' in argv else 4.0
    rare_n = int(argv[argv.index('--rare') + 1]) if '--rare' in argv else 60
    cut = int(argv[argv.index('--cut') + 1]) if '--cut' in argv else 260
    ts = [t for t in ts if t not in (win, rare_n, cut)]
    start, _, _ = su.presents(label)
    lines = []
    count = collections.Counter()
    with open('E:/crash/victory-scarlett-5080-runs/bench-%s/stderr.log' % label, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            t = su.logtime(line)
            if t is None:
                continue
            msg = line[27:].rstrip('\n')
            sh = NUM.sub('#', msg)[:120]
            count[sh] += 1
            lines.append((t - start, sh, msg))
    for t in ts:
        print(f'===== around +{t:.2f} s (+-{win} s): rare lines (shape seen <= {rare_n} times in the run) and the 1-s texture lines')
        for s, sh, msg in lines:
            if s < t - win:
                continue
            if s > t + win:
                break
            if count[sh] <= rare_n or ONESEC.search(msg):
                print(f'  {s:9.3f} [{count[sh]:4d}x] {msg[:cut]}')


if __name__ == '__main__':
    main(sys.argv[1:])
