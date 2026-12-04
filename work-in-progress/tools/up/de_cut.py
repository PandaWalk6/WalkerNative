# de_cut.py <label> (engineer U2): per 5-s window, the bytes never written back of ALL sites (the main DE_AFTER line,
# superseded + aged out, KiB a frame x frames) against the sum over the sites the by-site line lists (its top 16): a
# difference above the main line's rounding (0.05 KiB a frame x frames, twice) is never-written-back bytes of sites
# the by-site line cut off. Reads only.
import re, sys
path = f'E:/crash/victory-scarlett-5080-runs/bench-{sys.argv[1]}/stderr.log'
pairs = []; held = 0
for line in open(path, encoding='utf-8', errors='replace'):
    m = re.search(r'ledger DE_AFTER \(mode 2.*?last 5 s, (\d+) frames:.*superseded unwritten ([\d.]+) KiB a frame, aged out \(\d+ drains\) ([\d.]+)', line)
    if m:
        f = int(m.group(1)); pairs.append((f, (float(m.group(2)) + float(m.group(3))) * 1024 * f, 0.1 * 1024 * f, held)); held = 0
    elif 'DE_AFTER verify by allocation site' in line:
        held = sum(int(x) for x in re.findall(r' never (\d+) miss', line))
worst = 0; over = 0
for f, allb, tol, lb in pairs:
    d = allb - lb
    worst = max(worst, d)
    over += d > tol
print(f'{sys.argv[1]}: {len(pairs)} windows; never-written-back bytes outside the listed sites: worst window {worst:.0f} B, windows above rounding {over}')
