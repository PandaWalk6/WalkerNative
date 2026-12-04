"""(K6) medmap.py: what two runs draw differently in a STILL shot, with moving people taken out by a per-pixel median.

  python medmap.py <labelA> <labelB> <lo> <hi> <out_prefix> [--blocks 12]

For the captures of lo..hi present in both runs: per-pixel median over time of each run (full size, in strips), then
  diff  = largest channel |medA - medB|
  floor = the same between the even- and odd-numbered halves of run A alone (what the median leaves of motion)
Prints the share of pixels over 20 and over 40 for diff and floor, and the --blocks 64x64 tiles with the most pixels
over 40 in diff (x0,y0 of each, with their floor count). Writes <out_prefix>-diff.png (diff x4, half size) and
<out_prefix>-medA.png / -medB.png (the medians, full size) for crops.
"""
import sys, os, re
import numpy as np
from PIL import Image

R = 'E:/crash/victory-scarlett-5080-runs/'


def frames(label):
    d = R + 'captures-%s/' % label
    return {int(m.group(1)): d + f for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m}


def median(paths, y0, y1):
    return np.median(np.stack([np.asarray(Image.open(p).convert('RGB'))[y0:y1] for p in paths]), axis=0).astype(np.int16)


def main():
    a = sys.argv[1:]
    la, lb, lo, hi, out = a[0], a[1], int(a[2]), int(a[3]), a[4]
    nb = int(a[a.index('--blocks') + 1]) if '--blocks' in a else 12
    A, B = frames(la), frames(lb)
    fs = sorted(f for f in set(A) & set(B) if lo <= f <= hi)
    W, H = Image.open(A[fs[0]]).size
    even, odd = fs[0::2], fs[1::2]
    mA, mB, dif, flo = [], [], [], []
    for y0 in range(0, H, 120):
        y1 = min(H, y0 + 120)
        a_ = median([A[f] for f in fs], y0, y1)
        b_ = median([B[f] for f in fs], y0, y1)
        e_ = median([A[f] for f in even], y0, y1)
        o_ = median([A[f] for f in odd], y0, y1)
        mA.append(a_); mB.append(b_)
        dif.append(np.abs(a_ - b_).max(axis=2)); flo.append(np.abs(e_ - o_).max(axis=2))
    mA, mB, dif, flo = np.concatenate(mA), np.concatenate(mB), np.concatenate(dif), np.concatenate(flo)
    print('%s vs %s, %d-%d, %d captures in both, %dx%d' % (la, lb, lo, hi, len(fs), W, H))
    for name, m in (('diff (A vs B)', dif), ('floor (A even vs A odd)', flo)):
        print('  %-24s >20: %6.3f %%   >40: %6.3f %%   mean %.2f' % (name, 100.0 * (m > 20).mean(), 100.0 * (m > 40).mean(), m.mean()))
    t = 64
    tiles = []
    for y in range(0, H - t + 1, t):
        for x in range(0, W - t + 1, t):
            tiles.append(((dif[y:y + t, x:x + t] > 40).sum(), (flo[y:y + t, x:x + t] > 40).sum(), x, y))
    tiles.sort(reverse=True)
    print('  tiles (64x64) with most diff>40 pixels: x,y diff/floor')
    print('   ' + '  '.join('%d,%d %d/%d' % (x, y, d, f) for d, f, x, y in tiles[:nb]))
    Image.fromarray(np.clip(dif * 4, 0, 255).astype(np.uint8)).resize((W // 2, H // 2)).save(out + '-diff.png')
    Image.fromarray(mA.astype(np.uint8)).save(out + '-medA.png')
    Image.fromarray(mB.astype(np.uint8)).save(out + '-medB.png')
    print('  wrote', out + '-diff.png, -medA.png, -medB.png')


if __name__ == '__main__':
    main()
