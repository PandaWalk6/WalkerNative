"""(Engineer TN1) abcrit.py <label> <switch> [--skip S] [--min-draws D]: the translation threads' time per arm of a
same-run A/B (VICTORY_AB=<seconds>,<switch>,...), read from the run's stderr.log. Reads only.

Per phase (between two "A/B phase N bits B on [...]" lines; the first S seconds left out, default 3; phases under D
draws a frame left out, default 2000): the means of the 1-s lines inside it:
  - crit meter (VICTORY_CRIT_METER=1): "translating chunks W thread-ms wall, P on a processor" (per frame);
  - THIN line: "list calls translated by threads of ours per frame (VICTORY_THIN): C in M ms (all threads)";
and the phase's own frame median and draws a frame from its A/B line.
Prints each arm's mean over its phases, then the pairs: each ON phase against the mean of the OFF phases just
before and after it (differences ON - OFF: mean, standard error, how many lower), which takes out the route's slow
drift in content (a replay is not the same twice; neighbouring phases are 10 s apart).
"""
import re, sys, statistics as st, datetime as dt

R = 'E:/crash/victory-scarlett-5080-runs'
args = sys.argv[1:]
label, switch = args[0], args[1]
skip = float(args[args.index('--skip') + 1]) if '--skip' in args else 3.0
min_draws = int(args[args.index('--min-draws') + 1]) if '--min-draws' in args else 2000
# --after HH:MM:SS (UTC, as the log): only phases that begin at or after it (e.g. once the start-up pipelines are made).
after = args[args.index('--after') + 1] if '--after' in args else None

RX_AB = re.compile(r'A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')
RX_CRIT = re.compile(r'translating chunks ([\d.]+) thread-ms wall, ([\d.]+) on a processor \(([-\d.]+) off\), (\d+) chunks')
RX_THIN = re.compile(r'list calls translated by threads of ours per frame \(VICTORY_THIN\): (\d+) in ([\d.]+) ms')
RX_SUBMIT = re.compile(r'submitting thread jobs ([\d.]+) ms wall, ([\d.]+) on a processor')
RX_LISTS = re.compile(r'lists binding the =1 form ([\d.]+), the =0 form ([\d.]+)')
RX_SHARE = re.compile(r'VICTORY_BIND_SHARE (ON|OFF) now\) per frame over [\d.]+ frames: stages with table root CBVs ([\d.]+)')


def t_of(line):
    return dt.datetime.strptime(line[:26], '%Y-%m-%dT%H:%M:%S.%f').timestamp()


phases, lines = [], []
prev = None
with open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace') as f:
    for line in f:
        if not line[:4].isdigit():
            continue
        m = RX_AB.search(line)
        if m:
            t = t_of(line)
            if prev is not None:
                on = switch in [s.strip() for s in m.group(3).split(',')] or switch in m.group(3).split()
                phases.append(dict(n=int(m.group(1)), b=prev, e=t, on=on, frames=int(m.group(4)),
                                   median=float(m.group(6)), mean=float(m.group(5)), draws=int(m.group(8))))
            prev = t
            continue
        for rx, kind in ((RX_CRIT, 'crit'), (RX_THIN, 'thin'), (RX_LISTS, 'lists'), (RX_SHARE, 'share')):
            m = rx.search(line)
            if m:
                lines.append((t_of(line), kind, m.groups(), line))
                break
        m = RX_SUBMIT.search(line)
        if m:
            lines.append((t_of(line), 'submit', m.groups(), line))

for p in phases:
    got = {}
    for (t, kind, g, _) in lines:
        # A 1-s line covers the second before it.
        if p['b'] + skip <= t - 1.0 and t <= p['e']:
            got.setdefault(kind, []).append(g)
    crit = got.get('crit', [])
    thin = got.get('thin', [])
    p['crit_wall'] = st.mean(float(g[0]) for g in crit) if crit else None
    p['crit_cpu'] = st.mean(float(g[1]) for g in crit) if crit else None
    p['thin_ms'] = st.mean(float(g[1]) for g in thin) if thin else None
    p['calls'] = st.mean(float(g[0]) for g in thin) if thin else None
    p['per1k'] = (sum(float(g[1]) for g in thin) / sum(float(g[0]) for g in thin) * 1000) if thin and sum(float(g[0]) for g in thin) else None
    sub = got.get('submit', [])
    p['submit'] = st.mean(float(g[1]) for g in sub) if sub else None
    ls = got.get('lists', [])
    p['lists'] = (st.mean(float(g[0]) for g in ls), st.mean(float(g[1]) for g in ls)) if ls else None
    sh = got.get('share', [])
    p['share'] = sh[-1][0] if sh else None

use = [p for p in phases if p['draws'] >= min_draws]
if after:
    day = dt.datetime.fromtimestamp(phases[0]['b']).strftime('%Y-%m-%d') if phases else ''
    cut = dt.datetime.strptime(day + 'T' + after, '%Y-%m-%dT%H:%M:%S').timestamp()
    use = [p for p in use if p['b'] >= cut]
keys = [('median', 'frame median ms (phase line)'), ('mean', 'frame mean ms (phase line)'), ('draws', 'draws a frame'),
        ('calls', 'list calls a frame (THIN line)'), ('thin_ms', 'THIN line: ms in translation a frame (all threads)'),
        ('crit_wall', 'crit: translating chunks thread-ms wall a frame'), ('crit_cpu', 'crit: ... on a processor'),
        ('per1k', 'THIN ms per 1k list calls'), ('submit', 'crit: submitting thread jobs on a processor')]
print(f'{label}: {len(phases)} phases, {len(use)} with >= {min_draws} draws a frame; first {skip:.0f} s of each left out')
for on in (False, True):
    ps = [p for p in use if p['on'] == on]
    out = []
    for k, name in keys:
        v = [p[k] for p in ps if p[k] is not None]
        out.append(f'{k} {st.mean(v):.2f}' if v else f'{k} -')
    print(f'  {switch} {"ON " if on else "off"} ({len(ps)} phases): ' + '; '.join(out))
    ls = [p['lists'] for p in ps if p['lists']]
    if ls:
        print(f'      lists a frame binding the =1 form {st.mean(a for a, _ in ls):.0f}, the =0 form {st.mean(b for _, b in ls):.0f}')
    sh = [p['share'] for p in ps if p['share']]
    if sh:
        print(f'      bind native line says VICTORY_BIND_SHARE: {", ".join(sorted(set(sh)))}')

# The "bind native" line (every 5 s): its numbers per arm (lines inside the arm's phases, past the skip).
RX_NUM = re.compile(r'([A-Za-z][A-Za-z =()0-9,\'-]*?) (-?[\d.]+)(?=[;,)]| \(|$)')
bn = {True: [], False: []}
for (t, kind, g, line) in lines:
    if kind != 'share':
        continue
    for p in use:
        if p['b'] + skip <= t - 5.0 and t <= p['e']:
            body = line.split('per frame over', 1)[1]
            bn[p['on']].append([(k.strip(), float(v)) for k, v in RX_NUM.findall(body)])
for on in (False, True):
    rows = bn[on]
    if not rows:
        continue
    names = [k for k, _ in rows[0]]
    meds = []
    for i, name in enumerate(names):
        v = [r[i][1] for r in rows if len(r) > i and r[i][0] == name]
        if v:
            meds.append(f'{name[-40:]} {st.median(v):.0f}')
    print(f'  bind native line, {switch} {"ON " if on else "off"} ({len(rows)} lines wholly inside a phase), medians: ' + '; '.join(meds))

# (VICTORY_LIST_CALLS=1) The "descriptor tables per frame" line: each part's ms a frame, per arm (mean over the lines
# inside the arm's phases, past the skip; the line covers the seconds since the one before, taken as 1-5 s).
RX_TPART = re.compile(r'(?:; |, )([a-z(][^;]*?) ([\d.]+) ms \(([\d.]+) us a call\)')
tl = {True: [], False: []}
with open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace') as f:
    prev_t = None
    for line in f:
        if 'descriptor tables per frame, all recording threads' not in line:
            continue
        t = t_of(line)
        span = (t - prev_t) if prev_t else 5.0
        prev_t = t
        for p in use:
            if p['b'] + skip <= t - span and t <= p['e']:
                tl[p['on']].append(dict((m.group(1).strip(), float(m.group(2))) for m in RX_TPART.finditer(line)))
for on in (False, True):
    rows = tl[on]
    if not rows:
        continue
    names = list(rows[0])
    print(f'  descriptor tables (VICTORY_LIST_CALLS), {switch} {"ON " if on else "off"} ({len(rows)} lines), ms a frame: '
          + '; '.join(f'{n[:44]} {st.mean(r.get(n, 0) for r in rows):.2f}' for n in names))

print('pairs: each ON phase - mean of its OFF neighbours (both with enough draws)')
by_n = {p['n']: p for p in phases}
for k, name in keys:
    d = []
    for p in use:
        if not p['on']:
            continue
        nb = [by_n.get(p['n'] - 1), by_n.get(p['n'] + 1)]
        nb = [q for q in nb if q and not q['on'] and q['draws'] >= min_draws and q[k] is not None]
        if not nb or p[k] is None:
            continue
        d.append(p[k] - st.mean(q[k] for q in nb))
    if len(d) >= 2:
        se = st.stdev(d) / len(d) ** 0.5
        print(f'  {name:52} {st.mean(d):+8.2f} (se {se:.2f}), n {len(d)}, ON lower in {sum(1 for x in d if x < 0)}')
