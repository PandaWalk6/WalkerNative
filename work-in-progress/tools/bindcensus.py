"""Step 2a census lines of a run: median over 5 s windows with >= MIN draws a frame (from the bind native line's stages)."""
import re, sys, statistics
path = sys.argv[1]
skip = int(sys.argv[2]) if len(sys.argv) > 2 else 6   # first windows left out
num = r'([\d.]+)'
pats = {
    'new': r'kept by what they hold ' + num + r' \(' + num + r' slots\)',
    'same_frame': r'earlier list of this frame ' + num + r' \(' + num + r' %, slots ' + num,
    'mine_of_same': r'of them by this thread ' + num + r' \(' + num,
    'prev': r'else in the 2 frames before ' + num + r' \(' + num + r' %, slots ' + num,
    'any': r'or the 2 before: ' + num + r' % of tables, ' + num,
    'mine_any': r"own earlier lists \(this frame or the 2 before\) " + num + r' \(' + num + r' %, slots ' + num,
    'keys': r'keys new to the map ' + num,
    'views': r'VIEWS MADE per frame ' + num + r': constant ' + num + r', buffer ' + num + r', texture ' + num + r', other ' + num + r'; first in a recording \(make_listed\) ' + num,
}
opats = r'shader without table root CBVs ' + num + r' \(' + num + r' slots\); with them but not for this table ' + num + r' \(' + num + r' slots\); without a constant buffer ' + num + r' \(' + num
rows, orows, binds, thin, frames = [], [], [], [], []
for line in open(path, encoding='utf-8', errors='replace'):
    if 'bind census (VICTORY_BIND_CENSUS=1, step 2a) per frame: new' in line:
        r = {}
        for k, p in pats.items():
            m = re.search(p, line)
            r[k] = tuple(float(x) for x in m.groups()) if m else None
        rows.append(r)
    elif 'per frame, new tables NOT kept' in line:
        m = re.search(opats, line)
        if m:
            orows.append(tuple(float(x) for x in m.groups()))
    elif 'bind native (VICTORY_BIND_NATIVE=1' in line:
        m = re.search(r'stages with table root CBVs ' + num, line)
        m2 = re.search(r'\(ON\): new ' + num + r', found again at the same title table ' + num + r', at another ' + num, line)
        m3 = re.search(r'slots made in new tables ' + num, line)
        binds.append((float(m.group(1)) if m else 0, tuple(float(x) for x in m2.groups()) if m2 else None, float(m3.group(1)) if m3 else 0))
    elif 'list calls translated by threads of ours per frame' in line:
        m = re.search(r': (\d+) in ([\d.]+) ms \(all threads\)', line)
        if m:
            thin.append(float(m.group(2)))
print(f"{len(rows)} census lines, {len(orows)} other lines, {len(binds)} bind lines, {len(thin)} THIN lines")
rows = rows[skip:]
orows = orows[skip:]
binds = binds[skip:]
def med(vals):
    vals = [v for v in vals if v is not None]
    return statistics.median(vals) if vals else float('nan')
for k in pats:
    cols = list(zip(*[r[k] for r in rows if r[k]]))
    print(k, ' '.join(f"{med(c):.1f}" for c in cols))
if orows:
    cols = list(zip(*orows))
    print('not kept: no-native cbv tables/slots, partial tables/slots, cbv-free tables/slots:', ' '.join(f"{med(c):.0f}" for c in cols))
if binds:
    print('bind stages', f"{med([b[0] for b in binds]):.0f}", 'new/found same/found moved', ' '.join(f"{med(c):.0f}" for c in zip(*[b[1] for b in binds if b[1]])), 'slots', f"{med([b[2] for b in binds]):.0f}")
if thin:
    print('THIN ms/frame median (all 1 s lines after first 30)', f"{med(thin[30:]):.1f}")
# per-window trace (every 4th) for drift
for i, r in enumerate(rows):
    if i % 6 == 0 and r['new'] and r['any']:
        print(f"  w{i+skip:3d} new {r['new'][0]:6.0f} sameframe {r['same_frame'][1]:5.1f}% prev {r['prev'][1]:5.1f}% any {r['any'][0]:5.1f}%/{r['any'][1]:5.1f}% mine {r['mine_any'][1]:5.1f}% views {r['views'][0] if r['views'] else 0:6.0f}")
