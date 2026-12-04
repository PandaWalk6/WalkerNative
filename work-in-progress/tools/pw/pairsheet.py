"""PW1: contact sheets of a run's event picture pairs (VICTORY_PIPELINE_CAPTURES): left the frame 3 presents after a
pipeline's first dropped draw (what is missing while it is made), right 3 presents after it was made. Reads only the
run's files; writes sheet-<n>.png into the run's capture folder.

    python pairsheet.py <label> <extracted log> [pairs per sheet]
"""
import re
import sys
from PIL import Image, ImageDraw

label, log = sys.argv[1], sys.argv[2]
per = int(sys.argv[3]) if len(sys.argv) > 3 else 4
caps = f"E:/crash/victory-scarlett-5080-runs/captures-{label}"
asked = {}  # pipeline -> {1: frame, 2: frame}
missing = {}
for line in open(log, encoding="utf-8", errors="replace"):
    if "a picture asked" in line:
        m = re.search(r"frame=(\d+) pipeline=(.*?)\s*$", line.split("VICTORY_PIPELINE_CAPTURES): ", 1)[1]) if False else None
        f = re.search(r"frame=(\d+)", line)
        p = re.search(r"pipeline=(.*)$", line)
        kind = 1 if "its draws are dropped" in line else 2
        if f and p:
            asked.setdefault(p.group(1).strip(), {})[kind] = int(f.group(1))
    elif "is made (PW1)" in line:
        p = re.search(r"pipeline=(.*?) unseen=", line)
        mm = re.search(r"missing_ms=(\d+)", line)
        d = re.search(r"dropped=(\d+)", line)
        if p:
            missing[p.group(1)] = (mm.group(1) if mm else "?", d.group(1) if d else "?")
pairs = [(p, k[1], k[2]) for p, k in asked.items() if 1 in k and 2 in k]
pairs.sort(key=lambda x: x[1])
W, H, T = 800, 450, 40
for s in range(0, len(pairs), per):
    chunk = pairs[s:s + per]
    sheet = Image.new("RGB", (2 * W, len(chunk) * (H + T)), "white")
    draw = ImageDraw.Draw(sheet)
    for i, (p, a, b) in enumerate(chunk):
        y = i * (H + T)
        ms, dropped = missing.get(p, ("?", "?"))
        draw.text((6, y + 4), f"{p[:150]}", fill="black")
        draw.text((6, y + 20), f"left: frame {a} (draws dropped)   right: frame {b} (made)   object missing {ms} ms, {dropped} draws dropped", fill="black")
        for j, f in enumerate((a, b)):
            try:
                im = Image.open(f"{caps}/frame-{f}.png").convert("RGB").resize((W, H))
                sheet.paste(im, (j * W, y + T))
            except OSError:
                draw.text((j * W + 10, y + T + 10), f"frame {f}: no picture", fill="red")
    out = f"{caps}/sheet-{s // per + 1}.png"
    sheet.save(out)
    print(out, [(a, b) for _, a, b in chunk])
