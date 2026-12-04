"""(Engineer TN1, 2026-12-04) abpairs.py <label> [--per N]: the frame pairs VICTORY_CAPTURE_AB saved around the
changes of a VICTORY_AB=..,VICTORY_BIND_NATIVE run (as abcap.py pairs them), compared side against side.

Per pair (=0 frame and =1 frame, 5-7 frames apart):
  - view: the correlation of the two frames' 64x36 grey thumbnails (letterbox rows left out); a camera cut or a fast
    turn reads low. The pair is a MATCHED VIEW when it is >= 0.85 (checked by eye on the sheets).
  - near-black cells as blackblocks.py cuts them (16x16 px, 85 % of pixels with every channel <= 22; the radar's
    corner left out), and the cells dark on ONE side only: dark there, and on the other side neither dark nor next to
    a dark cell (a 3x3 neighbourhood: small moves of the camera), and the other side's cell clearly lit (its 85th
    percentile >= 40). The largest 4-connected group of such cells each way, its size and box (in 1920x1080 px).
  - warm: fewer than 50 pipelines being made at the time (abcap's rule).
Writes captures-<label>\\pairs\\look-NN.png: N pairs a sheet (default 6), the =0 frame LEFT and the =1 frame RIGHT,
480 px wide each, the one-side groups of >= 8 cells boxed (red on the =0 side, cyan on the =1 side), and
captures-<label>\\pairs\\abpairs.txt (the table). Reads the run's files; writes only into that folder."""
import os, re, sys
import numpy as np
from PIL import Image, ImageDraw

R = 'E:/crash/victory-scarlett-5080-runs'
label = sys.argv[1]
per = int(sys.argv[sys.argv.index('--per') + 1]) if '--per' in sys.argv else 6
cap = f'{R}/captures-{label}'
out_dir = f'{cap}/pairs'
os.makedirs(out_dir, exist_ok=True)
rx = re.compile(r'A/B capture \(engineer TN1, VICTORY_CAPTURE_AB\): frame (\d+) (before|after) change (\d+) \(phase (\d+) bits (\d+)\)')
rx_frame = re.compile(r'fps, ([\d.]+) ms/frame.*?(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')
pairs, rows = {}, []
for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    m = rx.search(line)
    if m:
        pairs.setdefault(int(m.group(3)), {})[m.group(2)] = (int(m.group(1)), int(m.group(5)), line[:19])
    m = rx_frame.search(line)
    if m:
        rows.append((line[:19], int(m.group(4))))
C = 16


def making_at(t):
    before = [r for r in rows if r[0] <= t]
    return before[-1][1] if before else None


def load(path):
    a = np.asarray(Image.open(path).convert('RGB'))
    return a


def cells(a):
    h, w = a.shape[:2]
    m = a.max(axis=-1).astype(np.int32)
    live_rows = m.max(axis=1) > 0
    gh, gw = h // C, w // C
    g = m[:gh * C, :gw * C].reshape(gh, C, gw, C).transpose(0, 2, 1, 3).reshape(gh, gw, C * C)
    p85 = np.percentile(g, 85, axis=-1)
    live = live_rows[:gh * C].reshape(gh, C).all(axis=1)
    dark = (p85 <= 22) & live[:, None]
    sx, sy = w / 1920.0, h / 1080.0
    dark[int(760 * sy) // C:, : int(340 * sx) // C + 1] = False
    return dark, p85, live


def grown(d):
    # Dark or next to a dark cell (the 3x3 neighbourhood).
    H, W = d.shape
    p = np.pad(d, 1)
    g = np.zeros_like(d)
    for dy in (0, 1, 2):
        for dx in (0, 1, 2):
            g |= p[dy:dy + H, dx:dx + W]
    return g


def largest(mask):
    seen = np.zeros_like(mask, dtype=bool)
    best = []
    H, W = mask.shape
    for y, x in zip(*np.nonzero(mask)):
        if seen[y, x]:
            continue
        stack, comp = [(y, x)], []
        seen[y, x] = True
        while stack:
            cy, cx = stack.pop()
            comp.append((cy, cx))
            for ny, nx in ((cy + 1, cx), (cy - 1, cx), (cy, cx + 1), (cy, cx - 1)):
                if 0 <= ny < H and 0 <= nx < W and mask[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    stack.append((ny, nx))
        if len(comp) > len(best):
            best = comp
    return best


def cell_lum(a):
    h, w = a.shape[:2]
    g = (0.299 * a[..., 0] + 0.587 * a[..., 1] + 0.114 * a[..., 2])
    gh, gw = h // C, w // C
    return g[:gh * C, :gw * C].reshape(gh, C, gw, C).mean(axis=(1, 3))


def lit_apart(a0, a1, live):
    """(The lead, 05:20: the lighter kind, nm-co2 10000) Cells lit clearly brighter on one side than on the other,
    after the best whole-cell shift of the =1 frame (-3..3 cells each way): =1 brighter (> max(20, 35 %)) and =0
    brighter, each its largest 4-connected group and that group's longest straight edge (cells)."""
    l0, l1 = cell_lum(a0), cell_lum(a1)
    H, W = l0.shape
    best = None
    for dy in range(-3, 4):
        for dx in range(-3, 4):
            y0, y1 = max(0, dy), min(H, H + dy)
            x0, x1 = max(0, dx), min(W, W + dx)
            d = np.abs(l0[y0:y1, x0:x1] - l1[y0 - dy:y1 - dy, x0 - dx:x1 - dx])
            m = float(np.median(d))
            if best is None or m < best[0]:
                best = (m, dy, dx)
    _, dy, dx = best
    s1 = np.full_like(l1, np.nan)
    y0, y1 = max(0, dy), min(H, H + dy)
    x0, x1 = max(0, dx), min(W, W + dx)
    s1[y0:y1, x0:x1] = l1[y0 - dy:y1 - dy, x0 - dx:x1 - dx]
    ok = ~np.isnan(s1) & live[:H, None]
    ok[int(760 / 1080 * H):, : int(340 / 1920 * W) + 1] = False
    diff = np.where(ok, s1 - l0, 0.0)
    out = []
    for sign, base in ((1, l0), (-1, np.where(ok, s1, 0.0))):
        mask = ok & (sign * diff > np.maximum(20.0, 0.35 * base))
        comp = largest(mask)
        out.append((len(comp), straight_cells(comp, mask.shape) if comp else 0, comp))
    return out, (dy, dx)


def straight_cells(comp, shape):
    s = set(comp)
    run_best = 0
    H, W = shape
    for dy in (1, -1):
        for y in range(H):
            run = 0
            for x in range(W):
                run = run + 1 if (y, x) in s and (y + dy, x) not in s else 0
                run_best = max(run_best, run)
    for dx in (1, -1):
        for x in range(W):
            run = 0
            for y in range(H):
                run = run + 1 if (y, x) in s and (y, x + dx) not in s else 0
                run_best = max(run_best, run)
    return run_best


def view_corr(a, b):
    def thumb(x):
        im = Image.fromarray(x).convert('L').resize((64, 36), Image.BILINEAR)
        return np.asarray(im).astype(np.float64).ravel()
    ta, tb = thumb(a), thumb(b)
    ta -= ta.mean()
    tb -= tb.mean()
    d = np.sqrt((ta * ta).sum() * (tb * tb).sum())
    return float((ta * tb).sum() / d) if d > 0 else 0.0


def box(comp, shape, w, h):
    ys = [c[0] for c in comp]
    xs = [c[1] for c in comp]
    sx, sy = 1920.0 / w, 1080.0 / h
    return (int(min(xs) * C * sx), int(min(ys) * C * sy), int((max(xs) + 1) * C * sx), int((max(ys) + 1) * C * sy))


table = []
tiles = []
for n in sorted(pairs):
    p = pairs[n]
    if 'before' not in p or 'after' not in p:
        continue
    side = {}
    for k in ('before', 'after'):
        f, bits, t = p[k]
        side['=1' if bits & 1 else '=0'] = (f, t, k)
    if len(side) != 2:
        continue
    paths = {s: f'{cap}/frame-{side[s][0]}.png' for s in side}
    if not all(os.path.exists(v) for v in paths.values()):
        table.append(f'change {n:3d}: MISSING')
        continue
    a0, a1 = load(paths['=0']), load(paths['=1'])
    if a0.shape != a1.shape:
        table.append(f'change {n:3d}: sizes differ')
        continue
    h, w = a0.shape[:2]
    d0, p0, live0 = cells(a0)
    d1, p1, live1 = cells(a1)
    only0 = d0 & ~grown(d1) & (p1 >= 40)
    only1 = d1 & ~grown(d0) & (p0 >= 40)
    c0, c1 = largest(only0), largest(only1)
    corr = view_corr(a0, a1)
    mk = [making_at(side[s][1]) for s in ('=0', '=1')]
    warm = all(m is not None and m < 50 for m in mk)
    (lit1, edge1, lc1), (lit0, edge0, lc0) = lit_apart(a0, a1, live0 & live1)[0]
    row = dict(n=n, f0=side['=0'][0], f1=side['=1'][0], first='=0' if side['=0'][2] == 'before' else '=1', corr=corr,
               warm=warm, dark0=int(d0.sum()), dark1=int(d1.sum()), only0=len(c0), only1=len(c1),
               box0=box(c0, d0.shape, w, h) if c0 else None, box1=box(c1, d1.shape, w, h) if c1 else None,
               lit0=lit0, edge0=edge0, lit1=lit1, edge1=edge1,
               lbox0=box(lc0, d0.shape, w, h) if lc0 else None, lbox1=box(lc1, d0.shape, w, h) if lc1 else None)
    table.append(row)
    # The sheet's tile: the pair at 480 px a frame, the one-side groups boxed.
    W = 480
    ims = []
    for s, a, comp, col, lc, ln, le in (('=0', a0, c0, (255, 0, 0), lc0, lit0, edge0), ('=1', a1, c1, (0, 255, 255), lc1, lit1, edge1)):
        im = Image.fromarray(a).resize((W, int(h * W / w)))
        dr = ImageDraw.Draw(im)
        k = W / 1920.0
        if len(comp) >= 8:
            b = box(comp, d0.shape, w, h)
            dr.rectangle([b[0] * k, b[1] * k, b[2] * k, b[3] * k], outline=col, width=2)
        if ln >= 12 and le >= 4:
            b = box(lc, d0.shape, w, h)
            dr.rectangle([b[0] * k, b[1] * k, b[2] * k, b[3] * k], outline=(255, 255, 0), width=2)
        dr.text((4, 4), f'ch {n} {s} f{side[s][0]} view {corr:.2f} only {len(comp)}{"" if warm else " COLD"}', fill=(255, 0, 255))
        ims.append(im)
    tile = Image.new('RGB', (2 * W + 6, ims[0].height), (255, 0, 255))
    tile.paste(ims[0], (0, 0))
    tile.paste(ims[1], (W + 6, 0))
    tiles.append(tile)

with open(f'{out_dir}/abpairs.txt', 'w', encoding='utf-8') as o:
    def say(s):
        print(s)
        o.write(s + '\n')
    say(f'{label}: {len(table)} pairs (=0 frame, =1 frame; view = thumbnail correlation; only = cells dark on that side only)')
    for r in table:
        if isinstance(r, str):
            say(r)
            continue
        say(f"change {r['n']:3d}: =0 f{r['f0']} =1 f{r['f1']} ({r['first']} first) view {r['corr']:.2f} "
            f"{'WARM' if r['warm'] else 'COLD'} dark cells {r['dark0']}/{r['dark1']} only-=0 {r['only0']} {r['box0'] or ''} "
            f"only-=1 {r['only1']} {r['box1'] or ''}; lighter on =0 {r['lit0']} (edge {r['edge0']}) {r['lbox0'] or ''} "
            f"on =1 {r['lit1']} (edge {r['edge1']}) {r['lbox1'] or ''}")
    good = [r for r in table if not isinstance(r, str)]
    matched = [r for r in good if r['corr'] >= 0.85 and r['warm']]
    say(f'matched warm views (corr >= 0.85): {len(matched)} of {len(good)}; '
        f'one-side groups >= 20 cells: =0 only {sum(1 for r in matched if r["only0"] >= 20)}, '
        f'=1 only {sum(1 for r in matched if r["only1"] >= 20)}; >= 8 cells: =0 only {sum(1 for r in matched if r["only0"] >= 8)}, '
        f'=1 only {sum(1 for r in matched if r["only1"] >= 8)}')
    say(f'lighter on one side (>= 12 cells with a straight edge >= 4 cells, matched warm views): on =0 '
        f'{sum(1 for r in matched if r["lit0"] >= 12 and r["edge0"] >= 4)}, on =1 '
        f'{sum(1 for r in matched if r["lit1"] >= 12 and r["edge1"] >= 4)} (candidates for the eye: the sheets box them yellow)')

for i in range(0, len(tiles), per):
    group = tiles[i:i + per]
    th = group[0].height
    sheet = Image.new('RGB', (group[0].width, (th + 4) * len(group)), (40, 40, 40))
    for j, t in enumerate(group):
        sheet.paste(t, (0, j * (th + 4)))
    sheet.save(f'{out_dir}/look-{i // per:02d}.png')
print('sheets', (len(tiles) + per - 1) // per, 'in', out_dir)
