"""(Engineer H, haze study) triptych.py <out.png> <label>=<image>[@x0,y0,x1,y1] ...: panels side by side, 640x360
each, labelled; an optional crop box per image (e.g. the game window inside a screen recording)."""
import sys
from PIL import Image, ImageDraw
out = sys.argv[1]
panels = []
for arg in sys.argv[2:]:
    label, path = arg.split('=', 1)
    box = None
    if '@' in path:
        path, b = path.rsplit('@', 1)
        box = tuple(int(v) for v in b.split(','))
    im = Image.open(path).convert('RGB')
    if box:
        im = im.crop(box)
    panels.append((label, im.resize((640, 360))))
S = Image.new('RGB', (640 * len(panels), 380), (20, 20, 20))
g = ImageDraw.Draw(S)
for i, (label, im) in enumerate(panels):
    S.paste(im, (640 * i, 20))
    g.text((640 * i + 4, 4), label, fill=(255, 255, 0))
S.save(out)
print(out)
