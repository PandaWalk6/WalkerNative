"""python tbgame.py <bench dir> [switch] [--skip 1] [--from 10]

Engineer TB1 (translation bench). The game's own side of a run made with VICTORY_TBENCH and VICTORY_AB=<s>,<switch>:
from stderr.log, the translation figure of every second (the 'list calls translated by threads of ours per frame
(VICTORY_THIN)' line: calls and thread-ms a frame) is put into the A/B phase it falls in (the first --skip seconds of
each phase left out), only between --from seconds after the route's anchor and the moment the bench armed (the
moving route; a phase that began before that is left out whole). Per phase:
calls a frame, thread-ms a frame, microseconds a call. Then each ON phase against the mean of its OFF neighbours:
the switch's effect on microseconds a call as the game measured it. Last, the bench's own report lines (tbench|)."""
import sys, re, datetime, argparse, statistics

ap = argparse.ArgumentParser()
ap.add_argument("bench")
ap.add_argument("switch", nargs="?", default=None)
ap.add_argument("--skip", type=float, default=1.0)
ap.add_argument("--from", dest="start", type=float, default=10.0)
args = ap.parse_args()

ANSI = re.compile(r"\x1b\[[0-9;]*m")
TS = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z")
PH = re.compile(r"A/B phase (\d+) bits (\d+) on \[(.*?)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+)")
THIN = re.compile(r"list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms \(all threads\)")


def when(line):
    m = TS.match(line)
    if not m:
        return None
    return datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()


phases, thins, report = [], [], []
anchor = armed = held = None
for raw in open(f"{args.bench}/stderr.log", errors="replace"):
    line = ANSI.sub("", raw.rstrip("\n"))
    t = when(line)
    if t is None:
        continue
    if "tbench: the route's anchor" in line and anchor is None:
        anchor = t
    elif "tbench: armed" in line:
        armed = t
    elif "tbench: the title is held" in line:
        held = t
    if "tbench| " in line:
        report.append(line.split("tbench| ", 1)[1])
    m = PH.search(line)
    if m:
        names = [s.strip() for s in m.group(3).split(",") if s.strip()]
        phases.append({"n": int(m.group(1)), "bits": int(m.group(2)), "on": names, "end": t,
                       "frames": int(m.group(4)), "median": float(m.group(6))})
        continue
    m = THIN.search(line)
    if m:
        thins.append((t, int(m.group(1)), float(m.group(2))))

for i, p in enumerate(phases):
    p["start"] = phases[i - 1]["end"] if i else p["end"] - 10
lo = anchor + args.start if anchor else 0
hi = armed if armed else (held if held else float("inf"))
utc = lambda t: datetime.datetime.fromtimestamp(t, datetime.timezone.utc).strftime("%H:%M:%S")
print(f"route window: from {utc(lo) if anchor else '-'} ({args.start:.0f} s after the anchor) to the arming "
      f"{utc(hi) if armed else '-'} ({(hi - lo):.0f} s)")
rows = []
for p in phases:
    if p["start"] < lo or p["end"] > hi:
        continue
    secs = [x for x in thins if x[0] - 1.0 >= p["start"] + args.skip - 1e-6 and x[0] <= p["end"] + 1e-6]
    if not secs:
        continue
    calls = sum(x[1] for x in secs) / len(secs)
    ms = sum(x[2] for x in secs) / len(secs)
    on = (args.switch in p["on"]) if args.switch else bool(p["bits"])
    rows.append({"n": p["n"], "on": on, "secs": len(secs), "calls": calls, "ms": ms, "us": ms * 1000 / calls,
                 "median": p["median"]})
print("phase | on | seconds | calls a frame | thread-ms a frame | us a call | frame median ms")
for r in rows:
    print(f"{r['n']} | {int(r['on'])} | {r['secs']} | {r['calls']:.0f} | {r['ms']:.1f} | {r['us']:.3f} | {r['median']:.1f}")
pairs = []
for i, r in enumerate(rows):
    if not r["on"]:
        continue
    nb = [rows[j] for j in (i - 1, i + 1) if 0 <= j < len(rows) and not rows[j]["on"]]
    if not nb:
        continue
    off_us = sum(x["us"] for x in nb) / len(nb)
    off_ms = sum(x["ms"] for x in nb) / len(nb)
    pairs.append((r["us"] - off_us, (r["us"] - off_us) / off_us, r["ms"] - off_ms))
if pairs:
    d = [p[0] for p in pairs]
    rel = [p[1] for p in pairs]
    mean = statistics.mean(d)
    sd = statistics.stdev(d) if len(d) > 1 else float("nan")
    ci = 1.96 * sd / len(d) ** 0.5 if len(d) > 1 else float("nan")
    print(f"GAME A/B ({args.switch or 'any switch'}): ON minus OFF neighbours, {len(pairs)} pairs: "
          f"{mean:+.3f} us a call ({100 * statistics.mean(rel):+.1f} %), 95 % interval {mean - ci:+.3f}..{mean + ci:+.3f}; "
          f"thread-ms a frame {statistics.mean(p[2] for p in pairs):+.1f} (call counts differ between phases: read us a call)")
else:
    print("no ON/OFF pairs in the route window")
if report:
    print("\nBENCH REPORT (tbench| lines):")
    for l in report:
        print(l)
