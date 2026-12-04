"""abmeters.py <label> [--skip-s S]: engineer CC's meters of a same-run A/B (bit 0 off, bit 1 on), per arm, side by side,
for the lines that say what the switch changed (the send list's steps, joins, preludes, sending, the card stage)."""
import argparse
import subprocess
import sys
import os

ap = argparse.ArgumentParser()
ap.add_argument('label')
ap.add_argument('--skip-s', type=float, default=120)
ap.add_argument('--from-epoch', type=float, default=0)
a = ap.parse_args()
here = os.path.dirname(os.path.abspath(__file__))


def run(bits):
    out = subprocess.run([sys.executable, os.path.join(here, 'cclines.py'), a.label, '--skip-s', str(a.skip_s), '--bits', str(bits), '--from-epoch', str(a.from_epoch)],
                         capture_output=True, text=True).stdout
    d = {}
    for line in out.splitlines():
        parts = line.rsplit(None, 3)
        if len(parts) < 4:
            continue
        try:
            d[parts[0].strip()] = float(parts[1])
        except ValueError:
            pass
    return d


off, on = run(0), run(1)
keys = [k for k in sorted(set(off) | set(on)) if k.startswith(('cc list', 'cc send', 'cc first', 'cc preludes', 'cc submissions',
                                                             'prep ', 'split ', 'step prelude', 'step preludes', 'step run_deferred',
                                                             'front ', 'own ', 'pull ', 'spans ', 'gpu ', 'queue clock', 'bar ', 'census ', 'cpu '))]
print(f'{a.label}: windows after {a.skip_s:.0f} s; bit 0 (off) | bit 1 (on) | on - off')
for k in keys:
    x, y = off.get(k, float('nan')), on.get(k, float('nan'))
    print(f'{k:70s} {x:10.3f} {y:10.3f} {y - x:+10.3f}')
