# Textures told, not discovered (engineer T, 2026-11-30)

## HAND-OVER (engineer T7, 02 Dec ~02:30: the lane is PARKED until the lead decides) - read this, then 5.4

- **State:** branch `tex-told`, worktree clean at **4436805** (ed3fc16 the fix; 58d520b, 4436805 diagnostics only),
  nothing pushed, nothing queued or running. Builds:
  - textold-11 = ed3fc16, the fix, run as `tx-fix1-s-city`;
  - textold-12 = 58d520b, never run;
  - textold-13 = 4436805, run as `tx-wx1-s-city`.
- **The lane's result so far:** `VICTORY_TEX_TOLD=1` from the start in the city is clean with ed3fc16 (same-bytes
  looks over memory shown at another address go to the digest): checks clean, wrong answers 0, audit STALE 0, shirt
  print right (`tx-fix1` frame 4000 = `tx-pic`'s view). Cost: 21 looks / 3.1 MiB a frame back on the digest (the
  tells answer none of them in the city). **The timing A/B is not done.**
- **The writer, not decided:** the pages that change untold are in the ledger's told **views** (the title's
  streaming CPU/GPU views, `VICTORY_TOLD_VIEWS=1` via the umbrella): journal-fed and never guarded, so "no guard
  fault" never covered them. Writer = the card, or a title CPU store of texel bytes that the views' promise (static
  RE, one window) says does not exist. Details, code lines and the recommendation: end of 5.4.
- **Lead's decision (02 Dec):** the digest fallback (ed3fc16) is the lane's result. Last step: **`tx-ab3-s-city`**
  queued ~02:45 = `tx-ab2-s-city`'s exact switches (`VICTORY_TEX_TOLD=1;VICTORY_TEX_TOLD_RECORD=phase;VICTORY_AB=20,
  VICTORY_TEX_TOLD;VICTORY_REFCLASS=1;VICTORY_CRIT_TRACE=...\serial-traces\tx-ab3-s-city.bin` + its capture frames)
  on textold-11, 600 s; read with CC's warm rule (`cc\warmfit.py`, `warm_tx.py`, `phase_lines.py`,
  `crit_refclass.py`). **Done (5.4, stage 5):** the textures class keeps its gain with the fallback (submitting
  thread -0.93 against `tx-ab2`'s -0.90; thread-ms -5.55 against -5.93). The frame is not resolved: -0.04 (0.40)
  against -1.16 (0.31), because 17 of 28 warm phases sat at the 30 fps pacing in this replay; off-pacing pairs
  -1.33 (0.55) against -0.62 (0.43). The path-ms class is not computed (analysis cancelled). **Lane parked.**
- (Before the decision) **Waiting for the lead:** keep the fallback and time it (my recommendation), take texture pages out of the views
  (the guard cost, see 5.4), or (a) name the code (better done by the views class's owner). Prison, open world,
  Series X and the ERROR-line question (item 5) also wait.
- Scripts: `fault-sites\tools\tx-build-new.sh <folder>` (only through safe-build.ps1) and
  `fault-sites\tools\tx-check-run.ps1 <label>`.

## HAND-OVER (engineer T7, T6's successor, from 01 Dec ~23:45; superseded by the one above)

- **T7 took the lane after the restart.** Worktree clean at 2cf01cf. Scripts now kept in `fault-sites\tools\`:
  `tx-build-new.sh <folder>` (T6's build9.sh: diag build into a NEW folder, refuses an existing one; run only through
  `safe-build.ps1`; logs in `tools\tx-build-logs\`) and `tx-check-run.ps1 <label>` (T6's check-run.ps1).
- **`tx-aud-s-city` done** (5.4): checks clean, ERROR 0; 3 textures answered wrongly (all in pages shown at three
  addresses), changed through another view with **no tell and no guard fault** (not the title's CPU); the shirt print
  right in all 9 warm frames (so those 3 are not the shirt). **Fix: ed3fc16** (same-bytes look over memory shown at
  another address left to the digest), built into **textold-11** (00:11, sha256 45beade6...). **`tx-fix1-s-city`
  done (5.4): all checks clean, ERROR 0, wrong answers 0, audit STALE 0; shirt print right (frame 4000 matches
  `tx-pic`'s view: grey there, print here); cost 21.1 looks / 3.13 MiB a frame back on the digest (in the city the
  tells now answer none of the same-bytes looks).** Stopped there by the lead's narrowed scope; nothing in flight.
- **Stage 3 (`tx-wx1-s-city`, textold-13 @4436805, 5.4 end):** the texture's own address and the CPU view of the
  watched page are **ledger-exempt and were never guarded** (0/16 read-only, also with my exempt arming); only the
  third view was guarded. Card vs the title's CPU through an exempt view: **not decided**. Checks clean; nothing in
  flight.
- **Stage 2 (code read of DirectStorage, 5.4 end):** no untold DirectStorage path. Correction: "no guard fault" does
  not rule out the title's CPU if the CPU view is ledger-exempt (exempt memory is never guarded); not checked. No
  build, no run.
- **Stage 3 (lead's go-ahead: card or the title's CPU through an exempt view):** commit 58d520b (built textold-12,
  never run: with ed3fc16's fallback on, no wrong answer is made, so no page got watched) + the next commit (the
  audit names and watches a page whose look the digest decided but the tells ALONE would have answered "same")
  -> **textold-13**. Diagnostic only: per watched address, `ledger::untracked` and the 4 KiB pages Windows has
  read-only (VirtualQuery), at the watch and on every CHANGED line; `VICTORY_TEX_TOLD_WATCH_EXEMPT=1` guards exempt
  addresses of watched pages too (`watch::guard_watched`). Run `tx-wx1-s-city`: `tx-fix1`'s switches +
  `VICTORY_TEX_TOLD_WATCH_EXEMPT=1`, textold-13 (commit 4436805).
- **`tx-wx1-s-city` result [M]:** complete, exit 0; left out hook 0; told stale 0/148, THE BUG 0/148, net FOUND 0,
  audit STALE 0, wrong answers that decided anything 0 (the fallback decided). 1 ERROR line: the wc arena's
  time-budget line during load-in (06:32:50, "OVER IT 3 lines in a row"), the kind `tx-v4` had 5 of; not this lane's
  change (item 5, waiting for the lead). One page watched (frame 7995): texture serial 115113 at 0x69d54c000,
  256x256 RGBA8, 7 levels, the same class; the tells ALONE would have said "same" (3 named lines).
  **The guard state of its three addresses:**
  `0x69d590000` (the texture's own address): **EXEMPT by the ledger** (its whole 64 KiB page), read-only 0/16
  before and after the arming; `0x9dc260000`: tracked, read-only 16/16 after the arming and still 16/16 at every
  change (so no store went through it); `0x29d590000` (CPU view): **EXEMPT**, 0/16 before and after.
  `VICTORY_TEX_TOLD_WATCH_EXEMPT=1` did not arm the exempt addresses (`watch::guard` declines them: 0/16).
  **So T6's and my "no guard fault" never covered 2 of the 3 views: the title's CPU through the exempt views is
  not ruled out, and neither is the card. Not decided.** 4 changes in the watch: one (+0x0, frames 8088-8106) with
  no tell since the watch began; three with a fresh DirectStorage tell through the CPU view. Also 2 "held bytes
  changed between read and upload with NO TELL" at load-in (0x5119a8000, 0x5119a0000, 4 KiB each, pages shown at
  three addresses): the same class.
- Pictures (sheet at half size): the shirt print right in 8 of 9 (12000: hidden behind a fence). Black shapes on
  the road at 9000 and 11000, seen at half size only (not cropped; the markers' older fault, not chased).
- **Next (needs the lead's word):** to name the code, a store through an exempt view must fault: arm read-only
  protection on the watched pages' exempt addresses directly (outside `watch::guard`, with the fault handler
  taught to open and name them), which changes how exempt memory is handled for those few pages; or find which
  exempt class covers them (`ledger::untracked`: pool, D/E, descriptors, told memory) and why streaming-pool
  texture pages are in it. Nothing built or queued.

**Stage 4 (lead: item (b) as a code read; no build, no run) [D unless marked]:**
- **The class:** the ledger's told **views** (crates\victory-gpu\src\ledger\told.rs: `VIEW_CPU`/`VIEW_GPU` 56-57,
  class "views" 71-75), the title's **streaming CPU and GPU views** (its globals +0x9e1dac0/+0x9e1dac8/+0x9e1dad0,
  told.rs 14-15; registered at 381-382). In the runs the CPU view is 0x1_0000_0000 + 16 GiB [M: "views store stubs
  mark from now on start=0x100000000 len=0x400000000"] and the GPU view lies 16 GiB above it (told.rs 4048-4051):
  0x29d590000 (CPU) and 0x69d590000 (GPU, the texture's address) are the same page in the two views. The third
  address (0x9dc260000) is outside both and stays tracked. `ledger::untracked` (ledger.rs 597-612) reaches it
  through `told::fed_meeting` (told.rs 2945).
- **Since when and why:** round 15, `VICTORY_TOLD_VIEWS=1`. The umbrella `VICTORY_NATIVE_UPLOADS=1` (in every run's
  base set) turns it on (ledger.rs 364-368). It goes on at a drain once the pool's mode is 1, both views are
  registered, and H-V1, the Bink flush and all three store stubs are hooked (`decide_views`, told.rs 4090-4136) [M:
  "on now true" from the first line of `tx-aud`]. Why: the CPU-view alias guards took ~340 title faults a frame of
  metadata stores (refcounts, flags, placement: `re-view-writers.md` section 3c item 3; `copy-cost-anatomy.md`:
  2.60 -> 0.08 ms). From then on the views are journal-fed, "neither guarded nor asked" (told.rs 3979-3985;
  watch.rs 1437-1452: `writes_since` answers exempt memory from the journal and arms no guard).
- **What it promises (who tells):** every GPU-relevant write into the views is told by:
  - ours: DirectStorage and file reads, landings, mappings;
  - the Bink plane flush 0x14532f140 and the buffer unlock 0x144e8abe0;
  - the three instance-record store stubs (their bitmaps told at each drain: `views_bits_drain`, told.rs 4173-4207);
  - hooked allocations and copies (`hooked_elsewhere`, told.rs 4023-4032);
  - the memcpy/memmove/memset imports.

  All of these reach textold through `told::tell` (told.rs 620-628) or `pagekinds::ours`. The basis is static RE
  plus one measured window (`re-view-writers.md` section 0 item 3, section 4): every title CPU store found was
  metadata in VIRTUAL slots, "untold GPU-relevant title writes: 0", with **6.5 untold blocks a frame of "rest"
  writers left unnamed** (its open points, line 217). A rolling digest net checks the promise
  (`VICTORY_TOLD_VIEWS_NET_KB`, 1 MiB a frame) only over blocks with an H-V1 physical slot [M, `tx-aud`: 16.5
  blocks a frame looked at, 196 a frame passed over without a physical slot, **finds 0** in 143 lines].
- **Is a title CPU store there outside the hooked imports possible by that promise?** Yes, by design: refcount,
  flag and placement stores into virtual slots are expected and are not told. A title store into texel bytes
  (physical slots) is excluded only by the RE's reading and one window's measurement, not by any check that covers
  textures: the net looks at classed blocks only, and the "rest" writers were never named. So the untold changes
  of texture pages in the views are **either a GPU-relevant title store the RE did not see (the city save is newer
  than that window) or the card**. The told check of bound buffers (stale 0 in every run) argues that buffers in
  the views are not hit [M]; it says nothing about textures.
- **Recommendation: keep the digest fallback (ed3fc16) as the lane's result and time it** with one city A/B (=1 +
  fallback against off). Reasons:
  - It is correct whoever writes: checks clean, wrong answers 0, shirt right in `tx-fix1` and `tx-wx1`.
  - Its cost is bounded and measured: 21 looks / 3.1 MiB a frame back on the digest.
  - The refresh path's pass-overs, where the gain was, stay on the tells; audit STALE 0 in 3 runs.

  **Taking texture pages out of the views class** would bring the views' guards back on those pages. The views'
  small-chunk pages mix virtual and physical slots ("every small-chunk page is mapped both views when its first slot
  is taken", `re-view-writers.md` 42-43), so a 64 KiB guard would take the metadata stores' faults again: up to the
  ~340 a frame that round 15 removed, scaled by the share of view pages under textures. Not measured [I]. Only a
  4 KiB guard of H-V1 physical slots avoids that, and that is new code in the views class, not this lane's.
  **(a)** (arm read-only on the watched exempt addresses and name the code) is worth one run **for the views class**
  rather than for textures: if it names a title store of texel bytes, the views' promise is broken for physical
  slots and its owner should know. I would hand (a) to whoever owns `VICTORY_TOLD_VIEWS`, not do it in this lane.

**Stage 5: the time of the lane's result, `tx-ab3-s-city` (textold-11 = ed3fc16, `tx-ab2-s-city`'s exact switches,
city S, 600 s, 02:00-02:15 local; complete, exit 0) [M]:** read as `tx-ab2` is, CC's warm rule (`cc\warmfit.py
--made-max 5`; `phase_lines.py --skip` at the warm start: tx-ab2 283 s from phase 13, tx-ab3 158 s from phase 7).

| per frame, warm phases, on - off (se) | `tx-ab2-s-city` (textold-5, `=1` without the fallback) | `tx-ab3-s-city` (textold-11, `=1` with the fallback) |
|---|---|---|
| whole run (the replay drifts) | 23.6 fps / 42.3 ms | 28.75 fps / 34.8 ms |
| warm phases kept, off / on | 11 / 11 | 14 / 14, **17 of the 28 at the title's 33.3 ms pacing** (phase 13, 19-34; 2.8-5.1k draws) |
| **frame, draw-corrected paired** (warmfit) | **-1.16 (0.31)**, 9 of 10 faster | **-0.04 (0.40)**, 5 of 13 |
| frame, the same, only pairs whose on phase and both off neighbours are above 34 ms (my filter, same method) | -0.62 (0.43), n 5, 4 faster | -1.33 (0.55), n 5, 4 faster |
| **textures class, thread-ms** (meter, the refresh front) | 8.17 -> 2.15: **-5.93 (0.26)** | 7.34 -> 1.79: **-5.55 (0.15)** |
| **textures class on the submitting thread** (meter) | 1.23 -> 0.32: **-0.90 (0.03)** | 1.20 -> 0.27: **-0.93 (0.02)** |
| texture refresh thread-ms | -5.60 (0.28) | -4.98 (0.16) |
| same-bytes looks digested, MiB (on arm) | 2.55 | 2.97 |

- **What the fallback left of the gain:** on the textures class, all of it on the submitting thread (-0.93 against
  -0.90), and ~94 % in thread time (-5.55 against -5.93; the ~0.4 thread-ms a frame given back is the extra digest,
  0.4 MiB a frame more on the on arm).
- **The frame is not resolved by this run:** the replay drifted, and 17 of its 28 warm phases sat at the title's
  30 fps pacing, where no gain can show. The pairs off the pacing agree with `tx-ab2` in sign and size within their
  error (-1.33 (0.55) against -0.62 (0.43), n 5 each).
- **Not done:** the textures class in ms of path (`crit_refclass.py` on the traces). The analysis waited behind
  timing tests in safe-build and I cancelled it (scope). The traces are kept: `serial-traces\tx-ab3-s-city.bin`
  (3.9 GB) and `tx-ab2-s-city.bin` (3.6 GB); deleting them is the lead's call. Command when wanted, through
  safe-build: `python crit_refclass.py <label> --skip <283|158> --bits <0|1> --frames 600`. Prison / open world and the ERROR-line question wait for the lead (scope narrowed).

## HAND-OVER (engineer T6, 01 Dec 23:25, before the owner's PC restart at ~23:30) - read this first, then 5.3

- **Found [M, `tx-v4-s-city`]:** the tells' same-bytes answer (`texture::unchanged` -> `textold::held_same`) was wrong
  4 times, all ONE texture: 0x768626000, 0x2b000 bytes, 512x512 BC1 (f71), 8 levels, serial 113940. Only its 64 KiB
  page 0x768640000 changed, again and again (every 1-500 frames), with **no tell at any of the page's three addresses**
  (0x768640000, 0xa49620000, 0x368640000: a streaming-pool page) and no guard fault (nothing guards a read-once
  texture). Candidates (b) and (c) of 5.2 are ruled out (code reading + `held_same_extent=true`). So it is (a): a writer
  no tell names, writing through another view of the page. **Not yet known: who writes it, and whether this texture is
  the shirt** (no wrong answer at the load in `tx-v4`; `tx-v3`'s first one was at the load).
- **Built:** textold-9 (9c257f2: the named WARN with pieces, stamps, other views, faulting code; verify also checks the
  bake delta's look (0 wrong) and re-reads held bytes at the note (0 untold)). textold-10 (2cf01cf: + the watched pages
  and `VICTORY_TEX_TOLD_AUDIT=1`, see 5.3; built, **never run**). Branch `tex-told`, worktree clean, nothing pushed.
- **Runs:** `tx-v4-s-city` done (5.3). `tx-aud-s-city` was queued and **withdrawn by me at 23:22 before it started**
  (the restart); nothing of mine is in flight. Re-queue it exactly:
  `powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tx-queue.ps1 tx-aud-s-city 600 textold-10 city s "VICTORY_TEX_TOLD=1;VICTORY_TEX_TOLD_AUDIT=1;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-tx-aud-s-city;VICTORY_CAPTURE_FRAMES=4000,5000,6000,7000,8000,9000,10000,11000,12000"`
  (tx-queue.ps1 = run.ps1 with the base set + `VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1`, exactly `tx-v3`/`tx-pic`'s.)
  Checks of a finished run: `<scratchpad>\t6\check-run.ps1 <label>` (scratchpad may be gone after the restart: it greps
  result.json, "left out hook", ERROR lines, "stale ranges", "THE BUG, 0 is the goal", net FOUND, UNTOLD, the new counters
  and WARN lines; easy to rewrite).
- **Next, and why:** (1) run `tx-aud-s-city`: `=1` decides as in `tx-pic` (the shirt should fail), and the audit names
  every texture whose host copy is stale (shape, address, pieces) plus, for a page a wrong answer names, the title code
  that writes it (guard fault) or "changed with no fault and no tell". That ties the shirt to a texture and names the
  writer. (2) Fix by what it shows: if the title's CPU writes the page (faults named), tell it by the guard, the
  hardware's tell: arm the guard over a read-once texture's pages before its read (keep the asking number with the held
  generation) and have `held_same` answer "the same" only if no tell AND the guard's journal shows no write since that
  asking (`watch::writes(at, at+len, true)`; VIEW_GUARD guards every view of the page). If no fault and no tell: an
  untold writer of ours/the kernel; find it from the watched page's tell log. Only if it cannot be told: `held_same`
  answers `None` (the digest decides, ~20 looks / 2.9 MiB a frame in the city) for memory any page of which the title
  shows at another address (`inplace::shown_twice`). (3) Verify run of the fix (wrong answers must be 0), then `=1` from
  the start with captures, compared at full size with `tx-pic` / `r3-pic-s-city-off` on the shirt.
- **The black road markers are not this lane's** (lead + owner, 22:35): an older intermittent fault, seen without
  textures told. See 5.1's correction and 5.3 for the frames where I saw them.

**Status: in progress.** Sections are filled in as runs finish; "pending" marks what is not done yet.

Branch `tex-told` (worktree `candidate-5080-textold`, from `integrate` ddf54e6). Not pushed. Builds (diag,
`--features diagnostics`) in `textold-N\`. Runs `tx-*`. Tags: **[M]** measured (run named), **[I]** inferred,
**[D]** read in the source / static. Every frame-time number is the **diagnostics build at a 960x540 window**.

## 0. Answer

1. **Who writes texture memory [M + D].** Outside the in-place arena every texture the game samples from title memory
   is in view memory (0 in write-watched memory). In 17 minutes of verify play (S prison 7 min, S open world 10 + 7)
   **no texture changed after its first read**. The bytes read from title memory in gameplay are the first reads:
   heap-slot textures read once (16-17 a frame, 0.8 MiB, open world) whose pages were last written by **our own copies
   into title memory** (the title's copy commands we carry out at submission: 99.7 % of the bytes), kept-staging
   first reads (0.03 a frame), DirectStorage (the streamed levels' loads, 2.2-2.6 MiB a frame of all its
   destinations), mapping changes. The title's CPU, its memcpys and the card wrote no texture after its first read.
   Table: section 1.3.
2. **Told (built, `VICTORY_TEX_TOLD=verify|1`, commits 87348ba..d3e69f6).** Every writer we know of (our DirectStorage
   at completion, every writer of ours, the title's hooked writers, mapping changes) stamps a generation on the pages
   it wrote, at every address of those pages; a texture is read only when told since its last read: no guard asking,
   no turn/young/hot hash. Verify on both saves (and the same-bytes answers): **0 untold, 0 wrong**; the `1` safety
   net found 0 in every on phase of three A/Bs.
3. **Measured (textold-3, same-run A/B, 11-14 pairs a scene, diagnostics build, 960x540) [M]:** the textures class
   of "refreshes ahead of writes" falls from 2.16 / 2.82 / 2.24 ms of path to 0.30 / 0.45 / 0.36 (S prison / open world
   / city) and from 7.1 / 10.5 / 8.2 to 1.2 / 1.5 / 1.5 thread-ms a frame; the stage falls 2.61 / 2.55 / 2.44 ms (se
   0.06-0.28); the submitting thread on the path 5.97 / 3.01 / 3.80 ms. **Frame on warm phases only (CC's rule,
   section 4.4): prison 0 (held at the title's 30 fps pacing; -0.27, se 0.42), open world -0.96 ms (se 0.25, 8 of 9
   faster, draw-corrected; -1.46, se 0.35, calls-corrected), city -1.62 ms (se 0.39, 13 of 14; -0.96, se 0.39,
   calls-corrected).** The first fits, which included the cold phases, gave -1.33 for OW and -1.76 for the city.
   In the open world ~1.8 ms of the path's gain comes back as card and translation waits. Nothing reappears in other
   classes. The tells' own cost (2.5-3.8 thread-ms a frame, mostly the title's threads) is in both arms: section 7.
4. **Pictures and checks: FAIL with the switch on from the start (section 5.1).** In `tx-pic-s-city` the checks pass,
   but the player's floral shirt print is missing in 11 of 11 warm frames, and black blobs sit at the road's pavement
   markers in 7 of 11 (the markers turned out to be an older intermittent fault, seen without textures told too: 5.1's
   correction; the shirt is this lane's). The A/B's on phases looked right only because each off phase's discovery repaired the stale
   texture. An untold writer of the city save; `tx-v3-s-city` (verify from the start) names it. **Not for
   integrate.**
5. **What stays discovered:** first reads, write-watched textures (none seen), movie planes, the arena's own tells
   (section 6). **DirectStorage into card memory (item 4):** section 8, analysis only.

### State at the PC's reboot (2026-11-30 23:10)

Done: the writer census and verify mode built (87348ba, 42d366a), verify runs on S prison (`tx-v1-s-prison`, 420 s)
and S open world (`tx-v1-s-ow`, 600 s): **0 textures changed after their first read, 0 untold, on both saves**
(section 1.2). Committed but **not built** (008109a, WIP): tells answer the uploads' same-bytes looks and the bake
delta's look with `1`; the tell path's census counters per thread (the measured ~4.3 thread-ms of tells is mostly
contended shared counters of the census itself [I]). Not done: the `1` A/Bs, pictures, checks, Series X.

**Queued when the PC was rebooted:** nothing of mine was queued or in the game (`tx-v1-s-ow` finished 23:09; the
textold-3 build was waiting for the slot and was stopped before it started). Next, in order, after a build of 008109a
+ the once-texture census (`textold-3`, its first run is cold):
1. `powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tx-queue.ps1 tx-v2-s-ow 420 textold-3 ow s "VICTORY_TEX_TOLD=verify"` (warm-up + second open-world verify: once textures, the same-bytes answers, the tells' cost)
2. `... tx-queue.ps1 tx-ab1-s-prison 420 textold-3 prison s "VICTORY_TEX_TOLD=1;VICTORY_AB=20,VICTORY_TEX_TOLD;VICTORY_REFCLASS=1;VICTORY_CRIT_TRACE=E:/crash/victory-scarlett-5080-runs/serial-traces/tx-ab1-s-prison.bin"`
3. `... tx-queue.ps1 tx-ab1-s-ow 420 textold-3 ow s "VICTORY_TEX_TOLD=1;VICTORY_AB=20,VICTORY_TEX_TOLD;VICTORY_REFCLASS=1;VICTORY_CRIT_TRACE=E:/crash/victory-scarlett-5080-runs/serial-traces/tx-ab1-s-ow.bin"`
4. pictures + checks, `VICTORY_TEX_TOLD=1;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1` + captures, prison and open world.

## 1. Who writes texture memory (the writer table)

### 1.1 What the code and the static analysis say [D]

- **Where textures live.** A title texture's bytes are read from `[memory, memory + read)` of its title address
  (`texture::Staging`). With the wc arena in place (`VICTORY_WC_INPLACE=1`) the ~95 textures in the arena are
  already told (round 28B, `VICTORY_WC_TEXTURE_TELLS`: per-64 KiB generations, a 64-frame net). Everything else is
  **view memory**: the streaming GPU view (0x5_xxxx_xxxx on S) and other physical-page views, which have no write
  watch and are **guarded** (a title write faults once; `watch::writes(.., true)`), plus a hash every eighth frame by
  address ("its turn"), at every check for a texture's first 64 frames ("young") and for 64 frames after the hash
  found a change the guard did not see ("hot"). R2's census: every guard-flagged hash found a change; the unflagged
  ones (13-51 MiB a frame) found none in 64 windows.
- **Streamed texture levels** (the bulk): the title's level streamer requests each level with DirectStorage into
  pool pages it maps at the level's GPU-view address (F10/F11; request 0x1401941b0, finish 0x1443c4bf0 swaps the
  object to the new level, a new address per level). Analyst 10's F24: these pages are **GPU-only by the title's own
  page table** (0x1471bfb08 bit 62 clear): no title CPU code writes them; only DirectStorage does. Our DirectStorage
  (`victory_hle::modules::dstorage`) does the zlib/BCPack decoding itself and writes the destination through its own
  section view (`xmem::page_window` / `write_physical`), then `xmem::pages_written` tells every title address that
  shows the bytes (`shown_at`, byte-exact) **before** the status entry the title polls is written.
- **The title's CPU writers of textures** [D, static]: CPU-locked textures go through the inner lock 0x145121690's
  texture case (`u16[ver+0x10]&0x1f80 == 0x980`: XG layout 0x145121980, then `Map`); movie planes (Bink,
  0x14442f760, five planes, unlocked at once; Bink writes until `BinkDoFrameAsyncWait` returns). On this config the
  inner-lock hook is **not installed** (it is only with `VICTORY_LOCK_METER`, `VICTORY_KNOWN_WRITES` or copy-back
  censuses), so such writes are found only by the guards (a fault through the CPU view's alias guard).
- **The title's memcpy/memmove/memset**: hooked at its imports, told after the bytes (`victory_ledger_copied`), but
  the stub filters the destination to the ledger's exempt/wide bounds, so a copy into texture memory would be told
  only if it falls in them.
- **The card**: render targets and bakes are host-written; they reach title memory only by our landings
  (`watch::landing` before, `knownwrites::landed` after); K's `VICTORY_UPLOAD_AFTER_COPY` keeps them from being
  uploaded from title memory over the card's bytes.

### 1.2 Measured census

**S prison, `tx-v1-s-prison`** (textold-1, full S + `VICTORY_TEX_TOLD=verify`, 420 s, complete, cold first run of
the folder; 418 one-second windows of gameplay after 120 s; tool `fault-sites\tools\told_lines.py`) [M]:

| per frame (gameplay, after 120 s) | |
|---|---|
| texture refreshes looked at (outside the in-place arena) | **162.7**, all in view memory (0 write-watched, 0 movie planes) |
| of them: guard asked, said unwritten, not its turn -> passed | 142.2 |
| hashed because it was its turn, young or hot (the guard saw no write) | **20.5 (13.7 MiB)** |
| hashed because the guard saw a write | 0.000 (0.042 over the whole run with the load) |
| **found changed** (after the texture's first read) | **0.000** (and 0 over the whole run, the load included) |
| UNTOLD changes | 0 in 514 windows (trivially: nothing changed) |
| first reads of new textures | 0.04 (0.75 over the whole run) |
| uploads' same-bytes looks (`texture::unchanged`, heap-slot textures) | 7.5 (1.35 MiB) |
| DirectStorage requests (all destinations) | 10.8 (0.75 MiB) |
| tells that met a texture leaf: title hooks / mapping / ours / DirectStorage | 113.9 (15.7 MiB) / 18.4 (1.1) / 6.5 (0.43) / 6.5 (0.43) |

**S open world, `tx-v1-s-ow`** (textold-2, full S + `VICTORY_TEX_TOLD=verify`, 600 s, complete, cold first run of
the folder: 20.2 fps / 49.5 ms whole-run average at 8,573 draws, diagnostics build, 960x540; 591 one-second windows of
gameplay after 120 s) [M]:

| per frame (gameplay, after 120 s) | |
|---|---|
| texture refreshes looked at (outside the in-place arena) | **236.8**, all in view memory |
| guard asked, said unwritten, not its turn -> passed | 205.8 |
| hashed for its turn, young or hot | **31.0 (22.4 MiB)** |
| hashed because the guard saw a write | 0.000 |
| **found changed** after the first read | **0.000** in 591 windows (10 minutes of open-world play) |
| UNTOLD | 0 in 591 windows |
| first reads (textures with a staging buffer) | 0.028; their pages' last writers: no tell 95 % of bytes, ours 4.5 %, DirectStorage (by count 0.021) |
| uploads' same-bytes looks (`texture::unchanged`: heap-slot textures read once) | **48.2 (2.7 MiB)** |
| DirectStorage requests (all destinations) | 33.3 (2.6 MiB) |
| tells that met a texture leaf: title hooks / mapping / ours / DirectStorage | 159 (15.9 MiB) / 70 (4.4) / 43 (4.3) / 30 (1.1) |
| tells in all (title hooks / before) | 26,775 / 10,924 |
| tells through a page shown twice; views looked up; stamped at another view | 988; 413; 132 |
| **the tells' own time** (one in 64 timed, includes the timer) | **~4.3 thread-ms**, mostly on the title's threads (its hooked memcpys): too much; see 7 |

**Reading (both saves) [M + I].** Outside the in-place arena, a texture's memory is **written once, before its first
read, and never again** in 10 minutes of open world and 7 of prison: the guard askings (142 / 206 a frame) and the
turn/young/hot hashes (20.5 / 31.0 a frame, 13.7 / 22.4 MiB) find nothing, every frame. The writer of the bytes is
therefore the writer of the *first* load. The census of first reads is thin because most new textures in the open
world are heap-slot textures read once (`Staging::once`), which this build did not count (the next build does; their
same-bytes looks, 48 a frame, are what the told path answers next, commit 008109a). The first reads it did count were
written mostly before their 1 GiB leaf existed (the table starts with the first texture in a region: "no tell").

**S open world again, `tx-v2-s-ow`** (textold-3, verify, 420 s, complete; 21.7 fps / 46.2 ms whole-run average at
8,413 draws; 416 gameplay windows) [M]: 251.9 looks, 220.7 guard askings and 31.2 hashes (22.6 MiB) a frame finding
nothing; changed 0, untold 0. **Read-once (heap-slot) textures** are counted now: **16.8 first reads a frame (0.82
MiB)**, whose pages' last writer was **our own copies in 99.7 % of the bytes** (`pagekinds::Ours::ListCopy` /
`OurCopy`: the title's copy commands that we carry out at submission, `watch::wrote`), DirectStorage 0.1 %, no tell
0.2 %. Their same-bytes looks (43.8 a frame, 2.3 MiB) were all answerable by the tells and agreed with the digest
every time (wrong 0). The tells' own time, sampled: 3.8 thread-ms a frame (with the timer's own cost in it, about 1 ms
[I]): see section 7.

### 1.3 The writer table (S, per frame of gameplay) [M; the "exact" column D]

| writer | texture bytes it puts there, per frame | textures | share of the texture bytes read from title memory | range and moment known exactly? |
|---|---|---|---|---|
| **our copies into title memory** (`pagekinds::Ours::ListCopy`/`OurCopy`: the title's copy commands we carry out on the CPU at submission, 19,935 a frame, 7.7 MB, in the same run's copy line; texture read-backs land in the in-place arena and are not in this count) [M for the class, I for which copies] | 0.81 MiB a frame (open world) | 16.3 read-once (heap-slot) textures a frame, re-read each time they are picked | **~99 %** of the bytes read from title memory in gameplay (open world) | yes: we do the copy; told after its bytes since 6f2fb12 (`copy_mapped`, `watch::wrote`); before them only in textold-1..3 (section 7) |
| **our DirectStorage** (page destinations, decode by our workers) | the first load of streamed levels; in gameplay ~0.0 MiB of the textures read (0.43 first reads a frame); 2.2-2.6 MiB a frame of all DirectStorage destinations | 0.4-0.5 | <1 % in gameplay; the bulk at loads | yes: at completion, every address that shows the bytes, before the status the title polls |
| mapping changes (pages mapped/unmapped under a texture) | 0 changed textures | - | 0 | yes (under the remap lock) |
| the title's CPU (decode/transcode, locked textures, movie planes) | **0** changed textures in 17 min | - | **0** | not told (no hook on the inner lock in this config); would be found only by the guard and the safety net |
| the title's memcpy/memmove/memset | 0 changed textures (160 tells a frame land beside textures, none on one) | - | 0 | yes where the import stub's range test admits the destination |
| the card (landings of shader writes) | 0 | - | 0 | yes (after: `knownwrites::landed`) |
| nobody after the first read | 220-230 guard askings + 31 hashes (22.6 MiB) a frame open world, 142 + 20.5 (13.7 MiB) prison | 252 / 163 looked at | - | - |

"No tell" first reads (0.2 % open world; most of the kept-staging first reads, which are few) are textures whose
pages were written before the table covered their 1 GiB region (it starts at the first texture made there), i.e.
at the save's load [I].

So in the prison **no texture outside the arena is ever written after its first read**: every texture byte is
written once (by its load) and read once. The guard askings (142 a frame) and the turn/young/hot hashes (20.5, 13.7
MiB a frame) find nothing, every frame. The title's hooked writers do write inside the same 1 GiB regions (buffers
beside the textures in the views), 114 tells a frame, none of them over a texture's pages that later read changed.

## 2. What was built (`VICTORY_TEX_TOLD`, commit 87348ba and on)

`crates\victory-gpu\src\textold.rs` (new), hooks in `texture.rs` (`Staging::refresh_timed`, `refresh_unlocked`,
`staging`, `unchanged`), `pagekinds.rs` (`ours`), `knownwrites.rs` (`landed`), `ledger.rs` (`told_src`),
`ledger\told.rs` (`tell`), `watch.rs` (guard handler: the faulting code, diagnostics), `inplace.rs`
(`try_pages_of`), `lib.rs` (`dstorage_wrote`, `dstorage_done`), victory-hle `xmem.rs` (`pages_written`),
`dstorage.rs` (`into_destination`, `execute`). Default off; `verify` and `1`; live in a `VICTORY_AB` list in
diagnostics builds (tells are recorded in every phase once the switch is set or named, so a phase change loses none).

**The tells (producers), all after the bytes are in:**

| who | where it tells | range | when |
|---|---|---|---|
| our DirectStorage, page destinations | `xmem::pages_written` -> `dstorage_wrote(at, n, all_views)` | every title address that shows the bytes (`shown_at`, byte-exact) | after the decode into our section view, inside `execute()`, before the status entry the title polls |
| our DirectStorage, address destinations | `dstorage::into_destination` | the destination, and the other addresses of its 64 KiB pages | as above |
| every writer of ours | `pagekinds::ours` (file reads at the kernel write's end, our copies and list copies, mapping changes under the remap lock, landings) and `knownwrites::landed` (a landing's bytes in) | the range, and the other addresses of its pages | after (a "before" note of a kernel read or landing is followed by the after one) |
| the title's hooked writers | `ledger::told_src` (memcpy/memmove/memset imports after the copy, flush helper, allocator hand-outs) and `ledger::told::tell` | as told | after (`AFTER`), or "before" (hand-outs, entry hooks: counted apart) |

A tell stamps `generation | source` on every 4 KiB page of the range in a two-level table (1 GiB leaves of one u64
a page, made only where a texture's staging buffer is made: a tell elsewhere costs one pointer load). A tell through
a 64 KiB page the title shows at other addresses too (`inplace::shown_twice`) is stamped at each of them
(`inplace::try_pages_of`; if the views' record is held for a change, the tell is queued and stamped before the next
look, which waits for it).

**The look (consumer).** At every refresh of a texture (not one read once alone, not the in-place arena's, which has
its own tells), `look` gives the newest stamp over its pages; the generation is loaded after the mapping is held and
before the bytes are read, and kept with the texture when they are (`Last::told_gen`): a stamp above it means a
write after that read.
- `verify`: discovery (write watch, guard, turn/young/hot hashes, the 30-frame partial shortcut) decides as before;
  where a tell says changed and discovery would not look, the hash is taken too. Every hash is judged: changed with
  no tell since the last read (UNTOLD, named with the title code that faulted on the pages' guards at any of their
  addresses since), a tell the hash did not confirm, and what `1` would have passed over.
- `1`: a texture in view memory, read before, not a movie plane (linear R8: the video decoder's) and never sent back,
  is passed over unless told since its last read: no guard asking, no turn, young or hot hash, no partial shortcut.
  Told, it is read, hashed and detiled as on a guard's word. A safety net hashes one such texture in 64 frames by
  address (the first of a frame whatever its size, then within `VICTORY_TEX_TOLD_NET_KB`, default 1024 KiB a frame);
  a change it finds is an ERROR line and sends the texture back to the guard for good.
- Write-watched (private) memory and the wc arena are left as they are in both modes.
- (008109a) **The uploads' same-bytes look** (`texture::unchanged`, asked for heap-slot textures read once alone: 7.5 a
  frame indoors, 48 in the open world, 1.4-2.7 MiB read and digested): the tells' generation is kept with what a host
  copy holds (`Staging::note_held` -> `textold::held`); with `1`, no tell over the memory since then answers "the
  same" without reading (one answer in 32 is still digested and a disagreement counted and logged); `verify` reads
  and compares both answers. **The bake delta's look** (`unwritten_since_filled`) is answered by the tells with `1`
  for a told texture (its guard is no longer asked, so its old asking number would say "written").
- (008109a) The tell path's census counters are per thread (added to the shared ones every 1024 tells): the shared
  counters of textold-1/-2 were incremented by every one of ~27,000-38,000 tells a frame from the title's threads.

## 3. Verify

| run | build, save | gameplay windows (1 s) | textures looked at / frame | changed after first read | UNTOLD | told but the same | net / same-bytes answers wrong |
|---|---|---|---|---|---|---|---|
| `tx-v1-s-prison` | textold-1, S prison, 420 s | 418 (514 with the load) | 162.7 | **0** | **0** | 0 | - |
| `tx-v1-s-ow` | textold-2, S open world, 600 s | 591 | 236.8 | **0** | **0** | 0 | - |
| `tx-v2-s-ow` | textold-3, S open world, 420 s (first run of the folder) | 416 | 251.9 | **0** | **0** | 0 | same-bytes looks 43.8 a frame, all answered by the tells, **0 wrong** |

"Changed" is a hash that differed from the texture's last read, taken by discovery (guard-flagged, turn, young,
hot, partly mapped, or forced because a tell said changed). Over 17 minutes of play on two saves discovery found no
texture outside the arena changed after its first read, so the verify could not catch the told path missing a change
because there was none to miss; it does show that nothing the tells do not see writes texture memory there.

## 4. Measurements

**Texture refresh thread time, today's path (verify runs, the meter line "texture refreshes per frame, all threads",
gameplay after 120 s) [M]:** `tx-v1-s-prison` 7.57 ms a frame (median 7.10; of it asking the watch and the guards
0.23); `tx-v1-s-ow` 11.98 (11.60; 0.31); `tx-v2-s-ow` 12.57 (12.30; 0.28). With nothing changing (section 1.2), this is
almost all the turn/young/hot hashes (13.7 / 22.6 MiB a frame) plus the first reads; it is what `1` is to remove, on
the helper threads and, where the submitting thread waits for them, on the path.

### 4.1 S prison, same-run A/B (`tx-ab1-s-prison`)

textold-3, full S + `VICTORY_TEX_TOLD=1;VICTORY_AB=20,VICTORY_TEX_TOLD;VICTORY_REFCLASS=1` + the critical-path
trace, 420 s, complete (whole run 30.0 fps / 33.35 ms at 3,278 draws: the title's 33.3 ms pacing). The tells are
recorded in both arms (section 2), so this A/B measures what the told path's decisions remove, not the tells' own
cost (section 7). Phase lines and 1-s meter lines split by phase (`fault-sites\tools\phase_lines.py`, phases after 90
s with >= 2,500 draws: 10 off, 11 on; paired = each on phase against the mean of its off neighbours) [M]:

| per frame | off | on | paired d (se), n 11 |
|---|---|---|---|
| frame mean (phase lines) | 35.49 | 35.16 | **-0.32 (0.41)** |
| frame median | 34.49 | 34.16 | **-0.25 (0.31)** |
| frame p90 | 39.80 | 38.47 | -1.49 (1.13) |
| draws | 4,150 | 3,906 | -224 (220) |
| **texture refresh thread time** (meter, all threads) | 7.13 ms | 3.34 ms | **-3.76 (0.46)** |
| of it asking the watch and the guards | 0.23 | 0.05 | -0.18 (0.02) |
| **refclass "textures", in front of the steps: thread-ms** | 7.10 | 1.32 | **-5.74 (0.19)** |
| of it on the submitting thread | 1.08 | 0.19 | **-0.88 (0.04)** |
| textures passed over by the tells | - | 160.0 | |
| read on a tell (changed: our copies) | - | 0.002 | |
| safety net hashes (MiB) / found | - | 1.48 (0.45) / **0** | |
| uploads' same-bytes looks answered by the tells, wrong | - | 7.99, **0** | |
| the tells' own time (both arms) | 2.62 | 2.55 | |

So the told path removes ~5.7 thread-ms a frame of texture refresh work (refclass) and ~0.9 ms of it that ran on
the submitting thread; the frame does not move beyond noise here because the prison runs at the title's 30 fps
pacing in many phases (medians 34.2-34.5 ms).

**The critical path, paired by phase** (`crit_ab.py tx-ab1-s-prison --skip 90`, 23 phases, 11 pairs; summary
`serial-traces\tx-ab1-s-prison.crit_ab.txt`, the .bin deleted) [M]:

| per frame, on - off (se) | |
|---|---|
| frame (trace) / median | -0.35 (0.39) / -0.10 (0.28) |
| **submitting thread on the path** | **-5.97 (1.33)** |
| title on the path / of it the title's frame pacing wait | +5.31 (1.32) / **+4.95 (1.64)** |
| **stage "refreshes ahead of writes"** | **-2.61 (0.28)**: its own jobs -1.58 (0.18), waiting for the helpers -0.85 (0.07) |
| stage "the lists' steps" | -1.05 (0.35) |
| stage "copies in the card's memory" | -0.74 (0.21) |
| stage "gathering what to ask about" | -0.40 (0.13) |
| stage "the last refreshes" | not on the path in this walk (0.07 ms in both arms) |

Reading: the submitting thread's time on the path falls by ~6 ms a frame and the title's pacing wait takes it: the
frame is held at 33.3 ms by the title in the on phases (median 33.31). The other stages' small falls are the walk
giving less of each paced frame to the submitting thread [I]; the class walk below shows no work moved elsewhere.

**The class table, before (off) and after (on)** (`crit_refclass.py --bits 0|1 --frames 600`, the stage "refreshes
ahead of writes" walked on the submitting thread; summaries `serial-traces\tx-ab1-s-prison.refclass0|1.txt`) [M]:

| class | off: path ms (share) / thread-ms (submitting thread) / parts | on: path ms (share) / thread-ms (submitting thread) / parts |
|---|---|---|
| **textures** | **2.16 (25.6 %)** / 7.06 (1.09) / 193 | **0.30 (4.5 %)** / 1.20 (0.17) / 194 |
| D/E (told) | 1.35 / 2.68 (1.15) | 1.39 / 2.50 (1.16) |
| elsewhere (old path) | 1.24 / 6.64 (0.98) | 1.23 / 6.13 (0.97) |
| streaming views | 1.13 / 6.00 (0.89) | 1.11 / 6.09 (0.86) |
| planning and the rest | 0.99 | 1.01 |
| other callers' jobs (relay landings) | 0.57 | 0.53 |
| waiting for the helpers (inside the stage) | 1.90 | 1.02 |
| **stage walked** | **8.45** | **6.57** |
| "copies in the card's memory" stage | 4.58 | 4.53 |
| "the lists' steps" stage | 6.86 | 6.83 |

So the textures class falls from 2.16 to 0.30 ms of path and from 7.1 to 1.2 thread-ms a frame (the rest is the tells'
look, the safety net, the read-once textures' first reads and same-bytes looks), and nothing reappears in the other
classes or stages.

### 4.2 S open world, same-run A/B (`tx-ab1-s-ow`)

textold-3, same switches as 4.1, 420 s, complete (whole run 22.5 fps / 44.35 ms at 8,842 draws, diagnostics build,
960x540; the frame is off the pacing here). 26 phases, 22 kept (11 off, 11 on) [M]:

| per frame | off | on | paired d (se), n 11 |
|---|---|---|---|
| frame mean / median (phase lines, not draw-corrected) | 44.54 / 43.18 | 43.83 / 42.81 | -1.14 (1.11) / -0.84 (1.21) |
| draws | 8,073 | 8,412 | +164 (394) |
| **frame median, draw-corrected** (`critfit.py`: each on phase against its off neighbours, the draw difference taken out with the run's fitted 3.56 ms per 1,000 draws) | | | **-1.33 (0.37), 9 of 11 faster**; like-for-like draws **-1.54 (0.21), 7 of 7 faster** |
| frame median, regression (kdraws + switch + phase index, 24 phases) | | | -1.82 (1.27) |
| **texture refresh thread time** (meter) | 11.12 ms | 2.24 ms | **-8.90 (0.19)** |
| of it asking the watch and the guards | 0.28 | 0.02 | -0.26 (0.01) |
| **refclass "textures", in front of the steps: thread-ms** | 11.02 | 1.57 | **-9.47 (0.09)** |
| of it on the submitting thread | 1.58 | 0.23 | **-1.36 (0.02)** |
| textures passed over / read on a tell / safety net (MiB) found | - | 252.7 / 0.001 / 2.24 (0.48) **0** | |
| uploads' same-bytes looks answered by the tells, wrong | - | 44.5, **0** | |
| the tells' own time (both arms) | 3.78 | 3.57 | |

The prison's draw-corrected fit, for comparison: paired -1.21 (sd 2.71, n 11, 7 of 11 faster), like-for-like +0.03
(sd 0.70, n 7): nothing at the pacing, as the trace said.

**The critical path, paired** (`crit_ab.py tx-ab1-s-ow --skip 90`, 11 pairs; summary
`serial-traces\tx-ab1-s-ow.crit_ab.txt`, the .bin deleted) [M]:

| per frame, on - off (se) | |
|---|---|
| frame (trace) / median | -1.10 (1.02) / -0.74 (1.06) (not draw-corrected) |
| **submitting thread on the path** | **-3.01 (0.14)** |
| **stage "refreshes ahead of writes"** | **-2.55 (0.06)**: its own jobs -1.66 (0.06), waiting for the helpers -0.89 (0.02) |
| the other stages | -0.22 to +0.05 (landed lists reset -0.22 (0.16), the lists' steps -0.08 (0.09), copies in the card's memory -0.08 (0.04), title bytes under flights' writes +0.05 (0.02)) |
| card on the path (value wait) | **+0.90 (0.51)** |
| translation on the path | **+0.86 (0.48)** (queued for a free translating thread +0.32, a list being translated +0.30, pending +0.25) |
| title | +0.15 (0.22) |

So in the open world the submitting thread's path loses 3.0 ms (2.55 of it the texture stage), and about 1.8 ms of
it comes back as waits for the card and for list translation (the next bottlenecks once the submitting thread is
faster): the frame gains the remaining ~1.3 ms (draw-corrected phase fit above).

**The class table, before and after** (`crit_refclass.py --bits 0|1 --frames 600`) [M]:

| class | off: path ms (share) / thread-ms (submitting thread) / parts | on |
|---|---|---|
| **textures** | **2.82 (30.6 %)** / 10.51 (1.54) / 309 | **0.45 (6.6 %)** / 1.52 (0.23) / 313 |
| D/E (told) | 1.47 | 1.50 |
| streaming views | 1.20 | 1.17 |
| planning and the rest | 1.15 | 1.17 |
| other callers' jobs (relay landings) | 0.90 | 0.89 |
| elsewhere (old path) | 0.78 | 0.78 |
| waiting for the helpers (inside the stage) | 2.42 | 1.61 |
| **stage walked** | **9.22** | **6.90** |
| "the lists' steps" / "copies in the card's memory" stages | 8.21 / 4.66 | 8.25 / 4.63 |

### 4.3 S city (the new save, furthest from the pacing), same-run A/B (`tx-ab1-s-city`)

textold-3 (its first city run: the first minutes compile pipelines, so phases before 150 s are left out), same
switches as 4.1 plus 13 captures, 600 s, complete (whole run 23.5 fps / 42.5 ms at 7,320 draws, diagnostics build,
960x540). 35 phases, 28 kept (14 off, 14 on) [M]:

| per frame | off | on | paired d (se) |
|---|---|---|---|
| frame mean / median (phase lines) | 43.27 / 41.43 | 40.56 / 38.77 | **-2.73 (0.82)** / **-2.69 (1.02)**, n 14 |
| draws | 7,274 | 6,942 | -326 (305) |
| **frame median, draw-corrected** (critfit, 2.05 ms per 1,000 draws) | | | **-1.76 (0.46), 14 of 16 faster**; like-for-like **-1.62 (0.50), 9 of 10** |
| frame median, regression | | | -2.08 (0.91) |
| **texture refresh thread time** | 8.77 ms | 2.29 ms | **-6.52 (0.27)** |
| **refclass "textures" thread-ms** / on the submitting thread | 8.38 / 1.19 | 1.68 / 0.24 | **-6.72 (0.21) / -0.95 (0.03)** |
| passed over / read on a tell / net (found) | - | 218.5 / 0.011 / 2.38 (**0**) | |
| the tells' own time (both arms) | 3.62 | 3.19 | |

Some on phases sat at the title's pacing (medians 33.4-33.8 ms in phases 21, 25, 31, 33), so the mean understates
what the path gained; the draw-corrected paired figure is the one to quote.

**Critical path, paired** (`crit_ab.py tx-ab1-s-city --skip 150`, 13 pairs; .bin deleted) [M]: frame -2.47 (0.95),
median -2.28 (1.11); **submitting thread -3.80 (1.04)**; **stage "refreshes ahead of writes" -2.44 (0.24)** (its own
jobs -1.51 (0.19), waiting for the helpers -0.81 (0.05)); the lists' steps -0.51 (0.27), copies in the card's memory
-0.26 (0.13), gathering -0.22 (0.14); card -0.32 (0.45), translation +0.27 (0.26), title +1.36 (0.85).

**Class table** (`crit_refclass.py --skip 150 --bits 0|1 --frames 600`) [M]: textures **2.24 ms of path (24.5 %),
8.21 thread-ms (1.19 on the submitting thread), 270 parts -> 0.36 ms (5.2 %), 1.49 (0.21), 263**; D/E 1.76 -> 1.72,
streaming views 1.62 -> 1.33, planning 1.25 -> 1.20, elsewhere 0.80 -> 0.83, other callers' jobs 0.57 -> 0.53; stage
walked 9.15 -> 6.88; the lists' steps 7.40 -> 7.19, copies in the card's memory 4.30 -> 4.26.

**Pictures in the A/B, viewed at full size [M]** (`captures-tx-ab1-s-city`, phases from the capture files' times
against the phase lines). **These came from the first city run of the textold-3 folder** (cold for the city: its
pipelines were being made in the first minutes; the frames viewed are from 4,096 on, after that), so they are not a
warm-picture verdict; the warm one is `tx-pic-s-city`: on
phases 4096, 5000 (the man in the floral shirt on the street, cars, towers), 6000 (the SUV beside the "NORTH 25 /
SOUTH 25" signs, the police car, graffiti), 8000 (shop fronts: "CENTRO DE PAGO", "BILLETES DE AUTOBUS", "CLOSED"
sign, all legible), 9000 (his face close up, the flag, buildings), 10000 (the "10 t-shirts" A-board, the pickup, the
street), 11000 (mural, road markings, the shirt's print); off phases 6500 (the dumpster, cones, the van's lettering),
10500 (the A-board, the scooter, the street). Signs, shirt prints, ground, road markings and vehicles are sharp and
right in both phases; no stale, garbage, blurred or missing texture seen. One tall blank grey billboard frame stands
behind the palm in 10500 (off) and 11000 (on) alike: the scene's, not the told path's.

**Black decals (the combined build's fault found tonight by I2: opaque black marks on walls, door frames, and on the
player) [M, viewed]:** in the 17 city frames above (on phases 4096, 5000, 6000, 7000, 7500, 8000, 9000, 10000, 11000;
off phases 4000, 6500, 8192, 8500, 9500, 10500, 16384; every one with in place and the pool pull on): **0 frames**
show opaque black marks on walls, door frames, ground, signs, shop fronts or the player. My prison and open-world
runs took no captures, so they say nothing about the prison corridor (frames 6800-7250 there).

### 4.4 Warm phases only (CC's correction, re-fit 01 Dec 10:10) [M]

CC found that a cold folder's pipeline making can carry a same-run A/B's gain. `critfit.py`, which gave my
draw-corrected figures above, keeps **every** phase with at least 2,500 draws, so the cold phases 2-5 were in them
(pipelines being made per phase: OW 1111, 552, 141, 101; city 1443, 365, 118, 60). My calls-corrected figures
(`tx_burst.py`, 150 s from the trace's start) were already warm. Re-fit with CC's rule: keep the phases after the last
one with more than 5 pipelines being made (`cc\warmfit.py --made-max 5`; `--made-max 0` gives the same phases, except
OW, where it drops one more phase: -1.01, se 0.29). The calls-corrected fit and the path use the same phases
(`tools\warm_tx.py`: the trace rows aligned to the phase lines, the first 0 or 2 s of each phase dropped). In all three
runs no pipeline was being made after phase 5 or 6 (warm from 139-149 s).

| | prison | open world | city |
|---|---|---|---|
| phases kept, off / on (pairs) | 9 / 10 (8) | 10 / 10 (9) | 15 / 14 (14); the trace covers 12 / 11 (11) |
| **frame, draw-corrected** (warmfit) | -0.27 (0.42), 4 of 8 faster | **-0.96 (0.25), 8 of 9** | **-1.62 (0.39), 13 of 14** |
| earlier, critfit with the cold phases | 0 (pacing) | -1.33 (0.37) | -1.76 (0.46) |
| **frame, calls-corrected** (drop 0 / 2 s) | -0.04 (0.39) / -0.07 (0.40) | **-1.60 (0.33) / -1.46 (0.35)**, 8 of 8 | **-1.02 (0.34) / -0.96 (0.39)**, 9-10 of 11 |
| earlier, tx_burst | | -1.26 | -0.83 (0.37) |
| stage "refreshes ahead of writes" on the path | -2.53 (0.31) | -2.52 (0.08) | -2.53 (0.25) |
| submitting thread on the path | -5.79 (1.40) | -3.11 (0.23) | -4.17 (1.09) |
| title's threads on the path | +5.11 (1.41) (they wait for the 30 fps pacing) | -0.05 (0.30) | +1.63 (0.90) |
| textures class, thread-ms, off -> on (meter) | 7.11 -> 1.25 (-5.81, 0.18) | 11.08 -> 1.58 (-9.50, 0.10) | 8.28 -> 1.68 (-6.65, 0.19) |
| textures class on the submitting thread (meter) | -0.90 (0.04) | -1.37 (0.02) | -0.94 (0.03) |

**What moved:** only the draw-corrected OW figure (-1.33 -> -0.96, se 0.25) and, within its error, city (-1.76 ->
-1.62). The calls-corrected figures, the stage, the submitting thread and the textures class stand on warm phases.
The conservative figures are open world -0.96 (draws) and city -0.96 (calls, 2 s dropped). The textures class in ms of
path (`crit_refclass.py`) cannot be re-fit: the raw traces were deleted after analysis, as instructed. The stage on the
path, of which the class is the part that changes, stands in for it. `tx-ab2-s-city` (the first run of textold-5) is
read the same way.

## 5. Pictures

### 5.1 `tx-pic-s-city`: the switch on from the start FAILS on pictures (01 Dec, 19:39-19:51) [M, viewed]

textold-5, `VICTORY_TEX_TOLD=1` from the first frame, `VICTORY_TOLD_CHECK=1`, `VICTORY_CARD_CHECK=1`, captures at
4000-12000 every 1000 plus 4096 and 8192, 600 s. Complete, exit 0. It was the second run of the folder; pipelines were
being made until 00:43:20 UTC, and every gameplay capture is later (the first at 00:43:48), so they are warm.
- **Checks:** told check PASS 144 / FAIL 0; card check THE BUG 0; pool K1-K3 0; the told path's safety net FOUND 0 in
  all 697 periods, back to the guard 0. (The 204 "a texture picked by index changed after its upload" WARN lines appear
  in every city run, baseline included: 204-205 in `lead-city-warm`, `cc-ab5-s-city`, `tx-ab1/2-s-city`.)
- **Pictures:**
  1. **The player's floral shirt print is missing: a plain grey shirt in 11 of 11 gameplay frames.** At the same
     moment and place, frame 4000 (the same street, buildings and cars), `tx-ab1-s-city` and `r3-pic-s-city-off`
     show the print. So does every other city run viewed (`pb-own-ctl`, `th-cw1`, `th-z0c`, `fz-pool-chk`).
  2. **Black blobs on the road** where the raised pavement markers sit, beside the double yellow line, in 7 of 11
     frames (6000-12000; cropped at full size in 6000 and 12000). In 12000 other markers render amber beside a black
     one.
- **Why the A/B's on phases looked right [I]:** in a same-run A/B each off phase's discovery repairs a stale texture,
  and the next on phase keeps the repaired bytes. Only a run with the switch on from the start shows a texture whose
  bytes changed after our first read with no tell. The verify runs (prison, open world) found none; this is a writer
  of the city save's.
- **Why the checks and the net miss it:** the told and card checks compare buffers only. The net checks one texture
  in 64 frames within 1 MiB a frame (the first texture of a frame passes whatever its size), so a texture of several
  MiB gets few or no turns.
- **Verdict: `VICTORY_TEX_TOLD=1` cannot join integrate** until the untold writer is found and told (or its class is
  left on discovery), and a run with the switch on from the start shows the print right.
- **Correction (lead, 01 Dec ~22:35; T6):** the black marker blobs are **not** evidence against textures told. The lead
  saw them in `pb-trial-s-city` (frames 6960, 8192; build pipes-1, no `VICTORY_TEX_TOLD`), PB in
  `pb-own-prime-s-city`, and the owner reports the markers "working on and off" in his own play build. They are an
  older intermittent fault, not this lane's. The pass criterion for `=1` in the city is the shirt print (and any other
  texture the named cause covers), the checks, and no texture worse than the control on a matched view; black markers
  alone do not fail a run (their frames are recorded per run in 5.3 for whoever takes that fault).
- **Next (queued `tx-v3-s-city`):** textold-5, `VICTORY_TEX_TOLD=verify` from the start in the city, same captures.
  Discovery decides there, so the pictures should be right. The UNTOLD list names each texture changed with no tell
  (address, bytes, times, the faulting code if the title's CPU wrote it).

### 5.2 `tx-v3-s-city` read by the lead (01 Dec, run 20:17-20:29; T's session was lost in the PC reset at 20:30) [M, viewed]

textold-5, `VICTORY_TEX_TOLD=verify` from the start, city, 600 s, complete, exit 0, 694 meter periods.
- **Pictures right:** the floral shirt print is there in frame 4000 (viewed at full size). As expected: in verify
  the digest decides.
- **Discovery's side found nothing:** CHANGED 0 and UNTOLD 0 in all 694 periods; "told while discovery did not
  look" 0. So no texture discovery hashed changed without a tell. (Discovery hashes 23-38 of ~221 looks a frame, so
  this does not cover every texture.)
- **The upload's same-bytes look was answered wrongly 3 times** ("the tells said the same, the digest differs",
  `texture::unchanged` -> `textold::held_same`): one at 01:18:15 UTC, 11 s BEFORE the scene (load-in), two at
  01:26:02. With `1` that answer is trusted 31 times in 32 and the upload is skipped, so the host copy keeps old
  bytes for good: **this is the path that fits the missing shirt print (stale from load-in) and probably the black
  markers** [I: not yet tied to those textures by address]. `tx-v2-s-ow` had 0 wrong in 43.8 looks a frame, so this
  is the city's.
- **Not known: which texture, and why the tells missed it.** The WARN line carries no address, serial or size.
  Candidates [I]: (a) a writer with no tell on a texture discovery never hashed in between; (b) the generation kept
  by `note_held` (`last.told_gen`) is newer than the bytes the held digest was taken from (a tell between the read
  and the stamp is then lost); (c) `held` is keyed by the copy's serial only while the look covers the levels from
  `from` on: a copy refilled from another first level keeps a generation that does not belong to that extent.
- **Next for T's successor:** put address, size, serial, `from`, the held generation, the pages' stamps and
  `faulted_since` (the title's faulting code) on that WARN line; one more city verify run names the texture and the
  writer. Then either tell at that writer or leave the same-bytes look on the digest (the look itself is cheap:
  15-43 a frame, 3-5 MiB) and repeat `tx-pic-s-city`. `VICTORY_TEX_TOLD=1` stays out of integrate until then.

### 5.3 Engineer T6 (T's successor, from 01 Dec ~21:20): naming the texture and the writer

**Status: stopped at 23:25 for the PC restart; texture of the wrong answers named, writer not yet; no fix built.** Worktree `candidate-5080-textold`, branch `tex-told` (from c11c918). Runs are queued with
`tools\tx-queue.ps1` (the base set + `VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1`, exactly the switches of `tx-v3` and
`tx-pic`; both env.txt checked [M]). Builds through `tools\safe-build.ps1` with my script
`<scratchpad>\t6\build9.sh <folder>` (T's `tx-build.sh` + a copy into a new folder that it refuses to overwrite).

**Candidates (b) and (c) of 5.2, by reading the code [D]:**
- (b) cannot make the read-once case. Every read path loads the generation before its bytes (`refresh_timed`: after the
  mapping is held, `g0 = now()`, then the read; `refresh_unlocked` and the partial path the same) and `Told::hashed`
  keeps `g0` with the digest of those very bytes; `note_held` takes `last.hash` and `last.told_gen` together under
  `last`'s lock. The one path that moves the generation without the digest is the write-watched one (`last.hash` set
  only when `untracked`), which a texture read once alone never takes (`!alone`), and write-watched textures were 0
  a frame. `fill` (unlocked first fill) keeps generation 0 for such a texture (`last.asked == 0`).
- (c) cannot either, as far as the code goes: `holds` (first level + digest) and `HELD` (generation) are written by the
  same `note_held` of the same staging, whose `[memory, memory + read)` is exactly what `held_same` looks over
  (`bytes_from(from)` with `from` from `holds`). They could disagree only if two `note_held` of one serial ran at once
  (the submitting thread and an upload-ahead worker): `ahead::claim` refuses a copy that holds anything and `listed`
  waits for a pending one [I]. The new line prints `held_same_extent` to check it [M pending].
- So (a) a writer no tell names is left, or something none of us has thought of; the instrumented run decides.

**A lead from the logs (`tx-v3-s-city`) [M + D]:** the city's texture pass logs "a texture picked by index changed
after its upload with nothing to tell of it: uploaded again" (4,001 by 01:27:19 in `tx-v3`; 204 lines printed, the
first 200 and every 1000th). That recheck (`draw.rs`, a 48 KiB fingerprint a few frames after an upload) exists
precisely for writes nothing tells, and when it finds one it goes on to **`texture::unchanged`** for the upload
(`draw.rs` ~4492) - where, with `1`, the tells answer "the same" (31 in 32) and the recheck's finding is thrown away.
Most of those 4,001 are wc-arena textures (0xff94...: no held generation, the digest answers) or were told by our
copies; the 3 wrong answers are the ones nothing told. Whether the 3 came through a recheck is on the new line
(`after_recheck`).

**textold-9** (commit 9c257f2 on c11c918; diagnostics; built 21:38-21:40, sha256 f6f56f45...; instrumentation only, no
behaviour change outside verify). Queued 21:41: `tx-v4-s-city` (textold-9, `VICTORY_TEX_TOLD=verify` from the start,
city, 600 s, the captures of `tx-v3`), command `tools\tx-queue.ps1 tx-v4-s-city 600 textold-9 city s
"VICTORY_TEX_TOLD=verify;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-tx-v4-s-city;VICTORY_CAPTURE_FRAMES=4000,5000,6000,7000,8000,9000,10000,11000,12000"`.
Checks of a finished run: `<scratchpad>\t6\check-run.ps1 <label>` (result, left-out hooks, ERROR lines, told check
stale, THE BUG, net, UNTOLD, the new counters, named WARN lines).
What textold-9 adds:
- The WARN "an upload's same-bytes look: the tells said the same, the digest differs" now carries (`textold::
  same_bytes_wrong`): serial, address, bytes, `from`, `first`, the host shape (w x h x d, format, mips), region
  (`lockmeter::region_of`), held generation and frame, whether the held extent is the looked-at one, generation and
  frame now, the newest tell over the range (generation, source), whether the look followed a recheck, the title code
  that faulted on its pages' guards since the held frame (`faulted_since`), and per 64 KiB piece **which pieces
  changed** (verify: digests of the held bytes by piece, taken by a second read at `note_held`), each with its newest
  tell, its region, and the other addresses its page shows at (region and newest tell there, "AFTER the held read"
  when newer than the held generation).
- (verify) `note_held` reads the memory again: bytes already gone from it at the note are counted on the line ("held
  bytes gone by their note: told N, UNTOLD N") and an untold one is a WARN with the same piece detail.
- (verify) **The bake delta's look was never verified** [D]: with `1`, `unwritten_since_filled` (`VICTORY_BAKE_DELTA=1`,
  on in these runs) is answered by the tells, and a bake whose source the tells call unwritten records no upload; in
  verify the old guard answer ran and nothing compared. The shirt print may well be a baked decoration [I], so
  verify now digests the memory wherever the tells say unwritten there and counts "bake delta's looks the tells call
  unwritten N, of them WRONG N" on the line; a wrong one is the same named WARN ("the bake delta's unwritten look").

**`tx-v4-s-city`** (textold-9, verify from the start, city, 600 s; 21:53-22:05; complete, exit 0, 685 periods) [M]:
- Checks: no told hook left out; told check stale 0 in every window, THE BUG 0; net 0; discovery UNTOLD 0 in every
  period (CHANGED in 12 periods, all told: "our copies", through another view of the page). 5 ERROR lines, all the
  wc arena's own line at load-in (02:54:48-57, scene at 02:54:29): "CPU READS OF IN-PLACE MEMORY ... 4.67 ms (budget
  4.0 ms), OVER IT 3 lines in a row: the safety net stops" (0 in `tx-v3`); a time budget, not a check; my verify's
  second read of every upload at its note adds work at load-in [I]. Bake delta's looks the tells called unwritten:
  0.06 a frame, **0 wrong**. Held bytes gone by their note: 0 untold. Same-bytes looks 20.4 a frame (2.95 MiB) after
  the first 120 periods, 20.3 of them answerable by the tells.
- **The tells' same-bytes answer was wrong 4 times, all ONE texture** (03:01:51, 03:02:22, 03:03:16, 03:03:25; frames
  8216-9928; none at the load this time): serial 113940, **0x768626000, 0x2b000 bytes, 512x512 BC1 (f71), 8 levels**,
  `from` 0, held extent = looked-at extent (so (c) is out [M]), every time right after a recheck that found the memory
  changed (`after_recheck=true`). Of its 4 pieces **only the 64 KiB page 0x768640000 changed**, every time. That page
  is shown at **three addresses**: 0x768640000 (the texture's) and 0xa49620000, 0x368640000 (no leaf there: never
  stamped). Its newest tell is always older than the held read: DirectStorage writing it through another view
  (address destinations, expanded to the texture's address), once our copies; **no tell at any of its addresses after
  the held read, and no guard fault** (`title_code_faulted_since=[]`; nothing guards a read-once texture's pages).
  The page changed again 1-500 frames after each re-read (held frame 9787 -> changed by 9788): something rewrites it
  over and over, through a view nothing tells and nothing guards. That is candidate (a), on one page of the city's
  streaming pool (pool view + CPU streaming view + GPU view: the texture is at the GPU one [I from `xmem.rs` comments
  on the pool]). This is the class the texture pass's recheck comment describes ("ones the title paints all the time
  through another view of their pages").
- Pictures: frame 4000 viewed at full size: the floral shirt print is there (verify: the digest decides).
- **Not yet known: which code writes the page.** Next: textold-10 watches such a page (below).

**The road markers in the runs I read (lead's request; not chased further: an older intermittent fault)** [M, viewed]:
- `tx-pic-s-city` (`=1` from the start): black at 6000 and 12000 (T's crops; 7 of 11 frames per 5.1).
- `tx-ab1-s-city`: **black blobs along the white lane line at 7000** (cropped at 2x), a different stretch of road from
  `tx-pic`'s 6000; 7000 is in an ON phase (phase 15, 04:24:48-04:25:08), 18 s after an off phase. The off-phase
  frames with road in view (9500, 10500) show no raised markers to judge.
- `tx-v3-s-city`, `tx-v4-s-city` (verify): the replay drifted (17.9-21 fps) and no captured frame from 5000 to 12000
  shows a road with markers (alley, bushes, the Quik-Seams van): no control on that view from my runs.

**Is the named texture the shirt? Not known** [I]: `tx-v4` had no wrong answer at the load (where `tx-v3`'s
first one was, the shirt's moment), and a page of the streaming pool that keeps being rewritten while the texture
still shows it may be one the title no longer samples (a stale tile). Verify cannot tell which wrong answer is
visible, because in verify the digest repairs them all. So the next run is `1` itself, with every answer checked:

**textold-10** (diagnostics, my lane's switches only; default off):
- (verify, and the audit below) a page a wrong answer names is watched for the rest of the run (at most 8): every tell
  over any of its addresses is logged (source, range, whether stamped), it is guarded at every address (re-armed every
  meter period) so a store of the title's CPU faults and is logged with its code, and every meter period its bytes are
  compared with the last look (which 4 KiB pages changed, between which frames, newest tell, faults).
- **`VICTORY_TEX_TOLD_AUDIT=1`** (with `VICTORY_TEX_TOLD=1`): the tells decide exactly as with `1` (same answers, same
  1-in-32 sample), and every answer is checked all the same: every same-bytes answer of an upload digested (a wrong
  one named "(audit: TRUSTED, the upload is skipped)"), the bake delta's answers digested, every texture passed over
  hashed at its turn of eight frames and named if its bytes are not its last read ("a texture the tells PASS OVER
  holds other bytes", once per change). Nothing found changes what is uploaded, so the pictures are `1`'s: the shirt
  should fail as in `tx-pic`, and the log names the textures that are stale.
- Commit 2cf01cf, built 22:32-22:34 (sha256 e251136d...). Queued 22:36: **`tx-aud-s-city`** = `tx-pic-s-city`'s exact
  switches (`VICTORY_TEX_TOLD=1;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1`, captures 4000-12000) +
  `VICTORY_TEX_TOLD_AUDIT=1`, textold-10, city, 600 s. **Withdrawn by me at 23:22, never started** (the owner's
  restart at ~23:30); re-queue command in the hand-over at the top.

### 5.4 Engineer T7 (from 01 Dec ~23:45): the audit run, the writer, the fix

**Scope narrowed by the lead (usage allowance):** the audit run, the writer, the fix, ONE city run with `=1` from the
start + the audit; the prison / open-world runs and the ERROR-line question (item 5) wait for the lead's word.

**`tx-aud-s-city`** (textold-10, `VICTORY_TEX_TOLD=1;VICTORY_TEX_TOLD_AUDIT=1;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1`
+ captures 4000-12000, city S, 600 s, T6's exact command; run 04:31-04:45 UTC; complete, exit 0, 20.0 fps whole run) [M]:
- Checks: left out hook 0, **ERROR 0** (T6's five arena time-budget lines of `tx-v4` did not appear), told check stale
  0 in 143 windows, THE BUG 0 in 143, net FOUND 0 in 695 periods, bake delta's looks WRONG 0, held bytes gone by
  their note UNTOLD 0, **audit of the passed-over textures STALE 0** (24.8 audit looks a frame: no kept-staging
  texture the tells passed over held other bytes).
- **Same-bytes answers wrong: 6 lines, 3 textures, all TRUSTED (upload skipped):** serial 23605 at 0x659c88000
  (frames 1233 and 1285, the load-in, 10 s before the scene), serial 177366 at 0x662910000 (frame 13804), serial
  178953 at 0x636580000 (frame 13941). **All three 256x256 R8G8B8A8 (f28), 7 levels, 0x56000 bytes, "other memory";
  every changed piece is a 64 KiB page shown at three addresses** (GPU view 0x6..., 0x9d.../0xa4.../0x9f..., CPU
  view 0x2...), like `tx-v4`'s one BC1 texture.
- **The writer [M, watched pages]:** 4 pages watched (guarded at all three addresses, re-armed every period, compared
  every period). 45 changes seen. **The title's CPU wrote a watched page: 0 times** (no guard fault at any address in
  ~13,000 frames). The tells over the watched pages (152) are all at the CPU view (0x2...): DirectStorage raw-address
  requests, each as the triple file reads / our copies / DirectStorage, small odd sizes (0xb10-0x8580); they reach
  the texture's address (stamped through the other view) and the changes they cover are told. **About 19 of the 45
  changes have no tell at any of the three addresses since the previous look (newest stamp older than that look) and
  no fault:** single 4 KiB pages
  (+0x9000; +0xb000 +0xc000; +0xd000 +0xe000; +0x6000; +0xf000; +0x4000 +0x5000), often 1-3 periods after a told
  DirectStorage write into the same 4 KiB pages, and for page 0x662930000 with no tell at all in the run. So: **not
  the title's CPU; a writer that tells nothing**: our DirectStorage requests that make no tell (the meter line: 13.6
  requests a frame against 10 DirectStorage tells a frame in all, so ~3.6 requests a frame tell nothing [M for the
  counts, I for the meaning]) or the card [I; the card's writes to other memory land through our told landings, D,
  section 1.1]. Not narrowed further (scope).
- **Is it the shirt? No for these textures [M, viewed]:** the floral shirt print is **right in all 9 warm captures
  (4000-12000)** of `tx-aud` (sheet viewed; 4000 at full size), although serial 23605 was answered wrongly and its
  upload skipped at the load. So the shirt in `tx-pic` was another texture answered wrongly the same way in that run
  (the failure is intermittent: `tx-pic` 11 of 11 frames grey, `tx-aud` 0 of 9) [I]; the sampled check of `tx-pic`
  saw 0 of its wrong answers (1 in 32 digested).
- Road markers: no frame of `tx-aud` 4000-12000 shows the road's raised markers (yard, street from behind, alley
  with murals).

**The fix (commit ed3fc16, build textold-11) [D]:** `textold::held_same` answers `None` (the digest decides) when a
64 KiB page of the memory is shown at another address too (`inplace::shown_twice`), when the bytes were held or now.
Nothing else changes (the refresh path's pass-over, audited STALE 0, and the bake delta's look, WRONG 0 in every
run, stay on the tells). Counted on the meter line: "shown at another address, the digest decides N (MiB)". Cost: a
read + digest of those looks' bytes (T6's estimate ~20 looks / 2.9 MiB a frame in the city) [to be measured].

**`tx-fix1-s-city`** (textold-11 = ed3fc16, `tx-aud`'s exact switches: `=1` from the start + audit + told/card
checks + captures, city S, 600 s; run 05:33-05:46 UTC; complete, exit 0, 19.9 fps whole run, diagnostics, not a
timing run) [M]:
- Checks: left out hook 0, **ERROR 0**, told check stale 0 in 141 windows, THE BUG 0 in 141, net FOUND 0 in 684
  periods, UNTOLD 0, **same-bytes answers wrong 0** (no named WARN), bake delta's looks WRONG 0, held bytes gone by
  their note UNTOLD 0, **audit STALE 0** (no texture the tells passed over held other bytes), watched pages 0 (none
  named).
- **Cost of the fix [M]:** after the first 120 periods (564), the uploads' same-bytes looks are **21.5 a frame (3.13
  MiB), of which 21.1 (3.13 MiB) are over memory shown at another address and left to the digest; the tells answer
  0.0**. In the city this look is therefore back on the digest entirely (as before textures told); what textures
  told keeps is the refresh path's pass-overs (~226 a frame passed over in `tx-aud`), which is where the measured
  gain of section 4 came from [I: the A/B's gain was measured with this look on the tells; its digest time was not
  measured on its own, so ~3 MiB a frame of read + digest come back on the texture pass; a timing A/B is needed to say
  how much of the 1.2-1.6 ms remains].
- **Pictures [M, viewed]:** the floral shirt print is right in 8 of 9 warm captures (4000, 5000, 7000-12000); in 6000
  the player stands behind a palm and only a sleeve edge shows. **Frame 4000 is the same view as `tx-pic-s-city`'s
  4000** (the same street, the player with crossed arms, the pole, the tower): `tx-pic` plain grey, `tx-fix1` the
  print, at full size. No captured frame shows the road's raised markers (yards and alleys).
- **Not verified:** the shirt failure is intermittent (`tx-aud`, before the fix, was right in 9 of 9), so one run
  right does not prove the fix covers the shirt's texture: that texture was never named (the run that failed,
  `tx-pic`, checked 1 answer in 32). Prison and open world with `=1` from the start, Series X, and the time cost
  are not run (the lead's narrowed scope). The untold writer is named only as "not the title's CPU, tells nothing"
  (DirectStorage requests that tell nothing, or the card), not by code.

**DirectStorage read for an untold path (lead's stage 2, code only, no run) [D]: none found.**
- One request per job, run once by one worker: `Lanes::start_as` (dstorage.rs 927-964) hands out one `Request`;
  `work` (852-877) runs `execute` (1470) on it. Nothing splits, coalesces, re-issues or completes a request
  elsewhere; a closed queue drops what has not started (1412-1413).
- Address destinations: `into_destination` (1730-1749) writes in place at the title's address and tells
  `dstorage_wrote(destination, len, false)` after the bytes, also when the fill failed; `len` is what the fill may
  write: `source_size` for a plain copy (1535-1536), `destination_size` for zlib/BCPack (1530, 1550). textold
  stamps it, and its other addresses through `expand`.
- Page destinations: `into_pages` (1786-1789 one window; 1804-1819 through a buffer, failures included when the
  demand access holds) -> `xmem::pages_written` (1313-1325) -> `shown_at` (1270-1304): every title address the
  xmem SHOWN record has for those pages, byte-exact -> `dstorage_wrote(at, bytes, true)`. SHOWN is noted wherever
  the GPU side's view record is told (xmem 3365/3375/3519/3916 beside `title_memory_view` 3367/3377/3523/3918), so
  both records name the same addresses. A page list changed during the write is written and told again
  (1758-1773). Memory sources use the same two writers (`read_source` 1654-1664 only reads).
- The only writers through our own views of physical pages in victory-hle are these two (`page_window` /
  `write_physical` callers: dstorage.rs only). The one exclusion, an address with a pending unmapping
  (`DEFER.pending_at`, 1292), is off in these runs (`VICTORY_MAP_DEFER` unset, default off).
- The meter's gap (13.6 requests vs 10 DirectStorage tells a frame) is no untold path: a page request into pages no
  title address shows tells nothing (nothing visible changed; the later mapping tells), one shown at three
  addresses tells three times. My "~3.6 requests a frame tell nothing" reading above was wrong.
- **Correction to "not the title's CPU" above:** the watched page is guarded with `watch::writes(.., true)`, but
  memory the ledger exempts (`ledger::untracked`: the pool, D's and E's, descriptor regions, the told memory) is
  "asked of neither the kernel nor the guards" (watch.rs 1438-1452). Whether the CPU view (0x2...) of these pages
  is exempt was not checked; if it is, a title store there that is not one of the hooked memcpy/memmove/memset
  imports neither faults nor tells. So the writer is **the card or the title's CPU through an unguarded (exempt)
  view**, not decided. Cheapest next step: log `ledger::untracked` for each address in `watch_page` (or
  `VICTORY_TEX_TOLD_TRACE` on one such page) in one run. No textold-12 built, no run (lead's rule).

## 6. What stays discovered, and why

- **A texture's first read** (it has to go up once): read, hashed and detiled as before. Open world 0.03 kept-staging
  first reads and 16.8 read-once textures a frame (0.8 MiB), prison fewer.
- **Textures in write-watched (private) memory**: none were looked at in either save (0 a frame); left on the write
  watch.
- **Movie planes** (linear R8, the video decoder's): left on the guard and the hot hash (none looked at in these
  saves). The title's video writer is not told (no hook on 0x14442f760 in this config).
- **Textures in the in-place wc arena**: already told by round 28B's arena tells; untouched.
- **A texture the safety net once found changed with no tell**: back on the guard for good (none in any run).
- **The safety net itself** (`1`): one texture in 64 frames by address, up to 1 MiB a frame.
- Share of the texture refresh work left on discovery in gameplay [I from section 1.2-1.3]: the first reads only
  (0.8 MiB a frame open world of the 23-24 MiB read a frame today).

## 7. Not verified / caveats

- **The tells' own cost is in both arms of the A/Bs.** Tells are recorded in every phase (so that no phase change
  loses one), so `tx-ab1-*` measure only what the told path's decisions remove. The tells' cost, sampled one tell in
  64 (the timer's own cost included, ~1 ms a frame of it [I]): **2.5-2.6 thread-ms a frame in the prison A/B, 3.8 in
  the open-world verify**, mostly on the title's threads (its hooked memcpys: 26,000-27,000 tells a frame, of which only
  ~160 land where textures live; allocator hand-outs ~10,700; DirectStorage and ours ~100). Compared with what is
  removed (5.7-5.9 thread-ms prison, refclass), the net is positive but smaller than the removal. Two cuts not built:
  (a) the title's hooked writers are told twice (`ledger::told_src`'s top and `told::tell` for the same write): the
  call at the top of `told_src` reaches every pool/D/E memcpy, where no texture lives [I], and could go (needs a
  verify); (b) the views looked up for tells through a page shown twice (~400 a frame open world) miss the per-thread
  cache whenever any view changes (the epoch is global; 130-155 mapping changes a frame in the open world): a
  per-page epoch would keep them. `VICTORY_TEX_TOLD_RECORD=phase` (d3e69f6, built as textold-5, never run) records
  tells only in the on phases, so an A/B with it measures the whole path, tells included.
- **Where the tells' cost is, and what would make them cheap [I from the census counts and the code].** Per frame
  (open world, `tx-v2-s-ow`): ~37,000 tells in all, of which ~26,500 from the title's hooked writers after their
  bytes (mostly pool/D/E memcpys, constants), ~10,700 "before" tells (allocator hand-outs), ~600 ours, DirectStorage
  and mapping changes; ~920 go through a page shown twice and ~420 of those look the title's views up (a lock and two
  maps). Sampled time 3.6-3.8 thread-ms, of which ~1 ms is the sampling timer itself; the rest ~40-60 ns a plain
  tell (two `OnceLock`s, a leaf check, a thread-local count, the shown-twice bit walk over the range's 64 KiB blocks)
  and ~2 µs a views lookup. In 17 minutes of verify play **not one texture change came from the title's hooked
  writers** (every change after a first read was ours: our copies into title memory). So the cheap design is:
  (1) **no tells from the title's hooked writers at all**; their writes into texture pages are told instead by the
  hardware: the texture's pages stay guarded (the guard is armed at its first read and re-armed whenever the told path
  reads it again, never asked otherwise), and the guard's fault (or the store done beside the guard,
  `VICTORY_STORE_BESIDE=1`) stamps the 64 KiB block at once, at every address of its page; a title write into texture
  memory costs one fault, as it does today, and nothing else costs anything; (2) the remaining tells (ours,
  DirectStorage, mapping, landings: ~600 a frame) as now; (3) per-page view epochs for the expansion, so a mapping
  change elsewhere does not empty the per-thread cache. Not built; it needs its own verify (the guard must stay armed
  on every told texture: blocks opened by others without a tell would be a hole) and a whole-feature A/B.
- **Before-tells of our copies (fixed in 6f2fb12, built as textold-4/-5, not run):** in textold-1..3 our copies into
  title memory (`copy_mapped`) and landings (`write_mapped`) told before their bytes only (`watch::writing`); a refresh
  reading in the microseconds between could keep the old bytes until the next write there. Never seen: 0 untold, 0
  wrong same-bytes answers (verify: 18,200 answers in `tx-v2-s-ow`; the A/B's on phases: 1 in 32 checked, 0 wrong).
- **Nothing changed after the first read in 17 minutes of verify play**: the verify proves the tells were not
  needed for those textures more than it proves they are complete. A writer that starts writing textures later in
  the game (a movie, a CPU-locked texture: the inner lock's hook is off in this config) would be caught only by the
  safety net (up to 64 frames late) and then sent back to the guard. The read-once textures do change (our copies)
  and the tells caught those (`read on a tell`, `same-bytes ... told since`).

## 7a. The texture readbacks' wait for the mapping lock (for the coordinator; megafork item 3)

`texback::land` takes `watch::title_memory_reading()` (every remap anywhere) before it tiles a read-back texture into
title memory. Timed in textold-1/-2 (commit 87348ba) [M]:
- `tx-v1-s-prison`: landings in 1 window of 514 (6 a frame there), **0 on the submitting thread**.
- `tx-v1-s-ow`: **0 waits on the submitting thread** in all 591 gameplay windows; on other threads (the relay's
  landings) **1.22 ms a frame** mean, in windows of up to 18 waits a frame (1.8-2.9 ms a frame).
So on this branch it is not on the submitting thread; it costs the thread that lands read-backs about 1.2 ms a frame
in the open world. Narrowing it to `title_memory_reading_in(at, size)` of the allocation is a small follow-up for
whoever owns the relay (not built: items 1-3 first).

## 7c. The black marks of the in-place build (I2's corridor fault): what the told paths see [D, M where named]

- **The title's CPU-locked writes ARE told at their unlock today**, in every build with the ledger's told port: the
  port hooks the buffer unlock 0x144e8abe0 at its entry (`ledger/told.rs` `unlock_told`, installed in our runs: "told:
  an entry hook ... buffer unlock" in `tx-v2-s-ow`'s log) and tells `[R+0, R+0 + u32 R+0x18)` for every write window
  (mode != 1) through `told::tell`, which feeds the in-place arena's tells (`wcinplace::told`) and mine; the Bink
  plane flush 0x14532f140 is hooked the same way. (A first message of mine said the texture case was untold; that was
  wrong.)
- **What can stay untold in the arena:** (1) write windows that are never closed through that unlock (the lock
  meter's "never unlocks" callers 0x14173d3c0..d460, kept pointers the title writes frame after frame); (2) a
  texture window whose record's byte count (u32 R+0x18) is short of the texture (later mips or slices); (3) title
  stores outside any lock window or hooked memcpy. My verify does not see arena textures (`refresh_in_place` runs
  before it); in `tx-v1-s-prison` (in place + pull, verify, ran to frame ~13,590, past the corridor) view-memory
  textures changed after their first read 0 times, which points at the arena.
- **textold-6** (built beside a pictures run; commit below): `VICTORY_TEX_TOLD_TRACE=<address>,<bytes>` logs every tell,
  arena tell, title guard fault, lock window opened and arena texture read over the range (any mode, to look up the
  black texture's writers once I2's audit names it); `VICTORY_LOCK_TELL=log` installs the inner lock's hook (the
  unlock stays the told port's), keeps every write window until the told port's unlock names its pointer, logs
  windows still open after a frame (pointer, bytes, mode, caller, frames open, the staged texture under it) and
  texture windows whose byte count falls short of the staged texture under them; `VICTORY_LOCK_TELL=1` also tells every
  still-open window again at each frame (the console's meaning of an open write window; its cost, bytes told again a
  frame, is on its line); I2's `VICTORY_WC_TEXTURE_AUDIT=1` (d811c46) cherry-picked. Default off. Not run yet: it waits
  for I2's audit (`int-audit-s-prison`) to show untold arena changes.

### 7c.1 What the runs showed (01 Dec, 06:30-07:15) [M]

- **I2's five untold arena textures (`int-audit-s-prison`, integrate-6) were an artifact of the lock meter.** With
  `VICTORY_LOCK_METER=1` victory-hle's lockhook hooks the unlock 0x144e8abe0 first ("F23: buffer unlock hooked"), and
  the told port's entry hook on the same function is then refused ("told: an entry hook's bytes are not found once
  ... left out hook=\"buffer unlock 0x144e8abe0\" hits=0"): no write window of the title was told at its unlock in
  that run. Tonight only `int-audit-s-prison` and `int-audit-load-s-prison` (both `VICTORY_LOCK_METER=1`) had a told
  hook left out (every bench folder since 20:00 checked); runs with the copy-back census or back-on-map switches hook
  the inner lock only and left nothing out.
- **`tx-unmap-s-prison`** (textold-7, 22ed3e3, full S + `VICTORY_WC_TEXTURE_AUDIT=1` + `VICTORY_TEX_TOLD_TRACE` over the
  five textures + `VICTORY_UNMAP_TELL=1`, 600 s, complete, the folder's first run): the trace shows every write window
  of the five textures closing through 0x144e8abe0 with its true bytes and mode 2 (0x400000 for the 2048x2048 A8 mask;
  one window per mip for the 128x72 R32F textures: 0x9000 at +0x4900, 0x2400, 0x1200, ...), each told by the told port
  ("arena tell: the title's hooked writers") and then by our Unmap (always a null range: the whole texture). **Audit:
  0 changed with no tell over the whole run.** Unmaps 16.0 a frame, 0.96 MiB told a frame, all in the arena; the arena
  re-read 1.0 texture a frame (55 KB), the same the unlock tell alone causes: the Unmap tell adds no re-read here.
  stability.py: median 33.4 ms, p99 104.1, p99.9 516, over 100 ms 1.13 % (195 hitches) against `int-pic-full3-s-prison`'s
  36.2 / 87.9 / 155 / 0.43 % (49): not comparable (a cold first run, hitches at 52-74 s; the trace logging; the audit's
  hashing).
- **Our `ID3D12Resource::Unmap` was empty** (`resource.rs`); the title's unlock calls it with the written range (null
  here). `VICTORY_UNMAP_TELL=1` (22ed3e3, default off) tells it: the native form of the told port's unlock hook, which
  needs no patch of the title's code and cannot be lost to a byte clash.
- **`tx-audit-ctl-s-prison`** (textold-7 without `VICTORY_UNMAP_TELL`, otherwise as `tx-unmap`; quiet, complete, exit 0,
  07:20-07:32): all three told entry hooks installed; **audit 0 changed with no tell in all 135 five-second periods**.
  So the Unmap tell is redundant while the told port's unlock hook is in place; its only value is that it cannot be
  left out (byte clash, lock meter). Not proposed for merge. Corridor pictures clean (6850, 6950, 7050, 7100: the blue
  box full2 marked, wall above it clean), like `int-pic-full3`: no marks on a quiet machine. fps 28.6 / 34.9 ms with
  audit and trace on (not a timing figure). The trace over the five textures' range shows ~110k "the card's writes
  landed" tells in arena blocks beside the R32F textures (buffers): card tells in a texture's 64 KiB block are common,
  so candidate (A)'s neighbour case has material [M; whether they cause wrong uploads is for the race log].
- **textold-8** (c11c918, on 8921354 = I3's 97dcade `VICTORY_DUMP_FRAMES`; diagnostics; built 07:35):
  `VICTORY_WC_TEXTURE_RACE=1` (`texrace.rs`, default off, no hook) logs (A) every arena upload whose host copy may hold
  card texels (copy/resolve destination, render/depth target or UAV, or a card tell newest over its blocks), named
  with the newest tell over its 64 KiB blocks (who, range, frame, inside the texture or only in its block), and (B)
  every read on a tell hashed again a frame later, a change with no newer tell named. A told entry hook left out now
  logs at ERROR. Runs: `tx-marks-s-prison` (mine: quiet, full S as full2 + RACE + AUDIT, full2's 42 captures, 600 s)
  and I3's `int-marks-load-s-prison` (same build, beside a load, target dumps).
- **What keeps the baseline from doing this** [D, I]: in copy mode the card's texture writes never reach title memory
  (only read-backs land there), a texture is refreshed only on a title write (guard/watch fault, hash change), and
  refills skip textures whose host copy is card-written (`host_wrote`, `title_written`). In place any tell over a
  texture's 64 KiB block re-reads it, card tells (who 2) and neighbouring buffers' tells included, and
  `refresh_in_place` has neither exclusion (A); and the arena is write-combined card memory, which the baseline never
  reads, so a tell at the unlock's entry may precede the writer's WC drain (B).
- **Verdict on the Unmap tell (lead, 07:40):** on the shelf, not for merge (the control reads 0 with the unlock hook
  alone). Run labels: `tx-unmap-s-prison` (with), `tx-audit-ctl-s-prison` (without).
- **How `tx-marks-s-prison` is read** (`fault-sites\tools\tx_race.py <bench folder> --ops <captures folder>`): log (A)
  first, uploads over possible card texels a frame, split by what caused the re-read (the newest tell over the
  texture's blocks: a card tell inside the texture, a card tell of a neighbour in its 64 KiB block, the title's or
  ours inside / neighbour, a first read); the textures named (address, bytes, dims, format) and the programs that
  write and read them in the captured frames' listings (render target, UAV, reads), which says bake output or decal.
  The log counts an (A) upload only when the arena bytes differ from our last read of them (an unchanged read uploads
  nothing, except an exact refresh), so a quiet run with (A) events and clean pictures means the uploads land on texels nobody shows before the
  card writes them again (a target rewritten each frame), not that the same bytes go back. Then (B), stability.py,
  and the left-out hook check.
- **If card tells trigger the uploads, the rule "a card tell does not count for a texture" and what could go wrong
  with it (written before building) [I]:**
  1. A card write through **another resource over the same memory** (a buffer UAV or another texture placed at the
     texture's address, written in place into the arena) changes bytes the texture's host copy does not have; the
     texture must be read again, and the rule would leave it stale. So the exact rule is narrower: a card tell does
     not count for a texture **only when the card's write was into that texture's own host copy** (it is that
     resource's render target, UAV or copy destination), which the host copy already holds.
  2. Card read-backs landing in the arena are older than the host copy; if the title later writes part of such a
     texture, the read on its tell uploads the landed (older) card texels for the rest. Rare (a texture written by
     both the title's CPU and the card), but the log's (A) names would show it.
  3. The neighbour case is a different rule: a tell re-reads only the textures its byte range covers, not every
     texture in its 64 KiB block. Risk: a tell whose range is short of what was written (the unlock's u32 byte count
     below the texture: later mips or slices) is today covered by the block's width by accident; exact ranges would
     expose it. The verify/audit would show it as "changed with no tell", so it is checkable on the same run.
  4. Cost: exact ranges need a finer table than the 64 KiB generations (my 4 KiB table in `textold.rs` already does
     it for view memory); the card's ~395 tells a frame would each be stamped at 4 KiB granularity.
- **The marks stay unexplained** with complete tells; candidates sent to the lead and I3: (A) a re-read of arena bytes
  uploaded over texels the card wrote into the texture's host copy (render target, UAV, copy destination: in place the
  arena bytes never get them), triggered by a tell on its 64 KiB block or a new staging; (B) a tell counted before the
  write-combined bytes are visible to our reader (the told port tells at the unlock's entry; a preempted writer's WC
  buffers may not have drained).

### 7c.2 `tx-marks-s-prison`: the race logs on a quiet machine (textold-8, 12:05-12:17) [M]

Full S as full2, plus `VICTORY_WC_TEXTURE_RACE=1` and `VICTORY_WC_TEXTURE_AUDIT=1`, full2's 42 captures, 600 s, on the
quiet list. Complete, exit 0. It was the first run of the textold-8 folder.
- **Left-out hook check:** 0 ERROR lines. All four told entry hooks were installed (Bink plane flush, buffer unlock,
  generic lock, half-float fill).
- **(A):** 684 periods. Arena uploads were 0.275 a frame (an upload is counted only when the arena bytes differ from
  our last read). **Uploads over possible card texels: 0 in the whole run**: no copy/resolve destination, no render
  target, depth target or UAV, and no upload whose newest tell was the card's. Named cases: none. So the split by cause
  is empty, and the question "same bytes back or texels nobody shows" does not arise.
- **(B):** second looks 0.97 a frame, **0 changed with no newer tell**, 0 dropped.
- **Audit:** 0 changed with no tell in all 133 periods.
- **Pictures** (all 42 viewed as sheets; 6825 and 6850 cropped at full size): the corridor walk is covered from
  "Yo, why's everything running so late?" to "Oh, shit. So who they got me with now?", then gate A102 and the STOP
  sign. **Wall, door-frame and wainscot marks: 0 of 42.** The wall above the blue box beside the notice (7250-7300),
  the spot full2 marked, is clean. Warped planes (the known planes class) appear at 6800, 6850, 6875, 6950, 6975,
  7325, 7425, 7700, 7750, 7775 and 7800. **Two frames show dark shapes on characters, and in both a large warped
  plane crosses them:**
  - 6825: a dark vertical band on the guard.
  - 6850: blocky black blotches on the player's shirt and shoulder, and a black face, with a plank through her head.
  From pictures alone I cannot tell these from the "shapes on the player" of full2 and I's aged run. Listed for the
  picture fixers; not counted as marks.
- **stability.py:** median 33.3 ms, p99 81.1, p99.9 509, over 35 ms 24.1 %, over 50 ms 5.5 %, over 100 ms 0.63 %
  (114 hitches; the longest at 52-60 s, the cold start of a new folder). Captures and the audit are on, so this is not
  a timing figure. For reference: full2 33.6 / 101.9 / 40.4 % / 1.13 %; full3 36.2 / 87.9 / 56.1 % / 0.43 %.
- **Reading:** on a quiet machine neither candidate occurs: no arena upload lands on a host copy the card writes, and
  no read on a tell sees bytes that change afterwards. That fits "no marks when quiet". I3's loaded repeat on the same
  build (`int-marks-load-s-prison`) decides it:
  - Marks with (A) or (B) non-zero: the named textures and the fix rule.
  - Marks with both at 0: neither candidate is the cause, and the arena texture path is cleared (the audit already
    reads 0). The marks would then come from outside it (view-memory textures, or the planes class's geometry), and
    the dumps name the draw.
  No fix is built.
- **I4's `int-marks-load-s-prison`** (same build, RACE + AUDIT + dumps, a 10-job warm load beside it; I4's counts with
  `tx_race.py`, `integration.md` I4.8) [M, I4's]: 498 periods, (A) 0, (B) 0, 0 dropped, uploads 0.41 a frame; audit 0
  in 94 periods; no hook left out; wall and player marks 0 of 35 in the corridor span. **Not decisive: the load ended
  100 s into the run, before the corridor.** So the marks have not been reproduced since full2, quiet or loaded, and
  neither candidate has been seen once. A repeat needs the load to last through the corridor (frames ~6800-7700, i.e.
  past ~5 minutes into the run).

## 7b. Checked against the sibling fork's `DS_STREAM` (vicious-study, read with file tools only)

[D, `vicious-study\repo\crates\victory-gpu\src\dsstream.rs`, `victory-hle\src\modules\dstream\ledger.rs:370-388`,
`texture.rs:1725-1730`] Their rule spares only the **turn/hot hashes**, and only where the guard was still asked and
said unwritten, for a texture whose every 64 KiB page is in their book of DirectStorage pages, "clean" (no other
writer of ours since), **shown at exactly one title address**, and GPU-only by the title's page table. Differences
from `VICTORY_TEX_TOLD=1`:
- They keep the guard asking (the 142 a frame indoors that find nothing); ours removes it too.
- They refuse any page shown at a second address. In our runtime nearly every streamed page is shown twice (the
  title's CPU view stays mapped in our records: coder K's `VICTORY_GPU_ONLY=1` admitted no copy at all for that reason,
  pc-like-memory runs 140/142), so their rule would spare little here. Ours instead stamps a tell at every address of
  its pages (`inplace::try_pages_of`) and so covers writes through another view; that costs a views lookup per tell
  through a page shown twice (counted on the line).
- They rely on "every writer of ours tells the book" and on GPU-only status; we rely on every writer we know of
  telling (ours, DirectStorage, the title's hooked writers), the verify, and a safety net.
- Not measured there (a counter only). Their RAM release (`DS_STREAM_DROP`) is off in their release for hitching.

The two smaller removals of the same study: **`GPU_RO_SKIP`** (no shader-write declarations into title memory mapped
GPU-read-only) and **`MERGE_ONCE`** (no repeated merge under flights' writes) touch the buffer copies' card stage and
the flights' merges, **not the texture paths** read here (`texture::Staging::refresh_timed`, `unchanged`); they are
for whoever owns "declaring shader writes" (2.0-3.1 ms) and "title bytes under flights' writes".

## 8. DirectStorage straight into card-visible memory (analysis only)

**Today's path of a streamed level's bytes [D]:** file -> our worker's buffer (`read_source`) -> zlib/BCPack decoded
by our worker straight into the pool page through our section view (`xmem::page_window`) -> **title memory** (the
pool page; the title sees it at its GPU-view address) -> at the texture's first refresh our CPU reads all of it again
(`copy_mapped` or a read in place), hashes it and **detiles** it into the staging buffer (upload heap) -> the card
copies the staging buffer into the texture. So every streamed byte is written once and read once by the CPU in title
memory, then written again into upload memory.

**What decides whether the bytes must rest in title memory: does any title code read them?** [D, static + earlier
meters]
- F24 (analyst 10): streamed texture levels live on pool pages the title's own page table marks GPU-only (bit 62
  clear): the title maps them only at GPU-view addresses, which are CPU no-access on the console. So **no title CPU
  code reads (or writes) them** on the console; it cannot.
- Coder G's page-kinds meter (run-138): title-code writes on GPU-only pages 0. The kind-0 touch sampling (K) bounded
  CPU touches of texture-copy pages to 74-121 MB of 1.9-2.9 GB, and those touches include our own reads.
- The load-read meter (the direct measurement of title reads of DirectStorage loads) is parked: guard pages on
  shared views changed what the title sees (run-133 died). Not re-run here.
- So for **streamed texture levels**, the only reader of the bytes in title memory is **us** (the detile at the first
  refresh, and since nothing changes them afterwards, never again: section 1.2). Other DirectStorage loads (models,
  resource-file chunks, CPU-side data) are another matter: their CPU-view pages are read by title code (pc-like-memory
  "resource-file chunks ... CPU reads exist").

**What it would take, for streamed levels only:**
1. *Know at the request that it is a texture level, and which.* The destination is a GPU-view address (or a page list
   for one); the title's level allocator (0x14034bc70) has returned it and its free (0x1403716a0) ends it (F25). Our
   runtime records every placed texture (`resource::texture_memory`), but the level's D3D12 object may be made after
   the request; at completion the destination can be looked up among placed textures, and a request whose
   destination no placed texture covers yet must keep today's path (counted).
2. *A card-visible destination per physical page, not per address* (the title shows one pool page at several
   addresses; R2's "card memory per physical page" design, refresh-work.md R2.2, is the same need): a write-combined
   upload heap mirroring the pool section, or (better) the texture's own default-heap memory.
3. *Detiling on the card.* Today detiling is CPU work (`victory_formats::texture::Layout::detile`, per console tiling
   mode). Writing the tiled bytes straight into a card buffer means detiling with a compute shader (one per tiling
   mode the title uses: the layouts in `victory_formats`), or (where the layout allows) a reserved/standard-swizzle
   texture mapped over the bytes. This is the largest piece and needs its own verify (card detile vs CPU detile, byte
   for byte).
4. *What stays in title memory.* If no title code reads the pages, the pool page need not hold the bytes at all;
   but our other consumers do read view memory (the ledger's nets, window refreshes over the GPU view, copy-backs that
   merge into physical pages). They would have to treat "level pages" as card-only (no CPU side). A single CPU read of
   such a page by the title (a mistake in F24, a debug path) would see zeros: the verify mode must keep writing title
   memory too and probe CPU-view reads (a working-set sample as K's touch sampler, not guard pages, which failed).

**What it would remove** [I]: for each streamed level, one CPU read of its bytes (the first refresh's copy/hash/detile)
and one CPU write (the staging buffer), i.e. the CPU side of "first reads" (0.04 a frame indoors; the open world's
figure is in section 1.2). On the submitting thread's path that is the first read's share of the texture stage, which
section 4 measures after the told path removed the rest. Whether it is worth the card detiler depends on that number.
