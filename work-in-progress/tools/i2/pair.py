"""(Engineer I2) python pair.py <out.png> <labelA>:<frame> <labelB>:<frame> [...] : the frames side by side at full size
(960x540 each), two to a row, each with its run and frame written on it."""
import sys
from PIL import Image, ImageDraw
R = 'E:/crash/victory-scarlett-5080-runs'
out, specs = sys.argv[1], sys.argv[2:]
ims = []
for s in specs:
    lab, f = s.rsplit(':', 1)
    im = Image.open(f'{R}/captures-{lab}/frame-{f}.png').convert('RGB')
    if im.size != (960, 540):
        im = im.resize((960, 540))
    g = ImageDraw.Draw(im)
    g.rectangle([0, 0, 260, 16], fill=(0, 0, 0))
    g.text((3, 2), f'{lab.replace("int-pic-", "")} {f}', fill=(255, 255, 0))
    ims.append(im)
rows = (len(ims) + 1) // 2
S = Image.new('RGB', (1920, 540 * rows), (40, 40, 40))
for i, im in enumerate(ims):
    S.paste(im, ((i % 2) * 960, (i // 2) * 540))
S.save(out)
print(out, S.size)
