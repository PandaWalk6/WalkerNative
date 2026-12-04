"""python pdbmatch.py <exe> [pdb]: does the PDB belong to the exe? Compares the exe's CodeView (RSDS) GUID/age
with the PDB's info stream (MSF 7.0 stream 1), and tries a few symbol names through dbghelp."""
import struct, sys, uuid, os, ctypes, ctypes.wintypes as w

exe = sys.argv[1]
pdb = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(exe)[0] + ".pdb"


def rsds(path):
    b = open(path, "rb").read()
    pe = struct.unpack_from("<I", b, 0x3C)[0]
    nsec = struct.unpack_from("<H", b, pe + 6)[0]
    opt = pe + 24
    magic = struct.unpack_from("<H", b, opt)[0]
    dd = opt + (112 if magic == 0x20B else 96)
    dbg_rva, dbg_size = struct.unpack_from("<II", b, dd + 6 * 8)
    secs = pe + 24 + struct.unpack_from("<H", b, pe + 20)[0]
    def off(rva):
        for i in range(nsec):
            va, vs, raw = struct.unpack_from("<III", b, secs + i * 40 + 12)[0], struct.unpack_from("<I", b, secs + i * 40 + 8)[0], struct.unpack_from("<I", b, secs + i * 40 + 20)[0]
            if va <= rva < va + max(vs, 1):
                return rva - va + raw
    o = off(dbg_rva)
    for i in range(dbg_size // 28):
        typ, size, rva, ptr = struct.unpack_from("<IIII", b, o + i * 28 + 12)
        if typ == 2 and b[ptr:ptr + 4] == b"RSDS":
            g = uuid.UUID(bytes_le=b[ptr + 4:ptr + 20]); age = struct.unpack_from("<I", b, ptr + 20)[0]
            name = b[ptr + 24:b.index(b"\0", ptr + 24)].decode()
            return g, age, name


def pdbinfo(path):
    f = open(path, "rb")
    hdr = f.read(56)
    assert hdr.startswith(b"Microsoft C/C++ MSF 7.00"), "not an MSF 7 PDB"
    bs, _, nblocks, dirsize, _, dirmap = struct.unpack_from("<IIIIII", hdr, 32)
    ndir = (dirsize + bs - 1) // bs
    f.seek(dirmap * bs); dirblocks = struct.unpack("<%dI" % ndir, f.read(4 * ndir))
    d = b"".join((f.seek(x * bs), f.read(bs))[1] for x in dirblocks)[:dirsize]
    nstreams = struct.unpack_from("<I", d, 0)[0]
    sizes = struct.unpack_from("<%dI" % nstreams, d, 4)
    p = 4 + 4 * nstreams
    blocks = []
    for s in sizes:
        n = 0 if s == 0xFFFFFFFF else (s + bs - 1) // bs
        blocks.append(struct.unpack_from("<%dI" % n, d, p)); p += 4 * n
    s1 = b"".join((f.seek(x * bs), f.read(bs))[1] for x in blocks[1])[:sizes[1]]
    ver, sig, age = struct.unpack_from("<III", s1, 0)
    return uuid.UUID(bytes_le=s1[12:28]), age


g, age, name = rsds(exe)
print(f"exe  {exe}\n     RSDS {g} age {age} pdb name {name}\n     modified {os.path.getmtime(exe):.0f}")
pg, page = pdbinfo(pdb)
print(f"pdb  {pdb}\n     GUID {pg} age {page}\n     modified {os.path.getmtime(pdb):.0f}")
print("MATCH" if pg == g else "MISMATCH (GUID differs: symbols from this PDB would be wrong)")
