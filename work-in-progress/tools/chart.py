# chart.py (lead, 2026-12-03, the owner asked for an fps and ms chart to see what happens in a run).
#
#   python chart.py <label> [<label2>] [--ab VICTORY_SWITCH] [--names "first|second"] [--title "..."] [--out file.png]
#
# Two stacked panels over the same time axis (minutes since the scored start of the run):
#   1. frames shown in each second (fps), with the 30 fps target;
#   2. the longest frame in each second (ms), with the 33.3 ms target: this is where stutter shows.
# One or two runs (blue, orange: checked with the dataviz skill's validator; the orange is light, so every line is
# also named at its right end). --ab shades the phases in which a same-run switch (VICTORY_AB) was ON, for the first
# run. Drawn with Pillow at twice the size and scaled down, so lines are smooth. Reads only.
import datetime as dt, os, re, statistics as st, sys
from PIL import Image, ImageDraw, ImageFont
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import stability

args = sys.argv[1:]
def opt(name, default=None):
    if name in args:
        i = args.index(name)
        v = args[i + 1]
        del args[i:i + 2]
        return v
    return default
ab = opt('--ab'); names = opt('--names'); title = opt('--title'); out = opt('--out')
labels = args[:2]
if not labels:
    sys.exit(__doc__ or 'usage: chart.py <label> [<label2>]')
names = names.split('|') if names else labels
RUNS = stability.RUNS

S = 2                                   # supersampling
W, H = 1600 * S, 1120 * S
SURFACE, TEXT, TEXT2, GRID, REF = '#ffffff', '#191919', '#666666', '#e8e8e8', '#9c9c9c'
SERIES = ['#257de0', '#f47230']
BAND = '#eaf2fd'
font = lambda px, bold=False: ImageFont.truetype('C:/Windows/Fonts/segoeuib.ttf' if bold else 'C:/Windows/Fonts/segoeui.ttf', px * S)
F_TITLE, F_SUB, F_AX, F_LAB = font(30, True), font(19), font(17), font(18, True)

runs = []
for label in labels:
    r = stability.load(label)
    iv, at = r['iv'], r['at']
    if not iv:
        sys.exit(f'{label}: no frames after the scored start')
    t0 = at[0]
    secs = {}
    for ms, a in zip(iv, at):
        s = int(a - t0)
        n, worst = secs.get(s, (0, 0.0))
        secs[s] = (n + 1, max(worst, ms))
    last = max(secs)
    fps = [secs.get(s, (0, 0.0))[0] for s in range(last)]            # the last second is not whole
    worst = [secs.get(s, (0, 0.0))[1] for s in range(last)]
    start_epoch = int(os.path.basename(r['path']).rsplit('-', 1)[1].split('.')[0]) / 1e9
    runs.append(dict(label=label, fps=fps, worst=worst, median=st.median(iv), over100=100.0 * sum(x > 100 for x in iv) / len(iv),
                     mean_fps=1000.0 * len(iv) / sum(iv), t0=t0, start=start_epoch))

bands = []
if ab:
    rx = re.compile(r'^(\S+)\s.*A/B phase \d+ bits \d+ on \[([^\]]*)\]')
    marks = []
    with open(os.path.join(RUNS, 'bench-' + labels[0], 'stderr.log'), encoding='utf-8', errors='replace') as fh:
        for line in fh:
            m = rx.match(line)
            if m:
                t = dt.datetime.strptime(m.group(1)[:26], '%Y-%m-%dT%H:%M:%S.%f').replace(tzinfo=dt.timezone.utc).timestamp()
                marks.append((t - runs[0]['start'] - runs[0]['t0'], ab in m.group(2)))
    for (a, _), (b, on) in zip(marks, marks[1:]):
        if on and b > 0:
            bands.append((max(a, 0.0), b))

span = max(len(r['fps']) for r in runs)
minutes = max(1, -(-span // 60))
img = Image.new('RGB', (W, H), SURFACE)
d = ImageDraw.Draw(img)
L, R = 110 * S, W - 250 * S
PANELS = [dict(top=190 * S, bottom=560 * S, key='fps', ymax=40, ticks=[0, 10, 20, 30, 40], ref=30, ref_text='30 fps target', name='Frames shown each second (fps)'),
          dict(top=660 * S, bottom=1030 * S, key='worst', ymax=250, ticks=[0, 50, 100, 150, 200, 250], ref=33.3, ref_text='33.3 ms target', name='Longest frame in each second (ms) - spikes are stutter')]

d.text((L, 34 * S), title or 'Frame rate and frame time over the run', font=F_TITLE, fill=TEXT)
y = 86 * S
for i, r in enumerate(runs):
    d.line([(L, y + 13 * S), (L + 46 * S, y + 13 * S)], fill=SERIES[i], width=4 * S)
    d.text((L + 60 * S, y), f"{names[i]}  -  {r['mean_fps']:.1f} fps average, typical frame {r['median']:.1f} ms, {r['over100']:.1f} % of frames over 100 ms", font=F_SUB, fill=TEXT)
    y += 32 * S
if bands:
    d.rectangle([(L, y + 4 * S), (L + 46 * S, y + 22 * S)], fill=BAND, outline='#c9dcf5')
    d.text((L + 60 * S, y), f'shaded: {ab} ON (first run); unshaded: off', font=F_SUB, fill=TEXT2)

def X(sec):
    return L + (R - L) * sec / (minutes * 60.0)

for p in PANELS:
    top, bottom = p['top'], p['bottom']
    Y = lambda v, top=top, bottom=bottom, ymax=p['ymax']: bottom - (bottom - top) * min(v, ymax) / ymax
    d.text((L, top - 34 * S), p['name'], font=F_LAB, fill=TEXT)
    for a, b in bands:
        d.rectangle([(X(a), top), (X(min(b, minutes * 60)), bottom)], fill=BAND)
    for t in p['ticks']:
        d.line([(L, Y(t)), (R, Y(t))], fill=GRID, width=1 * S)
        d.text((L - 14 * S, Y(t)), str(t), font=F_AX, fill=TEXT2, anchor='rm')
    for m in range(minutes + 1):
        d.line([(X(m * 60), bottom), (X(m * 60), bottom + 7 * S)], fill=REF, width=1 * S)
        d.text((X(m * 60), bottom + 12 * S), str(m), font=F_AX, fill=TEXT2, anchor='ma')
    # the target, dashed
    x = L
    while x < R:
        d.line([(x, Y(p['ref'])), (min(x + 14 * S, R), Y(p['ref']))], fill=REF, width=2 * S)
        x += 24 * S
    d.text((R + 12 * S, Y(p['ref'])), p['ref_text'], font=F_AX, fill=TEXT2, anchor='lm')
    ends = []
    for i, r in enumerate(runs):
        v = r[p['key']]
        pts = [(X(s + 0.5), Y(val)) for s, val in enumerate(v)]
        if len(pts) > 1:
            d.line(pts, fill=SERIES[i], width=2 * S, joint='curve')
        # seconds above the scale: a small tick at the top edge, so a clipped spike is still seen
        for s, val in enumerate(v):
            if val > p['ymax']:
                d.line([(X(s + 0.5), top - 9 * S), (X(s + 0.5), top - 1 * S)], fill=SERIES[i], width=3 * S)
        tail = v[-20:] if len(v) >= 20 else v
        ends.append([Y(st.median(tail)), i])
    # each line named at its right end, moved apart (and off the target's label) when they would touch
    taken = [Y(p['ref'])]
    for yy, i in (sorted(ends) if len(runs) > 1 else []):   # (one run: the title names it)
        while any(abs(yy - t) < 26 * S for t in taken):
            yy += 6 * S
        taken.append(yy)
        d.text((R + 12 * S, yy), names[i], font=F_LAB, fill=TEXT, anchor='lm')
        d.line([(R + 2 * S, yy), (R + 9 * S, yy)], fill=SERIES[i], width=4 * S)
    if p['key'] == 'worst':
        d.text((R, top - 34 * S), f'ticks above the frame: longer than {p["ymax"]} ms', font=F_AX, fill=TEXT2, anchor='ra')
d.text(((L + R) / 2, PANELS[1]['bottom'] + 44 * S), 'minutes since the run was scored from (the world on screen)', font=F_AX, fill=TEXT2, anchor='ma')

img = img.resize((W // S, H // S), Image.LANCZOS)
out = out or os.path.join(RUNS, 'fault-sites', 'charts', '+'.join(labels) + '.png')
os.makedirs(os.path.dirname(out), exist_ok=True)
img.save(out)
print(out)
for i, r in enumerate(runs):
    print(f"  {names[i]}: {len(r['fps'])} s charted, {r['mean_fps']:.1f} fps average, median {r['median']:.1f} ms, {r['over100']:.2f} % over 100 ms")
