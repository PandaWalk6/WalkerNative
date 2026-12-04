"""dl-sheet.py (engineer DL1): side-by-side crops of full-size captures, DLSS on against off, for the lead's picture
verdict. Reads the PNGs; writes one sheet.

    python -I dl-sheet.py <on folder> <off folder> <out.png> name:frame:cx,cy,w,h [...]

Regions are fractions of the frame (centre x, centre y, width, height), so they cover the same part of the picture at
both output sizes. Each row: the DLSS-on crop at 1:1 | the off crop scaled to the on output's size (what a monitor of
that size shows of the larger output, area-averaged) | the off crop at its own 1:1. A label above each row.
"""
import sys

import cv2
import numpy as np


def crop(img, cx, cy, w, h):
    H, W = img.shape[:2]
    x0, y0 = int((cx - w / 2) * W), int((cy - h / 2) * H)
    x1, y1 = int((cx + w / 2) * W), int((cy + h / 2) * H)
    x0, y0, x1, y1 = max(0, x0), max(0, y0), min(W, x1), min(H, y1)
    return img[y0:y1, x0:x1]


def label(text, width):
    bar = np.full((28, width, 3), 32, np.uint8)
    cv2.putText(bar, text, (6, 20), cv2.FONT_HERSHEY_SIMPLEX, 0.55, (230, 230, 230), 1, cv2.LINE_AA)
    return bar


def main():
    on_dir, off_dir, out = sys.argv[1:4]
    rows = []
    for spec in sys.argv[4:]:
        name, frame, box = spec.split(':')
        cx, cy, w, h = (float(v) for v in box.split(','))
        on = cv2.imread(f'{on_dir}/frame-{frame}.png')
        off = cv2.imread(f'{off_dir}/frame-{frame}.png')
        if on is None or off is None:
            print(f'{name}: frame {frame} missing in one folder; skipped')
            continue
        a = crop(on, cx, cy, w, h)
        scaled = cv2.resize(off, (on.shape[1], on.shape[0]), interpolation=cv2.INTER_AREA)
        b = crop(scaled, cx, cy, w, h)
        c = crop(off, cx, cy, w, h)
        height = max(a.shape[0], b.shape[0], c.shape[0])
        pad = lambda m: cv2.copyMakeBorder(m, 0, height - m.shape[0], 0, 8, cv2.BORDER_CONSTANT, value=(0, 0, 0))
        row = np.hstack([pad(a), pad(b), pad(c)])
        text = (f'{name}, frame {frame}: DLSS on {on.shape[1]}x{on.shape[0]} 1:1 | off scaled to {on.shape[1]}x{on.shape[0]} '
                f'| off {off.shape[1]}x{off.shape[0]} 1:1')
        rows.append(np.vstack([label(text, row.shape[1]), row]))
    if not rows:
        sys.exit('no rows')
    width = max(r.shape[1] for r in rows)
    sheet = np.vstack([cv2.copyMakeBorder(r, 0, 6, 0, width - r.shape[1], cv2.BORDER_CONSTANT, value=(0, 0, 0)) for r in rows])
    cv2.imwrite(out, sheet)
    print(f'{out}: {sheet.shape[1]}x{sheet.shape[0]}, {len(rows)} rows')


if __name__ == '__main__':
    main()
