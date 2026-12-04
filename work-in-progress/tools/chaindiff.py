"""python chaindiff.py <a.stacks.json> <b.stacks.json> <group> [--labels on,off] [--top 45] [--frame-a ms] [--frame-b ms]

Compares one thread group of two analyze.py --dump-stacks files (e.g. the A/B's on and off sides): ms a frame
(x the side's frame ms x the group's threads) busy and waiting, the waits by class (what the thread waited
for, from the frames above the wait), and our functions inclusive (busy samples), sorted by the difference."""
import json, sys, re, collections, argparse

ap = argparse.ArgumentParser()
ap.add_argument("a"); ap.add_argument("b"); ap.add_argument("group")
ap.add_argument("--labels", default="on,off"); ap.add_argument("--top", type=int, default=45)
ap.add_argument("--frame-a", type=float); ap.add_argument("--frame-b", type=float)
ap.add_argument("--min", type=float, default=0.15)
args = ap.parse_args()
la, lb = args.labels.split(",")

WAITS = [  # (class, pattern over the joined names, leaf first); first match wins
    ("idle in the line (nothing free to run)", lambda s: "Lane::serve" in s and "impl$5::go" not in s and "impl$5::unfold" not in s),
    ("waiting for THIN translation (Recording::wait)", lambda s: "thin::Recording::wait" in s or "thin::impl$" in s and "wait" in s),
    ("joining the wide workers", lambda s: "victory_gpu::shadow::wide" in s and ("Condvar::wait" in s or "WaitOnAddress" in s)),
    ("process-heap lock (counting allocator)", lambda s: "RtlpEnterCriticalSectionContended" in s and "copystat::impl$0" in s),
    ("other critical sections", lambda s: "RtlpEnterCriticalSectionContended" in s),
    ("write trackers' locks (guards, journal)", lambda s: re.search(r"watch::(guards|journal|publish)", s) is not None),
    ("ledger / told locks", lambda s: "victory_gpu::ledger" in s),
    ("descriptor drop (waits for heap sync)", lambda s: "descriptor::impl$1::drop" in s),
    ("heaps' records (heap sync)", lambda s: "descriptor::" in s and "sync" in s),
    ("landing pool", lambda s: "land::Pool" in s),
    ("flights / the card (settle, fences, KMT)", lambda s: re.search(r"settle|D3DKMT|fence|WaitForSingleObject|flight", s) is not None),
    ("waking others (alert, set event)", lambda s: "NtAlertThreadByThreadIdEx" in s.split(" < ")[0] or "NtSetEvent" in s.split(" < ")[0]),
]
SKIP = re.compile(r"^(std::|core::|alloc::boxed|alloc::sync|~?core::ops::function|victory_gpu::queue::behind::started|std::sys)")


def load(path, group, frame_override):
    D = json.load(open(path))
    g = D["groups"][group]
    frame = frame_override or D["frame_ms"]
    N = sum(c for c, w, fr in g["stacks"])
    k = g["threads"]
    scale = frame * k / N
    busy = sum(c for c, w, fr in g["stacks"] if not w)
    wait = N - busy
    wc = collections.Counter(); inc = collections.Counter(); leafmod = collections.Counter()
    for c, w, fr in g["stacks"]:
        s = " < ".join(fr)
        if w:
            for name, f in WAITS:
                if f(s):
                    wc[name] += c; break
            else:
                ours = [x for x in fr if x.startswith("victory_gpu") and not SKIP.match(x)]
                wc["other: " + (ours[0][:80] if ours else fr[0][:60])] += c
            continue
        for nm in set(x for x in fr if not SKIP.match(x) and not x.startswith(("ntdll", "KERNELBASE", "nvwgf", "D3D12", "VCRUNTIME", "ucrtbase"))):
            inc[nm] += c
        leaf = fr[0]
        m = re.match(r"^([A-Za-z0-9_.]+)!", leaf)
        leafmod[m.group(1) if m else ("ours" if leaf.startswith(("victory", "std", "core", "alloc", "hashbrown", "windows")) else "other")] += c
    return {"frame": frame, "N": N, "scale": scale, "busy": busy * scale, "wait": wait * scale, "cpu": g["cpu"] * frame,
            "wc": {k_: v * scale for k_, v in wc.items()}, "inc": {k_: v * scale for k_, v in inc.items()},
            "leaf": {k_: v * scale for k_, v in leafmod.items()}, "threads": k}


A = load(args.a, args.group, args.frame_a); B = load(args.b, args.group, args.frame_b)
print(f"group {args.group}: {A['threads']} thread(s); frame {la} {A['frame']:.2f} ms, {lb} {B['frame']:.2f} ms; samples {A['N']} / {B['N']}")
print(f"{'':52} {la:>8} {lb:>8} {'diff':>8}  (ms a frame, all the group's threads)")
for name, key in (("on CPU (GetThreadTimes)", "cpu"), ("sampled not waiting", "busy"), ("sampled waiting", "wait")):
    print(f"  {name:50} {A[key]:8.2f} {B[key]:8.2f} {A[key] - B[key]:+8.2f}")
print("  waits by class:")
keys = sorted(set(A["wc"]) | set(B["wc"]), key=lambda k_: -(A["wc"].get(k_, 0) + B["wc"].get(k_, 0)))
for k_ in keys:
    a, b = A["wc"].get(k_, 0), B["wc"].get(k_, 0)
    if max(a, b) >= args.min:
        print(f"    {k_[:48]:48} {a:8.2f} {b:8.2f} {a - b:+8.2f}")
print("  busy by leaf module:")
for k_ in sorted(set(A["leaf"]) | set(B["leaf"]), key=lambda k_: -(A["leaf"].get(k_, 0) + B["leaf"].get(k_, 0))):
    a, b = A["leaf"].get(k_, 0), B["leaf"].get(k_, 0)
    if max(a, b) >= args.min:
        print(f"    {k_[:48]:48} {a:8.2f} {b:8.2f} {a - b:+8.2f}")
print(f"  our functions inclusive (busy), top {args.top} by |diff|:")
keys = sorted(set(A["inc"]) | set(B["inc"]), key=lambda k_: -abs(A["inc"].get(k_, 0) - B["inc"].get(k_, 0)))
for k_ in keys[:args.top]:
    a, b = A["inc"].get(k_, 0), B["inc"].get(k_, 0)
    print(f"    {a:8.2f} {b:8.2f} {a - b:+8.2f}  {k_[:140]}")
print(f"  our functions inclusive (busy), top {args.top} by size ({la}):")
for k_ in sorted(A["inc"], key=lambda k_: -A["inc"][k_])[:args.top]:
    a, b = A["inc"].get(k_, 0), B["inc"].get(k_, 0)
    print(f"    {a:8.2f} {b:8.2f} {a - b:+8.2f}  {k_[:140]}")
