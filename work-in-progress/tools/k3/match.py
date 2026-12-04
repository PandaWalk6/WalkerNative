# K3: for each frame of run A, the frame of run B (within +-W) whose view matches best (grey 96x54 mean abs diff).
#   python match.py <labelA> <labelB> <lo> <hi> [W]
import sys, os, re
import numpy as np
from PIL import Image
R = 'E:/crash/victory-scarlett-5080-runs/'
a, b, lo, hi = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
W = int(sys.argv[5]) if len(sys.argv) > 5 else 150
def frames(l):
    d = R + 'captures-%s/' % l
    return {int(m.group(1)): d + f for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m}
def thumb(p):
    return np.asarray(Image.open(p).convert('L').resize((96, 54))).astype(np.float32)
A, B = frames(a), frames(b)
TB = {}
for f in sorted(A):
    if not lo <= f <= hi: continue
    ta = thumb(A[f])
    best = None
    for g in sorted(B):
        if abs(g - f) > W or g < 1500: continue
        if g not in TB: TB[g] = thumb(B[g])
        d = float(np.abs(ta - TB[g]).mean())
        if best is None or d < best[0]: best = (d, g)
    print(f, '->', best[1] if best else None, 'diff %.1f' % best[0] if best else '')
