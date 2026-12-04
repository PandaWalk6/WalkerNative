"""(Engineer TH) capwarm.py <label> [frames...]: for each saved capture of a run (or the frames given), the per-second
frame line nearest before it: pipelines being made, draws dropped for want of a host pipeline, ms a frame; WARM when
fewer than 50 pipelines were being made (the rule for judging a picture)."""
import re, sys
R = 'E:/crash/victory-scarlett-5080-runs'
label = sys.argv[1]
want = {int(x) for x in sys.argv[2:]}
rows, caps = [], []
rx = re.compile(r'fps, ([\d.]+) ms/frame.*?(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')
for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    # (TH3, 2026-12-01) The full date and time, not the clock alone: a run crossing midnight UTC got one line for all.
    t = line[:26]
    m = rx.search(line)
    if m:
        rows.append((t, float(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4))))
    m = re.search(r'frame saved path=.*frame-(\d+)\.png', line)
    if m:
        caps.append((t, int(m.group(1))))
for t, f in caps:
    if want and f not in want:
        continue
    if f < 1000:
        continue
    before = [r for r in rows if r[0] <= t]
    if not before:
        continue
    _, ms, draws, dropped, making = before[-1]
    print(f'{label} frame {f:5d} at {t[11:19]}:{making:5d} being made, {dropped:5d} dropped, {draws:5d} draws, {ms:6.1f} ms  '
          f'{"WARM" if making < 50 else "not warm"}')
