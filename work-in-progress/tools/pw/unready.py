"""PW1: pipelines of a run that were not ready at their first bind in play, from the run's log.

    python unready.py <label> [play_from_s]

For each title pipeline (by its pointer in the "first bind" lines) first bound after play_from_s (seconds after the first
present; default 52): its shaders, the first bind, when each shader was translated (if after the first bind), when its
host pipeline was made, and whether its draws began to be dropped. A pipeline whose host pipeline line comes AFTER the
first bind was not ready when a draw asked for it (made in play); one made before it was started at creation (known).
Prints one line per such pipeline and the shader combinations for VICTORY_PIPELINE_UNSEEN. Reads only.
"""
import re
import sys
from datetime import datetime, timezone

label = sys.argv[1]
play_from = float(sys.argv[2]) if len(sys.argv) > 2 else 52.0
log = f"E:/crash/victory-scarlett-5080-runs/bench-{label}/stderr.log"

ts = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z")
first_present = None
binds = {}        # pointer -> [t, frame, [(stage, hash)]]
translated = {}   # hash -> t
made = []         # (t, combo)
dropped = {}      # combo -> (t, name, state)


def sec(line):
    m = ts.match(line)
    return datetime.fromisoformat(m.group(1)).replace(tzinfo=timezone.utc).timestamp() if m else None


with open(log, encoding="utf-8", errors="replace") as f:
    for line in f:
        if "first bind pipeline=" in line:
            t = sec(line)
            m = re.search(r"pipeline=(0x[0-9a-f]+) frame=(\d+) stage=\"(\w+)\".*hash=([0-9a-f]+)", line)
            if m:
                e = binds.setdefault(m.group(1), [t, int(m.group(2)), []])
                e[2].append((m.group(3), m.group(4)))
        elif "shader translated" in line:
            m = re.search(r"hash=([0-9a-f]+)", line)
            if m and m.group(1) not in translated:
                translated[m.group(1)] = sec(line)
        elif "victory_gpu::pipeline::host: host" in line and "pipeline shaders=[" in line:
            m = re.search(r"shaders=\[([^\]]*)\]", line)
            combo = "+".join(x.split()[1] for x in m.group(1).split(", "))
            made.append((sec(line), combo))
        elif "begin to be dropped" in line:
            m = re.search(r"pipeline=(.*?) state=(.*?) scene_input", line)
            parts = re.findall(r"(\w+) ([0-9a-f]{16})(?: (\S+))?", m.group(1))
            combo = "+".join(p[1] for p in parts)
            names = " + ".join(p[2] or p[1] for p in parts)
            dropped.setdefault(combo, (sec(line), names, m.group(2)))

# The first present, as stability.py counts it: the start of the run's present trace (frame-meter).
sys.path.insert(0, "E:/crash/victory-scarlett-5080-runs/fault-sites/tools")
import stability  # noqa: E402

r = stability.load(label, skip=0)
fp = float(r["path"].rsplit("-", 1)[1].split(".")[0]) / 1e9

made_at = {}
for t, combo in made:
    made_at.setdefault(combo, []).append(t)

rows = []
for ptr, (t, frame, shaders) in binds.items():
    if t - fp < play_from:
        continue
    combo = "+".join(h for _, h in shaders)
    after = [m for m in made_at.get(combo, []) if m >= t - 0.0005]
    before = [m for m in made_at.get(combo, []) if m < t - 0.0005]
    late_tr = [(h, translated.get(h)) for _, h in shaders if translated.get(h, 0) and translated[h] >= t]
    if before and not after:
        continue  # made before its first bind: known, started at creation
    if not after and combo not in dropped:
        continue  # a library load answered within the same moment, or nothing logged
    m = min(after) if after else None
    d = dropped.get(combo)
    rows.append((t - fp, frame, ptr, combo, (m - t) if m else None, d, late_tr))

rows.sort()
print(f"{label}: first present {fp:.3f}; pipelines first bound after +{play_from:.0f} s and made after the bind")
for t, frame, ptr, combo, wait, d, late in rows:
    tr = ",".join(f"{h[:6]}+{(x - fp - t):.2f}" for h, x in late)
    name = d[1] if d else ""
    print(f"{t:8.3f} f{frame} {combo:35s} made +{wait if wait is None else round(wait, 3)} s  dropped={'yes ' + d[2] if d else 'no'}  translated-after-bind: {tr or '-'}  {name}")
print()
combos = sorted({r[3] for r in rows})
print(f"{len(combos)} combinations:")
print(",".join(combos))
