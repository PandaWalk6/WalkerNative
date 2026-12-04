"""(Engineer M1) runcpu.py <bench-label> [--hz 25] [--max-s 720] [--cpu-every 5]: Q1's runstate.py (the game's
threads' scheduler state at 25 Hz, priority 15, raw QPC) plus, for the machine-saturation census:
  - every --cpu-every samples: each thread's kernel and user time and context switches (SystemProcessInformation),
    so processor-ms and switches can be cut to any window (the warm part, A/B phases) and divided by frames;
  - once per thread: its Win32 start address (NtQueryInformationThread class 9), to tell the driver's, the system
    pool's and the title's unnamed threads apart; every 10 s: its affinity mask (class 0), to find the title's pools;
  - every 10 s: the game's modules (name, base, size), to name the start addresses.
Reads only; changes nothing in the game. Output: tools\\m1\\runcpu-<label>.npz (runstate's keys + kt, ut, cs, cpu_at,
start, aff, aff_at, mods).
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
ps = ctypes.WinDLL('psapi')
nt.NtQuerySystemInformation.argtypes = [ctypes.c_ulong, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)]
nt.NtQuerySystemInformation.restype = ctypes.c_long
nt.NtQueryInformationThread.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)]
nt.NtQueryInformationThread.restype = ctypes.c_long
k.OpenProcess.restype = ctypes.c_void_p
k.OpenThread.restype = ctypes.c_void_p
k.GetCurrentProcess.restype = ctypes.c_void_p
k.GetCurrentThread.restype = ctypes.c_void_p
kb.GetThreadDescription.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
kb.GetThreadDescription.restype = ctypes.c_long
ps.EnumProcessModulesEx.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong), ctypes.c_ulong]
ps.GetModuleBaseNameW.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_wchar_p, ctypes.c_ulong]
ps.GetModuleInformation.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]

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


def thread_name(h):
    p = ctypes.c_void_p()
    name = ''
    if kb.GetThreadDescription(ctypes.c_void_p(h), ctypes.byref(p)) >= 0 and p.value:
        name = ctypes.wstring_at(p.value)
        k.LocalFree(p)
    return name


def win32_start(h):
    v = ctypes.c_uint64()
    r = nt.NtQueryInformationThread(ctypes.c_void_p(h), 9, ctypes.byref(v), 8, None)
    return v.value if r == 0 else 0


TBI = ctypes.create_string_buffer(48)


def affinity(h):
    r = nt.NtQueryInformationThread(ctypes.c_void_p(h), 0, TBI, 48, None)
    return struct.unpack_from('<Q', TBI, 32)[0] if r == 0 else 0


def modules(hp):
    arr = (ctypes.c_void_p * 1024)()
    need = ctypes.c_ulong()
    if not ps.EnumProcessModulesEx(ctypes.c_void_p(hp), arr, ctypes.sizeof(arr), ctypes.byref(need), 3):
        return []
    out = []
    name = ctypes.create_unicode_buffer(260)
    mi = (ctypes.c_uint64 * 3)()
    for m in arr[: min(1024, need.value // 8)]:
        if not m:
            continue
        ps.GetModuleBaseNameW(ctypes.c_void_p(hp), ctypes.c_void_p(m), name, 260)
        ps.GetModuleInformation(ctypes.c_void_p(hp), ctypes.c_void_p(m), mi, ctypes.sizeof(mi))
        out.append((name.value, int(mi[0]), int(mi[1]) & 0xFFFFFFFF))
    return out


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


def arg(name, default):
    return float(sys.argv[sys.argv.index(name) + 1]) if name in sys.argv else default


def main():
    label = sys.argv[1]
    hz, max_s, every = arg('--hz', 25.0), arg('--max-s', 720.0), int(arg('--cpu-every', 5))
    if '--test-pid' in sys.argv:  # a self-test against another process, at normal priority
        pid = int(sys.argv[sys.argv.index('--test-pid') + 1])
    else:
        pidf = os.path.join(RUNS, 'bench-' + label, 'game.pid')
        while not os.path.exists(pidf):
            time.sleep(2)
        time.sleep(1)
        pid = int(open(pidf, encoding='utf-8-sig').read().strip())
        k.SetPriorityClass(ctypes.c_void_p(k.GetCurrentProcess()), 0x80)   # HIGH class + TIME_CRITICAL: 15
        k.SetThreadPriority(ctypes.c_void_p(k.GetCurrentThread()), 15)
    hp = k.OpenProcess(0x0410, False, pid)
    size = 8 << 20
    buf = ctypes.create_string_buffer(size)
    need = ctypes.c_ulong()
    cap = int(hz * max_s) + 1000
    ccap = cap // every + 10
    width = 384
    Q = np.zeros(cap, np.int64)
    IDLE = np.zeros(cap, np.int64)
    ST = np.full((cap, width), 0xFFFF, np.uint16)
    PR = np.zeros((cap, width), np.uint8)
    KT = np.zeros((ccap, width), np.int64)
    UT = np.zeros((ccap, width), np.int64)
    CS = np.zeros((ccap, width), np.int64)
    CAT = np.zeros(ccap, np.int64)
    acap = int(max_s / 10) + 10
    AFF = np.zeros((acap, width), np.uint64)
    AAT = np.zeros(acap, np.int64)
    col, tids, names, starts, handles = {}, [], [], [], []
    mods = []
    n_s = n_c = n_a = 0
    period = 1.0 / hz
    cpu0, t0 = own_cpu(), time.perf_counter()
    nxt = t0
    print(f'runcpu: sampling game {pid} at {hz:.0f} Hz (priority 15), times every {every} samples', flush=True)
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
                h = k.OpenThread(0x0040 | 0x0800, False, t) or 0
                handles.append(h)
                names.append(thread_name(h) if h else '')
                starts.append(win32_start(h) if h else 0)
        idx = np.array([col.get(t, -1) for t in th['tid'].tolist()])
        ok = idx >= 0
        ST[n_s, idx[ok]] = (th['state'][ok].astype(np.uint16) * 64 + np.minimum(th['reason'][ok], 63).astype(np.uint16))
        PR[n_s, idx[ok]] = np.clip(th['prio'][ok], 0, 255).astype(np.uint8)
        if n_s % every == 0 and n_c < ccap:
            KT[n_c, idx[ok]] = th['kt'][ok]
            UT[n_c, idx[ok]] = th['ut'][ok]
            CS[n_c, idx[ok]] = th['cs'][ok]
            CAT[n_c] = n_s
            n_c += 1
        if n_s % int(hz * 10) == 0 and n_a < acap:
            for i, h in enumerate(handles):
                if h:
                    AFF[n_a, i] = affinity(h)
                    if not names[i]:
                        names[i] = thread_name(h)
            AAT[n_a] = n_s
            n_a += 1
            if hp:
                m = modules(hp)
                if len(m) >= len(mods):
                    mods = m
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
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), f'runcpu-{label}.npz')
    w = len(tids)
    np.savez_compressed(out, qpc=Q[:n_s], idle=IDLE[:n_s], states=ST[:n_s, :w], prio=PR[:n_s, :w],
                        tids=np.array(tids, np.int64), names=np.array(names), start=np.array(starts, np.uint64),
                        kt=KT[:n_c, :w], ut=UT[:n_c, :w], cs=CS[:n_c, :w], cpu_at=CAT[:n_c],
                        aff=AFF[:n_a, :w], aff_at=AAT[:n_a],
                        mods=np.array([f'{a}|{b_}|{c}' for a, b_, c in mods]),
                        freq=qpf(), ncpu=os.cpu_count(), own_cpu_s=cpu, wall_s=wall, pid=pid)
    for h in handles:
        if h:
            k.CloseHandle(ctypes.c_void_p(h))
    print(f'runcpu: {n_s} samples in {wall:.1f} s ({n_s / max(wall, 1e-9):.0f} Hz), {w} threads, {len(mods)} modules; own '
          f'processor time {cpu:.1f} s ({cpu / max(wall, 1e-9):.3f} processors) -> {out}', flush=True)


if __name__ == '__main__':
    main()
