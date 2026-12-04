# (RT2) Look at a few bottom levels in the dump: header dwords, the box node at the root, the first leaves. Reads only.
import sys, struct, math, importlib.util
spec = importlib.util.spec_from_file_location('lc', 'E:/crash/victory-scarlett-5080-runs/fault-sites/tools/rt/leafcensus.py')
lc = importlib.util.module_from_spec(spec); spec.loader.exec_module(lc)
pages, arenas = lc.load(sys.argv[1]); read = lc.reader(pages, arenas)
shown = 0
for page in sorted(pages):
    for at in range(page, page + lc.PAGE, 256):
        head = read(at, 128)
        if head is None: continue
        d = struct.unpack('<32I', head)
        if d[0] & 0xffff != 6 or not (d[0] >> 16) & 0x8000 or (d[0] >> 16) & 0x100: continue
        if not 0 < d[3] < (1 << 22) or d[13] % 64 or not 64 <= d[13] < (1 << 28): continue
        shown += 1
        print(f'== {at:#x} marks {d[0]>>16:#x} header dwords:', ' '.join(f'{x:08x}' for x in d[:32]))
        print('   bounds', struct.unpack('<6f', head[16:40]))
        for off in (128, 256):
            n = read(at + off, 64)
            if n: print(f'   +{off:#x}', ' '.join(f'{x:08x}' for x in struct.unpack('<16I', n)))
        for i in range(3):
            n = read(at + d[13] + 64 * i, 64)
            if n is None: break
            f = struct.unpack('<15f', n[:60]); w = struct.unpack('<16I', n)
            print(f'   leaf {i} floats', ' '.join(f'{x:.3g}' for x in f), ' dw12', hex(w[12]), 'dw15', hex(w[15]))
        if shown >= int(sys.argv[2]): sys.exit()
