"""Names for functions of an exe whose PDB is lost, from a nearby build that has its PDB.

Functions are found from .pdata (chained fragments go to their parent); each function's code is
fingerprinted with capstone: mnemonics and operands, with RIP-relative displacements and call/jump
targets outside the function blanked (they move between builds), jumps inside it kept as offsets.
A function of the target whose fingerprint occurs in the named build takes that name.

    import fpmap; names = fpmap.Namer(target_exe, named_exe, named_pdb_dir); names.name(rva)
"""
import struct, hashlib, re, os, pickle, bisect, ctypes, ctypes.wintypes as w
import capstone


class PE:
    def __init__(self, path):
        self.path = path
        b = self.b = open(path, "rb").read()
        pe = struct.unpack_from("<I", b, 0x3C)[0]
        nsec = struct.unpack_from("<H", b, pe + 6)[0]
        opt = pe + 24
        self.base = struct.unpack_from("<Q", b, opt + 24)[0]
        self.size = struct.unpack_from("<I", b, opt + 56)[0]
        dd = opt + 112
        self.dirs = [struct.unpack_from("<II", b, dd + i * 8) for i in range(16)]
        secs = opt + struct.unpack_from("<H", b, pe + 20)[0]
        self.secs = []
        for i in range(nsec):
            o = secs + i * 40
            name = b[o:o + 8].rstrip(b"\0").decode(errors="replace")
            vs, va, rs, ro = struct.unpack_from("<IIII", b, o + 8)
            self.secs.append((name, va, vs, ro, rs))

    def off(self, rva):
        for name, va, vs, ro, rs in self.secs:
            if va <= rva < va + max(vs, rs):
                return rva - va + ro
        return None

    def read(self, rva, n):
        o = self.off(rva)
        return self.b[o:o + n]

    def functions(self):
        """{start: end} of primary functions (fragments folded into their parent), and fragment->parent."""
        rva, size = self.dirs[3]
        o = self.off(rva)
        ents = [struct.unpack_from("<III", self.b, o + i * 12) for i in range(size // 12)]
        parent = {}
        for beg, end, unw in ents:
            u = self.off(unw & ~1)
            if u is None:
                continue
            flags = self.b[u] >> 3
            if flags & 4:  # UNW_FLAG_CHAININFO: a RUNTIME_FUNCTION follows the codes
                ncodes = self.b[u + 2]
                c = u + 4 + ((ncodes + 1) & ~1) * 2
                pbeg = struct.unpack_from("<I", self.b, c)[0]
                parent[beg] = pbeg
        def root(x):
            seen = 0
            while x in parent and seen < 16:
                x = parent[x]; seen += 1
            return x
        funcs = {}
        ranges = []
        for beg, end, unw in ents:
            r = root(beg)
            ranges.append((beg, end, r))
            if r == beg:
                funcs[beg] = end
        ranges.sort()
        return funcs, ranges


_RIP = re.compile(r"\[rip [+-] 0x[0-9a-f]+\]")
_HEX = re.compile(r"0x[0-9a-f]+")


def fingerprint(pe, start, end, md=None):
    md = md or capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
    code = pe.read(start, end - start)
    va = pe.base + start
    toks = []
    calls = []
    for _, size, mn, ops in md.disasm_lite(code, va):
        ops = _RIP.sub("[rip]", ops)
        if mn == "call" or mn.startswith("j") or mn == "loop":
            m = _HEX.fullmatch(ops.strip())
            if m:
                t = int(ops, 16)
                if va <= t < va + (end - start):
                    ops = f"L{t - va:x}"
                else:
                    ops = "EXT"
                    calls.append(t - pe.base)
        toks.append(mn + " " + ops)
    h = hashlib.md5("\n".join(toks).encode()).hexdigest()
    loose = hashlib.md5("\n".join(t.split(" ")[0] for t in toks).encode()).hexdigest()
    return h, loose, len(toks), calls


def base_name(nm):
    return re.sub(r"\+0x[0-9a-f]+$", "", nm)


class SYMBOL_INFOW(ctypes.Structure):
    _fields_ = [("SizeOfStruct", w.ULONG), ("TypeIndex", w.ULONG), ("Reserved", ctypes.c_ulonglong * 2), ("Index", w.ULONG),
                ("Size", w.ULONG), ("ModBase", ctypes.c_ulonglong), ("Flags", w.ULONG), ("Value", ctypes.c_ulonglong),
                ("Address", ctypes.c_ulonglong), ("Register", w.ULONG), ("Scope", w.ULONG), ("Tag", w.ULONG),
                ("NameLen", w.ULONG), ("MaxNameLen", w.ULONG), ("Name", ctypes.c_wchar * 1024)]


def pdb_names(exe, symdir, starts):
    """Names of the functions at `starts` (RVAs) of `exe` from its PDB in `symdir`."""
    d = ctypes.WinDLL("dbghelp", use_last_error=True)
    d.SymInitializeW.argtypes = [w.HANDLE, ctypes.c_wchar_p, w.BOOL]
    d.SymLoadModuleExW.restype = ctypes.c_ulonglong
    d.SymLoadModuleExW.argtypes = [w.HANDLE, w.HANDLE, ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_ulonglong, w.DWORD, ctypes.c_void_p, w.DWORD]
    d.SymFromAddrW.argtypes = [w.HANDLE, ctypes.c_ulonglong, ctypes.POINTER(ctypes.c_ulonglong), ctypes.POINTER(SYMBOL_INFOW)]
    d.SymSetOptions(0x2 | 0x200 | 0x80000)
    h = w.HANDLE(0x7A11)
    assert d.SymInitializeW(h, symdir, False)
    base = 0x140000000
    got = d.SymLoadModuleExW(h, None, exe, None, base, 0, None, 0)
    assert got, ctypes.get_last_error()
    out = {}
    si = SYMBOL_INFOW()
    for s in starts:
        si.SizeOfStruct = 88; si.MaxNameLen = 1023
        disp = ctypes.c_ulonglong()
        if d.SymFromAddrW(h, base + s, ctypes.byref(disp), ctypes.byref(si)):
            out[s] = si.Name if disp.value == 0 else f"{si.Name}+0x{disp.value:x}"
    d.SymCleanup(h)
    return out


class Namer:
    def __init__(self, target_exe, named_exe, named_symdir, cache=None):
        self.t = PE(target_exe)
        self.tfuncs, self.tranges = self.t.functions()
        self.tstarts = [r[0] for r in self.tranges]
        cache = cache or os.path.join(os.path.dirname(os.path.abspath(__file__)), "fpmap-cache.pkl")
        key = (os.path.getsize(named_exe), os.path.getmtime(named_exe))
        table = None
        if os.path.exists(cache):
            c = pickle.load(open(cache, "rb"))
            if c.get("key") == key:
                table = c
        if table is None:
            n = PE(named_exe)
            nfuncs, nranges = n.functions()
            names = pdb_names(named_exe, named_symdir, list(nfuncs))
            md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
            nst = [r[0] for r in nranges]
            def nroot(rva):
                i = bisect.bisect_right(nst, rva) - 1
                return nranges[i][2] if i >= 0 and nranges[i][0] <= rva < nranges[i][1] else None
            exact, loose, graph = {}, {}, []
            for s_, e in nfuncs.items():
                h, l, ln, calls = fingerprint(n, s_, e, md)
                nm = names.get(s_, f"?named+0x{s_:x}")
                exact.setdefault(h, set()).add(nm)
                loose.setdefault((l, ln), set()).add(nm)
                cn = frozenset(base_name(names.get(nroot(c), "")) for c in calls if nroot(c) is not None) - {""}
                graph.append((base_name(nm), cn, ln))
            table = {"key": key, "exact": exact, "loose": loose, "graph": graph, "count": len(nfuncs), "named": len(names)}
            pickle.dump(table, open(cache, "wb"))
        self.exact, self.loose, self.graph = table["exact"], table["loose"], table["graph"]
        self.by_callee = {}
        for i, (nm, cn, ln) in enumerate(self.graph):
            for c in cn:
                self.by_callee.setdefault(c, []).append(i)
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.memo = {}
        self.exact_memo = {}
        self.stats = {"exact": 0, "loose": 0, "graph": 0, "none": 0}

    def func_of(self, rva):
        i = bisect.bisect_right(self.tstarts, rva) - 1
        if i < 0:
            return None
        beg, end, root = self.tranges[i]
        if not (beg <= rva < end):
            return None
        return root

    def exact_name(self, rva):
        f = self.func_of(rva)
        if f is None or f not in self.tfuncs:
            return None
        if f not in self.exact_memo:
            names = self.exact.get(fingerprint(self.t, f, self.tfuncs[f], self.md)[0])
            bn = {base_name(x) for x in names} if names else set()
            self.exact_memo[f] = bn.pop() if len(bn) == 1 else None
        return self.exact_memo[f]

    def by_graph(self, calls, ln):
        """The named function whose direct callees (by name) are most like these, if clearly so."""
        cn = {self.exact_name(c) for c in set(calls)} - {None}
        if len(cn) < 2:
            return None
        votes = {}
        for c in cn:
            ids = self.by_callee.get(c, [])
            if len(ids) > 300:
                continue
            for i in ids:
                votes[i] = votes.get(i, 0) + 1
        best = []
        for i, v in votes.items():
            nm, gcn, gln = self.graph[i]
            cover = v / len(cn)
            size = min(ln, gln) / max(ln, gln, 1)
            best.append((cover * (0.5 + 0.5 * size), cover, nm))
        best.sort(reverse=True)
        if not best or best[0][1] < 0.6:
            return None
        if len(best) > 1 and best[1][0] > 0.8 * best[0][0] and best[1][2] != best[0][2]:
            return None
        return best[0][2], best[0][1]

    def name(self, rva):
        """(function start rva, name, quality) for an address inside the target exe."""
        f = self.func_of(rva)
        if f is None or f not in self.tfuncs:
            return None, f"victory.exe+0x{rva:x}", "none"
        if f in self.memo:
            return self.memo[f]
        h, l, ln, calls = fingerprint(self.t, f, self.tfuncs[f], self.md)
        strip = lambda names: sorted({base_name(x) for x in names})
        if h in self.exact:
            nm, q = " | ".join(strip(self.exact[h])[:3]), "exact"
        else:
            g = self.by_graph(calls, ln)
            if (l, ln) in self.loose and (g is None or g[0] in strip(self.loose[(l, ln)])):
                nm, q = "~" + " | ".join(strip(self.loose[(l, ln)])[:3]), "loose"
            elif g is not None:
                nm, q = f"={g[0]} [callees {g[1]:.0%} alike]", "graph"
            else:
                nm, q = f"victory.exe!fn_{f:x}", "none"
        self.stats[q] += 1
        self.memo[f] = (f, nm, q)
        return self.memo[f]
