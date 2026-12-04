# The untold writers in the streaming views (static RE, 2026-11-28)

Target: `E:\crash\game\game_scarlett_master.exe` (static base 0x140000000) and `E:\crash\Bink2Scarlett.dll` (static base
0x180000000). Run evidence: `bench-seriess-5080-gameplay-told-verify\stderr.log`, last views line, 20:57:59, 82 frames.
Nothing was run and no source was changed.

- **O** = observed: in the disassembly, the run log, or the layer's source.
- **I** = inferred.

Scripts are in the scratchpad, not in the repo:
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\vw\`
(`d.py`, `ctx.py`, `bink2.py`, `jt.py`, `pat.py`, `scan.py`).

## 0. Short answer

1. **"Outside the title" 0x987cc365 / 0x987cc379 / ... is Bink2Scarlett.dll (O).**
   - The meter keeps only the low 32 bits of a writer's RIP when it lies outside the title (`ledger.rs:1453`,
     `rip as u64 & 0xffff_ffff`; printed by `told.rs` `writer_name`).
   - Bink2Scarlett was mapped at **0x7ff8_987b_0000** (log line 8: `image mapped base=0x7ff8987b0000 ...
     victory-image-cb71456919aada87.dll`; the export name is `Bink2Scarlett.dll`).
   - 0x987cc365 − 0x987b0000 = **RVA 0x1c365**. RVA 0x1c360 is a leaf that copies an 8-row × 16-byte block
     (`vmovdqu` load, then store). Its 8 stores are at 0x1c365, 379, 38b, 399, 3ad, 3c1, 3dd and 3e7. Those are
     exactly the 8 "outside the title" writers in the log, and their counts are equal. This is Bink's motion-compensation
     block copy into a movie **plane**.
   - So it is **not generated code** and not the WC arena (0x9_48a0_0000..0x9_9870_0000). It is not a layer thunk either.
   - Side effect: in the views meter, "title write faults …, **ours** 312.0" counts every writer outside the title. In this
     run those are Bink's faults (311.9 outside the title), not the layer's own writes.
2. **Every title writer on the list is CPU bookkeeping on C++ objects** (O for the code; I for "the GPU never reads it").
   The objects live in the **virtual** chunks of streamed RAGE resources. What they write:
   - reference counts of a bound texture-like object and its owner;
   - "drawn" and "in use" flag bits on drawables and models;
   - load-time placement: vtable, page map and pointer fixups;
   - unload-time pointer clears.
   None writes vertex, index, texel or constant bytes.
3. **Per frame, the 42.1 untold blocks split as follows.**
   - **About 38.6 (92 %) are metadata only.** Of them, 31.4 are steady per-frame refcounts and flags, about 0.8 is
     load-time placement, and 6.5 is the unnamed rest (bookkeeping families, I).
   - **About 3.5 (8 %) are GPU data: Bink planes.** The existing told-after hook (0x14532f140) already tells them. They
     show as missed because the async decode writes the next plane set before that set's flush tell arrives (I).
   - **Untold GPU-relevant title writes: 0** in this run.
4. **What a pure-metadata page needs: an allocation-time class for each 4 KiB slot (section 3).**
   - Map time cannot give it. Every small-chunk page is mapped "both views" (kind 0) when its first slot is taken, and the
     page table keeps no per-slot class.
   - The allocator 0x14014c640 knows the class (`i < VirtualCount`).
   - **H-V1** is one 7-byte patch at 0x14014c800 that hands the layer the resource map: every chunk with its address,
     size and virtual/physical class.
   - With it, a fault in a virtual slot is metadata by construction. The CPU-view alias guard can then skip virtual slots.
     4 KiB protection on section views works in this build (O: the run's self-test line).
   - The run's "4096 of 4096 fault pages lie in a copy's span" shows why 4 KiB arming by **copy span** cannot help: the
     windows cover the virtual slots too. Only a classification by **slot** can.

## 1. The writers, one by one

`/fr` = untold (missed) 64 KiB blocks a frame in the last window, where this writer was the block's last fault (1470/82
and so on). `faults/fr` = CPU-view faults a frame from the same line.

| writer (image offset) | function | the store (O) | object and field | when | GPU-relevant? | /fr | faults/fr |
|---|---|---|---|---|---|---|---|
| **+0x4dd1d87** | 0x144dd1d70 `Release(binding)`, leaf-like, >100 callers (e.g. 0x1400193b0 ×16, 0x141071510 ×17, 0x142068210 ×17) | `lock dec dword [R+0x10]`, then `lock dec [P+0x10]` with P = `[R+0x18]` (site 0x144dd1d92); at 0 calls `[[R]](R, 1)` | **R = `[binding+0x10]`**: C++ object, vtable at +0, **u32 refcount at +0x10**, refcounted owner at +0x18. Bound by `SetTexture(set, hash, R)` 0x144e4e170 → 0x144e4e3b0 (binding kind 0x11) | every frame: binding sets are filled and cleared (0x144dd1b90 walks a set's bindings, `[b+0xd]&0x10` = holds a ref) | **no**. A refcount in an object that has a vtable. The GPU reads only memory named by views; no view names an object header (I) | 17.9 | ~20-24 |
| **+0x4dd1d0f** | 0x144dd1ca0 `Release by kind`, jump table on `[binding+0xf]−0x11` (table 0x14676c8fc) | `lock dec dword [R+0x10]` and owner, for kinds 0x11, 0x12, 0x17, 0x1b, 0x20-0x22. Other kinds: `[R+8]` (0x13), `[R+0x30]` (0x14), `[R+0x18]` (0x19), +0x10 with no owner (0x15/16/1c/1e/1f/24) | the same R | every frame (0x144dd1b90, 0x144e4e790) | no | 2.7 | small |
| **+0x4f38ba9** | 0x144f38b80 `Release(binding, kind 1..8)`, table at 0x14676cc54 | `lock dec [R+0x10]`, owner `[R+0x18]` (0x144f38bb4) | the same R, through a {binding, kind} holder | every frame | no | 0.71 | – |
| **+0x4e4e3d4** | 0x144e4e3b0 `SetTexture` body (binding from 0x144da2d90, kind 0x11, size class 8) | `lock inc [R+0x10]` (and the owner at 0x144e4e3e1). Also writes the binding (+0, +4 name hash pair, +0x10 = R, `or [b+0xd],0x10`) and the set's hash S+0x10, which are not in the views | AddRef of R | every frame | no | 0.89 | – |
| **+0x50289d6** | 0x1450289c0, holder constructor `{+0 = binding, +8 = 2}` | `lock inc [R+0x10]` and owner (0x1450289e3) | AddRef of R | every frame | no | 0.68 | – |
| +0x4fb22be / +0x4e4e0f5 / +0x4e4e3e1 | AddRef by kind 0x144fb2290 (table 0x14676d404); leaf 0x144e4e0f0 (42 callers); owner AddRef | `lock inc [R+8]` / `[R+0x10]` | the same family | every frame | no | ~0.8 each in earlier windows (in "rest") | – |
| **+0x4e9d2ae** | 0x144e9d290, the drawable submit (4 calls from 0x144e9d060) | `or byte [D+0x9e], 1` | **D = a drawable**: LOD model lists at D+0x50/58/60/68 (`[D+8·min(lod,3)+0x50]`), each `{+0 model*[], u16 count +8}`. Bit 0 of +0x9e is cleared only in a constructor (0x145248fdb, in 0x145248fa0) | **every frame a drawable is drawn**. Idempotent: the byte keeps its value after the first frame | no. A flag in a CPU object. The draw itself allocates its GPU data in E (`0x144e333d0` call at 0x144e9d4bf) | 6.4 | **121.6** |
| **+0x4e9d821 / +0x4e9d84f** (and 0x144e9d87d / 8aa, LOD 2/3) | leaf 0x144e9d800 (callers 0x144e9d290, 0x140095b40, 0x140f88430, 0x1413ece80/ed270/ed740) | `or byte [M+0x31], 0x80` for every model M of LOD 0 / LOD 1 / LOD 2 / LOD 3 | model flag byte (+0x31; bit 0x10 is tested by the submit). Bit 0x80 is cleared by an owner's teardown (e.g. 0x141013360) (I) | every frame; idempotent | no | 1.16 + 0.95 | **139.6** + ~20 |
| **+0x4da644c** (with +0x4da6341, +0x4da62bc, +0x4da63f8/6400/6404) | **0x144da6330 = pgBase place constructor** (362 callers: every resource class's place constructor) | +6341 `mov [obj], vtable 0x146209118`; +62bc (in 0x144da62a0 = PointerFixup) `[obj+8] += GetFixup(map, [obj+8])`; +63f8.. writes the page-map header {+8 VirtualCount, +9 PhysicalCount, +0xa 0, +0xc map+4}; **+644c** writes `pagemap[0x10+8i] = dest \| (small: (size&0xfff0)<<44; large: pages\|1<<63)` for all chunks | the root object of a freshly streamed resource and its page map (BlockMap), in the root virtual chunk | **once per resource load**: a fixup/placement pass, not per frame | no. The page map is read only by the CPU when it frees chunks. Fixups write pointer fields of CPU objects (I that the BlockMap sits in a virtual chunk: RAGE layout) | 0.76 (10-18/fr in the streaming burst at 20:56:09-14) | 8.6 "plain store at small offset" |
| +0x17dc6a, +0x993e52, +0x5537db7, +0x50349e2, +0x542c76f, +0x52ca0f1, +0x4ff4b68 (earlier windows) | 0x14017dc60, 0x140993e30, 0x145537d70, 0x1450349c0, 0x14542c7xx, 0x1452c9fb0, 0x144ff4b00 | `lock xadd [o+0x3c],-1` (Release, another class with its count at +0x3c); `lock dec [child+0x10]` over an array; `lock or [o+0x60], flags`; `lock inc [o+0x3c]`; `lock inc [o+0x10]`; `and byte [o+0x9c], 0xfb` | refcounts and flags of other resource object families | per frame or at unload | no | in "rest" | – |
| +0x4faf561, +0x107d82, +0x4fb0090, +0x4fb06ad (earlier windows) | 0x144faf530, 0x140107d60, 0x144fb0030, 0x144fb05e0 | `mov qword [o+0x158], 0` / `[o+0x198], 0` after releasing them; frees tagged pointers in a table then stores 0; marks handle slots −1 | **unload-time teardown** of resource objects | once per unload | no | in "rest" | – |
| **Bink2Scarlett.dll+0x1c365..0x1c3e7** (shown as 0x987cc3xx) | the leaf at RVA 0x1c360 (rcx = dst, edx = dst pitch, r8 = src, r9d = src pitch). Its 16-row twin is at RVA 0x1c230 | 8 × `vmovdqu [dst + k·pitch], xmm0` | **movie plane texels** (Y/cR/cB/A planes of `BINKFRAMEBUFFERS.Frames[n]`) | every movie frame, on Bink's async decode threads | **yes**. Sampled as textures. Told **after** by the existing hook at 0x14532f140 (`hooked writers 8.9` covered blocks/fr) | 3.5 | ~255 of the 311.9 "outside the title" |

Pointers back to their source (O unless marked):
- R reaches the binding through `SetTexture(set, hash, R)` 0x144e4e170, with about 9 callers (render code such as
  0x14036e8c0, 0x140f7b860, 0x1415fb4f0).
- Bindings live in a binding set S (`[S+8]` buffer, count `u16 [S+0x24]`, variable-size entries `byte [b+0xe]`), which is
  **not** in the views.
- The faults land in the streaming CPU view 0x1_0000_0000..0x5_0000_0000 (log line 154), so R, D and M sit in streamed
  memory.
- The only allocator of 4 KiB slots there is the resource-chunk allocator (section 3). Whole-page users are resource
  large chunks and texture levels (0x1443c4830, which returns GPU-view addresses).
- **So objects with a vtable in the streaming region can only be inside resource virtual chunks (I, strong).**

**Fixup passes against steady stamps (O):**
- **Load-time (once per resource):**
  - pgBase place 0x144da6330: vtable, `[obj+8]` fixup and the page-map fill loop. This is the only "loop over a table"
    here: one qword per chunk.
  - PointerFixup 0x144da62a0 (~300 callers) and GetFixup 0x144da62d0 (~90 callers). GetFixup does a linear search of the
    map's `{SrcAddr, DestAddr, Size}` and returns dest − src.
  - Each class's place constructor fixes its own pointer fields. There is no relocation table.
  - These write **virtual-chunk object fields only**. Pointers to physical data are stored in those objects (I).
- **Unload-time:** the pointer clears and handle frees above.
- **Steady per-frame:** AddRef/Release of R, the drawable bit (+0x9e) and the model bits (+0x31).
  - The flag ORs are **idempotent**: after the first frame they rewrite the same byte. Under `VICTORY_STORE_BESIDE=1`
    they still fault every time, which gives about 280 faults a frame that change nothing.

## 2. GPU relevance, with the evidence

- **R, D and M (refcounts and flags): not GPU-relevant.**
  - Evidence:
    - They are C++ objects (vtable at +0, deleting destructor `[[R]](R,1)`).
    - The stores are counters and flag bits at fixed small offsets.
    - The draw path copies what the GPU needs into pool C or segment E every frame: 0x144e9d290 allocates through
      0x144e333d0, and material constants are copied into pool C (`re-constants-upload.md`).
    - A 4 KiB slot never holds bytes of two chunks (O: `ceil(size/4 KiB)` slots, address = base + page·64 KiB +
      slot·4 KiB, 0x1452384c0).
  - Not proven statically: that no view names a virtual-chunk byte (I). Section 3's check settles it at run time.
- **Placement (0x144da6330 family): not GPU-relevant.** These are vtables, page maps and pointer fields, written once per
  load after DirectStorage filled the chunk. DirectStorage's own fill is already told.
- **Bink planes: GPU-relevant, already told.** The tell comes after decode, at the flush 0x14532f140.
  - The decode itself runs on Bink threads between `BinkDoFrameAsyncMulti` (IAT 0x1467941d0) and
    `BinkDoFrameAsyncWait` (0x1467941d8).
  - A guard asking in that window sees writes into the set being decoded. That set is told only at its flush, so verify
    calls the block "told once, longer ago than the hold". The GPU samples only the set that was flushed (I: Bink double
    buffering).
  - In mode 1 the told-after tell is enough.
  - For a clean verify, either:
    - judge blocks whose last writer lies in the Bink image as "pending hooked tell", and call them a miss only if no
      plane tell arrives within a few drains; or
    - tell AT_WRITE at a `BinkDoFrame` / `BinkDoFrameAsyncMulti` IAT wrap for the set `i32[fb+0x14]` (I: that FrameNum
      names the set being decoded).

## 3. How the layer can know a slot is metadata

### 3a. Why map time cannot tell (O)

- Chunk allocation is **0x14014c640(rcx = ctx, rdx = map M)**. It is reached only through two allocator-interface thunks,
  0x1428c7020 and 0x1450143f0 (vtable calls).
- **M** (datResourceMap):

  | offset | field |
  |---|---|
  | +0 | u8 VirtualCount |
  | +1 | u8 PhysicalCount |
  | +4 | u32 (copied into the page map) |
  | +8 | root (set to chunk 0's DestAddr at the end) |
  | +0x10 + 0x18·i | chunk i: {SrcAddr (file VA), **DestAddr**, **Size**} |

  The layout follows from 0x144da62d0 and from 0x14014c640's loop. Chunks 0..V−1 are virtual, V..V+P−1 physical.
- **Small chunks** (size ≤ 0xf001): `0x1452384c0(ctx, dx = size, r8b = (i ≥ V))`, the only call, at 0x14014c73b. Its
  helper 0x145238590 has no other caller.
  - It returns `[0x149e1dac0] + slot·4 KiB`, a CPU-view address.
  - A **fresh** page is mapped at once with **kind 0 (both views)**, whatever the class (`xor edx,edx` at 0x145238569,
    then 0x1400f7c20 at 0x145238579).
- **Large chunks**: whole 64 KiB pages from 0x14221b9e0. They are mapped kind `i < V` = 1 (CPU only) for virtual and 0
  for physical, by the second loop (0x14014c7b8 `setb dl`).
  - So large virtual chunks have no GPU alias and never reach an alias guard. Map time does separate those.
- The page word `[0x1471bfb08]` holds only:
  - bits 2-17: slot mask;
  - bits 18-19;
  - bits 41-61: free-class link;
  - bit 62 / 63: CPU / GPU mapped.

  It has **no per-slot class** (0x145238590 writes it).
- The mapping command (0x14221bad0) is `kind<<29 | page<<8 | count−1`, per 64 KiB.
- The game parses an **RSC8** header (0x1428c6a60: magic 0x38435352, version byte at +4). It gives chunk sizes, not
  addresses.
- **So neither XMemMapPhysicalPagesScatter arguments nor the header can classify a 4 KiB slot of a small-chunk page.
  Only the allocation can.**

### 3b. H-V1: the resource map, told once per resource (recommended)

| item | value |
|---|---|
| patch point | **0x14014c800**, on 0x14014c640's success path: `mov [rsi+8], rax` (48 89 46 08) and `mov sil, 1` (40 B6 01) = 7 bytes, inside the 16-byte slot [0x14014c800, 0x14014c810). The nearby branch targets are 0x14014c7fc and 0x14014c807, both outside the patched bytes (O). Patch with `E9 rel32 90 90` by one cmpxchg16b, as `pooltable::entry_jump` does |
| pattern | `48 8B 05 ?? ?? ?? ?? 48 39 05 ?? ?? ?? ?? 73 07 48 89 05 ?? ?? ?? ?? 48 8B 46 18 48 89 46 08 40 B6 01 48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 89 F0` (48 B, 1 hit at 0x14014c7e5; patch at +0x1b). The shorter tail from `48 8B 46 18` (25 B) is also unique |
| registers | **rsi = M**, rax = chunk 0's DestAddr, rdi = ctx. rsp is 16-aligned here (4 pushes + 0x28). Volatile registers are dead after the patch: the next instructions are `lea rcx`, the unlock call, then `mov eax, esi` |
| stub | `mov [rsi+8], rax` · `sub rsp,0x20` · `mov rcx, rsi` · `call told_chunks` · `add rsp,0x20` · **then** `mov sil, 1` (it overwrites the low byte of rsi = M) · `jmp 0x14014c807`. Needs unwind info like the ledger's other stubs |
| `told_chunks(M)` | for i in 0..V+P: dest = `u64[M+0x18+0x18i]`, size = `u64[M+0x20+0x18i]`. If size ≤ 0xf001 and dest is in the CPU view: mark slots `[dest, dest + align_up(size, 4 KiB))` VIRTUAL if i < V, else PHYSICAL. Large chunks need nothing; their page kind already says it |
| timing | at allocation, **before** DirectStorage fills the chunks and before placement. It is a class tell, not a write tell |
| lifetime | a slot keeps its class until a new allocation covers it. When the last slot of a page is freed, the page is unmapped: 0x144f8ef80 → 0x144f8f040 says "empty" → 0x1400f7c20 kind 3 over the 64 KiB at 0x144f8f00d. The layer's unmapping path clears the page's masks (O for the path; I that kind 3 = unmap both views). Failed allocations (the 0x14014c81f cleanup) never reach the patch |
| cost | one Rust call per resource load. A 16 GiB view has 262,144 pages; two u16 masks each = 1 MiB, or allocated lazily |
| alternative H-V1b | redirect the one call at **0x14014c73b** (`E8` inside slot 0x14014c730..0x14014c740). Pattern `48 89 F9 48 39 C3 41 0F 93 C0 E8 ?? ?? ?? ?? 49 89 06 48 85 C0 74 ??` (23 B, 1 hit at 0x14014c731, call at +0xa). The stub keeps `r8b` (class) and `dx` (size) across the call and tells `(rax, size, r8b)` if rax ≠ 0. Only rax is live after the call (O). It costs one call per small chunk |

### 3c. What the layer does with the class

1. **Verify (told views):**
   - In `told::fault(at, writer)`: a fault in a VIRTUAL slot counts as **metadata** and does not set the block's
     `fault[p]`. A fault in a PHYSICAL slot, or on a whole page, is **relevant** unless its writer is a hooked one (Bink,
     unlock).
   - Report `relevant untold` separately. The gate for views mode 1 is relevant untold = 0.
   - Also print non-title writers as module+RVA (the loader logs every image base), so Bink reads as
     `Bink2Scarlett.dll+0x1c365`.
2. **Safety check of the classification (cheap, once per copy):** count sized GPU spans that overlap a VIRTUAL slot:
   buffer copies with a known size, and texture memory. It must be 0. Unsized windows are excluded, since they are the
   reason the 4,096 fault pages all lie "in a copy's span".
3. **Old path, before mode 1:** when `protect_alias` arms the CPU-view alias of a both-mapped page, protect only the
   non-VIRTUAL 4 KiB slots. The run's self-test says this works on section views.
   - This removes the refcount, flag and placement faults: atomic 43.9 + small 8.6 + other 288 ≈ **340 title faults a
     frame**.
   - Physical slots stay guarded (DirectStorage fills, Bink planes).
4. **Mode 1:** virtual slots need no tell and no guard. Physical slots are told by DirectStorage (exists), Bink
   (exists), unlock 0x144e8abe0 (exists) and mapping changes (exist).

## 4. Per-frame summary and the minimal set

| class | untold blocks/fr (of 42.1) | faults/fr | producer needed |
|---|---|---|---|
| refcounts of R and other families (Release/AddRef) | 17.9 + 2.7 + 0.9 + 0.7 + 0.7 = **22.9** | 43.9 (atomic) | none: metadata (H-V1 classifies) |
| drawable and model flag ORs (idempotent) | 6.4 + 2.1 = **8.5** | ~280 ("other") | none: metadata |
| load-time placement (vtable, page map, fixups) | **0.8** (10-18 in streaming bursts) | 8.6 (small stores) | none: metadata, once per load |
| rest (unnamed in this window; earlier windows show only bookkeeping) | **6.5** | 3.1 SIMD/rep (I: constructors) | none expected (I); H-V1 verify names any exception |
| **Bink movie planes** | **3.5** | ~312 ("outside the title") | **already told after** (0x14532f140); add a "pending hooked tell" judgment or an AT_WRITE tell at the BinkDoFrame / BinkDoFrameAsyncMulti IAT wrap |
| **untold GPU-relevant title writes** | **0** | – | – |

**The minimal set that brings untold GPU-relevant writes to zero:**
1. **H-V1** (1 patch, 7 bytes at 0x14014c800). It is a classification, not a hook on any writer. It turns the 38.6
   metadata blocks a frame into a provable "virtual slot" class and lets the alias guards skip them.
2. **Bink:** keep the existing 0x14532f140 tell. Change only how verify judges Bink-written blocks: pending, then late,
   not missed. Alternatively add the AT_WRITE IAT wrap.
3. **Nothing else for the title.** The gate is the H-V1 verify reading `relevant untold = 0` and "sized GPU spans over
   virtual slots = 0" over gameplay, a streaming burst and a movie.

**Open points (I):**
- That no GPU view names bytes inside a virtual chunk (3c item 2 checks it).
- That FrameNum (`fb+0x14`) at `BinkDoFrameAsyncMulti` names the set being decoded.
- That kind 3 is "unmap both views".
- The identities of the 6.5 a frame of "rest" writers in the last window.
