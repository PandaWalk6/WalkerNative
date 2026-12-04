# cbsites.py (engineer U2, item 2 design): every call of the constants pool's alloc+addref (0x144d9f3e0 arena A,
# 0x144e32420 arena B) and of the plain allocs (0x144d9f400 A, 0x144e32440 B) in the title's .text whose alignment
# argument is set by a `mov r8d, imm32` (41 B8 imm32) in the 40 bytes before the call: the site, the immediate and its
# address, and the call's return address. Reads the game's exe only (never writes it).
import struct, sys
EXE = r'E:\crash\game\game_scarlett_master.exe'
TARGETS = {0x144d9f3e0: 'A alloc+addref', 0x144e32420: 'B alloc+addref', 0x144d9f400: 'A alloc', 0x144e32440: 'B alloc'}
data = open(EXE, 'rb').read()
pe = struct.unpack_from('<I', data, 0x3c)[0]
nsec = struct.unpack_from('<H', data, pe + 6)[0]
opt = struct.unpack_from('<H', data, pe + 20)[0]
base = struct.unpack_from('<Q', data, pe + 24 + 24)[0]
sec = pe + 24 + opt
for i in range(nsec):
    name, vsize, va, rsize, raw = struct.unpack_from('<8sIIII', data, sec + 40 * i)
    if name.rstrip(b'\0') == b'.text':
        break
text = data[raw:raw + rsize]
out = []
for off in range(len(text) - 5):
    if text[off] != 0xE8:
        continue
    rel = struct.unpack_from('<i', text, off + 1)[0]
    at = base + va + off
    tgt = at + 5 + rel
    if tgt not in TARGETS:
        continue
    win = text[max(0, off - 40):off]
    k = win.rfind(b'\x41\xb8')
    if k < 0 or k + 6 > len(win):
        imm = None; immat = None
    else:
        imm = struct.unpack_from('<I', win, k + 2)[0]
        immat = at - len(win) + k + 2
    out.append((at, tgt, imm, immat))
for at, tgt, imm, immat in out:
    if imm in (0x10,):
        print(f'call {at:#x} -> {tgt:#x} ({TARGETS[tgt]}), ret {at + 5:#x}, r8d imm {imm:#x} at {immat:#x} (qword {immat & ~7:#x}, straddles 8: {(immat & 7) > 4})')
print('all calls by imm:', {hex(k) if k is not None else None: sum(1 for o in out if o[2] == k) for k in set(o[2] for o in out)})
