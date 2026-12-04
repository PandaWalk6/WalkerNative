"""(Engineer H, haze study) dumpvals.py <label> <frame> [filter...]: the value range the dump logged for each target it
saved at <frame> ("target values format=.. low=.. high=.. nonzero_percent=.." paired with the "frame saved
path=..frame-<frame>-<i>-.." line after it), so the normalized PNGs can be read with their real scale. Filters as in
pick.py (index, WxH, WxHfF)."""
import re, sys
R = 'E:/crash/victory-scarlett-5080-runs'
label, frame = sys.argv[1], int(sys.argv[2])
want = set(sys.argv[3:])
last = None
for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    m = re.search(r'capture: target values format=(\d+) low=(\S+) high=(\S+) nonzero_percent=(\S+)', line)
    if m:
        last = m.groups()
        continue
    m = re.search(rf'frame saved path=.*frame-{frame}-(\d+)-(0x[0-9a-f]+)-(\d+)x(\d+)-f(\d+)\.png', line)
    if m:
        i, res, w, h, f = m.groups()
        keys = {i, f'{w}x{h}', f'{w}x{h}f{f}'}
        if (not want or keys & want) and last:
            print(f'{int(i):4d} {res} {w}x{h} f{f}: low {float(last[1]):.4g} high {float(last[2]):.4g} nonzero {float(last[3]):.1f}%')
        last = None
