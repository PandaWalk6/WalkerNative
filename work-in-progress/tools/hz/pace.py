"""(Engineer H, haze study) pace.py <label>...: per run, the frame count against time, from the per-second report
lines (fps over the last interval, integrated) anchored on the power-of-two "frame presented" lines and the capture
lines; prints the time of the first report with >= 1000 draws (the 3D start) and the frame at 3D start + 0, 30, 60 ...
seconds, so runs can be lined up by time since the 3D start."""
import re, sys
from datetime import datetime
R = 'E:/crash/victory-scarlett-5080-runs'
def ts(line):
    return datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').timestamp()
for label in sys.argv[1:]:
    anchors, rep, start3d = [], [], None
    for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        if 'frame presented' in line:
            m = re.search(r'frame=(\d+)', line)
            anchors.append((ts(line), int(m.group(1))))
        elif 'frame saved path=' in line:
            m = re.search(r'frame-(\d+)\.png', line)
            if m:
                anchors.append((ts(line), int(m.group(1))))
        else:
            m = re.search(r'([\d.]+) fps, [\d.]+ ms/frame.*?(\d+) draws/frame', line)
            if m:
                t = ts(line)
                rep.append((t, float(m.group(1)), int(m.group(2))))
                if start3d is None and int(m.group(2)) >= 1000:
                    start3d = t
    anchors.sort()
    def frame_at(t):
        # last anchor before t, then integrate fps of the reports after it
        before = [a for a in anchors if a[0] <= t]
        if not before:
            return None
        t0, f0 = before[-1]
        f = f0
        prev = t0
        for (tr, fps, _) in rep:
            if tr <= t0:
                continue
            seg_end = min(tr, t)
            if seg_end > prev:
                f += fps * (seg_end - prev)
                prev = seg_end
            if tr >= t:
                break
        return int(f)
    print(f'== {label}: 3D start at {datetime.fromtimestamp(start3d).strftime("%H:%M:%S") if start3d else None}; '
          f'anchors ' + ' '.join(f'{f}@{datetime.fromtimestamp(t).strftime("%H:%M:%S")}' for t, f in anchors if f >= 1024))
    if start3d:
        print('   s after 3D start -> frame: ' + ' '.join(f'{s}:{frame_at(start3d + s)}' for s in range(0, 421, 30)))
