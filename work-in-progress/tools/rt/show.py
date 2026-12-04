"""(Engineer RT3) rays off/on picture pairs for the owner's show folder.

    python show.py <out dir> <scene> <off label> <on label> <pairs file>

<pairs file>: one pair a line, "<n> <off frame> <on frame> <short view name>" ('#' lines skipped).
For each pair writes into <out dir>\\<scene>\\: NN-<view>-rays-off.png, NN-<view>-rays-on.png (the captures, as they
are) and NN-<view>-side-by-side.png (both at full size, labelled). Then <out dir>\\<scene>-contact-sheet.png: every pair
of the scene at half size. Reads the captures only.
"""
import os
import sys
from PIL import Image, ImageDraw, ImageFont

R = 'E:/crash/victory-scarlett-5080-runs/'


def font(px):
    for f in ('C:/Windows/Fonts/segoeui.ttf', 'C:/Windows/Fonts/arial.ttf'):
        if os.path.exists(f):
            return ImageFont.truetype(f, px)
    return ImageFont.load_default()


def side(a, b, title, left, right, scale=1.0):
    w, h = int(a.size[0] * scale), int(a.size[1] * scale)
    bar = max(28, int(56 * scale))
    out = Image.new('RGB', (2 * w + 8, h + bar), (16, 16, 16))
    out.paste(a.resize((w, h)) if scale != 1.0 else a, (0, bar))
    out.paste(b.resize((w, h)) if scale != 1.0 else b, (w + 8, bar))
    d = ImageDraw.Draw(out)
    f = font(int(bar * 0.55))
    d.text((12, bar * 0.18), left, fill=(235, 235, 235), font=f)
    d.text((w + 20, bar * 0.18), right, fill=(255, 210, 90), font=f)
    if title:
        tw = d.textlength(title, font=f)
        d.text((2 * w + 8 - tw - 12, bar * 0.18), title, fill=(160, 160, 160), font=f)
    return out


def main():
    out, scene, loff, lon, pairs = sys.argv[1:6]
    rows = []
    for line in open(pairs, encoding='utf-8-sig'):
        line = line.strip()
        if not line or line.startswith('#'):
            continue
        n, fo, fn, view = line.split(None, 3)
        rows.append((int(n), int(fo), int(fn), view.strip()))
    d = os.path.join(out, scene)
    os.makedirs(d, exist_ok=True)
    halves = []
    for n, fo, fn, view in rows:
        a = Image.open(R + 'captures-%s/frame-%d.png' % (loff, fo)).convert('RGB')
        b = Image.open(R + 'captures-%s/frame-%d.png' % (lon, fn)).convert('RGB')
        stem = '%02d-%s' % (n, view)
        a.save(os.path.join(d, stem + '-rays-off.png'))
        b.save(os.path.join(d, stem + '-rays-on.png'))
        side(a, b, '%s %02d' % (scene, n), 'Rays OFF (frame %d)' % fo, 'Rays ON (frame %d)' % fn).save(
            os.path.join(d, stem + '-side-by-side.png'))
        halves.append(side(a, b, '%02d %s' % (n, view), 'Rays OFF', 'Rays ON', 0.5))
        print(stem, fo, fn)
    if halves:
        w, h = halves[0].size
        sheet = Image.new('RGB', (w, len(halves) * (h + 8)), (16, 16, 16))
        for i, im in enumerate(halves):
            sheet.paste(im, (0, i * (h + 8)))
        p = os.path.join(out, scene + '-contact-sheet.png')
        sheet.save(p)
        print(p, sheet.size)


if __name__ == '__main__':
    main()
