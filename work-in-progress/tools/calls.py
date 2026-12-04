import sys, numpy as np, pe
p = pe.PE()
name, va, vsz, raw, rsz, ch = p.secs[0]
t = np.frombuffer(p.m, dtype=np.uint8, count=min(vsz, rsz), offset=raw)
n = len(t) - 5
d = (t[1:n+1].astype(np.int64) | t[2:n+2].astype(np.int64) << 8 | t[3:n+3].astype(np.int64) << 16 | t[4:n+4].astype(np.int64) << 24)
d = np.where(d >= 1 << 31, d - (1 << 32), d)
ip = p.base + va + np.arange(n, dtype=np.int64) + 5
op = t[0:n]
for tg in sys.argv[1:]:
    tg = int(tg, 16)
    idx = np.nonzero(((op == 0xE8) | (op == 0xE9)) & (d + ip == tg))[0]
    print("==", hex(tg))
    for i in idx:
        a = p.base + va + int(i); f = p.func(a)
        print(" ", hex(a), "E8" if op[i] == 0xE8 else "E9", "in", hex(f[0]) if f else "?")
