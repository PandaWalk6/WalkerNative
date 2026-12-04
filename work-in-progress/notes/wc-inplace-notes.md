# The wc arena in the card's memory (`VICTORY_WC_INPLACE`), round 27: census, allocation, routing, verify

Source tree: `candidate-5080-graphics-noback\source` (round 26b + this round). Backups of every file this round edited
sit beside it as `<file>.bak-r26b`. New files: `crates\victory-gpu\src\wcread.rs` (stage 1, the census) and
`crates\victory-gpu\src\wcinplace.rs` (stage 2). Scratchpad (edit helper, log scripts `census.py`, `verify.py`):
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r27\`.

Tags as in `zero-copy-feasibility.md`: **[M]** measured here (run named), **[D]** disassembly or source, **[I]** inferred.

## 0. Short answer

- **Stage 1 (census): built and run on both saves. Verdict: NO-GO for `=1` as the layer stands; conditional GO after
  four layer changes (section 5).**
  - Our own CPU reads of the arena are 15-16 MiB a frame today; **11.6-14.2 MiB of it disappears in place**
    (refreshes, compare-before-send, landings' merges; with them the wc class's ~315-330 kernel askings a frame).
    **What stays is 0.9 MiB a frame indoors and 4.7 MiB a frame in the open world** (texture readbacks of the water maps 3.7, per-draw constant fills 0.65-0.8, title copies, the address
    directory, texture hashes): 23-120 ms a frame at BAR read speed. That alone is no-go.
  - **The title's own reads: indoors ~3 pages / ~80 loads a frame** (a height-field query 0x140047640; and
    0x14082c84f reading back a 6.4 KB GPU-written buffer); **in the open world ~1,800 single 4-byte loads a frame**, 98 %
    from the water-map sampler 0x1451de620 (`vmovss xmm0,[rsi+rax]` after a texel-address call): ~7 KiB of bytes, but
    each an uncached load at 1-2.4 µs = **~2-4 ms a frame of title CPU time** in BAR. Of the pages the title touches in
    the arena, ~0.5 % (prison) to ~20 % (open world, the water maps) are touched first by a read.
  - **Textures in the arena: 94-95, 31.4 MiB, spread from offset 0x10000 to 0x4c720100** (the whole arena), so they
    cannot be kept out by a split of the arena; in BAR they have no write watch.
- **Stage 2: allocation + routing + verify built and run live on both saves; `=1` refused (fail closed).**
  - The allocation works at the arena's own allocation: the host device does not exist then (the title configures
    graphics memory and allocates the arena before it creates its device), so the trial **creates the device there**;
    1277 MiB GPU-upload heap + one placed buffer, mapped at 0x1f7d5970000 (64 KiB aligned, above 2^40), 0.8 s,
    +1277 MiB of card memory, every check passed; given back (verify hands the title nothing).
  - **Routing: 3,200-4,400 binds of the arena a frame, every one resolvable in place** (no bind straddles the arena's
    end or the shared window, no root CBV misaligned); the constant fills are the exception (section 4.2).
  - **Verify: bound ranges the title changed between submit and the card's end, over bytes that were not zero: 0.01 a
    frame in the open world and 0.04 indoors** (verify alone; 18 and 83 in a 75 s run, of ~800-1,100 ranges compared a
    frame), all in buffers the title fills through the frame and binds whole (the palette's 3 instances, a second
    3-instance buffer of 0x2e000, small records): the signature of filling ahead of later draws, not of rewriting what a
    draw reads, **but the verify sees bound views, not what draws read, so the gate (zero) is not met as measured.**
    Card lag: mean 0.03-0.06 frames, most 1.
- Switches off: the census and verify cost one relaxed atomic load at each hook; nothing else changes (the control
  run, section 8).

## 1. What was built

| switch | build | what |
|---|---|---|
| `VICTORY_WC_READ_CENSUS=1` | diagnostics | our reads of the arena by call site; the title's reads sampled with `PAGE_GUARD`; textures in the arena; the title's fence-skip flag and palette record |
| `VICTORY_WC_READ_CENSUS_COUNT=1` | diagnostics | with the census: every title load from a sampled page counted (a single step after each, the page guarded again) |
| `VICTORY_WC_READ_CENSUS_MB` (160), `_EVERY_MS` (1000), `_DELAY_S` (20), `_COUNT_MOST` (50000) | | the census's sample size and pace |
| `VICTORY_WC_INPLACE=verify` | any (routing count: diagnostics) | the allocation trial at the arena's allocation; binds counted as in place would resolve them; the compare |
| `VICTORY_WC_INPLACE_VERIFY_KB` (512) | | bytes compared a submission (64 KiB of a range at most, rotating) |
| `VICTORY_WC_INPLACE=1` | any | **refused, fail closed**: the trial runs, a warning says why, the arena is made as today |

Files touched (all with `.bak-r26b`):
- `victory-gpu`: `lib.rs` (two modules, one export `wc_inplace_arena`), `host.rs` (`read`: our reads counted;
  `defer_refresh`: binds; `defer_fill`/`defer_constants`: fills; the submission's hashes after the refreshes; the card's
  end in the landing of flights, a settle and a waited submission; the 5-s lines), `watch.rs` (the handler calls the
  census first; `kernel_writing` disarms; `census_guard`/`census_unguard`), `ledger.rs` (`told_region` tells the census
  the arena), `inplace.rs` (the window), `texture.rs` (textures in the arena; the in-place hash read), `shadow.rs`
  (`gpu_writes` marks GPU-written blocks; `held_digest`), `ledger\told.rs` (mode 3's compares counted), `land.rs` (the
  merges' reads), `descriptor\host.rs` (record compares counted), `lockmeter.rs` (`code_name_of`).
- `victory-hle`: `modules\xmem.rs` (the trial call at the arena's `XMemVirtualAlloc`; it never hands a pointer).
  `modules\xmem\wc_arena.rs` is unchanged (backed up only).

Lines:
- `wc read census (VICTORY_WC_READ_CENSUS=1, round 27) on ...` once; every 5 s `... OURS per frame: X MiB read from the
  arena (... ms at BAR speed), by call site: [...]; shaders declared to write ...; textures whose memory lies in the
  arena: N, M MiB, at arena offsets ...`, `... TITLE sampled: R rounds, B blocks ... 4 KiB pages first touched: by the
  title read .. written .., by ours ..; scaled to the whole arena, per frame: title reads ..; readers ..; writers ..;
  title reads by what lies there ..; by 16 MiB ..; samples ..; odd ..`, `... the TITLE's loads from sampled pages ...: N
  ..., scaled ... loads a frame (... ms a frame at 1.0-2.4 us an uncached load); by function [...]`, `... the title's
  globals: fence-wait skip flag ... set in A of B rounds; the palette's lock record 0x147be0330 showed N pointers`.
- `wc in place (round 27): the arena's card buffer made and mapped ..., every check passed cpu=.. gpu=.. bytes=..
  aligned_64k=.. above_2_40=.. device_made_here=.. ms=.. budget_mb=.. used_mb_before=.. used_mb_after=..`, then `wc in
  place: ON as verify ...` or the `=1` refusal, or `wc in place: no card buffer for the arena (why); the arena is made
  as today`.
- every 5 s `wc in place (VICTORY_WC_INPLACE=verify, round 27), per frame: in place 0 MiB ...; binds of the arena that
  would resolve in place .. of ..; by kind [...]; not in place: ...; constants filled by the CPU from the arena ...;
  COMPARE ...: same .., WRITTEN AFTER SUBMIT OVER LIVE BYTES (the reuse hazard: 0 is the goal) .., written after submit
  into bytes that were zero at submit (filled ahead) .., ranges shaders may write .., ...; at submit: the copy already
  different .., all zero .., over the budget ..; frames from submit to the card's end ...; hazards by buffer ...;
  samples ...`.

## 2. Stage 1: the census

### 2.1 How it measures

- **Ours, exactly.** `host::read` is the chokepoint of title-memory reads (`copy_mapped`, `read_into`, `read_or_zero`
  and so on; it was `#[track_caller]` already in diagnostics builds). `wcread::ours(at, len)` counts the bytes inside the
  arena by `std::panic::Location::caller()` (a lock-free 512-slot table), so the site is the first caller outside the
  track-caller chain. Direct readers beside it are counted where they read: mode 3's 4 KiB compares (`told.rs`), the
  in-place texture hash (`texture.rs`), the landings' `safecopy::merge` (it reads title memory 32 bytes before it stores),
  the descriptor records' `safecopy::changed`.
- **The title, sampled.** A thread of its own, 20 s after the arena exists, once a second: 2,560 blocks of 64 KiB (160 MiB,
  12.5 % of the arena, rotating) get `PAGE_READWRITE | PAGE_GUARD` under the guards' lock (blocks the guards hold or leave
  alone untouched; the shared window and the three `VICTORY_DEMAND_READBACK` windows left out) for one frame (the frame
  number moves on twice, at most 250 ms). The first touch of each 4 KiB page raises `STATUS_GUARD_PAGE_VIOLATION`; the
  handler (first in `watch`'s) records read/write, the thread and 8 unwound frames, and continues (the system already
  dropped the bit). Who = the first frame in the title's image or in ours (system modules and hook stubs skipped, so the
  title's `memcpy` counts as the title's). Kernel writes for the title disarm their blocks first. Afterwards
  `census_unguard` sets plain read-write again under the guards' lock (no `VirtualQuery`: inside the arena's big region it
  walks to the region's end).
- **Counting loads** (`_COUNT=1`): after a title-code read fault the trap flag is set; the single step guards the page
  again, so every load of a sampled page faults and is counted (re-guarding stops before the round's unguard, under the
  armed set's lock).
- **Scaling:** pages (or loads) × arena blocks / Σ(blocks armed × frames held).
- **Limits:** first touch per page per round for the page classes (a page the title writes and then reads in the same
  frame is a write); our first touches are mostly after the title's writes, which is why ours are counted exactly at the
  call sites instead.

### 2.2 Results (gameplay, per frame)

Runs: `bench-wcip-census-mandy` (open world, census alone), `bench-wcip-verify-mandy` (open world, census with load
counting and verify), `bench-wcip-verify-prison` (indoor prison save, the same). Means over the 5-s lines from the
scene's start on (`census.py`, `verify.py` in the scratchpad). The verify's own reads (`wcinplace.rs:321`, 12-50 MiB a
frame) are left out below.

**Ours, by call site [M]** (MiB a frame / calls a frame):

| site | what it is | open world | prison | in place |
|---|---|---|---|---|
| `shadow.rs:6041` | `Shadow::copy`: the refresh, title → the copy's CPU side | 6.35 / 278 | 6.90 / 326 | **goes** |
| `shadow.rs:5949`, `:5995` | the refresh of runs a landing was noted in (title read, compared) | 2.33 / 323 | 3.46 / 340 | **goes** |
| `shadow.rs:4793` | compare-before-send (the take) | 0.48 / 33 | 0.42 / 34 | **goes** |
| `land.rs:631` | the landings' merges (`safecopy::merge` reads title memory before it stores) | 2.44 / 708 | 3.40 / 946 | **goes** (shader writes land in place) |
| `texback.rs:217` | texture readbacks (the water maps): `read_into` of the whole title allocation before tiling the texels in | **3.68** / 14 | 0.06 / 0.2 | stays (fixable) |
| `host.rs` `Batch::fill` (10557/10563 in r26b numbering) | per-draw constant snapshots (`draw.rs:5935` table CBVs, `:1673` root CBVs) into upload memory | **0.78** / 640 | **0.66** / 514 | stays (fixable) |
| `memory.rs:544` | the address directory's pages (`VICTORY_PROBE_RAYS` path) | 0.08 / 21 | 0.09 / 24 | stays (fixable) |
| `host\place.rs:99`, `:87`; `host.rs` `Step::Copy` | the title's buffer copies run on the CPU | 0.07 / 20 | 0.11 / 24 | stays (fixable) |
| `texture.rs:1543`, `:1859`, `:2033`, `:1676` | texture hashes, fingerprints, probes | 0.05 / 1 | 0.06 / 3 | stays |
| **all** | | **16.3** | **15.2** | **goes 11.6 / 14.2; stays 4.66 / 0.98** |

The guard sampling agrees: our first touches are `victory_safe_copy_at < host::read_here` (refreshes) and
`victory_safe_merge_at < safecopy::merge < land::piece` (landings); 19-89 thousand of them (of 48-166 thousand) in
blocks shaders were declared to write.

**The title, sampled [M]:**

| | open world | prison |
|---|---|---|
| rounds (2,550-2,560 blocks of 64 KiB, 2 frame numbers each) | 129 / 128 | 130 |
| 4 KiB pages first touched: title read / title write | 5,007 / 20,529 (census run); 4,700 / 19,217 | 99 / 18,867 |
| scaled to the whole arena: pages first read a frame | **~150-160** | **~3** |
| **title loads a frame** (counted, `_COUNT=1`) | **~1,800** (57,061 counted in 126 rounds; bursty: a round sees the water's blocks 1 time in 8) | **~80** (2,648 counted; bursts up to ~2,000) |
| who | 98 %: **0x1451de620** (callers 0x1451dd1e2..0x1451de2e9): after a texel-address call `[vtable+0x30]`, one `vmovss xmm0,[rsi+rax]`: a CPU sampler of the water maps (the textures `texback` lands); the rest: 0x140047640 | **0x140047640** (callers 0x144e60a4c/ae7/b1e/b39, 0x14124e055/080): `movzx word [rdx+r10*4]` and `+2`, two u16 per sample converted to float: a height-field query; 0x140b96b8f (5 pages), **0x14082c84f reading a GPU-written 6.4 KB buffer 0x98be71430** (a readback) |
| where | arena +0x45000000..+0x47000000 (0x98d…-0x98f…), "no buffer" (textures without staging) | +0x16000000, +0x43000000 |
| title reads of GPU-written blocks | 7 pages in the run | 11 pages |

**Textures in the arena [M]:** 94-95 (those the layer made a staging buffer for), **31.4 MiB**, at arena offsets
**0x10000 .. 0x4c720100**: all over the arena, among the buffers. The GPU-written ones without staging (the water maps)
come on top.

**The title's globals [M]:** the fence-wait skip flag `[0x1475e7620] & 1` was set in 0 of 166 (open world) and 0 of 162
(prison) rounds; the palette's record 0x147be0330 showed exactly 3 instances.

### 2.3 What disappears in place, and what stays

- **Goes (11.6 MiB a frame open world, 14.2 prison):** everything of the copy path: the refresh, its compares, the
  takes, and the landings' merges (in place the card's writes are in the title's memory already). With them go the wc
  class's kernel askings: **315 askings / 558 MiB a frame plus the nets' 35 / 134 MiB** (`discovery (round 26)` line,
  `wcip-census-mandy`), the lock windows, the retained set, the demand windows over the arena.
- **Stays, as the layer is built today (4.66 MiB open world, 0.98 prison):**
  - **texture readbacks** (`texback.rs:217`, 3.68 MiB open world): reads the whole title allocation to keep bytes the
    subresources do not cover, then tiles the card's texels in. In place: tile on the card straight into the in-place
    buffer (what the console's GPU does), or write only the covered bytes; no read either way.
  - **per-draw constant fills** (0.66-0.78 MiB, 500-640 fills a frame): constants in the arena that a CBV cannot name
    (the title's 16-byte alignment) are copied by the CPU into upload memory at submission. In place: a CBV on the
    in-place buffer where the source is 256-aligned, else a card copy (in-place buffer → a default-heap scratch) in the
    list.
  - **the title's buffer copies run on the CPU** (0.07-0.11 MiB): card copies between placed buffers.
  - **the address directory** (`memory.rs`, 0.08-0.09 MiB): name the in-place buffer instead of copying pages.
  - **textures** (0.05 MiB of hashes a frame now): in BAR there is no write watch, so "changed?" falls to the hash at
    every use for unwatched memory (tens of MiB of BAR reads a frame: impossible). They need tells (the unlock hook
    sees texture locks, r26b's 0x143259290; kernel writes are noted; our own landings), and detile reads with streaming
    loads (MOVNTDQA, ~2 ns a byte).
- **The title's own loads stay whatever we do:** ~1,800 a frame in the open world (water sampler), ~80 indoors
  (height field). In bytes ~7 KiB, but each an uncached BAR load: **1.8-4.3 ms a frame of title CPU time in the open
  world**, 0.1-0.2 ms indoors. Whether that reaches the frame depends on where those jobs sit (not measured: needs `=1`).

### 2.4 Go / no-go

The study's rule: in place needs CPU reads of in-place memory at tens of KiB a frame or less (ours after what in place
removes, plus the title's).

| | ours that stay | title | at BAR speed (25 ns a byte; 1-2.4 µs a load) | verdict |
|---|---|---|---|---|
| open world, as built | 4.66 MiB | ~1,800 loads (~7 KiB) | ~120 ms + 2-4 ms | **no-go** |
| prison, as built | 0.98 MiB | ~80 loads | ~26 ms + 0.2 ms | **no-go** |
| both, after the four fixes of §5 (texback, fills, title copies, directory on the card) and textures by tells | ~0.05 MiB (texture detiles on change, streamed: ~0.1 ms) | as above | open world ~2-4 ms (the water sampler), prison ~0.3 ms | **conditional go**: indoors clear; open world costs the title 2-4 ms of loads, to be measured under `=1` |

So: **no-go now; go for the layer work of §5 first**, and the open world's water sampling is the one cost no layer work
removes.

## 3. Fences, the palette, and the reuse hazard

- **Where the title's fences are signalled today:** `host.rs` "late" design (`late()` doc) and the relay thread's landing
  (`Host::relay_land`, and `settle` for the settled path): a flight's `Late::Signal(fence, value)` items are set by
  `crate::fence::set` **after** the host fence says the card has run that flight; bottom-of-pipe writes (`Late::Write`)
  likewise; "a fence signalled on a queue while flights are in the air is set behind them". So **every buffer the title
  reuses after waiting on its own fence is safe in place**: the console contract holds.
- The unprotected reuse is frame pacing: the palette (3 instances by `frame % 3`, locked at the frame's start 0x142bd24f0,
  unlocked at its end 0x142bd2570) and the frame-long windows of 0x14501ea20 and 0x1416ef290.
  - **[M] the palette's record showed exactly 3 pointers** (0x95ff50000, 0x9601d0000, 0x960450000, 0x280000 each;
    `wcip-verify-mandy`).
  - **[M] the fence-wait skip flag `[0x1475e7620] & 1` was never set** (0 of 166 rounds read, open world).
  - **[M] the card is not frames behind here:** from a submission's refresh to the card's end, mean 0.02-0.03 frames, most
    1 (both saves). So the palette's N = 3 has two frames of slack.
- The verify measures the hazard directly (section 4.3). The throttle the study proposed ("frame F+1 waits for the card
  to finish F-1") is **not built**: with the card within a frame and zero live-byte rewrites measured, it would never
  wait; it belongs with `=1` as a counted guard.

## 4. Stage 2

### 4.1 Allocation

- **Where:** victory-hle `XMemVirtualAlloc`, the branch that today maps the arena (`wc_arena::selected(size)`: base 0,
  commit, read-write, the 0x400 write-combined bit, `VICTORY_WC_ARENA_MB`), calls `victory_gpu::wc_inplace_arena(size)`
  first (`wcinplace::arena_allocation`). It returns the CPU address to hand the title, or `None`; this round it always
  returns `None`, so the arena is made exactly as before below it (`debug_assert`).
- **The device does not exist then [M].** The title calls `D3D12ConfigureVirtualMemoryX` and allocates its heaps
  (0x141e1cf60) 0.17 s into the run, before `D3D12XboxCreateDevice`. `crate::host::host()` creates the host device on
  first use, so the trial **makes it there** (`device_made_here=true`). Nothing in its creation depends on the title's
  device call; the runs show no new warning and the same picture.
- **What it makes:** `CheckFeatureSupport(OPTIONS16).GPUUploadHeapSupported` (via `Host::mapped_card_memory`), the card's
  budget (fail if use + the arena would pass 80 %), `CreateHeap(GPU_UPLOAD, size rounded to 64 KiB, ALLOW_ONLY_BUFFERS)`,
  one buffer placed at 0 over all of it (`ALLOW_UNORDERED_ACCESS`, COMMON), `Map` with an empty read range. Checks
  before any pointer would leave: 64 KiB aligned; at or above 4 GiB (the arena has no 32-bit flag); below 2^40 if
  `VICTORY_BVH_BUILDER=1` (the BVH builder refuses higher); the GPU address 256-aligned; `VirtualQuery` committed over
  the whole size. A heap (not a committed resource) so that `inplace::Placed { buffer, heap, gpu, bias }` can carry it.
- **[M] `wcip-verify-mandy`:** `cpu=0x1f7d5970000 gpu=0x2e0000000 bytes=1339031552 aligned_64k=true above_2_40=true
  device_made_here=true ms=824 budget_mb=15209 used_mb_before=15 used_mb_after=1292` (the prison runs: the same shape).
  Above 2^40, as the probe said: ray tracing must stay off with `=1`.
- **A hybrid arena (in place for buffers, ordinary for the rest) cannot be routed in the HLE.** The arena is **one**
  `XMemVirtualAlloc` of 1277 MiB; the title's own sub-allocator places buffers and textures inside it (textures from
  +0x10000 to +0x4c720100, the water maps at +0x45..+0x47000000, buffers everywhere). The HLE sees no kinds. A contiguous
  split ([BAR prefix][ordinary suffix], the suffix placed right after the `Map()` range, which the probe saw free) could
  be built but would not separate the classes. Steering the title's sub-allocator needs a title hook.
- **The shared section window** (`VICTORY_WC_ARENA_WINDOW`) and the demand-readback windows over the arena exist to land
  GPU writes and fetch them on a CPU read; in place both are moot (the card's writes are in the title's memory), and
  `=1` must drop them (no bind lies in the window, §4.2).

### 4.2 Routing

- **Built (verify):** `HostList::defer_refresh` (every new bind's refresh) calls `wcinplace::bound(copy, address, len,
  kind)`: a range in the arena is what in place would bind (the arena's buffer, offset = address - base). Counted by
  kind, and as "not in place" if a root CBV is not 256-aligned from the base, if it touches the shared window, or if it
  runs past the arena's end. `defer_fill` / `defer_constants` count the CPU constant fills from the arena (`filled`).
- **[M] every bind resolves:** open world **4,378 binds a frame** (1,015 MiB of bound views), prison **3,278** (892 MiB):
  indirect arguments 2,340 / 2,763, table buffer views 1,396 / 1,098 (most of the bound bytes), vertex 10 / 9, index 27 /
  24, root SRVs 8 / 7, title memory by address 15 / 8, other 17 / 29. Not in place: 0 root CBVs misaligned, 0 in the
  window, 0 past the end. The constant fills (snapshots, not binds) are the exception: **613 a frame, 0.77 MiB, from the arena (open world,
  `wcip-verify2-mandy`; prison 512, 0.66 MiB), of which 270 (44 %; prison 164, 32 %) start 256-aligned from the arena's
  base** (a CBV could name the in-place
  buffer there); the rest need a card copy in place.
- **For `=1` (not built):** in `shadow::lookup` (title buffers) and `loose` (windows), a range inside the in-place arena
  gets `Shadow::placed(Placed { buffer: arena buffer, heap, gpu: arena_gpu + (start - base), bias: start - base }, start,
  len, window)`. `Shadow::placed` already makes `refresh`, `update`, `gpu_writes` and the copy-backs no-ops, marks the
  copy not watched and not counted; every view is made on `shadow.buffer` at `offset()` = address - base, and each
  `Placed` holds the heap. Resource states: a GPU-upload buffer behaves as a default buffer (COMMON, implicit promotion
  to vertex/index/constant/SRV, UAV with UAV barriers; the probe's debug-layer run was clean); a title copy INTO the
  arena on the card needs COPY_DEST on the arena buffer and back; a CPU write there is fast (BAR writes), only CPU reads
  are the problem.

### 4.3 Verify

**How (built):** after a submission's refreshes, before its lists go to the card (`host.rs`, beside the told check),
the ranges it binds in the arena are sampled (`VICTORY_WC_INPLACE_VERIFY_KB` = 512 KiB a submission, 64 KiB of a range
at a rotating offset, from a rotating first range): the title's bytes are read (ordinary memory: cheap) and kept with
their hash, and the copy's CPU side is hashed against them. When the card has run the submission (the relay's landing of
its flight, a settle, or the submission waited for) **and before the title is told** (its fences and bottom-of-pipe
writes are set later in the same landing), the title's bytes are hashed again. In place the card reads the title's bytes
when it runs, so a range that changed between the two is one the card would have drawn with other bytes than the copy
path did. Classes: the same; **changed over bytes that were not zero at submit** (the reuse hazard proper); changed only
where the bytes were zero at submit (filled ahead); ranges shaders may write (landings change them); gone. At submit:
the copy's CPU side already different (the told path's matter), all zero (bound, never written). Differences carry the
bind's kind (the refresh's `REFRESH_KIND`), the buffer and where in it they changed.

**[M] results (gameplay means a frame):**

| | open world, verify alone (`wcip-verify2-mandy`) | open world, with the census (`wcip-verify-mandy`) | prison, with the census (`wcip-verify-prison`) | prison, verify alone (`wcip-verify2-prison`) |
|---|---|---|---|---|
| binds resolvable in place / all | 4,294 / 4,294 | 4,378 / 4,378 | 3,278 / 3,278 | 3,210 / 3,210 |
| ranges compared (MiB) | 1,099 (6.9) | 1,235 (25.2; budget 2 MiB then) | 833 (6.0) | 819 (5.9) |
| same when the card was done | 918 | 1,044 | 777 | 771 |
| **changed over live bytes (the hazard)** | **0.01** (18 in the run) | **0.11** | **0.03** | **0.04** (83 in the run: kind "other" 48, table buffer views 34, root SRV 1) |
| changed only where zero at submit | 0 | (not split then) | 0 | 0 |
| ranges shaders may write | 182 | 191 | 56 | 47 |
| copy already different at submit (told path) | 4.4 | 6.9 | 6.6 | 7.0 |
| all zero at submit | 147 | 185 | 85 | 90 |
| frames from submit to the card's end, mean / most | 0.03 / 1 | 0.03 / 1 | 0.06 / 1 | 0.06 / 1 |
| verify's cost on our threads | 8.3 ms | 26 ms | 7.3 ms | 7.9 ms |

**What the differences are [M, I]:**
- **Where:** all in buffers the title fills through a frame and binds whole: a **3-instance buffer of 0x2e000 bytes**
  (0x994c6e580, 0x994c9c580, 0x994cca580: +0x2e000 apart, the palette's pattern; bound as **table buffer views**), the
  **palette's third instance** (0x960453340+0x10000, inside 0x960450000+0x280000), small 64 KiB buffers bound by other
  paths (kind "other": 36-38 bytes of one 64-byte record changed, e.g. 0x990ba0380+0xfc80..0xfcb7), and, with the census
  on, 256 KiB ring entries at +0x16e7..+0x16e9xxxx.
- **How:** a few dozen to a few thousand bytes, mostly sparse (e.g. 176 bytes changed across 0xc28..0x1036c), in parts of
  the bound view later than the submission's start, the card done 0-1 frames later. Indoors (verify alone) also the
  palette's three instances themselves (0x96048ef80, 0x95ff7de80, 0x95ff8ae40, 0x9601e3cc0: up to 7,203 bytes of a 64 KiB
  sample, i.e. entries filled after the draw that bound the range went out).
- **Reading [I]:** the signature of a frame-long lock window filled while the frame's submissions go out (the palette's
  and 0x14501ea20's windows, r16/r18): a draw binds the whole instance and reads only the entries written before its
  submit; the title writes later entries (over the bytes of three frames ago) for later draws. On the console the card
  reads these same bytes when it runs, so if a draw read them the console would show it too. **But the verify sees bound
  views, not what each draw reads, so it cannot prove those bytes unread.** The gate ("zero differences in gameplay") is
  therefore **not met as measured**, and `=1` stays off.
- **The census raises them** (0.11 against 0.01 a frame): its guard faults slow the title's writers and our threads, which
  widens the window between submit and the card's end.
- **The card is not behind:** a submission's ranges were checked within the same frame in 97 % of cases (mean lag
  0.03-0.06 frames, most 1). So frame-paced reuse with N >= 2 instances is covered by a frame of slack today.

**Next for the gate:** compare what draws read. For vertex and index binds the drawn extent is known at the draw
(count × stride); for table buffer views, a card-side check (the study's §7: at the draw, copy the bound range from a
heap opened on the title's ordinary memory and from the copy into readback, compare after the fence) sees exactly what
the card would read in place at that moment.

## 5. What `=1` needs (in order)

1. **The four CPU readers moved to the card** (§2.3): texture readbacks tiled on the card into the in-place buffer (or
   written without the read), per-draw constant fills as CBVs on the in-place buffer or card copies, the title's buffer
   copies as card copies, the address directory naming the in-place buffer. Each is measurable with the census as it
   is (the site's MiB go to 0 under verify).
2. **Textures in the arena by tells** (unlock hook for texture locks, kernel writes, our landings), detile reads
   streamed; never the hash-at-every-use path over BAR (count it and fail closed if a texture in the arena reaches it).
3. **The HLE hands the pointer** (`wcinplace::arena_allocation` returns `Some`): no `wc_arena::map`, no `told_region` (the
   wc class leaves the ledger), no window, the `wc+` demand windows ignored, `VirtualFree` / `VirtualProtect` of the
   range refused by the HLE (the title never frees it; protection fails with error 87 anyway), the heap kept for the
   process.
4. **Routing as in §4.2**, with the census, the guards, the demand windows and the probes kept off the range
   (`VirtualProtect` fails there).
5. **A counted throttle** (the title's next frame waits until the card has run frame F-1), expected never to wait (card
   lag 0.02-0.06 frames measured).
6. **The gate again:** a verify that sees what draws read, not what they bind (§4.3), then `=1` with captures at full
   size on both saves, askings and frame time against off, and the water sampler's cost measured in the open world.

## 6. Foxhound's BAR failures

- Their `VICTORY_WC_BAR=1` (and ours, `shadow.rs` `wc_bar`, the same idea) is **not** in place: each wc title buffer
  gets one copy in BAR, and the refresh writes title bytes into it at submission; shaders read and write that copy, and
  nothing comes back. Their docs give only the symptom ("flicker, broken faces", `repo\docs\findings.md:148`); no cause
  is written down. Ours names one mechanism in its comment: "a refresh writes whole pages, so a page the title writes
  takes back what shaders wrote in it" (skinning output erased: broken faces); and one copy rewritten at submission
  while earlier submissions still on the card read it flickers by construction.
- True in place removes both: there is no refresh (nothing writes over the card's results; they are in the title's
  memory), and the card reads what the title wrote, so the race left is the title's own reuse, which the verify
  measures (§4.3).
- Their `SEND_BAR` (send buffers filled through BAR: 8-9 ms instead of 3 for 73-93 MB) is a caution for the title's own
  writes in place: about 10.6 MiB a frame are written into the arena (r25), scattered; the probe's 1.5x for scattered
  32-byte stores suggests +0.5-1 ms of title time; not measured in the game.
- The probe's "CPU and card writing one 64-byte line: the CPU's write lost" stays a risk only where the title packs CPU
  and GPU data into one line; the census saw the title read GPU-written blocks (0x14082c84f, a 6.4 KB readback buffer)
  but not write them.

## 7. Risks

- **The verify compares bound views, not what draws read** (§4.3): its differences overstate the hazard; a zero would
  have been a proof, the small non-zero is not a disproof.
- **The census's title side is sampled** (12.5 % of the arena a round, first touches; loads counted only from title
  code, not through `memcpy`); bursty readers (the water sampler) average out over ~8 rounds, so a 60 s run sees each
  block ~7 times.
- **The trial creates the host device at the arena's allocation** (before the title's device). The runs show nothing
  different, but it moves an initialisation ~0.5 s earlier in every verify run.
- **The verify costs 7-26 ms a frame** on the submitting and relay threads (hashing 6-25 MiB a frame): a measuring
  mode; `VICTORY_WC_INPLACE_VERIFY_KB` trades coverage for cost (default now 512 KiB a submission, 64 KiB a range).
- **Above 2^40:** the `Map()` range is always there; ray tracing must stay off with `=1`.
- **Device loss in place:** with `=1` the title's arena would be card memory; a removed device takes the title's data
  with it (today the title's memory survives). Not a concern for verify.

## 8. Runs

All with the diag build, through `run.ps1`, 75 s, `VICTORY_NATIVE_UPLOADS=1` plus the always-on set (`VICTORY_LDS_FIRST_INIT=1;
VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;
VICTORY_CAPTURE=...`). Every game exited with code 0. Captures viewed: `captures-wcip-census-mandy\frame-2750.png`,
`captures-wcip-verify-mandy\frame-2825.png` (against `captures-mandy-r21-all-ab\frame-2750.png`: the same picture, player
whole), `captures-wcip-verify2-prison\frame-2250.png` (against `captures-prison-r22-candidate-check\frame-2250.png`: the
same scene a moment apart, the character whole). Verify and census change nothing the card draws; these are checks that
the early device and the guard sampling broke nothing.

| run | save | switches | fps / frame ms | what it gave |
|---|---|---|---|---|
| `bench-wcip-census-mandy` | open world | `VICTORY_WC_READ_CENSUS=1` | 16.8 / 59.7 | ours by site, title pages, textures |
| `bench-wcip-verify-mandy` | open world | census + `_COUNT=1` + `VICTORY_WC_INPLACE=verify` (budget 2 MiB then) | 15.8 / 63.2 | title loads, globals, allocation, first verify |
| `bench-wcip-verify-prison` | prison | the same (budget 512 KiB) | 20.6 / 48.5 | indoor census and verify |
| `bench-wcip-verify2-mandy` | open world | `VICTORY_WC_INPLACE=verify` | 15.3 / 65.4 | verify alone, fills |
| `bench-wcip-verify2-prison` | prison | `VICTORY_WC_INPLACE=verify` | 18.5 / 54.1 | verify alone |
| `bench-wcip-off-mandy` | open world | none of this round's (control) | 17.1 / 58.6 | no census/in-place line; wc 328 askings / 258 MiB a frame (the class in place would remove) |

`=1` was not run: the census says no-go and the verify's gate is not met (sections 2.4 and 4.3).

## 9. Build

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir
  E:/crash/victory-scarlett-5080/target/noback`: `Finished diag profile [optimized + debuginfo] target(s) in 1m 19s`;
  victory-gpu 11 warnings, none in `wcread.rs` / `wcinplace.rs`; those in touched files are the old ones (`host.rs`'s
  unused `Relaxed` import, `HostList::defer`, `Touch::Title`).
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/noback`:
  `Finished release profile [optimized + debuginfo] target(s) in 13.50s`; 68 warnings, the same as before this round
  (the two dead-code warnings the new modules had in release are allowed away).
- Installed: `candidate-5080-ledger\victory.exe` is this round's diag build (sha256 c7e1ee14aa26b5f3...), with its
  `victory.pdb` beside it (the census names our own frames by symbol through dbghelp). The round-26b exe that was there is
  kept as `scratchpad\r27\victory-r26b-installed.exe`.
- Edits keep each file's own line endings (LF or CRLF, and `lib.rs`'s one stray CR); helper `scratchpad\r27\ed.py`.

**Revert:** copy each `<file>.bak-r26b` back (`victory-gpu\src\`: `lib.rs`, `host.rs`, `watch.rs`, `ledger.rs`,
`inplace.rs`, `texture.rs`, `shadow.rs`, `ledger\told.rs`, `land.rs`, `lockmeter.rs`, `descriptor\host.rs`;
`victory-hle\src\modules\xmem.rs`) and delete `wcread.rs` and `wcinplace.rs`. (`xmem\wc_arena.rs.bak-r26b` is identical to
the file.)

---

## Round 28B (engineer B): the blockers removed, `VICTORY_WC_INPLACE=1` running

Tree: `candidate-5080-inplace\source` (round 27's state + this round). Every file this round edited has its round-27
copy beside it as `<file>.bak-r27`; one new file, `crates\victory-gpu\src\host\cardfill.rs`. Scratchpad (edit helper
`ed.py`, run script `runs.sh`, log summary `lines.py`, crops):
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r28b\`.
Tags as before: **[M]** measured (run named), **[D]** source, **[I]** inferred.

### 28B.0 Short answer

- **`VICTORY_WC_INPLACE=1` runs, correctly by the pictures, on both saves.** The title is handed the mapped pointer of a
  GPU upload heap (resizable BAR), its 1277 MiB write-combined arena is the card's memory, every bind of it resolves in
  place (4,100-5,700 binds a frame, 1.0-1.4 GiB bound), and **the wc class's kernel askings go from 328-340 a frame
  (176-258 MiB) to 0** (nets 42 → 5 a frame; all askings 361 → 21-23 a frame, open world).
- **One blocker the census did not show: the title's own ray-tracing structure builder (xboxbvhbuilder.dll) refuses
  structure addresses above 2^40, and runs with our builder off.** The first `=1` run died at the scene's first frame
  with the title's C++ exception "DestAccelerationStructureData can not have more than 40b of address set". The arena
  must lie below 2^40; the driver maps upload heaps above it. Fixed by reserving every free range above 2^40 (and below
  4 GiB) for the moment of the heap's creation and mapping: the mapping lands at 0xff80000000 (below 2^40), 5-6 s once
  at start-up.
- **Our CPU reads of the in-place memory: 61-86 KB a frame in 0.4-0.5 ms (open world, final build), from 4.66 MiB
  (open world) / 0.98 MiB (prison) as round 27 counted what would stay.** What is left: one texture the title rewrites
  every frame, read on its tell (55 KB, streaming loads), the textures' safety net (3-4 KB), title copies from the arena
  to memory outside it (1-2 a frame). The census's `host::read` sites in the arena: 0.00 MiB a frame.
- **Verifies:** texture readbacks covered-only image: 0 bytes different (4.5 MiB a frame compared); constants by the
  card against the CPU fill: 0 different of 564 a frame; texture tells against the write watch: 0.003 misses a frame
  (2 in a run), 0 over; **the draw-extent compare: indices, vertices (by counts and by the indices' range): 0 changed;
  table constant buffers: 0.02 a frame changed over live bytes (37 in the run), all in two buffers, one 3.4 KiB CBV the
  title rewrites in the same frame after submitting its draw** (section 28B.6). Views with no extent stay on round 27's
  bound-view compare (0.01 a frame).
- **Frame time: no gain shown in the open world** (`=1` 50.0 and 56.1 ms against 49.2 ms off with the same build; the
  submitting thread's preparing 38 → 30-32 ms, the card idle behind us 25 → 19.5 ms; the time the card waits for the
  title grows 24 → 36-37 ms, the off controls themselves differ by 9 ms between rounds). Prison `=1` 39.3 ms (no
  same-build prison control yet: the runs left, section 28B.8). The frame throttle never waited.
- **Not run yet** (the game slot was taken for the critical-thread investigation): `=1` with the fills verify (whether
  the card's constant copies differ from the CPU snapshot in place), the prison control, `=1` on prison with the final
  build, and the prison verify (draw-extent and the other verifies indoors). See 28B.8.

### 28B.1 What was built (every piece behind its own switch; all off: behaviour as round 27)

| switch | values | what |
|---|---|---|
| `VICTORY_TEXBACK_CARD` | `1`, `verify` (unset: on with `VICTORY_WC_INPLACE=1`) | texture readbacks (the water maps) without reading title memory: the card's texels are tiled into zeros and only the byte runs the subresources cover are written (the runs are made once per allocation by tiling 0xff; `texback.rs` `covered`). `verify`: as before, and the image `1` would leave compared with it byte for byte |
| `VICTORY_FILL_FROM_CARD` | `1`, `verify` (implied by `=1`) | per-draw constants in the wc arena (table CBVs `draw.rs`, root CBVs not 256-aligned `root_view`): 256-aligned in their copy: the CBV names the copy (refreshed as any bind); not aligned: a `CopyBufferRegion` out of the copy into the list's own constant memory (system memory, 64 KiB pieces), recorded in the list's prelude between two full barriers; the CBV names that. A list that recorded a title copy (or work that may write title memory) before the constant keeps the CPU fill (the prelude runs before the whole list). `verify`: CPU fills as before, each table constant also copied by the card, compared at the list's reset. New file `host\cardfill.rs` |
| (part of `=1`) | | title buffer copies into the in-place arena: on the card at their place (arena to arena through a buffer between; out of the source's host copy where shaders write it; else out of upload memory the source's bytes go into at submission), nothing written into title memory on the CPU (`Placed::card_only`); the address directory (`memory.rs`) names the arena's card buffer for arena pages (no page copies); textures (below) |
| `VICTORY_WC_TEXTURE_TELLS` | `1` (implied by `=1`), `verify` | textures in the arena told changed instead of write-watched: a generation per 64 KiB block of the arena, raised by every tell there (`told::tell`: the title's hooked writers, ours), our and the kernel's writes (`watch::writing`, `kernel_writing`, `title_memory_written`, `wrote`), and the card's writes declared over the arena once the card has run them (per submission). A texture is read again only if a block of it was told since its last read; reads use streaming loads (MOVNTDQA); a rotating safety net hashes one texture in 64 frames by address within `VICTORY_WC_TEXTURE_NET_KB` (256) a frame and counts a change no tell named. `verify` (copy path): the write watch decides as before; at every look the tells' answer is compared with the watch's (missed / over) |
| `VICTORY_WC_INPLACE=verify` | (round 27's, extended) | the **draw-extent compare** beside round 27's: per draw, what it can read where the draw itself says: its indices (first, count, format), the vertices those indices name (least and greatest index read at submission, plus the base vertex, times each stream's stride; and the instances' range), a non-indexed draw's vertices and instances, table CBVs (their size), root CBVs (64 KiB as bound). Hashed at submission, again when the card has run it; "changed over live bytes" by kind is the gate. Budget `VICTORY_WC_INPLACE_EXTENT_KB` (1024) a submission |
| `VICTORY_WC_INPLACE=1` | | **the title is handed the mapped pointer** (below) |
| `VICTORY_WC_INPLACE_READ_MS` | (4) | the CPU-read budget of `=1`: our reads of in-place memory (timed in `host::read`, the texture reads, the net) above it three lines in a row: the line is an ERROR and the safety net stops |

`=1` (wcinplace.rs `hand_out`, victory-hle `xmem.rs`):
- At the arena's `XMemVirtualAlloc`: the host device (made there if need be), then a GPU upload heap of the arena rounded up to 4 MiB plus 4 MiB and one buffer over it, mapped; the title gets the first 4 MiB line inside the mapping (windows of title memory are cut on 4 MiB lines: none straddles the arena's edge), and every check is made before: 64 KiB aligned, inside 4 GiB..2^40, the card's budget, the GPU address 256-aligned, committed.
- **Below 2^40, always.** The first `=1` run died at the scene's first frame: the title's own ray-tracing structure builder (xboxbvhbuilder.dll, which runs with our builder off) threw `DestAccelerationStructureData can not have more than 40b of address set` (C++ exception 0x80070057): acceleration structures live in the arena, and the driver maps upload heaps bottom-up from the process's randomised base above 2^40. So for the moment of the heap's creation and `Map()`, every free range of the address space above 2^40 (and below 4 GiB) is reserved by us (`hold_high_space`), and released right after; the mapping lands below 2^40 or `=1` is refused (fail closed).
- No section, no window, no `told_region` (the class leaves the ledger: no told views, no drains, no nets for it); the HLE answers `XMemVirtualQuery` over the arena as the private read-write allocation the title made and refuses `VirtualFree` of it.
- Routing: `shadow::lookup` (title buffers) and `shadow::loose` (windows) give a range inside the arena `Shadow::placed` on the arena's buffer (offset = address - mapping); `Shadow::placed` already makes refresh, update, copy-back, landing and watch no-ops. A range straddling the arena's edge is a copy (counted fallback).
- The frame throttle: at the begin of frame F+1 the card must have run all of frame F-1's submissions (the palette's and 0x2e000 buffer's three instances); counted, waits at most 50 ms, never while nothing is in the air.
- Line every 5 s: `wc in place (VICTORY_WC_INPLACE=1, round 28B), per frame: IN PLACE ... MiB ...; binds in place ...; fallbacks ...; CPU READS OF IN-PLACE MEMORY <bytes> in <ms> (goal ~0; budget ...); title copies with a side in the arena: on the card ..., on the CPU ...; textures in the arena: refreshes, passed over, read, safety net, changes no tell named; tells: title, kernel and ours, the card's; directory pages in place; frame throttle: waits, ms, timed out`.

### 28B.2 Item 1: texture readbacks without reading title memory (`VICTORY_TEXBACK_CARD`)

- **[M] verify (`r28b-verify-mandy`, open world): 16.3 readbacks a frame compared, 4.49 MiB a frame, bytes the
  covered-only image differs in: 0; texel bytes outside the coverage: 0; covered 4.49 of 4.49 MiB.** The water maps'
  subresources cover their whole allocations: the old read of the allocation (to keep "bytes the subresources do not
  cover") read 3.7-4.5 MiB a frame for nothing.
- **[M] `1` (in `=1`, `r28b-on2-mandy`): 16 readbacks a frame written without a read (4.4 MiB written into the arena,
  CPU writes into card memory at ~21 GB/s), 0 bytes left alone; 2.0 a frame fell back to the read** (no coverage made:
  allocations outside the arena, so ordinary memory; none counted by the census in the arena).
- The census's `texback.rs` site (3.68 MiB a frame in round 27) is gone from the arena's reads.
- **The title's own reads of the water maps stay** (the water sampler 0x1451de620, ~1,800 4-byte loads a frame in the
  open world; the height-field reader 0x140047640 indoors): they read the same allocations texback lands. Where they
  live: in the arena, at +0x45000000..+0x47000000, because the title's sub-allocator puts its GPU textures there (on the
  console this is GPU-written write-combined memory the CPU reads uncached: the same cost class). They cannot be kept
  out: the arena is one mapping, and the title reads at its own addresses. **Decision: accepted.** Measured as part of
  `=1`'s frame time below.

### 28B.3 Item 2: per-draw constants from the card (`VICTORY_FILL_FROM_CARD`)

- **[M] verify (`r28b-verify-mandy`): 617 constants a frame in the arena (0.74 MiB), 564 compared a frame (card's copy
  at the list's start against the CPU fill at submission): same 564, DIFFERENT 0 (0 bytes).** 47 a frame were not
  twinned: their list had recorded a title copy before them (the prelude runs before the whole list).
- **[M] `1` (`r28b-on2-mandy`, `=1`): 621 a frame (0.76 MiB): 256 bound on their copy (256-aligned in the arena: the
  in-place buffer itself), 79 copied by the card into the list's constant memory (0.08 MiB) plus 232 asked again
  (one copy each), 47 fell back to the CPU fill (after a title write in the list; 0.04 MiB of BAR reads, 1 ms).** The
  build after that run (`r28b-on3-*`) copies those 47 on the card at their place in the list (two full barriers each)
  instead: CPU fills from the arena 0.
- Prison (`r28b-on-prison`): 510 a frame (0.66 MiB): 134 bound, 61 card copies, 270 asked again, 45 fell back.

### 28B.4 Item 3: title copies, the directory, texture hashes

- **Title buffer copies into the in-place arena** are done on the card at their place in the list (`place.rs`
  `place_copy_in_place`): **27 a frame open world, 25 prison, on the card; on the CPU 0**. Left on the CPU: copies with
  their source in the arena and their destination outside it (1-2 a frame: `place.rs:98`, `host.rs:8742`), whose
  title-memory side is still written at submission (now with streaming loads).
- **The address directory** names the arena's card buffer for arena pages (`memory.rs` `map`): **0 page copies; 0 pages
  were asked in these runs** (the directory's users ran on other memory with ray tracing off).
- **Texture hashes**: none in place (item 4: textures are read only on a tell); the census's `texture.rs` sites read 0.

### 28B.5 Item 4: textures in the arena by tells (`VICTORY_WC_TEXTURE_TELLS`)

- **[M] verify (copy path, `r28b-verify-mandy`): 45 write-watch looks a frame at textures in the arena; the watch saw a
  change the tells did not name: 0.0028 a frame (2 lines of 130 with any: one at the save's load, one in gameplay);
  over-tells 0; both 0.97 a frame.** Tells a frame: title hooks 186, kernel and ours 926, the card's (landed) 422.
- **[M] `1`: of 42 texture refreshes a frame, 41 passed over (no tell), 1.0 read (55-62 KB a frame: one texture the
  title rewrites every frame), the safety net 0.6-1.9 hashes a frame (3-10 KB), changes it found that no tell named: 0
  (open world and prison).**
- 95 textures (31.4 MiB) lie in the arena (as round 27).

### 28B.6 The draw-extent verify

- **[M] open world (`r28b-verify-mandy`, copy path, beside round 27's compare): 95 extents a frame (0.15 MiB; 41.5
  indexed draws resolved from their indices, 0.04 MiB of indices read): indices 9.8 a frame, changed 0; vertices by
  draw counts 11.8, changed 0; vertices by the indices' range 8.1, changed 0; table constant buffers 64.8, changed over
  live bytes 0.02 a frame (37 in the run); root CBVs in the arena: none.**
- All 37 are **two table constant buffers**: `0x99276ed80+0xd60` (3,424 bytes; 119-161 bytes at +0x182..+0xb1f rewritten,
  0 frames later: the title rewrites it in the same frame after submitting the draw that reads it) and once
  `0x948a0fbb0+0x220` (1 byte). Round 27's bound-view compare in the same run: 0.0096 a frame.
- Views a shader indexes as it likes (structured/raw/typed buffers, UAVs: round 27's "table buffer views", "other")
  have no extent but the view; for them only round 27's compare stands (0.01 a frame here), and the throttle.

### 28B.7 `VICTORY_WC_INPLACE=1`

**[M] the allocation:** `wc in place: ON (VICTORY_WC_INPLACE=1, round 28B) ... cpu=0xff80000000 map=0xff80000000
gpu=0x2e0000000 bytes=1339031552 mapped=1346371584 above_2_40=false device_made_here=true ms=5231..6254 budget_mb=15209
used_mb_before=15 used_mb_after=1299 free_ranges_held=63..65` (both saves). The first run (`r28b-on1-mandy`, before
the address-space hold) mapped at 0x22889800000 and died at frame 1257 (the builder's exception above; crash record in
its `data\7952987A\crashes.log`).

**[M] per frame, gameplay means** (`lines.py`, `table.py` in the scratchpad):

| | open world `r28b-on2-mandy` | open world `r28b-on3-mandy` (final build) | prison `r28b-on-prison` | open world off `r28b-off-mandy` |
|---|---|---|---|---|
| exit / fps / frame ms | 0 / 20.0 / 50.0 | 0 / 17.8 / 56.1 | 0 / 25.5 / 39.3 | 0 / 20.3 / 49.2 |
| preparing (submitting thread) / buffer / readback ms | 30.2 / 14.1 / 5.6 | 31.6 / 13.3 / 6.2 | 28.9 / 14.5 / 8.6 | 38.0 / 16.0 / 9.3 |
| kernel askings, all (MiB) | 21.3 (47) | 22.7 (54) | 18.3 (50) | 360.9 (231) |
| of them wc | **0** | **0** | **0** | 339.5 (176) |
| the nets | 4.7 | 5.0 | 10.5 | 41.8 |
| binds in place (MiB bound) | 4,430 (997) | 5,686 (1,130; last line) | 3,300 (900) | (copies) |
| CPU reads of in-place memory | 126 KB, 2.0 ms | **86 KB, 0.46 ms** (streamed) | 106 KB, 1.6 ms | |
| constants in the arena: bound on the copy / card copies (prelude) / at their place / CPU fills | 256 / 79 (+232 asked again) / - / 47 | 254 / 96 (+270) / 16 / **0** | 134 / 61 (+270) / - / 45 | |
| texture readbacks written without a read | 16 (4.4 MiB) | 16.7 (4.6 MiB) | 0.2 | |
| title copies into the arena on the card / on the CPU | 26.8 / 0 | 25.3 / 0 | 20 / 0 | |
| textures: refreshes / passed over / read / net / net's finds | 42 / 41 / 1.0 (62 KB) / 0.65 / 0 | 43 / 42 / 1.0 (62 KB) / 0.7 / 0 | 37 / 36 / 1.1 (58 KB) / 0.5 / 0 | |
| tells: title / kernel and ours / the card's | 193 / 28 / 421 | 187 / 29 / 456 | 129 / 0 / 450 | |
| ranges straddling the edge; throttle waits | 0; 0 | 0; 0 | 0; 0 | |
| card idle behind our submitting thread / waiting for the title, ms (the host's card-clock line) | 19.6 / 37.5 | 19.5 / 36.2 | 19.7 / 15.9 | 25.1 / 24.4 |

(`r28b-on2-mandy` and `r28b-on-prison` ran the build before the last one: CPU fills after a title write in the list
still on the CPU, plain loads. `r28b-on3-mandy`: those on the card at their place, every read of ours from the arena
with streaming loads.)

**Census of our reads in place** (`VICTORY_WC_READ_CENSUS=1` with `=1` counts ours by call site; the title's side
cannot be sampled: no guard on card memory): `r28b-on3-mandy` `OURS per frame: 0.00 MiB read from the arena (0.1 ms
at BAR speed), by call site: [host/place.rs:98 1 call; host.rs:8742 0 calls]`; `r28b-on2-mandy` 0.04 MiB (host.rs:10622
`Batch::fill` 48 calls, the fills now done on the card); prison 0.04 MiB (the same). The texture reads (55 KB) and the
net go through `wcinplace::stream_read`, counted in the in-place line, not the census.

**Pictures [M], viewed at full size:**
- Open world: `captures-r28b-on2-mandy\frame-2750.png`, `frame-2825.png`, `frame-3450.png` (close-up of the player),
  `captures-r28b-on3-mandy\frame-2825.png`, and a contact sheet of 1950/2250/2700/2750/2825 against
  `captures-r28b-off-mandy` (same build, off) and `captures-wcip-off-mandy` (round 27's off): **the same scene, the
  player whole, the water and boats as off**. One dark slab with a hanging block by a buoy at frame 2825 was checked
  against `captures-wcip-off-mandy\frame-2700.png`: the same block is there with in place off (a boat and a pre-existing
  dark quad), so not ours. (`captures-mandy-r21-all-ab` shows another camera at these frame numbers: the run's pace
  differs; `captures-wcip-off-mandy` matches.)
- Prison: `captures-r28b-on-prison\frame-2250.png` (cutscene close-up, face and hair whole), `frame-2750.png`, and a
  sheet of 1950-2825 against `captures-prison-r22-candidate-check` and `captures-wcip-verify2-prison`: frames
  2700/2750/2825 the same picture (character at the window), cutscene frames at another moment of the same cutscene;
  no stray quads, no exploded meshes, skinned characters whole.

**What falls back, and why** (all counted in the line):
- Title copies whose source is in the arena and whose destination is not (1-2 a frame): their title-memory side is
  written at submission on the CPU (a streamed read of the arena), as for any placed copy.
- Texture readbacks whose allocation the tiler cannot cover (2 a frame): read as before; they lie outside the arena.
- A texture in the arena read when told (1 a frame, 55-62 KB: one the title rewrites every frame) and the safety net:
  reads by design, streamed.
- Ranges straddling the arena's edge: 0 (the arena starts on a 4 MiB line inside a mapping 4 MiB bigger).
- CPU fills of constants: 0 in the final build (after a title write in the list: a card copy at the constant's place).
- If the heap cannot be made, mapped below 2^40, or within 80 % of the card's budget: `=1` is not taken at all and the
  arena is made as today (one warning).

**Frame time.** The submitting thread gains what the census predicted (preparing 38 → 30-32 ms, readback 9.3 → 6 ms,
the card's idle behind us 25 → 19.5 ms), but the open-world frame does not: 50.0 and 56.1 ms in place against 49.2 off
(same build, consecutive runs). The card-clock line puts the difference on the title's side (the card waiting for the
title's submissions: 24 → 36-37 ms), which is where the title's own uncached loads of the card's memory (the water
sampler's ~1,800 a frame, GPU-written readback buffers) and its scattered stores into it land; but the off controls
themselves differ by 9 ms between rounds (round 27's 58.6 ms, its title wait 10 ms), so one pair of runs does not
settle it. Prison `=1`: 39.3 ms (round 27's prison verify-alone run 54.1 ms; a same-build prison control is among the
runs left). **A verdict on frame time needs repeated A/B runs on both saves.**

### 28B.8 Runs

All diag build, `run.ps1`, 75 s, the always-on set plus `VICTORY_NATIVE_UPLOADS=1` (as round 27's).

| run | save | switches | exe | result |
|---|---|---|---|---|
| `bench-r28b-on1-mandy` | open world | `=1`, census | first | **crash** at frame 1257: the title's BVH builder, address above 2^40 |
| `bench-r28b-on2-mandy` | open world | `=1`, census | + address-space hold | exit 0, 20.0 fps / 50.0 ms, pictures right |
| `bench-r28b-verify-mandy` | open world | `WC_INPLACE=verify` (+ draw extents), `TEXBACK_CARD=verify`, `FILL_FROM_CARD=verify`, `WC_TEXTURE_TELLS=verify` | same | exit 0, 14.2 fps (verify cost); the verify numbers of 28B.2-28B.6 |
| `bench-r28b-on-prison` | prison | `=1`, census | same | exit 0, 25.5 fps / 39.3 ms, pictures right |
| `bench-r28b-off-mandy` | open world | none (control) | final (sha256 3add211eb06c762f...) | exit 0, 20.3 fps / 49.2 ms |
| `bench-r28b-on3-mandy` | open world | `=1`, census | final | exit 0, 17.8 fps / 56.1 ms, pictures right, CPU reads 86 KB / 0.46 ms |

**Runs left (not started: the slot was reserved for the critical-thread investigation; the installed exe
`candidate-5080-inplace\victory.exe` is the final build, sha256 3add211eb06c762f...):**
1. `r28b-on3fv-mandy` (open world): `VICTORY_WC_INPLACE=1;VICTORY_FILL_FROM_CARD=verify`: in place, the CPU fill
   (streamed from the card's memory at submission) against the card's copy at the list's start, per constant: the
   in-place hazard of the constant buffers the draw-extent compare flagged, measured where it matters.
2. `r28b-off-prison` (prison): no switch (frame-time control).
3. `r28b-on3-prison` (prison): `VICTORY_WC_INPLACE=1;VICTORY_WC_READ_CENSUS=1` (final build; pictures at 2250/2750/2825).
4. `r28b-verify-prison` (prison): `VICTORY_WC_INPLACE=verify;VICTORY_TEXBACK_CARD=verify;VICTORY_FILL_FROM_CARD=verify;
   VICTORY_WC_TEXTURE_TELLS=verify` (the verifies and the draw-extent compare indoors).
5. For a frame-time verdict: at least two more alternating off/`=1` pairs per save.
The scratchpad's `runs.sh` takes them as `label:save:switches` (e.g. `sh runs.sh "r28b-off-prison:prison:"
"r28b-on3-prison:prison:VICTORY_WC_INPLACE=1;VICTORY_WC_READ_CENSUS=1"`).

### 28B.9 Risks (blunt)

- **The address-space hold at the arena's allocation.** For ~5 s at start-up (the walk of the address space, the
  reservation of every free range above 2^40 and below 4 GiB, `CreateHeap` and `Map`) any other allocation of the
  process lands between 4 GiB and 2^40; one that insists on an address above 2^40 fails. Nothing of the kind was seen
  (3 `=1` runs with the hold). If a driver ever maps the heap inside a range it reserved itself above 2^40, `=1` is refused (fail
  closed: the check runs before the pointer leaves).
- **The title's own ray-tracing builder needs the arena below 2^40** (found here); our BVH builder (`VICTORY_BVH_BUILDER=1`)
  was not tried with `=1`.
- **Constant buffers the title rewrites after submitting**: the draw-extent compare found one 3.4 KiB table CBV (and
  one 544-byte one) changed between submission and the card's end, 0.02 a frame. In place the card reads it when it
  runs (prelude copies: at the list's start; aligned binds: at the draw). Whether a draw saw other bytes is what
  `r28b-on3fv-mandy` is to measure (not run yet, 28B.8). `VICTORY_FILL_FROM_CARD=0` with `=1` keeps the CPU snapshot at
  submission (streaming loads from the card's memory: ~1.5 ms a frame for 0.7 MiB).
- **Views with no extent** (structured buffers, the palette, the 3 × 0x2e000 buffer): only bound-view compares and the
  console contract argue for them; the throttle (frame F+1 waits for the card to have run F-1) never waited.
- **Texture tells can miss**: the verify saw 2 misses in a run (0.003 a frame); in place a missed change is found by the
  safety net within ~64 frames (by address, 256 KiB a frame) and counted; the counter read 0.
- **CPU reads of in-place memory left** (~0.1 MiB a frame, 1.3-2 ms with plain loads before streaming; the census's
  remaining sites): a texture the title rewrites every frame (55 KiB), title copies from the arena to memory outside it,
  CPU fills where a list was refused card copies. Any new reader of the arena (a Bink movie's planes in a cutscene,
  a readback of GPU-written data by our code) costs ~2 ns a byte streamed, ~25 ns plain; `host::read` streams.
- **The title's reads of the card's memory** (water sampler, height field, GPU-written readback buffers): uncached,
  1-2.4 µs each; not separable in the frame time measured.
- **No guard, no write watch, no census sampling over the arena** in place (BAR refuses protection): diagnostics that
  rely on them are blind there (the census counts only ours).
- **Device loss** takes the title's arena with it.

### 28B.10 Files, build, revert

Changed (each with `<file>.bak-r27` beside it), under `candidate-5080-inplace\source\crates\`:
- `victory-gpu\src\wcinplace.rs`: `=1` (`hand_out`, `make_low`, `hold_high_space`, `placed_for`, `buffer_at`, `owns`,
  counters, `read_by_us`, `stream_read`/`stream_copy`, the tells' generations `told`/`told_since`, the safety net, the
  card's writes told at landing, the frame throttle `frame_begins`, the CPU-read budget, the 5-s line), `implied`, the
  texture-tells verify, the draw-extent compare (`Extent`, `extents_submitted`, `extents_done`, its line).
- `victory-gpu\src\host\cardfill.rs` (**new**): `VICTORY_FILL_FROM_CARD`.
- `victory-gpu\src\host.rs`: `mod cardfill`; `HostList::card_fills`; the prelude records the card fills; reset runs the
  fills' verify; `read` times (and streams) reads of in-place memory; title copies on the CPU with an arena side
  counted; the submission passes the arena's GPU writes and the draw extents; `submissions_started`,
  `anything_flying`; the 5-s lines.
- `victory-gpu\src\host\place.rs`: `Placed::card_only`, `place_copy_in_place`.
- `victory-gpu\src\draw.rs`: table and root CBVs through `card_constant` / `card_constant_twin`; the draw extents.
- `victory-gpu\src\texback.rs`: `VICTORY_TEXBACK_CARD` (`card_mode`, `covered`, the verify, the line).
- `victory-gpu\src\texture.rs`: `Last::tell_gen`, `refresh_in_place`, the tells verify at the watch's answer.
- `victory-gpu\src\shadow.rs`: `lookup`/`loose` route arena ranges to `wcinplace::placed_for`; `Shadow::placed` keeps
  the arena buffer's name; `gpu_writes` notes arena ranges for the tells.
- `victory-gpu\src\inplace.rs`: `counted` (balances `gone` for arena placements).
- `victory-gpu\src\memory.rs`: directory pages of the arena name its card buffer.
- `victory-gpu\src\watch.rs`: our and the kernel's writes tell the textures (`writing`, `kernel_writing`,
  `title_memory_written`, `wrote`).
- `victory-gpu\src\ledger\told.rs`: every tell tells the textures (`tell`).
- `victory-gpu\src\wcread.rs`: no title sampling when the arena is in place.
- `victory-gpu\src\frame.rs`: the frame throttle at the frame's begin.
- `victory-gpu\src\lib.rs`: export `wc_inplace_owns`.
- `victory-hle\src\modules\xmem.rs`: the pointer handed out (no section, no window, no told region); `XMemVirtualQuery`
  answered as a private read-write allocation over the arena; `VirtualFree` of it refused.

Build (own target dir `E:/crash/victory-scarlett-5080/target/inplace`):
- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics`: `Finished diag profile
  [optimized + debuginfo] target(s) in 4m 22s` (no warning in the new or changed code beyond the files' old ones).
- `cargo +1.98.1 check --offline --locked --release -p victory`: `Finished release profile [optimized + debuginfo]
  target(s) in 1m 45s` (69 warnings, all in code this round did not write: `copystep.rs` 38, `host\indirects.rs` 8, ...;
  host.rs's unused `Relaxed`, `HostList::defer`, `Touch::Title` as before).
- Installed: `candidate-5080-inplace\victory.exe` (+ `victory.pdb`), sha256 3add211eb06c762f..., the build every run
  from `r28b-off-mandy` on used.

Revert: copy each `<file>.bak-r27` back over its file (the 15 above) and delete `victory-gpu\src\host\cardfill.rs`.
With every round-28B switch unset the code paths are round 27's (each new hook is one relaxed load or a mode test).
