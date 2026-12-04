"""(Engineer TN1) blackblocks.py [--sheet out.png] [label ...]: counts gameplay captures with large near-black blocks
(the black ground of 17.6), per run and per binding form. Reads only, but for the contact sheet it writes.

A capture is cut into 16x16 cells; a cell is DARK when 85 % of its pixels have every channel <= 22 (the black blocks of
tn-pic1 7774 / 8518 read 0-16; deep shade reads 25 and up with texture). Left out: all-black rows (letterbox), the
radar's corner (x < 340, y > 760 of 1920x1080, scaled), frames before 1500 and frames more than half dark (loading,
fades). A capture is a HIT when its largest 4-connected group of dark cells has >= 20 cells (~5,000 px) and a
straight edge of >= 6 cells (96 px) on a row or column of its boundary. Forms: a run's env.txt without
VICTORY_BIND_NATIVE=1 is stock =0; with it and VICTORY_AB naming it, each frame's form comes from the
"A/B capture" lines (frames not named there are left out); with it and no such A/B, =1.
Usage: python blackblocks.py --sheet <png> [labels]   (default: every captures-*-x-city* folder)"""
import glob, os, re, sys
import numpy as np
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs'
args = sys.argv[1:]
sheet = None
if '--sheet' in args:
    i = args.index('--sheet')
    sheet = args[i + 1]
    del args[i:i + 2]
labels = args or sorted(os.path.basename(d)[len('captures-'):] for d in glob.glob(f'{R}/captures-*x-city*') if os.path.isdir(d))
C = 16


def cells_dark(a):
    h, w = a.shape[:2]
    m = a.max(axis=-1)
    rows = m.max(axis=1) > 0
    m = m.astype(np.int32)
    gh, gw = h // C, w // C
    g = m[:gh * C, :gw * C].reshape(gh, C, gw, C).transpose(0, 2, 1, 3).reshape(gh, gw, C * C)
    dark = np.percentile(g, 85, axis=-1) <= 22
    live = rows[:gh * C].reshape(gh, C).all(axis=1)
    dark &= live[:, None]
    sx, sy = w / 1920.0, h / 1080.0
    dark[int(760 * sy) // C:, : int(340 * sx) // C + 1] = False
    return dark, live


def largest(dark):
    seen = np.zeros_like(dark, dtype=bool)
    best = []
    H, W = dark.shape
    for y in range(H):
        for x in range(W):
            if dark[y, x] and not seen[y, x]:
                stack, comp = [(y, x)], []
                seen[y, x] = True
                while stack:
                    cy, cx = stack.pop()
                    comp.append((cy, cx))
                    for ny, nx in ((cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)):
                        if 0 <= ny < H and 0 <= nx < W and dark[ny, nx] and not seen[ny, nx]:
                            seen[ny, nx] = True
                            stack.append((ny, nx))
                if len(comp) > len(best):
                    best = comp
    return best


def straight(comp, shape):
    s = set(comp)
    run_best = 0
    H, W = shape
    for dy, dx in ((1, 0), (-1, 0)):
        for y in range(H):
            run = 0
            for x in range(W):
                edge = (y, x) in s and (y + dy, x) not in s
                run = run + 1 if edge else 0
                run_best = max(run_best, run)
    for dy, dx in ((0, 1), (0, -1)):
        for x in range(W):
            run = 0
            for y in range(H):
                edge = (y, x) in s and (y, x + dx) not in s
                run = run + 1 if edge else 0
                run_best = max(run_best, run)
    return run_best


def forms_of(label):
    env = f'{R}/bench-{label}/env.txt'
    text = open(env, encoding='utf-8', errors='replace').read() if os.path.exists(env) else ''
    native = re.search(r'(?m)^VICTORY_BIND_NATIVE=1', text) is not None
    ab = re.search(r'(?m)^VICTORY_AB=.*VICTORY_BIND_NATIVE', text) is not None
    if not native:
        return lambda f: '=0'
    if not ab:
        return lambda f: '=1'
    side = {}
    log = f'{R}/bench-{label}/stderr.log'
    for l in open(log, encoding='utf-8', errors='replace'):
        m = re.search(r'A/B capture .*frame (\d+) (?:before|after) change \d+ \(phase \d+ bits (\d+)\)', l)
        if m:
            side[int(m.group(1))] = '=1' if int(m.group(2)) & 1 else '=0'
    return lambda f: side.get(f)


hits_all = []
totals = {}
for label in labels:
    form = forms_of(label)
    files = glob.glob(f'{R}/captures-{label}/frame-*.png')
    looked = {}
    hits = {}
    for p in files:
        f = int(re.search(r'frame-(\d+)\.png$', p).group(1))
        if f < 1500:
            continue
        fm = form(f)
        if fm is None:
            continue
        a = np.asarray(Image.open(p).convert('RGB'))
        dark, live = cells_dark(a)
        if live.sum() == 0 or dark.sum() > 0.5 * dark.shape[1] * live.sum():
            continue
        looked[fm] = looked.get(fm, 0) + 1
        comp = largest(dark)
        if len(comp) >= 20 and straight(comp, dark.shape) >= 6:
            hits.setdefault(fm, []).append(f)
            hits_all.append((label, f, fm, p, len(comp)))
    for fm in sorted(looked):
        totals.setdefault(fm, [0, 0])
        totals[fm][0] += len(hits.get(fm, []))
        totals[fm][1] += looked[fm]
        print(f'{label} {fm}: {len(hits.get(fm, []))} of {looked[fm]} captures with blocks {sorted(hits.get(fm, []))}')
for fm, (h, n) in sorted(totals.items()):
    print(f'ALL {fm}: {h} of {n}')
if sheet and hits_all:
    W = 480
    ims = []
    for label, f, fm, p, n in hits_all:
        im = Image.open(p).convert('RGB')
        im = im.resize((W, int(im.height * W / im.width)))
        ImageDraw.Draw(im).text((4, 4), f'{label} {f} {fm} ({n} cells)', fill=(255, 0, 255))
        ims.append(im)
    h = ims[0].height
    cols = 4
    out = Image.new('RGB', (W * cols, h * ((len(ims) + cols - 1) // cols)))
    for i, im in enumerate(ims):
        out.paste(im, ((i % cols) * W, (i // cols) * h))
    out.save(sheet)
    print('sheet', sheet, len(ims))
