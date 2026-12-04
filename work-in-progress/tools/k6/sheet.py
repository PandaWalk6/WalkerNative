"""(K6) sheet.py: contact sheet of whole frames, labelled, to find a shot by camera.

  python sheet.py <label> <lo> <hi> <out.png> [--every 10] [--w 192] [--cols 8] [--frames a,b,c]

Every capture in lo..hi whose number is a multiple of --every (or the --frames given), at --w pixels wide.
"""
import sys, os, re
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs/'


def main():
    a = sys.argv[1:]
    label, lo, hi, out = a[0], int(a[1]), int(a[2]), a[3]
    ev = int(a[a.index('--every') + 1]) if '--every' in a else 10
    w = int(a[a.index('--w') + 1]) if '--w' in a else 192
    cols = int(a[a.index('--cols') + 1]) if '--cols' in a else 8
    d = R + 'captures-%s/' % label
    fs = sorted(int(m.group(1)) for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m and lo <= int(m.group(1)) <= hi)
    if '--frames' in a:
        want = {int(v) for v in a[a.index('--frames') + 1].split(',')}
        fs = [f for f in fs if f in want]
    else:
        fs = [f for f in fs if f % ev == 0]
    h = w * 9 // 16
    rows = (len(fs) + cols - 1) // cols
    sheet = Image.new('RGB', (cols * w, rows * (h + 12)), (20, 20, 20))
    dr = ImageDraw.Draw(sheet)
    for i, f in enumerate(fs):
        x, y = (i % cols) * w, (i // cols) * (h + 12)
        sheet.paste(Image.open(d + 'frame-%d.png' % f).convert('RGB').resize((w, h)), (x, y + 12))
        dr.text((x + 2, y), str(f), fill=(255, 255, 0))
    sheet.save(out)
    print(out, len(fs), sheet.size)


if __name__ == '__main__':
    main()
