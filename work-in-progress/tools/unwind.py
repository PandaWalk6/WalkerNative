"""A fast x64 stack unwinder over a copied stack, from the images' .pdata/.xdata (no dbghelp in the loop).

    u = Unwinder(read)          # read(addr, n) -> bytes or None: memory of the target (code, headers, unwind data)
    u.add_module(base, size)    # each image whose .pdata is to be used
    frames = u.walk(rip, rsp, regs, stack_lo, stack_bytes, depth)

The leaf frame may be anywhere in its function: in the prolog (only the unwind codes already executed are
undone), in an epilog (emulated: add/lea rsp, pops, ret/jmp), or in a function without unwind data (a leaf:
the return address is at [rsp]). Other frames are at return addresses. Chained unwind info is followed.
Each function's parsed codes are cached; a frame costs a dict lookup and a few slices.
Registers are tracked by number (0 rax .. 15 r15) where unwind codes restore them, so frame-pointer frames
(UWOP_SET_FPREG) unwind with the right base.
"""
import struct, bisect


class Unwinder:
    def __init__(self, read):
        self.read = read
        self.mods = []          # (base, end, starts(list), table(bytes))
        self.lo = []
        self.info = {}          # (base, unwind rva) -> parsed info
        self.code = {}          # (addr, n) -> bytes

    def add_module(self, base, size):
        h = self.read(base, 0x1000)
        if not h or h[:2] != b"MZ":
            return False
        pe = struct.unpack_from("<I", h, 0x3C)[0]
        if pe + 0x200 > len(h) or h[pe:pe + 4] != b"PE\0\0":
            return False
        opt = pe + 24
        if struct.unpack_from("<H", h, opt)[0] != 0x20B:
            return False
        rva, sz = struct.unpack_from("<II", h, opt + 112 + 3 * 8)
        if not rva or not sz:
            return False
        tab = self.read(base + rva, sz)
        if not tab:
            return False
        n = len(tab) // 12
        starts = list(struct.unpack_from("<" + "I" * (3 * n), tab))[0::3]
        # (The table is sorted by begin address.)
        i = bisect.bisect_left(self.lo, base)
        self.mods.insert(i, (base, base + size, starts, tab))
        self.lo.insert(i, base)
        return True

    def entry(self, a):
        """(base, begin rva, end rva, unwind rva) of the function holding a, or None."""
        i = bisect.bisect_right(self.lo, a) - 1
        if i < 0:
            return None
        base, end, starts, tab = self.mods[i]
        if a >= end:
            return None
        rva = a - base
        j = bisect.bisect_right(starts, rva) - 1
        if j < 0:
            return None
        b, e, u = struct.unpack_from("<III", tab, j * 12)
        if not (b <= rva < e):
            return None
        return base, b, e, u

    def parse(self, base, urva):
        key = (base, urva)
        p = self.info.get(key)
        if p is not None:
            return p
        hdr = self.read(base + urva, 4)
        if not hdr:
            return None
        vf, prolog, ncodes, fr = hdr
        ver, flags = vf & 7, vf >> 3
        raw = self.read(base + urva + 4, ncodes * 2 + 16) if ncodes else self.read(base + urva + 4, 16)
        if raw is None:
            return None
        ops = []  # (offset, op, info, arg)
        i = 0
        while i < ncodes:
            off, oi = raw[2 * i], raw[2 * i + 1]
            op, info = oi & 15, oi >> 4
            if op == 0:      # PUSH_NONVOL
                ops.append((off, 0, info, 0)); i += 1
            elif op == 1:    # ALLOC_LARGE
                if info == 0:
                    ops.append((off, 1, 0, struct.unpack_from("<H", raw, 2 * i + 2)[0] * 8)); i += 2
                else:
                    ops.append((off, 1, 0, struct.unpack_from("<I", raw, 2 * i + 2)[0])); i += 3
            elif op == 2:    # ALLOC_SMALL
                ops.append((off, 1, 0, info * 8 + 8)); i += 1
            elif op == 3:    # SET_FPREG
                ops.append((off, 3, 0, 0)); i += 1
            elif op == 4:    # SAVE_NONVOL
                ops.append((off, 4, info, struct.unpack_from("<H", raw, 2 * i + 2)[0] * 8)); i += 2
            elif op == 5:    # SAVE_NONVOL_FAR
                ops.append((off, 4, info, struct.unpack_from("<I", raw, 2 * i + 2)[0])); i += 3
            elif op == 6:    # v1: SAVE_XMM; v2: EPILOG
                i += 2
            elif op == 7:    # v1: SAVE_XMM_FAR; v2: spare
                i += 3
            elif op == 8:    # SAVE_XMM128
                i += 2
            elif op == 9:    # SAVE_XMM128_FAR
                i += 3
            elif op == 10:   # PUSH_MACHFRAME
                ops.append((off, 10, info, 0)); i += 1
            else:
                i += 1
        chain = None
        if flags & 4:
            c = 4 + ((ncodes + 1) & ~1) * 2
            craw = self.read(base + urva + c, 12)
            if craw:
                chain = struct.unpack_from("<III", craw)
        p = (prolog, fr & 15, (fr >> 4) * 16, ops, chain)
        self.info[key] = p
        return p

    def code_at(self, a, n):
        key = (a, n)
        c = self.code.get(key)
        if c is None:
            c = self.read(a, n) or b""
            self.code[key] = c
        return c

    def epilog(self, a, regs, rsp, mem):
        """If the code at a is an epilog, emulate it: (return address, new rsp) or None."""
        c = self.code_at(a, 32)
        if not c:
            return None
        i = 0
        # add rsp, imm8 / imm32 ; lea rsp, [reg+disp]
        if c[i:i + 3] == b"\x48\x83\xc4":
            rsp += c[i + 3] if c[i + 3] < 0x80 else c[i + 3] - 256; i += 4
        elif c[i:i + 3] == b"\x48\x81\xc4":
            rsp += struct.unpack_from("<i", c, i + 3)[0]; i += 7
        elif c[i] in (0x48, 0x49) and c[i + 1] == 0x8D and (c[i + 2] & 0x38) == 0x20:
            modrm = c[i + 2]; mod, rm = modrm >> 6, (modrm & 7) | (8 if c[i] == 0x49 else 0)
            if (modrm & 7) == 4:
                return None
            if mod == 1:
                rsp = regs.get(rm, 0) + (c[i + 3] if c[i + 3] < 0x80 else c[i + 3] - 256); i += 4
            elif mod == 2:
                rsp = regs.get(rm, 0) + struct.unpack_from("<i", c, i + 3)[0]; i += 7
            else:
                return None
        pops = []
        while i < len(c):
            b = c[i]
            if 0x58 <= b <= 0x5F:
                pops.append(b - 0x58); i += 1
            elif b == 0x41 and i + 1 < len(c) and 0x58 <= c[i + 1] <= 0x5F:
                pops.append(c[i + 1] - 0x58 + 8); i += 2
            else:
                break
        if i >= len(c):
            return None
        b = c[i]
        is_ret = b == 0xC3 or b == 0xC2 or (b == 0xF3 and i + 1 < len(c) and c[i + 1] == 0xC3)
        is_jmp = b == 0xE9 or b == 0xEB or (b == 0xFF and i + 1 < len(c) and c[i + 1] == 0x25) or \
            (b == 0x48 and i + 2 < len(c) and c[i + 1] == 0xFF and c[i + 2] == 0x25)
        if not (is_ret or is_jmp):
            return None
        if i == 0 and not pops and not is_ret:
            return None  # a lone jump is not an epilog we can tell
        for r in pops:
            v = mem(rsp)
            if v is None:
                return None
            regs[r] = v; rsp += 8
        ra = mem(rsp)
        if ra is None:
            return None
        return ra, rsp + 8

    def walk(self, rip, rsp, regs, lo, stack, depth):
        n = len(stack)

        def mem(a):
            o = a - lo
            if 0 <= o <= n - 8:
                return struct.unpack_from("<Q", stack, o)[0]
            return None

        frames = [rip]
        leaf = True
        for _ in range(depth - 1):
            e = self.entry(rip)
            if e is None:
                # No unwind data: a leaf function (or code we cannot unwind): the return address is at [rsp].
                ra = mem(rsp)
                if ra is None:
                    break
                rsp += 8
            else:
                base, b, end, u = e
                off = rip - base - b
                done = None
                if leaf:
                    p = self.parse(base, u)
                    if p is not None and off >= p[0]:
                        done = self.epilog(rip, regs, rsp, mem)
                if done is not None:
                    ra, rsp = done
                else:
                    urva = u
                    first = True
                    ok = True
                    machine = False
                    while True:
                        p = self.parse(base, urva)
                        if p is None:
                            ok = False; break
                        prolog, freg, foff, ops, chain = p
                        # SET_FPREG: if executed, rsp is the frame register minus its offset.
                        for (o, op, info, arg) in ops:
                            if first and o > off:
                                continue
                            if op == 3:
                                rsp = regs.get(freg, 0) - foff
                                break
                        for (o, op, info, arg) in ops:
                            if first and o > off:
                                continue
                            if op == 0:
                                v = mem(rsp)
                                if v is None:
                                    ok = False; break
                                regs[info] = v; rsp += 8
                            elif op == 1:
                                rsp += arg
                            elif op == 4:
                                v = mem(rsp + arg)
                                if v is not None:
                                    regs[info] = v
                            elif op == 10:
                                ra = mem(rsp + (8 if info else 0))
                                nrsp = mem(rsp + (8 if info else 0) + 24)
                                if ra is None or nrsp is None:
                                    ok = False; break
                                machine = True
                                rsp = nrsp
                                break
                        if not ok or machine or chain is None:
                            break
                        first = False
                        urva = chain[2]
                        if urva & 1:
                            urva = struct.unpack_from("<III", self.read(base + (urva & ~1), 12) or bytes(12))[2]
                    if not ok:
                        break
                    if not machine:
                        ra = mem(rsp)
                        if ra is None:
                            break
                        rsp += 8
            leaf = False
            if ra < 0x10000 or ra >= 0x7FFFFFFFFFFF:
                break
            frames.append(ra)
            regs[4] = rsp
            rip = ra
        return frames
