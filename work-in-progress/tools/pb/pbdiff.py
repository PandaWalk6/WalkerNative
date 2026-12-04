"""(Engineer PB) pbdiff.py <label A> <label B> [frame ...]: the captures two runs saved at the same frames, compared.

For each frame both runs captured (or those given): whether each was WARM by TH's rule (fewer than 50 pipelines being
made, capwarm.py), and per channel (R, G, B) the mean and 99th percentile of |A - B| (0-255) and the share of pixels
that differ by more than 8 in any channel. Banding (a gradient in steps, as through a wrong sampler) shows in the
"gaps": per channel, the empty histogram bins between the darkest and brightest value used, for A and for B; a
posterized picture has many more. Writes <out>/diff-<frame>.png (|A - B| x 8) and <out>/pair-<frame>.png (A left,
B right, full size) for viewing; <out> = fault-sites/tools/pb/diff-<A>-vs-<B>. Reads the runs only.
"""
import os
import re
import sys

from PIL import Image, ImageChops

R = 'E:/crash/victory-scarlett-5080-runs'
a, b = sys.argv[1], sys.argv[2]
want = {int(x) for x in sys.argv[3:]}
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), f'diff-{a}-vs-{b}')
os.makedirs(out, exist_ok=True)
rx = re.compile(r'(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')


def captures(label):
    """frame -> (path, being made at the frame line before it)."""
    rows, caps = [], {}
    for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        t = line[11:23]
        m = rx.search(line)
        if m:
            rows.append((t, int(m.group(3))))
        m = re.search(r'frame saved path=(.*frame-(\d+)\.png)', line)
        if m:
            before = [r for r in rows if r[0] <= t]
            caps[int(m.group(2))] = (m.group(1).strip().strip('"'), before[-1][1] if before else 10**6)
    return caps


def gaps(img):
    res = []
    for ch in img.split():
        h = ch.histogram()
        used = [i for i, n in enumerate(h) if n]
        res.append(sum(1 for i in range(used[0], used[-1] + 1) if not h[i]) if used else 0)
    return res


def pct(hist, q):
    total = sum(hist)
    run = 0
    for i, n in enumerate(hist):
        run += n
        if run >= q * total:
            return i
    return 255


ca, cb = captures(a), captures(b)
frames = sorted(set(ca) & set(cb))
if want:
    frames = [f for f in frames if f in want]
print(f'{a} vs {b}: {len(frames)} frames in both; out {out}')
print('frame  warmA warmB | mean R G B | p99 R G B | >8 any % | gaps A (R G B) | gaps B (R G B)')
for f in frames:
    (pa, wa), (pb, wb) = ca[f], cb[f]
    try:
        ia, ib = Image.open(pa).convert('RGB'), Image.open(pb).convert('RGB')
    except OSError as e:
        print(f, 'unreadable', e)
        continue
    if ia.size != ib.size:
        print(f, 'sizes differ', ia.size, ib.size)
        continue
    d = ImageChops.difference(ia, ib)
    hs = [ch.histogram() for ch in d.split()]
    n = ia.size[0] * ia.size[1]
    means = [sum(i * c for i, c in enumerate(h)) / n for h in hs]
    p99 = [pct(h, 0.99) for h in hs]
    mx = d.point(lambda v: 255 if v > 8 else 0).convert('L')
    big = sum(1 for v in mx.getdata() if v) / n * 100
    print(f'{f:5d}  {"W" if wa < 50 else "c"}{wa:<4d} {"W" if wb < 50 else "c"}{wb:<4d} | '
          f'{means[0]:4.1f} {means[1]:4.1f} {means[2]:4.1f} | {p99[0]:3d} {p99[1]:3d} {p99[2]:3d} | {big:5.1f} | '
          f'{gaps(ia)} | {gaps(ib)}')
    d.point(lambda v: min(255, v * 8)).save(os.path.join(out, f'diff-{f}.png'))
    pair = Image.new('RGB', (ia.size[0] * 2, ia.size[1]))
    pair.paste(ia, (0, 0))
    pair.paste(ib, (ia.size[0], 0))
    pair.save(os.path.join(out, f'pair-{f}.png'))
