# K4: two runs' captures of the same frame numbers: mean abs difference (0-255) over a box, per frame.
#   python framediff.py <labelA> <labelB> <x0,y0,x1,y1> [lo hi]
import sys, os, re
import numpy as np
from PIL import Image
R = 'E:/crash/victory-scarlett-5080-runs/'
a, b, box = sys.argv[1], sys.argv[2], tuple(int(v) for v in sys.argv[3].split(','))
lo, hi = (int(sys.argv[4]), int(sys.argv[5])) if len(sys.argv) > 5 else (0, 1 << 30)
def frames(l):
    d = R + 'captures-%s/' % l
    return {int(m.group(1)): d + f for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m}
A, B = frames(a), frames(b)
for f in sorted(set(A) & set(B)):
    if not lo <= f <= hi: continue
    x = np.asarray(Image.open(A[f]).convert('RGB').crop(box)).astype(np.int16)
    y = np.asarray(Image.open(B[f]).convert('RGB').crop(box)).astype(np.int16)
    d = np.abs(x - y)
    print('%5d mean %.2f  >40: %5.2f %%' % (f, d.mean(), 100.0 * (d.max(axis=2) > 40).mean()))
