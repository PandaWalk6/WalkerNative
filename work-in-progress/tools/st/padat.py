"""padat.py <label> <t> [<t> ...] [--win S]   (ST1, 2026-12-03; reads only)

What the replayed controller (VICTORY_PAD_REPLAY, the owner's recorded route) was doing around times t (seconds after
the run's first present): the route's clock starts at the run's "pad route: the anchor" log line. For each t: the
route time, and over t-win..t+win the share of time the left stick (moving), right stick (camera) and triggers were
pushed past 0.3, their mean size, and the buttons pressed. Triggers in a car: right = drive, left = brake / reverse.
"""
import re
import sys

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

PAD = 'E:/crash/victory-scarlett-5080-runs/fault-sites/routes/owner-city-1.pad'
BUTTONS = {0x1000: 'A', 0x2000: 'B', 0x4000: 'X', 0x8000: 'Y', 0x0100: 'LB', 0x0200: 'RB', 0x0040: 'LS', 0x0080: 'RS',
           0x0010: 'START', 0x0020: 'BACK', 0x0001: 'UP', 0x0002: 'DOWN', 0x0004: 'LEFT', 0x0008: 'RIGHT'}


def main(argv):
    label = argv[0]
    win = float(argv[argv.index('--win') + 1]) if '--win' in argv else 3.0
    ts = [float(x) for x in argv[1:] if re.match(r'^-?[\d.]+$', x) and x != str(win) and not (argv.index(x) > 0 and argv[argv.index(x) - 1] == '--win')]
    start, _, _ = su.presents(label)
    anchor = None
    with open('E:/crash/victory-scarlett-5080-runs/bench-%s/stderr.log' % label, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            if 'pad route: the anchor' in line:
                anchor = su.logtime(line) - start
                break
    if anchor is None:
        sys.exit('no anchor line in the log')
    samples = []
    for line in open(PAD):
        w = line.split()
        if not w or w[0].startswith('#'):
            continue
        try:
            samples.append((int(w[0]) / 1e6, int(w[1], 16), *[float(x) for x in w[2:8]]))
        except ValueError:
            continue
    print(f'{label}: the route\'s anchor at +{anchor:.2f} s; the recording runs {samples[-1][0]:.0f} s')
    for t in ts:
        r = t - anchor
        a, b = r - win, r + win
        # piecewise-constant samples: integrate over [a, b]
        acc = {'ls': 0.0, 'rs': 0.0, 'lt': 0.0, 'rt': 0.0, 'lsm': 0.0, 'rsm': 0.0, 'ltm': 0.0, 'rtm': 0.0}
        btn = set()
        for k, s in enumerate(samples):
            s_end = samples[k + 1][0] if k + 1 < len(samples) else s[0] + 0.5
            lo, hi = max(a, s[0]), min(b, s_end)
            if hi <= lo:
                continue
            d = hi - lo
            _, buttons, lt, rtg, lx, ly, rx, ry = s
            lmag, rmag = (lx * lx + ly * ly) ** 0.5, (rx * rx + ry * ry) ** 0.5
            acc['ls'] += d * (lmag > 0.3)
            acc['rs'] += d * (rmag > 0.3)
            acc['lt'] += d * (lt > 0.3)
            acc['rt'] += d * (rtg > 0.3)
            acc['lsm'] += d * lmag
            acc['rsm'] += d * rmag
            acc['ltm'] += d * lt
            acc['rtm'] += d * rtg
            for bit, nm in BUTTONS.items():
                if buttons & bit:
                    btn.add(nm)
        span = 2 * win
        print(f'  +{t:.1f} s = route {r:.1f} s: left stick pushed {100 * acc["ls"] / span:.0f} % (mean {acc["lsm"] / span:.2f}), '
              f'right stick {100 * acc["rs"] / span:.0f} % (mean {acc["rsm"] / span:.2f}), right trigger {100 * acc["rt"] / span:.0f} % '
              f'(mean {acc["rtm"] / span:.2f}), left trigger {100 * acc["lt"] / span:.0f} %; buttons {sorted(btn) or "-"}')


if __name__ == '__main__':
    main(sys.argv[1:])
