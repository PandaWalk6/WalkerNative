# keepcost.py (engineer M1, 2026-12-03): the room rule's picks per run (branch keep: the line "the room rule's picks").
# usage: python keepcost.py <label> [<label> ...]   (from victory-scarlett-5080-runs or anywhere; reads bench-<label>)
# Prints, from the LAST lines of the run (all "since the start"): copies let go / made again / made in all, passes that
# made none for lack of room, the texture queue's "due" (median and p90 of the 5 s lines after the first fifth), room
# sweeps and their whole cost, how long the copies let go had been idle, how soon made-again copies came back, and how
# often the same texture came back. Runs without the new line print only what the older lines have.
import os, re, sys, statistics as st

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..'))
MEM = re.compile(r"memory of textures: .*?host copies the title fills: (\d+) alive (\d+) MB.*?(\d+) let go (\d+) MB and (\d+) made again (\d+) MB since the start; (\d+) host copies made in all; passes that made none for lack of room: (\d+)")
HK = re.compile(r"memory housekeeping: card (\d+) MB in use \((\d+) MB counting free heap space\) of (\d+) MB \(high (\d+) MB, low (\d+) MB\).*?room rule let go (\d+) \((\d+) MB\) in (\d+) sweeps")
QUEUE = re.compile(r"textures picked by index, the queue: (\d+) slots, (\d+) of them due")
PICKS = re.compile(r"the room rule's picks \(engineer M1; VICTORY_KEEP_AGAIN=(\d+); marks (\d+) / (\d+) / (\d+) %\), since the start: room sweeps (\d+), ([\d.]+) ms each whole .*?the longest ([\d.]+) ms; per sweep (\d+) in the order \((\d+) of them copies made again\), (\d+) walked, (\d+) of those let nothing go .*?the last one let go idle ([\d.]+) s on average; let go by how long idle: (.*?); of them copies made again before (\d+) \((\d+) MB\); made again by how soon after the copy was let go: (.*?); made again for the 1st time (\d+), 2nd (\d+), 3rd-4th (\d+), 5th or later (\d+)")
BUCKET = re.compile(r"([<>]=?\d+ s) (\d+)")
# keep-2 on: grown copies apart, the slices, and let_go_idle's whole calls.
# Raw use, the system's budget cuts, texture blocks and holes (for VICTORY_HEAP_PACK and the like).
BUDGET = re.compile(r"the system changed the budget of the card's memory from (\d+) MB to (\d+) MB")
BLOCKS = re.compile(r"texture blocks drained.*?: (\d+) blocks \((\d+) MB\), (\d+) empty; held by textures (\d+) MB, resting (\d+) MB, holes (\d+) MB.*?since the start:.*?(\d+) empty blocks given back")
SMALL = re.compile(r"pooled textures placed at 4 KiB steps (\d+) \((\d+) MB\), refused at 4 KiB while of one 64 KiB page (\d+) \((\d+) MB at 64 KiB\), refused larger (\d+) \((\d+) MB\)")
SLICED = re.compile(r"grown in place of a copy of a texture let go before \(not made again\) (\d+) \((\d+) MB\); slices \(VICTORY_ROOM_SLICES=(\d+) us a frame, begun (\d+) MB early\): (\d+) pieces, ([\d.]+) ms in all, the longest call ([\d.]+) ms, (\d+) episodes over (\d+) frames, (\d+) pieces stopped by the frame's share; let_go_idle calls (\d+), ([\d.]+) ms each, the longest ([\d.]+) ms")


def hist(text):
    b = BUCKET.findall(text)
    total = sum(int(n) for _, n in b) or 1
    return ', '.join(f"{k} {100 * int(n) / total:.0f}%" for k, n in b), sum(int(n) for _, n in b)


for label in sys.argv[1:]:
    mem = hk = picks = None
    dues = []
    marks = []
    cuts = []
    blocks = []
    with open(os.path.join(RUNS, f"bench-{label}", "stderr.log"), encoding="utf-8", errors="replace") as f:
        for l in f:
            if "memory of textures:" in l:
                m = MEM.search(l)
                if m:
                    mem = m
            elif "memory housekeeping: card" in l:
                m = HK.search(l)
                if m:
                    hk = m
                    marks.append((int(m.group(1)), int(m.group(3)), int(m.group(4)), int(m.group(2))))
            elif "the room rule's picks" in l:
                m = PICKS.search(l)
                if m:
                    picks = m
            elif "changed the budget of the card" in l:
                m = BUDGET.search(l)
                if m:
                    cuts.append((int(m.group(1)), int(m.group(2))))
            elif "texture blocks drained" in l:
                m = BLOCKS.search(l)
                if m:
                    blocks.append([int(x) for x in m.groups()])
            elif "the queue:" in l:
                m = QUEUE.search(l)
                if m:
                    dues.append(int(m.group(2)))
    print(f"== {label}")
    if mem:
        alive, alive_mb, gone, gone_mb, again, again_mb, made, noroom = (int(x) for x in mem.groups())
        print(f"   copies let go {gone:,} ({gone_mb:,} MB), made again {again:,} ({again_mb:,} MB), made in all {made:,}: "
              f"made again / let go {again / max(gone, 1):.3f}, / made {again / max(made, 1):.3f}; alive {alive:,} ({alive_mb:,} MB); "
              f"passes that made none for lack of room {noroom}")
    if hk:
        net, raw, budget, high, low, rn, rmb, sweeps = (int(x) for x in hk.groups())
        print(f"   last housekeeping: in use {net} MB (raw {raw}) of {budget} MB, marks {high} / {low} MB; room rule {rn:,} "
              f"({rmb:,} MB) in {sweeps} sweeps")
        late = marks[len(marks) // 5:]
        if late:
            top = max(100 * n / b for n, b, _, _ in late)
            over = sum(1 for n, _, h, _ in late if n > h)
            print(f"   ADJUSTED use after the first fifth: highest {top:.1f} % of the budget; {over} of {len(late)} 5 s lines over the start mark")
            rawp = sorted(100 * r / b for _, b, _, r in late)
            rawm = sorted(r for _, _, _, r in late)
            print(f"   RAW use after the first fifth: median {rawp[len(rawp) // 2]:.1f} %, p90 {rawp[int(len(rawp) * 0.9)]:.1f} %, max {rawp[-1]:.1f} % of the budget "
                  f"(median {rawm[len(rawm) // 2]:,} MB); lines over the budget {sum(1 for x in rawp if x > 100)}")
    down = [(a, b) for a, b in cuts if b < a]
    print(f"   budget changes by the system: {len(cuts)}, of them cuts {len(down)}" + (f" (largest {max(a - b for a, b in down)} MB)" if down else ""))
    if blocks:
        late_b = blocks[len(blocks) // 5:] or blocks
        med = lambda i: sorted(r[i] for r in late_b)[len(late_b) // 2]
        print(f"   texture blocks after the first fifth: median {med(0)} blocks ({med(1):,} MB), held {med(3):,} MB, holes {med(5):,} MB; "
              f"at the end {blocks[-1][0]} blocks, holes {blocks[-1][5]:,} MB, empty blocks given back {blocks[-1][6]:,}")
    if dues:
        d = sorted(dues[len(dues) // 5:])
        if d:
            print(f"   texture queue due: median {d[len(d) // 2]}, p90 {d[int(len(d) * 0.9)]}, max {d[-1]} ({len(d)} lines)")
    if picks:
        g = picks.groups()
        k, start, target, short, sweeps = (int(x) for x in g[:5])
        whole, longest = float(g[5]), float(g[6])
        ordered, again_ordered, walked, empty = (int(x) for x in g[7:11])
        cut = float(g[11])
        idle_h, idle_n = hist(g[12])
        rep, rep_mb = int(g[13]), int(g[14])
        after_h, after_n = hist(g[15])
        nth = [int(x) for x in g[16:20]]
        print(f"   VICTORY_KEEP_AGAIN={k}, marks {start}/{target}/{short} %; room sweeps {sweeps}: {whole:.1f} ms each whole, "
              f"longest {longest:.1f} ms; per sweep {ordered:,} ordered ({again_ordered:,} made again), {walked:,} walked, "
              f"{empty:,} let nothing go; last let go idle {cut:.1f} s on average")
        print(f"   let go by idle ({idle_n:,}): {idle_h}")
        print(f"   of them copies made again before: {rep:,} ({100 * rep / max(idle_n, 1):.1f} %, {rep_mb:,} MB)")
        print(f"   made again by how soon after let go ({after_n:,}): {after_h}")
        tot = sum(nth) or 1
        print(f"   made again for the 1st time {nth[0]:,} ({100 * nth[0] / tot:.0f} %), 2nd {nth[1]:,}, 3rd-4th {nth[2]:,}, "
              f"5th+ {nth[3]:,}")
        q = SMALL.search(picks.string)
        if q:
            a, amb, r1, r1mb, r2, r2mb = (int(x) for x in q.groups())
            print(f"   4 KiB placement: placed {a:,} ({amb:,} MB); refused while of one 64 KiB page {r1:,} ({r1mb:,} MB at 64 KiB); refused larger {r2:,} ({r2mb:,} MB)")
        s = SLICED.search(picks.string)
        if s:
            g = s.groups()
            grown, grown_mb, us, lead, pieces = (int(x) for x in g[:5])
            ms_all, longest = float(g[5]), float(g[6])
            episodes, frames, stopped, calls = (int(x) for x in g[7:11])
            call_ms, call_max = float(g[11]), float(g[12])
            print(f"   grown copies (not made again) {grown:,} ({grown_mb:,} MB)")
            print(f"   slices {us} us a frame, {lead} MB early: {pieces:,} pieces, {ms_all:.1f} ms in all, longest call {longest:.2f} ms; "
                  f"{episodes} episodes over {frames:,} frames ({frames / max(episodes, 1):.0f} a episode), {stopped:,} pieces cut by the share; "
                  f"let_go_idle calls {calls:,}, {call_ms:.2f} ms each, longest {call_max:.1f} ms")
    else:
        print("   (no 'room rule's picks' line: a build without branch keep)")
