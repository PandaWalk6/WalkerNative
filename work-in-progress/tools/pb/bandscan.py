"""(Engineer PB) bandscan.py [since YYYY-MM-DD] > out.tsv: every bench run since the date that saved captures, with its
static-sampler settings and how posterized its captures are (bands.py's "spiky" over the top quarter of each
frame-<n>.png, n >= 1000): frames read, median, 90th percentile, most, and how many frames read over 0.3 (banded
frames read 0.4-0.9, smooth ones 0.05-0.10 at the prison dorm; other places may differ, so look at the frames of
a run before calling it). Heavy (reads every capture): run it through safe-build.ps1. Reads only."""
import datetime as dt
import glob
import os
import re
import sys

from PIL import Image, ImageFilter

R = 'E:/crash/victory-scarlett-5080-runs'
since = dt.datetime.strptime(sys.argv[1] if len(sys.argv) > 1 else '2026-11-29', '%Y-%m-%d')


def spiky(path):
    img = Image.open(path).convert('L').filter(ImageFilter.BoxBlur(3))
    w, h = img.size
    hist = img.crop((0, 0, w, h // 4)).histogram()
    total = sum(hist[8:201]) or 1
    return sum(abs(hist[i] - (hist[i - 1] + hist[i + 1]) / 2) for i in range(9, 200)) / total


print('label\tstarted\tblobs\torder\tsamplers_made\tcache\tframes\tmedian\tp90\tmost\tover0.3\tworst_frame')
for d in sorted(glob.glob(f'{R}/bench-*')):
    label = os.path.basename(d)[6:]
    cap = f'{R}/captures-{label}'
    env = f'{d}/env.txt'
    if not (os.path.isdir(cap) and os.path.exists(env)):
        continue
    started = dt.datetime.fromtimestamp(os.path.getmtime(env))
    if started < since:
        continue
    e = {}
    for line in open(env, errors='replace'):
        if '=' in line:
            k, v = line.strip().split('=', 1)
            e[k] = v
    frames = []
    for p in glob.glob(f'{cap}/frame-*.png'):
        m = re.match(r'frame-(\d+)\.png$', os.path.basename(p))
        if m and int(m.group(1)) >= 1000:
            try:
                frames.append((spiky(p), int(m.group(1))))
            except OSError:
                pass
    if not frames:
        continue
    vals = sorted(v for v, _ in frames)
    worst = max(frames)
    print('\t'.join(str(x) for x in [
        label, started.strftime('%m-%d %H:%M'), e.get('VICTORY_STATIC_SAMPLER_BLOBS', '-'),
        e.get('VICTORY_SAMPLER_ORDER', '-'), e.get('VICTORY_SAMPLERS_MADE', '-'),
        e.get('VICTORY_CACHE_DIR', '-').split('\\')[-1] if 'cache-async' in e.get('VICTORY_CACHE_DIR', '') else e.get('VICTORY_CACHE_DIR', '-').split('\\')[-2:-1][0] if '\\' in e.get('VICTORY_CACHE_DIR', '') else '-',
        len(vals), f'{vals[len(vals) // 2]:.3f}', f'{vals[int(len(vals) * 0.9)]:.3f}', f'{worst[0]:.3f}',
        sum(1 for v in vals if v > 0.3), worst[1]]), flush=True)
