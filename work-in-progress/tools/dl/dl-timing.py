"""dl-timing.py (engineer DL1): for timing runs, the card's busy share and its memory against the budget over the
scored part (result.json's scene_at + 60 s to the end), from lines every run already logs. Reads only.

    python -I dl-timing.py <label> [<label> ...]

- busy: "the card's clock per frame: nothing of ours queued X ms (the card about N% busy by this count)" (host.rs).
- memory: "video memory as the system counts it, with the memory line: the card's own: budget B MB, in use U MB".
Frame times: use stability.py <label> --from-anchor beside this.
"""
import datetime as dt
import json
import os
import re
import statistics
import sys

RUNS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..'))
BUSY = re.compile(r"the card about (\d+)% busy by this count")
MEM = re.compile(r"with the memory line: the card's own: budget (\d+) MB, in use (\d+) MB")


def anchor(label):
    res = json.load(open(os.path.join(RUNS, f'bench-{label}', 'result.json'), encoding='utf-8-sig'))
    scene = dt.datetime.strptime(res['scene_at'][:19], '%m/%d/%Y %H:%M:%S')
    return scene + dt.timedelta(seconds=60)


def main():
    for label in sys.argv[1:]:
        start = anchor(label)
        busy, mem = [], []
        with open(os.path.join(RUNS, f'bench-{label}', 'stderr.log'), encoding='utf-8', errors='replace') as f:
            for line in f:
                if 'the card about' not in line and 'with the memory line' not in line:
                    continue
                t = dt.datetime.strptime(line[:19], '%Y-%m-%dT%H:%M:%S')
                if t < start:
                    continue
                m = BUSY.search(line)
                if m:
                    busy.append(int(m.group(1)))
                m = MEM.search(line)
                if m:
                    mem.append((int(m.group(1)), int(m.group(2))))
        b = f"busy median {statistics.median(busy)}% (min {min(busy)}, max {max(busy)}, {len(busy)} lines)" if busy else 'busy: no lines'
        if mem:
            used = [u for _, u in mem]
            m = f"card memory in use median {statistics.median(used):.0f} MB, max {max(used)} MB, of budget {mem[-1][0]} MB"
        else:
            m = 'memory: no lines'
        print(f"{label}: {b}; {m}")


if __name__ == '__main__':
    main()
