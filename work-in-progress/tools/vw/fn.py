# fn.py <va> [...] (engineer U3): for each static VA of the game exe, the function that contains it (by .pdata) and
# its disassembly from the start to a little past the VA (capstone). Reads the exe only.
#   python -I fn.py 0x1420bb932 [--all]   (--all: the whole function)
import struct, sys
import capstone
EXE = r'E:\crash\game\game_scarlett_master.exe'
data = open(EXE, 'rb').read()
pe = struct.unpack_from('<I', data, 0x3c)[0]
nsec = struct.unpack_from('<H', data, pe + 6)[0]
opt = struct.unpack_from('<H', data, pe + 20)[0]
base = struct.unpack_from('<Q', data, pe + 24 + 24)[0]
secs = []
sec = pe + 24 + opt
for i in range(nsec):
    name, vsize, va, rsize, raw = struct.unpack_from('<8sIIII', data, sec + 40 * i)
    secs.append((name.rstrip(b'\0'), va, vsize, raw, rsize))
def off_of(rva):
    for n, va, vs, raw, rs in secs:
        if va <= rva < va + max(vs, rs):
            return raw + rva - va
    return None
# exception directory = data directory 3
dd = pe + 24 + 112 + 3 * 8
pva, psz = struct.unpack_from('<II', data, dd)
po = off_of(pva)
funcs = [struct.unpack_from('<III', data, po + 12 * k) for k in range(psz // 12)]
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
whole = '--all' in sys.argv
for a in [int(x, 16) for x in sys.argv[1:] if x != '--all']:
    rva = a - base
    hit = [f for f in funcs if f[0] <= rva < f[1]]
    if not hit:
        print(f'=== {a:#x}: no .pdata entry'); continue
    b, e, u = hit[0]
    # chained unwind info: walk to the primary entry
    uo = off_of(u & ~1 if u & 1 == 0 else u)
    flags = data[uo] >> 3 if uo is not None else 0
    while uo is not None and flags & 4:
        ncodes = data[uo + 2]
        ch = uo + 4 + ((ncodes + 1) & ~1) * 2
        b, e, u = struct.unpack_from('<III', data, ch)
        uo = off_of(u); flags = data[uo] >> 3
    start, end = base + b, base + e
    print(f'=== {a:#x}: function {start:#x}..{end:#x}')
    stop = end if whole else min(end, a + 0x30)
    o = off_of(start - base)
    for ins in md.disasm(data[o:o + (stop - start)], start):
        mark = '  <==' if ins.address == a else ''
        print(f'{ins.address:#x}: {ins.mnemonic} {ins.op_str}{mark}')
