"""PW1: the store pair's account of one run (pw-store3 / pw-store4), from its extracted log. Reads only.

    python -I pairsum.py <label> <extracted log>

The extracted log is made beforehand (through safe-build) with
    grep -E "pipeline gate|the world is on screen|pipeline store \\(PW1\\)|loaded from the store in play|made in play without|is made \\(PW1\\)|memory housekeeping|memory of textures|DEVICE|device removed|DeviceRemoved|887[Aa]000[5-7]|has been suspended| ERROR |pad route|held by the start-up gate|took long \\(PW1\\)"
and the run's first log line is read from stderr.log (one line). Times are seconds after that first line
(the process start, to the log's resolution). Play is from the gate's opening (with option C the harness's scene).
"""
import os
import re
import statistics
import sys
from datetime import datetime, timezone

label, ext = sys.argv[1], sys.argv[2]
RUNS = "E:/crash/victory-scarlett-5080-runs"
ts = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z")


def t_of(line):
    m = ts.match(line)
    return datetime.fromisoformat(m.group(1)).replace(tzinfo=timezone.utc).timestamp() if m else None


with open(os.path.join(RUNS, "bench-" + label, "stderr.log"), encoding="utf-8", errors="replace") as fh:
    for first in fh:
        if t_of(first) is not None:
            break
t0 = t_of(first)


def kv(line):
    body = line.split("INFO", 1)[-1]
    return dict(re.findall(r"(\w+)=(\"[^\"]*\"|[^ ]+)", body))


def q(xs, p):
    xs = sorted(xs)
    return xs[int(p * (len(xs) - 1))] if xs else float("nan")


world = gate_first = gate_open = None
gate_open_line = ""
store_lines, loads, made_play, made_acc, house, textures, bad, held_lines = [], [], [], [], [], [], [], 0
anchor = None
failures, pending_last, counts_last = [], None, None
with open(ext, encoding="utf-8", errors="replace") as fh:
    for line in fh:
        t = t_of(line)
        if t is None:
            continue
        s = t - t0
        if "the world is on screen (a present of 1,000" in line and world is None:
            world = s
        elif "pipeline gate: the world is on screen" in line:
            gate_first = s
        elif "pipeline gate open" in line:
            gate_open, gate_open_line = s, line
        elif "pipeline store (PW1)" in line:
            store_lines.append((s, line))
        elif "loaded from the store in play (PW1)" in line:
            d = kv(line)
            m = re.search(r"pipeline=(.*)$", line.strip())
            loads.append((s, float(d.get("ms", 0)), float(d.get("worker_cpu_ms", 0)), m.group(1) if m else ""))
        elif "made in play without a stored file" in line:
            made_play.append((s, float(kv(line).get("ms", 0))))
        elif "is made (PW1)" in line:
            d = kv(line)
            d["t"] = s
            made_acc.append(d)
        elif "memory housekeeping" in line:
            house.append((s, line))
        elif "memory of textures" in line:
            textures.append((s, line))
        elif "held by the start-up gate" in line:
            held_lines += 1
        elif "pad route: the anchor" in line:
            anchor = s
        elif "does not translate" in line or "host pipeline failed" in line:
            m = re.search(r'(hash=\w+|pipeline=.*? key=\S+)', line)
            failures.append((s, ("translate " if "does not translate" in line else "host ") + (m.group(1) if m else "?")))
        elif "pipelines pending:" in line:
            pending_last = (s, line)
        elif "pipelines (PW1)" in line:
            counts_last = (s, line)
        elif re.search(r"DEVICE_REMOVED|device removed|DeviceRemoved|887[Aa]000[5-7]|has been suspended| ERROR ", line):
            bad.append(line.strip()[:300])

play = gate_open if gate_open is not None else world
print(f"{label}: times in s after the process's first log line")
print(f"  world on screen {world}, gate began {gate_first}, gate opened {gate_open}, pad anchor {anchor}; "
      f"5-s lines named as held by the gate: {held_lines}")
if gate_open_line:
    g = kv(gate_open_line)
    print(f"  gate: held {g.get('held_ms')} ms, pending at the world {g.get('at_first')}, from the store {g.get('from_store')}, "
          f"refused {g.get('refused')}, made without a file {g.get('made_without_store')}, live {g.get('live')}")
    m = re.search(r"memory=(.*?)(?: by_kind=|$)", gate_open_line.strip())
    print(f"  memory at opening: {m.group(1) if m else '?'}")
    m = re.search(r"by_kind=(.*)$", gate_open_line.strip())
    if m:
        print("  store loads by kind at opening: " + m.group(1))
    # The load rate over the start: the 5-s store lines before the opening.
    rate = [(s, int(kv(l).get("loaded", 0))) for s, l in store_lines if gate_open is None or s <= gate_open + 6]
    for (s0, n0), (s1, n1) in zip(rate[::6], rate[6::6]):
        print(f"    {s0:6.0f}-{s1:6.0f} s: {n1 - n0:6d} loaded, {(n1 - n0) / max(s1 - s0, 1e-3):6.0f} a second")
if store_lines:
    s, line = store_lines[-1]
    d = kv(line)
    m = re.search(r"memory=(.*?)(?: by_kind=|$)", line.strip())
    print(f"  at the end ({s:.0f} s): live {d.get('live')}, loaded {d.get('loaded')}, refused {d.get('refused')}, "
          f"made {d.get('made')}, written {d.get('written')}; memory: {m.group(1) if m else '?'}")
print(f"  time to playable (process start -> gate open, or world without a gate): {play:.1f} s")
lp = [x for x in loads if x[0] >= play]
ms = [x[1] for x in lp]
print(f"  loads from the store in play: {len(lp)}; ms median {q(ms, .5):.0f}, p90 {q(ms, .9):.0f}, p99 {q(ms, .99):.0f}, "
      f"max {max(ms) if ms else 0:.0f}, sum {sum(ms) / 1000:.1f} s; over 25 ms {sum(v > 25 for v in ms)}, over 100 ms "
      f"{sum(v > 100 for v in ms)}, over 500 ms {sum(v > 500 for v in ms)}")
for s, v, c, p in sorted(lp, key=lambda x: -x[1])[:12]:
    print(f"    {s:7.1f} s  {v:6.0f} ms (cpu {c:5.0f})  {p[:90]}")
mp = [x for x in made_play if x[0] >= play]
print(f"  made in play without a stored file: {len(mp)}" + (f", ms max {max(v for _, v in mp):.0f}" if mp else ""))
acc = [d for d in made_acc if d["t"] >= play]
w = [float(d.get("waited_ms", 0)) for d in acc]
big = [v for v in w if v > 20]
print(f"  pipelines a draw asked for before made/loaded, in play: {len(acc)}; waits over 20 ms {len(big)}, sum "
      f"{sum(big) / 1000:.2f} s, longest {max(big) if big else 0:.0f} ms; waited in all {sum(w) / 1000:.2f} s; "
      f"draws dropped {sum(int(d.get('dropped', 0)) for d in acc)}; by source "
      f"{ {k: sum(1 for d in acc if d.get('source', '').strip(chr(34)) == k) for k in ('store', 'made, stored', 'library or driver')} }")
for d in sorted(acc, key=lambda d: -float(d.get("waited_ms", 0)))[:8]:
    print(f"    {d['t']:7.1f} s waited {float(d.get('waited_ms', 0)):6.0f} ms ask->made {d.get('ask_to_made_ms')} ms "
          f"source {d.get('source')} {d.get('pipeline', '')[:70]}")


def room(line):
    out = {}
    for name, rx in (("let go for room MB", r"let go for room (\d+) MB"), ("made again MB", r"made again (\d+) MB \("),
                     ("room rule let go", r"room rule let go (\d+) \((\d+) MB\) in (\d+) sweeps")):
        m = re.search(rx, line)
        if m:
            out[name] = m.groups() if len(m.groups()) > 1 else m.group(1)
    return out


def last_before(lines, t):
    c = [x for x in lines if x[0] <= t]
    return c[-1] if c else None


for name, t in (("opening", play), ("end", 1e12)):
    h = last_before([x for x in house if "memory housekeeping:" in x[1]], t)
    a = last_before([x for x in house if "made again by who let the copy go" in x[1]], t)
    x = last_before(textures, t)
    print(f"  room at {name}:")
    if h:
        print(f"    ({h[0]:.0f} s) {room(h[1])}")
    if a:
        print(f"    ({a[0]:.0f} s) made again by who: {a[1].split('since the start:', 1)[-1].strip()[:260]}")
    if x:
        m = re.search(r"(\d+) let go (\d+) MB and (\d+) made again\s+(\d+) MB since the start", x[1])
        print(f"    ({x[0]:.0f} s) texture copies let go / made again since the start: {m.groups() if m else '?'}")
print(f"  device removed / ERROR lines: {len(bad)}")
for b in bad[:5]:
    print("    " + b)
# The manifest (the outside review: count against one list). --cache <folder>: the run's cache copy, whose
# pipelines\created-series-x.txt lists the Series X keys runs created (read after the run: this run's keys added).
print("  against the manifest:")
if "--cache" in sys.argv:
    cache = sys.argv[sys.argv.index("--cache") + 1]
    p = os.path.join(cache, "pipelines", "created-series-x.txt")
    if os.path.exists(p):
        with open(p, encoding="utf-8", errors="replace") as fh:
            keys = {l.strip() for l in fh if l.strip()}
        print(f"    keys in created-series-x.txt now: {len(keys)}")
if counts_last:
    d = kv(counts_last[1])
    print(f"    title pipelines created this run: {d.get('created')} (in play {d.get('created_in_play')}); host pipelines live {d.get('live')}")
if pending_last:
    m = re.search(r"pending: (\d+) distinct.*?failed since the start: (\d+)", pending_last[1])
    print(f"    at the end ({pending_last[0]:.0f} s): still pending {m.group(1) if m else '?'}, failed since the start {m.group(2) if m else '?'}")
if gate_open_line:
    g = kv(gate_open_line)
    print(f"    at the gate: recreated from the store {g.get('from_store')}, refused {g.get('refused')}, made without a file "
          f"{g.get('made_without_store')}, pending {g.get('pending')} "
          f"({'drained' if g.get('pending') == '0' else 'OPENED BY THE TIMEOUT with pipelines still being made'})")
print(f"    failures by name: {len(failures)}")
for s, what in failures:
    print(f"      {s:7.1f} s {what[:160]}")
print(f"    first-use misses in play (a draw asked before it was there): {len(acc)}; store loads in play {len(lp)}; made in play {len(mp)}")
