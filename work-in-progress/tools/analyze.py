"""python analyze.py <prof.json> [--bench <bench dir>] [--named <exe with matching pdb beside>] [--group NAME=regex ...]

Offline symbols and attribution for prof.py output:
- every address goes to a module (exact): ours (victory.exe), D3D12 runtime, NVIDIA driver, kernel/sync
  (ntdll, kernelbase, win32u...), C runtime, the title's code (from the bench's stdout.log), other;
- system modules are named through dbghelp with the local symbol cache only (srv*C:\\ProgramData\\dbg\\sym,
  no server); a name that is only a nearest export is marked [export] (wrong for anything but stubs);
- victory.exe has no matching PDB: its functions are named by fingerprint against --named (fpmap.py);
- a sample is "waiting" when its leaf is a wait system call stub (NtWaitFor*, NtDelayExecution,
  NtRemoveIoCompletion, D3DKMT waits...), else busy.
Reports per thread group: wait vs busy, busy by category, our functions (self, inclusive), who calls the
runtime/driver, and where the waits are (the first frames of ours above the wait)."""
import json, sys, os, re, bisect, collections, argparse, ctypes, ctypes.wintypes as w, struct, datetime

here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
import fpmap

ap = argparse.ArgumentParser()
ap.add_argument("prof"); ap.add_argument("--bench"); ap.add_argument("--named", required=True)
ap.add_argument("--group", action="append", default=[])
ap.add_argument("--top", type=int, default=30)
ap.add_argument("--dump-stacks", default=None, help="write each group's symbolized stacks (names, wait flag, count) to this JSON")
ap.add_argument("--fpcache", default=None, help="fpmap cache file (default: tools/fpmap-cache.pkl)")
ap.add_argument("--frame-ms", type=float)
ap.add_argument("--children", action="append", default=[], help="substring of a function of ours: its time split by the callee below it")
args = ap.parse_args()
P = json.load(open(args.prof))

# ---- modules ----
def dos_map():
    k = ctypes.WinDLL("kernel32")
    out = {}
    for L in "CDEFGHIJKLMNOPQRSTUVWXYZ":
        buf = ctypes.create_unicode_buffer(1024)
        if k.QueryDosDeviceW(f"{L}:", buf, 1024):
            out[buf.value] = f"{L}:"
    return out
dm = dos_map()
def fix(p):
    for dev, L in dm.items():
        if p.startswith(dev + "\\"):
            return L + p[len(dev):]
    return p

mods = []
for m in P["modules"]:
    mods.append([m["base"], m["base"] + m["size"], fix(m["path"])])
title = []
if args.bench:
    so = open(os.path.join(args.bench, "stdout.log"), errors="replace").read()
    game_dir = r"E:\crash\game"
    m = re.search(r"mapped at\s+0x([0-9a-f]+)", so)
    def image_size(path):
        b = open(path, "rb").read(4096)
        pe = struct.unpack_from("<I", b, 0x3C)[0]
        return struct.unpack_from("<I", b, pe + 24 + 56)[0]
    if m:
        p = os.path.join(game_dir, "game_scarlett_master.exe")
        title.append([int(m.group(1), 16), int(m.group(1), 16) + image_size(p), "TITLE:game_scarlett_master.exe"])
    for name, base in re.findall(r"title dll\s+(\S+) at 0x([0-9a-f]+)", so):
        p = os.path.join(game_dir, name)
        if os.path.exists(p):
            title.append([int(base, 16), int(base, 16) + image_size(p), "TITLE:" + name])
# Title ranges win over any overlapping mapping entry.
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
        return "title code"
    if n == "victory.exe":
        return "ours"
    if n in ("d3d12.dll", "d3d12core.dll", "d3d12sdklayers.dll", "dxgi.dll", "dxcore.dll", "d3d11.dll", "d3d10warp.dll"):
        return "D3D12 runtime"
    if n.startswith("nv") or "\\driverstore\\" in path.lower():
        return "NVIDIA driver"
    if n in ("ntdll.dll", "kernelbase.dll", "kernel32.dll", "win32u.dll", "user32.dll", "gdi32.dll", "gdi32full.dll"):
        return "system (ntdll/kernelbase)"
    if n in ("vcruntime140.dll", "ucrtbase.dll", "msvcp140.dll", "vcruntime140_1.dll"):
        return "C runtime"
    return "other: " + n

# ---- system symbols (local cache only) ----
class SYMBOL_INFOW(ctypes.Structure):
    _fields_ = [("SizeOfStruct", w.ULONG), ("TypeIndex", w.ULONG), ("Reserved", ctypes.c_ulonglong * 2), ("Index", w.ULONG),
                ("Size", w.ULONG), ("ModBase", ctypes.c_ulonglong), ("Flags", w.ULONG), ("Value", ctypes.c_ulonglong),
                ("Address", ctypes.c_ulonglong), ("Register", w.ULONG), ("Scope", w.ULONG), ("Tag", w.ULONG),
                ("NameLen", w.ULONG), ("MaxNameLen", w.ULONG), ("Name", ctypes.c_wchar * 1024)]
dh = ctypes.WinDLL("dbghelp", use_last_error=True)
dh.SymInitializeW.argtypes = [w.HANDLE, ctypes.c_wchar_p, w.BOOL]
dh.SymLoadModuleExW.restype = ctypes.c_ulonglong
dh.SymLoadModuleExW.argtypes = [w.HANDLE, w.HANDLE, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_ulonglong, w.DWORD, ctypes.c_void_p, w.DWORD]
dh.SymFromAddrW.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(ctypes.c_ulonglong), ctypes.POINTER(SYMBOL_INFOW)]
dh.SymSetOptions(0x2 | 0x200 | 0x80000 | 0x4)
H = w.HANDLE(0x5EED)
os.environ.pop("_NT_SYMBOL_PATH", None)
# dbghelp without symsrv.dll cannot read a srv* path: name the cache's own folders of the PDBs that match.
symdirs = []
def rsds(path):
    try:
        b = open(path, "rb").read(1 << 20) if os.path.getsize(path) < (1 << 20) else open(path, "rb").read()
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
                        import uuid
                        g = uuid.UUID(bytes_le=b[ptr + 4:ptr + 20]); age = struct.unpack_from("<I", b, ptr + 20)[0]
                        name = os.path.basename(b[ptr + 24:b.index(bytes(1), ptr + 24)].decode(errors="replace"))
                        return name, (g.hex + format(age, "x")).upper()
    except Exception:
        return None
for b_, e_, p_ in allm:
    if os.path.exists(p_) and not p_.lower().endswith("victory.exe"):
        r = rsds(p_)
        if r:
            d_ = os.path.join(r"C:\ProgramData\dbg\sym", r[0], r[1])
            if os.path.exists(os.path.join(d_, r[0])):
                symdirs.append(d_)
SYMDIRS = symdirs
assert dh.SymInitializeW(H, ";".join(symdirs) or ".", False)
for b, e, p in allm:
    if p.startswith("TITLE:") or os.path.basename(p).lower() == "victory.exe" or not os.path.exists(p):
        continue
    dh.SymLoadModuleExW(H, None, p, None, b, e - b, None, 0)

victory = [m for m in allm if os.path.basename(m[2]).lower() == "victory.exe"]
assert victory, "no victory.exe among the modules"
vbase = victory[0][0]
namer = fpmap.Namer(victory[0][2], args.named, os.path.dirname(args.named), cache=args.fpcache)

symcache = {}
def sym(a):
    """(category, function name, module) for an address."""
    if a in symcache:
        return symcache[a]
    m = module_of(a)
    if m is None:
        r = ("unknown", f"?{a:x}", "?")
    else:
        cat = category(m[2]); mn = os.path.basename(m[2]) if not m[2].startswith("TITLE:") else m[2][6:]
        if cat == "ours":
            _, nm, q = namer.name(a - vbase)
            r = (cat, nm, mn)
        elif cat == "title code":
            r = (cat, f"{mn}+0x{(a - m[0]) >> 12:x}xxx", mn)
        else:
            si = SYMBOL_INFOW(); si.SizeOfStruct = 88; si.MaxNameLen = 1023
            disp = ctypes.c_ulonglong()
            if dh.SymFromAddrW(H, a, ctypes.byref(disp), ctypes.byref(si)):
                exp = bool(si.Flags & 0x200)
                if exp and disp.value > 0x40:
                    nm = f"{mn}!~{si.Name} [export+0x{disp.value:x}]"
                else:
                    nm = f"{mn}!{si.Name}"
            else:
                nm = f"{mn}+0x{(a - m[0]) >> 12:x}xxx"
            r = (cat, nm, mn)
    symcache[a] = r
    return r

WAITS = re.compile(r"!(Nt|Zw)(WaitFor|Delay|RemoveIoCompletion|SignalAndWait|YieldExecution|WaitForWorkViaWorkerFactory|AlertThreadByThreadId|UserMsgWaitFor|UserGetMessage|GdiDdDDIWaitFor|ReplyWaitReceive|AlpcSendWaitReceive)")
def is_wait(stack):
    c, n, m = sym(stack[0])
    return bool(WAITS.search(n)) and not "[export+" in n

COPY = re.compile(r"memcpy|memmove|memset|safe_copy|safe_merge|copy_nonoverlapping|copy_from_slice|VCRUNTIME140.dll!_NLG_Return2")  # (_NLG_Return2: the nearest export to vcruntime's memcpy body)
STD = re.compile(r"^(std::|core::|alloc::|windows::|windows_core::|hashbrown::|parking_lot|crossbeam|~std::|~core::|~alloc::|\S+!)")

def ours_frames(stack):
    return [sym(a)[1] for a in stack if sym(a)[0] == "ours"]

def first_ours(stack, skip_std=True, n=2):
    out = []
    for a in stack:
        c, nm, _ = sym(a)
        if c != "ours":
            continue
        if skip_std and STD.match(nm) and not out:
            continue
        out.append(nm)
        if len(out) >= n:
            break
    return " <- ".join(x[:110] for x in out) if out else "(no frame of ours)"

def wait_site(stack):
    """The system frames from the wait up to our code, then our std sync function and first own frames."""
    sysf, std, own = [], None, []
    for a in stack:
        c, nm, _ = sym(a)
        if c != "ours":
            if not own and std is None:
                short = nm.split("!")[-1].split(" [")[0]
                if short not in sysf and len(sysf) < 3:
                    sysf.append(short)
            continue
        if re.match(r"~?(std::|core::|alloc::)", nm) and not own:
            std = std or re.sub(r"<.*", "", nm).lstrip("~")
            continue
        own.append(nm[:100])
        if len(own) >= 3:
            break
    return "[" + " < ".join(sysf) + (f" | {std}" if std else "") + "] " + " <- ".join(own)

# ---- frame time in the window ----
frame_ms, fps_lines = args.frame_ms, []
if args.bench:
    t_end = P["time_end"]; t_start = t_end - P["wall_s"]
    rx = re.compile(r"^(\S+)Z .*?([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing.*?\), (\d+) draws/frame")
    for line in open(os.path.join(args.bench, "stderr.log"), errors="replace"):
        m = rx.match(line)
        if m:
            t = datetime.datetime.fromisoformat(m.group(1)).replace(tzinfo=datetime.timezone.utc).timestamp()
            if t_start + 5 <= t <= t_end + 0.5:
                fps_lines.append((float(m.group(2)), float(m.group(3)), float(m.group(4)), int(m.group(5))))
    if fps_lines and not frame_ms:
        frame_ms = 1000 * len(fps_lines) / sum(f[0] for f in fps_lines)

out = []
def p(s=""):
    out.append(s)

wall = P["wall_s"]
p(f"window {wall:.1f} s, {P['rounds']} rounds, threads stopped {1000*P['suspended_s']/max(1,sum(t['samples'] for t in P['threads'].values())):.3f} ms a sample")
if fps_lines:
    p(f"frame-rate lines in the window: {len(fps_lines)}; {1000/frame_ms:.1f} fps = {frame_ms:.1f} ms a frame (harmonic), "
      f"preparing {sum(f[2] for f in fps_lines)/len(fps_lines):.1f} ms, draws {sum(f[3] for f in fps_lines)/len(fps_lines):.0f} a frame")
p(f"victory.exe names: fingerprint match against {args.named}")
p("system PDBs found in the local cache: " + (", ".join(os.path.basename(os.path.dirname(x)) for x in SYMDIRS) or "none"))

# ---- threads ----
by_tid = collections.defaultdict(list)
for t, fr, c in P["stacks"]:
    by_tid[str(t)].append((fr, c))
p("\n== threads: exact CPU (GetThreadTimes) and sampled state ==")
p(f"{'tid':>6} {'name':28} {'cpu':>6} {'cyc':>6} {'user':>6} {'kern':>6} {'smpl':>6} {'run%':>6} {'wait%':>6}  top of busy")
rows = []
for t, info in P["threads"].items():
    rows.append((info["cpu_frac"], t, info))
cpu_total = sum(r[0] for r in rows)
for cpu_frac, t, info in sorted(rows, reverse=True)[:45]:
    sm = by_tid.get(t, [])
    n = sum(c for _, c in sm)
    wn = sum(c for fr, c in sm if is_wait(fr))
    top = collections.Counter()
    for fr, c in sm:
        if not is_wait(fr):
            top[sym(fr[0])[0]] += c
    tops = ", ".join(f"{k} {v/max(1,n-wn):.0%}" for k, v in top.most_common(3))
    cyc = info.get("cycle_frac")
    p(f"{t:>6} {info['name'][:28]:28} {cpu_frac:6.2f} {(f'{cyc:6.2f}' if cyc is not None else '     -')} {info['user_s']/wall:6.2f} {info['kernel_s']/wall:6.2f} {n:6d} "
      f"{(n-wn)/max(1,n):6.1%} {wn/max(1,n):6.1%}  {tops}")
p(f"all threads: {cpu_total:.2f} CPUs busy on average")

# ---- groups ----
groups = []
for g in args.group:
    nm, rx = g.split("=", 1); groups.append((nm, re.compile(rx)))
if not groups:
    groups = [("victory-submit", re.compile(r"^victory-submit$")), ("victory-list-* (THIN)", re.compile(r"^victory-list-"))]

def report(gname, tids):
    samples = [(fr, c) for t in tids for fr, c in by_tid.get(t, [])]
    N = sum(c for _, c in samples)
    if not N:
        p(f"\n#### {gname}: no samples"); return
    cpu_g = sum(P["threads"][t]["cpu_frac"] for t in tids)
    cyc_g = [P["threads"][t].get("cycle_frac") for t in tids]
    cyc_g = sum(cyc_g) if all(x is not None for x in cyc_g) else None
    W = sum(c for fr, c in samples if is_wait(fr))
    B = N - W
    per = frame_ms or 0
    nthreads = len(tids)
    p(f"\n#### {gname}: {nthreads} thread(s), {N} samples; exact CPU {cpu_g:.2f} CPUs ({cpu_g/nthreads:.0%} a thread); "
      f"sampled not-waiting {B/N:.1%}, waiting {W/N:.1%}" + (f"; cycle-counted CPU {cyc_g:.2f}" if cyc_g is not None else ""))
    if per:
        p(f"   per frame (x {per:.1f} ms x {nthreads} thread(s)): on CPU {cpu_g*per:.1f} ms, not waiting {B/N*per*nthreads:.1f} ms, "
          f"waiting {W/N*per*nthreads:.1f} ms; runnable-not-running = not-waiting minus CPU = {(B/N*nthreads-cpu_g)*per:.1f} ms")
    def ms(c):
        return f"{c/N:6.1%} {c/N*per*nthreads:6.2f} ms" if per else f"{c/N:6.1%}"
    # busy by category (leaf)
    cat = collections.Counter(); copies = 0
    for fr, c in samples:
        if is_wait(fr):
            continue
        k_, nm, mn = sym(fr[0])
        if COPY.search(nm):
            copies += c; k_ = "copies (memcpy/memmove/safe_copy, any module)"
        cat[k_] += c
    p("  busy by where the CPU is (leaf frame), share of all samples and ms a frame:")
    for k_, c in cat.most_common():
        p(f"    {ms(c)}  {k_}")
    p(f"    {ms(W)}  WAITING (wait system calls)")
    # inclusive ours
    inc = collections.Counter(); self_ = collections.Counter(); caller = collections.Counter(); kern = collections.Counter()
    for fr, c in samples:
        if is_wait(fr):
            continue
        for nm in set(ours_frames(fr)):
            inc[nm] += c
        k_, nm, mn = sym(fr[0])
        if k_ == "ours":
            self_[nm] += c
        elif k_ in ("D3D12 runtime", "NVIDIA driver"):
            caller[f"{k_:14} <- " + first_ours(fr, True, 2)] += c
        else:
            kern[f"{nm[:60]} <- " + first_ours(fr, True, 1)] += c
    p(f"  our functions, inclusive (busy samples whose stack holds them), top {args.top}:")
    for nm, c in inc.most_common(args.top):
        p(f"    {ms(c)}  {nm[:150]}")
    p(f"  our functions, self (leaf), top {args.top}:")
    for nm, c in self_.most_common(args.top):
        p(f"    {ms(c)}  {nm[:150]}")
    api = collections.Counter()
    for fr, c in samples:
        if is_wait(fr):
            continue
        k0 = sym(fr[0])[0]
        if k0 not in ("D3D12 runtime", "NVIDIA driver"):
            continue
        entry = None
        for a in fr:
            k_, nm, mn = sym(a)
            if k_ == "ours":
                break
            if k_ == "D3D12 runtime":
                entry = nm
        api[f"{k0[:6]} via {(entry or '(no runtime frame: driver called directly)')[:90]}"] += c
    p("  D3D12 runtime + driver time by the runtime entry point (outermost D3D12 frame below our code):")
    for nm, c in api.most_common(25):
        p(f"    {ms(c)}  {nm}")
    p("  D3D12 runtime and driver time by the function of ours that called in:")
    for nm, c in caller.most_common(20):
        p(f"    {ms(c)}  {nm[:200]}")
    p("  other modules' leaf time (system, C runtime, ...) by function and our caller:")
    for nm, c in kern.most_common(20):
        p(f"    {ms(c)}  {nm[:200]}")
    for want in args.children:
        ch = collections.Counter(); tot = 0
        for fr, c in samples:
            names = [sym(a) for a in fr]
            idx = [i for i, (k_, nm, _) in enumerate(names) if k_ == "ours" and want in nm]
            if not idx:
                continue
            i = idx[-1]  # the outermost occurrence
            tot += c
            below = names[i - 1] if i > 0 else ("", "(self)", "")
            # Skip our std/core glue to the next meaningful frame.
            j = i - 1
            while j > 0 and names[j][0] == "ours" and re.match(r"~?(core::ops::function|std::|alloc::boxed)", names[j][1]):
                j -= 1
            below = names[j] if j >= 0 and i > 0 else ("", "(self)", "")
            key = ("WAIT " if is_wait(fr) else "") + (below[1] if below[0] == "ours" else f"[{below[0]}] {below[1].split(' [')[0]}")
            ch[key] += c
        p(f"  children of '{want}' ({ms(tot)} in all, waits included):")
        for nm, c in ch.most_common(25):
            p(f"    {ms(c)}  {nm[:170]}")
    ws = collections.Counter()
    for fr, c in samples:
        if is_wait(fr):
            ws[wait_site(fr)] += c
    p("  waits, by where (std sync function, then the first frames of ours):")
    for nm, c in ws.most_common(20):
        p(f"    {ms(c)}  {nm[:230]}")

name_of = {t: i["name"] for t, i in P["threads"].items()}
for gname, rx in groups:
    if rx.pattern.startswith("tid:"):
        tids = [t for t in rx.pattern[4:].split("+") if by_tid.get(t)]
    else:
        tids = [t for t, nm in name_of.items() if rx.search(nm) and by_tid.get(t)]
    report(gname, tids)
    if args.dump_stacks:
        DUMP = globals().setdefault("DUMP", {})
        DUMP[gname] = {"threads": len(tids), "cpu": sum(P["threads"][t]["cpu_frac"] for t in tids),
                       "stacks": [[c, is_wait(fr), [sym(a)[1] for a in fr]] for t in tids for fr, c in by_tid.get(t, [])]}
if args.dump_stacks:
    json.dump({"wall_s": wall, "frame_ms": frame_ms, "groups": globals().get("DUMP", {})}, open(args.dump_stacks, "w"))

p(f"\nfingerprint names used: {namer.stats}")
print("\n".join(out))
