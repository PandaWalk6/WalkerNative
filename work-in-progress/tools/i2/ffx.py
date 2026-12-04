"""(Engineer I2) python ffx.py <label> ... : per run, the step meter's 'ledger::ffx_unskip in Batch::add' calls and ms a
frame (lines with >= 1000 calls), median / p90 and ns a call, the 'run_deferred whole' ms, and when the cost first
went above 5 ms a frame."""
import re, sys, numpy as np
R = 'E:/crash/victory-scarlett-5080-runs'
rx = re.compile(r'^(\S+)Z .*ledger::ffx_unskip in Batch::add: ([\d.]+) in ([\d.]+) ms')
rxr = re.compile(r'run_deferred whole: ([\d.]+) in ([\d.]+) ms')
for lab in sys.argv[1:]:
    v = []
    try:
        for ln in open(f'{R}/bench-{lab}/stderr.log', encoding='utf-8', errors='replace'):
            m = rx.search(ln)
            if m and float(m.group(2)) >= 1000:
                r = rxr.search(ln)
                v.append((m.group(1)[11:19], float(m.group(2)), float(m.group(3)), float(r.group(2)) if r else float('nan')))
    except FileNotFoundError:
        print(lab, 'no log'); continue
    if not v:
        print(f'{lab}: no ffx_unskip lines'); continue
    ms = np.array([x[2] for x in v]); n = np.array([x[1] for x in v]); rd = np.array([x[3] for x in v])
    first = next((x[0] for x in v if x[2] > 5), '-')
    print(f'{lab}: {len(v)} lines; ffx_unskip {np.median(n):.0f} calls/frame, {np.median(ms):.2f} ms/frame median, p90 {np.percentile(ms, 90):.2f}, '
          f'{1e6 * np.median(ms / n):.0f} ns/call; run_deferred {np.median(rd):.1f} ms; first > 5 ms at {first}; lines > 5 ms {int((ms > 5).sum())}')
