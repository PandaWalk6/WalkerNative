"""(K6) pairdiff.py: two runs of the same replay, captures matched by picture (not by frame number), then differences.

  python pairdiff.py <labelA> <labelB> <lo> <hi> [--reach 60] [--maps out_dir --top 8]

Replays drift: the same frame number can show another moment in a run of another speed. For each capture f of A in
lo..hi, the capture g of B within f +- reach whose 160x90 grey thumbnail is closest (mean |difference|) is its match.
Prints per pair: f, g, offset, thumbnail distance, full-size mean |difference| (0-255) and the share of pixels whose
largest channel differs by more than 40. A pair whose thumbnail distance is small is the same moment and camera: its
remaining full-size differences are what the builds draw differently (textures), not motion.
--maps: for the --top pairs with the most >40 pixels among the well-matched half, writes A | B | |A-B| x4 at half size.
"""
import sys, os, re
import numpy as np
from PIL import Image

R = 'E:/crash/victory-scarlett-5080-runs/'


def frames(label):
    d = R + 'captures-%s/' % label
    return {int(m.group(1)): d + f for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m}


def thumb(p):
    return np.asarray(Image.open(p).convert('L').resize((160, 90), Image.BILINEAR)).astype(np.float32)


def main():
    a = sys.argv[1:]
    la, lb, lo, hi = a[0], a[1], int(a[2]), int(a[3])
    reach = int(a[a.index('--reach') + 1]) if '--reach' in a else 60
    maps = a[a.index('--maps') + 1] if '--maps' in a else None
    top = int(a[a.index('--top') + 1]) if '--top' in a else 8
    A, B = frames(la), frames(lb)
    fa = [f for f in sorted(A) if lo <= f <= hi]
    tb = {}
    rows = []
    for f in fa:
        ta = thumb(A[f])
        best = None
        for g in sorted(B):
            if abs(g - f) <= reach:
                if g not in tb:
                    tb[g] = thumb(B[g])
                d = float(np.abs(ta - tb[g]).mean())
                if best is None or d < best[1]:
                    best = (g, d)
        if best is None:
            continue
        g, td = best
        x = np.asarray(Image.open(A[f]).convert('RGB')).astype(np.int16)
        y = np.asarray(Image.open(B[g]).convert('RGB')).astype(np.int16)
        if x.shape != y.shape:
            continue
        dd = np.abs(x - y)
        big = 100.0 * (dd.max(axis=2) > 40).mean()
        rows.append((f, g, td, float(dd.mean()), big))
        print('%5d -> %5d  offset %+4d  thumb %5.2f  mean %5.2f  >40 %5.2f %%' % (f, g, g - f, td, dd.mean(), big))
    if not rows:
        return
    tds = sorted(r[2] for r in rows)
    med = tds[len(tds) // 2]
    good = [r for r in rows if r[2] <= med]
    offs = [r[1] - r[0] for r in rows]
    print('pairs %d; offset median %+d (min %+d max %+d); thumb distance median %.2f; well-matched half: mean >40 %.2f %%, '
          'max %.2f %% at %d' % (len(rows), int(np.median(offs)), min(offs), max(offs), med,
                                 np.mean([r[4] for r in good]), max(r[4] for r in good), max(good, key=lambda r: r[4])[0]))
    if maps:
        os.makedirs(maps, exist_ok=True)
        for f, g, td, mean, big in sorted(good, key=lambda r: -r[4])[:top]:
            x, y = Image.open(A[f]).convert('RGB'), Image.open(B[g]).convert('RGB')
            w, h = x.size[0] // 2, x.size[1] // 2
            d = np.clip(np.abs(np.asarray(x).astype(np.int16) - np.asarray(y).astype(np.int16)) * 4, 0, 255).astype(np.uint8)
            out = Image.new('RGB', (w * 3, h))
            out.paste(x.resize((w, h)), (0, 0))
            out.paste(y.resize((w, h)), (w, 0))
            out.paste(Image.fromarray(d).resize((w, h)), (2 * w, 0))
            out.save(os.path.join(maps, 'pair-%05d-%05d.png' % (f, g)))
        print('maps in', maps)


if __name__ == '__main__':
    main()
