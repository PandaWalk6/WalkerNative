"""cclines.py <bench label> [--skip-s S] [--bits B]: engineer CC's meter lines of a run averaged over the 5-s windows
after the first S seconds of gameplay lines (default 90): the card stage finer (`copies in the card's memory, finer`),
the fills by class, the step meter (`the lists' steps by kind`), the card split, the pool pull, the sends.

With --bits B (0 or 1, needs VICTORY_AB phases in the log): only windows in phases with that bit 0 (B=0) or set (B=1)
of the first A/B switch."""
import argparse
import datetime as dt
import collections
import re
import statistics as st

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip-s', type=float, default=90)
ap.add_argument('--bits', type=int, default=None)
ap.add_argument('--from-epoch', type=float, default=0, help='also leave out lines before this UTC epoch (warm part)')
a = ap.parse_args()
ansi = re.compile(r'\x1b\[[0-9;]*m')
ts_re = re.compile(r'^(\d{4}-\d\d-\d\dT(\d\d):(\d\d):(\d\d\.\d+))Z')
num = r'([\d.]+)'

lines = []
with open(f'{RUNS}/bench-{a.label}/stderr.log', encoding='utf-8', errors='replace') as f:
    for line in f:
        line = ansi.sub('', line)
        m = ts_re.match(line)
        if not m:
            continue
        t = int(m.group(2)) * 3600 + int(m.group(3)) * 60 + float(m.group(4))
        if a.from_epoch and dt.datetime.fromisoformat(m.group(1)[:26]).replace(tzinfo=dt.timezone.utc).timestamp() < a.from_epoch:
            continue
        lines.append((t, line))
if not lines:
    raise SystemExit('no lines')

# A/B phase bits: "A/B phase N bits B on [...]: ..." is logged at the END of phase N.
phase_re = re.compile(r'A/B phase (\d+) bits (\d+) on')
first_game = None
for t, line in lines:
    if "copies in the card's memory, finer" in line:
        first_game = t
        break
if first_game is None:
    raise SystemExit('no ccmeter lines (not a cardcopy build?)')
t0 = first_game + a.skip_s
ends = []
for t, line in lines:
    m = phase_re.search(line)
    if m:
        ends.append((t, int(m.group(2))))


def bit_at(t):
    # the phase whose end line is the first at or after t (a window line at the very end belongs to it)
    for tt, bb in ends:
        if t <= tt - 1.0:
            return bb
    return None


def keep(t):
    if t < t0:
        return False
    if a.bits is None:
        return True
    b = bit_at(t)
    return b is not None and (b & 1) == a.bits


def med(vals):
    return st.mean(vals) if vals else float('nan')


acc = collections.defaultdict(list)
for t, line in lines:
    if not keep(t):
        continue
    if "copies in the card's memory, finer" in line:
        for name, ms, n in re.findall(r'(list: [^,;]+?|declared: [^,;]+?) ([\d.]+) ms \(([\d.]+)\)', line):
            acc[f'cc {name} ms'].append(float(ms))
            acc[f'cc {name} n'].append(float(n))
        m = re.search(r'send lists executed ([\d.]+), submissions ([\d.]+) with ([\d.]+) lists and ([\d.]+) preludes \(of their lists naming no texture an earlier list of the submission names ([\d.]+); holding barriers ([\d.]+), twin copies ([\d.]+), card fills ([\d.]+); card fills only ([\d.]+), barriers only ([\d.]+)\); declared writes over ([\d.]+) copies in ([\d.]+) ranges \(([\d.]+) MiB\)', line)
        if m:
            for k, v in zip(['send lists', 'submissions', 'lists', 'preludes', 'preludes fresh', 'p barriers', 'p twins', 'p fills', 'p fills only', 'p barriers only', 'declared copies', 'declared ranges', 'declared MiB'], m.groups()):
                acc['cc ' + k].append(float(v))
        m = re.search(r'send lists joined to their submission\'s call ([\d.]+)(?: \(with the first list\'s prelude in them ([\d.]+)\))?', line)
        if m:
            acc['cc send lists joined'].append(float(m.group(1)))
            if m.group(2):
                acc['cc first preludes merged'].append(float(m.group(2)))
        for kind, cls, copies, runs, mib, pairs in re.findall(r'\[(title-only copies|shader-written copies), ([^\]]+)\] copies ([\d.]+), runs ([\d.]+) \(([\d.]+) MiB\), pairs ([\d.]+)', line):
            acc[f'send {kind} | {cls} | runs'].append(float(runs))
            acc[f'send {kind} | {cls} | MiB'].append(float(mib))
            acc[f'send {kind} | {cls} | pairs'].append(float(pairs))
        for kind, cls, r, mib in re.findall(r'\[(declared|direct), ([^\]]+)\] ([\d.]+) ranges ([\d.]+) MiB', line):
            acc[f'decl {kind} | {cls} | ranges'].append(float(r))
            acc[f'decl {kind} | {cls} | MiB'].append(float(mib))
    elif "the card's own stamps per frame" in line:
        m = re.search(r'per frame: ([\d.]+) submissions, working ([\d.]+) ms, idle between them ([\d.]+) ms, the longest ([\d.]+) ms', line)
        if m:
            for k, v in zip(['submissions', 'working ms', 'idle between ms', 'longest ms'], m.groups()):
                acc['spans ' + k].append(float(v))
    elif "the card's own time (engineer CC)" in line:
        m = re.search(r'the send list ([\d.]+) ms in ([\d.]+) lists.*?compare after the lists ([\d.]+) ms in ([\d.]+)', line)
        if m:
            for k, v in zip(['send list ms', 'send lists', 'compare ms', 'compares'], m.groups()):
                acc['gpu ' + k].append(float(v))
    elif "the card's clock per frame" in line:
        m = re.search(r'nothing of ours queued ([\d.]+) ms \(the card about (\d+)% busy', line)
        if m:
            acc['queue clock: nothing queued ms'].append(float(m.group(1)))
            acc['queue clock: busy %'].append(float(m.group(2)))
    elif "preludes at the submission's front" in line:
        m = re.search(r'per frame: ([\d.]+) preludes, ([\d.]+) moved to the front \(([\d.]+) fronts\), kept: ([\d.]+) for a texture.*?, ([\d.]+) for card fills.*?, ([\d.]+) for twin copies.*?VERIFY.*?: ([\d.]+) fills, ([\d.]+) MiB compared, BYTES DIFFERENT ([\d.]+) in ([\d.]+) fills', line)
        if m:
            for k, v in zip(['preludes', 'moved', 'fronts', 'kept texture', 'kept fills', 'kept twins', 'verify fills', 'verify MiB', 'verify bytes different', 'verify fills different'], m.groups()):
                acc['front ' + k].append(float(v))
    elif "the lists' fills by class" in line:
        for cls, n, mib in re.findall(r'\[([^\]]+)\] ([\d.]+) \(([\d.]+) MiB\)', line):
            acc[f'fills | {cls} | n'].append(float(n))
            acc[f'fills | {cls} | MiB'].append(float(mib))
    elif "the lists' steps by kind per frame" in line:
        for name, n, ms, first in re.findall(r'([a-zA-Z_:\' ()/,.\-]+?): ([\d.]+) in ([\d.]+) ms(?: \(refreshes/fills first ([\d.]+)\))?', line):
            name = name.strip(' ;')
            acc[f'step {name} n'].append(float(n))
            acc[f'step {name} ms'].append(float(ms))
            if first:
                acc[f'step {name} flushed'].append(float(first))
    elif "copies in the card's memory per frame, the submitting thread" in line:
        m = re.search(r'([\d.]+) calls, ([\d.]+) copies with changes, ([\d.]+) ranges;\s+gathered ([\d.]+) ms, twins made ([\d.]+), bytes taken ([\d.]+), sends and hash passes recorded ([\d.]+), compare planned and recorded ([\d.]+)', line)
        if m:
            for k, v in zip(['calls', 'copies', 'ranges', 'gathered', 'twins', 'taken', 'recorded', 'compare'], m.groups()):
                acc['split ' + k].append(float(v))
    elif "bytes of submissions' own sent up" in line:
        m = re.search(r'([\d.]+) MB in ([\d.]+) runs, ([\d.]+) words in scatters; ([\d.]+) ms', line)
        if m:
            for k, v in zip(['MB', 'runs', 'words', 'ms'], m.groups()):
                acc['own ' + k].append(float(v))
    elif 'pool pull (VICTORY_POOL_PULL' in line:
        m = re.search(r'([\d.]+) runs, ([\d.]+) MiB pulled.*?in ([\d.]+) submissions \(recorded in ([\d.]+) ms\)', line)
        if m:
            for k, v in zip(['runs', 'MiB', 'subs', 'ms'], m.groups()):
                acc['pull ' + k].append(float(v))
    elif 'crit meter per frame (VICTORY_CRIT_METER)' in line:
        m = re.search(r'submitting thread jobs ([\d.]+) ms wall, ([\d.]+) on a processor .*?its whole loop ([\d.]+) wall ([\d.]+) on a processor, idle in the line ([\d.]+); translating chunks ([\d.]+) thread-ms wall, ([\d.]+) on a processor', line)
        if m:
            for k, v in zip(['submit jobs wall', 'submit jobs on processor', 'submit loop wall', 'submit loop on processor', 'submit idle in line', 'thin chunks wall', 'thin chunks on processor'], m.groups()):
                acc['cpu ' + k].append(float(v))
    elif 'list calls translated by threads of ours per frame (VICTORY_THIN)' in line:
        m = re.search(r'\(VICTORY_THIN\): (\d+) in ([\d.]+) ms', line)
        if m and int(m.group(1)) >= 5000:
            acc['cpu THIN calls'].append(float(m.group(1)))
            acc['cpu THIN ms (all threads)'].append(float(m.group(2)))
    elif 'waits for every earlier shader write, per frame' in line:
        m = re.search(r"per frame: (\d+) for the title's barrier groups, (\d+) for its barriers on buffers; (\d+) indirect commands bounded.*?barrier experiment (\d+)", line)
        if m:
            for k, v in zip(['groups waits', 'buffer waits', 'indirect bounded', 'experiment'], m.groups()):
                acc['bar ' + k].append(float(v))
    elif 'barrier census (engineer CC), per frame' in line:
        m = re.search(r'per frame: ([\d.]+) calls with ([\d.]+) groups; barriers global ([\d.]+), texture ([\d.]+), buffer ([\d.]+), other type ([\d.]+)', line)
        if m:
            for k, v in zip(['calls', 'groups', 'global', 'texture', 'buffer', 'other type'], m.groups()):
                acc['census ' + k].append(float(v))
        m = re.search(r'barriers by what they order: (.*?); CALLS by their most: (.*?) \(of the UAV/common ones, made so by a buffer barrier ([\d.]+)\); an exact translation would emit nothing for ([\d.]+)', line)
        if m:
            for what, text in (('barriers', m.group(1)), ('CALLS', m.group(2))):
                for name, v in re.findall(r'([a-zA-Z/ -]+?) ([\d.]+)(?:, |$)', text):
                    acc[f'census {what} {name.strip()}'].append(float(v))
            acc['census CALLS uav by buffer'].append(float(m.group(3)))
            acc['census CALLS droppable'].append(float(m.group(4)))
    elif 'preparing per frame, the submitting thread' in line:
        m = re.search(r'([\d.]+) ms asking the write watch.*?([\d.]+) putting the title\'s bytes.*?([\d.]+) in the lists\' steps \(refreshes ([\d.]+).*?copies and fills ([\d.]+).*?([\d.]+) snapshots, ([\d.]+) for copies in the card\'s memory, ([\d.]+) sending', line)
        if m:
            for k, v in zip(['asking', 'under flights', 'lists steps', 'refreshes', 'copies+fills', 'snapshots', 'card copies', 'sending'], m.groups()):
                acc['prep ' + k].append(float(v))

for k in sorted(acc):
    v = acc[k]
    print(f'{k:90s} {med(v):10.3f}  (n {len(v)})')
