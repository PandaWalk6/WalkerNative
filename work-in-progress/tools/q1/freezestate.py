"""(Engineer Q1) freezestate.py <label> [--min-ms 700]: for every present gap of at least --min-ms after the scored start,
the game's threads' scheduler states in the run-state samples (runstate.py) inside the gap: per group, and the
threads whose state was not their usual one. Clock: the present trace's QPC (same counter as the samples). Reads only.
"""
import collections
import csv
import datetime as dt
import glob
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from joinstate import code_name, group  # noqa: E402

RUNS = r'E:\crash\victory-scarlett-5080-runs'


def main():
    label = sys.argv[1]
    mn = float(sys.argv[sys.argv.index('--min-ms') + 1]) if '--min-ms' in sys.argv else 700.0
    here = os.path.dirname(os.path.abspath(__file__))
    z = np.load(os.path.join(here, f'runstate-{label}.npz'))
    bench = os.path.join(RUNS, 'bench-' + label)
    pid = open(os.path.join(bench, 'game.pid'), encoding='utf-8-sig').read().strip()
    res = json.load(open(os.path.join(bench, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    made = os.path.getctime(bench)
    best = None
    for p in glob.glob(os.path.join(RUNS, 'frame-meter', f'native-present-{pid}-*.csv')):
        s = int(os.path.basename(p).rsplit('-', 1)[1].split('.')[0]) / 1e9
        if s >= made - 30 and (best is None or s < best[0]):
            best = (s, p)
    start, path = best
    qs, f = [], None
    with open(path, newline='') as fh:
        rd = csv.reader(fh)
        next(rd, None)
        for row in rd:
            if len(row) >= 6:
                qs.append(int(row[4]))
                f = float(row[5])
    qs = np.array(qs)
    utc = start + (qs - qs[0]) / f
    Q, S = z['qpc'], z['states']
    names = [str(n) for n in z['names']]
    g = [group(n) or 'title' for n in names]
    usual = []
    for c in range(S.shape[1]):
        v = S[:, c][S[:, c] != 0xFFFF]
        usual.append(code_name(collections.Counter(v.tolist()).most_common(1)[0][0]) if len(v) else '-')
    for k in range(1, len(qs)):
        ms = (qs[k] - qs[k - 1]) * 1000.0 / f
        if ms < mn or utc[k] < anchor:
            continue
        i0, i1 = np.searchsorted(Q, qs[k - 1], 'left'), np.searchsorted(Q, qs[k], 'right')
        a_ = dt.datetime.fromtimestamp(utc[k - 1], dt.timezone.utc).strftime('%H:%M:%S.%f')[:-3]
        print(f'\n== gap {ms:.0f} ms from {a_} UTC (+{utc[k - 1] - anchor:.0f} s after the scored start): {i1 - i0} samples')
        if i1 <= i0:
            continue
        sub = S[i0:i1]
        per = collections.defaultdict(collections.Counter)
        for c in range(S.shape[1]):
            for v in sub[:, c].tolist():
                if v != 0xFFFF:
                    per[g[c]][code_name(v)] += 1
        for gg in sorted(per):
            tot = sum(per[gg].values())
            print(f'  {gg}: ' + ', '.join(f'{k} {100 * v / tot:.0f} %' for k, v in per[gg].most_common(5)))
        print('  threads not in their usual state for most of the gap:')
        for c in range(S.shape[1]):
            v = [x for x in sub[:, c].tolist() if x != 0xFFFF]
            if not v:
                continue
            top, cnt = collections.Counter(code_name(x) for x in v).most_common(1)[0]
            if top != usual[c] and cnt >= len(v) / 2:
                print(f'    {int(z["tids"][c])} "{names[c]}" ({g[c]}): {top} in {cnt} of {len(v)} (usually {usual[c]})')


if __name__ == '__main__':
    main()
