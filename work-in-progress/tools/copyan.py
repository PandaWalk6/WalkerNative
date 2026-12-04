"""Offline analysis of copyprof.py output for the submit thread (or wide workers), exact symbols with inline frames.
(Header/symbol code copied from thinan.py; the classification below is new: kinds of work and stages of a submission.)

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
ap.add_argument("--stages-from", default=None, help="json list of [regex, stage name] replacing the built-in stages")
ap.add_argument("--compact", action="store_true", help="trees keep only our named frames (std/glue dropped) and the leaf")
ap.add_argument("--threads", default="victory-submit", help="thread-name prefix of the threads analysed")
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

p(f"profile {os.path.basename(args.prof)}: window {t0:.0f}-{t1:.0f} s of the sampler ({win_s:.0f} s), "
  f"{datetime.datetime.fromtimestamp(wa, datetime.timezone.utc):%H:%M:%S}-{datetime.datetime.fromtimestamp(wb, datetime.timezone.utc):%H:%M:%S} UTC")
p(f"victory.pdb {'MATCHES' if pdb_match else 'DOES NOT MATCH'} the exe (GUID {pg}); system symbols from: " +
  ", ".join(os.path.basename(os.path.dirname(x)) for x in symdirs[1:]))
p(f"samples {N} on {nthreads} threads ({N / max(1, win_s) / max(1, nthreads):.0f} Hz a thread), stopped {1000 * P['suspended_s'] / max(1, sum(i['samples'] for i in P['threads'].values())):.3f} ms a sample; "
  f"walk check {P.get('walk_check')}")
if fps_lines:
    p(f"frame-rate lines {len(fps_lines)}: {frame_ms:.1f} ms a frame (harmonic), {draws:.0f} draws a frame, preparing {sum(f[2] for f in fps_lines) / len(fps_lines):.1f} ms")
p(f"focus threads CPU (GetThreadTimes, whole sampler run): {cpu_frac:.2f} CPUs = {cpu_frac * (frame_ms or 0):.1f} ms a frame; "
  f"per thread " + ", ".join(f"{names[t]} {P['threads'][t]['cpu_frac']:.2f}" for t in sorted(focus, key=lambda x: names[x])))
if thin_m:
    p(f"THIN meter: {thin_m[0]:.0f} list calls a frame in {thin_m[1]:.1f} ms (all threads), {thin_m[2]:.1f} lists, {thin_m[3]:.1f} pieces")
if named_m:
    p(f"new tables a frame (named-only meter): {named_m[0]:.0f}; " + meter["named_text"][0][:200])
if bind_m:
    p(f"binds a frame (bind meter): {bind_m[0]:.0f}")
p(f"per frame = share x {frame_ms or 0:.1f} ms x {nthreads} threads; us/draw over {draws or 0:.0f} draws" + (f"; us/bind over {binds:.0f} binds" if binds else " (no bind count)"))


# ======================= copyan: classification (new, 2026-11-29) =======================
# Appended to the header copied from thinan.py (see copyan.py). Kinds of work, stages of a submission, trees.
WAITLEAF = re.compile(r"!(Nt|Zw)(WaitFor|Delay|RemoveIoCompletion|SignalAndWait|YieldExecution|WaitForWorkViaWorkerFactory|AlertThreadByThreadId|UserMsgWaitFor|GdiDdDDIWaitFor|ReplyWaitReceive|AlpcSendWaitReceive)")
STDRX = re.compile(r"^(std::|core::|alloc::|hashbrown::|windows::|windows_core::|parking_lot|crossbeam|<|__rust_|__rdl_|__rg_|mimalloc|libmimalloc|_?mi_|victory_gpu::copystat::(_::|impl\$\d+::(alloc|dealloc|realloc|alloc_zeroed)|own|big|bank|Counting)|victory_gpu::alloc_pick)")
ALLOCRX = re.compile(r"(RtlAllocateHeap|RtlFreeHeap|RtlReAllocateHeap|RtlpAllocateHeap|RtlpFreeHeap|RtlpReAllocateHeap|RtlpLowFragHeap|RtlpHpLfh|RtlpHp|RtlpFindEntry|RtlpInsertFreeBlock|RtlpRemoveFreeBlock|RtlpCoalesce|RtlpDeCommit|RtlpExtendHeap|RtlpCreateSplitBlock|RtlSizeHeap|HeapAlloc|HeapFree|HeapReAlloc|ucrtbase.dll!(malloc|free|realloc|_malloc_base|_free_base|_realloc_base))")
OURALLOC = re.compile(r"^(__rust_alloc|__rust_dealloc|__rust_realloc|__rdl_|__rg_|alloc::alloc::|alloc::raw_vec::|std::alloc::|std::sys::alloc::|std::sys::pal::windows::alloc|victory_gpu::copystat::impl\$\d+::|victory_gpu::alloc_pick|_?mi_[a-z_]+|mimalloc::|libmimalloc_sys|hashbrown::raw::RawTable.*::reserve_rehash|hashbrown::raw::RawTableInner::(fallible_with_capacity|resize|reserve_rehash))")
MOVERX = re.compile(r"(victory_safe_copy|victory_safe_put|victory_safe_merge|!memcpy|!memmove|!memset|RtlCopyMemory|RtlMoveMemory|ReadProcessMemory|NtReadVirtualMemory|NtWriteVirtualMemory|core::intrinsics::copy|copy_nonoverlapping|copy_from_slice)")
CMPRX = re.compile(r"(shadow::(dword_runs|word_runs|lines_changed|changed_runs|first_difference|last_difference|word_runs_put|put_changed|merge_piece)|!memcmp|core::slice::cmp|SlicePartialEq|compare_bytes|bcmp)")
KERNRX = re.compile(r"(GetWriteWatch|ResetWriteWatch|NtGetWriteWatch|NtResetWriteWatch|NtProtectVirtualMemory|VirtualProtect|NtQueryVirtualMemory|VirtualQuery|NtFlushProcessWriteBuffers|FlushProcessWriteBuffers)")


def first_own(lst, start=0, skip_std=True):
    for i in range(start, len(lst)):
        c, nm, ln = lst[i]
        if c != "ours":
            continue
        if skip_std and STDRX.match(nm):
            continue
        return i
    return None


def short(nm, n=120):
    nm = re.sub(r"<[^<>]*(<[^<>]*(<[^<>]*>[^<>]*)*>[^<>]*)*>", "<..>", nm)
    nm = nm.replace("victory_gpu::", "")
    return nm[:n]


src_cache = {}


def src_text(fl):
    m = re.match(r"^(.*):(\d+)$", fl or "")
    if not m or fl.startswith("std/") or "index.crates.io" in fl:
        return ""
    path = os.path.join(args.src, m.group(1).replace("/", os.sep))
    if path not in src_cache:
        try:
            src_cache[path] = open(path, encoding="utf-8", errors="replace").read().splitlines()
        except OSError:
            src_cache[path] = []
    L = src_cache[path]
    i = int(m.group(2)) - 1
    return ("  `" + L[i].strip()[:80] + "`") if 0 <= i < len(L) else ""


def own_name(lst, start=0, skip=None):
    i = first_own(lst, start)
    while i is not None and skip and skip.search(lst[i][1]):
        i = first_own(lst, i + 1)
    return (short(lst[i][1], 90), lst[i][2]) if i is not None else ("?", "")


WIDERX = re.compile(r"shadow::(wide|wide_each|wide_run|spin)\b|shadow::wide_each::|shadow::wide::|shadow::Workers")
WIDESKIP = re.compile(r"shadow::(wide|wide_each|wide_run|spin|workers)\b|shadow::wide|closure|Workers|Job")


LOCKIN = re.compile(r"watch::waited|lock_contended|read_contended|write_contended|Asking::hold|RtlpEnterCriticalSection|RtlAcquireSRWLock")
def wait_class(lst):
    s = " < ".join(x[1] for x in lst[:50])
    # A lock wait inside a wide job (on a worker, or on the submitting thread running jobs itself) is a lock wait.
    iw = next((i for i, x in enumerate(lst) if WIDERX.search(x[1])), None)
    il = next((i for i, x in enumerate(lst) if LOCKIN.search(x[1])), None)
    if il is not None and (iw is None or il < iw):
        nm = own_name(lst, il, skip=re.compile(r"watch::waited|closure|Asking::hold"))
        j = first_own(lst, il)
        where = " ".join(own_name(lst, il)) if j is not None else "?"
        kind_ = "process-heap lock (allocator)" if ALLOCRX.search(s) else "lock"
        return f"WAIT {kind_} <- " + where
    if iw is not None and re.search(r"shadow::workers", lst[iw][1]) and iw == next((i for i, x in enumerate(lst) if x[0] == "ours" and not STDRX.match(x[1])), -1):
        return "WAIT worker idle (no job) <- shadow::workers"
    if WIDERX.search(s):
        nm, ln = own_name(lst, skip=WIDESKIP)
        return "WAIT joining wide workers <- " + nm
    i = first_own(lst)
    if i is not None and re.search(r"queue::behind|Lane::wait|behind::serve", lst[i][1]):
        return "WAIT idle in the line (queue::behind) <- " + short(lst[i][1], 70)
    if "RtlpEnterCriticalSectionContended" in s or "RtlpWaitOnCriticalSection" in s:
        if ALLOCRX.search(s):
            return "WAIT process-heap lock (allocator) <- " + own_name(lst)[0]
        return "WAIT critical section <- " + own_name(lst)[0]
    if re.search(r"lock_contended|read_contended|write_contended|RtlAcquireSRWLock|WaitOnAddress|RtlWaitOnAddress|futex", s):
        return "WAIT lock (Rust mutex/rwlock) <- " + " ".join(own_name(lst))
    if re.search(r"Condvar|condvar|::park", s):
        return "WAIT condvar/park <- " + " ".join(own_name(lst))
    if "nvwgf" in s or "D3D12Core" in s or "D3DKMT" in s or "NtGdiDdDDI" in s:
        j = None
        for k_, x in enumerate(lst):
            if x[0] == "d3d12":
                j = k_
        api_ = short(lst[j][1], 60) if j is not None else "(driver)"
        return f"WAIT in D3D12/driver: {api_} <- " + own_name(lst)[0]
    return "WAIT other: " + lst[0][1].split("!")[-1][:40] + " <- " + " ".join(own_name(lst))


def kind_of(c, wt, lst):
    """(kind, detail): what the sample is doing, exclusive."""
    if wt:
        wc_ = wait_class(lst)
        return wc_.split(" <- ")[0].split(":")[0], wc_
    top = lst[:25]
    leaf = lst[0]
    if MOVERX.search(leaf[1]) or (leaf[0] in ("crt", "system") and re.search(r"memcpy|memmove|memset|CopyMemory|VCRUNTIME140.dll!", leaf[1])):
        nm, ln = own_name(lst, skip=re.compile(r"host::(copy_mapped|read|read_here|read_into|read_there|read_pieces|read_sparse)$|safecopy"))
        return "MOVE bytes (rep movsb / memcpy)", nm
    if CMPRX.search(leaf[1]) or (leaf[0] == "crt" and "memcmp" in leaf[1]):
        nm, ln = own_name(lst, skip=re.compile(r"shadow::(dword_runs|word_runs|lines_changed|changed_runs|first_difference|last_difference)"))
        return "COMPARE bytes", short(leaf[1], 50) + " <- " + nm
    if any(ALLOCRX.search(x[1]) for x in top if x[0] in ("system", "crt")) or any(OURALLOC.match(x[1]) for x in top[:8] if x[0] == "ours"):
        return "ALLOC (allocator, all call sites)", own_name(lst)[0]
    if KERNRX.search(leaf[1]) or (leaf[0] == "system" and KERNRX.search(" ".join(x[1] for x in lst[:3]))):
        return "KERNEL memory calls (write watch, protect, query)", short(leaf[1].split("!")[-1], 40) + " <- " + own_name(lst)[0]
    if leaf[0] in ("d3d12", "nvidia"):
        entry = None
        for x in lst:
            if x[0] == "ours":
                break
            if x[0] == "d3d12":
                entry = x[1]
        return "D3D12 runtime/driver", (short(entry, 60) if entry else "(driver direct)") + " <- " + own_name(lst)[0]
    if leaf[0] in ("system", "crt", "other", "unknown"):
        return "SYSTEM other", short(leaf[1], 50) + " <- " + own_name(lst)[0]
    i = first_own(lst)
    nm = lst[i][1] if i is not None else leaf[1]
    if re.search(r"watch::", nm):
        return "WATCH / journal bookkeeping (ours)", short(nm, 80)
    if re.search(r"ledger::", nm):
        return "LEDGER / told bookkeeping (ours)", short(nm, 80)
    if re.search(r"shadow::", nm):
        return "SHADOW refresh bookkeeping (ours)", short(nm, 80)
    if re.search(r"host::Batch::|host::written_spans|host::union_of|ByCopy", nm):
        return "BATCH bookkeeping (ours)", short(nm, 80)
    if re.search(r"queue::", nm):
        return "QUEUE / serve loop (ours)", short(nm, 80)
    return "OURS other", short(nm, 80)


# stage = innermost of these functions on the stack (scan from the leaf outwards)
STAGES = [
    (r"::refresh_front", "refresh in front of the steps (Batch::refresh_front)"),
    (r"::refresh_ahead", "refresh ahead of writes (Batch::refresh_ahead)"),
    (r"::flush_one$", "refresh of one copy before a shader write (Batch::flush_one)"),
    (r"host::(Batch|impl\$\d+)::(flush_all|flush_all_pages|flush)$", "refresh flush (Batch::flush_all)"),
    (r"host::(Batch|impl\$\d+)::fill$", "fills (Batch::fill)"),
    (r"::refresh_textures|texture::Staging::refresh", "texture refreshes"),
    (r"host::(Batch|impl\$\d+)::(place|placed|title_written|title_written_at|written_narrow)", "batch: placed / title written"),
    (r"::run_deferred", "list steps: title copies, Run steps (run_deferred own)"),
    (r"::card_before|::card_after|card_steps::", "copies in the card's memory (card_before/after)"),
    (r"watch::(ask_once|ask_ahead|ask_once_end|ask_early)", "asking the write watch (ask_once/ask_ahead)"),
    (r"ledger::(drain|drain_with)|ledger::told", "ledger drain / told"),
    (r"under_flights|merge_under_writes|stale_under_writes", "title bytes under flights' writes"),
    (r"ExecuteCommandLists|::send_late$", "sending the lists"),
    (r"host::Host::submit", "Host::submit other"),
    (r"queue::", "queue / serve loop"),
]
STRX = [(re.compile(a), b) for a, b in STAGES]
if args.stages_from:
    STRX = [(re.compile(a), b) for a, b in json.load(open(args.stages_from))]


def stage_of(lst):
    for x in lst:
        if x[0] != "ours" and not (x[0] == "d3d12" and "ExecuteCommandLists" in x[1]):
            continue
        for rx_, nm in STRX:
            if rx_.search(x[1]):
                return nm
    return "(outside: thread start / other)"


S = []
for t, fr, c in samples:
    lst = logical(fr)
    wt = bool(WAITLEAF.search(lst[0][1])) and "[export+" not in lst[0][1]
    S.append((c, wt, lst, t))
W = sum(c for c, wt, _, _ in S if wt)
B = N - W
p()
p("== 1. Wall split ==")
p(f"  busy (not in a wait call)  {fmt(B)}")
p(f"  waiting                    {fmt(W)}")
p(f"  on CPU (GetThreadTimes, whole sampler run): {cpu_frac * (frame_ms or 0):.1f} ms a frame")
mod = collections.Counter()
for c, wt, lst, _ in S:
    if not wt:
        mod[lst[0][0]] += c
p("  busy by module of the leaf: " + ", ".join(f"{k_} {ms(v):.2f}" for k_, v in mod.most_common()))

kinds = collections.Counter(); kdet = collections.Counter(); stages = collections.Counter(); sk = collections.Counter()
for c, wt, lst, _ in S:
    k_, d_ = kind_of(c, wt, lst)
    st = stage_of(lst)
    kinds[k_] += c; kdet[(k_, d_)] += c; stages[st] += c; sk[(st, k_)] += c
p("\n== 2. KIND of work (exclusive; each sample once) ==")
for k_, v in kinds.most_common():
    p(f"  {fmt(v)}  {k_}")
    for (kk, d_), vv in kdet.most_common():
        if kk == k_ and vv >= N * 0.002:
            p(f"      {fmt(vv)}  {d_[:170]}")
p("\n== 3. STAGE of the submission (innermost stage function on the stack) x KIND ==")
for st, v in stages.most_common():
    p(f"  {fmt(v)}  {st}")
    for (s_, k_), vv in sorted(sk.items(), key=lambda kv: -kv[1]):
        if s_ == st and vv >= N * 0.002:
            p(f"      {fmt(vv)}  {k_}")


class Node:
    __slots__ = ("kids", "busy", "wait", "self_b", "self_w")

    def __init__(self):
        self.kids = {}; self.busy = 0; self.wait = 0; self.self_b = 0; self.self_w = 0


root = Node()
GLUE = re.compile(r"closure\$\d+$|^alloc::boxed::|^core::ops::function|^std::|^core::|^alloc::|^KERNEL32|^ntdll.dll!RtlUserThreadStart|^shadow::wide::closure")
def compact(lst):
    if not args.compact:
        return lst
    keep = [lst[0]] + [x for x in lst[1:] if (x[0] == "ours" and not STDRX.match(x[1]) and not re.search(r"closure\$\d+$", x[1])) or x[0] == "d3d12"]
    out_ = []
    for x in keep:
        if out_ and out_[-1][1] == x[1]:
            continue
        out_.append(x)
    return out_
for c, wt, lst, _ in S:
    node = root
    node.busy += 0 if wt else c; node.wait += c if wt else 0
    for x in reversed(compact(lst)):
        nd = node.kids.get(x[1])
        if nd is None:
            nd = node.kids[x[1]] = Node()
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
        tree(nd, nm, depth + 1, pre + ("  " if len(pre) < 70 else " "), lines, minc, maxdepth)
        shown += nd.busy + nd.wait
    rest = sum(nd.busy + nd.wait for nd in node.kids.values()) - shown
    if rest >= minc:
        lines.append(f"{pre}  {100 * rest / N:5.1f}% {ms(rest):6.2f} ms  (smaller callees)")


inc_b = collections.Counter(); inc_w = collections.Counter(); self_b = collections.Counter()
for c, wt, lst, _ in S:
    seen = set()
    for x in lst:
        if x[1] in seen:
            continue
        seen.add(x[1])
        (inc_w if wt else inc_b)[x[1]] += c
    if not wt:
        self_b[lst[0][1]] += c
p(f"\n== 4. Functions, inclusive (busy / wait), top {args.top} ==")
allinc = collections.Counter({k_: inc_b[k_] + inc_w[k_] for k_ in set(inc_b) | set(inc_w)})
for k_, v in allinc.most_common(args.top):
    p(f"  {fmt(v)}  (busy {ms(inc_b[k_]):6.2f}, wait {ms(inc_w[k_]):5.2f})  {short(k_, 150)}")
p(f"\n== 5. Self time (leaf frame, busy), top {args.top} ==")
for k_, v in self_b.most_common(args.top):
    p(f"  {fmt(v)}  {short(k_, 160)}")
api = collections.Counter()
for c, wt, lst, _ in S:
    cats = [x[0] for x in lst]
    if lst[0][0] not in ("d3d12", "nvidia") and not (wt and ("d3d12" in cats[:14] or "nvidia" in cats[:14])):
        continue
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
        entry = f"(driver direct) at {caller[2]}"
    api[("WAIT " if wt else "") + short(entry, 90) + "  <-  " + short(caller[1], 60) + " " + caller[2] + src_text(caller[2])] += c
p("\n== 6. D3D12 runtime + driver by API and our caller ==")
for k_, v in api.most_common(30):
    p(f"  {fmt(v)}  {k_[:220]}")
for want in ("MOVE bytes", "COMPARE", "SHADOW", "WATCH", "BATCH", "ALLOC"):
    cc = collections.Counter()
    for c, wt, lst, _ in S:
        if wt:
            continue
        k_, d_ = kind_of(c, wt, lst)
        if not k_.startswith(want):
            continue
        chain = [short(x[1], 46) + "@" + x[2].split("/")[-1] for x in lst
                 if x[0] == "ours" and not STDRX.match(x[1]) and not re.search(r"copy_mapped|host::read|safecopy", x[1])][:4]
        cc[" < ".join(chain)] += c
    p(f"\n== 7. {want}: by our call chain (innermost 4 named frames, file:line) ==")
    for k_, v in cc.most_common(22):
        p(f"  {fmt(v)}  {k_[:280]}")
wcls = collections.Counter()
for c, wt, lst, _ in S:
    if wt:
        chain = [short(x[1], 46) + "@" + x[2].split("/")[-1] for x in lst if x[0] == "ours" and not STDRX.match(x[1]) and not WIDESKIP.search(x[1])][:3]
        wcls[wait_class(lst).split(" <- ")[0] + " <- " + " < ".join(chain)] += c
p("\n== 7w. Waits by class and our call chain ==")
for k_, v in wcls.most_common(30):
    p(f"  {fmt(v)}  {k_[:280]}")
for want in args.focus_fn:
    acc = []

    def find_nodes(node, acc):
        for nm, nd in node.kids.items():
            if want in nm:
                acc.append(nd)
            else:
                find_nodes(nd, acc)
    find_nodes(root, acc)
    merged = Node()

    def merge(dst, src):
        dst.busy += src.busy; dst.wait += src.wait; dst.self_b += src.self_b; dst.self_w += src.self_w
        for nm, nd in src.kids.items():
            merge(dst.kids.setdefault(nm, Node()), nd)
    for nd in acc:
        merge(merged, nd)
    p(f"\n== subtree of '{want}' (outermost occurrences merged; nodes >= 0.15 %) ==")
    lines = []
    tree(merged, want, 0, "", lines, N * 0.0015, 34)
    out.extend(lines)
p(f"\n== 8. Call tree, top down (nodes >= {args.tree_min:.2f} %) ==")
lines = []
minc = N * args.tree_min / 100
for nm, nd in sorted(root.kids.items(), key=lambda kv: -(kv[1].busy + kv[1].wait)):
    if nd.busy + nd.wait >= minc:
        tree(nd, nm, 0, "", lines, minc, args.tree_depth)
out.extend(lines)
if args.dump:
    json.dump([[c, wt, [list(x) for x in lst]] for c, wt, lst, _ in S], open(args.dump, "w"))
txt = "\n".join(out)
if args.out:
    open(args.out, "w", encoding="utf-8").write(txt)
print(txt[:4000] if args.out else txt)
