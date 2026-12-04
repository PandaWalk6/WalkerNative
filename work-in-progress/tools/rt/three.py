"""(Engineer RT3, step 1c) Three-way pictures: rays off / software rays / hardware rays, with the console's reference
still of the same scene beside them (fault-sites\\prison-reference: third-party footage, read only; the sheets go to
the runs folder, never into the repo).

    python three.py <out dir> <rows file>

<rows file>: one row a line, "<n> <view> <off dir>:<frame> <soft dir>:<frame> <hw dir>:<frame> <reference png or ->"
(dirs relative to E:\\crash\\victory-scarlett-5080-runs, '#' lines skipped). Writes <out dir>\\NN-<view>.png (four
panels at capture size, labelled) and <out dir>\\contact-sheet.png (every row at half size). Reads the captures only.
"""
import os
import sys
from PIL import Image, ImageDraw, ImageFont

R = 'E:/crash/victory-scarlett-5080-runs/'
REF = R + 'fault-sites/prison-reference/'


def font(px):
    for f in ('C:/Windows/Fonts/segoeui.ttf', 'C:/Windows/Fonts/arial.ttf'):
        if os.path.exists(f):
            return ImageFont.truetype(f, px)
    return ImageFont.load_default()


def panel(spec, size):
    if spec == '-':
        return Image.new('RGB', size, (40, 40, 40)), 'not captured in that run'
    if ':' in spec and not spec.lower().endswith('.png'):
        d, f = spec.rsplit(':', 1)
        path = R + d + '/frame-' + f + '.png'
        label = d.replace('captures-', '') + ' frame ' + f
    else:
        path = REF + spec
        label = 'Series X console reference ' + spec
    if not os.path.exists(path):
        return Image.new('RGB', size, (60, 0, 0)), 'missing: ' + path
    return Image.open(path).convert('RGB').resize(size), label


def main():
    out, rows = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    size = (960, 540)
    titles = ['RAYS OFF', 'SOFTWARE RAYS (title walk)', 'HARDWARE RAYS (DXR ray query)', 'CONSOLE REFERENCE']
    f, small = font(26), font(18)
    made = []
    for line in open(rows, encoding='utf-8'):
        line = line.strip()
        if not line or line.startswith('#'):
            continue
        n, view, *specs = line.split()
        sheet = Image.new('RGB', (size[0] * 2, size[1] * 2 + 60), (0, 0, 0))
        d = ImageDraw.Draw(sheet)
        for k, spec in enumerate(specs[:4]):
            img, label = panel(spec, size)
            x, y = (k % 2) * size[0], (k // 2) * (size[1] + 30)
            sheet.paste(img, (x, y + 30))
            d.text((x + 8, y + 2), titles[k], fill=(255, 255, 0), font=f)
            d.text((x + 8, y + 34), label, fill=(255, 255, 255), font=small)
        name = os.path.join(out, '%02d-%s.png' % (int(n), view))
        sheet.save(name)
        made.append(sheet)
        print(name)
    if made:
        w, h = made[0].size[0] // 2, made[0].size[1] // 2
        contact = Image.new('RGB', (w * 2, h * ((len(made) + 1) // 2)), (0, 0, 0))
        for i, s in enumerate(made):
            contact.paste(s.resize((w, h)), ((i % 2) * w, (i // 2) * h))
        contact.save(os.path.join(out, 'contact-sheet.png'))
        print(os.path.join(out, 'contact-sheet.png'))


if __name__ == '__main__':
    main()

