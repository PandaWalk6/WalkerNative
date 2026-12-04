"""Offline analysis of thinprof.py output for the THIN threads, with exact symbols and inline frames.

python thinan.py <prof.json> --bench <bench dir> [--from S --to S] [--out report.txt] [--dump stacks.json]
                 [--binds-per-draw X] [--tree-min 0.3] [--focus-fn NAME ...]

- victory.exe is named from its own PDB (beside the exe; the RSDS GUID is checked), every physical frame expanded
  into its inline frames (dbghelp SymAddrIncludeInlineTrace / SymFromInlineContext), each with file:line.
  System modules from the local cache (C:\\ProgramData\\dbg\\sym) only; the NVIDIA driver has no symbols.
- A sample is waiting when its leaf is a wait system-call stub; waits are classed by the frames above.
- --from/--to: seconds since the sampler's start (time bins of the sample file); the frame-rate and meter lines of the
  bench log in that window give ms a frame and draws a frame, so every share is also in ms a frame (x the window's
  frame ms x threads) and in us a draw / a bind.
Reports: wait/busy split, waits by class, top-down call tree, functions inclusive/self (logical, inlines counted),
D3D12 runtime/driver time by API (the D3D12 entry point, or the source line of our call for calls the runtime
forwards to the driver without a frame), allocator time by the call site of ours, lock-holder probes.
"""
import json, sys, os, re, bisect, collections, argparse, ctypes, ctypes.wintypes as w, struct, datetime, uuid

ap = argparse.ArgumentParser()
ap.add_argument("prof"); ap.add_argument("--bench", required=True)
ap.add_argument("--from", dest="t0", type=float, default=None); ap.add_argument("--to", dest="t1", type=float, default=None)
ap.add_argument("--out"); ap.add_argument("--dump")
ap.add_argument("--windows", default=None, help="several windows a-b,c-d (seconds of the sampler) instead of --from/--to")
ap.add_argument("--binds-per-draw", type=float, default=None)
ap.add_argument("--tree-min", type=float, default=0.25, help="call-tree nodes below this %% of all samples are left out")
ap.add_argument("--tree-depth", type=int, default=40)
ap.add_argument("--top", type=int, default=60)
ap.add_argument("--focus-fn", action="append", default=[], help="also print the subtree under this function (substring)")
ap.add_argument("--exe", default=None)
ap.add_argument("--callers-of", action="append", default=[], help="time of samples holding this function (substring) by its nearest outer frame of ours outside std/hashbrown/alloc")
ap.add_argument("--threads", default="victory-list-", help="thread-name prefix of the threads analysed")
ap.add_argument("--src", default="E:/crash/victory-scarlett-5080-runs/candidate-5080-graphics-noback/source/crates/victory-gpu/src",
                help="source tree for the text of call-site lines (read only)")
args = ap.parse_args()
P = json.load(open(args.prof))
out = []
def p(s=""):
    out.append(s)

# ---------------- modules ----------------
def dos_map():
    k = ctypes.WinDLL("kernel32")
    r = {}
    for L in "CDEFGHIJKLMNOPQRSTUVWXYZ":
        buf = ctypes.create_unicode_buffer(1024)
        if k.QueryDosDeviceW(f"{L}:", buf, 1024):
            r[buf.value] = f"{L}:"
    return r
dm = dos_map()
def fix(path):
    for dev, L in dm.items():
        if path.startswith(dev + "\\"):
            return L + path[len(dev):]
    return path
mods = sorted([m["base"], m["base"] + m["size"], fix(m["path"])] for m in P["modules"])
title = []
so_path = os.path.join(args.bench, "stdout.log")
if os.path.exists(so_path):
    so = open(so_path, errors="replace").read()
    mm = re.search(r"mapped at\s+0x([0-9a-f]+)", so)
    if mm:
        title.append([int(mm.group(1), 16), int(mm.group(1), 16) + 0x10000000, "TITLE:game_scarlett_master.exe"])
allm = sorted(title + [m for m in mods if not any(t[0] <= m[0] < t[1] for t in title)])
lo = [m[0] for m in allm]
def module_of(a):
    i = bisect.bisect_right(lo, a) - 1
    if i >= 0 and a < allm[i][1]:
        return allm[i]
    return None
def category(path):
    n = os.path.basename(path).lower()
    if path.startswith("TITLE:") or "victory-image-" in n:
        return "title"
    if n == "victory.exe":
        return "ours"
    if n in ("d3d12.dll", "d3d12core.dll", "d3d12sdklayers.dll", "dxgi.dll", "dxcore.dll"):
        return "d3d12"
    if n.startswith("nv") or "\\driverstore\\" in path.lower():
        return "nvidia"
    if n in ("ntdll.dll", "kernelbase.dll", "kernel32.dll", "win32u.dll", "user32.dll", "gdi32.dll", "gdi32full.dll"):
        return "system"
    if n in ("vcruntime140.dll", "ucrtbase.dll", "msvcp140.dll", "vcruntime140_1.dll"):
        return "crt"
    return "other"

def rsds(path):
    try:
        b = open(path, "rb").read()
        pe = struct.unpack_from("<I", b, 0x3C)[0]; opt = pe + 24
        nsec = struct.unpack_from("<H", b, pe + 6)[0]; secs = opt + struct.unpack_from("<H", b, pe + 20)[0]
        dbg_rva, dbg_size = struct.unpack_from("<II", b, opt + 112 + 6 * 8)
        for i in range(nsec):
            vs, va, rs, ro = struct.unpack_from("<IIII", b, secs + i * 40 + 8)
            if va <= dbg_rva < va + max(vs, rs):
                o = dbg_rva - va + ro
                for j in range(dbg_size // 28):
                    typ, size, rva, ptr = struct.unpack_from("<IIII", b, o + j * 28 + 12)
                    if typ == 2 and b[ptr:ptr + 4] == b"RSDS":
                        g = uuid.UUID(bytes_le=b[ptr + 4:ptr + 20]); age = struct.unpack_from("<I", b, ptr + 20)[0]
                        name = os.path.basename(b[ptr + 24:b.index(bytes(1), ptr + 24)].decode(errors="replace"))
                        return name, (g.hex + format(age, "x")).upper(), g, age
    except Exception:
        return None

# ---------------- dbghelp ----------------
class SYMBOL_INFOW(ctypes.Structure):
    _fields_ = [("SizeOfStruct", w.ULONG), ("TypeIndex", w.ULONG), ("Reserved", ctypes.c_ulonglong * 2), ("Index", w.ULONG),
                ("Size", w.ULONG), ("ModBase", ctypes.c_ulonglong), ("Flags", w.ULONG), ("Value", ctypes.c_ulonglong),
                ("Address", ctypes.c_ulonglong), ("Register", w.ULONG), ("Scope", w.ULONG), ("Tag", w.ULONG),
                ("NameLen", w.ULONG), ("MaxNameLen", w.ULONG), ("Name", ctypes.c_wchar * 1024)]
class IMAGEHLP_LINEW64(ctypes.Structure):
    _fields_ = [("SizeOfStruct", w.DWORD), ("Key", ctypes.c_void_p), ("LineNumber", w.DWORD), ("FileName", ctypes.c_wchar_p), ("Address", ctypes.c_ulonglong)]
dh = ctypes.WinDLL("dbghelp", use_last_error=True)
dh.SymInitializeW.argtypes = [w.HANDLE, ctypes.c_wchar_p, w.BOOL]
dh.SymLoadModuleExW.restype = ctypes.c_ulonglong
dh.SymLoadModuleExW.argtypes = [w.HANDLE, w.HANDLE, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_ulonglong, w.DWORD, ctypes.c_void_p, w.DWORD]
dh.SymFromAddrW.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(ctypes.c_ulonglong), ctypes.POINTER(SYMBOL_INFOW)]
dh.SymAddrIncludeInlineTrace.argtypes = [w.HANDLE, ctypes.c_ulonglong]; dh.SymAddrIncludeInlineTrace.restype = w.DWORD
dh.SymQueryInlineTrace.argtypes = [w.HANDLE, ctypes.c_ulonglong, w.DWORD, ctypes.c_ulonglong, ctypes.c_ulonglong, ctypes.POINTER(w.DWORD), ctypes.POINTER(w.DWORD)]
dh.SymFromInlineContextW.argtypes = [w.HANDLE, ctypes.c_ulonglong, w.ULONG, ctypes.POINTER(ctypes.c_ulonglong), ctypes.POINTER(SYMBOL_INFOW)]
dh.SymGetLineFromInlineContextW.argtypes = [w.HANDLE, ctypes.c_ulonglong, w.ULONG, ctypes.c_ulonglong, ctypes.POINTER(w.DWORD), ctypes.POINTER(IMAGEHLP_LINEW64)]
dh.SymGetLineFromAddrW64.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(w.DWORD), ctypes.POINTER(IMAGEHLP_LINEW64)]
dh.SymSetOptions(0x2 | 0x10 | 0x200 | 0x80000)  # UNDNAME | LOAD_LINES | FAIL_CRITICAL_ERRORS | NO_PROMPTS
H = w.HANDLE(0x7E57)
os.environ.pop("_NT_SYMBOL_PATH", None)
victory = [m for m in allm if os.path.basename(m[2]).lower() == "victory.exe"]
assert victory, "no victory.exe among the modules"
exe = args.exe or victory[0][2]
vpdb = os.path.splitext(exe)[0] + ".pdb"
r = rsds(exe)
# The PDB's own GUID (MSF 7 stream 1).
def pdbinfo(path):
    f = open(path, "rb"); hdr = f.read(56)
    bs, _, nblocks, dirsize, _, dirmap = struct.unpack_from("<IIIIII", hdr, 32)
    ndir = (dirsize + bs - 1) // bs
    f.seek(dirmap * bs); dirblocks = struct.unpack("<%dI" % ndir, f.read(4 * ndir))
    dd = b"".join((f.seek(x * bs), f.read(bs))[1] for x in dirblocks)[:dirsize]
    nstreams = struct.unpack_from("<I", dd, 0)[0]
    sizes = struct.unpack_from("<%dI" % nstreams, dd, 4)
    q = 4 + 4 * nstreams
    blocks = []
    for s in sizes:
        n = 0 if s == 0xFFFFFFFF else (s + bs - 1) // bs
        blocks.append(struct.unpack_from("<%dI" % n, dd, q)); q += 4 * n
    s1 = b"".join((f.seek(x * bs), f.read(bs))[1] for x in blocks[1])[:sizes[1]]
    return uuid.UUID(bytes_le=s1[12:28])
pg = pdbinfo(vpdb)
pdb_match = r is not None and pg == r[2]
symdirs = [os.path.dirname(exe)]
for b_, e_, p_ in allm:
    if os.path.exists(p_) and not p_.lower().endswith("victory.exe"):
        rr = rsds(p_)
        if rr:
            d_ = os.path.join(r"C:\ProgramData\dbg\sym", rr[0], rr[1])
            if os.path.exists(os.path.join(d_, rr[0])):
                symdirs.append(d_)
assert dh.SymInitializeW(H, ";".join(symdirs), False)
for b, e, path in allm:
    if path.startswith("TITLE:") or not os.path.exists(path):
        continue
    dh.SymLoadModuleExW(H, None, exe if path == victory[0][2] else path, None, b, e - b, None, 0)
vbase = victory[0][0]

si = SYMBOL_INFOW()
def sym_name(a, ctx=None):
    si.SizeOfStruct = 88; si.MaxNameLen = 1023
    disp = ctypes.c_ulonglong()
    ok = dh.SymFromInlineContextW(H, a, ctx, ctypes.byref(disp), ctypes.byref(si)) if ctx is not None else \
        dh.SymFromAddrW(H, a, ctypes.byref(disp), ctypes.byref(si))
    if not ok:
        return None, 0, 0
    return si.Name, disp.value, si.Flags
line = IMAGEHLP_LINEW64()
def line_of(a, ctx=None):
    line.SizeOfStruct = ctypes.sizeof(IMAGEHLP_LINEW64)
    disp = w.DWORD()
    ok = dh.SymGetLineFromInlineContextW(H, a, ctx, 0, ctypes.byref(disp), ctypes.byref(line)) if ctx is not None else \
        dh.SymGetLineFromAddrW64(H, a, ctypes.byref(disp), ctypes.byref(line))
    if not ok or not line.FileName:
        return ""
    f = line.FileName.replace("\\", "/")
    m = re.search(r"/src/(.*)$", f)
    short = m.group(1) if m else os.path.basename(f)
    if "/rustc/" in f or "/library/" in f:
        short = "std/" + os.path.basename(f)
    return f"{short}:{line.LineNumber}"

phys_cache = {}
def expand(a, leaf):
    """[(category, name, file:line)] for the address, innermost inline frame first, the physical function last."""
    key = (a, leaf)
    hit = phys_cache.get(key)
    if hit is not None:
        return hit
    q = a if leaf else a - 1
    m = module_of(q)
    if m is None:
        res = [("unknown", f"?{a:x}", "")]
    else:
        cat = category(m[2]); mn = m[2][6:] if m[2].startswith("TITLE:") else os.path.basename(m[2])
        if cat == "title":
            res = [(cat, f"{mn}+0x{(q - m[0]) >> 12:x}xxx", "")]
        elif cat == "ours":
            res = []
            n = dh.SymAddrIncludeInlineTrace(H, q)
            if n:
                ctx, idx = w.DWORD(), w.DWORD()
                if dh.SymQueryInlineTrace(H, q, 0, q, q, ctypes.byref(ctx), ctypes.byref(idx)):
                    for i in range(n):
                        nm, disp, fl = sym_name(q, ctx.value + i)
                        res.append((cat, nm or "?inline", line_of(q, ctx.value + i)))
            nm, disp, fl = sym_name(q)
            res.append((cat, nm or f"victory+0x{q - m[0]:x}", line_of(q)))
        else:
            nm, disp, fl = sym_name(q)
            if nm is None:
                res = [(cat, f"{mn}+0x{(q - m[0]) >> 12:x}xxx", "")]
            elif fl & 0x200 and disp > 0x40:
                res = [(cat, f"{mn}!~{nm} [export+0x{disp:x}]", "")]
            else:
                res = [(cat, f"{mn}!{nm}", "")]
    phys_cache[key] = res
    return res

def logical(frames):
    outl = []
    for i, a in enumerate(frames):
        outl.extend(expand(a, i == 0))
    return outl

# ---------------- samples in the window ----------------
bin_s = P.get("bin_s", 10.0)
t_start = P.get("time_start", P["time_end"] - P["wall_s"])
t0 = args.t0 if args.t0 is not None else 0.0
t1 = args.t1 if args.t1 is not None else P["wall_s"]
WINS = [(t0, t1)]
if args.windows:
    WINS = [tuple(float(x) for x in w_.split("-")) for w_ in args.windows.split(",") if w_]
    t0, t1 = min(a for a, b in WINS), max(b for a, b in WINS)
def in_wins(x):
    return any(a <= x < b for a, b in WINS)
names = {t: i["name"] for t, i in P["threads"].items()}
focus = [t for t, i in P["threads"].items() if i.get("focus") and i["name"].startswith(args.threads)]
samples = []  # (tid, frames, count)
for rec in P["stacks"]:
    t, fr, c = rec[0], rec[1], rec[2]
    b = rec[3] if len(rec) > 3 else 0
    mid = (b + 0.5) * bin_s
    if in_wins(mid) and str(t) in focus:
        samples.append((str(t), fr, c))
N = sum(c for _, _, c in samples)
win_s = sum(min(b, P["wall_s"]) - a for a, b in WINS)

# ---------------- frame rate and meters in the window ----------------
fps_lines = []
meter = collections.defaultdict(list)
rx = re.compile(r"^(\S+)Z .*?([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing.*?\), (\d+) draws/frame")
ts = re.compile(r"^(\S+?)Z\s+\w+\s+\S+: (.*)$")
wa, wb = t_start + t0, t_start + t1
for l in open(os.path.join(args.bench, "stderr.log"), errors="replace"):
    l = re.sub(r"\x1b\[[0-9;]*m", "", l)
    m = ts.match(l)
    if not m:
        continue
    t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
    if not any(t_start + a + 1 <= t <= t_start + b + 0.5 for a, b in WINS):
        continue
    m2 = rx.match(l)
    if m2:
        fps_lines.append((float(m2.group(2)), float(m2.group(3)), float(m2.group(4)), int(m2.group(5))))
        continue
    text = m.group(2)
    for key, pat in (("thin", r"list calls translated by threads of ours per frame"), ("named", r"named-only tables"),
                     ("memo", r"^table memo"), ("bind", r"^bind per frame"), ("tables", r"^descriptor tables per frame"),
                     ("calls", r"^list calls by call per frame"), ("same", r"^same binds"), ("slots", r"new tables' slots built"),
                     ("kinds", r"^list call kinds"), ("host", r"^host list calls")):
        if re.search(pat, text):
            meter[key].append([float(x) for x in re.findall(r"-?\d+(?:\.\d+)?(?:e[+-]?\d+)?", re.sub(r"\(VICTORY_[^)]*\)", "", text))])
            meter[key + "_text"] = [text]
            break
frame_ms = 1000 * len(fps_lines) / sum(f[0] for f in fps_lines) if fps_lines else None
draws = sum(f[3] for f in fps_lines) / len(fps_lines) if fps_lines else None
nthreads = len(focus)
cpu_frac = sum(P["threads"][t]["cpu_frac"] for t in focus)
def mean_meter(key):
    v = meter.get(key)
    if not v:
        return None
    n = min(len(x) for x in v)
    return [sum(x[i] for x in v) / len(v) for i in range(n)]
thin_m = mean_meter("thin"); named_m = mean_meter("named"); bind_m = mean_meter("bind")
binds = None
if bind_m:
    binds = bind_m[0]
elif args.binds_per_draw and draws:
    binds = args.binds_per_draw * draws
new_tables = named_m[0] if named_m else None

per_frame = (frame_ms or 0) * nthreads  # thread-ms a frame per 100 % of samples
def ms(c):
    return c / N * per_frame if N else 0.0
def fmt(c):
    s = f"{100 * c / N:5.1f}% {ms(c):7.2f} ms"
    if draws:
        s += f" {1000 * ms(c) / draws:6.2f} us/draw"
    if binds:
        s += f" {1000 * ms(c) / binds:6.2f} us/bind"
    return s

p(f"THIN profile {os.path.basename(args.prof)}: window {t0:.0f}-{t1:.0f} s of the sampler ({win_s:.0f} s), "
  f"{datetime.datetime.fromtimestamp(wa, datetime.timezone.utc):%H:%M:%S}-{datetime.datetime.fromtimestamp(wb, datetime.timezone.utc):%H:%M:%S} UTC")
p(f"victory.pdb {'MATCHES' if pdb_match else 'DOES NOT MATCH'} the exe (GUID {pg}); system symbols from: " +
  ", ".join(os.path.basename(os.path.dirname(x)) for x in symdirs[1:]))
p(f"samples {N} on {nthreads} threads ({N / max(1, win_s) / max(1, nthreads):.0f} Hz a thread), stopped {1000 * P['suspended_s'] / max(1, sum(i['samples'] for i in P['threads'].values())):.3f} ms a sample; "
  f"walk check {P.get('walk_check')}")
if fps_lines:
    p(f"frame-rate lines {len(fps_lines)}: {frame_ms:.1f} ms a frame (harmonic), {draws:.0f} draws a frame, preparing {sum(f[2] for f in fps_lines) / len(fps_lines):.1f} ms")
p(f"THIN CPU (GetThreadTimes, whole sampler run): {cpu_frac:.2f} CPUs = {cpu_frac * (frame_ms or 0):.1f} ms a frame; "
  f"per thread " + ", ".join(f"{names[t]} {P['threads'][t]['cpu_frac']:.2f}" for t in sorted(focus, key=lambda x: names[x])))
if thin_m:
    p(f"THIN meter: {thin_m[0]:.0f} list calls a frame in {thin_m[1]:.1f} ms (all threads), {thin_m[2]:.1f} lists, {thin_m[3]:.1f} pieces")
if named_m:
    p(f"new tables a frame (named-only meter): {named_m[0]:.0f}; " + meter["named_text"][0][:200])
if bind_m:
    p(f"binds a frame (bind meter): {bind_m[0]:.0f}")
p(f"per frame = share x {frame_ms or 0:.1f} ms x {nthreads} threads; us/draw over {draws or 0:.0f} draws" + (f"; us/bind over {binds:.0f} binds" if binds else " (no bind count)"))

# ---------------- classify ----------------
WAITLEAF = re.compile(r"!(Nt|Zw)(WaitFor|Delay|RemoveIoCompletion|SignalAndWait|YieldExecution|WaitForWorkViaWorkerFactory|AlertThreadByThreadId|UserMsgWaitFor|GdiDdDDIWaitFor|ReplyWaitReceive|AlpcSendWaitReceive)")
STDRX = re.compile(r"^(std::|core::|alloc::|hashbrown::|windows::|windows_core::|parking_lot|crossbeam|<|__rust_|__rdl_|__rg_|victory_gpu::copystat::(_::|impl\$\d+::(alloc|dealloc|realloc|alloc_zeroed)|own|big|bank|Counting))")
ALLOCRX = re.compile(r"(RtlAllocateHeap|RtlFreeHeap|RtlReAllocateHeap|RtlpAllocateHeap|RtlpFreeHeap|RtlpReAllocateHeap|RtlpLowFragHeap|RtlpHpLfh|RtlpHp|RtlpFindEntry|RtlpInsertFreeBlock|RtlpRemoveFreeBlock|RtlpCoalesce|RtlpDeCommit|RtlpExtendHeap|RtlpCreateSplitBlock|RtlpHeapGenerate|RtlSizeHeap|HeapAlloc|HeapFree|HeapReAlloc|ucrtbase.dll!(malloc|free|realloc|_malloc_base|_free_base|_realloc_base))")
OURALLOC = re.compile(r"^(__rust_alloc|__rust_dealloc|__rust_realloc|__rdl_|__rg_|alloc::alloc::|alloc::raw_vec::|std::alloc::|std::sys::alloc::|std::sys::pal::windows::alloc|victory_gpu::copystat::impl\$0::|victory_gpu::copystat::impl\$1::|core::ptr::drop_in_place<alloc::vec|hashbrown::raw::RawTable.*::reserve_rehash|hashbrown::raw::RawTableInner::(fallible_with_capacity|resize|reserve_rehash))")

def first_own(lst, start=0, skip_std=True):
    for i in range(start, len(lst)):
        c, nm, ln = lst[i]
        if c != "ours":
            continue
        if skip_std and STDRX.match(nm):
            continue
        return i
    return None

src_cache = {}
def src_text(fl):
    """The source text at 'path:line' (graphics-noback tree), shortened."""
    m = re.match(r"^(.*):(\d+)$", fl or "")
    if not m or fl.startswith("std/") or "index.crates.io" in fl:
        return ""
    path = os.path.join(args.src, m.group(1).replace("/", os.sep))
    # Files edited after the build keep the build's text as <file>.bak-r18c.
    if os.path.exists(path + ".bak-r18c"):
        path = path + ".bak-r18c"
    if path not in src_cache:
        try:
            src_cache[path] = open(path, encoding="utf-8", errors="replace").read().splitlines()
        except OSError:
            src_cache[path] = []
    L = src_cache[path]
    i = int(m.group(2)) - 1
    return ("  `" + L[i].strip()[:90] + "`") if 0 <= i < len(L) else ""

def short(nm, n=120):
    nm = re.sub(r"<[^<>]*(<[^<>]*(<[^<>]*>[^<>]*)*>[^<>]*)*>", "<..>", nm)
    return nm[:n]

def wait_class(lst):
    s = " < ".join(x[1] for x in lst[:40])
    names_ = [x[1] for x in lst]
    if not any("thin::Recording::run" in x for x in names_):
        return "idle: waiting for a recording to translate"
    if "RtlpEnterCriticalSectionContended" in s or "RtlpWaitOnCriticalSection" in s:
        if ALLOCRX.search(s):
            return "process-heap lock (RtlpEnterCriticalSectionContended under the allocator)"
        i = first_own(lst)
        return "critical section: " + (short(lst[i][1], 80) if i is not None else "?")
    if "lock_contended" in s or "RtlAcquireSRWLock" in s or "Mutex" in s and "lock" in s:
        i = first_own(lst)
        return "Rust mutex / SRW: " + (short(lst[i][1], 90) + " " + lst[i][2] if i is not None else "?")
    if "condvar" in s.lower() or "Condvar" in s:
        i = first_own(lst)
        return "condvar: " + (short(lst[i][1], 90) + " " + lst[i][2] if i is not None else "?")
    if "nvwgf" in s or "D3D12Core" in s or "D3DKMT" in s or "NtGdiDdDDI" in s:
        i = first_own(lst)
        j = None
        for k_, x in enumerate(lst):
            if x[0] == "d3d12":
                j = k_
        api = short(lst[j][1], 70) if j is not None else "(driver)"
        return f"inside D3D12/driver: {api} <- " + (short(lst[i][1], 70) + " " + lst[i][2] if i is not None else "?")
    i = first_own(lst)
    return "other wait: " + lst[0][1].split("!")[-1][:40] + " <- " + (short(lst[i][1], 80) + " " + lst[i][2] if i is not None else "?")

S = []  # (count, wait, logical list)
for t, fr, c in samples:
    lst = logical(fr)
    wt = bool(WAITLEAF.search(lst[0][1])) and "[export+" not in lst[0][1]
    S.append((c, wt, lst, t))
W = sum(c for c, wt, _, _ in S if wt)
B = N - W
idle = sum(c for c, wt, lst, _ in S if wt and wait_class(lst).startswith("idle"))
p()
p("== 1. Where the THIN threads' wall time goes ==")
p(f"  busy (not in a wait call)        {fmt(B)}")
p(f"  waiting, idle for work           {fmt(idle)}")
p(f"  waiting inside translation       {fmt(W - idle)}")
p(f"  on CPU by GetThreadTimes: {cpu_frac * (frame_ms or 0):.1f} ms a frame (busy minus CPU = runnable, not running: {ms(B) - cpu_frac * (frame_ms or 0):.1f} ms)")
cat = collections.Counter()
for c, wt, lst, _ in S:
    if wt:
        continue
    cat[lst[0][0]] += c
p("  busy by module of the leaf frame:")
for k_, v in cat.most_common():
    p(f"    {fmt(v)}  {k_}")

wc = collections.Counter()
for c, wt, lst, _ in S:
    if wt:
        wc[wait_class(lst)] += c
p("\n== 2. Waits by class (what the thread waits for, from the frames above the wait) ==")
for k_, v in wc.most_common(30):
    p(f"  {fmt(v)}  {k_[:200]}")

# ---------------- call tree ----------------
class Node:
    __slots__ = ("kids", "busy", "wait", "self_b", "self_w")
    def __init__(self):
        self.kids = {}; self.busy = 0; self.wait = 0; self.self_b = 0; self.self_w = 0
root = Node()
ROOTSTOP = re.compile(r"thin::Recording::run$")
for c, wt, lst, _ in S:
    rev = list(reversed(lst))
    # Start at Recording::run (frames below it are the thread's start-up).
    st = 0
    for i, x in enumerate(rev):
        if ROOTSTOP.search(x[1]):
            st = i; break
    else:
        rev = [("ours", "(idle loop / not in a recording)", "")] + rev[-3:]
    node = root
    node.busy += 0 if wt else c; node.wait += c if wt else 0
    for x in rev[st:]:
        key = x[1] if x[0] != "ours" else (f"{x[1]} @{x[2]}" if x[1].endswith("State::bind_rest") and x[2] == "draw.rs:2843" else x[1])
        nd = node.kids.get(key)
        if nd is None:
            nd = node.kids[key] = Node()
        if wt:
            nd.wait += c
        else:
            nd.busy += c
        node = nd
    if wt:
        node.self_w += c
    else:
        node.self_b += c

def tree(node, name, depth, pre, lines, minc, maxdepth):
    tot = node.busy + node.wait
    lines.append(f"{pre}{100 * tot / N:5.1f}% {ms(tot):6.2f} ms (busy {ms(node.busy):6.2f}, wait {ms(node.wait):5.2f}; self {ms(node.self_b):5.2f}"
                 + (f"/{ms(node.self_w):.2f}w" if node.self_w else "") + f")  {short(name, 150)}")
    if depth >= maxdepth:
        return
    kids = sorted(node.kids.items(), key=lambda kv: -(kv[1].busy + kv[1].wait))
    shown = 0
    for nm, nd in kids:
        if nd.busy + nd.wait < minc:
            continue
        # Collapse chains of glue frames with one child.
        tree(nd, nm, depth + 1, pre + ("  " if len(pre) < 60 else " "), lines, minc, maxdepth)
        shown += nd.busy + nd.wait
    rest = sum(nd.busy + nd.wait for nd in node.kids.values()) - shown
    if rest >= minc:
        lines.append(f"{pre}  {100 * rest / N:5.1f}% {ms(rest):6.2f} ms  (smaller callees)")

p("\n== 3. Call tree, top down (inline frames included; nodes >= {:.2f} % of samples) ==".format(args.tree_min))
lines = []
minc = N * args.tree_min / 100
for nm, nd in sorted(root.kids.items(), key=lambda kv: -(kv[1].busy + kv[1].wait)):
    if nd.busy + nd.wait >= minc:
        tree(nd, nm, 0, "", lines, minc, args.tree_depth)
out.extend(lines)

# ---------------- flat ----------------
inc_b = collections.Counter(); inc_w = collections.Counter(); self_b = collections.Counter()
inc_line = collections.Counter()
for c, wt, lst, _ in S:
    seen = set()
    for x in lst:
        if x[1] in seen:
            continue
        seen.add(x[1])
        if wt:
            inc_w[x[1]] += c
        else:
            inc_b[x[1]] += c
    if not wt:
        self_b[lst[0][1]] += c
p(f"\n== 4. Functions, inclusive (busy / wait), top {args.top} by all ==")
allinc = collections.Counter()
for k_ in set(inc_b) | set(inc_w):
    allinc[k_] = inc_b[k_] + inc_w[k_]
for k_, v in allinc.most_common(args.top):
    p(f"  {fmt(v)}  (busy {ms(inc_b[k_]):6.2f}, wait {ms(inc_w[k_]):5.2f})  {short(k_, 150)}")
p(f"\n== 5. Self time (leaf frame, busy), top {args.top} ==")
for k_, v in self_b.most_common(args.top):
    p(f"  {fmt(v)}  {short(k_, 160)}")

# ---------------- D3D12 by API ----------------
api = collections.Counter(); api_caller = collections.Counter()
for c, wt, lst, _ in S:
    cats = [x[0] for x in lst]
    if lst[0][0] not in ("d3d12", "nvidia") and not (wt and ("d3d12" in cats[:12] or "nvidia" in cats[:12])):
        continue
    # The outermost D3D12/driver frame below our first frame.
    entry = None; j = None
    for i, x in enumerate(lst):
        if x[0] == "ours":
            j = i; break
        if x[0] == "d3d12":
            entry = x[1]
    if j is None:
        continue
    jj = first_own(lst, j)
    caller = lst[jj] if jj is not None else lst[j]
    if entry is None:
        entry = f"(driver called directly: the runtime forwarded) at {caller[2]}{src_text(caller[2])}"
    key = ("WAIT " if wt else "") + short(entry, 140)
    api[key] += c
    api_caller[key + "  <-  " + short(caller[1], 70) + " " + caller[2] + src_text(caller[2])] += c
p("\n== 6. D3D12 runtime + NVIDIA driver time by API (outermost D3D12 frame below our code; for calls the runtime forwards to the driver, our call site) ==")
for k_, v in api.most_common(40):
    p(f"  {fmt(v)}  {k_}")
p("  by API and our caller (source line of the call):")
for k_, v in api_caller.most_common(45):
    p(f"  {fmt(v)}  {k_[:230]}")

# ---------------- allocation ----------------
al = collections.Counter(); al_w = collections.Counter(); al_kind = collections.Counter()
for c, wt, lst, _ in S:
    s = " ".join(x[1] for x in lst[:30])
    if not ALLOCRX.search(s) and not any(OURALLOC.match(x[1]) for x in lst[:12] if x[0] == "ours"):
        continue
    # Must be inside the allocator now: a heap frame or our alloc glue at the top part of the stack.
    top = [x for x in lst[:25]]
    inside = any(ALLOCRX.search(x[1]) for x in top if x[0] in ("system", "crt")) or any(OURALLOC.match(x[1]) for x in top[:6] if x[0] == "ours")
    if not inside:
        continue
    # The call site: the first frame of ours that is not allocator / std glue, plus the glue kind just under it.
    kind = "alloc"
    for x in lst[:30]:
        if re.search(r"Free|dealloc|drop_in_place", x[1]):
            kind = "free"; break
        if re.search(r"ReAlloc|realloc|grow|reserve", x[1]):
            kind = "grow"; break
        if re.search(r"Alloc|alloc", x[1]):
            kind = "alloc"; break
    i = first_own(lst)
    site = (short(lst[i][1], 90) + " " + lst[i][2] + src_text(lst[i][2])) if i is not None else "(no frame of ours)"
    if wt:
        al_w[site] += c
    else:
        al[site] += c
    al_kind[kind] += c
tb, tw = sum(al.values()), sum(al_w.values())
p(f"\n== 7. Allocator: busy {fmt(tb)} | waiting on its lock {fmt(tw)}; by kind " + ", ".join(f"{k_} {ms(v):.2f} ms" for k_, v in al_kind.most_common()))
p("  by the call site of ours (first own frame above the allocator and std/hashbrown glue), busy:")
for k_, v in al.most_common(35):
    p(f"  {fmt(v)}  (+ waiting {ms(al_w.get(k_, 0)):5.2f})  {k_[:200]}")
p("  waiting on the heap lock, by call site:")
for k_, v in al_w.most_common(20):
    p(f"  {fmt(v)}  {k_[:200]}")

# ---------------- focus subtrees ----------------
def find_nodes(node, want, acc, path=()):
    for nm, nd in node.kids.items():
        if want in nm:
            acc.append((nm, nd))
        else:
            find_nodes(nd, want, acc, path + (nm,))
for want in args.focus_fn:
    acc = []
    find_nodes(root, want, acc)
    merged = Node()
    def merge(dst, src):
        dst.busy += src.busy; dst.wait += src.wait; dst.self_b += src.self_b; dst.self_w += src.self_w
        for nm, nd in src.kids.items():
            merge(dst.kids.setdefault(nm, Node()), nd)
    for nm, nd in acc:
        merge(merged, nd)
    p(f"\n== subtree of '{want}' (all its outermost occurrences merged; nodes >= 0.1 %) ==")
    lines = []
    tree(merged, want, 0, "", lines, N * 0.001, 30)
    out.extend(lines)

# ---------------- exclusive cost centres ----------------
CENTRES = [
    (r"shadow::(find|lookup|loose)\b", "shadow::find/lookup (host copy of a buffer by address)"),
    (r"descriptor::(view_at|views_read|view|record_at|record_live)$|descriptor::Views::", "descriptor::view_at / views (VIEWS lock, View clone)"),
    (r"resource::(texture_at|hosted|host_copy|first_shown|alias_of|want_level|buffer_bytes|host_resource|placed)", "resource lookups (texture_at, hosted, host_copy)"),
    (r"texture::alias$", "texture::alias"),
    (r"HostHeap::keep$|host::retire_resource", "slot holds (HostHeap::keep, retire_resource)"),
    (r"HostHeap::dynamic$", "dynamic slot search (HostHeap::dynamic)"),
    (r"HostHeap::constant_at$", "constant_at own code (CBV + raw twin)"),
    (r"HostHeap::(make_at|make_null|null_raw_at|raw_at|raw_uav_at|null_raw_uav_at)$|host::(null_view|null_for|null_buffer_view|null_like)$", "make_at / raw / null views own code"),
    (r"host::(make_twinned|make|buffer_srv|buffer_uav|fits|twin_window|move_raw|view_home|twin_uav|placed_texture|buffer_copy|buffer_range)$", "view making own code (make_twinned, buffer_srv/uav)"),
    (r"make_listed_in|host::listed_view|host::note_listed|ListViews", "make_listed_in own code (ListViews map, copy, twin)"),
    (r"HostHeap::(copy_from|copy_to|put|put_twin|twin_made|clear_twin|write_stride|cpu|at|twin)$", "slot writes own code (copy_from/put/twin/stride)"),
    (r"HostHeap::(mirror|texture_slot_tabled|slot_tabled|tabled_in|queue_texture|mirror_after|flip|queue|readable)$", "title-slot notes (mirror, tabled, queue)"),
    (r"HostList::(defer_refresh|defer_constants|defer_gpu_write|defer_write|scratch_held|scratch_at|direct_graphics_constant|ordered_graphics_constant|prepare_direct_graphics_constant|graphics_constant_version|deferred)$|host::take_chunk|Host::upload_buffer", "list steps and scratch (defer_refresh/constants, scratch_at)"),
    (r"HostList::(keep|first_use|bind_pipeline|transition|twin_use|twins_written|alias_source_changed)", "list bookkeeping (keep, first_use, transition)"),
    (r"draw::readable$|draw::readable::", "readable own code"),
    (r"State::(entry_begin|entry_end|root_view_memo|root_ready_memo)$|draw::copy_stands|draw::memo_copy", "table memo (entry_begin/end)"),
    (r"State::build_slots$", "build_slots own code"),
    (r"State::bind_rest @draw.rs:2843$", "tables own code (inlined in bind_rest: groups, record hash, fresh_tables)"),
    (r"State::bind_rest", "bind_rest own code (other lines)"),
    (r"State::(early_textures|heap_textures|card_accounting)", "textures picked by index"),
    (r"State::(root_srv_table|root_uav)|draw::root_view$", "root views (root_srv_table, root_uav)"),
    (r"State::bind$", "bind own code"),
    (r"State::(prepare_for_once|prepare_for|prepare|memory_ready|planes_due|batched|flush_for_bake)", "prepare_for (outside bind)"),
    (r"State::execute_indirect|list::execute_indirect|indirect::", "execute_indirect (outside bind)"),
    (r"State::(dispatch|dispatch_mesh|draw|draw_indexed)$|list::state::", "draw/dispatch (outside bind)"),
    (r"HostList::(reset|close|recycle|take_coming)|list::(recycle|list_reset|list_close|close|boxed)", "list reset/close"),
    (r"list::thin::(translate|run_plain|Recording::run)|list::thin::", "translate (decoding the recorded calls)"),
]
CRX = [(re.compile(rx_), nm) for rx_, nm in CENTRES]
def node_name(x):
    if x[0] == "ours" and x[1].endswith("State::bind_rest"):
        return f"{x[1]} @{x[2]}" if x[2] == "draw.rs:2843" else x[1]
    return x[1]
def centre(c, wt, lst):
    if wt:
        cls = wait_class(lst)
        if cls.startswith("idle"):
            return "WAIT idle (no recording to translate)"
        if "heap lock" in cls:
            return "WAIT process-heap lock (allocator)"
        if cls.startswith("inside D3D12/driver"):
            return "WAIT inside D3D12/driver: " + cls.split(": ", 1)[1].split(" <- ")[0]
        return "WAIT " + cls[:110]
    top = lst[:25]
    if any(ALLOCRX.search(x[1]) for x in top if x[0] in ("system", "crt")) or any(OURALLOC.match(x[1]) for x in top[:6] if x[0] == "ours"):
        return "allocator (all call sites; see 7)"
    if lst[0][0] in ("d3d12", "nvidia"):
        entry = None; j = None
        for i, x in enumerate(lst):
            if x[0] == "ours":
                j = i; break
            if x[0] == "d3d12":
                entry = x[1]
        jj = first_own(lst, j) if j is not None else None
        caller = lst[jj] if jj is not None else (lst[j] if j is not None else ("", "?", ""))
        if entry is None:
            return f"driver direct <- {short(caller[1], 50)} {caller[2]}{src_text(caller[2])}"
        e = entry
        while True:
            e2 = re.sub(r"<[^<>]*>", "", e)
            if e2 == e:
                break
            e = e2
        e = re.sub(r"_VariadicHelper::Variadic_Thk|D3D12Core.dll!", "", e)
        if re.search(r"AddRef|Release|QueryInterface", e):
            return f"D3D12 COM refcount ({e.split('::')[-1]}) <- {short(caller[1], 60)}"
        return f"D3D12 {e} <- {short(caller[1], 60)}"
    for x in lst:
        nm = node_name(x)
        for rx_, cn in CRX:
            if x[0] == "ours" and rx_.search(nm):
                return cn
    i = first_own(lst)
    return "other: " + (short(lst[i][1], 80) if i is not None else lst[0][1][:60])
cc = collections.Counter()
for c, wt, lst, _ in S:
    cc[centre(c, wt, lst)] += c
p("\n== 9. Exclusive cost centres (each sample counted once: waits by class; allocator; D3D12/driver by API and our caller; else the innermost of our named functions) ==")
for k_, v in cc.most_common(90):
    p(f"  {fmt(v)}  {k_[:210]}")
CC = cc

# ---------------- callers of ----------------
for want in args.callers_of:
    cb = collections.Counter(); cw = collections.Counter(); tot = [0, 0]
    for c, wt, lst, _ in S:
        idx = [i for i, x in enumerate(lst) if want in x[1]]
        if not idx:
            continue
        i = idx[-1]
        j = first_own(lst, i + 1)
        key = (short(lst[j][1], 90) + " " + lst[j][2] + src_text(lst[j][2])) if j is not None else "(none)"
        (cw if wt else cb)[key] += c
        tot[1 if wt else 0] += c
    p()
    p(f"== callers of '{want}': busy {fmt(tot[0])}, waiting {fmt(tot[1])} ==")
    for k_ in sorted(set(cb) | set(cw), key=lambda k_: -(cb[k_] + cw[k_]))[:30]:
        p(f"  {fmt(cb[k_] + cw[k_])} (busy {ms(cb[k_]):6.2f}, wait {ms(cw[k_]):5.2f})  {k_[:220]}")

# ---------------- probes ----------------
probes = P.get("probes", [])
if probes:
    p(f"\n== 8. Lock-holder probes: {len(probes)} (all other busy threads suspended at a THIN wait), stopped {sum(x['stopped_ms'] for x in probes) / len(probes):.2f} ms each ==")
    by_wait = collections.defaultdict(collections.Counter)
    nprobe = collections.Counter()
    for pr in probes:
        if not (t0 <= pr["t"] < t1):
            continue
        wl = logical(pr["wframes"])
        cls = wait_class(wl)
        nprobe[cls] += 1
        heap = "heap lock" in cls
        for o, fr in pr["others"]:
            ol = logical(fr)
            owt = bool(WAITLEAF.search(ol[0][1]))
            s = " ".join(x[1] for x in ol[:30])
            nm = names.get(str(o), "?") or f"tid {o}"
            nm = re.sub(r"\d+$", "N", nm) if nm.startswith("victory-") else ("title thread" if not nm.startswith("victory") else nm)
            if heap:
                if not owt and ALLOCRX.search(s):
                    i = first_own(ol)
                    site = (short(ol[i][1], 70) + " " + ol[i][2]) if i is not None else ol[0][1][:60]
                    leaf = ol[0][1].split("!")[-1][:40]
                    by_wait[cls][f"in the heap, running: {nm}: {leaf} <- {site}"] += 1
                elif owt and "RtlpEnterCriticalSectionContended" in s and ALLOCRX.search(s):
                    by_wait[cls][f"also waiting for the heap lock: {nm}"] += 1
            else:
                key_fn = None
                i = first_own(wl)
                if i is not None:
                    key_fn = wl[i][1]
                if key_fn and not owt and any(x[1] == key_fn for x in ol):
                    j = first_own(ol)
                    by_wait[cls][f"running in the same function: {nm}: {short(ol[j][1], 70) if j is not None else '?'} {ol[j][2] if j is not None else ''}"] += 1
    for cls, n in nprobe.most_common(12):
        p(f"  {n} probes at: {cls[:160]}")
        for k_, v in by_wait[cls].most_common(14):
            p(f"      {v:4d} ({100 * v / n:4.0f} % of these probes)  {k_[:200]}")

owners = P.get("owners", [])
tnames = P.get("thread_names", {})
if owners:
    def tn(o):
        nm = tnames.get(str(o)) or names.get(str(o)) or ""
        if nm.startswith("victory-"):
            return re.sub(r"-\d+$", "-N", nm)
        return "title or other thread" if not nm else nm
    by_owner = collections.Counter(); by_site = collections.Counter(); heap_n = 0; held_n = 0
    for t_, waiter, wfr, lc, own, ofr in owners:
        if not (t0 <= t_ < t1):
            continue
        cls = wait_class(logical(wfr))
        if "heap lock" not in cls:
            continue
        heap_n += 1
        if not own:
            by_owner["(free when read: released meanwhile)"] += 1
            continue
        held_n += 1
        by_owner[tn(own)] += 1
        if ofr:
            ol = logical(ofr)
            owt = bool(WAITLEAF.search(ol[0][1]))
            i = first_own(ol)
            site = (short(ol[i][1], 80) + " " + ol[i][2] + src_text(ol[i][2])) if i is not None else ol[0][1][:60]
            leaf = ol[0][1].split("!")[-1][:36]
            by_site[f"{tn(own)}: {'WAITING ' if owt else ''}{leaf} <- {site}"] += 1
    p()
    p(f"== 8b. Who holds the process-heap lock while a THIN thread waits for it ({heap_n} heap-lock wait samples; the lock's OwningThread read at once, the owner sampled) ==")
    for k_, v in by_owner.most_common(15):
        p(f"  {v:5d} ({100 * v / max(1, heap_n):4.0f} %)  {k_}")
    p("  what the owner was doing (its leaf and first frame of ours):")
    for k_, v in by_site.most_common(25):
        p(f"  {v:5d} ({100 * v / max(1, held_n):4.0f} % of held)  {k_[:220]}")

# ---------------- (engineer TP1) kernel time, page faults, switches; time by list method ----------------
p("\n== 10. Kernel calls on these threads: samples whose leaf is a system-call stub that is not a wait ==")
KSTUB = re.compile(r"^(ntdll|win32u)\.dll!(Nt|Zw)[A-Za-z]")
kc = collections.Counter(); kcc = collections.Counter()
for c, wt, lst, _ in S:
    if wt or not KSTUB.search(lst[0][1]):
        continue
    stub = lst[0][1].split("!")[-1]
    entry = None
    for x in lst:
        if x[0] == "ours":
            break
        if x[0] == "d3d12":
            entry = x[1]
    i = first_own(lst)
    caller = (short(lst[i][1], 70) + " " + lst[i][2]) if i is not None else "?"
    kc[stub] += c
    kcc[f"{stub} <- {short(entry, 60) if entry else '(no D3D12 frame)'} <- {caller}"] += c
p(f"  all kernel-call samples: {fmt(sum(kc.values()))}")
for k_, v in kc.most_common(25):
    p(f"  {fmt(v)}  {k_}")
p("  by stub, D3D12 entry and our caller:")
for k_, v in kcc.most_common(30):
    p(f"  {fmt(v)}  {k_[:220]}")
ths = P["threads"]
kern = sum(ths[t]["kernel_s"] for t in focus); user = sum(ths[t]["user_s"] for t in focus)
nfr = (P["wall_s"] * 1000 / frame_ms) if frame_ms else None
if nfr:
    p(f"  GetThreadTimes over the whole sampler run ({P['wall_s']:.0f} s, ~{nfr:.0f} frames): kernel {1000 * kern / nfr:.2f} thread-ms a frame, user {1000 * user / nfr:.2f}")
    sw = P.get("switches") or {}
    cs = sum(sw.get(t, [0, 0, 0])[0] for t in focus)
    p(f"  context switches of these threads: {cs / nfr:.0f} a frame ({cs / max(1, len(focus)) / P['wall_s']:.0f} a second a thread)")
    if P.get("page_faults") is not None:
        p(f"  the whole process's page faults: {P['page_faults'] / nfr:.0f} a frame ({P['page_faults'] / P['wall_s']:.0f} a second)")
p("\n== 11. Busy time by the list method under translate (the frame just inside list::thin::translate / one_call) ==")
mc = collections.Counter(); mcw = collections.Counter()
for c, wt, lst, _ in S:
    idx = None
    for i, x in enumerate(lst):
        if x[0] == "ours" and re.search(r"list::thin::(translate|one_call)$", x[1]):
            idx = i
            break
    if idx is None:
        key = "(not inside translate)"
    else:
        j = idx - 1
        while j >= 0 and lst[j][0] == "ours" and re.search(r"list::thin::(translate|one_call|run_plain)|tprof::|core::|std::", lst[j][1]):
            j -= 1
        key = short(lst[j][1], 90) if j >= 0 else "(translate's own code)"
    (mcw if wt else mc)[key] += c
for k_, v in sorted(mc.items(), key=lambda kv: -kv[1])[:40]:
    p(f"  {fmt(v)}  (+ waiting {ms(mcw.get(k_, 0)):5.2f})  {k_}")

if args.dump:
    json.dump({"frame_ms": frame_ms, "draws": draws, "binds": binds, "threads": nthreads, "N": N,
               "stacks": [[c, wt, [[x[0], x[1], x[2]] for x in lst]] for c, wt, lst, _ in S]}, open(args.dump, "w"))
text = "\n".join(out)
if args.out:
    open(args.out, "w", encoding="utf-8").write(text)
print(text)
