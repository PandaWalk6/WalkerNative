# dis.py <start_va> <end_va> [...more pairs] (engineer U2): disassembles the game exe's .text between static VAs
# (capstone). Reads the exe only.
import struct, sys
import capstone
EXE = r'E:\crash\game\game_scarlett_master.exe'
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
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
args = [int(a, 16) for a in sys.argv[1:]]
for a, b in zip(args[::2], args[1::2]):
    off = raw + (a - base - va)
    print(f'--- {a:#x}..{b:#x}')
    for ins in md.disasm(data[off:off + (b - a)], a):
        print(f'{ins.address:#x}: {ins.mnemonic} {ins.op_str}')
