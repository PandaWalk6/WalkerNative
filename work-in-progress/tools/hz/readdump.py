"""(Engineer H, haze study) readdump.py <label> <frame> [size filters...]: every target the dump saved at <frame>, in
first-use order, with the value range the log gives for it (dumpvals) and the programs that write it in the frame's
ops listing (frame-<frame>-ops.txt; whole when VICTORY_OPS_BY_RECORDING=1) - so the first target that carries a
defect names its pass. Filters as in pick.py (WxH or WxHfF); none = all targets of 128 px wide or more."""
import glob, os, re, sys
R = 'E:/crash/victory-scarlett-5080-runs'
label, frame = sys.argv[1], int(sys.argv[2])
want = set(sys.argv[3:])
cap = f'{R}/captures-{label}'
# values from the log
vals, last = {}, None
for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
    m = re.search(r'capture: target values format=(\d+) low=(\S+) high=(\S+) nonzero_percent=(\S+)', line)
    if m:
        last = m.groups()
        continue
    m = re.search(r'target values as packed light format=\d+ nonzero_bits_percent=(\S+) packed_high=(\S+)', line)
    if m and last:
        last = last + (m.group(2),)
        continue
    m = re.search(rf'frame saved path=.*frame-{frame}-(\d+)-(0x[0-9a-f]+)-', line)
    if m and last:
        vals[int(m.group(1))] = last
        last = None
    m = re.search(rf'stencil plane values.*frame={frame} resource=(0x[0-9a-f]+).*?values=(\[[^\]]*\])', line)
    if m:
        print(f'stencil of {m.group(1)}: {m.group(2)}')
# writers from the ops listing
writers = {}
ops_path = f'{cap}/frame-{frame}-ops.txt'
if os.path.exists(ops_path):
    text = open(ops_path, encoding='utf-8', errors='replace').read()
    for op in re.split(r'\n(?=\d+ list 0x)', text):
        one = op.replace('\n', ' ')
        m = re.match(r'(\d+) list \S+ .*? names \[([^\]]*)\]', one)
        if not m:
            continue
        name = re.sub(r'_[0-9a-f]{6,}\b', '', m.group(2))
        w = set(re.findall(r'(0x[0-9a-f]+) \d+x\d+', (re.search(r'targets \[([^\]]*)\]', one) or [None, ''])[1] if re.search(r'targets \[([^\]]*)\]', one) else ''))
        w |= set(re.findall(r'Uav s\d+\+\d+: [^"]*? of (0x[0-9a-f]+)"', one))
        for r in w:
            writers.setdefault(r, []).append((int(m.group(1)), name))
files = []
for p in glob.glob(os.path.join(cap, f'frame-{frame}-*-*.png')):
    m = re.match(rf'frame-{frame}-(\d+)-(0x[0-9a-f]+)-(\d+)x(\d+)-f(\d+)\.png', os.path.basename(p))
    if m:
        i, res, w, h, f = int(m.group(1)), m.group(2), int(m.group(3)), int(m.group(4)), m.group(5)
        keys = {f'{w}x{h}', f'{w}x{h}f{f}'}
        if (want and keys & want) or (not want and w >= 128):
            files.append((i, res, w, h, f))
for i, res, w, h, f in sorted(files):
    v = vals.get(i)
    vs = (f'{float(v[1]):.3g}..{float(v[2]):.4g} nz {float(v[3]):.0f}%' if v else '-')
    if v and len(v) > 4:
        vs = f'packed light max {float(v[4]):.4g}'
    ws = writers.get(res, [])
    names = []
    for _, n in ws:
        n = re.sub(r'\d+$', '#', n)
        if n not in names:
            names.append(n)
    print(f'{i:4d} {res} {w}x{h} f{f:<3} {vs:28} writers({len(ws)}): {"; ".join(names)[:160]}')
