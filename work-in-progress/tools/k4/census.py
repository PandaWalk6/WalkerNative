# K4: read k4-spill/off.txt and on.txt (victory translate --list, VICTORY_LANE_CENSUS=1, SPILL_LANES off/on):
# which programs' translations change, by family; and the lane writes unspill leaves, by stage.
#   python census.py [dir]
import sys, re, collections
D = sys.argv[1] if len(sys.argv) > 1 else 'E:/crash/victory-scarlett-5080-runs/k4-spill'
def read(f):
    em, census, other = {}, {}, collections.Counter()
    for l in open(f, encoding='utf-8', errors='replace'):
        l = l.rstrip('\n')
        m = re.match(r'(.*?#([0-9a-f]{16}) ~[0-9a-f]{8})\s+(\w+)\s+(emitted|validated|pipeline created)\s*([0-9a-f]{16})?$', l)
        if m and m.group(5):
            em[(m.group(1), m.group(3))] = m.group(5); continue
        m = re.match(r'(.*?#([0-9a-f]{16}) ~[0-9a-f]{8})\s+(\w+)\s+LANE-CENSUS writelanes (\d+) reads-of-written (\d+) vgprs (\d+)', l)
        if m:
            census[(m.group(1), m.group(3))] = (int(m.group(4)), int(m.group(5)), int(m.group(6))); continue
        m = re.match(r'(.*?#[0-9a-f]{16} ~[0-9a-f]{8})\s+(.*)$', l)
        if m: other[m.group(2)[:90]] += 1
    return em, census, other
FAM = [('water', r'water'), ('volumetric', r'olumetric|fog'), ('shadow', r'hadow'), ('lighting', r'ight|Tiled|Cluster|irradiance|GI|Reflect'),
       ('ped/skin', r'Ped|Skin|hair|Hair'), ('terrain', r'errain'), ('decal', r'ecal'), ('ptfx/particles', r'ptfx|article'),
       ('raytracing', r'ay|BVH|Bvh'), ('post/upscale', r'FFX|TAA|Bloom|DOF|Tonemap|Upscal|FSR|post'), ('vegetation', r'ree|rass|oliage')]
def family(label):
    name = label.split(' ', 1)[1] if ' ' in label else label
    for f, rx in FAM:
        if re.search(rx, name): return f
    return 'other'
def short(label):
    m = re.search(r' (\S+) #', label); return m.group(1) if m else label
off, coff, ooff = read(D + '/off.txt')
on, con, oon = read(D + '/on.txt')
print('emitted off', len(off), 'on', len(on), '; census lines', len(coff))
st = collections.Counter(k[1] for k in coff)
print('programs with lane writes left after unspill, by stage:', dict(st))
changed = [k for k in off if k in on and off[k] != on[k]]
gone = [k for k in off if k not in on]; new = [k for k in on if k not in off]
print('translations that change with VICTORY_SPILL_LANES=1:', len(changed), '; emitted only off:', len(gone), '; only on:', len(new))
by = collections.defaultdict(list)
for k in changed: by[(family(k[0]), k[1])].append(short(k[0]))
for (f, s), names in sorted(by.items(), key=lambda x: -len(x[1])):
    c = collections.Counter(names)
    print('  %-16s %-3s %4d  %s' % (f, s, len(names), ', '.join('%s x%d' % (n, c[n]) if c[n] > 1 else n for n in sorted(c)[:12]) + (' ...' if len(c) > 12 else '')))
nochange = [k for k in coff if k in off and k in on and off[k] == on[k]]
print('programs with lane writes left whose translation does not change:', len(nochange))
for k in nochange[:15]: print('   ', short(k[0]), k[1], coff[k])
print('other outcomes (off):'); [print('  %5d %s' % (n, t)) for t, n in ooff.most_common(12)]
