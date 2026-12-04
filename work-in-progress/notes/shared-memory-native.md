# Shared memory made native: the map, the options, and what was built (engineer NM1, 2026-12-03/04)

Branch `nmem` (worktree `candidate-5080-nmem`, from `chainscan` 10dc357; local, not pushed). Builds `nmem-1`, ... (diag,
`fault-sites\tools\nmem-build.sh`). Runs `nm-*-x-city` (Series X, the owner's moving route, `route-run.ps1`). Tools in
`fault-sites\tools\nm\` (`medline.py`: any five-second line with every number replaced by its median; `refclass_table.py`:
the `VICTORY_REFCLASS` lines as tables of means; `stages.py`: a walked trace per stage; `walk.sh`: the walks, through
safe-build only). Outputs of the walks: `fault-sites\tools\nm\out\`.
Tags: **[M]** measured (run named), **[I]** inferred, **[D]** read in the source.

## 0. Tables first

### 0.1 The map (Series X, owner's moving route, `nm-map-x-city`, build upfix-1 = chainscan 10dc357)

Run: `VICTORY_REFCLASS=1;VICTORY_CRIT_METER=1;VICTORY_CRIT_TRACE=...;VICTORY_AB=20,VICTORY_CRIT_TRACE` (trace in every
other 20-s phase). The trace's own cost [M]: median 38.8 ms on / 39.3 off, mean 45.7 / 46.0, p99 141 / 132 (16 / 17
phases): within the replay's noise. Whole run: median 38.6, mean 45.5, p99 135.5, > 50 ms 29.3 %, > 100 ms 3.1 %.
**The frame times of this run may be disturbed**: the stutter engineer ran trace analysis beside it (the lead's note);
its counters (bytes, counts) are not affected.

**The critical path [M]** (`crittrace.py`, 5,651 traced gameplay frames, mean 47.1 / median 40.6 ms):

| cause on the path | ms a frame | share |
|---|---|---|
| submitting thread (`victory-submit`) | 21.2 | 45 % |
| title: its own work | 11.4 | 24 % |
| title: its 30-fps pacing wait (light stretches of the route) | 5.5 | 12 % |
| "card: value wait" = the submitting thread idle waiting for OUR translation of one long list (ST1's finding, lead's note) | 6.0 | 13 % |
| translation of a list (incl. queued) | 2.9 | 6 % |

The submitting thread works 28.6 ms wall a frame (24.2 on a processor) and is idle 16.6 ms (empty line 7.4, value
wait 7.3, lists not translated 1.9) [M, crit meter + walk]. **So on the moving route the submitting thread is 45 % of
the path, not 93-96 %** (the Nov 30 prison figure): whatever is removed from it shortens the frame only while it stays
the longest pole; the long list and the title take over at about 21 ms of removal at most.

**The submitting thread on the path, by stage [M]** (walk; "wall" = the stage's own time a frame, from the class walk):

| stage ("submit: ...") | on the path | wall | what it is, by class (next tables) |
|---|---|---|---|
| refreshes ahead of writes | 5.76 | 8.41 | title memory -> host copies for what the lists read |
| the lists' steps | 4.37 | 5.83 | preludes 2.49 (state barriers, depth twins, card fills of arena constants), steps 1.22, waiting for landings (title memory read) 0.79 |
| gathering what to ask about | 2.75 | 3.84 | the ledger's drain (told writes) 2.18 |
| copies in the card's memory | 2.07 | 3.09 | sends of what the refreshes took |
| sending | 1.21 | 1.73 | ExecuteCommandLists + Signal |
| landed lists reset and given back | 1.16 | | driver `Reset` |
| line bookkeeping | 1.09 | | |
| waiting for flights it reads from | 0.86 | 1.01 | title copies out of the in-place arena (0.89 ms a frame by the meter, section 3.1) |
| the host's Present | 0.50 | | |
| asking the write watch | 0.36 | 0.67 | 27 kernel askings over 64 MB (cached GPU memory 23 / 53 MiB) |
| title bytes under flights' writes | 0.30 | 0.66 | |
| the rest (sweep, lock, joins, steps to the card, noting) | 0.6 | | |
| **sum** | **21.2** | | |

**Inside "refreshes ahead of writes", by class [M]** (`crit_refclass.py`, 1,500 frames; 8.41 ms walked = 100 %):

| class | ms (wall walked) | share |
|---|---|---|
| textures (NT1 / M1's lane) | 3.22 | 38 % |
| streaming views | 1.66 | 20 % |
| D/E (dynamic data, told) | 1.21 | 14 % |
| planning (front spans) | 1.10 | 13 % |
| relay landings run here, job overhead, clean looks (3,845 of them at the in-place arena, 220 elsewhere), asking ahead, waiting | 0.98 | 12 % |
| D/E holes (old path) | 0.14 | 2 % |
| cached GPU memory (old path) | 0.08 | 1 % |

**Inside "copies in the card's memory" [M]** (3.09 ms walked): the list 1.92 (by commands: D/E 1.41, views 0.31,
cached 0.18), taken 0.65 (by bytes: D/E 0.48, views 0.15), the stage's rest 0.37, shader writes declared 0.10, what
changed 0.05.

**Inside "gathering what to ask about" [M]** (told cost on the submitting thread, meter, 3.67 ms a frame): the views'
journal feed (`told::tick and feed`) 1.06 (20,180 4-KiB parts noted a frame), the drain's rest 1.44 (of it D/E's
publishing 0.79), the net 0.37, the copies' told path 0.66.

**By class of title memory, per frame [M]** (`refclass_table.py nm-map-x-city`, means of 646 windows; walk agrees):

| class (address, writer) | how it is kept today | refresh parts / took nothing | thread-ms all (submitting thread) | looked at | copied | really changed |
|---|---|---|---|---|---|---|
| streaming views (title CPU view 0x1-0x7 GiB, GPU view 0x7-0xd GiB: physical pages the title maps; texture and mesh streaming, object data) | told: journal-fed tells (20k 4-KiB parts a frame), refreshed per copy per submission | 1,767 / 1,657 (94 %) | 9.17 (1.35) | 3.66 GB | 10.6 MiB taken (1.86 into card copies, sent in 38 runs) | ~10.6 MiB (sampled: the copies held 66-93 % of it already) |
| D/E (graphics buffer 0x15d20000+0xae00000 beyond pool C: rings, slabs, skinning input) | told (ring hooks, flush helper, memcpy hooks, `DE_AFTER`) | 11 / 4 | 2.17 (0.67) | told 12.2 MiB read and compared | 5.4 MiB, sent in 307 runs + 21k word pairs | 5.4 MiB (44 % of what was told) |
| pool C (constants, per-draw tables; 28 MiB) | told at submit, **pulled by the card** out of the title's section | 12 / 11 | 0.02 | 276 MiB | none by the CPU; 5.7 MiB copied by the card in 180 runs | 5.7 MiB |
| cached GPU memory (heaps 0 and 4, 1.6 GiB) | old path: write watch | 66 / 23 | 0.32 (0.05) | 9.4 MiB; 23 kernel askings over 53 MiB | 0.32 MiB | 0.32 MiB |
| D/E holes (old path) | guards | 11 / 8 | 0.28 (0.08) | 395 MiB | 0.20 MiB | |
| wc arena (2,199 MiB, `VICTORY_WC_INPLACE=1`) | **in place**: the title writes card memory | 0 parts; 3,845 no-op clean looks (0.66 ms); 7,981 no-op steps skipped (0.21 ms) | 0.66 | - | 0 (29 title copies into it done by the card) | - |
| GPU-view section members (`VICTORY_SECTION_CARD=1`: 127 copies, 502 MiB, one 710 MiB section) | card memory by physical section; shader writes stay on the card | (in views above when the CPU wrote them) | | | | |
| own uploads, descriptors, FFX, elsewhere | told / ours | 2 | 0.02 | | 0 | |
| textures (not this lane) | write watch + hash | 293 | 11.58 (1.69) | | 18.5 MB hashed, 3.1 changed (copystat) | |

Bytes over the bus a frame [M]: 8.0 MB of host copies up (7.6 MB of them the submissions' own sends), 0.2 MB fetched,
plus 5.7 MiB the card pulls itself (pool C). Kernel askings 27 a frame over 64 MB (0.5 ms, all threads).

### 0.2 The sum: every submit-thread item, what is removable, ranked (the lead's question)

On-path ms are the walk's (`nm-map-x-city`); where only a stage's wall time is split by class, the class's share is
scaled by the stage's path/wall ratio (refreshes 5.76/8.41 = 0.68, card copies 2.07/3.09 = 0.67, gathering 2.75/3.84 =
0.72) [I for the scaling]. "Removable" = what the native change takes off; the rest of the item stays.

| # | item (class) | on the path now | removable by | removes (path ms) | risk to the picture | status |
|---|---|---|---|---|---|---|
| 1 | waiting for flights for title copies OUT of the in-place arena (wc arena) | 0.86 (stage; 0.89 by the meter, 1.0-1.3 in other replays) | **in place completed**: the card copies out of the arena (`VICTORY_IP_COPY_OUT`) | **~0.8** | low: only where the destination's card write lands in title memory before the title is told (else as before) | **built (nmem-1 = fc6867a); measured twice (nm-ab1, nm-co2): the wait goes (path -1.20 / -0.55), the frame effect not resolved (section 2.1); kept out of the candidate by the lead** |
| 2 | no-op refresh planning and looks of in-place memory (wc arena: 3,845 looks, ~8,000 steps a frame) | ~0.3-0.5 (share of planning 1.10 and looks 0.48, wall) | **in place completed**: `VICTORY_IP_SKIP_FRONT` (exists, never measured) | **~0.2-0.35** | none (the refresh of in-place memory does nothing) | in chainscan already; nm-ab1: submit CPU -1.05, 3,935 parts a frame fewer, no path stage moves, frame -0.7 (0.74) |
| 3 | card fills of arena constants not 256-aligned: 29 preludes a frame (wc arena) | ~1.24 (half of preludes 2.49) | **in place completed**: the arena's constant writers asked for 256-byte alignment (as `VICTORY_CB_PLACE` does for pool C's 12 sites); constants then bound on the arena itself | ≤ 1.2 (only lists whose prelude has no other reason go) | medium: a title code patch; the arena's writers are not yet found (RE) | not built |
| 4 | D/E: refresh (told read 12.2 MiB, compare, take 5.4), sends (313 runs + 20k word pairs), publishing | ~2.7 (front 0.82 + card stage 1.27 + publishing 0.57) | **told at the write, pulled by the card** (as pool C): the told runs copied by the card out of the title's graphics section at the send | ~1.1-1.5 (the compare and take go; the commands and publishing stay) | medium-high: ring entries rotate without fences (safe only with the frame throttle's lag), GPU-written lines (card-unknown marks), `GRAPHICS_NO_BACK` | not built |
| 5 | streaming views: refreshes (1,789 parts, 93 % find nothing), sends 1.8 MiB, the journal feed (20k parts) | ~2.2 (front 1.13 + sends 0.31 + feed 0.75) | **told, O(1) answer per copy** (section 0.3) | ~1.0 (the looks; the feed stays: it is what the answer reads) | high until its verify passes (it failed once, section 0.3) | verify built (nm-vv1/vv2: physical misses 628/445 a run); refined verify nm-vv3 stopped before it ran (7.4); O(1) answer built default off (nmem-6), never run |
| 6 | cached GPU memory (heaps 0/4): 23 kernel askings, 71 parts | ~0.5 (asking 0.3, front 0.05, sends 0.12) | **told** (`VICTORY_TOLD_CACHED`, fails closed: untold writers 0x144dbd700/0x144dbda30, the memcpy stub's bounds, ~20 sites) | ~0.4 | medium | exists, fails closed |
| 7 | pool C | ~0 (refresh 0.02; pull recorded 0.28 wall) | already native in effect (told at submit + pulled by the card) | - | - | done |
| 8 | the ledger drain's own work (rings, joining, publishing; less D/E's share in 4) | ~1.0 (2.18 less D/E publishing and the views' feed) | stays while any class is told (it IS the tells' delivery) | - | - | floor |
| 9 | textures (refresh 3.22 wall, last refreshes) | ~2.2 | NT1 / M1's lane | - | - | not mine |
| 10 | list resets 1.16, line bookkeeping 1.09, sending 1.21, Present 0.50, preludes for state barriers and depth twins ~1.25, run_deferred steps ~1.2, lock/sweep/joins ~0.6 | ~7.2 | not shared memory (drawing commands, the queue, the driver) | - | - | floor for this lane |

**Totals (path ms of the 21.2):** shared memory's own items (1-8) hold **~8.6 ms**; textures 2.2; the rest (10) ~7.2;
planning and job overhead the remainder. **Realistically removable by this lane: ~1.0-1.2 ms now at low risk (1+2,
built/queued; measured since: item 1 removes its 0.55-1.2 ms wait but no frame-time effect is resolved on the route,
section 2.1; item 2 frees submit CPU, no path stage); ~3.5-4.5 more with items 3, 4, 6 and (after its verify) 5, each a week-class job with its own verify;
so ~4.5-5.5 ms at most.** What stays as the submit thread's floor without other lanes: ~13-15 ms (item 10, the drain's
own ~1, textures, planning, the commands D/E and views still need).

**Against the 7 ms bar (route median ~40 ms -> 33.3):** shared memory can carry **about 1 ms safely now, 4-5 ms at
best**, and only in the frames where the submitting thread is the longest pole: on this route it is 45 % of the path;
the translation of one long list holds 8.9 ms of it (the submitting thread already waits 7.3 + 1.9 ms a frame for
translation), the title 11.4 ms of work. So shared memory cannot carry the 7 ms alone; the long list (TP1/TB1/TN1) has
to carry at least as much, or the shortened submitting thread just waits longer for it [I: from the path shares; the
A/B of items 1+2 measures how much of their path time reaches the frame].

### 0.3 The streaming views' O(1) told answer: why it failed its verify, what must be true for it to pass

What it was: round 24's `VICTORY_CLEAN_COUNT` (`round24.rs`, `Shadow::cc_look`; `round24-refresh-notes.md` 1): a cell
per host copy, bumped (one global sequence) under the journal's write lock at every journal note over the copy's 4 MiB
chunks, every guard bit cleared, every write beside a guard, every remap/unmap/free/our write/kernel write, and every
event of the copy's own (shader writes declared, landings, merges, card-unknown marks); a range proven clean at number
n stays clean while no chunk of it is bumped past n. In `verify` the old path decides, and where the counter would have
said clean the old path's take is compared with the CPU side first.

What it found [M, `ref-cc1-s-prison`, refresh-work.md 4 D; S prison, 240 s, `VICTORY_CLEAN_COUNT_WINDOWS=1`]: the
counter would answer 8,100 of 9,700 looks a frame clean, and **861 refreshes it called clean took bytes that DIFFERED
in 4 minutes** (0-0.8 KiB a frame; samples all in the streaming views, copies 0x52d000000, 0x6e0000000, 0x658400000,
0x601c00000, 0x6cb400000; **1 to 1,223 bytes each**). R could not separate races from misses in that verify. Its
timing (round 24, port on, `mandy-r24-split-ab`): -0.42 ms median, i.e. ~0.

Why, as far as the code and later findings say [D + M from others; the causal link is inferred, not re-measured]:
1. **The views' told contract is incomplete by design.** Round 15 left the title's own metadata stores into view memory
   untold (~340 a frame then; `re-view-writers.md` 0 item 2), and engineer U3 (upload-hooks.md 8, `up-vw1-s-city`)
   named them: the title's CPU through the CPU view stores vtables at placement and destruction (0x1420bb920,
   0x1408b7c30, 0x14019a900, 0x144da6330), refcounts (`lock inc` in 0x1450289c0), a flag byte (0x144e9d800), a pointer
   table (0x1455d1330): **1-64 B mostly, up to ~1 KiB per 4 KiB page** - the same sizes as the verify's 1-1,223 B
   differences. "Told with no fault 0, NO FAULT NO TELL 0": every untold change in the watched pages was such a store.
2. **The old path catches those stores only by accident**: a later tell or one of our kernel writes into the same
   4 KiB part (file / DirectStorage records land in the same slots, U3: +0x000/+0x300/+0x900 again and again), an edge
   page re-taken after its `ranged` stamp was replaced, the views' digest net. Each such take brings the untold bytes
   with it. The counter trusts tells alone, so where the old path re-took a part for one of those reasons, the verify
   saw a take of differing bytes the counter had called clean. That is a difference between two ways of being partly
   blind, not proof that either is right.
3. **Races were counted as misses**: a tell drained between the counter's answer and the old path's compare also reads
   as DIFFERED (the notes said so; never split).
4. Not checked as a cause (open): a physical page shown at two view addresses (the told address is noted; a copy over
   the other view is bumped only if a tell or remap names that address).

What would have to be true for it to pass (and the order to get there):
- **(a) Only bytes a GPU binding can read count.** The untold stores are object metadata in 4 KiB slots used by small
  streamed records, not texels (U3). Restrict the answer and its verify to the 4 KiB slots the title's resource maps
  say are physical texture/buffer memory: H-V1 (0x14014c800, per resource) + H-V2 (the textures' page allocator
  0x1443c4830, U5: `VICTORY_VIEW_SLOTS_TEX=1`, 89 % of looks covered; the other 11 % are over-long extents the layer
  computes past a texture's allocation, to be cut first). A look whose range is not wholly covered goes the old way.
- **(b) Every write into those slots is told or bumps**: file / DirectStorage reads, our copies, kernel writes,
  remaps (`CopyPageMappingsBatchX` -> `xmem::map_alias` -> `title_memory_remapped`), landings. U5's verify run (`up-hv2-s-city`, city, Series S)
  reported "MISSES 0 / 233,148" and 0 untold PHYSICAL changes - so on physical slots the told contract held there.
- **(c) The verify splits race from miss**: each DIFFERED take also records whether a tell or note over its range came
  after the answer's number (race) or not (miss); the gate is **misses 0** on the Series X moving route, with the
  races counted, and the picture compared at full size.
- **(d)** Aliased physical pages (item 4 above) checked: a copy over a view address that no tell names must not be
  answered by the counter (or both views bumped).
Expected size if it passes: ~1 ms of path (item 5 of 0.2), not more: round 24 already measured ~0 frame gain when the
submitting thread was not the pole.

### 0.4 Per class: (a) in place, (b) told at the write, (c) stays

| class | (a) IN PLACE: the title's block is card-visible memory | (b) TOLD AT THE WRITE | verdict |
|---|---|---|---|
| wc arena 2.2 GB | **done** (`VICTORY_WC_INPLACE=1`, a GPU upload heap mapped below 2^40; round 28B/34). Left: copies out of it (item 1, built), no-op planning (item 2), arena constants at 16 B (item 3) | not needed | finish (items 1-3) |
| pool C 28 MiB | BAR blocked (32-bit GPU reservation, `zero-copy-feasibility.md` 1.4; relied on, not re-measured); in system memory the card would read the title's section (probe: ~0.06 us a draw) | **done**: told at submit + pulled by the card (`VICTORY_POOL_PULL`) - no CPU byte moved | stays as is |
| D/E ~146 MiB | system memory measured 4.8 fps for C/D/E whole (skinning written and re-read over the bus; relied on, not re-measured); BAR blocked (32-bit reservation) | told (DE_AFTER etc.); next: the card pulls the told runs (item 4) | (b) pull, medium-high risk |
| streaming views (CPU 0x1-0x7, GPU 0x7-0xd GiB) | **blocked**: the views show physical pages the title remaps while it streams; a buffer placed over an opened section cannot follow a remap (tile mappings onto heaps opened from title memory remove the device, `inplace.rs`), BAR cannot be mapped at the title's addresses (no section handle, `zero-copy-feasibility.md` 9.1); GPU-written members already live on the card by physical section (`VICTORY_SECTION_CARD`, 127 copies, 502 MiB) | told (journal-fed); next: the O(1) answer after the slot-restricted verify (item 5, section 0.3) | (b), high risk until verified |
| cached GPU memory (heaps 0/4, 1.6 GiB, write-back) | the CPU reads it (cached on the console): BAR reads at 40 MB/s rule it out; system memory: the card would read over the bus (latency 780 ns a dependent load) | `VICTORY_TOLD_CACHED` fails closed on untold writers (round 32 list) | (b) after the writers are hooked; ~0.4 ms |
| descriptors A/B, own uploads, FFX | n/a (ours, or CPU-only records) | told / ours | (c) stays (~0) |
| textures | (lane NT1/M1) | | |

How each would be verified: the told check / card check gates (`VICTORY_TOLD_CHECK=1`, `VICTORY_CARD_CHECK=1`) for
(b) classes, the class's own verify mode first (as `POOL_PULL=verify`, `DE_AFTER=verify` were), full-size captures
of faces, hair, skinned meshes, the HUD and the water at the same route frames on both sides, and for in place the
counters that prove the CPU never reads the card's memory (`wc in place` line: CPU READS OF IN-PLACE MEMORY).

## 1. What was built: `VICTORY_IP_COPY_OUT` (and the views census)

**The problem [M, D].** A title buffer copy whose source lies in the in-place arena and whose destination is a host
copy outside it (`HostList::place_copy`, `host\place.rs`) was given upload memory filled by the CPU at submission: a
read of card memory (BAR) into upload memory. Round 34's flights guard (`VICTORY_WC_INPLACE_FLIGHTS`) declares the
arena's shader writes to the flights in the air, so whenever a flight may write the source (`Placed::waits` -> `Yes`),
**the whole submission waits for every flight to land first**. On the owner's route this is a 2 KiB copy (+0x800)
out of a 14 KiB range a flight writes (arena +0x773ea300+0x3800), in about every other frame: 0.89 ms a frame of
waits in `nm-map-x-city` (0.74 + 0.15 for a second range), 1.0-1.3 ms in `lead-mv-upfix`, `lead-mv-texpar`,
`mk-keep-off`, `lead-rec-owner` [M: the "waited for flights" lines summed per frame]. On the path: "waiting for flights
it reads from" 0.86 ms [M, walk]. While it waits, the card runs dry behind it [I].

**The change [D, commit fc6867a].** With `VICTORY_IP_COPY_OUT=1` (default off; A/B-able by name in diagnostics builds)
the card copies out of the arena's buffer at the copy's place in the list (`CopyBufferRegion` from the in-place
buffer into the destination's host copy, between the full barriers every placed copy has), after what earlier lists
and flights wrote there in queue order - as the console's copy reads its source where it sits. No upload memory, no
CPU read of card memory, and `Placed::waits` gives `ForReaders` (only a CPU reader of the destination in the same
submission waits), as for a copy out of a host copy that shaders write. The destination is declared written by the
card (`Shadow::gpu_writes`), so its bytes are put into title memory by the landing before the title is told of the
submission. **Fail-safe rule:** only when the destination's card writes really land in title memory
(`Shadow::writes_come_back`: not a section member, not a copy-back-on-map candidate, not the graphics buffer under
`VICTORY_GRAPHICS_NO_BACK`, not write-combined under `VICTORY_WC_NO_BACK`, not mapped, not misaligned, not in place);
otherwise exactly as before (the CPU reads, the submission waits) - because the title may read the destination on
its CPU (exposure-like readbacks: `shadow.rs` notes that the 4070's cutscenes went black when such results stayed on
the card). Counters on the frame line: `title copies out of the in-place arena into host copies, per frame
(VICTORY_IP_COPY_OUT is on|off): by the card ..., through upload memory read on the CPU ...; by destination: [class
coming back / staying]`, and each new destination once (`a destination seen first`).
Unit tests (`host::place::nmem`, 2, pass): the source decision (arena / own / upload / none) and the wait rule.
Cost when off: one more `contains` test and the census's two atomics for copies whose source is in the arena (1-2 a
frame).

**`VICTORY_NM_CENSUS=1`** (diagnostics; with `VICTORY_REFCLASS=1`; build nmem-2): the views' refresh parts by view
(CPU / GPU), outcome (took / took nothing), where the copy lives (card / PC), and the part starts that take nothing
most often (a fixed 512-slot table, top 8 a line). Cost while on: per views part (~1,800 a frame) a few relaxed atomic
adds and at most 8 probes; off: one relaxed load per part with REFCLASS on, nothing otherwise. Unit tests
(`nmcensus::nmem`, 2).

## 2. Measured: `nm-ab1-x-city` (nmem-1, same-run A/B of both switches)

Run: `VICTORY_IP_COPY_OUT=1;VICTORY_IP_SKIP_FRONT=1;VICTORY_AB=10,VICTORY_IP_COPY_OUT,VICTORY_IP_SKIP_FRONT` + REFCLASS,
CRIT_METER, the trace, captures every 500 frames 2000-14000; 600 s, complete, exit 0, 0 errors. **COLD START** (a new
build folder: 1,278 pipelines pending at play, drained at +73 s): the first 100 s are left out of every fit below.
Tools: `nm\phasefit.py` (one-second meters per 10-s phase, fitted on both bits + draws + phase index), `crit_fit2.py`
(the trace's path per phase, the same fit; output `nm\out\nm-ab1-x-city.fit2.txt`), `nm\armstab.py` (per-arm
stability; `th\abstab.py` splits a phase's "on [...]" list on commas only, so with two switches the phases that have
both on were counted as off for both - its figures for this run are wrong).

| per frame, bit on - off (se) | `VICTORY_IP_COPY_OUT` | `VICTORY_IP_SKIP_FRONT` |
|---|---|---|
| **frame median (trace fit, 60 phases)** | **-1.52 (0.74)** | -0.70 (0.74) |
| frame, within-cycle (trace): mean / median, faster | **-1.48 (0.58) / -1.44, 23 of 30** | -0.63 (0.62) / -0.76, 16 of 30 |
| frame mean (trace fit) | -0.33 (1.07) | -0.69 (1.07) |
| frame median / mean (meter fit, 59 phases) | -0.80 (0.77) / +0.13 (1.03) | -0.75 (0.76) / -0.33 (1.03) |
| submitting thread on the path (trace) | -1.50 (0.84) | +0.50 (0.84) |
| stage "waiting for flights it reads from" (path) | **-1.20 (0.13)** | +0.14 (0.13) |
| waiting for flights (meter, submitting thread) | **-1.31 (0.15)** | +0.03 (0.15) |
| submitting thread jobs, wall / on a processor (meter) | -1.56 (0.52) / -0.14 (0.37) | -1.01 (0.51) / **-1.05 (0.37)** |
| submitting thread idle in the line (meter) | +1.63 (0.95) | +0.09 (0.95) |
| refresh parts a frame | +21 (20) | **-3,935 (20)** |
| lists' steps incl. refreshes (meter) | +0.01 (0.27) | **-0.81 (0.27)** |
| per arm (armstab, after 100 s): median / mean / p99 / > 50 ms / > 100 ms | off 39.4 / 46.4 / 151.5 / 31.1 % / 3.90 % ; ON 40.3 / 47.3 / 152.0 / 32.6 % / 4.16 % | off 40.2 / 47.6 / 155.4 / 33.0 % / 4.52 % ; ON 39.6 / 46.2 / 139.1 / 30.8 % / 3.57 % |

Counters [M]: with `VICTORY_IP_COPY_OUT` on, 1.0 copy out of the arena a frame (2.0 KB) by the card, 0 through upload
memory; every destination is **cached GPU memory** (a 2 KiB host copy at a new address each frame: a readback the
title reads), whose card writes land in title memory (`comes_back=true`); the "buffer copy at its place" waits are 0
in its on phases (0.73 ms a frame off). With `VICTORY_IP_SKIP_FRONT` on, 7,545-7,746 in-place steps a frame are left out
of the front's planning and the 3,960 no-op clean looks go.

**Reading.** `VICTORY_IP_COPY_OUT` does what it was built for (the waits go: -1.2 ms on the path) and the trace's frame
median follows (-1.5 ms, 2.5 se within-cycle, 23 of 30 cycles faster); the meter fit's -0.8 is within its se. Part of
the freed time comes back as the submitting thread waiting in the line (+1.6 ms idle): on this route the long list and
the title are the next poles (section 0.1). `VICTORY_IP_SKIP_FRONT` takes ~1 ms of processor time off the submitting
thread and 3,935 parts a frame off the helpers, but no path stage moves (its work was spread over the helpers); its
frame effect (-0.6 to -0.75) is inside the noise; its tail looks better (p99 155 -> 139, > 100 ms 4.5 -> 3.6 %) on one run.

**Pictures [M, viewed at full size].** Captures of both arms (`captures-nm-ab1-x-city`; phase of each capture by
`nm\capphase.py`): COPY_OUT on at 2000, 2048, 5000, 8192, 11000, 12500, 13500 (and edges 2500, 4096, 12000); off at
3000-4500, 6000-10500, 11500, 13000, 14000. Faces, the shirt print, cars, NPCs, foliage, the HUD and exposure right in
both arms (5000: the player's face and the street; 11000: the alley; 12500/13000: the player aiming). The flat radar
from 12500 on is in both arms and in the baseline (section 6, closed: not a fault).

### 2.1 The repeat: `nm-co2-x-city` (nmem-1, `VICTORY_IP_COPY_OUT` alone, on/off every 10 s, warm cache) [M]

Run: `VICTORY_IP_COPY_OUT=1;VICTORY_AB=10,VICTORY_IP_COPY_OUT` + CRIT_METER, the trace, captures every 1000 frames
2000-14000; 2026-12-04 04:42-04:54, 600 s, complete, exit 0, 0 errors, pipelines pending at play 0 (warm). 60 phases
(31 on); the trace walk (`crit_ab.py --skip 110`, `nm\out\nm-co2-x-city.ab.txt`) pairs 27 cycles.

| per frame, on - off | nm-co2 (this run) | nm-ab1 (section 2, two switches) |
|---|---|---|
| frame median, paired (trace) | **-1.67 (se 0.85)** | -1.52 (0.74) fit; -1.44 within-cycle median |
| frame mean, paired (trace) | -1.10 (0.84) | -1.48 (0.58) within-cycle |
| frame median, each ON phase against its two OFF neighbours ('A/B phase' lines, `nm\abpairs.py`) | -0.32 (0.66), 18 of 32 faster | (not readable this way: two switches) |
| stage "waiting for flights it reads from" (path) | **-0.55 (0.12)** (off 0.55 -> on 0.05) | -1.20 (0.13) |
| waiting for flights (meter, submitting thread) / "a buffer copy at its place" waits | 0.955 -> 0.250 / 0.693 -> 0 | -1.31 (0.15) |
| submitting thread jobs wall / on a processor / idle in the line (meter) | 26.44 -> 25.86 / 22.47 -> 22.41 / 16.11 -> 16.41 | -1.56 / -0.14 / +1.63 |
| submit group on the path (trace) | -0.78 (0.70) | -1.50 (0.84) |
| per arm (armstab): mean of phase medians / frame median / mean / p99 / > 100 ms | off 40.19 / 34.2 / 41.7 / 133.2 / 2.78 % ; ON 39.83 / 34.8 / 42.0 / 131.5 / 2.34 % | |

Counters: copies out of the arena by the card 0.965 a frame in the on phases, through upload memory 0.994 in the off
phases (the same ~1 copy, 2 KiB, every destination cached GPU memory, 254 / 252 windows) [M].

**Reading.** The removed wait is real and steady in both runs (path stage -0.55 here, -1.20 in nm-ab1; the meter's
"buffer copy at its place" waits go to 0). The frame figures agree in sign and size with nm-ab1 by the trace's pairing
(-1.67 / -1.52 median) but the 'A/B phase' lines' neighbour pairing reads only -0.32 (0.66); the stage it removes is
0.55-1.2 ms, so the honest frame claim is **-0.5 to -1.2 ms, inside 2 se on either run alone, the same sign on both**.
In this run the waits were smaller in the off arm (0.55 path) than in nm-ab1 (~1.3): the wait depends on how often
that 2 KiB copy lands behind a flight still running.

**Pictures [M, viewed at full size].** Arms by `nm\capphase.py`: COPY_OUT on at 4000, 6000, 9000, 10000 (and edges
3000, 7000; early 256, 1024); off at 2000, 2048, 5000, 8000, 11000-14000. Faces, the shirt print, the truck's lettering,
foliage, the HUD and exposure right in both arms. **One thing for the lead to look at:** 10000 (ON, looking down at
the alley ground by the laundry basket and the green "NO PARKING" dumpster) shows a lighter patch of ground with a
**stair-stepped edge** (steps ~16-30 px). Not matched: no off capture shows that spot up close (13000, off, sees it
from 20 m: no steps visible at that distance), and no other run's capture near the same time is at that spot (the
replay drifts; checked nt-map2 9600/10200, pb-trial2 6850, pb-trial3 7200, nm-ab1 9500/10000, tn-eq0 8375,
lead-rep-owner2 9500). The same kind of "blocky stair-step patches on the ground" is recorded in off references with
none of my switches (`the-line.md`: `captures-up-census2-s-city` 8000 and 14000), and the switch changes one 2 KiB
readback a frame, not a texture [I]. **Not attributed; not patched around.** The off arm's 8000 shows a small black
blob at the bottom edge (the known black marker blobs, other runs too); 14000 (off) the flat red radar (section 6).

**For the merge (the lead's decision):** two runs, same sign: frame -1.5 / -1.7 (trace medians), stage -1.2 / -0.55.
**The lead's decision (2026-12-04 ~05:20): kept OUT of the play candidate** after an outside reviewer's reading by
native present intervals (below). Candidate facts for later: `VICTORY_IP_SKIP_FRONT` is already in chainscan (10dc357
and 5833344: no commit needed, a switch only); `VICTORY_IP_COPY_OUT` is the one commit fc6867a (crates/victory-gpu only:
host.rs +2, host/place.rs, shadow.rs +22), which cherry-picks onto chainscan 5833344 with no conflict (`git merge-tree`;
the three files are the same in 10dc357 and 5833344); nothing else of nmem is needed (verify, writer trap, census, O1
are separate commits).

**Three readings of the same run, reconciled [M for each figure; the reading of them I].**

| reading | frames counted | pairing | median, on - off |
|---|---|---|---|
| the trace walk (`crit_ab.py --skip 110`) | intervals between the submitting thread's Present jobs; only frames with >= 20,000 list calls and <= 150 ms (every hitch over 150 ms left out); after 110 s | each ON phase against its two OFF neighbours, 27 | **-1.67 (0.85)**; mean -1.10 (0.84) |
| the 'A/B phase' lines (`abpairs.py`) | every frame of the phase by `ab.rs`'s clock (the title's present calls), hitches included; phases 6+ with >= 2,000 draws | the same, 32 | **-0.32 (0.66)**; mean -0.23 (0.73) |
| the reviewer's (= `armstab.py`'s per-arm lines) | native present intervals (frame meter), each phase's first 3 s left out, all frames | **none: each arm's frames pooled** | **+0.6** (34.2 -> 34.8); mean of phase medians -0.36 |

- The pooled reading compares different scenes: the ON and OFF phases see different stretches of the route, and the
  pooled median sits at the 30-fps pacing floor (half the frames are 33.3 ms), so it moves with the share of frames
  that miss the floor in whatever scenes fell in each arm (> 35 ms: 46.7 % off, 49.2 % on). The two paired readings
  control for the route but count different frames: dropping hitches over 150 ms and light frames (the trace) gives
  -1.67, keeping them (the phase lines) gives -0.32. That the trace's figure is 3x the stage the switch removes (0.55
  ms on the path) says most of it is noise in which frames were kept.
- **Honest statement:** COPY_OUT removes 0.55 ms (se 0.12) of the submitting thread's waiting on the path in this run
  (1.2 in nm-ab1) [M]; the frame-time effect is **not resolved** on this route: the readings run from -1.7 to +0.6 ms
  and none is outside 2 se, and the most the switch can give is the stage it removes (some of which comes back as idle
  in the line, +0.3 ms). Tails: > 100 ms 2.78 -> 2.34 %, p99 133.2 -> 131.5, but p99.9 215.7 -> 233.4 and max 317 -> 357
  - a handful of frames per arm, not attributable to the switch at this count. I agree with keeping it out on this
  evidence; a frame claim needs a quieter measure (several runs, or a frozen-frame bench of the wait), not a third run
  of the same kind.

## 3. The next native steps, designed (not built)


- **Item 4, D/E pulled by the card (`VICTORY_DE_PULL=verify|1`), ~1 day [D].** `Shadow::update_wide` today hands D/E's
  told runs to `take_told(.., de = true)` (read, compare, take the changed lines into the CPU side, send them up as
  runs and word pairs). The pool's pull (`host\pull.rs`) already opens the whole graphics buffer's committed section
  (174 MiB: pool C **and** D/E) as a heap and records card copies from it in the submission's send list, into the card
  side and the CPU side, after every other send. The step: call `pull::told` from `update_wide` too (its target test
  is the graphics buffer's copy, which holds D/E). `verify` exists in the same module: the CPU path as today, plus the
  pull into a verify buffer, compared after the card ran it; **the gate is the race this trades** - D/E's ring entries
  are rewritten by frame pacing, not fences, so a byte the title changes between our preparing and the card's run is
  read newer by the pull (the pool's verify found 0.1-0.4 B a frame in 8 of 247 windows; D/E may be worse). Removes
  the compare and take (~0.8 path), the "taken" memcpy (~0.3); the word pairs' scatter goes (runs instead); the
  publishing (0.57) stays. Risk to the picture: stale or too-new skinning input (exploding meshes, as `TOLD_WC=2` did)
  if the race is real - hence verify first, then a captures pair on faces / skinned characters.
- **Item 3, arena constants at 256 (`VICTORY_CB_PLACE` for the arena) [I].** 508 constants a frame lie in the arena,
  336 of them not 256-aligned: 92 copied by the card into the list's constant memory, 242 asked again, 30 at their
  place (the `constants from the card` line), costing 29 preludes a frame. U2's patch turned the pool's 12 `mov r8d,
  0x10` alignment immediates into 0x100; the arena's constant writers are not identified (needed: RE of who allocates
  CBV-bound blocks in the arena, then the same patch with the same fail-closed byte check). Removes up to ~1.2 ms of
  preludes only where a list has no other prelude reason (barriers, twins: 34 of 63 preludes have none of the fills).
- **Item 6, cached GPU memory told.** `VICTORY_TOLD_CACHED=1` fails closed on its untold writers (round 32's list);
  hooking them (`VICTORY_TOLD_CACHED_WRITERS`) removes 23 kernel askings over 53 MiB a frame (~0.4 ms path).
- **Item 5, views' O(1) answer**: section 0.3 (verify restricted to physical slots first).

## 5. Processes I ran while another engineer's run was in the game (the machine rule)

Only light reads; every build and trace walk went through `safe-build.ps1` (`-Who NM1`).
- During `st-trace1-x-city` (ST1, 23:01-23:13): `git worktree add` (candidate-5080-nmem), log greps and `medline.py` /
  `refclass_table.py` over finished runs' stderr.log (seconds each, one core), reading source.
- During the runs after mine (`rt-hwx3-prison`?, `tb-bench1-x-city`, `tn-sh1-x-city`, 23:25 onwards): `medline.py`,
  `refclass_table.py`, `abmeters.py` over `bench-nm-map-x-city\stderr.log`, `stages.py` over the walk's json (seconds,
  one core); `git commit`. The walk of `nm-map-x-city` and the build `nmem-1` were started by safe-build at 23:25:54
  (its own rule decided the moment, beside other engineers' jobs it also released then).
- 2026-12-04 00:00-04:40 (runs rt-hwx4, nm-ab1's neighbours, the vv runs' neighbours, pw-sbase, ...): the same light
  reads (`abmeters.py`, `armstab.py`, `phasefit.py`, `capphase.py`, `medline.py`, greps of finished runs' stderr.log),
  viewing captures, `git merge` / `git commit` in my worktree. Builds nmem-2 .. nmem-6 only through safe-build. nmem-4's
  test step (`cargo test`, started by my build script inside safe-build) waited on the shared target\all lock and held
  the queue's build lock: I stopped that cargo test process myself (my own process). I stopped my own waiting
  `route-run.ps1` for nm-base (the lead's order). Nothing heavy outside safe-build.
- During `dl-x3-prison` (04:54 onwards): `abmeters.py`, `armstab.py`, `th\abstab.py`, `capphase.py`, `abpairs.py` over
  `bench-nm-co2-x-city\stderr.log` (seconds each, one core); a `stat` loop over the capture folders' file times (~2
  min, one core, disk metadata only); PIL crops / a contact sheet of 7 captures. The walk of nm-co2 (`crit_ab.py` over
  the 2 GB trace, 04:55-05:15) was started by safe-build at 04:55:07 (its own rule decided the moment).

## 6. Separate picture item: a radar with no roads while wanted - CLOSED: not a fault (owner, 2026-12-04)

The owner says the flat radar with no roads while wanted is how the game looks. Kept below for the record.

- **Seen first in nm-ab1-x-city** (nmem-1): every capture with the radar shown, 12500 / 13000 / 13500 / 14000, in all
  four A/B arms (12500 IP_COPY_OUT on, **13000 both off**, 13500 both on, 14000 IP_SKIP_FRONT on): the radar is one
  flat colour (blue, or red at 13500) with no roads, while the player has 1-2 wanted stars (the replay had drifted
  into bushes under an overpass). No earlier capture of the run shows a radar at all. Contact sheet:
  `fault-sites\tools\nm\out\nm-ab1-minimaps.png`.
- **Baseline shows it too [M, viewed]:** `captures-lead-rep-owner1-x-city\frame-11500.png` (build **chainscan-5**, stock
  settings, no NM1 code; the owner's route replayed): 3 wanted stars, a street and a police car in view, and the radar
  flat red with no roads. It is the first capture of that run that shows a radar. In the same run at 12500 (no wanted
  stars) the radar shows roads (`frame-12500.png`). Contact sheet of the earlier replays:
  `fault-sites\tools\nm\out\replays-minimaps.png` (rep-owner1/2, step1/2: no other radar captures).
- So: **not caused by `VICTORY_IP_COPY_OUT` or `VICTORY_IP_SKIP_FRONT`** (an all-off phase shows it, and a build without
  either shows it). Whether it is the game's own wanted-level radar or a fault is open: in both runs roads are missing
  exactly while wanted, and present when not (rep-owner1 12500).
- **Not the decoration bake [D, log]:** the title's "decoration bake" draws (ST1's E2) are the character set-up pipelines
  `MSNC_VS_BakeDecorations` / `PS_BakeDecorations_*` / `PS_DecorationBlend` (`a one-shot character set-up pipeline`
  lines): ped decorations, not the map. Whether the radar's map is drawn by a dropped one-shot draw was not checked
  (needs the frame's op list: `frame-12500-ops.txt` / `frame-13000-ops.txt` sit beside the captures).

## 7. The streaming views' O(1) answer: the verify (`VICTORY_VIEWS_VERIFY=1`, nmem-3 = commit 98c774b)

The lead's order (2026-12-04 ~00:45): build only the checking mode first; one route run; the count of true misses
(card-visible bytes changed with no tell) must be 0, else name the untold writes; the O(1) answer only if it is 0.

**What the O(1) answer would use [D].** Every tell into the views stamps its 64 KiB blocks, in BOTH views (a tell at the
CPU view stamps the GPU view's block at the same offset, `told::tell` with the region's partner), with the drain that
publishes it (`told[p]`, `src[p]`, region shift 16). So the answer for a copy's block is "no tell stamped it since the
copy last looked": aliases are handled by the stamps themselves.

**What the verify does [D, `crates\victory-gpu\src\nmviews.rs`].** Checking only: nothing it does changes a refresh.
For refresh parts in the views whose copy's CPU side is what the card reads (not in place, not mapped, not a section's
member, no shader ever declared to write it, not a back-on-map candidate): a sample of (copy, 64 KiB block) pairs (8 a
copy, physical blocks first), each with the drain it was last looked at. At a refresh over a tracked block, the CPU
side is compared with title memory per 4 KiB slot before today's refresh (what the O(1) answer would leave) and after
it (what today's path leaves); title memory is read with `safecopy` (no fault), at the alias view if the address
cannot be read. Outcomes: same; changed and told since the last look (the O(1) answer refreshes it); **changed with no
tell since the last look**, held and decided `VICTORY_VIEWS_VERIFY_DRAINS` (8) drains later: a **race** if a tell
stamped the block meanwhile (bytes written before their tell was drained), **inside a hold** if the last tell was a
handout / told-before / ours within `VICTORY_LEDGER_HOLD` drains (today's path publishes those again; the O(1) answer
must too), else a **MISS**, split by H-V1's 4 KiB slot class: PHYSICAL (vertex / index / texel data), VIRTUAL (CPU
objects: U3's metadata stores), no class. Also counted: what today's path itself left different after its refresh.
Every miss is counted at each detection (a slot left stale is found again at the next look); the first 24 are
sampled with the block, slot, bytes per class, copy, last tell (drain, source), the look and the finding drain.
Budget `VICTORY_VIEWS_VERIFY_KB` (4096 KiB a frame, each check compares twice). Line every second:
`views verify (VICTORY_VIEWS_VERIFY=1), per frame: ...`. Unit tests `nmviews::nmem` (2).
**Limits:** the blocks are sampled, not all; "card-visible" is approximated by the slot class and by the part being a
refreshed (bound) range - whether a shader reads a given slot is not known; the writer of a miss is not named here
(U3's `VICTORY_VIEWS_WRITER` on branch `hv1-free` does that by guard faults; untold writes go to
`fault-sites\write-paths.md` for WH1).

### 7.1 Result: `nm-vv1-x-city` (nmem-3, owner's route, 600 s, complete, exit 0, 0 errors) [M]

Means a frame over 685 one-second lines (whole run incl. loading; the verify is checking only):

| | per frame |
|---|---|
| views refresh parts (CPU side not the reference) | 1,898 (4) |
| checks of tracked blocks (bytes compared, verify's own time) / over the 4 MiB budget | ~40 (4.0 MiB, 4.7 ms) / 1,860 parts not checked |
| same bytes / changed and told since the last look | 29.5 / 0.4 |
| **changed with NO tell since the last look** | **6.8** (17 % of the checks) |
| -> races (told within 8 drains) / inside a hold | 90 / 0 in the whole run |
| -> **MISSES** | **6.76**: VIRTUAL slots 6.71 blocks (20.8 KB); **PHYSICAL slots 0.044 blocks (35.8 B)**; no class 193 in the run |
| today's journal-fed path left a difference after its own refresh | 7.19 (virtual 22.4 KB, **physical 89 B**, no class 666 B) |
| whole run | MISSES: physical **628**, virtual 91,962, no class 193; races 90; untold 92,690 |

Census (`VICTORY_NM_CENSUS=1`, same run): every views refresh part lies in the **GPU view**: took nothing 1,323 parts in
the PC's memory (7.5 thread-ms) + 427 in the card's (3.0); took 72 + 33 parts (6.8 + 1.7 MiB).

**Reading.**
1. **The gate (0 true misses in card-visible slots) is NOT met**: 628 detections in H-V1 PHYSICAL slots (0.044 blocks a
   frame, 132 of 685 seconds, more in the driving part: minutes 8-11), all in 4 MiB **windows** over the GPU view, 32 B -
   2.8 KiB per slot, the same slots found again and again (0x815509000 17 times, 0x7d7577000 12, ...), last tell of the
   block always ours (src 1) long before. Writer not named (this verify has no guard); the table's candidates: the
   VCRUNTIME memcpy into the views (untold, WH1's `VICTORY_TOLD_COPIES_WIDE`), or metadata stores into slots whose
   H-V1 class is stale (the free hook H-V1F is off in the baseline: U3 found exactly that, 4 untold changes in
   "physical" slots that were metadata in reused slots). The sizes and the VIRTUAL bytes beside them in the same blocks
   point to the second [I].
2. **Today's path misses the same bytes**: it left a difference after its own refresh in 7.2 blocks a frame, physical
   89 B a frame - more than the O(1) answer's misses. So these are holes of the views' told contract, not of the O(1)
   answer: the journal-fed path does not take them either (our copies hold stale bytes there today) [M].
3. The O(1) answer itself (tell stamps per 64 KiB block, both views) agreed with "told" in every other case: 0 holds,
   90 races in 600 s.
4. Added to `fault-sites\write-paths.md` (three rows: physical, virtual, no class; status untold, found by NM1).
**Next (nm-vv2):** nmem-4 = this + the merge of `hv1-free` (H-V1F `VICTORY_VIEW_SLOTS_FREE=1` clears classes at the
title's frees; H-V2 `VICTORY_VIEW_SLOTS_TEX=1`; `VICTORY_VIEWS_WRITER=1` arming the pages of physical misses so the
storing code is named): if the physical misses vanish with H-V1F, they were stale classes (metadata); if not, the
writers are named.

## 8. "Split submission" (prepare N+1 while N is sent): what it would take here, whether it pays, where flicker comes from

Source of the idea: `fault-sites\buildwatch-study\buildwatch-findings.md` row 1 (their claims, unverified; Darner
`split_send` / `sender` / `wait_sent`, foxhound 662ed95; GPL-3.0: ideas only, no code taken). Not built (the lead's
order).

**What it moves, on this route [M, `nm-map-x-city` walk]:** the emit half of a submission: "copies in the card's
memory" 2.07 ms on the path (of it the list 1.24, taken 0.30), sending 1.21, the host's Present 0.50, noting what is in
the air 0.06, waiting for the heaps' records 0.03 = **~3.9 ms of the 21.2**; "waiting for flights" (0.86) is not emit
work (it waits for landings before preparing) and stays.

**What it would take here [D, from our tree]:**
1. A sender thread that owns, in submission order: `Host::card_before`'s recording (sends, scatter dispatches, hash
   passes, the pool pull's card copies), the compare plan, the wait for the heaps' records, `ExecuteCommandLists` +
   `Signal`, `card_sent` / the flights noted (`Sent`), and the present.
2. The submitting thread publishes "ready" after its refreshes and the take (`taken`: CPU sides -> the submission's
   OWN send memory, `VICTORY_SEND_OWN` - the precondition that a later preparation cannot rewrite what this one sends)
   and goes on to N+1 under the submission lock.
3. Every place that today assumes "everything prepared is on the queue" waits for the sender first (`wait_sent`):
   `late_blocked` / `blocked_by` (the flights' declared writes are known only once noted), `settle` and
   `settle_stale`, value and fence waits, synchronous submissions, the sweep, the present, the relay's landing order,
   `heap_marks` rounds, placed copies' `placed_copy` reference, card fills' preludes (FILL_FROM_CARD), the pool pull's
   pending runs (`pull::take`), the card check.
4. One sender keeps the queue order; the card copies of N+1 are recorded after N's.

**Why our "moving work does not pay" results apply only in part:**
- `VICTORY_WIDE_OWN` (serial-stages 5) moved jobs into the helper pool, which runs 94 % on a processor: the time came back
  as waits for the saturated helpers. A split's sender is a thread of its own, not that pool: closer to
  `VICTORY_LAND_ASIDE` (list resets to another thread: -1.2 ms on the path, frame within noise, a driver lock between the
  two threads' D3D12 calls suspected). The sender's work is mostly D3D12 calls on the same queue and lists the
  submitting thread records preludes on, so the same lock question applies [I].
- The machine runs 14.5 of 16 logical processors busy on this route: the sender gets a processor only part of the
  time; its ~3 processor-ms a frame (the emit half is ~75 % on a processor) must come from that slack [I].
- New since then (measured tonight): on the moving route the submitting thread is 45 % of the path and already idles
  9.2 ms a frame waiting for the translation of one long list; `VICTORY_IP_COPY_OUT` removed 1.3 ms of its waits and
  its idle grew by 1.6 ms. Overlapping 3.9 ms of emit with the next preparation shortens the path only in the frames
  where the submitting thread is the pole: **expected ~1-2 ms of frame here, not their 5.5-7.5** [I] (their figure is
  thread time off the busiest thread, on builds where that thread was 45 of a 47 ms frame).

**Where the flicker comes from (Darner's distant trees) [I, from how our tree orders things]:** a preparation that runs
before the previous submission is on the queue sees the world one step early:
- its "flights in the air" do not yet include N's declared shader writes (noted at send), so N+1 may read title memory
  (copies, fills, textures) that N's shaders will write - the stale-read case `late_blocked` exists to stop; GPU-built
  instance / LOD buffers (what distant trees are drawn from) are such memory;
- `heap_marks` rounds and descriptor records written for N+1 while N's lists still name the same slots;
- card fills and card-side blocks (Darner keeps these on the line's thread with `SUBMIT_SPLIT=2`), and the pool pull's
  pending runs, which today are taken by the same submission that refreshed them.
A miss there is intermittent by nature (it depends on whether the sender is behind), which is what a flicker is.
Verification it would need: a `verify` mode that keeps the order but records, per submission, every read decision made
while the previous one was unsent and checks it against the flights noted at its send; the told and card checks; dense
capture bursts of distant foliage while driving.

## 9. Builds and the shared target folder (the lead's BUILD-FOLDERS.txt rule)

`git diff --stat chainscan -- crates apps` on `nmem`: only `crates/victory-gpu` (descriptor/host.rs, host.rs,
host/place.rs, ledger.rs, ledger/told.rs, lib.rs, nmcensus.rs, nmviews.rs, refclass.rs, shadow.rs, textold.rs,
textold/slots.rs, textold/vw.rs, texture.rs, watch.rs; 3,284 lines added, most from the hv1-free merge). victory-gpu has
a build.rs that lists its sources by absolute path, so every one of my builds compiled my own victory-gpu and its
dependents. No run of mine relied on a change in an exposed crate. But nmem-1..nmem-4 were built in the shared
`target\all`: their leaf crates (victory-loader and the others without a build.rs) may be another worktree's version
of that moment (not known which; chainscan's own is the likely one for most). From the next build on,
`nmem-build.sh` uses `E:\crash\victory-scarlett-5080-runs\target-nmem`.

### 7.2 Result: `nm-vv2-x-city` (nmem-4 = 6beacc3: + hv1-free merge; `VICTORY_VIEW_SLOTS_FREE=1`, `VICTORY_VIEWS_WRITER=1`) [M]

600 s, complete, exit 0, 0 errors. Means a frame over 695 one-second lines:

| | nm-vv1 (no free hook) | **nm-vv2 (free hook on)** |
|---|---|---|
| misses a frame (blocks) | 6.76 | 5.02 |
| PHYSICAL-slot misses: blocks a frame / bytes a frame / whole run | 0.044 / 35.8 B / 628 | **0.028 / 79 B / 445** |
| VIRTUAL-slot misses: blocks / bytes a frame | 6.71 / 20.8 KB | 3.76 / 19.2 KB |
| no-class misses: blocks / bytes a frame / whole run | ~0 / 0.7 KB / 193 | 1.40 / 0.8 KB / 21,647 |
| physical misses in a staged texture's memory / in none (buffer data) | - | **0 / 0.028** |
| misses today's refresh took / left | - | 0.002 / 5.02 |
| races / holds (whole run) | 90 / 0 | 91 / 0 |

With the free hook, slots the title gave back lose their class: 21,647 misses moved to "no class" (they were stale
VIRTUAL / PHYSICAL classes), and the physical ones fell by a third (628 -> 445) but did not vanish.

**The writers (`VICTORY_VIEWS_WRITER=1`, the pages of physical misses armed, 4 at a time, 20 pages in the run):** 82
storing instructions of the title caught, **all into VIRTUAL (60) or no-class (22) 4 KiB slots, none into a physical
slot**; every changed 4 KiB page on those pages is explained by such a store (116 virtual, 28 no class); **no "NO FAULT,
NO TELL" change**. Full list (code, class, bytes, frame, page, return addresses): `fault-sites\tools\nm\out\nm-vv2-writers.txt`.
They are the metadata writers U3 found (placement 0x144da6341, the teardown < 0x14259105d < 0x142592d0f < 0x142215eca,
refcounts 0x1450289d6, the pointer table 0x1455d134c) and more of the same kind (0x144faf8e0 / 0x144faff64 family,
0x14055dd90's callees, 0x1447cac7c, 0x14003817c, 0x14017dc6a, 0x14087d26a, 0x144dd1d87, 0x144f38ba9, ...).

**Reading [I].** No writer of card-read (physical) data was caught untold. The physical-slot "misses" sit in buffer data
(no staged texture over them), next to metadata bytes in the same 64 KiB block, and none of their pages showed a store
into a physical slot while armed: most likely class timing (bytes stored while the slot held CPU objects, the slot
placed physical for a new resource before the verify looked) rather than untold vertex/index writes. Not proven: the
next check counts a slot only if it was physical at its last look AND at the finding, and arms more pages at once.
What a wrong picture would look like if one is real: buffer data of a streamed resource read by a draw through a 4 MiB
window over the GPU view: wrong vertices or indices (a stretched or exploded mesh piece) for at most until the next
tell of that block; none seen in any capture tonight.

### 7.3 The refined verify for nm-vv3 (nmem-5 = nmem 5fdcd81) [D]

The lead's gate: 0 TRUE misses over the full route, driving included. Changes against nm-vv2's verify:
- **whook c37e4a6 merged** (WH1): `VICTORY_TOLD_VIEWS_STORES_GPU=1` tells the three instance writers' stores through the
  GPU view too (WH1 read nm-vv2's log and found 0x1455c76f0 storing 56 B into 64-byte instance records in a PHYSICAL
  slot through the GPU view; the store stubs' bitmap covered the CPU view only). Merge conflict in `watch.rs` only:
  both fault handlers kept (the views writer's first, then the writer census's).
- **A physical miss is TRUE only if** its slot was physical at the last look (a 16-bit mask kept per tracked block) AND
  at the finding, AND the differing bytes meet the exact extent of the live chunk H-V1 placed over the slot (H-V1's hook
  notes each physical chunk's `dest..dest + size` per 4 KiB slot while the verify is on, `told::physical_extent`; a slot
  with no extent noted counts as inside: the safe side). Otherwise it is counted as "physical only since the look" or
  "in the slot's slack" (beside a small chunk in its 4 KiB slot).
- The writer trap (`VICTORY_VIEWS_WRITER=1`, 8 pages at once) arms the pages of physical-at-both misses (slack or true).
- Unit tests `nmviews::nmem` (3): per-slot differences with first/last offsets, the extent rule, race / hold / miss.

### 7.4 nm-vv3: STOPPED by the lead before it ran (2026-12-04 ~05:15; the owner's order: DLSS, stutter/fps, ray tracing first). Do not requeue until the lead says.

**The exact command** (build nmem-5 = cccf87d, already built; in its own target folder; hook c37e4a6):

    powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\route-run.ps1 nm-vv3-x-city -Build nmem-5 -Extra "VICTORY_VIEWS_VERIFY=1;VICTORY_VIEW_SLOTS_FREE=1;VICTORY_VIEWS_WRITER=1;VICTORY_VIEWS_WRITER_MOST=8;VICTORY_TOLD_VIEWS_STORES_GPU=1;VICTORY_REFCLASS=1;VICTORY_CRIT_METER=1"

(600 s, the owner's moving route, driving part included, minutes 8-11.) If a build with WH1's aadbf44 is wanted
instead, nmem-7 = nmem 424e94e (merge done, not built): `safe-build.ps1 "bash .../tools/nmem-build.sh nmem-7" -Who NM1`
and `-Build nmem-7` above. Read with `python fault-sites\tools\nm\vvread.py nm-vv3-x-city` (light: the since-start
counts at the end, when each TRUE / slack / new-since-look count moved, the TRUE samples, the writer trap's last line).

**What it decides.** Gate: **0 TRUE misses over the whole route** (a byte our copy of a streaming view lacks, in a slot
that was PHYSICAL at the last look and at the finding, inside the extent of the live chunk H-V1 placed there, with no
tell since the look and none within 8 drains after).
- **0 TRUE:** the views' tells cover every card-visible write on this route: build nothing new; run the O(1) answer
  already built (`VICTORY_VIEWS_O1`, nmem-6 = b77c055, default off; `=verify` counts what it would leave) as a same-run
  A/B with captures (`VICTORY_AB=10,VICTORY_VIEWS_O1`), the lead told first. Expected gain: the views' refresh parts
  (1.66 ms wall a frame on the route, section 0.1) minus the stamps' cost; picture risk: stale instance/skinning data
  in streamed buffers if a writer is untold (the verify is the guard).
- **TRUE > 0:** the trap names the storing instruction and its stack (`views writer` lines); it goes into
  `write-paths.md` for WH1 to hook, then this run again. The O(1) answer stays off.
- Slack / new-since-look counts alone do not fail the gate (bytes beside a small chunk in its 4 KiB slot, or a slot
  that became physical after the look: no card resource reads them at that moment).

## 10. The mapping lock's reader waits (stutter and fps; the lead's job of 2026-12-04 ~10:00)

### 10.1 Step 1, read only: `bench-lead-play1-dlss-x-city` (play-1 = chainscan 5833344 + DLSS) [M unless marked]

Tools: `tools\nm\maplock1.py` (windows of time after the first native present), `maplock2.py` (at similar draws, the
halves by lock wait), `settlesplit.py`. The reviewer's file `E:\crash\gptnew.md` section 2 was checked: its windows are
reproduced exactly.

| after the first present | native fps | > 50 ms | reader waits ms a frame (sum over threads) | longest | changes of mapping a frame | texback::land waits, submitting thread / other threads | relay: landing in all | submitting thread: waiting for flights | settles: title memory read |
|---|---|---|---|---|---|---|---|---|---|
| 400-500 s | 29.8 | 2.2 % | 2.77 | 30.7 ms | 56 | 0.000 / 1.15 | 3.83 | 0.65 | 0.60 |
| 600-700 s | 20.9 | 36.0 % | 25.14 | 68.9 ms | 267 | 0.000 / 13.13 | 17.13 | 7.29 | 7.02 |

- **Who reads (blocking):** `texback::land` (WHOLE address space; on the relay thread, in "landing: read-backs,
  telling the title", before the title is told the card is done and before the landing the submitting thread waits
  for), `texback::Target::new` (WHOLE; while a draw that writes a copied-back texture is prepared), `texture::fill_plane`
  and the texture refresh (ranged on the texture's memory: their waits 0.000). Every other reader tries (`_now`) and
  falls back. The remaining ~12 ms a frame of reader waits is not split by this run's meters (Target::new or fill_plane).
- **Who writes:** only the title's own mapping calls (`xmem.rs`: `lift_thread`, `map_alias_in`, `map_aliases_now`,
  `scatter`; the wc arena once), each announcing the views it touches. The fine lock lets an announced writer go
  first, so a whole-address reader waits for a moment with none announced: at ~13,000 changes a second it starves.
  The remap meter was off: operations and ranges not in this log.
- **On the path?** No trace in this run. The relay's landing time grows by the same 12-13 ms as texback's lock waits;
  the submitting thread's waiting for flights (settles for title memory read by buffer copies) grows 0.65 -> 7.29.
  At similar draws (`maplock2.py`, low / high halves by lock wait): 2000-2500 draws: lock 1.4 / 17.6 ms a frame,
  flights 0.5 / 4.2, native mean 34.4 / 37.4 ms, > 50 ms 4.0 / 14.2 %; 2500-3000: lock 9.0 / 30.0, flights 2.2 / 7.2,
  mean 34.7 / 45.7, > 50 ms 10 / 31 %. Medians sit on the 33.3 floor in both halves (why the reviewer's median check
  showed nothing). [M: the correlations; I: the causal chain, from the code; the card is busier too: the relay's wait
  for the card 11.3 -> 16.5 ms.]

### 10.2 Step 2/3, built: `VICTORY_TEXBACK_RANGED` and `VICTORY_MAP_LOCK_SITES` (branch nmlock 59837c1 off chainscan 5833344; build nmlock-1) [D]

- `VICTORY_TEXBACK_RANGED=1` (default off, A/B-able): `land` and `Target::new` hold `[at, end)` of the texture's own
  title allocation (its ticket's range) on the fine lock instead of the whole address space. The ticket rule is
  unchanged: no change of that allocation's mapping between the ticket's start and the write-back; a change of it
  before the landing's hold invalidated the ticket (`title_memory_unmapping` / `title_memory_remapped` call
  `texback::remapped` inside the change, whose writer ranges cover every address it touches), so the landing skips.
  `Target::new` reads the layout from the resource object (ours, never remapped) and then takes the ranged hold before
  tracking. Effective only with `VICTORY_MAP_LOCK_FINE=1` (on in the route's settings).
- `VICTORY_MAP_LOCK_SITES=1` (default off): readers that waited by caller (`#[track_caller]` through
  `title_memory_reading*_in` and `fine::read`), thread and arm; the 8 longest waits over 1 ms per 5 s with the writer met
  (caller, ranges, bytes, announced how long before), the changes that went by, guest frame and newest submission;
  writers by caller (`#[track_caller]` through xmem's `remapping_in`): changes, their wait for readers, held time,
  bytes announced. Cost when on: two clock reads and a small map update per change of mapping (~5 ms of title-thread
  time a second at 13,000 changes a second), one map update per reader that waited; off: one switch read.
- Texback's own waits by arm: landing / making targets, submitting thread / others.
- Unit tests: `watch::fine::nmlock` (a ranged reader waits only for overlapping writers, a whole reader for every
  writer, a writer only for overlapping readers), `texback::nmlock` (the ticket rule under ranged holds: a change
  before the ticket leaves it valid; a change elsewhere runs under the landing's hold and leaves it valid; a change of
  the allocation does not begin under the hold, and invalidates the ticket after it).
- Crates: victory-gpu (texback.rs, watch.rs) and victory-hle (xmem.rs: one `#[track_caller]`); neither is exposed
  (both rebuilt per worktree, BUILD-FOLDERS.txt).
- The read-back textures: the kinds in `VICTORY_TEXTURE_BACK` (default the four water formats: the ocean's wave
  height and displacement maps, 256x256 R32 / R32G32 and two small ones) that the title's CPU samples for what floats
  on water (boats). Nothing on screen is drawn from the landed bytes; what could change is CPU-side buoyancy.
