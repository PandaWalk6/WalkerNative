# K3: the same frames of several runs side by side, cropped (full size), one sheet per frame.
#   python sidebyside.py <out_dir> <x0,y0,x1,y1> <frames: a,b,c or lo-hi/step> <label> [<label> ...]
import sys, os
from PIL import Image, ImageDraw
R = 'E:/crash/victory-scarlett-5080-runs/'
out, box, spec, labels = sys.argv[1], tuple(int(v) for v in sys.argv[2].split(',')), sys.argv[3], sys.argv[4:]
if '-' in spec:
    rng, step = spec.split('/'); lo, hi = rng.split('-'); fr = list(range(int(lo), int(hi) + 1, int(step)))
else:
    fr = [int(v) for v in spec.split(',')]
os.makedirs(out, exist_ok=True)
w, h = box[2] - box[0], box[3] - box[1]
for f in fr:
    ims = []
    for l in labels:
        p = R + 'captures-%s/frame-%d.png' % (l, f)
        ims.append(Image.open(p).convert('RGB').crop(box) if os.path.exists(p) else Image.new('RGB', (w, h), (60, 0, 60)))
    sheet = Image.new('RGB', (w, (h + 18) * len(ims)), (0, 0, 0))
    d = ImageDraw.Draw(sheet)
    for i, (l, im) in enumerate(zip(labels, ims)):
        sheet.paste(im, (0, i * (h + 18) + 18)); d.text((4, i * (h + 18) + 3), '%s  frame %d' % (l, f), fill=(255, 255, 0))
    sheet.save(os.path.join(out, 'f%05d.png' % f))
print(len(fr), 'sheets in', out)
