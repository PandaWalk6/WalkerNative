"""(Engineer RT1, rays stage 2, W10) A census of the leaf triangles of the title's bottom-level ray-tracing structures
in a dump of our arenas of title memory by address (VICTORY_MEMORY_DUMP=<folder>, then a file `go` in it: the run
writes pages.txt and arena-<n>.bin there; memory.rs `mod dump`). Idea: Prometheus 0.6-exp1 `VICTORY_HWRT_SHAPES`
(hwrt\\shapes.rs: their census found 21 % of leaf triangles degenerate [their text]); written anew, offline.

    python -I leafcensus.py <dump folder> [--most N]

Structures are found by their header at a 256-byte boundary of a held page: dword 0 version 6 in the low half and
the bottom-level mark 0x8000 in the high (0x100 = still packed: skipped), dword 3 the leaves, dwords 4-9 the bounds,
dword 13 the leaves' byte offset (each leaf a 64-byte triangle node: five vertices of three floats, dword 12 bit 7 =
a second triangle). Triangle 0 uses vertices 0,1,2, triangle 1 vertices 1,3,2 (bvh.rs TRIANGLE_VERTICES).
Per structure kind (rehydrated static 0x2 / built), counts: triangles, not finite, no area, a vertex at the origin
while the origin is outside the bounds, a vertex outside the bounds by more than a quarter of their size and 1 m,
an edge longer than the bounds' diagonal plus 1 m. A structure whose pages are not all in the dump is left out.
Reads only.
"""
import math
import os
import struct
import sys

PAGE = 1 << 16
ARENA = 64 << 20


def load(folder):
    pages = {}
    for line in open(os.path.join(folder, 'pages.txt'), encoding='utf-8'):
        parts = line.split()
        if len(parts) == 3 and parts[0].startswith('0x'):
            pages[int(parts[0], 16)] = (int(parts[1]), int(parts[2], 16))
    arenas = {}
    for name in os.listdir(folder):
        if name.startswith('arena-') and name.endswith('.bin'):
            arenas[int(name[6:-4])] = open(os.path.join(folder, name), 'rb').read()
    return pages, arenas


def reader(pages, arenas):
    def read(at, n):
        out = bytearray()
        while n > 0:
            page = at & ~(PAGE - 1)
            where = pages.get(page)
            if where is None or where[0] not in arenas:
                return None
            off = where[1] + (at - page)
            take = min(n, PAGE - (at - page))
            out += arenas[where[0]][off:off + take]
            at += take
            n -= take
        return bytes(out)
    return read


def main():
    folder = sys.argv[1]
    most = int(sys.argv[sys.argv.index('--most') + 1]) if '--most' in sys.argv else 1 << 30
    pages, arenas = load(folder)
    read = reader(pages, arenas)
    kinds = {}
    seen = 0
    skipped = 0
    for page in sorted(pages):
        for at in range(page, page + PAGE, 256):
            head = read(at, 64)
            if head is None:
                continue
            d = struct.unpack('<16I', head)
            version, marks = d[0] & 0xffff, d[0] >> 16
            if version != 6 or not marks & 0x8000 or marks & 0x100:
                continue
            leaves, elements = d[3], d[13]
            if not 0 < leaves < (1 << 22) or elements % 64 or not 64 <= elements < (1 << 28):
                continue
            lo = struct.unpack('<3f', head[16:28])
            hi = struct.unpack('<3f', head[28:40])
            if not all(math.isfinite(v) for v in lo + hi) or any(h < l for l, h in zip(lo, hi)):
                continue
            body = read(at + elements, leaves * 64)
            if body is None:
                skipped += 1
                continue
            seen += 1
            if seen > most:
                break
            kind = 'rehydrated' if marks & 0x2 else 'built'
            k = kinds.setdefault(kind, dict(structures=0, triangles=0, not_finite=0, no_area=0, origin=0, outside=0,
                                            long_edge=0, any_bad=0))
            k['structures'] += 1
            size = [h - l for l, h in zip(lo, hi)]
            diag = math.sqrt(sum(s * s for s in size))
            slack = [max(s / 4, 1.0) for s in size]
            origin_inside = all(l <= 0 <= h for l, h in zip(lo, hi))
            for n in range(leaves):
                node = body[n * 64:(n + 1) * 64]
                v = struct.unpack('<15f', node[:60])
                w12 = struct.unpack('<I', node[48:52])[0]
                verts = [v[i * 3:i * 3 + 3] for i in range(5)]
                tris = [(0, 1, 2)] + ([(1, 3, 2)] if w12 & 0x80 else [])
                for t in tris:
                    p = [verts[i] for i in t]
                    k['triangles'] += 1
                    bad = False
                    if not all(math.isfinite(c) for q in p for c in q):
                        k['not_finite'] += 1
                        k['any_bad'] += 1
                        continue
                    e1 = [p[1][i] - p[0][i] for i in range(3)]
                    e2 = [p[2][i] - p[0][i] for i in range(3)]
                    cr = (e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0])
                    if cr == (0.0, 0.0, 0.0):
                        k['no_area'] += 1
                        bad = True
                    if not origin_inside and any(q == (0.0, 0.0, 0.0) for q in p):
                        k['origin'] += 1
                        bad = True
                    if any(q[i] < lo[i] - slack[i] or q[i] > hi[i] + slack[i] for q in p for i in range(3)):
                        k['outside'] += 1
                        bad = True
                    for a, b in ((0, 1), (1, 2), (2, 0)):
                        if math.dist(p[a], p[b]) > diag + 1.0:
                            k['long_edge'] += 1
                            bad = True
                            break
                    k['any_bad'] += bad
        if seen > most:
            break
    print(f'{folder}: {len(pages)} pages in {len(arenas)} arenas; {seen} bottom levels read, {skipped} with pages not in the dump')
    for kind, k in kinds.items():
        t = max(k['triangles'], 1)
        share = lambda x: f"{k[x]} ({100.0 * k[x] / t:.2f} %)"
        print(f"  {kind}: {k['structures']} structures, {k['triangles']} triangles; not finite {share('not_finite')}, "
              f"no area {share('no_area')}, a vertex at the origin {share('origin')}, outside the bounds "
              f"{share('outside')}, an edge past the diagonal {share('long_edge')}; any of these {share('any_bad')}")


if __name__ == '__main__':
    main()
