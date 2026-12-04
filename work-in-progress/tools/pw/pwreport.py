"""PW1: what the pipeline waits cost in a finished run, from its present trace and its log. Reads only.

    python pwreport.py <label> [--from S] [--to S] [--keep-captures]

Times are seconds after the run's first present (as stability.py counts). Prints:
  1. frames over 150 / 300 ms from --from (default: the scored start) to --to (default: the end), the longest, p99,
     missed frames (> 35 ms) - with the frames holding a picture save left out unless --keep-captures;
  2. every frame over 150 ms in play with the pipeline lines of the 1.5 s before it (first drops, waits spent);
  3. the PW1 account of every pipeline a draw asked for before it was made (unseen ones marked), sorted by time;
  4. frame times while a raised (hurried) worker was compiling (the lead's condition 2), against the run's median.
"""
import re
import statistics
import sys
from datetime import datetime, timezone

sys.path.insert(0, "E:/crash/victory-scarlett-5080-runs/fault-sites/tools")
import stability  # noqa: E402

args = sys.argv[1:]
label = args[0]
keep_captures = "--keep-captures" in args
t_from = float(args[args.index("--from") + 1]) if "--from" in args else None
t_to = float(args[args.index("--to") + 1]) if "--to" in args else None

r = stability.load(label, skip=0)
start = float(r["path"].rsplit("-", 1)[1].split(".")[0]) / 1e9
ivs = list(zip(r["at"], r["iv"]))  # (end of the interval, s after first present; ms)
res = {}
import json, os  # noqa: E401,E402
rj = os.path.join(stability.RUNS, "bench-" + label, "result.json")
if os.path.exists(rj):
    with open(rj, encoding="utf-8-sig") as fh:
        res = json.load(fh)
anchor = None
if res.get("scene_at"):
    anchor = datetime.strptime(res["scene_at"], "%m/%d/%Y %H:%M:%S %z").timestamp() - start
lo = t_from if t_from is not None else (anchor if anchor is not None else 120.0)
hi = t_to if t_to is not None else 1e9

ts = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z")


def sec(line):
    m = ts.match(line)
    return datetime.fromisoformat(m.group(1)).replace(tzinfo=timezone.utc).timestamp() - start if m else None


saves, events, made, raised_lines = [], [], [], []
log = os.path.join(stability.RUNS, "bench-" + label, "stderr.log")
# --log <file>: the run's relevant lines extracted beforehand (grep -E "frame saved|begin to be dropped|wait is spent|
# is made \(PW1\)|not asked for again"), so that a busy machine is spared the pass over the whole log.
if "--log" in args:
    log = args[args.index("--log") + 1]
with open(log, encoding="utf-8", errors="replace") as f:
    for line in f:
        if "frame saved" in line:
            saves.append(sec(line))
        elif "begin to be dropped" in line or "wait is spent" in line:
            m = re.search(r"pipeline=(.*?)(?: state=| waited_ms=| n=|$)", line)
            events.append((sec(line), "DROP" if "begin to be dropped" in line else "SPENT", m.group(1)[:90] if m else ""))
        elif "is made (PW1)" in line:
            kv = dict(re.findall(r"(\w+)=([^ ]+)", line.split("INFO", 1)[1]))
            m = re.search(r"pipeline=(.*?) unseen=", line)
            kv["pipeline"] = m.group(1) if m else "?"
            kv["t"] = sec(line)
            made.append(kv)


def captured(a, b):
    return any(a - 0.05 <= s <= b + 0.05 for s in saves)


kept = []
for end, ms in ivs:
    if end < lo or end > hi:
        continue
    if not keep_captures and captured(end - ms / 1000.0, end):
        continue
    kept.append((end, ms))
vals = sorted(ms for _, ms in kept)
n = len(vals)
if n == 0:
    raise SystemExit("no frames counted")
p99 = vals[int(0.99 * (n - 1))]
print(f"{label}: frames {lo:.0f}-{min(hi, kept[-1][0]):.0f} s after the first present"
      f"{'' if keep_captures else ' (picture-save frames left out: %d)' % sum(1 for e, m in ivs if lo <= e <= hi and captured(e - m / 1000.0, e))}")
print(f"  frames {n}, median {statistics.median(vals):.1f} ms, p99 {p99:.1f}, longest {vals[-1]:.0f}, "
      f"over 35 ms {100.0 * sum(v > 35 for v in vals) / n:.2f} %, over 100 ms {sum(v > 100 for v in vals)}, "
      f"over 150 ms {sum(v > 150 for v in vals)} ({sum(v for v in vals if v > 150) / 1000:.1f} s), "
      f"over 300 ms {sum(v > 300 for v in vals)} ({sum(v for v in vals if v > 300) / 1000:.1f} s)")
# A frame is a pipeline frame if it overlaps the time from the first ask to the making of a pipeline that some draw
# waited for (the PW1 lines), or has a first drop / spent wait in the 1.5 s before it.
windows = [(kv["t"] - float(kv.get("ask_to_made_ms", 0)) / 1000.0, kv["t"]) for kv in made if int(kv.get("waits", 0)) > 0]


def near_pipeline(end, ms):
    a = end - ms / 1000.0
    return any(a <= w1 and end >= w0 for w0, w1 in windows) or any(a - 1.5 <= e[0] <= end for e in events)


if "--summary" in args:
    def q(xs, p):
        xs = sorted(xs)
        return xs[int(p * (len(xs) - 1))] if xs else float("nan")
    for cut in (150, 300, 500):
        big = [(e, m) for e, m in kept if m > cut]
        pipe = [(e, m) for e, m in big if near_pipeline(e, m)]
        print(f"  over {cut} ms: {len(big)} frames ({sum(m for _, m in big) / 1000:.1f} s); with a pipeline drop or spent wait in the "
              f"1.5 s before: {len(pipe)} ({sum(m for _, m in pipe) / 1000:.1f} s); others {len(big) - len(pipe)}")
    play = [kv for kv in made if kv["t"] >= lo]
    f = lambda k: [float(kv.get(k, 0)) for kv in play]
    print(f"  pipelines asked for before made (made from {lo:.0f} s): {len(play)}, unseen {sum(kv.get('unseen') == 'true' for kv in play)}, "
          f"raised {sum(kv.get('raised') == 'true' for kv in play)}")
    for k in ("ask_to_made_ms", "translate_ms", "compile_ms", "worker_cpu_ms", "waited_ms"):
        xs = f(k)
        print(f"    {k:15s} median {q(xs, .5):7.0f}  p90 {q(xs, .9):7.0f}  max {max(xs) if xs else 0:7.0f}  sum {sum(xs) / 1000:7.1f} s")
    print(f"    draws dropped {sum(int(kv.get('dropped', 0)) for kv in play)}, asks without a wait {sum(int(kv.get('skipped', 0)) for kv in play)}, "
          f"waits {sum(int(kv.get('waits', 0)) for kv in play)}")
    skipped = [kv for kv in play if int(kv.get("dropped", 0)) > 0]
    if skipped and "missing_ms" in skipped[0]:
        ms_missing = [float(kv.get("missing_ms", 0)) for kv in skipped]
        print(f"  pipelines whose draws were dropped (from {lo:.0f} s): {len(skipped)}; object missing median {q(ms_missing, .5):.0f} ms, "
              f"p90 {q(ms_missing, .9):.0f}, longest {max(ms_missing):.0f}")
        for kv in sorted(skipped, key=lambda kv: -float(kv.get("missing_ms", 0)))[:40]:
            print(f"    {kv['t']:8.1f} missing {float(kv.get('missing_ms', 0)):6.0f} ms  dropped {kv.get('dropped'):>5s}  waited {float(kv.get('waited_ms', 0)):5.0f} ms  {kv['pipeline'][:95]}")
    lost = []
    with open(log, encoding="utf-8", errors="replace") as fh:
        for line in fh:
            if "not asked for again" in line and (sec(line) or 0) >= lo:
                m = re.search(r"pipeline=(.*?) dropped=(\d+) waited_ms=(\d+) screen=(\w+) unseen=(\w+)", line)
                if m:
                    lost.append((sec(line), m.group(1)[:100], m.group(2), m.group(3), m.group(5)))
    print(f"  pipelines whose draws were dropped and not asked for again 3 s after made (from {lo:.0f} s): {len(lost)}")
    for t, what, d, w, u in lost:
        print(f"    {t:8.1f} dropped {d:>4s} waited {w:>5s} ms unseen {u:5s} {what}")
    raise SystemExit(0)

print()
print("frames over 150 ms, with the pipeline lines of the 1.5 s before each:")
for end, ms in kept:
    if ms <= 150:
        continue
    near = [e for e in events if end - ms / 1000.0 - 1.5 <= e[0] <= end]
    tag = " PIPELINE" if near else ""
    print(f"  {end:8.3f} s  {ms:6.0f} ms{tag}")
    for t, kind, what in near[:4]:
        print(f"      {t:8.3f} {kind:5s} {what}")
print()
print("pipelines a draw asked for before they were made (PW1 lines; t = when made):")
print("      t   unseen  ask->made  transl  compile  cpu   raised waits waited  skipped dropped  pipeline")
tot_wait = 0.0
for kv in made:
    if kv["t"] < lo - 60:
        continue
    w = float(kv.get("waited_ms", 0))
    tot_wait += w
    print(f"  {kv['t']:8.2f}  {kv.get('unseen', '?'):5s}  {kv.get('ask_to_made_ms', '?'):>7s}  {float(kv.get('translate_ms', 0)):6.0f}"
          f"  {float(kv.get('compile_ms', 0)):7.0f}  {float(kv.get('worker_cpu_ms', 0)):5.0f}  {kv.get('raised', '?'):5s}"
          f"  {kv.get('waits', '?'):>4s}  {w:6.0f}  {kv.get('skipped', '?'):>6s}  {kv.get('dropped', '?'):>6s}   {kv['pipeline'][:80]}")
print(f"  waited in all: {tot_wait / 1000:.2f} s over {len(made)} pipelines")
print()
med = statistics.median(vals)
win = []
for kv in made:
    if kv.get("raised") != "true":
        continue
    made_t = kv["t"]
    ask = made_t - float(kv.get("ask_to_made_ms", 0)) / 1000.0
    win.append((ask, made_t))
if win:
    inside = [ms for end, ms in kept if any(a <= end <= b for a, b in win)]
    if inside:
        s = sorted(inside)
        print(f"frames while a raised worker compiled ({len(win)} pipelines, {len(s)} frames): median {statistics.median(s):.1f} ms "
              f"(run {med:.1f}), p90 {s[int(0.9 * (len(s) - 1))]:.1f}, longest {s[-1]:.0f}, over 100 ms {sum(v > 100 for v in s)}")
