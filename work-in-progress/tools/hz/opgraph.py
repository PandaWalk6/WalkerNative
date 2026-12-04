"""(Engineer H, haze study) opgraph.py <frame-N-ops.txt> <resource>...: for each resource (0x... address of a title
texture object, as the ops listing and the dump file names give it), the ops that write it (render target, depth,
UAV) and the ops that read it (SRV), in listing order, with program names. With --reads <op index>: the textures an
op reads and writes."""
import re, sys
path = sys.argv[1]
args = sys.argv[2:]
text = open(path, encoding='utf-8', errors='replace').read()
ops = re.split(r'\n(?=\d+ list 0x)', text)
parsed = []
for op in ops:
    one = op.replace('\n', ' ')
    m = re.match(r'(\d+) list (0x[0-9a-f]+) (.*?) names \[([^\]]*)\]', one)
    if not m:
        continue
    idx, kind, names = int(m.group(1)), m.group(3)[:40], re.sub(r'_[0-9a-f]{6,}\b', '', m.group(4))
    w, r = set(), set()
    tg = re.search(r'targets \[([^\]]*)\]', one)
    if tg:
        w |= set(re.findall(r'(0x[0-9a-f]+) \d+x\d+', tg.group(1)))
    dp = re.search(r'depth Some\("(0x[0-9a-f]+)', one)
    if dp:
        w.add(dp.group(1) + '(depth)')
    for kind2, res in re.findall(r'(Uav|Srv) s\d+\+\d+: [^"]*? of (0x[0-9a-f]+)"', one):
        (w if kind2 == 'Uav' else r).add(res)
    # placed (title-memory) views: by address
    for kind2, at in re.findall(r'(Uav|Srv) s\d+\+\d+: placed uav=\w+ dim \d+ [^"]*? at (0x[0-9a-f]+)"', one):
        (w if kind2 == 'Uav' else r).add('placed@' + at)
    sizes = dict(re.findall(r'(\d+x\d+ f\d+) flags 0x\d of (0x[0-9a-f]+)', one)[::-1] and
                 [(b, a) for a, b in re.findall(r'(\d+x\d+ f\d+) flags 0x\d of (0x[0-9a-f]+)', one)])
    parsed.append((idx, kind, names, w, r, sizes))
if args and args[0] == '--reads':
    want = int(args[1])
    for idx, kind, names, w, r, sizes in parsed:
        if idx == want:
            print(idx, kind, names)
            print('  writes:', ' '.join(f'{x}[{sizes.get(x, "")}]' for x in sorted(w)))
            print('  reads: ', ' '.join(f'{x}[{sizes.get(x, "")}]' for x in sorted(r)))
    sys.exit()
for res in args:
    print(f'== {res}')
    for idx, kind, names, w, r, sizes in parsed:
        hitw = any(x.startswith(res) for x in w)
        hitr = res in r
        if hitw or hitr:
            print(f'  {idx:>5} {"W" if hitw else " "}{"R" if hitr else " "} {kind[:22]:22} {names}')
