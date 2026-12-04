"""(K5) transient.py: shapes that last one captured frame, for shots where the camera moves (door4 needs a still camera).

  python transient.py <label> <lo> <hi> [--min 0.6] [--box x0,y0,x1,y1] [--sheet out.png]

For each capture f with captured neighbours p (before) and n (after) inside lo..hi, at 240x135 (RGB, light blur):
  transient pixels = |f-p| > T and |f-n| > T and |p-n| < T/2     (T = 40 of 255, summed over RGB / 3)
f counts when its largest 4-connected blob of transient pixels covers at least --min % of the box (default 0.6 %).
Steady camera motion moves p and n apart more than either from f, so it does not count; subtitles last many frames.
Thin lines (hair strands) can fall under the threshold: the sheet shows each flagged frame and its mask for eye checks.
Prints per frame: blob %, total transient %, flagged or not.
"""
import sys, os, re
import numpy as np
from PIL import Image, ImageFilter

R = 'E:/crash/victory-scarlett-5080-runs/'
W, H, T = 240, 135, 40


def load(path, box):
    im = Image.open(path).convert('RGB')
    if box:
        im = im.crop(box)
    im = im.resize((W, H), Image.BILINEAR).filter(ImageFilter.GaussianBlur(0.8))
    return np.asarray(im).astype(np.int16)


def blob(mask):
    """Largest 4-connected component, by flood fill (no scipy needed)."""
    seen = np.zeros_like(mask, dtype=bool)
    best = 0
    ys, xs = np.nonzero(mask)
    for y0, x0 in zip(ys, xs):
        if seen[y0, x0]:
            continue
        stack, n = [(y0, x0)], 0
        seen[y0, x0] = True
        while stack:
            y, x = stack.pop()
            n += 1
            for yy, xx in ((y + 1, x), (y - 1, x), (y, x + 1), (y, x - 1)):
                if 0 <= yy < H and 0 <= xx < W and mask[yy, xx] and not seen[yy, xx]:
                    seen[yy, xx] = True
                    stack.append((yy, xx))
        best = max(best, n)
    return best


def main():
    a = sys.argv[1:]
    label, lo, hi = a[0], int(a[1]), int(a[2])
    mn = float(a[a.index('--min') + 1]) if '--min' in a else 0.6
    box = tuple(int(v) for v in a[a.index('--box') + 1].split(',')) if '--box' in a else None
    sheet = a[a.index('--sheet') + 1] if '--sheet' in a else None
    d = R + 'captures-%s/' % label
    fs = sorted(int(m.group(1)) for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m and lo <= int(m.group(1)) <= hi)
    imgs = {f: load(d + 'frame-%d.png' % f, box) for f in fs}
    flagged, rows = [], []
    for i in range(1, len(fs) - 1):
        p, f, n = imgs[fs[i - 1]], imgs[fs[i]], imgs[fs[i + 1]]
        dpf = np.abs(f - p).sum(axis=2) / 3
        dfn = np.abs(f - n).sum(axis=2) / 3
        dpn = np.abs(p - n).sum(axis=2) / 3
        mask = (dpf > T) & (dfn > T) & (dpn < T / 2)
        b = 100.0 * blob(mask) / (W * H)
        tot = 100.0 * mask.sum() / (W * H)
        hit = b >= mn
        rows.append((fs[i], b, tot, hit, mask))
        if hit:
            flagged.append(fs[i])
        print('%5d  blob %5.2f %%  transient %5.2f %%  %s' % (fs[i], b, tot, 'SHAPE' if hit else ''))
    print('%s %d-%d: %d frames judged (first and last have no two neighbours), %d with shapes (%.1f %%): %s' % (
        label, lo, hi, len(rows), len(flagged), 100.0 * len(flagged) / max(1, len(rows)), ' '.join(map(str, flagged))))
    if sheet and flagged:
        tw, th = 320, 180
        out = Image.new('RGB', (tw * 2, th * len(flagged)), (0, 0, 0))
        for k, (f, b, tot, hit, mask) in enumerate(r for r in rows if r[3]):
            im = Image.open(d + 'frame-%d.png' % f).convert('RGB')
            if box:
                im = im.crop(box)
            out.paste(im.resize((tw, th)), (0, k * th))
            m = Image.fromarray((mask * 255).astype(np.uint8)).resize((tw, th))
            out.paste(Image.merge('RGB', (m, m, m)), (tw, k * th))
        out.save(sheet)
        print(sheet)


if __name__ == '__main__':
    main()
