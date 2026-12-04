# sweephitch.py (engineer M1, 2026-12-04): do the room rule's sweeps line up with long frames?
# usage: python sweephitch.py <label> [...]   (from fault-sites/tools; uses stability.py's reader of the present trace)
# The 5 s housekeeping lines say how many room sweeps (or sliced episodes) ran since the line before; the present trace
# says when each frame ended. Per 5 s window: windows with a sweep against windows without, the frames over 100 ms and
# over 50 ms per window, and the longest frame. 5 s windows only: a hitch in a window with a sweep need not be the
# sweep's.
import datetime as dt
import re
import sys

import stability

HK = re.compile(r"^(\S+)Z .*memory housekeeping: card .*?room rule let go \d+ \(\d+ MB\) in (\d+) sweeps")


def windows(label):
    out, prev = [], None
    with open(f"{stability.RUNS}/bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        for line in f:
            m = HK.search(line)
            if not m:
                continue
            t = dt.datetime.strptime(m.group(1)[:26], "%Y-%m-%dT%H:%M:%S.%f").replace(tzinfo=dt.timezone.utc).timestamp()
            n = int(m.group(2))
            if prev:
                out.append((prev[0], t, n - prev[1]))
            prev = (t, n)
    return out


for label in sys.argv[1:]:
    r = stability.load(label)
    # frame end times (epoch seconds) and lengths
    frames = []
    # stability.load gives 'at' as seconds since the trace's first present; rebuild epoch times from its path's start
    trace_start = int(stability.os.path.basename(r["path"]).rsplit("-", 1)[1].split(".")[0]) / 1e9
    for at, v in zip(r["at"], r["iv"]):
        frames.append((trace_start + at, v))
    wins = windows(label)
    rows = {True: [], False: []}
    for a, b, swept in wins:
        f = [v for t, v in frames if a < t <= b]
        if len(f) < 20:
            continue
        rows[swept > 0].append((sum(1 for v in f if v > 100), sum(1 for v in f if v > 50), max(f), len(f)))
    print(f"== {label}")
    for k in (True, False):
        w = rows[k]
        if not w:
            print(f"   windows {'with' if k else 'without'} a sweep: none")
            continue
        n = len(w)
        print(f"   windows {'with' if k else 'without'} a sweep: {n}; frames over 100 ms per window {sum(x[0] for x in w) / n:.2f}, "
              f"over 50 ms {sum(x[1] for x in w) / n:.1f}; longest frame median {sorted(x[2] for x in w)[n // 2]:.0f} ms; "
              f"share of windows with a frame over 100 ms {100 * sum(1 for x in w if x[0]) / n:.0f} %")
