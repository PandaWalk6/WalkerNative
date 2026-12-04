"""(K6) crops.py: the same region of several captures side by side at full size (or --scale), labelled.

  python crops.py <label> <x0,y0,x1,y1> <frames a,b,c> <out.png> [--cols 4] [--scale 1.0]
"""
import sys
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs/'


def main():
    a = sys.argv[1:]
    label, box, fs, out = a[0], tuple(int(v) for v in a[1].split(',')), [int(v) for v in a[2].split(',')], a[3]
    cols = int(a[a.index('--cols') + 1]) if '--cols' in a else 4
    sc = float(a[a.index('--scale') + 1]) if '--scale' in a else 1.0
    w, h = int((box[2] - box[0]) * sc), int((box[3] - box[1]) * sc)
    rows = (len(fs) + cols - 1) // cols
    sheet = Image.new('RGB', (cols * (w + 4), rows * (h + 14)), (20, 20, 20))
    dr = ImageDraw.Draw(sheet)
    for i, f in enumerate(fs):
        x, y = (i % cols) * (w + 4), (i // cols) * (h + 14)
        im = Image.open(R + 'captures-%s/frame-%d.png' % (label, f)).convert('RGB').crop(box)
        sheet.paste(im.resize((w, h)) if sc != 1.0 else im, (x, y + 14))
        dr.text((x + 2, y + 1), str(f), fill=(255, 255, 0))
    sheet.save(out)
    print(out, sheet.size)


if __name__ == '__main__':
    main()
