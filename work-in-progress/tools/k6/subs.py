"""(K6) subs.py: the subtitles of a run's captures, grouped, on one strip, to match moments between runs by subtitle.

  python subs.py <label> <lo> <hi> <out.png> [--band y0,y1] [--scale 0.6]

For each capture in lo..hi, crops the subtitle band (default y 440-540, full width), finds near-white text pixels
(all channels > 215), and groups consecutive captures whose text masks agree (IoU > 0.6). Writes one crop per group,
labelled "first-last (n)", text-less groups as a one-line label only. Prints the groups.
"""
import sys, os, re
import numpy as np
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs/'


def main():
    a = sys.argv[1:]
    label, lo, hi, out = a[0], int(a[1]), int(a[2]), a[3]
    y0, y1 = (int(v) for v in (a[a.index('--band') + 1].split(',') if '--band' in a else (440, 540)))
    sc = float(a[a.index('--scale') + 1]) if '--scale' in a else 0.6
    d = R + 'captures-%s/' % label
    fs = sorted(int(m.group(1)) for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m and lo <= int(m.group(1)) <= hi)
    groups = []  # [first, last, n, mask, crop]
    for f in fs:
        im = Image.open(d + 'frame-%d.png' % f).convert('RGB')
        if im.size[0] != 960:
            im = im.resize((960, int(im.size[1] * 960 / im.size[0])))
        c = im.crop((0, y0, 960, y1))
        a_ = np.asarray(c).astype(np.int16)
        m = (a_ > 215).all(axis=2)
        # text rows only: keep pixels in rows with enough white (text lines), drops lone highlights
        m = m & (m.sum(axis=1, keepdims=True) >= 6)
        has = m.sum() >= 60
        if groups:
            g = groups[-1]
            if (not has and g[3] is None) or (has and g[3] is not None and (m & g[3]).sum() / max(1, (m | g[3]).sum()) > 0.6):
                g[1], g[2] = f, g[2] + 1
                continue
        groups.append([f, f, 1, m if has else None, c if has else None])
    W = int(960 * sc)
    hs = [int((y1 - y0) * sc) + 14 if g[3] is not None else 14 for g in groups]
    sheet = Image.new('RGB', (W, sum(hs)), (20, 20, 40))
    dr = ImageDraw.Draw(sheet)
    y = 0
    for g, h in zip(groups, hs):
        txt = '%d-%d (%d)%s' % (g[0], g[1], g[2], '' if g[3] is not None else '  no subtitle')
        dr.text((3, y + 1), txt, fill=(255, 255, 0))
        if g[4] is not None:
            sheet.paste(g[4].resize((W, h - 14)), (0, y + 14))
        y += h
        print(txt)
    sheet.save(out)
    print(out, sheet.size)


if __name__ == '__main__':
    main()
