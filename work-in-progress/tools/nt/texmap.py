# texmap.py (engineer NT1, 2026-12-03): the texture map from a run's 'texmap' lines (VICTORY_TEX_MAP=1).
# Sums every field over the run (the first fifth of the lines left out, as movecost.py) and prints it a frame:
# count, MB and thread-ms, by thread (s submitting, l translating, w refresh helpers, a uploads ahead, o other).
# usage: python texmap.py <label> [--phase on|off] [--bits N] [--all]   (from victory-scarlett-5080-runs)
#   --phase: only the lines of a VICTORY_AB phase of VICTORY_TEX_KNOWN (the line's known=on|off)
#   --bits:  only the lines whose VICTORY_AB bits were N (ab=N; 0 = every switch off, 1 = the first one on)
#   --all:   keep the first fifth too
import re, sys
from collections import defaultdict

LINE = re.compile(r"texmap frames=(\d+) known=(\S+)(?: ab=(\d+))?(.*)$")
FIELD = re.compile(r"(\w)\.(\w+)=(\d+),(\d+),(\d+)")

def load(label, phase=None, keep_all=False, bits=None):
    rows = []
    with open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace") as f:
        for l in f:
            m = LINE.search(l)
            if not m:
                continue
            rows.append((int(m.group(1)), m.group(2), FIELD.findall(m.group(4)), m.group(3)))
    if not keep_all:
        rows = rows[len(rows) // 5:]
    if phase:
        rows = [r for r in rows if r[1] == phase]
    if bits is not None:
        rows = [r for r in rows if r[3] == bits]
    frames = sum(r[0] for r in rows)
    tot = defaultdict(lambda: [0, 0, 0])
    for _, _, fields, _ in rows:
        for t, k, n, b, us in fields:
            e = tot[(t, k)]
            e[0] += int(n); e[1] += int(b); e[2] += int(us)
    return frames, len(rows), tot

def by_kind(tot, prefix):
    out = defaultdict(lambda: [0, 0, 0, {}])
    for (t, k), (n, b, us) in tot.items():
        if not k.startswith(prefix):
            continue
        e = out[k[len(prefix):]]
        e[0] += n; e[1] += b; e[2] += us
        e[3][t] = e[3].get(t, 0) + us
    return out

def table(title, rows, frames, sort=True):
    print(f"\n{title}")
    print(f"   {'kind':44} {'count/f':>9} {'MB/f':>8} {'ms/f':>7}   ms/f by thread")
    items = sorted(rows.items(), key=lambda kv: -kv[1][2]) if sort else rows.items()
    tn = [0, 0, 0]
    for k, (n, b, us, th) in items:
        tn[0] += n; tn[1] += b; tn[2] += us
        ths = " ".join(f"{t}:{v / 1000 / frames:.2f}" for t, v in sorted(th.items()) if v / 1000 / frames >= 0.005)
        print(f"   {k:44} {n / frames:9.2f} {b / frames / 1e6:8.3f} {us / 1000 / frames:7.2f}   {ths}")
    print(f"   {'(sum)':44} {tn[0] / frames:9.2f} {tn[1] / frames / 1e6:8.3f} {tn[2] / 1000 / frames:7.2f}")

def main():
    args = sys.argv[1:]
    phase = None
    keep_all = "--all" in args
    if "--phase" in args:
        phase = args[args.index("--phase") + 1]
    bits = args[args.index("--bits") + 1] if "--bits" in args else None
    labels = [a for i, a in enumerate(args) if not a.startswith("--") and (i == 0 or args[i - 1] not in ("--phase", "--bits"))]
    for label in labels:
        frames, n, tot = load(label, phase, keep_all, bits)
        if not frames:
            print(f"== {label}: no texmap lines"); continue
        print(f"== {label}{' phase ' + phase if phase else ''}: {n} lines, {frames} frames")
        # thread totals
        th = defaultdict(int)
        for (t, k), (_, _, us) in tot.items():
            if k.startswith("d_") or k.startswith("m_") or k.startswith("q_") or k.startswith("f_"):
                continue  # conversions are inside refreshes; memory classes and first sights carry no time; q_ overlaps the slots
            if k.startswith("s_") or k.startswith("u_"):
                continue  # inside the heap pass / readable
            th[t] += us
        print("   thread-ms a frame (heap-pass slots + refreshes): " + ", ".join(f"{t} {v / 1000 / frames:.2f}" for t, v in sorted(th.items())))
        table("refreshes by what decided them (r_*; a hash includes its conversion)", by_kind(tot, "r_"), frames)
        table("conversions (d_*; inside the refreshes above)", by_kind(tot, "d_"), frames)
        table("heap pass: due slot WHY_WHAT (p_*; time from the slot's start to the next)", by_kind(tot, "p_"), frames)
        # why totals and what totals
        p = by_kind(tot, "p_")
        why = defaultdict(lambda: [0, 0, 0, {}]); what = defaultdict(lambda: [0, 0, 0, {}])
        for k, (cnt, b, us, ths) in p.items():
            m = re.match(r"(written|memory|pages|short|bake|waiting|later|partly|recheck\d|unknown)_(.*)", k)
            if not m:
                continue
            for d, key in ((why, m.group(1)), (what, m.group(2))):
                e = d[key]; e[0] += cnt; e[1] += b; e[2] += us
                for t, v in ths.items():
                    e[3][t] = e[3].get(t, 0) + v
        table("heap pass: by WHY due", why, frames)
        table("heap pass: by WHAT came of it", what, frames)
        table("same-bytes looks by answer (s_*; inside the heap pass)", by_kind(tot, "s_"), frames)
        table("upload recordings (u_*; inside the heap pass or a draw)", by_kind(tot, "u_"), frames)
        table("checks that read title memory, by class (m_*; count, MB; no time)", by_kind(tot, "m_"), frames)
        table("first sights: ahead / in the list, frames since our newest tell over their bytes, tell before/same/after the slot's queue frame (f_*; count, MB)", by_kind(tot, "f_"), frames, sort=False)
        table("each pass's upkeep before its walk and its whole call (q_*; count, ms)", by_kind(tot, "q_"), frames)

main()
