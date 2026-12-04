import sys, os
from PIL import Image, ImageDraw
R = 'E:/crash/victory-scarlett-5080-runs/captures-%s/frame-%d.png'
label, lo, hi, step, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
W, H, cols = 480, 270, 4
fr = [f for f in range(lo, hi + 1, step) if os.path.exists(R % (label, f))]
im = Image.new('RGB', (cols * W, ((len(fr) + cols - 1) // cols) * (H + 14)), (20, 20, 20))
d = ImageDraw.Draw(im)
for i, f in enumerate(fr):
    x, y = (i % cols) * W, (i // cols) * (H + 14)
    im.paste(Image.open(R % (label, f)).convert('RGB').resize((W, H)), (x, y + 14))
    d.text((x + 2, y), '%s %d' % (label, f), fill=(255, 255, 0))
im.save(out); print(out, len(fr))
