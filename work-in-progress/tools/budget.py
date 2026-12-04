"""python budget.py <bench-label|stderr.log> [--min-draws 3000] [--skip N] [--last N] [--threads]
Per-thread processor budget from the thread meter (VICTORY_THREAD_METER=1, candidate-5080-cpubudget): averages each
group's row over the meter's windows in gameplay (the window's frame-rate lines average >= --min-draws draws), weighted
by frames; prints the groups sorted by processor-ms a frame with their share, kernel, context switches and priorities,
the sum against the process total and GetProcessTimes, and (with VICTORY_JOB_METER / VICTORY_SYNC_METER) the averaged
job and sync meter lines. --threads: also the busiest single threads (averaged where they appear)."""
import argparse, collections, os, re, statistics as st

ap = argparse.ArgumentParser()
ap.add_argument('log')
ap.add_argument('--min-draws', type=float, default=3000)
ap.add_argument('--skip', type=int, default=0, help='gameplay windows to drop at the start')
ap.add_argument('--last', type=int, default=0, help='keep only the last N gameplay windows')
ap.add_argument('--threads', action='store_true')
ap.add_argument('--ab-bit', type=int, default=-1, help='with VICTORY_AB: keep windows lying inside phases whose bit is --ab')
ap.add_argument('--ab', default='off', choices=['on', 'off'])
ap.add_argument('--max-frame-ms', type=float, default=90, help='drop windows slower than this (a sampler running, a hitch)')
a = ap.parse_args()
path = a.log if os.path.exists(a.log) else f'E:/crash/victory-scarlett-5080-runs/bench-{a.log}/stderr.log'
lines = open(path, errors='replace').read().splitlines()

FPS = re.compile(r'victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame')
WIN = re.compile(r'thread meter \(VICTORY_THREAD_METER\) window: (\d+) frames, ([\d.]+) ms a frame; all threads ([\d.]+) processor-ms a frame \(([\d.]+) processors\), GetProcessTimes ([\d.]+) ms a frame; the machine ([\d.]+) processors busy; (\d+) threads alive, (\d+) new, (\d+) ended')
GRP = re.compile(r'thread meter group: (.*?): (\d+) threads, ([\d.]+) ms a frame on a processor \(([\d.]+) kernel, ([\d.]+) user by the clock\), ([\d.]+) context switches a frame, priority \[([^\]]*)\]')
QUIET = re.compile(r'thread meter group: \(quiet.*?\): (\d+) threads, ([\d.]+) ms a frame, ([\d.]+) context switches a frame')
THR = re.compile(r'thread meter thread: (\d+) (.*?) \[(.*?)\]: ([\d.]+) ms a frame on a processor \(([\d.]+) kernel\), ([\d.]+) switches a frame, priority (-?\d+)(.*)$')
JOBP = re.compile(r'job meter \(VICTORY_JOB_METER\) pool (\S+): per frame jobs finished ([\d.]+) \(([\d.]+) ms from pop to next pop\), polls \(jobs queued again, not done\) ([\d.]+) \(([\d.]+) ms\), empty pops ([\d.]+), sleeps ([\d.]+) \(([\d.]+) ms asleep, summed\), wakes asked ([\d.]+)')
SYNC = re.compile(r'sync meter \(VICTORY_SYNC_METER\) per frame: (.*)$')
NUM = re.compile(r'-?\d+(?:\.\d+)?')
PH = re.compile(r'A/B phase (\d+) bits (\d+) on')
import datetime
def ts(l):
    try:
        return datetime.datetime.fromisoformat(l[:26]).timestamp()
    except ValueError:
        return None
phases = []  # (end time, bits)
for l in lines:
    m = PH.search(l)
    if m:
        phases.append((ts(l), int(m.group(2))))

windows = []
cur = None
draws = []
for l in lines:
    m = FPS.search(l)
    if m:
        draws.append((float(m.group(2)), int(m.group(3))))
        continue
    m = WIN.search(l)
    if m:
        if cur:
            windows.append(cur)
        cur = {'t': ts(l), 'frames': int(m.group(1)), 'frame_ms': float(m.group(2)), 'all': float(m.group(3)), 'cpus': float(m.group(4)),
               'gpt': float(m.group(5)), 'machine': float(m.group(6)), 'alive': int(m.group(7)), 'new': int(m.group(8)),
               'ended': int(m.group(9)), 'draws': [d for _, d in draws], 'groups': {}, 'threads': {}, 'jobs': {}, 'sync': [], 'misc': []}
        draws = []
        continue
    if cur is None:
        continue
    m = GRP.search(l)
    if m:
        cur['groups'][m.group(1)] = (int(m.group(2)), float(m.group(3)), float(m.group(4)), float(m.group(5)), float(m.group(6)), m.group(7))
        continue
    m = QUIET.search(l)
    if m:
        cur['groups']['(quiet groups)'] = (int(m.group(1)), float(m.group(2)), 0.0, 0.0, float(m.group(3)), '')
        continue
    m = THR.search(l)
    if m:
        cur['threads'][(m.group(1), m.group(2), m.group(3))] = (float(m.group(4)), float(m.group(5)), float(m.group(6)), int(m.group(7)), m.group(8))
        continue
    m = JOBP.search(l)
    if m:
        cur['jobs'][m.group(1)] = tuple(float(x) for x in m.groups()[1:])
        continue
    m = SYNC.search(l)
    if m:
        cur['sync'].append(m.group(1))
        continue
    if 'job meter: ' in l or 'sync meter: ' in l:
        cur['misc'].append(l.split(': ', 2)[-1] if False else l[l.find('meter: ') + 7:])
if cur:
    windows.append(cur)

game = [w for w in windows if w['draws'] and st.mean(w['draws']) >= a.min_draws and w['frame_ms'] <= a.max_frame_ms]
if a.ab_bit >= 0:
    want = 1 if a.ab == 'on' else 0
    def phase_of(t0, t1):
        prev = None
        for end, bits in phases:
            start = prev if prev is not None else end - 1e9
            if start <= t0 and t1 <= end:
                return bits
            prev = end
        return None
    kept = []
    for i, w in enumerate(game):
        t0 = w['t'] - w['frames'] * w['frame_ms'] / 1e3
        b = phase_of(t0, w['t'])
        if b is not None and (b >> a.ab_bit) & 1 == want:
            kept.append(w)
    game = kept
game = game[a.skip:]
if a.last:
    game = game[-a.last:]
print(f'{path}: {len(windows)} windows, {len(game)} in gameplay (>= {a.min_draws:.0f} draws)')
if not game:
    raise SystemExit
F = sum(w['frames'] for w in game)
wavg = lambda f: sum(f(w) * w['frames'] for w in game) / F
print(f"frame {wavg(lambda w: w['frame_ms']):.2f} ms, draws {wavg(lambda w: st.mean(w['draws'])):.0f}; all threads {wavg(lambda w: w['all']):.1f} processor-ms a frame "
      f"({wavg(lambda w: w['cpus']):.2f} processors); GetProcessTimes {wavg(lambda w: w['gpt']):.1f}; machine {wavg(lambda w: w['machine']):.2f} processors busy; "
      f"threads alive {wavg(lambda w: w['alive']):.0f}, new/ended a window {wavg(lambda w: w['new']):.1f}/{wavg(lambda w: w['ended']):.1f}")
names = collections.OrderedDict()
for w in game:
    for g in w['groups']:
        names[g] = 1
rows = []
for g in names:
    def get(w, k):
        v = w['groups'].get(g)
        return v[k] if v else 0.0
    n = max((w['groups'].get(g, (0,))[0] for w in game))
    ms = wavg(lambda w: get(w, 1)); kern = wavg(lambda w: get(w, 2)); cs = wavg(lambda w: get(w, 4))
    prio = collections.Counter(w['groups'][g][5] for w in game if g in w['groups']).most_common(1)[0][0]
    rows.append((ms, g, n, kern, cs, prio))
rows.sort(reverse=True)
tot = sum(r[0] for r in rows)
allms = wavg(lambda w: w['all'])
print(f"{'group':58} {'thr':>4} {'ms/frame':>9} {'share':>6} {'kern':>6} {'cs/frame':>9} {'ms/switch':>9} prio")
for ms, g, n, kern, cs, prio in rows:
    print(f"{g[:58]:58} {n:4d} {ms:9.2f} {ms / allms:6.1%} {kern:6.2f} {cs:9.1f} {(ms / cs if cs else 0):9.3f} [{prio}]")
print(f"{'sum of rows':58} {'':4} {tot:9.2f} {tot / allms:6.1%}   (process total {allms:.1f})")
if game[-1]['jobs']:
    print('job meter (averaged):')
    for p in sorted({p for w in game for p in w['jobs']}):
        v = [wavg(lambda w: w['jobs'].get(p, (0,) * 8)[k]) for k in range(8)]
        print(f'  pool {p}: jobs {v[0]:.0f} ({v[1]:.2f} ms), polls {v[2]:.0f} ({v[3]:.2f} ms), empty pops {v[4]:.0f}, sleeps {v[5]:.1f} ({v[6]:.2f} ms asleep), wakes {v[7]:.1f}')
if game[-1]['sync']:
    seqs = [[float(x) for x in NUM.findall(re.sub(r'\(0/1/2-15/16\+ ms\)|\(0/1-2 ms/3-100/>100/INFINITE\)', '', w['sync'][0]))] for w in game if w['sync']]
    k = min(len(s) for s in seqs)
    mean = [st.mean(s[i] for s in seqs) for i in range(k)]
    tmpl = re.sub(r'\(0/1/2-15/16\+ ms\)|\(0/1-2 ms/3-100/>100/INFINITE\)', '', game[-1]['sync'][0])
    it = iter(f'{x:.2f}' for x in mean)
    print('sync meter (averaged): ' + NUM.sub(lambda m: next(it, m.group(0)), tmpl))
print('last gameplay window, job/sync detail lines:')
for l in game[-1]['misc']:
    print('  ' + l[:400])
if a.threads:
    acc = collections.defaultdict(list)
    for w in game:
        for k, v in w['threads'].items():
            acc[k].append(v)
    top = sorted(acc.items(), key=lambda kv: -st.mean(x[0] for x in kv[1]))
    print('busiest threads (mean where listed):')
    for (tid, label, g), vs in top[:45]:
        print(f"  {tid:>6} {label[:60]:60} [{g[:28]}] {st.mean(x[0] for x in vs):6.2f} ms, kern {st.mean(x[1] for x in vs):5.2f}, cs {st.mean(x[2] for x in vs):6.1f}, prio {vs[-1][3]}{vs[-1][4][:160]}")
