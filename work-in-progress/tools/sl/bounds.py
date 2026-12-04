"""bounds.py <attr json> (engineer S1): upper bounds of the design options on the warm frames of one run, from
lineattr.py's rows. Each option takes off a frame only the part of the frame it removes, assuming nothing else
grows (an UPPER bound: a wait removed can come back as the next wait). Frames with a pipeline made or drops begun are
left out (another engineer's)."""
import json
import sys

import numpy as np

d = json.load(open(sys.argv[1]))
rows = [r for r in d['rows'] if not (r['flags']['made'] or r['flags']['dropped'])]


def tr(r, k):
    return r['tr_split'].get(k, 0.0)


def biggest_piece(r):
    t = r.get('top')
    return max((p[1] for p in t['pieces_t']), default=0.0) if t else 0.0


opts = {
    'none': lambda r: 0.0,
    'A: no wait queued for a thread': lambda r: tr(r, 'queued for a translating thread'),
    'B: lists without a piece over 20 ms translated twice as fast (split in 2)': lambda r: 0.5 * (tr(r, 'translating, on a processor') + tr(r, 'translating, off a processor')) if biggest_piece(r) <= 20 else 0.0,
    'D: the time in pieces over 20 ms gone': lambda r: (tr(r, 'translating, on a processor') + tr(r, 'translating, off a processor')) if biggest_piece(r) > 20 else 0.0,
    'F: the once-a-second meter off the submitting thread': lambda r: r['stages'].get('the frame meter', 0.0),
    'A+D': lambda r: tr(r, 'queued for a translating thread') + ((tr(r, 'translating, on a processor') + tr(r, 'translating, off a processor')) if biggest_piece(r) > 20 else 0.0),
    'A+D+F': lambda r: tr(r, 'queued for a translating thread') + ((tr(r, 'translating, on a processor') + tr(r, 'translating, off a processor')) if biggest_piece(r) > 20 else 0.0) + r['stages'].get('the frame meter', 0.0),
    'all translation waits gone': lambda r: r['idle'].get('translate', 0.0),
}
print(f'{d.get("label")}: {len(rows)} warm frames without a pipeline made')
print(f'{"option":78} {"p99":>6} {">35%":>7} {">50%":>7} {">100%":>7} {">50 n":>6} {">100 n":>6} {"longest":>7}')
for name, f in opts.items():
    v = np.array([max(r['dur'] - f(r), min(r['dur'], 33.3)) for r in rows])
    print(f'{name:78} {np.percentile(v, 99):6.1f} {100 * (v > 35).mean():7.2f} {100 * (v > 50).mean():7.2f} {100 * (v > 100).mean():7.3f} '
          f'{int((v > 50).sum()):6d} {int((v > 100).sum()):6d} {v.max():7.0f}')
