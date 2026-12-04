"""(Round 18b) Every byte pattern of the ledger's (string literals of `XX`/`??` tokens in victory-gpu's sources) scanned
against game_scarlett_master.exe's executable sections twice: as the file has them, and as the loader leaves them (every
`mov r64, gs:[0x58]` rewritten to `call thunk; nop4`, victory-loader tls.rs). Each must hit exactly once in both, and no
concrete pattern byte may lie on a rewritten call's rel32. Exit status 1 on any failure.

Usage: python ledger_patterns.py [source_dir]   (default: the candidate tree, crates/victory-gpu/src)
r18's generic lock pattern spelled out a TLS load: one hit in the file, none in the loaded image (left out live)."""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pe

SRC = sys.argv[1] if len(sys.argv) > 1 else r"E:\crash\victory-scarlett-5080-runs\candidate-5080-graphics-noback\source\crates\victory-gpu\src"
TOKEN = r"(?:[0-9A-Fa-f]{2}|\?\?)"
LIT = re.compile(r'"(' + TOKEN + r"(?: " + TOKEN + r"){11,})\"")

pats = []
for root, _, files in os.walk(SRC):
    for f in files:
        if not f.endswith(".rs"):
            continue
        path = os.path.join(root, f)
        for n, line in enumerate(open(path, encoding="utf-8", errors="replace"), 1):
            for m in LIT.finditer(line):
                pats.append((os.path.relpath(path, SRC), n, m.group(1)))

p = pe.PE()
SCN_EXEC = 0x20000000
secs = [(va, bytes(p.m[raw:raw + min(vsz, rsz)])) for (name, va, vsz, raw, rsz, ch) in p.secs if ch & SCN_EXEC]

def tls_rewrite(code):
    """The loader's patch() of tls.rs, byte for byte; rel32 bytes set to 0xF4 and their offsets returned."""
    c = bytearray(code)
    rel = set()
    i = 0
    n = len(c)
    while i + 9 <= n:
        rex = c[i + 1]
        reg = ((c[i + 3] >> 3) & 7) | (8 if rex & 4 else 0)
        if c[i] == 0x65 and rex in (0x48, 0x4C) and c[i + 2] == 0x8B and c[i + 3] & 0xC7 == 0x04 and c[i + 4:i + 9] == b"\x25\x58\x00\x00\x00" and reg != 4:
            c[i:i + 9] = b"\xE8\xF4\xF4\xF4\xF4\x0F\x1F\x40\x00"
            rel.update(range(i + 1, i + 5))
            i += 9
        else:
            i += 1
    return bytes(c), rel

loaded = []
total = 0
for va, code in secs:
    c, rel = tls_rewrite(code)
    loaded.append((va, c, rel))
    total += len(rel) // 4

def scan(text_secs, toks):
    rx = re.compile(b"".join(b"." if t == "??" else re.escape(bytes([int(t, 16)])) for t in toks), re.S)
    out = []
    for item in text_secs:
        va, code = item[0], item[1]
        for m in rx.finditer(code):
            out.append((p.base + va + m.start(), item, m.start()))
    return out

fails = 0
print(f"{len(pats)} patterns in {SRC}; {total} TLS loads rewritten in the loaded image")
for path, line, pat in pats:
    toks = pat.split()
    raw = scan(secs, toks)
    ld = scan(loaded, toks)
    shaky = 0
    for at, item, off in ld:
        rel = item[2]
        shaky += sum(1 for k, t in enumerate(toks) if t != "??" and off + k in rel)
    ok = len(raw) == 1 and len(ld) == 1 and shaky == 0
    fails += not ok
    print(f"{'ok  ' if ok else 'FAIL'} {path}:{line}: {len(toks)} bytes, file hits {len(raw)}, loaded hits {len(ld)}"
          f"{' at ' + hex(ld[0][0]) if len(ld) == 1 else ''}{', concrete bytes on a rewritten rel32 ' + str(shaky) if shaky else ''}")
print("all patterns hit once in the file and in the loaded image" if fails == 0 else f"{fails} pattern(s) FAIL")
sys.exit(1 if fails else 0)
