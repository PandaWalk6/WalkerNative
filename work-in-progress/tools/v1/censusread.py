"""censusread.py (engineer V1): the "card room census" lines of a run (VICTORY_CARD_ROOM_CENSUS=1, build cardroom-N).

    python censusread.py <label> [--every N]

Prints the series (every N-th line, default 12 = once a minute): budget, raw, net, kept for copies / targets, heap
free, commit left; then the last line's totals: what the room rule let go (mapped / not mapped / not asked; made again
before), and what came back by MB let go in between (the cache curve, with the share a cache larger by X MB would have
kept), by time, by the let-go copy's mapping, repeats. Reads only.
"""
import os
import re
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))
TS = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)')
HEAD = re.compile(r'budget (\d+) MB, raw (\d+) MB, net (\d+) MB; kept for card copies not made (\d+) MB \(made (\d+) MB, '
                  r'refused (\d+) MB\), kept for targets not made (\d+) MB \(targets (\d+) MB\), our texture heaps\' free '
                  r'space (\d+) MB; the PC\'s commit left (\d+) MB of a limit of (\d+) MB \(host memory pressure (\w+)\)')
PAIR = r'(\d+) (\d+) MB'


def pairs(text, names):
    out = {}
    for n in names:
        m = re.search(re.escape(n) + ' ' + PAIR, text)
        out[n] = (int(m.group(1)), int(m.group(2))) if m else (0, 0)
    return out


def main(argv):
    label = argv[0]
    every = int(argv[argv.index('--every') + 1]) if '--every' in argv else 12
    lines = [l for l in open(os.path.join(RUNS, 'bench-' + label, 'stderr.log'), encoding='utf-8', errors='replace')
             if 'card room census' in l]
    if not lines:
        raise SystemExit(f'{label}: no census line')
    print(f'{label}: {len(lines)} census lines')
    print('time      budget   raw    net  raw%  net%  keptCopies keptTargets targets heapFree commitLeft commitLimit pressure')
    for i, l in enumerate(lines):
        if i % every and i != len(lines) - 1:
            continue
        m = HEAD.search(l)
        t = TS.match(l).group(1)[11:]
        if not m:
            continue
        b, raw, net, kc, made, ref, kt, tg, hf, cl, lim, pr = m.groups()
        b, raw, net = int(b), int(raw), int(net)
        print(f'{t} {b:6d} {raw:6d} {net:6d} {100 * raw / b:5.1f} {100 * net / b:5.1f} {int(kc):10d} {int(kt):11d} '
              f'{int(tg):7d} {int(hf):8d} {int(cl):10d} {int(lim):11d} {pr}')
    last = lines[-1]
    gone = re.search(r'room rule let go since the start: title memory mapped ' + PAIR + r', not mapped ' + PAIR +
                     r', not asked ' + PAIR + r'.*?of them made again before ' + PAIR, last)
    if gone:
        g = [int(x) for x in gone.groups()]
        n, mb = g[0] + g[2] + g[4], g[1] + g[3] + g[5]
        print(f'let go by the room rule: {n} copies {mb} MB; asked: mapped {g[0]} ({g[1]} MB), not mapped {g[2]} ({g[3]} MB); '
              f'made again before {g[6]} ({g[7]} MB)')
    dist_names = ['<128', '<256', '<512', '<1024', '<2048', '<4096', '<8192', '>=8192']
    seg = last.split('by MB the room rule let go in between:')[1].split('; by time')[0] if 'by MB the room' in last else ''
    d = pairs(seg, dist_names)
    tot = [sum(v[0] for v in d.values()), sum(v[1] for v in d.values())]
    print(f'made again after a room let-go: {tot[0]} copies {tot[1]} MB')
    acc = [0, 0]
    for n in dist_names:
        acc[0] += d[n][0]
        acc[1] += d[n][1]
        print(f'  MB let go in between {n:>7}: {d[n][0]:7d} copies {d[n][1]:6d} MB; cumulative {100 * acc[0] / max(1, tot[0]):5.1f} % '
              f'of copies, {100 * acc[1] / max(1, tot[1]):5.1f} % of MB  (kept by a cache larger by that much)')
    seg = last.split('by time in between:')[1].split('; by their')[0] if 'by time in between' in last else ''
    a = pairs(seg, ['<5s', '<10s', '<30s', '<60s', '<120s', '<300s', '>=300s'])
    print('  by time in between: ' + ', '.join(f'{k} {v[0]} ({v[1]} MB)' for k, v in a.items()))
    seg = last.split("by their let-go copy's title memory:")[1] if "by their let-go copy's" in last else ''
    mp = re.search(r'mapped ' + PAIR + r', not mapped ' + PAIR + r', not asked ' + PAIR + r'; whose let-go copy was itself '
                   r'made again ' + PAIR + r'; asks (\d+) in ([\d.]+) ms', seg)
    if mp:
        v = [float(x) for x in mp.groups()]
        print(f'  by their let-go copy: mapped {int(v[0])} ({int(v[1])} MB), not mapped {int(v[2])} ({int(v[3])} MB), not asked '
              f'{int(v[4])}; repeats (let-go copy itself made again) {int(v[6])} ({int(v[7])} MB); asks {int(v[8])} in {v[9]:.1f} ms')
        if gone:
            asked_m, asked_u = g[0], g[2]
            print(f'  come-back rate of asked let-gos: mapped {100 * v[0] / max(1, asked_m):.1f} %, not mapped '
                  f'{100 * v[2] / max(1, asked_u):.1f} %')
    sw = re.search(r'switches: (.*)$', last.strip())
    if sw:
        print('switches:', sw.group(1))


if __name__ == '__main__':
    main(sys.argv[1:])
