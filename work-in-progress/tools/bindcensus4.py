"""(Engineer T5) Medians of the 'bind census 4' lines (1 s), windows with >= MIN new tables a frame (default 1000),
and of the 'bind native' / 'bind placed' / 'bind census (... NOT kept' lines of the same run.
usage: bindcensus4.py <stderr.log> [min new tables] [skip seconds from the first census line]"""
import re, sys, statistics
from datetime import datetime

path = sys.argv[1]
minimum = float(sys.argv[2]) if len(sys.argv) > 2 else 1000
skip = float(sys.argv[3]) if len(sys.argv) > 3 else 60
num = re.compile(r'-?[\d.]+')
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z')
names4 = ['new', 'slots_read', 'key_same%', 'key_other%', 'noplaced_same%', 'noplaced_other%', 'notex_same%', 'notex_other%',
          'first_shape%', 'only_unread%', 'read_differ%', 'only_placed%', 'placed_all_same_bytes%', 'only_tex%', 'only_buffer%',
          'more_kinds%', 'd_placed', 'd_placed_same_bytes', 'd_other_placed', 'd_buffer', 'd_tex_same_res', 'd_tex_other_res',
          'd_none', 'd_other', 'd_unread_slots', 'made_placed', 'made_other_placed', 'made_buffer', 'made_texture', 'made_other', 'made_none']
rows, native, notkept, first = [], [], [], None
for line in open(path, encoding='utf-8', errors='replace'):
    m = ts_re.match(line)
    if not m:
        continue
    t = datetime.fromisoformat(m.group(1)).timestamp()
    if 'bind census 4 (' in line:
        first = first or t
        body = line.split('per frame:', 1)[1]
        v = [float(x) for x in num.findall(body.replace('2 frames', 'two frames'))]
        if len(v) >= len(names4) and v[0] >= minimum and t - first >= skip:
            rows.append(v[:len(names4)])
    elif first and t - first >= skip and 'bind native (VICTORY_BIND_NATIVE=1' in line:
        g = lambda p: float(re.search(p, line).group(1))
        native.append([g(r'\(ON\): new ([\d.]+)'), g(r'same title table ([\d.]+)'), g(r'at another ([\d.]+)'), g(r'\(OFF\): new ([\d.]+)'),
                       g(r'slots made in new tables ([\d.]+)')])
    elif first and t - first >= skip and 'NOT kept' in line and 'bind census' in line:
        body = line.split('NOT kept by what they hold:', 1)[-1]
        notkept.append([float(x) for x in num.findall(body)[:6]])
print(len(rows), 'census-4 windows')
for i, name in enumerate(names4):
    col = [r[i] for r in rows]
    if col:
        print(f"{name:24s} median {statistics.median(col):9.1f}  min {min(col):9.1f}  max {max(col):9.1f}")
if native:
    print('bind native (same windows from skip on, all):', len(native))
    for i, name in enumerate(['new(ON)', 'found same', 'found other', 'old-way new', 'slots made']):
        col = [r[i] for r in native]
        print(f"  {name:14s} median {statistics.median(col):9.1f}")
if notkept:
    print('new tables NOT kept by content (cbv/no root cbvs, cbv/root not this table, no cbv), tables (slots):')
    for i in range(0, 6, 2):
        print(f"  {statistics.median(r[i] for r in notkept):7.0f} ({statistics.median(r[i + 1] for r in notkept):7.0f})")
