r"""(Engineer I4) python cwpairs.py [--last-frame 6500] [--warm 20] [--bin 10] <off> <on> [<off> <on> ...]

Re-fits whole-run timing pairs on R3's COMMON WINDOW (scored start + --warm s .. title frame --last-frame), cut by
title frame exactly as fault-sites\tools\r3\commonwin.py does (its present() is imported: the present trace's
GuestFrame and ReturnQPC, anchor = result.json scene_at). Per arm: window length, frames, median / mean frame time,
share over 35 / 50 ms; the whole scored run (anchor .. last present) for the record. Per pair: on - off for each,
and over all pairs the mean difference with its standard error (sd / sqrt(n)).
Draws a frame (the log's per-second "N draws/frame" line) compared between the arms by time since the anchor in
--bin s bins: inside the window (both arms still before the last frame) and after it. Reads only.
"""
import os
import re
import statistics as st
import sys
import datetime as dt

sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\r3')
from commonwin import present  # noqa: E402

RX = re.compile(r'^(\S+)Z .*? ([\d.]+) ms/frame \(.*?\), (\d+) draws/frame')
RXP = re.compile(r'^(\S+)Z .*A/B phase (\d+) bits \d+ on \[[^\]]*\]: \d+ frames, mean [\d.]+ ms, median ([\d.]+), p90 [\d.]+, (\d+) draws')


def arm(lab, last, warm):
    bench, rows, anchor = present(lab)
    iv = [((t1 - t0) * 1000, t1, f1) for (f0, t0), (f1, t1) in zip(rows, rows[1:])]
    win = [x for x in iv if x[1] >= anchor + warm and x[2] <= last]
    run = [x for x in iv if x[1] >= anchor]
    t_last = max(x[1] for x in iv if x[2] <= last)  # when the arm passed the last frame
    draws, phases = [], []
    for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
        m = RX.match(ln)
        p = None if m else RXP.match(ln)
        if m or p:
            try:
                t = dt.datetime.fromisoformat((m or p).group(1) + '+00:00').timestamp()
            except ValueError:
                continue
            if m:
                draws.append((t - anchor, int(m.group(3))))
            elif int(p.group(4)) >= 3000:  # I2's runcmp.py: gameplay phases (>= 3000 draws), phase median ms
                phases.append((t, float(p.group(3))))

    def stats(v):
        ms = [x[0] for x in v]
        return dict(n=len(ms), secs=v[-1][1] - v[0][1], med=st.median(ms), mean=st.mean(ms),
                    o35=100 * sum(m > 35 for m in ms) / len(ms), o50=100 * sum(m > 50 for m in ms) / len(ms))
    return dict(win=stats(win), run=stats(run), t_last=t_last - anchor, draws=draws, iv=iv, anchor=anchor,
                phases=phases, stats=stats, end=run[-1][1] - anchor, last_frame=rows[-1][0])


def phase_med(a, hi=None):
    """I2's headline statistic: median of the gameplay phases' medians; hi = only phases ending by anchor+hi s."""
    v = [m for t, m in a['phases'] if hi is None or t - a['anchor'] <= hi]
    return (st.median(v) if v else float('nan')), len(v)


def binned(draws, lo, hi, b):
    out = {}
    for t, d in draws:
        if lo <= t < hi:
            out.setdefault(int(t // b), []).append(d)
    return {k: st.median(v) for k, v in out.items()}


def main(argv):
    last = int(argv[argv.index('--last-frame') + 1]) if '--last-frame' in argv else 6500
    warm = float(argv[argv.index('--warm') + 1]) if '--warm' in argv else 20
    b = float(argv[argv.index('--bin') + 1]) if '--bin' in argv else 10
    labs = [a for i, a in enumerate(argv) if not a.startswith('--') and argv[i - 1] not in ('--last-frame', '--warm', '--bin')]
    keys = ('med', 'mean', 'o35', 'o50')
    diffs = {(p, k): [] for p in ('win', 'tim', 'run') for k in keys}
    pdiffs = {'run': [], 'win': [], 'tim': []}
    for off, on in zip(labs[0::2], labs[1::2]):
        A, B = arm(off, last, warm), arm(on, last, warm)
        common_hi = min(A['t_last'], B['t_last'])
        for X in (A, B):
            X['tim'] = X['stats']([x for x in X['iv'] if x[1] >= X['anchor'] + warm and x[1] - X['anchor'] <= common_hi])
        print(f'\n== pair {off} / {on}')
        ph = {}
        for part, hiA, hiB in (('run', None, None), ('win', A['t_last'], B['t_last']), ('tim', common_hi, common_hi)):
            (a, na), (c, nc) = phase_med(A, hiA), phase_med(B, hiB)
            ph[part] = f'{a:.1f} -> {c:.1f} ({c - a:+.1f}; {na}/{nc} phases)'
            pdiffs[part].append(c - a)
        print(f'  I2 headline statistic (median of gameplay-phase medians, >= 3000 draws): whole run {ph["run"]}; '
              f'phases ending by each arm\'s frame {last}: {ph["win"]}; ending by anchor+{common_hi:.0f} s: {ph["tim"]}')
        for part, name in (('win', f'R3 cut by title frame (anchor+{warm:.0f} s .. each arm\'s frame {last})'),
                           ('tim', f'common game time (anchor+{warm:.0f} s .. anchor+{common_hi:.0f} s, the faster arm\'s frame {last})'),
                           ('run', 'whole scored run (record only)')):
            a, c = A[part], B[part]
            print(f'  {name}: off {a["secs"]:.0f} s {a["n"]} frames, on {c["secs"]:.0f} s {c["n"]} frames')
            print(f'    median {a["med"]:.2f} -> {c["med"]:.2f} ({c["med"] - a["med"]:+.2f}); mean {a["mean"]:.2f} -> {c["mean"]:.2f} '
                  f'({c["mean"] - a["mean"]:+.2f}); over 35 ms {a["o35"]:.1f} -> {c["o35"]:.1f} %; over 50 ms {a["o50"]:.2f} -> {c["o50"]:.2f} %')
            for k in keys:
                diffs[(part, k)].append(c[k] - a[k])
        # draws a frame by time since the anchor
        print(f'  frame {last} passed at anchor+{A["t_last"]:.0f} s (off) / +{B["t_last"]:.0f} s (on); runs end +{A["end"]:.0f} / +{B["end"]:.0f} s '
              f'(last title frame {A["last_frame"]} / {B["last_frame"]})')
        for lo, hi, what in ((warm, common_hi, 'inside the common time'),
                             (common_hi, max(A['t_last'], B['t_last']), 'between the arms\' frame-6500 moments'),
                             (max(A['t_last'], B['t_last']), 1e9, 'after it (both arms past the frame)')):
            x, y = binned(A['draws'], lo, hi, b), binned(B['draws'], lo, hi, b)
            ks = sorted(set(x) & set(y))
            if not ks:
                print(f'  draws {what}: no common bins')
                continue
            rel = [abs(y[k] - x[k]) / x[k] * 100 for k in ks]
            print(f'  draws a frame {what} ({len(ks)} bins of {b:.0f} s): off median {st.median([x[k] for k in ks]):.0f}, on {st.median([y[k] for k in ks]):.0f}; '
                  f'|on-off|/off per bin median {st.median(rel):.1f} %, max {max(rel):.1f} %')
            print('    ' + ' '.join(f'+{int(k * b)}:{x[k]:.0f}/{y[k]:.0f}' for k in ks))
    n = len(labs) // 2
    print(f'\n== together ({n} pairs): mean of per-pair on - off, se = sd/sqrt(n)')
    for part in ('run', 'win', 'tim'):
        v = pdiffs[part]
        se = st.stdev(v) / len(v) ** 0.5 if len(v) > 1 else float('nan')
        print(f'  I2 statistic, {part}: {st.mean(v):+.2f} (se {se:.2f}) [{", ".join(f"{d:+.1f}" for d in v)}]')
    for part in ('win', 'tim', 'run'):
        s = []
        for k in keys:
            v = diffs[(part, k)]
            se = st.stdev(v) / len(v) ** 0.5 if len(v) > 1 else float('nan')
            s.append(f'{k} {st.mean(v):+.2f} (se {se:.2f}) [{", ".join(f"{d:+.2f}" for d in v)}]')
        print(f'  {part}: ' + '; '.join(s))


if __name__ == '__main__':
    main(sys.argv[1:])
