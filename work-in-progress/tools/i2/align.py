"""(Engineer I2) python align.py <base label> <full label> : for each captured frame of the full run, the baseline frame
of the same moment (smallest difference of 96x54 grey thumbnails, letterbox and subtitles cut), with the difference;
and for each capture, the frame line nearest to the capture's file time: pipelines being made and dropped draws."""
import os, re, sys, glob, datetime
import numpy as np
from PIL import Image
R = 'E:/crash/victory-scarlett-5080-runs'
rx = re.compile(r'^(\S+)Z.*?INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')


def thumbs(label):
    out = {}
    for f in glob.glob(f'{R}/captures-{label}/frame-*.png'):
        n = int(re.search(r'frame-(\d+)\.png', f).group(1))
        if n >= 8192:
            continue
        im = Image.open(f).convert('L')
        w, h = im.size
        im = im.crop((0, int(h * 0.08), w, int(h * 0.80))).resize((96, 54))
        out[n] = (np.asarray(im, float), os.path.getmtime(f))
    return out


def lines(label):
    L = []
    for ln in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        m = rx.search(ln)
        if m:
            t = datetime.datetime.fromisoformat(m.group(1)[:26]).replace(tzinfo=datetime.timezone.utc).timestamp()
            L.append((t, float(m.group(3)), int(m.group(4)), int(m.group(5)), int(m.group(6))))
    return L


def near(L, t):
    return min(L, key=lambda x: abs(x[0] - t)) if L else None


b, f = sys.argv[1], sys.argv[2]
B, F = thumbs(b), thumbs(f)
LB, LF = lines(b), lines(f)
print(f'{b}: {len(B)} frames; {f}: {len(F)} frames')
for lab, T, L in ((b, B, LB), (f, F, LF)):
    made = [(n, near(L, T[n][1])) for n in sorted(T)]
    busy = [(n, x[4]) for n, x in made if x and x[4] > 0]
    print(f'{lab}: captures with pipelines being made on the nearest frame line: {busy if busy else "none"}')
for n in sorted(F):
    d = sorted(((np.mean((F[n][0] - B[k][0]) ** 2) ** 0.5, k) for k in B))
    print(f'full {n}: best baseline {d[0][1]} (rms {d[0][0]:.1f}), next {d[1][1]} ({d[1][0]:.1f})')
