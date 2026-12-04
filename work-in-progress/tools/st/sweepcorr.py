"""sweepcorr.py <label> [--skip S]   (ST1, 2026-12-03; reads only)

Do the room rule's sweeps (resource housekeeping: "room rule let go N (M MB) in K sweeps") and the system's budget
changes go with the long frames? The run is cut at its resource-housekeeping lines (about 5 s each); for each window:
whether a room sweep ran in it, the budget changes in it, uploads made again, and from the present trace its longest
frame and frames over 150 / 100 ms. Then the long frames' share in windows with a sweep against those without.
"""
import bisect
import re
import sys

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

RX = re.compile(r'let go for room (\d+) MB \((\d+) MB in the last 5 s\), made again (\d+) MB \((\d+) MB in the last 5 s\).*?room rule let go (\d+) \((\d+) MB\) in (\d+) sweeps')
BUD = re.compile(r'the system changed the budget of the card\'s memory from (\d+) MB to (\d+) MB')


def main(argv):
    label = argv[0]
    skip = float(argv[argv.index('--skip') + 1]) if '--skip' in argv else 46.0
    start, times, _ = su.presents(label)
    ft = [t - start for t in times]
    hk = []
    bud = []
    with open('E:/crash/victory-scarlett-5080-runs/bench-%s/stderr.log' % label, encoding='utf-8', errors='replace') as fh:
        for line in fh:
            if 'room rule let go' in line:
                m = RX.search(line)
                if m:
                    hk.append((su.logtime(line) - start, int(m.group(2)), int(m.group(4)), int(m.group(7))))
            elif 'changed the budget' in line:
                m = BUD.search(line)
                if m:
                    bud.append((su.logtime(line) - start, int(m.group(2)) - int(m.group(1))))
    bt = [b[0] for b in bud]
    rows = []
    for (t0, _, _, s0), (t1, room, again, s1) in zip(hk, hk[1:]):
        if t0 < skip:
            continue
        i0, i1 = bisect.bisect_right(ft, t0), bisect.bisect_right(ft, t1)
        iv = [(ft[i] - ft[i - 1]) * 1000 for i in range(max(1, i0), i1)]
        k0, k1 = bisect.bisect_right(bt, t0), bisect.bisect_right(bt, t1)
        bc = bud[k0:k1]
        rows.append(dict(t0=t0, t1=t1, sweep=s1 - s0, room=room, again=again, longest=max(iv) if iv else 0,
                         n150=sum(1 for v in iv if v > 150), n100=sum(1 for v in iv if v > 100), n=len(iv),
                         budget=sum(1 for b in bc if b[1] < 0), budget_up=sum(1 for b in bc if b[1] > 0)))
    for r in rows:
        flag = ('SWEEP ' if r['sweep'] else '      ') + ('BUDGET-%d ' % r['budget'] if r['budget'] else '         ')
        print('%6.1f-%6.1f %s room %4d MB again %4d MB  longest %4.0f  >150 %2d  >100 %2d' % (
            r['t0'], r['t1'], flag, r['room'], r['again'], r['longest'], r['n150'], r['n100']))

    def summ(sel, name):
        if not sel:
            print(f'{name}: none')
            return
        n = sum(r['n'] for r in sel)
        print(f'{name}: {len(sel)} windows, {n} frames; frames over 150 ms {sum(r["n150"] for r in sel)} ({100 * sum(r["n150"] for r in sel) / n:.2f} %), '
              f'over 100 ms {sum(r["n100"] for r in sel)} ({100 * sum(r["n100"] for r in sel) / n:.2f} %); windows with a frame over 200 ms: '
              f'{sum(1 for r in sel if r["longest"] > 200)}; median longest {sorted(r["longest"] for r in sel)[len(sel) // 2]:.0f} ms')
    print()
    summ([r for r in rows if r['sweep']], 'windows WITH a room sweep')
    summ([r for r in rows if not r['sweep']], 'windows without one')
    summ([r for r in rows if r['budget']], 'windows WITH a budget cut')
    summ([r for r in rows if not r['budget']], 'windows without one')
    summ([r for r in rows if r['again'] >= 50], 'windows with >= 50 MB made again')
    summ([r for r in rows if r['again'] < 50], 'windows with < 50 MB made again')


if __name__ == '__main__':
    main(sys.argv[1:])
