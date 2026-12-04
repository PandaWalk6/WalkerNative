# Ray tracing: the work (engineer RT1, from 2026-12-01 21:40)

**LEAD'S FINDING FOR THE NEXT ENGINEER (2026-12-03, after RT4 was cut off by the spend limit; RT4 left commit 26f73ee, build rays-15, run rt-hwv1-prison, no hand-over):**
- Compare run rt-hwv1-prison (S prison): only walk B0 appears (mean 589 rays a frame, max 8,157); agreement with the title's walk 88.1 % weighted, worst 10-s line 52.1 %. OUR rays hit far more (35-48 % vs the title's 0-2 %); the line's what-if "mask 0x80" gives 98.3-99.998 %, "culling none/front" is far worse. So culling back is right; something lets us hit instances the title's walk skips.
- Read by me in the disassembly (`rays-15\victory.exe shader-info --disasm rays-caches\rt3-containers\0873f80dd84a3c5c.bin`), walk B0 at 0x1194-0x12e4: `v39 = v31 & 7` (node pointer type), `v40 = v31 & 6`; at 0x12b8 `v40 == 6` (types 6 and 7), then `vcc = (v39 != 7)`, `v32 = v21 >> 30`, `v33 = v32 & (vcc ? 1 : 0)`, entered when `v33 != 0`. So an instance node is entered only when its pointer type is 6 AND bit 30 is set; **type-7 instance nodes are never entered by this branch**. The same shape at 0xa70 (walk A, bit 31) and 0x19f0 (walk B1). RT3's table has the mask bit but not the type-7 rule.
- Hypothesis (NOT verified): the builder gives type 7 to instances that need an any-hit/alpha test (instance flag 0x8 FORCE_NON_OPAQUE was seen in "instance 0xb") and this opaque-only shadow walk skips them, while our query uses FORCE_OPAQUE and so counts them as blockers. If so the fix is not the mask but the ray flags (cull non-opaque instead of force opaque) or masking those instances out in our TLAS. Check in XboxBvhBuilder.dll what decides node type 6 vs 7, add a what-if column for it to the compare line, and only then change the query. Target: >= 99.9 % agreement, then redo the three-way sheets. Step 1c is NOT proven until then.
The owner lifted the hold on ray tracing (2026-12-01): "Start implementing rt", "use info from prometheus to implement
it". Goal: the title's own rays drawn correctly on the 5080 at a playable cost, as an option OFF by default until the
lead merges it. No stand-ins, no cuts. Our software path (the title's builder and walk) is the exactness reference;
the hardware path (host DXR + the walks lifted to `RayQuery`) is the likely way to an affordable cost.

Tags: **[M]** measured (run named), **[D]** read in code (ours unless a tree is named), **[T]** their text only (a
claim until we measure), **[I]** inferred. Read first: `ray-tracing-readiness.md` (work items W1-W12, test plan 6.3).

## RT4 HAND-OVER (engineer RT4, 2026-12-03 from ~04:30 local; newest: read this first, then H8, H7)

**STATE 2026-12-03 ~23:15** (RT was parked at ~23:00 and resumed minutes later: the owner, "Yes, keep it going"; ray
tracing continues beside the native work, Series X only, at most three game runs between reports)
- Branch `rays` (worktree `candidate-5080-rays`, not pushed, not merged) at **32cfc78**. Built: rays-23 = ca232c1
  (2j), rays-24 = 579880b (2k), **rays-25 = fea76f4** (2l/2m: pool bounded, scratch runs, statics compacted, budget
  from the system's figure, memory line by kind). **e6d4050 (2n, own card timestamps `VICTORY_HW_RT_STAMPS=1`) and
  32cfc78 (2o, `VICTORY_HW_RT_FAST_BUILD=1` for dynamics and a count of refits no top level named; both off by
  default)** go into rays-26, built through safe-build after `rt-hwx3-prison`.
- Caches: rt-13 (compare), rt-11 (hardware), both valid for rays-20..26 (no shader change since).
- The memory gate (route C stage 0, `rt-route-decision.md`): `rt-hwx2-prison` (rays-25) NOT valid: my sampled pass
  times (`VICTORY_PASS_TIMES`) gave each sampled host list a 65,543-stamp query heap; the card's use grew 3.9 GB from
  the first sampled frame while ours stayed flat at ~1.1-1.2 GB (arenas 896-960, held 240-740, pool <= 256, compaction
  saved 325 MB). Do not use the pass-times facility on Series X. Clean re-run `rt-hwx3-prison` (rays-25,
  `tools\rt\run-hwx3.set`, captures `captures-rt-hwx3-prison`): result in H8.18.
- **Next step for whoever picks this up**: read H8.18. If the card stayed under budget and fps rose to >= 22: the gate
  is passed; go on with route C stage 1 (fast-build for dynamics, the submission-aware table, then in-place updates
  tried on Series X with DRED and the debug layer: RD1's plan asked for S first, which the owner's rule now rules
  out). If it stayed under budget and is still slow: build e6d4050 and run
  `run-hwx3.set` + `VICTORY_HW_RT_STAMPS=1` to read our ops' and the lifted program's card ms (the memory line ends
  with them). If it went over budget: find what grows (the memory line splits ours; the pool lines split textures;
  "host copies in the card's memory" splits copies).
- Owner rule since 2026-12-03 evening: **no Series S test runs at all**; Series X only.

**TWO FINDINGS OF 2026-12-03 EVENING (RT4; read these first)**
0. **UPDATE 2026-12-04 08:45 (H8.20-H8.24): THE SERIES X GATE IS PASSED WITH DLSS.** rays-29 (branch `rays-dlss` =
   rays + the two DLSS commits) with DLSS Quality and hardware shadows: 20.8 fps to frame 14,343, the card >= 343 MB
   under its budget throughout (`rt-hwx9-prison`). Without DLSS the same build collapses to ~3.4 fps at a title event
   near game frame 3,400 when the card's margin to the budget is under ~250-300 MB afterwards (hwx4, hwx7, hwx8); the
   control with hardware RT off (20.9 fps) has ~800 MB of margin. Our own card time is ~2 ms a frame; the title's
   walk programs do not grow at the onset (hwx7 stamps). Still to do: our arenas grow to ~3x what they hold (1,168
   MB vs 333 MB in hwx9); chain priority's aside scan is not on rays (run DLSS with `VICTORY_CHAIN_PRIORITY` off).
   Branch `rays-dlss` at ebc6662 (worktree `candidate-5080-rays` is on it); builds rays-26 (stamps), rays-27 (walk
   stamps), rays-28 (drain fix, `VICTORY_HW_RT_LOW_RESIDENCY` switch), rays-29 (+DLSS; `nvngx_dlss.dll` copied in).
1. **UPDATE 2026-12-04 01:40 (H8.18-H8.19): memory is fixed and was only part of it.** Going ~300+ MB over the
   card's budget does cost 4-10x (measured twice in rt-hwx3-prison), and rays-26 now keeps the card under budget for
   the whole run with our part at ~1.2 GB; but rt-hwx4-prison, under budget, still ran the cell scene at 180-440 ms
   after 46 s of 48-52 ms, while our own card time is ~3 ms a frame (stamps). The remaining cause is in the title's
   work, not ours; next: the same build with hardware RT off on Series X (H8.19). The first reading below stands as
   history:
   **Series X hardware ray tracing at ~3 fps: most likely card memory over its budget** (about 75 % sure, NOT yet
   tested by an A/B). In `rt-hwx1-prison` (rays-23, hardware shadows, no compare) the same build ran 57-77 ms a frame
   in the opening. In the very 5 s where the card's memory went over the budget the OS gives us (14,671 of 14,736 MB
   -> 14,888 of 14,536 MB), frames jumped to 680 and then 250-400 ms, and stayed there while memory stayed 250-450 MB
   over. Ours on the card: structure arenas 1,024 MB (935 MB held) and a pool of build buffers of 1,004 MB that only
   grows (Series S: 704 and 617 MB, under budget, 29.5 fps). The X rays-off bench sits at 13.6 GB (30 fps), X software
   rays (rays-6) at 13.8 GB (22 fps). Our build work a frame on X is only 1.5-2x Series S's. The lead's order:
   memory first (pool bounded, one X run kept under budget); refit policy after that (H8.17).
2. **Part of the title's own rehydrated statics is broken on our card**, so the title's software walk is a WRONG
   reference for static geometry. Read back from the card and walked as the title walks them, the structures' trees are
   whole, but some leaves have all-zero vertices: 72 % of the triangles of the first 24 structures at load
   (rt-hwxv7-prison), and over a whole run (rt-hwxv8-prison, counts summed from per-frame rates, about +-10 %) 12 % of
   5.9 M static triangles at our first read (4 frames after the rehydration). 300 frames later most of them are still
   zero (6 of 10 logged structures unchanged, 4 with fewer; 6 % of the re-read triangles zero). The title's rehydration
   in our layer loses vertex data (cause not known yet; it also spoils the software path). Where a leaf is filled it matches what we build from the descs, with the same winding (1,107 vs 4). So the
   "extra blockers on rehydrated statics" of every compare run are the title's loss, not ours; agreement with the
   title's walk is no longer the pass mark for statics: the hardware picture is judged against the owner's console
   stills in `fault-sites\prison-reference` (viewed by the lead). We do NOT build statics from the title's copy
   (H8.15-H8.16).

- Brief (the lead): (1) compare mode `VICTORY_HW_RT_TRACE_VERIFY=1`, one S prison run, fix what it shows; (2) stage 2:
  every traversal program listed, the occlusion-only ones lifted exactly, compare counts for each; (3) first runs
  beyond the S prison (X prison, open world S). Stop and report after (3).
- Branch `rays`: **26f73ee** compare mode (H8.1). Build **rays-15** = 26f73ee (tests: 11 hwrt + 3 ray-query ok; the
  card test now traces one query twice; the compare-mode translation of 0873f80dd84a3c5c validates and makes a
  pipeline, `test-15-shader.log`). Cache **rt-9** = copy of rt-8 warmed with rays-15 + `run-hwv1.set` (store done,
  `warm-hwv1s.log`).
- Run **`rt-hwv1-prison`** (rays-15, rt-9, `tools\rt\run-hwv1.set` = run-hw1c.set + VERIFY, 6 captures): complete;
  read by the lead (note at the top) and in H8.2.
- **Round 2 (the lead's order after the spend-limit stop, ~14:00 local)**: (1) compare line extended, (2) node type
  6 vs 7 in the builder, (3) fix both faults to >= 99.9 % with missed and extra each < 0.1 % in every 10-s line,
  (4) sheets again; then stage 2 and X / open world. Commit **0ef4a05** (H8.3): compare line round 2, the
  compaction-copy region fix, the decoded-cache content check, per-top-level hardware decision; line endings of
  five files that 26f73ee had turned to CRLF put back to LF. Build rays-16, cache rt-10, run `rt-hwv2-prison` (H8.4:
  missed blockers fixed, extra blockers remain). **1a95b12** samples of disagreeing lanes (H8.5), rays-17, cache
  rt-12, run `rt-hwv3-prison` (H8.6: every extra on rehydrated statics). **ebb990b** rehydrated geometries checked
  against the title's own structure (H8.7), build **rays-18** (15:46-15:53, before the lead's X runs reached the
  game), cache rt-13, run **`rt-hwxv1-prison`** (Series X, compare mode, H8.8: no device removed; a steady missed
  stretch; blobs still packed when recorded). **855c321** (2d: packed blobs looked at again later) and **4bf834e**
  (2e: missed lanes sampled) committed, NOT built yet: waiting for the lead's five X timing runs to leave the queue
  (no job of mine queued in safe-build meanwhile, so none can start beside one of them). The lead's queue held six X
  city runs (warm, 64, aside1, told1, told2, aside2), the last ending 17:07; **rays-19** = 4bf834e built 17:07-17:12
  with nothing in the game (tests: 11 hwrt + 3 ray-query ok, the compare program with DXIL 192 validates); rt-13
  warmed for rays-19 + `run-hwxv2.set` (= run-hwxv1.set, captures into `captures-rt-hwxv2-prison`); run
  **`rt-hwxv2-prison`** queued after it. rt-11 (hardware X) still holds rays-18's translations: warm it for the build
  that the hardware run will use.
- **~17:50 the lead: go with round 2f** (constraints: 2d's re-reads removed and an exact count; prove on one known
  mesh first; asynchronous, bounded, a failed read never becomes empty geometry; refit reasons split, updates stay
  off; then an X compare run and an X hardware-only run to the canteen; builds AND warms only through safe-build;
  the lead's queue busy to ~19:15; the two stray files stay, the owner decides). Written: **d7266ed** + **b9362d2**
  (H8.12), not built yet; run sets `tools\rt\run-hwxv3.set` (compare, REHYD_TITLE off: the proof), `run-hwxv4.set`
  (compare, REHYD_TITLE=1), `run-hwx1.set` (hardware only, REHYD_TITLE=1, cache rt-11, captures 4400-9000).
- **State at RT4's report (~17:45 local)**: agreement target NOT met on S or X; cause found (H8.10): rehydrated
  statics differ from what we build from their build descs. Next (not started, the lead to decide): round 2f, build
  rehydrated statics from the title's own blob read back from its card copy; remove/cap round 2d's waiting list
  first. Stage 2 survey written (H8.9), nothing lifted; no X hardware-traversal (non-compare) run yet; no open-world
  run. Branch `rays` at **4bf834e** (not pushed, not merged); builds rays-15..19; caches rt-9, rt-10, rt-12, rt-13
  (compare) and rt-11 (hardware, rays-18 translations). The lead's rule from 17:32: one victory.exe at a time, no
  build/warm while a lead-* run is in the game (check `Get-Process victory` and the newest `bench-lead-*` first).
- 15:40 ET the owner moved the focus to Series X (the lead): correctness and pictures on X from now on; the first X
  hardware-traversal prison run is the first deliverable once agreement is fixed; X numbers are the headline.
- Overlap (reported to the lead): my warm of cache rt-11 (rays-18, `run-hwx1.set`) started 15:55:07 local beside
  the lead's `lead-xt-64-x-city` (in the game from 15:52:54): safe-build let it start because that run has no
  `VICTORY_AB=` and was under 180 s old; the build rays-18 (15:46-15:53) and the cache copies ran before it. My attempt
  to stop the warm processes was refused by the permission system; the warm ran to its end (~11 min).
  Second overlap: the warm of rt-13 for rays-19 started ~17:14 with nothing in the game; the lead's next X runs
  (`lead-xv-warm-x-city`, then `lead-xv-base1-x-city`) entered the game while it ran (their settings have no
  `VICTORY_AB=`, so run.ps1 did not wait for my lock); it ended ~17:28.
- Permission refused (reported to the lead): deleting two stray files `C` and `devnull` (117 bytes each, error text
  of a mis-quoted command of mine at 04:50) that landed in `fault-sites\prison-reference\`; they are still there.

## RT3 STEP 1c HAND-OVER (engineer RT3, 2026-12-03 from ~03:00 log time; read H7)

- Branch `rays`: **4cd844f** step 1c (ray-query DXIL ops, `lower::rayquery` lift of `CS_RaytraceShadows_Mixed`,
  `hwrt::trace`, TLAS root SRVs), **036c056** test fix. Builds: **rays-13** = 4cd844f (tests: validator and lift
  green, one wrong expectation in the card test), **rays-14** = 036c056 (all 3 ray-query tests ok,
  `test-14-shader.log`); cache **rt-8** = copy of rt-4 warmed with rays-14 and `run-hw1c.set` (`warm-hw1c.log`: 3,864
  pipelines made, 0 bad; the switch `VICTORY_HW_RT_TRACE=shadows` keys every translation anew).
- **`rt-hw1c-prison` (rays-14, rt-8, S, 600 s, 08:52-09:04 UTC) COMPLETE** [M]: exit 0, 29.5 fps scored (min 14.1),
  0 ERROR, **no device removed**, no panic; pipelines pending 0 from 08:53:05 (warm cache). Trace line (66 lines):
  **2.0 binds a frame of the lifted 0873f80dd84a3c5c, 1.98 on hardware rays on average; every bind on hardware from
  08:54:46 to the end**; fallbacks only in the first minute (top level not ready 0.02-0.69 a frame while its region
  was new or growing, missing 0.06 once: guest 0x1f93bebd00 before its first host build). Structures line: 5 top
  levels a frame, 2,583 instances, 100 % mapped, host work 7.4 ms. Captures: `captures-rt-hw1c-prison` (4400-9000 +
  16384). By eye against `captures-rt-show-on-prison` (rays-6 software): dorm 5300 and guard-at-the-door 6200 match
  (same sun patches and shadow edges on walls, bunks, character); window 4450 framed differently (drift), the head's
  sun shadow on the wall is there.
- **`rt-hw1c-soft-prison` (rays-14, rt-8, same translations, no VICTORY_HW_RT) COMPLETE** [M] (09:05-09:17 UTC): exit 0,
  29.4 fps scored (min 16.0), 0 ERROR, no device removed; trace line: 2.0 binds a frame, all on the title's walk
  ("no structures" 2.00): the lifted program's software branch.
- **Three-way pictures** (`tools\rt\three.py`, rows `tools\rt\three-hw1c-rows.txt`): `E:\crash\victory-scarlett-5080-runs\
  show-rt-hw1c\01..08-*.png` + `contact-sheet.png`: each sheet rays off (rt-show-off-prison, rays-6) / software
  (rt-hw1c-soft) / hardware (rt-hw1c) / the console still of the same scene (prison-reference, third-party, not in
  the repo). Frames (off / soft / hw): window 4096/4450/4096, dorm 5100/5300/5300, guard at the door 6400/6200/6200,
  corridor 7250/7450/7250, canteen entry 8050/8150/7900, hall near figures 8350/8350/8350, cell gate 8700/8950/8650,
  guard room -/16384/16384. My reading (NOT a pass: someone else must look): software and hardware look alike in
  every pair (sun patches and shadow edges in the dorm, the light shafts in the guard room, the window shadow of the
  head); the rays-off pictures are the hazy/bright ones from the hall on, as before.
- **`rt-hw1c-ab-prison` (A/B 20 s on VICTORY_HW_RT_TRACE, HW_RT=1 throughout) COMPLETE** [M] (09:18-09:30 UTC): exit 0,
  29.55 fps scored (min 15), 0 ERROR, no device removed. On phases: every bind on hardware; off phases: "A/B off"
  (the lifted program's software branch). `tools\ab_stability.py rt-hw1c-ab-prison` (warm from phase 2, 16 pairs):
  pooled off 9,286 frames median 33.5 ms p99 77.1, over 35 ms 39.7 %, over 50 ms 9.6 %, over 100 ms 38 frames; on
  8,815 frames median 33.4 p99 76.5, 36.3 %, 9.5 %, 27 frames; **paired on - off: median -0.32 ms (se 0.49), p99
  -1.2 (se 12.3), over 35 ms -3.4 pp (se 2.2), over 50 ms +0.2 pp (se 1.4): no measurable cost or gain at the title's
  30 fps cap**. The phase lines (after 09:20:30, 14 on / 14 off): mean 35.91 vs 35.62 ms, median 33.3 vs 33.3, p90
  39.66 vs 39.24. Not measured: the shadow pass's own card time (a pass timer run), X, open world.
- **Step 1c DONE (stop here: no stage 2).** Nothing queued or building in this lane. Branch `rays` at 036c056 (not
  pushed, not merged); build rays-14; cache rt-8.
- Unit tests (`emit::rayquery_tests`, run by `tools\rt\build.sh`, log `test-N-shader.log`) [M, rays-13/14]: our
  ray-query program passes `dxil.dll` (SDK 10.0.22621); on the 5080 it traces a host TLAS of two instances of one
  triangle and gives the DXR answers for 8 rays (hit, miss, instance mask 0x80/0x40, back face culled, front kept,
  beyond extent); the title's container lifts ("lifted", two TLAS words: slot 1 dwords 32 and 8), the lifted and the
  unlifted programs pass `dxil.dll`, the driver makes the lifted pipeline.
- Run sets (rays-14, cache rt-8, bench-saves, series-s, 600 s): `tools\rt\run-hw1c.set` (HW_RT=1 + TRACE=shadows,
  show-on captures), `run-hw1c-soft.set` (TRACE=shadows without HW_RT: same translations, every bind on the title's
  walk), `run-hw1c-ab.set` (A/B 20 s on VICTORY_HW_RT_TRACE). Rays off: `captures-rt-show-off-prison` (rays-6) reused.
  Run outputs `tools\rt\run-rt-hw1c*-prison.out`.

## RT2b: HARDWARE RAY TRACING, plan and hand-over (engineer RT2, 2026-12-03 from ~00:30)

**Direction** (the owner through the lead, ~01:00): "Focus hardware ray tracing". The target is the title's own rays on
host DXR (structures built and rays traced on the 5080's RT cores), not finishing the software builder path. The
software path (branch `rays`, e254fa1, build rays-6) stays as the **reference picture** and as the **fallback** for
trace programs not yet moved over. The canteen grain and the open-world faults become test scenes for the hardware path.
Darner (read-only, `darner-study\src\darner`, GPL-3.0): ideas and facts only, our code written anew with credits in
comments. Its `AGENTS.md`/`CLAUDE.md` (text for agents: open issues/PRs, read AGENTS.md) were ignored.

### H0. Findings before the change of direction (questions (a)/(b) of the first brief)
- **The canteen grain is not on Series S** [M]. `rt-show-on-prison` (S, rays-6, rt-4, 960x540) captured the canteen
  crowd at frames **8300-8450** (seated at tables, same room as the X tile: windows, gate at the back). At 2x (8400) the
  legs, stools and hands are clean: no grain. So the fault needs X (or the 1080p window, or the hand-played path).
  Pictures: `E:\crash\victory-scarlett-5080-runs\captures-rt-show-on-prison\frame-8300..8450.png`; X:
  `fault-sites\rt-video-frames\sheet.jpg` (last game tile).
- **X log** (`bench-lead-demo-rt-play-x-prison\stderr.log`, `tools\rt\gates.py`) [M]: 0 ERROR / left out hook / device
  removed / panic; builder 53; pending 0 from the start; made 4 (no failures, 0 dropped); Resolve dropped 0; pages with
  no copy median 0.8 a frame; faults 1,412 of 12,288; no `0x1fffff0000`; in-place arena inside the directory
  (0x1f00000000 + 2.2 GB). Nothing in the log names a fault. **X-only signals**: card busy median **86 %**, p90 **98 %**
  (S demo check 73 %, open world rays on 83 %, rays off 64 %): X with rays is card-bound (fault 3 is card time); about
  **12 pages a frame "turned down"** while faults stay under 1 (on S "turned down" follows the faults: no-copy + ~3):
  pages named by builder inputs but not read, probably harmless [I].
- **Best-supported candidate for the grain** [I, not tested]: W4, compacted sizes read before they land, made worse by
  the card lag on X. `rt-s3a-prison`'s BVH trace counts 50-120 stale copies per 600 frames all through the hall and
  canteen stretch (frames 8350-19750), and our `VICTORY_SLOT_COPY_LATE=1` makes the title's copy out of a size slot wait
  until the list has run on the card: on a card-bound X the title reads older sizes more often, copies structures over
  their neighbours, and dynamic (character) structures carry garbage triangles. It fits faults 1 and 2 (open world is
  card-heavy too) and Darner's text ("hundreds of copies landing on others right after loading and at cutscene
  changes", `docs\fork-ray-tracing.md`; their size answer is on by default). The trivial shared test, if the lead wants
  it: runtime only on rays-6/rt-4, `VICTORY_BVH_SIZE_ANSWER=1;VICTORY_SLOT_COPY_LATE=0` (with LATE=1 the answer would
  still reach the title late). Not run.
- **Scripted input reaches the canteen** [M]: the S walk keys (6510-6925) start the guard's escort, which goes on by
  itself: S rays on: corridor 7300-8250, canteen 8300-8450, hall gate 8500-9000, guard room by 16384 (`rt-s3a`); X
  rays off (`lead-bench-x-prison`): corridor at 8192, guard room at 16384.
- Darner's fixes for skinned characters, bounds, fences and sizes (question (a)) are in H1 below, in their hardware form.

### H1. How the title's ray tracing maps onto host DXR (with what Darner does, and what we have)
| title's piece | where it is intercepted | host DXR | Darner (`hwrt.rs`, `xboxbvh.rs`, `emit\rayquery.rs`) [D unless T] | ours today (branch `rays`) [D] |
|---|---|---|---|---|
| structure builds: `XboxBvhBuilder.dll`, 12 exports; the title uses batched build, prebuild info, batched rehydrate, copy | the title's import binding | `ID3D12GraphicsCommandList4::BuildRaytracingAccelerationStructure`, keyed by the guest destination address | HLE of all 12 exports: the builder never runs; each call becomes an op recorded into the title list (`list::record_hwrt`) and run in list order on a host list (thin lists: `list::external`) | `bvhcalls.rs` (dc5169e) already wraps batched build, prebuild, rehydrate and copy at `apps\victory\src\run.rs` `BuilderCalls` and parses the PC D3D12 layouts (80-byte batched element, 24-byte inputs, 56-byte geometry, 16-byte postbuild). **No op of ours at a place in a thin list** yet |
| bottom levels: geometry descs (VB address/stride/format, IB address/format/count, transform) | at the batched call | triangles BLAS; formats DXR accepts | title formats [T, read by them from the DLL's `LoadTriangles`]: vertex format **16 = 24-24-16 quantised positions**, 8 bytes a vertex, a 32-byte (bias.xyz, swizzle, scale.xyz) header at VB-0x20; index format **53 = meshlet-packed** (16-byte meshlet headers, 4-byte packed triangles 7:7:7:11, u16 vertex indices); 57 -> R16. Decoded on the CPU into upload memory; meshlet IBs cached (skinned meshes reuse the same IB every frame) | title memory reachable on the card: title buffers' host copies (`shadow::in_buffer`, GPU VA = buffer + offset), the in-place wc arena (a GPU upload heap), our arenas. No decoder |
| **skinned characters and hair** | per frame: skinning passes write title buffers, then the title refits/rebuilds their bottom levels | BLAS update (`PERFORM_UPDATE`) or rebuild from the skinned VB, after a UAV barrier | `CSComputeSkinning*` "poses animated meshes solely for BVH input", `CSGenerateHairVB` "hair geometry for BVH input" (`pipeline\make.rs:121-140`); a UAV barrier before every BLAS batch "so prior skinning/compute writes are visible" (`hwrt.rs:3091`); refits on by default (`DARNER_HW_RT_REFIT`) | our hall listing (`captures-rt-show-on-prison\frame-8950-ops.txt`): `CS_PosOnlyLodSkinning` writes whole title buffers (0xA79630000, 26 MB; 0xA76400000, 52 MB) beside builder stages in another list; `CS_PedStandardSkinning_*`; no `CSComputeSkinning` named there (to check in 1a) |
| statics: shipped packed structures, rehydrated | batched rehydrate | BLAS built once from the geometry, `PREFER_FAST_TRACE`, compacted later | the rehydrate descs carry full geometry descs; built once; `DARNER_HW_RT_REHYDRATE=0` is a test for a 4090 hang right after rehydrates [T] | rehydrate wrapper counts only |
| top levels: instance descs (64 bytes, standard) at `inputs.descs` | the batched call (TLAS element) | TLAS, instances' BLAS addresses guest -> host | remapped **on the card** by a compute pass over a guest->host table (instances may be written by the card); an instance whose BLAS is not built: mask 0; only BLASes whose build lies in lists already submitted are named (a lost card on a 4080 when a TLAS named unbuilt ones) | nothing |
| compacted sizes, clones, compaction copies | prebuild / postbuild / copy | host sizes; copies map to the same host BLAS | sizes answered from the host prebuild; copies re-key | the size answer (`VICTORY_BVH_SIZE_ANSWER`, never run) |
| **traces**: compute programs with inline traversal loops around `image_bvh(64)_intersect_ray` (console HLSL `RayQuery` expanded) | the translator | **inline `RayQuery` (DXR 1.1, SM 6.5+) in our translated DXIL**, not raygen pipelines: the title has no raygen/hit shaders, its hit logic is in the same compute program and its shading in ~1,000 Resolve programs reading hit records; a lifted program keeps its bindings and dispatch | `emit\rayquery.rs` (7,740 lines): loops lifted whole (Template A per-lane stack, B wave-shared TLAS + per-lane BLAS) only when every live-out and post-loop load is accounted for; others keep the software walk, which **misses** there (the console structures are never written). TLAS as root SRVs t230..t241. Prometheus: candidate injection (the title's loop kept, the hardware proposes candidates) | the node test emulated (`emit\intersect.rs`), DXIL bitcode writer at SM 6.6 with a generic `dx.op` call (`emit\shader.rs:341`). No ray-query ops, no RTAS SRV metadata, no loop recogniser |
| results | - | the lifted program writes the same outputs its loop did | unchanged title passes | unchanged |
| safety | every build | - | indices past `VertexCount` -> `0,0,0` on the card, positions not finite or > 1e10 -> NaN (inactive), scratch/instance memory leased until the list ran, BLAS budget 10 % of the card's budget (256 MiB-1.5 GiB) with LRU, eviction when the title frees memory (device losses #3706, #31 [T]) | - |

Darner's own numbers [T]: 4090 Series S 35-37 ms against 43-94 software; Series X 1440p 46 against 70; "still a trial"
(hangs on RTX 40 after rehydrates). Its `fork-ray-tracing.md` still says mapping onto DXR "is not practical" (older
text, contradicted by its own HW_RT section: the title describes its geometry in the build calls).

### H2. Host requirements
Our device creation checks shader model 6.6 only (`host.rs` `mesh_shaders`, `victory-shader\src\emit\host.rs:107-121`);
nothing queries `OPTIONS5`. Stage 1a logs the raytracing tier and the highest shader model from our own device at the
first builder call (`VICTORY_HW_RT=1`); RayQuery needs tier 1.1 and SM 6.5. **Verified** [M, `rt-hw1a-prison`]: tier
12 (1.2), shader model 6.8, `ID3D12Device5`: ready. Our translator emits SM 6.6, so ray-query ops fit without raising
the model; the container's feature flags must add the ray tracing tier 1.1 requirement bit when a program uses them. Runtime HLSL: FXC only (`host::compile`,
cs_5_1), enough for decode/remap passes; ray queries must come from our own DXIL writer (no DXC in the tree).

### H3. Stages, each with a provable result
1. **Stage 1, the smallest end-to-end slice on the prison (S)**, behind `VICTORY_HW_RT=1` (default off), with the
   title's builder still running (the software path keeps every term not yet moved over):
   - **1a census and device check** (runtime only, no translation change: rays-7 with cache rt-4). Per 10 s: builds,
     refits, top levels, rehydrates, copies; vertex/index format pairs; opaque share; where VBs/IBs lie (title buffer
     copy / in-place arena / other committed memory / none); instances and whether their BLAS addresses are ones we saw
     built. Proof: the numbers say which inputs a host build can take as they are and which need decoding. Run
     `rt-hw1a-prison`.
   - **1b host structures** beside the builder: an op of ours at the builder call's place in the list (thin stream),
     host BLASes (float VBs by GPU VA; quant24 and meshlet decoded), TLASes from instances remapped on the card, statics
     from rehydrates. Proof: counts, instances mirrored/missing, and a check pass tracing a few hundred rays against
     the host TLAS beside the software walk on the same frame (agree %).
   - **1c one term on hardware rays**: one occlusion program (first choice the sun/distant shadow trace
     `CS_RTDistantShadowTrace32_Tiled`, else `CS_RaytraceShadows_Mixed`: any hit ends the ray, least state leaving the
     loop), recognised by hash first; ray-query DXIL ops and an RTAS root SRV added to our writer. Proof: three-way
     pictures (rays off / software / hardware) at show pairs 01 window-sunset and 02 dorm, and rays traced / TLAS
     found / missing counters.
2. All shadow programs (sun, distant, local lights).
3. Reflections (`RaytraceVBuffer`): hit records (instance, geometry, primitive, barycentrics, t) for the Resolve
   programs; alpha-tested candidates need the title's own test (the candidate path).
4. GI: screen probes and irradiance cache (the veil, black rooms).
5. **Builder off**: HLE the remaining exports, drop the builder's 300-480 dispatches a frame and the structure arenas.
   The cost step for X (22 fps today, card-bound).
6. Hardening and test scenes: canteen on X, open-world house and face, budgets, sanitising, eviction, the player's
   option and caches.
Realistic count: **6 stages, stage 1 in 3 steps**. Darner's hardware path is ~13,000 lines (host 5,200, shader lift
7,700): stages 1c and 3 (lifting) are the largest.

### H4. Unknown
- Whether the trace loops in our IR are liftable as they are (Template B wave-shared top levels; iteration caps; the
  title's alpha tests inside the loop), and which programs the title runs on X but not on S.
- The quant24 header and meshlet layout are Darner's reading [T]: to check against `XboxBvhBuilder.dll` (our Ghidra).
- Whether instance descs are written by the card (then the remap must run on the card, as Darner's).
- Host build cost per frame for the dynamic structures (hundreds of characters' refits), card memory on 16 GB (X),
  device-loss risk on our driver, ordering with our thin lists and the async submit.
- Whether the X grain survives on the hardware path (stage 6 test scene).

### H4b. Stage 1a result: `rt-hw1a-prison` (rays-7, S, 600 s, 06:30-06:42 UTC log time) [M]
- Gates: complete, game exit 0, 30 fps scored; 0 ERROR / left out hook / device removed / panic; builder 53; Resolve
  dropped 0; made 0, loaded 1,743 (but 827 pending at play, drained at +109 s: a slow start with the new exe; s3a on
  rays-6 drained at 27 s); pages with no copy median 18.0, max 69.3; `0x1fffff0000` in 17 of 91 fault lines (known:
  reads past the directory, builder stage 5e687674).
- **Host device** (our own device, at the first builder call): `options5=true raytracing_tier=12 shader_model=0x68
  device5=true ready=true`, i.e. DXR tier 1.2, shader model 6.8 (the highest of 6.5-6.9 the runtime accepted), an
  `ID3D12Device5`: **inline ray queries are available**.
- **Only three geometry formats in the whole run** (vertex/index, DXGI numbers): **6/53** (R32G32B32_FLOAT vertices,
  meshlet-packed indices: 175-265 geometries a frame), **6/57** (float vertices, R16_UINT indices: 22-38 a frame),
  **16/53** (quantised vertices, meshlet indices: the statics, 0-46 a frame, highest while loading). No boxes
  (procedural geometry) at all. 93-97 % of geometries opaque (the non-opaque ones need the title's own alpha test).
- **Per frame** (steady): 38-75 bottom levels (max 91), almost all **refits of levels allowing update** (the
  characters), 200-300 geometries, 120,000-290,000 triangles (max 361,000); **5 top levels** with 2,450-3,480
  instances each; 0.3-1.4 rehydrations (up to 13 structures a frame while loading); 0.1-3.8 compaction copies, no
  clones.
- **Where the inputs lie**: vertex buffers of every dynamic level are in **title buffers** (host copies with a GPU
  address: usable by a host build as they are, no decoding); the statics' quantised vertices are in other committed
  memory (CPU decode, header readable in every case); index buffers: the R16 ones in title buffers or the in-place
  arena (as they are), the meshlet-packed ones (~88 %) in other committed memory (CPU decode once per mesh, cached).
  Instance descs: all in the **in-place arena** (card memory, also CPU-readable). **Every instance read names a
  structure we saw built, rehydrated or compacted** (known 100 %, unknown 0, null 0, mask 0 0): a guest-to-host table
  maps them all. Unread 0.

### H4c-0. The two title formats checked against `XboxBvhBuilder.dll` (RT2, round 2) [D]
Method: the DLL's 52 programs disassembled with our own `rays-7\victory.exe shader-info --disasm` (read-only on the
game file; output in the scratchpad `lt\all.txt`, `lt\disasm.txt`). The decode is in the program named
`LoadTriangles` (container at file offset 0x802d0, compute, 32 threads, two triangles a thread), which switches on a
3-bit index format code (`s_bfe_u32 s48, s20, 0x30010`) and a vertex format code (`s14 >> 16`).
- **Meshlet index buffer (title format 53) = its index code 4: Darner's reading is exact.** Header dwords w0, w1;
  `num_meshlets = w0 & 0x1FFFF` (`s_and_b32 (w0<<4), 0x1ffff0`); packed triangles at byte `12 + num_meshlets*16`;
  vertex indices (u16) at `packed + w1*4`; a packed triangle: i0 bits 0-6, i1 bits 7-13, i2 bits 14-20, meshlet id
  bits 21-31; the meshlet's header at `12 + id*16`, `base = ((m0 << 2) & 0x10000) | (m1 & 0xFFFF)`; index k =
  u16 at `vi + (base + i_k)*2`. **Bit 15 of the vertex stride swaps i0 and i2** (winding); the stride is `& 0x7FFF`.
- **Quantised vertices (title format 16)**: 8 bytes a vertex (`buffer_load_dwordx2`), w0, w1: `q0 = w0 >> 8` (24 bits),
  `q1 = (w1 & 0xFFFF) << 8 | (w0 & 0xFF)` (24 bits), `q2 = w1 >> 16` (16 bits); `a = scale.x*q0 + bias.x`, `b =
  scale.y*q1 + bias.y`, `c = scale.z*q2 + bias.z` (`v_mad_f32`); a vec4 (bias.xyz, swizzle) and a vec4 scale read
  from one descriptor at +0x60 and +0x70; swizzle 0 -> (c, b, a), 1 -> (b, c, a), else (a, b, c) (`v_cndmask` on
  `s7 == 1` after a branch on `s7 == 0`; consistent in all three cases with Darner's reading). **Not provable from the
  shader alone: that the header sits at VB-0x20** (the descriptor's base comes from the builder's CPU-side parameter
  table). Checked at run time instead (step 1b counts headers that are not finite or give positions past 1e5).

### H4c. Step 1b design (from the census)
- At the title's builder call (our wrappers in `bvhcalls.rs`, the title's recording thread): call the real builder
  first (the software path keeps running), then record an owned op (dests, flags, geometry descs, the TLAS's instance
  desc address and count) into the title list at that place: a new thin-stream entry carrying an index into a side
  table (Darner's `record_hwrt` / `list::external` idea), run by our translating thread on the host list, so it lands
  after the builder's own dispatches and after the skinning that precedes them in the title's order.
- Host BLAS: float VBs by the title buffer copy's GPU address (stride 12); R16 IBs likewise; meshlet IBs decoded on the
  CPU once per (address, count, vertex count) into upload memory and cached; statics' quantised VBs decoded on the
  CPU (header at VB-0x20) and built once `PREFER_FAST_TRACE`. Check the meshlet and quantised layouts against
  `XboxBvhBuilder.dll` (`LoadTriangles`) in our Ghidra before trusting Darner's reading. A global UAV barrier before
  each host batch. Refits (`PERFORM_UPDATE`) as host updates of the same host BLAS; compaction copies re-key it.
- Host TLAS per title top level (5 a frame): instance descs from the in-place arena through a remap pass (FXC cs_5_1
  is enough) that writes host BLAS addresses from a per-frame table into an instance buffer of ours; an instance
  whose host BLAS is missing gets mask 0 (counted).
- Proof for 1b: counts per 10 s (host BLAS live/built/updated/failed, TLAS built, instances mapped/masked, bytes), no
  device removal; the agree-% ray check needs the ray-query DXIL of 1c, so it moves there.

### H4d. Step 1b as built (commit b01d785, RT2 round 2; the lead's order: formats, 1b, one run; NO 1c this round)
- Code: `crates\victory-gpu\src\hwrt\structures.rs` (new); `bvhcalls.rs` calls `hwrt::capture_*` **after** each real
  builder call when `hwrt::building()` (= `VICTORY_HW_RT=1` and, under `VICTORY_AB=<s>,VICTORY_HW_RT`, the phase's
  bit); `list.rs` `host_op` / `run_host_op` (runs now, or a `HOST_OP` entry in the thin stream: `list\thin.rs`, a
  `Box<Op>` named once, reclaimed before the replay's skip check); `draw.rs` `State::forget_compute` (the op binds its
  own root signature and pipeline: the title's next dispatch binds its own again).
- What an op does (on the translating thread, under one mutex `Book`): copy ops re-key; bottom levels: geometry by
  geometry, float VBs in title buffers -> a card pass (`SANITISE`, FXC cs_5_1, root SRV/UAV by GPU address) into a
  buffer of the op (not finite or past 1e10 -> NaN), then transitioned to NON_PIXEL_SHADER_RESOURCE; float VBs
  elsewhere, quantised VBs, all indices -> CPU (clamped, flips by stride bit 15), cached in upload chunks (768 MiB at
  most) by (address, count, vertex count, format); otherwise an inactive geometry (3 NaN vertices) in place; refits
  as in-place updates when the shape hash (counts, flags, transform, index width/count) is the same, else a rebuild
  (counted); regions from 64 MiB arenas in RAYTRACING_ACCELERATION_STRUCTURE state; top levels: instance descs copied
  at the call, remapped at the op (found and >= 3 frames old: mapped; else mask 0 over a placeholder of one NaN
  triangle; before the placeholder is 3 frames old: a null structure with mask 0). Scratch, the sanitised VBs and the
  op's upload memory are buffers of the op kept by the list.
- Known shortcuts [D]: (1) a structure is named 3 frames after its first build, a guess for "its list has run"
  (Darner tracks submitted lists; ours does not); (2) a refit reads the title buffer copy without bringing it up to
  date (it relies on the builder's own `memory::bring_up` of the same copy in that list); (3) instances are remapped
  on the CPU from the descs as the title wrote them at the call (the census found them all CPU-written and known);
  (4) per-op `CreateCommittedResource` for scratch and the sanitised VBs (cost shows in "host work ms"); (5) no
  compaction of host structures; (6) a box leaks if the title resets a recording that holds an op unreplayed.
- Line to read: "hardware ray tracing structures per frame (VICTORY_HW_RT=1, step 1b[, A/B])" every 10 s; with the
  A/B, "A/B phase N bits B on [VICTORY_HW_RT]" lines give each 20-s phase's frame times.
- Run planned: **`rt-hw1b-prison`**, rays-8, `tools\rt\run-hw1b.set` (= run-hw1a.set + `VICTORY_AB=20,VICTORY_HW_RT` +
  4 captures 3450/5400/6200/8400 into `captures-rt-hw1b-prison`), bench-saves, series-s, 600 s.

### H6. Step 1c for a successor (RT2, written for a reader with none of RT2's context)

**Goal of 1c**: one of the title's ray-traced terms answered by the host card's RT cores: one shadow trace program
traces against our host TLAS with an inline `RayQuery`, behind `VICTORY_HW_RT=1` (or a sub-switch
`VICTORY_HW_RT_LIFT=1`), everything else unchanged (the title's builder and the software walk keep running, so the
other programs keep their software rays). Proof: three-way pictures (rays off / software / hardware) on the S prison.

**What exists (branch `rays`, build rays-12 or later; read H4b, H4c-0, H4d first)**
- Host structures: `crates\victory-gpu\src\hwrt\structures.rs`. `Book.map` (a `BTreeMap` guest address -> `Host`)
  holds bottom AND top levels (`Host.top`), each with `region.va` (the host GPU address), `ready` (frame from which it
  may be used), `named`/`built` frames. Top levels are rebuilt at every title TLAS build (5 a frame in the prison,
  2,450-3,480 instances each) at the title's guest TLAS address. **Add** a `pub(crate) fn tlas(guest: u64) ->
  Option<u64>` there: the entry if `top && ready <= frame`, else `None` (then the program must take its software walk).
- The census and the counters: H4b, H4d. Switches: `VICTORY_HW_RT=1`, `VICTORY_HW_RT_MB`, `VICTORY_HW_RT_UPDATE`,
  `VICTORY_AB=<s>,VICTORY_HW_RT`.

**Files and functions for the shader side**
1. Ray-query ops in our own DXIL writer (there is NO DXC in the tree; FXC (`crate::host::compile`, cs_5_1) cannot
   emit ray queries). Generic `dx.op` calls: `crates\victory-shader\src\emit\shader.rs:341` (calls `dx.op.<name>` with
   an opcode and args; see its uses for the pattern). Ops needed (DXIL opcodes, SM 6.5+; ours emits SM 6.6):
   `AllocateRayQuery` 178 (i32 constant ray flags -> i32 handle), `RayQuery_TraceRayInline` 179 (handle, AS resource
   handle, ray flags, mask, origin xyz, tmin, direction xyz, tmax), `RayQuery_Proceed` 180 (-> i1),
   `RayQuery_CommittedStatus` 184, `RayQuery_CandidateType` 185, `RayQuery_CommitNonOpaqueTriangleHit` 182,
   `RayQuery_CommittedRayT` 200, `RayQuery_CandidatePrimitiveIndex` 204, `RayQuery_CandidateInstanceID` 202
   (check these numbers against `dxil.dll`'s validator before trusting them: `emit\validator.rs` runs it in tests).
   The container's shader feature flags (`emit\container.rs`, the SFI0 part) need the "raytracing tier 1.1" bit
   (`D3D_SHADER_REQUIRES_RAYTRACING_TIER_1_1`, 0x100000) when a program uses them.
2. The acceleration structure as a resource: a raw SRV of resource kind `RTAccelerationStructure` (16) in the DXIL
   resource metadata, bound as a root SRV. Follow the pattern of our reserved root SRV slots: `SLOT_MEMORY` (254),
   `SLOT_FAULTS` (253), `SLOT_TABLE_STRIDES` (252), `SLOT_WALK` (251), `SLOT_STRIDES` (255) in `emit\shader.rs`:
   declared by the translator, collected into the stage's `root_srvs`, put into the root signature by
   `crates\victory-gpu\src\pipeline\host.rs` `root_signature` (line ~1186), and bound at each dispatch in
   `crates\victory-gpu\src\draw.rs` ~3243-3256 (`if srv && slot == SLOT_MEMORY { SetComputeRootShaderResourceView(param,
   m.directory) }`). Add e.g. `SLOT_TLAS` (a free number below 251) and bind `hwrt::tlas(guest)` there.
3. Which TLAS: the title walks the TLAS whose base address its node test reads from the resource descriptor of
   `image_bvh(64)_intersect_ray` (256-byte units; Prometheus's notes: "node pointer N and base B are header phis of the
   walk loop"). At dispatch the host must know that guest address: either read it from the descriptor the dispatch
   binds (simplest if the program takes it from one root descriptor/constant), or bind the last 5 host TLASes and a
   small table {guest address -> slot} and pick in the shader (Prometheus's "contexts").
4. The node test lowering, where the walk loops are seen: `crates\victory-shader\src\emit\intersect.rs` (lines ~68-87:
   the two instructions; `wide = image_bvh64_intersect_ray`), `emit\lower.rs:6241` (where `image_bvh*` is lowered),
   `lower.rs:1975` (a program's `traces` flag), `lower.rs:552`.

**Which program first**: an occlusion (shadow) trace: any hit ends the ray, the least state leaves the loop.
Candidates named in the rays-off listing `E:\crash\victory-scarlett-5080-runs\captures-int-pic-full-s-prison\
frame-4700-ops.txt`: `CS_RaytraceShadows_Mixed` (compute **0873f80dd84a3c5c**; known behaviour: a pixel is occluded
only when the walk ends on a triangle) and `CS_TraceShadowRays_Checkerboard` (**559d9f0184e15fe3**); also
`CS_RTDistantShadowTrace32_Tiled` (hash not found; "32" may be the 32-bit node test, Template B, harder). Start with
0873f80dd84a3c5c. Rays-on capture listings are partial (55 dispatches at frame 8400): do not look for it there.

**How to recognise its loop (do this by hand for one program first, by hash)**: translate it and print its IR (our
offline commands: `apps\victory\src\main.rs` `Translate`/`ShaderInfo --disasm`; `rays-N\victory.exe shader-info
--disasm <container>` decodes native instructions, as used on `XboxBvhBuilder.dll` in H4c-0). Find the natural loop
containing the single `image_bvh64_intersect_ray`; its header phis are the node pointer and the per-lane stack
state; the ray (origin, direction, inverse direction, extent) is defined before the loop. List every value the loop
leaves to the code after it (for an occlusion trace: hit / no hit, maybe t). Replace the loop region with:
`q = AllocateRayQuery(ACCEPT_FIRST_HIT_AND_END_SEARCH | SKIP_PROCEDURAL)`, `TraceRayInline(q, tlas, flags, mask, ray)`,
a `Proceed` loop that commits non-opaque triangle candidates (or runs the title's own alpha test if the loop has one:
then it is the candidate path, harder), and the live-outs from `CommittedStatus`. Any program you cannot account for
fully stays on the software walk (the builder still runs).

**Pictures to make (three ways)**: rays off = `run-show-off.set` (cache rt-5), software = `run-show-on.set` (cache
rt-4), hardware = `run-show-on.set` + `VICTORY_HW_RT=1` (+ the lift switch; a translator change keys ALL
translations anew, so it needs its own warmed cache: `tools\rt\copy-cache.sh`, then `warm.ps1` through safe-build).
Frames (S, bench-saves, captures list in `run-show-on.set`): window-sunset (show pair 01: off 4096 / on 4450), dorm
(02: off 5100 / on 5300), guard at the door (03: 6400 / 6200), canteen crowd 8300-8450, hall 8650. Scenes drift by
run: pair by view (`tools\rt\show.py`, `tools\k3\match.py`). A scene counts only when someone else has seen it.

**Traps met in 1a/1b (all [M] unless marked)**
- The title's build flags include both `PREFER_FAST_TRACE` and `PREFER_FAST_BUILD`, compaction and `PERFORM_UPDATE`
  (0x3f seen); geometry flags 0x1; instance flags 0xb. Pass only what D3D12 accepts (`build_flags`, masks).
- **In-place updates hung the card** (`rt-hw1b3-prison`: DRED stopped at the barrier after four of our builds;
  debug layer silent). Our map is filled in the order lists are translated (several threads), the card runs them in
  submission order: an update can read a source not built yet. Refits are full builds now (`VICTORY_HW_RT_UPDATE=1`
  to try updates). Same risk for any host object "made" at translation time.
- **The 3-frame "ready" rule is a guess** that a structure's build has run; a top level naming an unbuilt structure,
  or a lifted program tracing a TLAS whose build has not run, may fault. A submission-aware table (Darner's `shown`:
  only structures whose build lies in lists already submitted) is the proper fix.
- Never name a null structure in an instance: mask 0 over a placeholder (one NaN triangle), no top level until it is
  ready.
- Statics are rehydrated ONCE: never let them go for being idle (`rt-hw1b4-prison`: 0.51 % missing after idle
  eviction); the budget's LRU may let some go (counted "built again after that" if the title rebuilds; statics are
  not rebuilt: their instances then get mask 0).
- An A/B off phase must still make new structures (or the on phases miss the statics).
- A pass of ours on the title's list changes its bound compute state: `State::forget_compute` (draw.rs).
- Pooled op buffers are reused 8 frames after the op: another guess of "its list has run" (the async submit runs up
  to a few frames behind).
- Title buffers our layer leaves in COPY_DEST are used as root SRVs (debug layer warnings, also without us): reading
  a skinned VB through a root SRV works on NVIDIA but is not clean D3D12.
- Every run with a new exe starts slowly (~2 min of pipelines pending): judge pictures and cost after `pipelines
  pending: 0`.
- `tools\rt\gates.py` counts DRED's start-up line as "device removed": check `host GPU device removed` and the exit
  code instead.
- DRED light (`VICTORY_D3D12_DRED=light`) gives breadcrumbs without markers: op 31 = BuildRaytracingAccelerationStructure,
  15 = ResourceBarrier, 6 = Dispatch. The debug layer: `VICTORY_D3D12_DEBUG=1` (slow).

### H7. Step 1c as built (engineer RT3, 2026-12-03; the lead's brief: ops, TLAS bound, one program lifted, proof)

**The program read** [D] (`rays-12\victory.exe shader-info --disasm` of the container, extracted from
`rays-caches\rt-4\pipelines\known-shaders.bin` by BLAKE3 prefix; kept at `rays-caches\rt3-containers\
0873f80dd84a3c5c.bin`, title code: never in the repo). `CS_RaytraceShadows_Mixed` (compute 0873f80dd84a3c5c, code
tag 002257ff129096eb, 32 threads, dispatched indirectly per tile of rays): a thread reads its ray entry (packed
pixel), rebuilds the surface position (origin v4-v6) from depth/normal, direction = -sun (v9-v11 = 0 - cbuffer
0x110), tmin v7 = half(entry & 0x7fff) * 0.01, tmax v8 = float(root constant s8). Then **three walk loops** (each its
own LDS stack, instance transforms, box sort, triangle test):
- **A** (node test 0x930, loop 0x6d8-0xddc): top level from the SRV at table slot 1 dword 32 (byte 0x80); NO culling
  (the compiled culling factor is `v_mul_i32_i24 .., 0, ..` at 0xbe8); instance mask bit tested = node dword 12 bit
  31 (`v_lshrrev_b32 .., 31` at 0xa78) = the instance desc's InstanceMask bit 7 -> ray mask **0x80**. Hit -> v15.
- **B1** (0x18b0, loop 0x1658-0x1d6c), run for lanes with no hit in A and v14 != -1: top level at table slot 1 dword
  8 (byte 0x20); back faces culled as the instance flags say (factor 1 at 0x1b78 = DXR `CULL_BACK_FACING_TRIANGLES`);
  mask bit 30 -> ray mask **0x40**. Hit -> v14.
- **B0** (0x1180, loop 0xf28-0x162c): the same trace alone, when root constant s9 == 0. Hit -> v14.
- Every triangle counts (no alpha test in the loops), the first one accepted ends the walk (t in [tmin, tmax)).
  Output: on a hit, `buffer_store_format_xyzw` of the ray entry with bit 15 set (Darner's text agrees); nothing on a
  miss. The hit value after the loop is only tested for zero (and bit 2, always clear for triangles).

**Design** (`crates\victory-shader\src\emit\rayquery.rs`, `lower::rayquery`): the program is lowered as always; at
the end of each walk's preheader a branch on a host word (`USER_HW_TLAS + k`, k = the walk's top level) goes either
to the title's walk or to a block of ours: `AllocateRayQuery(FORCE_OPAQUE | ACCEPT_FIRST_HIT_AND_END_SEARCH |
SKIP_PROCEDURAL [| CULL_BACK_FACING])` (in the entry block), `TraceRayInline` through `t<249-k> space1` with the
walk's initial extent/origin/direction (the header phis' preheader values) and its tmin, a Proceed/Commit loop,
`CommittedStatus`; the hit register gets 1/0 (lanes outside the preheader's EXEC keep their value) and our block
jumps to the walk's exit block, where every walk value read later is a join (the hit: ours; anything else: undef,
and code on the hardware path that reads such a value refuses the lift: checked while lowering, `lift_val`). All the
title's own code around the walks (which rays, the second trace after a miss, the store) stays. Recognition: code
tag + a table of code offsets whose facts are checked in the IR (node test, tmin compare, culling factor, mask bit,
the descriptor loads' table/byte, one way in, one way out). Any failure: the program is translated as before.
Switch: `VICTORY_HW_RT_TRACE` (translation switch: set = lifted, both paths; the host decides per bind:
`shadows` = every lifted program, or a list of hashes; `VICTORY_AB=<s>,VICTORY_HW_RT_TRACE` toggles the use).
Ops in our writer (`emit\shader.rs`): 178 allocate, 179 trace, 180 proceed, 182 commit triangle, 184 committed status,
200 committed t; RTAS root SRV = kind 16 with DXC's element-type tag `!{0, 4}` (trap noted in Prometheus 0.6's
shader.rs: read-only reference); `ShaderFlags` bit 25 + `SFI0` 0x100000. Encoding cross-checked with Prometheus 0.6
(same opcodes and attributes).

**Host** (`crates\victory-gpu\src\hwrt\trace.rs`, `draw.rs` bind): per bind of a lifted program: the title's top
levels = `view_address(slot 1, dword 32 / 8)`; `structures::tlas(guest)` (a top level whose region has held a
build for READY = 3 frames; top levels rebuilt in their own region now keep their ready frame); all found -> words 1
and our TLAS VAs at t249/t248, else words 0 (the walk). Fallback reasons counted: not named, A/B off, no structures
(`VICTORY_HW_RT` off), no view, top level missing, not ready. Line every 10 s: "hardware ray traces per frame
(VICTORY_HW_RT_TRACE, step 1c)". ("programs lifted by the translator" counts translations made in that process: 0 in
a run served from a warmed cache; "lifted programs bound [..]" is the run's proof that its translation is lifted.)

**Results** (details in the hand-over at the top) [M]: tests green on rays-14; runs rt-hw1c (hardware), rt-hw1c-soft
(software, same translations), rt-hw1c-ab (cost): all complete, no device removed; 2.0 binds a frame, all on hardware
after the first minute; pictures `show-rt-hw1c\` (to be looked at by someone else); no measurable frame cost at 30 fps.

**What was NOT validated / still unknown**
- DXIL: only `dxil.dll` of SDK 10.0.22621 (our modules declare validator 1.6) and the NVIDIA driver's pipeline
  creation; no DXC in the tree, no newer validator, no other vendor's driver (AMD, Intel untested).
- Hit-for-hit agreement of the hardware answer with the title's walk on the same rays and frame was NOT measured
  (pictures only, from different runs: views drift). A compare mode (both paths in one dispatch, counts of agree /
  hardware-only / software-only hits in a root UAV) is the next proof to build.
- Culling: factor 1 is read as DXR `CULL_BACK_FACING_TRIANGLES` with DXR's instance flags; that the console's
  denominator sign and our host winding (decoder flips on stride bit 15) agree is inferred (bvh.rs: positive
  denominator = clockwise from the origin, as DXR's front face), not proven per pixel. Closed occluders cast the same
  shadow either way; one-sided geometry would differ.
- Instance masks: walk A tests node dword 12 bit 31, B bit 30, read as the instance desc's InstanceMask bits 7 and 6
  (ray masks 0x80 / 0x40); the instance node's dword 12 being the desc's is inferred from the flags byte use, not read
  in the builder's instance-node writer.
- The READY rule (3 frames) for top levels is the same guess as for bottom levels (no submission-aware table); a
  title list reset unsubmitted after our op could leave a named region unbuilt.
- Instances whose bottom level is younger than READY frames have mask 0 in our top level: those objects cast no
  hardware shadow for 3 frames (0.3 instances a frame of 2,583 in rt-hw1c).
- Cost: hidden by the 30 fps cap on S; the pass's own card time and X are not measured.

**Next (not started; the lead's word needed)**: the compare mode above; `CS_TraceShadowRays_Checkerboard`
(559d9f0184e15fe3) and the other shadow programs into `KNOWN` (stage 2: read each one's walks as done here; the table
is per program); then a submission-aware ready table before X.

### H8. Compare mode, stage 2, first runs beyond the S prison (engineer RT4, 2026-12-03)

**H8.1 Compare mode as built** (commit 26f73ee, build rays-15) [D]. Switch `VICTORY_HW_RT_TRACE_VERIFY=1` beside
`VICTORY_HW_RT_TRACE` (a translation switch: keys every translation; needs its own warmed cache). In this mode
`lower::rayquery` does NOT replace a lifted walk: at the end of its preheader, on a dispatch the host lets trace on
hardware (the same host word as 1c), our block traces the walk's ray (the preheader's extent/origin/direction and the
walk's tmin, the same values the 1c lift uses) through the host top level NINE times with one ray query reused
(FORCE_OPAQUE | SKIP_PROCEDURAL; per trace ACCEPT_FIRST_HIT and the culling as named): (0) as lifted; (1, 2) the two
other cullings (walk A: back, front; walks B: none, front); (3) the other mask (0x40 <-> 0x80); (4) mask 0xFF;
(5) from tmin/2; (6) to 1.05 tmax; (7) mask 0xFF, no culling, both ends widened ("anything"); (8) closest hit as
lifted (no first-hit end): its t within 1 % of the range from tmin / from tmax. The bits are carried into the walk
(a phi in the block before its header), the title's walk runs as always and gives the program's result (the picture is
the software one), and at the start of the walk's exit block each lane that took the walk (the preheader's guard)
compares `hit != 0` of the walk with ours. Per walk 16 counters (rays, title hits, our hits, title-only, ours-only,
agreement under each variant 1-4, title-only lanes explained by mask 0xFF / other culling / tmin/2 / 1.05 tmax /
anything, ours-only lanes with closest t near tmin / near tmax): packed four a dword, summed over the wave
(`waveActiveOp` sum), one lane adds them with atomics into the root UAV `u245 space1` (`SLOT_RT_VERIFY`, 8 KiB:
32 programs x 4 walks x 16). Host (`hwrt\verify.rs`): after each dispatch of such a program the list copies the
counters to a pooled read-back buffer and clears them (as `host\walk.rs`); read at the list's reset; the 10-s line
"hardware ray trace compare per frame (VICTORY_HW_RT_TRACE_VERIFY)" per walk. Unit tests: the card test traces one
query twice (reuse gives the second trace's answers), the compare-mode translation of 0873f80dd84a3c5c validates
(`dxil.dll`) and the driver makes its pipeline.

**H8.2 `rt-hwv1-prison` read (rays-15, rt-9, S, 600 s, 09:49-10:01 UTC)** [M]: complete, no device removed. Only
walk **B0** ever has rays (root constant s9 is 0 in every S prison dispatch seen): **walks A and B1 are not reached by
any S prison scene** (no line in 600 s). Two faults, not one (the lead's reading agrees): (a) EXTRA blockers early
(09:50:48 ours 35 % vs title 1.7 %, 09:51:08 ours 47.9 % vs title 0.002 %; 900-1,350 extra rays a frame);
(b) MISSED blockers later (09:59:29: 5,427 rays a frame, title 12.5 %, ours 3.5 %, 652 missed and 160 extra a
frame, the "anything" variant (mask 0xFF, no culling, ends widened) recovers 5.9 of 652; 09:59:59: 321 missed a
frame, anything recovers 57). Quiet stretches agree 97.5-100 %. Culling: back is right in every line with rays
(none/front are far worse). Mask 0x80 "agrees" only where the title hits nothing, and fails badly where it hits
(22 % at 09:59:59): not a mask fault.

**Node type 6 vs 7 in `XboxBvhBuilder.dll`** [D] (RT2's disassembly of the DLL's 52 programs, `lt\all.txt` in the
scratchpad): every node pointer is written as `v_and_or_b32 p, byteoffset>>3, 0x1ffffff8, type`. Types: 4/5 box
nodes (`v_cndmask_b32 .., 4, 5` at 0xd90 of program 1863c46cb0f44a9f), **6: every 128-byte leaf (instance) without
condition** (0x3f0 of 1863c46cb0f44a9f, 0x2ec of a173ec201c3d8997 and others), **7 vs 0 for the 64-byte leaves of
bottom levels**: `dword 15 == 0 ? 7 : 0` (0x420-0x430 of 1863c46cb0f44a9f, 0x1c58-0x1c74 of a173ec201c3d8997); the
type-7 branch then reads an AABB (two float3 at +16 and +28), the type-0 branch three vertices (+0, +12, +24); a
triangle leaf's dword 15 is written with bit 31 set (0x354-0x36c: `0x80000000 | ...` or `0xc0000000 | ...`), never 0.
So **type 7 is the procedural (AABB) leaf, not a kind of instance**; instances are always 6; the walks skip 7 as
`SKIP_PROCEDURAL_PRIMITIVES` does, and the census counts 0 AABB geometries. The hypothesis "type 7 = non-opaque
instances" does not hold; the opacity what-if is in the round-2 line anyway (a measured answer).

**Two defects found by reading** [D] (both fit missed AND extra blockers): (1) `structures.rs` built a bottom level
over its old region in place when `Arc::strong_count(&region) <= 2`; a compaction copy (`copy` op: the title builds
into a temporary address, compacts into the final one, builds the next structure at the temporary address) shares
the source's region, so the count is 2 and the next build at the temporary address overwrote the copy: the copied
instance then showed another structure's geometry (blockers missing where it was, extra where the other one lands).
1.6-2.5 compaction copies a frame were counted in hwv1. (2) The decoded cache (indices of every format, quantised
positions) was keyed by (address, counts, format) only, never checked against the title's bytes: memory the title
reuses for another mesh with the same counts kept the old triangles. A third suspect stays open: instances left out
as "not ready" (9.7 a frame at 09:59:29).

**H8.3 Round 2 as built** (commit 0ef4a05, build rays-16) [D]. Compare line per walk: `ALL rays: true hits, true
misses, MISSED (n, %), EXTRA (n, %), agree, title hits %, recall, precision; missed with mask 0xff / anything / ends
widened / other culling; extra not opaque / near tmin / near tmax; agree if culling X, Y, mask other, mask 0xff,
non-opaque culled`, and when some dispatches had an incomplete top level the same split COMPLETE / INCOMPLETE, plus
per walk the top level's age (0/1/2+ frames) and the left-out instances with the walk's mask bit. The opacity what-if
is a second ray query allocated without FORCE_OPAQUE, traced with `CULL_NON_OPAQUE` (0x80). Structures: in-place
build or update only when no other address names the region (`== 1`), else a new region (counted "builds given their
own region because a copy shares theirs"); top levels likewise; decoded entries carry a hash of the title bytes they
came from (indices: the raw index bytes, or the meshlet header, meshlet headers, packed triangles and the index table
as far as the decode reads it; quantised: header and vertices) and are decoded anew when it differs (counted). Trace:
each top level decides on its own (word `USER_HW_TLAS + k` per top level; the shader already branched per walk), so
an unready top level of a walk that does not run no longer sends the program's other walks to the title's walk;
"binds with only some top levels on hardware" counted.

**H8.4 `rt-hwv2-prison` (rays-16, rt-10, S, 600 s, 19:53-20:05 UTC)** [M]: complete, exit 0, no device removed, 0
ERROR, 27.4 fps (compare mode: nine queries a ray; not for timing). Again only walk B0. **The MISSED fault is gone**:
the stretch that missed 652 and 321 blockers a frame in hwv1 (9.5 min in, frames ~14,000-15,000) now reads 20:03:58
3,129 rays a frame, title hits 55.4 %, missed 1.11 (0.036 %), extra 5.43 (0.17 %), agree 99.79 %; every other line
from 19:55:57 to the end has missed <= 0.22 a frame. Builds given their own region because a copy shared theirs:
0.06-1.32 a frame (the defect's trigger, now harmless); decoded entries whose title bytes changed: 0.00 in every line
(the cache was not the cause in this scene). **EXTRA blockers remain** in the opening cutscene (frames ~1,300-2,300,
the diner at night, `captures-rt-hwv2-prison\frame-2048.png`): 19:54:46 4,119 rays, title hits 1.4 %, ours 36 %
(1,445 extra a frame, 47 of them near tmin), 19:55:06 884 extra (title 0 %), 19:55:16-36 2-3.4 % extra; and one line
at 20:03:28 (97 extra a frame, 73 of them within 1 % of tmin, the top level incomplete in 0.16 of 0.45 dispatches).
The opacity what-if changes nothing (agreement with non-opaque culled = as lifted in every line): not an opacity
fault. Culling back confirmed again. Lines with title hits 0 and ours 36 % agree 98.6 % under mask 0x80: the extra
blockers are instances with bit 6 that the title's walk does not hit. Round 2b adds samples of each disagreeing lane
(H8.5) to name them.

**H8.5 Round 2b as built** (commit 1a95b12, build rays-17, cache rt-12 warmed with `run-hwv3.set`) [D]. Compare mode:
the closest-hit trace's committed instance index, geometry index and primitive index (DXIL 207, 209, 210) and t are
carried through the walk (phis beside the bits); at the exit each disagreeing lane takes a slot (atomic counter after
the counters) and writes 8 dwords: kind (1 extra, 2 missed), walk, program, our instance / the walk's hit value,
geometry, primitive, t. Host: each dispatch's samples are named through the top level's snapshot taken when it was
built (the title's desc of that instance: bottom-level address, ID, mask, flags, position, x axis; and whether it was
mapped / not ready / missing) and the bottom level's per-geometry provenance (vertices from a title buffer on the card,
quantised cached/now, CPU floats, inactive; indices meshlet/R16/R32; transform; OPAQUE; winding flipped; vertex count;
copy; rehydrated; age); a line "hardware ray trace compare samples (round 2b)" names the eight most frequent (kind,
bottom level, geometry). Also: a top level's instance descs are read again from title memory when its op runs (the op
runs at the list's replay, after the call); instances whose bytes changed since the call are counted (any byte;
mask/ID/flags; bottom-level address) and the bytes of the op's time are used.

**H8.6 `rt-hwv3-prison` (rays-17, rt-12, S, 600 s, 20:31-20:43 UTC)** [M]: complete, exit 0, no device removed, 0
ERROR, 26.3 fps (compare mode). Only B0 again. Missed blockers stay ~0 (max 0.54 a frame). Extra blockers: the
opening cutscene again (20:33:11 1,287 a frame of 4,091 rays, title hits 1.2 %; 20:33:31 878 a frame, title 0.001 %;
20:34:11 15 of 22 rays) and small amounts later (0.2-1 a frame at a constant t 0.68-0.72; 20:41:32 49 a frame).
Descs changed between call and op: 0.00 in every line (not the cause). **Every extra sample is on a REHYDRATED
static bottom level with quantised vertices and meshlet indices** (instances mask 0x60, flags 0, no rotation): most
often geometry 1 of 8 (13,691 vertices) of one mesh rehydrated at several addresses over time (0x6ac000100,
0x74d800100; instance at ~(17.6, -359, 21)), geometry 0 of 6 (15,655 vertices) of another (0x736c00100,
0x74b100100; at ~(-439, -277, 20)), and some 20 more rehydrated statics with 1-5 a frame. Missed ~0 means our
geometry is a superset of what the title's walk hits. Reading: a rehydrated bottom level is the title's prebuilt blob
at the build's address; the build descs passed to `RehydrateRaytracingAccelerationStructureBatched2X` list the
mesh's geometries, which the blob need not all hold; we built every listed geometry. Not proven which side is
"right" against the console (no console still of the opening cutscene); the software walk is the exactness rule.

**H8.7 Round 2c** (commit ebb990b, build rays-18; victory-gpu only, translations unchanged: cache rt-12/rt-13 stay
warm) [D]: for a rehydrated bottom level, the title's own structure at its address is read from title memory (header
dword 0 version 6, marks 0x8000 bottom / 0x100 still packed, dword 3 leaves, dword 13 their offset; leaves of four
vertices, dword 12 bit 7 a second triangle: RT1's leafcensus reading), its vertices put on a 1 cm grid; each listed
geometry's vertices (up to 64 sampled, its transform applied) are looked up there; a geometry with none of 8 or more
found stays inactive ("not in the title's own structure"). `VICTORY_HW_RT_REHYD_MATCH=0` turns it off. Counted in the
structures line (checked, not readable, geometries looked at / absent / in part), the first 24 logged one line each.
Not yet run. Next run (the owner's focus moved to Series X, 15:40 ET): `rt-hwxv1-prison` = `tools\rt\run-hwxv1.set`
(run-hwv3.set + the three X settings + `VICTORY_HW_RT_MB=1280`, cache rt-13 = copy of rt-12, the full capture list
4400-9000: in the compare mode the pictures are the software path's, the X software reference), rays-18,
`-ConsoleProfile series-x`.

**H8.8 `rt-hwxv1-prison` (rays-18, rt-13, SERIES X, compare mode, 600 s, 21:05:52-21:16 UTC)** [M]: the first run
of host structures and ray queries on X. Complete, exit 0, **no device removed**, 0 ERROR; **4.7 fps** (compare mode:
nine queries a ray plus copies; X reached only frame ~4,500 in 600 s, the window scene: no canteen); not a timing
run, the cost of the hardware path on X is NOT measured yet. Structures: 5 top levels a frame, ~4,770 instances,
99.98 % mapped, 0 missing, 0-3 not ready; host structures 855-865 MB of the 1,280 MB budget, arenas 960 MB, pooled op
buffers **1,008 MB** (S: 628), host work ~10 ms a frame. Every bind on hardware. Only walk B0 again (A and B1 not
reached on X either). Compare: opening extra blockers as on S (21:06:55: 5,880 extra of 17,586 rays, title hits
1.6 %); then 99.85-100 % until **a steady MISSED stretch 21:11:39-21:14:11** (window scene, static camera): ~495 rays
a frame, title hits 19.8 %, ours 10.8 %, **missed 44 a frame (9.0 %)**, extra 0, top levels complete (nothing left
out, nothing not ready, no shared region, no stale decode); of the 44 missed, other culling recovers 27, mask 0xff 8,
the "anything" variant 37; the walk's hit value is always 0x4640 (a node pointer inside its bottom level, so not one
triangle). Also 21:09:17-21:11:08: 3-5 rays a frame, ~1 of them missed. **Rehydration check (2c)**: every rehydrated
blob reads "still packed" (marks 0x100) when its rehydration is recorded, so nothing was checked (the title unpacks
on the card later): round 2d (commit 855c321) looks again later and builds again; round 2e (4bf834e) samples a
missed lane with what the "anything" trace hit (instance desc, provenance, front face). Captures (software path, X):
`captures-rt-hwxv1-prison\frame-1024/2048/4096/4400/4450/4500.png`.

**H8.9 Stage 2 survey: every program of the title that walks** [D] (`rays-15\victory.exe shader-info --disasm` over
the pipeline book `rays-caches\rt-9\pipelines\known-shaders.bin`: every container holding an `image_bvh*` node test;
names from the container's `_Wrapped` string; disassemblies and containers kept outside the repo: scratchpad `bvh\`,
`rays-caches\rt4-containers\`). **64 programs**, 40 named as shadow/occlusion work, 24 others:
- Same walk library as the lifted program (64-bit node test, first-hit end `v_cndmask .., 0, 3`, the type-7 test,
  mask bit 30/31 shift, culling factor): only **CS_RaytraceShadows_Mixed** (3 walks, lifted), **CS_IrradianceCache_
  ShadowTrace** (1 walk) and **_WithFar** (2 walks). The IrradianceCache one read: mask 0x40, no culling, tmin the
  constant 0 (`v_cmp_gt_f32 s0, 0, t`, a form KnownLoop does not take yet), hit v10 used only as `== 0` (store 0.5 or
  0): occlusion-only; its top level is chosen by control flow between table bytes 0x40 and 0x20 (two descriptor
  loads): needs both top levels bound and the same choice in our block. Runs in the S prison (seen in the listings).
- Occlusion by name but another walk shape (32-bit node test `image_bvh_intersect_ray`, no `0, 3` first-hit select;
  each to be read before any lift): CS_RaytraceShadows_Shared (6 tests), CS_TraceShadowRays_Checkerboard (2; runs in
  the S prison), _Eighth/_Quarter/_Half/_FullAdaptive (4-8), _Full and _Fullres (64-bit, 1-2), CS_RTDistantShadowTrace
  ×4 (4-10; three run in the S prison), CS_RTDistantLODLightShadow (8), CS_LaserLightShadowRaytracing (2; S prison),
  CS_RTShadowTrace32* ×20 (4-72 tests each, the biggest programs: 8k-47k instructions), CS_ComputeClosestDepth (2),
  CS_CollisionRaytraced (1, 64-bit).
- Not occlusion (hit data out; stages 3-4): CS_RaytraceVBuffer ×6 (3-14 tests), CS_Primary_GatherVBuffer ×2,
  CS_IrradianceCache_GatherVBuffer ×2 (3-8), CS_GatherAlphaVBuffer ×2 (2-4), CS_ScreenProbes_TraceRays ×8 (3-10),
  CS_DeferredGather ×4 (1-2), CS_PPR_Raytrace (3; reflections).
Nothing of stage 2 is lifted yet: the lead's round-2 order puts it after the agreement target.

**H8.10 `rt-hwxv2-prison` (rays-19, rt-13, Series X, compare mode, 17:28:49-~17:41 local)** [M] and the cause of the
remaining disagreement. (a) Round 2d does not work: the rehydrated blobs never read unpacked in title memory (packed
when built 1-3 a frame, read later 0.00, waiting 2,056-2,495 and growing: the title unpacks them on the card only; the
CPU copy stays packed). rays-19 re-reads ~2,500 waiting headers each frame: remove or cap this before any timing run.
(b) **The missed samples (2e) name rehydrated statics too**: where the title's walk hit and our as-lifted query
missed, our "anything" trace (mask 0xff, no culling) hits rehydrated quantised/meshlet bottom levels (e.g.
0xbfa900100 at (195, 356, -9), 0xc33400100) with **front face 0**: the triangle we build faces the other way from
the one the title's blob holds, so our back-face culling drops it; some missed lanes hit nothing at all in ours.
(c) Together with H8.6 (extra blockers only on rehydrated statics, geometry 1 and 6 of one 8-geometry mesh):
**for rehydrated statics, the triangles we build from the build descs given to
`RehydrateRaytracingAccelerationStructureBatched2X` are not the triangles of the title's prebuilt blob** (extra
geometries, opposite winding for some, some missing); for everything the title builds itself (characters, dynamic
and built statics) the walk and our query agree to 99.9-100 % in the S and X lines with rays. Proposed fix (round 2f,
not written): build a rehydrated static from the title's own blob as the card holds it after the rehydration (a copy
of `[dest, dest + size)` from its card copy to a read-back buffer some frames after the rehydration, `size` from the
call's `sizes` array; parse the leaves: four vertices, triangles (0,1,2) and (1,3,2) when dword 12 bit 7; build the
host bottom level from those triangles in that order), so the triangle set and winding are the title's by
construction. Until then the target (>= 99.9 % with missed and extra < 0.1 % in every line) is not met on S or X.

**H8.12 Round 2f as written** (commit d7266ed; the lead's go with constraints, ~17:50) [D], NOT built yet (the
lead's queue holds the machine until ~19:15; builds and warms only through safe-build, `lead-` now on the quiet
list). (1) Round 2d's per-frame re-read of the waiting headers is removed; an exact running count of parsed
read-backs is printed ("read ... (so far N)"). (2) Read-back: a rehydrated bottom level built from its descs is queued
(at most 4,096 waiting); at the end of an op, at most two whose build is 4 frames old, still ours (same address,
still the rehydrated structure we built that frame) and whose title buffer has a card copy holding all its bytes, are
copied by a pass of ours (`copy16`, the card copy read as a root view as the vertex pass does) into a pooled buffer and
on into a read-back buffer the list keeps; at most 16 in flight; read at the list's reset. Bytes read: the call's
`sizes` value up to twice it (64 KiB more at least), never past the card copy's end (a root view is unbounded) nor
32 MB. Parse: version 6, the bottom-level mark, NOT packed (0x100), leaves in range; triangles 0,1,2 and, with dword 12
bit 7, 1,3,2 (`victory_shader::bvh::TRIANGLE_VERTICES`); a triangle with a coordinate not finite left out; no
finite triangle = a failed read. Compare: our triangles as we build them (CPU decode, our flips, transforms) against
the title's on a 1 cm grid, corners sorted, winding = parity of the order: per structure the title's triangles,
same winding, the other winding, not in ours, ours not in the title's; per geometry of ours likewise; the first 40
structures and any differing by more than 1 % (200 lines at most) logged. A failed read or parse changes nothing
(never empty geometry). `VICTORY_HW_RT_REHYD_TITLE=1` (off by default, host-only: no new translations): a parsed
structure is built again from the title's own triangles (one non-indexed opaque geometry, cached by address and
content); `VICTORY_HW_RT_REHYD_READ=0` turns the read-backs off. (3) "refits rebuilt" split by the first reason that
holds as if updates were on: no structure before, a top level or one built without ALLOW_UPDATE, another shape, not
READY frames old, region shared with a copy, updates off; in-place updates stay off. Unit test added (a leaf blob
parsed, packed/short refused, windings told apart). Plan when the machine is free: build rays-20 (translations as
rays-19: rt-13 stays warm), run X compare `rt-hwxv3-prison` with REHYD_TITLE off = the proof on the known meshes
(the 8-geometry mesh whose geometries 1 and 6 were extra; the 9,990-vertex mesh whose triangles faced the other way),
then X compare with REHYD_TITLE=1 for agreement, then warm rt-11 and the hardware-only X run to the canteen.

**H8.13 `rt-hwxv3-prison` (rays-20 = b9362d2, rt-13, Series X, compare mode, 19:25-19:37 local)** [M]: complete,
exit 0, no device removed, 0 ERROR, 4.35 fps. **The proof did not happen: 0 read-backs**: every rehydrated structure
counted "no size or too big" (15-21 a frame while loading): the call's `sizes` array does not hold the structures'
extents (or not as read). Refits the title asked, built whole, by reason (as if updates were on): **updates off
62-89 a frame, not ready 0.05-0.30, region shared 0.00-0.13, no structure before / kind / shape 0.00**: nearly every
refit would qualify for an in-place update (they stay off). Compare: 56 of 61 lines with rays within the target;
the opening extra blockers as before (00:26:33 6,628 extra = 34.8 %), small missed lines (0.13 %, 2.9 % of 2 rays);
the window-scene stretch with ~300 rays a frame had 0 missed this time (38-44 a frame in hwxv1/hwxv2): the
remaining disagreement differs run to run, not explained yet. Host work 13.2 ms a frame; held 1,076 MB; pooled 970 MB.
Fix **5c91a4e** (round 2g, rays-21): the first read takes 64 KiB (or the card copy's rest), the header names the
extent, a second read takes exactly it (32 MB at most); the first six rehydrations log their `sizes` values.

**H8.14 `rt-hwxv5-prison` (rays-21 = 5c91a4e, Series X, compare mode, 20:20-~20:32 local)** [M]: the read-backs
again did not happen, for two reasons found in the log and the code: (1) the rehydration's fourth argument is NOT a
size array: it holds addresses (first values 0x69b600100, 0x65bd00100, ...: title addresses like the structures'
own); (2) the read looked for a title-buffer copy (`shadow::peek`), but a structure lies in title memory outside
buffer objects (`memory.rs` header: "the structures themselves lie in plain title memory, in no buffer object"); its
64 KiB pages are the memory module's arena pages, each anywhere on the card: no copy found, 2,554 waiting. Fix
**d7f25bf** (round 2h, rays-22): `memory::card_pages(at, len)` gives each page's card address (arena page:
copy buffer + `Shadow::offset(held.at)`); the copy pass runs once a page into our buffer at the right offset; the
unpacked size comes from the packed header in title memory at our build (version 6, marks 0x8100, dword 1 = nodes of
64 bytes but the last; memory.rs `packed_len`'s reading); 4 MB at most for now (64 page passes). Run `rt-hwxv6-prison`
(rays-22, `run-hwxv6.set`, compare mode, REHYD_TITLE off) queued after the build.

**H8.15 `rt-hwxv6-prison` (rays-22 = d7f25bf, rt-13, Series X, compare mode, 20:47:56-21:00 local)** [M]: complete,
exit 0, 3.95 fps, no device removed, 0 ERROR; host work 12.2 ms a frame. **Read-backs now happen**: 2,451 parsed by the
end (exact count), 0.12 a frame at the end (2.8 while loading), 3 waiting, 2 in flight. **The proof failed**: with
the reading in a row (header dword 3 leaves at dword 13, four vertices a leaf, dword 12 bit 7 a second triangle) the
title's triangles matched none of ours (same 0, reversed 0 in all logged structures); most structures gave no finite
triangle with an area at all (e.g. 0x70b260100: 82 leaves, 0 title triangles, ours 164); a few gave a count equal to
one of our geometries' (0xb94c9e100: 108 = geometry 0's 108) but no corner in common. 24 read-backs did not parse:
random dword 0 (0x1c, 0x80000000, 0x45454545, ...: the page held other data by then) or still packed (0x81020006).
Agreement: **32 of 62 lines with rays within the target** (hwxv5: 61 of 63): the opening lines had 437-1,283 extra a
frame (7-18 %), and the ~300-rays-a-frame stretch (01:53:52-01:57:24 UTC) had a steady 0.54-0.67 % extra, nearly all
counted "near tmin" (0 in hwxv5's same stretch); the samples put them on rehydrated statics again (0x71a800100 geometry
0 of 6, quantised, meshlet, mask 0x60: 1.1 a frame). The two runs' settings are the same apart from the build; the
read-back passes only read title pages and write our own pooled buffer (kind 0, used by nothing else), so they should
not change a structure: run-to-run difference, not explained [I].
**Why the reading found nothing** [D+I]: it is Prometheus 0.6's decode pass and RT1's census (both read the leaves in a
row from dword 13); in our S dump `rays-dumps\s2a` (looked at again with `rt4walk.py` / `rt4raw.py` in the RT4
scratchpad) the unpacked structures' "leaves" are zeros with a NaN fourth vertex and packed-looking dwords 12-15,
the box nodes near the end have no children and inverted infinite boxes, and the root named by header dword 12 is
such an empty box in all 400 structures looked at (dword 10 = the leaves' end, dword 12 = a box pointer to node
dword 1 - 1). Two readings remain [I]: the unpacked structures on our card are not whole (then the title's own walk
misses those statics and the "extra" blockers are the title's loss, not ours), or the root/leaf layout is not the
one read. **Round 2j** (commit **ca232c1**, rays-23): each read-back with a sound header is also walked as the
title's walk does (root = header dword 12, box kinds 4/5, triangle kinds 0-3 by `bvh::triangle_vertices`), counted
(nodes reached, empty boxes, triangles, sound ones; and soundness of the row reading) and compared with ours under its
own counters; the first 24 walks logged; the dump also writes title memory at the address (`<dest>-cpu.bin`).
Runs queued after the build: `rt-hwxv7-prison` (compare, read-backs and dump into `rays-caches\rt4-rehyd-dump`), then
`rt-hwx1-prison` (hardware only, `VICTORY_HW_RT_REHYD_READ=0` so the cost is clean, captures to frame 16384).

**H8.16 `rt-hwxv7-prison` (rays-23 = ca232c1, rt-13, Series X, compare mode, 21:29-21:41 local) and the dump: THE
PROOF, and what it shows about the title's own statics** [M+D]. Run: complete, exit 0, 2.7 fps (the CPU walk of each
read-back costs time), no device removed, 0 ERROR; captures only to frame 2048; agreement 23 of 64 lines with rays
within the target: the opening (26.5 % extra, near tmin) and a steady ~65-rays-a-frame stretch (02:35-02:41 UTC) with
1.3-1.6 extra a frame (2 %), sampled on a rehydrated static again (0xcea800100 geometry 2 of 20, 12,689 vertices,
quantised, meshlet, mask 0x60, built 1,146-1,174 frames ago: the title misses it for good).
**The walk** (in game, first 24 logged): every read-back's tree is whole: from the root in header dword 12 the walk
reaches exactly header dword 3 leaves (e.g. 861 of 861, 4,337 of 4,337), box nodes of kinds 4 and 5, no empty box,
no pointer past the bytes. **Offline on the dump** (`rays-caches\rt4-rehyd-dump`, 24 structures with their bytes, our
triangles and descs; `rt4dump.py`, `rt4frame.py`, `rt4raw2.py`, `rt4proof.py` in the RT4 scratchpad, read only):
(1) the walk's pair (its code after the node test: a node reached as triangle 0 whose dword 12 has bit 7 also tests
triangle 1) makes the title's triangle count equal ours in all 24 (23,810 each); (2) the leaves hold vertices in a
frame of the structure's own: per axis (position - offset) * 2^(e - 127), e = header dword 15 byte a, offset = the
bounds' centre on an axis whose bounds do not span 0 when byte 3 has bit 0x40 (0xc0 structures), else 0 (0x80);
(3) **taken back so, the title's filled triangles match ours on a 1 cm grid with the SAME winding: 1,107 same, 4 the
other** (known meshes: **c2d458900 28/28, cd4607100 108/108, ce90d2100 222/224, b13fbb400 7/7**, cf4800100 588 of
769 filled); our bounds equal the title's header bounds in every structure whose transform still read; (4) **but
17,242 of the 23,810 title triangles (72 %) lie in leaves whose twelve vertex dwords are all zero** (705380100: 272 of
360; c73620100 1,482 of 1,602; cf4800100 7,700 of 8,469), and some filled ones are not the mesh (c47f26100: one point
repeated 108 times; c55380100: z cut at 4.26 of 10.35; ce6fe0100: z all 222,801). The box nodes are whole, so the
title's rehydration in our layer writes the tree but loses most leaf vertices [I: most likely the builder stage that
fetches positions from the geometries' vertex buffers through the memory module's directory reads pages not there
yet, which read as 0 (memory.rs: "a page that is not there when a shader touches it is a lost access: the read
gives 0")]. A leaf of zeros is a degenerate triangle no ray hits: **the title's own walk misses those statics, and
the "extra blockers on rehydrated statics" of every compare run are the title's loss, not a fault of ours** [I, to be
confirmed by the late reads below]. (The dump's "ours" was zero in 3 structures only because their transform read as
zeros by read time; the positions decode.) The S dump `rays-dumps\s2a` (rays-5 era) is another state: no tree reaches
its leaves there.
**Consequence for round 2f**: building our statics from the title's card copy would copy the zero leaves (72 % of the
triangles gone): against "never turn a failed read into valid empty geometry" — NOT wired. Agreement >= 99.9 % with
the title's walk on rehydrated statics needs the title's rehydration fixed in the memory module / builder path, not a
change of ours. **Round 2k** (commit **579880b**, rays-24): the walk applies the pair and the frame, counts all-zero
leaves apart, and the first 512 structures are read again 300 frames after our build (counted and the first 24
logged against their first read): whether the zeros stay. Run `rt-hwxv8-prison` (compare) queued after `rt-hwx1-prison`.

**H8.17 `rt-hwx1-prison` (rays-23, Series X, hardware shadows only, 21:47-22:00 local) and the memory round** [M+D].
Run: complete, exit 0, 3.6 fps scored (min 1.5, max 6), 277 ms a frame, no device removed, 0 ERROR; warm (5
pipelines made, 1,724 loaded); captures only to frame 4450 (the canteen NOT reached). Per frame: 58-67 bottom-level
builds (57-63 of them title refits rebuilt whole, all "updates off"), 300-640 K triangles, 330-420 geometries each
with a skinned-vertex pass, 5 top levels of 4,700-6,000 instances, our CPU 9-11 ms; 0 evictions (918-935 of 1,280 MB
held); no read-back, no compare code. Frame line: 57-77 ms a frame (21-26 preparing, 1-6 waiting for the card) until
02:49:57 UTC, then 250-400 ms (25 preparing, 41-123 waiting, the rest not split by any meter) for the rest of the run.
**Card memory against the system's budget**: 14,671 of 14,736 MB at 02:49:54, 14,888 of 14,536 (+352) at 02:49:59,
then +250..+450 MB over until the end; every slow line is over, every fast one under. Series S hardware (rays-14,
29.5 fps): 12.0-12.7 GB under 14.86 GB; X rays-off bench 13.6 GB (30 fps); X software rays (rays-6) 13.8 GB (22 fps).
Ours on X: arenas 1,024 MB (935 held), pooled op buffers 1,004 MB (S 704 / 617). **Inference, ~75 % sure, not yet
A/B-tested: the card pages once over budget.**
**Round 2l/2m (commit ad868ce, rays-25)** (the lead's order; RD1's route study `rt-route-decision.md` stage 0):
pool bounded (idle buffers go after 300 frames, card part capped at `VICTORY_HW_RT_POOL_MB` = 256, reuse after 4
frames, no power-of-two sizes), scratch in runs of at most 32 MB with a barrier between runs, compaction of rehydrated
statics (`VICTORY_HW_RT_COMPACT`), the structures budget from the system's figure (`VICTORY_HW_RT_OS_BUDGET`: budget
less what is not ours, the pool's cap and 384 MB; statics let go are built again from their kept descs when named),
a memory line by kind every report ("hardware ray tracing memory (round 2l)"), and card times of our work under
`VICTORY_PASS_TIMES` (`hwrt:HW_RT_Sanitise / BottomBuilds / TopBuilds / Compact`). Gate run `rt-hwx2-prison`
(`tools\rt\run-hwx2.set`: run-hwx1.set + sampled pass times 2000..16000/64, captures `captures-rt-hwx2-prison`).
**RD1's open questions (section 6), what I can answer**: (2) the pool's split: all three kinds were summed in rays-23;
kinds 0 (scratch) and 1 (sanitised vertices) are default-heap card buffers, kind 2 upload memory (the PC's); the
decoded cache is upload memory too; arenas are card memory. The new line splits them. (6) the zero leaves: inference
only (a builder stage reading vertex pages the memory module has not got yet reads 0); not looked at further (the
lead: later). (9) which shadow programs run: not known from rays-23's lines (no per-pass names); the gate run's pass
times list every program by name and settle it. (3) compaction ratio and our ops' card time: the gate run.

**H8.18 The memory gate runs `rt-hwx2-prison` and `rt-hwx3-prison` (rays-25 = fea76f4, Series X, hardware shadows
only)** [M].
- `rt-hwx2-prison` (22:37-22:49 local): complete, 3.9 fps, no device removed, 0 ERROR. **Not valid for the gate**:
  my sampled pass times (`VICTORY_PASS_TIMES`) gave each sampled host list a 65,543-stamp query heap; the card's use
  grew 14.2 -> 18.0 GB from the first sampled batch (03:38:50 UTC) while every logged part stayed flat (ours 1.1-1.2
  GB, texture heaps 2,496 MB, host copies 2,889 MB, title-memory arenas ~1,070 MB). Never use pass times on Series X.
- `rt-hwx3-prison` (game 23:25:48 local): complete, exit 0, 3.9 fps scored (min 1.6, max 18.3), no device removed,
  0 ERROR, captures to frame 5700 (no canteen). **Its speed figures are disturbed** (eight builds/analyses were let
  start beside it at 23:25:54; `rt-hwx` is on the quiet list since); its memory figures stand. Over the budget in 50
  of 66 memory lines. **The cliff, seen twice in one run**: 04:28:19-04:30:38 UTC, card within -170..+90 MB of the
  budget, the heavy cell scene (5,000-7,900 draws) at **55-80 ms a frame, card wait ~0** (builds running beside);
  at 04:30:43 the system lowered our budget (14,730 -> 14,426 MB), the card went 318-534 MB over, and frames went
  to 283-544 ms with 87-216 ms of card wait, to the end. Ours then: arenas 960 MB, held 240-280 MB (structures budget
  at its 256 MB floor), pool 256 MB, compaction saved 323 MB: **the arenas never shrink**, so lowering the budget
  freed nothing on the card. Paging past ~+300 MB is now the measured cause of the 3 fps [M: the same scene at the
  same memory gives 55-80 ms under and 280-540 ms over]; the remaining gap to 22 fps under budget is open.
- Fix **49e9ac8** (round 2p, rays-26, with 2n stamps and 2o switches): 16 MB arenas, empty arenas given back, the
  sparsest arena emptied by cloning its structures out (moves) while arenas exceed held + 64 MB. Speed rerun
  `rt-hwx4-prison` (`run-hwx4.set` = run-hwx3.set + `VICTORY_HW_RT_STAMPS=1`, captures `captures-rt-hwx4-prison`).

**H8.19 `rt-hwx4-prison` (rays-26 = 49e9ac8, Series X, hardware shadows only, `VICTORY_HW_RT_STAMPS=1`, game
~01:23-01:35 local 2026-12-04, quiet: `rt-hwx` on the quiet list)** [M]: complete, exit 0, **4.3 fps** (min 1.8,
max 20.9), median frame line 229 ms (p90 313), no device removed, 0 ERROR; captures to frame 5400 (no canteen). The
first ~104 s loaded pipelines from the library in play (`pipelines-at-play.txt`: "COLD START", made 0, loaded
1,727): the opening is not comparable, the cell scene after it is.
- **Memory: under the budget in 62 of 65 lines** (worst +8 MB, three lines; usually 50-300 MB under). Ours: arenas
  944-1,040 MB on the card (60-65 arenas of 16 MB; 192 MB given back; 13 arenas emptied in turn), held 585-639 MB,
  pool 93-256 MB. The memory part of the gate holds.
- **Card time of our work a frame** (own stamps): bottom-level builds 2.4-2.6 ms (~6.5 timed sections), sanitise
  passes 0.2 ms, top-level builds 0.2 ms, compaction copies ~0, **the lifted shadow program 0.02 ms** (2 dispatches).
  Our ~3 ms cannot be the 200 ms.
- **Speed**: the cell scene ran **48-52 ms (19-21 fps)** from 06:25:29 to 06:26:15 UTC (draws ~5,000, card wait ~0),
  then from 06:26:20 to the end 180-440 ms a frame (card wait 0-180 ms, preparing 20-30 ms) **with the card under
  budget**. So in this run paging is not the cause of the 3-4 fps; something the title does from that moment on is,
  and it is not our structures or traversal. Not known: what starts at 06:26:20 (another of the title's ray
  programs on its software walk, a CPU wait of the title's on the card, or a regression of the rays branch since
  rays-6, whose software-rays X run held 20-23 fps in this scene).
- **Gate: memory passed, speed NOT passed.** Next steps (in order, each one run): (1) the same rays-26 with
  `VICTORY_HW_RT` unset (the title's software rays only) on Series X: if it is also ~4 fps from that moment, the
  cause is not hardware ray tracing (bisect the rays branch against rays-6 = e254fa1, 22.1 fps); if it holds ~20 fps,
  something our hardware path does to the title costs it (look at waits: the title's fences, `memory::sizes_wait`).
  (2) Per-pass card times of the title's programs for a few frames only (the pass-times facility with its per-list
  heap cut to a few hundred stamps, or our ring extended to the title's dispatches by name).

**H8.20 Control `rt-hwx5-prison` (rays-26, `VICTORY_HW_RT` unset: the title's software rays only, Series X, cache
rt-14 warmed for it, `VICTORY_CRIT_METER=1`, ops captures every 100 frames from 2600; game ~04:17-04:28 local)** [M]:
complete, exit 0, **20.9 fps** (min 6.2, max 30.9), 47.8 ms a frame, card wait 0.6 ms, no device removed, 0 ERROR;
warm (pipelines pending 0); captures to frame 13000 (past the canteen). The whole cell scene holds 19-24 fps (draws
5,000-7,600), card 800-1,100 MB under budget (14.0 GB). Crit meter there: submitting thread 24-27 ms a frame (CPU
21-23), its loop 42-52 ms with 15-27 ms idle; translating threads ~180-225 thread-ms.
- **Decision (the lead's rule): not a rays-branch regression; the hardware path costs the title something.**
- What the title starts at that point: in the control's captures its software-walk suite first runs whole at frame
  3500 (CS_IrradianceCache_ShadowTrace_WithFar x2, CS_RTDistantShadowTrace32_Tiled and its three variants,
  CS_LaserLightShadowRaytracing, CS_RaytraceVBuffer..., CS_ScreenProbes_TraceRays..., CS_Primary_GatherVBuffer...,
  CS_TraceShadowRays_Checkerboard), then on every few frames (3800, 4200, 4500, ...); before 3500 only single
  programs now and then. hwx4 slowed at 06:26:20 UTC, ~frame 3,400 by its pace. In hwx4's own captures the same suite
  runs on frames 4500, 5000, 5300 (5000: 17,366 ops).
- In hwx4 the submitting thread (it waits for each submission on the card) worked ~25 ms a frame until 06:26:15 and
  75-135 ms from 06:26:22: **the card time of the title's lists grew about 4x**, while our own sections were ~3 ms
  (stamps). No budget change, no device event at that moment (one budget change at the start only).
- **Hypothesis (not tested)**: residency. With ours (~1.2 GB) the card sits 50-300 MB under the system's budget
  (control: 800-1,100 MB under); near the budget the system demotes some of the process's allocations to the PC's
  memory, and demoted ones do not count as card use, so the line still reads "under". The title's software-walk suite
  reads its structures through the memory module's by-address arenas (~1 GB) every few frames from frame 3500: if
  those pages (or the title's other big buffers) sit in the PC's memory, every walk step crosses the bus. Fits: the
  onset with the suite, the 4x card time, hwx3's same cliff; does not explain why hwx3 stayed fast at -27..+90 MB
  for 2 minutes (demotion is history-dependent). **Test (one run)**: rays-26, hardware on, our footprint halved
  (`VICTORY_HW_RT_MB=512`, `VICTORY_HW_RT_POOL_MB=64`; statics let go are built again when named), same set
  otherwise: if the cell scene holds ~20 fps, residency is the cause and the fix is a smaller footprint (compaction
  of everything, fewer, smaller arenas) or a residency priority for the title's walk memory
  (`ID3D12Device1::SetResidencyPriority`); if it stays at ~4 fps, card timestamps around the title's walk programs
  (our ring, by program name) are next.

**H8.21 What was released at hwx4's onset, from the lines we already had** [M]: at 06:26:20 UTC (copystat: card
14,898 of 14,905 MB) the layer's own **room rule** (`resource`'s housekeeping, high 13,098 / low 12,652 MB of its own
count) let go in one pass **618 MB of texture copies** (9,231 copies; alive 2,663 -> 2,138 MB) and **1,284 MB of
buffer windows** (alive 5,588 -> 4,304 MB): the windows are the 1,345 MB the PC's shared memory dropped by. Nothing
of it was made again in quantity (+32 MB once, then ~0 a 5 s); uploads a frame went from 12-15 + 15-21 MB (copies +
textures) to 15-26 + 16-41 MB. In hwx3 the onset was the system's budget cut (card 318-534 MB over, the PC's shared
memory +380 MB: demotion seen directly); in hwx4 no demotion is visible. **The control had the same kind of pass**
(09:27:19 UTC: windows -1,356 MB, textures -517 MB): 33 -> 162 ms for ~10 s, back to ~50 ms within 30 s. So the
release is ours (the room rule) and not by itself the cause: with the hardware path on, the title's card time stays
~4x after it. Round 2q (**3bb06f8**, rays-27): the title's walk programs stamped by family, and memory steps of
256 MB / budget changes of 64 MB said with the frame; run `rt-hwx7-prison` at hwx4's settings (`run-hwx7.set`).

**H8.22 `rt-hwx7-prison` (rays-27 = 3bb06f8, hwx4's settings, stamps by name) and `rt-hwx6-prison` (rays-27,
`VICTORY_HW_RT_MB=512`, `VICTORY_HW_RT_POOL_MB=64`)** [M], both Series X, hardware shadows only, quiet, complete,
exit 0, no device removed.
- **hwx7** 3.3 fps: onset at frame 3322 (10:49:36 UTC: budget lowered 14,680 -> 14,537 MB with the card at
  14,724-14,732, then ~190 MB over). Card ms a frame by name (every frame 3300-3352 logged): the title's walk suite
  19-25 ms before and at the onset (ScreenProbes_TraceRays 12-17, RaytraceVBuffer 2-3, GatherVBuffer 1.7-2.4,
  IrradianceCache_ShadowTrace 0.5, RTDistantShadowTrace 0.2-0.4), ~21 ms in the 10-s lines after; ours 2.3 ms;
  lifted program 0.02 ms. **The walks are not what grows**: the extra ~70-100 ms of card time a frame is in the rest
  of the title's work. The room rule let go 316 MB of textures and 1,328 MB of windows at the onset (the PC's shared
  memory -1,099 MB); uploads a frame unchanged; nothing re-made in quantity; windows never grew back (the control's
  did, +1.1 GB in 30 s, and it recovered).
- **hwx6** 3.75 fps: the cell scene held **16-20 fps for 2.5 minutes** (11:49:32-11:52:01) with the card 200-460 MB
  under budget, then collapsed at 11:52:07 when the title's own textures/windows grew ~200 MB and the card reached
  14,758 of 14,848 MB (-90; the PC's shared memory +140..+230 MB), with no room-rule release first. Ours ~0.95 GB:
  held 450-500 MB (the 512 MB budget kept), pool ~60 MB, but **arenas stayed 816-928 MB: the draining of round 2p
  stuck on arena 22 for 59 of 65 lines** (a region in it can never move: shared by a copy, or the like) - a defect of
  mine; arenas never came down to what is held.
- **Reading** [I, strongly supported]: Series X has a cliff when the card's use comes within ~100 MB of the system's
  budget or over it (hwx4 -96, hwx6 -90, hwx3/hwx7 over after budget cuts): the title's card time goes ~4x; the
  control sits ~800 MB under and never meets it. Not the walks, not our work. Most likely the system's residency
  management near the budget (shared-memory steps up at the onset in hwx3, hwx6, partly hwx7; none in hwx4).
- **Fix proposal** (to the lead): (1) ours at or under ~500 MB so the card stays >= ~300 MB under budget: fix the stuck
  drain (skip an arena that cannot empty and pick the next), held cap ~350-400 MB, pool 64 MB, compaction kept;
  (2) `SetResidencyPriority(LOW)` on our arenas and pool behind a switch, so the system demotes ours first.

**H8.23 `rt-hwx8-prison` (rays-28 = 3fef174: drain fixed, held cap 384 MB, pool 64 MB, `LOW_RESIDENCY` off) and the
DLSS build** [M].
- hwx8: complete, 3.4 fps, exit 0, no device removed; captures to 4500. **Under the budget in all 66 lines** (worst
  -17 MB). Ours ~0.8 GB: arenas 720-768 MB (held 369-376 MB; the drain no longer sticks, 2.7 GB given back over the
  run, but the dynamics' rebuilds keep spreading over the arenas), pool 51-58 MB. The cell scene ran 46-48 ms (~21 fps)
  at a 380-480 MB margin; at 12:52:21 UTC (game frame ~3,450: captures 3400 at 12:52:14, 3500 at 12:52:25) the card
  rose +140 MB (margin 485 -> 221) and frames went 180-520 ms to the end at margins of 150-230 MB.
- **Correction of H8.22's rule**: not "within ~100 MB". The onset is a game moment near frame 3,300-3,450 (hwx7 3322,
  hwx4 ~3,400, hwx8 ~3,450) where the title's card memory grows; hwx6 passed that frame at a 450-620 MB margin and
  collapsed later at -90; the control passes it at ~800 MB. Reading [I]: with hardware RT on and the margin under
  ~250-300 MB after that event, the title's card time goes ~4x and stays (history-dependent).
- **rays-29 = rays + DLSS** (branch `rays-dlss`: the two DLSS commits 22497d9 and f964f55 cherry-picked onto rays as
  2276ab8 and ebc6662; a full merge of `dlss` would bring 79 chainscan commits with conflicts in thin.rs, wcinplace.rs,
  emit/lower.rs, emit/mod.rs). One conflict resolved by hand: list/thin.rs, rays' `HOST_OP` and DLSS's `EXTERNAL` both
  claimed stream op `after(17)`; `EXTERNAL` is `after(18)`, both handled in `translate`; DLSS's test check of
  `never_split` dropped (rays has no `never_split`). `VICTORY_CHAIN_PRIORITY_SCAN` is a chainscan switch: inert on
  rays. `nvngx_dlss.dll` copied from `nvidia-dlss-sdk\` into `rays-29\` only (never committed). Built 07:24:58-07:29:08
  through safe-build with nothing in the game; tests ok. Run `rt-hwx9-prison` (`run-hwx9.set` = run-hwx8.set +
  `VICTORY_DLSS=quality;VICTORY_DLSS_OUTPUT=2560x1440;VICTORY_CHAIN_PRIORITY_SCAN=aside`).

**H8.24 `rt-hwx9-prison` (rays-29 = rays-dlss ebc6662: rays + DLSS Quality 2560x1440, hardware shadows only, held cap
384 MB, pool 64 MB, quiet, ~13:29-13:42 UTC 2026-12-04): GATE PASSED** [M]. Complete, exit 0, **20.8 fps** scored, no
device removed; played to frame 14,343 (past the canteen), captures to 13000 (canteen frames 9250-13000). Per frame
(native present trace, `rt4frames.py` in the RT4 scratchpad; only 2 stalls > 300 ms on DLSS's frame % 64 == 2 beat,
left out): cell scene frames 3000-6999 18-21 fps (median 46-54 ms, p99 74-114), 7000-9499 20.5-21, 9500-11499
24.6-25.7, one dip 11500-12499 14-15.7 fps (p99 227-362 ms, a scene change, not read), 12500-14343 20-21. The card at
least 343 MB under the system's budget in every line (343-2,785 MB). Ours: held 333 of 384 MB, pool 58 MB, **arenas
1,168 MB** (the drain does not keep up with the dynamics' rebuilds: to fix before DLSS's room is spent); card time of
ours ~1.8 ms a frame, lifted program 0.02 ms. The first ~99 s loaded pipelines in play (new exe). Same footprint
without DLSS (hwx8): collapse at frame ~3,450 to 3.4 fps. **DLSS's ~1 GB is the room the hardware path lacked.**
Pictures for the lead (vs `prison-reference`): `captures-rt-hwx9-prison` (hardware + DLSS), `captures-rt-hwx5-prison`
(software rays, no DLSS, same frame list), `captures-lead-bench-x-prison` (rays off). Chain priority: rays has no
aside scan (3c0f021 depends on earlier chainscan commits); proposed: `VICTORY_CHAIN_PRIORITY` off for DLSS runs on rays.

**H8.25 Pictures by game moment, the ATM scene, the dip at 11500-12499 (hwx9), round 2s** [M] (2026-12-04, no runs).
- Matching: by spoken line / prompt / view, and seconds since the first present (native present trace,
  `rt4time.py` in the RT4 scratchpad). hwx9 and hwx5 meet six shared lines within 2 s ("Gates" 297.3/298.1, "By the
  door" 371.9/371.1, "Ey! Caminos" 393.4/392.2, "Let's move" 402.9/403.8, "Ass over here" 412.7/413.3, "I had a shitty
  day" 566.5/564.7), so the game runs on wall time and seconds line runs up; frame numbers do not (hw is slower).
  Ambient dialogue differs between runs (card game lines in one, dice in the other); the scripted lines do not.
- Sheets (outside the repo): `E:\crash\victory-scarlett-5080-runs\show-rt-hwx9\00-overview.png`, `01-window` ..
  `06-atm.png`: HW+DLSS (hwx9) | software (hwx5) | rays off | console still. Rays off on Series X exists only at
  window/dorm/gate (lead-bench-x 3450, 4950, 8192); corridor and canteen use the S history run rt-show-off (rays-6),
  labelled.
- Window, dorm, corridor, gate: HW+DLSS matches software (whole-frame mean brightness within 10 %).
- **Canteen from the "102" pillar ("Hey, Wilson!", hw 6200 at 313.6 s, soft 6600 at 312.0 s, same view): HW+DLSS
  darker; the room beyond the pillar at 0.55x software's brightness** (back wall, lamp-lit area in shadow). hwx6
  (hardware, no DLSS) canteen frames are as dark: hardware shadows, not DLSS. The console at the same line and view
  (video 146.3 s, now panel 4 of `05-canteen.png`) has the back wall under the TV lit, as software has it: **hardware
  over-darkens there; a picture fault of ours** (the title's walk is opaque-only like ours, so not alpha; suspects:
  instances in our top level that the title's walk never meets: masks, missing/extra instances, statics placed
  wrong). Open.
- **ATM ("Cajero") scene**: the console (video 346-353 s, extracted by cv2 into the scratchpad only) shows the same
  white-glowing hood and light streaks: the game's own effect. Ours are grey/desaturated where the console is warm
  orange, in every mode we have: HW+DLSS X (hwx9 12500/12750), software S (rt-s2a 16384), rays off S (tx-audit-ctl-s,
  tx-unmap-s, up-cbon1-s 16384, all `VICTORY_PROBE_RAYS=1`). A layer-wide colour/exposure difference, not hardware
  rays or DLSS. hwx5 and the X rays-off runs never reach the scene.
- **The dip** = the cut from the counsellor's office out of the prison into the city (console 297-320 s). hwx9 frames
  11796-11851 (568.6-578.0 s): 14 stalls of 250-1077 ms, 7.5 s in all (a load); then 11850-12499 at 13-15 fps
  (median 54-63 ms) in the first city scenes; 11500-11749 is still 25 fps. The card is less busy (80 % -> 48-69 %): the
  cost is host side. 10-s buckets (`rt4dip.py`): texture refreshes 7 -> 24 ms a frame (all threads), the submitting
  thread's list steps 13 -> 28 ms, waiting for the card up to 14.6 ms, our bottom levels built 40 -> 86 a frame, our
  host work 22 -> 43 ms, arenas 832 -> 1,248 MB, 10 small title buffer copies refused (margin ~370 MB), 3 pipelines
  made (not translation). One report has "CPU positions made NaN 53.8" a frame (new statics). No control run reached the
  cut: the title's share against ours is not split.
- Pool churn seen in hwx9's last lines: 6.4 card buffers made and 6.4 let go past the 64 MB cap a frame (17 MB a
  frame); in flight ~4.5 frames x ~17 MB > 64 MB. Round 2s times the making (`making card buffers of ours`).
- **Round 2s (f18f6ae, rays-dlss)**: arena holes were never joined and the first that fitted was cut (73 arenas of
  16 MB for 333 MB held). Now holes AGAIN frames old join the old holes they touch, an old hole at an arena's used end
  lowers it (an arena whose structures all went is untouched again or goes back), regions take the smallest hole and
  then the tightest arena end, and the arena being emptied is scanned every 4 frames (was 16). Memory line: holes,
  untouched ends, holes joined, bytes given back to ends, ms making card buffers. Unit test
  `holes_join_and_give_back_the_end`. Next run `rt-hwx10-prison` = hwx9 + rays-30 + `VICTORY_CHAIN_PRIORITY=0`
  (no `_SCAN`), canteen captures 6700-7100 added.

**H8.26 The outside reviewer's four leads (`E:\crash\gptlong.md`, hardware RT section; lead's order of 2026-12-04)**
[M/D]. hwx10 and hwx11 were still waiting in the queue: withdrawn (no game started), rays-31 built with (1), both
requeued after it.
- (1) Alias copies (`texture::alias`: R32_UINT written, R9G9B9E5 read, texture -> buffer -> texture; the buffer is
  made once per view and kept, so no allocation per copy). Markers in the ops listings joined to the 59 views' sizes
  in the log (`rt4alias.py`, scratchpad): the reviewer's counts hold (hwx8 3400: 3, 3500: 44, 3600: 53; ~11 / 200 /
  166 MB one leg by my join) and stay high through hwx8's slow stretch (43-83 copies, 56-301 MB, with dips to 9-18)
  and hwx4's (15-76, 85-269 MB). **But the healthy control hwx5 has the same bursts** (3400: 20 / 174 MB, 3800: 24 /
  174, 5700: 18 / 170, 6300: 32 / 185, 9500: 40 / 210) at 22 fps, and hwx9 (DLSS: the views are 1706x960 and smaller)
  stays at 0-42 / 0-83 MB. So the copies come with the slow state but do not make it; their card cost is not
  measured: **round 2t (rays-31)** stamps each alias copy on the card (`VICTORY_HW_RT_STAMPS=1`, one kind, both legs
  and barriers) and counts copies and bytes a frame in the memory line. The direct bit-preserving copy (Darner PR
  282's idea) only if the stamps show a cost worth it.
- (2) The two resolves (`CS_RaytracingResolve_b1139868` 5ddd2ca380fd74d8, `_ae7b7f3c` 43c72d85c4d86ffe): hwx9 bound
  them first at frame 11841, translated them at 13:40:02 (cache misses), dropped their dispatches until ~13:40:09-11.
  rt-11 now holds two translations stored at 08:40 local (13:40 UTC) and its early-pipelines list was rewritten then:
  hwx10 on rt-11 has them before the cut. hwx10 captures 11750-12100 every 50 and its log says whether they are
  translated again or dropped.
- (3) The 64 MB pool churns [M]: buffers made and let go past the cap a frame, median: hwx6 13.5 (29.5 MB; 35.5 MB late),
  hwx8 9.0 (22.0 MB), hwx9 8.9 (21.4 MB); hwx4 with the 256 MB cap: 0 (the pool then holds 97-256 MB). Round 2s times
  the making (`making card buffers of ours`); 128 MB is the obvious test once hwx10 says what the making costs.
- (4a) Real: the structures budget (`budget_now`, room from the system's figure, which counts our arenas' physical
  bytes) is compared with held (live) bytes; arenas past held are invisible to it (hwx9: held 333 under 384, arenas
  1,168). Round 2s attacks the cause (holes joined, smallest fit); a guard on arena bytes comes if hwx10 still shows
  arenas far above held. (4b) Not seen: regions given back (title rebuild elsewhere, eviction, compaction or drain
  move) are reused only AGAIN = 8 frames later; top levels hold our structures by address only and are rebuilt every
  frame (compare mode: top level age 1 frame at every dispatch, 2+ never). The guarantee is a frame count, not a
  fence: a top level the title kept for 8+ frames, or a card 8 frames behind, would break it. Noted, not changed.
- Owner's hints (lead, same day) [D]: (a) matrix opcodes: our lift emits DXIL 178/179/180/182/184 (+200 in tests)
  only, no RayQuery matrix op (186/187 candidate object-to-world / world-to-object, 188/189 committed): nothing to
  swap now; any added under Route C gets a card test on a rotated instance. (b) settles: rays-31 (f0624de) meters
  every host settle by caller thread and reason, with the submission lock's wait before it; one of 20 ms or more is
  logged whole (flights in the air, last number, fence signalled / completed at start and end): line "settles by
  caller (RT4 round 2t ...)" and "settle wait (RT4 round 2t)".

**H8.11 Darner PR 23 / PR 76 leads checked in our code** [D] (the lead's note in `darner-study\darner-findings.md`).
PR 23: our BLAS inputs are read by `bvhcalls::title(at, len)`: a `K32QueryWorkingSetEx` check of the pages
(256 pages a query) then a plain copy from the title's own address (no host view or mapping is made; a page outside
the working set is read through the soft-view books, `host::read_into`). Geometry and instance descs are copied on the
title's thread at the builder call (`capture_batched`); vertices, indices, transforms are read when the op runs (the
list's replay / translating thread), one `title()` per geometry transform. Structures are sub-allocated from 64 MB
arenas (not committed one by one); scratch, sanitised vertices and op upload memory come from pooled buffers (round
3); decoded indices / quantised positions are cached in 16 MB upload chunks (768 MB at most; since 0ef4a05 each hit
reads and hashes the title bytes again: an added CPU cost not yet measured). We have one total ("host work ms a
frame": S 5-10 ms, X ~10 ms), **no split line yet**, and no Series X open-world run with it: not measured. PR 76: we
have an optional hoist pass (`VICTORY_HOIST_LOADS=1`, opt bit 128, only in modules that write no memory, off by
default: not the cbuffer-row hoist they describe); only a global loop limit (`VICTORY_SHADER_LOOP_LIMIT`, diagnostics)
and the trace-program cap behind `VICTORY_TRACE_LOOP_LIMIT`, no per-program limit; the wide-load pass exists (opt bit
64, off by default); v_movrels/v_movreld are already a select over the register range (lower.rs ~9294), no per-lane
waterfall; per-program exact wave64 form not checked. None implemented (agreement first).

### H5. Hand-over state (keep current)
- Branch `rays` (worktree `candidate-5080-rays`): **0578b7a** stage 1a (`crates\victory-gpu\src\hwrt.rs` new; `bvhcalls.rs`
  binds its wrappers also under `VICTORY_HW_RT=1` and calls the census; `lib.rs` one module line). Unit tests
  `hwrt::tests` (added to `tools\rt\build.sh`'s filter).
- Builds: rays-6 = e254fa1 (software path); **rays-7** = 0578b7a (stage 1a), built through safe-build 01:26-01:29
  (78 s, waited behind `fz-on2-x-city`); whole: commit.txt, tests 9 + 1 ok (`tools\rt\test-7*.log`).
- **`rt-hw1a-prison` DONE** (01:30-01:42 local; result in H4b; output `tools\rt\run-rt-hw1a-prison.out`). Stage 1a
  is complete.
- Round 2 (the lead: formats, 1b, one run, no 1c): formats checked (H4c-0); **b01d785** step 1b committed (H4d);
  **rays-8 whole** (01:59-02:02, 78 s, tests 11 + 1 ok; `build.sh`'s test filter is now `hwrt::`).
- **`rt-hw1b-prison` (rays-8) FAILED: device removed** [M] 07:04:08 UTC (exit 0x887A0005; "0x887A0006 invalid
  command"; no breadcrumbs, DRED off), ~17 s after the first host builds (A/B phase 3, the first with the builder
  running and the switch on). Its one structures line (07:03:53): ops 1.7 a frame, built 2.8, updated 10.3, 67
  skinned vertex passes, meshlet headers matching 2.0 / not 0, instances 1,160: mapped 19, **missing 1,139** (the
  statics were rehydrated in the off phases, which then made nothing), host work 8.0 ms a frame, arenas 64 MB.
  Captures only up to frame 1024 (the run ended at the start).
- Fixed by reading (commit **3778c1b**): build flags passed only as D3D12 knows them (never both preferences), an
  update needs its build's flags too; geometry and instance flags masked; no top level before the placeholder is
  ready (no null structure); the A/B's off phases still make structures (no refits, no top levels). Build **rays-9**
  started; next run **`rt-hw1b2-prison`** = `run-hw1b2.set` (run-hw1b.set + `VICTORY_D3D12_DRED=light` for
  breadcrumbs, captures into `captures-rt-hw1b2-prison`), `-Build rays-9`. If the device goes again: a run with
  `VICTORY_D3D12_DEBUG=1` (diagnostics builds: the debug layer's first error is logged) to name the command.
- **`rt-hw1b2-prison` (rays-9) FAILED too: device removed** [M] 07:11:13 UTC, 5 s into the first A/B phase with refits
  and top levels (phase 3). The off phase before it (only builds that are not refits, rehydrations, copies) ran 10 s
  clean: 16 builds a frame, 14 skinned vertex passes, meshlet headers matching the title's count 26 a frame / 0 not,
  copies 2 a frame (0 of unknown), host work 5.9 ms, arenas 256 MB, structures 193 MB, decoded 50 MB, 1,901 host
  structures. Title flags seen: build **0x1f** (it does pass both preferences), geometry 0x1, instance 0x0. DRED
  light: one list stopped at command 381 of 1,347, the rest not started; no faulting address printed. So the fault is
  in **refits (in-place updates) or top-level builds** [I]. Suspects left: a structure the map names whose build never
  ran (an op in a list the title reset unsubmitted; the placeholder likewise), an update's inputs differing from its
  build's in something the shape hash misses.
- **`rt-hw1b3-prison` (rays-9, debug layer + DRED light, no A/B) FAILED too** [M]: device HUNG (0x887A0006) at 07:13:24,
  13 s after the first host builds. The debug layer logged **no error** (only warnings about title buffers in
  COPY_DEST used as root SRVs, present apart from ours). DRED: the list stopped at command 760 of 1,257, a
  ResourceBarrier (DRED op 15), right after **four BuildRaytracingAccelerationStructure (op 31)**: ours (the barrier
  after our bottom levels). So one of our bottom-level builds hangs the card [I: most likely an in-place update whose
  source was never built on the card when it ran: our map follows translation order, the card submission order].
- Fix **5207618**: refits are full builds into the same place (nothing old is read); `VICTORY_HW_RT_UPDATE=1` brings
  in-place updates back, only for structures at least 3 frames old. Build **rays-10** started; next run
  **`rt-hw1b4-prison`** = `run-hw1b4.set` (as run-hw1b2.set: A/B 20 s, DRED light, captures into
  `captures-rt-hw1b4-prison`), `-Build rays-10`. If it still hangs: suspects are top levels naming structures whose
  build has not run (a submission-aware table, Darner's `shown` idea) and our full builds' inputs.
- **`rt-hw1b4-prison` (rays-10) COMPLETE, no device removed** [M] (07:19-07:31 UTC; 600 s; exit 0; 27.5 fps scored;
  0 ERROR; gates.py's "device removed 1" is DRED's start-up line, not a removal). Pending 0 only at 07:21:22 (slow
  start). Per 10-s line in on phases: ~2,500-3,400 instances a frame, 50-82 bottom levels built (refits as full
  builds), 220-300 skinned vertex passes, 5 top levels, host work 11.7-13.1 ms a frame (off phases 1-2 ms); 0
  inactive geometries, 0 clamped, 0 positions made NaN or past 1e5 (the quantised header's place holds), meshlet
  headers matching the title's count every time (0 not), failed 0; arenas up to 960 MB, structures up to 661 MB,
  decoded 314 MB. Title flags seen: build **0x3f** (incl. compaction and PERFORM_UPDATE), geometry 0x1, instance 0xb.
  **Coverage (all on-phase lines): 99.35 % of instances mapped, 0.51 % missing, 0.14 % not ready (< 3 frames old).**
  The missing ones recur phase after phase with "let go" spikes (241, 397 a line): statics let go after 1,800 frames
  unnamed, which the title rehydrates only once (fixed in 27eb35f: nothing is let go for being idle).
  **Cost (A/B 20 s, 13 on / 14 off phases after 07:21:30)**: mean 41.5 vs 36.8 ms, median of medians 36.8 vs 34.65,
  mean p90 47.8 vs 43.7 (the off phases still make new structures, ~1-2 ms host work). Pictures:
  `captures-rt-hw1b4-prison\frame-3450/5400/6200/8400.png` look as the software path's (no corruption from our
  passes; nothing reads the host structures yet).
- **`rt-hw1b5-prison` (rays-11, 27eb35f) COMPLETE: the step 1b proof run** [M] (07:35-07:47 UTC; 600 s; exit 0; 28.4 fps
  scored; 0 ERROR; no device removed; A/B 20 s; DRED light).
  - **Coverage (49 on-phase lines): 99.843 % of instances mapped to a host structure, 0.002 % missing, 0.151 % not
    ready** (a structure less than 3 frames old: new statics streaming in). 24 distinct missing guest addresses over
    the run (8 at most a line; `0x1f9e..`-`0x1fa2..` in the in-place arena and `0x52..`-`0x57..` in title memory).
  - Checks: 0 geometries inactive, 0 triangles clamped, 0 CPU positions made NaN or past 1e5, meshlet headers always
    matching the title's count, failed 0, top levels never waited for the placeholder.
  - **Cost** (13 on / 14 off phases after 07:38): mean **39.5 vs 35.6 ms**, median of medians 35.6 vs 33.5, mean p90
    47.2 vs 41.1 (off phases still make new structures). Host CPU work on our translating threads: median 9.1 ms a
    frame in on lines (max 13.8).
  - **Card memory**: host structures grow without letting go: 708 MB at 07:37, 940 MB at 07:44, **1,583 MB at the
    end** (14,272 structures; a jump of ~6,000 at ~07:45 in the hall/canteen); decoded data 325 MB. Card in use at the
    end 13,469 of 14,880 MB (rt-hw1a, no host structures: 12,724). **A budget is needed before longer runs or X**:
    structures whose guest memory the title frees or reuses (Darner hooks the title's frees: `title_memory_freed`),
    and an LRU under a byte budget.
  - Pictures: `captures-rt-hw1b5-prison\frame-3450/5400/6200/8400.png` (and hw1b4's): the title's picture, nothing
    reads the host structures yet.
- **Round 3 (the lead: budget, frees, pooled buffers, one run, H6)**: commit **b0f4583** (title unmapping frees
  host structures, `VICTORY_HW_RT_MB` LRU, pooled op buffers, new counters), build **rays-12** whole; run
  **`rt-hw1b6-prison`** (`run-hw1b6.set` = hw1b5's with captures into `captures-rt-hw1b6-prison`, rays-12) [M]:
  **complete, exit 0, 30 fps scored, 0 ERROR, no device removed** (07:55-08:07 UTC; pending 0 at 07:57:25).
  - **Coverage: 99.950 % mapped, 0.000 % missing, 0.047 % not ready** (49 on-phase lines).
  - **Memory flat**: host structures 199 MB at the start, 518 MB at 07:57, 622 MB at 08:01, then **636-637 MB to the
    end** (6,448 structures; rt-hw1b5 grew to 1,583 MB / 14,272 by the same point). Freed by the title's unmappings:
    yes (summed rates 5.84); let go by the budget (2,048 MB): 0; built again after that: 0. Pooled op buffers 501 MB
    (flat from 07:57); arenas 704 MB. Card in use at the end 12,893 MB (rt-hw1a without host structures: 12,724).
  - **CPU (host work on our translating threads, on-phase lines): median 5.4 ms a frame (max 10.2); before pooling
    9.1 (max 13.8) in rt-hw1b5.**
  - **Cost (12 on / 13 off phases after 07:58:30): mean 34.82 vs 34.63 ms, median 33.3 vs 33.3, p90 37.1 vs 37.4**:
    within noise at the title's 30 fps cap here (rt-hw1b5 showed +3.9 ms mean before the pool and the frees).
  - Pictures: `captures-rt-hw1b6-prison\frame-3450/5400/6200/8400.png` (title's picture; nothing reads the host
    structures yet).
  H6 (step 1c for a successor) written above. RT2 stops here (the lead's word); branch `rays` at **b0f4583**, build
  **rays-12**, nothing queued or building in this lane.
- **Step 1b DONE; 1c NOT started (the lead's order).** State: branch `rays` at **27eb35f** (not pushed, not merged),
  build **rays-11**. Next (for the lead and owner to decide): the memory budget above; then 1c (ray-query DXIL ops in
  our writer, a host TLAS bound to one lifted shadow program, three-way pictures). Open for 1b: refits are full
  builds (in-place updates off, `VICTORY_HW_RT_UPDATE=1` to try them once our map knows submission order); host
  work ~9 ms of CPU a frame (per-op `CreateCommittedResource` of scratch and sanitised VBs, CPU instance remap).
- Run planned: `rt-hw1a-prison`, `tools\rt\run-hw1a.set` (= `run-cost-on.set` + `VICTORY_HW_RT=1`, cache rt-4: the switch
  is host-only, translations unchanged), rays-7, bench-saves, series-s, 600 s, no captures. Read: the line "hardware
  ray tracing (VICTORY_HW_RT=1, stage 1a): the host device" and the 10-s "hardware ray tracing census per frame" lines,
  plus "a geometry format pair seen for the first time" lines; gates as `tools\rt\gates.py`.
- For 1c: the rays-off listing `captures-int-pic-full-s-prison\frame-4700-ops.txt` names `CS_RaytraceShadows_Mixed`
  (compute 0873f80dd84a3c5c) and `CS_TraceShadowRays_Checkerboard` (559d9f0184e15fe3); rays-on listings are partial
  (55 dispatches at 8400) and name no trace program.

## RT3 HAND-OVER (engineer RT3 from 2026-12-02 ~08:20; newest first)

**FINAL (~11:15 local).** Branch `rays` clean at e254fa1 (no code change by RT3; nothing committed). Build rays-6.
Caches: rt-4 (prison ON, used by show-on, demo check, and the DEMO), rt-5 (prison OFF), **rt-6** (open world ON,
copy of rt-4), **rt-7** (open world OFF, copy of rt-5). New tools in `tools\rt\`: `copy-cache.sh`, `show-chain.ps1`,
`show.py`, `gates.py`, `busy.py`, set files `run-show-*.set`, `run-ow-*.set`, `run-demo.set`, `set-ow-*.txt`, pair
lists `show-prison-pairs.txt`, `show-ow-pairs.txt`.
- Step 1 done: `E:\crash\ray-tracing-show\` (prison pairs fit to show; open world pairs only as FAULTS; notes.txt).
- Step 2 stopped: open world rays ON fails on pictures (dark blotches on the house; the man's face breaks into a
  mosaic from ~frame 4600). Log gates pass; ~22 fps against ~26 rays off.
- Step 3: check run done; DEMO COMMAND below. **The check starts from the store but does NOT pace like the cost pair.**
- Step 4 (Series X) not run: steps 2-3 did not come out clean, and Series X has no warmed rays cache (not cheap).

**DEMO COMMAND** (the lead starts it; nobody else runs it; label on the quiet list as `lead-demo`):

    $set = (Get-Content 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\run-demo.set' -Raw).Trim(); powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 lead-demo-rt-play-prison 600 $set -Saves bench-saves -Build rays-6 -ConsoleProfile series-s -Window 1920x1080 -Who "Ray tracing demo: prison, rays ON, play by hand"

`run-demo.set` = `run-cost-on.set` (rays on: BVH_BUILDER=1, PROBE_RAYS=0, WC_INPLACE_BELOW=37, SAMPLER_ORDER,
STATIC_SAMPLER_BLOBS, COUNT32, BARRIER, SLOT_COPY_LATE, RT_FAULT_MB=768, cache rt-4) +
`VICTORY_KEYS_ONLY=0;VICTORY_KEYS_FRAME=999999-999999:W;VICTORY_WINDOW_MAX=1920x1080`. VICTORY_KEYS (the save's
load keys, frames 172-351) and VICTORY_AUTO_INPUT (`rep(A,1,d>=1000)` taps A once a second only UNTIL the screen
shows >= 1000 draws, i.e. until play starts [D: gameinput.rs:518]) stay from the base env. `-Window` alone does not
change the size; the set's WINDOW_MAX does.

Check run `rt-demo-chk-prison` (same command and set, label rt-, 10:50-11:02 local) [M]: complete, exit 0, window
1920x1080 (env.txt), scored 29.4 fps (min 1.7). Gates: ERROR / left out hook / device removed / panic 0; builder 53;
pending 0 at 15:50:56 UTC (start), **made 3, loaded 1,740, blobs 2,047: starts from the store**; Resolve dropped 0;
pages with no copy median 3.8, **max 410 a frame** (cost-on 51.8); faults 5,653 of 12,288; `0x1fffff0000` 3 of 151.
Pacing (`cost.py rt-cost-on-prison rt-demo-chk-prison`, 100-704 s): **demo check median 33.4, p99 82.7, over 35 ms
34.9 %, over 50 ms 13.0 %, 71 frames over 100 ms, longest 1,363 ms; cost-on 33.3 / 58.9 / 15.2 % / 3.8 % / 12 / 243**.
By 100 s: 0-200 s and 500-600 s carry freezes of 1.0-1.7 s; 200-300 s 74 % over 35 ms; 600-704 s 15.8 %. Card busy
76 % (idle 11.0 ms a frame) against cost-on 83 %: the card is not what slows it. No safe-build job ran beside it
(the next started 11:02:53). Commit peak 67.0 of 111.9 GB, game private 36.0 GB (cost-on 57.6 / 33.1).
Not separated (one run) [I]: the 1920x1080 window, or the scene with no scripted walk (the player stands; the
cost pair walked to the hall). The owner should expect the start-from-store and 30 fps most of the time, with more
dropped frames and a few 1-1.5 s freezes than the cost pair showed.

**Job (the lead's):** something the owner can show, honestly: (1) a rays off/on picture comparison of the prison in
`E:\crash\ray-tracing-show\`, (2) the open world with rays on (gates, pacing, commit), (3) a hand-playable DEMO
COMMAND after one check run, (4) only if cheap: Series X. No new fixes unless one-line. Branch `rays` clean at
e254fa1, build rays-6; no code change by RT3 so far (nothing to commit).
- New combination (first time anybody runs it): **window 1920x1080** (`run.ps1 -Window 1920x1080`; every earlier run
  was 960x540), so the captures are full HD. Picture runs, one each way, 420 s, bench-saves, series-s, rays-6:
  `rt-show-off-prison` (`tools\rt\run-show-off.set` = run-cost-off.set + 57 captures, cache rt-5) then
  `rt-show-on-prison` (`run-show-on.set` = run-cost-on.set + the same captures, cache rt-4). Frames: 4400-4500
  (window), 5000-6600 every 100 (dorm, guard in the door), 7200-9000 every 50 (corridor, hall), from s3a's timing.
- Open world caches (planned): `tools\rt\copy-cache.sh` (new: copies a rays cache, lists and blobs copied, library and
  translations hard-linked) rt-4 -> **rt-6** (ON) and rt-5 -> **rt-7** (OFF), then `warm.ps1` on each, through
  safe-build. rt-4 is left for the demo.
- [M] Copies made 08:53 (safe-build, beside rt-show-off's start). Warms (`warm-ow-on.log`, `warm-ow-off.log`, one
  safe-build job 08:53:55-08:54:05, **~10 s of slot**): rt-6 "3848 made before, 2 to make", 2 made in 1 s, stored;
  rt-7 "0 to make". rt-4's library untouched (still 04:26).
- [M] **`-Window 1920x1080` does nothing on its own**: run.ps1's base env carries `VICTORY_WINDOW_MAX=960x540`, which
  wins over play-3070's `-WindowMax` (result.json says 1920x1080, env.txt and the captures 960x540). A 1080p window
  needs `VICTORY_WINDOW_MAX=1920x1080` in the set: `run-demo.set` carries it. So the picture pair is 960x540 (both arms).
- [M] `rt-show-off-prison` (~08:52-09:05) and `rt-show-on-prison` (~09:15-09:29): complete, exit 0, 0 ERROR /
  left out hook / device removed / panic; ON: pending 0 by the first minute, fps 29.8 scored, min 15.9; commit peak
  65.0 of 111.9 GB (game private 27.9 GB then: other load on the PC). Scene timing differs between arms (dorm OFF
  4400-6500 / ON 5000-6500, corridor 7200-7950 / 7300-8250, hall 8000+ / 8300+).
- [M] **Show folder `E:\crash\ray-tracing-show\`**: `prison\` 6 pairs (`tools\rt\show-prison-pairs.txt`, made by
  `tools\rt\show.py`), `prison-contact-sheet.png`, `notes.txt`. Read by eye at full size, dorm and hall also at 2x:
  window (rays on bounces sunset into the room), dorm (brown wash and flat orange glass gone, room colours back, no
  blocks), guard at the door (lit, corridor behind visible; OFF: black shape in orange fog), corridor (pink haze gone),
  hall wide and near (veil gone; near people lit). **Hall's dark near figures: not a fault** (OFF draws the same
  people as solid black silhouettes; the darkest ON figure is in shadow, braids visible at 2x, no blocks). No console
  reference: brightness unverified. A pair with the same subtitle in a different camera (OFF 8600 / ON 8800) was left out.
- [M] `rt-ow-on-mandy` (~09:47-10:01 local; first rays-on open world on rays-6; cache rt-6; `run-ow-on.set`, 57
  captures 1400-7000): complete, exit 0, scored 21.4 fps. Gates (`tools\rt\gates.py`): ERROR / left out hook /
  device removed / panic 0; builder 53; pending 0 at 14:49:38 UTC; made 34 in play, loaded 1,742, blobs 2,053;
  Resolve dropped 0 (indirect 4,380 a frame); pages with no copy median 0.2, max 40.7 a frame; faults 3,295 of 12,288;
  `0x1fffff0000` in 8 of 55 fault lines (known: reads past the directory). Pacing (`cost.py` one arm, 99-702 s):
  **median 45.8 ms, p99 90.5, over 35 ms 83.7 %, over 50 ms 37 %, over 100 ms 70 frames**. Commit peak 62.0 of
  111.9 GB. Other engineers' rays-off open-world runs today score 19-24 fps (other builds), so `rt-ow-off-mandy`
  (rt-7, same captures) is queued as the same-build reference and the picture pair.
- [M] `rt-ow-off-mandy` (~10:26-10:39 local, rt-7, same captures): complete, exit 0, scored 25.4 fps, made 0 in
  play. Same-window pacing (`cost.py rt-ow-off-mandy rt-ow-on-mandy`, 99-700 s): OFF median 37.9 ms, p99 69.1, over 35
  ms 62.7 %, over 50 ms 10.9 %, 26 frames over 100 ms; ON 45.8 / 90.4 / 83.8 % / 37.0 % / 69. One pair, not
  interleaved, not quiet. **Open world rays ON FAILS on pictures** [M] (log gates pass): (1) false dark blotches and
  a dark column on the house (wall over the door, door glass, railing, ladder black, satellite dish black) in every
  capture of that wall (ON 2600-3100, 4600-5700, 6300-6400); absent OFF; (2) **the man's face turns into a grey-white
  mosaic from ~frame 4600 on** (fine at 2900 and 4000; fine all through OFF). Both named, not chased. Suspects [I]:
  the builder stage 5e687674 reading garbage pointers, stale/overlapping dynamic structures (W4); (2) looks like
  something writing into the face's texture or mesh memory, or a texture fault that rays on provokes. Water: no
  visible difference at the deck view. Pairs only in `ray-tracing-show\open-world-FAULTS-not-for-showing\` with
  notes; step 2 stopped there.
- DEMO (check done 11:02; result and DEMO COMMAND in FINAL above): `tools\rt\run-demo.set` = run-cost-on.set (rays on, rt-4) +
  `VICTORY_KEYS_ONLY=0;VICTORY_KEYS_FRAME=999999-999999:W;VICTORY_WINDOW_MAX=1920x1080` (VICTORY_KEYS and
  VICTORY_AUTO_INPUT stay from the base env). Check run `rt-demo-chk-prison` (600 s, the same set) is the first run
  ever at a real 1920x1080 window and with keys-only off.

## RT2 HAND-OVER (engineer RT2 from 23:30, after the restart; newest first)

**FINAL (04:40, RT2 stops here by the lead's word).** State for a successor:
- Branch `rays` clean at **e254fa1** (not pushed, not merged). Use build **rays-6**. Caches: **rt-3** (s3a's set with
  `VICTORY_FAULT_FAR=1`, `set-s3.txt`), **rt-4** (ON without FAULT_FAR, `set-cost-on.txt`), **rt-5** (OFF,
  `set-cost-off.txt`); all warmed on rays-6. rt-1 = stage 1/2a (rays-3/4 translator); rt-2 stale (rays-5).
- Last stage: the cost pair `rt-cost-off-prison` / `rt-cost-on-prison` (section 6, "Cost pair"). At the 30 fps cap,
  rays on costs **card time**: busy 62 % -> 83 %, about +7.5 ms a frame. The submit thread is unchanged. Frames over
  35 ms 7.3 -> 15.3 % (in the dorm stretch), p99 58.4 -> 58.9 ms, commit +1 GB. One pair; noise unknown.
- Parked by the lead: which switch removed the blocks (lane bit or COUNT32); the builder stage 5e68767498c57eb6
  reading garbage pointers; the leaf census fix; 2b (size answer + calls); the budget fix's run (not yet exercised);
  more pairs and per-pass card times; stage 3 design.
- Tools added by RT2 (`tools\rt\`): `cost.py` (pair cut at equal seconds), `sampler.ps1` (copy of I2's for
  rt-cost-*), `warm-these.ps1` (make chosen pipelines with the log kept), `peek.py` (structure headers in a dump),
  `set-s3.txt`, `run-s3a.set`, `set-cost-on/off.txt`, `run-cost-on/off.set`.

**Stage 2c (the lead's go-ahead 00:05 for ONE lean stage: budget fix, far-address diagnostic, W3; one run rt-s3a).**
- Commits on `rays`: **e7412ac** (cherry-pick of 69835e0, the halves lane-bit fix, on by default; the fault budget
  gives pages back down to `limit - 128` before admitting; `VICTORY_FAULT_FAR` first form) and **e254fa1** (the far
  diagnostic without a branch of its own). Builds: `rays-5` (e7412ac), **`rays-6` (e254fa1, use this)**; both whole,
  tests ok.
- [M] The first far form (a branch and a two-dword store per access by address) made the driver refuse 14 big trace
  programs at pipeline creation (E_OUTOFMEMORY; CS_RaytraceShadows_Mixed, CS_RaytraceVBuffer_RayBinning_...,
  CS_RTDistantShadowTrace...): A/B on the 14 alone (`tools\rt\warm-these.ps1`, one process with its log kept): without `FAULT_FAR` 14 of 14
  made, with it and the lane-bit fix off 0 of 14. The lane-bit fix is not the cause. Now the switch only changes the
  value of the existing fault note (unclamped page, tag byte of the program on top; no added branch).
- Caches: `rt-2` (rays-5's translations, 1,186 made; NOT to be used), **`rt-3`** (book and lists from rt-2, no
  library or translations carried over). Warm of rt-3 on rays-6 with `tools\rt\set-s3.txt`: **3,846 made in 303 s,
  0 refused, stored, 327 s in all** (`warm-s3-2.log`); it waited in safe-build 01:38-03:27 behind other lanes' timing
  and quiet tests. No separate "0 to make" check (the one job covered the whole list).
- `rt-s3a-prison` ran 03:44-03:57 on rays-6 (log times are UTC: 08:44-08:57; queued 03:33, it waited ~11 min). Reading in section 6
  ("rt-s3a-prison, read"). In short [M]: **blocky sunlight tiles gone** on the views matching s2a's; **reads past the
  directory are garbage pointers at 256 GiB-1 TiB, almost all from one program (5e68767498c57eb6, very likely a
  builder stage)**; the budget never filled, so the fix is not exercised (pages with no copy stayed 10-63 a frame);
  pacing after the first ~6 min: median 33.3, p99 51-53 ms, no frames over 100 ms; whole run 30 fps, p99 68.5.
- **STOPPED again (the lead's scope).** Not done: the census fix, 2b, cost pairs, stage 3 design; the run that
  separates the lane-bit fix from COUNT32; naming the builder stage that reads garbage. Branch `rays` clean at
  e254fa1. Caches: use `rt-3` with `set-s3.txt` and rays-6; `rt-2` is stale (rays-5's translations).

**Scope (the lead, 23:33):** finish the warm, run `rt-s2a-prison`, read it in the given order, hand over, STOP. Stage
2b, W3, the cost pairs, more views and the stage 3 design wait for the lead's word (the owner's usage allowance).

- 23:30 checks after the restart [M]: rays-4 whole (commit.txt b4e0bd7, build-4.log "Finished", test-4 logs "ok");
  branch `rays` clean at b4e0bd7; nothing in the game slot; commit 11.5 of 111.9 GB.
- **The warm is FINISHED** [M] (rays-3, `set-s1.txt`, through safe-build): chunk 2 `warm-3.log` 1,200 made in 39 s,
  chunk 3 `warm-4.log` 1,200 in 42 s, chunk 4 `warm-5.log` the last 240 in 35 s, check `warm-6.log`: "3840 made
  before (281005746dd79352), 0 bad; 0 to make", "3840 stored before; 0 to store". 0 without a host pipeline and 0
  crashed in every chunk. All logs UTF-16 in `tools\rt\`.
- 23:44-23:57 `rt-s2a-prison` ran on rays-4 (warmed cache rt-1). Its reading is in section 6 ("rt-s2a-prison,
  read in the lead's order"). In short [M]: W2 made 7 (passes), start slow for ~3.5 min; dorm diagonal streaks
  GONE; a new picture fault, **blocky sunlight tiles** on walls, fittings and the cellmate, named as a fault of the
  software path; BARRIER + SLOT_COPY_LATE: stale copies unchanged (0.43 % vs 0.46 %); **the fault budget never
  recycles** (code bug, [D]: full at 12,288 and 0 given back); `0x1fffff0000` back in 78 of 186 fault lines; the
  leaf census tool does not decode these structures (no verdict); commit peak 56.3 of 111.9 GB.
- **STOPPED there (the lead's scope).** Waiting for the lead's word. Candidates, in my order: (1) the fault budget
  fix (retire before admitting); (2) the census fixed to walk from the root as `bvh.rs` does, plus in-place pages in
  the dump; (3) a diagnostic naming the real address of reads past the directory; (4) W3 in its own cache
  (`COUNT32`, 69835e0), the first suspect for the blocks; then 2b. Nothing built or committed by RT2; branch `rays`
  still clean at b4e0bd7. The dump `rays-dumps\s2a` (1.4 GB) is kept for the census fix; never commit it.

## RESTART HAND-OVER (23:22, before the owner's PC restart at ~23:30; a successor starts here)

**Where things stand.**
- Stage 0 done (plan below, sections 3-5). Stage 1: W1 PASSES its log gates (`rt-s1a-prison`, section 6). W2 is still
  OPEN: no run has started from the store yet; rt-s1a was a slideshow because the cache was cold.
- Stage 2 code is written, built and unit-tested, NOT run: 2a (d102c0a, `VICTORY_BVH_BARRIER`,
  `VICTORY_SLOT_COPY_LATE`, `VICTORY_RT_FAULT_MB`, BVH_TRACE summary) and 2b (dc5169e, `VICTORY_BVH_CALLS`,
  `VICTORY_BVH_SIZE_ANSWER`).
- Branch `rays` is clean and committed at **b4e0bd7** (worktree `candidate-5080-rays`). Nothing is uncommitted. Not
  pushed or merged (the lead merges).
- Build folders: `rays-1` (5b03bcc), `rays-2` (d102c0a), `rays-3` (dc5169e). Each is whole: victory.exe and
  commit.txt are present, and its tests passed.
- **`rays-4` (b4e0bd7) was being built at 23:20 and may be killed by the restart.** Update 23:24: compiled and
  installed (124 s); unit tests then passed (victory-gpu 7, app warm 1: "ok"). **rays-4 is whole.**

**How to tell what is whole after the restart.**
- **rays-4.** It is whole only if all three hold:
  - `E:\crash\victory-scarlett-5080-runs\rays-4\commit.txt` exists (build.sh writes it after copying the exe);
  - `fault-sites\tools\rt\build-4.log` ends with "Finished";
  - `test-4.log` and `test-4-app.log` show "test result: ok".
- If rays-4 is not whole: do not reuse the folder (build.sh refuses an existing one). Build `rays-5` from b4e0bd7:
  `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Who "RT1 successor (rays build 5)" "bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/rt/build.sh 5"`
  Use rays-5 wherever rays-4 is named below.
- **Cache `E:\crash\victory-scarlett-5080-runs\rays-caches\rt-1`.** It is safe to reuse after a kill:
  - the library (`pipelines\host-pipelines.bin`) and the ordered blobs (`pipelines\static-sampler-blobs-v1-ordered-8ea262cc3d7601bd\`, 1,550 after rt-s1a) are only ever replaced whole (write then rename);
  - `warm-done.txt` and `warm-stored.txt` are appended, so a torn last line only costs one pipeline made again;
  - the warm resumes by itself: it skips keys done under its fingerprint `281005746dd79352`.
- **Warm chunk 1 DONE (23:23)** [M]: `warm-2.log`: 1,200 made in 129 s (0 without a host pipeline, 0 crashed;
  median 105 ms, p90 1.56 s, p99 10.4 s), then 1,200 stored in 10 s, exit 0. Chunks 2-3 (~2,640 left) still to run
  with the same command (`-Limit 1200`, new log name).
- **The warm (general).** It is finished when `fault-sites\tools\rt\warm-2.log` (UTF-16: read with PowerShell `Get-Content`)
  ends with "warm.ps1 (RT1): exit 0" and a "store: N stored" line. The early list holds ~3,840 used pipelines and
  chunk 1 covers 1,200, so 2-3 more chunks are needed. Each chunk logs "1200 to make"; stop when it says "0 to make".
- **Never** reuse `rays-caches\rt-1` with other translator switches. Every translator switch, and every translator
  source change, keys all translations anew: W3 (`VICTORY_BVH_COUNT32`, 69835e0) needs its own cache, e.g.
  `tools\rt\make-cache.sh rt-2`.

**Exact command lines** (PowerShell, from any folder; heavy jobs only through safe-build, the game only through
run.ps1).
- Warm (repeat until it reports "0 to make"; use a new log name each time):
  `powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\safe-build.ps1 -Shell powershell -Who "RT1 successor (rays warm)" "& powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\warm.ps1 -Build rays-3 -SetFile E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\set-s1.txt -Store -Limit 1200 *> E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\warm-3.log; exit `$LASTEXITCODE"`
  - The warm's fingerprint does not depend on the exe (translator unchanged since b594187), so rays-3 serves rays-4.
  - safe-build waits while commit is over 75 % of its limit.
- **Before rt-s2a** (the lead's rule for an untried combination): commit, bring this hand-over up to date, and send
  the lead one line.
  - rt-s2a adds less than 2 GB of commit (RT_FAULT_MB=768, one arena dump of ~1.1 GB for ~12 frames). Above 2 GB,
    ask the lead first.
- Start these two watchers in the background first:
  - `powershell -NoProfile -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\commitlog.ps1 -Label rt-s2a-prison`
    (writes `tools\rt\commit-rt-s2a-prison.csv`).
  - `bash /e/crash/victory-scarlett-5080-runs/fault-sites/tools/rt/dumpat.sh rt-s2a-prison 3800 /e/crash/victory-scarlett-5080-runs/rays-dumps/s2a`
    (asks for the arena dump when capture 3800 appears).
- Then the run:
  `$set = (Get-Content 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\run-s2a.set' -Raw).Trim(); powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 rt-s2a-prison 600 $set -Saves bench-saves -Build rays-4 -ConsoleProfile series-s -Who "RT1 rays stage 2a" *> E:\crash\victory-scarlett-5080-runs\fault-sites\tools\rt\run-rt-s2a-prison.out`
  - `run-s2a.set` holds the full configuration, the stage 1 switches, `VICTORY_BVH_BARRIER=1;VICTORY_SLOT_COPY_LATE=1;VICTORY_RT_FAULT_MB=768;VICTORY_BVH_TRACE=1`,
    `VICTORY_MEMORY_DUMP`, and 150 captures (every 25 frames over 2200-5000).

**What to look at first in rt-s2a.**
1. **Did it start from the store (W2)?** Check `python -I fault-sites\tools\rt\rtgate.py rt-s2a-prison`:
   - "host pipelines since the start: made" should be ~0 in play, and "first pending 0" should come early;
   - no 2-3 fps start (`python fault-sites\tools\stability.py rt-s2a-prison`).
   If it did not, the warm was incomplete; say so and do not judge pictures.
2. **The dorm streaks** (the lead's order). rt-s1a frames 2200/2300 show diagonal streaks over the dorm walls and
   floor, but ~584 dispatches a frame were dropped there for missing pipelines.
   - Pair views with `python fault-sites\tools\k3\match.py rt-s2a-prison lead-bench2-chk-s-prison 2200 5000 1500`.
     Run it without `-I`: it needs PIL.
   - Compare at full size with rays-off frame 4450 and its neighbours.
   - State plainly whether the streaks are present or gone, with these switches. If they are present with pipelines
     made and faults under the budget, name them as a fault of the software path before building anything on it.
3. **The three stage-2a switches** (BARRIER and SLOT_COPY_LATE cannot be told apart in one run; RT_FAULT_MB can).
   - "bvh trace summary": the stale copies against rt-s1a's 74 of ~1,200 copies of asked structures.
   - The fault budget line "faults under a budget", and the memory line's "pages that had no copy" against rt-s1a
     (median 98, max 2,213 a frame).
   - The "in-place pages given for faults" figure.
   - "rays stage 2 (W4)": barriers and late copies per frame.
4. **Commit left** (`commit-rt-s2a-prison.csv`) and the gates as for rt-s1a: no `0x1fffff0000`, no device removed or
   panic, no "left out hook".
5. **The leaf census (W10)**: `python -I fault-sites\tools\rt\leafcensus.py E:\crash\victory-scarlett-5080-runs\rays-dumps\s2a`.
   Prometheus's text reports 21 % degenerate leaves on their base [T]. Do not commit or copy dumps.

**Next after rt-s2a.**
- 2b: the same run with `VICTORY_BVH_SIZE_ANSWER=1;VICTORY_BVH_CALLS=1` on rays-4 (b4e0bd7 has the trace fix for
  answered slots).
- Then W3 in its own cache (`COUNT32`, 69835e0, the readlane idiom).
- Then the cost pairs (readiness 6.3).
- Stage 3 (hardware path) is a design to write first and show the lead before any code (section 5).

## Hand-over (kept current; last update 2026-12-01 21:50; superseded by the restart hand-over above where they differ)

- **Branch `rays`** (worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-rays`) from bench-build b594187.
  Not pushed, not merged. Commits:
  - `95b1428` merge of pipes-ahead cbf941a (PB2: piece 1 static-sampler blobs under `VICTORY_SAMPLER_ORDER=1`,
    piece 2 `victory warm --store`), clean (one auto-merge in `pipeline\make.rs`).
  - `fa01f59` cherry-pick of I2's 0f97598 (`VICTORY_WC_INPLACE_BELOW=<bits>`, default 40 = no change).
  - `5b03bcc` stage 1 code: W1 (the in-place arena inside the directory of title memory by address) and W2 (warm
    marks only pipelines made). Default behaviour unchanged unless `VICTORY_WC_INPLACE_BELOW` is set.
- **Build**: `rays-1` = 5b03bcc (diag profile, diagnostics), by `fault-sites\tools\rt\build.sh 1` through
  safe-build (target dir `E:\crash\victory-scarlett-5080\target\rays`): built 21:53-22:01 (489 s), installed
  `E:\crash\victory-scarlett-5080-runs\rays-1\victory.exe` (sha256 44d6ae5e...), `commit.txt` beside it; unit tests
  (`wcinplace::tests`, `warm::tests`) logged to `tools\rt\test-1.log`, `test-1-app.log`.
- **Stage 2a code** `d102c0a` (on top of 5b03bcc; all off by default; runtime only, so the translations and pipelines
  of stage 1's cache serve it): `VICTORY_BVH_BARRIER=1`, `VICTORY_SLOT_COPY_LATE=1`, `VICTORY_RT_FAULT_MB=<MiB>`,
  a `VICTORY_BVH_TRACE=1` summary every 600 frames (copies made while the structure's asked size had not reached
  title memory), syncs in the frame listings. Build `rays-2` queued in safe-build 22:13.
- **Stage 2b code** `dc5169e` (on top of d102c0a; off by default): `crate::bvhcalls`, bound in `apps\victory\src\run.rs`
  (`BuilderCalls` resolver) for the title's imports of `XboxBvhBuilder.dll`: `VICTORY_BVH_CALLS=1` counts batched
  builds / levels / triangles / instances / refits / compacted sizes asked / rehydrations / copies (a line every 10 s);
  `VICTORY_BVH_SIZE_ANSWER=1` writes the builder's prebuild bound into every compacted-size slot before and after the
  call and leaves out the builder's one-thread size stage into answered slots (`memory::ready` notes it,
  `draw.rs` dispatch drops it): works in place and in copy mode. Build `rays-3` queued 22:58. Not run.
- **Tools note**: files here mix LF (most) and CRLF (`memory.rs`; `lib.rs` has one CR inside a line): edit with the
  Edit tool or binary-safe scripts, never a text-mode rewrite (it changed every line ending once, repaired before
  commit dc5169e).
- **Translator-side W3** (`VICTORY_BVH_COUNT32=1`, 69835e0): every translator switch and every translator source
  change keys ALL translations anew (`shader_cache.rs` `build`, `emit::switch_fingerprint`), so W3 needs its own
  warmed cache; kept for after 2a.
- **Tools** (`fault-sites\tools\rt\`): `build.sh <N>`, `make-cache.sh <name>`, `warm.ps1` (the run's exact env;
  `-SetFile set-s1.txt`), `set-s1.txt` (stage 1's switches without captures), `rtgate.py <label>` (log gates).
- **Cache**: own cache to be made at `E:\crash\victory-scarlett-5080-runs\rays-caches\rt-1` (section 4.2).
- **State 23:15**: rt-s1a-prison ran (section 6: W1 log gates pass; W2 failed because unwarmed). b4e0bd7 committed
  (in-place pages faulted outside the caps; trace knows answered slots); `rays-4` build and `warm --used --store
  --limit 1200` (on rays-3, `warm-2.log`, UTF-16) queued in safe-build. Next run: `rt-s2a-prison` on rays-4 with
  `VICTORY_BVH_BARRIER=1;VICTORY_SLOT_COPY_LATE=1;VICTORY_RT_FAULT_MB=1024;VICTORY_BVH_TRACE=1` (+ captures); then
  2b (`VICTORY_BVH_SIZE_ANSWER=1;VICTORY_BVH_CALLS=1`).
- **The lead's notes for rt-s2a (23:15)**: (1) the dorm streaks: captures every 25 frames over 2200-5000
  (`run-s2a.set`, 150 captures in all), compared at full size with rays off on the matched view
  (`lead-bench2-chk-s-prison` 4450 and neighbours); a plain statement: present or gone, with which switches; if
  present with pipelines made and faults under the budget, they are a picture fault of the software path to name
  before anything is built on it. (2) one run turns three things on: read the BVH_TRACE summary (stale copies before
  /after: rt-s1a had 74 stale of ~1,200 copies of asked structures, 16,076 copies in all by frame 2320) and the fault
  budget line apart; BARRIER and SLOT_COPY_LATE both act on the stale count and cannot be told apart in one run.
  (3) commit: log it through the run (`tools\rt\commitlog.ps1 -Label rt-s2a-prison`, `commit-<label>.csv`); tell
  the lead before a run expected to add > 2 GB. rt-s2a's additions, worst case: `VICTORY_RT_FAULT_MB=768` (at most
  0.75 GiB of arena pages beyond today's 128 MiB) and one `VICTORY_MEMORY_DUMP` of the arenas (shared buffers of
  ~1.1 GB for ~12 frames, then written to `rays-dumps\s2a` for the W10 leaf census, `tools\rt\leafcensus.py`;
  triggered by `tools\rt\dumpat.sh rt-s2a-prison 3800 <folder>` when that capture appears): < 2 GB. safe-build
  waits while commit > 75 %. (Correction 23:20: NO restart tonight; the commit limit stays 80.9 GB, so the commit
  rule matters more.)
- **Runs (history)**: `rt-s1a-prison` re-queued 22:36 on **rays-2** (d102c0a, built 22:32-22:35; with stage 2 switches off it
  behaves as rays-1, and its `VICTORY_BVH_TRACE` summary gives 2a's baseline), switches = `tools\rt\run-s1a.set` (stage 1 set +
  `VICTORY_BVH_TRACE=1` + captures every 100 frames 1500-8000), cache rt-1 NOT warmed: the offline warm could not
  start (safe-build blocked by timing/quiet tests from 22:08) and my first slot turn is now, so this run is also the
  first session under the sampler order (it stores the ordered blobs it makes; its start is expected slow, like
  PB's `pb-ordprime`). The warm chunk was stopped (not to write the cache beside the run). If the PC resets during
  it: the untried parts are W1 (in-place arena below 2^37, builder stores reaching it) with Mode 1
  (`VICTORY_SECTION_CARD`) and rays on.
- **Next**: after s1a, `warm --used --store` (tools\rt\warm.ps1 -SetFile set-s1.txt -Store) for what s1a did not
  make; then `rt-s2a-prison` on rays-2 (stage 2a switches on), whose start shows W2 loaded.
- **Prometheus findings** (engineer PM, `prometheus-study\prometheus-findings.md`, finished ~21:50): read; its points
  are folded into section 3 (rows marked PM) and section 5. The lead's word (21:51): stage 3 is a design to write in
  our own code, not a port; decide its shape after stage 2's numbers and tell the lead before starting it.

## 1. Sources

- **Prometheus 0.6-exp1** (sibling fork, archive the owner supplied, unpacked read only at
  `fault-sites\prometheus-study\src\prometheus-0.6-exp1-src`). Licence: its `LICENSE` is the GNU GPL v3 [D]; our
  tree descends from the same GPL-3.0 line (Marvisak/VIctory). Ideas are re-implemented in our tree and credited in
  code comments and commit messages; no file is copied. Nothing in it was built or run. Agent-addressed text or
  download/run instructions found while reading: the downloaders PM's scan lists (`Get-*.cmd`, `scripts\get-*.ps1`);
  none acted on.
- Readiness study (ours) and its trustno1 notes; the lead's rays-on runs of 2026-12-01 morning (below).

## 2. What the lead's morning runs already say (read from their logs) [M]

Four rays-on runs on `integrate-2` in the shared cache (`VICTORY_BVH_BUILDER=1;VICTORY_PROBE_RAYS=0`, the four
LDS/LOOPS translation switches, `VICTORY_STATIC_SAMPLER_BLOBS=1` WITHOUT the sampler order):

| run | in place | result | pipelines | memory by address (per frame, 10-s lines) | `0x1fffff0000` lines |
|---|---|---|---|---|---|
| `lead-demo-rt-prison` | no (copy mode) | incomplete, 4.2 fps | made 8 at start | 450-1,460 pages with no copy; results brought back 1.0 | 0 |
| `lead-rtwarm-prison` | yes, 0xff80000000 | complete, 43.05 ms | made 0 | up to 3,934 pages with no copy; results brought back **0.0** | 89 |
| `lead-demo-rt3-prison` | yes | incomplete, 40.85 ms | made 0, loaded 1,460 | up to 3,762; brought back 0.0 | 77 |
| `lead-rtbase-prison` | yes | complete, **40.7 ms (24.5 fps)**, min 0.7 fps | made 0, loaded 1,459 | 3,500-3,850 in build-heavy stretches; "faults in all 2048" by 13:47:20 (13 s in) | 117 |

So: (1) with the unordered `=1` blobs and a warm-up run, a rays-on run already starts without making pipelines
(W2's mechanism works; the order is what makes it safe from banding); (2) in place, W1 is live: the fault cap is
spent in seconds and "results brought back" is 0 (the compacted-size slots and other small builder results in the
arena never land) [I: the arena pages are past the directory]; (3) the `ERROR` lines in these logs are the in-place
per-frame line logged at error level (the "wc in place ... per frame" line), not device errors.

## 3. Prometheus mechanism by work item (what we take, what our tree has, the order)

| item | Prometheus 0.6-exp1 [D unless marked] | our tree (bench-build b594187) [D] | plan |
|---|---|---|---|
| **W1** directory reach | Everything shaders read by address kept in [4 GiB, 2^37) by holding address space: `upload.rs` `reserve_space` (32 x 64 MiB at the top of the window, first thing in `main`; players' PCs had the window full by the first ray-traced frame, "D3D12 XDXR Error: Failed to allocate upload buffer" [T]) and `reserve_early` (`VICTORY_LOW_EARLY_MB`, 3,200 MiB with the builder, for `memory.rs`'s 64-MiB arenas [T: no 64-MiB gap left after 19 arenas on a 4090]). Directory stays 2^21 pages (`MEMORY_PAGES`). No in-place wc arena (their `inplace.rs` is a probe/census of OpenExistingHeap) | `upload::reserve` anywhere in [4 GiB, 2^37), nothing held early; in-place arena at 0xff80000000 (outside); I2's `VICTORY_WC_INPLACE_BELOW` on `integrate` only (0f97598) | **Option (a)**, Prometheus's principle: the arena below 2^37 by holding address space while it is mapped. 0f97598 + 5b03bcc (limit = the directory less its never-filled last page; `memory::possible` takes an in-place page without asking the write watch). Not (b) (2 x 128 MiB directory, every directory refresh 8x bigger) nor (c) (one more dependent load per node: slower walk). Early reservation (theirs) only if a run logs "no room" |
| **W2** pipelines at start | `victory warm` marks only pipelines that got one (`warm.rs:112-119`, comment names Resolve without the builder); their 5080 note: slow first 3 min persisted after a warm (rehydration burst, ~1,100 pipelines in flight for 3.5 min) [T] | pipes-ahead merged (order + `=1` blobs + `warm --store`); warm wrote every key done (`warm.rs:111`) | 5b03bcc: done only if made (same as Prometheus and trustno1 5ed66db7). Own cache, `warm --used --store` with the run's exact switches incl. `VICTORY_PROBE_RAYS=0` (the translation key holds every translator switch: rays on/off are two translation sets) |
| **W3** NVIDIA translation | 32-lane notes only (`findings.md`: 22-24 wave64 programs with no wave32 lowering, 2 created in their runs) [T] | `VICTORY_BVH_COUNT32` off; halves lane-bit fix 69835e0 NOT in `rays` (on `picture-fixes`) | Stage 2: `COUNT32=1` with the builder; merge 69835e0; inspect the trace programs for the readlane idiom |
| **W4** compacted sizes | `dxr.rs`: the builder DLL's `BuildRaytracingAccelerationStructureBatched2X` and `GetRaytracingAccelerationStructurePrebuildInfo` imports bound to wrappers (`hook(symbol, real)`); prebuild max remembered per input shape (kind, flags, count, per geometry kind/flags/formats/counts; 4,096 shapes); at a batched build that maximum written into every compacted-size slot before and after the real call; the slots held; the builder's late store kept out where shader writes come back to title memory (`shadow.rs put_changed` -> `dxr::keep_answers`) | no wrapper; small builder results come back via `memory.rs small()`; in place the slot may be in the arena, where the card writes title memory directly (no copy-back to filter) [I] | Stage 2: wrappers at our import binding (to find in victory-hle), the same answer; for slots in the in-place arena a different keep-out is needed (design then) |
| **W4** (PM) two precise fixes | `VICTORY_BVH_BARRIER=1`: a global UAV barrier before each builder dispatch and before the first dispatch after the builder in a list (their `draw.rs:4380-4404`, `:6288-6300`); `VICTORY_SLOT_COPY_LATE=1`: the title's copies out of compacted-size slots done after the list has run, not on the CPU at submission (`memory.rs:1118-1156`, `list.rs:1073-1093`). Claimed together [T, another fork]: clones too long 165/1,543 -> 56/975 -> 0 | our dispatch site `draw.rs:4731-4800` puts no barrier of its own (the builder's `sync` calls are ours `list.rs:1793-1800`); our `list.rs:1043-1054` defers an unplaced copy to submission | Stage 2, first (cheap): check on `captures-rt-on2-prison` ops whether builder stages lack a `sync` between them; then both, each behind its own switch |
| **W4** (PM) the hook | wrappers bound by a resolver around the title-DLL resolver (`run.rs:595-620`, `BuilderWatch`) | our `apps\victory\src\run.rs` binds title DLLs through `HleResolver` -> `bind_imports` (victory-loader `windows.rs:222`); no hook | Stage 2: a wrapping resolver of our own; first only counts, then the size answer. In place the late store of the one-thread size program cannot be filtered at a copy-back (there is none): drop that dispatch when its slot was answered [I, design] |
| **W6/W7** (PM) exact walk savings | `VICTORY_MEMORY_NEAR` (on there): every by-address load of a walker reuses an earlier directory look of the same page; `VICTORY_BVH_MEMORY_NEAR` for the builder; `VICTORY_BVH_WAIT_FENCES` (`lower.rs:2493-2523`, `:5108-5200`) | `VICTORY_BVH_PAGE_REUSE` (a subset, off) | Stage 4 (cost), translation only |
| **W10** (PM) builder output on NVIDIA | `hwrt\check.rs`, `compare.rs`, `shapes.rs` (leaf census: 21 % degenerate, 17 % a vertex at the origin, 11 % outside bounds [T]) | `VICTORY_BVH_WALK` counters only | Stage 2: our own leaf census read back from our arenas before the software picture is called the reference |
| **W5** lost reads | `memory.rs`: faulted pages under a byte budget (`VICTORY_RT_FAULT_MB`, 1,024 MiB), recycled (oldest not owned by a structure and not looked at lately go back: `fault_held`, `retire_faults`), 128 a frame kept, `VICTORY_RT_FAULT_KEEP=0` = old | 128 a frame, 2,048 once for the run (`FAULTS_ALL`) | Stage 2, after W4 (garbage pointers first) |
| **W11** hardware path | "Candidate injection" (`hwrt.rs`, `hwrt\*.rs`, shader `emit\rayquery.rs`, `raywave.rs`): the title's builder still runs; each bottom level's triangles decoded on the card into a host BLAS (two primitives per 64-byte node: primitive n = the title's triangle pointer), top levels from the instance descriptions (`InstanceID` = slot), built on the title's list after the builder's dispatches; in the walk loops an inline `RayQuery` picks the node and the title's own code visits it (its hit, alpha, culling code stays); lanes the mirror cannot serve keep the emulated walk. Later steps write the title's structures from the inputs instead of the builder (`VICTORY_HWRT_DIRECT`, `_NATIVE_BUILD`). Many sub-switches (`_LEAVES`, `_SLOTS`, `_TRACE`, `_LAZY`, `_KEEP_VALID`, `_TRACE_BUILDS`, `_REFIT_BUILDS`, `_CLEAN_TRIS`, `_CULL`, `_VIEWS`) and a bug journal of crashes/device faults with fast-trace rebuilds (B-0263..B-0281) and degenerate decoded triangles (B-0322) [T] | none | Stage 3, structures first (mirror + its check, no lifting), then lifting per program against the software reference |

## 4. Stage 1: a rays-on run that starts (W1 + W2)

### 4.1 W1 (code: fa01f59 + 5b03bcc; switch `VICTORY_WC_INPLACE_BELOW=37`)
- With 37 the free address space from 2^37 - 64 KiB up (and below 4 GiB) is held while the GPU upload heap is made
  and mapped, so the mapping lands inside the directory; if it lands elsewhere the arena is made as today (copy
  mode) with a warning (fail closed) [D].
- `memory::map` had an in-place branch already (round 28B: the arena page gets the arena's card buffer at its place,
  never a page of ours) but `memory::possible` first asked the write watch, which the GPU upload heap's mapping does
  not have; now an in-place page passes without asking [D]. With the arena at 0xff80000000 (BELOW unset) nothing
  changes: such pages never reach `possible` (past the directory).
- A line at the arena's hand-out says, when `VICTORY_BVH_BUILDER=1`, whether the arena lies inside the directory
  (warning if not) [D].
- Gate [6.3]: no `0x1fffff0000` in fault lines; "results brought back" > 0 in place; "pages that had no copy" and
  "faults in all" against the morning's in-place runs (still expected high until W4/W5).

### 4.2 W2 (code: 95b1428 + 5b03bcc; switches `VICTORY_SAMPLER_ORDER=1;VICTORY_STATIC_SAMPLER_BLOBS=1`)
- Own cache `rays-caches\rt-1` from the shared bench cache (book copied, translations and library hard-linked, the
  unordered blob folder left out: under the order it is never read anyway, PB's note).
- Offline `victory warm --used --store` (through safe-build, in chunks) with the run's exact environment: the bench
  base env, the full configuration, `VICTORY_BVH_BUILDER=1;VICTORY_PROBE_RAYS=0;VICTORY_WC_INPLACE_BELOW=37`, the
  order and `=1`. The shared cache's used list holds the Resolve pipelines since the lead's morning rays runs [I:
  they ran there with the builder, so `note_used` saw them].
- Banding hazard (PB): ordered blobs are independent of who made them; check `tools\pb\bands.py` < 0.3 on warm frames.
- Gate: "host pipelines since the start: made" ~0 in play, `pipelines pending: 0` within the first minute, no
  2-3 fps start (frame meter), bands.py.

### 4.3 The run
`rt-s1a-prison`: full configuration + `VICTORY_BVH_BUILDER=1;VICTORY_PROBE_RAYS=0;VICTORY_WC_INPLACE_BELOW=37;
VICTORY_SAMPLER_ORDER=1;VICTORY_STATIC_SAMPLER_BLOBS=1;VICTORY_CACHE_DIR=<rt-1>;VICTORY_CAPTURE=<folder>`, build
rays-1, bench-saves, series-s, 600 s. Mode 1 (`VICTORY_SECTION_CARD`) has never run with rays on: it is in.
Rays-off reference views: same build and cache without the three ray switches (one run), or the morning's int/lead
pictures at matched views (readiness 6.1).

## 5. Stages after 1 (gates from readiness 6.3)
- **Stage 2** (W3, W4, W5): faults near 0, no structure landing on another (`VICTORY_BVH_TRACE=1` summary line),
  pictures stable (no flicker or garbage on characters or in reflections); the reference picture and its cost
  (builder on/off pairs on one warmed build, `VICTORY_AB=20,VICTORY_NOOP_PHASE` is not possible for the builder:
  it is read once; pairs back to back).
  Order inside stage 2 (PM's list, ours to measure): (1) builder `sync` gaps on existing ops listings (no build:
  tried 21:52 on `captures-rt-on2-prison\frame-3950-ops.txt`: the listing records dispatches, "builder" marks,
  copies, writes, submissions, but no `sync` calls, so it cannot answer; a diagnostic that lists syncs is needed);
  (2) builder barrier; (3) late size-slot copies; (4) the import hook, counts then the size answer; (5) the fault
  budget (W5); (6) W3 (`COUNT32`, 69835e0, readlane idiom) with a leaf census of our own (W10) until it is clean.
- **Stage 3** (hardware path, own switch): a design in our own code (candidate injection as the model; PM A.11 lists
  what our tree lacks: builder hook, host work at a list place with thin lists, an arena page table for our passes,
  DXIL ray-query ops, a DXC path, a walk recogniser), written after stage 2's numbers and shown to the lead before any
  code. Structures only first (mirror + check), then lifting program by program against the reference; card memory
  on 16 GB and device losses watched. Their hardware path has no whole-frame result in their own text [T].
- **Stage 4**: cost on the winning path; the player's option.

## 6. Runs

Planned (one slot turn each; rays-off picture reference: `lead-bench2-chk-s-prison`, bench-build-2, full
configuration, rays off, captures 1650-6730; pair by view with `tools\k3\match.py`):
- `rt-s1a-prison`: stage 1 (`set-s1.txt` + captures every 100 frames 1500-8000 + `VICTORY_BVH_TRACE=1`, which only
  logs, for 2a's baseline), build rays-2 with stage 2 switches off (same behaviour as rays-1 there), cache rt-1
  after the offline warm.
- `rt-s2a-prison`: the same + `VICTORY_BVH_BARRIER=1;VICTORY_SLOT_COPY_LATE=1;VICTORY_RT_FAULT_MB=1024;
  VICTORY_BVH_TRACE=1`.

| label | build | what | result |
|---|---|---|---|
| `rt-s1a-prison` 22:55-23:08 | rays-2 (d102c0a, stage-2 switches off) | stage 1 (`run-s1a.set`), cache rt-1 unwarmed | [M] complete, 2,582 frames; **W1 log gates pass**: arena cpu=0x1f80000000 "inside the directory"; `0x1fffff0000` in 1 fault line (lead's in-place runs: 77-117); results brought back 1.0/frame (0.0 before); builder runs, no rests; 0 device removed / panic / left out hook / other ERROR. Fail: faults in all 2,048 spent ~15 s after the builder started; pages with no copy median 98, max 2,213 a frame. **W2 fails here (unwarmed)**: fps 0.5 scored, 2,199 pending at the end, Resolve dropped up to 3,802/line, made 1,537, 1,550 ordered blobs saved (list 8ea262cc3d7601bd). Pictures: reached the dorm only (2200-2500 ~ rays-off 4450 of `lead-bench2-chk`): 2200/2300 diagonal streaks over walls and floor; 2500 clean, room more lit than rays off (bunk area, warm door). No verdict (Resolve missing, faults capped). Found: in-place arena pages counted against the fault cap (0x1fc41c0000 read zeros after it): fixed in b4e0bd7 |

| `rt-s2a-prison` 23:44-23:57 (RT2) | rays-4 (b4e0bd7) | stage 2a (`run-s2a.set`: stage 1 + BARRIER + SLOT_COPY_LATE + RT_FAULT_MB=768 + BVH_TRACE, dump at 3800, captures every 25 frames 2200-5000), cache rt-1 WARMED (3,840) | [M] complete, 16,820 presents, game exit 0; 0 device removed / panic / left out hook; ERROR lines only the 2 in-place per-frame ones. **W2: made 7, loaded 1,740, blobs 2,037**; Resolve dropped median 0 (max 13); pending reached 0 at 04:48:32 (4 min after the log start; 1,170 queued at 04:45:02, "2 asked for by a draw"). Frames: 30-210 s median 45-53 ms with 1-s hitches (loading, 135 MB of packed structures rehydrated, up to 1,064 pages a frame without copy, 28 hitches on capture frames); **211-511 s median 33.3 ms, p99 50-80 ms, 0-10 hitches per 30 s**; 511-720 s hitchy again (build burst 1,522 dispatches/frame at 04:54:31, fault budget full at 04:54:11). Whole scored run: 28.3 fps, median 33.5, p99 159.5, >35 ms 38.7 %, >50 ms 16.4 %, 359 frames > 100 ms (not a timing run). By address: pages with no copy median 18.1 (s1a 98), max 1,291 (s1a 2,213); results brought back 1.0. **W1 gate fails in this longer run: `0x1fffff0000` in 78 of 186 fault lines** (s1a: 1; the morning's arena-outside runs 77-117): reads at or past 2^37 - 64 KiB, address clamped to the last entry, so not identified; in-place pages given for faults 0. Trace and budget below |

### rt-s2a-prison, read in the lead's order (RT2, 2026-12-02 00:00)
1. **Started from the store (W2)?** Yes for making: 7 pipelines made in play, everything else loaded. No slideshow
   (s1a: 0.5 fps), but not a clean start: the first ~3.5 min ran at 45-53 ms with hitches while ~1,170 queued
   pipelines loaded (only 2 waited on by a draw) beside the static world's rehydration and the first fault burst.
   Not separated which of those costs the frames [I]. Prometheus's text says the same 3.5 min with ~1,100 in flight
   after a warm [T]. W2's "made ~0" gate passes [M]; the start's frame time is open.
2. **Dorm streaks: GONE** [M]. No diagonal streaks on the walls or floor in the dorm views 3425-4975 (looked at 3450,
   3825, 4450 full size; floor and right wall at 2x against rays-off `lead-bench2-chk-s-prison` 4450, the matched
   view of 3825, diff 18.5). Switches: run-s2a.set (BARRIER, SLOT_COPY_LATE, RT_FAULT_MB=768) on a warmed cache, so
   s1a's streaks are taken to belong to its missing pipelines [I] (not separated from the three switches).
   **A different picture fault is present: blocky sunlight tiles** [M]. Square blocks (about 8-16 px at 960x540) of
   bright sun colour where rays off is in shade: the pillar's edge, the sink unit and the right wall (3825, 4450), the
   partition's shadow edge in steps, and **on the cellmate** (3450: blocks over body and legs, a dark band over the
   face). Absent rays off at the matched view. Present with pipelines made (7 made, Resolve dropped 0) and faults
   under the budget (8,953 of 12,288 held, 7-9 pages a frame without copy at 04:48), so by the lead's rule it is
   **named a picture fault of the software path**; nothing is to be built on it before it is explained. rt-s1a's
   dorm frame 2500 showed no blocks at that place (by eye); not separated whether s2a's switches or the time of day
   (the title's clock) changed that. Suspects, not tested [I]: W3 (wave64 programs whose lanes 32-63 read the low
   half's mask bits, 69835e0 not in `rays`, gives half-tile blocks), stale or overlapping structures (W4, below),
   reads past the directory (the `0x1fffff0000` lines).
3. **BVH trace and the fault budget** [M].
   - Stale copies (copies of dynamic structures made before their asked compacted size reached title memory):
     frame 2,376: 91 of 21,292 (0.43 %) against s1a's 74 of 16,076 at 2,320 (0.46 %); end (16,776): 1,394 of
     167,417 (0.83 %), flat after ~15,000. **No measurable reduction with BARRIER and SLOT_COPY_LATE together.**
     Not separable in one run: whether either one alone helps (and the other undoes it) or both do nothing for
     this count. 96 % of copies are of structures never seen asked (160,729), which the count does not cover.
   - Barriers: 352 a frame on average (one per builder dispatch); late copies out of size slots 3.8 a frame.
   - **Fault budget: full at 04:54:11 (12,288 pages = 768 MiB) and 0 given back in the whole run.** Cause [D]:
     `take_faults` admits a page only while `fault_held.live.len() < limit`, and `Faulted::retire` gives pages back
     only while more than `limit` are held, so it never runs: the budget is a cap with no recycling (d102c0a). After
     it filled, pages with no copy went from 7-9 to 27-30 a frame. Fix to write (not done, the lead's scope): retire
     down to `limit - FAULTS` before admitting at the budget. In-place pages given for faults: 0.
4. **Leaf census (W10)**: `leafcensus.py rays-dumps\s2a` (21 arenas, 19,141 pages, 1.4 GB): 852 bottom levels,
   all rehydrated statics, 0 built ones (the dump holds our arenas only, not the in-place arena), 1.58 M
   triangles, 99.83 % "bad" (76 % outside the bounds, 69 % an edge past the diagonal, 24 % no area). **Not a verdict
   on the builder: the census's decode does not match these structures** [D+M]: at header dword 13's offset
   (`python -I tools\rt\peek.py <dump> 3`, RT2's look at headers and first leaves) the 64-byte records are NaN fill, zeros and small integers, not five-vertex triangle
   nodes; and it takes a second triangle from bit 7 of byte 48 (vertex 4's x), while our node test (`bvh.rs`) reads
   one id byte per triangle at byte 60. To answer "is the builder's output sound?" the census must find leaves by
   walking from the root through box nodes and child pointers (kinds 0-3) as `bvh.rs` does, and the dump must also
   cover in-place pages for the built (dynamic) levels. Prometheus's 21 % [T] stays unchecked against ours.
5. **Commit** (`tools\rt\commit-rt-s2a-prison.csv`) [M]: 17.7 GB at the game's start (11.5 idle before), peak
   56.3 of 111.9 GB (50.3 %), so at least 55.6 GB left throughout; game private bytes peak 37.0 GB. No rays-off
   pair with the same logger, so the run's own addition is not separated.

| `rt-s3a-prison` 03:44-03:57 (log UTC 08:44-08:57; RT2) | rays-6 (e254fa1) | stage 2c (`run-s3a.set`: s2a's switches + `VICTORY_BVH_COUNT32=1` + the lane-bit fix (default on) + `VICTORY_FAULT_FAR=1` + the budget fix; 33 captures; no dump), cache rt-3 warmed (3,846) | [M] complete, 30 fps scored, game exit 0; 0 ERROR / device removed / panic / left out hook. Pending 0 at 27 s; made 45 (made or answered by the driver's cache), loaded 1,724, blobs 2,017; Resolve dropped max 1.6. Pages with no copy median 27.3, **max 62.7** (s2a 1,291); faults in all 3,327 (s2a 12,300); pages held 15,037 (s2a 27,726). Reading below |

### rt-s3a-prison, read (RT2, 2026-12-02 04:00; times below are the log's UTC)
- **Blocky sunlight tiles: GONE** [M] on the views that match s2a's. s3a started fast, so s2a's dorm frame numbers
  fell in the window cutscene (3375-4500); the dorm is at s3a 5000-6400. s3a 5400 = s2a 3825 = rays-off 4450
  (pillar, partition, sink unit and wall at 2x: no blocks; close to rays-off, a little cooler on blue paint, one small
  stepped edge left on the partition's shadow beside the mirror). s3a 6200 = s2a 4450 (guard in the door): no blocks
  on the pillar, sink or guard. The cellmate moment was not captured (it fell between 4500 and 5000).
  Corridor (7400) and hall (8200): no blocks or streaks; the hall view has no matching rays-off frame (the near
  figures are dark silhouettes; not judged). Not separated which change removed the blocks [I]: the lane-bit fix or
  COUNT32 (the far note changes only a note's value; the budget never filled). A one-switch run each (own warmed
  cache, both are translation switches) would separate them.
- **What reads past the directory** [M]: 16,415 far notes by the end, 85 distinct addresses in the 10-s lines' top
  lists, all between 256 GiB and 1 TiB (0x40_0000_0000 most often, 0x40_0004_0000, 0x9f_d000_0000, 0x59_3800_0000,
  0xa0_0000_0000, ...), none near the title's memory (Series S: 4-48 GiB): garbage pointers. Almost all from the one
  program with tag byte 98: **compute 5e68767498c57eb6** (no name in its container, 25 user-data dwords, first bound
  at frame 1150, the frame "the ray-tracing structure builder runs" was logged: **a builder stage** [I]; it runs at
  the start and from ~08:50 on, frames not captured). In 08:50-08:51 also tag byte a7 (pages 0x47_bd4b_0000 -
  0x49_0971_0000, up to x52): `CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar` or the unnamed
  190fbf0ebe040169 (both carry that byte). Next step (not done): which builder stage 5e687674 is and which of its
  pointers is garbage (its inputs: a stale structure or instance description, W4).
- **Budget**: **not exercised**: at most 3,322 of 12,288 pages held, so nothing had to be given back; the fix is
  unverified in a run. Pages with no copy stayed at 10-63 a frame to the end (s2a rose to 27-30 and bursts of 1,291
  after its budget filled).
- **Pacing after warm-up** [M] (60-s windows): 0-120 s 55 frames over 100 ms (start, builder starting at 08:46);
  120-360 s median 33.3-37.5 ms (180-240 s, frames 4,762-6,331, cutscene into the dorm: 65 % over 35 ms), 0-3
  frames over 100 ms a minute; **360-720 s median 33.3, p99 51-53 ms, ~5 % over 35 ms, 0 over 100 ms**. Whole
  scored run: median 33.3, p99 68.5, p99.9 171, over 35 ms 20.0 %, over 50 ms 5.6 %, 53 frames over 100 ms
  (s2a: p99 159.5, 38.7 %, 16.4 %, 359). Not a timing run (33 captures, 2 hitches on capture frames; one run).
- BVH trace: stale copies 32 of 17,427 at frame 2,350 (0.18 %; s2a 0.43 %), 221 of 33,394 at 4,150 (0.66 %; s2a
  1.12 %), 1,909 of 216,751 at the end (0.88 %): lower early, about the same later. Barriers 346 a frame.
- Commit (`commit-rt-s3a-prison.csv`): 21.6 GB at the start, peak 57.3 of 111.9 GB (51 %); game private peak 33.3 GB.

| `rt-cost-off-prison` 04:12-04:24 (log UTC 09:12-09:24) | rays-6 | cost pair OFF: s3a's translation set without the builder and `PROBE_RAYS=0` (profile's `PROBE_RAYS=1`), no FAULT_FAR / BVH_TRACE / captures / dump, cache rt-5 warmed (3,848) | [M] complete, 30 fps, exit 0; Resolve left out by name as the default does (~3,000 indirect dispatches a line dropped) |
| `rt-cost-on-prison` 04:24-04:37 (log UTC 09:24-09:37), right after | rays-6 | cost pair ON: s3a's set (builder, `PROBE_RAYS=0`, COUNT32, lane bit, BARRIER, SLOT_COPY_LATE, RT_FAULT_MB=768), no FAULT_FAR / BVH_TRACE / captures / dump, cache rt-4 warmed (3,848) | [M] complete, 30 fps, exit 0; 0 ERROR / device removed / panic / left out hook; Resolve dropped 0; pages with no copy median 21.6, max 51.8; faults in all 3,278 |

### Cost pair rt-cost-off / rt-cost-on (RT2, 2026-12-02 04:40)
Quiet prefix `rt-cost` (the lead's), my sampler copy (`tools\rt\sampler.ps1`) beside both: only a python process
that was already running before this session (pid 3032, not ours) beside the game, the same in both arms.
Both arms cut at the same seconds, **103-701 s after each arm's first present** (60 s after the ON arm's builder
start and both arms' pending 0), `tools\rt\cost.py`; meters from the 1-s lines in the same windows (the study's
`rtwin.py win`).

| | OFF | ON | |
|---|---|---|---|
| frames | 17,739 | 17,587 | |
| median / mean | 33.3 / 33.7 ms | 33.3 / 34.0 ms | the title's 30 fps cap: the median cannot show a cost |
| p95 / p99 / longest | 39.7 / 58.4 / 148 ms | 47.1 / 58.9 / 243 ms | |
| over 35 / 50 / 100 ms | 7.3 / 2.75 / 0.11 % (20) | 15.3 / 3.85 / 0.06 % (11) | |
| card busy (meter) | 61.7 % (idle 13.0 ms a frame) | 83.2 % (idle 5.8 ms) | about +7.5 ms of card a frame [I: busy x frame] |
| submit thread a frame | asking 3.3, lists' steps 11.9 (refreshes 5.0, card copies 2.3), sending 1.6, waits 0.2, stood for the card 0.1 ms | 2.8, 12.0 (4.8, 2.2), 1.4, 0.2, 0.3 ms | unchanged within 0.5 ms |
| by-address refresh steps | 19 a frame, 121 MB queued | 692, 8,032 MB queued | the submit thread's time does not show it |
| process user CPU | 301 ms/s | 291 ms/s | |
| commit peak / game private peak | 56.6 / 32.1 GB | 57.6 / 33.1 GB | of 111.9 GB: +1.0 GB |

By 100-s stretch (frames over 35 ms, OFF -> ON): 103-203 s 8.5 -> 20.7 %, **203-303 s 9.8 -> 37.5 %**, 303-403 s
5.1 -> 18.0 %, 403-503 s 2.6 -> 5.9 %, 503-603 s **14.2 -> 5.5 %**, 603-703 s 3.8 -> 5.2 %.

What one pair shows [M]: at the title's 30 fps cap, rays on (W1-W3 + stage 2 switches) cost **card time**, not
submit-thread time. The card goes from 62 % to 83 % busy, about 7.5 ms more a frame. Frames over 35 ms double
(7 -> 15 %), almost all in the dorm stretch (200-400 s); p99 is the same. Commit rises 1 GB.
What it cannot show:
- run-to-run noise: one run each, back to back, not interleaved. The OFF arm's own bad stretch at 503-603 s (14 %)
  shows that one stretch's difference can be noise. Readiness 6.3 asks for 2-3 pairs.
- the cost above the cap: the title caps at 30 fps, so how far below 33.3 ms each arm could go is unknown; card
  idle 5.8 ms a frame says how little room rays-on leaves here.
- which part of the card's 7.5 ms is the builder and which the walks or Resolve: no per-pass times.
- any other scene or Series X.
- The OFF arm is the profile's default (Resolve left out by name, node tests answer "empty"). It is rays off as a
  player gets it, not the same work minus rays.

## 7. Not verified
- Everything in sections 3-4 marked [I] or [T]; W1's code has unit tests only (`wcinplace::tests`) until a run.
