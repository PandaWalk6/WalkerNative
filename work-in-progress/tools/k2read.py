# k2read.py: reads the warped-planes runs of engineer K2 (fault-sites\warped-planes.md, section "K2").
#   python k2read.py sheet <label> <lo> <hi> <out.png>   door crops every 10th frame, to find the doorway shot's span by eye
#   python k2read.py door  <label> <lo> <hi>             doorway frames with shapes (the door4 metric) inside the span
#   python k2read.py stv   <label> <lo> <hi>             pl-stv-1: REWRITTEN SINCE THEIR LIST'S SUBMISSION per meter window,
#                                                        windows inside the span marked (by the captures' file times)
#   python k2read.py dump  <label> <lo> <hi>             pl-dump-2: draw-dumps.txt, shape frames against clean frames
# <lo> <hi>: the doorway shot's span (first and last captured frame of the guard in the open door), from `sheet`.
import sys, os, re, collections, datetime
R = 'E:/crash/victory-scarlett-5080-runs/'
BOX = (520, 170, 625, 385)


def frames(label, lo, hi):
    d = R + 'captures-%s/' % label
    return d, sorted(int(m.group(1)) for f in os.listdir(d) for m in [re.match(r'frame-(\d+)\.png$', f)] if m and lo <= int(m.group(1)) <= hi)


def door(label, lo, hi, quiet=False):
    import numpy as np
    from PIL import Image
    d, fs = frames(label, lo, hi)
    A = {}
    for f in fs:
        im = Image.open(d + 'frame-%d.png' % f).convert('RGB')
        if im.size[0] == 960:
            A[f] = np.asarray(im.crop(BOX)).astype(np.int16)
    fs = sorted(A)
    med = np.median(np.stack([A[f] for f in fs]), axis=0)
    orange = lambda a: int(((a[..., 0] > 200) & (a[..., 1] > 120)).sum())
    om = np.median([orange(A[f]) for f in fs])
    shapes = []
    for f in fs:
        a = A[f]
        red = int(((a[..., 0] > 140) & (a[..., 1] < 70) & (a[..., 2] < 70)).sum())
        dev = int((np.abs(a - med).sum(axis=2) > 150).sum())
        if orange(a) < 0.75 * om or red > 150 or dev >= 1000:
            shapes.append(f)
    if not quiet:
        print('%s doorway %d-%d: %d frames, %d with shapes (%.1f %%): %s' % (label, lo, hi, len(fs), len(shapes), 100.0 * len(shapes) / max(1, len(fs)), ' '.join(map(str, shapes))))
    return fs, set(shapes)


def sheet(label, lo, hi, out):
    from PIL import Image, ImageDraw
    d, fs = frames(label, lo, hi)
    fs = [f for f in fs if f % 10 == 0]
    tw, th, cols = BOX[2] - BOX[0], BOX[3] - BOX[1], 22
    im = Image.new('RGB', (cols * tw, ((len(fs) + cols - 1) // cols) * (th + 12)), (30, 30, 30))
    dr = ImageDraw.Draw(im)
    for i, f in enumerate(fs):
        x, y = (i % cols) * tw, (i // cols) * (th + 12)
        im.paste(Image.open(d + 'frame-%d.png' % f).convert('RGB').crop(BOX), (x, y + 12))
        dr.text((x + 2, y), str(f), fill=(255, 255, 0))
    im.save(out)
    print(out, len(fs))


def stv(label, lo, hi):
    d, fs = frames(label, lo, hi)
    # Wall-clock span of the doorway shot from the captures' file times (UTC epoch seconds).
    t0, t1 = os.path.getmtime(d + 'frame-%d.png' % fs[0]), os.path.getmtime(d + 'frame-%d.png' % fs[-1])
    rx = re.compile(r"^(\S+Z).*submit tell \(VICTORY_LEDGER_SUBMIT_TELL=verify.*?(\d+) frames, mode 2.*?"
                    r"DIFFERING FROM WHAT THE HOLD TOOK \([^)]*\) ([0-9.]+).*?REWRITTEN SINCE THEIR LIST'S SUBMISSION \([^)]*\) ([0-9.]+)"
                    r" \(and ([0-9.]+).*?bound over blocks whose list was not submitted yet[^)]*\) ([0-9.]+)(.*)$")
    ansi = re.compile(r'\x1b\[[0-9;]*m')
    inside, outside = [], []
    for line in open(R + 'bench-%s/stderr.log' % label, encoding='utf-8', errors='replace'):
        line = ansi.sub('', line)
        m = rx.search(line)
        if not m:
            continue
        t = datetime.datetime.strptime(m.group(1)[:26].rstrip('Z'), '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=datetime.timezone.utc).timestamp()
        frames_n, missed, rewritten, rewritten_open = int(m.group(2)), float(m.group(3)), float(m.group(4)), float(m.group(5))
        inn = t0 - 5 <= t <= t1 + 5
        (inside if inn else outside).append(rewritten)
        first = m.group(7).split('; first: ')[-1][:160] if '; first: ' in m.group(7) else ''
        print('%s %s frames=%d missed_by_hold=%.2f REWRITTEN=%.2f (open %.2f) %s' % (m.group(1)[11:19], 'DOOR' if inn else '    ', frames_n, missed, rewritten, rewritten_open, first))
    mean = lambda v: sum(v) / len(v) if v else float('nan')
    print('REWRITTEN per frame: doorway windows %.3f (n=%d), other windows %.3f (n=%d)' % (mean(inside), len(inside), mean(outside), len(outside)))
    print('C1 (lead a): CONFIRMED if the doorway windows read clearly above 0 (>= 0.5 a frame); KILLED if they read below 0.05.')


def dump(label, lo, hi):
    fs, shapes = door(label, lo, hi)
    span = set(fs)
    summ = collections.defaultdict(lambda: [0, 0, 0])  # op_frame -> dumps, ranges, differing
    by = {True: collections.Counter(), False: collections.Counter()}  # shape? -> (pipe, label) differing count
    frames_with = {True: collections.defaultdict(set), False: collections.defaultdict(set)}
    args = {True: collections.defaultdict(collections.Counter), False: collections.defaultdict(collections.Counter)}
    for line in open(R + 'captures-%s/draw-dumps.txt' % label, encoding='utf-8', errors='replace'):
        if line.startswith('summary '):
            kv = dict(p.split('=', 1) for p in line.split()[1:] if '=' in p)
            s = summ[int(kv['op_frame'])]
            s[0] += int(kv['dumps']); s[1] += int(kv['ranges']); s[2] += int(kv['differing'])
            continue
        m = re.match(r'id=\d+ frame=\d+ presented=\d+ op_frame=(-?\d+) list=\S+ pipe=(.*?) \| (.*)$', line.strip())
        if not m:
            continue
        f = int(m.group(1))
        if f not in span:
            continue
        pipe = m.group(2)[:110]
        k = f in shapes
        for part in m.group(3).split(' | '):
            if part.startswith('args '):
                a = re.search(r'card=\[([^\]]*)\]', part)
                if a:
                    args[k][pipe][a.group(1)] += 1
                continue
            p = re.match(r'(\S+) (0x[0-9a-f]+)\+(\d+) written=(\d) differ=(\d+)', part)
            if p and int(p.group(5)) > 0:
                by[k][(pipe, p.group(1))] += 1
                frames_with[k][(pipe, p.group(1))].add(f)
    shape_f = [f for f in fs if f in shapes and f in summ]
    clean_f = [f for f in fs if f not in shapes and f in summ]
    rate = lambda L: (sum(summ[f][2] for f in L) / max(1, len(L)), sum(1 for f in L if summ[f][2] > 0), len(L))
    print('dumped frames in the span: shape %d, clean %d (frames with no dump line: %d)' % (len(shape_f), len(clean_f), len([f for f in fs if f not in summ])))
    for name, L in (('shape', shape_f), ('clean', clean_f)):
        r = rate(L)
        print('  %s frames: differing ranges per frame %.2f; frames with any differing range %d of %d' % (name, r[0], r[1], r[2]))
    print('(pipe, table range) differing: frames with it among shape frames / among clean frames')
    keys = set(frames_with[True]) | set(frames_with[False])
    for key in sorted(keys, key=lambda k: -(len(frames_with[True][k]) / max(1, len(shape_f)) - len(frames_with[False][k]) / max(1, len(clean_f))))[:25]:
        print('  %-110s %-16s %3d / %3d   %3d / %3d' % (key[0], key[1], len(frames_with[True][key]), len(shape_f), len(frames_with[False][key]), len(clean_f)))
    print('args card words seen only in shape frames (per pipe, from the full lines):')
    for pipe in args[True]:
        only = [w for w in args[True][pipe] if w not in args[False].get(pipe, {})]
        if only:
            print('  %s: %s' % (pipe, '; '.join(only[:6])))
    print('C2: CONFIRMED if one (pipe, table range) differs in at least half of the shape frames and in at most 1 in 10 clean frames:')
    print('    that names the draw (pipe) and the input (label = shader:slot+offset; its address is on the full lines).')
    print('    KILLED if shape and clean frames have the same differing rate (no range separates them).')
    print('C3: CONFIRMED if a pipe\'s argument words take values in shape frames that clean frames never show (an instance or')
    print('    index count, a start offset); only dumps with a differing range carry their args (VICTORY_DRAW_DUMP_ALL=1 for all).')
    print('    KILLED if the shape frames\' args are among the clean frames\' values.')


if __name__ == '__main__':
    cmd, label = sys.argv[1], sys.argv[2]
    lo, hi = int(sys.argv[3]), int(sys.argv[4])
    if cmd == 'sheet':
        sheet(label, lo, hi, sys.argv[5])
    elif cmd == 'door':
        door(label, lo, hi)
    elif cmd == 'stv':
        stv(label, lo, hi)
    elif cmd == 'dump':
        dump(label, lo, hi)
