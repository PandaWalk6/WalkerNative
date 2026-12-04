# Write paths of the title into card-visible memory: told or not (engineer WH1, 2026-12-04; shared table)

Owner of the title-side hook code: WH1 (branch `whook`, worktree `candidate-5080-whook`, from `chainscan` 10dc357; builds
`whook-N` via `fault-sites\tools\wh\whook-build.sh`, runs `wh-*-x-city`). Consumers: NM1 (streaming views, branch `nmem`:
its verify and the switch that turns checking off there), NT1 (textures, branch `ntex`). **NM1 / NT1: add the untold
writes your own verifies find as rows (class, writer address, who found it, run), status `untold (found by <you>)`; WH1
hooks them.** Addresses are the image's at its preferred base 0x140000000. Tags: [M] measured (run named), [D] read in
the code or disassembly, [I] inferred.

## 0. STATUS (one page; 2026-12-04 05:20; read first)

Every frame we must know which card-visible title memory changed. Where the title TELLS us at the write (a hook of
ours on its routine) nothing is searched; elsewhere we look and compare. A class's looking can be switched off only
when every write into bytes the card reads is told. Measured with the writer census (section 2; run
`wh-census0-x-city`, the owner's route, its first 275 s; sampled 4 KiB parts, so "0" means "0 in the sampled parts").

| class of memory | told today (hook) | proven not read by the card, or harmless | still open (untold writes into bytes the card may read) | needed before its checking can go |
|---|---|---|---|---|
| **pool C** (constants, 28 MiB) | allocator stubs + submit tell at the list's `ExecuteCommandLists`, memcpy stubs, re-bind tell; the card pulls the told runs itself | the page trailer 0x144e9b480 (bookkeeping) | census0: of 6,408 writes, 34 untold (0.5 %): 25 in blocks of the third allocator core (0x144d9efd0 / 0x144d9f200), a hook exists (`VICTORY_TOLD_POOL_WRITERS=1`, off) | the 25: run with bit 1 on, census 0 untold; checking here is already gone (no CPU compare: the card pulls) |
| **D/E** (told part; rings, slabs, skinning input) | ring / flush / list / index / slot stubs, E told after its bytes (`DE_AFTER`) | the slab free link 0x145244f39 | census0: 1 of 1,506 writes untold (that link); 152 told one submission late | NM1's item 4 (the card pulls the told runs); the late ones' readers checked by NM1's verify |
| **D/E holes** (D fixed region; ring entries 4/5) | ring entries 4/5: told at allocation by the ring stub, cut by the consumer; D fixed region: **`VICTORY_TOLD_D_FIXED=1`** (new, whook-4, not yet run) | - | the census cannot arm guarded blocks; the only named writer is 0x1450ebad0 (index appends), now hooked | a run with `D_FIXED=1`, then NM1 makes the region exempt (consumer); guards go |
| **streaming views** (CPU 0x1-0x7 GiB, GPU 0x7-0xd GiB) | journal-fed: our DirectStorage and copies, Bink, unlock, half fill, lock windows, 3 instance store stubs (CPU view only), ring entry 0 | object metadata in VIRTUAL slots (refcounts, flags, vtables, fixups, setters: every untold store the census and NM1's nm-vv2 named), by the resource layout (virtual chunks are CPU objects) [I]: not by refresh requests (they lie inside bound 4 MiB windows) | (1) **the instance writers storing through the GPU view** (nm-vv2: the half 0x1455c76f0, 56 B of a PHYSICAL slot): **hooked**, `VICTORY_TOLD_VIEWS_STORES_GPU=1`; (2) **VCRUNTIME memcpy into the views** (the import stubs only told pool..E): **hooked**, `VICTORY_TOLD_COPIES_WIDE=1`; neither switch has run yet | the next census (count of GPU-view stores, wide copies' tells) and NM1's views verify with both switches on: 0 untold changes in PHYSICAL slots; then NM1's O(1) answer restricted to physical slots (H-V1F) |
| **textures** (GPU view, heaps) | our DirectStorage (completion), our copies, Bink planes | census0: 781 parts armed, **0 title stores** | none found on the title side | NT1's `TEX_KNOWN` check 0 misses (the consumer); the 16,384 bake-range drop (dormant on the route) |
| **cached GPU memory** (the title's general heap, 1.6 GiB) | the unlock windows; off hooks: `TOLD_CACHED_WRITERS` (3 record writers), `TOLD_DYN_VERTS`; memcpy: `VICTORY_TOLD_COPIES_WIDE=2` (new) | census0: the top 16 untold sites (1,158 of 3,927 untold writes) lie outside the range the sampled refresh asked: CPU state sharing pages with GPU-read arrays [M, not yet a proof] | 3,927 untold writes in 275 s (counters, chunk tables, pair tables, ~744 by VCRUNTIME); the top 16 sites lie outside the sampled refresh range; round 28A (page level): only 2.2 sized + 2.3 tail pages a frame are written AND read, by the 3 hooked record writers and maybe the chunk tables (section 3.2); the byte-level proof = whook-4's census (`T_READ`, not run) | the read proof; then the record writers' hooks on (they exist) + wide copies 2 for what is read; `TOLD_CACHED=1` (fails closed today) |
| **wc arena** (2.2 GB) | in place: the card reads it where it is | - | - | nothing: no checking |
| **descriptors A/B**, **FFX upload** | ours / the FFX DLL's memcpy | - | - | stays |

Hooks built tonight (all off by default, branch `whook` 7511247 = build `whook-4`, victory-gpu only):
`VICTORY_TOLD_VIEWS_STORES_GPU=1|count`, `VICTORY_TOLD_COPIES_WIDE=1|2`, `VICTORY_TOLD_D_FIXED=1`, and the census
`VICTORY_WRITER_CENSUS` (diagnostics). **None has run with its switch on yet** (wh-census1 was stopped by the lead at
05:15 with every test outside tonight's priorities). **The next run when this is taken up again:**
`powershell -File fault-sites\tools\wh\queue-census.ps1 wh-census2-x-city whook-4 after2` (600 s, the owner's route;
the census + NM1's slots + `VICTORY_TOLD_VIEWS_STORES_GPU=1`, `VICTORY_TOLD_COPIES_WIDE=2`, `VICTORY_TOLD_CACHED_WRITERS=7`,
`VICTORY_TOLD_DYN_VERTS=1`, `VICTORY_TOLD_POOL_WRITERS=1`, `VICTORY_TOLD_D_FIXED=1`). Read: `python -I
fault-sites\tools\wh\census.py wh-census2-x-city`, the lines `told views, the instance writers' stores through the GPU
view`, `told copies wide`, `told D fixed`; gates: untold PHYSICAL-slot and read-by-a-refresh untold writes 0 per class.

## 1. THE TABLE

Status words: **told** (a hook tells it in the baseline, `settings-lead-sweep-base.txt` + the route), **told (switch)**
(a hook exists, off by default), **untold** (no hook; the class finds it by looking), **not card-read** (proven: the
bytes are never in a range the card reads), **pending** (census or RE not done yet).

| class of memory | writer (address, name) | told by which hook | status |
|---|---|---|---|
| pool C (0x15d20000+28 MiB) | pool allocator cores 0x144d9d9a0 / 0x144e3cc00 (3 entries) | allocation stubs -> submit tell at the list's `ExecuteCommandLists` (`VICTORY_LEDGER_SUBMIT_TELL=1`); the card pulls (`VICTORY_POOL_PULL=1`) | told |
| pool C | VCRUNTIME memcpy/memmove/memset (IAT +0x6794358/60/68) | import stubs, told after the copy (dst within pool..E bounds only) | told |
| pool C | third allocator core 0x144d9f450 (records 0x140188430 fills) | `VICTORY_TOLD_POOL_WRITERS=1` | told (switch); redundant: the core calls the hooked P1 0x144d9d990 at 0x144d9f46d / 0x144d9f4c6, so its blocks are told already (round 32, Ghidra Q1.7) |
| pool C | persistent blocks rewritten in place | re-bind tell at each submission that binds them (`VICTORY_LEDGER_SUBMIT_REBIND`, on) | told (a publish, not a write tell) |
| D/E exempt (0x19c20000..0x20b20000) | flush helper (clwb entry), ring core's 2 wrapper calls, D index builder, list writer, slab pop (filler 0x143747670), pool A pop 0x14374b765 (filler 0x14374b700), the memcpy stubs | `VICTORY_LEDGER_WIDE=1` stubs; E told after its bytes (`VICTORY_DE_AFTER=1`) | told |
| D/E exempt | Subrender 0x1435a3b80 (sites 0x1435a3d17, 0x1435a41e3), 0x14325f24b, 0x144e31ddb | `VICTORY_DE_AFTER_KEEP` holds them as before (allocation tell held) | told (held) |
| D/E holes: D fixed region (0x18a20000..0x19c20000) | 0x1450ebad0 index appends (stores 0x1450ebb82, 0x1450ebc64: one dword `p2` at `[p1+0x28+8*p3] + 4*(p5*p4 + bin counter)`), its 8 calls all in 0x1450eb750 | **`VICTORY_TOLD_D_FIXED=1`** (whook-4, default off): a call-site stub calls it as called (fifth argument copied) then tells that dword after the bytes; entry bytes and all 8 calls checked first | untold today (guards, 3.5-9 faults a frame, round 28A/32); hooked (switch): a tell of a hole reaches no consumer until NM1 makes the region exempt |
| D/E holes: ring entries 4, 5 (0x17820000..0x18a20000) | GPU-output sites (6) + CPU allocations of entry 4/5 | the ring stub tells the CPU allocations at allocation already; `told_src` cuts them (holes are not exempt) | told at allocation, ignored by the consumer: NM1's call to make them exempt per allocation (round 28A item 2) |
| streaming views (CPU 0x1-0x7 GiB, GPU 0x7-0xd GiB) | our DirectStorage, our copies and landings | `pagekinds::ours` -> `ledger::ours` -> views journal (`VICTORY_TOLD_VIEWS=1`) | told |
| streaming views | Bink plane flush 0x14532f140, buffer unlock 0x144e8abe0, half-float fill 0x145384fe0, generic lock windows 0x145121550 | entry hooks (`told.rs`) | told |
| streaming views | instance transform 0x144f14830 (ret 0x144f1486b), hide 0x140a124e0 (ret 0x140a12573), half 0x1455c76f0 (0x1455c7736) | store stubs (round 15) | told **through the CPU view only** |
| streaming views, **PHYSICAL slot** (GPU view) | **instance half writer 0x1455c76f0** (its store `vpextrw [rdx+rax+0x3c]`, replayed in our round-15 store stub at stub page +0x606) **storing through the GPU view** | the stub's bitmap covers the CPU view alone: a GPU-view store is marked nowhere | **untold (named by NM1's `nm-vv2-x-city` views writer: page 0x525e30000 +0xf000, 56 B at 0xf60..0xfe8 = 64-byte instance records, "ours 0x7ffc0d2d0606 via GPU view", tell since none) [M]; RE [D]: +0x606 = SITE_HALF's replayed store (`retstub.rs`)**. HOOKED: `VICTORY_TOLD_VIEWS_STORES_GPU=1` (whook-2, default off): all three store stubs mark a GPU-view store at its CPU twin's part (RS_DELTA), told at the drain in both views; native unit test `ledger::told::whook_stubs` |
| streaming views, no-class slots (GPU view) | destructors 0x144faf6c0 (store 0x144faf6cf) and 0x140108480 (0x140108493): `mov [this], vtable` at entry, then member Release / child destructors | none | untold (NM1 `nm-vv2-x-city`, via GPU view 0x525e30000) [M]; RE [D, `tools\vw\fn.py`]: C++ object teardown, vtable pointers: not GPU data [I] |
| streaming views, slots classed PHYSICAL (nm-vv2, H-V1F on) | the title's other stores named there (02:25, 263 changed pages so far): placement 0x144da6341 / 0x144da63f8 / 0x144da62bc (pgBase place: vtable, page map, fixups), Release 0x144dd1d87 / 0x140993e52 / 0x140be44ab (`lock dec [obj+0x10]`), AddRef 0x14063a631 (`lock inc word [obj+0xde]`), 0x144e4e3d4 (SetTexture AddRef), destructors 0x144faff41 / 0x144faf6cf / 0x140fd3db7 / 0x1408b7c41 / 0x144faf7bd / 0x144fb0090 (`mov [this], vtable` at entry) | none | untold, **every one object metadata** [D: each instruction read, `fn.py`]: refcounts, vtables, fixups. So the "PHYSICAL" class of those slots is not the bytes' kind: the slot class is stale or the slot holds both (NM1 to settle with its own verify). **The only non-metadata store into a PHYSICAL slot named so far is the instance half store through the GPU view (row above), now hooked.** |
| streaming views | ring entry 0 allocations (0x140f83c30's block, 49 sites of 0x144e333d0) | ring stub -> `told::hooked_elsewhere` | told |
| streaming views | VCRUNTIME memcpy/memmove/memset into the views | NONE: the import stubs tail-jump for any destination outside pool..E [D: `ledger.rs` copy_stub bounds] | **untold** (outside lock windows); new hook `VICTORY_TOLD_COPIES_WIDE=1` (whook-1) |
| streaming views | object metadata: refcounts 0x144dd1d70 / 0x144dd1ca0 / 0x144f38b80 / 0x144e4e3b0 / 0x1450289c0 / 0x144fb2290, flags 0x144e9d290 (+0x9e), 0x144e9d800 (+0x31), placement 0x144da6330, destructors 0x1420bb920 / 0x1408b7c30 / 0x14019a900, pointer table 0x1455d1330 (U3, `re-view-writers.md`) | none | untold; claimed "not card-read" (virtual slots, H-V1) [I]: census measures slot class and whether the bytes lie in a refreshed range (pending) |
| streaming views, GPU view (4 MiB windows over 0x7_4..0xc_f GiB), **H-V1 PHYSICAL slots** | not caught: on the pages of these misses (armed by `VICTORY_VIEWS_WRITER` in `nm-vv2`) every store the title made went into VIRTUAL or no-class slots (82 sites, next row); no store and no "NO FAULT, NO TELL" change in a physical slot | none | **untold (found by NM1)** [M]: `nm-vv1` 628 detections / 600 s (0.044 blocks a frame of ~40 checked); `nm-vv2` with the free hook H-V1F on: 445 (0.028 a frame, 79 B a frame); 32 B - 2.8 KiB per slot; all "in no staged texture's memory" (buffer data, not texels); today's journal-fed path leaves them too. Likely class timing (a slot re-placed physical after the title's metadata stores) [I], not a writer of card data: to settle, a verify that counts a slot only if physical at its last look and at the finding |
| streaming views, GPU view windows, **H-V1 VIRTUAL slots** (CPU objects) | U3's metadata writers (row above: refcounts, flags, vtables, pointer tables) [I: same slot class and sizes] | none | untold (found by NM1, `nm-vv1-x-city`) [M]: 6.7 blocks a frame of ~40 checked, ~20.8 KB a frame; 91,962 detections in 600 s; today's path leaves them too (22.4 KB a frame left). Whether a shader reads them: they lie inside refreshed (bound) ranges of 4 MiB windows; whether any view reads those slots is not known |
| streaming views, GPU view windows, slots of **no class** | not named | none | untold (found by NM1, `nm-vv1-x-city`) [M]: 193 detections in 600 s; today's path leaves ~666 B a frame there |
| streaming views (CPU view pages of GPU-view windows), VIRTUAL and no-class slots | **82 storing instructions caught** (`fault-sites\tools\nm\out\nm-vv2-writers.txt`: code, class, bytes, frame, page, 3-4 return addresses), e.g. placement 0x144da6341 / 0x144da63f8 / 0x144da62bc (< 0x1407947bb < 0x140794701), destructor path < 0x14259105d < 0x142592d0f < 0x142215eca (0x1408b7c41, 0x144faf6cf, 0x140108493, 0x140107d57, 0x140c7bda0), 0x144faf8e0 / 0x144faff64 family (0x144faff41, 0x144fb0090, 0x144fb013b, 0x144fafd6f, 0x144faff15, 0x144fafc01), 0x14055ddc1 / 0x144faf7bd (< 0x14055dd90 < 0x14055dd12 < 0x1408b7ce5), 0x14087d26a and 0x145034c18 (< 0x145034a7b / 0x1447cab51), 0x1447cac7c, 0x14003817c, 0x14017dc6a / 0x14017df8d, refcounts 0x1450289d6, 0x144dd1d87 / 0x144dd1d0f, 0x144f38ba9, 0x144e4e3d4, 0x144dd6c80 / 0x144dd6ca0, pointer table 0x1455d134c | none | untold (found by NM1, `nm-vv2-x-city`, nmem-4) [M]: 60 stores in VIRTUAL slots, 22 in no-class slots (with the free hook on, a slot given back has no class); 0-4,025 B a 4 KiB page; U3's metadata class (CPU objects in the slots of small streamed records). Not card data as far as the classes tell; WH1: hook only if a census shows the card reads them |
| streaming views (texture memory) | our DirectStorage (completion), our copies, Bink planes | as above; textures: `textold` | told |
| streaming views, texture memory on pages **GPU-only by the title's own page table** (textures picked by index, ~65 first reads a frame) | last writer of their pages at first read, a frame: our copies of the title's copy commands 62.1 (3.85 MiB), our DirectStorage 2.8, file reads 0.9, mapping changes 0.15, no tell 0.5 (NT1, `nt-map2-x-city`, `tools\nt\knownsum.py`) [M] | `pagekinds::ours` / `dstorage_wrote` -> `textold` (recorded by `VICTORY_TEX_KNOWN` without the title-hook tells) | told; **verified by NT1's check mode in `nt-map2-x-city` (600 s, Series X route): 0 changes found untold** in 199 recheck looks, 106 prints, 61 same-bytes looks a frame |
| streaming views, texture memory on **CPU-visible** pages, shown twice (textures read through tables, checked at every submission) | none seen after the first read: 27.3 turn hashes a frame (15.5 MB, 5.9 thread-ms) found nothing in `nt-map2-x-city` (NT1) [M]; a title CPU store here is possible by the page table (S city's shirt print in `textures-told.md` 5.x was such memory, writer never named) | none usable for skipping (the title's hooked writers are told only with `VICTORY_TEX_TOLD`) | untold-possible (no untold write SEEN by NT1); WH1's census decides whether any title store reaches these pages |
| wc arena (in place, 2.2 GB) | anything | not needed: the card reads it where it is (`VICTORY_WC_INPLACE=1`) | n/a |
| wc arena (0x2e000 buffer, palette pool) | 0x14501ea20, 0x1403aef50 (4 call sites); palette filler 0x144299dd0 | `VICTORY_TOLD_WC_SLOTS=1`; palette stub | told |
| descriptors A/B (0x15220000..0x15d20000) | our descriptor puts | `VICTORY_TOLD_DESCRIPTORS=1` | told |
| FFX upload | FidelityFX DLL memcpy | `VICTORY_TOLD_FFX=1` | told (refreshed whole) |
| cached GPU memory (heaps 0/4, 1.6 GiB) | buffer unlock windows (0x140c169f0's lock/memcpy/unlock) | the unlock hook -> `cached_hooked` | told (stamps only: the class is on write-watch) |
| cached GPU memory | 0x144fe7080 (0x180-byte records), 0x140e81c80 (lock-free pool reset), 0x1401aa7f0 (store 0x1401ab400, 0x70-byte records) | `VICTORY_TOLD_CACHED_WRITERS=1|2|4` (round 32) | told (switch); off because its class (`VICTORY_TOLD_CACHED=1`) fails closed on the writers below, not for a fault of its own (pictures clean, round 32) |
| cached GPU memory | dynamic-vertex sub-allocator 0x14517a290 (82 sites) | `VICTORY_TOLD_DYN_VERTS=1` | told (switch); 0-0.9 sub-blocks a frame, A/B no difference (round 32); off for the same reason |
| cached GPU memory | chunk tables 0x144dbd700 (store 0x144dbd7e0) / 0x144dbda30 (fill 0x144dbdeb6) | none | untold; "card reads? no, but 0.5-1 page a frame inside a sized range" (round 28A) [M probe]: pending census |
| cached GPU memory | memcpy into it (< 0x1401f4c75 and others) | NONE (import stub bounds) | **untold**; `VICTORY_TOLD_COPIES_WIDE=1` (whook-1) |
| cached GPU memory | 0x14291ffaa, 0x1403a9005 / 0x1403a8f64 (< 0x14336578d), 0x145244e31, 0x1400f7268, 0x140b0cc6b, 0x14045f447, 0x144f11e6d, 0x14325fca7, 0x144fa86aa, memmove < 0x143a0e71a, 0x140004b9b | none | untold (round 32 probe list); pending census |
| textures (GPU view, cached heaps) | streamed levels: our DirectStorage; heap-slot textures: our copies (99.7 % of bytes, textures-told.md) | ours | told; checked by write-watch + hash anyway (NT1's lane) |

### Why the off switches are off (lead's question; from `ledger-implementation-notes.md` rounds 28A, 28A2, 31, 32 and
### `ghidra\ghidra-findings*.md`; none was switched off for a fault of its own)
- **`VICTORY_TOLD_CACHED=1`** (round 28A, consumer of cached GPU memory: journal-fed, a net of 16 MiB a frame that fails
  the class closed at its first MISS). Never in the baseline because it **fails closed by design**: `r28a-cached-on`
  (with `_FAIL=0` to count) found MISSES 0.15 a frame, the same ~13 pages each net pass, the four families below untold
  ("GPU-relevant unknown 2.2-4.5 a frame"); `r28a2-native2-mandy` failed closed after 28 s; round 32 again after ~28 s on
  both saves (`r32-cached1-mandy` 23:42:21-23:42:49, `r32-cached1-prison`), verify "GPU-RELEVANT UNKNOWN 23 a frame
  (prison), 45 (open world)". Pictures right in every one of those runs (told check 0 stale, card check THE BUG 0).
- **`VICTORY_TOLD_CACHED_WRITERS` bits 1/2/4** (round 32, entry hooks: 0x144fe7080 the 0x180-byte matrix records,
  0x140e81c80 the lock-free pool's reset, 0x1401aa7f0 the 0x70-byte records): built for that class's gate, live 0-12 /
  16 / 1 tells a frame; **off because the class they serve fails closed** (the chunk tables, the memcpy bounds and ~15
  single sites stayed untold). Pictures clean (`r32-pic-mandy`, `r32-pic-prison`); not A/B'd alone ("the class they
  serve fails closed, so an A/B of them alone measures nothing useful", round 32). Census0: their census-only tells
  covered 33 of the 3,927 untold cached writes.
- **`VICTORY_TOLD_DYN_VERTS`** (round 32, the dynamic-vertex sub-allocator 0x14517a290, 82 sites): 0-0.9 sub-blocks a
  frame told (16.5 calls a frame take a new block through a hooked core instead); A/B `r32-ab-dyn-prison` no difference
  above the noise; **off for the same reason** (its class fails closed). U4 (upload-hooks.md 11): ~15 VB/IB binds a
  frame lie in cached memory; this is their hook.
- **`VICTORY_TOLD_POOL_WRITERS` bit 1** (round 31 item 2: the F23 probe of re-bound pool ranges named 0x140188430,
  which allocates 0x18-byte records from a third allocator core 0x144d9f450 no hook told): built and run
  (`r31-pw1-prison`, `r31-pw1-mandy`: 0 pool stale, pictures clean); but "the gate passes, not because of the hooks"
  (re-bind off showed 0 pool stale with or without it); **dropped from the baseline in round 32 as redundant**: the core
  calls the hooked P1 0x144d9d990 (at 0x144d9f46d and 0x144d9f4c6), so its blocks are told by P1's stub already
  (Ghidra Q1.7). **Census0 qualifies that**: at the writers of those blocks (0x144d9efd0 / 0x144d9f200, `vmovups` of
  32-byte records), 2,122 writes were not told by the next drain: 2,088 told at their list's submission (the submit
  tell: in time for the card, which reads them at that submission) and 34 untold; bit 1's tell (at allocation, before
  the bytes; census-only in census0) covers 1,768 of the 2,122; how many of the 34 untold it covers is split only from
  whook-4 on ("of them untold"). So bit 1 is not a new class, but it tells earlier and may close the 25 untold.

### The lead's leads from the other builds (`buildwatch-study\buildwatch-findings.md`), checked in our code
1. **The title's own VirtualProtect** (foxhound de5ac0d): **does not apply to this title** [D]: its import table (read
   from the exe's headers, `scratchpad\wh\imports.py`) has no `VirtualProtect`; its memory imports are `XMemVirtualAlloc`,
   `VirtualAlloc`, `VirtualFree`, `VirtualQueryEx` (and the VCRUNTIME copies). **Decommit (`DECOMMIT_NOTED`)**: the
   title's `VirtualFree` goes through `xmem::title_virtual_free` -> `watch::title_memory_freed` before the free [D]: guard
   notes of the range are dropped and its blocks opened, but **nothing tells a class that the bytes changed** (no journal
   note, no ledger tell). A decommit then a commit gives zeros nobody wrote: a host copy over it keeps the old bytes until
   the title writes there (then its own writes are what the class sees). Only the general heap (cached GPU memory, old
   path) is VirtualAlloc'd by the title; the views are physical mappings (their unmaps go through
   `title_memory_unmapping`, which tells), C/D/E are a section. Not seen to matter yet; a counter of decommits by class is
   cheap if NM1 wants one (title side: WH1).
2. **DirectStorage bake ranges dropped past 16,384** [D, confirmed]: `descriptor\host.rs`
   `texture_slots_page_written` (l.2354-2362 of chainscan 10dc357): when page writes are not made due at once
   (`watch::page_writes() & 2 == 0`), the ranges wait in `BAKE_PAGE_WRITTEN` for the next bake; after `join`, if more
   than `1 << 14` disjoint ranges remain, `kept.drain(..drop_n)` **drops the oldest**: those DirectStorage completions
   never wake their slots for the bake (a bake may sample the stand-in or old texels). Not a title write; a told
   completion lost by its consumer. Fix (Mandy#3048's idea): when over the cap, merge the closest neighbours (a range a
   bit wider is never wrong) instead of dropping. **NT1's lane (texture consumer)**; not changed on `whook`.
   **Exactly what and when [D + M]:** the ranges come from `descriptor::host::page_written` (DirectStorage writes into
   physical pages through the runtime's own views, at addresses the title has mapped: `watch::title_memory_written(..,
   pages = true)`); each texture pass moves them into `BAKE_PAGE_WRITTEN` (default `VICTORY_PAGE_WRITES` unset = mode
   1, bit 2 off), where they wait for the next one-shot bake (`texture_slots_bake_written`, which wakes the placed
   texture slots holding those bytes with `due = frame` just before the ped/decoration bake draw). Joined (adjacent or
   overlapping merged); if more than 16,384 disjoint ranges remain between two bakes, the **oldest** are dropped,
   **uncounted** (the other cap, 32,768 in `page_written` before a pass takes them, IS counted: "(N dropped)" on the
   `writes behind the guards` line). What a drop misses: a bake whose texture's DirectStorage completion was dropped
   finds its slot not due, samples the slot's previous texels or the grey stand-in, and the baked (one-shot)
   decoration keeps that until the title bakes again; ordinary frames are not affected (their rechecks find the bytes).
   **On the owner's route with today's baseline it never happens [M]:** `bench-lead-mv-upfix-x-city` (chainscan +
   upfix, the route, 600 s): every `writes behind the guards` line of the run reads 0 DirectStorage writes into physical
   pages, 0 ranges kept, 0 dropped: completions reach the textures through `lib::dstorage_wrote` -> `textold` and the
   told views, not through `page_written`, so `BAKE_PAGE_WRITTEN` stays empty. It matters only in configurations that
   route DirectStorage completions through the page-written shortcut. A counter for the 16,384 drop is the first fix
   (it is silent today).
3. **0x4E9D2AE / 0x4E9D821** (Darner's write-site list, image offsets) = **0x144e9d2ae** (in 0x144e9d290, the drawable
   submit: `or byte [D+0x9e], 1`) and **0x144e9d821** (in leaf 0x144e9d800: `or byte [M+0x31], 0x80`, model flags LOD 0) [D,
   `re-view-writers.md` rows +0x4e9d2ae / +0x4e9d821]. Not in our hook set (no tell): idempotent CPU flags on drawables
   and models in the streaming views' virtual chunks (U3: "not GPU-relevant"); with `VICTORY_TOLD_VIEWS=1` the views are
   not guarded, so they no longer fault (Darner's reason to patch them: ~1/5 of a frame's write faults on guarded pages).
   Our loader has the same mechanism as a file (`VICTORY_WRITE_SITES`, `victory-loader\src\write_sites.rs`). The census
   measures them in the views class (slot class, inside a refreshed range or not).
4. **Darner `heap_twin.rs`** (read-only, ideas only) [D, their code]: the title's 174 MB graphics heap (the transient
   pool, per-frame arenas, constant heaps = our pool C + D/E) as plain write-watched private memory plus a same-size
   twin in a GPU upload heap; before each submission the 4 KiB parts the kernel's write watch found written are copied up
   (one write-only stream; a thread of theirs does it ahead). **It tells us nothing our journal does not**: it is
   discovery (GetWriteWatch per submission, 4 KiB parts), not tells; for C/D/E we already have exact tells (the ledger)
   and the card pulls pool C (`VICTORY_POOL_PULL`); its gain is the in-place side (the card reads the twin, no CPU
   refresh), which is NM1's item 4 (D/E pulled by the card). It does not touch the streaming views (physical mappings).
   Its stated risks are ours too: the CPU rewriting bytes a submitted list still reads (frame pacing, not fences), and a
   CPU-written 4 KiB part copied over shader-written bytes (our card-unknown marks, round 20b).

## 2. The writer census (`VICTORY_WRITER_CENSUS`, whook-1; diagnostics builds; default off)

How it works: header of `crates\victory-gpu\src\wcensus.rs`. In short: sampled 4 KiB parts of the memory the refreshes
read (buffer copies by class, textures) are listened to (every tell over them recorded) for 4 drains, made read-only for
one frame (both addresses of a views page), every store into them faults, is recorded (instruction + 3 return
addresses, place and size decoded where the decoder knows the instruction, bytes changed by a single step), and judged:
TOLD (tells after it before the next drain, or tells of the before-kinds within the hold), LATE, PARTLY, UNTOLD. Our own
tells never tell a title write. `VICTORY_WRITER_CENSUS_OFF_HOOKS=1` puts the off hooks in for the census alone: "would be
told by <switch>". Kernel writes, remaps and frees give the parts back first. Lines `writer census ...` (cumulative,
every 30 s). Switches: `VICTORY_WRITER_CENSUS=all|views,tex,cached,holes,de,pool,below,other,viewsphys`,
`_PAGES` (24 a round), `_PERIOD_MS` (500), `_FRAMES` (1), `_TRAPS` (32 a part a round), `_LINE_S` (30), `_TOP` (16),
`_AT=<hex>,...` (up to 32 parts armed in EVERY round, both views' addresses: for NM1's slots). The views' share is split:
`viewsphys` = parts whose 4 KiB slot H-V1 classes PHYSICAL (up to 8 tries a refresh to find one), `views` = the rest.
Read: `python -I fault-sites\tools\wh\census.py <label>`.

(results: section 3, as the runs come)

## 3. Census results

Build **whook-1** = branch `whook` commit **c4962b7** (on chainscan 10dc357; changes only `crates\victory-gpu`, 10 files:
`git diff --stat chainscan -- crates apps`); unit tests 11 of 11 pass (`wcensus::` 5, `ledger::whook::` 1 = the
two-range copy stub run natively, `titlewrite::` 5). First linked in the shared `target\all` (sha256 f39871cf...,
logs `tools\wh\whook-1-shared-target-*.log`), rebuilt from the same commit in `target-whook` before its first run (the
lead's build-folder rule): **whook-1\victory.exe sha256 5ffcd7fa...a4f7fd9e**, tests 11/11 again. Runs queued (owner's route, Series X, 720 s, through `tools\wh\queue-census.ps1`):
`wh-census0-x-city` (before: census all + off hooks for the census alone + NM1's 12 slots armed every round) and
`wh-census1-x-city` (after 1: the same + `VICTORY_TOLD_COPIES_WIDE=1` + `VICTORY_TOLD_CACHED_WRITERS=7` +
`VICTORY_TOLD_DYN_VERTS=1` for real).

### 3.1 `wh-census0-x-city` (whook-1, before; 02:58-03:03; ENDED AT 275 s by the census itself) [M]

**The end:** an unhandled write at **0x14063a631** (`lock inc word [rax+0xde]`, an AddRef in 0x14063a460) into
0x18dfb00de, the CPU twin of NM1's slot 0x78dfb0000 armed by the census: a second thread's fault, taken while another
thread's single step had the part open, was handed on to the guards' handler, which could find the part read-only again
(the first step done) and nothing to open. Fixed in aadbf44 (such a fault is made again; a write into a given-back part
still read-only by our hand opens it; a give-back while the guards leave the block alone restores ours; an end-of-round
sweep). A run slot spent; its first 275 s are below (`python -I tools\wh\census.py wh-census0-x-city`).

294 rounds over 4,102 frames; handler 3.0 ms a second of title-thread time (48 faults, 47 steps a second); records
lost 0, tells lost 0; parts given back for a kernel write or a remap 3; saturated 353 (32 steps a part a round).

| class | parts armed (part-frames) | writes judged (title / other modules) | TOLD / late / UNTOLD | the untold writers |
|---|---|---|---|---|
| streaming views (virtual / unclassed slots) | 272 (489) | 18 / 0 | 0 / 0 / 18 | all in VIRTUAL slots, all inside the bound (refreshed) window: AddRef leaf 0x144e4e0f0 (store 0x144e4e102), Release 0x144dd1d70 (0x144dd1d92), AddRef 0x1450289e3, Release 0x144f38bb4, drawable flag 0x144e9d2ae (2 stores, same value): object metadata |
| streaming views, PHYSICAL slots | 619 (1,129) | 0 | - | no title store seen in a physical slot |
| NM1's 12 slots and their twins (armed every round) | 1,020 (1,885) | 29 / 0 | 0 / 0 / 29 | VIRTUAL at the write in this run: setters 0x1455b1d70 / 0x1455b1da0 (`[obj+0x38]` / `[obj+0x40]` = r8 and a 16-byte entry of `[[rdx+0x20]+0x88]`, called by 0x140e44f10 at 0x140e452ab / 0x140e452bc), flag 0x140e452d1 (`[obj+0xe2] = 1`): object state [D: `scratchpad\wh\dis.py`] |
| textures | 781 (1,512) | 0 | - | none |
| cached GPU memory | 811 (1,594) | 3,183 / 744 | 0 / 0 / 3,927 | the top 16 sites (1,158 writes, the line prints 16): **0 inside a range a refresh asked**: CPU state on general-heap pages a sized range also touches: counters 0x144e93e30/34 (0x144e93bd0), 0x1440d5216, 0x14325fca7/cab (0x14325fc80), pair table 0x144da9d84/8c, chunk tables 0x144dbdeb6 / 0x144dbd2dc / 0x144dbe572, 0x142a80f52, 0x1454bbc08, 0x144ebb2fc; 33 would be told by the off cached hooks |
| D/E (told) | 1,172 (2,298) | 681 / 825 | 1,353 / 152 / 1 | the one: 0x145244f39 (`mov [rbx], ebp` in 0x145244d50: a freed slab slot's free link, bookkeeping) |
| pool C | 1,255 (2,452) | 4,633 / 1,775 | 4,286 / 2,088 / 34 | "late" = told at their own list's `ExecuteCommandLists` (the submit tell), when the card reads them: in time for the console's contract, later than the next drain; untold 25 in blocks the third core gives (0x144d9efd0 / 0x144d9f200 `vmovups`, `VICTORY_TOLD_POOL_WRITERS` bit 1 would tell 1,768 of these sites' writes at allocation), 6 the page trailer 0x144e9b480 (bookkeeping) |
| D/E holes | 1 (1) | 0 | - | not sampled: the census never arms a block the guards hold |
| below the pool, elsewhere | 0 | 0 | - | not sampled |

**Read it as samples**: the views' share armed 489 part-frames of 4,102 frames (1-3 parts a round of 24); a class
with 0 untold says 0 in those parts only. The driving part (575-600 s) was not reached (the run ended at 275 s).

Builds since (all `target-whook`, all switches default off): **whook-2** = 1e9b147 (the store stubs mark GPU-view
stores, `VICTORY_TOLD_VIEWS_STORES_GPU=1`, and count them; `=count` counts only), sha256 f15c6f96...; **whook-3** =
aadbf44 (+ the census crash fix), sha256 584c429c...a2705aa; tests 12/12 (`wcensus::` 5, `ledger::whook::` 1,
`ledger::told::whook_stubs::` 1 = the store stub run natively: CPU-view store marked, GPU-view store counted only with
`count`, marked at its CPU twin with `1`, nothing outside the views; `titlewrite::` 5).

### 3.2 Cached GPU memory: does the card read any of the 3,927 untold writes? (the lead's question) [M + D]

**Not proven yet; what the evidence says, and which ranges the card can read.**
- The cached GPU memory is the title's general heap (Ghidra Q4): GPU-read arrays (structured views such as 0x1450cdb10's
  12000/12000/2000-byte arrays, ~15 VB/IB binds a frame, the 0x180-byte matrix records of 0x144fe7080) share 4 KiB
  pages with CPU state (counters, chunk tables, mutexes, per-thread graphics contexts).
- **What the card reads there = the refresh requests**: a host copy over cached memory is refreshed only over the ranges
  the lists bind (sized views; root views without a size run to the buffer's end, "tails").
- **Census0 (byte level, 275 s):** the 16 top untold sites (1,158 of the 3,927 untold writes) all lie **outside the
  refresh range their part was sampled from** (`inside the refreshed range 0`): counters 0x144e93e30/34, 0x1440d5216
  (`lock or` bit sets), 0x14325fca7/cab, pair table 0x144da9d84/8c, chunk tables 0x144dbdeb6 / 0x144dbd2dc /
  0x144dbe572, pointer tables 0x142a80f52 / 0x144ebb2fc, 0x1454bbc08 (16-byte stores) [D: each instruction read]. That
  range is one binding's; another binding over the same bytes was not looked at by whook-1's census.
- **Round 28A (page level, `r28a-cached-verify2`, open world):** of the 4 KiB pages the kernel found written each frame,
  482 were in no range any list declared that frame or the one before (CPU state), 24 in copy envelopes (never
  declared), and **2.2 inside sized ranges + 2.3 in root-view tails**: those are the pages the card can read. Their
  writers were the four families: 0x140e81c80 (the lock-free pool's reset), 0x144fe7080 (the matrix records),
  0x1401aa7f0 (store 0x1401ab400, the 0x70-byte records) - **all three hooked** (`VICTORY_TOLD_CACHED_WRITERS=7`, off)
  - and the chunk tables (0x144dbd700/0x144dbda30) where they share a sized range ("0.5-1 page a frame"). Census0's
  off-hook tells covered 33 untold writes: those families.
- **So the ranges the card can read** are the sized views and the root-view tails over the general heap; the writers
  known to land in them are the three record writers (hooked, switch) and, possibly, the chunk tables (byte level
  open: a chunk table entry and a GPU-read array in one 4 KiB page is no proof that the card reads the entry).
- **The proof (built, not run): whook-4's census records every refresh read (any class, any copy) over its armed
  parts during the round (`T_READ`), and for each write says "read by a refresh in its round" and, per class, the
  untold writes so read ("writes a refresh read in their round N, of them UNTOLD M (bytes)").** M = 0 over the route
  for cached memory, with the three record writers and the dynamic vertices told, is the proof asked for; M > 0 names
  the writers to hook. Byte level, sampled parts, one route: the class's own net (`VICTORY_TOLD_CACHED`) stays the
  backstop when it goes live.

**whook-4** = 7511247 (+ `VICTORY_TOLD_D_FIXED=1` 15ce3e3; the census records what the refreshes read over its parts,
`T_READ`, and splits the off hooks' coverage of untold writes), sha256 f59e11f5...58350a72, tests 14/14 (+
`ledger::whook::the_call5_stub_calls_through_with_five_arguments_then_tells_four` natively,
`the_d_fixed_store_is_found_from_the_bumped_counter`). To run after wh-census1 (set `after2`).

(wh-census1 on whook-3 was queued at 03:10 and stopped by the lead at 05:15 before its turn: not run.)

## 4. Hooks built (WH1)

- `VICTORY_TOLD_VIEWS_STORES_GPU=1|count` (whook-2 on, default off; commits c37e4a6, 1e9b147): the round-15 views
  store stubs (instance transform 0x144f14830 at its `ret` 0x144f1486b, hide 0x140a124e0 at 0x140a12573, half 0x1455c76f0
  at 0x1455c7736) also mark a store through the GPU view, at its CPU twin's 4 KiB part (word RS_DELTA = GPU view start
  - CPU view start); the drain tells it and `told::tell` stamps both views. `count`: counted, not marked (the state
  without the switch, measured). Line `told views, the instance writers' stores through the GPU view ... per frame`.
  Native test `ledger::told::whook_stubs`. Found by NM1's `nm-vv2-x-city` (section 1, the PHYSICAL-slot row).

- `VICTORY_TOLD_COPIES_WIDE=1|2` (whook-1, default off): the title's memcpy/memmove/memset import stubs get a second
  range (two-range stub `ledger::copy_stub_wide`, unit test
  `ledger::whook::the_wide_copy_stub_tells_a_destination_in_either_range_only` runs it natively): `1` the views' address
  range `[0x1_0000_0000, 0xd_0000_0000)`; `2` widened to every cached GPU memory allocation too (`gpu_cached_region`;
  the cached memory is the title's general heap, so `2` calls through most heap copies: measure first). Told after the
  bytes through `told_src` (the views' journal, the cached stamps, textures); the in-place wc arena left out. Line `told
  copies wide` every 5 s (copies, KiB, of them into no class / into cached memory, arena copies left out, the range).

## 5. Processes run while another run was in the game

- (WH1) 01:00-01:20 while `dl-x1-prison` was in the game: `git worktree add`; reading source and notes; `Select-String`
  / `rg` over one finished run's stderr.log (bench-lead-mv-upfix-x-city, first 1,000 lines); the build only through
  safe-build.
- (WH1) 01:20-03:20, while `nm-vv1`, `rt-hwx4-prison`, `pw-base1`, `nm-vv2`, `pr-tprio1`, `tn-pic1`, `tn-tb1`, `tn-eq0`
  were in the game: small Python edits of my own source files (seconds); `git commit`, `git merge-tree` (no worktree
  change); `scratchpad\wh\imports.py` (the exe's PE headers and import tables, a few KB); `grep` over NM1's running
  `bench-nm-vv2-x-city\stderr.log` (read only, seconds); `tools\vw\fn.py` twice (~02:21 and ~03:04: reads the exe once,
  disassembles single functions, a few seconds of one core); `scratchpad\wh\dis.py` (~03:05, a few hundred bytes of the
  exe); `tools\wh\census.py` over my own run's log; process listings (`Get-CimInstance`, `tasklist`). Every build only
  through safe-build (whook-1 twice, whook-2, whook-3 twice, whook-4).
