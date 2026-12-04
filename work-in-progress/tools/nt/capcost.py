# capcost.py (engineer NT1): the longest frame within +-0.5 s of each capture of a run (does a capture make a long
# frame?). usage: python capcost.py <label>   (from victory-scarlett-5080-runs)
import os, re, sys, datetime as dt
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
import stability  # noqa: E402

label = sys.argv[1]
r = stability.load(label)
start = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
caps = []
for l in open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace"):
    m = re.search(r"frame saved path=.*frame-(\d+)\.png", l)
    if m:
        t = dt.datetime.strptime(l[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
        caps.append((int(m.group(1)), t))
longest = []
for f, t in caps:
    near = [iv for at, iv in zip(r['at'], r['iv']) if abs(start + at - t) <= 0.5]
    if near:
        longest.append(max(near))
        print(f"frame {f:6d}: longest frame within 0.5 s {max(near):7.1f} ms")
if longest:
    print(f"captures {len(longest)}, with a frame over 150 ms near: {sum(1 for x in longest if x > 150)}")
