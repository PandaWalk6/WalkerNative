# Who writes GPU-visible memory outside the constants pool (static RE, 2026-11-28)

Target `E:\crash\game\game_scarlett_master.exe` (static base 0x140000000). Evidence: `fault-sites/book.0.bin` (40 frames,
records `what` 9/10; image at 0x7fffae9a0000), the run log `bench-seriess-5080-gameplay-fault-sites/stderr.log`, and
capstone disassembly. Nothing was run. **O** = observed (disassembly or book); **I** = inferred.
Helper scripts used (scratchpad, not in the repo): fast int32 xref (`xr.py`, `xrr.py` for ranges), call-argument
classifier, CLWB scanner. The ledger names this work T10 (arena segments D and E). The constant pool is segment C.

## 0. Short answer

- **Segment E (region 4, cached CPU, GPU read/write)** holds the per-frame dynamic data that is not in the pool: per-draw
  records, skinning matrices, and 24 slab pools of GPU records. Because E is CPU-cached and not coherent, **the game writes
  back the cache line by line with CLWB over the exact range it wrote.** The helper is `0x144e4b670(rcx = ptr, rdx = len)`.
  It is called right after each "top" allocation is filled, and at the end of the frame for the used bottom part of each
  sub-buffer (`0x142678250`). **This is the hook that announces E's uploads.** (O)
- **Segment D (region 3, write-combined, GPU read/write)** needs no flush, so nothing announces its writes. D uploads must
  come from the sub-allocator (`0x140031e30`) or from its cursors. (O for the mechanism, I for completeness.)
- **Descriptor memory (regions A and B, below the 174 MiB buffer)**: each game-written CBV/SRV/UAV record is committed by
  `0x144ecc830(rcx = record, edx = kind)`, which runs CLWB over the record, or uses CopyDescriptorsSimple for samplers. (O)
- **The writes outside the graphics heap (streaming CPU view at 0x1_0000_0000) are not uploads.** 90 % of them are
  `lock inc/dec` reference counts and flag bytes on CPU objects. Those objects share 64 KiB pages with a GPU view the layer
  has taken (177 of 180 written blocks have Alias records). The one real upload there is Bink2Scarlett.dll writing movie
  planes. (O)

## 1. Writers by region (book.0.bin, 40 frames, `what` 9 + 10)

Totals: 19,625 records in the graphics buffer (13,193 in pool C, 6,432 beyond it) and 4,660 outside it.
"VCRT" means VCRUNTIME140 memcpy/memmove/memset, reached through the game thunks 0x145f40560 (memcpy) and 0x145f40580 (memset).
The book does not say which game function called them.

### 1a. Graphics buffer beyond the pool, by 16 MiB of offset from 0x1ba80000 (O)

| offset | records | blocks | top writers (function: records) |
|---|---|---|---|
| +0x2000000 | 40 | 2 | 0x1450ebad0: 40 |
| +0x3000000 | 273 | 7 | 0x145244d50: 187, VCRT: 86 |
| +0x4000000 | 724 | 16 | VCRT ~330, 0x144f13a50: 115, leaf 0x144f4b734: 53, 0x14523c6f0: 49, 0x142bd26f0: 43 |
| +0x5000000 | 1649 | 32 | VCRT ~1100, 0x1435a3b80: 177, 0x144f13a50: 109, 0x142bd26f0: 52, 0x140c4b900: 40 |
| +0x6000000 | 1466 | 27 | VCRT ~1100, 0x1435a3b80: 153, 0x140c4b900: 40, leaf 0x144e31e9b: 29 |
| +0x7000000 | 1644 | 38 | VCRT ~1000, 0x144e333f0: 486, 0x14534dba0: 50, 0x1402a4600: 27 |
| +0x8000000 | 290 | 8 | 0x144e333f0: 260, 0x14534dba0: 30 |
| +0x9000000 | 44 | 3 | 0x145244d50: 40 |
| +0xa000000 | 302 | 12 | 0x145244d50: 289 |

The same records, placed in the sub-buffer layout of section 2. The addresses come from the repeating block pattern in the
book (O). The E base is inferred (I).

| sub-buffer (run addresses) | records | blocks | writers |
|---|---|---|---|
| D 0x1d580000..~0x1fa00000 (entries 4/5, D fixed region, 48-byte slab) | 313 | 9 | 0x145244d50: 187 (slab free links), VCRT: 86, 0x1450ebad0: 40 |
| E entry 0 (1 copy) ..0x20480000 | **0** | 0 | none in 40 frames |
| E entry 1 copy 0 0x20480000..0x21680000 | 1661 | 32 | VCRT: 1069, 0x1435a3b80: 177, 0x144f13a50: 115, leaf 0x144f4b734: 53, 0x14523c6f0: 49, 0x142bd26f0: 43, 0x140c4b900: 40 |
| E entry 1 copy 1 0x21680000..0x22880000 | 1637 | 32 | the same writers (the copies swap every frame) |
| E entry 2, 3 copies of 0x280000, 0x22880000..0x23000000 | 1641 | 33 | VCRT: 1582, 0x1402a4600: 37, leaf 0x144f14845: 17 |
| E entry 3, 3 copies of 0xa00000, 0x23000000..~0x24e00000 (48-byte matrices) | 834 | 24 | 0x144e333f0: 746, 0x14534dba0: 80 |
| E tail ~0x24e00000..0x26880000 (identity matrices + 24 slab pools) | 346 | 15 | 0x145244d50: 329 (slab free links) |

### 1b. Outside the graphics buffer (O)

| range | what it is | records | blocks | top writers |
|---|---|---|---|---|
| 0x1af80000..0x1ba80000 (11 MiB) | descriptor memory, regions A and B of the same reservation | 1059 | 24 | VCRT: 658 (descriptor records copied as bytes), host exe at 0x7ff6009cc45e/464/467: 384 (I: the layer's own Create*View writing records), leaf 0x144fb05b8: 17 (descriptor slot free list) |
| 0x1_0000_0000 + 16 GiB | streaming CPU view (its GPU view is the 0x801 range at 0x5_0000_0000) | 3588 | 180 | 0x144dd1d70: 1342, 0x144e4e3b0: 556, 0x144f38b80: 526, Bink2Scarlett.dll: 310, 0x144dd1ca0: 254, 0x144e9d290: 202, leaf 0x144fb22be: 72, leaf 0x144e9d84f: 53, leaf 0x144e4e0f5: 47, leaf 0x144e9d821: 30 |
| 0x9_48a0_0000 WC arena (0x2404) | write-combined arena | 13 | 2 | leaf 0x145384ff5: 10, VCRT: 3 |

`dll_cb71` in the raw table (mapped at 0x7ff8acc90000) is the cached image `victory-image-cb71456919aada87.dll`. Its export
name is **Bink2Scarlett.dll** (O).

## 2. 0x141e86440: the reservation and its five regions (O)

Signature: `0x141e86440(rcx = size0, rdx = size1, r8 = size2, r9 = size3, [rsp+0x28] = size4)`. The only caller is
0x145c5ff00, which computes the sizes. In this run the reservation is 0x1af80000 + 0xb900000
(log: `protection 0x1, kind 0x42000, flags 0x7`).

1. `XMemVirtualAlloc(0, total, 0x42000 = MEM_RESERVE|RESERVE_PLACEHOLDER, flags 7, PAGE_NOACCESS)`. The base goes to
   `[0x1475df188]`, and size0+size1 goes to `[0x1475df190]`.
2. The placeholder is split with `VirtualFree(.., 0x8002)` four times.
3. Each region is committed with `XMemVirtualAlloc(base, size, 0x20406000, 0x27, protect)`.
4. All pages come from one `XMemAllocatePhysicalPages(0x280, ..)`, and each region gets its own `XMemMapPhysicalPages`.
   The mapping order is 3, 4, 0, 1, 2.
5. Device method +0x428 places one buffer over regions 2+3+4 (size2+size3+size4). The resource goes to `[0x1475df108]`.
   0x140320090 then builds a raw buffer view over it at 0x1475df0e8.

| # | ledger name | size argument (from 0x145c5ff00) | protection | base global | this run | what it is |
|---|---|---|---|---|---|---|
| 0 | A | size0 = align64K((cfg [0x14a94393c] + cfg [0x14a943940]) × incr). `incr` = device vtbl+0x78, which is GetDescriptorHandleIncrementSize(CBV_SRV_UAV) | **0x1004** (cached + 0x1000, I: GPU read-only) | `[0x1475df188]` (reservation base) | 0x1af80000.. | persistent CBV/SRV/UAV descriptor records. Slot allocator 0x14555e340(cfg3c+cfg40), called from grcDevice init 0x142478440. Slot free 0x144fb0580 (writes the free-list link into the freed record). Commit + CLWB 0x144ecc830 |
| 1 | B | size1 = align64K(cfg [0x14a943944] × incr) | **0x1404** (WC + GPU read-only) | none; it is base + size0 (`[0x1475df190]` = size0+size1) | ..0x1ba80000 | more descriptors, CPU write-only (I: transient or shader-visible ring). The descriptor heap 0x145cabb00 spans A+B+C, with ([0x1475df190] + [0x1475df168]) / incr slots |
| 2 | C | size2 = chunk size [0x14a943910] (default 0x40000) × count [0x14a943914] (default 32) | **0x8404** (WC, I: GPU-coherent bit 0x8000) | `[0x1475df140]` = `[0x1475df138]` (copy at `[0x1475df120]`) | 0x1ba80000 + 0x1b00000 (216 × 128 KiB) | the constants/chunk pool (pool-allocator-re.md, ledger F19/F21) |
| 3 | D | size3 = align64K(cfg [0x14a943918]), kept in `[0x1475df170]` | **0x2404** (WC + 0x2000 GPU read/write) | `[0x1475df148]`, copied to `[0x1477aeb08]` by 0x145eb2480 | 0x1d580000.. | sub-buffer entries 4 and 5, D fixed region `[0x1477ae380]`, 48-byte slab `[0x1477ae2f8]` |
| 4 | E | size4 = align64K(cfg [0x14a943920]), kept in `[0x1475df178]` | **0x2004** (cached CPU + GPU read/write) | `[0x1475df150]`, copied to `[0x1477aeb10]` | ..0x26880000 | sub-buffer entries 0–3, identity matrices, the 24 slab pools at `[0x1477ae390]` |

- size3 + size4 = 0x9300000 in this run. The split between them is **not static**: the config struct 0x14a9438c0.. is
  filled through a pointer, so the ledger's dead end still holds.
- Book evidence puts the D/E boundary in [0x1f9d0000, 0x20480000] (I).
- A runtime read of `[0x1475df148/150/170/178]` gives the split exactly. `lockhook.rs` already reads these.
- Teardown 0x142473090 unmaps and frees all five regions (O).

### Who reads each base (xref)

| global | readers |
|---|---|
| `[0x1475df188]`, `[0x1475df190]` | 0x142478440 (descriptor heap 0x145cabb00 over A+B+C), 0x142473090 (teardown) |
| `[0x1475df140]` | pool init (0x142478440 → 0x14247ac20), offset helpers `addr - C base`: 0x144da8e10 (41 callers), 0x14248cbe0, 0x14248cd20, 0x14248d1b0, 0x14248d500, 0x14555e800, 0x144e6cdf0 |
| `[0x1475df148]`, `[0x1475df150]`, `[0x1475df170]`, `[0x1475df178]` | only 0x145eb2480 (copies them to the table `[0x1477aeb08..20]`, called from 0x1419f4df0) and teardown |
| `[0x1477aeb08..20]` | only **0x140cc8170** (the D/E layout, called once from 0x140cba630 with the config at `[[0x14abbeef0]+0x20]+0x4b8`) |

### Layout of D and E: 0x140cc8170 (O)

There are six sub-buffers ("entries"), each kept as N copies that rotate every frame.

| entry | segment | copies (`[0x1477ae280+4e]`) | size of one copy (`[0x1477ae260+4e]`, config KB << 10) | this run (book pattern) | flushed at frame end? | use (callers of the allocator) |
|---|---|---|---|---|---|---|
| 0 | E | 1 | cfg | E base..0x20480000 | no | about 50 bottom-allocation sites. No CPU write seen in 40 frames |
| 1 | E | 2 | cfg | 0x1200000 (copies at 0x20480000, 0x21680000) | yes, bottom part | most dynamic per-draw data: about 110 bottom sites and 22 top sites |
| 2 | E | 3 | cfg | 0x280000 (0x22880000, 0x22b00000, 0x22d80000) | yes | 9 sites. Bulk memcpy, e.g. 0x14022b7a0 (12,000 B) and 0x1400792d0 |
| 3 | E | 3 | cfg rounded to 48 B | 0xa00000 (0x23000000, 0x23a00000, 0x24400000) | yes | **skinning matrices**, 3×4 floats = 0x30 B each. Allocator 0x144e33370 |
| 4 | D | 1 | cfg | – | (WC: none needed) | a few top/bottom sites (0x1435a3b80, 0x144e31d70, 0x1403de930) |
| 5 | D | 2 | cfg | – | (WC) | (no direct sites found) |

Per-entry state:
- `[0x1477ae1d0 + 0x18e + 8k]`: address of copy k.
- `[0x1477ae310 + 8e]`: copy in use this frame.
- `[0x1477ae340 + 8e]`: packed cursor. The low 32 bits are the bytes used from the bottom; the high 32 bits are the top
  boundary, which moves down.
- `[0x1477ae304 + e]` (byte): the copy index.

Every allocation runs `0x140031e30(rcx = size, dl = from_top, r8d = align class (table 0x1462085c0: 0x10..0x40),
r9 = extra alignment, [rsp+0x28] = entry)`. It returns `rax` = the CPU address. The cursor is bumped lock-free with
cmpxchg. When the two ends meet it waits (0x140004b40 / 0x1455db8cc).

Wrappers:
- `0x144e333d0(size, align, a3, entry)`: bottom allocation.
- `0x144e319c0(size, align, entry)`: top allocation.
- `0x144e33370(count, &index)`: count × 0x30 from entry 3; returns the matrix index relative to `[0x1477ae218]`.

Frame flip: `0x1426784b0` (reached from 0x142678480, registered in the stage table near 0x1458a04d0, and from 0x1426786c0).
It moves each entry to its next copy and resets all six cursors to (0, size).

**Frame-end flush** (callback 0x142678250, run as a job: 0x140624cb0 → 0x1450f6bb0, registered from 0x141f04cd0):
`CLWB(base1, lo1)`, `CLWB(base2, lo2)`, `CLWB(base3, lo3)`, `CLWB([0x1477ae390], [0x1477ae398])`.
It covers the bottom halves of entries 1–3 and the slab region. Top allocations are flushed by their own callers.

Other fixed parts:
- D: `[0x1477ae380]` / `[0x1477ae388]` (fixed region), then the 48-byte slab `[0x1477ae2f8]`
  (pool object `[0x148f237c8]`, element 0x30, count = `[0x1477ae300]` / 48).
- E: identity-matrix block `[0x1477ae2e8]` (filled with 1,0,0 / 0,1,0 / 0,0,1 at init) and `[0x1477ae370]`.
- E: 24 slab pools in `[0x1477ae390]` (0x145eb8440 returns it). Init 0x140cc0f80. Element sizes are in table 0x146500890:
  8, 8, 8, 8, 8, 0x60, 8, 0x40, 0x14, 0x20, 0x100, 8, 0x18, 0x304, 0xc, 0x14, 0x390, 0xac, 0x1a0, 0x1c, 0x4c, 0x62c, 8, 0xc.
  Shader-variable hashes are at 0x146500950. Pool objects are at `[0x148f23608 + 8i]`, with +0x10 base, +0x18 packed free head,
  +0x20 element size, and +0 an in-use bitmap.

## 3. The top writers, one by one

| function | segment / entry | what it writes | destination from | length | callers | hook (registers) |
|---|---|---|---|---|---|---|
| **0x144e333f0** (O) | E entry 3 | skinning palette: one transposed 3×4 float matrix (0x30 B: vmovaps r12, +0x10, +0x20) per bone, built from the skeleton's quaternion + translation (+0x1d0 bone count, +0x18 parent data, optional u16 remap at job+0x18). Writes zeros for disabled bones | job struct rcx: +0 skeleton, **+8 dest**, +0x10 mode, +0x18 remap, **+0x20 u16 count**. Dest = 0x144e33370(count) in wrapper 0x144e332b0 | count (from 0x144e33d00) × 0x30 | 0x144e332b0 ← 0x140079d80, 0x144e33280, 0x145117f50 | **0x144e33370 at return**: rax = dest, len = ecx(entry) × 0x30, [rdx] = index. Covers this writer and 0x14534dba0. Also covered by the frame CLWB of entry 3 |
| **0x14534dba0** (O) | E entry 3 | the same matrix build with **vmovntps** (non-temporal) | rdx = dest, r8d = count, r9 = u16 bone list | r8d × 0x30 | 0x140446940, 0x143381650, 0x14534d620 (each calls 0x144e33370 first) | as above |
| **0x145244d50** (O) | D 48-byte slab and E slab pools | **not upload data**: deferred slab free. For each freed slot it clears the bitmap bit and writes the 17-bit free-list link into the slot's first dword (`mov [r14], ebp`, `mov [rbx], ebp`), then cmpxchg on pool+0x18 | pools `[0x148f23608+8i]` (E slab region) and `[0x148f237c8]` (D 48-byte slab). Free lists are double-buffered at 0x148f71f40 / 0x148f23d30 | 4 B per freed slot | 0x1403d0d50, 0x145aabe20 (frame stage) | none needed. A freed slot is dead for the GPU. It is the reason those blocks fault (329 + 187 records) |
| **0x1435a3b80** (O) | E entry 1, top (also 4, 0) | per-drawable 12-byte records `{0, id & 0x7fff, ..}` (stores at r13, r13+4, then r13 += 0xc), plus more tables (`[rbx+rdi]` dwords), each bound by shader-variable hash (e.g. 0xb21642c9) | 0x144e319c0(size, 3/1/4/2, entry 1 or 4). Result kept at r14+0x88 / +0x68 | rsi = (cnt × 3 − 6) × 4, etc. | 0x140013900 (Subrender threads) | **CLWB 0x144e4b670** called three times here with the exact (ptr, len) (at 0x1435a46d2, 0x1435a49db, 0x1435a4a2c) |
| **0x144f13a50** (O) | E entry 1, bottom | ymm copies of 64-byte records (`[rcx+rax]`, +0x20) and dword arrays, plus memcpy (0x144f1414a, 0x144f147f5) and memset | 8 sites of 0x144e333d0 (entry 1; one is entry 0) | per call | none direct (I: virtual or jump table) | allocator, or the frame CLWB of entry 1 |
| **0x142bd26f0** (O) | E entry 1, bottom | an 80-byte (0x50) per-object constant block copied from the object (rcx+0..0x4f). The pointer is stored at obj+0x50 | 0x144e333d0(0x50, 1, 1, entry 1) | 0x50 | 0x142bd26b0 | allocator return: rax, len 0x50 |
| **0x140c4b900** (O) | E entry 1, top | a 0x3cc-byte view/pass constant block (memset 0x10c, 1.0f, ...). One per frame per copy: the last block of each copy | 0x144e319c0(0x3cc, 4, 1) | 0x3cc | 0x140c4b8d0 | **CLWB 0x144e4b670 at 0x140c4bfd3** |
| **0x14523c6f0** (O) | E entry 1, bottom | per item: 0x80 B at base + i×0x80 and 0x40 B in a second array (lights or shadows, I) | 0x144e333d0(1.5 × n × 4, 4, 1, 1) | as allocated | – | allocator, or the frame CLWB |
| leaf 0x144f4b734 (O) | E entry 1 | `vmovups [rdx], xmm0` record stores | (I: caller-provided entry-1 memory) | – | – | frame CLWB |
| 0x1402a4600 + leaf 0x144f14845 (O) | E entry 2 | record fill (memset, 1.0f) | 0x145171220 allocates entry 2 (0x14517131a, 0x145171572) | – | 0x145171220 | frame CLWB of entry 2 |
| 0x144e31d70 (leaf site 0x144e31e9b) (O) | E entry 1 top (also 3, 5, 4) | small records | four 0x144e319c0 calls | – | – | **tail-jumps to CLWB 0x144e4b670** |
| 0x1450ebad0 (O) | D | appends a dword to per-cell index arrays obj+0x28+8i (two copies, 1 MiB apart: 0x1e670000, 0x1e770000) and updates counts in CPU memory | obj fields (I: entry 4 or 5) | 4 B per insert | 0x1450eb750 (8 sites) | none found (WC, no flush). Allocator only |
| VCRT memcpy/memset (O) | E entries 1/2, D, A/B | the bulk bytes. Its callers can't be known from the book. Static ones found: 0x14022b7a0, 0x1400792d0, 0x144f13a50, 0x140229f90 (entry 0) | – | – | – | covered by the CLWB hooks for E. Not covered in D or A/B |
| **0x144dd1d70**, 0x144dd1ca0, 0x144f38b80 (O) | streaming CPU view | `lock dec [obj+0x10]` / `[obj+8]` / `[obj+0x30]`: **Release** of a bound resource and its parent (+0x18). Calls the vtable destructor at zero | rcx = binding, [rcx+0x10] = resource object | 4 B | 0x1400193b0 (×6) and many more | not an upload. Skip |
| **0x144e4e3b0** (O) | streaming CPU view | `lock inc [rbx+0x10]`: **AddRef** when a shader-variable/texture binding is made (0x144da2d90 allocates it) | r9 = resource | 4 B | 0x144e4e170 | not an upload |
| 0x144e9d290, leaves 0x144e9d84f / 0x144e9d821, 0x144fb22be, 0x144e4e0f5 (O) | streaming CPU view | flag bytes (`or [r9+0x9e], 1`; `or [r9+0x31], 0x80`) and `lock inc` | – | 1–4 B | 0x144e9d060 | not an upload |

## 4. Imports and the texture path

DLLs imported (O): xmem.dll, d3d12_xs.dll, xg_xs.dll, XboxBvhBuilder.dll, Bink2Scarlett.dll, amd_fidelityfx_loader_xbox.dll,
chad.dll, xapu.dll, AcpHal.dll, XCRDAPI.dll, GameInput.dll, libHttpClient.GDK.dll, MSVCP140 / VCRUNTIME140 / CRT, WS2_32,
WINHTTP, MFPlat / MFReadWrite, bcrypt, ADVAPI32, and api-ms-win-core-* sets.

| import (IAT slot) | thunk | callers |
|---|---|---|
| xmem!XMemVirtualAlloc (0x146793a58) | 0x145f3fcc0 | 0x141e86440, 0x14193de10, 0x141d6e620, 0x141e1cf60, 0x141e6c110, 0x142216390, 0x142478440, 0x145ba6c10, 0x145eb1fa0 |
| xmem!XMemAllocatePhysicalPages (0x146793a10) | 0x145f3fcd0 | 0x141e6c110, 0x141e86440, 0x1422163d0, 0x145eb2780 |
| xmem!XMemMapPhysicalPages (0x146793a40) | 0x145f3fce0 | 0x141e6c110, 0x141e86440, 0x142216940, 0x142473090 |
| xmem!XMemMapPhysicalPagesScatter (0x146793a48) | 0x145f3fd20 | **0x140f2c470** (streaming mapping executor, F3/F10), 0x140b18dc0 |
| xmem!XMemTransferMemory (0x146793a50) | 0x145f3fd70 | 0x142215fd0 |
| xmem!XMemAlloc / XMemAllocDefault | 0x145f3fd90 / 0x145f3fd40 | 0x141d6bdf0, 0x142474500, 0x145b52510 / 0x144deb540 |
| d3d12_xs!D3D12XboxCreateDevice / D3D12ConfigureVirtualMemoryX | 0x145f3fd80 / 0x145f3fd60 | 0x141e1cf60 (device init). Everything else in D3D goes through vtables |
| xg_xs!XGCreateTextureComputer (0x146793f60) | 0x145f3ff40 | 0x1403441f0, 0x140979c40, 0x1416f7100, **0x145121980** (texture branch of the inner lock 0x145121690, and 0x14555e9e0) |
| xg_xs!XGSuggestSwizzleMode | 0x145f3ff50 | 0x140c4b030, 0x144ecc940 |

How texel data reaches placed-texture memory:

1. **Streamed texture levels**: DirectStorage writes them straight into GPU-only pool pages. They are mapped by 0x140f2c470,
   requested at 0x1401941b0, and published at 0x1443c4bf0 (ledger F11/F24). **No CPU texel writes** (O in earlier
   analyst work; consistent with the book: no game function writes the GPU view).
2. **Movies**: Bink2Scarlett.dll writes the planes (310 records, in streaming-view kind-0 pages). Hook 0x14442f760 (plane
   pointers) and BinkDoFrameAsyncWait (known row of pc-like-memory.md) (O for the writes).
3. **CPU-locked textures**: the inner lock 0x145121690 → 0x145121980 (XG texture computer for the layout. R+8 = row pitch,
   R+0 = pointer, R+0x18 = bytes). The caller then writes tiled texels in place, and unlock is 0x144e8abe0 (a plain Unmap,
   no copy) (I: no XG CopyIntoSubresource call was identified).
   - The XG uses at 0x1403441f0 (vtbl+0x50, results only on the stack), 0x1416f7100 (+0x40) and 0x140979c40 (+0x10) look
     like **layout/tiling queries, not copies** (I).
4. Inline CLWB sites besides the helper (O):
   - 0x144ecc84a: descriptor commit.
   - 0x1450f75f5: resource-file chunk list {+0 virtual count, +1 physical count, +0x18 + 0x18i {addr, size}}. It runs only
     when the CPU and GPU streaming views coincide (`[0x149e1dac0] == [0x149e1dad0]`), so it is off in our setup.
   - 0x14532f140: up to 5 vertex streams of a type-9 mesh, each (ptr at +0x70 + 0x10k, bytes = count u16 +0x38 × stride u16
     +0x3a); called from 0x1402ef0e0.

## 5. Ranked hook list

| # | memory class | hook | registers | what it gives | confidence |
|---|---|---|---|---|---|
| 1 | **E: dynamic per-draw data, skinning palettes, slab records** | **0x144e4b670** (CLWB helper; first instruction `lea rax, [rdx+rcx-1]`, 5 bytes; also reached by jmp from 0x142032892, 0x145cbfd1d, 0x144e31e4c) | entry: **rcx = start, rdx = bytes** | every range the game makes visible to the GPU in E: top allocations right after their fill, and bottom halves + slab region at frame end. 33 call sites | high that the ranges are exact (O). Medium on timing: the frame-end part runs as a job. Whether it runs before or after the submit of lists that read entries 1–3 is not proven, so a first version should also take ranges from the cursors at each submit |
| 1b | the same, cheaper | read `[0x1477ae310 + 8e]` (base), `[0x1477ae340 + 8e]` (lo \| hi << 32) and `[0x1477ae260 + 4e]` (size) for e = 0..5 at each submit | – | dirty = [base, base+lo) ∪ [base+hi, base+size). Exact, no hook. Reset at flip 0x1426784b0 | high (O static). Not run |
| 2 | **skinning matrices** (subset of 1) | 0x144e33370 return | entry ecx = count; return rax = dest, len = count × 0x30 | per-skeleton palette range at allocation time. Writers 0x144e333f0 / 0x14534dba0 fill it next | high (O) |
| 3 | **D (WC) entries 4/5** | 0x140031e30 return (covers all wrappers) | entry: rcx = size, dl = from_top, [rsp+0x28] = entry; return rax = address | allocation ranges, including D, which has no CLWB | medium: allocation is not the moment of writing. D slab and fixed regions are not covered |
| 4 | **descriptors (A/B)** | 0x144ecc830 entry | rcx = record, edx = 0: CBV/SRV/UAV, len = [0x1475e7000]; edx ≠ 0: sampler (CopyDescriptorsSimple to [0x1475e7010] + rcx) | each game-created view record (callers 0x140164ee0, 0x1412b9800, 0x1416475f0, 0x144ecc800, 0x14555eb70, 0x145bdb950) | medium: byte copies of records (VCRT, 658 records) and the layer's own writes bypass it |
| 5 | **vertex/index** | engine lock 0x145121690 return / unlock 0x144e8abe0 (ledger F23); dynamic vertices in pool C via 0x14517a290; 5-stream mesh flush 0x14532f140 | R+0 pointer, R+0x18 bytes, R+0x30 object, R+0x3c mode | buffers written by the CPU | medium (F23: whole-buffer windows) |
| 6 | **textures** | DirectStorage completions (layer already); Bink planes 0x14442f760; texture locks through 0x145121690 → 0x145121980 | R+0 pointer, R+8 pitch | CPU-written texels | low–medium (I) |
| 7 | **other** | none: streaming-view refcount/flag writes (0x144dd1d70, 0x144e4e3b0, 0x144f38b80, ...) and slab free links (0x145244d50, 0x144fb0580) | – | these are not GPU data. The fix is to not trap them: finer granularity, or don't re-guard kind-0 pages for refcount pages | high that they are not uploads (O) |

Open points:
- The D/E split and the entry-0 size in bytes (read the globals at run time).
- Which entries the GPU writes: D and E are GPU read/write, and entry 0 has no CLWB and no CPU writes seen (I: GPU-written
  scratch).
- When the job 0x142678250 runs relative to the last ExecuteCommandLists of the frame.
- Callers of VCRT memcpy into D.
