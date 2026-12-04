"""settle_s.py (engineer V1): what VICTORY_CARD_KEPT_SETTLE would have changed in a finished run, from existing lines.

    python settle_s.py <label>

For each 5 s housekeeping line after scene_at: the room rule's net, the room kept for things not made (housekeeping
net less the page line's net at the same raw use), and net without it; the room rule's marks (88 % let go, 85 % down
to); the sweeps that ran (let go in the last 5 s) and whether net without the kept room was over 88 % then.
Reads only.
"""
import datetime as dt
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cardmem  # noqa: E402


def main(argv):
    label = argv[0]
    rec = cardmem.parse(label)
    res = json.load(open(os.path.join(cardmem.RUNS, 'bench-' + label, 'result.json'), encoding='utf-8-sig'))
    anchor = dt.datetime.strptime(res['scene_at'], '%m/%d/%Y %H:%M:%S %z').timestamp()
    rows = []
    for t, hk in rec['hk']:
        if t < anchor:
            continue
        p = cardmem.nearest(rec['pagesnet'], t, 1.5)
        if p is None or abs(p[0] - hk[1]) > 64:
            continue
        net, raw, budget = hk[0], hk[1], hk[2]
        kept = net - p[1]
        rows.append((t - anchor, budget, raw, net, kept, net - kept, hk[7]))
    if not rows:
        raise SystemExit('no pairs')
    top = max(rows, key=lambda r: r[3] / r[1])
    top_wo = max(rows, key=lambda r: r[5] / r[1])
    print(f'{label}: {len(rows)} warm lines; kept median {sorted(r[4] for r in rows)[len(rows) // 2]} MB')
    print(f'  highest net {100 * top[3] / top[1]:.1f} % (at +{top[0]:.0f} s, kept {top[4]} MB); highest net without the kept room '
          f'{100 * top_wo[5] / top_wo[1]:.1f} % (88 % = the room rule)')
    sw = [r for r in rows if r[6] > 0]
    print(f'  sweeps in the warm part: {len(sw)}, {sum(r[6] for r in sw)} MB let go; at them net without the kept room: ' +
          ', '.join(f'{100 * r[5] / r[1]:.1f} %' for r in sw))
    print(f'  raw at most {100 * max(r[2] / r[1] for r in rows):.1f} % of the budget')


if __name__ == '__main__':
    main(sys.argv[1:])
