"""PW1: a grid of a run's captured frames (labelled), for looking at one object across many frames. Reads only.

    python gridsheet.py <label> <first> <last> <step> [columns] [out name]
"""
import sys
from PIL import Image, ImageDraw

label, first, last, step = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
cols = int(sys.argv[5]) if len(sys.argv) > 5 else 5
name = sys.argv[6] if len(sys.argv) > 6 else f"grid-{first}-{last}.png"
caps = f"E:/crash/victory-scarlett-5080-runs/captures-{label}"
frames = [f for f in range(first, last + 1, step)]
W, H, T = 384, 216, 16
rows = (len(frames) + cols - 1) // cols
sheet = Image.new("RGB", (cols * W, rows * (H + T)), "white")
draw = ImageDraw.Draw(sheet)
for i, f in enumerate(frames):
    x, y = (i % cols) * W, (i // cols) * (H + T)
    draw.text((x + 4, y + 2), f"frame {f}", fill="black")
    try:
        sheet.paste(Image.open(f"{caps}/frame-{f}.png").convert("RGB").resize((W, H)), (x, y + T))
    except OSError:
        draw.text((x + 10, y + T + 10), "no picture", fill="red")
sheet.save(f"{caps}/{name}")
print(f"{caps}/{name}", len(frames))
