import struct, sys
b = open(sys.argv[1],'rb').read()
DICT=255
off = 128*9*2 + 256+64+256+64+64 + 512*2 + DICT*(6+16+8+32+2+16+4+32+25+33)
E=[]
for k in range(DICT):
    e = b[off+k*116: off+(k+1)*116]
    E.append(struct.unpack_from('<32h', e, 52))
def wrapd(a,b_):  # 4-bit signed difference, wrapped
    d=(a-b_)&15
    return min(d,16-d)
print('lag-1 mean |diff| of slot k vs k+1 (k=0..16):')
for k in range(0,17):
    m=sum(abs(x[k]-x[k+1]) for x in E[1:])/254
    print(f'  slots {k:2d}-{k+1:2d}: {m:.2f}')
print('lag-4:')
for k in range(0,14):
    m=sum(abs(x[k]-x[k+4]) for x in E[1:])/254
    print(f'  slots {k:2d}-{k+4:2d}: {m:.2f}')
for k in [2,5,47,86,90,231,246]:
    print(k, E[k][:18])
