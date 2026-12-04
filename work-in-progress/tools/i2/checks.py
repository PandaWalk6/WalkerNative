"""(Engineer I) python checks.py <label> [...]: one run's correctness and hazard numbers from its bench folder.
Told check gate lines, card check THE BUG and pool (bound) K1-K4, pool pull, in place (arena address, CPU reads, frame
throttle, flights guard), upload-over-copy lines, slow stretches in the 5-s frame lines, errors."""
import re, sys, json, collections, datetime

R = 'E:/crash/victory-scarlett-5080-runs'
num = r'([\d.]+)'
rx_frame = re.compile(r'^(\S+Z).*?INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)')
rx_phase = re.compile(r'A/B phase (\d+) bits (\d+) on \[[^\]]*\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws')


def ts(s):
    return datetime.datetime.fromisoformat(s[:26].rstrip('Z')).timestamp()


def run(label):
    out = collections.OrderedDict()
    try:
        res = json.load(open(f'{R}/bench-{label}/result.json', encoding='utf-8-sig'))
        out['result'] = f"complete={res.get('complete')} exit={res.get('game_exit_code')} forced={res.get('forced_shutdown')} fps={res.get('fps')} frame_ms={res.get('frame_ms')} draws={res.get('draws')} errors={len(res.get('errors') or [])} exe={res.get('executable','').split(chr(92))[-2]}"
    except Exception as e:
        out['result'] = f'no result.json ({e})'
    gate = collections.Counter(); gate_fail = []
    bug = 0; bug_lines = 0; pool = [0, 0, 0, 0]; pool_max = [0, 0, 0, 0]
    pull = collections.defaultdict(list)
    ip_reads = []; thr = [0, 0]; flights = []; arena = []; uac = collections.Counter(); uac_first = None
    frames = []; phases = []; errs = collections.Counter(); warns = collections.Counter()
    fill_verify = []
    for l in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        if 'told check gate' in l:
            m = re.search(r'last (\d+) frames: (PASS|FAIL)', l)
            if m:
                gate[m.group(2)] += 1
                if m.group(2) == 'FAIL' and len(gate_fail) < 4:
                    gate_fail.append(l[:27] + ' ' + l[l.find('FAIL'):l.find('FAIL') + 260])
        elif 'card check (VICTORY_CARD_CHECK' in l:
            bug_lines += 1
            m = re.search(r'\(THE BUG, 0 is the goal\) (\d+)', l)
            if m:
                bug += int(m.group(1))
            m = re.search(r'pool \(bound\) \[K1 (\d+) in \d+ pieces, K2 (\d+) in \d+ pieces, K3 (\d+) in \d+ pieces, K4 (\d+)', l)
            if m:
                for i in range(4):
                    v = int(m.group(i + 1)); pool[i] += v; pool_max[i] = max(pool_max[i], v)
        elif 'pool pull (VICTORY_POOL_PULL=' in l:
            m = re.search(r'per frame: ([\d.]+) runs, ([\d.]+) MiB .*? in ([\d.]+) submissions \(recorded in ([\d.]+) ms\); refused \(no source\) ([\d.]+); told check let-offs ([\d.]+); pool lines left unmarked \(card unknown\) ([\d.]+) MiB', l)
            if m:
                for k, v in zip(('runs', 'MiB', 'subs', 'rec_ms', 'refused', 'letoffs', 'unmarked'), m.groups()):
                    pull[k].append(float(v))
        elif 'wc in place: ON' in l or 'wc in place: OFF' in l or 'wc in place: refused' in l or ('wc in place' in l and 'above_2_40' in l):
            arena.append(re.sub(r'\s+', ' ', l[l.find('wc in place'):])[:400])
        elif 'wc in place (VICTORY_WC_INPLACE=1' in l:
            m = re.search(r'CPU READS OF IN-PLACE MEMORY ([\d.]+) bytes in ([\d.]+) ms', l)
            if m:
                ip_reads.append((float(m.group(1)), float(m.group(2))))
            m = re.search(r'frame throttle: waits (\d+) \(([\d.]+) ms a frame\), timed out (\d+)', l)
            if m:
                thr[0] += int(m.group(1)); thr[1] += int(m.group(3))
        elif 'wc in place, flights' in l:
            m = re.search(r'VICTORY_WC_INPLACE_FLIGHTS (on|OFF)[^)]*\): flights declaring shader writes in the arena ([\d.]+) a frame of ([\d.]+), ([\d.]+) ranges \(([\d.]+) MiB\)', l)
            if m:
                flights.append((m.group(1), float(m.group(2)), float(m.group(3)), float(m.group(4)), float(m.group(5))))
        elif 'an upload of title memory into a texture runs after a host copy' in l:
            m = re.search(r'left_out=(\w+)', l)
            uac[m.group(1) if m else '?'] += 1
        elif 'A/B phase' in l:
            m = rx_phase.search(l)
            if m:
                phases.append(tuple(float(x) for x in m.groups()))
        elif 'FILL_FROM_CARD' in l and ('DIFFERENT' in l or 'different' in l):
            fill_verify.append(re.sub(r'\s+', ' ', l[28:])[:330])
        m = rx_frame.search(l)
        if m:
            frames.append((ts(m.group(1)), float(m.group(3)), int(m.group(4)), int(m.group(6))))
        if ' ERROR ' in l[:40]:
            errs[re.sub(r'0x[0-9a-f]+|\d+', '#', l[28:])[:150]] += 1
        elif ' WARN ' in l[:40]:
            warns[re.sub(r'0x[0-9a-f]+|\d+', '#', l[28:])[:120]] += 1
    print(f'== {label}: {out["result"]}')
    for a in arena[:2]:
        print('   arena:', a)
    if gate:
        print(f'   told check gate: PASS {gate["PASS"]} FAIL {gate["FAIL"]}')
        for g in gate_fail:
            print('     ', g)
    if bug_lines:
        print(f'   card check: {bug_lines} lines, THE BUG {bug}; pool (bound) words K1 {pool[0]} K2 {pool[1]} K3 {pool[2]} K4 {pool[3]} (max a line {pool_max})')
    if pull:
        g = pull['runs'][len(pull['runs']) // 2:]
        avg = lambda k: sum(pull[k][len(pull[k]) // 2:]) / max(1, len(pull[k][len(pull[k]) // 2:]))
        print(f'   pool pull (2nd half means/frame): runs {avg("runs"):.0f}, {avg("MiB"):.2f} MiB, recorded {avg("rec_ms"):.3f} ms, refused {avg("refused"):.2f} (max {max(pull["refused"]):.1f}), let-offs {avg("letoffs"):.1f}, unmarked {avg("unmarked"):.1f} MiB; lines {len(pull["runs"])}')
    if ip_reads:
        h = ip_reads[len(ip_reads) // 2:]
        print(f'   in place: CPU reads of the arena (2nd half mean) {sum(x[0] for x in h)/len(h):.0f} B/frame in {sum(x[1] for x in h)/len(h):.2f} ms; frame throttle waits {thr[0]}, timed out {thr[1]}')
    if flights:
        h = flights[len(flights) // 2:]
        print(f'   flights guard {h[-1][0]}: declaring {sum(x[1] for x in h)/len(h):.1f} of {sum(x[2] for x in h)/len(h):.1f} flights a frame, {sum(x[3] for x in h)/len(h):.1f} ranges, {sum(x[4] for x in h)/len(h):.1f} MiB a frame')
    if uac:
        print(f'   upload-after-copy lines: {dict(uac)}')
    for f in fill_verify[-3:]:
        print('   fill verify:', f)
    g = [f for f in frames if f[2] >= 1000]
    if g:
        t0 = g[0][0]
        slow = []; cur = None
        for t, ms, dr, mk in g:
            if ms > 100:
                cur = cur or [t, t, 0, mk]; cur[1] = t; cur[2] = max(cur[2], ms)
            else:
                if cur:
                    slow.append(cur)
                cur = None
        if cur:
            slow.append(cur)
        long = [s for s in slow if s[1] - s[0] >= 20]
        ms = sorted(f[1] for f in g if f[0] - t0 > 60)
        print(f'   frame lines (>=1000 draws, after 60 s): {len(ms)}, median {ms[len(ms)//2] if ms else 0:.1f} ms; slow stretches >100 ms lasting >=20 s: ' +
              (', '.join(f'{s[0]-t0:.0f}-{s[1]-t0:.0f} s (max {s[2]:.0f} ms, pipelines being made {s[3]})' for s in long) or 'none') +
              f'; slow lines >100 ms in all {sum(1 for f in g if f[1] > 100)}')
    if phases:
        P = [p for p in phases if p[6] >= 3000 and p[4] < 150 and p[2] >= 100]
        if P:
            med = sorted(p[4] for p in P)
            print(f'   A/B phases kept {len(P)}: median of medians {med[len(med)//2]:.1f} ms; at pacing (<=34.0) {sum(1 for p in P if p[4] <= 34.0)}/{len(P)}')
    if errs:
        print(f'   ERROR lines {sum(errs.values())}: ' + ' | '.join(f'{n}x {k}' for k, n in errs.most_common(4)))
    if warns:
        print(f'   WARN lines {sum(warns.values())}, top: ' + ' | '.join(f'{n}x {k}' for k, n in warns.most_common(5)))


for lab in sys.argv[1:]:
    run(lab)
