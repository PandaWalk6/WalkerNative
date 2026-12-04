"""(Engineer Q1) runstate.py <bench-label> [--hz 25] [--max-s 620]: the game's threads' scheduler state, sampled.

Waits for bench-<label>\\game.pid, then until the game exits samples NtQuerySystemInformation(SystemProcessInformation)
about --hz times a second and keeps, for every thread of the game: its state (Running / Ready / Waiting ...) with the
wait reason (for a Ready thread: why it left the processor) and its current priority; plus, per sample, the raw
performance counter (the crit trace's clock, so samples line up with its events exactly) and the machine's idle time
summed over its logical processors (busy processors between two samples).

Unlike tools\\schedstate.py it does not spin and it runs at HIGH class + TIME_CRITICAL (priority 15, the rank of our
TIME_CRITICAL threads), so a saturated machine does not starve the sampler exactly when the title's threads are ready
and not run. Its own processor time is written beside the data. Reads only; changes nothing in the game.
Output: tools\\q1\\runstate-<label>.npz
"""
import ctypes
import ctypes.wintypes as W
import os
import struct
import sys
import time

import numpy as np

RUNS = r'E:\crash\victory-scarlett-5080-runs'
nt = ctypes.WinDLL('ntdll')
k = ctypes.WinDLL('kernel32', use_last_error=True)
kb = ctypes.WinDLL('kernelbase')
nt.NtQuerySystemInformation.argtypes = [ctypes.c_ulong, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)]
nt.NtQuerySystemInformation.restype = ctypes.c_long
k.OpenProcess.restype = ctypes.c_void_p
k.OpenThread.restype = ctypes.c_void_p
k.GetCurrentProcess.restype = ctypes.c_void_p
k.GetCurrentThread.restype = ctypes.c_void_p
kb.GetThreadDescription.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
kb.GetThreadDescription.restype = ctypes.c_long

THR = np.dtype([('kt', '<i8'), ('ut', '<i8'), ('ct', '<i8'), ('wt', '<u4'), ('p0', '<u4'), ('start', '<u8'),
                ('pid', '<u8'), ('tid', '<u8'), ('prio', '<i4'), ('bprio', '<i4'), ('cs', '<u4'), ('state', '<u4'),
                ('reason', '<u4'), ('p1', '<u4')])
assert THR.itemsize == 0x50


def qpc():
    v = ctypes.c_int64()
    k.QueryPerformanceCounter(ctypes.byref(v))
    return v.value


def qpf():
    v = ctypes.c_int64()
    k.QueryPerformanceFrequency(ctypes.byref(v))
    return v.value


PPI = ctypes.create_string_buffer(48 * 128)


def idle_sum():
    need = ctypes.c_ulong()
    nt.NtQuerySystemInformation(8, PPI, len(PPI), ctypes.byref(need))
    n = need.value // 48
    return int(np.frombuffer(PPI, dtype='<i8', count=n * 6).reshape(n, 6)[:, 0].sum())


def thread_name(tid):
    h = k.OpenThread(0x0800, False, tid)
    if not h:
        return ''
    p = ctypes.c_void_p()
    name = ''
    if kb.GetThreadDescription(ctypes.c_void_p(h), ctypes.byref(p)) >= 0 and p.value:
        name = ctypes.wstring_at(p.value)
        k.LocalFree(p)
    k.CloseHandle(ctypes.c_void_p(h))
    return name


def alive(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return False
    code = ctypes.c_ulong()
    k.GetExitCodeProcess(ctypes.c_void_p(h), ctypes.byref(code))
    k.CloseHandle(ctypes.c_void_p(h))
    return code.value == 259


def own_cpu():
    c, e, kt, ut = W.FILETIME(), W.FILETIME(), W.FILETIME(), W.FILETIME()
    k.GetProcessTimes(ctypes.c_void_p(k.GetCurrentProcess()), ctypes.byref(c), ctypes.byref(e), ctypes.byref(kt), ctypes.byref(ut))
    f = lambda x: (x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7
    return f(kt) + f(ut)


def main():
    label = sys.argv[1]
    hz = float(sys.argv[sys.argv.index('--hz') + 1]) if '--hz' in sys.argv else 25.0
    max_s = float(sys.argv[sys.argv.index('--max-s') + 1]) if '--max-s' in sys.argv else 620.0
    if '--test-pid' in sys.argv:  # a self-test against another process, at normal priority
        pid = int(sys.argv[sys.argv.index('--test-pid') + 1])
    else:
        bench = os.path.join(RUNS, 'bench-' + label)
        pidf = os.path.join(bench, 'game.pid')
        while not os.path.exists(pidf):
            time.sleep(2)
        time.sleep(1)
        pid = int(open(pidf, encoding='utf-8-sig').read().strip())
        # HIGH class + TIME_CRITICAL: priority 15.
        k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)
        k.SetThreadPriority(ctypes.c_void_p(k.GetCurrentThread()), 15)
    me = os.getpid()
    size = 8 << 20
    buf = ctypes.create_string_buffer(size)
    need = ctypes.c_ulong()
    cap = int(hz * max_s) + 1000
    width = 384
    Q = np.zeros(cap, np.int64)
    IDLE = np.zeros(cap, np.int64)
    ST = np.full((cap, width), 0xFFFF, np.uint16)
    PR = np.zeros((cap, width), np.uint8)
    col = {}
    tids, names = [], []
    th_first = th_last = None
    q_first = q_last = 0
    n_s = 0
    period = 1.0 / hz
    cpu0, t0 = own_cpu(), time.perf_counter()
    nxt = t0
    print(f'runstate: sampling game {pid} at {hz:.0f} Hz (priority 15)', flush=True)
    while n_s < cap and time.perf_counter() - t0 < max_s:
        st = nt.NtQuerySystemInformation(5, buf, size, ctypes.byref(need))
        if st & 0xFFFFFFFF == 0xC0000004:
            size = max(size * 2, need.value + (1 << 20))
            buf = ctypes.create_string_buffer(size)
            continue
        q = qpc()
        idl = idle_sum()
        b = memoryview(buf)[: need.value]
        off, th = 0, None
        while True:
            nx, n = struct.unpack_from('<II', b, off)
            p, = struct.unpack_from('<Q', b, off + 80)
            if p == pid:
                th = np.frombuffer(b, dtype=THR, count=n, offset=off + 256).copy()
                break
            if nx == 0:
                break
            off += nx
        if th is None:
            break
        for t in th['tid'].tolist():
            if t not in col and len(tids) < width:
                col[t] = len(tids)
                tids.append(t)
                names.append(thread_name(t))
        idx = np.array([col.get(t, -1) for t in th['tid'].tolist()])
        ok = idx >= 0
        ST[n_s, idx[ok]] = (th['state'][ok].astype(np.uint16) * 64 + np.minimum(th['reason'][ok], 63).astype(np.uint16))
        PR[n_s, idx[ok]] = np.clip(th['prio'][ok], 0, 255).astype(np.uint8)
        if th_first is None:
            th_first, q_first = th, q
        th_last, q_last = th, q
        Q[n_s], IDLE[n_s] = q, idl
        n_s += 1
        if n_s % 2000 == 0 and not alive(pid):
            break
        nxt += period
        d = nxt - time.perf_counter()
        if d > 0:
            time.sleep(d)
        else:
            nxt = time.perf_counter()
    cpu = own_cpu() - cpu0
    wall = time.perf_counter() - t0
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), f'runstate-{label}.npz')
    w = len(tids)
    def pt(th_, q_):
        d = {int(r['tid']): (int(r['kt']), int(r['ut']), int(r['cs']), q_) for r in th_} if th_ is not None else {}
        return [d.get(t, (0, 0, 0, 0)) for t in tids]
    per = np.array([[t, *a, *b] for t, a, b in zip(tids, pt(th_first, q_first), pt(th_last, q_last))], np.int64)
    np.savez_compressed(out, qpc=Q[:n_s], idle=IDLE[:n_s], states=ST[:n_s, :w], prio=PR[:n_s, :w], tids=np.array(tids, np.int64),
                        names=np.array(names), per=per, freq=qpf(), ncpu=os.cpu_count(), own_cpu_s=cpu, wall_s=wall, pid=pid)
    print(f'runstate: {n_s} samples in {wall:.1f} s ({n_s / max(wall, 1e-9):.0f} Hz), {w} threads; own processor time '
          f'{cpu:.1f} s ({cpu / max(wall, 1e-9):.3f} processors) -> {out}', flush=True)


if __name__ == '__main__':
    main()
