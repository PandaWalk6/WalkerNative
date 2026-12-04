"""python meters.py <stderr.log> <from ISO|+s after first 3000-draw line> <to ...> [pattern ...]
Averages each number of every per-frame meter line (matched by the patterns, default: a set of the
submit/translation/draw meters) over the lines logged in the window, and prints the line with the
numbers replaced by their means (n = lines averaged)."""
import sys, re, datetime, collections

log, a, b = sys.argv[1], sys.argv[2], sys.argv[3]
pats = sys.argv[4:] or [
    r"fps, .* ms/frame", r"preparing per frame, the submitting thread", r"submissions prepared by a thread of ours",
    r"card's clock per frame", r"list calls translated by threads", r"table memo", r"named-only tables",
    r"recording per frame", r"copies per frame:", r"frame account per frame", r"the relay per frame",
    r"pass over the heap's views", r"copies in the card's memory per frame, the submitting", r"same binds",
    r"descriptor tables per frame", r"list calls per frame", r"bind split", r"binds per frame", r"texture queue lock",
    r"new tables' slots built", r"new tables against the frame before", r"A/B phase", r"submit thread", r"frame times",
    r"usual frame", r"raw twins of buffer views", r"writes of view slots", r"refresh steps queued", r"landing per frame",
    r"texture refreshes per frame", r"waits for the write trackers", r"told self-check", r"asking about title memory",
    r"list calls by", r"recorded per frame", r"host list calls", r"list call kinds"]
num = re.compile(r"-?\d+(?:\.\d+)?")
ts = re.compile(r"^(\S+?)Z\s+\w+\s+(\S+): (.*)$")
lines = open(log, errors="replace").read().splitlines()
def t_of(s):
    return datetime.datetime.fromisoformat(s).timestamp()
first = None
for l in lines:
    m = ts.match(l)
    if m and re.search(r"(\d+) draws/frame", l) and int(re.search(r"(\d+) draws/frame", l).group(1)) >= 3000:
        first = t_of(m.group(1)); break
def when(x):
    return first + float(x[1:]) if x.startswith("+") else t_of(x.rstrip("Z"))
t0, t1 = when(a), when(b)
acc = collections.OrderedDict()
for l in lines:
    m = ts.match(l)
    if not m:
        continue
    t = t_of(m.group(1))
    if not (t0 <= t <= t1):
        continue
    text = m.group(3)
    for p in pats:
        if re.search(p, text):
            shape = num.sub("#", text)[:4000]
            vals = [float(x) for x in num.findall(text)]
            e = acc.setdefault((p, shape), [0, None, text])
            e[0] += 1
            e[1] = vals if e[1] is None else [x + y for x, y in zip(e[1], vals)]
            break
print(f"window {datetime.datetime.fromtimestamp(t0)} .. {datetime.datetime.fromtimestamp(t1)} (log time; first >=3000-draw line at {datetime.datetime.fromtimestamp(first)})")
for (p, shape), (n, sums, text) in acc.items():
    means = iter(f"{s / n:.4g}" for s in sums)
    out = num.sub(lambda _: next(means, "?"), text)
    print(f"[n={n}] {out}")
