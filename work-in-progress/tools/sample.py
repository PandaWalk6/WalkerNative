"""Poor man's sampling profiler: python sample.py <pid> <seconds> [stack_depth]
Suspends each thread of the process in turn, reads RIP (and walks a few frames with dbghelp),
symbolises with dbghelp (PDBs beside the modules), prints self-time by function and by thread."""
import ctypes, ctypes.wintypes as w, sys, time, collections

k = ctypes.WinDLL("kernel32", use_last_error=True)
d = ctypes.WinDLL("dbghelp", use_last_error=True)
pid, secs = int(sys.argv[1]), float(sys.argv[2])
DEPTH = int(sys.argv[3]) if len(sys.argv) > 3 else 6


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


class SYMBOL_INFO(ctypes.Structure):
    _fields_ = [("SizeOfStruct", w.ULONG), ("TypeIndex", w.ULONG), ("Reserved", ctypes.c_ulonglong * 2), ("Index", w.ULONG),
                ("Size", w.ULONG), ("ModBase", ctypes.c_ulonglong), ("Flags", w.ULONG), ("Value", ctypes.c_ulonglong),
                ("Address", ctypes.c_ulonglong), ("Register", w.ULONG), ("Scope", w.ULONG), ("Tag", w.ULONG),
                ("NameLen", w.ULONG), ("MaxNameLen", w.ULONG), ("Name", ctypes.c_char * 512)]


k.OpenProcess.restype = w.HANDLE
k.OpenThread.restype = w.HANDLE
k.CreateToolhelp32Snapshot.restype = w.HANDLE
for f in (k.SuspendThread, k.ResumeThread, k.GetThreadContext, k.CloseHandle):
    f.argtypes = [w.HANDLE] + ([ctypes.c_void_p] if f is k.GetThreadContext else [])
d.SymInitialize.argtypes = [w.HANDLE, ctypes.c_char_p, w.BOOL]
d.SymFromAddr.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(ctypes.c_ulonglong), ctypes.POINTER(SYMBOL_INFO)]
d.SymSetOptions.argtypes = [w.DWORD]
d.StackWalk64.argtypes = [w.DWORD, w.HANDLE, w.HANDLE, ctypes.POINTER(STACKFRAME64), ctypes.c_void_p, ctypes.c_void_p,
                          ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
d.SymFunctionTableAccess64.restype = ctypes.c_void_p
d.SymFunctionTableAccess64.argtypes = [w.HANDLE, ctypes.c_ulonglong]
d.SymGetModuleBase64.restype = ctypes.c_ulonglong
d.SymGetModuleBase64.argtypes = [w.HANDLE, ctypes.c_ulonglong]

hp = k.OpenProcess(0x1F0FFF, False, pid)
assert hp, ctypes.get_last_error()
d.SymSetOptions(0x2 | 0x4 | 0x10)  # UNDNAME | DEFERRED_LOADS | LOAD_LINES
assert d.SymInitialize(hp, b"E:/crash/victory-scarlett-5080/target/noback/diag", True), ctypes.get_last_error()


def threads():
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


handles = {t: k.OpenThread(0x1FFFFF, False, t) for t in threads()}
handles = {t: h for t, h in handles.items() if h}
self_time = collections.Counter(); by_thread = collections.defaultdict(collections.Counter); stacks = collections.Counter()
buf = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
ctx = CONTEXT.from_buffer(buf, (16 - ctypes.addressof(buf) % 16) % 16)
end = time.time() + secs; n = 0
while time.time() < end:
    for t, h in handles.items():
        if k.SuspendThread(h) == 0xFFFFFFFF:
            continue
        ctx.ContextFlags = 0x100003  # CONTROL | INTEGER
        frames = []
        if k.GetThreadContext(h, ctypes.byref(ctx)):
            frames.append(ctx.Rip)
            if DEPTH > 1:
                sf = STACKFRAME64()
                sf.AddrPC.Offset, sf.AddrPC.Mode = ctx.Rip, 3
                sf.AddrFrame.Offset, sf.AddrFrame.Mode = ctx.Rbp, 3
                sf.AddrStack.Offset, sf.AddrStack.Mode = ctx.Rsp, 3
                c2 = ctypes.create_string_buffer(bytes(buf), len(buf))
                p2 = ctypes.addressof(c2) + (ctypes.addressof(ctx) - ctypes.addressof(buf))
                frames = []
                for _ in range(DEPTH):
                    if not d.StackWalk64(0x8664, hp, h, ctypes.byref(sf), p2, None, d.SymFunctionTableAccess64, d.SymGetModuleBase64, None):
                        break
                    if not sf.AddrPC.Offset:
                        break
                    frames.append(sf.AddrPC.Offset)
                if not frames:
                    frames = [ctx.Rip]
        k.ResumeThread(h)
        if frames:
            self_time[frames[0]] += 1; by_thread[t][frames[0]] += 1; stacks[tuple(frames)] += 1
    n += 1
    pass

cache = {}
def name(a):
    if a not in cache:
        si = SYMBOL_INFO(); si.SizeOfStruct = 88; si.MaxNameLen = 511
        disp = ctypes.c_ulonglong()
        cache[a] = si.Name.decode(errors="replace") if d.SymFromAddr(hp, a, ctypes.byref(disp), ctypes.byref(si)) else f"?{a >> 20:x}xxxxx"
    return cache[a]

IDLE = ("NtWait", "ZwWait", "NtDelay", "NtRemoveIo", "NtYield", "NtSignalAndWait", "ZwDelay", "ZwRemoveIo", "NtUserMsgWait", "NtUserGetMessage", "NtAlertThreadByThreadId", "NtWaitForAlertByThreadId")
fn = collections.Counter();
for a, c in self_time.items(): fn[name(a)] += c
busy = sum(c for f, c in fn.items() if not f.startswith(IDLE))
print(f"{n} rounds, {len(handles)} threads; busy samples {busy} (= {busy / n:.2f} threads busy on average)")
print("\n== self time, busy only (threads-equivalent) ==")
for f, c in fn.most_common(60):
    if not f.startswith(IDLE): print(f"{c / n:6.3f}  {f[:150]}")
print("\n== busiest threads ==")
tb = sorted(((sum(c for a, c in cs.items() if not name(a).startswith(IDLE)), t) for t, cs in by_thread.items()), reverse=True)[:14]
for b, t in tb:
    top = collections.Counter()
    for a, c in by_thread[t].items():
        if not name(a).startswith(IDLE): top[name(a)] += c
    print(f"thread {t}: {b / n:.2f} busy; " + "; ".join(f"{f[:60]} {c / n:.2f}" for f, c in top.most_common(4)))
if DEPTH > 1:
    print("\n== inclusive by frame (any depth within the walk) ==")
    inc = collections.Counter()
    for st, c in stacks.items():
        if name(st[0]).startswith(IDLE): continue
        for f in {name(a) for a in st}: inc[f] += c
    for f, c in inc.most_common(70): print(f"{c / n:6.3f}  {f[:150]}")
