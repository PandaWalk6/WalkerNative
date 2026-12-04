"""(Engineer TN1, 2026-12-04) opsdiff.py <label> <frame A> <frame B> [--match TEXT] [--show N]: the draw listings of two
captures of a run (captures-<label>\\frame-N-ops.txt, VICTORY_OPS_BY_RECORDING / VICTORY_CAPTURE_AB_LIST), compared.
Reads only.

A record is a line starting "<n> list 0x..." and the lines after it up to the next record. Per frame:
  - the draws and dispatches grouped by (programs, targets): counts, and the groups whose count differs between the two
    frames (present in one only, or by more than a quarter);
  - the records whose programs contain TEXT (default "TiledLighting"), each with its programs, targets, scissor and
    the table entries it shows (kind, place, what), the first N (default 40) per frame, so that what the two forms
    bound for the same programs can be set side by side.
"""
import re, sys
from collections import Counter, OrderedDict

R = 'E:/crash/victory-scarlett-5080-runs'
args = sys.argv[1:]
label, fa, fb = args[0], args[1], args[2]
match = args[args.index('--match') + 1] if '--match' in args else 'TiledLighting'
show = int(args[args.index('--show') + 1]) if '--show' in args else 40
REC = re.compile(r'^\d+ list 0x[0-9a-f]+ ')


def records(frame):
    out, cur = [], None
    for line in open(f'{R}/captures-{label}/frame-{frame}-ops.txt', encoding='utf-8', errors='replace'):
        if REC.match(line):
            if cur is not None:
                out.append(cur)
            cur = line.rstrip('\n')
        elif cur is not None:
            cur += ' ' + line.strip()
    if cur is not None:
        out.append(cur)
    return out


def field(rec, name):
    m = re.search(name + r' \[([^\]]*)\]', rec)
    return m.group(1) if m else ''


def kind(rec):
    m = re.match(r'^\d+ list 0x[0-9a-f]+ (\w+)', rec)
    return m.group(1) if m else '?'


def tables(rec):
    m = re.search(r'tables \[(.*)\]\s*$', rec)
    if not m:
        return []
    return re.findall(r'"([^"]*)"', m.group(1))


def group_key(rec):
    return (field(rec, 'names'), field(rec, 'targets'))


recs = {f: records(f) for f in (fa, fb)}
groups = {f: Counter(group_key(r) for r in recs[f] if kind(r) in ('indirect', 'draw', 'dispatch', 'mesh', 'drawindexed')) for f in recs}
print(f'{label}: frame {fa}: {len(recs[fa])} records; frame {fb}: {len(recs[fb])} records')
print(f'groups (programs, targets) whose count differs between {fa} and {fb}:')
keys = sorted(set(groups[fa]) | set(groups[fb]), key=lambda k: -(groups[fa][k] + groups[fb][k]))
n = 0
for k in keys:
    a, b = groups[fa][k], groups[fb][k]
    if a == b or (a and b and abs(a - b) <= 0.25 * max(a, b)):
        continue
    print(f'  {a:5d} {b:5d}  [{k[0][:110]}] -> [{k[1][:80]}]')
    n += 1
    if n >= 60:
        print('  ...')
        break
for f in (fa, fb):
    hits = [r for r in recs[f] if match in field(r, 'names')]
    print(f'\nframe {f}: {len(hits)} records with "{match}" in their programs')
    by_prog = OrderedDict()
    for r in hits:
        by_prog.setdefault(field(r, 'names'), []).append(r)
    for names, rs in by_prog.items():
        print(f'  {len(rs):4d} x [{names}] targets [{field(rs[0], "targets")}] scissor [{field(rs[0], "scissor")}]')
    for r in hits[:show]:
        head = re.match(r'^(\d+ list 0x[0-9a-f]+ [^\[]*)', r).group(1)
        print(f'  - {head.strip()} [{field(r, "names")}]')
        for t in tables(r):
            print(f'      {t[:160]}')
