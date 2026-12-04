"""(Engineer H, haze study) hazescore.py <image>[@x0,y0,x1,y1] ...: a number for haze per picture, so runs can be
compared without eyes alone. Dark channel (He et al.): for each pixel the lowest of R, G, B over a 15x15 patch (on a
960x540 copy); a clear picture has most patches near 0 (some channel dark or shadowed), a veil lifts them all.
Printed: mean dark channel (0-255), its median, the share of pixels whose dark channel is above 40, mean luma, and the
luma contrast (std). The bottom 12 % (subtitles) is left out. A crop box (in the image's own pixels) is allowed."""
import sys
import numpy as np
from PIL import Image, ImageFilter
for arg in sys.argv[1:]:
    path, box = arg, None
    if '@' in arg:
        path, b = arg.rsplit('@', 1)
        box = tuple(int(v) for v in b.split(','))
    im = Image.open(path).convert('RGB')
    if box:
        im = im.crop(box)
    im = im.resize((960, 540))
    a = np.asarray(im).astype(np.float32)[: int(540 * 0.88)]
    mn = Image.fromarray(a.min(axis=2).astype(np.uint8)).filter(ImageFilter.MinFilter(15))
    dc = np.asarray(mn).astype(np.float32)
    luma = 0.2126 * a[..., 0] + 0.7152 * a[..., 1] + 0.0722 * a[..., 2]
    print(f'{dc.mean():6.1f} {np.median(dc):6.1f} {100 * (dc > 40).mean():5.1f}%  luma {luma.mean():6.1f} sd {luma.std():5.1f}  {arg}')
