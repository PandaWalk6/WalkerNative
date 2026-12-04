"""nonmembers.py <label> [listings-folder] : copies of the section group (census group 1) that are NOT members of the
card memory by section (made before the group was chosen, or logged as partly over the chosen sections), with what
binds them in a run's frame listings (engineer R3)."""
import collections
import glob
import re
import sys

lab = sys.argv[1]
lst = sys.argv[2] if len(sys.argv) > 2 else r'E:\crash\victory-scarlett-5080-runs\captures-r3-on1-s-prison'
path = rf'E:\crash\victory-scarlett-5080-runs\bench-{lab}\stderr.log'
made = {}
chosen = None
partly = set()
census = None
groups = []
members_line = None
for ln in open(path, encoding='utf-8', errors='replace'):
    t = ln[:27]
    m = re.search(r"a buffer's host copy is in the card's memory start=(0x[0-9a-f]+) len=(\d+)", ln)
    if m:
        made.setdefault(int(m.group(1), 16), (t, int(m.group(2))))
    if 'card memory by section: the chosen sections' in ln and chosen is None:
        chosen = (t, ln.strip()[ln.find('start='):][:160])
    m = re.search(r'not a member \(pages elsewhere too\).*?start=(0x[0-9a-f]+)', ln) or re.search(r'start=(0x[0-9a-f]+) len=\S+ "?card memory by section: a copy over the chosen sections that is not a member', ln)
    if 'that is not a member' in ln:
        mm = re.search(r'start=(0x[0-9a-f]+)', ln)
        if mm:
            partly.add(int(mm.group(1), 16))
    m = re.search(r'section census \(R3\) group (\d+):', ln)
    if m:
        if m.group(1) == '1':
            groups = []
        groups.append(ln)
        census = groups
    if 'card memory by section (VICTORY_SECTION_CARD=' in ln:
        members_line = ln
print(f'{lab}: group chosen at {chosen}')
if members_line:
    m = re.search(r'members (\d+) \((\d+) alive', members_line)
    print('members (made, alive) at the last line:', m.groups() if m else None)
sec = re.search(r'sections=\["(0x[0-9a-f]+)"', chosen[1]).group(1) if chosen else None
rows = []
for g in census or []:
    head = g[g.find('sections ['):g.find('sections [') + 200]
    if sec and sec + ' (' in head:
        rows += re.findall(r'(0x[0-9a-f]+)\+(0x[0-9a-f]+) \(([^)]*)\)', g[g.find('copies:'):] if 'copies:' in g else g)
print(f'census copies over the chosen section {sec}: {len(rows)} in {sum(1 for g in census or [] if sec and sec + " (" in g[g.find("sections ["):g.find("sections [") + 200])} groups')
out = []
for a, n, info in rows:
    s = int(a, 16)
    when = made.get(s, ('?', 0))[0]
    before = chosen is not None and when != '?' and when < chosen[0]
    multi = re.search(r'sections (\d+)', info)
    multi = multi is not None and int(multi.group(1)) > 1
    if before or s in partly or multi:
        why = 'made before the group' if before else ('pages in other sections too' if multi else 'partly over the chosen sections')
        out.append((s, int(n, 16), info, why))
# Binders from the listings.
binders = collections.defaultdict(collections.Counter)
if out:
    for f in sorted(glob.glob(lst + r'\frame-*-ops.txt')):
        rec = []

        def flush():
            if not rec:
                return
            t = ''.join(rec)
            nm = re.search(r'names \[([^\]]*)\]', t)
            nm = nm.group(1)[:80] if nm else '?'
            for m in re.finditer(r'"[0-9a-f]{16} (Srv|Uav) (s\d+\+\d+): (?:uav resource \S+ )?buffer Some\(\((\d+), (\d+)\)\)"', t):
                a = int(m.group(3))
                for s, n, _, _ in out:
                    if s <= a < s + n:
                        binders[s][(m.group(1), nm)] += 1
        for line in open(f, encoding='utf-8', errors='replace'):
            if re.match(r'^\d+ list ', line):
                flush()
                rec = [line]
            else:
                rec.append(line)
        flush()
print(f'NOT members: {len(out)}')
for s, n, info, why in out:
    print(f'  {s:#x}+{n:#x} ({why}): {info}')
    for (k, nm), c in binders[s].most_common(8):
        print(f'      {c:5d} {k} {nm}')
