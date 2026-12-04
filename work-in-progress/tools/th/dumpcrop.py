"""(Engineer TH2) dumpcrop.py <out.png> <captures dir or label>:<frame> [...]: for each dumped screen-sized target of a
frame (frame-<n>-<i>-<resource>-<w>x<h>-f<format>.png, VICTORY_DUMP_TARGETS), the INMATE shirt's region of the
cell-window shot (shirtcrop.py's box x 80-480, y 330-480 of the 960x540 capture, scaled to the target), side by side
in first-use order, one row per frame given: to see which target first carries the white flecks."""
import glob, os, re, sys
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs'
BOX = tuple(int(v) for v in os.environ.get('BOX', '80,330,480,480').split(','))
COLS = int(os.environ.get('COLS', '5'))
out = sys.argv[1]
rows = []
for arg in sys.argv[2:]:
    label, frame = arg.rsplit(':', 1)
    d = label if os.path.isdir(label) else f'{R}/captures-{label}'
    tiles = []
    for p in sorted(glob.glob(f'{d}/frame-{frame}-*.png')):
        m = re.match(rf'frame-{frame}-(\d+)-(\w+)-(\d+)x(\d+)-f(\d+)', os.path.basename(p))
        if not m:
            continue
        w, h = int(m.group(3)), int(m.group(4))
        if abs(w / h - 16 / 9) > 0.05 or w < 640:
            continue
        try:
            full = Image.open(p).convert('RGB')
        except Exception as e:
            print('skip', p, e)
            continue
        # The scene is drawn in the top-left part of the target at the dynamic resolution: the viewport is the box
        # of what is not black (its right and bottom edges), when that box has the screen's shape.
        bb = full.point(lambda v: 255 if v > 2 else 0).getbbox()
        vw, vh = (bb[2], bb[3]) if bb and abs(bb[2] / max(bb[3], 1) - 16 / 9) < 0.08 else (w, h)
        sx, sy = vw / 960, vh / 540
        im = full.crop((int(BOX[0] * sx), int(BOX[1] * sy), int(BOX[2] * sx), int(BOX[3] * sy)))
        im = im.resize((400, 150))
        ImageDraw.Draw(im).text((3, 3), f'{os.path.basename(label)} {frame} #{m.group(1)} f{m.group(5)} vp{vw}', fill=(255, 255, 0))
        tiles.append(im)
    shot = f'{d}/frame-{frame}.png'
    if os.path.exists(shot):
        im = Image.open(shot).convert('RGB').crop(BOX)
        ImageDraw.Draw(im).text((3, 3), f'{os.path.basename(label)} {frame} final', fill=(255, 255, 0))
        tiles.append(im)
    for i in range(0, len(tiles), COLS):
        row = Image.new('RGB', (400 * COLS, 150))
        for j, t in enumerate(tiles[i:i + COLS]):
            row.paste(t, (400 * j, 0))
        rows.append(row)
if rows:
    sheet = Image.new('RGB', (400 * COLS, 150 * len(rows)))
    for i, r in enumerate(rows):
        sheet.paste(r, (0, 150 * i))
    sheet.save(out)
    print(out, len(rows), 'rows')
