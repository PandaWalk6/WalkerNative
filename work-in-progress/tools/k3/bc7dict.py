import struct, sys, collections
b = open(sys.argv[1],'rb').read()
MODELS,BUCKETS,DICT=128,9,255
off = MODELS*BUCKETS*2 + 256+64+256+64+64 + 512*2 + DICT*(6+16+8+32+2+16+4+32+25+33)
ent = 116
assert off + DICT*ent == len(b), (off+DICT*ent, len(b))
w_eq = 0; s16_nz=0; set1_nz=0; anchor_ok_true=0; anchor_ok_ours=0; last_ours_zero=0
bitsc = collections.Counter(); slot0 = collections.Counter()
for k in range(DICT):
    e = b[off+k*ent: off+(k+1)*ent]
    ctrl = struct.unpack_from('<H', e, 0)[0]
    bits = e[50], e[51]
    u = struct.unpack_from('<32h', e, 52)
    bitsc[bits]+=1
    slot0[u[0]]+=1
    if u[0] == bits[0] | bits[1]<<8: w_eq += 1
    if any(u[16:]): set1_nz += 1
    true_set0 = u[0:16]; ours_set0 = u[1:17]
    if 0 <= true_set0[0] < (1<<(bits[0]-1)): anchor_ok_true += 1
    if 0 <= ours_set0[0] < (1<<(bits[0]-1)): anchor_ok_ours += 1
    if ours_set0[15] == 0: last_ours_zero += 1
    mx = max(true_set0); mn=min(true_set0)
    if k < 6: print(k, hex(ctrl), 'mode', ctrl&7, 'subsets', (ctrl&0xff)>>6, 'bits', bits, 'u', u)
    if mx >= (1<<bits[0]) or mn < 0: print('out of range', k, bits, true_set0)
print('bits', bitsc)
print('slot0 == widths', w_eq, 'of', DICT)
print('slot0 values', sorted(slot0.items())[:20])
print('entries with nonzero set-1 slots 16..31:', set1_nz)
print('anchor ok (slot0 as pixel0):', anchor_ok_true, ' anchor ok (slot1 as pixel0, ours):', anchor_ok_ours)
print('ours: pixel 15 = slot 16 == 0 in', last_ours_zero)
