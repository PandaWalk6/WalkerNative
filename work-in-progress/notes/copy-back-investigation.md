# Copy-back investigation (overnight 2026-11-30, "COPY-BACK INVESTIGATION")

Tree: `candidate-5080-copyback\source`, branch `copy-back` (from main 8acc470). Build: `copyback-1` (diag).
Runs: labels `cb-*`. Old logs used: `bench-pool-b3`..`b6` (Series S prison), `bench-pool-x-gpucheck2` (Series X
prison), `bench-pool-m-b1` (Series S open world), `bench-seriesx-5080-buffer-readprobe` (Series X, Nov 27).
Census numbers are medians over steady 5-s windows (`cbcensus.py`, windows with >= 1,500 draws, the first 12-20 left
out). **No frame-time comparisons were made** (shared test slot): every ms below is a meter's own reading, not an A/B.

## 1. What "copying back N ms M MB" means

**Where it is measured.** The baseline runs `VICTORY_LATE_WAIT=3`, `VICTORY_RELAY=2`, `VICTORY_WIDE_BACK=1`,
`VICTORY_LAND_THREADS=4`: the relay path.
- `host.rs:5760` starts the clock (`landing`) when the relay thread takes landable flights; `host.rs:5817`
  `copy_back(0, landing.elapsed())` stops it after `copy_back_done` of every flight. `copy_back` (`host.rs:934`) adds
  to `COPY_BACK[0]`, printed per frame at `host.rs:11487` / `11742-11744`.
- The MB is `COPY_BACK[1]`: bytes actually **written into title memory** (dwords that differ, `put_changed`),
  added at `host.rs:4372` (merge of fetched pieces) and `4751`/`4783` (`hand_back`, copies in PC memory). It is not
  the bytes fetched (27 MB S / 65 MB X) nor the bytes compared.
- The other two paths (not the baseline) time the same phase at `host.rs:6296-6320` (late wait, no relay) and
  `host.rs:6995-7019` (synchronous, on the submitting thread).

**Thread, wall vs summed.** It is the **wall time of one thread**, "the thread that copies back, beside the
submitting thread" (relay worker), summed over its ~13 landings a frame. The merge inside it runs on
`VICTORY_LAND_THREADS=4` helpers, so the processor time is larger than the number:

| per frame (median) | S prison (b3) | X prison (gpucheck2) | S open world (m-b1, after arming) |
|---|---|---|---|
| frame line "copying back" | 10.1 ms, 15.9 MB | 21.5 ms, 43.0 MB | 7.7 ms, 6.4 MB |
| flights / landings | 17.0 / 13.1 | 17.2 / 12.2 | 19.1 / 14.6 |
| relay idle, waiting for the card with nothing to land | 16.0 ms | 18.9 ms | 15.8 ms |
| which pieces to fetch (plan) | 1.1 | 1.6 | 0.8 |
| **waiting for the fetches** (card copy of the differing pieces to read-back memory + fence) | **3.6** | **6.5** | 3.3 |
| **merging what was fetched, wall** (into title memory) | **5.0** | **12.6** | 3.1 |
| same, on all threads | 16.6 thread-ms (103 jobs) | 45.9 thread-ms (244 jobs) | 8.9 |
| of the threads' time: opening/noting guards | 2.6 | 6.0 | 1.7 |
| of the threads' time: waiting for title bytes going in | 0.1 | 0.8 | 0.0 |
| ranges done with | 0.14 | 0.18 | 0.14 |
| (outside the number) read-backs and lists: texture read-backs, read-back buffers | 1.6 | 2.3 | **6.2** |
| landed pieces (64 KiB) / with a new byte / 4 KiB pages with a new byte | 893 / 880 / 6,082 (23.8 MB) | 2,138 / 2,100 / 14,260 (55.7 MB) | 640 / 626 / 3,277 |
| put as dwords | 15.2 MB | 41.0 MB | 6.1 MB |

Plan + fetch wait + merge + done = 9.9 ms (S), 20.9 ms (X): the number is accounted for. So of it: **~35 % (S) / 30 %
(X) is waiting for the card's copy of the differing pieces** (a fetch per landing, 10.9-10.7 extra card waits a frame);
~50-60 % is the merge (memcpy of 64 KiB pieces into title memory, dword compare, guard bookkeeping); ~10 % planning.

**Is it on the critical path? No, not directly.**
- Nothing waited for the relay: "settles" (other threads waiting for landings: a read of title memory a flight writes,
  title memory changed under shader writes, lists in the air, fences, presents) are **0.0 ms in every window** of b3,
  gpucheck2 and m-b1 (`late_line`, `host.rs:4382-4430`).
- The relay idles 16-19 ms a frame waiting for the card: it keeps up.
- The frame's walls are the submitting thread (b3: jobs 47.5 ms wall of a 48.5 ms frame, 41.6 on a processor) and the
  THIN translators (190.6 thread-ms over 6). The title waits 13.0 ms at presents for the submit line (S).
- The title's GPU-completion fences are set by the relay after each landing (18 "fence signals set behind flights" a
  frame); that adds ~1 ms latency per flight to completion, which does not reach the frame while the relay idles.

**How it reaches the frame anyway (indirect costs).**
1. **Processors.** The machine is short of them: 13.3 (S prison) / 14.1 (S open) of 16 logical processors busy; the
   submitting thread spends 5-6 ms a frame off a processor inside its jobs and THIN 12-13 thread-ms. The copy-back costs
   about relay ~7 ms + merge 16.6 thread-ms + read-backs 1.6 = **~25 thread-ms a frame on S, ~60 on X** (relay ~10 +
   merge 45.9 + read-backs 2.3), competing with both walls.
2. **Work on the submitting thread that exists only for copy-back** (meter "copies in the card's memory per frame, the
   submitting thread"): compare planned and recorded **0.77 ms (S) / 0.97 ms (X)**, plus the hash passes recorded after
   sends (part of "sends and hash passes recorded" 2.7 / 3.2 ms; 202 / 277 hash passes over 2,819 / 3,844 pieces), so
   **~1-3 ms of the submitting thread's frame**.
3. **Refresh-time compares of our own landings** (section 4): 4.4 MB (S) / 24.1 MB (X) a frame of landed pages read
   back from title memory and compared during the next refreshes, on the submitting thread and the wide workers.
4. **On the card** (not the limit): 401-411 compare passes and 202-277 hash passes a frame, and 66-94 thousand pieces
   compared.

Upper bound from the knockouts (`knockout-ceilings.md` section 7.3): `VICTORY_KO_EXEC` (no title lists run at all: "the
relay's landings and copy-backs ran nearly empty") gained 4.4 ms on Series S, and that includes the driver and the fence
waits. **The frame-time value of removing copy-back is somewhere in 1-4 ms on S and plausibly 3-8 ms on X**; only a
quiet-machine A/B can say.

## 2. What is copied back: census

(Per copy: the traffic meter `host\traffic.rs` "bytes of host copies over the bus per frame", top-8 per window, MB a
frame averaged over all windows. Classes by address: the title's write-combined GPU views placeholder (kind 0x42000,
S 1,790 MB at 0xac2420000, X 3,378 MB at 0xfb5c00000), the write-combined arena (S 1,277 MB at 0x949600000 with a shared
section; X 2,199 MB at 0xd49400000, kind 0x203000), the 174 MiB graphics buffer.)

### Series S prison (b3), after the demand windows armed

| copy | class | fetched MB/frame (pieces) | sent up MB (pieces) | pieces both ways |
|---|---|---|---|---|
| 0xad3070000+0x3200000 (50 MiB) | WC GPU views | 6.57 (109) | 7.49 (155) | 0 |
| 0xad6270000+0x1900000 (25 MiB) | WC GPU views | 3.02 (57) | 0.85 (32) | 29 |
| 0xb01d80000+0xc00000 (12 MiB) | WC GPU views | 2.74 (67) | 0.36 (8) | 7 |
| 0xaf61a0000+0x2a3000 (2.6 MiB) | WC GPU views | 1.25 (26) | 0 | 0 |
| 0xaf8630000+0x564000 (5.4 MiB) | WC GPU views | 0.90 (23) | 1.24 (22) | 22 |
| 0xaf7e40000+0x1cc000 (1.8 MiB) | WC GPU views | 0.60 (11) | 0 | 0 |
| 0xb02a80000+0x1800000 (24 MiB) | WC GPU views | 0.49 (9) | 3.89 (75) | 2 |
| 0x961310000+0x2d00000 (45 MiB) | wc arena, demand window 1 | 2.33 before arming, **0 after** | 0 | 0 |
| 0x190531f0000+0x1412200 (20 MiB) | wc arena default section, demand window 2 | 2.85 before arming, **0 after** | 0 | 0 |
| 0x4d30000+0xae00000 (174 MiB) | graphics buffer (NO_BACK) | 0 | 8.16 (617) | 0 |

All bytes fetched: 27.1 MB a frame (11.3 MB of copies never sent up). Fetched 897 pieces of 65,318 compared on the
card.

### Series X prison (gpucheck2)

| copy | class | fetched MB/frame (pieces) | sent up MB | both ways |
|---|---|---|---|---|
| **0xd6b610000+0x5a00000 (90 MiB)** | **wc arena (X), never sent up** | **20.97 (392)** | 0 | 0 |
| 0xfc1e00000+0x3200000 (50 MiB) | WC GPU views | 8.48 (142) | 0.33 | 0 |
| 0x1021120000+0x2400000 (36 MiB) | WC GPU views | 5.36 (136) | 0.99 | 50 |
| 0x1010560000+0x708000 (7 MiB) | WC GPU views | 5.16 (111) | 0 | 0 |
| 0x100a490000+0xa8c000 (10.5 MiB) | WC GPU views | 4.07 (113) | 0.16 | 3 |
| 0xd71010000+0xc042c0 (12 MiB) | wc arena (X) | 1.22 (19) | 0 | 0 |
| 0x1005920000+0xa8c000 (10.5 MiB) | WC GPU views | 0.97 (50) | 4.88 | 50 |
| 0x1adb0000+0xae00000 (174 MiB) | graphics buffer (NO_BACK) | 0 | 8.76 | 0 |

All bytes fetched: 64.7 MB a frame (37.6 MB of copies never sent up), 2,113 pieces of 93,984 compared.

### Series S open world (m-b1)

Before the demand windows armed (frame 2048, 03:34:43): copying back 11.4-12.7 ms, 28-30 MB a frame at ~5,100 draws;
after: 7.9-9.3 ms, 7.4 MB, same scene (a natural before/after in counters, not a timing A/B). Remaining top:
0xaf4e70000+0xc00000 (12 MiB) 1.93 MB, 0xaeaf30000/0xaeb1f0000+0x1cc000 (1.8 MiB each) 1.53/1.47 MB,
0xac6160000+0x3200000 (50 MiB) 1.16 MB; all WC GPU views. Read-backs and lists 6.2 ms a frame (texture read-backs).

### Why Series X copies back 2.4x more

**The Series S tuning does not apply on Series X.** `VICTORY_WC_ARENA_MB=1277` selects the write-combined arena by its
exact size (`victory-hle\src\modules\xmem\wc_arena.rs:69-71`); on Series X the title asks for 2,199 MB (log: "title
memory asked for as protection 0x2404, kind 0x203000 ... 2199 MB, last 0xd49400000"), so on X there is **no arena
section, no told wc arena, and none of the three `VICTORY_DEMAND_READBACK` windows** (`wc+0x17d10000,0x2d00000`, ...;
no `host::demand` line at all in the X log). The S arena's 45 MiB demand window (`wc+0x17d10000`) is on X a **90 MiB**
copy at arena offset 0x22210000 (0xd6b610000), twice the pixels: it alone is **21 MB of X's 43 MB a frame**, landed
through the title's view, and then compared again by refreshes (most of X's 24 MB of echo, section 4). The rest of the
difference is resolution: the WC GPU view copies are ~1.4-2x their S sizes (36 vs 25 MiB, 10.5 vs 5.4 MiB, ...).

(Pass attribution and the read probe: section 3, from the `cb-*` runs.)

## 3. Does the game read it?

**Static side (a colleague's Ghidra pass, `ghidra\ghidra-findings-2.md` Q3; to be verified, not taken as fact).** The
title reads GPU results through versioned "CpuReadBackShaderResourceBuffer" sets: GPU write into version W
(0x1453f1950), CPU read 2-3 frames later through the readback lock 0x14524dab0 (20 sites, 4 B to 0x3800 B each, well
under 100 KiB a frame), plus 0x140b96aa0 (three windows), 0x14051aab0 (an 8-byte size per item), 0x143a07f30 (rows of a
small mapped texture), 0x142bc4b30 (generic lock, mode 2) and profiler timestamps (write64 / ResolveQueryData). All lock
entries tail-jump into the inner lock 0x145121690, which calls **our** `ID3D12Resource::Map` with its lock record R as
`ppData`; `[R+0x3c]` is the mode (1 read, 2 write, 5 write-no-overwrite) and `u32 [R+0x18]` the length. If that holds,
everything else the card writes (the 15-43 MB a frame copied back) is never mapped for reading.

**Run-time side.**
- **Series X 90 MiB buffer (0xd6b610000+0x5a00000), old run `bench-seriesx-5080-buffer-readprobe`** (Nov 27, the single
  traced-buffer read probe, `VICTORY_BUFFER_TRACE_MB=90`): 30 samples of 2,048 pages each (8 MiB a sample, armed for
  a whole 5-s window, blocks the copy had just landed in): **title read 0, title write 0, runtime read 0, untouched
  61,440 of 61,440 pages**. So 21 MB a frame are copied back into memory nobody touches.
- New probe (`VICTORY_BACK_READ_PROBE=1`, `watch\readprobe.rs` `sample_all`/`fault_back`): every copy's landed
  blocks of the last 5 s, up to 512 blocks a round, first touch per 4 KiB page per copy, title reader offsets.
  - **Arming plain read-write blocks too (`VICTORY_BACK_READ_PROBE_RW=1`) is not safe**: `cb-s-prison-probe`
    (copyback-1, armed during loading) ended in a title access violation (exit 0xC0000005, the title's crash handler
    ran) 85 ms after the first round armed 364 blocks. The cause was not found (a kernel or driver access to a guard
    page is the likely one). Since then only blocks the guards hold read-only are armed (as the Nov 27 probe did), from
    frame 2400. That covers the landings "beside the guards" (~60 % of landed pieces), not those through the title's
    own read-write view.
- Map meter (`traffic.rs` `mapped`, from `resource.rs` `map`): the title's Map calls by `[ppData+0x3c]` mode, and the
  fetched bytes of copies the title ever mapped for reading vs never.

**Results (`cb-s-prison-probe2`, Series S; `cb-x-prison-probe2`, Series X; both `-Saves bench-saves`, 180 s, complete,
exit 0; told check and card check on).** Note: the `bench-saves` copies sit at the addresses of `bench-pool-m-b1`
(0xac6160000, 0xaf4e70000, 0x960710000 on S; 0xfb2600000, 0x1000d60000 on X), not of b3/gpucheck2, so these two runs
may be the other save than their label says.

| | Series S | Series X |
|---|---|---|
| title Map calls per frame, mode 1 (read windows) | 85-90, **65-73 KB** | 96-117, **37-45 KB** |
| title Map calls per frame, mode 2 (write) | 6.6-7.5, 470-520 KB | 5.8-6.9, 390-465 KB |
| other "modes" (callers whose ppData is not a lock record: words read at +0x3c are not modes) | ~15 | ~14 |
| fetched copies ever mapped mode 1 in a window | 6 small ones (0x92016ffa0+0x20000 ...: the readback ring versions, 64-128 KiB) | 3 (0xd20757640+0x20000 ...) |
| **fetched bytes of copies the title maps for reading / never** | **0.19-0.20 MB / 38-64 MB a frame** | **0.13 MB / 64-69 MB a frame** |
| read probe: landed 4 KiB pages armed (read-only-held blocks, 28 rounds of 5 s) | 165,232 in 74 copies | 114,480 in 71 copies |
| first touched by the **title** (read / write) | **0 / 0** | **0 / 0** |
| first touched by ours (refreshes, the told check's and the card check's reads) | 77,331 (47 %) | 36,023 (31 %) |
| untouched for the whole 5-s round (~100 frames, the card rewrote them every frame) | 81,373 (49 %) | 78,457 (69 %) |
| told check stale ranges / card check THE BUG | 0 / 0 (58 windows) | 0 / 0 (58 windows) |

**Answer.** On both profiles, **99.5-99.8 % of the bytes copied back belong to copies the title never maps for reading**,
and in ~280 thousand sampled landed pages the title's code never touched one, read or write, while the copies were
rewritten by the card every frame. The title's read windows (mode 1) total **37-73 KB a frame**, against 15-65 MB a frame
fetched and landed. This agrees with the Ghidra claim: the title reads GPU results only through lock windows, and
those windows cover only the small readback-ring copies. **No read outside a mode-1 window was seen.**

What the evidence does not cover (each is a case a "copy back on read-lock" mode could break):
1. Pages first touched by **our** reads (31-47 % of the sample): a later title read of them in the same round is not
   seen. (The told check and card check cause much of it; a probe run without them would shrink the gap.)
2. Landings through the title's own read-write view (~40 % of landed pieces): not sampled since the read-write probe
   crashed the title (above).
3. **Mode-2 maps** (6-7 a frame, ~0.5 MB): the meter did not test them against fetched copies. Ghidra names one reader
   that reads through a mode-2 (generic) lock, 0x142bc4b30, so a precise mode must land on **every** map of a copy
   with card writes pending, not only mode 1.
4. Direct pointer reads with no lock (Ghidra: the 48 users of the alias window 0x149e1dac0, not all read); scenes
   other than these two saves (cutscenes: the sibling's exposure case; the open world's water maps go through texture
   read-backs, which are a separate path, `texback`, not this copy-back).
5. Which of our reads retire demand windows: in `cb-s-prison-probe2` all three S demand windows "returned to normal
   readback" with reason "runtime read" (`demand.rs:913-921`), i.e. one of our own readers (the told check or card check
   is the likely one; b3 without them kept them armed) touched them, so that run's census (39 MB fetched, the 45 MiB
   window 11.6 MB of it, by `CS_PreSkinSimNodes`) shows S **without** its demand windows.

### Who writes what is copied back (pass census, `VICTORY_BACK_CENSUS=1`)

| copy (S / X) | fetched MB a frame S / X | declared by (top) |
|---|---|---|
| 45 MiB 0x960710000 / 90 MiB 0xd6b610000 (the demand window on S) | 11.6 (windows retired) / 20.3 | **CS_PreSkinSimNodes** (cloth / sim nodes pre-skinning) |
| 50 MiB 0xac6160000 / 0xfb2600000 | 6.9 / 8.7 | CS_PosOnlyLodSkinning, CS_PedStandardSkinning_8/_0 (skinning output) |
| 25 MiB 0xac9360000 / 25 MiB 0xfb5800000 | 2.3 / 1.9 | the same skinning passes |
| 12 MiB 0xaf4e70000 / 36 MiB 0x1011920000 | 2.7 / 5.6 | CSComputeSkinningPedBlendShapesSecMotionVelocity, ...StaticPedProp, ...SlodPed |
| 5.1 MiB 0x963410000 / 12 MiB 0xd71010000 | 3.2 / 3.8 | CS_CachePrevPosition (sim buffer) |
| 1.8 MiB 0xaeaf30000 / 7 MiB 0x1000d60000 | 1.7 / 5.2 | CS_ScreenProbes_ActivateRays, ..._EvaluateRayRequests |
| 2.6 MiB 0xae9290000 / 10.5 MiB 0xffac90000 | 1.6 / 5.1 | CS_RaytraceShadows_Mixed, CS_RayPrePass_Opaque_SSR, CS_RaytraceVBuffer... |
| 3 MiB 0xaea870000 / 7.5 MiB 0xfff790000 | 0.5 / 1.9 | CS_ScreenProbes_GenerateShaderBins / GenerateRayBins |
| 20 MiB 0x1dfd3f40000 (S, before arming) | 5.2 | unnamed compute (the 20 MiB demand window) |
| 8 MiB 0x9915d2000 (S) | 0.5 | ptfx_CS_PreRenderSprite, CS_DrawBatch (particles) |

So the copy-back is almost all **GPU-side intermediate data**: skinning and cloth outputs, motion-vector inputs
(previous positions), screen-probe and ray-tracing work buffers. Nothing of it is a counter or a query result; those go
through the readback rings (above), texture read-backs and the layer's write64/query resolves.

## 4. The self-inflicted loop (our landings re-taken as title writes)

The old figure (`copy-cost-anatomy.md` R3, port OFF, old path): WC GPU views, 214 pages / 14 MB a frame "taken again
after a landing". Under today's baseline (told-writes port on, `VICTORY_LAND_TAKEN` and `VICTORY_LAND_ECHO` on by
default) the loop is **closed for uploads, but not free**:

| per frame | S prison | X prison | S open world |
|---|---|---|---|
| landed pieces through a view of ours (`VICTORY_LAND_BESIDE`) / through the title's own view | 544 / 326 | 1,219 / 826 | 361 / 275 |
| blocks landed beside the guards / of them marked held by the copy (`VICTORY_LAND_TAKEN`: never taken again) | 467 / 458 | 806 / 804 | 296 / 294 |
| landed pages a refresh found written and compared (`VICTORY_LAND_ECHO`): equal to the landing, left | **4.4 MB** | **24.1 MB** | 2.5 MB |
| the same, but the title had written them too: sent up | 2.4 MB | 1.3 MB | 0.8 MB |

- **Marks that already stop it.** (a) `land.rs:494-511` (`VICTORY_LAND_TAKEN`, default on): a block landed through
  our own view beside the guards is noted held by the copy, and the next refresh does not take it (458 of 467 blocks).
  (b) `shadow.rs:2367-2381`, `5918-5970` (`VICTORY_LAND_ECHO`, default on): pages a landing was noted in
  (`note_landing`, `shadow.rs:5898`) are compared 4 KiB at a time at the next refresh; equal pages are left and not
  sent up.
- **What is left.** Landings through the **title's own view** (326 S / 826 X pieces a frame) are writes the kernel's
  write watch sees; the next refresh finds them "written", reads them back from title memory and compares them: 4.4 MB
  (S) / 24.1 MB (X) a frame of reads and compares on the refresh path (the submitting thread and the wide workers: the
  frame's critical path), plus their share of the kernel askings that find them (2.3-3.2 ms a frame of askings on S, all
  causes). At the copy anatomy's 0.35 ns/B that is roughly 1.5 thread-ms (S) and 8 thread-ms (X) a frame.
- **On X it is mostly the 90 MiB buffer**: it has no arena section on X (section 2), so it cannot land beside the
  guards, and its 21 MB a frame land through the title's view and come back as echo. On S the same buffer is a demand
  window (no landing at all).
- **Marks that would remove the rest:** (1) land those pieces through an alias view of ours too (needs a section, as
  the S arena has); (2) tell the journal at landing time that these pages are ours (the told port already counts
  "ours (our threads: landings ...)" tells, 5,861 a frame on S) and reset the kernel's write watch for exactly the
  landed pages while the copy's lock is held, keeping the echo compare only where the title's writes overlap; (3) for
  pieces no one reads, do not land them (section 5, option 1/3), which removes landing and echo together.

## 5. Options, ranked (expected saving from the meters, not from timing)

Saving columns: relay wall (the "copying back" number), processor time freed, and what lies on the critical path
(submitting thread / refreshes). The frame gain is a guess bounded by section 1 (indirect only).

| # | option | S saving | X saving | risk | how to verify |
|---|---|---|---|---|---|
| 1 | **Demand windows on Series X**: name the 90 MiB never-read buffer (`size+0x5a00000@2048`: the selector is implemented and finds it, but the window does not arm on X until the arming test discounts our own landings, section 6; or bring the X arena up with `VICTORY_WC_ARENA_MB=2199` so the existing `wc+0x22210000,0x5a00000` form works, which also brings the arena's told mode and beside-landing: a larger change) | 0 (S has it) | **~21 of 43 MB landed, ~20 of 46 merge thread-ms, ~6 of 21 ms relay wall, ~21 of 24 MB echo compares on the refresh path; frame maybe 2-5 ms** | low: the demand mechanism keeps the window PAGE_NOACCESS and returns it to normal readback at the first CPU access (read or write), fetching the card's bytes first (`demand.rs:869-923`), so a stale read is impossible by construction; prior probe: 0 title reads in 30 samples x 2,048 pages | `GPU-owned window armed` and no `returned to normal readback`; told check stale 0; card check THE BUG 0; census fetched drop |
| 2 | **WC GPU views: copy back only on first CPU access** (generalise the demand window from one-shot per buffer to per 64 KiB block per flight: leave landed blocks on the card, PAGE_NOACCESS on the title's view, fetch a block on its first CPU fault) | most of the remaining 15 MB / 16.6 merge thread-ms / 5 ms merge wall, and the fetch waits (3.6 ms) for blocks never read | the other ~20 MB / 25 thread-ms | **medium-high**: protection churn (each flight that writes a block must protect it again: ~900 blocks a frame on S, ~2,100 on X, VirtualProtect at 2-5 us each plus TLB shootdowns, i.e. 2-10 ms of new CPU work: may cost more than it saves); 29+22+7 pieces a frame on S are written by both the title and the card (mixed pages need merge-on-fault); kernel writes into protected pages; the guards' and told views' bookkeeping | probe first (section 3) to know the read share; then told check, card check, picture captures, gameplay (physics, occlusion, counters) |
| 3 | **Copy back only classes proven read** (`VICTORY_WC_NO_BACK=1` with `_MIN_KB=1024` for the WC GPU views, excluding any copy the probe saw the title read) | up to the WC GPU views' 15 MB / 16.6 thread-ms / ~8 ms relay wall, plus their compare and hash passes on the card and the compare recording on the submitting thread (0.8 ms) | ~40 MB with option 1 | **high without proof**: a stale CPU reader shows only in some scenes (the sibling's "cutscenes went near black" without the minimum: exposure read back); the probe covers read-only-guarded blocks only | probe over many scenes (prison, open world, cutscenes); told check; picture captures at the fixed frames; never ship blind |
| 4 | **Tell our own landings** instead of discovering them (section 4 marks (1)/(2)) | 4.4 MB echo compare (~1.5 thread-ms on the refresh path) + askings | 24 MB (~8 thread-ms) without option 1, ~3 MB with it | medium: a title write between the landing and the reset of the write watch would be lost unless the echo compare stays for overlapped pages | told check, card check (K3 "card == CPU side != title") |
| 5 | **Pool read-back buffers** for texture read-backs (`texback.rs:180` makes a committed READBACK buffer per read-back; `land` zero-fills a `Vec` of the whole allocation and reads it from title memory first, `texback.rs:215-218`) | read-backs and lists 1.6 ms (prison) / **6.2 ms (open world)** of relay time, plus resource creation in the kernel | 2.3 ms | low (same bytes, fewer allocations) | the relay's "read-backs and lists" meter; texture picture captures |
| 6 | **Coalesce fetch fences** (one fetch per landing now; 10.7-12.2 extra card waits a frame, 3.3-6.5 ms) | 1-3 ms of relay wall | 2-5 ms | low-medium (larger landing batches delay the title's completion fences a little) | relay line; settles stay 0 |
| 7 | Move the memcpy off the critical thread | already off (relay + 4 land threads); what remains on the submitting thread is the compare recording (0.77 / 0.97 ms) and the hash passes after sends | | | |

| 8 | **Copy back on map** (the coordinator's "copy back on read-lock", generalised; design below) | **~all of the 15 MB (S) / 43-65 MB (X) landed, the fetch waits, the merges (16.6 / 46 thread-ms), the echo compares, and most compare/hash passes**; keeps 37-73 KB a frame | the same | medium: correct only if every CPU read of GPU-written bytes goes through a Map (all evidence so far says yes; gaps listed in section 3) | verify mode below; told check; card check; picture |

**Option 8 in detail ("copy back on map", `VICTORY_BACK_ON_MAP=verify|1`, not implemented: no context left tonight).**
- *At declaration* (`shadow.rs` `gpu_writes`, the path that ends in `defer_gpu_write`): for a copy in the card's memory
  that is not on an allow-list (the readback-ring copies are small and can simply keep today's copy-back), keep the
  card's writes on the card as `VICTORY_WC_NO_BACK` does, and note the range "card ahead" (per copy, a range set).
- *At every title Map* (`resource.rs:4317` `map`, any mode, since 0x142bc4b30 reads through a mode-2 lock): if
  `[data, data + len)` (len from `ppData+0x18` when the caller is the inner lock, else the resource's width) overlaps a
  card-ahead range: settle the flights that declared it (the relay's `WHY_READ` settle), fetch exactly those bytes from
  the card copy and merge them as a landing does, clear the range. The title maps 2-3 frames after the GPU wrote, so the
  flights are long landed; the cost is one small fetch per map (fewer than 1 a frame hit fetched copies).
- *Title CPU writes into card-ahead pages* (29 pieces a frame "both ways" on S): a page the title writes must not go
  up whole over the card's newer bytes. Either land card-ahead pages before the title's write is sent (a write fault
  on the guarded block is the hook: land, then let the write through), or send only the dwords that changed
  (`send_changed`; it misses a value written again unchanged, so it is not enough alone).
- *Readers without a Map* (the gaps in section 3): keep the title's view of card-ahead blocks PAGE_NOACCESS as the
  demand window does (`demand.rs`), and land on the fault: then a missed reader costs a fault, never a stale read. The
  price is the protection churn of option 2, but only for blocks that are card-ahead, and VirtualProtect only when a
  block becomes card-ahead (once per run for a buffer rewritten every frame, if it stays card-ahead).
- *Verify mode*: run today's copy-back as now, plus the bookkeeping: every landed byte that the on-map mode would have
  left on the card is noted; at each title Map, compare what the title would have seen (title memory before this
  landing) with what it sees; and run the read probe over card-ahead pages without the told/card checks. Gate: zero
  differences at maps, zero title touches of card-ahead pages outside maps, told check 0 stale, card check 0, picture
  identical at the capture frames, on both saves and both profiles, including cutscenes.

Ranking by value for money: **1 (X, done as a switch), 8 (after its verify mode passes), 5, 4, 6, 3, 2**. Option 8
supersedes 2 and 3 if its verify mode passes. Option 2 is the only one that removes most of the
rest on both profiles without trusting a census, but its protection churn is a real cost that must be measured first.

## 6. What was implemented (branch `copy-back`, commits fea085c, 59cc883, 8cd1b84; all default off)

- `VICTORY_BACK_CENSUS=1` (diagnostics): per 5-s window the 16 copies fetched from most, with the pipelines that
  declared shader writes into them (`host\traffic.rs` `declared`/`set_pipeline`, called from `shadow.rs` `gpu_writes`
  and `draw.rs` `tables`/`root_uav`), and the title's Map calls by lock mode against those copies (`traffic.rs`
  `mapped`, from `resource.rs` `map`).
- `VICTORY_BACK_READ_PROBE=1` (diagnostics): the read probe over every copy's landed blocks (`watch\readprobe.rs`
  `sample_all`, `fault_back`, `arm_back`, `kernel_writing`), read-only-held blocks only, from frame 2400.
  `VICTORY_BACK_READ_PROBE_RW=1` also arms plain read-write blocks: **crashed the title once; do not use.**
- `VICTORY_DEMAND_READBACK` entry `size+<bytes>[@frame]` (`host\demand.rs`, all builds): the one registered buffer of
  exactly that size, whole, owned as an address request; nothing when no buffer or more than one has the size. For
  Series X: `size+0x5a00000@2048` names the 90 MiB `CS_PreSkinSimNodes` output that S already owns as `wc+0x17d10000`.
  Unit test `size_request_names_a_whole_page_multiple_and_one_owner_per_size`; the demand and read-probe tests pass
  (11/11); `check --release` and the diag build are clean.
- **Result on Series X (`cb-x-prison-demand`): the selector works, the window does not arm.** "GPU-owned window
  selected by size (size+) start=0xd6b610000 bytes=94371840" at frame 2048, then every 60 frames "GPU-owned window's
  CPU writes still need refresh" (`demand.rs` `arm_window`, the `card_dirty_now` / `nothing_new` test). The cause is
  the loop of section 4: on X the buffer lands through the title's own view every frame (no arena section), so the
  kernel's write watch always shows it written and the window never looks clean. On S the arena's beside-landing keeps
  the title's view clean, which is why S's window arms. So `size+` is a **no-op on X today (safe, nothing changes)**; to
  make it bite, the arming test must discount pages written only by our landings (the `note_landing` bits, as
  `VICTORY_LAND_ECHO` does for refreshes), or X needs the arena (`VICTORY_WC_ARENA_MB=2199` plus a window). Not done:
  out of context tonight.
- No timing A/B was made; any frame-time effect is for a quiet machine.

## 7. Verification runs and what is not known

| run | build | profile / save | what | result |
|---|---|---|---|---|
| cb-s-prison-probe | copyback-1 | S / bench-saves | census + read probe incl. read-write blocks | **title crashed** (0xC0000005) 85 ms after the probe armed read-write blocks during loading; probe restricted since |
| cb-s-prison-probe2 | copyback-3 | S / bench-saves | census + map meter + read probe (read-only blocks) | complete; told check 0 stale, card check THE BUG 0 (58 windows); S demand windows retired by "runtime read" |
| cb-x-prison-probe2 | copyback-3 | X / bench-saves | the same | complete; told 0, card 0 (58 windows) |
| cb-x-prison-demand | copyback-3 | X / bench-saves | census + `size+0x5a00000@2048` | window selected, never armed (section 6); told 0 / card 0 in the 47 windows read |
| cb-x-ow-demand | copyback-3 | X / bench-saves-mandy | the same | queued last; not analysed (out of context): its census lines give the X open-world copy census |

**Not known.**
- The frame-time value of any option (no A/B tonight). Section 1 bounds it: copy-back is off the critical path; it
  costs ~25 (S) / ~60 (X) processor-ms a frame on a saturated CPU, 1-3 ms of submitting-thread work, and the echo
  compares on the refresh path. `VICTORY_KO_EXEC`'s 4.4 ms (S) is an upper bound that includes the driver.
- Whether the title reads pages our own reads touched first (31-47 % of the sample), pages landed through the title's
  read-write view (not sampled), or anything through mode-2 maps / lock-free pointers (section 3 gaps 1-4).
- Which of our readers retires the S demand windows when the told check and card check are on (gap 5): it means a
  verification run with those checks measures S without its demand windows.
- Why arming read-write blocks with PAGE_GUARD crashed the title.
- Save naming: the `bench-saves` runs' addresses match `bench-pool-m-b1`, not b3/gpucheck2.

## 8. Closing the evidence gaps (engineer C2, branch `copy-back`, builds copyback-4/-5)

Runs `cb2-*` (`-Saves bench-saves`, 180 s). Switch strings at the end of section 11. All new code is diagnostics-only
and default off.

### 8.1 What changed in the probe (copyback-5)

- **Our own readers no longer end a page's sample.** A guard fault whose owner (`loadmeter::fault_owner`: first stack
  frame in the title's image or ours) is not the title is let through for one instruction and the page is guarded
  again (`readprobe.rs` `fault_back` -> `rearm_after`): the trap flag for ordinary instructions, a DR0 execute
  breakpoint after the instruction for `rep` string instructions (a `rep movs` single-steps each element). So a page
  counts only when the **title's** code touches it first. Cost: tens of thousands of exceptions a second (the probe
  run's frames are ~0.5 s); a diagnostic only.
- **Read-write blocks (landings through the title's own view) are sampled**, only the 4 KiB pages wholly inside the
  copy (`VICTORY_BACK_READ_PROBE_RW=1`).
- **Every title touch is classed by lock window** (`traffic.rs` `lock_window` / `window_modes_at`): the inner lock
  0x145121690 is hooked at its return (victory-hle `lockhook`, now also for the census / probe; the unlock is left to
  the told port) and `Map` records its `ppData` record, so every window range the title ever opened is known with its
  modes. A touch is "in a read-window range" (mode 1/3 ever), "in a write-only window range" (2/4/5) or "outside any
  lock window".
- The census also lists write-mode (2-5) maps inside fetched copies, and every lock window ever opened over the 16
  most fetched copies; its map list no longer overflows (8,192 -> 131,072 a 5-s window).

### 8.2 Why arming read-write blocks crashed the title (found)

Both crashes (`cb-s-prison-probe`: the title's half-float fill 0x145384fe0, its `vcvtps2ph` store at 0x145384ff5;
`cb2-s-prison-probe`: `VCRUNTIME140!memcpy`) were **access violations on pages with a guard bit nobody armed**. The
guards' own protect (`watch.rs` `protect_alias`, also `protect_alias_part`, `protect_here`) makes a block read-only and,
when the old protection it gets back (that of the block's **first** page only) is not plain read-write or read-only,
puts that value back "as it was" **over the whole 64 KiB block**. With our `PAGE_READWRITE | PAGE_GUARD` (0x104) on the
first page, all 16 pages got a guard bit, including CPU data past a copy's end (0x963936600.. after 0x963410000+0x5265c0).
And on these write-watched private pages (MEM_PRIVATE, 0x20000) a **write to a guarded page raises an access violation,
not a guard violation** (logged: protect 0x104, kind 0x20000, `fixed`), which no handler claimed. Fix: the probe's
samples in a block end (guard bits off) before the guards protect it (`readprobe::before_protect`, called from the three
protect paths under the guards' lock), plus a fallback that takes a stray guard bit off and retries. `cb2-s-prison-probe2`
and `cb2-x-prison-probe2` ran to the end with read-write blocks armed: 0 access violations.

Also found and fixed on the way: copyback-4's `lockhook` took the unlock entry 0x144e8abe0 before the told port, whose
unlock hook was then left out ("hits=0"); copyback-4's X runs were stopped and discarded.

### 8.3 Is `-Saves bench-saves` the prison save?

Yes. Every `bench-saves` run folder holds the prison save files (`SARC0015~f3ad35e1a05a7da0`, as `bench-saves` itself
and `bench-pool-b3`); the Mandy runs hold `SARC0000/0001`. The title's crash context of `cb2-s-prison-probe` gives the
camera at <-2755.1, -2915.5, 12.8>, the prison save's spot (the frozen set's own Nov 24 crash log: <-2754.7, -2913.3,
12.8>). The colleague's address match with `bench-pool-m-b1` is the build's allocation order, not the save. (The
missing face in that run's frame 2048 is the known cold-pipeline artefact, 91 pipelines being made.)

### 8.4 The read table (prison save; S `cb2-s-prison-probe2`, X `cb2-x-prison-probe2`, both complete, exit 0)

S: 29 rounds, **209,207** landed pages armed (read-only-held and read-write), 159 copies. X: 21 rounds, **159,462**
pages, 147 copies. Our own touches let through and re-armed: 13.9 M (S) / 13.8 M (X). Bytes a frame from the census
of sections 2-3 (checked runs at speed; the probe runs' frames are ~0.5 s).

| class of copied-back memory (declared by) | bytes copied back a frame S / X | pages sampled S / X | read by the title? |
|---|---|---|---|
| cloth / sim nodes pre-skinning, 45 / 90 MiB (`CS_PreSkinSimNodes`) | 0 (S demand window; 11.6 if handed back) / 20-21 MB | 5,520 / **28,000** (X through the title's view) | **never** |
| sim previous positions, 5 / 12 MiB (`CS_CachePrevPosition`) | 0 (demand) / 3.8 MB | (demand) / 5,824 | **never** |
| skinning output, 50 + 25 MiB (`CS_PosOnlyLodSkinning`, `CS_PedStandardSkinning_*`) | 6.9 + 2.3 / 8.7 + 1.9 MB | 50,400 / 20,768 | **never** |
| blend shapes / secondary motion / props, 12 / 36 MiB | 2.7 / 5.6 MB | 16,352 / 9,936 | **never** |
| screen probes (`CS_ScreenProbes_*`) | 2.2 / 7.1 MB | 20,884 / 18,704 | **never** |
| ray-traced shadows, SSR, V-buffer (`CS_RaytraceShadows_Mixed`, ...) | 1.6 / 5.1 MB | 14,537 / 18,924 | **never** |
| S default section, 20 MiB (unnamed compute) | 0 (demand window, stays armed without the checks) | not sampled (no access while armed) | never (any CPU access would hand it back; none did) |
| particles (`ptfx_CS_PreRenderSprite`, `CS_DrawBatch`), other small wc copies | ~0.5-1 MB | ~25,000 / ~20,000 | **never** |
| readback ring versions (`CpuReadBackShaderResourceBuffer`, 8-128 KiB) | 0.19-0.24 / 0.13-0.20 MB | 2,500 / 1,000 | **only in mode-1 windows**: 2,340 (S) / 818 (X) reads, all inside read-window ranges, by 0x1401f4c75 (0x1401f48c0, K11), 0x140a9ab74 (0x140a9aad0), 0x143277fb3 (0x143277b10), 0x14082c84f (0x14082c770): the Ghidra Q3 readers |
| small both-ways copies, 384 KiB (S) / 2 MiB (X), mapped mode 2 | ~0.04-0.06 MB each | 3,128 / 1,320 | not read; **written only inside write windows** (1,760 / 902 writes) |
| 1.1 MiB both-ways copies (0x992177000, 0x99228e500, 0x9923a5a00 S; 0xdc64f3000, 0xdc6721a00, 0xdc660a500 X), mapped mode 2 (~450 KB a frame) | 0.01-0.02 MB each | 1,564 / 496 | not read; written in write windows (445 / 50) **and 12 (S) / 3 (X) writes OUTSIDE any window** by 0x1450e23ed, 0x1450e23fc, 0x1450e2408, 0x1450e25b8, 0x1450e25c9, 0x1450e3e30, 0x1450e3e4e |
| 174 MiB graphics buffer | 0 (`VICTORY_GRAPHICS_NO_BACK`) | | |

**Verdict.** No title **read** of copied-back memory outside a lock window was seen on either profile: every title read
(3,158) fell in a read-window range of the readback rings, by the four readback functions Ghidra names, and not one of
~368,000 sampled landed pages of the big classes was touched by the title, with our readers now excluded and the
landings through the title's own view now included. The "lock windows ever opened over the 16 most fetched copies" list
is empty on both. Write-mode maps (gap 3) touch only the small both-ways copies. The one "outside any window" row is
**writes**: three 1.1 MiB both-ways copies the title also writes through a kept pointer (functions at 0x1450e23ed..
0x1450e3e4e). They are not read, but a mode that leaves card writes on the card must land those pages before such a
write (or keep their copy-back: 0.05 MB a frame). Limits: samples (512 blocks a 5-s round), the title's first touch
per page per round, the prison save only, frames slowed to ~0.5 s by the probe.

## 9. Series X demand windows (option 1): done as switches, gate passed on the prison save

**How.** No new code was needed for X beyond copyback-5's check fix: Series X gets **S's own arena tuning at X's
size and offsets**. X's write-combined arena is exactly 2199 MiB (0x89700000 at 0xd49400000), its 90 MiB
`CS_PreSkinSimNodes` buffer sits at arena offset 0x22210000 and its 12 MiB `CS_CachePrevPosition` buffer right after
it at 0x27c10000 (the same layout as S's 0x17d10000 / 0x1aa10000, twice the size). So:
`VICTORY_WC_ARENA_MB=2199`, `VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000`,
`VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048`.
With the section the window's pages land beside the guards through our alias (held by the copy), the title's view
stays clean, and the windows arm, which is what the `size+` selector could not do (a demand window needs a section
alias; X's arena had none). Note this also turns on X's told wc arena (`told: wc arena on`), exactly as on S.

**Result** (`cb2-x-prison-before2` vs `cb2-x-prison-demand2`, both copyback-5, X, prison save, told check + card check
+ census on, 180 s, complete, exit 0; medians of the steady 5-s windows, `cbcensus.py`):
- `GPU-owned window armed start=0xd6b800000 bytes=92340224` (88 MiB; 2 MiB shared with other copies left out) and
  `start=0xd71010000 bytes=12582912`; **never handed back** (no "returned to normal readback", no "touched by a
  reader of ours").

| per frame (X prison) | before | with the windows |
|---|---|---|
| copying back (relay wall) / MB put into title memory | 18.8 ms / 43.1 MB | **13.5 ms / 23.2 MB** |
| relay landing in all | 20.8 ms | 15.4 ms |
| merge on all threads (jobs) | 39.7 thread-ms (246) | **24.4 thread-ms (167)** |
| fetch waits | 5.8 ms | 4.7 ms |
| fetched from the card | 65.2 MB (2,084 pieces) | **44.6 MB** (1,850) |
| landed through the title's view / beside | 831 / 1,228 pieces | 481 / 1,383 |
| echo: landed pages re-read and compared by refreshes | 29.5 MB | **7.9 MB** |
| submitting thread: compare planned+recorded / sends+hash passes | 0.74 / 2.63 ms | 0.71 / 2.46 ms |
| the process on all threads (frame account) | 551 user + 108 kernel = 659 ms | 512 + 96 = **608 ms** |
| told check stale ranges | 0 in 52 windows, **13-128 in 7** ("in a bound range wider than 128 KiB") | **0 in all 59** |
| card check THE BUG | 0 (58 windows) | 0 (58 windows) |
| frame (shared machine, NOT an A/B) | 73.5 ms | 68.9 ms |

**Pictures** (viewed at full size, both runs, pipelines all made): frame 2250 (player at the yard window: hair, neck,
inmate shirt, the yard inmates; 1:1 centre crops), 3450 (dorm: ponytail, shirt cloth, background inmate), 4250 (the
guard NPC in the doorway and the reading inmate with glasses; 1:1 crops of both faces). Same in both runs but for the
animation phase. The skinned characters and their cloth, which this buffer feeds, are right.

**Not done for option 1:** the open-world save on X; X's 20 MiB "default section" analogue (S's second window) was not
looked for.

### 8.5 Open world (S, `cb2-s-ow-probe`, `-Saves bench-saves-mandy`, copyback-5, complete, exit 0)

31 rounds, 216,891 pages armed, 165 copies, 0 access violations. Title reads 4,004: **4,002 in read-window ranges**,
2 classed "outside": one by 0x1401f4c75 in the readback ring version 0x9201cffd0+0x20000 (its other 867 reads in a
read window), one by 0x140a9ab74 in 0x91ede77c0+0x3800 (55 others in a window): the two readback functions, on
readback copies. copyback-5's classifier counted a touch as "outside" also when the window registry was busy
(`try_lock`) or full (65,536 entries), so these two are most likely misclassified; copyback-6 counts those as "not
classed" (spin before giving up, 262,144 entries, a full registry stops classing) and reruns the open world
(`cb2-s-ow-probe2`, `cb2-x-ow-probe`, section 11). Either way they are readback-ring copies, which every design keeps
copying back. Title writes 3,802: 3,780 in write-window ranges, 22 outside: 19 by 0x1450e23ed/0x1450e2408/0x1450e25c9
in the three 1.1 MiB both-ways copies (as in the prison), 3 by 0x140075885 (in the K13 job tree, Ghidra Q1.1) in the
384 KiB both-ways copy 0x95c16c580+0x60000. The big classes: 0 title touches again.

## 10. Copy back on read (option 2/8): not started

Per the order of work it waited for the gates of sections 8-9; those now hold on both saves and both profiles (8.6,
9, 9.2), but the night's budget ended before building it. What exists: the switch name `VICTORY_BACK_ON_MAP` (`host\backonmap.rs`) is
reserved and only makes the inner lock's hook install (`lockmeter::windows_wanted`); the hook already reports every
window at the lock's return (`lockmeter::locked` -> `backonmap::window_opened`, a no-op), with R's pointer, length and
mode. Nothing else of the mode is built; it changes nothing today.

What the evidence of section 8 settles for its design:
- **Keep today's copy-back** (an allow-list, by address, from the window registry and the probe) for: every copy a
  read window ever covered (the readback ring versions, 8-128 KiB, ~0.2 MB a frame), and the mode-2-mapped both-ways
  copies the title writes in write windows (the 384 KiB / 2 MiB set and the three 1.1 MiB copies, writers
  0x1450e23ed..0x1450e3e4e and 0x140075885; 8.6: all their writes are inside write windows). Together well under 1 MB
  a frame.
- **Everything else** (skinning, blend shapes, cloth/sim, screen probes, ray-tracing buffers, particles: 15 MB S /
  43 MB X before option 1): no reader was ever seen, so no landing at all; the first open of a window over such a copy
  (none seen in any run) lands it at the inner lock's return, and the title's view of those blocks is kept no-access
  as a demand window does, so a reader nobody found costs a fault, never a stale byte.
- The open question before building it: the WC GPU-view copies live in the 1.8/3.4 GB placeholder of physical-page
  views; the demand mechanism needs a section alias per window (`inplace::isolated_demand_alias`). Whether those views
  give one (they are views of the physical pool's sections) decides whether the mode is a generalisation of the
  demand windows (low risk) or needs its own fetch path.
- Verify mode as designed in section 5, with the probe's window classes (section 8.1) as its out-of-window check.

### 9.1 Series S: the checks no longer hand its windows back (gap 5 closed)

The reader that handed S's three windows back in checked runs was ours (`host::read`, reason "runtime read"): the
told check's and card check's reads of bound ranges. Both now leave active GPU-owned windows alone (`demand::owns`; the
CPU never writes there while armed, the first CPU access would hand the window back), and `host::read` names its caller
if a reader of ours ever touches one again. `cb2-s-prison-check` (copyback-5, S, prison, told + card check + census,
complete, exit 0): **all three S windows armed and stayed armed**; told check stale 0 in 58 windows, card check THE BUG
0 in all lines. Against the colleague's checked S run (`cb-s-prison-probe2`, copyback-3, windows handed back; it also
had the read-only probe on, so its processor time is not comparable): copying back 12.1 ms / 28.3 MB -> **9.3 ms /
15.9 MB**, relay landing 13.9 -> 11.0 ms, merge 22.3 -> 15.1 thread-ms, fetched 39.5 -> 27.0 MB. Unchecked S runs are
unchanged (their windows always stayed armed); checked runs now measure the real S configuration.

## 11. Counters, what is owed, switch strings

Counters (not frame time; the machine was shared all night):

| per frame | S prison, checked: before -> after | X prison, checked: before -> after |
|---|---|---|
| bytes put into title memory ("copying back" MB) | 28.3 -> 15.9 MB (= S's unchecked config) | **43.1 -> 23.2 MB** |
| relay thread "copying back" wall | 12.1 -> 9.3 ms | **18.8 -> 13.5 ms** |
| merge, all land threads | 22.3 -> 15.1 thread-ms | **39.7 -> 24.4 thread-ms** |
| fetched from the card | 39.5 -> 27.0 MB | 65.2 -> 44.6 MB |
| re-read of our own landings by refreshes (echo) | 3.9 -> 4.3 MB | **29.5 -> 7.9 MB** |
| submitting thread: compare planned+recorded / sends + hash passes | 0.70 / 2.54 -> 0.66 / 2.37 ms | 0.74 / 2.63 -> 0.71 / 2.46 ms |
| the process, all threads (frame account) | (before had the probe on) -> 551 ms | **659 -> 608 ms** |

**Owed: the frame-time A/B on a quiet machine.** The demand windows exist only in diagnostics builds (`host.rs`:
`#[cfg(feature = "diagnostics")] mod demand`), so both arms use a diag build (copyback-6), and the X change cannot be
toggled inside one run (the arena is made at start): alternate whole runs, off/on, several pairs, Series X, prison
save, no census, no checks:
- base `B` = `VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1`
- off: `run.ps1 <label> 180 "B" -Build copyback-6 -Saves bench-saves -ConsoleProfile series-x`
- on: the same with `B;VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048`
- Shipping it also needs the demand module in release builds (today S's own windows are diagnostics-only too).

Runs of this section: `cb2-s-prison-probe` (copyback-4, crashed: the stray guard of 8.2), `cb2-x-prison-before`
(copyback-4, stopped: the told unlock hook), `cb2-s-prison-probe2`, `cb2-x-prison-probe2`, `cb2-x-prison-before2`,
`cb2-x-prison-demand2`, `cb2-s-ow-probe`, `cb2-s-prison-check`, `cb2-x-ow-before`, `cb2-x-ow-demand` (copyback-5),
`cb2-s-ow-probe2`, `cb2-x-ow-probe`, `cb2-s-prison-probe3` (copyback-6). Commits e9b6478, fc0cf66 (not pushed).

### 9.2 Series X, open world (`cb2-x-ow-before` vs `cb2-x-ow-demand`, copyback-5, `-Saves bench-saves-mandy`, checks + census on, complete, exit 0)

Both windows armed (the same two, same offsets) and never handed back; told check stale 0 in 58 windows and card check
THE BUG 0 in both runs. The saving is smaller in the open world: there the cloth buffer was 4.9 MB of X's 43.5 MB a
frame fetched (last 25 census windows) and is 1.5 MB with the window (its 2 MiB head, shared with other copies, keeps
normal copy-back); total fetched 43.5 -> 39.6 MB. The medians of the two runs cover different scene mixes (9,826 vs
5,993 draws a frame: the open world's timing diverges by frame), so their relay and processor figures are not compared.
Pictures (full size, pipelines all made): after run frames 2250, 2700, 2750, 2825 (the player on the stilt-house deck:
face, beard, hair, hand and T-shirt at 1:1 at 2700), 3450 (the cutscene camera on the house, the NPC on the deck, 1:1);
before run 3450 (the player's face at 1:1). No defect in either; the two runs show different moments at equal frames.

### 8.6 Correction: no touch outside a lock window at all (copyback-6 reruns)

copyback-5's window registry stopped at 65,536 windows and was asked with `try_lock`; a full or busy registry made a
touch "outside". copyback-6 (commit fc0cf66) holds 262,144, spins briefly, and calls an unanswered lookup "not classed".
Reruns, all complete, exit 0, 0 access violations:

| run | profile / save | rounds, pages armed | title reads (in read windows) | title writes (in write windows) | outside | not classed |
|---|---|---|---|---|---|---|
| `cb2-s-prison-probe3` | S / prison | 29, 208,675 | 1,830 (1,830) | 2,105 (2,105) | **0** | 0 |
| `cb2-s-ow-probe2` | S / open world | 29, 202,391 | 3,328 (3,328) | 3,653 (3,653) | **0** | 0 |
| `cb2-x-ow-probe` | X / open world | 21, 160,955 | 795 (795) | 1,775 (1,775) | **0** | 0 |

So the "outside any window" writes of 8.4 / 8.5 (into the 1.1 MiB and 384 KiB both-ways copies) and the two reads of
8.5 were the registry's, not the title's: those writes fall in write-window ranges too (S prison: 120 / 129 / 112 in
the three 1.1 MiB copies, all in write windows). X prison was not rerun on copyback-6 (its copyback-5 run had 3
"outside" writes of the same kind). **Final verdict for step 1: on both profiles and both saves, every title read of
copied-back memory fell in a read-window range (readback rings only, by the four Ghidra Q3 readers), every title write
in a write-window range, and the big classes were never touched; no copy-back class has to stay for a reader outside a
window.** The both-ways copies still need care for their in-window writes (land before a write window, section 10).
