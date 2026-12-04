"""pair.py <off captures dir> <on captures dir> <out.png> <width> <frames...> : off (left) and on (right) side by side,
one row per frame, labelled; plus the mean absolute pixel difference per frame printed."""
import sys
from PIL import Image, ImageDraw, ImageChops, ImageStat
off, on, out, w = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
rows = []
for f in sys.argv[5:]:
    try:
        a = Image.open(f'{off}/frame-{f}.png').convert('RGB')
        b = Image.open(f'{on}/frame-{f}.png').convert('RGB')
    except Exception as e:
        print(f, 'missing', e)
        continue
    d = ImageStat.Stat(ImageChops.difference(a, b.resize(a.size))).mean
    print(f'{f}: mean abs difference per channel {[round(x, 1) for x in d]}')
    h = int(a.height * w / a.width)
    rows.append((f, a.resize((w, h)), b.resize((w, h))))
if rows:
    h = rows[0][1].height
    sheet = Image.new('RGB', (2 * w + 6, len(rows) * (h + 18)), (30, 30, 30))
    dr = ImageDraw.Draw(sheet)
    for i, (f, a, b) in enumerate(rows):
        y = i * (h + 18)
        dr.text((4, y + 2), f'{f} off', fill=(255, 255, 0))
        dr.text((w + 10, y + 2), f'{f} on', fill=(0, 255, 255))
        sheet.paste(a, (0, y + 16))
        sheet.paste(b, (w + 6, y + 16))
    sheet.save(out)
    print(out, sheet.size)
