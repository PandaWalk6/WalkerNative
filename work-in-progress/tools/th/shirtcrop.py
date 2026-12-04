"""(Engineer TH2) shirtcrop.py <out.png> <label:frame> [<label:frame> ...]: the INMATE shirt of the prison's cell-window
shot (x 80-480, y 330-480 of the 960x540 capture), each crop doubled and labelled, stacked, to compare the white flecks
above the "TE" and the smears on the shirt's left edge across runs. <label> is a run label (captures-<label>) or a
captures folder."""
import os, sys
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs'
BOX = (80, 330, 480, 480)
out = sys.argv[1]
tiles = []
for arg in sys.argv[2:]:
    label, frame = arg.rsplit(':', 1)
    d = label if os.path.isdir(label) else f'{R}/captures-{label}'
    p = f'{d}/frame-{frame}.png'
    if not os.path.exists(p):
        print('missing', p)
        continue
    im = Image.open(p).convert('RGB').crop(BOX)
    im = im.resize((im.width * 2, im.height * 2), Image.NEAREST)
    ImageDraw.Draw(im).text((4, 4), f'{os.path.basename(label)} {frame}', fill=(255, 255, 0))
    tiles.append(im)
if tiles:
    w = max(t.width for t in tiles)
    sheet = Image.new('RGB', (w, sum(t.height for t in tiles)))
    y = 0
    for t in tiles:
        sheet.paste(t, (0, y))
        y += t.height
    sheet.save(out)
    print(out, len(tiles), 'crops')
