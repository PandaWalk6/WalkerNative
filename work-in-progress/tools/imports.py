import pe, struct, sys
p = pe.PE()
va, sz = p.dirs[1]
o = p.off(p.base + va)
slots = {}
while True:
    ilt, ts, fc, name, iat = struct.unpack_from("<IIIII", p.m, o)
    if not name: break
    dll = p.read(p.base + name, 64).split(b"\0")[0].decode()
    t = ilt or iat; i = 0
    while True:
        e = p.u64(p.base + t + 8 * i)
        if not e: break
        nm = f"#{e & 0xffff}" if e >> 63 else p.read(p.base + (e & 0x7fffffff) + 2, 80).split(b"\0")[0].decode()
        slots[p.base + iat + 8 * i] = f"{dll}!{nm}"; i += 1
    o += 20
for a in sys.argv[1:]:
    print(a, slots.get(int(a, 16)))
