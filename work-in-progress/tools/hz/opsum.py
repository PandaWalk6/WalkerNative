"""(Engineer H, haze study) opsum.py <frame-N-ops.txt> [filter regex]: one line per draw/dispatch of a frame's ops
listing: index, kind, program names (hash suffixes cut), render targets, UAV outputs, and texture inputs (SRVs) by
size/format/resource, plus any DROPPED/left-out note. With a regex, only ops whose line matches it."""
import re, sys
path = sys.argv[1]
flt = re.compile(sys.argv[2]) if len(sys.argv) > 2 else None
text = open(path, encoding='utf-8', errors='replace').read()
# ops start at the beginning of a line with "<n> list 0x..."
ops = re.split(r'\n(?=\d+ list 0x)', text)
for op in ops:
    one = op.replace('\n', ' ')
    m = re.match(r'(\d+) list (0x[0-9a-f]+) (.*?)(?: \[(?:compute|vertex|mesh|amplification)[^\]]*\])? names \[([^\]]*)\]', one)
    if not m:
        m2 = re.match(r'(\d+) list (0x[0-9a-f]+) (.{0,140})', one)
        if m2 and (not flt or flt.search(one)):
            print(f'{m2.group(1):>5} . {m2.group(3)}')
        continue
    if flt and not flt.search(one):
        continue
    idx, kind, names = m.group(1), m.group(3), m.group(4)
    names = re.sub(r'_[0-9a-f]{6,}\b', '', names)
    tg = re.search(r'targets \[([^\]]*)\]', one)
    tg = tg.group(1).replace('"', '') if tg else ''
    dp = re.search(r'depth (Some\("[^"]*"\)|None)', one)
    dp = dp.group(1).replace('Some("', '').replace('")', '') if dp else ''
    uav = re.findall(r'Uav s\d+\+\d+: (?:uav )?(?:texture |placed uav=true )?([^"]*?)"', one)
    srv = re.findall(r'Srv s\d+\+\d+: ([^"]*?)"', one)
    srv_t = [s for s in srv if not s.startswith('buffer') and 'dim 1 ' not in s]
    drop = re.findall(r'(DROPPED[^|"\]]{0,120}|left out[^|"\]]{0,80})', one)
    print(f'{idx:>5} {kind[:28]:28} {names}')
    if tg:
        print(f'        RT: {tg}  depth: {dp}')
    if uav:
        print('        UAV: ' + ' ; '.join(u[:70] for u in uav))
    if srv_t:
        print('        SRV: ' + ' ; '.join(s[:60] for s in srv_t))
    for d in drop:
        print('        ' + d)
