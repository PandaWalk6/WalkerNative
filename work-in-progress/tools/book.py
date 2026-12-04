"""Decode VICTORY_FAULT_BOOK .bin files: sites of faults/stores into the graphics buffer."""
import struct, sys, glob, collections
sys.path.insert(0, __file__.rsplit("\\", 1)[0])
import pe

GSTART, GLEN = int(sys.argv[1], 16), int(sys.argv[2], 16)
files = sys.argv[3:]
lo, hi = GSTART >> 16, (GSTART + GLEN) >> 16
p = pe.PE()
RUN = 0x7fffae9a0000
def rb(a):
    return a - RUN + p.base if RUN <= a < RUN + 0xb06d000 else 0

sites = collections.Counter()      # (kind, rip) -> count in graphics buffer
other = collections.Counter()
threads = collections.Counter()
frames = 0
for f in files:
    data = open(f, "rb").read()
    for i in range(len(data) // 40):
        at, a, b, c, th, what = struct.unpack_from("<qQQQII", data, 40 * i)
        if what == 0:
            frames += 1
        if what in (9, 10):
            k = "fault" if what == 9 else "store"
            if lo <= b < hi:
                sites[(k, a)] += 1
                threads[th] += 1
            else:
                other[(k, a)] += 1
print("frames", frames, "graphics-buffer site records", sum(sites.values()), "elsewhere", sum(other.values()))
print("threads", threads.most_common(8))
byfunc = collections.Counter()
for (k, a), n in sites.items():
    fn = p.func(rb(a)) if rb(a) else None
    byfunc[(fn[0] if fn else 0)] += n
print("\n== top functions writing the graphics buffer ==")
for fa, n in byfunc.most_common(25):
    print(hex(fa), n)
print("\n== top sites ==")
for (k, a), n in sites.most_common(40):
    ins = p.dis(rb(a), rb(a) + 16) if rb(a) else []
    t = f"{ins[0].mnemonic} {ins[0].op_str}" if ins else "?"
    fn = p.func(rb(a)) if rb(a) else None
    print(k, hex(rb(a) or a), n, "in", hex(fn[0]) if fn else "?", "|", t)
print("\n== top sites elsewhere ==")
for (k, a), n in other.most_common(15):
    fn = p.func(rb(a)) if rb(a) else None
    print(k, hex(rb(a) or a), n, "in", hex(fn[0]) if fn else "?")
