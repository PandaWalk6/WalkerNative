"""(K6) regmap.py: difference of two pictures of the same shot after each tile is re-aimed (the camera sits a few pixels
apart between runs, so a plain difference shows every edge; after re-aiming, what is left is what is drawn differently).

  python regmap.py <imgA.png> <imgB.png> <out_prefix> [--tile 128] [--reach 48] [--top 16]

Per tile of A (tile x tile): the shift of B within +-reach that best matches it (direct search on a quarter-size grey
picture, then +-4 full-size pixels on RGB mean |difference|). Residual = largest channel |A - shifted B| inside the tile.
Prints: tile shifts (median), residual share >20 and >40 over all tiles, and the --top tiles by residual >40 pixels
with their shift. Writes <out_prefix>-res.png (residual x4, half size).
"""
import sys
import numpy as np
from PIL import Image


def _unused_shift_pc(a, b, reach):
    fa, fb = np.fft.fft2(a - a.mean()), np.fft.fft2(b - b.mean())
    r = fa * np.conj(fb)
    r /= np.abs(r) + 1e-9
    c = np.real(np.fft.ifft2(r))
    h, w = c.shape
    best = None
    for dy in range(-reach, reach + 1):
        for dx in range(-reach, reach + 1):
            v = c[dy % h, dx % w]
            if best is None or v > best[0]:
                best = (v, dy, dx)
    return -best[1], -best[2]


def main():
    a = sys.argv[1:]
    A = np.asarray(Image.open(a[0]).convert('RGB')).astype(np.int16)
    B = np.asarray(Image.open(a[1]).convert('RGB')).astype(np.int16)
    out = a[2]
    t = int(a[a.index('--tile') + 1]) if '--tile' in a else 128
    reach = int(a[a.index('--reach') + 1]) if '--reach' in a else 48
    top = int(a[a.index('--top') + 1]) if '--top' in a else 16
    H, W = A.shape[:2]
    ga, gb = A.mean(axis=2), B.mean(axis=2)
    res = np.zeros((H, W), np.int16)
    tiles = []
    m = reach + 2
    q = 4  # coarse search on a quarter-size grey picture, then +-4 full-size pixels around it
    qa = np.asarray(Image.fromarray(ga.astype(np.uint8)).resize((W // q, H // q), Image.BILINEAR)).astype(np.float32)
    qb = np.asarray(Image.fromarray(gb.astype(np.uint8)).resize((W // q, H // q), Image.BILINEAR)).astype(np.float32)
    tq, rq = t // q, reach // q
    for y in range(m, H - t - m + 1, t):
        for x in range(m, W - t - m + 1, t):
            yq, xq = y // q, x // q
            ta = qa[yq:yq + tq, xq:xq + tq]
            cb = None
            for dy in range(-rq, rq + 1):
                for dx in range(-rq, rq + 1):
                    if yq + dy < 0 or xq + dx < 0 or yq + dy + tq > qb.shape[0] or xq + dx + tq > qb.shape[1]:
                        continue
                    v = float(np.abs(ta - qb[yq + dy:yq + dy + tq, xq + dx:xq + dx + tq]).mean())
                    if cb is None or v < cb[0]:
                        cb = (v, dy * q, dx * q)
            dy, dx = cb[1], cb[2]
            best = None
            for ey in range(-4, 5):
                for ex in range(-4, 5):
                    sy, sx = y + dy + ey, x + dx + ex
                    if sy < 0 or sx < 0 or sy + t > H or sx + t > W:
                        continue
                    d = np.abs(A[y:y + t, x:x + t] - B[sy:sy + t, sx:sx + t]).max(axis=2)
                    s_ = d.mean()
                    if best is None or s_ < best[0]:
                        best = (s_, sx - x, sy - y, d)
            if best is None:
                continue
            s_, sx, sy, d = best
            res[y:y + t, x:x + t] = d
            tiles.append((int((d > 40).sum()), int((d > 20).sum()), x, y, sx, sy, s_))
    n = len(tiles) * t * t
    print('%s vs %s: %d tiles of %d; shift median dx %+d dy %+d' % (a[0], a[1], len(tiles), t,
          int(np.median([r[4] for r in tiles])), int(np.median([r[5] for r in tiles]))))
    print('  residual >20: %.3f %%   >40: %.3f %%' % (100.0 * sum(r[1] for r in tiles) / n, 100.0 * sum(r[0] for r in tiles) / n))
    tiles.sort(reverse=True)
    print('  top tiles: x,y >40 px (shift dx,dy)')
    print('   ' + '  '.join('%d,%d %d (%+d,%+d)' % (x, y, b40, sx, sy) for b40, b20, x, y, sx, sy, s in tiles[:top]))
    Image.fromarray(np.clip(res * 4, 0, 255).astype(np.uint8)).resize((W // 2, H // 2)).save(out + '-res.png')
    print('  wrote', out + '-res.png')


if __name__ == '__main__':
    main()
