"""Tiny PE reader + capstone helpers for game_scarlett_master.exe."""
import struct, bisect, mmap, capstone

EXE = r"E:\crash\game\game_scarlett_master.exe"


class PE:
    def __init__(self, path=EXE):
        f = open(path, "rb")
        self.m = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
        m = self.m
        e = struct.unpack_from("<I", m, 0x3C)[0]
        nsec = struct.unpack_from("<H", m, e + 6)[0]
        optsz = struct.unpack_from("<H", m, e + 20)[0]
        opt = e + 24
        self.base = struct.unpack_from("<Q", m, opt + 24)[0]
        dd = opt + 112
        self.dirs = [struct.unpack_from("<II", m, dd + 8 * i) for i in range(16)]
        self.secs = []
        s = opt + optsz
        for i in range(nsec):
            name = m[s : s + 8].rstrip(b"\0").decode()
            vsz, va, rsz, raw = struct.unpack_from("<IIII", m, s + 8)
            ch = struct.unpack_from("<I", m, s + 36)[0]
            self.secs.append((name, va, vsz, raw, rsz, ch))
            s += 40
        # .pdata
        va, sz = self.dirs[3]
        off = self.off(self.base + va)
        n = sz // 12
        self.funcs = []
        for i in range(n):
            b, en, u = struct.unpack_from("<III", m, off + 12 * i)
            if b:
                self.funcs.append((b, en, u))
        self.funcs.sort()
        self.starts = [f[0] for f in self.funcs]
        self.md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
        self.md.detail = False

    def off(self, addr):
        rva = addr - self.base
        for name, va, vsz, raw, rsz, ch in self.secs:
            if va <= rva < va + max(vsz, rsz):
                if rva - va >= rsz:
                    return None
                return raw + rva - va
        return None

    def read(self, addr, n):
        o = self.off(addr)
        return bytes(self.m[o : o + n]) if o is not None else b""

    def func(self, addr):
        """(start, end) of the pdata function holding addr (chained unwind followed back)."""
        rva = addr - self.base
        i = bisect.bisect_right(self.starts, rva) - 1
        if i < 0:
            return None
        b, en, u = self.funcs[i]
        if not (b <= rva < en):
            return None
        # follow chained unwind info to the primary entry
        while True:
            uo = self.off(self.base + (u & ~1))
            if uo is None:
                break
            ver_flags = self.m[uo]
            flags = ver_flags >> 3
            if not (flags & 4):  # UNW_FLAG_CHAININFO
                break
            cnt = self.m[uo + 2]
            co = uo + 4 + 2 * ((cnt + 1) & ~1)
            b2, en2, u2 = struct.unpack_from("<III", self.m, co)
            b, u = b2, u2
            # extend: primary start
        return self.base + b, self.base + en

    def dis(self, start, end):
        return list(self.md.disasm(self.read(start, end - start), start))

    def u32(self, addr):
        return struct.unpack("<I", self.read(addr, 4))[0]

    def u64(self, addr):
        return struct.unpack("<Q", self.read(addr, 8))[0]
