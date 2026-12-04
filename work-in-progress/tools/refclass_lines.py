"""refclass_lines.py <bench label> [--skip-windows N]: the VICTORY_REFCLASS=1 lines of a run (engineer R,
refresh-work.md), averaged over its 5-s windows after the first N (default 12 = 60 s): per stage and class, and the card
stage's sends by class."""
import argparse
import collections
import re
import sys

RUNS = 'E:/crash/victory-scarlett-5080-runs'
ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip-windows', type=int, default=12)
a = ap.parse_args()
path = f'{RUNS}/bench-{a.label}/stderr.log'
ansi = re.compile(r'\x1b\[[0-9;]*m')
stage_re = re.compile(r'refresh classes \(VICTORY_REFCLASS=1\), (in front of the steps|between the steps|the last refreshes|elsewhere), per frame: (.*)$')
card_re = re.compile(r"refresh classes \(VICTORY_REFCLASS=1\), copies in the card's memory, per frame: what changed ([\d.]+) ms, taken ([\d.]+), recorded ([\d.]+), compare ([\d.]+), the rest of the stage ([\d.]+); sends by class: (.*)$")
cls_re = re.compile(r'\[([^\]]+)\] parts ([\d.]+) \(took nothing ([\d.]+)\), ([\d.]+) thread-ms \(([\d.]+) on the submitting thread\), asked ([\d.]+) MiB, taken ([\d.]+) MiB \(into copies in the card\'s memory ([\d.]+)\), told read ([\d.]+) MiB changed ([\d.]+), whole ([\d.]+) MiB, clean looks ([\d.]+) in ([\d.]+) ms, sampled same ([\d\-]+)(?: %)? of ([\d.]+) MiB')
send_re = re.compile(r'\[([^\]]+)\] copies ([\d.]+), runs ([\d.]+) \(([\d.]+) MiB\), word pairs ([\d.]+) \(([\d.]+) MiB\)')
FIELDS = ['parts', 'zero', 'ms', 'ms_sub', 'asked', 'taken', 'carded', 'told_read', 'told_changed', 'whole', 'clean_n', 'clean_ms', 'same_pct', 'sampled']
windows = collections.defaultdict(list)  # stage -> list of {class: dict}
cards = []
with open(path, encoding='utf-8', errors='replace') as f:
    for line in f:
        line = ansi.sub('', line)
        m = stage_re.search(line)
        if m:
            w = {}
            for c in cls_re.finditer(m.group(2)):
                v = [float(x) if x != '-' else float('nan') for x in c.groups()[1:]]
                w[c.group(1)] = dict(zip(FIELDS, v))
            windows[m.group(1)].append(w)
            continue
        m = card_re.search(line)
        if m:
            w = dict(parts=[float(x) for x in m.groups()[:5]], sends={})
            for c in send_re.finditer(m.group(6)):
                w['sends'][c.group(1)] = [float(x) for x in c.groups()[1:]]
            cards.append(w)
print(f'{path}')
for st, ws in windows.items():
    ws = ws[a.skip_windows:]
    if not ws:
        continue
    n = len(ws)
    classes = sorted({c for w in ws for c in w}, key=lambda c: -sum(w.get(c, {}).get('ms', 0) for w in ws))
    print(f'\n{st} ({n} windows): class | parts (took 0) | thread-ms (submit) | asked MiB | taken MiB (card) | told read/changed MiB | whole MiB | clean looks n (ms) | sampled same %')
    for c in classes:
        g = lambda k: sum(w.get(c, {}).get(k, 0.0) for w in ws) / n
        sp = [w[c]['same_pct'] for w in ws if c in w and w[c]['same_pct'] == w[c]['same_pct']]
        same = f'{sum(sp) / len(sp):.0f}' if sp else '-'
        print(f'  {c:38} {g("parts"):7.0f} ({g("zero"):6.0f}) {g("ms"):6.2f} ({g("ms_sub"):5.2f}) {g("asked"):8.1f} {g("taken"):7.2f} ({g("carded"):6.2f}) {g("told_read"):6.2f}/{g("told_changed"):5.2f} {g("whole"):6.2f} {g("clean_n"):6.0f} ({g("clean_ms"):5.2f}) {same}')
cs = cards[a.skip_windows:]
if cs:
    n = len(cs)
    p = [sum(w['parts'][i] for w in cs) / n for i in range(5)]
    print(f'\ncopies in the card\'s memory ({n} windows): what changed {p[0]:.2f} ms, taken {p[1]:.2f}, recorded {p[2]:.2f}, compare {p[3]:.2f}, the stage in all {p[4]:.2f}')
    classes = sorted({c for w in cs for c in w['sends']}, key=lambda c: -sum(w['sends'].get(c, [0, 0, 0])[2] for w in cs))
    for c in classes:
        g = [sum(w['sends'].get(c, [0] * 5)[i] for w in cs) / n for i in range(5)]
        print(f'  {c:38} copies {g[0]:5.1f}  runs {g[1]:7.0f} ({g[2]:6.2f} MiB)  word pairs {g[3]:7.0f} ({g[4]:.3f} MiB)')
