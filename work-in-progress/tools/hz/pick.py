"""(Engineer H, haze study) pick.py <captures dir> <frame> <out.png> <cols> <tile w> <index or size filter>...: a labelled
sheet of chosen dumped targets of a frame (frame-<n>-<i>-<res>-<w>x<h>-f<fmt>.png). A filter is an index ("42"), a size
("480x272") or a size with format ("1280x720f10")."""
import glob, os, re, sys
from PIL import Image, ImageDraw
d, frame, out, cols, tw = sys.argv[1], int(sys.argv[2]), sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
want = sys.argv[6:]
files = []
for p in glob.glob(os.path.join(d, f'frame-{frame}-*.png')):
    m = re.match(rf'frame-{frame}-(\d+)-(\w+)-(\d+)x(\d+)-f(\d+)', os.path.basename(p))
    if not m:
        continue
    i, w, h, f = int(m.group(1)), m.group(3), m.group(4), m.group(5)
    keys = {str(i), f'{w}x{h}', f'{w}x{h}f{f}'}
    if not want or keys & set(want):
        files.append((i, f'{i} {w}x{h} f{f} {m.group(2)[-6:]}', p))
files.sort()
th = tw * 9 // 16
rows = max(1, (len(files) + cols - 1) // cols)
S = Image.new('RGB', (cols * tw, rows * th), (30, 30, 30))
g = ImageDraw.Draw(S)
for n, (i, label, p) in enumerate(files):
    im = Image.open(p).convert('RGB').resize((tw, th))
    x, y = (n % cols) * tw, (n // cols) * th
    S.paste(im, (x, y))
    g.rectangle([x, y, x + 8 * len(label), y + 13], fill=(0, 0, 0))
    g.text((x + 2, y + 1), label, fill=(255, 255, 0))
S.save(out)
print(out, len(files), 'targets')
