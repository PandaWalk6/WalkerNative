"""(Engineer TN1) abcap.py <label> [--sheets]: the frame pairs VICTORY_CAPTURE_AB saved around changes of an A/B
phase (one presented 1-3 frames before the change, one 4 frames after it), from the run's stderr.log and its
captures folder (captures-<label>). Per pair: the change, which side each frame is (the switch named in the log's
"A/B phase" line), whether the pipelines were warm at the time (capwarm's rule: < 50 being made), and per frame the
share of exact-black pixels and the mean brightness inside the picture (letterbox rows left out).
--sheets: also writes captures-<label>\\pairs\\change-<n>.png, the two frames side by side (the =0 side LEFT, the
=1 side RIGHT, whatever the order in time), for looking at by eye. Writes only into that folder."""
import os, re, sys
R = 'E:/crash/victory-scarlett-5080-runs'
label = sys.argv[1]
sheets = '--sheets' in sys.argv
switch = 'VICTORY_BIND_NATIVE'
cap = f'{R}/captures-{label}'
rx_b = re.compile(r'A/B capture \(engineer TN1, VICTORY_CAPTURE_AB\): frame (\d+) before change (\d+) \(phase (\d+) bits (\d+)\)')
rx_a = re.compile(r'A/B capture \(engineer TN1, VICTORY_CAPTURE_AB\): frame (\d+) after change (\d+) \(phase (\d+) bits (\d+)\)')
rx_ab = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]')
rx_frame = re.compile(r'fps, ([\d.]+) ms/frame.*?(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')
names = {}
pairs = {}
rows = []
for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    m = rx_ab.search(line)
    if m:
        names[int(m.group(2))] = switch in m.group(3)
    m = rx_b.search(line)
    if m:
        pairs.setdefault(int(m.group(2)), {})['before'] = (int(m.group(1)), int(m.group(4)), line[:19])
    m = rx_a.search(line)
    if m:
        pairs.setdefault(int(m.group(2)), {})['after'] = (int(m.group(1)), int(m.group(4)), line[:19])
    m = rx_frame.search(line)
    if m:
        rows.append((line[:26], int(m.group(4)), int(m.group(3))))


def side(bits):
    # One switch in the A/B: bit 0 is it (more switches: the lowest bit is the first named).
    return '=1' if bits & 1 else '=0'


def stats(path):
    try:
        from PIL import Image
        import numpy as np
    except ImportError:
        return None
    if not os.path.exists(path):
        return None
    a = np.asarray(Image.open(path).convert('RGB')).astype(np.int32)
    rowsum = a.sum(axis=(1, 2))
    live = rowsum > 0
    inside = a[live] if live.any() else a
    black = (inside.sum(axis=-1) == 0).mean() * 100
    return black, inside.mean()


def warm_at(t):
    before = [r for r in rows if r[0][:19] <= t]
    return before[-1][1] if before else None


print(f'{label}: {len(pairs)} changes with captures')
for n in sorted(pairs):
    p = pairs[n]
    out = [f'change {n:3d}:']
    files = {}
    for k in ('before', 'after'):
        if k not in p:
            out.append(f'{k} -')
            continue
        f, bits, t = p[k]
        path = f'{cap}/frame-{f}.png'
        s = stats(path)
        making = warm_at(t)
        files[side(bits)] = path
        out.append(f'{k} frame {f} ({side(bits)}, {"WARM" if making is not None and making < 50 else f"{making} being made"})'
                   + (f' black {s[0]:.2f} % mean {s[1]:.1f}' if s else (' MISSING' if not os.path.exists(path) else '')))
    print(' '.join(out))
    if sheets and len(files) == 2 and all(os.path.exists(v) for v in files.values()):
        from PIL import Image
        a, b = Image.open(files['=0']), Image.open(files['=1'])
        sheet = Image.new('RGB', (a.width + b.width + 8, max(a.height, b.height)), (255, 0, 255))
        sheet.paste(a, (0, 0))
        sheet.paste(b, (a.width + 8, 0))
        os.makedirs(f'{cap}/pairs', exist_ok=True)
        sheet.save(f'{cap}/pairs/change-{n:03d}.png')
