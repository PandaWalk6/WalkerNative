# checks.py <label>... (engineer U2): the told and card checks of runs, summed over the whole run: told-check stale,
# gate PASS/FAIL lines and let-offs, "in flight at the check" by class; card check THE BUG, exempt E's words by kind
# (bound), and its pieces "not taken: nothing told left to take (H2: untold or late)". Reads only.
import re, sys
for label in sys.argv[1:]:
    path = f'E:/crash/victory-scarlett-5080-runs/bench-{label}/stderr.log'
    t = dict(stale=0, passes=0, fails=0, letoff=0, inflE=0, inflS=0, bug=0, h2=0, k1=0, k3=0, k1p=0, k3p=0, frames=0, cframes=0)
    for line in open(path, encoding='utf-8', errors='replace'):
        if 'told check gate (round 34)' in line:
            m = re.search(r'frames: (PASS|FAIL) = stale ranges (\d+) \+ LET OFF (\d+)', line)
            if m:
                t['passes' if m.group(1) == 'PASS' else 'fails'] += 1
                t['letoff'] += int(m.group(3))
        elif 'told check (VICTORY_TOLD_CHECK=1' in line:
            m = re.search(r'last (\d+) frames:.*?stale ranges (\d+)', line)
            if m:
                t['frames'] += int(m.group(1)); t['stale'] += int(m.group(2))
            m = re.search(r'in flight at the check .*?\(by class \[([^\]]*)\]', line)
            if m:
                e = re.search(r'\bE (\d+)', m.group(1)); s = re.search(r'slabs (\d+)', m.group(1))
                t['inflE'] += int(e.group(1)) if e else 0; t['inflS'] += int(s.group(1)) if s else 0
        elif 'card check (VICTORY_CARD_CHECK=1' in line:
            m = re.search(r'last (\d+) frames', line); t['cframes'] += int(m.group(1)) if m else 0
            m = re.search(r'THE BUG, 0 is the goal\) (\d+)', line); t['bug'] += int(m.group(1)) if m else 0
            m = re.search(r'nothing told left to take \(H2: untold or late\) (\d+)', line); t['h2'] += int(m.group(1)) if m else 0
            m = re.search(r'exempt E \(bound\) \[K1 (\d+) in (\d+) pieces, K2 \d+ in \d+ pieces, K3 (\d+) in (\d+) pieces', line)
            if m:
                t['k1'] += int(m.group(1)); t['k1p'] += int(m.group(2)); t['k3'] += int(m.group(3)); t['k3p'] += int(m.group(4))
    f = max(t['frames'], 1); cf = max(t['cframes'], 1)
    print(f"{label}: told check {t['frames']} frames: stale {t['stale']}; gate PASS {t['passes']} FAIL {t['fails']} (let-offs {t['letoff']}); "
          f"in flight at the check E {t['inflE']} ({t['inflE']/f:.2f} a frame), slabs {t['inflS']} ({t['inflS']/f:.2f}); card check {t['cframes']} frames: "
          f"THE BUG {t['bug']}; exempt E bound K1 {t['k1']/cf:.0f} words in {t['k1p']/cf:.1f} pieces a frame, K3 {t['k3']/cf:.0f} words in "
          f"{t['k3p']/cf:.2f} pieces a frame; exempt pieces not taken, nothing told left (H2) {t['h2']/cf:.2f} a frame")
