"""THIN-only sampling profiler with lock-holder probes (a focused copy of prof.py).

python thinprof.py <pid> <seconds> <out.json> [--focus victory-list-] [--probe-every 0.25] [--depth 96] [--stack-kb 64]

- Samples only the threads whose name starts with --focus (the four translation threads), round robin, as fast
  as the stack walk allows (no pre-pass: every focus thread is sampled at every round).
- A sample: suspend, GetThreadContext, copy the used stack (<= --stack-kb from RSP), resume; the walk
  (StackWalk64 over .pdata) runs after the resume on the copy, so the thread is stopped ~0.05-0.15 ms.
- CPU: GetThreadTimes and QueryThreadCycleTime of every thread at the start and end of the window (exact).
- Lock-holder probe: when a focus sample is a wait (leaf in a wait system-call stub) that is not the idle wait
  for work and not a plain condition-variable wait, and the last probe is older than --probe-every s, every
  other thread of the process that used CPU is suspended at once, its context and stack copied, all are
  resumed, and their stacks walked: a near-simultaneous picture of who is where while THIN waits (who holds
  the process-heap lock, a Rust mutex, ...). Stored raw; thinan.py names them.
No symbols are resolved into the output (analysis is offline), except victory.exe's to tell the idle wait.
"""
import ctypes, ctypes.wintypes as w, sys, time, json, collections, argparse, os, bisect, struct
# (Engineer TP1, 2026-12-03: a copy of tools\thinprof.py with the process's page faults and every thread's context
# switches read at the window's start and end; unwind.py is in the folder above.)
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import unwind

ap = argparse.ArgumentParser()
ap.add_argument("pid", type=int); ap.add_argument("seconds", type=float); ap.add_argument("out")
ap.add_argument("--depth", type=int, default=96); ap.add_argument("--stack-kb", type=int, default=64)
ap.add_argument("--focus", default="victory-list-")
ap.add_argument("--probe-every", type=float, default=0.0, help="mass probes (all busy threads suspended at once) at most this often; 0: none (they can hold every thread for tens of ms)")
ap.add_argument("--no-heap-owner", action="store_true", help="do not read the process heap lock's owner at THIN lock waits")
ap.add_argument("--priority", type=lambda x: int(x, 0), default=0x8000, help="sampler priority class (0x8000 above normal)")
ap.add_argument("--probe-depth", type=int, default=40)
ap.add_argument("--gap-ms", type=float, default=0.0)
ap.add_argument("--hz", type=float, default=125.0, help="target samples a second per focus thread (0: as fast as possible)")
ap.add_argument("--bin-s", type=float, default=10.0, help="stacks are counted per time bin of this many seconds")
ap.add_argument("--pdb-dir", default=None, help="directory of victory.pdb (default: beside the exe found in the process)")
ap.add_argument("--walker", default="fast", choices=["fast", "dbghelp"], help="fast: unwind.py over .pdata; dbghelp: StackWalk64")
ap.add_argument("--check", type=int, default=200, help="walk the first N focus samples both ways and report how often they agree")
args = ap.parse_args()

k = ctypes.WinDLL("kernel32", use_last_error=True)
d = ctypes.WinDLL("dbghelp", use_last_error=True)


class M128(ctypes.Structure):
    _fields_ = [("lo", ctypes.c_ulonglong), ("hi", ctypes.c_longlong)]


class CONTEXT(ctypes.Structure):
    _pack_ = 16
    _fields_ = [("P1Home", ctypes.c_ulonglong * 6), ("ContextFlags", w.DWORD), ("MxCsr", w.DWORD),
                ("Seg", w.WORD * 6), ("EFlags", w.DWORD), ("Dr", ctypes.c_ulonglong * 6),
                ("Rax", ctypes.c_ulonglong), ("Rcx", ctypes.c_ulonglong), ("Rdx", ctypes.c_ulonglong),
                ("Rbx", ctypes.c_ulonglong), ("Rsp", ctypes.c_ulonglong), ("Rbp", ctypes.c_ulonglong),
                ("Rsi", ctypes.c_ulonglong), ("Rdi", ctypes.c_ulonglong), ("R", ctypes.c_ulonglong * 8),
                ("Rip", ctypes.c_ulonglong), ("Flt", ctypes.c_byte * 512), ("Vec", M128 * 26),
                ("VecCtl", ctypes.c_ulonglong), ("Dbg", ctypes.c_ulonglong * 5)]


class ADDRESS64(ctypes.Structure):
    _fields_ = [("Offset", ctypes.c_ulonglong), ("Segment", w.WORD), ("Mode", ctypes.c_int)]


class STACKFRAME64(ctypes.Structure):
    _fields_ = [("AddrPC", ADDRESS64), ("AddrReturn", ADDRESS64), ("AddrFrame", ADDRESS64), ("AddrStack", ADDRESS64),
                ("AddrBStore", ADDRESS64), ("FuncTableEntry", ctypes.c_void_p), ("Params", ctypes.c_ulonglong * 4),
                ("Far", w.BOOL), ("Virtual", w.BOOL), ("Reserved", ctypes.c_ulonglong * 3), ("KdHelp", ctypes.c_byte * 256)]


class THREADENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("th32ThreadID", w.DWORD), ("th32OwnerProcessID", w.DWORD),
                ("tpBasePri", ctypes.c_long), ("tpDeltaPri", ctypes.c_long), ("dwFlags", w.DWORD)]


class MBI(ctypes.Structure):
    _fields_ = [("BaseAddress", ctypes.c_ulonglong), ("AllocationBase", ctypes.c_ulonglong), ("AllocationProtect", w.DWORD),
                ("PartitionId", w.WORD), ("RegionSize", ctypes.c_ulonglong), ("State", w.DWORD), ("Protect", w.DWORD), ("Type", w.DWORD)]


class MODINFO(ctypes.Structure):
    _fields_ = [("base", ctypes.c_void_p), ("size", w.DWORD), ("entry", ctypes.c_void_p)]


class SYMBOL_INFOW(ctypes.Structure):
    _fields_ = [("SizeOfStruct", w.ULONG), ("TypeIndex", w.ULONG), ("Reserved", ctypes.c_ulonglong * 2), ("Index", w.ULONG),
                ("Size", w.ULONG), ("ModBase", ctypes.c_ulonglong), ("Flags", w.ULONG), ("Value", ctypes.c_ulonglong),
                ("Address", ctypes.c_ulonglong), ("Register", w.ULONG), ("Scope", w.ULONG), ("Tag", w.ULONG),
                ("NameLen", w.ULONG), ("MaxNameLen", w.ULONG), ("Name", ctypes.c_wchar * 1024)]


k.OpenProcess.restype = w.HANDLE
k.OpenThread.restype = w.HANDLE
k.CreateToolhelp32Snapshot.restype = w.HANDLE
for f in (k.SuspendThread, k.ResumeThread, k.CloseHandle):
    f.argtypes = [w.HANDLE]
k.GetThreadContext.argtypes = [w.HANDLE, ctypes.c_void_p]
k.ReadProcessMemory.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
k.GetThreadTimes.argtypes = [w.HANDLE] + [ctypes.POINTER(ctypes.c_ulonglong)] * 4
k.GetThreadDescription.argtypes = [w.HANDLE, ctypes.POINTER(ctypes.c_wchar_p)]
k.LocalFree.argtypes = [ctypes.c_void_p]
k.VirtualQueryEx.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(MBI), ctypes.c_size_t]
k.VirtualQueryEx.restype = ctypes.c_size_t
k.K32GetMappedFileNameW.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.c_wchar_p, w.DWORD]
k.K32EnumProcessModulesEx.argtypes = [w.HANDLE, ctypes.POINTER(ctypes.c_void_p), w.DWORD, ctypes.POINTER(w.DWORD), w.DWORD]
k.K32GetModuleFileNameExW.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.c_wchar_p, w.DWORD]
k.K32GetModuleInformation.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.POINTER(MODINFO), w.DWORD]
k.QueryThreadCycleTime.argtypes = [w.HANDLE, ctypes.POINTER(ctypes.c_ulonglong)]
k.GetCurrentThread.restype = w.HANDLE
k.GetModuleHandleW.restype = ctypes.c_void_p
k.GetModuleHandleW.argtypes = [ctypes.c_wchar_p]
k.GetProcAddress.restype = ctypes.c_void_p
k.GetProcAddress.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
d.SymInitializeW.argtypes = [w.HANDLE, ctypes.c_wchar_p, w.BOOL]
d.SymSetOptions.argtypes = [w.DWORD]
d.SymFunctionTableAccess64.restype = ctypes.c_void_p
d.SymFunctionTableAccess64.argtypes = [w.HANDLE, ctypes.c_ulonglong]
d.SymGetModuleBase64.restype = ctypes.c_ulonglong
d.SymGetModuleBase64.argtypes = [w.HANDLE, ctypes.c_ulonglong]
d.SymLoadModuleExW.restype = ctypes.c_ulonglong
d.SymLoadModuleExW.argtypes = [w.HANDLE, w.HANDLE, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_ulonglong, w.DWORD, ctypes.c_void_p, w.DWORD]
d.SymFromAddrW.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(ctypes.c_ulonglong), ctypes.POINTER(SYMBOL_INFOW)]
READMEM = ctypes.WINFUNCTYPE(w.BOOL, w.HANDLE, ctypes.c_ulonglong, ctypes.c_void_p, w.DWORD, ctypes.POINTER(w.DWORD))
FTA = ctypes.WINFUNCTYPE(ctypes.c_void_p, w.HANDLE, ctypes.c_ulonglong)
GMB = ctypes.WINFUNCTYPE(ctypes.c_ulonglong, w.HANDLE, ctypes.c_ulonglong)
d.StackWalk64.argtypes = [w.DWORD, w.HANDLE, w.HANDLE, ctypes.POINTER(STACKFRAME64), ctypes.c_void_p, READMEM, FTA, GMB, ctypes.c_void_p]

pid = args.pid
hp = k.OpenProcess(0x1F0FFF, False, pid)
assert hp, ctypes.get_last_error()


def thread_ids():
    snap = k.CreateToolhelp32Snapshot(4, 0)
    te = THREADENTRY32(); te.dwSize = ctypes.sizeof(te)
    out = []
    ok = k.Thread32First(w.HANDLE(snap), ctypes.byref(te))
    while ok:
        if te.th32OwnerProcessID == pid:
            out.append(te.th32ThreadID)
        ok = k.Thread32Next(w.HANDLE(snap), ctypes.byref(te))
    k.CloseHandle(snap)
    return out


def tname(h):
    p = ctypes.c_wchar_p()
    if k.GetThreadDescription(h, ctypes.byref(p)) >= 0 and p.value is not None:
        s = p.value; k.LocalFree(p); return s
    return ""


def cpu(h):
    a, b, kt, ut = (ctypes.c_ulonglong() for _ in range(4))
    if not k.GetThreadTimes(h, ctypes.byref(a), ctypes.byref(b), ctypes.byref(kt), ctypes.byref(ut)):
        return None
    return kt.value / 1e7, ut.value / 1e7


def cycles(h):
    c = ctypes.c_ulonglong()
    return c.value if k.QueryThreadCycleTime(h, ctypes.byref(c)) else None


def tsc_rate():
    me = k.GetCurrentThread()
    c0, t0 = cycles(me), time.perf_counter()
    while time.perf_counter() - t0 < 0.3:
        pass
    return (cycles(me) - c0) / (time.perf_counter() - t0)


def images():
    out = {}
    arr = (ctypes.c_void_p * 4096)(); need = w.DWORD()
    if k.K32EnumProcessModulesEx(hp, arr, ctypes.sizeof(arr), ctypes.byref(need), 3):
        for i in range(need.value // 8):
            mi = MODINFO(); buf = ctypes.create_unicode_buffer(1024)
            k.K32GetModuleFileNameExW(hp, arr[i], buf, 1024)
            if k.K32GetModuleInformation(hp, arr[i], ctypes.byref(mi), ctypes.sizeof(mi)):
                out[mi.base] = [mi.base, mi.size, buf.value, "loader"]
    addr, mbi, groups = 0, MBI(), {}
    while addr < 0x7FFFFFFF0000 and k.VirtualQueryEx(hp, addr, ctypes.byref(mbi), ctypes.sizeof(mbi)):
        if mbi.Type == 0x1000000 and mbi.State == 0x1000:
            g = groups.setdefault(mbi.AllocationBase, [mbi.BaseAddress, mbi.BaseAddress + mbi.RegionSize])
            g[1] = max(g[1], mbi.BaseAddress + mbi.RegionSize)
        addr = mbi.BaseAddress + mbi.RegionSize
    for ab, (lo, hi) in groups.items():
        if ab in out:
            continue
        buf = ctypes.create_unicode_buffer(1024)
        k.K32GetMappedFileNameW(hp, ab, buf, 1024)
        out[ab] = [ab, hi - ab, buf.value, "image-mapping"]
    return sorted(out.values())


mods = images()
d.SymSetOptions(0x2 | 0x4 | 0x200 | 0x80000)  # UNDNAME | DEFERRED_LOADS | FAIL_CRITICAL_ERRORS | NO_PROMPTS
vic = [m for m in mods if os.path.basename(m[2]).lower() == "victory.exe"]
pdb_dir = args.pdb_dir or (os.path.dirname(vic[0][2]) if vic else os.path.dirname(os.path.abspath(args.out)))
assert d.SymInitializeW(hp, pdb_dir, True), ctypes.get_last_error()
for base, size, path, how in mods:
    if how != "loader":
        d.SymLoadModuleExW(hp, None, path if not path.startswith("\\Device") else None, None, base, size, None, 0)
vbase, vend = (vic[0][0], vic[0][0] + vic[0][1]) if vic else (0, 0)

# The process heap's lock (NT heap: _HEAP+0x160 points at its RTL_CRITICAL_SECTION, here at _HEAP+0x2c8): its
# OwningThread names the thread that holds it.
class PBI(ctypes.Structure):
    _fields_ = [("ExitStatus", ctypes.c_void_p), ("PebBaseAddress", ctypes.c_void_p), ("a", ctypes.c_void_p), ("b", ctypes.c_void_p),
                ("pid", ctypes.c_void_p), ("ppid", ctypes.c_void_p)]
ntq = ctypes.WinDLL("ntdll")
ntq.NtQueryInformationProcess.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p]
k.SetPriorityClass.argtypes = [w.HANDLE, w.DWORD]
k.GetCurrentProcess.restype = w.HANDLE
k.SetPriorityClass(k.GetCurrentProcess(), args.priority)
def rpm_q(a):
    b = ctypes.c_ulonglong(); g = ctypes.c_size_t()
    return b.value if k.ReadProcessMemory(hp, a, ctypes.byref(b), 8, ctypes.byref(g)) and g.value == 8 else None
heap_cs = None
if not args.no_heap_owner:
    pbi = PBI()
    if ntq.NtQueryInformationProcess(hp, 0, ctypes.byref(pbi), ctypes.sizeof(pbi), None) == 0:
        heap0 = rpm_q(pbi.PebBaseAddress + 0x30)
        csp = rpm_q(heap0 + 0x160) if heap0 else None
        if csp and heap0 <= csp < heap0 + 0x1000:
            spin = rpm_q(csp + 0x20)
            heap_cs = csp
            print(f"process heap {heap0:#x}, its lock at {csp:#x} (spin word {spin:#x})", flush=True)
    if heap_cs is None:
        print("process heap lock not found: no owner reads", flush=True)
cs_buf = ctypes.create_string_buffer(40)
def heap_lock_state():
    g = ctypes.c_size_t()
    if heap_cs and k.ReadProcessMemory(hp, heap_cs, cs_buf, 40, ctypes.byref(g)) and g.value == 40:
        dbg, lc, rc, own, sem, spin = struct.unpack("<QiiQQQ", cs_buf.raw)
        return lc, rc, own
    return None

# Wait system-call stubs: ntdll is at the same address in every process of this boot.
ntdll = k.GetModuleHandleW("ntdll.dll")
WAIT_STUBS = []
for nm in ("NtWaitForAlertByThreadId", "NtWaitForSingleObject", "NtWaitForMultipleObjects", "NtDelayExecution",
           "NtRemoveIoCompletion", "NtRemoveIoCompletionEx", "NtSignalAndWaitForSingleObject", "NtYieldExecution",
           "NtWaitForWorkViaWorkerFactory", "NtWaitForKeyedEvent", "NtReplyWaitReceivePort", "NtAlpcSendWaitReceivePort"):
    a = k.GetProcAddress(ntdll, nm.encode())
    if a:
        WAIT_STUBS.append(a)
for dll, nm in (("win32u.dll", "NtUserMsgWaitForMultipleObjectsEx"), ("win32u.dll", "NtGdiDdDDIWaitForSynchronizationObjectFromCpu")):
    hm = k.GetModuleHandleW(dll)
    if hm:
        a = k.GetProcAddress(hm, nm.encode())
        if a:
            WAIT_STUBS.append(a)
WAIT_STUBS.sort()


def is_wait_leaf(rip):
    i = bisect.bisect_right(WAIT_STUBS, rip) - 1
    return i >= 0 and rip - WAIT_STUBS[i] < 0x20


name_cache = {}
si = SYMBOL_INFOW()


def our_name(a):
    """victory.exe's function at a return address (the call's), cached; '' outside victory.exe."""
    if not (vbase <= a < vend):
        return ""
    n = name_cache.get(a)
    if n is None:
        si.SizeOfStruct = 88; si.MaxNameLen = 1023
        disp = ctypes.c_ulonglong()
        n = si.Name if d.SymFromAddrW(hp, a - 1, ctypes.byref(disp), ctypes.byref(si)) else "?"
        name_cache[a] = n
    return n


def wait_kind(frames):
    """'idle' (waiting for a recording), 'condvar' (another condition variable), or 'lock' (anything else)."""
    names = [our_name(a) for a in frames[1:]]
    if not any("thin::Recording::run" in n for n in names):
        return "idle"
    for n in names:
        if not n:
            continue
        if "condvar" in n.lower():
            return "condvar"
        if n.startswith(("std::", "core::", "alloc::")):
            continue
        return "lock"
    return "lock"


# ---- threads ----
handles, names = {}, {}
def refresh_threads():
    for t in thread_ids():
        if t not in handles:
            h = k.OpenThread(0x1FFFFF, False, t)
            if h:
                handles[t] = h; names[t] = tname(h)
refresh_threads()
focus = [t for t in handles if names[t].startswith(args.focus)]
c0 = {t: cpu(h) for t, h in handles.items()}
time.sleep(0.5)
c1 = {t: cpu(h) for t, h in handles.items()}
others = [t for t in handles if t not in focus and c0.get(t) and c1.get(t) and sum(c1[t]) - sum(c0[t]) > 0.0005]
print(f"{len(handles)} threads; focus {len(focus)}: " + ", ".join(f"{t} {names[t]}" for t in focus) + f"; probe candidates {len(others)}", flush=True)
assert focus, "no focus threads"

STACK = args.stack_kb * 1024
code_cache = {}
img_lo = [m[0] for m in mods]; img_hi = [m[0] + m[1] for m in mods]


class Snap:
    def __init__(self):
        self.buf = ctypes.create_string_buffer(STACK)
        cb = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
        self.cbuf = cb
        self.ctx = CONTEXT.from_buffer(cb, (16 - ctypes.addressof(cb) % 16) % 16)
        self.lo = 0; self.n = 0


cur = [None]


@READMEM
def readmem(hproc, addr, buf, size, nread):
    s = cur[0]
    if s is not None and s.lo <= addr and addr + size <= s.lo + s.n:
        ctypes.memmove(buf, ctypes.addressof(s.buf) + (addr - s.lo), size)
        if nread: nread[0] = size
        return True
    key = (addr, size)
    hit = code_cache.get(key)
    if hit is not None:
        ctypes.memmove(buf, hit, size)
        if nread: nread[0] = size
        return True
    got = ctypes.c_size_t()
    ok = k.ReadProcessMemory(hp, addr, buf, size, ctypes.byref(got))
    if nread: nread[0] = got.value
    if ok and got.value == size:
        i = bisect.bisect_right(img_lo, addr) - 1
        if i >= 0 and addr + size <= img_hi[i]:
            code_cache[key] = ctypes.string_at(buf, size)
    return bool(ok)


fta = FTA(ctypes.cast(d.SymFunctionTableAccess64, ctypes.c_void_p).value)
gmb = GMB(ctypes.cast(d.SymGetModuleBase64, ctypes.c_void_p).value)
wbuf = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
wctx = CONTEXT.from_buffer(wbuf, (16 - ctypes.addressof(wbuf) % 16) % 16)
stack_top = {}


def capture(t, s):
    """Copies thread t's context and used stack into s (the thread must be suspended). False if it fails."""
    s.ctx.ContextFlags = 0x100003  # CONTROL | INTEGER
    if not k.GetThreadContext(handles[t], ctypes.addressof(s.ctx)):
        return False
    top = stack_top.get(t)
    if top is None or not (s.ctx.Rsp < top):
        mbi = MBI()
        k.VirtualQueryEx(hp, s.ctx.Rsp, ctypes.byref(mbi), ctypes.sizeof(mbi))
        top = stack_top[t] = mbi.BaseAddress + mbi.RegionSize
    got = ctypes.c_size_t()
    size = min(STACK, top - s.ctx.Rsp)
    s.lo, s.n = s.ctx.Rsp, 0
    if size > 0 and k.ReadProcessMemory(hp, s.ctx.Rsp, s.buf, size, ctypes.byref(got)):
        s.n = got.value
    return True


def rpm(addr, n):
    buf = ctypes.create_string_buffer(n); got = ctypes.c_size_t()
    if k.ReadProcessMemory(hp, addr, buf, n, ctypes.byref(got)) and got.value == n:
        return buf.raw
    return None


UW = unwind.Unwinder(rpm)
added = sum(1 for m in mods if UW.add_module(m[0], m[1]))
print(f"fast unwinder: .pdata of {added} of {len(mods)} images", flush=True)


def walk_fast(t, s, depth):
    c = s.ctx
    regs = {0: c.Rax, 1: c.Rcx, 2: c.Rdx, 3: c.Rbx, 4: c.Rsp, 5: c.Rbp, 6: c.Rsi, 7: c.Rdi}
    for i in range(8):
        regs[8 + i] = c.R[i]
    return UW.walk(c.Rip, c.Rsp, regs, s.lo, ctypes.string_at(s.buf, s.n), depth)


checked = [0, 0, 0]  # samples, same, same prefix of 8


def walk(t, s, depth):
    if args.walker == "fast":
        fr = walk_fast(t, s, depth)
        if checked[0] < args.check:
            ref = walk_dbghelp(t, s, depth)
            checked[0] += 1
            checked[1] += fr == ref
            checked[2] += fr[:8] == ref[:8]
            if fr != ref and checked[0] - checked[1] <= 3:
                print(f"  walk differs: fast {[hex(x) for x in fr[:12]]} | dbghelp {[hex(x) for x in ref[:12]]}", flush=True)
        return fr
    return walk_dbghelp(t, s, depth)


def walk_dbghelp(t, s, depth):
    cur[0] = s
    ctypes.memmove(ctypes.addressof(wctx), ctypes.addressof(s.ctx), ctypes.sizeof(CONTEXT))
    sf = STACKFRAME64()
    sf.AddrPC.Offset, sf.AddrPC.Mode = s.ctx.Rip, 3
    sf.AddrFrame.Offset, sf.AddrFrame.Mode = s.ctx.Rbp, 3
    sf.AddrStack.Offset, sf.AddrStack.Mode = s.ctx.Rsp, 3
    frames = []
    for _ in range(depth):
        if not d.StackWalk64(0x8664, hp, handles[t], ctypes.byref(sf), ctypes.addressof(wctx), readmem, fta, gmb, None):
            break
        if not sf.AddrPC.Offset:
            break
        frames.append(sf.AddrPC.Offset)
    cur[0] = None
    return frames or [s.ctx.Rip]


class PMC(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("PageFaultCount", w.DWORD), ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t), ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                ("QuotaNonPagedPoolUsage", ctypes.c_size_t), ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t)]
k.K32GetProcessMemoryInfo.argtypes = [w.HANDLE, ctypes.POINTER(PMC), w.DWORD]
def page_faults():
    m = PMC(); m.cb = ctypes.sizeof(PMC)
    return m.PageFaultCount if k.K32GetProcessMemoryInfo(hp, ctypes.byref(m), m.cb) else None
ntq.NtQuerySystemInformation.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)]
def thread_switches():
    """{tid: (context switches, kernel 100ns, user 100ns)} of the game's threads (SystemProcessInformation)."""
    size = 4 << 20
    for _ in range(4):
        buf = ctypes.create_string_buffer(size); need = ctypes.c_ulong()
        st = ntq.NtQuerySystemInformation(5, buf, size, ctypes.byref(need)) & 0xFFFFFFFF
        if st == 0:
            break
        size = max(size * 2, need.value + (1 << 20))
    else:
        return {}
    raw = buf.raw; off = 0; out = {}
    while True:
        nxt, nthreads = struct.unpack_from("<II", raw, off)
        upid = struct.unpack_from("<Q", raw, off + 0x50)[0]
        if upid == pid:
            for i in range(nthreads):
                t = off + 0x100 + i * 0x50
                kt, ut = struct.unpack_from("<qq", raw, t)
                tid_ = struct.unpack_from("<Q", raw, t + 0x30)[0]
                cs = struct.unpack_from("<I", raw, t + 0x40)[0]
                out[int(tid_)] = (cs, kt, ut)
            break
        if nxt == 0:
            break
        off += nxt
    return out
pf0, sw0 = page_faults(), thread_switches()

one = Snap()
pool_one = Snap()
pool = [Snap() for _ in range(len(others))]
stacks = collections.Counter()
STOP_EDGES = [0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 20, 50, 1e9]
stop_hist = [0] * len(STOP_EDGES)
owners = []   # at THIN lock waits: (t, waiter tid, waiter frames, lockcount, owner tid, owner frames or None)
per_thread = collections.Counter()
waits = collections.Counter()
probes = []
suspended_s = 0.0
rate = tsc_rate()
start_cpu = {t: cpu(h) for t, h in handles.items()}
start_cyc = {t: cycles(h) for t, h in handles.items()}
start = time.perf_counter(); end = start + args.seconds; rounds = 0; last_probe = 0.0; probe_s = 0.0
while time.perf_counter() < end:
    for t in focus:
        h = handles[t]
        s0 = time.perf_counter()
        if k.SuspendThread(h) == 0xFFFFFFFF:
            continue
        ok = capture(t, one)
        k.ResumeThread(h)
        dt = time.perf_counter() - s0
        suspended_s += dt
        stop_hist[min(len(STOP_EDGES) - 1, bisect.bisect_left(STOP_EDGES, dt * 1000))] += 1
        if not ok:
            continue
        frames = walk(t, one, args.depth)
        key = (t, tuple(frames), int((s0 - start) / args.bin_s))
        stacks[key] += 1
        per_thread[t] += 1
        if is_wait_leaf(frames[0]):
            kind = wait_kind(frames)
            waits[kind] += 1
            now = time.perf_counter()
            if kind == "lock" and heap_cs:
                st = heap_lock_state()
                if st:
                    lc, rc, own = st
                    ofr = None
                    if own and own != t:
                        oh = handles.get(own)
                        if oh is None:
                            oh = k.OpenThread(0x1FFFFF, False, own)
                            if oh:
                                handles[own] = oh; names[own] = tname(oh)
                        if oh and k.SuspendThread(oh) != 0xFFFFFFFF:
                            okc = capture(own, pool_one)
                            k.ResumeThread(oh)
                            if okc:
                                ofr = walk(own, pool_one, args.probe_depth)
                    owners.append([now - start, t, frames, lc, own, ofr])
            if kind == "lock" and args.probe_every > 0 and now - last_probe >= args.probe_every:
                last_probe = now
                p0 = time.perf_counter()
                held = []
                for o in others:
                    if k.SuspendThread(handles[o]) != 0xFFFFFFFF:
                        held.append(o)
                caught = []
                for i, o in enumerate(held):
                    if capture(o, pool[i]):
                        caught.append((o, pool[i]))
                for o in held:
                    k.ResumeThread(handles[o])
                stopped = time.perf_counter() - p0
                got = [[o, walk(o, sn, args.probe_depth)] for o, sn in caught]
                probes.append({"t": now - start, "waiter": t, "wframes": frames, "stopped_ms": stopped * 1000, "others": got})
                probe_s += time.perf_counter() - p0
    rounds += 1
    if args.gap_ms > 0:
        time.sleep(args.gap_ms / 1000)
    if args.hz > 0:
        ahead = start + rounds / args.hz - time.perf_counter()
        if ahead > 0:
            time.sleep(ahead)
wall = time.perf_counter() - start
pf1, sw1 = page_faults(), thread_switches()
refresh_threads()
end_cpu = {t: cpu(h) for t, h in handles.items()}
end_cyc = {t: cycles(h) for t, h in handles.items()}
mods = images()

threads = {}
for t in handles:
    a, b = start_cpu.get(t), end_cpu.get(t)
    if a and b:
        threads[t] = {"name": names[t], "kernel_s": b[0] - a[0], "user_s": b[1] - a[1], "cpu_frac": (sum(b) - sum(a)) / wall,
                      "samples": per_thread.get(t, 0), "sampled": t in focus, "focus": t in focus,
                      "cycle_frac": ((end_cyc.get(t) or 0) - (start_cyc.get(t) or 0)) / rate / wall if start_cyc.get(t) is not None and end_cyc.get(t) is not None else None}
out = {"pid": pid, "wall_s": wall, "cycle_rate": rate, "rounds": rounds, "suspended_s": suspended_s, "time_end": time.time(),
       "probe_s": probe_s, "wait_kinds": dict(waits),
       "modules": [{"base": b, "size": s, "path": p, "how": how} for b, s, p, how in mods],
       "threads": threads, "bin_s": args.bin_s, "time_start": time.time() - (time.perf_counter() - start),
       "stacks": [[t, list(fr), c, b] for (t, fr, b), c in stacks.items()], "probes": probes,
       "owners": owners, "stop_hist": list(zip(STOP_EDGES, stop_hist)), "heap_cs": heap_cs,
       "thread_names": {str(t): names.get(t, "") for t in handles},
       "page_faults": (pf1 - pf0) if pf0 is not None and pf1 is not None else None,
       "switches": {str(t): [sw1[t][0] - sw0[t][0], sw1[t][1] - sw0[t][1], sw1[t][2] - sw0[t][2]] for t in sw1 if t in sw0}}
json.dump(out, open(args.out, "w"))
n = sum(per_thread.values())
print(f"walk check: {checked[1]} of {checked[0]} the same as StackWalk64 ({checked[2]} the same in the first 8 frames)", flush=True)
out["walk_check"] = checked
json.dump(out, open(args.out, "w"))
print(f"{rounds} rounds in {wall:.1f} s, {n} samples ({n / wall / len(focus):.0f} Hz a thread), threads stopped "
      f"{suspended_s * 1000 / max(1, n):.3f} ms a sample; waits {dict(waits)}; {len(probes)} probes ({probe_s:.1f} s); wrote {args.out}", flush=True)
