"""(Engineer TH) dumpsheet.py <captures dir> <frame> <out.png> [min width]: a contact sheet of the targets that
VICTORY_DUMP_TARGETS saved for <frame> (frame-<n>-<i>-<resource>-<w>x<h>-f<format>.png), in first-use order, labelled
with their index, size and format, to find the first target that carries a defect."""
import glob, os, re, sys
from PIL import Image, ImageDraw
d, frame, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
minw = int(sys.argv[4]) if len(sys.argv) > 4 else 256
files = []
for p in glob.glob(os.path.join(d, f'frame-{frame}-*.png')):
    m = re.match(rf'frame-{frame}-(\d+)-(\w+)-(\d+)x(\d+)-f(\d+)', os.path.basename(p))
    if m and int(m.group(3)) >= minw:
        files.append((int(m.group(1)), m.group(2), int(m.group(3)), int(m.group(4)), int(m.group(5)), p))
files.sort()
W, H, cols = 320, 180, 5
rows = (len(files) + cols - 1) // cols
sheet = Image.new('RGB', (W * cols, max(1, rows) * H))
dr = ImageDraw.Draw(sheet)
for n, (i, res, w, h, f, p) in enumerate(files):
    try:
        im = Image.open(p).convert('RGB').resize((W, H))
    except Exception:
        continue
    x, y = (n % cols) * W, (n // cols) * H
    sheet.paste(im, (x, y))
    dr.text((x + 3, y + 3), f'{i} {w}x{h} f{f}', fill=(255, 255, 0))
sheet.save(out)
print(len(files), 'targets;', ' '.join(f'{i}:{w}x{h}f{f}' for i, _, w, h, f, _ in files))
