"""writers.py <label> : who writes title memory of ahead member pages (sections-9 logs, engineer R3).
Summarises the 'title memory of an AHEAD page differs' events and the 5-s lines' 'put down to' totals."""
import collections
import re
import sys

lab = sys.argv[1]
path = rf'E:\crash\victory-scarlett-5080-runs\bench-{lab}\stderr.log'
ev = []
last_line = None
for ln in open(path, encoding='utf-8', errors='replace'):
    if 'title memory of an AHEAD page differs' in ln:
        ev.append(ln.strip())
    elif 'card memory by section (VICTORY_SECTION_CARD=' in ln:
        last_line = ln
print(f'{lab}: {len(ev)} logged events (first 40, then every 500th)')
by = collections.Counter()
members = collections.Counter()
views = {}
ours = collections.Counter()
stores = collections.Counter()
for e in ev:
    m = re.search(r'put down to: (.*?); our last write over the page: (.*?); the title.s last caught store there: (.*?); the page.s views: \[(.*?)\]', e)
    mm = re.search(r'member (0x[0-9a-f]+\+0x[0-9a-f]+), page (0x[0-9a-f]+)', e)
    if not m or not mm:
        continue
    by[m.group(1)] += 1
    members[mm.group(1)] += 1
    ours[re.sub(r' at 0x[0-9a-f]+, \d+ frames ago', '', m.group(2))] += 1
    stores[re.sub(r'at 0x[0-9a-f]+ by title\+(0x[0-9a-f]+) on thread (\d+), \d+ frames ago', r'title+\1 thread \2', m.group(3))] += 1
    views.setdefault(mm.group(1), set()).add(m.group(4))
print('put down to:', dict(by))
print('members:', members.most_common(10))
print('our last write kinds:', ours.most_common(8))
print('caught stores:', stores.most_common(8))
for mem, vs in list(views.items())[:6]:
    print(f'views for {mem}:')
    for v in list(vs)[:3]:
        print('   ', v[:600])
for e in ev[:3]:
    print('EVENT:', e[e.index('title memory of an AHEAD'):][:900])
if last_line:
    m = re.search(r'put down to \[(.*?)\]', last_line)
    print('last line, put down to:', m.group(1) if m else None)
    m = re.search(r'DWORDS SENT BY TAKES [^;]*; since the start (\d+) KiB', last_line)
    print('dwords sent since the start KiB:', m.group(1) if m else None)
    m = re.search(r'made over ahead pages \d+ \(their CPU side there from another member.s: (\d+) pages since the start, from title memory for want of one: (\d+)\)', last_line)
    print('joins over ahead pages: from another member / alone:', m.groups() if m else None)
