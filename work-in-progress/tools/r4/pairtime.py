"""pairtime.py <off> <on> [<off> <on> ...] [--last-frame 6500] [--warm 20] (engineer R4)

Whole-run timing pairs on S prison, cut two ways, with every figure the lead asks for:
- TIME (the clean cut, engineer I4's correction, integration.md I4.1): both arms from the scored start + --warm s to
  the SAME second after the scored start, the moment the faster arm passes title frame --last-frame. Before that
  frame the scene runs on real time, so both arms play the same content in that window.
- FRAME (R3's commonwin.py cut, for the record): each arm to its own frame --last-frame.
Per arm and cut: seconds, frames, median, mean, p95, p99, over 35 / 50 ms, steady (within 2 ms of the median),
hitches over 100 ms, longest, gaps over 500 ms; from cpu-samples.csv (r3\\cpusample.py) over the same seconds: the
game's processors busy and processor-ms a frame (busy x mean frame ms), the machine's of 16; the medians of the log's
5-s THIN line (translation threads, ms a frame) and the submit-preparing thread ("that thread worked") in the window.
Frame times, cut and percentiles are computed as in r3\\commonwin.py (its present() is imported); I4's cwpairs.py gives
the same TIME-cut median / mean / shares. Then on - off over all pairs: mean and standard error (sd / sqrt(n)). Reads only.
"""
import datetime as dt
import os
import re
import statistics as st
import sys

sys.path.insert(0, r'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\r3')
from commonwin import present, pct  # noqa: E402

KEYS = ('med', 'mean', 'p95', 'p99', 'o35', 'o50', 'steady', 'hitch', 'longest', 'gaps', 'busy', 'pms', 'machine', 'thin', 'sub',
        'outside', 'budget')


def arm(lab, last):
    bench, rows, anchor = present(lab)
    iv = [((t1 - t0) * 1000, t1, f1) for (f0, t0), (f1, t1) in zip(rows, rows[1:])]
    t_last = max(x[1] for x in iv if x[2] <= last) - anchor
    cs = []
    p = os.path.join(bench, 'cpu-samples.csv')
    if os.path.exists(p):
        cs = [l.strip().split(',') for l in open(p)][1:]
        cs = [(float(t), float(g), float(i), int(n)) for t, g, i, n in cs]
    lines, budgets = [], []
    for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
        budget = "changed the budget of the card's memory" in ln
        if 'VICTORY_THIN' not in ln and 'that thread worked' not in ln and not budget:
            continue
        m = re.match(r'(\S+)Z', ln)
        try:
            t = dt.datetime.fromisoformat(m.group(1) + '+00:00').timestamp()
        except (ValueError, AttributeError):
            continue
        x = re.search(r'\(VICTORY_THIN\): \d+ in ([\d.]+) ms', ln)
        y = re.search(r'submissions prepared by a thread of ours, per frame .*? that thread worked ([\d.]+) ms', ln)
        if budget:
            budgets.append(t)
        else:
            lines.append((t, float(x.group(1)) if x else None, float(y.group(1)) if y else None))
    return dict(lab=lab, iv=iv, anchor=anchor, t_last=t_last, cs=cs, lines=lines, budgets=budgets)


def figures(A, sel):
    v = [x for x in A['iv'] if sel(x)]
    ms = [x[0] for x in v]
    t_from, t_to = v[0][1], v[-1][1]
    med = st.median(ms)
    d = dict(secs=t_to - t_from, n=len(ms), med=med, mean=st.mean(ms), p95=pct(ms, 95), p99=pct(ms, 99),
             o35=100 * sum(m > 35 for m in ms) / len(ms), o50=100 * sum(m > 50 for m in ms) / len(ms),
             steady=100 * sum(abs(m - med) <= 2 for m in ms) / len(ms), hitch=sum(m > 100 for m in ms),
             longest=max(ms), gaps=sum(m > 500 for m in ms))
    w = [r for r in A['cs'] if t_from <= r[0] <= t_to]
    if len(w) > 1:
        d['busy'] = (w[-1][1] - w[0][1]) / (w[-1][0] - w[0][0])
        d['pms'] = d['busy'] * d['mean']
        d['machine'] = w[0][3] - (w[-1][2] - w[0][2]) / (w[-1][0] - w[0][0])
    else:
        d['busy'] = d['pms'] = d['machine'] = float('nan')
    thin = [x for t, x, y in A['lines'] if x is not None and t_from <= t <= t_to]
    sub = [y for t, x, y in A['lines'] if y is not None and t_from <= t <= t_to]
    d['thin'] = st.median(thin) if thin else float('nan')
    d['sub'] = st.median(sub) if sub else float('nan')
    # The lead's rule (11:35): the other processes' load (the machine less the game) and the card-budget changes.
    d['outside'] = d['machine'] - d['busy']
    d['budget'] = sum(t_from <= t <= t_to for t in A['budgets'])
    return d


def show(name, a, c):
    print(f'  {name}')
    print(f'    off {a["secs"]:.0f} s / {a["n"]} frames; on {c["secs"]:.0f} s / {c["n"]} frames')
    f = lambda k, fmt: f'{fmt.format(a[k])} -> {fmt.format(c[k])}'
    print(f'    median {f("med", "{:.1f}")}; mean {f("mean", "{:.2f}")}; p95 {f("p95", "{:.1f}")}; p99 {f("p99", "{:.1f}")}; '
          f'over 35 ms {f("o35", "{:.1f}")} %; over 50 ms {f("o50", "{:.2f}")} %; steady {f("steady", "{:.1f}")} %')
    print(f'    hitches over 100 ms {f("hitch", "{}")}; longest {f("longest", "{:.0f}")} ms; gaps over 500 ms {f("gaps", "{}")}')
    print(f'    the game {f("busy", "{:.2f}")} processors ({f("pms", "{:.0f}")} processor-ms a frame); the machine {f("machine", "{:.2f}")} of 16; '
          f'THIN {f("thin", "{:.1f}")} ms a frame; submit thread {f("sub", "{:.1f}")} ms a frame')
    ok = abs(c['outside'] - a['outside']) < 0.5 and a['budget'] <= 2 and c['budget'] <= 2
    print(f'    outside load (machine less game) {f("outside", "{:.2f}")} processors; card-budget changes {f("budget", "{}")}; '
          f'counts for PACING (outside differs < 0.5, budget changes <= 2 per arm): {"YES" if ok else "NO"}')


def main(argv):
    last = int(argv[argv.index('--last-frame') + 1]) if '--last-frame' in argv else 6500
    warm = float(argv[argv.index('--warm') + 1]) if '--warm' in argv else 20
    labs = [a for i, a in enumerate(argv) if not a.startswith('--') and (i == 0 or argv[i - 1] not in ('--last-frame', '--warm'))]
    diffs = {(cut, k): [] for cut in ('time', 'frame') for k in KEYS}
    for off, on in zip(labs[0::2], labs[1::2]):
        A, B = arm(off, last), arm(on, last)
        hi = min(A['t_last'], B['t_last'])
        print(f'\n== {off} / {on}: frame {last} passed at scored start + {A["t_last"]:.0f} s (off) / + {B["t_last"]:.0f} s (on)')
        cuts = {
            'time': [figures(X, lambda x, X=X: X['anchor'] + warm <= x[1] <= X['anchor'] + hi) for X in (A, B)],
            'frame': [figures(X, lambda x, X=X: x[1] >= X['anchor'] + warm and x[2] <= last) for X in (A, B)],
        }
        show(f'TIME cut (clean): scored start + {warm:.0f} s .. + {hi:.0f} s in both arms', *cuts['time'])
        show(f'FRAME cut (R3): scored start + {warm:.0f} s .. each arm\'s title frame {last}', *cuts['frame'])
        for cut, (a, c) in cuts.items():
            for k in KEYS:
                diffs[(cut, k)].append(c[k] - a[k])
    n = len(labs) // 2
    print(f'\n== on - off over {n} pair(s): mean (se = sd / sqrt(n)) [per pair]')
    for cut in ('time', 'frame'):
        print(f'  {cut.upper()} cut:')
        for k in KEYS:
            v = diffs[(cut, k)]
            se = st.stdev(v) / len(v) ** 0.5 if len(v) > 1 else float('nan')
            print(f'    {k:8s} {st.mean(v):+8.2f} (se {se:.2f}) [{", ".join(f"{x:+.2f}" for x in v)}]')


if __name__ == '__main__':
    main(sys.argv[1:])
