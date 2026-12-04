"""cpusample.py <bench-label> [--hz 1] (engineer R3): processor use of a run, from outside, cheaply.

Waits for bench-<label>\\game.pid, then once a second (default) reads the game's processor time (GetProcessTimes) and
the machine's idle time (GetSystemTimes), until the process ends. Writes bench-<label>\\cpu-samples.csv:
unix time, the game's processor seconds (kernel + user), the machine's idle seconds summed over its logical processors.
From two rows: the game's processors busy = d(game) / dt, the machine's = processors - d(idle) / dt.
One call pair a second: nothing that could change the run's frame times. Reads only.

python cpusample.py report <bench-label> [--from-s N] [--to-s N]: the averages over the run (or a window of it,
seconds after the first sample), with the run's frame lines' per-frame figures for the translation threads (THIN) and
the submitting thread beside them.
"""
import ctypes
import ctypes.wintypes as W
import os
import re
import statistics as st
import sys
import time

RUNS = r'E:\crash\victory-scarlett-5080-runs'
k = ctypes.WinDLL('kernel32', use_last_error=True)
k.OpenProcess.restype = ctypes.c_void_p
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


def ft(f):
    return (f.dwHighDateTime << 32 | f.dwLowDateTime) / 1e7


def run(label, hz):
    bench = os.path.join(RUNS, 'bench-' + label)
    pidf = os.path.join(bench, 'game.pid')
    while not os.path.exists(pidf):
        time.sleep(5)
    time.sleep(2)
    pid = int(open(pidf, encoding='utf-8-sig').read().strip())
    h = k.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not h:
        sys.exit(f'cannot open process {pid}')
    out = open(os.path.join(bench, 'cpu-samples.csv'), 'w')
    out.write('t,game_s,idle_s,processors\n')
    n = os.cpu_count()
    while True:
        c, e, kt, ut = W.FILETIME(), W.FILETIME(), W.FILETIME(), W.FILETIME()
        if not k.GetProcessTimes(ctypes.c_void_p(h), ctypes.byref(c), ctypes.byref(e), ctypes.byref(kt), ctypes.byref(ut)):
            break
        idle, kern, user = W.FILETIME(), W.FILETIME(), W.FILETIME()
        k.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kern), ctypes.byref(user))
        out.write(f'{time.time():.3f},{ft(kt) + ft(ut):.4f},{ft(idle):.4f},{n}\n')
        out.flush()
        code = W.DWORD()
        k.GetExitCodeProcess(ctypes.c_void_p(h), ctypes.byref(code))
        if code.value != 259:  # STILL_ACTIVE
            break
        time.sleep(1.0 / hz)
    out.close()


def report(label, a, b):
    bench = os.path.join(RUNS, 'bench-' + label)
    rows = [l.strip().split(',') for l in open(os.path.join(bench, 'cpu-samples.csv'))][1:]
    rows = [(float(t), float(g), float(i), int(p)) for t, g, i, p in rows]
    t0 = rows[0][0]
    w = [r for r in rows if a <= r[0] - t0 <= b]
    game = (w[-1][1] - w[0][1]) / (w[-1][0] - w[0][0])
    machine = w[0][3] - (w[-1][2] - w[0][2]) / (w[-1][0] - w[0][0])
    # The frame lines over the same window (wall-clock in the log is UTC).
    thin, submit, ms = [], [], []
    for ln in open(os.path.join(bench, 'stderr.log'), encoding='utf-8', errors='replace'):
        m = re.match(r'(\d+)-(\d+)-(\d+)T(\d+):(\d+):([\d.]+)Z', ln)
        if not m:
            continue
        tt = time.mktime((int(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4)), int(m.group(5)), 0, 0, 0, 0)) - time.timezone + float(m.group(6))
        if not (w[0][0] <= tt <= w[-1][0]):
            continue
        x = re.search(r'list calls translated by threads of ours per frame \(VICTORY_THIN\): \d+ in ([\d.]+) ms', ln)
        if x:
            thin.append(float(x.group(1)))
        x = re.search(r'submissions prepared by a thread of ours, per frame .*? that thread worked ([\d.]+) ms', ln)
        if x:
            submit.append(float(x.group(1)))
        x = re.search(r'victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame', ln)
        if x:
            ms.append(float(x.group(2)))
    med = lambda v: st.median(v) if v else float('nan')
    fms = med(ms)
    print(f'{label}: {w[-1][0] - w[0][0]:.0f} s sampled; the game {game:.2f} processors busy '
          f'({game * fms:.1f} processor-ms a frame at the median {fms:.1f} ms a frame); the machine {machine:.2f} of {w[0][3]} busy; '
          f'translation threads (THIN) {med(thin):.1f} ms a frame, the submit-preparing thread {med(submit):.1f} ms a frame (medians of the 5-s lines)')


if __name__ == '__main__':
    if sys.argv[1] == 'report':
        args = sys.argv[2:]
        a = float(args[args.index('--from-s') + 1]) if '--from-s' in args else 0
        b = float(args[args.index('--to-s') + 1]) if '--to-s' in args else 1e9
        report(args[0], a, b)
    else:
        hz = float(sys.argv[sys.argv.index('--hz') + 1]) if '--hz' in sys.argv else 1
        run(sys.argv[1], hz)
