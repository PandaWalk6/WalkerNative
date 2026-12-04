"""crop.py <png> <out.png> x0 y0 x1 y1 scale"""
import sys
from PIL import Image
a = sys.argv
im = Image.open(a[1]).convert('RGB').crop(tuple(int(v) for v in a[3:7]))
s = float(a[7]); im = im.resize((int(im.width * s), int(im.height * s)), Image.LANCZOS); im.save(a[2]); print(a[2], im.size)
