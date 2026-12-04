# listedsum.py (engineer NT1, 2026-12-04): the 'texture listed (VICTORY_TEX_LISTED_CARD)' lines of a run (one a second,
# ntex-6 and later), by the VICTORY_AB bits at the line (ab=: bit 0 the first switch named, bit 1 the second, ...):
# the time the translating threads spent waiting for an upload ahead on its way (listed), what the wait on the card
# did, the order check (bad, unqueued, wait_failed must be 0), and the page heaps made ahead (VICTORY_TEX_HEAPS_AHEAD).
# usage: python listedsum.py <label> [--all]   (from victory-scarlett-5080-runs; the first fifth of the lines left out
# unless --all). Reads only.
import re, sys
from collections import defaultdict

label = sys.argv[1]
LINE = re.compile(r"texture listed \(VICTORY_TEX_LISTED_CARD\) frames=(\d+) ab=(\d+) card=(\w+): (.*?); heaps=(\w+): (.*)$")
NUM = re.compile(r"(\w+)=([\d.]+)")
PAIR = re.compile(r"(\w+)=(\d+),([\d.]+)")
rows = []
for l in open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace"):
    m = LINE.search(l)
    if m:
        f = {k: float(v) for k, v in NUM.findall(m.group(4))}
        for k, n, ms in PAIR.findall(m.group(6)):
            f["h_" + k] = float(n)
            f["h_" + k + "_ms"] = float(ms)
        for k, v in NUM.findall(re.sub(PAIR, "", m.group(6))):
            f.setdefault("h_" + k, float(v))
        rows.append((int(m.group(1)), int(m.group(2)), m.group(3), m.group(5), f))
if "--all" not in sys.argv:
    rows = rows[len(rows) // 5:]
arms = defaultdict(lambda: defaultdict(float))
for frames, bits, card, heaps, f in rows:
    a = arms[(bits, card, heaps)]
    a["frames"] += frames
    a["lines"] += 1
    for k, v in f.items():
        if k in ("longest_ms", "card_longest_ms"):
            a[k] = max(a[k], v)
        else:
            a[k] += v
print(f"== {label}: {len(rows)} lines (by ab bits, card=, heaps= at the line)")
for key in sorted(arms):
    a = arms[key]
    fr = max(a["frames"], 1)
    print(f"-- ab={key[0]} card={key[1]} heaps={key[2]}: {a['lines']:.0f} lines, {a['frames']:.0f} frames")
    print(f"   lists that found an upload ahead on its way: {a['found'] / fr:.2f} a frame; their threads waited "
          f"{a['listed_ms'] / fr:.3f} ms a frame ({a['listed_ms'] / 1000:.1f} s in all), the longest {a['longest_ms']:.1f} ms")
    print(f"   left to the upload (wait on the card): {a['on_card'] / fr:.2f} a frame, of the wait until on the copy queue "
          f"{a['queued_ms'] / fr:.3f} ms a frame; waited as before: {a['as_before'] / fr:.3f} a frame")
    w = max(a["card_waits"], 1)
    print(f"   submissions with such waits {a['submissions'] / fr:.2f} a frame; queue waits asked of the card {a['card_waits']:.0f}"
          f" ({a['card_waits'] / fr:.2f} a frame), copies already run at the submission {a['done_before']:.0f}; from a waiting"
          f" submission until its copy had run: {a['card_ms'] / w:.2f} ms a wait ({a['card_ms'] / fr:.3f} ms a frame),"
          f" the longest {a['card_longest_ms']:.1f} ms")
    print(f"   order check: bad {a['bad']:.0f}, unqueued {a['unqueued']:.0f}, wait_failed {a['wait_failed']:.0f} (all must be 0);"
          f" checked {a['checked']:.0f}")
    print(f"   page heaps: made ahead on the taking thread {a['h_ahead_inline']:.0f} ({a['h_ahead_inline_ms']:.0f} ms), made for need"
          f" there {a['h_needed_inline']:.0f} ({a['h_needed_inline_ms']:.0f} ms); apart: asked {a['h_asked']:.0f}, added"
          f" {a['h_added']:.0f} ({a['h_added_ms']:.0f} ms on its thread), unwanted {a['h_unwanted']:.0f}, refused {a['h_refused']:.0f}")
