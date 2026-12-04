"""Sampling profiler with module attribution, thread names and exact CPU time (an improved copy of sample.py).

python prof.py <pid> <seconds> <out.json> [--depth 64] [--min-cpu 0.03] [--gap-ms 1] [--stack-kb 48]

- Threads: names from GetThreadDescription; CPU time (user+kernel) from GetThreadTimes at the start and
  end of the window (exact on-CPU fraction, not sampled). Threads with at least --min-cpu of one CPU in a
  2 s pre-pass, plus every thread named victory-*, are sampled with full stack walks.
- A sample: suspend, GetThreadContext, copy --stack-kb of stack from RSP, resume; the walk (StackWalk64
  over .pdata unwind data) runs after the thread is resumed, reading the copied stack, so a thread is
  stopped for ~0.1 ms only.
- Modules: loader list (EnumProcessModulesEx) plus every MEM_IMAGE mapping (VirtualQueryEx +
  GetMappedFileName), so images mapped by our own loader are attributed too.
No symbols are resolved here (no PDB is needed for unwinding); analyze.py does that offline.
"""
import ctypes, ctypes.wintypes as w, sys, time, json, collections, argparse, os, bisect

ap = argparse.ArgumentParser()
ap.add_argument("pid", type=int); ap.add_argument("seconds", type=float); ap.add_argument("out")
ap.add_argument("--depth", type=int, default=64); ap.add_argument("--min-cpu", type=float, default=0.03)
ap.add_argument("--gap-ms", type=float, default=0.0); ap.add_argument("--stack-kb", type=int, default=48)
ap.add_argument("--max-threads", type=int, default=40)
ap.add_argument("--focus", default="victory-submit,victory-list-")
ap.add_argument("--others-every", type=int, default=3)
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
k.QueryPerformanceCounter.argtypes = [ctypes.POINTER(ctypes.c_longlong)]
k.QueryThreadCycleTime.argtypes = [w.HANDLE, ctypes.POINTER(ctypes.c_ulonglong)]
k.GetCurrentThread.restype = w.HANDLE
d.SymInitializeW.argtypes = [w.HANDLE, ctypes.c_wchar_p, w.BOOL]
d.SymSetOptions.argtypes = [w.DWORD]
d.SymFunctionTableAccess64.restype = ctypes.c_void_p
d.SymFunctionTableAccess64.argtypes = [w.HANDLE, ctypes.c_ulonglong]
d.SymGetModuleBase64.restype = ctypes.c_ulonglong
d.SymGetModuleBase64.argtypes = [w.HANDLE, ctypes.c_ulonglong]
d.SymLoadModuleExW.restype = ctypes.c_ulonglong
d.SymLoadModuleExW.argtypes = [w.HANDLE, w.HANDLE, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_ulonglong, w.DWORD, ctypes.c_void_p, w.DWORD]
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
    """Cycles a second QueryThreadCycleTime counts, from a spin of this thread."""
    me = k.GetCurrentThread()
    c0, t0 = cycles(me), time.perf_counter()
    while time.perf_counter() - t0 < 0.3:
        pass
    return (cycles(me) - c0) / (time.perf_counter() - t0)


def images():
    """(base, size, path) of every image mapping and loader module."""
    out = {}
    arr = (ctypes.c_void_p * 4096)(); need = w.DWORD()
    if k.K32EnumProcessModulesEx(hp, arr, ctypes.sizeof(arr), ctypes.byref(need), 3):
        for i in range(need.value // 8):
            mi = MODINFO(); buf = ctypes.create_unicode_buffer(1024)
            k.K32GetModuleFileNameExW(hp, arr[i], buf, 1024)
            if k.K32GetModuleInformation(hp, arr[i], ctypes.byref(mi), ctypes.sizeof(mi)):
                out[mi.base] = [mi.base, mi.size, buf.value, "loader"]
    # MEM_IMAGE mappings, grouped by allocation base (catches images mapped outside the loader).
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
d.SymSetOptions(0x4 | 0x200 | 0x80000 | 0x200000)  # DEFERRED_LOADS | FAIL_CRITICAL_ERRORS | NO_PROMPTS | ... (no symbol server)
scratch = os.path.dirname(os.path.abspath(args.out))
assert d.SymInitializeW(hp, scratch, True), ctypes.get_last_error()
for base, size, path, how in mods:
    if how != "loader":
        d.SymLoadModuleExW(hp, None, path if not path.startswith("\\Device") else None, None, base, size, None, 0)

# ---- pre-pass: CPU of every thread over 2 s ----
handles, names = {}, {}
def refresh_threads():
    for t in thread_ids():
        if t not in handles:
            h = k.OpenThread(0x1FFFFF, False, t)
            if h:
                handles[t] = h; names[t] = tname(h)
refresh_threads()
c0 = {t: cpu(h) for t, h in handles.items()}; t0 = time.perf_counter()
time.sleep(2.0)
refresh_threads()
c1 = {t: cpu(h) for t, h in handles.items()}; t1 = time.perf_counter()
pre = {}
for t in handles:
    if c0.get(t) and c1.get(t):
        pre[t] = (sum(c1[t]) - sum(c0[t])) / (t1 - t0)
chosen = sorted((t for t in handles if pre.get(t, 0) >= args.min_cpu or (names[t].startswith("victory-") and pre.get(t, 0) > 0.002)),
                key=lambda t: -pre.get(t, 0))[:args.max_threads]
print(f"{len(handles)} threads; sampling {len(chosen)}: " + ", ".join(f"{t} {names[t] or '-'} {pre.get(t,0):.2f}" for t in chosen), flush=True)

# ---- sampling ----
STACK = args.stack_kb * 1024
snap = ctypes.create_string_buffer(STACK)
snap_base = [0, 0]
code_cache = {}
img_lo = [m[0] for m in mods]; img_hi = [m[0] + m[1] for m in mods]

@READMEM
def readmem(hproc, addr, buf, size, nread):
    lo, n = snap_base
    if lo <= addr and addr + size <= lo + n:
        ctypes.memmove(buf, ctypes.addressof(snap) + (addr - lo), size)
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

cbuf = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
ctx = CONTEXT.from_buffer(cbuf, (16 - ctypes.addressof(cbuf) % 16) % 16)
wbuf = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
wctx = CONTEXT.from_buffer(wbuf, (16 - ctypes.addressof(wbuf) % 16) % 16)

stacks = collections.Counter()
per_thread = collections.Counter()
stack_top = {}
suspended_s = 0.0
rate = tsc_rate()
start_cpu = {t: cpu(h) for t, h in handles.items()}
start_cyc = {t: cycles(h) for t, h in handles.items()}
start = time.perf_counter(); end = start + args.seconds; rounds = 0
focus = tuple(x for x in args.focus.split(",") if x)
is_focus = {t: bool(focus) and names[t].startswith(focus) for t in chosen}
while time.perf_counter() < end:
    for t in chosen:
        if not is_focus[t] and rounds % args.others_every:
            continue
        h = handles[t]
        s0 = time.perf_counter()
        if k.SuspendThread(h) == 0xFFFFFFFF:
            continue
        ctx.ContextFlags = 0x100003  # CONTROL | INTEGER
        ok = k.GetThreadContext(h, ctypes.addressof(ctx))
        n = 0
        if ok:
            top = stack_top.get(t)
            if top is None or not (ctx.Rsp < top):
                mbi = MBI()
                k.VirtualQueryEx(hp, ctx.Rsp, ctypes.byref(mbi), ctypes.sizeof(mbi))
                top = stack_top[t] = mbi.BaseAddress + mbi.RegionSize
            got = ctypes.c_size_t()
            size = min(STACK, top - ctx.Rsp)
            if size > 0 and k.ReadProcessMemory(hp, ctx.Rsp, snap, size, ctypes.byref(got)):
                n = got.value
        k.ResumeThread(h)
        suspended_s += time.perf_counter() - s0
        if not ok:
            continue
        snap_base[0], snap_base[1] = ctx.Rsp, n
        ctypes.memmove(ctypes.addressof(wctx), ctypes.addressof(ctx), ctypes.sizeof(CONTEXT))
        sf = STACKFRAME64()
        sf.AddrPC.Offset, sf.AddrPC.Mode = ctx.Rip, 3
        sf.AddrFrame.Offset, sf.AddrFrame.Mode = ctx.Rbp, 3
        sf.AddrStack.Offset, sf.AddrStack.Mode = ctx.Rsp, 3
        frames = []
        for _ in range(args.depth):
            if not d.StackWalk64(0x8664, hp, h, ctypes.byref(sf), ctypes.addressof(wctx), readmem, fta, gmb, None):
                break
            if not sf.AddrPC.Offset:
                break
            frames.append(sf.AddrPC.Offset)
        if not frames:
            frames = [ctx.Rip]
        stacks[(t, tuple(frames))] += 1
        per_thread[t] += 1
    rounds += 1
    if args.gap_ms > 0:
        time.sleep(args.gap_ms / 1000)
wall = time.perf_counter() - start
refresh_threads()
end_cpu = {t: cpu(h) for t, h in handles.items()}
end_cyc = {t: cycles(h) for t, h in handles.items()}
mods = images()

threads = {}
for t in handles:
    a, b = start_cpu.get(t), end_cpu.get(t)
    if a and b:
        threads[t] = {"name": names[t], "kernel_s": b[0] - a[0], "user_s": b[1] - a[1], "cpu_frac": (sum(b) - sum(a)) / wall,
                      "samples": per_thread.get(t, 0), "sampled": t in chosen, "focus": is_focus.get(t, False),
                      "cycle_frac": ((end_cyc.get(t) or 0) - (start_cyc.get(t) or 0)) / rate / wall if start_cyc.get(t) is not None and end_cyc.get(t) is not None else None}
out = {"pid": pid, "wall_s": wall, "cycle_rate": rate, "rounds": rounds, "suspended_s": suspended_s, "time_end": time.time(),
       "modules": [{"base": b, "size": s, "path": p, "how": how} for b, s, p, how in mods],
       "threads": threads, "stacks": [[t, list(fr), c] for (t, fr), c in stacks.items()]}
json.dump(out, open(args.out, "w"))
print(f"{rounds} rounds in {wall:.1f} s, {sum(per_thread.values())} samples, threads stopped {suspended_s*1000/max(1,sum(per_thread.values())):.3f} ms a sample; wrote {args.out}")
