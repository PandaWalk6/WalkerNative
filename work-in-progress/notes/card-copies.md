# Copies in the card's memory, and the lists' steps (engineer CC, night of 2026-12-01)

**Status:** done (11:45). Mode 3 verdict corrected at 10:20 to warm phases (5.1); cc-ab5 read (5.6); cc-ab4
withdrawn; barrier groups closed (6.3); the city's long frames walked (6.4). Open: the value-wait diagnostic (6.4,
the lead decides); `spans.rs` per-frame figures committed (6137dd8), not built or run.

Branch `card-copies` (worktree `candidate-5080-cardcopy`, from `integrate` 81f13a5 + merge of `refresh2` 7f99da5 =
**be74aa9**). Not pushed. Builds (diag, `--features diagnostics`, 960x540 window): `cardcopy-N`. Runs `cc-*`. Tags:
**[M]** measured (run named), **[I]** inferred, **[D]** read in the source. Every frame-time number here is the
diagnostics build at a 960x540 window.

Working configuration of every run ("full S"): the brief's switch string (in place + pool pull).

Commits on `card-copies` (local, not pushed): be74aa9 (merge of refresh2), **4c929e6** (meters `host\ccmeter.rs`,
`HostList::prelude` split, `VICTORY_PRELUDE_FRONT`), **6c47b00** (`VICTORY_CARD_JOIN=1`), **1a1acd9** (`=2`),
**c905a23** (`=3`), **290aad0** (`VICTORY_CARD_EARLY`), **338e69d** (the card's own time for our lists), **22a09be**
(barrier census, `VICTORY_BARRIER_TEST` A/B-able; build cardcopy-6, 6.3), **6137dd8** (per-frame card spans; compile-checked only). All new switches default off. `cargo check --release -p victory` clean at c905a23 (02:58, 55 s; 71 warnings, none new in the
touched code). Builds: cardcopy-1 (be74aa9 + meters), -2 (6c47b00), -3 (1a1acd9), -4 (c905a23), -5 (338e69d).
Runs: cc-bd1-s-prison (breakdown), cc-chk2-s-prison (mode 1 gates), cc-ab3-s-ow and cc-ab3-s-city (mode 3 A/B),
cc-chk4-s-city (mode 3 gates), cc-ab4-s-prison (mode 3 A/B + corridor captures), cc-ab5-s-city (join vs early),
cc-pass-s-city (pass times). Commit samples at each cc- run start, via `tools\cc\sampler.ps1` (a copy
of I2's for cc- labels) into `commit-samples.txt`. Tools: `tools\cc\` (cclines.py, abmeters.py, build.sh, check.sh,
analyse.sh, walks.sh, q.ps1, requeue.ps1). Traces deleted after their walks; summaries in `serial-traces\cc-*.txt`.

Owned up: my first instrumented compile ran 01:08:12-01:12 beside I2's timing run `int-t6-off-s-prison`; stopped when
seen, reported to the lead (that pair is being re-run). Every build and heavy analysis since then goes through
`fault-sites\tools\safe-build.ps1`.

## 0. Answer

1. **The breakdown [M]** (section 1; S prison / S open world / S city, meters on the submitting thread, ms a frame):
   "copies in the card's memory" 4.5 / 4.7 / 4.5: the send memcpy 1.6 / 1.7 / 1.4 (of its bytes **67-81 % are the
   aliased shader-written copies**, R3's class; title-only D/E and views 3.9-6.3 MiB), the send list's fixed cost 1.05
   / 1.05 / 1.03 (**its own `ExecuteCommandLists` 0.65-0.67: 59 us a call, 11-12 calls**; resets 0.27, close 0.11),
   sends recorded 0.54-0.59, pull recorded 0.31-0.36, compare 0.5, declarations only 0.14-0.20. "The lists' steps"
   6.6 / 8.4 / 7.3: **preludes 3.2-3.7 (63-76 lists a frame of their own; a list reset is 20 us)**, CPU fills flushed
   1.2-1.7 (the pool's constant blocks copied a second time on the CPU: 2.8-5.6 MiB a frame), refresh steps 0.5-1.1.
   Not applicable or already done: GPU-read-only declarations (the title never maps memory GPU-read-only here), the
   title's buffer copies (already card copies), D/E pulled whole (told before the bytes, shader-written lines).
2. **Built [M]: `VICTORY_CARD_JOIN`** (default off): `1` the send list goes first in the submission's own call, ending
   with what the call boundary did (a full UAV barrier, every touched buffer back to COMMON); `3` and every prelude that
   comes out the same at the submission's start (24 a frame) is recorded into it instead of a list of its own.
   `VICTORY_CARD_EARLY` (moved preludes, no join) built to test the join's card cost.
3. **Gates [M]:** mode 1 (cc-chk2, prison) and mode 3 (cc-chk4, city): told check PASS 111/0 and 110/0, card check THE
   BUG 0, pool K1/K2/K3 0 (pool K4 bursts: the check's CPU-side snapshot racing the card's own write of it, not a byte
   a draw reads); the moved card fills' verify (`VICTORY_PRELUDE_FRONT=verify`): 0 bytes different. Pictures viewed
   right in both (warm frames only). Corridor black marks: 0 of 2 corridor frames in cc-chk2; the on/off count is
   cc-ab4's (5.5).
4. **Mode 3, frame time [M]** (diagnostics build, 960x540, same-run A/B, draw-corrected, **warm phases only**):
   **open world -0.07 ms (se 0.36, 11 pairs)**, **city +0.00 ms (se 0.39, 14 pairs)**: no frame gain in either scene
   (the open world's -1.01 ms reported before 10:20 came from cold phases of a first-run folder: corrected in 5.1). In
   the open world the warm p99 is **+7.6 ms worse** (se 2.3). Prison: cc-ab4 (5.5). On the path the submitting thread
   loses 1.3-1.8 ms in both (the lists' steps -1.0 to -1.4, the card stage -0.2 to -0.25, sending +0.2), and the card
   wait on the path rises +0.7 to +1.0 (se ~0.5): the saving comes back as waiting for the card. Whether the join
   causes that (the sends reach the card later) is cc-ab5's question (5.6). **Verdict so far: default off, not a
   candidate for the combined build** unless cc-ab5 shows the early send keeps the thread's saving without the wait.
5. **The card's time** (section 6): our send list 1.7-1.8 ms and compare 1.3-1.7 ms of true GPU time a frame in the
   city; the frame line's "busy %" is queue-clock time, not GPU work (an earlier "26 ms of title draws" was wrong and is
   withdrawn). **Clean spans (6.2): the city's card works ~20-26 ms of a 41-46 ms frame**, no submission over ~14 ms;
   by pass (serialized, upper bounds) 22.5 ms in ~9,100 small commands, no family over 5.6 % (6.1).
6. **Join vs early (5.6, cc-ab5):** +0.05 ms (se 0.47): the join does not cost card waiting; it saves ~0.5 ms (se
   0.42) of the submitting thread's processor time a frame, which the frame does not take. cc-ab4 (prison) withdrawn.
7. **Barrier groups (6.3): closed lead.** Ceiling +0.43 ms (se 0.43), card working time unmoved, pacing unmoved; the
   census finds only 2.3 % of the calls removable exactly.
8. **The city's >100 ms frames (6.4):** not card work; the submitting thread waiting on the title's wait-for-value
   (+36 ms over a usual frame, up to 344 ms), title work (+20), single lists translated for 0.16-0.41 s (+18), the
   submitting thread's own work (+13). A ~30-line diagnostic would say whether the value waits are ours (the unread
   mask, or a held part) or the title's.

**Recommendation:** `VICTORY_CARD_JOIN` stays default-off and out of the combined build (safe, no frame gain on warm
phases in the open world or the city, open-world p99 +7.6 ms). Next for stability: the value-wait diagnostic (8).

## 1. The breakdown, before building anything

### 1.0 What the existing full-S runs' meters already say [M]

Medians of the 1-s meter lines over the last 3/4 of three full-S runs on `integrate-1` (no trace, no REFCLASS):
`int-t5-on-s-prison` (S prison), `int-t4-on-s-ow` (S open world), `lead-city-s1` (S city). ms a frame on the
submitting thread (meters, not path):

| | S prison | S open world | S city |
|---|---|---|---|
| card stage (`card_before`): calls (submissions with sends) | 15 | 17 | 16 |
| - gathered (dirty lists) | 0.10 | 0.10 | 0.09 |
| - taken (send memcpy) | 1.93 (23.1 MB, 364 runs, 12.8k word pairs) | 1.46 (18.8 MB, 506 runs, 57k pairs) | 1.46 (19.6 MB, 526 runs, 42k pairs) |
| - sends and hash passes recorded (the send list) | 1.87 | 2.21 | 2.12 |
| - compare planned and recorded | 0.48 | 0.54 | 0.51 |
| hash passes / pieces / compare passes a frame | 116 / 2,516 / 115 | 122 / 2,111 / 129 | 88 / 1,785 / 115 |
| pool pull: runs, MiB, submissions, recorded ms | 182, 3.8, 6.2, 0.28 | 214, 5.4, 8.5, 0.33 | 204, 5.8, 8.2, 0.32 |
| "the lists' steps": `run_deferred` whole | 2.85 | 3.66 | 4.25 |
| - of it host steps (refreshes flushed first) | 1.27 (61) | 1.54 (81) | 1.52 (69) |
| - of it refresh steps batched | 0.57 (11.4k) | 0.97 (25.4k) | 1.16 (31.0k) |
| preludes (count; ms) | 64.5; 3.25 | 78; 3.81 | 63; 3.22 |
| - allocator reset / list reset / recording / close | 0.28 / 1.24 / 1.06 / 0.45 | 0.31 / 1.38 / 1.37 / 0.52 | 0.27 / 1.21 / 1.07 / 0.45 |
| the tail (last fills, fills' check) | 0.16 | 0.23 | 0.23 |

(Finer breakdown, the trace walk and the classes: 1.1-1.3 below.)

### 1.0b What I added to see the rest (build `cardcopy-1` = be74aa9 + meters; commit 4c929e6 has them)

`crates\victory-gpu\src\host\ccmeter.rs` (diagnostics), one line every 5 s `copies in the card's memory, finer (engineer
CC)`, and the fills' line:
- the send list's own steps timed and made crit-trace spans (`copies in the card's memory: the list: resets | sends
  recorded | pulled runs recorded | hash passes recorded | close | ExecuteCommandLists`); the declarations timed in
  three parts (views picked, the lists' writes gathered, card-unknown marks);
- what goes up, split by **shader-written copies** (a copy with a "before" hash twin: shaders write it, its sends are
  mostly the relay's landings taken again = R3's aliased class) against **title-only copies**, and by class;
- declared shader writes by class (ordinary / direct over the graphics buffer);
- preludes per submission and what they hold (barriers, twin copies, card fills; card fills only; barriers only), and
  how many belong to lists that name no texture an earlier list of the same submission names (the census for moving
  preludes to the submission's front);
- the lists' CPU fills by class of their source (sampled 1 in 8).
Cost: two clock reads per part per submission (~15 a frame), a hash-set of texture keys per list (~210 a frame), the
fills' class lookup on 1 in 8 fills (~1,750 a frame).

### 1.1 S prison, full S, the new meters (`cc-bd1-s-prison`, cardcopy-1, 420 s, trace + REFCLASS on) [M]

Run: complete, exit 0, whole-run 33.5 ms (the title's 30 fps pacing most of the time: S prison is not where a gain
shows). First run of the folder (cold): windows after the first 120 s of meter lines only. Its A/B bit was
`VICTORY_PRELUDE_KEEP=16` (bit 1); bit 0 = the working configuration. Averages of the 1-s lines, bit 0 phases (194
windows); ms a frame on the submitting thread (meters):

**"Copies in the card's memory" by step** (15.5 submissions a frame, 11.3 of them with a send list):

| step | ms a frame | count a frame | per item | what it is |
|---|---|---|---|---|
| shader writes declared | 0.14 | 15.5 | 9 us | views picked 0.002, the lists' writes gathered 0.074, card-unknown marks 0.067 (the pool's are skipped by the pull) |
| what changed (dirty lists) | 0.18 | | | |
| taken: the send memcpy | 1.59 | 22.7 MB, 419 runs + 27.3k word pairs | | CPU side -> the submission's send memory |
| the send list: resets (allocator + list) | **0.28** | 11.3 | 24 us | |
| the send list: sends recorded | 0.59 | 419 copies + pair/block dispatches + barriers | 1.4 us a copy | |
| the send list: pulled runs recorded | 0.31 | 189 runs (x2: card side and CPU side) | 0.8 us a copy | pool pull, 3.8 MiB |
| the send list: hash passes recorded | 0.15 | one ExecuteIndirect a list | | "before" hashes of shader-written copies |
| the send list: close | **0.10** | 11.3 | 9 us | |
| the send list: **its own ExecuteCommandLists** | **0.67** | 11.3 | **59 us** | a call of its own ahead of the submission's |
| compare planned and recorded | 0.51 | 115 compare passes | | after the lists, shader-written copies only |
| **stage, meter sum** | **4.53** | | | |

**What goes up, by kind of copy and class** (22.7 MB a frame):

| copies | class (writer) | MiB | runs | word pairs | share |
|---|---|---|---|---|---|
| **shader-written** (have a "before" twin) | elsewhere = the GPU-view placeholder (skinning/aliases; the relay's landings taken again: R3's 18.3 MiB group 1) | **18.34** | 266 | 21.5k | **81 %** |
| shader-written | cached GPU memory | 0.03 | 12 | 19 | |
| title-only | D/E (ring 0x140031e30, flush helper, memcpy hooks, index builder; told at allocation, held 6 drains, compared) | 2.76 | 98 | 5.7k | 12 % |
| title-only | streaming views (title streaming; journal-fed) | 1.14 | 37 | 0 | 5 % |
| title-only | D/E holes, FFX upload, elsewhere, cached | 0.39 | 6 | 57 | 2 % |
| (pool C) | pulled by the card, not sent: 3.83 MiB in 189 runs | | | | |

So 81 % of the send memcpy and of the hash passes and compares is the aliased shader-written class (R3's: card
memory per physical section removes it); what is left of the send memcpy for my stage is ~0.3 ms (4.3 MiB, D/E and
views). The fixed cost of the send list itself (resets, close, its own ExecuteCommandLists) is **1.05 ms a frame**,
of it 0.67 ms the extra ExecuteCommandLists call alone, whatever is sent.

**"The lists' steps" by step** (218 lists a frame):

| step | ms a frame | count a frame | per item |
|---|---|---|---|
| preludes, all | **3.39** | 65.7 (31.5 with card fills) | 52 us |
| - allocator reset / **list reset** / recording / close | 0.29 / **1.33** / 1.13 / 0.48 | 65.7 | 4 / **20** / 17 / 7 us |
| `run_deferred` whole | 3.02 | 218 | |
| - fills flushed by host steps (CPU fills: title memory -> the list's upload memory) | 1.19 | 67 host steps; 8,881 fills a frame | |
| - refresh steps batched / in place skipped | 0.54 / 0.17 | 12.2k / 6.8k | 44 / 25 ns |
| - planes, GPU-write steps, title copies on the CPU, placed copies | 0.41 / 0.07 / 0.04 / 0.07 | 2.9 / 131 / 1.5 / 24.6 | |
| the tail (last fills) | 0.17 | | |
| **stage, meter sum** | **~6.6** | | |

**The CPU fills by class of their source** (sampled 1 in 8): pool C 2.78 MiB a frame, D/E holes 0.35, elsewhere
0.15, D/E 0.06: the pool's constant blocks the pull already copies to the card, copied a second time on the CPU into
the lists' upload memory because a CBV needs a 256-byte base and the console's need 16 [D, `draw.rs` `root_view` /
table CBVs].

**What preludes hold** (65.7 a frame): barriers 62.4, card fills 31.5, twin copies 2.0; barriers only 32.8, card fills
only 3.3. Lists naming no texture an earlier list of their submission names: 16.9 a frame, against 15.5 submissions:
nearly every one is the submission's first list, whose prelude is at the front already. (This first census counted every texture a list names; the precise rule, only the textures a prelude moves, counts 24 a frame in cc-chk2: section 3.1. That is what mode 3 takes.) [M].

**`VICTORY_PRELUDE_KEEP=16` (bit 1 phases)**: allocator resets 61 -> 8.6 a frame (0.29 -> 0.07 ms), but the list resets
stay 20 us each (1.33 -> 1.41 ms): the list reset, not the allocator's, is the prelude's fixed cost. -0.2 ms at best;
not pursued.

**The same from the trace** (`crit_refclass.py cc-bd1-s-prison --skip 120 --frames 400 --bits 0`, the submitting
thread's stages walked, wall ms a frame; frame mean 35.4, median 33.3): refreshes ahead of writes 8.19, **the lists'
steps 6.83**, **copies in the card's memory 4.51**, gathering what to ask about 2.75, sending 1.71, title bytes under
flights' writes 0.94, asking 0.58. The card stage walked: taken 1.56, **the list's own ExecuteCommandLists 0.66**,
outside its parts (the compare planned, settles) 0.64, sends recorded 0.56, pulled runs recorded 0.32, **resets 0.27**,
hash passes 0.14, shader writes declared 0.14, **close 0.10**, what changed 0.09. Sends: elsewhere (shader-written) 18.5
MiB / 232 runs / 16.9k pairs (taken 1.28 ms), D/E 2.65 / 96 / 5.5k (0.19), views 1.05 / 35 (0.07), the rest 0.3 MiB.

**On the critical path** (`crit_ab.py`, bit 0, 11 phases): S prison is at the title's 30 fps pacing (`title: frame
pacing wait` 15.75 ms of the path, frame median 33.28): the submitting thread is 16.5 ms of the path, of it the lists'
steps 3.77 (the preludes 1.83), copies in the card's memory 2.38 (the send list's own call 0.36), sending 0.89. **A
saving on the submitting thread shows in the S prison frame only in its unpaced frames; the open world and the city
are where it can.**

### 1.2 S open world, full S (`cc-ab3-s-ow`, cardcopy-4, 600 s, trace + REFCLASS; its off phases) [M]

The off phases (bit 0, 271 1-s windows after 150 s; 17.8 submissions, 237 lists, ~8.5k draws a frame; the run began
beside engineer T's trace job for its first 11 s, in the loading phases, which are dropped), ms a frame on the
submitting thread (meters):

| step | ms a frame | count |
|---|---|---|
| shader writes declared | 0.20 (gathered 0.12, marks 0.08) | 130 ranges, 333 MiB declared |
| taken: the send memcpy | 1.68 | 22.2 MB, 467 runs + 41.6k word pairs |
| the send list: resets / sends / pull / hash passes / close / **its own call** | 0.28 / 0.56 / 0.36 / 0.16 / 0.11 / **0.67** | 12.3 lists |
| compare planned | 0.56 | |
| preludes | **3.68** (allocator reset 0.30, list reset 1.36, recording 1.30, close 0.51) | 76.0 |
| `run_deferred` whole | 4.45 (fills flushed by host steps 1.74; refresh steps batched 1.14) | 237 |

What goes up: **shader-written** (elsewhere: the GPU-view aliases) 16.9 MiB / 197 runs / 22.9k pairs (76 %);
title-only: D/E 4.41 MiB / 230 runs / 18.6k pairs, views 0.43 MiB, the rest 0.4 MiB. Pool pulled by the card: 6.5 MiB in
227 runs. The CPU fills: pool C 5.63 MiB, D/E holes 1.37, D/E 0.17, elsewhere 0.15 MiB a frame.

### 1.3 S city, full S (`cc-ab3-s-city`, cardcopy-4, 600 s, trace + REFCLASS; its off phases) [M]

Off phases (277 1-s windows after 150 s; 16.4 submissions, 215 lists, ~6.9k draws a frame on average in this run),
ms a frame on the submitting thread (meters):

| step | ms a frame | count |
|---|---|---|
| shader writes declared | 0.18 (gathered 0.10, marks 0.07) | 118 ranges, 332 MiB declared |
| taken: the send memcpy | 1.43 | 19.9 MB, 445 runs + 34.2k word pairs |
| the send list: resets / sends / pull / hash passes / close / **its own call** | 0.27 / 0.54 / 0.31 / 0.15 / 0.11 / **0.65** | 10.9 lists |
| compare planned | 0.52 | |
| preludes | **3.21** (allocator reset 0.27, list reset 1.22, recording 1.08, close 0.46) | 63.2 |
| `run_deferred` whole | 3.87 (host steps' flushed fills 1.42; refresh steps batched 0.91) | 215 |

What goes up: **shader-written** (elsewhere: the GPU-view aliases) 13.4 MiB / 150 runs / 21.5k pairs (67 %);
title-only: D/E 5.27 MiB / 256 runs / 12.7k pairs, views 0.76 MiB, the rest 0.45 MiB. Pool pulled by the card: 5.0 MiB
in 195 runs. The CPU fills: pool C 3.57 MiB, D/E holes 1.03, D/E 0.17, elsewhere 0.15 MiB a frame.

### 1.0c Facts found by reading and the logs (before any run of mine)

- **(d) the title's own buffer-to-buffer copies are already card copies [M, D].** `VICTORY_COPIES_IN_PLACE` (base set)
  records them at their place in the lists: 23 a frame (128 KB) in S prison full S, 26-27 in the city; the CPU does
  1.6-1.9 a frame in 0.03-0.04 ms ("copies on the CPU" in the step meter). Nothing left to remove there.
- **(b) GPU-read-only memory: the title never says so here [M, D].** `XMemVirtualAlloc`'s protections in our runs
  (`title memory asked for as protection ...` lines, `int-t5-on-s-prison`): 0x4, 0x801, 0x22004, 0x2404, 0x42404,
  0x2004, 0x1. The 185 MB graphics section (pool C, D, E) is a placeholder reserved with 0x1 and filled by
  `XMemMapPhysicalPages`, which takes no protection argument (`xmem.rs:1742`), as `XMemAllocatePhysicalPages` takes
  none. VIcious's "pool C is 0x8404" does not appear in this title build / memory layout. So there is nothing to
  key a GPU-read-only skip on; and the pool's card-unknown marks, the only big cost such a skip would remove, are
  already skipped by the pull (`pool lines left unmarked 44-54 MiB a frame`).
- **(a) the pull generalised to D and E [D, I]: they do not qualify as they are.** D/E are told at their ring
  allocation, before the bytes (the hold re-tells each run for 6 drains), and parts of them are written by shaders
  (E's ring counters: the card-unknown marks over D/E, 0.7 MiB a frame in the city). A card copy of whole told runs
  out of the title's memory would put the title's stale bytes over the shaders' (the CPU path compares and sends only
  the lines the title changed, plus marked lines). Only "the changed lines, copied by the card from the title's
  section" would be safe, and that removes only D/E's share of the send memcpy (0.26 ms in R's S prison) while
  turning its 10k word pairs a frame into card copies or keeping them as pairs: not worth a build.

## 2. The native removals, ranked (S prison meters, ms a frame on the submitting thread; ceilings are cost, not
## removable cost)

| # | removal | its cost now (ceiling) | what really goes | must stay in order, and why | verdict |
|---|---|---|---|---|---|
| 1 | **(c') the send list's own ExecuteCommandLists: the list goes first in the submission's own call (`VICTORY_CARD_JOIN=1`), and the preludes that can run at the submission's start go into it (`=3`, row 5)** | 0.67 (the call) + 0.38 (resets, close) = **1.05** | the call (59 us x 11.3); with the merge also the reset/close (33 us x 11.3); the commands stay the same, in the same queue order | yes, and kept: the sends, pull and hash passes before the submission's first list, after the previous submission's last; the relay's order lock held until the call | **built** (section 3) |
| 2 | (a) the send memcpy for told title-only classes (D/E, views) | 0.3 of the 1.59 (the rest is R3's aliased class) | at most the CPU copy of 4.3 MiB; D/E cannot be pulled whole (told before the bytes; shader-written lines) | yes: later preparations rewrite the CPU sides before the card copies (`VICTORY_SEND_OWN`) | not worth a build tonight |
| 3 | (c) fewer copy commands: title-only runs joined across gaps (gap bytes equal on both sides for copies shaders never write) | ~0.15 of the 0.59 "sends recorded" | ~100 copy commands of 419 | as the sends | not built (small) |
| 4 | the pool's CPU fills (2.8 MiB, ~8.9k a frame) | ~1.2 (the fills flushed in host steps + tail) | a second copy of pool bytes the pull already put on the card; a CBV needs a 256-byte base, the console's 16: binding them on the card copy needs the shaders to read constants at a 16-byte offset (translator) | yes (snapshot at submission) | a design, not tonight |
| 5 | preludes: 65.7 lists a frame of their own (20 us a list reset) | 3.39 | those that come out the same at the submission's start (no twin copy, no texture an earlier list of the submission moves, no card fill an earlier list's card work writes): 24 a frame by `VICTORY_PRELUDE_FRONT=verify`'s rule (cc-chk2; the stricter first census, any texture an earlier list names, said 17, nearly all first lists); the rest only by recording barriers where states are known (THIN) | yes: a prelude moves textures from the state the lists before left them in; the moved ones run before any list that names their textures | **built into (1) as mode 3** (into the send list); the front list alone (`VICTORY_PRELUDE_FRONT=1`) saves only moved minus fronts (~14 a frame) and was not timed |
| 6 | (b) shader-write declarations into GPU-read-only memory | 0.14 (all declarations) | nothing: the title never maps memory GPU-read-only here (1.0c) | - | not applicable |
| 7 | (d) the title's buffer copies on the card | 0.04 | they already are (COPIES_IN_PLACE) | - | done before tonight |

Why the order of (1) is safe [D]: the submitting thread is the only one that executes on the drawing queue between
`card_before` and the submission's call (the relay fetches on its own copy queue with `VICTORY_RELAY_COPY=1`; its
drawing-queue fallback takes the queue-order lock, which the joined path now holds until the call); the demand
readbacks (`host\demand.rs`) and the heap records read memory the send list does not write (the in-place arena,
descriptors). So the card sees exactly the old sequence: previous submission, sends + pull + hash passes, (the card
check's readback), the first list's prelude, the lists, the compare.

## 3. Built: `VICTORY_CARD_JOIN` (commits 6c47b00 mode 1, 1a1acd9 mode 2, then mode 3)

**What it does.** `1`: `Host::card_before` records the send list as before but does not execute it: it ends it with a
full UAV barrier and transitions of every buffer it touched back to COMMON (`card_join_end`: each copy's card side
from the state `send::Own::end_state` says the sends left it in; the pulled copy's card side from `COPY_DEST` if the
sends did not touch it; copies only hashed from `NON_PIXEL_SHADER_RESOURCE`; the "before" hashes the passes wrote from
`UNORDERED_ACCESS`; the pulled copy's CPU side from `COPY_DEST`): what the end of a call did for the lists behind it
before. The caller puts it first in the submission's own `ExecuteCommandLists` (and the card check's readback right
behind it, its fence value signalled after the call), holding the relay's queue-order lock until the call is made.
Only for submissions sent ahead with the relay, with our own send memory, no copy shared with another, no upcheck.
`2`: and the first list's prelude (worked out in its place in the steps, as before) is recorded into that same list
after the sends, instead of a list of its own; if no joined list takes it, it gets its own list as before.

**Verify.** A joined list changes no byte that is sent, only where the call boundary is; what it could break is that
the sends are finished and visible before the first list reads them. That is exactly what the card check reads: with
the switch on, its readback runs in the same call right behind the joined list, so `VICTORY_CARD_CHECK` THE BUG and
pool K1-K3 must stay 0 (they would count every byte a list could read before the sends land).

`3` (built after cc-chk2's census): every prelude that `VICTORY_PRELUDE_FRONT` would move to the submission's start
is recorded into the joined send list (in list order, after the sends) instead of a list of its own: the rule is the
front's (no twin copy; no texture an earlier list of the submission names, so its state there is its state at the
submission's start; no card fill reading what an earlier list's card work writes). Its verify is
`VICTORY_PRELUDE_FRONT=verify` (the same rule: today's preludes run, and the moved preludes' card fills are also
copied at the front and compared byte by byte at the list's reset).

**Order of the runs (and what is provisional).** cc-chk2 (cardcopy-2) gated mode 1 only. The open-world and city A/Bs
(`cc-ab3-s-ow`, `cc-ab3-s-city`, cardcopy-4 = c905a23) measure **mode 3** before its own gates and pictures
(`cc-chk4-s-city`, after them): their numbers are **provisional until cc-chk4 passes** (told check gate, card check
THE BUG and pool K1-K3, pictures viewed in the city); if it fails they are void for mode 3 and the fallback that has
passed is mode 1. **cc-chk4 passed (5.3): the numbers stand.** (cc-chk4, cc-ab4 and cc-ab5 run cardcopy-5 = mode 3's
same code plus the card timer and the `VICTORY_CARD_EARLY` switch, off unless named.)

### 3.1 Checks, verify and pictures of `1` (`cc-chk2-s-prison`, cardcopy-2, 420 s, whole run: `VICTORY_CARD_JOIN=1`,
### `VICTORY_PRELUDE_FRONT=verify`, told + card checks, captures) [M]

Complete, exit 0, errors 0 (first run of the folder: cold for the first ~36 s, 1,586 pipelines being made).
- **Told check gate PASS 111 / FAIL 0. Card check: THE BUG 0 in 112 lines; pool (bound) K1 0, K2 0, K3 0.** Pool K4
  (card == title, CPU side behind) 44,013 words in all, 37,000 of them in the first 1.5 minutes, 3.5k in one later
  window, then < 300: the check takes each piece's CPU side when it records the readback; the pull writes the pulled
  runs into the CPU side by the card in the send list, which with the join is not on the queue yet at that moment
  (without it, it was just executed). So K4 is the check's snapshot racing the card's write of the CPU side, not a
  byte a draw reads (the card side equals the title's). Other classes (D/E holes K1, E K1/K3, slabs K3, one
  "elsewhere" K1 piece in 2 windows) are as in the baseline check runs (`int-chk-s-prison`: D/E hole K1 3.0-3.4 M
  words a window, E K1/K3, one elsewhere K1 window; `int-chk-s-ow`, `r2-gate1`, `ref-warm5`: more elsewhere K1).
- **Joined:** 9.47 send lists a frame went into their submission's call, 0.72 still had one of their own (not sent
  ahead, or a shared copy); the send list's own `ExecuteCommandLists` 0.67 -> 0.04 ms a frame (meters; a checks run,
  not a timing measurement).
- **`VICTORY_PRELUDE_FRONT=verify`:** 66.2 preludes a frame, 24.0 would move (10.1 fronts), kept 40.2 for a texture an
  earlier list names, 1.0 for card fills, 1.1 for twins; **card fills moved and compared 22.0 a frame (0.016 MiB),
  bytes different 0.0 in the whole run**.
- **Pictures, viewed at full size:** 2825 (the player at the window: ponytail, shirt lettering, bunks), 3950 (her
  backlit hair, the guard in the doorway with his head, the dorm), 5450 (the common room, every inmate's head, tables),
  5950 and 6450 (the dim doorway with the guard's silhouette and head: the baseline dark-corridor variant P and K
  recorded): right. 1750 is a loading-screen picture in this run (the checks slow the replay); 2048 cold.
  `piccheck --auto`: LOOK at 6450 (left-edge structure against references taken at other moments), no BAD.


## 4. What is left in the two stages after `VICTORY_CARD_JOIN=3`, and whose it is

(S prison meters, cc-bd1; ms a frame on the submitting thread)

- **The aliased shader-written class (R3's):** 81 % of the send memcpy (1.28 of 1.56 ms walked), most of the "sends
  recorded" (266 of 419 runs, 21.5k of 27.3k word pairs), the hash passes (0.14-0.15) and the compare after the lists
  (0.51): all of it is card memory per title buffer standing in for one physical page shown at several GPU addresses.
  Card memory per physical section (engineer R3) removes it as a class; nothing of it is touched here.
- **Preludes the join cannot take: ~40 a frame** (of 66), each a list of its own because an earlier list of the same
  submission names one of its textures, so its moves must run between those lists (20 us a list reset, 7 us a close,
  4 us an allocator reset, the recording). Removing them needs barriers recorded where the states are known: THIN
  recording a list against the state the previous list in submission order leaves (or enhanced barriers with
  layouts that need no transition between the title's lists). Not attempted tonight.
- **The pool's CPU fills** (2.8 MiB, ~8.9k a frame, ~1.2 ms of fills flushed in the steps): the pull already puts these
  pool bytes on the card; they are copied again into the lists' upload memory because a CBV needs a 256-byte base and
  the console's need 16. The native removal is in the translator: constant buffers read at a 16-byte base through a
  raw view of the card copy (an offset in a root constant), not a CBV. A design, not tonight.
- **Small, not built:** title-only send runs joined across gaps (gap bytes equal on both sides for copies shaders never
  write; ~100 copy commands, ~0.1-0.15 ms); the pull's runs joined across gaps for the CPU side's copy (~0.1-0.2 ms;
  needs R's "a gap may hold another block's GPU-written bytes" ruled out first); D/E's share of the send memcpy
  (0.19 ms walked).

## 5. `VICTORY_CARD_JOIN=3`, same-run A/Bs (cardcopy-4 = c905a23; provisional until cc-chk4 passes)

### 5.1 S open world (`cc-ab3-s-ow`, 600 s, `VICTORY_AB=20,VICTORY_CARD_JOIN`, trace + REFCLASS on in both arms) [M]

**CORRECTED 10:20 [M]: on warm phases only, mode 3 gains nothing here: -0.07 ms (se 0.36, 11 pairs).** The run was
cardcopy-4's first: its frame-rate lines show pipelines being made up to phase 10 (1,518 in phase 2, 618, 512, 338,
276, 178, 125, 66, 29), not only in "the first scored windows" as written below; the -1.01 ms below came from those
cold phases. `tools\cc\warmfit.py cc-ab3-s-ow --made-max 5` (phases after the last with more than 5 being made: 11-34,
12 off and 12 on, 11 pairs; fitted 2.72 ms per 1,000 draws): **paired draw-corrected -0.07 ms (se 0.36), median
+0.18, 5 of 11 faster**; regression bit +0.04 (se 0.39). Stability on the same warm phases (`abstab.py --skip-phases
11`): **p99 +7.6 ms worse with mode 3 (se 2.3, 11 pairs)**, over 100 ms 0.42 % against 0.11 %, while the shares over
35 / 50 ms fall 4.6 / 4.2 points (se 0.95 / 1.8) with the on phases' ~6 % fewer draws. The submitting thread's saving
holds on the warm phases (meters from 220 s: the send list's own call -0.55 ms, the lists' steps -2.5 ms of which part
is the fewer draws), and the frame does not take it. The tables below are kept as measured (all phases from 3).

Complete, exit 0; ffx gate clean (ffx_unskip 0.39 ms a frame, 12 ns a call); first run of the folder (cold: pipelines
being made up to phase 10, see the correction); began beside engineer T's trace job for its first 11 s (loading:
phases 0-2, dropped). 35 phases, 16 pairs from phase 3 on.

**The arms' draws differ by the phases' place in the replay, not by the switch:** on phases 7.9k draws, off 8.5k here;
in three `VICTORY_NOOP_PHASE` runs of the same save (`int-t3-on`, `int-t4-on`, `int-t3-off`) bit 1 had 7-10 % *more*
draws than bit 0, with nothing switched. So the frame is judged draw-corrected (critfit's kdraw slope, 1.98 ms per
1,000 draws).

| per frame | off | on | on - off |
|---|---|---|---|
| frame, paired, draw-corrected (critfit), ALL phases from 3 (cold ones included: void, see the correction) | | | -1.01 ms (sd 1.61, n 16, se 0.40), median -0.76, 11 of 16 faster |
| **frame, paired, draw-corrected, WARM phases 11-34 (warmfit)** | | | **-0.07 ms (se 0.36, n 11), 5 of 11 faster** |
| frame, like-for-like draws only | | | -0.69 (sd 1.32, n 13, se 0.37), 9 of 13 faster |
| frame, regression over phases (kdraws + bit + phase) | | | -1.26 (se 0.83) |
| send lists joined into their submission's call | 0.7 | 9.4 | |
| the send list's own `ExecuteCommandLists` | 0.674 ms (12.3 calls) | 0.126 ms (2.5) | **-0.55** |
| preludes, lists of their own | 76.0 | 44.1 | **-32** |
| preludes recorded into the joined list | 1.8 | 23.3 | |
| preludes' time (allocator reset / list reset / recording / close) | 3.68 | 2.35 | **-1.33** |
| "hash passes recorded" (the joined list's tail: the moved preludes' recording and the end barriers) | 0.16 | 0.43 | +0.27 |
| sending (the submission's own call) | 2.12 | 2.26 | +0.15 |
| **mechanism, sum of the above** | | | **about -1.5 ms of the submitting thread's meters** |

(Meters, phase-split averages of the 1-s lines; the arms' load differs a little with their draws, e.g. the refreshes
8.75 -> 8.05 ms follow the 8 % fewer draws, so only the switch's own lines are summed.)

**On the critical path** (`crit_ab.py cc-ab3-s-ow --skip 120`, 30 phases, 14 pairs; paired on - off, se):

| | off | on | paired d (se) |
|---|---|---|---|
| frame mean / median (not draw-corrected: on phases had 3.6k fewer list calls a frame) | 45.96 / 46.93 | 44.74 / 45.22 | -1.45 (0.57) / -2.28 (0.57) |
| **the submitting thread on the path** | 34.93 | 33.12 | **-1.83 (0.22)** |
| stage: **the lists' steps** (of it `steps: the list's prelude` -1.14, se 0.03) | 8.34 | 6.93 | **-1.44 (0.04)** |
| stage: **copies in the card's memory** (of it the send list's own call 0.67 -> 0.07, -0.59; the joined list's tail +0.18) | 4.34 | 4.15 | **-0.19 (0.03)** |
| stage: sending (the submission's call, one list longer) | 1.95 | 2.17 | +0.22 (0.02) |
| stage: refreshes ahead of writes (load: fewer draws in the on phases) | 9.03 | 8.67 | -0.41 (0.06) |
| card: value wait (the faster thread waits for the card more) | 5.04 | 6.15 | +0.97 (0.49) |
| translation on the path (load) | 4.26 | 3.27 | -1.12 (0.19) |

Reading [M]: the two stages lose 1.63 ms of path (steps -1.44, card stage -0.19) and the submission's call gains 0.22:
**-1.4 ms of the submitting thread's own work on the path**, as the meters said (-1.5). The frame shows -1.0 ms
draw-corrected (se 0.40), -1.45 raw (se 0.57); part of the saving goes into waiting for the card (+0.97, se 0.49),
which is the card's own time, not ours.

**What the join costs the card [M, inferred cause]:** `card: value wait` on the path +0.97 ms (se 0.49). The joined
send list (22 MB of sends and pulls, ~1 ms of card time over the bus) now reaches the queue with the submission's call,
while before it was executed at `card_before`, a few ms earlier, so the card could copy while the submitting thread
still prepared. Hence `VICTORY_CARD_EARLY=1` (commit 290aad0, build cardcopy-5): modes 2/3's preludes still go into the
send list, but the send list is executed at once as before (its own call stays: +0.59 ms of the thread, -? of card
waiting). An A/B of EARLY against the join (both with the moved preludes) decides which to keep.

**The card-time timer** (commit 338e69d, in cardcopy-5; diagnostics builds, always on, so both A/B arms carry it):
two timestamp queries and one `ResolveQueryData` of 16 bytes into a mapped readback ring per send list and per compare
list (about 12 + 15 lists a frame: ~55 queries and ~27 resolves a frame on the card, a few us; on the CPU two 8-byte
reads per list when its submission has run). Line `copies in the card's memory, the card's own time`.

### 5.2 S city (`cc-ab3-s-city`, 600 s, `VICTORY_AB=20,VICTORY_CARD_JOIN`, trace + REFCLASS in both arms) [M]

Complete, exit 0; ffx gate clean (0.34 ms a frame, 12 ns a call); cardcopy-4's second run (warm); 32 scored phases,
16 pairs. The arms' draws are equal here (6.86k off, 6.93k on). Checked at 10:20 on warm phases only (`warmfit.py
--made-max 5`: phases 6-34, 15 off and 14 on, 14 pairs; pipelines being made 0 from phase 7 but for 2 in phase 24):
**+0.00 ms (se 0.39)**, median -0.22, 8 of 14 faster: the same verdict.

| per frame | on - off |
|---|---|
| **frame, paired, draw-corrected (critfit)** | **+0.01 ms (sd 1.92, n 16, se 0.48), median -0.57, 9 of 16 faster** |
| frame, like-for-like draws | -0.69 (sd 1.05, n 7, se 0.40), 5 of 7 faster |
| frame, regression over phases | -0.25 (se 1.03) |
| the send list's own call | 0.645 -> 0.124 ms (**-0.52**); 9.0 lists a frame joined |
| preludes, lists of their own / their time | 63.2 -> 38.9 (**-24**) / 3.21 -> 2.23 ms (**-0.98**) |
| the joined list's tail (moved preludes' recording, end barriers) | +0.24 |
| sending (the submission's call) | +0.24 |
| **mechanism on the submitting thread (meters)** | **about -1.0 ms** |

**Reading [M]: in the city the thread's saving (~1 ms) does not reach the frame (+0.01, se 0.48).** The card is
65-71 % "busy" here by the frame line's queue clock (time with a submission of ours queued, not GPU work) and is on
the frame's path in the heavy frames (engineer TH). The path walk
(below) and `cc-ab5-s-city` (join against no join, with the card's own time for our lists) say where it goes.

**City, on the critical path** (`crit_ab.py cc-ab3-s-city --skip 120`, 30 phases, 14 pairs; paired on - off, se):
frame +0.87 (1.15), median +0.55 (1.19) (trace frames, not draw-corrected); the submitting thread -1.34 (1.53);
stage **the lists' steps -1.02 (0.38)** (the preludes -0.91, se 0.12), **copies in the card's memory -0.25 (0.18)** (the
send list's own call -0.54, the joined tail +0.11), sending +0.19 (0.08); **card: value wait +0.74 (0.51)**, title work
+0.44 (0.23), the title's pacing wait +0.76 (1.17). Reading [M]: the thread's two stages lose ~1.3 ms of path as in the
open world, and about as much comes back as waiting for the card and as title time: the frame does not move in the
city. Whether the join's later sends cause the card wait is what cc-ab5 tests.

### 5.3 Gates and pictures of mode 3 (`cc-chk4-s-city`, cardcopy-5, 420 s, whole run `VICTORY_CARD_JOIN=3`, told + card checks, captures) [M]

Complete, exit 0, 0 errors; first run of the cardcopy-5 folder: **warm from capture 4000 on** (the nearest frame line
had 0 pipelines being made from 4000; 2048-3450 had 469-21: not judged).
- **Told check gate PASS 110 / FAIL 0. Card check THE BUG 0 in 111 lines; pool (bound) K1 0, K2 0, K3 0.** Pool K4
  848,595 words, of them 834k in two consecutive windows ~100 s in (10:15:35-40, 321 and 279 pieces), the rest in the
  first 90 s, 0 for the last 7 minutes: the check's CPU-side snapshot taken before the joined list (which writes the
  pulled runs into the CPU side by the card) is on the queue, as in cc-chk2; the card side equals the title's (K4 =
  card == title). The ledger's net, which reads those CPU sides, stayed 0.26-0.30 ms a frame (R's baseline 0.28-0.35).
- Joined 9.7 send lists a frame, 22.3 preludes a frame recorded into them, 38.9 still lists of their own (each names
  a texture an earlier list of its submission moves), the send list's own call 0.05 ms a frame.
- **Pictures, warm frames viewed at full size:** 4000 (the player's face and crossed arms, the cars, the bungalow,
  the skyline), 4750 (the street from above: the player, both cars, two people on the porch, the dumpster), 5450 (the
  player from behind at the North/South 25 signs, his shirt's print, the people on the benches), 6200 (the shop
  front, the scooter prompt, the graffiti, the shirt print), 8192 (two faces, depth of field): **right, and no black
  marks on walls or characters**.
- **The card's own time for our lists** (the timer; checks on, frames 56 ms): the send list 1.77 ms a frame (9.9
  lists: sends, pulls, hash passes, the moved preludes), the compare after the lists 1.26 ms a frame (true GPU
  durations: timestamp pairs around each list). The frame line's "the card about 52 % busy" is **queue-clock time**
  (time with at least one submission of ours queued), **not GPU work**: it includes stalls inside queued work, so it
  does not say how much the title's draws cost (an earlier "~26 ms of the title's draws" read from it was wrong and is
  withdrawn). The card's true working time: section 6.

**Mode 3 has passed its gates (told, card, pool K1-K3) and the city pictures are right**: the A/B numbers of 5.1 and
5.2 stand. The corridor black marks (I2.9) are checked on the prison A/B (5.4), by its on and off phases.

### 5.4 The corridor's black marks (integration.md I2.9), in my captures [M]

- **cc-chk2-s-prison** (cardcopy-2: in place + pull + `VICTORY_CARD_JOIN=1`, told and card checks, so ~55 ms frames and
  other frame numbers): two captures reach the corridor: 4950 (the walk, the guard's hand on her back: I2's 6900
  moment) and 8192 (at gate A107). Both warm. **No black marks on walls, wainscot or door frames, no black shapes on
  the player** (0 of 2).
- **cc-chk4-s-city** (mode 3): no corridor (city save); the five warm frames show none.
- `cc-ab4-s-prison` (mode 3 vs off, same run) captures every 25 frames over 6700-7400: counted by on and off phase in
  5.5.

### 5.5 S prison (`cc-ab4-s-prison`, cardcopy-5, 600 s, `VICTORY_CARD_JOIN=3` + `VICTORY_AB=20,VICTORY_CARD_JOIN`, `VICTORY_CARD_SPANS=1` and the crit trace in both arms, captures 2825, 3950, 5450, 5950 and 6700-7400 every 25)

Arms: bit 0 = full S alone (no join, no moved preludes); bit 1 = mode 3. The card timer of cardcopy-5 (timestamps
around our send list and our compare list) is on in both arms (it is in every diagnostics build of cardcopy-5). Its
cost [I]: two timestamp writes and one resolve around each of ~20 lists a frame, recorded in a few us each on the
submitting thread; the send list already ends at a call boundary (off) or a full UAV barrier (mode 3), so the closing
timestamp adds no drain the list did not have. The same in both arms: it does not move the difference.

**Reading rules** (tools in `fault-sites\tools`; phases 0-2 are menus and loading and every tool leaves them out):
1. Valid only if the run is complete (exit 0) and `python i2\ffx.py cc-ab4-s-prison` shows ffx_unskip < 2 ms a frame.
   Not a cold folder: cardcopy-5's first runs were cc-chk4 and cc-pass.
2. Frame: `python cc\warmfit.py cc-ab4-s-prison --made-max 5` (warm phases only: after the last phase with more than
   5 pipelines being made; it lists every phase and the phases kept per arm): each on phase against the mean of its two
   off neighbours, draw-corrected by the warm phases' fitted slope (n pairs, se). Stands when n >= 8. (critfit.py
   takes every phase from 3, cold ones included: not used for verdicts after 10:20.)
3. Stability: `python cc\abstab.py cc-ab4-s-prison --skip-phases <first warm phase>` (per arm; paired p99 and shares
   over 35 / 50 ms). Processor side (owner, 10:00): `abmeters.py` lines `cpu ...` per arm: the translating threads'
   THIN ms (all threads) and their on-processor ms, the submitting thread's on-processor ms (`VICTORY_CRIT_METER=1`,
   added at the 10:04 requeue).
4. What moved: `python cc\abmeters.py cc-ab4-s-prison` (per arm): `step preludes` should fall ~1 ms, `cc send lists
   joined` = the submissions in the on arm and 0 off, `gpu send list ms` = our send list's card time per arm.
5. Card spans: `python cc\spans.py cc-ab4-s-prison`; what each arm's spans hold: 6.2.
6. Corridor marks: `python %TEMP%\cc\warm.py cc-ab4-s-prison captures-cc-ab4-s-prison` (run in the runs folder) gives
   each capture's phase by file time and the "being made" count; count marks only in captures with 0 being made and
   not within 1 s of a phase end; on against off.
7. Baseline: the off arm's meters against cc-bd1-s-prison's (1.1, cardcopy-1 = the same code with the switches off;
   bd1 had REFCLASS on, this run has not).

**Not run:** withdrawn at 10:59 after cc-ab5 (5.6), by the lead's rule.

### 5.5a Frame-time stability of the mode-3 A/Bs (the owner's 06:30 rule) [M]

**Warm phases only (10:20; the table below includes the open world's cold phases 3-10):** `abstab.py --skip-phases
11` / `6`. Open world, warm: off 4,575 frames, median 46.5, p99 78.4, p99.9 99.8, >35 91.2 %, >50 32.5 %, >100
0.109 %, steady 21.6 %; on 4,753 frames, median 44.0, p99 86.3, p99.9 111.6, >35 84.4 %, >50 27.0 %, >100 0.421 %,
steady 18.1 %; **paired: p99 +7.56 ms (se 2.29, n 11)**, >35 -4.63 points (se 0.95), >50 -4.24 (se 1.82). City,
warm: off median 40.1, p99 91.0, >35 68.9 %, >50 22.4 %; on median 40.5, p99 93.0, >35 66.8 %, >50 24.6 %; paired p99
-28.0 (se 20.0), >35 -1.1 (se 5.0), >50 +2.9 (se 3.1). **Reading: in the open world mode 3 makes the tail worse (p99
+7.6 ms, 3.3 se; more frames over 100 ms) while the middle follows the on phases' fewer draws; in the city no
measurable change.**

`tools\cc\abstab.py` (stability.py's present-trace loader, intervals given to their A/B phase by the phase lines;
phases 0-2 and 1 s at each phase boundary left out). Diagnostics build, 960x540.

| run, arm | frames | median | mean | p95 | p99 | p99.9 | longest | >35 ms | >42 ms | >50 ms | >100 ms | within 2 ms of median |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| open world, off | 6,289 | 44.9 | 45.8 | 62.9 | 81.9 | 143.9 | 506 | 85.6 % | 61.5 % | 27.6 % | 0.22 % | 17.9 % |
| open world, on (mode 3) | 6,510 | 41.9 | 44.2 | 64.6 | 88.8 | 389.7 | 699 | 75.5 % | 49.7 % | 22.7 % | 0.55 % | 15.1 % |
| city, off | 6,609 | 40.5 | 43.5 | 65.4 | 90.7 | 440.7 | 525 | 69.8 % | 45.7 % | 23.5 % | 0.65 % | 12.3 % |
| city, on (mode 3) | 6,609 | 41.0 | 43.6 | 67.3 | 94.1 | 141.8 | 575 | 68.2 % | 47.1 % | 26.4 % | 0.70 % | 11.9 % |

Paired by phase (each on phase against its two off neighbours, 15 pairs each): open world p99 +2.5 ms (se 3.9), share
over 35 ms -9.4 points (se 2.8), over 50 ms -5.5 points (se 1.6) (the open world's on phases also had 8 % fewer draws:
part of this is load, not the switch); city p99 -26 ms (se 19), over 35 ms -0.8 points (se 4.7), over 50 ms +2.6
points (se 2.9). **Reading: mode 3 does not make frames measurably more or less even** in the city; in the open world
the frames over 35/50 ms fall with the mean (confounded by draws), and the rare >100 ms hitches are too few per arm
(14-46) to compare.

### 5.6 Join or early: does the join make the card wait? (`cc-ab5-s-city`, cardcopy-5, 600 s, `VICTORY_CARD_JOIN=3` in both arms + `VICTORY_AB=20,VICTORY_CARD_EARLY`, `VICTORY_CARD_SPANS=1` and the crit trace in both arms)

Arms: both mode 3 (the moved preludes recorded into the send list). Bit 0 = joined: the send list rides at the head of
the submission's own call (mode 3 as A/B'd in 5.1 and 5.2). Bit 1 = `VICTORY_CARD_EARLY`: the same send list executed
in a call of its own ahead of the submission, as without the join. The question (5.1/5.2: the card wait on the path
rose +0.7 to +1.0 ms with mode 3): if the join makes the sends reach the card later, the early arm's card wait falls
and its frame with it, while its submitting thread pays the one extra call a submission back (~0.65 ms a frame on the
meters). **`VICTORY_CARD_EARLY` has no gates** (no told or card checks, no pictures): a timing arm only.

**Reading rules:** as 5.5 items 1-5 with `cc-ab5-s-city` (critfit's bit0 = early minus joined; `cc send lists joined`
0 in the on arm); the card wait on the path from the trace walk (`crit_ab.py`, heavy: through safe-build only).
Spans: the joined arm's working time holds our send list, the early arm's does not (it falls in "idle between"); so
compare the joined arm's working with the early arm's working + its `gpu send list ms`.

**Results [M]** (requeued 10:04 with `VICTORY_CRIT_METER=1`; complete, exit 0, ffx_unskip 0.35 ms a frame; cardcopy-5
warm from phase 7: 14 off, 14 on, 13 pairs):

| per frame (warm) | joined (off) | early (on) | early - joined |
|---|---|---|---|
| **frame, paired, draw-corrected (warmfit)** | | | **+0.05 ms (se 0.47)**, 7 of 13 faster; regression -0.15 (se 0.69) |
| stability: median / p99 / p99.9 / >35 % / >50 % / >100 % | 41.4 / 92.2 / 137.2 / 72.6 / 25.8 / 0.68 | 42.5 / 89.3 / 153.5 / 78.4 / 26.2 / 0.55 | paired p99 -2.5 (se 5.8), >35 +5.4 (se 3.5), >50 0.0 (se 2.1) |
| submitting thread on a processor (crit meter, paired by phase) | 28.6 | 29.2 | +0.50 (se 0.42): the join's saved calls |
| translating threads on a processor per 1,000 calls (paired) | | | -0.03 (se 0.05) |
| card spans: working / idle between / the card's frame (medians of 1-s windows) | 25.8 / 18.0 / 45.5 | 24.2 / 20.1 / 45.3 | the early arm's send list (1.8 ms of card time) falls in its idle |
| the longest submission in a 1-s window (median / p99) | 8.7 / 13.7 | 8.5 / 13.5 | |

**Reading:** sending the copies early instead of joined changes nothing at the frame (+0.05, se 0.47): the join does
not make the card wait (the "+0.7-1.0 ms of card wait" of 5.1/5.2 was not the join's). The join saves ~0.5 ms of the
submitting thread's processor time a frame (1.2 se), which the frame does not take. **cc-ab4-s-prison withdrawn**
(10:59, the lead's rule: no warm gain beyond 2 se and no clear processor drop; a switch that stays off by default
does not earn a third scene).

## 6. The card's own time (what it is, and how it is measured)

Three clocks, not to be confused:
- **The frame line's "the card about N % busy"** (`card_clock_line`) is a **queue clock**: the frame minus the time no
  submission of ours was queued, from the call that sends it to the moment a thread of ours wakes behind its last
  signal. It includes the system's hand-over and report times (~40 a frame) and anything the card stalls on inside
  queued work. It is **not GPU work**. (cc-chk4: ~52 %; cc-ab3-s-city: 65-71 %.)
- **My timer** (`ccmeter`, cardcopy-5): timestamp pairs around our send list and our compare list only: **true GPU
  durations of our copies**. cc-chk4-s-city (checks on, 56 ms frames): send list 1.77 ms a frame in 9.9 lists (sends,
  pulls, hash passes, the moved preludes), compare 1.26 ms in 8.
- **`VICTORY_CARD_SPANS=1`** (existing): a timestamp list before and after each submission sent ahead: per frame the
  submissions, their **summed working time**, the idle time between them, the longest. A submission's span holds
  everything its lists do on the card, including any wait the title's own lists make the card do (its
  wait-for-value commands) and, in the join arm, our joined send list; it does not hold our lists executed on their
  own (the send list with `VICTORY_CARD_EARLY`, the card check's readbacks), which fall into "idle between". In
  cc-ab4-s-prison and cc-ab5-s-city (both arms).
- **`VICTORY_PASS_TIMES=1`** (existing, cc-pass-s-city): a timestamp pair around each draw and dispatch, summed by
  program family. It serializes the card (each command's time alone), so the sum is an upper bound of the work and the
  frame is slower; for the split, not for the total.

### 6.1 The city's card work by pass (`cc-pass-s-city`, cardcopy-5, full S without my switches, 300 s, `VICTORY_PASS_TIMES=1` + `VICTORY_CARD_SPANS=1`) [M]

Complete, exit 0 (frames 51 ms median: the timestamps serialize the card). Per frame (1-s lines, last windows):
- **Timed title commands 22.4-22.5 ms in ~9,100 commands** across ~170 timed lists (26.2-26.3 ms from each list's first
  timed command to its close, summed; 3.7-3.9 ms of it barriers, tables and our own copies between commands). By kind:
  indirect mesh draws 9.2-9.4 ms in ~4,700 (2.0 us each), dispatches 5.2-5.3 ms in ~980, indirect dispatches 2.9-3.0 ms
  in ~430, mesh draws 2.3 ms in ~1,170, our indirect-argument clamps 0.9 ms in ~180, indirect draws 0.7-0.8, draws 0.5,
  the title's barriers 0.3 ms in ~720.
- **Top families** (share of the 22.5 ms): `MS_VS_TransformD + PS_DeferredTextured` 1.25 ms (5.6 %, 1,259 draws, 1.0
  us each), `MS_VS_Transform + PS_DeferredTextured` 1.16 (5.1 %), our clamps 0.88 (3.9 %), `MSNC_VS_TransformSkinD +
  PS_DeferredTextured` 0.87 (3.8 %), `MSNC_VS_PropFoliageSkinDeferred` 0.83 (3.7 %), skinned cascade shadows 0.76
  (3.4 %), `MS_VS_CascadeShadows_draw` 0.64 (2.9 %), skinned cascade shadows (no PS) 0.56 (2.5 %), position-only depth
  0.51 (2.3 %), `CS_Gather_Classified_3` 0.48 (2.1 %, one dispatch), terrain 0.44 (2.0 %), `CS_ShadowRenderTiledCascades`
  0.41 (1.8 %, one dispatch, up to 0.72 ms). **No family stands out**: G-buffer and shadow mesh draws of 1-5 us each,
  thousands a frame; the longest single commands are 0.6-0.7 ms dispatches. Nothing here looks like a wrong-size pass
  or an emulated-wave loop costing milliseconds; the cost is the count of small draws. Caveat: with a timestamp pair
  around each command the card runs them one after the other, so these are each command's time alone and their sum
  (22.5 ms) is an upper bound of the title's work at 960x540; ~4,700 indirect mesh draws at a 1-2 us floor each are
  most affected.
- **Card spans in the same run** (inflated by the serialization): 16.1 submissions a frame, working (sum of their
  durations) median 37.4 ms, p99 42.3; idle between them median 15.6, p99 41.6; the longest submission in a 1-s window
  median 16.7 ms, p99 21.1, max 22.9.
- **The half-second stalls are not on the card.** The run's present trace has 103 intervals over 100 ms after 90 s
  (whole run: p99 208, p99.9 534 ms; 184 hitches, more than lead-city-s1's 82 because the timestamps slow it). In the
  1-s windows that hold the five longest (463-543 ms), the card's longest submission was 9.8-18.9 ms and its work 29-40
  ms a frame, as in any other window: no submission took anywhere near 500 ms. So those stalls are time when nothing
  was sent to the card (the title, the submitting thread, or the present), not card work. [M for the card side; where
  on the CPU side they are is not measured here: the crit trace of a city run with the hitch frames walked would say.]

### 6.2 The card's true working time, without serialization (`VICTORY_CARD_SPANS=1` in cc-ab4 and cc-ab5, both arms)

**What a span holds** [D, spans.rs and host.rs]: a list holding one timestamp goes first and another last in the same
`ExecuteCommandLists` call as each submission's lists. So a span is the card's wall time from the submission's first
command to its last, everything inside it overlapped as the card runs it (only two timestamps a submission, ~16
submissions a frame: no serialization of the draws, unlike `VICTORY_PASS_TIMES`). Inside: the title's lists, their
preludes, the layer's work inside them, and in mode 3 our joined send list. Outside, in "idle between": our lists
executed in a call of their own (the send list when not joined, the compare list in every arm), queue waits between
calls, and time with nothing queued. Overlapping spans are merged (a span's start is taken no earlier than the last
one's end). A submission cut into several calls (`parts`) has the short gaps between its calls inside its span.

**Reading rules:** `python cc\spans.py <label>` per arm, over 1-s window lines from 150 s on, each line only from 3 s
after its phase began (a window's stamps are read ~512 submissions, ~1.4 s, after the work):
- working ms a frame = the card's true busy time a frame on our submissions (median, p90, p99, max over the windows);
- idle between ms a frame; working + idle = the card's frame;
- the longest submission in each 1-s window (median, p99).
**Not logged** by the existing meter: the longest idle gap of each frame (it keeps sums and the longest submission
only), and the longest submission is per 1-s window, not per frame. Both would need a few lines in `spans.rs` and a new
run. (Written in `spans.rs`, commit 6137dd8, compile-checked, not built: each frame's working time, longest idle gap and longest
submission, one line per frame-rate line; `spans.py` reads it. It goes with my next build; none is planned.)

**Results [M], the city, full S, warm phases** (medians / p90 / p99 / max of the 1-s windows, ms a frame):

| run, arm | working | idle between | the card's frame | the longest submission in the window |
|---|---|---|---|---|
| cc-bar-ab, off (plain full S) | 20.0 / 27.1 / 31.5 / 32.3 | 20.8 / 28.0 / 39.0 / 45.6 | 42.8 / 51.8 / 65.2 / 70.7 | 7.2 / 10.3 / 12.7 / 13.3 |
| cc-ab5, joined (mode 3) | 25.8 / 29.9 / 31.1 / 31.4 | 18.0 / 24.1 / 33.2 / 35.0 | 45.5 / 50.8 / 59.3 / 62.9 | 8.7 / 12.7 / 13.7 / 14.3 |
| cc-ab5, early (mode 3) | 24.2 / 28.6 / 30.1 / 32.9 | 20.1 / 25.0 / 35.6 / 37.4 | 45.3 / 50.3 / 62.2 / 65.3 | 8.5 / 12.3 / 13.5 / 15.6 |

(The two runs' scenes differ in load: cc-ab5's windows had more draws; compare arms within a run, not runs.) **For the
owner: in the city the card works about 20-26 ms of a 41-46 ms frame and waits the rest; no single submission takes
more than ~14 ms; the frames over 100 ms fall in seconds where the card worked as usual (16-29 ms a frame, longest
submission 5-12 ms): the card is neither the bottleneck nor the source of the hitches.**

## 6.4 What the city's long frames ARE (`cc-ab5-s-city`'s crit trace, every frame walked) [M]

`tools\cc\hitchwalk.sh` (crittrace.py `--skip 150 --max-ms 3000 --json`, then `cc\hitch.py`; through safe-build;
the trace deleted after). 12,176 frames walked (both arms; mode 3 joined or early, which changed nothing: 5.6). Each
moment of a frame's critical path is given to one cause; ms a frame, by frame length:

| cause on the path | usual (<= 60 ms): 10,965 frames, mean 41.7 | 60-100 ms: 1,133 frames, mean 70.3 | over 100 ms: 78 frames (0.64 %), mean 130.0 |
|---|---|---|---|
| **card: value wait** (the submitting thread holding a part of a submission until a title memory value meets the title's wait-for-value) | 5.6 | 13.4 | **41.5** |
| **title: work** (the title's own threads) | 2.9 | 16.4 | **23.0** |
| **translate: a list being translated** | 2.5 | 4.3 | **20.9** |
| the submitting thread's own work (timed) | 28.7 | 34.1 | 41.3 |
| of it: refreshes ahead of writes / work spread run here / the lists' steps | 8.0 / 5.3 / 6.4 | 10.0 / 6.8 / 6.8 | 14.5 / 11.9 / 6.9 |
| wake (a thread ready, not on a processor) | 0.0 | 0.0 | 0.0 |
| side: the submitting thread idle by reason | value 5.9, not translated 1.3, empty 0.9 | value 14.9, empty 11.4, not translated 2.6 | **value 45.0**, empty 20.4, not translated 15.9 |
| side: translating threads on a processor (all threads) / busy processors of 16 | 201 / 15.2 | 324 / 14.7 | 415 / 14.2 |

The ten longest frames: 430, 355 and 176 ms are **one list being translated** for 161-414 ms (frames 3195, 3233,
9073); 370, 167, 164, 163 ms are **value waits** of 105-344 ms (frames 12622, 9484, 7023, 5797); 166 ms is title work
43 + value wait 54; 162 ms is **one host list reset taking 54 ms** ("landed lists reset and given back").

**Reading:** the >100 ms frames are not card work (6.2), and not threads waiting for a processor (wake 0). They are,
in this order: (1) the submitting thread **waiting on the title's wait-for-value** (+36 ms over a usual frame; up to
344 ms in one frame) while the card is idle; (2) the title's own work (+20 ms); (3) single lists whose translation
takes 0.16-0.41 s (+18 ms on average; three of the ten longest frames); (4) the submitting thread's own work (+13 ms:
refreshes ahead of writes, work spread). The 60-100 ms frames (9.3 %) are mostly title work (+13.5) and value waits
(+7.8).

**What would pin (1) down (a diagnostics build; not made, the lead decides):** one line per value wait longer than
20 ms: address, comparison, reference, the 5th argument (`MaskValue`, never read today: `gdk-reference-check.md` item
1.4), the value read when released, and what released it (a title CPU write, a card submission landing, or the
present forcing the line, `queue.rs` `forces`). It decides whether a native fix exists: if the long waits are met by
the present's force, or would have been met earlier with the mask applied, that is ours (apply the mask; or let the
part that writes the value go ahead); if they are met by the title's own write, it is the title's pacing and nothing
of ours. ~30 lines in `list.rs` `wait_for` / `queue\behind.rs`. (3) belongs to the translating threads (engineer TH):
which lists take 0.16-0.41 s to translate (a pipeline made in the translation, or a list of unusual size).

## 6.3 Next piece (lead, 07:10): the title's enhanced barrier groups

Source: `gdk-reference-check.md`, "Barrier groups". Today every call to list method 0x490 with groups becomes one
global UAV barrier (`list.rs` `barrier_groups`); the content is never read, and the thin path keeps only the count
(`list/thin.rs` front, replayed with a null pointer). ~860 calls a frame in the prison, **680-720 in the city**
(copystat line, cc-pass / cc-chk4).

Done so far:
- **Ceiling test** (lead): `lead-bar-off-s-city` / `lead-bar-on-s-city`, integrate-2 (carries the spans meter and
  `VICTORY_BARRIER_TEST`, checked in the exe), full S, 420 s each, whole-run pair, `VICTORY_CARD_SPANS=1` in both.
  Facts for reading it [D]: the switch is read once (a whole-run pair only); the thin replay calls the same
  `barrier_groups`, so both paths are covered; the on arm also skips `state.synced()`, so our indirect-clamp batches
  stay open across the groups and the arm runs fewer clamp passes (0.9 ms a frame of card time in the city): read the
  copystat "indirect commands bounded" per arm and take that share out. Reader: `tools\cc\pair.py <off> <on>`.
  **Noise:** two cardcopy-5 city runs give a within-run se of ~1.2-1.3 ms each from 30-s block medians of the present
  trace, ~1.7 ms for a pair: a ceiling under ~3 ms does not resolve in a whole-run pair.
- **Built, cardcopy-6 = 22a09be** (diagnostics, nothing runs on it yet): `VICTORY_BARRIER_TEST` A/B-able (with
  `VICTORY_AB` naming it, the set experiment, `groups` by default, is on in the phases with its bit) for a same-run
  A/B; and `VICTORY_BARRIER_CENSUS=1` (`barcensus.rs`, reads only): the groups read in the thin front or in
  `list.rs` without the thin path; each new shape logged once with its raw words (to confirm the texture barrier's
  size and the console's bit values against the PC's); per frame the barriers by type and the calls by the most any
  of their barriers orders: no wait (SyncBefore NONE), read-read, write after read, other write before (render target,
  depth, copy, resolve), UAV or COMMON before, unknown bits.
- **A correction to the study's rule** [D, PC enhanced-barrier semantics]: besides a UAV write before, a barrier with
  a read before and a write after (write after read) needs an execution wait, which the global barrier gives today.
  An exact translation can drop only calls whose every barrier is no-wait or read-read (plus texture-only waits whose
  transition the layer already emits at use).
- **The ceiling, measured: `cc-bar-ab-s-city`** (cardcopy-6, 600 s, full S + `VICTORY_BARRIER_TEST=groups` toggled
  by `VICTORY_AB=20,VICTORY_BARRIER_TEST`, `VICTORY_CARD_SPANS=1`, `VICTORY_BARRIER_CENSUS=1`, `VICTORY_CRIT_METER=1`,
  crit trace; timing only). Complete, exit 0, ffx_unskip 0.31 ms a frame. First run of the folder: pipelines being
  made up to phase 12; **warm phases 13-34 only: 11 off, 11 on, 10 pairs** [M]:

  | per frame (warm) | off | on (no group barriers) | on - off |
  |---|---|---|---|
  | **frame, paired, draw-corrected (warmfit)** | | | **+0.43 ms (se 0.43)**, median +1.03, 3 of 10 faster; regression -0.01 (se 0.77) |
  | card working, spans (median / p90 / p99 of 1-s windows) | 20.0 / 27.1 / 31.5 | 20.7 / 26.2 / 28.8 | mean of windows -0.12 |
  | card idle between submissions | 20.8 / 28.0 / 39.0 | 20.0 / 28.1 / 39.0 | |
  | the longest submission in a 1-s window | 7.2 / 10.3 / 12.7 | 7.8 / 11.4 / 12.7 | |
  | stability: p99 / p99.9 / >35 % / >50 % / >100 % / steady % | 97.8 / 136.9 / 63.4 / 20.4 / 0.90 / 13.1 | 99.8 / 152.3 / 59.4 / 17.8 / 0.99 / 15.9 | paired p99 +1.3 (se 3.9), >35 -3.3 (se 3.8), >50 -1.6 (se 2.2) |
  | indirect commands bounded (clamps) | 168 | 143 | -26 (the batches stay open) |
  | translating threads, THIN ms (all threads) / on a processor | 202.8 / 189.4 | 196.9 / 184.3 | -5.9 / -5.1 (calls -0.7 %; no se) |
  | submitting thread, jobs on a processor / its loop | 28.9 / 30.6 | 28.5 / 30.2 | -0.4 |

  **Reading: no ceiling.** With every one of the ~715 group barriers a frame left out, the card's working time does
  not move (-0.1 ms of ~21) and the frame does not either (+0.4, se 0.4): at 2 se the best case is ~0.4 ms. Pacing
  does not move. The clamps' share (26 fewer a frame) is inside that nothing. Processor: a ~3 % drop of the
  translating threads' time that is not significant and does not reach the frame.
- **Census [M]** (same run, both arms alike; per frame): 714 calls with 1,108 groups; barriers texture 1,631, buffer
  1,557, global 60; **unknown bits 0**. The PC layout is confirmed by the raw words (a texture barrier: sync, sync,
  access, access, layouts, a title resource pointer, subresource 0xffffffff for all, flags 0; layouts such as UAV 3 ->
  SRV 6, UNDEFINED -> UAV). Calls by the most any of their barriers orders: **UAV or COMMON write before 589** (354 of
  them made so by a buffer barrier), other write before 68, write after read 41, **read-read 15.6, no wait 1.0**. The
  most common shapes are real hazards: buffer UAV -> UAV (8.0 M since the start), texture UAV -> SRV (layout 3 -> 6, 5.7
  M), buffer UAV -> SRV (4.2 M). **An exact translation could leave out ~17 of 714 calls a frame (2.3 %)**; the rest
  need the wait they get.
- **Verdict (10:40): drop it.** No ceiling, and an exact translation would remove 2 % of the barriers. The verify mode
  below was not built.
- **The city's card, clean (the lead's question):** in the off arm the card works ~20-21 ms of a ~41-43 ms card frame
  (p99 31.5 ms), idle ~21 ms; in the 1-s windows holding the >100 ms present intervals it worked 16-27 ms a frame with
  its longest submission 5-12 ms: those hitches are not card work.
- **The check before pictures** (designed, not built): a verify mode keeping every barrier, counting each drop the translation would make
  after a command that could write (a storing draw, or a dispatch or draw with a UAV bound) since the last barrier it
  would keep, by shape. A drop with no such command is exact by construction; the counted ones rest on the title's own
  declarations (what the console itself needs) and are the only places a stale read can come from. The told and card
  checks cannot see these (they compare at submission boundaries, not inside lists).

## 7. Not done, not verified, caveats

- **Release builds:** `cargo check --release` only (clean at c905a23); no release exe built or run.
- **Mode 2** was never A/B'd on its own (mode 3 contains it); `VICTORY_PRELUDE_FRONT=1` (the front list alone) and
  `VICTORY_PRELUDE_KEEP` were not timed beyond cc-bd1's meters (KEEP: -0.2 ms of allocator resets, list resets
  unchanged).
- **Draw confound in the open world:** cc-ab3-s-ow's on phases had 8 % fewer draws than its off phases (the replay's
  phase alignment; NOOP_PHASE runs of the same save show 7-10 % the other way): its frame result is draw-corrected
  (-1.01 ms, se 0.40); the raw -1.45 ms and its stability gains carry that confound.
- **Cold folders:** cc-ab3-s-ow and cc-chk4-s-city were their folders' first runs. In cc-ab3-s-ow pipelines were
  being made up to phase 10 (~4 minutes), not ~2: its frame verdict was wrong until 10:20 (-1.01 ms all phases, -0.07
  warm: 5.1). Every A/B is now read on warm phases (`tools\cc\warmfit.py`: phases after the last with more than 5
  pipelines being made). Every capture before frame 4000 in cc-chk4 is left out; cc-chk2 cold ~36 s.
- **K4 in the pool** (cc-chk2, cc-chk4): explained by the check's CPU-side snapshot racing the card's own write of the
  CPU side (the pull writes it by card copy in the joined list), not proven by a dedicated check; the card side equals
  the title's in every K4 word, and the ledger net's cost did not rise.
- **The card time of our copies** (1.8 ms send list + 1.3 ms compare a frame, city) was measured in a checks run (slow
  frames); cc-ab5 gives it in a normal run.
- **One run began beside another engineer's job** (cc-ab3-s-ow: T's trace walk for its first 11 s, in loading phases,
  dropped). My own city trace walk held the build lock 05:13-05:35 (beside cc-chk4, mine; it delayed cc-ab4).
- **Not attempted:** anything for the ~40 preludes a frame that must stay between lists (needs barriers recorded where
  states are known), the pool's CPU fills (translator: constants read at a 16-byte base), the small gap joins.
