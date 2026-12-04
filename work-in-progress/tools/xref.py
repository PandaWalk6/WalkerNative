"""Find rip-relative references to target addresses in .text (vectorised)."""
import sys, numpy as np, pe
p = pe.PE()
name, va, vsz, raw, rsz, ch = p.secs[0]
text = np.frombuffer(p.m, dtype=np.uint8, count=min(vsz, rsz), offset=raw)
d32 = text[: len(text) - 3 & ~0].copy()
n = len(text) - 4
disp = (text[0:n].astype(np.int64) | text[1:n+1].astype(np.int64) << 8 | text[2:n+2].astype(np.int64) << 16 | text[3:n+3].astype(np.int64) << 24)
disp = np.where(disp >= 1 << 31, disp - (1 << 32), disp)
ip = p.base + va + np.arange(n, dtype=np.int64) + 4
for t in sys.argv[1:]:
    t = int(t, 16)
    hits = []
    for k in range(0, 5):  # trailing immediate bytes
        idx = np.nonzero(disp + ip + k == t)[0]
        for i in idx:
            a = p.base + va + int(i)
            # find instruction start: try back 2..10 bytes
            for back in range(2, 11):
                s = a - back
                ins = p.dis(s, s + 16)
                if ins and ins[0].address == s and ins[0].size == back + 4 + k and 'rip' in ins[0].op_str:
                    f = p.func(s)
                    hits.append((s, f"{ins[0].mnemonic} {ins[0].op_str}", hex(f[0]) if f else '?'))
                    break
    print('==', hex(t), len(hits))
    for s, txt, f in sorted(set(hits)):
        print(hex(s), f, txt)
