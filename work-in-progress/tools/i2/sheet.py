"""sheet.py <captures dir> <out.png> <cols> <thumb width> <frames...> : contact sheet with frame numbers."""
import sys
from PIL import Image, ImageDraw
d, out, cols, tw = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
fr = [f for f in sys.argv[5:]]
ims = []
for f in fr:
    try:
        im = Image.open(f'{d}/frame-{f}.png').convert('RGB')
    except Exception:
        continue
    th = int(im.height * tw / im.width)
    ims.append((f, im.resize((tw, th))))
th = ims[0][1].height
rows = (len(ims) + cols - 1) // cols
S = Image.new('RGB', (cols * tw, rows * th), (40, 40, 40))
g = ImageDraw.Draw(S)
for i, (f, im) in enumerate(ims):
    x, y = (i % cols) * tw, (i // cols) * th
    S.paste(im, (x, y))
    g.rectangle([x, y, x + 46, y + 14], fill=(0, 0, 0)); g.text((x + 2, y + 2), f, fill=(255, 255, 0))
S.save(out)
print(out, S.size)
