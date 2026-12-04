# Card memory (lane V1): keep streamed textures on the card, let other budgets give room back

Engineer V1, started 2026-12-01 ~22:40 (after the 20:30 reset). Owner's ask: "Streamed textures will cache in vram up to a
limit based on HW, other buffers will shrink too where possible to make room" - can we, Series X, city, stutter when
turning fast or moving. Marks: [M] measured (from logs/traces), [D] read in code (b594187), [I] inferred.

## Hand-over (keep current)

- **STATE AT HAND-OVER, 2026-12-01 23:22 (the owner restarts the PC ~23:30 to raise the commit limit to ~112 GB; my
  session ends with it).**
  - Built and committed: branch `card-room` commit **de3ee20** (b594187 + census + three switches, all default off),
    nothing uncommitted. Build folder `E:\crash\victory-scarlett-5080-runs\cardroom-1` is WHOLE: victory.exe
    (sha256 A2B208A3...E989F384) + victory.pdb; unit tests `cardroom` 2/2 passed (`tools\v1\test-1.log`).
  - **vr-census-x-city was queued at 23:17 and is cut off by the restart: it is LOST, do not read it as a result.**
    (It did start and ended incomplete, samples 0: folder `bench-vr-census-x-city` EXISTS -> re-queue as
    **vr-census2-x-city**. Smoke test only: 19 census lines written and parsed as designed; no room let-go in it.)
    Queue it again after the restart (the machine will be healthy: ~112 GB commit limit, so this baseline is NOT
    commit-starved like the owner's session; say so when comparing). EXACT command (PowerShell, run in background):
    ```
    $set = Get-Content E:\crash\victory-scarlett-5080-runs\fault-sites\tools\v1\set-census.txt -Raw
    & powershell -NoProfile -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 vr-census-x-city 600 $set.Trim() -Saves bench-saves-city -Build cardroom-1 -ConsoleProfile series-x -Window 1920x1080 -Who "V1 card memory census (X city baseline)"
    ```
    `tools\v1\set-census.txt` holds the -Set string: the lead's full list + X's three (arena 2199, arena window,
    demand readback) + VICTORY_REFCLASS=1 + the scripted city keys of the S city runs (VICTORY_KEYS_ONLY=1;
    VICTORY_KEYS_FRAME=6510-6545:S,6605-6635:L,6710-6750:W,6810-6845:D,6890-6925:W) + VICTORY_CARD_ROOM_CENSUS=1. The
    owner's hand-play keys (KEYS_FRAME=999999..., KEYS_ONLY=0) are left out on purpose. If the label folder
    `bench-vr-census-x-city` exists from the cut-off run, use a new label (e.g. vr-census2-x-city) - run.ps1 makes the
    folder; do not overwrite. Before queuing: one line to the lead (rule). Check env.txt after it starts.
  - Read the run with: `python fault-sites\tools\v1\censusread.py vr-census-x-city` (series every minute incl. the
    PC's commit left; let-go split mapped / not mapped / made-again-before; made-again by MB let go in between with
    the cumulative share = re-makes a cache larger by that much would have kept -> estimate for 3a; come-back rate of
    mapped vs not-mapped let-gos -> estimate for 3c unmapped-first; repeats -> 3c remade-last); then
    `python cardmem.py vr-census-x-city --summary` and `python hitchsplit.py vr-census-x-city`; `stability.py` for p99.
    Grep stderr.log for "left out hook", ERROR, device-removed first.
  - The lead's conditions for the two switch runs (X city with SETTLE + KEEP=raw:768 from the start; S city with the
    same): **only after the census gives real estimates for 3a and 3c and for SETTLE on S; at an upper bound of
    1-3 % of hitch time the lead will not spend two more Series X runs on a guess.** The report must also say: (1) with
    healthy commit, does the 88 % line still limit, how many re-makes - and if the owner's 44,346 was mostly the commit
    cap's doing, say so plainly (a PC finding, not a card-rule one); (2) S's 2.0-2.4 GB "kept for targets" phantom as a
    fault of its own: what SETTLE changes there and what could go wrong at a resolution change / late targets.
  - Already estimated from existing logs (`tools\v1\settle_s.py`): with SETTLE, S city net without the phantom peaks at
    71.1 % (up-census-s-city) / 74.1 % (pb-trial-s-city) against the 88 % line: **no room sweep at all on S** (they let go
    1.3 / 0.9 GB in the warm part, 82 / 47 MB came back). On X, SETTLE alone frees only 335 MB of net and would push raw
    from 94.9 % towards ~97 % at the end of the city session: on X use it only with KEEP=raw. Risk on S: after the settle,
    new targets (resolution change, late targets) find no reserve except the re-arm (512 MB for 20 s); X today has no
    target reserve at all (targets > 1.5 GB) and no X run failed on it, but no run changed resolution.
- (earlier) **State 2026-12-01 ~23:15: stage 2 under way (lead's go-ahead: ONE run, X city census-only baseline).**
  Worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-cardroom`, branch `card-room` from b594187, commit
  de3ee20 (module `crates\victory-gpu\src\cardroom.rs` + hooks in resource.rs, shadow.rs, residency.rs, lib.rs).
  Build `cardroom-1` DONE 23:13 (rc 0, 309 s, no new warning; sha256 a2b208a3...f384) through safe-build.ps1 with
  `tools\v1\build.sh 1 cardroom` (target dir
  `E:\crash\victory-scarlett-5080\target\cardroom`, log `tools\v1\build-1.log`, tests `tools\v1\test-1.log`).
  Run to come: `vr-census-x-city` (run.ps1, series-x, bench-saves-city, 600 s, window 1920x1080, build cardroom-1,
  -Set = the lead's list + X's three + VICTORY_REFCLASS=1 + VICTORY_CARD_ROOM_CENSUS=1; the owner's hand-play keys
  VICTORY_KEYS_FRAME / VICTORY_KEYS_ONLY left out: scripted run). Read it with `tools\v1\censusread.py`,
  `cardmem.py --summary`, `hitchsplit.py`. Then: estimates for 3a / 3c / SETTLE on S to the lead; the lead decides on
  the two switch runs.
- Switches built (all default off): VICTORY_CARD_ROOM_CENSUS=1, VICTORY_CARD_KEPT_SETTLE=1 (+ VICTORY_CARD_KEPT_REARM_MB,
  512), VICTORY_CARD_KEEP=raw:<MB>, VICTORY_CARD_DROP=remade-last|unmapped-first. What each does: the module's head
  comment. The census line asks "mapped" by the first page with VirtualQuery only (no lock of ours: callers hold the
  textures' table), 1 in 4 let-gos.
- Stage 1 (no game time) DONE and reported; lead's note on S1's attribution answered in section 2b.
- Headline: made-again is 9.4 % of X city's upload bytes and explains ~3 % (bytes rule) to ~11 % (free fit) of its
  hitch time; pipelines 56 %. Room to gain is small: ~0.4-0.6 GB by a raw-headroom line, 335 MB kept for nothing,
  ~1-1.5 GB of holes in our own texture heaps. The order of what goes (3c) may matter more than the room; the census
  (section 5) measures it.
- Tools written (read-only, in `fault-sites\tools\v1\`):
  - `cardmem.py <label> [--summary] [--table [--every N]] [--bins] [--csv f]`: what is on the card every 5 s from the
    existing lines, uploads by cause per 5 s against the present trace (hitches), correlations, least-squares split.
  - `hitchsplit.py <label> [--over 100] [--pad 0.05]`: warm hitches split by a pipeline made / shader translated in or
    just before them, budget moves, the bin's upload MB.
  - `binfit.py <label>`: per 5 s bin, hitch time without a pipeline regressed on upload MB by cause.
- Next (after go-ahead): worktree `candidate-5080-cardroom`, branch `card-room` from bench-build b594187; build
  `cardroom-1` through safe-build.ps1; first run = X city census (section 7). Before that run: commit, update this
  hand-over, one line to the lead.
- Corrections to the briefing, said to the lead: section 0.

## 0. Corrections to the briefing

1. [M] `lead-bench-x-play-city` ran **sections-12**\victory.exe (result.json), not bench-build-2 (bench-build-2 was built
   17:14, the run was 15:56-16:08). [D] `git diff 828be3b b594187` touches only bcpack.rs and dstorage.rs, so the
   victory-gpu card-memory code is the same; sections-12 was built 2 min before 828be3b was committed [I: same tree].
2. [D] The keep rule's `used` is not the system's figure: `resource::let_go_idle` passes
   `raw - pool::texture_room() + shadow::card_room_kept() + targets_room_kept()` ("net") to `vram_keep`. Same for
   `room()`. The system's own figure ("raw") is not looked at by either (VICTORY_VRAM_RAW_PCT unset, raw guard off).
3. [D] VICTORY_CARD_BUFFERS_MB / VICTORY_CARD_WINDOWS_MB are caps, not reservations: copies are made one by one up to
   them. The only reservation is `card_room_kept()` = min(cap, 1 GiB) - made - refused, counted as used by the texture
   rule [M: 335 MB on X all session]. And `targets_room_kept()` (3 GiB less the targets; it settles to 0 only once the
   targets hold half of it): 0 on X (targets 3.1 GB), **1.9-2.1 GB on S for the whole session** (targets 1.1 GB never
   reach 1.5 GB) [M: 2.0-2.4 GB "kept" on S].
4. [M] Mode 1's sections on the card: card tiles **359 MiB on X, 192 MiB on S** (297/710 in the env are the section
   sizes that choose the section, not what the card holds).
5. [D] The pipeline library is a mapped file in the PC's memory ("let go from memory so far 1,918 MB"), not card
   memory. Staging blocks (448 MB), send buffers (384 MB) and list scratch (210 MB) are upload memory (the PC's), not
   the card's budget.
6. [M] "797 pipelines made in play": I count **540** "host pipeline shaders=" lines from scene_at (1,902 from 30 s after
   the first world frame, 3,514 in the whole run) and 488 "shader translated" in the warm part.
7. [M] env.txt of the X city run also has `VICTORY_REFCLASS=1` (a meter) beside the lead's list; and the owner's input
   settings (`VICTORY_KEYS_FRAME=999999-999999:W`, `VICTORY_KEYS_ONLY=0`). result.json says window 1920x1080 while
   env.txt says VICTORY_WINDOW_MAX=960x540.
8. [M] **The X city session ran with the PC's commit nearly exhausted**: "left to commit" 0.5-1.7 GB (median 1.5 GB)
   all session; the texture pass was cut by the critical host-RAM cap (16 MiB a frame) in **12,386 frames** and by the
   soft one in 6,226. All Series X runs before the 20:30 reset had 1-4 GB left (x-prison 0 critical/19,055 soft,
   play2-prison 850/9,134, chk12b 409/12,035); runs after the reset have 24-27 GB left and 0 caps (demo-x-prison-1080,
   both S city runs). So the owner's session is not a clean baseline for the upload side, and the card memory change
   costs commit 1:1 [I, from the notes: card memory counts as process commit].

## 1. What fills the card on Series X

Source lines (all every 5 s, diagnostics build): resource "memory housekeeping: card ..." (net, raw, budget, room rule),
pool "texture blocks drained" and "texture page mappings" (heaps, holes, free pages), copystat "memory of textures"
(fills / targets), host "host copies in the card's memory" (card copies of buffers + windows), sections "card memory by
section" (card tiles), wcinplace "wc in place" (arena), copystat "memory, more" (depth twins, copies whose title memory
is not mapped), host "video memory as the system counts it", "the system changed the budget".

### 1a. The X city session (owner, hand-played, 11 min) [M]

Every 60 s, MB (s = seconds after the first housekeeping line; scene_at = 45 s):

| s | budget | raw (system) | net (rule) | net% | raw% | streamed copies | targets (+twins) | texture blocks | page heaps | free in blocks | free pages | card copies | room let go 5 s | made again 5 s |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 62 | 15209 | 10291 | 10866 | 71.4 | 67.7 | 3016 | 2428 | 1536 | 1920 | 55 | 212 | 1446 | 0 | 0 |
| 124 | 14420 | 12068 | 12072 | 83.7 | 83.7 | 4085 | 2987 | 2176 | 2304 | 87 | 164 | 1449 | 0 | 0 |
| 187 | 14420 | 13021 | 11921 | 82.7 | 90.3 | 3852 | 3045 | 2624 | 2688 | 49 | 129 | 1435 | 1095 | 6 |
| 251 | 14561 | 13240 | 12533 | 86.1 | 90.9 | 4394 | 3088 | 2624 | 2816 | 494 | 413 | 1410 | 456 | 10 |
| 314 | 14483 | 13414 | 12549 | 86.6 | 92.6 | 4357 | 3122 | 2688 | 2880 | 542 | 526 | 1406 | 0 | 15 |
| 379 | 14694 | 13447 | 12575 | 85.6 | 91.5 | 4371 | 3139 | 2688 | 2880 | 556 | 507 | 1402 | 0 | 49 |
| 444 | 14709 | 13551 | 12753 | 86.7 | 92.1 | 4015 | 3236 | 2688 | 2880 | 574 | 429 | 1402 | 0 | 41 |
| 510 | 14709 | 13564 | 12742 | 86.6 | 92.2 | 4406 | 3244 | 2688 | 2880 | 607 | 420 | 1402 | 0 | 113 |
| 574 | 14516 | 13602 | 12444 | 85.7 | 93.7 | 4003 | 3324 | 2688 | 2816 | 993 | 365 | 1403 | 0 | 48 |
| 640 | 14582 | 13697 | 11971 | 82.1 | 93.9 | 3631 | 3329 | 2688 | 3008 | 1224 | 707 | 1402 | 0 | 3 |
| 703 | 14532 | 13788 | 12623 | 86.9 | 94.9 | 4193 | 3354 | 2688 | 3008 | 1001 | 368 | 1402 | 0 | 6 |

Constant all session: WC arena in place 2,199 MiB; section card tiles 359 MiB; card copies 1,402-1,470 MB.

### 1b. What it adds up to (X city, warm medians) [M except where marked]

| what | MB | reserved vs in use | can it shrink at run time? |
|---|---|---|---|
| Windows's budget for us | 14,582 (15,209 at start; fell 842 MB in one step at 20:57:05; 90 moves of 270-840 MB in 11 min; min 14,367) | - | not ours |
| raw use (the system's count) | 13,445 = 92 % (max 13,793 = 94.9 %; creeps up all session) | - | - |
| our texture heaps: 42 blocks (2,688) + 47 page heaps (3,008) at the end | 5,696 | hold 4,197 of streamed copies; **1,499 free (26 %)**: 999 holes in blocks (37 % of the blocks), 366 free pages, empty heaps | the holes: only by moving pieces (pages: VICTORY_PAGE_MIGRATE exists, unmeasured; blocks: no mover) or by dropping copies |
| render targets and other host-written textures (with depth twins 184) | 3,139 | all in use (0 idle 30 s and held by nothing) | no (the title's targets) |
| WC arena in place (the title's own wc memory, a GPU upload heap) | 2,199 | the title's allocation, fixed size | no: the title maps its own memory onto all of it [D wcinplace.rs] |
| card copies of title buffers (~690) + windows (~715) | 1,403 | live copies; caps 1,536 + 768 | only by moving copies back to the PC's memory (bus reads per draw); the cold share is not logged |
| mode 1 section card tiles | 359 | the title's physical pages | no while mapped |
| room kept for card copies not made yet (accounting only) | 335 | **reserved against nothing** after the world-load burst | yes: settle it like targets_room_kept |
| not named by any line (swap chain, descriptor heaps, driver, our small buffers ...) | ~780 [I: raw less the rows above] | unknown | unknown |
| streamed copies whose title memory is no longer mapped (inside the 4,197) | median 745, max 1,539 (estimate, 1 in 16 sampled) | dead until the title maps them again | they are the room rule's natural first victims - but see 3c |

Rule against budget [M]: net sits in the 85-88 % sawtooth (median 85.7 %, max 88.5 %) = **our rule is the limit**.
At that moment raw is 90-95 % of Windows's budget: the gap between the two is our heaps' free space (median ~950 MB,
1.5 GB at the end) less the 335 MB kept. Windows's budget is ~0.8-1.1 GB above raw, and it moves by ±0.3-0.8 GB on
its own (other programs). Third limit [M]: the PC's commit (pre-reset 0.5-4 GB left).

The other X runs (all sections-12 or bench-build-2, Series X profile) [M], warm medians:

| run | budget | raw% (max) | net% (max) | streamed | targets | heap free (blocks+pages) | kept | room let go / sweeps | made again (host MB) |
|---|---|---|---|---|---|---|---|---|---|
| lead-bench-x-play-city | 14,582 | 91.9 (94.9) | 85.7 (88.5) | 4,188 | 3,139 | 574+378 | 335 | 15,737 MB / 31 | 4,172 (86,915 copies) |
| lead-bench-x-prison | 14,645 | 92.0 (93.3) | 85.6 (87.9) | 4,385 | 3,090 | 838+320 | 335 | 3,977 / 18 | 360 |
| lead-bench-x-play-prison (short) | 14,352 | 89.6 (90.3) | 86.5 (87.9) | 4,537 | 2,891 | 319+322 | 494 | 1,868 / 4 | 60 |
| lead-bench-x-play2-prison | 14,543 | 91.6 (93.9) | 85.9 (88.4) | 4,306 | 3,068 | 677+423 | - | - | - |
| lead-demo-x-prison-1080 (post-reset) | 14,554 | 90.7 (92.1) | - | 4,374 | 3,020 | 511+373 | 335 | 3,865 / 8 | 308 |
| r3-chk12b-x-prison | 14,544 | 90.3 (92.0) | - | 4,449 | 3,015 | 421+307 | 335 | 4,319 / 9 | 329 |
| r3-chk12c-x-prison | - | - | - | - | - | - | 335 | 4,474 / 9 | 303 |
| r3-chk12-x-off-prison | 14,541 | 90.5 (92.1) | 86.0 (89.1) | 4,313 | 3,017 | 445+414 | 335 | 4,342 / 9 | 318 |
| r3-chk12-x-prison | never reached the world (raw 5.3 GB) | | | | | | | | |
| up-census-s-city (S) | 15,209 | 69.6 (84.8) | 74.8 (88.3) | 4,244 | 1,151 | 39+797 | **2,431** | 2,237 / 5 | 82 |
| pb-trial-s-city (S) | 14,470 | 76.7 (84.9) | 81.3 (88.1) | 3,974 | 1,133 | 42+790 | **2,039** | 1,369 / 3 | 47 |

(- : not printed in my summary pass; the tool prints them.) Every X run reaches the 88 % line; only the city re-makes
much (4.2 GB of 15.7 GB let go came back, 26 %); prison re-makes 7-9 % of what goes. On S the room rule fires only
because 2.0-2.4 GB are counted for targets that never come (raw never past 85 %).

What cannot be read from existing lines: what the ~780 MB unnamed part is; how much of the card copies/windows is
cold; whether render targets alias on the console (one host copy each here); for a copy made again: how long after its
let-go, how many MB the room rule let go in between (the cache curve), whether its title memory was mapped when it went,
whether it had been made again before; per-hitch upload work (uploads are only counted per 5 s).

## 2. Pressure against the stutter (X city, warm part 665 s, 11,807 frames) [M]

Whole run: median 45.8 ms, p99 309 ms, 5.9 % of frames over 100 ms (stability.py). Time over 33.4 ms in all: 291 s, of
which **173 s is frames under 100 ms** (a slow baseline, not hitches) and **118 s is the 702 frames over 100 ms**.

Uploads in the warm part: 502,645 (31.8 GB): made again after let go 44,346 (2,981 MB = 9.4 % of the bytes, 8.8 % of
the count); first 150,889 (9,270 MB); other picked by index 232,011 (13,843 MB); the rest draw reads. (Host copies
made again: 86,915, 4,172 MB; all of them by the room rule, none by the idle sweep.)

Hitches over 100 ms (hitchsplit.py, a pipeline made or shader translated within the frame or 50 ms around it):

| | frames | time over 33.4 ms | note |
|---|---|---|---|
| with a pipeline / translation | 232 (33 %) | 66 s (56 %) | most of the 480-620 ms frames (VICTORY_PIPELINE_WAIT_MS=500) |
| without | 470 (67 %) | 52 s (44 %) | median 118 ms |

Per 5 s bin (cardmem.py, binfit.py): the no-pipeline hitch time follows upload volume (r = +0.61 with all upload MB,
+0.52 first, +0.49 other, +0.35 made again); the sub-100 ms excess does not (r = -0.20). A one-variable fit puts 1.17 ms
of hitch per MB uploaded (R2 0.37), 37 s of the 52 s on uploads; made-again's 9.4 % of the bytes is then **3.5 s**. A
free three-cause fit (R2 0.32) puts 4.4 ms/MB on made-again, 2.8 on first, ~0 on other: **13 s** on made-again.
Bins with the most made-again also have the most first and other uploads (the owner moving): confounded.

**So: re-uploads after let go explain about 3 % (bytes rule) and at most about 11 % (free fit) of the X city hitch
time (3.5-13 s of 118 s). Pipelines made in play are 56 %. The rest of the no-pipeline hitches go with first and other
uploads - the texture pass itself, which runs on the recording thread with up to 250 ms a pass (750 ms in catch-up)
[D draw.rs heap_textures] - and with things no line names.** The slow baseline (173 s) is not tied to any of these.
Caveat: the session ran commit-starved (section 0.8): the pass was capped at 16 MiB a frame in 12,386 frames.

"Other picked by index (levels judged anew, waiting levels, staging gone)" as a symptom of the pressure [M/I]: its
ratio to first uploads is the same with and without pressure - X city 1.49 (MB), S city (no pressure) 1.42, x-prison
1.35, pb-trial-s-city 1.36 (play2-prison 2.34 is the outlier) - and other/(first + made again) is lower on X city (1.13)
than on S. So it is not mainly the pressure; I cannot split its three parts from existing lines.

S city for contrast (up-census-s-city, post-reset, bench-build-2): 495 hitches, 108 s, of them 60 s without a pipeline,
made again 51 MB in all: no-pipeline hitches of the same size exist without any card pressure.

### 2b. How this meets S1's attribution (`fault-sites\the-line.md` section 6, read 2026-12-01; not edited)

S1 measured on Series S city (`sl-pieces-s-city`, VICTORY_CRIT_PIECES) that 23 of 64 frames over 100 ms are ONE
translated piece of 20-125 ms doing texture uploads on a translating thread ("the heap pass: textures" in the ped
skinning list, the early texture pass, bake uploads); slow pieces spend 12.2 s in heap-pass textures, 9.7 s in the
early pass, 4.8 s in bake uploads. That is the mechanism behind section 2's correlation [I]: a copy made again is one
more texture (fingerprint, host texture made, texels staged) in those passes, the same work as a first upload.
On X city, per 5 s bin [M]: frames over 100 ms against upload MB r = +0.66 (no-pipeline ones +0.62), against made
again after let go r = +0.45 by count, +0.37 by MB (no-pipeline +0.44 / +0.39). X uploads 2.4x the bytes of S city
(31.8 against 13.3 GB in 11 min), so that class should be larger on X [I]; re-uploads are 9.4 % of X's bytes.
How the lanes fit: S1 makes each upload cheaper for the frame (work off the list); this lane makes ~9 % of the uploads
(those after let go) unnecessary, plus their host-texture making and pool churn, and the time a re-made texture is
missing or late on screen. They add; if S1's D1/D2 land, the frame-time value of this lane shrinks further and what is
left of it is less CPU/bus/card work and less pop-in. Neither touches pipelines (56 % of X city's hitch time).

## 3. Design, smallest first, each behind its own default-off switch

Upper bounds are against the X city session: made-again = 4,172 MB host / 2,981 MB uploaded / 44,346 uploads; that is
3-11 % of its hitch time. Nothing below can take more than that share off the stutter.

### 3a. The keep/room line (`VICTORY_CARD_KEEP=raw:<reserve MB>`)

Today [D]: let go starts at net 88 % (idle 5 s, 95 %: 1.5 s), down to net 85 %; new copies admitted under net 90 %.
On 16 GB at Series X that leaves [M] 12 % of the budget (1.75 GB) unused in net terms, but only 5-10 % (0.8-1.4 GB) in
raw terms, because ~0.95-1.5 GB of our heaps are holes the system counts. Raising the net marks alone would push raw
past the budget (at 92 % net raw would be ~97-100 %), so the line must be set by raw headroom: let go starts when raw
leaves less than `reserve` under Windows's budget (or net 95 %), new copies stop at the same point, and nothing
changes while the PC's commit is pressured (residency::pressured()).
- Effect, upper bound: with reserve 768 MB, +~0.4-0.6 GB of streamed copies at the city median (+10-15 % on 4.2 GB);
  how many re-makes that saves depends on the re-use distance, not logged: [I] between ~5 % and ~30 % of the 4.2 GB
  -> at most ~1-3 % of the hitch time.
- Risk: raw nearer the budget. The budget falls by up to 842 MB at once (20:57:05); over budget Windows moves card
  memory to the PC's (runs 20/24: performance collapse), and a placement that cannot be made resident is the device-
  removed path. Raw already creeps to 94.9 % by the end of the city session with today's rule (holes grow); the pool cap
  (VICTORY_POOL_CAP=1, 95 % raw) only stops new blocks. Commit: each MB kept costs commit; pre-reset that would have
  pushed the critical cap further.

### 3b. Fixed budgets giving back what they do not use

| budget | can it give back at run time? | why |
|---|---|---|
| WC arena 2,199 MiB | no | the title's own allocation (XMemVirtualAlloc), the title writes anywhere in it; one GPU upload heap |
| section card tiles 359 MiB | no | the title's physical pages mapped onto them |
| render targets 3.1 GB | no | in use; smaller would be lower detail |
| depth twins 184 MB | no | needed while their depth textures live |
| card copies of buffers / windows 1.4 GB | only by demoting cold copies to the PC's memory | costs bus reads, a copy demoted while a list in flight reads it is a device-removed / stale-picture risk; the cold share is not logged |
| kept for card copies not made, 335 MB X / 2.0-2.4 GB S (`VICTORY_CARD_KEPT_SETTLE=1`) | **yes** | accounting only; let it settle to 0 after 20 s without a new copy, as targets_room_kept does; a later burst finds the card copy rule's own 97 % raw test |
| holes in texture blocks 0.6-1.0 GB, free pages 0.4 GB | **yes, by moving pieces** | pages: VICTORY_PAGE_MIGRATE (exists, never measured here) moves tiles of live copies, no re-upload; blocks: no mover - would be a new copy in a dense block + GPU copy + the existing "replaced by one with more levels" slot re-make path |
| spare empty blocks | already 2 above 85 % | - |
| pipeline library, staging, send buffers, list scratch | not card memory | the PC's |

- Effect, upper bound: kept 335 MB on X only counts if raw allows (combine with 3a); migration up to ~0.4 GB (pages)
  now, ~1 GB more with a block mover. Together with 3a at most ~+1.5 GB for streamed copies (+35 %).
- Risk: settle - a new area's card-copy burst then competes with textures (run 193's failure: copies refused, frame
  355 ms); migration - a tile moved while a list reads it (verify mode exists; device-removed or wrong texels).

### 3c. Dropping the right textures first (`VICTORY_CARD_DROP=...`)

Today [D]: least recently used first (tenth-of-a-second stamp), among copies idle >= 5 s (1.5 s) and 4 frames and held
by no list and no slot; ~440 MB a sweep; 31 sweeps in the city.
Options, cheapest first:
- `remade-last`: copies already made again once (HostTexture `remade`, exists) go after the others. 26 % of what goes
  comes back; if the same ones come back again and again this keeps them. Upper bound: the repeat share of the 86,915
  re-makes - not logged.
- `unmapped-first`: copies whose title memory is no longer mapped (median 745 MB, up to 1.5 GB in the city) go first.
  Warning [M, LAUNCH-OPTIONS.md of the klbf study]: letting them go at the unmap (VICTORY_UNMAP_EXACT=1) made "twice the
  textures again" on a big PC - the title maps them back at the same place. So only as an order under pressure, and
  only after the census says which kind comes back.
- size / cost: largest first frees the bytes with fewer copies (fewer re-makes counted, same bytes); cost to make again
  is ~ bytes (detile + upload) - no better proxy in the lines.
- Effect upper bound: all 4.2 GB in principle (order, not room, decides which 440 MB go), realistically unknown until
  the census. Risk: low - same holding tests as today (a copy any list or slot holds is never dropped), only the order
  changes; a wrong order costs re-makes, not pictures.

### 3d. Reserved twice / against nothing

- Kept for card copies not made: 335 MB X (3b). Kept for targets not made: 0 on X, **1.9-2.1 GB on S all session** -
  on S it is the only reason the room rule runs (2.2 GB let go, 82 MB re-made in S city). Fix = the settle in 3b
  (S would then let go less: a change on S, for the better, to be shown).
- Windows copied once per window where they overlap: 572 MB at the end of the city (4,748 MB over 4,176 MB of title
  memory) - mostly the PC's memory; the card's share (VICTORY_CARD_WINDOWS_MB=768) is not logged.
- Texture copies of bytes that also lie in the arena or a section on the card: needed (console tiling vs the host's).
- Our heap holes (3b): counted by Windows, not by our rule - the reason raw and net differ by 1-1.5 GB.

## 4. What "done" is

On a Series X city run (VICTORY_* full configuration, switch on from the start, post-reset commit state, warm part):
1. made again after let go (uploads and host MB) clearly down against an off run of the same script and build;
2. hitches (frames > 100 ms, time over 33.4 ms, p99, p99.9) not worse, and down where the re-uploads were;
3. no device-removed line, no E_OUTOFMEMORY, no "left out hook", no ERROR; raw never above Windows's budget (new line);
   commit headroom not driven into the critical cap by the change;
4. no texture stale or missing: pictures at full size on matched views (on vs off), especially after turning back to a
   place left a minute before;
5. told/card checks unchanged (VERIFY counters 0 as before);
6. Series S city: re-uploads, hitches and pictures unchanged or better.

## 5. Proposed first change (awaiting the lead's go-ahead)

Build `cardroom-1` (branch card-room from b594187) with:
1. `VICTORY_CARD_ROOM_CENSUS=1` (diagnostic, no behaviour change): a line every 5 s - copies the room rule lets go by
   (title memory mapped at let-go, sampled; made again before or not); copies made again by MB the room rule let go
   between their let-go and the re-make (< 256 MB, < 512, < 1 GB, < 2 GB, < 4 GB, more) and by seconds since let-go;
   raw, net, kept for copies, kept for targets, heap holes, free pages, commit left. One run of this turns 3a/3c's
   upper bounds into estimates (the MB-distance histogram is the cache curve: re-makes avoided by +X MB of room).
2. `VICTORY_CARD_KEPT_SETTLE=1` (3b/3d) - smallest behaviour change.
3. `VICTORY_CARD_KEEP=raw:<MB>` (3a), commit-gated.
4. `VICTORY_CARD_DROP=remade-last|unmapped-first` (3c) - built, run only if the census favours it.

Runs (three, X city 600 s and S city): (1) census only = baseline in today's commit state; (2) census + KEPT_SETTLE +
KEEP=raw:768 from the start; (3) S city with (2)'s switches. What they can show: a scripted path (bench-saves-city and
the key script), not the owner's fast turning; the room rule must be reached (every X run so far reached it; the
city re-makes most). What they cannot: the owner's own session, which also ran commit-starved.
