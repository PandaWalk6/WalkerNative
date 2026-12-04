# pairsheet.py (engineer NT1, 2026-12-04): the same capture frames of two runs of the route side by side, for a look by
# eye at the same objects: <base> on the left, <label> on the right with the switches on in its A/B phase (capphase's
# rule: the phase of a capture is that of the next 'A/B phase' line). Thumbnails 480x270 each, a row per frame, one
# sheet per 20 rows: fault-sites\tools\nt\<label>-pairs-<n>.png. Optional: --frames a,b,c (only those), --big (960x540).
# usage: python pairsheet.py <base> <label> [--frames ...] [--big]   (from victory-scarlett-5080-runs). Reads only.
import os, re, sys
from PIL import Image, ImageDraw

base, label = sys.argv[1], sys.argv[2]
only = set(int(x) for x in sys.argv[sys.argv.index("--frames") + 1].split(",")) if "--frames" in sys.argv else None
w, h = (960, 540) if "--big" in sys.argv else (480, 270)
out = os.path.join("fault-sites", "tools", "nt")
ph, caps = [], {}
for l in open(f"bench-{label}/stderr.log", encoding="utf-8", errors="replace"):
    m = re.search(r"A/B phase (\d+) bits (\d+) on \[([^\]]*)\]", l)
    if m:
        ph.append((l[:26], " ".join(s.replace("VICTORY_", "") for s in m.group(3).replace(",", " ").split()) or "none on"))
    m = re.search(r"frame saved path=.*frame-(\d+)\.png", l)
    if m:
        caps[int(m.group(1))] = l[:26]
def arm(t):
    return next((names for pt, names in ph if pt >= t), "?")
frames = sorted(f for f in caps if os.path.exists(f"captures-{base}/frame-{f}.png") and (only is None or f in only))
rows = [(f, arm(caps[f])) for f in frames]
for n in range(0, len(rows), 20):
    part = rows[n:n + 20]
    sheet = Image.new("RGB", (2 * w, h * len(part)), (40, 40, 40))
    d = ImageDraw.Draw(sheet)
    for i, (f, names) in enumerate(part):
        for j, run in enumerate((base, label)):
            im = Image.open(f"captures-{run}/frame-{f}.png").convert("RGB").resize((w, h))
            sheet.paste(im, (j * w, i * h))
        d.rectangle((0, i * h, 2 * w, i * h + 16), fill=(0, 0, 0))
        d.text((4, i * h + 2), f"frame {f}: left {base} | right {label} [{names}]", fill=(255, 255, 0))
    path = os.path.join(out, f"{label}-pairs-{n // 20 + 1}.png")
    sheet.save(path)
    print(path, len(part), "rows")
