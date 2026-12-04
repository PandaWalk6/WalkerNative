"""traceslice.py <trace.bin> <label> <from_s> <to_s> <out.bin> [--margin S]   (ST1, 2026-12-03)

Cuts a VICTORY_CRIT_TRACE file down to the events put between two times (seconds after the run's first present, as
stutters.py counts them; the trace's clock is the same QueryPerformanceCounter as the present trace's ReturnQPC), with
a margin before and after (default 3 s), into a small trace of the same format beside its names file, so that
crittrace.py and st\\frameview.py can read it without loading gigabytes. Reads the big file through a memory map.
"""
import os
import shutil
import sys

import numpy as np

sys.path.insert(0, 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/st')
import stutters as su  # noqa: E402

DT = np.dtype([('t0', '<u8'), ('t1', '<u8'), ('a', '<u8'), ('b', '<u8'), ('c', '<u8'), ('tid', '<u4'), ('kind', '<u2'), ('pad', '<u2')])


def first_qpc(label):
    """The first present's ReturnQPC and the frequency (the present trace of the run)."""
    _, _, path = su.presents(label)
    with open(path) as fh:
        fh.readline()
        row = fh.readline().split(',')
    return int(row[4]), float(row[5])


def main(argv):
    src, label, a, b, out = argv[0], argv[1], float(argv[2]), float(argv[3]), argv[4]
    margin = float(argv[argv.index('--margin') + 1]) if '--margin' in argv else 3.0
    q0, freq = first_qpc(label)
    lo = q0 + int((a - margin) * freq)
    hi = q0 + int((b + margin) * freq)
    n = (os.path.getsize(src) - 8) // DT.itemsize
    ev = np.memmap(src, dtype=DT, mode='r', offset=8, shape=(n,))
    # put time: the end of a stretch, else its time; the file is in put order (nearly time order)
    step = 4096
    idx = np.arange(0, n, step)
    t0 = ev['t0'][idx].astype(np.int64)
    t1 = ev['t1'][idx].astype(np.int64)
    put = np.where(t1 > 0, t1, t0)
    put = np.maximum.accumulate(put)
    i_lo = max(0, int(np.searchsorted(put, lo, side='left')) - 2) * step
    i_hi = min(n, (int(np.searchsorted(put, hi, side='right')) + 2) * step)
    part = np.array(ev[i_lo:i_hi])
    with open(out, 'wb') as fh:
        fh.write(b'CRTRACE1')
        part.tofile(fh)
    shutil.copyfile(src + '.names.txt', out + '.names.txt')
    tt = part['t0'].astype(np.int64)
    print(f'{src}: {n} events; kept {len(part)} (index {i_lo}..{i_hi}), times {(tt.min() - q0) / freq:.2f}..{(tt.max() - q0) / freq:.2f} s '
          f'after the first present -> {out}')


if __name__ == '__main__':
    main(sys.argv[1:])
