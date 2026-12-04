# Refreshes and card copies by class (engineer R, 2026-11-30)

**Status:** final. Items 1 and 2 done on S prison, X prison, X open world; item 3 (`VICTORY_POOL_PULL`) built, verified,
gated, pictures viewed, and measured on all three (the X open-world trace not walked: section 5).

Branch `refresh-work` (worktree `candidate-5080-refresh`, from `serial-inplace` 67a2be5 + merge of `copy-back` fc0cf66:
2a1adfc; + merge of `main` 64ad399, the missing-heads fix: 7d49c27). Not pushed. Commits: **15f41fc** (`VICTORY_REFCLASS`
accounting + `VICTORY_POOL_PULL`), **a88bba2** (pull: pool card-unknown marks skipped), **4f63d6a** (pull: CPU side copied
by the card too). Builds (diag): `refresh-1` (accounting only), `refresh-2` (+ pull), `refresh-3` (+ mark skip, never
run), `refresh-4` (+ missing-heads fix), `refresh-5` (+ CPU side: the final one). Runs `ref-*`. Tools
(`fault-sites\tools\`): `refclass_lines.py <label>` (the 1-s meter lines averaged), `crit_refclass.py <label>` (the trace
walk by class). Summaries of the analysed traces: `serial-traces\ref-*.refclass.txt|json`, `ref-*.crit_ab.txt` (the
.bin files deleted). Tags: **[M]** measured (run named), **[I]** inferred.

**Builds without the missing-heads fix (picture verdicts void, counts and timing stand):** refresh-1 (`ref-warm1-*`,
`ref-c1-s-prison`, `ref-c1-x-prison`, `ref-c1-x-ow`), refresh-2 (`ref-pv1-s-prison`, `ref-cc1-s-prison`,
`ref-pp1-s-prison`). Everything from refresh-4 on has it (`VICTORY_BAKE_CHAIN ... prepared at creation` in every log).

## 0. Answer

1. **Accounted [M]** (sections 2-3; S prison / X prison / X open world). "Refreshes ahead of writes" (12.0 / 13.9 / 14.3
   ms walked) is spread over five classes of 1.3-2.8 ms each on the path: **textures 2.1 / 2.1 / 2.8, wc arena 1.9 / 2.2
   / 2.1, D/E 1.6 / 1.6 / 1.8, streaming views 1.3 / 1.5 / 1.5, the WC GPU views placeholder 1.3 / 2.0 / 1.8**, pool C 0.7
   / 0.8 / 0.7, and 2.8-3.4 ms of the stage's own steps (other callers' jobs 0.8-1.4, planning ~1, clean looks, asking).
   "Copies in the card's memory" (8.7 / 9.5 / 11.0 ms) = the send memcpy 2.5 / 3.2 / 3.0 (the WC GPU views 60-70 % of
   it), recording 3.0 / 3.0 / 3.3 (the wc arena's 160-175 one-run copies a frame ~1 ms), **declaring shader writes 2.0 /
   2.0 / 3.1 (mostly 55-83 MiB of pool lines marked card unknown by root UAVs)**, the rest 1.1-1.4.
2. **Waste by kind [M].** (a) Look-and-find-nothing: 4,400-4,600 of 5,200-5,400 refresh parts a frame take nothing (wc
   ~3,150, views 1,250-1,440), ~16-17 thread-ms. (b) Re-copy of unchanged bytes: 46 / 55 / 56 MiB taken a frame, of which
   39-99 % (by class, sampled dword compare; 60-89 % for the big classes) already held the same value; all of it goes up to the card. (c) Copied three
   times: 42 / 52 / 50 MiB a frame go title -> CPU side -> send memory -> card. (d) D/E reads 22-33 MiB of told runs to
   find 3.4-5.0 changed (the hold). (e) Pool C: told exactly once, 99.6 % of its told lines change, all forced whole by
   the card-unknown marks anyway: its compare, two CPU copies and the marks are pure overhead.
3. **Ranked (section 4)** by path ceiling: the wc arena in place (~3.5 ms, exists), the WC GPU views kept on the card
   (~3.5-5 ms, copy-back's "copy back on map"), textures told changed (~3.3), **pool C pulled by the card (~3 ms, built)**,
   an O(1) clean answer (views ~1.5; round 24's `VICTORY_CLEAN_COUNT` fails its verify here), D/E told once after the
   bytes (1.6). Only pool C's told-at-submit blocks can leave submission order (section 4).
4. **Built and measured: `VICTORY_POOL_PULL=1`** (section 5): pool C's told runs copied once, by the card, straight out
   of the title's own memory (no CPU read, compare or copy; no send memcpy; no card-unknown marks). Verify: 0 bytes
   different in 239 of 247 windows (0.1-0.4 bytes a frame in 8). Checks on the final build: told check PASS, card check
   THE BUG 0, pool K1/K2/K3 0. **S prison A/B, 11 pairs: frame -1.79 ms (se 0.26), median -1.83 (se 0.33); on the path
   the front -1.11 (0.35) and the card stage -2.01 (0.25). X prison, 11 pairs: frame -2.10 (0.75), median -1.82 (0.54);
   front -0.80 (0.16), card stage -2.00 (0.14). X open world: -0.94 to -1.21 ms by the phase fits (se 0.7-1.1).** Pictures viewed: prison 1750, 2825, 3950, the doorway guard
   (with his head) 5450-5950; X open world 2750, 3450, 4750. The doorway flicker the owner saw is in off phases too (section 7): baseline.
5. Tried and not kept: `VICTORY_AHEAD_SEARCH` (frame +0.71, se 0.45), `VICTORY_CLEAN_COUNT` (fails its verify).

## 1. How the two stages were broken down

`VICTORY_REFCLASS=1` (diagnostics builds, `crates\victory-gpu\src\refclass.rs`):
- every **part of a refresh** (`Shadow::update_free`, one per exempt/non-exempt piece; the in-place no-op counted too) is
  classed by the title address it starts at (the where-meter's classes, `ledger::wide::class_of`, plus FFX and in
  place) and by the stage the submitting thread is in; it counts parts, parts that took nothing, thread time on
  whichever thread ran it (and the submitting thread's share), bytes asked, bytes taken into the copy's CPU side (and of
  them into copies in the card's memory: they go up a second time), told bytes read and compared / found changed,
  bytes copied whole (memory not watched), clean looks (`nothing_new` said clean), and, one take in 16, how many of the
  bytes a take copies were already the same in the CPU side (dword compare before the copy);
- every **send to a copy in the card's memory** (`Host::card_before`: runs memcpy'd from the CPU side into the
  submission's send memory and copied by the card, word pairs scattered by a dispatch) is classed by address; the card
  stage's parts are timed (and are spans in the trace: "what changed", "taken", "the list", "shader writes declared");
- textures are their own class (time only);
- with `VICTORY_CRIT_TRACE` each part is an event with its class (`REF_PART`) and each submission's sends per class one
  (`CARD_CLASS`). `crit_refclass.py` walks every "refreshes ahead of writes" stage on the submitting thread: a moment is
  given to the class the submitting thread itself refreshes then, or, while it waits for (or spins beside) the helpers,
  to the classes of the front's parts running on other threads then (shared equally), or to the stage's own steps
  (clean looks, the write-watch asking ahead, planning, other callers' jobs). The card stage is walked by its sub-spans;
  "taken" is shared by bytes moved, "the list" by commands (runs + copies) [I: proportional, not timed per class].

Cost: a part is two QPC reads and a few relaxed atomics (5,000 a frame); the sampled compare reads 1/16 of the taken
bytes twice. With the trace the file is ~3x larger (2.7-2.9 GB for a 5-minute run).

Runs (refresh-1, baseline switches of the brief, `VICTORY_REFCLASS=1` + `VICTORY_CRIT_TRACE`, 300 s; X with the arena
tuning of copy-back §9 (its two demand windows armed at frame 2048 in the run)): `ref-c1-s-prison` (45.6 ms at 6.1k
draws; my own build overlapped its first ~3 minutes: only the frames after it are used: 128 1-s windows, 800 frames
walked), `ref-c1-x-prison` (50.8 ms at 6.9k draws; 600 frames walked), `ref-c1-x-ow` (to come).

## 2. "Refreshes ahead of writes" by class

Path ms = the walk (share of the stage's wall time on the submitting thread); thread-ms = all threads (the submitting
thread's own in brackets); bytes per frame.

| class: memory (who writes it) | told or discovered | S prison: path ms / thread-ms / parts (took nothing) | X prison: path ms / thread-ms / parts (took nothing) | taken MiB (into card copies) S / X | sampled taken bytes already the same S / X |
|---|---|---|---|---|---|
| **textures** (title textures; detiled and hashed) | discovered (write watch + hash) | **2.14** / 6.8 / 212 | **2.08** / 7.5 / 208 | - | - |
| **wc arena** (title CPU in lock windows: palette 0x142bd24f0, 0x14501ea20, job tree 0x1416ef290, 0x140b5c7b0; GPU via landings) | told by the lock hooks, delivered by kernel askings (mode 2) | **1.90** / 9.1 (1.3) / 3,537 (3,138) | **2.22** / 10.9 (1.6) / 3,515 (3,159) | 9.8 (8.6) / 11.9 (10.8) | 82 / 84 % |
| **D/E** dynamic data, slabs (ring 0x140031e30, flush helper, memcpy hooks, index builder 0x1450ebad0) | told (at allocation, then the hold re-tells 6 drains) | **1.63** / 2.7 (0.8) / 12 (5) | **1.61** / 3.2 (0.8) / 12 (5) | 3.8 / 3.5; **told read 27.8 / 21.6 MiB for 4.1 / 3.4 changed** | 78 / 66 % |
| **streaming views** (title streaming, CPU/GPU views of physical pages) | told, journal-fed | **1.29** / 6.3 (1.0) / 1,393 (1,312) | **1.49** / 7.3 (1.1) / 1,486 (1,412) | 3.5 (1.1) / 4.4 (1.3) | 80 / 87 % |
| **WC GPU views placeholder** ("elsewhere": 0xac..-0xaf.. S, 0xff../0x10.. X; GPU-written skinning/cloth/sim buffers landed back, title-written per-frame buffers) | discovered (guards / watch); our landings re-taken | **1.27** / 6.3 (1.0) / 21 (0) | **2.02** / 10.6 (1.7) / 26 (0) | **21.5 / 32.3** | 65 / 62 % |
| **pool C** constants, per-draw tables (pool cores 0x144d9d9a0/0x144e3cc00, upload_cb 0x144d9f500, table fill 0x144d9efd0, dynamic vertices 0x14517a290) | **told exactly, once, at the list's submission** | **0.72** / 1.7 (0.4) / 13 (5) | **0.78** / 2.0 (0.5) / 13 (5) | 4.8 / 5.2; told read = changed (99.6 %) | (lines compared: 0.4 % unchanged) |
| D/E holes, cached GPU memory, own, FFX | discovered / told | 0.27 / 0.8 | 0.24 / 0.7 | 0.8 / 0.5 | 93-99 % |
| other callers' jobs run here (the relay's landings) | - | 0.82 | 1.44 | | |
| planning (front spans), clean looks, asking ahead, job overhead, waiting | - | 2.01 | 2.00 | | |
| **stage walked** | | **11.96** (of it 3.73 waiting for helpers) | **13.88** (3.78) | **46 / 55** | |

Between the steps and the last refreshes: textures 2.5 / 2.3 thread-ms, wc 0.06 (stage "the last refreshes" 1.18 ms).

## 3. "Copies in the card's memory" by class

| part (ms a frame, submitting thread) | S prison | X prison |
|---|---|---|
| taken: CPU side -> send memory (memcpy) | 2.46 | 3.23 |
| the list: sends (CopyBufferRegion), scatter dispatches, hash passes, Reset/Close/ExecuteCommandLists | 3.04 | 2.95 |
| shader writes declared (`picked::declare`, `declared_writes`, card-unknown marks) | 2.00 | 1.97 |
| the rest (settles when results run low, the compare planned, card checks off) | 1.05 | 1.18 |
| what changed (dirty lists gathered) | 0.17 | 0.18 |
| **stage walked** | **8.71** | **9.52** |

| sends by class (per frame) | S: MiB (runs, pairs) / taken ms / list ms | X prison |
|---|---|---|
| WC GPU views placeholder | **21.0** (211, 13.7k) / **1.45** / 0.79 | **31.1** (227, 10.7k) / **2.19** / 0.84 |
| pool C | 4.8 (71, 0.8k) / 0.33 / 0.27 | 5.0 (71, 0.8k) / 0.35 / 0.26 |
| wc arena | 4.7 (**178 runs in 175 copies**) / 0.32 / **1.20** | 4.8 (155 in 159) / 0.34 / **1.04** |
| D/E | 3.8 (132, 10.0k) / 0.26 / 0.47 | 3.5 (132, 5.3k) / 0.25 / 0.46 |
| streaming views | 1.1 (30) / 0.07 / 0.20 | 1.3 (34) / 0.09 / 0.22 |
| others | 0.3 / 0.02 / 0.11 | 0.3 / 0.02 / 0.14 |

**Series X open world** (`ref-c1-x-ow`, 57.6 ms at 8.6k draws, 600 frames walked): front 14.26 ms walked = textures
2.76 (thread-ms 9.8 front + 3.7 between/last), wc arena 2.12 (9.9; 3,562 parts, 3,184 nothing), WC GPU views 1.84
(10.2; 29.0 MiB taken, 80 % sampled unchanged), D/E 1.75 (3.3; told read 26.0 MiB for 4.5 changed), streaming views
1.50 (7.0; 1,472 parts, 1,440 nothing), pool C 0.68 (1.9; 6.3 MiB, all changed), other callers' jobs 1.28, planning
1.07, clean looks/asking/overhead 1.0. Card stage 11.01 ms walked = the list 3.33 (WC GPU views 1.40, wc 0.89, D/E
0.64, pool 0.23), **shader writes declared 3.07**, taken 3.03 (WC GPU views 1.88, pool 0.44, wc 0.35, D/E 0.32), the
rest 1.38. Sends 42 MiB a frame: WC GPU views 26.2 (499 runs), pool 6.2, wc 4.8 (174 copies), D/E 4.3.

**The card-unknown marks over the pool** (`card unknown (round 20b)` line): root UAVs declared over the pool (533-606
a frame) mark **55 MiB (S, X prison) / 83 MiB (X open world) of pool lines a frame**, one atomic swap per 64-byte line
(0.9-1.3 M a frame), inside "shader writes declared" (2.0 / 2.0 / 3.1 ms); they exist only to force told pool runs over
those lines up whole, which every told pool run then is (5.9 MiB forced whole of 5.9 told, X prison).

## 4. What a native path removes, ranked (ceilings from the trace: path ms of the two stages, S / X prison)

A ceiling here is the class's own path time in these two stages (section 2's walk, section 3's shares); what a change
really removes is less (work reappears elsewhere, section 7 of the brief), and is measured only by an A/B.

| # | what | removes | ceiling (path ms) S / X prison | must stay in order? | status |
|---|---|---|---|---|---|
| A | **wc arena in card-visible memory** (`VICTORY_WC_INPLACE=1`, exists) | its refreshes (3,500 parts, 3,140 taking nothing), its 175 tiny sends a frame and their hash passes | front 1.9 / 2.2 + list 1.2 / 1.0 + taken 0.3 = **~3.4 / ~3.5** | no copies left to order; the frame throttle | exists; its +4 ms in `run_deferred` is engineer P's |
| B | **WC GPU views placeholder kept on the card** (GPU-written skinning/cloth/sim buffers: land them only when the title maps them, copy-back option 8, so the refresh never re-takes our own landings) | 21-32 MiB taken and sent a frame, 62-65 % of it unchanged | front 1.3 / 2.0 + taken 1.45 / 2.19 + list 0.8 = **~3.5 / ~5.0** | landings vs the title's own writes into the same pages ("both ways" pieces): land before a write window | not built (copy-back domain; design in copy-back-investigation.md §10) |
| C | **textures told changed** (per-block generations the title's hooks bump, as the in-place arena's `VICTORY_WC_TEXTURE_TELLS`) | reading and hashing textures that did not change | front 2.1 / 2.1 + last refreshes ~1.2 = **~3.3** | none beyond today's | exists for in place only; copy-path verify showed 0.003 misses a frame (needs its safety net) |
| D | **an O(1) clean answer pushed by the tells** for journal-fed memory (views, wc) | ~4,400 look-and-find-nothing parts a frame | views 1.3 / 1.5 (+ wc's, in A) | the journal's notes and bumps under its lock | `VICTORY_CLEAN_COUNT` (round 24) tried here: **fails its gate** (below) |
| E | **D/E told after the bytes, once** (at the writer's completion instead of at the ring allocation, so no hold) | 22-28 MiB of told runs read and compared a frame to find 3.4-4.1 (the graphics buffer's long job, a tail item) | **1.6 / 1.6** | ring entries rotate without fences: the tell must come from the writer | not built |
| F | **pool C pulled by the card** (`VICTORY_POOL_PULL=1`, built: section 5) | its compare, its CPU-side copy, its send memcpy, its card-unknown marks | front 0.7 / 0.8 + taken 0.33 / 0.35 + list ~0.2 + marks (most of the 2.0 ms "shader writes declared" [I]) = **~2.5-3 / ~3** | **no**: told after the bytes, written by nobody until our fence, not GPU-written; the card copy runs in the submission's own send list | built, verified, A/B in progress |
| G | the send memcpy for everything else ("taken" 2.5 / 3.2): copy the CPU side straight to the card (the CPU side is GPU-readable) | the second CPU copy | ~2.1 / 2.9 after F | **yes**: later preparations rewrite the CPU sides before the card copies (D/E rings, wc, title copies done by us): why `VICTORY_SEND_OWN` exists | not safe in general; F does it right for the one class where it is |

**D, measured (`ref-cc1-s-prison`, refresh-2, `VICTORY_CLEAN_COUNT=verify;VICTORY_CLEAN_COUNT_WINDOWS=1`, S prison, 240 s):**
the counter would answer 8,100 of 9,700 looks a frame clean (journal-fed 7,800), but its verify found **861 refreshes
it called clean that took bytes that DIFFERED** in 4 minutes (0-0.8 KiB a frame; samples in the streaming views:
copies 0x52d000000, 0x6e0000000, 0x658400000, 0x601c00000, 0x6cb400000, 1-1,223 bytes each). Its gate is 0; whether
these are races (a title write between the answer and the compare) or misses is not separable here. **Not safe as
built; not used.**

**What must stay in submission order and why** (as serial-stages §4, confirmed by the classes): the write-watch
askings (an asking resets the kernel's dirty state), the ledger drain (tells published in ring order), title copies
done by us (`Step::Copy`, in list order), landings of earlier flights before the refreshes of memory they wrote, the
per-submission send snapshot (`VICTORY_SEND_OWN`: later preparations rewrite the CPU sides), heap record rounds. Pool C's
told-at-submit blocks are the one class outside all of these.

## 5. Item 3: `VICTORY_POOL_PULL` (built; commits 15f41fc, a88bba2, 4f63d6a)

**What it does** (`crates\victory-gpu\src\host\pull.rs`; diagnostics builds, default off, live in a `VICTORY_AB` list).
Pool C's told-at-submit runs of the graphics buffer's copy (the 174 MiB buffer's pool part) are never read on the CPU:
- `Shadow::update_exact` hands the pool's told runs of that copy to the pull instead of `take_told` (no title read, no
  compare, no CPU-side write, no dirty run, so no send memcpy);
- `Host::card_before` records, in the submission's own send list and after every other send to that copy, a card copy
  per run from the title's own memory (the graphics buffer's committed 185 MB section opened once as a heap,
  `OpenExistingHeapFromFileMapping`, a buffer placed over it) into the card side, and (`VICTORY_POOL_PULL_CPU`, default
  on, 4f63d6a) into the copy's CPU side, so every CPU reader of it (the ledger's net, a later compare, a later told
  check) finds the title's bytes once the list has run;
- the root UAVs' card-unknown marks over the pool's lines of that copy are not made (a88bba2): 54-83 MiB of lines a
  frame, one atomic swap each, only there to force told pool runs up whole, which every pulled run is;
- the told check lets the pulled copy's pool ranges off by name (their CPU side is not the reference at the check,
  before the list runs); the card check judges them (card side against the title's bytes).

**Why it may run out of order** (the one class that can): a pool block is told at its list's `ExecuteCommandLists`,
after the title wrote it; nobody writes it again until the title's fence for the submissions that read it, which we
tell only after the card ran them; no shader writes the pool's told blocks before they are pulled (they are pulled in
the send list ahead of the submission's own lists). So a card copy at the submission's execution reads exactly the
block's final bytes, as the console's card does. What it trades: the CPU path read the bytes at our preparing; the card
reads them some milliseconds later (the verify below measures the difference).

**Verify (`ref-pv1-s-prison`, refresh-2, `=verify`: CPU path as before plus the pull into a ring, compared after the
card ran it) [M]:** 887 MiB compared over 247 windows (5.5 MiB a frame); **bytes different: 0 in 239 windows; 0.1-0.4
bytes a frame in 8** (the per-frame figures of the 247 one-second windows add up to 1.6), in 0.06-0.12 runs a frame: a few bytes the
title changed between our preparing and the card's run (by the counts, once every ~15 frames). Told check PASS 52/52,
card check THE BUG 0.

**Gate, mode 1 [M]:** `ref-pp1-s-prison` (refresh-2, pre-fix build: its pictures are void, its checks stand): told check
gate PASS 105/105, card check THE BUG 0 in 816 lines, **pool (bound) K1 0 / K2 0 / K3 0 in all 105 windows** (only K4:
card == title != the stale CPU side, as designed then). `ref-warm4-s-prison` (refresh-4, with the missing-heads fix and
the mark skip): pool K1/K2/K3 0 in 40 windows, THE BUG 0 in 296 lines, pool marks 0 (54 MiB a frame left unmarked);
told check gate FAIL in 8 of 40 windows, all wc let-offs "written after the drain" (the round-32/34 B0 phase of copy
mode, run-long when it occurs; 2,036 let off, all 2,036 taken by the copy 32 drains later, still different 0): not
the pool's.

**Timing, first build (`ref-ab4-s-prison`, refresh-4, S prison, `VICTORY_AB=20,VICTORY_POOL_PULL`, 420 s, trace on;
`crit_ab.py`, 11 pairs; `critfit.py`) [M]:**

| per frame, paired on - off (se) | |
|---|---|
| frame mean | **-1.20 ms (0.41)** |
| frame median | **-1.40 (0.35)** (critfit, draw-corrected: -1.22, sd 1.03, n 10, 9 of 10 faster) |
| submitting thread on the path | -1.78 (0.28) |
| stage "refreshes ahead of writes" | **-0.97 (0.07)** |
| stage "copies in the card's memory" | **-1.95 (0.04)**: "shader writes declared" -1.75, "taken" -0.21 |
| stage "gathering what to ask about" | **+0.77 (0.06)**: the ledger's drain +0.75 |
| title on the path | +0.34 (0.25) |

The +0.75 ms in the drain was the ledger's net (its 1-s lines: ~1.0-1.4 ms a frame and 1,200-4,400 finds in on phases
against ~0.3 ms and tens of finds in off phases): it compares exempt memory with the copies' CPU sides, and the pulled
copy's CPU side kept older pool bytes. Fixed in 4f63d6a (the card also copies the pulled runs into the CPU side);
remeasured on refresh-5 below. Many late phases of this run sat at the title's 33.3 ms pacing in both arms, which
compresses the difference.

**Gate on the final build (refresh-5, 4f63d6a) [M]:** `ref-warm5-s-prison` (S prison, checks): told check gate PASS 40/40,
card check THE BUG 0 in 290 lines, **pool (bound) K1 0, K2 0, K3 0, K4 0 in 40 windows** (the card side and the CPU side
both hold the title's pool bytes), the net back to 0.28-0.35 ms a frame with 1-53 finds. `ref-warm5-x-ow` (X open world,
checks): told check PASS 40/40, THE BUG 0 in 293 lines, pool K1/K2/K3 0 (K4 1,233 words in the first windows); 7.45 MiB a
frame pulled in **636 runs** (recorded in 0.99 ms: the open world's pool runs are three to four times more fragmented,
and each run is two card copies now).

**Timing, final build (`ref-ab5-s-prison`, refresh-5, S prison, `VICTORY_AB=20,VICTORY_POOL_PULL`, 420 s, trace on) [M]:**

| per frame, paired on - off (11 pairs; se) | |
|---|---|
| **frame mean** | **-1.79 ms (0.26)** |
| **frame median** | **-1.83 (0.33)** (critfit from the phase lines: like-for-like draws -1.62, sd 0.93, n 6, 5 of 6 faster; all phases draw-corrected -3.39, sd 5.41, n 11, 9 of 11 faster) |
| submitting thread on the path | -3.18 (1.44) |
| stage "refreshes ahead of writes" | **-1.11 (0.35)** (its own jobs -0.68, waiting for helpers -0.36, other callers' jobs -0.32) |
| stage "copies in the card's memory" | **-2.01 (0.25)**: shader writes declared -1.71 (0.06), taken -0.24 (0.03), the list +0.15 (0.13) |
| stage "gathering what to ask about" (the drain) | -0.10 (0.22): the net regression of the first build is gone |
| title's frame pacing wait | +1.14 (1.32): late phases sit at the title's 33.3 ms pacing, where a faster submitting thread waits instead |

**Timing, final build, Series X (refresh-5, X arena tuning, `VICTORY_AB=20,VICTORY_POOL_PULL`, 420 s, trace on) [M]:**

| per frame, paired on - off (se) | X prison `ref-ab5-x-prison` (11 pairs) | X open world `ref-ab5-x-ow` (11 pairs) |
|---|---|---|
| **frame mean (crit_ab, trace)** | **-2.10 ms (0.75)** | not analysed (trace kept, below) |
| **frame median (crit_ab)** | **-1.82 (0.54)** | critfit regression on phase medians: -1.21 (se 1.13) |
| critfit (phase lines): draw-corrected, all / like-for-like | -1.75 (sd 2.14, n 10, 8 of 10 faster) / -1.41 (sd 1.51, n 6, 5 of 6) | -0.94 (sd 2.30, n 11, 8 of 11) / -1.17 (sd 1.91, n 7, 5 of 7) |
| submitting thread on the path | -2.82 (0.57) | - |
| stage "refreshes ahead of writes" | -0.80 (0.16) | meter, phase means (not paired): refreshes 12.99 -> 12.11 (-0.88) |
| stage "copies in the card's memory" | -2.00 (0.14): declared -1.79, taken -0.21, the list +0.18 | meter, phase means: 10.94 -> 8.16 (-2.78) |
| stage "title bytes under flights' writes" | +0.15 (0.02) | meter: 1.97 -> 1.89 |
| card on the path | +0.26 (0.17) | - |


The X open-world trace (`serial-traces\ref-ab5-x-ow.bin`, kept) was not walked: the game slot was taken by other engineers' series until my budget ran out; `python fault-sites\tools\crit_ab.py ref-ab5-x-ow --skip 90` gives its paired stage table. Its frame figures above are the phase-line fits (critfit), its stage figures the 1-s meter lines averaged by phase (off 214 windows, on 232).

So the mechanism is as designed: ~3.1 ms of the two stages removed on the submitting thread (front -1.1, card stage
-2.0), of which ~1.8 ms reaches the frame in this run (the rest is absorbed by the title's 30-fps pacing in the light
phases). The card does ~5-6 MiB more copying a frame (system memory -> card and -> CPU side, ~0.4 ms of card time at
26 GB/s, while it idles ~20 ms a frame).

**Pictures, final build, viewed at full size [M]:** `ref-pp4-s-prison` (refresh-4: the pull with the mark skip, the card side as refresh-5's) S prison: 1750 (her face, hair), 2825 and 3950 (the player at the window: ponytail, shirt lettering, the yard inmates), 4950 (the closed door), 5450 and 5950 (the doorway guard with his head; the light streak at his shoulder is the baseline flicker of section 7). `ref-pp5-x-ow` (refresh-5, X open world, the pull on the whole run): 2750 (the stilt house, the player on the deck), 3450 (the player from behind at the rail, water, island, bridge, birds), 4750 (his face and hands close up, boats, the flag): no stray quads, no exploded meshes, faces and hair whole. (`ref-pp1-s-prison`'s pictures, refresh-2, are void: no missing-heads fix.)

## 6. The next ones tried

**`VICTORY_AHEAD_SEARCH=1`** (the coordinator's zero-code suggestion from the foxhound study: binary search of the
ranges asked ahead, already built, never measured). `ref-ahead-s-prison` (refresh-4, S prison, `VICTORY_AB=20,
VICTORY_AHEAD_SEARCH`, 420 s, trace on) [M]: frame **+0.71 ms (se 0.45)**, median +0.80 (0.47), 10 pairs (crit_ab);
critfit: paired draw-corrected -0.53 (sd 3.90, n 11), like-for-like +0.45 (sd 0.97, n 5, 1 of 5 faster); stage
"refreshes ahead of writes" +0.18 (0.15), the drain -0.06 (0.08). **No gain; leave it off.** (The ahead ranges are few
enough here that the linear scan costs nothing measurable.)

**`VICTORY_CLEAN_COUNT=verify`** (round 24's O(1) clean answer): fails its gate (section 4, D). Not used.

**Foxhound's card-run join** (PR #36, `card_before`): not ported. Our rehash runs are already joined per piece
(`VICTORY_CARD_REHASH_RUNS=1`) and sorted by `joined_piece_runs`; theirs only skips that sort when the runs come
sorted. The list part it touches is ~3 ms of which the wc arena's 175 one-run copies (1.0-1.2 ms) are the bulk, and
those go away with the arena in place (A). Its estimated saving (0.1-0.5 ms, inferred) is below what one A/B run here
can resolve (se 0.35-0.45 ms).

## 7. The doorway flicker (the owner's report): baseline, not the pull

`ref-burst5-s-prison` (refresh-5, S prison, `VICTORY_POOL_PULL=1;VICTORY_AB=20,VICTORY_POOL_PULL`, a capture every 10th
frame from 4900 to 6300; captures mapped to A/B phases by their write times against the phase lines: off 4900-5020,
**on 5030-5430**, off 5440-5820, **on 5830-6230**, off 6240-6300) [M, viewed]: the guard stands in the open door from
~5200 on. The shapes behind him (dark diagonal bars, light streaks over his shoulder, once a red/orange block) come and
go from capture to capture **in both phases**: e.g. off 5460, 5490, 5510, 5550-5570, 5590, 5630, 5660, 5690, **5710
(the red block left of the guard, as in the owner's screenshot)**, 5740, 5780; on 5270, 5280, 5310, 5390, 5860, 5890,
5900, 6010-6040, 6070, 6180, 6190, 6220. By eye about 14 of 39 off captures and 17 of 65 on captures show one: no sign
that the pull changes it in either direction (a by-eye count, not a measurement of its rate). Contact sheet of the
door region: `fault-sites\refresh-work-doorway-burst.png`. It belongs to the baseline, as the owner said.

## 8. Not done, caveats, notes for others

- **Not built:** B (the WC GPU views kept on the card: the copy-back team's "copy back on map"), C (textures told
  changed in copy mode), E (D/E told once after the bytes), the foxhound card-run join. A (the arena in place) exists.
- **The pull is diagnostics-only** (it opens the section through `inplace::place_graphics_section`, a diagnostics path);
  a release build needs that opening (and the section census it relies on) moved out of `cfg(diagnostics)`.
- **The pull's own cost grows with fragmentation:** 160-170 runs a frame indoors (0.2-0.25 ms of recording), 636 in the
  open world (0.99 ms: two card copies a run since 4f63d6a). Runs cannot be joined across gaps (a gap may hold another
  block's GPU-written bytes); `VICTORY_POOL_PULL_CPU=0` halves the commands but brings back the net's +0.75 ms.
- **The verify's few differing bytes** (0.1-0.4 bytes a frame in 8 of 247 windows) were not traced to their blocks (no
  samples kept). The card reads at the submission's execution, the CPU path read at our preparing; the console's card
  also reads at execution.
- **Accounting caveats:** "taken" and "the list" are shared out by bytes and commands, not timed per class; the
  front's tail is shared equally among the parts running then; `ref-c1-s-prison`'s first ~3 minutes overlapped my own
  build and were left out.
- **For engineer P (found in your areas):** "copies in the card's memory: shader writes declared" was 2.0-3.1 ms a
  frame of the submitting thread, mostly the card-unknown marks over the pool (the pull removes them for the pulled
  copy); the ledger's net (in the drain) compares exempt memory with the copies' CPU sides, so anything that stops
  writing a CPU side (in place, a pull) must keep it current or the net finds everything (+0.75 ms here); the "other
  callers' jobs run here" inside the front cost 0.8-1.4 ms of path (serial-stages' WIDE_OWN item).
- **Slot etiquette, owned up:** my refresh-4 build (12:45-12:49) overlapped the first ~1-2 minutes (loading) of
  `sub-p2-off-prison`, and a trace analysis of mine overlapped the first ~2 minutes of `pl-base-1` (15:25-15:27); from
  then on I used a slot-holding wrapper as engineer P's `quiet.ps1`.

## 9. Recommendation

1. **Ship `VICTORY_POOL_PULL=1` into the baseline set** once its release-build path exists: -1.8 / -2.1 / ~-1.0 to -1.2 ms a frame
   (S prison / X prison / X open world), checks clean, pictures right, no order constraint.
2. **Next by size, all removals not moves:** the WC GPU views placeholder (21-32 MiB taken and sent a frame, mostly our
   own landings coming back; ceiling 3.5-5 ms): land on map, as copy-back §10 designs it; textures told changed in copy
   mode (ceiling ~3.3 ms; needs the in-place arena's tells and safety net on the copy path); the arena in place
   (engineer P's regression first).
3. **Then the clean answer for journal-fed memory**, but round 24's counter must first pass its verify (it does not).

# R2 (engineer R2, 2026-11-30): the pull in release builds, copy back on map, textures

Branch `refresh2` (worktree `candidate-5080-refresh2`, from `refresh-work` 4f63d6a; main d80c261 merged at 7f99da5).
Not pushed. Commits: **4f6b4cc** (item 1), **d798857**, **59df83d**, **eb54958** (item 2), **4231978**, **428283b**
(item 3: census, switch), 7f99da5 (merge of main). Builds: `refresh2-1` (diag, 4f6b4cc), `refresh2-2` (release,
4f6b4cc), `refresh2-3` (diag, d798857), `refresh2-5` (diag, 59df83d), `refresh2-6` (diag, + overlap census),
`refresh2-7` (diag, eb54958 + 428283b), `refresh2-8` (release + `frame-capture`, 428283b, every new switch off). Runs
`r2-*`. Tags: **[M]** measured (run named), **[I]** inferred.

## R2.1 Item 1: `VICTORY_POOL_PULL` in release builds (done)

**What changed (4f6b4cc).** The pull module (`host\pull.rs`), its opening of the graphics buffer's committed section
(`inplace::place_graphics_section`, `graphics_section_handle`) and its call sites (`Shadow::update_exact`,
`card_unknown_mark`, `Host::card_before`/`card_done`, the 5-s line) are out of `cfg(diagnostics)`; only the `VICTORY_AB`
pick and the told check's let-off stay diagnostics-only. Same behaviour, default off. The section registry it relies on
(`inplace` views and sections, registered by `XMemAllocatePhysicalPages`) was already in every build; the committed 185
MB section comes from the base set's `VICTORY_COMMITTED_POOL_MB=256`. One fix on the way: after the pull's card copies
the card side is put back in the state the sends left it in (it stayed in COPY_DEST with no barrier before the hash
passes later in the same list, which read pieces a send and a pulled run share). Also: `queue\behind.rs` `trace_head`
used the trace's list number, which exists only in diagnostics builds: release builds did not compile at 4f63d6a [M].

**Verified [M].** `cargo check --release` clean (no new warnings in the touched files). `r2-rel1-s-prison` (refresh2-2,
release, S prison, `VICTORY_POOL_PULL=1`, 300 s, complete): "the graphics buffer's section opened as a heap", 148-150
runs / 2.6 MiB a frame pulled in 6.4-7.0 submissions (recorded in 0.25 ms), refused 0, 27 MiB of pool lines left
unmarked, no error line. Gates on the same code in the diag build, `r2-gate1-s-prison` (refresh2-1, S prison, told check
+ card check): told check gate PASS 81 of 82 (the one FAIL is a wc let-off, "wc block told since the drain": the
baseline B0 phase of section 5, not the pool's), card check THE BUG 0 in 82 lines, pool (bound) K1 0 / K2 0 / K3 0 (K4
177 words in 5 pieces in one window during loading, as R saw in the first windows of `ref-warm5-x-ow`). Release builds
save frames only with the `frame-capture` feature: `r2-relpic-s-prison` (refresh2-2) saved none.

**Pictures, viewed at full size [M]** (`r2-pic1-s-prison`, refresh2-1, S prison, the pull on the whole run, warm folder):
1750 (her face in profile, hair, the street signs behind the glass), 2825 (the player at the yard window: ponytail,
shirt lettering, the yard inmates), 3950 (her backlit hair, the dorm and bunks), 5450 and 5950 (the doorway guard with
his head; the bright streaks right of the door are the baseline flicker of section 7). No stray quads, no exploded
meshes. The release-profile pictures (`r2-relcap1-s-prison`, refresh2-8, release + `frame-capture`) are queued.

## R2.2 Item 2: copy back on map (`VICTORY_BACK_ON_MAP=1|verify`): built and clean, but the class is physically aliased

### What was built (d798857, 59df83d, eb54958; every build, default off; `1` live in `VICTORY_AB`)

`host\backonmap.rs` with hooks in `shadow.rs` (`gpu_writes`, `take`, `copy`), `lockmeter.rs` (the inner lock's return,
now in every build when the switch is set), `watch.rs` (`title_memory_remapping_in`). For a **candidate** copy (a title
buffer's copy in the card's memory, >= 256 KiB, write-combined, outside the wc arena, not the graphics buffer): a
declared shader write only marks its 64 KiB pieces "card ahead" (no flight, hash, compare, fetch, merge or card-unknown
mark); a lock window (any mode) over the copy **or any other view of its pages** lands its card-ahead pieces before the
title has the pointer (a card copy into memory of ours, waited for, merged as the relay merges: a byte the card changed
against the CPU side wins) and hands the copy back to today's copy-back; a refresh about to take title memory over
card-ahead pieces lands them first; a mapping change over the copy or its other views does the same. A copy is refused
when another title buffer or a placed texture's copy lies over it or over another view of its pages, or another view is
not write-combined; it is looked at again whenever title buffers, placed textures or mappings changed (at most once a
frame). `verify`: today's copy-back plus the same bookkeeping, and at a window over card-ahead pieces the card's bytes
compared with title memory.

Note on the lock windows [M, Ghidra `out\0x145121690.c`]: for a direct address in the GPU view region
`[DAT_149e1dad0, +[DAT_149e1dac8])` the inner lock returns the address translated into the CPU view (`-
[DAT_149e1dad0] + [DAT_149e1dac0]`). So a window over a GPU-view buffer arrives at another address than the buffer's
copy. C2's census classified windows by the copies' own addresses, and its read probe armed only the copies' own pages
(`readprobe.rs` `arm_back`): neither covered the other views of the pages. The build here matches windows against every
view of a candidate's pages.

### Results [M] (S prison)

| run | build / mode | candidates | refused since the start (copies, MiB) | windows over a candidate | gates |
|---|---|---|---|---|---|
| `r2-bv1-s-prison` | refresh2-3 / verify (first rule: no page shown at another view) | 0 | shown at another view 60 (278), wc arena 48 (180), not wc 14 (35), graphics 1 (174), < 256 KiB 3,196 (17) | 0 of 386 windows a frame | - |
| `r2-bv2-s-prison` | refresh2-5 / verify (other views followed) | 13 copies, 13 MiB; 6.75 MiB a frame of declared writes | **another title buffer over it 41 (193)**, a placed texture's copy 6 (71), arena 48 (180), not wc 19 (38), graphics 1, < 256 KiB 3,206 (17) | 0 of 290 a frame; verify words 0 | - |
| `r2-bm2-s-prison` | refresh2-5 / **1**, told + card check | the same 13 (6.95 MiB a frame kept on the card) | the same | 0; refresh takes over card-ahead pieces 6 in the first second (first takes), then 0; given back 0 | card check THE BUG 0 in 81 lines, pool K1-K3 0; told check stale ranges 0 in all 81 windows, gate FAIL in 65 by wc let-offs (B0 phase, run-long; every let-off taken 32 drains later, still different 0): section 5's baseline phenomenon in arena memory, which the mode refuses; one run cannot say whether it comes more often with the switch |

The recheck costs 0.46 thread-ms a frame on the translating threads (`looked at again` 9-10 a frame), not on the
submitting thread [M].

### The census: who shares physical pages with whom (`r2-bv3-s-prison`, refresh2-6/-7, S prison, verify) [M]

The write-combined GPU views (the 1,790 MB GPU-view placeholder at 0xac2420000 on S, 3,378 MB on X: copy-back §2) are
mapped by the title's queue command `CopyPageMappingsBatchX` (`queue.rs` `copy_page_mappings` -> victory-hle
`xmem::map_alias` / `map_aliases`): pages of physical sections (`XMemAllocatePhysicalPages`, mapped first into pool
views by `XMemMapPhysicalPages[Scatter]`) are mapped into the GPU view, and **the same physical pages are mapped at
several GPU-view addresses**. The first 40 refusals for another title buffer, grouped by the buffer that lies over
another view of the refused copy's pages (writers from copy-back §2's pass census where the address matches, else -):

| buffer over the other view (span) | its copy | shader-written | refused copies whose pages it also shows | their writers (C2) |
|---|---|---|---|---|
| **0xac6160000..0xac9360000 (50 MiB)**, skinning output (`CS_PosOnlyLodSkinning`, `CS_PedStandardSkinning_*`) | card | yes | 10: 0xae88b0000+0xf0000, 0xae8a20000+0xe1000, 0xae9290000+0x2a3000, 0xaea1d0000+0xe6000, 0xaea870000+0x300000, 0xaeaf30000+0x1cc000, 0xaeb100000+0xe6000, 0xaeb1f0000+0x1cc000, 0xaeb550000+0x1cc000, 0xaeb720000+0x564000 (all shader-written) | screen probes (`CS_ScreenProbes_*`: 0xaeaf30000, 0xaea870000), ray-traced shadows / SSR (0xae9290000); the rest - |
| 0xaf4e70000..0xaf5a70000 (12 MiB), blend shapes / secondary motion | card | no (this run) | 0xaf1450000+0x60000, 0xaec460000+0x5a42d2 | - |
| 0xae6b00000..0xae70ac5ac (5.7 MiB) | card | yes | 0xaeddf0000+0x800000, 0xaed210000+0x5a42d2, 0xaec200000+0xa0000 | - |
| 0xaee5f0000..0xaefdf0000 (24 MiB) | card | no | 0xaf3fb0000+0x6c0000 | - |
| 0xaf5b70000..0xaf7370000 (24 MiB) | card | yes | 0xaf3e30000+0x180000 | - |
| 0xaefdf0000..0xaf01f0000 (4 MiB) | card | yes | 0xae79b0000+0x2a3000 | - |
| 0xaeca10000..0xaed210000 (8 MiB) | card | yes | 0xacb060000+0x60000 | - |
| 0xae6550000.., 0xae8300000.., 0xaea2c0000.., 0xaed210000.. (5.7 MiB each) | card | no | 0xaf12c0000, 0xaf1220000, 0xaf1530000, 0xae6550000, 0xae7220000 | - |
| small nested buffers (0xacd990000+0xc3500, 0xae31e0000+0xe100, 0xac3360000+0x28000, 0xad23b0000+0x1cc, 0xae0b60000+0x200, 0xacf460000+0x3c00) | card, or not made | no | 0xaf05f0000+0xc00000, 0xaee5f0000+0x1800000, 0xae8300000, 0xae7d50000, 0xaec420000, 0xaf4e70000, 0xaeca10000, 0xac9360000 | - |

Reading [I]: this is the title's **transient memory reuse** (the console's aliasing): physical pages of the 50 MiB
skinning output are, at other GPU addresses, the screen-probe and ray-tracing work buffers of other passes; several
5.7-24 MiB buffers likewise share pages. On the console they are one memory. Here each title buffer has its own copy in
the card's memory, and the only thing that carries one buffer's GPU writes to an alias is today's copy-back: fetch,
merge into the physical page (title memory), the alias's refresh finds the page written, takes it and sends it up. That
is section 2's "our landings re-taken" (WC GPU views 21.5 / 32.3 MiB taken a frame, 62-65 % already the same). Keeping
one buffer's writes on the card (copy back on map) would leave its aliases with older bytes: that is why the rule
refuses them, and why only 13 small copies (13 MiB) qualify. Who reads: shaders, through each buffer's own copy; the
title's CPU was never seen reading these classes (C2 §8), but its probe did not cover the other views (above).

### The native layout this calls for (a design for the owner to decide; not built)

**Idea.** Mirror the console: card memory per physical page, not per title buffer. The GPU view region becomes card
address space whose 64 KiB tiles are mapped to card memory at the physical page they show, so two GPU addresses that
show one physical page are one card memory, and a shader's write through either is the other's at once. Nothing then
travels through title memory between aliases, and copy back on map applies to the whole class (only the CPU's lock
windows land).

**D3D12 objects, concretely [I].**
- Per physical section the title allocates (`XMemAllocatePhysicalPages`, `xmem.rs:881`, which already registers each
  section with `victory_gpu::title_memory_section`): one default (card) heap, `CreateHeap(the section's bytes rounded to
  64 KiB, D3D12_HEAP_TYPE_DEFAULT, ALLOW_ONLY_BUFFERS)`, made when a page of the section is first mapped into the GPU
  view (most sections never are), or per 64 MiB of a section to bound waste. Count and sizes per run: unknown here (the
  sections are logged at debug level only; `VICTORY_SECTION_CENSUS=1` lists them). Upper bound: the GPU-view
  placeholder, 1.79 GB (S) / 3.38 GB (X).
- The GPU view region: one reserved buffer (`CreateReservedResource`, a buffer, `ALLOW_UNORDERED_ACCESS`) over the
  placeholder (or one per 1 GB stretch). A title buffer at GPU-view address A is bound at
  `reserved.GetGPUVirtualAddress() + (A - placeholder base)` instead of its own copy.
- The title's mapping command (`CopyPageMappingsBatchX`, `queue.rs:1197`, today done at once through `xmem::map_alias`
  with every earlier submission run): also `ID3D12CommandQueue::UpdateTileMappings(reserved, tile (A - base) / 64 KiB,
  heap of the page's section, heap tile = the page's offset in the section / 64 KiB)`, in order on the queue; an
  unmapping maps the tiles to null. (Tile mappings onto a heap opened from title memory remove the device, `inplace.rs`
  header; these heaps are the card's own.)
- Barriers: one reserved buffer whose tiles are remapped needs no aliasing barriers (the queue orders
  `UpdateTileMappings` with the lists); UAV barriers as today [I].
- The CPU's writes (through CPU or pool views of the same pages): a refresh sends them once, to the heap at the physical
  offset, for all aliases (the CPU side becomes per section, or stays per copy as the sends' reference).
- The per-copy card buffers of title buffers wholly inside the region go, with their "before" hash twins, compare
  passes and the relay's landings; copies outside the region stay.
- What must stay CPU-readable: the readback rings (8-128 KiB) keep today's path; a lock window over the region lands
  the window's bytes from the heap (item 2's hook already does this).

**What it would remove per frame (ceilings from sections 2-3, S / X prison; ceilings are cost, not removable cost)
[M as accounted by R; the removal I].** Front (refreshes ahead of writes) WC GPU views 1.27 / 2.02 ms; card stage:
taken 1.45 / 2.19 + the list 0.79 / 0.84 ms; **~3.5 / ~5.0 ms of the submitting thread's path** (X open world 1.84 +
1.88 + 1.40 = ~5.1 ms); plus the class's share of the compare planning (0.70-0.74 ms a frame, all classes) and of the
hash passes after sends (2.4-2.6 ms, all classes); off the path the relay's landings and merges of the class (C2: 27
MB a frame fetched on S, 16.6 / 45.9 merge thread-ms a frame for all classes before X's demand windows) on a saturated
machine. The class's three-times-copied bytes (title -> CPU side -> send memory -> card) go for every alias but the
CPU's own writes.

**Risks and unknowns.**
- Card memory [I]: heaps mirror whole sections (or 64 MiB slices) the GPU view touches: bounded by 1.79 / 3.38 GB, to
  set against today's 1,536 MB cap of card buffer copies (`VICTORY_CARD_BUFFERS_MB`) and the 16 GB card.
- Mapping churn [unknown]: how many pages a frame `CopyPageMappingsBatchX` maps (texture streaming goes through it);
  each becomes `UpdateTileMappings` work. `VICTORY_REMAP_METER=1` counts the GPU view's copies of mappings: measure
  first.
- Textures in the region [M: 6 copies, 71 MiB refused for a placed texture's copy over them]: a texture over the same
  pages needs a reserved texture mapped onto the same heap (64 KiB-tiled or standard-swizzle layouts only), or keeps its
  copy fed by a card copy from the heap; it stays on today's path at first.
- The in-place wc arena and demand windows (engineer P) and the pool pull: other memory (arena kind 0x203000; the
  graphics buffer's own section) [M]; untouched.
- Ray tracing (off today): acceleration structures in the region would need their own placed resources; not looked at.
- A CPU read outside lock windows through another view: not covered by C2's probe; needs a probe over the other views
  before shipping.

**Smallest first step that proves it [I].** The section(s) behind the 50 MiB skinning buffer 0xac6160000 and its 10
aliases. (1) `verify`: make its card heap and a reserved buffer over the GPU-view stretch of the 11 buffers, mirror
`CopyPageMappingsBatchX` for those pages with `UpdateTileMappings`, and after each submission also copy the 11 copies'
shader writes into the heap (today's copies stay bound); compare, per alias, its copy's card bytes with the heap's at
the same physical pages; words differing counted (0 is the goal). (2) `1`: bind the reserved buffer's addresses for the
11 buffers, drop their copies' landings, A/B with the trace (targets: the card stage's "taken" and the front's WC GPU
views share).

**The 13 copies that qualify today** (6.95 MiB a frame of declared shader writes kept on the card, S prison; 7 copies,
18 MiB on X prison, where 49 copies / 323 MiB are refused for another title buffer and 6 / 115 MiB for a texture) [M]:
**not worth shipping on their own.** Second bit of the same-run A/Bs (R2.3): S prison frame within-cycle -0.53 ms (se
0.86, n 16, 7 of 16 faster; median +0.27), regression -0.42 (se 1.04), no stage moved beyond its se; X prison -0.37
(se 1.36, n 16, 6 of 16 faster). Keep the code (default off) as the land-on-window / land-before-take machinery the
physical-heap design needs.

## R2.3 Item 3: textures (census, then `VICTORY_TEXTURE_NET`)

**Census (`VICTORY_TEX_CENSUS=1`, 4231978 / eb54958, diagnostics) [M].** Every texture refresh that reads title
memory, by memory and by why it was read. `r2-bv3-s-prison` (refresh2-7, S prison, 64 windows): view-memory textures
hashed because the write guard saw a write: always changed (streaming; 1-25 MiB a frame); hashed **although the guard
saw none** (the rotating "turn" every 8 frames, young textures for their first 64 frames, hot ones): **13-51 MiB a frame,
0 changes found in all 64 windows**; the wc arena: one texture the title rewrites every frame (0x95d3a0000 /
0x95d430000 / 0x95d4a0000, +0xd900, a ring of three), 0.05 MiB a frame. So in copy mode the title's texture writers are
already told by the guard (every change was caught by a guard-flagged read); what the texture class costs on the path is
the safety net hashing unchanged textures. The net exists for writes through another view the guard does not see (the
boot and loading videos, `texture.rs` `hot_textures`): those are caught young or hot, which stays as it is.

**`VICTORY_TEXTURE_NET=1` (428283b; every build, default off, live in `VICTORY_AB` in diagnostics builds):** the turn
hash of a guarded texture the guard saw no write to every `VICTORY_TEXTURE_NET_FRAMES` (64) frames instead of 8; young
and hot textures as before. A texture that starts being written through another view late in its life is found up to 64
frames late instead of 8 (none found in any run here).

**Same-run A/Bs, two switches** (`VICTORY_AB=20,VICTORY_TEXTURE_NET,VICTORY_BACK_ON_MAP`, 600 s, trace on,
`crit_fit2.py --skip 90`, 32 phases each; summaries `serial-traces\r2-tn1-*.fit2.txt`, the .bin files deleted) [M]:

| per frame, bit on - off (se) | S prison `r2-tn1-s-prison` | X prison `r2-tn1-x-prison` |
|---|---|---|
| **frame, within-cycle mean / median (n 16)** | **-1.30 (0.63) / -1.11, 11 of 16 faster** | **-0.56 (0.95) / -1.40, 13 of 16 faster** |
| frame median / mean, regression over phases | -1.25 (1.04) / -1.93 (1.27) | -0.61 (1.77) / -1.89 (2.14) |
| submitting thread on the path | **-4.40 (1.36)** | **-2.85 (1.25)** |
| stage "refreshes ahead of writes" | -1.99 (0.38) | -1.70 (0.42) |
| stage "the last refreshes" (textures) | -0.73 (0.03) | -0.69 (0.03) |
| stage "the lists' steps" | -0.74 (0.22) | -0.42 (0.21) |
| of the front: waiting for the helpers / its own jobs | -1.57 (0.08) / -1.36 (0.33) | -1.48 (0.07) / -1.18 (0.30) |
| title on the path | +2.12 (1.26) | +0.45 (0.49) |
| texture refreshes, all threads (5-s lines, phase means) | 8.6 -> 2.9 ms | 10.2 -> 4.2 ms |
| hashes the guard did not ask for (census) | 20.9 -> 3.5 MiB | 19.7 -> 4.6 MiB |
| changes those hashes found (both arms) | 0 | 0 |

Reading: the submitting thread loses 2.9-4.4 ms of path; the frame shows -1.3 ms (S, se 0.63) and -0.6 ms (X, se 0.95;
median -1.4, 13 of 16 faster). In S much of it went into the title's pacing (many light phases sit at 33.3 ms; title on
the path +2.1). X open world was not run.

**Pictures, viewed [M]** (`r2-tnpic-s-prison`, refresh2-7, `VICTORY_TEXTURE_NET=1` the whole run, census on): 1750,
2825, 3950, 5450 right (faces, hair, shirt lettering, the guard with his head); 5950: a mottled dark pattern in the
doorway behind the guard, the baseline doorway flicker class of section 7 (seen in off phases there; this run had no
off arm to compare in); its census found 0 changes the slower net had to catch.

## R2.4 Not done, caveats, recommendation

- **Not done:** item 4 (R's rank 6, D/E told once after the bytes) and any work on `VICTORY_CLEAN_COUNT`; the X open-world
  A/B of items 2-3; the physical-heap design (R2.2) is a design, not built; the item 1 release-profile pictures
  (`r2-relcap1-s-prison`, refresh2-8 = release + `frame-capture` at 428283b with every new switch off) were queued at
  hand-back (see below if run).
- **Caveats:** `r2-bm2-s-prison`'s told-check gate failed in 65 of 81 windows by wc-arena let-offs that all resolved to 0
  differences (stale ranges 0): the run-long B0 phase R recorded; not attributable to the switch from one run. The
  census of who-shares-with-whom is the first 40 refusals of one S prison run. C2's read-probe evidence does not cover
  the other views of GPU-view pages (R2.2). The overlap recheck of `VICTORY_BACK_ON_MAP` costs ~0.46 thread-ms a frame on
  the translating threads while on. `shadow::others_over` is now unused (a dead-code warning).
- **Recommendation:** (1) ship `VICTORY_POOL_PULL=1` (release path done, gates clean); (2) `VICTORY_TEXTURE_NET=1` is the
  next measured removal (-1.3 ms S, -0.6 ms X frame; -2.9 to -4.4 ms of submitting-thread path), after an X open-world
  A/B and a burst picture A/B of the doorway; (3) do not ship `VICTORY_BACK_ON_MAP` alone; (4) the WC GPU-view class
  (~3.5-5 ms of path by R's accounting) needs card memory per physical page (R2.2's design): its smallest proof is one
  section, the 50 MiB skinning buffer and its 10 aliases, with a verify mode first.

### Queued when the PC was rebooted (R2's runs not finished; cancelled by R2 before the reboot)

- `r2-relcap1-s-prison` (item 1's release-profile pictures; its folder's warm-up `r2-relcap0-s-prison` ran):
  `powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 r2-relcap1-s-prison 300 "VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_POOL_PULL=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-r2-relcap1-s-prison;VICTORY_CAPTURE_FRAMES=1750,2825,3950,5450,5950" -Build refresh2-8 -Saves bench-saves -ConsoleProfile series-s -Who "CARD-SIDE COPIES - engineer R2"`
  (env `NO_COLOR=1`; run from the PowerShell tool). Everything else of R2's ran to the end and is analysed above.

Next for a fresh engineer (not queued): the X open-world A/B of `VICTORY_TEXTURE_NET` (as `r2-tn1-x-prison` with
`-Saves bench-saves-mandy`, the X switches, `VICTORY_AB=20,VICTORY_TEXTURE_NET`, build `refresh2-7`) and a capture
burst A/B of the doorway (frames 4900-6300 every 10th, `VICTORY_AB=20,VICTORY_TEXTURE_NET`) before shipping it. The
item 2 design's first step needs `VICTORY_SECTION_CENSUS=1` and `VICTORY_REMAP_METER=1` on one run to learn the
sections' sizes and the page-mapping churn.
