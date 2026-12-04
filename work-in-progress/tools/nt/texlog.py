# texlog.py (engineer NT1, 2026-12-03): the texture work a frame from a run's EXISTING meter lines (no new counters).
# Per five-second interval (between two frame-rate lines) it takes the texture lines, turns "since the start" counts into
# per-frame rates, and prints medians over the run (the first fifth left out, as movecost.py does) and the means
# (sums over the run / frames: the means are what add up).
# usage: python texlog.py <label> [<label> ...]   (from victory-scarlett-5080-runs)
import re, sys, statistics as st

FRAME = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB;.*?"
                   r"passes ([\d.]+) ms;.*?textures picked by index: (\d+) uploaded so far \((\d+) MB\), (\d+) waiting, (\d+) passed over unmapped")
HEAP = re.compile(r"the pass over the heap's views per frame: ([\d.]+) ms looking at slots, ([\d.]+) their copies' spans and refreshes, ([\d.]+) textures;.*?([\d.]+) ms waited")
REFR = re.compile(r"texture refreshes per frame, all threads: ([\d.]+) ms, of them ([\d.]+) ms waiting.*?([\d.]+) ms asking the write watch and the guards, ([\d.]+) ms waiting for title memory")
COPY = re.compile(r"textures ([\d.]+) MB watched and changed, ([\d.]+) MB hashed, ([\d.]+) MB of them changed, ([\d.]+) changes the guard did not see")
CAUSE = re.compile(r"uploads by cause, last 5 s: (\d+) uploads (\d+) MB; bake (\d+) \((\d+) MB\); made again after let go (\d+) \((\d+) MB\); first (\d+) \((\d+) MB\); "
                   r"partial growth (\d+) \((\d+) MB\); changed after upload (\d+) \((\d+) MB\); other picked by index[^)]*\) (\d+) \((\d+) MB\); "
                   r"draw read, changed by the check at a submission (\d+) \((\d+) MB\); draw read, its staging buffer made anew (\d+) \((\d+) MB\)")
SAME = re.compile(r"(\d+) uploads left out as the host copy held those bytes")
AHEAD = re.compile(r"textures uploaded ahead of the lists \(VICTORY_UPLOAD_AHEAD=1\), since the start: (\d+), (\d+) MB")
QUEUE = re.compile(r"textures picked by index, the queue: (\d+) slots, (\d+) of them due.*?(\d+) uploads of textures not all mapped.*?(\d+) looks that found no more mapped; "
                   r"(\d+) slots made stale.*?(\d+) ranges of memory mapped, unmapped or written under texture views \((\d+) dropped\), (\d+) slots made due by them")
MADE = re.compile(r"host copies the title fills: (\d+) alive (\d+) MB.*?(\d+) let go (\d+) MB and (\d+) made again (\d+) MB")
DELTA = re.compile(r"partial delta \(VICTORY_PARTIAL_DELTA=1\), last 5 s: (\d+) uploads planned, subresources copied (\d+), left out (\d+) \((\d+) MB not copied\)")
UNTOLD = re.compile(r"a texture picked by index changed after its upload with nothing to tell of it.*?bytes=(\d+) frames_after_upload=(\d+) looks=(\d+) changed=(\d+)")
NOWAIT = re.compile(r"texture refreshes that did not wait for title memory to hold still, per frame \(VICTORY_TEXTURE_NO_WAIT=1\): ([\d.]+) read through the kernel, ([\d.]+) left for the next refresh, ([\d.]+) first fillings")
STAGES = re.compile(r"lists' steps \(refreshes ([\d.]+) in")
PHASE = re.compile(r"A/B phase")

def med(v):
    return st.median(v) if v else float("nan")

for label in sys.argv[1:]:
    ivals = []   # per interval: dict
    cur = None
    cum_prev = {}
    untold = []
    one_heap, one_refr = [], []
    with open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        for l in f:
            m = FRAME.search(l)
            if m:
                g = m.groups()
                fps, ms = float(g[0]), float(g[1])
                frames = fps * 5.0
                if cur is not None:
                    cur["heap"] = [sum(x) / len(x) for x in zip(*one_heap)] if one_heap else None
                    cur["refr"] = [sum(x) / len(x) for x in zip(*one_refr)] if one_refr else None
                    ivals.append(cur)
                one_heap, one_refr = [], []
                cur = {"fps": fps, "ms": ms, "frames": frames, "tex_ms": float(g[5]), "tex_mb": float(g[6]), "pass_ms": float(g[7]),
                       "picked_n": int(g[8]), "picked_mb": int(g[9]), "waiting": int(g[10]), "away": int(g[11]), "untold": 0}
                continue
            if cur is None:
                continue
            m = HEAP.search(l)
            if m:
                one_heap.append([float(x) for x in m.groups()])
                continue
            m = REFR.search(l)
            if m:
                one_refr.append([float(x) for x in m.groups()])
                continue
            m = COPY.search(l)
            if m:
                cur["copy"] = [float(x) for x in m.groups()]
                continue
            m = CAUSE.search(l)
            if m:
                cur["cause"] = [int(x) for x in m.groups()]
                continue
            m = SAME.search(l)
            if m:
                cur["same_cum"] = int(m.group(1))
                continue
            m = AHEAD.search(l)
            if m:
                cur["ahead_cum"] = (int(m.group(1)), int(m.group(2)))
                continue
            m = QUEUE.search(l)
            if m:
                cur["queue"] = [int(x) for x in m.groups()]
                continue
            m = MADE.search(l)
            if m:
                cur["made"] = [int(x) for x in m.groups()]
                continue
            m = DELTA.search(l)
            if m:
                cur["delta"] = [int(x) for x in m.groups()]
                continue
            m = NOWAIT.search(l)
            if m:
                cur["nowait"] = [float(x) for x in m.groups()]
                continue
            m = UNTOLD.search(l)
            if m:
                cur["untold"] += 1
                untold.append([int(x) for x in m.groups()])
    n0 = len(ivals) // 5
    use = ivals[n0:]
    frames = sum(i["frames"] for i in use)
    print(f"== {label}: {len(ivals)} intervals, {len(use)} used (from the {n0 + 1}th), {frames:.0f} frames, "
          f"median {med([i['ms'] for i in use]):.1f} ms/frame, mean {sum(i['ms'] * i['frames'] for i in use) / frames:.1f}")
    def rate(key, idx=None, scale=1.0):
        # per-frame rate from a 'since the start' count: difference over the used intervals / frames
        a, b = None, None
        for i in use:
            if key in i:
                v = i[key] if idx is None else i[key][idx]
                a = v if a is None else a
                b = v
        first = None
        for i in ivals[:n0 + 1][::-1]:
            if key in i:
                first = i[key] if idx is None else i[key][idx]
                break
        if b is None or first is None:
            return float("nan")
        return (b - first) / frames * scale
    def pmean(key, idx):
        v = [(i[key][idx], i["frames"]) for i in use if i.get(key)]
        return sum(a * f for a, f in v) / sum(f for _, f in v) if v else float("nan")
    def pmed(key, idx):
        return med([i[key][idx] for i in use if i.get(key)])
    def isum(key, idx):
        v = [i[key][idx] for i in use if i.get(key)]
        return sum(v) / frames if v else float("nan")
    rows = [
        ("frame line: textures ms (refreshes at submission, wall)", med([i["tex_ms"] for i in use]), sum(i["tex_ms"] * i["frames"] for i in use) / frames),
        ("frame line: textures MB read by refreshes", med([i["tex_mb"] for i in use]), sum(i["tex_mb"] * i["frames"] for i in use) / frames),
        ("frame line: heap passes ms (buffers+textures)", med([i["pass_ms"] for i in use]), sum(i["pass_ms"] * i["frames"] for i in use) / frames),
        ("heap pass: looking at slots ms", pmed("heap", 0), pmean("heap", 0)),
        ("heap pass: copies' spans and refreshes ms", pmed("heap", 1), pmean("heap", 1)),
        ("heap pass: textures thread-ms", pmed("heap", 2), pmean("heap", 2)),
        ("heap pass: waited at lists' close ms", pmed("heap", 3), pmean("heap", 3)),
        ("texture refreshes, all threads ms", pmed("refr", 0), pmean("refr", 0)),
        ("  of it asking watch + guards ms", pmed("refr", 2), pmean("refr", 2)),
        ("refresh path: MB watched and changed", pmed("copy", 0), pmean("copy", 0)),
        ("refresh path: MB hashed", pmed("copy", 1), pmean("copy", 1)),
        ("refresh path: MB of them changed", pmed("copy", 2), pmean("copy", 2)),
    ]
    for name, a, b in rows:
        print(f"   {name:58} median {a:8.2f}   mean {b:8.2f}")
    names = ["all", "bake", "made again after let go", "first", "partial growth", "changed after upload (recheck)", "other picked by index",
             "draw read, changed at submission check", "draw read, staging made anew"]
    print("   uploads recorded by lists, by cause (per frame, count / MB):")
    for k, name in enumerate(names):
        print(f"      {name:44} {isum('cause', 2 * k):7.2f} / {isum('cause', 2 * k + 1):6.2f}")
    print(f"   heap pass: same-bytes looks that found the bytes held (upload left out) {rate('same_cum'):7.2f} a frame")
    print(f"   uploads ahead (copy queue): {rate('ahead_cum', 0):7.2f} a frame, {rate('ahead_cum', 1):6.2f} MB")
    print(f"   heap pass: textures picked by index uploaded {rate('picked_n'):7.2f} a frame, {rate('picked_mb'):6.2f} MB; passed over unmapped {rate('away'):7.2f}")
    print(f"   queue: memory ranges mapped/unmapped/written under texture views {rate('queue', 5):9.1f} a frame, slots made due by them {rate('queue', 7):7.2f}; "
          f"slots made stale by a newer view {rate('queue', 4):7.2f}; uploads not all mapped {rate('queue', 2):6.2f}; looks found no more mapped {rate('queue', 3):6.2f}")
    print(f"   host copies: let go {rate('made', 2):7.2f} a frame ({rate('made', 3):6.2f} MB), made again {rate('made', 4):7.2f} ({rate('made', 5):6.2f} MB)")
    print(f"   partial delta: uploads planned {isum('delta', 0):6.2f} a frame, subresources copied {isum('delta', 1):7.2f}, left out {isum('delta', 2):6.2f} ({isum('delta', 3):5.2f} MB)")
    print(f"   no-wait refreshes: through the kernel {pmean('nowait', 0):6.2f} a frame, left for next {pmean('nowait', 1):6.2f}, first fillings {pmean('nowait', 2):6.2f}")
    u = [x for x in untold]
    print(f"   recheck found changed with nothing to tell (WARN lines, first 200 then every 1000th): {len(u)} lines; last counter {u[-1][3] if u else 0}")
    if u:
        by_looks = {}
        for b, fr, lk, _ in u:
            by_looks[lk] = by_looks.get(lk, 0) + 1
        sizes = sorted(b for b, *_ in u)
        print(f"      by looks before: {dict(sorted(by_looks.items()))}; bytes median {sizes[len(sizes) // 2]}, max {sizes[-1]}")
