"""(Engineer I2) python grid.py <out.png> <label> <frame> ... : frames at 640x360, three to a row, labelled."""
import sys
from PIL import Image, ImageDraw
R = 'E:/crash/victory-scarlett-5080-runs'
out, lab, fr = sys.argv[1], sys.argv[2], sys.argv[3:]
W, H = 640, 360
rows = (len(fr) + 2) // 3
S = Image.new('RGB', (3 * W, rows * H), (40, 40, 40))
for i, f in enumerate(fr):
    im = Image.open(f'{R}/captures-{lab}/frame-{f}.png').convert('RGB').resize((W, H), Image.LANCZOS)
    g = ImageDraw.Draw(im)
    g.rectangle([0, 0, 70, 14], fill=(0, 0, 0)); g.text((3, 1), f, fill=(255, 255, 0))
    S.paste(im, ((i % 3) * W, (i // 3) * H))
S.save(out)
print(out, S.size)
