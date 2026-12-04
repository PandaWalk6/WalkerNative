"""(Engineer PB) bands.py <png> [...]: how posterized a capture is. Banding (a gradient drawn in steps, as through a
point sampler on a colour-grading table or a light buffer) gathers a smooth area's values on a few levels. The
game's grain hides that pixel by pixel, so the picture is blurred first (box 3) and then, over the region asked
(default: the top quarter, where the dorm's ceiling is; --all for the whole picture), the luminance histogram of the
values 8..200 (no black, no lamps) is read: "spiky" = how far each bin stands from the mean of its two neighbours,
summed, over all counted pixels (0 for a smooth spread, larger for levels with gaps between them). Compare pictures
of the same place only. Reads only."""
import sys

from PIL import Image, ImageFilter

args = [a for a in sys.argv[1:] if not a.startswith('--')]
whole = '--all' in sys.argv
for path in args:
    img = Image.open(path).convert('L').filter(ImageFilter.BoxBlur(3))
    w, h = img.size
    if not whole:
        img = img.crop((0, 0, w, h // 4))
    hist = img.histogram()
    lo, hi = 8, 200
    total = sum(hist[lo:hi + 1]) or 1
    spiky = sum(abs(hist[i] - (hist[i - 1] + hist[i + 1]) / 2) for i in range(lo + 1, hi)) / total
    print(f'{spiky:6.3f} spiky  {total:7d} px  {path}')
