"""(Engineer M1) pairs.py [--skip S] <label> <label> ...: whole-run arms read on the same seconds (Q1's pair rule).

Window: from the latest scored start of the arms + --skip (30) s to the shortest arm's last present, in seconds after
each arm's first present. Per arm: frames, median, mean, p99, p99.9, longest, shares over 35/50/100 ms, hitches,
steady; other processes' load (th\\machine-<label>.txt, minutes 3..last-1); run.ps1's PIPELINES AT PLAY / COLD line;
meter medians in the window: translation threads' ms a frame, LINE_FIRST's recordings waited for, THIN_TIERS' line.
Reads only.
"""
import datetime as dt
import os
import re
import statistics as st
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import pair_m  # noqa: E402  (arm(), pct(), RUNS, TOOLS)


def main():
    args = sys.argv[1:]
    skip = 30.0
    if '--skip' in args:
        i = args.index('--skip')
        skip = float(args[i + 1])
        del args[i:i + 2]
    arms = {a: pair_m.arm(a) for a in args}
    S = int(max(o for _, _, o in arms.values()) + skip) + 1
    E = int(min(r['at'][-1] for r, _, _ in arms.values()))
    print(f'common window: {S} .. {E} s after each arm\'s first present ({E - S} s)')
    for label, (r, start, off) in arms.items():
        iv = [v for v, t in zip(r['iv'], r['at']) if S <= t <= E]
        n = len(iv)
        med = st.median(iv)
        hit = sum(v > 100 for v in iv)
        print(f'\n== {label}: {n} frames; median {med:.1f}, mean {st.mean(iv):.1f}, p99 {pair_m.pct(iv, 99):.1f}, '
              f'p99.9 {pair_m.pct(iv, 99.9):.1f}, longest {max(iv):.0f}; >35 {100 * sum(v > 35 for v in iv) / n:.2f} %, '
              f'>50 {100 * sum(v > 50 for v in iv) / n:.2f} %, >100 {100 * hit / n:.3f} % ({hit} hitches); '
              f'steady {100 * sum(abs(v - med) <= 2 for v in iv) / n:.1f} %')
        t0, t1 = start + S, start + E
        thin, waited, tiers = [], [], []
        for ln in open(os.path.join(pair_m.RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace'):
            m = re.match(r'(\d+-\d+-\d+T\d+:\d+:[\d.]+)Z', ln)
            if not m:
                continue
            tt = dt.datetime.fromisoformat(m.group(1)[:26]).replace(tzinfo=dt.timezone.utc).timestamp()
            if not (t0 <= tt <= t1):
                continue
            x = re.search(r'\(VICTORY_THIN\): (\d+) in ([\d.]+) ms', ln)
            if x:
                thin.append(float(x.group(2)))
            x = re.search(r'\(VICTORY_LINE_FIRST\) per frame: ([\d.]+) recordings the line waited for', ln)
            if x:
                waited.append(float(x.group(1)))
            x = re.search(r'\(VICTORY_THIN_TIERS\) per frame: ([\d.]+) recordings taken below TIME_CRITICAL, ([\d.]+) taken at it.*?, ([\d.]+) threads raised.*?, ([\d.]+) priority changes', ln)
            if x:
                tiers.append(tuple(float(g) for g in x.groups()))
        line = f'  meters: translation {st.median(thin):.1f} ms a frame (all six); LINE_FIRST waited for {st.median(waited):.1f} recordings a frame'
        if tiers:
            line += '; tiers: ' + ', '.join(f'{st.median(c[i] for c in tiers):.1f}' for i in range(4)) + ' (below / at TC / raised / changes)'
        print(line)
        mf = os.path.join(pair_m.TOOLS, 'th', f'machine-{label}.txt')
        if os.path.exists(mf):
            txt = open(mf, encoding='utf-8-sig').read()
            out = [int(x.replace(',', '')) for x in re.findall(r'outside the game ([\d,]+) \(', txt)]
            game = [int(x.replace(',', '')) for x in re.findall(r'; game ([\d,]+) \(', txt)]
            if len(out) > 3:
                print(f'  machine.ps1: outside the game {st.mean(out[2:-1]) / 1000:.2f} processors, the game {st.mean(game[2:-1]) / 1000:.2f}')
        ro = os.path.join(HERE, f'run-{label}.out')
        if os.path.exists(ro):
            for ln in open(ro, encoding='utf-8', errors='replace'):
                if 'PIPELINES AT PLAY' in ln or 'COLD' in ln:
                    print('  ' + ln.strip()[:200])


if __name__ == '__main__':
    main()
