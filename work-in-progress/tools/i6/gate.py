"""gate.py <label> [--ref <label>] (engineer I6): the gate figures of one run, whole run, from its own files. Reads only.

Told check (frames, stale, gate PASS/FAIL with the FAIL lines' words), card check THE BUG, pool (bound) K1-K3,
"left out hook", ERROR lines, device-removed lines, the list buffer pool's and textures told's last meter lines,
WARN kinds new against --ref (default all-gate-s-city), result.json's fps and completion, PIPELINES AT PLAY.
"""
import json
import re
import sys
from collections import Counter

R = 'E:/crash/victory-scarlett-5080-runs'
ansi = re.compile(r'\x1b\[[0-9;]*m')


def kinds(label):
    c = Counter()
    for line in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        if ' WARN ' in line or ' ERROR ' in line:
            m = re.search(r' (WARN|ERROR) (\S+): (.{0,70})', ansi.sub('', line))
            if m:
                c[(m.group(1), m.group(2), re.sub(r'\d+', 'N', re.sub(r'0x[0-9a-fA-F]+', 'X', m.group(3))))] += 1
    return c


def main():
    args = sys.argv[1:]
    ref = 'all-gate-s-city'
    if '--ref' in args:
        i = args.index('--ref'); ref = args[i + 1]; del args[i:i + 2]
    label = args[0]
    t = Counter(); fails = Counter(); last = {}
    for raw in open(f'{R}/bench-{label}/stderr.log', encoding='utf-8', errors='replace'):
        line = ansi.sub('', raw)
        if 'told check gate (round 34)' in line:
            m = re.search(r'frames: (PASS|FAIL) = stale ranges (\d+) \+ LET OFF (\d+)', line)
            if m:
                t['pass' if m.group(1) == 'PASS' else 'fail'] += 1
                if m.group(1) == 'FAIL':
                    fails[re.sub(r'\d+', 'N', line[line.index('FAIL'):][:160])] += 1
        elif 'told check (VICTORY_TOLD_CHECK=1' in line:
            m = re.search(r'last (\d+) frames:.*?stale ranges (\d+)', line)
            if m:
                t['frames'] += int(m.group(1)); t['stale'] += int(m.group(2))
        elif 'card check (VICTORY_CARD_CHECK=1' in line:
            t['cards'] += 1
            m = re.search(r'THE BUG, 0 is the goal\) (\d+)', line); t['bug'] += int(m.group(1)) if m else 0
            m = re.search(r'pool \(bound\) \[K1 (\d+) in \d+ pieces, K2 (\d+) in \d+ pieces, K3 (\d+) in', line)
            if m:
                t['poolk'] += sum(int(x) for x in m.groups())
        if 'left out hook' in line:
            t['leftout'] += 1
        if ' ERROR ' in line:
            t['error'] += 1
        if re.search(r'(?i)device.?removed|DXGI_ERROR_DEVICE|DEVICE_HUNG', line):
            t['removed'] += 1
        if 'list buffer pool in the last 5 s' in line:
            last['pool'] = line[line.index('list buffer pool'):].strip()[:260]
        if 'shown at another address' in line:
            last['told'] = line.strip()[-300:]
    res = json.load(open(f'{R}/bench-{label}/result.json'))
    print(f"{label}: complete {res.get('complete')} exit {res.get('game_exit_code')} fps {res.get('fps')} frame_ms {res.get('frame_ms')}")
    print(f"  told check {t['frames']} frames, stale {t['stale']}; gate PASS {t['pass']} FAIL {t['fail']}; card check lines {t['cards']}, "
          f"THE BUG {t['bug']}; pool K1-K3 words {t['poolk']}; left out hook {t['leftout']}; ERROR lines {t['error']}; device-removed lines {t['removed']}")
    for k, v in fails.most_common(6):
        print(f'  FAIL x{v}: {k}')
    for k in ('pool', 'told'):
        if k in last:
            print(f'  last {k} line: {last[k]}')
    try:
        print('  ' + open(f'{R}/bench-{label}/pipelines-at-play.txt', encoding='utf-8-sig').read().strip())
    except OSError:
        pass
    a, b = kinds(label), kinds(ref)
    new = [(k, v) for k, v in a.items() if k not in b]
    print(f'  WARN/ERROR kinds not in {ref}: {len(new)}')
    for k, v in sorted(new, key=lambda x: -x[1])[:15]:
        print(f'    x{v} {k[0]} {k[1]}: {k[2]}')


main()
