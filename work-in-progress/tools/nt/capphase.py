# capphase.py (engineer NT1): which VICTORY_AB phase (on/off for <switch>) each capture of a run fell in, and the
# switches on in that phase.
# usage: python capphase.py <label> <switch>   (from victory-scarlett-5080-runs)
import re, sys, datetime as dt
label, switch = sys.argv[1], sys.argv[2]
ph, caps = [], []
for l in open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace"):
    m = re.search(r"A/B phase (\d+) bits (\d+) on \[([^\]]*)\]", l)
    t = l[:26]
    if m:
        on = m.group(3).replace(",", " ").split()
        ph.append((t, switch in on, " ".join(s.replace("VICTORY_", "") for s in on) or "-"))
    m = re.search(r"frame saved path=.*frame-(\d+)\.png", l)
    if m:
        caps.append((t, int(m.group(1))))
for t, f in caps:
    p = next(((o, names) for (pt, o, names) in ph if pt >= t), None)
    arm = "?" if p is None else "ON" if p[0] else "off"
    print(f"frame {f:6d} at {t[11:19]}: {arm:3}  [{p[1] if p else '?'}]")
