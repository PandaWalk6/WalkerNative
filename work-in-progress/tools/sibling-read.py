"""python sibling-read.py <stderr.log> <sibling log>: frame-rate lines (each covers the ~5 s before it) that lie
wholly inside a phase of sibling-ab.py, averaged per phase, and the adjacent A/B pairs."""
import sys, re, datetime

log, sib = sys.argv[1], sys.argv[2]
ph = []
for l in open(sib):
    m = re.match(r"(\S+) (phase (\d+) ([AB])|end)", l)
    if m:
        t = datetime.datetime.fromisoformat(m.group(1)).timestamp()
        ph.append((t, m.group(4) or "end"))
rx = re.compile(r"^(\S+?)Z .*?([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame")
lines = []
prev = None
for l in open(log, errors="replace"):
    m = rx.match(l)
    if m:
        t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
        if prev is not None:
            lines.append((prev, t, float(m.group(2)), float(m.group(3)), int(m.group(4))))
        prev = t
rows = []
for i in range(len(ph) - 1):
    t0, kind = ph[i]; t1 = ph[i + 1][0]
    inside = [x for x in lines if x[0] >= t0 + 0.5 and x[1] <= t1]
    if not inside:
        rows.append((i, kind, None, None, 0)); continue
    frames = sum(x[2] * (x[1] - x[0]) for x in inside); secs = sum(x[1] - x[0] for x in inside)
    ms = 1000 * secs / frames
    draws = sum(x[4] for x in inside) / len(inside)
    rows.append((i, kind, ms, draws, len(inside)))
for r in rows:
    print(f"phase {r[0]:2d} {r[1]}: " + (f"{r[2]:6.1f} ms/frame, {r[3]:5.0f} draws, {r[4]} lines" if r[2] else "no whole line"))
pairs = [(rows[i], rows[i + 1]) for i in range(0, len(rows) - 1, 2) if rows[i][2] and rows[i + 1][2]]
for a, b in pairs:
    print(f"pair {a[0]}/{b[0]}: shared sibling {a[2]:.1f} vs own core {b[2]:.1f} ms ({b[2] - a[2]:+.1f}), draws {a[3]:.0f}/{b[3]:.0f}")
if pairs:
    d = [b[2] - a[2] for a, b in pairs]
    print(f"mean difference (B own core - A shared): {sum(d) / len(d):+.1f} ms over {len(d)} pairs, {sum(x < 0 for x in d)} faster")
