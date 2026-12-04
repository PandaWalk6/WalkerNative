"""python copyclass.py <bench-dir> [--from-s S --to-s S] : refreshes by class of memory (2026-11-29, copy-cost anatomy).

Reads, per 5-s window, copystat's top-10 refreshed ranges ("copied from <start>+<len> (memory T): Nx/frame, MB/frame, ms/frame":
Batch::update calls, all threads: refreshes, bytes of the refreshed ranges (the range, not what was taken), summed time) and,
with VICTORY_REFRESH_ACCOUNT=1, the top-10 buffer copies by time ("refresh account <start>+<len>: Nx/frame, asked MB, taken MB,
ms; pages taken again ..."). Classes by address (prison save of the runner, addresses from this run's log):
  C/D/E  the 174 MiB graphics buffer (constants pool C, rings D/E) at the address the log's "graphics buffer" line names;
  wc     the title's 1277 MiB write-combined GPU arena ("write-combined arena uses a shared section base=...");
  gpu-cached  the 3977 MB cached GPU reservation (protection 0x2004, physical-page views placed in it);
  views  other title memory above 0xaa0000000 (physical-page / streaming views);
  own    our own memory (addresses above 0x10000000000);
  other  the rest.
"""
import re, sys, os, datetime, argparse, collections

ap = argparse.ArgumentParser()
ap.add_argument("bench"); ap.add_argument("--from-s", type=float, default=0); ap.add_argument("--to-s", type=float, default=1e9)
args = ap.parse_args()
ANSI = re.compile(r"\x1b\[[0-9;]*m")
TS = re.compile(r"^(\S+?)Z\s+\w+\s+(\S+): (.*)$")
log = os.path.join(args.bench, "stderr.log")
regions = {}
t_play = None
cop = collections.defaultdict(lambda: [0.0, 0.0, 0.0, 0])   # class -> refreshes, MB ranged, ms, windows
acc = collections.defaultdict(lambda: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])  # class -> refreshes, asked, taken, ms, again, by step, landed, first
acc_rows = collections.defaultdict(lambda: [0.0] * 8)
windows = set(); awindows = set()
for l in open(log, encoding="utf-8", errors="replace"):
    l = ANSI.sub("", l)
    m = TS.match(l)
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
    text = m.group(3)
    g = re.search(r"graphics buffer: .*start=(0x[0-9a-f]+) len=(0x[0-9a-f]+)", text)
    if g:
        regions["C/D/E"] = (int(g.group(1), 16), int(g.group(1), 16) + int(g.group(2), 16))
    g = re.search(r"write-combined arena uses a shared section base=(0x[0-9a-f]+) bytes=(\d+)", text)
    if g and int(g.group(2)) > 1 << 30:
        regions["wc"] = (int(g.group(1), 16), int(g.group(1), 16) + int(g.group(2)))
    for pat, name in ((r"protection 0x2004, kind 0x42000, .* MB, last (0x[0-9a-f]+)\+(0x[0-9a-f]+)", "gpu-cached 3977 MB views"),
                      (r"protection 0x2404, kind 0x42000, .* MB, last (0x[0-9a-f]+)\+(0x[0-9a-f]+)", "WC GPU views 1790 MB"),
                      (r"protection 0x801, kind 0x42000, .* 1 times, .* MB, last (0x[0-9a-f]+)\+(0x[0-9a-f]+)", "streaming GPU view"),
                      (r"protection 0x4, kind 0x42000, flags 0x21: 1 times, .* MB, last (0x[0-9a-f]+)\+(0x[0-9a-f]+)", "streaming CPU view")):
        g = re.search(pat, text)
        if g and name not in regions:
            regions[name] = (int(g.group(1), 16), int(g.group(1), 16) + int(g.group(2), 16))
    if t_play is None:
        f = re.search(r"([\d.]+) fps, [\d.]+ ms/frame .*?, (\d+) draws/frame", text)
        if f and int(f.group(2)) >= 3000:
            t_play = t
        continue
    if not (t_play + args.from_s <= t <= t_play + args.to_s):
        continue
    def cls(a):
        for k, (lo, hi) in regions.items():
            if lo <= a < hi:
                return k
        if a >= 0x10000000000:
            return "own"
        if a >= 0xaa0000000:
            return "views"
        return "other"
    c = re.search(r"^  copied from (0x[0-9a-f]+)\+(0x[0-9a-f]+) \(memory (0x[0-9a-f]+)\): ([\d.]+)x/frame, ([\d.]+) MB/frame, ([\d.]+) ms/frame", text)
    if c:
        k = cls(int(c.group(1), 16))
        w = round(t / 5)
        windows.add(w)
        v = cop[k]; v[0] += float(c.group(4)); v[1] += float(c.group(5)); v[2] += float(c.group(6))
        continue
    a = re.search(r"refresh account (0x[0-9a-f]+)\+(0x[0-9a-f]+): ([\d.]+)x/frame, asked ([\d.]+) MB, taken ([\d.]+) MB, ([\d.]+) ms; 64 KiB pages taken again ([\d.]+) \(after a copy step of ours ([\d.]+), after a landing ([\d.]+), neither: title CPU / dstorage / mapping ([\d.]+)\), taken first ([\d.]+)", text)
    if a:
        k = cls(int(a.group(1), 16))
        awindows.add(round(t / 5))
        vals = [float(a.group(i)) for i in (3, 4, 5, 6, 7, 8, 9, 11)]
        for i, x in enumerate(vals):
            acc[k][i] += x
            acc_rows[(a.group(1), a.group(2), k)][i] += x
print("regions:", {k: (hex(a), hex(b)) for k, (a, b) in regions.items()})
n = max(1, len(windows))
print(f"\ncopystat top-10 refreshed ranges per window, summed by class ({len(windows)} windows; per frame): refreshes, MB of ranges refreshed, ms (all threads)")
for k, v in sorted(cop.items(), key=lambda kv: -kv[1][2]):
    print(f"  {k:11s} {v[0] / n:7.1f} refreshes {v[1] / n:9.1f} MB ranged {v[2] / n:6.2f} ms")
if acc:
    n = max(1, len(awindows))
    print(f"\nrefresh account (VICTORY_REFRESH_ACCOUNT=1) top-10 copies by time per window, summed by class ({len(awindows)} windows; per frame):")
    print("  class        refreshes  asked MB  taken MB     ms   pages again (after our step, after landing)  first")
    for k, v in sorted(acc.items(), key=lambda kv: -kv[1][3]):
        print(f"  {k:11s} {v[0] / n:9.1f} {v[1] / n:9.1f} {v[2] / n:9.2f} {v[3] / n:6.2f}   {v[4] / n:7.1f} ({v[5] / n:.1f}, {v[6] / n:.1f})  {v[7] / n:7.1f}")
    print("  top copies:")
    for (s, l_, k), v in sorted(acc_rows.items(), key=lambda kv: -kv[1][3])[:14]:
        print(f"    {s}+{l_} [{k}] {v[0] / n:6.1f}x {v[1] / n:8.1f} MB asked {v[2] / n:6.2f} MB taken {v[3] / n:5.2f} ms  ({1000 * v[3] / max(1e-9, v[0]):.0f} us a refresh)")
