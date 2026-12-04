"""guestframes.py <label> <from_s> <to_s>   (ST1; reads only) The present trace's rows in a stretch: seconds after the
first present, the frame time, and the title's frame number (GuestFrame), to match log lines that name a frame."""
import csv
import sys

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

label, a, b = sys.argv[1], float(sys.argv[2]), float(sys.argv[3])
start, times, path = su.presents(label)
rows = list(csv.reader(open(path, newline='')))[1:]
q0 = int(rows[0][4])
prev = None
for r in rows:
    if len(r) < 6:
        continue
    s = (int(r[4]) - q0) / float(r[5])
    if a <= s <= b and prev is not None:
        print(f'{s:9.3f}  {1000 * (s - prev):6.1f} ms  guest frame {r[3]}  sequence {r[2]}')
    prev = s
