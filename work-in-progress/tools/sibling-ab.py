"""python sibling-ab.py <pid> <phase-seconds> <phases> <log.txt>
Live A/B of the submitting thread's core sibling (no code change, thread affinities only):
  phase A: victory-submit pinned to logical CPU 14; every other thread of the process may run anywhere but 14
           (so the core's other half, CPU 15, is shared as usual);
  phase B: victory-submit pinned to 14; every other thread kept off 14 and 15 (the core is the thread's own).
Others lose one logical CPU in B against A (15 of 16 -> 14 of 16). Threads made later are caught each second.
Writes each phase's start time (UTC, ISO) to the log; at the end every thread goes back to all CPUs."""
import ctypes, ctypes.wintypes as w, sys, time, datetime

k = ctypes.WinDLL("kernel32", use_last_error=True)
k.OpenThread.restype = w.HANDLE
k.CreateToolhelp32Snapshot.restype = w.HANDLE
k.SetThreadAffinityMask.restype = ctypes.c_size_t
k.SetThreadAffinityMask.argtypes = [w.HANDLE, ctypes.c_size_t]
k.GetThreadDescription.argtypes = [w.HANDLE, ctypes.POINTER(ctypes.c_wchar_p)]


class TE(ctypes.Structure):
    _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("tid", w.DWORD), ("pid", w.DWORD),
                ("base", ctypes.c_long), ("delta", ctypes.c_long), ("flags", w.DWORD)]


pid, secs, phases, logp = int(sys.argv[1]), float(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
ALL = (1 << 16) - 1
handles, names = {}, {}


def scan():
    snap = k.CreateToolhelp32Snapshot(4, 0)
    te = TE(); te.dwSize = ctypes.sizeof(te)
    ok = k.Thread32First(w.HANDLE(snap), ctypes.byref(te))
    while ok:
        if te.pid == pid and te.tid not in handles:
            h = k.OpenThread(0x0060 | 0x0200 | 0x1000, False, te.tid)  # SET/QUERY_INFORMATION (+limited)
            if h:
                handles[te.tid] = h
                p = ctypes.c_wchar_p()
                names[te.tid] = p.value if k.GetThreadDescription(h, ctypes.byref(p)) >= 0 and p.value else ""
        ok = k.Thread32Next(w.HANDLE(snap), ctypes.byref(te))
    k.CloseHandle(w.HANDLE(snap))


def apply(phase):
    bad = 0
    for t, h in handles.items():
        if names[t] == "victory-submit":
            mask = 1 << 14
        else:
            mask = ALL & ~(1 << 14) if phase == "A" else ALL & ~(3 << 14)
        bad += k.SetThreadAffinityMask(h, mask) == 0
    return bad


log = open(logp, "a")
scan()
assert any(n == "victory-submit" for n in names.values()), "no victory-submit thread"
try:
    for i in range(phases):
        phase = "AB"[i % 2]
        bad = apply(phase)
        log.write(f"{datetime.datetime.now(datetime.timezone.utc).isoformat()} phase {i} {phase} ({len(handles)} threads, {bad} refused)\n"); log.flush()
        end = time.time() + secs
        while time.time() < end:
            time.sleep(1)
            n = len(handles); scan()
            if len(handles) != n:
                apply(phase)
finally:
    for h in handles.values():
        k.SetThreadAffinityMask(h, ALL)
    log.write(f"{datetime.datetime.now(datetime.timezone.utc).isoformat()} end (all threads back to all CPUs)\n"); log.close()
