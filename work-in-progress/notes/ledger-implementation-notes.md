# Known-writes ledger (`VICTORY_LEDGER`): implementation notes

Source tree: `candidate-5080-graphics-noback\source`. Paths below are relative to `crates\victory-gpu\src`. Every
edited file has a `<name>.bak-ledger` copy next to it. To revert, copy each one back and delete `ledger.rs` and `ledger\wide.rs`.

What this covers:
- The design is `layer-known-writes-design.md`, closing section.
- The coordinator's additions from `re-constants-upload.md` are included: three allocator thunks, the
  memcpy/memmove/memset IAT hooks, and the page trailers.
- Build status: the diag build (`--profile diag --features diagnostics`) and `cargo check --release` (no diagnostics)
  both pass. Neither produces a warning in a new or touched file.
- Rounds 1 and 2: verify ran against the live game without a crash (`bench-seriess-5080-gameplay-ledger-verify`,
  `...-verify2`). Round 2 had all 3 imports hooked. Round 3's verify was clean. Mode 1 ran as a live A/B
  (`...-ledger-on-ab`) without a crash but was 13 ms a frame slower. Round 4 cut that to 3.4 ms. Round 5 is built (both builds
  pass) but has not been run. Round 6 (`VICTORY_LEDGER_WIDE=verify`) ran clean live. Round 7 (`VICTORY_LEDGER_WIDE=1`)
  ran an A/B in which D and E never turned on (round 8: a registration bug, fixed, not yet rerun).
- Round 13 (below): built, both builds pass, **nothing of it has run live**. Backups of every file it touched sit
  beside them as `*.bak-r12` (also `crates\victory-hle\src\lockhook.rs` and `crates\victory-hle\src\modules\xmem.rs`).
- Round 13 ran live (five runs, 2026-11-28 23:03-23:32, below in round 14). Round 14 (below): built, both builds
  pass, **not run**. Backups of every file it touched sit beside them as `*.bak-r13` (`shadow.rs`, `ledger.rs`,
  `ledger\told.rs`, `ledger\wide.rs`, `watch.rs`, `lockmeter.rs` (copied, unchanged), `crates\victory-hle\src\lockhook.rs`).

- Round 14 ran live (`r14-native-ab`, `r14-views-verify`, `r14-native-profile`). Round 15 (below): built, both builds
  pass, **not run**. Backups of every file it touched sit beside them as `*.bak-r14`.

- Round 15 ran live: `VICTORY_TOLD_WC=2` (alone with the views, and under the umbrella) draws the main player's skinned
  mesh as spikes. Round 16 (below): a correctness round. Built, both builds pass, **not run**. Backups of every file it
  touched sit beside them as `*.bak-r15` (`ledger.rs`, `ledger\told.rs`, `ledger\wide.rs`, `watch.rs`, `shadow.rs`,
  `host.rs`). New file: `ledger\check.rs`. No machine code changed (no native stub test needed).

- Round 16 ran live (`r16-wc2-check`, `r16-native-check`): picture right, wc check 0, D/E and pool differences in every
  window. Round 17 (below): built, both builds pass, **not run**. Backups `*.bak-r16` beside `ledger.rs`,
  `ledger\check.rs`, `ledger\wide.rs`, `ledger\told.rs`, `shadow.rs` (and, unchanged, `watch.rs`, `host.rs`). One new
  machine-code stub (the slab slot stub), tested natively: 38 checks pass.

- Round 17b ran live (`r17b-native-check`: picture right, `stale ranges 0` in 51 of 52 windows). Round 18 (below):
  built, both builds pass with round 17's warnings exactly, **not run**. Backups `*.bak-r17b` beside `ledger.rs`,
  `ledger\told.rs`, `ledger\wide.rs`. One new title patch (the generic lock's entry, Bink's stub template at a new place),
  tested natively: 22 checks pass.
- Round 18 ran live (`r18-native-check`): the lock hook did not install (its pattern spelled out a TLS load the loader
  rewrites). 18b (end of Round 18): built, both builds pass, **not run**; backups `*.bak-r18`.
- Round 18c ran live on the open-world save (`bench-mandy-r18c-*`): stray flying quads with the pool and wide alone.
  Round 19 (below): built, both builds pass, **not run**. Backups `*.bak-r18c` beside `ledger.rs`, `ledger\wide.rs`,
  `ledger\check.rs`, `ledger\told.rs`, `shadow.rs`, `copystat.rs` (and, unchanged, `watch.rs`, `host.rs`). One new
  title patch (block pool A's pop call), tested natively: 41 checks pass.
- Round 19 ran live on the open-world save (`bench-mandy-r19-*`): quads with wide on, also with the slabs as holes;
  block pool A pops 0.0 a frame. Round 20 (below): instruments, no fix. Built, both builds pass with round 19's warnings
  exactly, **not run**. Backups `*.bak-r19` beside `ledger.rs`, `ledger\wide.rs`, `ledger\check.rs`, `shadow.rs`,
  `host.rs` (and, unchanged, `ledger\told.rs`, `watch.rs`). New file `host\cardcheck.rs`. No machine code changed.
- Round 20 ran (`bench-mandy-r20-cardcheck`): the card check found the cause (H1, E's ring entry 1). Round 20b (the
  fix, "card unknown", default on): built, both builds pass, **not run**; backups `*.bak-r20`.
- Round 26 (below; rounds 21-25 are in their own notes): wc mode 3, the cached verify and probe, the scoreboard,
  `VICTORY_NATIVE_UPLOADS=2`. Built, both builds pass, **not run**. Backups `*.bak-r25` beside `ledger\told.rs`,
  `ledger\wide.rs`, `ledger.rs`, `watch.rs`, `lockmeter.rs` (and this file). No machine code changed.

- Round 28A (below; engineer A of round 28: cached GPU memory and ring entry 0): built, both builds pass, ran 4 times
  (`bench-r28a-*`). Backups `*.bak-r27` beside `ledger.rs`, `ledger\wide.rs`, `ledger\told.rs`, `watch.rs`, `shadow.rs`
  (and this file). No machine code changed.

- Round 30 (top section below; engineer C: the pool allocators' blocks told at their list's submission,
  `VICTORY_LEDGER_SUBMIT_TELL`). Backups `*.bak-r29` beside `ledger.rs`, `ledger\check.rs`, `list.rs`, `list\thin.rs`,
  `queue.rs`, `host.rs` (and this file). New file `ledger\submit.rs`. No machine code changed (`ledger_patterns.py`:
  all patterns hit once in the file and in the loaded image).

## Round 30 (told at submit, `VICTORY_LEDGER_SUBMIT_TELL=1|verify`; engineer C)

**Status (14:20, written mid-round so nothing is lost on an interruption):** built (diag build and release check both
pass, no warning in a touched line), installed in `candidate-5080-ledger\victory.exe`. Runs so far: `r30-verify-mandy`
(stopped by hand: that first verify compared every block under every bound range, 3.4 M pairs a frame, and ran the game
at 0.6 fps; fixed: sampled), `r30-verify2-mandy` (sampled verify, in flight). Not yet run: `=1` on either save, the
A/B, the card check.

**Status (14:25, handed back mid-round; see 30b below for the gates run since):** the tree is the installed build (built 14:16: diag build `Finished diag
profile [optimized + debuginfo]`, release check `Finished release profile [optimized + debuginfo]`; a later instrument for
the wide ranges' kinds was reverted unbuilt, so tree = installed exe). `r30-verify2-mandy` was still running when this was
written (its result.json not yet there; its log read up to ~57 windows). **Not done:** `=1` on the open-world and prison
saves (told check + `VICTORY_CARD_CHECK=1`), the A/B `VICTORY_AB=20,VICTORY_LEDGER_SUBMIT_TELL`, the pictures.

**Verify numbers (`r30-verify2-mandy`, open world, stage 1, hold 6 feeding, per frame over ~75-86-frame windows):**
- 24-34 k pool blocks a frame into windows (5.6-7.2 MiB); 102-110 closes took a window (116-118 closes found it empty);
  102-110 lists a frame submitted with blocks; 6 threads have a window; **0 outside the pool's parts, 0 without a window,
  0 aged (no close within 64 drains), 0 bundles', 0 reset unsubmitted**: every pool block was tied to a submitted list.
  Blocks waiting for their list's submission at a line: ~26 k (about a frame's worth).
- The hold path (what feeds the copies here): told check stale ranges > 0 in 34 of 57 windows (pool; indirect arguments
  and counts, table buffer views; blocks last told 7-64 segments before): round 29's failure reproduced.
- **Misses told at submit fixes** (bound range over a submitted block whose bytes differ from the copy after the
  refreshes): 0.00-0.07 a frame sampled 1 in 8 (so ~0-0.5 a frame), e.g. `0x15438f00+0x240 differs from the copy (5 B)`,
  0x240-byte blocks, compared 10-21 drains after their list's ECL (the host submission that reads them comes that late).
- **Rewritten since their list's submission (what told at submit would leave out): 0.00 in every window.**
- Bound ranges of at most a page over a block whose list was not submitted yet (the guard's): **0.0 a frame**.
- Bound ranges wider than a page: 31-36 a frame, ~28-31 MiB of open parts under them (they cover the whole 27 MiB pool:
  a view over the pool); left by the guard (publishing them would re-take ~30 MiB 35 times a frame). What binds them was
  being instrumented (reverted unbuilt). **Risk**: a shader reading another context's unsubmitted block through such a
  view is not covered by told at submit (the hold covered it only within 6 drains of the allocation).
- TAKES (hold path): the copies read 30.6-38.3 MiB as told for 5.7-7.4 MiB told new (5.1-5.3 per KiB); told at submit
  publishes each block once (expected ~1 per KiB plus the narrow guard's, 0 here).

**Why.** Round 29's stage 1 (`VICTORY_CHAIN_PRIORITY=2`) puts the layer's threads above the title's, so the title fills
pool blocks later relative to the drains: with hold 6 the told check had stale pool ranges (indirect arguments, table
buffer views) in 18 of 52 windows, their blocks last told 7-64 segments before; hold 24 fixed it at 67 ms against 54 ms
(the copies read ~32 MiB a frame as told for ~6 MiB told new: every block re-taken for the hold).

**How a block is tied to a submission (`ledger\submit.rs`).**
- The three pool allocator entries (0x144d9d990 `add rcx,0x12780` and 0x14555df00 `add rcx,0x12300` into the core
  0x144d9d9a0; 0x144e3cbf0 `add rcx,0x12780` into the 16-aligned core 0x144e3cc00) keep their round-1 stubs. Their
  callback `victory_ledger_wrote` now asks `submit::allocated`: a block wholly inside the pool's 4 KiB parts goes into
  **its thread's window** (a per-thread `Mutex<Vec>`), and (with `1`) is not told.
- **The title's `Close`** (the list table's slot 9, now `title_close`; the thin lists' `list_close`) hands the thread's
  window to the list (`List::submit_blocks`). The thin replays and back lists call `close` itself (on the title's thread
  too, `translate_one`) and take nothing. A bundle's window goes to the hold.
- **The title's `ExecuteCommandLists`** (`queue::execute`, first thing, before `behind`, the cuts, the waits, detach)
  takes each named list's blocks and tells them *after their bytes* (`AFTER`: published once), joined across `READ_GAP`,
  into the submitting thread's ring: the next drain publishes them, the refreshes take them once. A list's blocks are
  final then (the console's GPU reads them from that call on).
- **The bound guard** (fail closed against a list that reads another thread's block before that block's own list went,
  and against 4 KiB false sharing: a context keeps allocating in the same page after a close): each pool part counts its
  blocks not yet told at their submission; right after each host submission's drain, every `Step::Refresh` of its lists
  of at most 128 KiB (a pool page) that meets such a part has those parts (cut to the range) published at once (taken
  with the bytes as they are; the block is told again at its own submission). Bound ranges wider than a page span other
  contexts' pages (the first verify saw 14-20 MiB a frame of open parts under them while loading): counted, not published.
- **Still on the hold** (the old tell, from then on): a block not wholly inside the pool's parts; a window no `Close`
  took within 64 drains (`age_out`, every 8 drains, into the drain's `new`); a bundle's blocks; a list reset without being
  submitted. Copies (the memcpy imports) into the thread's last block while it is still in its window are left out as
  the hold did (the window's generation changes at a close or an age-out).
- **Producers that keep the hold, and why:** the ring (0x140031e30, D/E: allocations reused across frames and read by
  lists of any context), the slab slot pops (persistent objects read for many frames), the own/told classes (own uploads
  are told at submission since round 13). Only the pool's bump allocations belong to one context's recording.
- **A rewrite after the submission that told it** is counted apart by the told check ("WRITTEN AFTER THE SUBMISSION
  THAT TOLD IT", inside the stale ranges, not let off); a relooked difference over a block whose list is still
  unsubmitted is "in flight (pool, its list not submitted yet)".

**verify** (`=verify`, diagnostics only): the hold feeds the copies; windows, lists and parts are kept beside it; at each
ECL a block's digest is noted; after each submission's refreshes, 1 in 8 of the (bound range, submitted block) pairs, up
to 512 a submission, are compared: bytes differing from the copy (what the hold took: the misses told at submit fixes),
bytes changed since the block's submission (what told at submit would leave out; apart: those with an unsubmitted block
in their parts, the page's next life), page trailers apart (0x18-byte trailers are allocated through the core at each
page's top and rewritten by the fence records: the first verify's "rewritten" samples were all `...ffe8+0x18`).

**First verify (`r30-verify-mandy`, loading only, 3 frames a window):** 37-49 k pool blocks a frame into windows (7-9
MiB), 100-130 closes a frame took a window, ~100 lists a frame submitted with blocks, 6 threads with a window, 0 outside
the pool's parts, 0 aged; misses the hold made 0-0.33 a frame (timing distorted by the verify itself).

**Meter line** (every 5 s, per mode in force): `submit tell (VICTORY_LEDGER_SUBMIT_TELL=..., round 30) ...`: blocks
into windows, closes, lists; PUBLISHED AT SUBMIT blocks/KiB/runs; STILL ON A HOLD and why; THE BOUND GUARD (bound pool
ranges, those over unsubmitted blocks, KiB published; the wide ones left); TAKES (publications a block, hold 6 before;
the copies' told KiB per KiB told new); VERIFY (as above).

### 30b (the prison save's stale pool ranges; the re-bind tell)

**What the coordinator's gates showed with round 30's build (`=1`, stage 1):** open world `bench-mandy-r30-submit-tell-on2`:
told check `stale ranges 0` in all 53 windows, card check THE BUG 0, picture clean. Prison `bench-prison-r30-submit-tell-on`:
10 of 52 windows not 0: 2-18 pool ranges (242 B to 242,632 B), bound as table buffer views (once root SRVs as one-view
tables, once other); and twice (19:47:32/42, loading) 55 "old path" ranges in copy #4292 `0x28089bd0000+0xc8000`.

**Which case each is (from that log).** The prison's `submit tell` lines: 10.5 k blocks a frame (3.2 MiB) all told at
their submission (publications a block 1.00; the copies read 0.99 KiB as told per KiB told: was 5.1-5.3 with the hold),
**0 on a hold** (0 outside the parts, 0 aged, 0 bundles', 0 reset unsubmitted), the guard 0 narrow ranges over unsubmitted
blocks. So none of the stale ranges is an exception kept on the hold, nor a block read before its list went. The samples:
"the title's bytes as they were" at the relook, the 64 KiB block "last told 2-113 segments before", ranges up to 0x1c259
bytes: **bytes written in place, with no allocation, after the submission that last told that memory** (persistent pool
blocks the title rewrites, e.g. per-frame instance or table data kept across frames). (The round-30 label "written after
the submission that told it" was per 4 KiB part, and the part's last tell was any block's; 30b keeps the part's last
allocation, its last submission tell and its last guard/re-bind publication apart and prints all three in the sample.)
Under the hold such a block is equally untold (no allocation tells it again), so this is not new to round 30; the
indoor scenes have more of it.

**The old-path ranges** (`0x28089bd0000+0xc8000`): a title committed buffer (`CreateCommittedResource`, 800 KiB, upload
heap: attributes 0x70800000, memory type 3 = CPU-visible; its memory from the title's own XMem allocator, mapped above 40
bits: "a GPU address above 40 bits" at 19:47:18), bound as root CBV/SRV, its host copy carded. It is on the old path
(write-watch / guards), which round 30 does not touch; stale only in two loading windows.

**The fix: the re-bind tell** (`ledger\submit.rs`, `guard`; `VICTORY_LEDGER_SUBMIT_REBIND=0|1`, default 1 with the submit
tell). In the same pass as the bound guard, every bound pool range of at most a page whose parts have had no block handed
out for 24 drains (a persistent block bound again) is published at that submission: compare-before-send takes only what
changed. A transient block is told once at its list's submission as before (its parts had an allocation lately).

**Run `r30b-prison-on`** (prison save, stage 1, `=1` with the re-bind tell, `VICTORY_CARD_CHECK=1`): told check **pool
stale 0 in all 46 windows** (round 30's build: pool stale in 10 of 52); one window (mid-run) with 114 "old path" ranges in
the same kind of buffer (`0x1b81fc10000+0xc8000`, the title's 800 KiB committed upload buffer, root CBV/SRV, "never told /
not kept"). Card check THE BUG 0 in all windows. Per frame: 22.3 k pool blocks (5.6 MiB) told at their submission in 138
joined runs, 0 on a hold, the guard 0 narrow ranges over unsubmitted blocks; RE-BIND 37 ranges (6.3 KiB) a frame; the copies
read 1.00 KiB as told per KiB told (the hold: 5.1-5.3). 14.8 fps / 67.7 ms (the told and card checks on). Pictures (frames
2750, 3450) as `captures-prison-r22-candidate-check`.

**The old-path buffer** is not round 30's: in the prison A/B it is stale in a window wholly with the submit tell OFF
(20:14:09, 5 ranges) too. copystat lists it under "copied whole (memory not watched)" at ~0.01 copies a frame: neither
write-watch nor guards cover this XMem memory, so a title write reaches its copy only when a refresh copies it whole. Most
likely a real (rare, loading or scene-change) staleness of the old path; it could also be a title write from another
thread racing the submission, which the check cannot tell apart. Not touched this round.

**The told check's second look (30b, `check.rs`).** The open-world A/B showed two windows wholly in ON with 1 and 5 pool
ranges, all "in the bound range 0x2ae40000+0xae00000" (the whole graphics buffer bound as one table buffer view) over a
block whose list was unsubmitted at the check and told at its submission just before the relook (the tell still in a
ring). Such a difference is now looked at once more, 8 drains on, after that tell was published; judged then. Samples now
name the bound range and the part's last allocation / submission tell / guard-or-re-bind publication.

**A/B `VICTORY_AB=20,VICTORY_LEDGER_SUBMIT_TELL`** (stage 1, told check on in both phases; 180 s; phase medians; the
loading phase and one 177-frame hitch phase each side left out):
| save | ON (submit tell + re-bind) | OFF (hold 6) | like draws |
|---|---|---|---|
| open world `r30b-ab-mandy` | 53.5, 54.0, 54.3, 57.2, 58.8, 59.8 ms (n 6, median 55.8, draws 5.2-8.9 k) | 53.2, 56.2, 57.7, 59.5, 59.7 (n 5, median 57.7, draws 5.1-9.1 k) | 7.6-9.1 k draws: 57.2 vs 59.5 (n 3/3) |
| prison `r30b-ab-prison` | 45.5, 49.1, 52.4, 53.4, 53.6, 54.5 (n 6, median 52.9) | 46.8, 48.0, 54.2, 55.3, 57.1 (n 5, median 54.2) | 4.5-4.7 k: 45.5 vs 46.8/48.0; 5.5-6.3 k: 52.4/53.6/54.5 vs 54.2/55.3; 2.4-2.9 k: 49.1/53.4 vs 57.1 |
Ledger cost on the submitting thread (median of 5-s windows wholly in a phase, the told check left out): open world 7.37 ->
6.69 ms a frame (copies' told path 1.94 -> 1.37, drain 1.68 -> 1.35); prison 7.14 -> 6.21 (1.60 -> 1.14, 1.31 -> 1.03).
Told bytes the copies read a frame: 25.9 -> 5.3 MiB (open world), 21.0 -> 4.0 MiB (prison), for ~4-5 MiB told new.
**Told check by phase** (5-s windows wholly in one phase): prison ON 14 of 14 windows 0, OFF 8 of 15 stale (pool); open
world ON 17 of 20 windows 0 (the two wide-binding ones above, run before the second look was built, and the old-path
buffer once), OFF 15 of 23 stale.

**Pictures:** `captures-r30b-prison-on` frames 2750 and 3450 against `captures-prison-r22-candidate-check` (same view,
right); `captures-r30b-ab-mandy` frame 3450 (clean; the reference `captures-mandy-r29-stage1-picture` frame shows another
moment of the replay).

**Builds (final, 15:20):** diag `Finished diag profile [optimized + debuginfo]`; release check `Finished release profile
[optimized + debuginfo]`, no warning in a touched line; installed in `candidate-5080-ledgerictory.exe` (sha 7441b8a2...).
Files changed in 30b: `ledger\submit.rs` (re-bind tell, part history, the meter's re-bind and wide counts),
`ledger\check.rs` (the second look, samples with the bound range and the part's history, the wide count).

**Risks.** Wide bindings (whole-pool or whole-buffer views, 9-35 a frame) are not guarded: a shader that reads another
context's unsubmitted block through one is not covered (the told check sees no such case once the second look waits for
the block's own tell). The re-bind tell catches in-place rewrites of persistent pool blocks only when they are bound by a
range of at most a page and their parts saw no allocation for 24 drains; a persistent block sharing a 4 KiB part with
fresh allocations is not re-told. The A/B differences are 1-2.5 ms with n 5-6 a side: inside the noise of single phases.

### 31 (the title's own writers: item 1 found, nothing hooked yet; stopped to report)

Backups `*.bak-r31` beside `lockmeter.rs`, `resource.rs`, `ledger.rs`, `ledger\submit.rs`, `ledger\check.rs`. Built (diag
`Finished diag profile [optimized + debuginfo]`; release check `Finished release profile [optimized + debuginfo]`, no
warning in a touched line) and installed in `candidate-5080-ledger\victory.exe`.

**New probe switch (diagnostics):** `VICTORY_PROBE_COMMITTED=<bytes>`: every title committed buffer of exactly that width
(`resource::create_committed`) is kept in the F23 writer probe (`lockmeter::probe_keep`; re-armed every round, 64 KiB
blocks, 16 at most); the probe makes it read-only for a frame once a second and logs each writer's stack.

**Item 1, the 800 KiB upload buffer (`r31-probe-prison`, prison save, stage 1, `=1`):** the buffer
(`0x2a19bd00000+0xc8000` in that run) faulted in 168 of 179 probe rounds (0 rounds with any other writer), every time with the same stack:
`VCRUNTIME140!memcpy (_NLG_Return2+0x511/+0x63f) < victory-image-f44b2f3a6ef11c20.dll!ffxDispatch+0x4ab < +0x4cf7 < +0x541a
< +0x11ec4`. That image is the title's **`amd_fidelityfx_upscaler_xbox.dll`** (the loader maps it as
`cache-async-study\images\victory-image-f44b2f3a6ef11c20.dll`, preferred base 0x180000000; the game exe itself exports only
`__XMemAllocationHooks__`). So the writer is AMD FidelityFX's upscaler: inside `ffxDispatch` it copies each dispatch's
constants with `memcpy` into its own upload buffer (a committed upload-heap buffer, 800 KiB, the title's XMem memory above
40 bits) and binds them as root CBVs (the told check's "root views (CBV, SRV as descriptor)", bound ranges of 64 KiB).
- Why nothing tells it today: the ledger hooks `memcpy`/`memmove`/`memset` only in the **game exe's** import table
  (`ledger::import_slots(image, end)`); the FFX DLL imports VCRUNTIME140 on its own, unhooked. And even a tell would go
  nowhere: `told_src` sends a tell outside the pool, D/E and the told regions to the views (`told::hooked_elsewhere`), not
  to the old path's copies.
- The memory is not watched (no write-watch, no guards: copystat's "copied whole (memory not watched)"), so the old path
  copies a refreshed range whole each time (`Shadow::update_tracked`, the `NOT_WATCHED` branch); a difference survives
  only where a refresh was skipped or the FFX copy came after the submission's refresh (FFX recording the next frame into a
  ring slot the earlier submission binds). Which of the two the told check's 1-2 windows a run are was not settled.
- **Hook to build (not done):** the same IAT copy stub (`ledger::copy_stub`, natively tested since round 2) on the FFX
  DLL's `memcpy` slot (find the module by its loader name, walk its import table as `import_slots` does), behind
  `VICTORY_TOLD_FFX=1` (default off); its tells routed to the old path: mark the range written for the copy over it (so a
  skipped refresh takes it) and stamp it for the told check (a difference told after the check is a write for a later
  list, in flight; one told before and still different is stale). Then the told check on both saves, the card check, the
  pictures, the A/B.

**Not started:** item 2 (writers of the re-bound persistent pool blocks; the same probe, fed from the re-bind tell's
ranges) and item 3 (the 28A2 writers and 0x1450ebad0).

#### 31, continued (second engineer): item 1 built and verified

Same tree, same install (`candidate-5080-ledger\victory.exe` + `victory.pdb` from `target\noback\diag`). The source is a git
repository now (baseline 297b817 took most of item 1 mid-work; item 1's rest is commit 866049a). Ghidra (java) ran
throughout: timings noisy.

**Item 1, `VICTORY_TOLD_FFX=1` (default off; in a `VICTORY_AB` list too).** Files: `ledger\ffx.rs` (new), `ledger.rs`
(`copy_stub_words`: the copy stub's bytes with its bounds and Rust function in words of its own; three stubs at 0xa00/0xa80/
0xb00 of the stub page, words `W_FFX_LO/HI/COPIED/REAL` = `W_COPIED`+18..23, `victory_ledger_ffx_copied`, `ffx::at_drain`
at each submission's drain), `host.rs` (`Batch::add`: the in-front and refresh-once skips refused over pages FFX told),
`ledger\check.rs` (class "FFX upload (old path, told)", let-off of a difference told since its drain, samples with the
last tell), `ledger\told.rs` (`region_class`).
- **Two modules hold an `ffxDispatch` export**: the title's FidelityFX loader `victory-image-f2a1938cf34f2ba6.dll` (0x8000
  bytes, `ffxDispatch` +0x1520, imports `memcpy` only, slot +0x3000) and the upscaler `victory-image-f44b2f3a6ef11c20.dll`
  (0xc4000 bytes, `ffxDispatch` +0x19f0; `memcpy`/`memmove`/`memset` slots +0x280e8/+0x280f0/+0x280f8, all VCRUNTIME140).
  Both are hooked (looked for every 16 drains for 8192 drains; the upscaler shows 2 s after the loader). The first build took
  the first module found (the loader): 0 tells (`r31-ffx-prison`, kept as a control run).
- The stubs' bounds are the whole address space: every copy the DLLs make is told: **105-107 tells, 237-241 KiB a frame**,
  all into old-path memory (into a told class's memory 0.0 a frame on both saves), 537-539 pages told in all; 20 refreshes a
  frame are not skipped because of it. Copies into a told class's memory would go to `told_src` as the exe's memcpy (none seen).
- Old-path tells are kept per 64-byte line with a number (`GEN`; its value at each submission's drain kept). The told check:
  a difference told since its submission's drain is a write for a later list (counted as "written after the drain"); else
  class "FFX upload (old path, told)" (looked at again as before; the sample says how many tells before the drain).

| run (stage 1, `=1`, told check) | windows | stale windows | card check THE BUG | FFX let-offs / FFX-class stale |
|---|---|---|---|---|
| `r31-ffx-prison` (loader only hooked: control) | 57 | 0 | 0 in 82 | - |
| `r31-ffx2-prison` (both hooked) | 58 | 29, all **wc** (copy #915 0x994cca580+0x2e000, see below) | 0 in 82 | 0 / 0 |
| `r31-ffx3-prison` (final build) | 57 | 0 | 0 in 82 | 0 / 0 |
| `r31-ffx4-prison` (final, pictures) | 58 | 1 (wc, 1 range, copy #5780, last told 14123 drains before, near load) | 0 in 83 | 0 / 0 |
| `r31-ffx3-mandy` (final) | 57 | 0 | 0 in 82 | 0 / 0 |
| `r31-ffx-ab-mandy` (A/B, no card check) | 55 | 0 | - | 0 / 0 |
| `r31-ffx-ab-prison` (A/B, no card check) | 56 | 1: **old path 6 ranges in the FFX buffer** (copy #4282 0x28e9d780000+0xc8000, root CBV, 21:17:59) in an **OFF** phase (phase 2, the hitch after loading) | - | 0 / 0 |

So: in every ON window of both saves (4 ON runs and 12 ON phases) no old-path range was stale, and the one old-path window of
the round came in an OFF phase, in the FFX buffer, as rounds 30/30b saw. The check never met a difference in an FFX-told
range in ON (let-offs 0): with the refreshes over FFX's pages no longer skipped, no difference was left to judge. The
old-path window is intermittent (0-2 a run before), so 0 in ON is consistent with the fix, not a proof over many runs.
- **wc stale in `r31-ffx2-prison`** (29 of 58 windows, 116-512 ranges each, 4-byte fields at a 0x5c0 stride in copy #915
  0x994cca580+0x2e000, "last told 15-57 drains ago; at the check"): not FFX's (the next run with the same hook behaviour
  had 0, and FFX copied nothing into told memory). An intermittent wc miss of its own; open, not looked into.
- **A/B `VICTORY_AB=20,VICTORY_TOLD_FFX`** (stage 1, told check on, 180 s; phases 0-2 left out: loading and the hitch):

| save | ON (ms, draws) | OFF | like draws |
|---|---|---|---|
| open world `r31-ffx-ab-mandy` | 55.7 (5.1k), 55.3 (5.6k), 63.2 (10.7k), 58.0 (8.7k), 56.0 (8.3k), 59.6 (9.4k): median 57.0 | 55.0 (5.1k), 52.8 (5.3k), 53.7 (6.3k), 58.4 (8.9k), 50.8 (5.8k): median 53.7 | 5.1-5.6k: 55.7/55.3 vs 55.0/52.8/50.8; 8.3-8.9k: 58.0/56.0 vs 58.4 |
| prison `r31-ffx-ab-prison` | 56.6 (2.4k), 56.1 (2.8k), 45.1 (4.5k), 51.2 (5.5k), 53.0 (6.3k), 53.3 (6.3k): median 53.2 | 58.9 (2.9k), 46.9 (4.6k), 44.7 (4.7k), 52.6 (6.1k), 53.6 (6.4k): median 52.6 | 4.5-4.7k: 45.1 vs 46.9/44.7; 6.1-6.4k: 53.0/53.3 vs 52.6/53.6; 2.4-2.9k: 56.6/56.1 vs 58.9 |

At like draws the two sides are within 1-3 ms either way (the open world's medians differ by draw mix: its ON phases had
the heavier scenes). No cost shows above the noise.
- **Pictures**: `captures-r31-ffx4-prison` frames 2750 and 3450 (ON run): the same views as `captures-prison-r22-candidate-check`
  2750 and `captures-r30b-prison-on` 3450 (the r22 reference's 3450 is another moment), clean (hair, glass, light shafts, the
  cellmate's face at the left edge). `captures-r31-ffx-ab-mandy` frame 4450 (an ON phase; 3450 fell in an OFF phase): the
  character's face close up, clean; `captures-r30b-ab-mandy` 4450 is the same scene from another camera moment.

**Item 2 (stopped at the writers' list: more than 3).** New diagnostics switch `VICTORY_PROBE_REBIND=1` (`ledger\submit.rs`
`guard`; `lockmeter::told_probes`): every bound pool range the re-bind rule picks (at most a page, its parts idle 24 drains)
has its 4 KiB page(s) handed to the F23 writer probe (`probe_also`, 16 runs a round, one round a second). It works with
`VICTORY_LEDGER_SUBMIT_REBIND=0` too (the ranges are picked and counted either way). Run `r31-rebind-probe-prison` (prison,
stage 1, `=1`, REBIND=0, told check, `VICTORY_TOLD_FFX=1`): 223 probe rounds, 168 with a fault. Writers by the faulting
instruction (page-faults counted; callers as the stack's next frame):

| writer (function+offset of the store) | faults | callers |
|---|---|---|
| 0x14018849c in **0x140188430** (allocates a 0x18-byte record with 0x144d9f400, then stores into a 0x58-stride table) | 228 | 0x144daa050 49, 0x144ed46ba 42, 0x140032554 34, 0x140369a60 24, 0x1404f4251 20, more |
| 0x144e9b4e2 in **0x144e9b480** | 92 | 0x140004a4a (only) |
| 0x142474afc in **0x142474a90** | 22 | 0x14248ff61 |
| 0x144d9f059 in **0x144d9efd0** | 10 | 0x14248c418 8, 0x1400321d8 2 |
| 0x14325bef7 | 2 | 0x140055f81 |
| VCRUNTIME memcpy through our exe-import stub (0x7fffa6ab0230: already told after the copy) | 36 | - |

Five untold writers, so not hooked (the brief: more than about 3, list and stop). Caveats: the probe arms whole 4 KiB pages,
so a writer here wrote some block in a page that holds a re-bound range, not necessarily that range; 0x140188430 and
0x144d9efd0 sit beside the pool allocator (0x144d9f400 is called with size 0x18, align 8): possibly the title's own
bookkeeping records in pool pages rather than GPU-read data. The told check of that run (REBIND=0) had **pool stale 0 in all
57 windows**, unlike round 30's 10 of 52; the probe's faults may change the timing (or the probe's fault path may take the
page), so this run is no evidence for REBIND=0. The REBIND=0 gate without the probe was not run this round.

**Item 2, continued (coordinator: hook in order of count, stop when the gate passes). Commit 2289f0b.**
- **0x140188430** (228) read: `lea rsi,[rcx-0x12780]`; if `[rcx+8]` is 0 it calls **0x144d9f400** `(rsi, 0x18, 8)`, a thunk to
  the entry **0x144d9f410** (`add rcx,0x12780; jmp 0x144d9f450; int3 x4`: the pool cores' entry shape) of a **third
  allocator core 0x144d9f450**, which no hook told; it then fills the 0x18-byte record (`[rbx]` the free-list link of a
  0x58-stride table entry, `[rbx+8]`, `[rbx+0x10]`; the faulting store 0x14018849c). So it is the "allocate and fill" case.
  **`VICTORY_TOLD_POOL_WRITERS=<bits>`** (default 0), bit 1: that entry jumps to the pool cores' tested allocation stub
  (`pooltable::make_stub`, at 0xc00 of the stub page, word `W_CORE3` = `W_COPIED`+24); each block it gives is told as the two
  cores' blocks are (`victory_ledger_wrote`: the submit tell's window or held `hold()` drains). Found by its bytes
  (`pooltable::third_core`: the entry's 8 bytes and the jump's target checked); log "the third allocator core's entries
  hooked ... core=+0x4d9f450 entries=1 redirected=1".
- **0x144e9b480** (92) read, not hooked: it writes a 0x18-byte record at the END of a block (`[base + size - 0x18]`: 0, the
  owner, an index): a pool page's trailer, which the told check already counts as the title's dead bytes. Bookkeeping, dead to
  the GPU. 0x142474a90 (22) and 0x144d9efd0 (10) not read: the gate passed without them.
- **The gate passes, but not because of the hooks:** with `VICTORY_LEDGER_SUBMIT_REBIND=0`, no probe, told check on:
  `r31-rebind0-prison` (NO pool-writer hook: the baseline) 58 windows, 0 stale; `r31-pw1-prison` (bit 1) 58 windows 0 stale,
  card check THE BUG 0 in 83; `r31-pw1-mandy` (bit 1) 57 windows 0 stale, THE BUG 0 in 82; the A/B below: pool stale 0 in
  every window of both phases. Round 30's 10 of 52 prison windows were measured before round 30b's second look in the check;
  on this build re-bind off shows no pool stale at all on either save, hooked or not. So the re-bind tell is no longer
  needed by this gate. I did not make REBIND default 0; that is the coordinator's call.
- **A/B `VICTORY_AB=20,VICTORY_LEDGER_SUBMIT_REBIND`, bit 1 on in both phases** (`r31-rebind-ab-prison`, prison, told check;
  phases 0-2 left out): ON (re-bind) 58.7 (2.4k draws), 55.0 (2.8k), 46.6 (4.5k), 52.1 (5.4k), 54.2 (6.2k), 53.2 (6.3k),
  median 53.7; OFF 63.1 (3.0k), 48.1 (4.7k), 47.0 (4.7k), 53.6 (6.0k), 53.2 (6.3k), median 53.2. Like draws: 4.5-4.7k 46.6
  vs 48.1/47.0; 6.0-6.3k 54.2/53.2 vs 53.6/53.2. No difference above the noise (Ghidra running). The open world A/B was not run.
- **Pictures:** `captures-r31-pw1-prison` 3450 (the cell; her face in profile, clean), `captures-r31-pw1-mandy` 3450 (his face,
  glass, foliage: clean).
- **The wc stale came back** in `r31-rebind-ab-prison`: 44 of 57 windows, both phases, copy #3905 **0x994c6e580+0x2e000** (the
  same 0x2e000 buffer as `r31-ffx2-prison`'s 0x994cca580; the same 4-byte fields at a 0x5c0 stride; "last told 12-54 drains
  ago; at the check"). It shows for a whole run or not at all: 2 of 7 prison runs this round (with FFX on in all 7, the third
  core hooked in 1 of the 2 and in 1 clean run too). No link to the pool-writer hook or the re-bind phase. Writer not found
  (not chased, as asked).

**Item 3 (28A2 and 0x1450ebad0): not started (my context is short).** Where to begin: the 28A2 list above.

**What is still discovered after this round:** the re-bound persistent pool blocks (published at each submission by the
re-bind tell, a compare not a tell: writers above); the cached GPU memory's writers (0x144fe7080, 0x140e81c80, 0x1401ab400,
the chunk tables) and root-view tails (`VICTORY_TOLD_CACHED` still fails closed); D's fixed region (0x1450ebad0, 3.5-3.8
hole faults a frame); the wc net's misses (mode 3) and the intermittent wc difference above; everything else on the old
path. The FFX DLLs' copies are told with `VICTORY_TOLD_FFX=1` (default off).

**Builds (final):** diag `Finished diag profile [optimized + debuginfo]`; release check `Finished release profile
[optimized + debuginfo]`, no warning in a touched line; the installed `candidate-5080-ledger\victory.exe` is this diag build
(with its pdb).

### 32 (engineer E: the intermittent wc difference; 28A2's cached writers; what still asks the kernel)

Commit on `main`: cc18d55 (all the code; these notes are outside the repository). Runs used builds in folders of my own (`r32-engineer-e`, `-e2`,
`-e4`: a queued run's exe cannot be swapped by an install); the final build is also in `candidate-5080-ledger\`
(+pdb). Ghidra (java) ran most of the round: timings noisy. Scratchpad tools: `gdis.py` (disassembly), `uniq.py`
(pattern counts), `f23agg.py` (F23 writers by block), `cwtest\cwtest.rs` (native stub test).

**Baseline** (as `r31-pw1-prison`): stage 1 = `VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;
VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;
VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;
VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1` + `VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1` + `VICTORY_TOLD_CHECK=1`.
Under it **wc runs as mode 2** (`told: wc arena on ... mode="2` in every run, round 31's too), not mode 3.
**`VICTORY_TOLD_POOL_WRITERS=1` dropped from the baseline**: 0x144d9f450 calls 0x1400049a0 → 0x144d9d990 (the hooked P1)
at 0x144d9f46d and again at 0x144d9f4c6 after taking a page, so bit 1 tells those blocks a second time (confirmed from
the code, as `ghidra-findings.md` Q1.7 says; no counter run). Harmless, not a new class.

**Item 1: the intermittent wc difference: the told check's artefact; the check fixed; the title's writers also hooked.**
- **The buffer** (my disassembly; `ghidra\ghidra-findings.md` Q1.8 agrees): a ring of three 0x2e000 instances (B0
  0x994c6e580, B1 0x994c9c580, B2 0x994cca580 in every run; the lock picks `obj[frame % 3]`), 128 records of 0x5c0.
  **0x14501ea20** (frame start, from 0x140164474) locks it with the generic lock (record **0x14ab1a6c8**, a global held
  all frame; also the 6000-byte index table A, record 0x14ab1a688, memset 0xff) and at once rewrites every record from
  `+0xa0`: 0, **a fresh LCG random u32 at `+0xa8`** (0x14501eb85), -1s, 1.0 vectors, `memset(+0x1c0, 0, 0x400)`. The slot
  writer 0x1403afa00 (from 0x1403aef50, cl = slot) fills slots later in the frame (and A); 0x14527ace0 (frame end) runs
  0x14527ad90 per record and unlocks (the hooked unlock tells `[ptr, +0x2e000)`). B1/B2 are bound as table buffer views;
  one instance also with no kind ("other": the stale copy in every stale run).
- **Writers seen** (F23 probe kept on the three copies, `r32-wcprobe1-prison`, 200 rounds): only 0x14501ea20's stores and
  memsets (0x14501eb50/eb93/ebad/ebb7/ebc7; memmove < 0x14501ebe7, 0x14501eaf7), 0x1403afac8/0x1403afcca (< 0x1403aef91),
  0x14527af2c (< 0x14527ad20) and our relay's landings: all inside the lock window.
- **The stale run with the diagnostics** (`r32-noarm1-prison`: 33 of 53 windows stale, all wc, all in B0, copy #3879
  "other"; the probe not arming the buffer): **9,403 of the 9,408 differences (41 windows) lay in the lock window of
  record 0x14ab1a6c8 locked after the last drain and not open at it** (`told::wc_window_at`, a lock time per slot), 0 in
  a window locked earlier, 5 in none (not sampled; see the gate). The bytes: title `+0xa8` = the new random, `+0xa0/+0xa4`
  = 0 (just zeroed by 0x14501ea20), the copy = the previous use's complete record (its `+0xa0` counts 5..0x11 from the
  slot writer). So each submission checked had been drained before the title began that instance's next use: the
  bytes it was compared with were written after its drain. B0/B2/B1 were unlocked (told) 960/959/955 times, each every
  ~51 drains (3 frames of ~17).
- **Verdict: not staleness.** The check let a ledger class's difference off when told since the submission's drain, but
  judged wc's at once, assuming no wc write between a submission's drain and its check; a frame-start lock window opened
  in that gap is such a write. Run-long or absent: the order of the title's frame-start lock against the drain and check
  of the submission that binds that instance with no kind is a phase of the run's threads, set at load and kept (my
  reading; not proven beyond the counts above). Arming the probe on the buffer (round-31 style, once a second) hid it:
  0 of 7 prison runs with it armed; 1 of 10 without it (`r32-noarm1-prison`; not in noarm2, slots1, gate1-4, cached1-prison, pic-prison, ab-dyn-prison: the last seven would have shown it as let-off lines).
- **Fix (`ledger\check.rs`):** a wc difference inside a lock window whose record was locked after the last drain and that
  the last drain did not see open counts as written after the drain (the told check line's `written after the drain
  (told since it)`; its own line `told check, wc written after the drain (round 32): N differences let off ...`), not
  stale; each is looked at again 32 drains on (`taken by the copy since / STILL DIFFERENT WITH THE TITLE'S BYTES AS THEY
  WERE / the title wrote them again`: after the unlock; a copy nobody binds in between stays as it was, so the second
  count is not by itself a stale read). A wc difference in a window open at the drain, or in none, is still stale.
- **The title's writers told (`ledger\wcslots.rs`, `VICTORY_TOLD_WC_SLOTS=1`, default off, A/B-able):** call sites
  0x140164474 (0x14501ea20) and 0x1403ae4f1/0x1435b4464/0x144eeb434 (0x1403aef50) redirected (operand only) to two copy
  stubs (`ledger::copy_stub_words`, natively tested since round 2; bounds the whole address space); after the function
  returns, B and A are told whole (2.0 a frame, 190 KiB) / the slot's 0x5c0 bytes and A (2.0, 7 KiB), `told::SRC_HOOK`.
  In mode 2 this only has the next drain ask those blocks (the open window's readers did already), so it does not change
  the finding; it is what wc mode 3 needs (its notes come from tells; this window's only other tell is at frame end).
- **Gate:** prison, the check fixed, the probe not arming the buffer (`r32-engineer-e4` build): `r32-gate1..4-prison` 0 / 1 / 0 / 0 stale windows of 52 / 52 / 50 / 52, and no let-off line (the run-long phase did not occur in them: 1 run of 10 without the probe's arming had it, `r32-noarm1-prison`); (`r32-gate5-prison`) **met the phase**: 4,416 differences let off in 23 windows, and **all 4,416 were taken by the copy 32 drains later** (still different 0, rewritten 0): delivered after the unlock, as the explanation says; but 1 window of 54 kept **1 stale range: 0x994c9f428+0x4** (B1's record 8 `+0xa8`, copy #306 "other", title a new random, copy the old; in no lock window at the check, B1's unlock 0 drains before it, the part last told 49 drains before): a window that **closed** between the last drain and the check, whose start-of-window write no submission had taken while it was open. That is a late tell (the round-15 palette's kind), not this artefact; `VICTORY_TOLD_WC_SLOTS=1` tells that write at 0x14501ea20's return, so the next drain asks it: **not yet run in the phase** (the four runs with it on did not meet the phase). So the gate is 4 of 5 clean for this buffer, the fifth with 1 range of 4 bytes. gate2's one stale range is not this buffer: the load-time miss in (3) below. With the title's writers told (`VICTORY_TOLD_WC_SLOTS=1`): `r32-slots1-prison` 0 of 53 (an intermediate build, `r32-engineer-e3`, with a since-fixed sampling bug: an index past a 4-byte array, reached only on a told-class difference; none came), `r32-cached1-prison` 0 of 52, `r32-pic-prison` 0 of 52, `r32-ab-dyn-prison` 0 of 58. So the gate is met for this buffer by explanation (the counts of `r32-noarm1-prison` above), not by five runs that each met the phase.
- Diagnostics added: `VICTORY_PROBE_SPAN=<bytes>` names every copy of that span (start, id, kind, class), and with
  `VICTORY_PROBE_SPAN_ARM` unset or 1 keeps the first 4 in the F23 probe; its wc samples carry the title's and copy's 4
  bytes, wc mode 3's baseline, the block's state, the big unlocks over it and the lock window now; a line per probed copy
  and the stale fields' history every 5 s.

**Item 2 (28A2): three writers and the dynamic vertices hooked; the gate not met.**
- **`VICTORY_TOLD_CACHED_WRITERS=<bits>`** (`ledger\cachedw.rs`, default 0, A/B-able): entry hooks (`told::entry_stub`,
  framed, on a stub page of our own), told before the bytes (`SRC_HOOK_BEFORE`, held a drain): bit 1 **0x144fe7080**
  `[rcx, +0x180)`; bit 2 **0x140e81c80** every class of the AABB slot table `[0x1476b23b8]` (count word 0x1476b23c0,
  0x80 a class): its four arrays (owner 8 B, AABB 0x20, last 4, state 4 an entry); bit 4 **0x1401aa7f0** (store
  0x1401ab400) `[[0x1499aaab8], count*0x70)`, count the dword at 0x1499aaab4 (the loop's bound, 0x1401aa902). Each found
  by its bytes, once, at the expected address. Live: 0x144fe7080 0-12 tells a frame (prison 0-4.5 KiB), 0x140e81c80 16
  (12 KiB), 0x1401aa7f0 1 (0.3 KiB).
- **Item 2b, `VICTORY_TOLD_DYN_VERTS=1`** (same file, own switch, A/B-able): the dynamic-vertex sub-allocator
  **0x14517a290** (82 sites) hooked at entry: the sub-block it will hand out of its cached block (`[ctx+0x126b0] +
  [ctx+0x126d8]*[ctx+0x126dc]`, `edx*r8d` bytes, when it fits `[ctx+0x126a0]`) told as the pool cores' blocks
  (`victory_ledger_wrote`: the submit tell's window); otherwise it takes a new block through 0x14517a480 → P3 (hooked).
  Measured: open world 0.9 sub-blocks a frame (0.9 KiB) against 16.5 calls taking a new block; prison 0.0 against 12.
  The gap is real but small in these scenes.
- Native test (`cwtest.rs`, the template copied byte for byte, the new replays push r15/r14/r13 and push
  r15/r14/rsi/rdi/rbx): 15 checks pass (results through the stub, arguments, our own RtlLookupFunctionEntry /
  RtlVirtualUnwind walk from the told side to the caller, and the replay unwound at its `push [resume]` and at its
  `ret`, rsp and r15 right). `RtlCaptureStackBackTrace` stops at any of our stubs (2 frames): true of told's existing
  stubs too; the F23 probe uses its own walk.
- **Verify** (`VICTORY_TOLD_CACHED=verify`, `_PROBE=1`, bits 7): GPU-RELEVANT UNKNOWN **23 a frame on prison, 45 on the
  open world** (sized 9.5-16), far above round 28A's 2.2. The probe's writers of GPU-relevant unknown pages, besides the
  hooked ones: the chunk tables 0x144dbd7e0 (in 0x144dbd700, 300-500 faults) and 0x144dbdeb6 (in 0x144dbda30, 140-250),
  **`memcpy` < 0x1401f4c75** (124-176: the exe's memcpy stub tail-jumps for a destination outside the pool/D/E bounds, so
  copies into cached memory are untold), 0x14291ffaa, 0x1403a9005/0x1403a8f64 (< 0x14336578d), 0x145244e31,
  0x1400f7268, 0x140b0cc6b, 0x14045f447, 0x144f11e6d, 0x14325fca7, 0x144fa86aa, memmove < 0x143a0e71a, 0x140004b9b.
  The probe names the next writer of a page, so the hooked ones (0x140e81ec6 still 77) appear too.
- **Mode 1** (`VICTORY_TOLD_CACHED=1`, bits 7, dyn on, told check and card check): **fails closed after 28 s on both
  saves** (`r32-cached1-mandy` 23:42:21 → 23:42:49, page 0x90494c000; `r32-cached1-prison` 00:03:17 → 00:03:45), as in
  28A2. Told check 0 stale in 52 + 52 windows; card check THE BUG 0 in every line (both). So the gate is not met: the
  writers above (at least the chunk tables and the memcpy bounds) are still untold.
- **D's fixed region (0x1450ebad0): not hooked.** Its fixed-region stores are only the index appends 0x1450ebb82 and
  0x1450ebc64 (`[[obj+0x28+8*list] + idx*4] = edx`, Ghidra Q1.5 and my disassembly); the region is a hole on the old path
  by design (`wide.rs`), so telling it needs the wide machinery to treat it as exempt first. Hole faults 3.3 a frame
  (prison) and 9.1 (open world) remain.
- Pictures: `captures-r32-pic-mandy` frame 3450 (all round-32 switches on, cached mode 1 then failed closed): the character's face close up, hair, beard, glass reflection, foliage, railing: clean (the view `captures-r31-pw1-mandy` 3450 showed). `captures-r32-pic-prison` 3450 (the cell, her hair from behind, the light shafts, the cellmate at the left edge) and 2750 (the window glass and the yard): clean; no face is in view in these prison frames. Told check 0 of 52 both, card check THE BUG 0 in 392 / 389 lines.. A/B: `r32-ab-dyn-prison`, `VICTORY_AB=20,VICTORY_TOLD_DYN_VERTS` (the told check on, `VICTORY_TOLD_WC_SLOTS=1`; phases with < 3000 draws and the hitch (phase 2) left out; `abphase.py`): ON 46.3 (4.5k draws), 51.3 (5.5k), 53.8 (6.3k), 54.2 (6.4k), median 52.6; OFF 47.6 (4.7k), 46.3 (4.7k), 53.5 (6.0k), 54.4 (6.4k), median 50.6. Like draws: 4.5-4.7k 46.3 vs 47.6/46.3; 6.0-6.4k 53.8/54.2 vs 53.5/54.4: no difference above the noise (Ghidra running), as expected from 0-0.9 tells a frame. The cached writers were not A/B'd separately: they tell 17-30 times a frame and the class they serve fails closed, so an A/B of them alone measures nothing useful; the cached class's cost belongs with its gate.

**Item 3: what still asks the kernel** (per frame; prison `r32-wcprobe3-prison`, open world `r31-pw1-mandy`, same
baseline): all threads 323 / 363 kernel askings over 430 / 383 MB in 4.1 / 2.5 ms of kernel time; outside the nets 281 /
324: **wc 264 / 300** (mode 2: each drain asks the blocks told since the drain before and the closed windows' blocks;
the submissions ask the retained set and the open windows they bind), **cached GPU memory 17 / 24** (old path:
`VICTORY_TOLD_CACHED=1` fails closed, above); the nets 38 / 41 (wc's net and sweep, own, cached: kept by design); guard
faults 4.4 / 9.3 (D's fixed region 3.3 / 9.1, wc 1.1 / 0.3). On the submitting thread `told::tick and feed` (wc's drain
askings among it) is 3.65 / 3.11 ms a frame. To delete them: wc mode 3 (its net misses were 5.8 a frame in 28A2; the
frame-long lock windows such as 0x14501ea20's need tells at their writers, as `VICTORY_TOLD_WC_SLOTS` does for one),
the cached writers above, and 0x1450ebad0 for D's fixed region.

**Still discovered after this round:** wc (mode 2's askings, all of it), cached GPU memory (old path; the writers listed),
D's fixed region (guards), the root-view tails (28A2 item 2), the old path's other memory. Told now when switched on:
the 0x2e000 buffer's writers (`VICTORY_TOLD_WC_SLOTS`), three cached writers (`VICTORY_TOLD_CACHED_WRITERS`), the
dynamic vertices' sub-blocks (`VICTORY_TOLD_DYN_VERTS`).

**Builds (final):** diag `Finished `diag` profile [optimized + debuginfo] target(s) in 3m 51s` (12 warnings, all in untouched files: the same 12 as before the round); release check `Finished `release` profile [optimized + debuginfo] target(s) in 28.48s`, no warning in a touched file. Installed: `candidate-5080-ledger\victory.exe` + `victory.pdb` = this diag build (= `r32-engineer-e4\`); the round-31 build kept as `victory.exe.bak-r31final` / `victory.pdb.bak-r31final`.

### 32, path to zero askings (for the next engineer, cold start)

**(1) Who still asks the kernel, per frame** (baseline above, diag build, told check on; prison `r32-gate3-prison` /
open world `r31-pw1-mandy`; from `discovery left (VICTORY_NATIVE_UPLOADS=1, round 18)`, `discovery (round 26)`,
`asking about title memory per frame, all threads` and `told cost`). All threads together: **320 / 363 askings, 466 /
383 MB, 3.3 / 2.5 ms of kernel time** (prison 4.1 ms in `r32-wcprobe3-prison`); the log does not split kernel ms by
class (only the total, and `told::tick and feed`, which holds the drains' wc askings: **3.63 / 3.11 ms** on the
submitting thread). Every row runs on the submitting thread (the drain at `Host::submit`'s start and the submission's
own askings `watch::ask_once` / `ask_ahead`), but for texture refreshes on the relay thread.

| # | region | who asks, why | askings (MiB) prison / open world | gone when |
|---|---|---|---|---|
| A | wc arena | **the drains, "asked because told"** (mode 2: the 64 KiB blocks a tell named since the drain before, the blocks of lock windows closed since, held tells again) | 175.0 (43.5) / 208.9 (45.8) | wc mode 3 (below) |
| B | wc arena | **the submissions' readers**: the retained set (445 blocks of 64 KiB on prison: palette seed 120, net finds 324) and the lock windows open at the drain, asked over what each submission binds | 87.4 / 91.3 (most of the "outside the nets" MiB) | mode 3 compares the windows; the retained blocks' writers told (each found by a net miss: name them with `VICTORY_TOLD_WC_PROBE=1`) |
| C | cached GPU memory (heaps 0/4, 4 allocations, 1.6 GiB) | the old path: each submission's `ask_ahead` over its copies' envelopes | 21.2 / 23.5 (~50 MiB) | `VICTORY_TOLD_CACHED=1` stays on (it fails closed after 28 s on both saves): the writers of (4) told |
| D | elsewhere | old path | 1.1 / 0 | name it (`VICTORY_ASK_CENSUS`) |
| E | the nets (wc net 16 MiB + sweep 32 MiB, cached net 16 MiB, own) | by design, the safety net for (A)-(C) | 38.0 (144) / 41.3 (156) | kept until every class is told; then cut to a rotating verify |
| F | D's fixed region (guards, not askings) | write faults on the hole `[0x1477ae380]+[0x1477ae388]` | 3.6 faults, 2.0 blocks read-only / 9.1 faults | (5) below |
| G | wc (guards) | 0.3 faults / 0.3 | | with (A)/(B) |

**(2) What must be told before each row can go, and the gate.**
- A + B (wc): run mode 3 (`VICTORY_TOLD_WC=3`, the umbrella's `=2` sets it). Gate: `told wc mode 3 ... the net's and the
  sweep's misses M` = 0 for whole runs on both saves, the told check 0 stale (with round 32's let-off rule), the card
  check THE BUG 0, pictures, then delete B's readers' askings for the retained set.
- C (cached): every writer of (4) told; gate `VICTORY_TOLD_CACHED=verify` with `_PROBE=1`: GPU-RELEVANT UNKNOWN 0 a frame
  on both saves, then `VICTORY_TOLD_CACHED=1` on for whole runs (no FAILED CLOSED line), net MISSES 0.00, told check and
  card check clean, pictures.
- D: name it first (one asking a frame).
- E: only after A-D; then the nets become a sampled verify (`VICTORY_TOLD_CHECK`-style), not askings.
- F: (5) below; gate: the census of D's fixed region (GPU writes there: `VICTORY_LEDGER_GPU_CENSUS=1` after making it
  trackable in verify) and 0 hole faults with the told check clean.

**(3) wc in mode 3 instead of mode 2: what stops it.** Only the baseline string: `VICTORY_NATIVE_UPLOADS=1` sets
`VICTORY_TOLD_WC=2`; `=2` sets 3 (and `VICTORY_TOLD_CACHED=1`, which fails closed). Mode 3 is built (round 26) and turns
live once the generic lock and the unlock are hooked (both are). Open hazards:
- its net's misses: 5.8 a frame in 28A2 (umbrella `=2`, open world): writes with no tell in wc, i.e. kept pointers and
  windows the lock hook does not see. Known: the inner lock 0x145121690 called directly (24 callers, e.g. 0x140a05ce0's
  two buffers: told only by their unlock, fine within one call), 0x1416ef290's job tree (locks at +0x661, unlocks at
  +0x1191), 0x140b5c7b0 (lock, memcpy, unlock), the palette 0x142bd24f0/0x142bd2570 (told exactly by its filler's
  memcpys), **0x14501ea20/0x14527ace0's frame-long window: told at its writers with `VICTORY_TOLD_WC_SLOTS=1`**. In mode 3
  a frame-long window's bytes reach the copies at each drain's compare of open windows (`wc3_compares`), so a list
  drained mid-window gets what was written so far, as mode 2's readers do;
- the baselines' race noted in round 26 (a copy taking a page between a compare and the title's next write of the same
  values): untested on these saves;
- the told check now lets off differences in windows locked after the drain (round 32): the same rule holds in mode 3;
- a one-off load-time wc miss, mode 2 (`r32-gate2-prison`, the hitch after loading: 1 range of copy 0x95c4f0620+0x264,
  177 bytes, title data, copy zeros, last told 2785 drains before, in no lock window): writer unknown (as round 31's
  `r31-ffx4-prison` copy #5780). Catch it with `VICTORY_TOLD_WC_PROBE=1` in mode 3 (its net names it).
- Gate to switch: two whole runs per save with mode 3, net misses 0, told check 0 stale, card check 0, pictures, A/B.

**(4) Still-untold writers of the cached GPU memory** (F23 probe of the GPU-relevant unknown pages, `r32-cwprobe-prison`
+ `r32-cwprobe-mandy`, 197 + ~200 rounds; first frame < its caller; faults prison / open world; the probe names the
*next* writer of an armed page, so already-told writers appear too: marked told). Same choke point marked (=).

| faults | writer < caller | what | choke point |
|---|---|---|---|
| 313 / 208 (+114, 84, 79, 23 by other callers) | 0x144dbd7e0 < 0x144dbcf5c (also < 0x1454260c8, 0x144dbd239, 0x144fea30b, 0x144fea06f) | chunk table store in 0x144dbd700 (`[r13+rdi*8] = r12`) | (=a) one site: 0x144dbd700 (Ghidra Q1.4: tell at 0x144dbd7e0, r12 = chunk, len = 0x144dbd8f0's result + 4; or class the `ctx+0x121b0` ring CPU-only) |
| 213 / 222 | 0x144dbdeb6 < 0x144dbd6f6 | 0x144dbda30's vectorised fill of a new chunk's 8-byte entries | (=a) same allocator family |
| 124 / 176 | memcpy (`_NLG_Return2+0x2b`) < 0x1401f4c75 | the exe's memcpy import stub tail-jumps for destinations outside `[lo, hi)` (pool, D, E): copies into cached memory are untold | (=b) the copy stub's bounds |
| 21 / 38 | memcpy (`+0x5a3`) < 0x1401db911 | as above | (=b) |
| 33 / 0 | memmove < 0x143a0e71a | as above | (=b) |
| 59 / 62, 0 / 102 | 0x1403a8f64, 0x1403a9005 < 0x14336578d | | (=c) one caller |
| 0 / 119 | 0x14291ffaa < 0x14262232f | | |
| 0 / 100 | 0x145244e31 < 0x1403d0d59 | | |
| 0 / 91 | 0x1400f7268 < 0x144f8d2ad | | |
| 0 / 81 | 0x140b0cc6b < 0x140b0bfea | | |
| 0 / 77 | 0x140e81ec6 < 0x1429267c3 | **told** (bit 2) | |
| 54 / 11 | 0x14045f447 < 0x14045f419 | | |
| 24 / 41 | 0x14524ddf0 < 0x14524dac7 | | |
| 22 / 40, 15 / 19 | 0x144da9d84 < 0x144da9b2b, < 0x144fe9d1d | | (=d) one writer |
| 51 / 5 | 0x14325fca7 < 0x14325f638 | game state arrays (28A: CPU-side) | |
| 56 / 0 | 0x145338c0b < 0x14060ed09 | | |
| 0 / 53 | 0x140004b9b < 0x1454bb8cc | | |
| 52 / 0 | 0x144f11e6d < 0x144f11df4 | | |
| 35 / 0 | 0x144fa86aa < 0x1443c442e | | |
| 19 / 13 | 0x144fe70f6 < 0x1439da205 | **told** (bit 1) | |
| 18 / 12 | 0x14523770c < 0x1403a91b3 | | (=c?) |
| 11 / 16 | 0x144e93e30 < 0x14326b1c1 | | |
| 3 / 23 | 0x1400c5306 < 0x144f5d9eb | | |
| 21 / 5 | 0x1451215c2 < 0x140a8c2bf | inside the generic lock 0x145121550 (its record) | (=e) the lock hook |

Cheapest first: (=b) widen the copy stubs' bounds to cover the cached allocations behind a switch (one interval
`[lo, hi)` per stub today: covering both the pool/D/E and 0x904..0x932xxxxxxxx makes every memcpy between them call
through; measure the call-throughs; else a second interval needs new stub bytes and a native test), gate
`VICTORY_TOLD_CACHED=verify`; then (=a) 0x144dbd700/0x144dbda30; then the singles by count.

**(5) D's fixed region exempt.** Today `wide.rs` treats `[[0x1477ae380], +[0x1477ae388])` as a hole (old path: guards
and the kernel at each submission; `bounds()` minus the hole). To make it exempt: (i) drop it from the holes list
(`wide.rs` ~line 658) behind a switch, so it joins D's exempt ranges with segments and views like the rest of D;
(ii) tell its writes: 0x1450ebad0's only fixed-region stores are the index appends 0x1450ebb82 and 0x1450ebc64
(`mov r8,[rcx+r8*8+0x28]; mov [r8+rsi*4],edx`): either store stubs there (exact, one tell per append), or note
(obj, list, max index) at 0x1450ebad0's entry and tell `[[obj+0x28+8*list], (max+1)*4)` at 0x1400317fd (the per-view
job's return, before it signals completion; Ghidra Q1.5); its counts and offsets (`[obj+0x58]`, `[obj+0x88]`) are CPU
memory; (iii) the GPU census of the region first (does the card write there?); (iv) its tells go through
`ledger::told_src` (D's path), not `told::tell`.

### 33 (engineer F: wc mode 3 measured; the baselines' race guarded; mode 2's exact notes; a picture regression)

Builds in folders of my own (a queued run's exe cannot be swapped): `r33-engineer-f` (= r32's e4, tree unchanged),
`-f2` (+ the take guard), `-f3` (+ in-place compares), `-f4` (+ `VICTORY_TOLD_WC2_NOTE`, the guard's `try_lock`),
`-f5` (+ `VICTORY_TOLD_WC_LIVE_WINDOWS`), `-f6` (= f5, the live windows following `VICTORY_TOLD_WC2_NOTE`'s A/B phase).
Runs: label `r33-*`, 240 s, the round-32 baseline string + `VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_TOLD_WC_SLOTS=1`
+ the switches named, captures in every run (`captures-<label>`). Scratchpad tools (session scratchpad, not kept):
`r33sum.py` (a run's gate numbers), `f23w.py` (F23 writers by stack). Ghidra batches `b33a`, `b33b`.

**Item 1, wc mode 3 as built: correct by the told check, but 8 ms a frame dearer on the submitting thread.**
`r33-m3probe1-prison` / `-mandy` (`VICTORY_TOLD_WC=3;VICTORY_TOLD_WC_SLOTS=1;VICTORY_TOLD_WC_PROBE=1;
VICTORY_TOLD_WC3_TAKE_GUARD=1`, build f2: compares copy-then-compare as round 26 built them):
| per frame (later 2/3 of the run) | mode 2 (`r32-gate3-prison` / `r31-pw1-mandy`) | mode 3 prison / open world |
|---|---|---|
| kernel askings, all threads (host line) | 317 (454 MB, 3.0 ms) / 366 (382 MB, 2.6 ms) | 129 (291 MB, 2.3 ms) / 136 (284 MB, 2.0 ms) |
| `told::tick and feed` (submitting thread) | 3.2-3.6 / 3.1-3.4 ms | **11.4 / 11.5 ms** |
| mode 3's compares | - | 64-67 MiB in 8-9 ms (hooked tells 3.5, open windows 4.2-4.9) / 74 MiB in 9.0-9.5 ms |
| the net's and the sweep's misses | (mode 2: 13.5 / 13.8 found by its askings) | 8-17 / 7-16 (0 in neither run) |
| told check, card check | 0 stale | 0 stale in 68 / 70 windows; THE BUG 0 in 69 / 71 lines |
The palette was forced to compare at every drain in both (5 / 1 untold palette pages at its unlock), which round 26b
already counted as the dearest part. The kernel time saved (0.7 / 0.6 ms) is a tenth of what the compares cost: write-watch
answers ~150 GB/s of asked memory, a compare walks ~8 GB/s. **So mode 3 as a compare-based mode cannot be the speed-up;
it was not gated for a switch** (the A/B would fail by ~7 ms). The in-place compare (f3: compared where it lies, copied
only when it differs; half the memory traffic for unchanged pages) is built but not measured: it cannot close a 7 ms gap.

**The net's misses in mode 3, named** (F23 probe, `f23w.py`, pages prison / open world): ~1,400 of 1,531 / ~1,500 of
1,585 probed pages were written inside **generic-lock windows**, i.e. told by their unlock afterwards: 0x1416ef290's job
(the generic lock thunk 0x144db7900 at 0x1416ef8f1, record `rsp+0x150`; the hooked unlock thunk 0x144e8abd0 at
0x1416f0421; writers 0x140292719 < 0x14326af36 < 0x143263dfe < 0x1416efabb 588 / 428, 0x1416ef941 143 / 154,
0x1416efec0 31 / 138, 0x14326569a 81 / 57, 0x140075885 32 / 25, 0x14536e1d5, 0x140292d38, 0x14503bdbe, 0x1406aaef9) and
**0x140b5c7b0** (`thunk 0x145121550` direct, `memcpy` < 0x140b5c854, hooked unlock; 485 / 648). The asking met the window
after the drain's `locks_rebuild` and before its unlock: counted a miss. The rest: `memcpy` < 0x14006dd10 (0x14006dc20)
< 0x140ad0b5c (~45 / 7), 0x14550d130 (memcpy, 20 / 0), 0x14337c7fd < 0x140d3ae05 (15 / 14), the inner lock's
0x140a05ce0 (`memmove` < 0x14544adda, 0 / 8), 0x14501eaf7 under our `VICTORY_TOLD_WC_SLOTS` stub (told at its return,
0 / 5), 0x1454c3af0, 0x1416c8c46 (1 each). The inner lock 0x145121690: 25 references, 17 functions
(`ghidra\out\callers-0x145121690.txt`); the generic lock tail-jumps to it (0x1451215d1).

**The baselines' race of round 26: guarded, not argued away** (`VICTORY_TOLD_WC3_TAKE_GUARD=1`, default off; mode 3
only; `ledger\told.rs` "(Round 33) ... take guard", `host::read`, `texture.rs`'s in-place hash). The race: the drain looks
at a compared page (value A becomes the baseline), a copy takes it after the title wrote B, the title writes A back before
the next drain; that compare finds A = A and the copy keeps B (write-watch saw both writes). The guard compares what every
read of ours took (`host::read`: refreshes, takes, texture reads) with the page's baseline where one exists (a bitmap,
no lock otherwise); a different take forces the page's note at the next drain (its baseline refreshed there). Why that
closes it: every baseline change comes with a note of its page at that drain, so after each drain a copy either takes the
page again or holds the baseline's bytes; a take with other bytes forces the next note; so at a compare, equal bytes mean
the copy holds the title's. Not covered: pages with no baseline (told exactly, or the net's), the in-place texture hash
(its end is compared; a change and change back during the hash itself is not seen), and readers outside `host::read`
(the landings' merges, which write into the title). Measured in `r33-m3probe1-prison`: **11.6 pages a frame taken with
other bytes than the baseline's** (the title writes compared pages between the drain and the take routinely; whether any
was an A-B-A is not knowable after the fact), 5.4 MiB a frame compared in 5.3 ms (most of it waiting on the baselines'
lock from the copy threads: f4 uses `try_lock` and, when busy, forces the range's pages unseen; not measured since).

**Mode 2 with exact notes instead of mode 3** (`VICTORY_TOLD_WC2_NOTE=1`, default off, A/B-able; `_KB`, default 64):
mode 2's drain asked the blocks of every wc tell (row A); of the pages those askings found on prison, ours were 1005 a
frame and the hooked writers' 583, untold 22.8. With the switch, ours (any length) and the hooked writers' tells of at
most 64 KiB (after the bytes; before the bytes held a drain more) are noted by their range, as mode 1 notes, and their
blocks are not asked; big unlock ranges, closed windows and hand-outs are asked as before. No compares.
**`VICTORY_TOLD_WC_LIVE_WINDOWS=1`** (default off): a find inside a lock window open at the find (the record read then)
is not a miss and not retained. **Not safe (below); part of no package.**

**A picture regression, found by looking, missed by the checks.** `r33-h1-prison` (`WC2_NOTE` + `LIVE_WINDOWS`) and
`r33-m3probe1-prison` (mode 3) drew **the guard in the cell's doorway with no head** (eye dots only) at frames 3450 and
3950 (~30 s); his close-up face at 4150 was right. With a head: the control `r33-base1-prison` (build f6, no round-33
switch) at 3950/4150/4250, `r33-note1-prison` (`WC2_NOTE` alone) at 3950/4150/4250, and r30b/r31/r32 runs and
`bind-s1-off` (another branch) wherever he stands there. **Told check 0 stale and card check THE BUG 0 in all of these
runs**: the told check lets a told-class difference off when its part was "told since this submission's drain", and in
`r33-h1-prison` it let off **27,688** such differences in 70 windows (control 0, `r33-note1-prison` 87, the two A/B runs
0, `r33-h1-mandy` 0, mode 3 1). Reading (consistent with all of the above, not proven by a trace): the title writes wc
memory concurrently with its submissions; mode 2's readers ask the retained set and the windows open at the drain at
each refresh, which also delivers what a window wrote **between the drain and the refresh**. `LIVE_WINDOWS` stops
retaining the blocks of such windows (finds 14.8 + 4.5 a frame excused), and mode 3 drops the open windows from the
readers (compared at the drain only): both lose that delivery, the card draws older bytes for those submissions, and a
per-frame ring (by its shape the job tree's 0x74-byte records, 0x14326ad60 → 0x140291a00) shows it every frame. **So
row B's readers' askings are load-bearing; they cannot be deleted while the title writes after the drain, and the told
check's let-off count (0 in the baseline) belongs in every wc gate beside "stale 0".**

**`VICTORY_TOLD_WC2_NOTE=1` alone, measured** (build f6; control `r33-base1-prison`, the same day):
- `r33-note1-prison` (whole run): askings 167 / frame against 333 (412 / 419 MB), kernel **2.40 against 2.50 ms**,
  `tick and feed` 2.77 against 2.93 ms; drains' told-block askings 19.1 (174.6), readers 76.7 (93.2), the nets 42.5
  (38.4); told check 0 stale in 70 windows, THE BUG 0 in 71 lines, the guard's head right, let-offs **87** (control 0).
- A/B `r33-ab-note-prison` / `r33-ab-note-mandy` (`VICTORY_AB=20,VICTORY_TOLD_WC2_NOTE`, phases under 3000 draws and the
  first left out, `abphase.py`): askings ON 164-179 / OFF 314-350 (prison), ON 164-190 / OFF 355-364 (open world);
  kernel ms ON 2.26-2.66 / OFF 2.59-2.88, ON 2.03-2.39 / OFF 2.31-2.62. Frame ms at like draws, prison: 4.5-4.7k ON 60.9
  / OFF 59.7, 58.8; 5.5k ON 66.4 / OFF 69.3; 6.0-6.3k ON 68.6, 68.6 / OFF 65.8, 66.6; open world: 5.2k ON 67.5 / OFF
  67.6; 6.6k ON 70.9 / OFF 66.6; 7.4-7.6k ON 71.7 / OFF 69.7; 8.7-9.0k ON 76.3 / OFF 73.9, 74.2. **No gain; ON is equal
  or 2-4 ms slower** (other engineers' runs and builds shared the PC: noisy). The refresh column is ~1-2 ms higher in ON
  phases (ours noted, then held a drain: the copies take them twice). Both A/B runs: told check 0 stale, let-offs 0,
  THE BUG 0. **Verdict: half the askings by count, ~0.2 ms of kernel time, no frame-time gain: left off.**

**What the askings cost, measured this round:** kernel time follows the MiB asked, not the count. Deleting 155-170 small
askings a frame (row A, ~40 MiB) saved 0.1-0.3 ms; the MiB are in the readers' askings (row B, ~225 MiB) and the nets
(~144 MiB). Mode 3 replaces askings with compares at ~8 GB/s against write-watch's ~150 GB/s of asked memory. The
"knockout ceiling" therefore cannot be reached by removing askings' count; only by not needing the big ones (row B,
the nets), and row B is load-bearing (above).

**Rows A-G now** (per frame; kernel ms is the host line's, all threads; prison control `r33-base1-prison` / open world
`r31-pw1-mandy`; "WC2_NOTE" = `r33-note1-prison` / `r33-h1-mandy`, whose readers row is lowered by `LIVE_WINDOWS` too;
mode 3 = `r33-m3probe1-*`):
| # | region | baseline (mode 2) | WC2_NOTE | mode 3 | status |
|---|---|---|---|---|---|
| A | wc, drains' told blocks (+ closed windows) | 174.6 + 6.0 / 202.2 + 7.2 | 19.1 + 6.0 / 19.8 + 6.9 | ~0 (compared: +8 ms) | WC2_NOTE built, no gain, off |
| B | wc, readers (retained set, open windows) | 93.2 / 92.9 | 76.7 / 63.5 | 52 / 69 (retained only) | load-bearing (picture) |
| C | cached GPU memory | 20.0 / 24.1 | 21.4 / 23.9 | 23.3 / 24.8 | not started this round |
| D | elsewhere | 1.7 / 0.6 | 0.4 / 0.4 | 0.1 / 0.0 | not named |
| E | the nets (wc net + sweep, own, cached) | 38.4 / 40.0 | 42.5 / 42.2 | 51.2 / 47.7 | kept |
| F | D's fixed region (guard faults) | 5.9 / 8.7 | 3.8 / 4.2 | 5.7 / 4.8 | not started |
| G | wc guard faults (last window) | 0.5 / 0.3 | 0.5 / 0.3 | 1.0 / 0.5 | |
| | all askings (host line) | 333, 2.50 ms / 366, 2.60 ms | 167, 2.40 ms / 157, 2.00 ms | 129, 2.30 ms / 136, 2.00 ms | |
| | `told::tick and feed` (submitting thread) | 2.93 / 3.1-3.4 ms | 2.77 / ~3.0 ms | 11.4 / 11.5 ms | |

**Not done, plainly:** item 1's gate was not run for a switch (mode 3 fails it on cost and on the picture; `WC2_NOTE`
gives no gain); the inner lock 0x145121690 is not hooked; the row-B readers' askings are not deleted (they deliver
post-drain writes: deleting them needs those writers told before the submission reads, or the refresh to look at the
windows live at the refresh); the in-place compare (f3) and the guard's `try_lock` (f4) were built but no mode-3 run
measured them; items 2 (cached GPU memory), 3 (D's fixed region) and 4 (the nets as a sampled verify) not started, by
the round's rule (item 1 unproven). Every round-33 switch is default off; with none set the build behaves as round 32's.

**Next, if the wc askings are still the target:** (1) hook the inner lock 0x145121690 (its 17 direct callers' windows
then show as open: mode 2's readers ask them, the net stops calling them misses); (2) a reader-side delivery that costs
less than asking the whole retained set: at a refresh, ask (or compare) only the bound part of the windows live at that
moment (the lock table read then), and age a retained block out once its readers find no untold write for N frames
(the sweep and the net remain the safety); gate both with the let-off count beside stale, and with the doorway guard
(prison frames 3450-4250) and the open world's face (3450) in the pictures.

Builds (final, commit 8acc470 on `main`, not pushed): diag `Finished `diag` profile [optimized + debuginfo] target(s) in
2m 35s` (12 warnings, none in a touched file, as before); release check `Finished `release` profile [optimized +
debuginfo] target(s) in 28.10s` (no warning in a touched file). Installed: `candidate-5080-ledger\` and `r33-engineer-f7\`
= this build (round 32's kept as `victory.exe.bak-r32final` / `victory.pdb.bak-r32final`). The runs used f2 (mode 3),
f5 (`r33-h1-prison`) and f6 (the rest); f7 differs from f6 only in comments and the live windows' warning text.

### 34 (engineer H: the told check's let-offs; the in-place wc arena on current code)

Builds (folders of mine): `r34-engineer-h1` (main + let-offs fail the gate), `-h2` (+ `VICTORY_TOLD_CHECK_HOT`),
`-h3` (branch `inplace-r34`: in-place port + flights guard + h1's check), `-h4` (main: snapshots around the asking),
`-h5` (main: + the ring regression). Runs `r34-*`, Series S unless said; summary script `r34sum.py` (session
scratchpad). Commits (local, not pushed): `main` 18a2ddf, b752ebf; `inplace-r34` (worktree
`candidate-5080-inplace34\source`) d70d85d (cherry-pick of `inplace`), bfc781d (flights guard), cf8dfc6 + 2f51f40 (the
check commits picked).

**Item 1, the told check. What it does now** (`ledger\check.rs`, diagnostics):
- Every let-off ("told since the drain" for wc/own/views, FFX's, round 32's wc window rule) is counted, named by why,
  sampled, looked at again 32 drains on, and printed on a new line `told check gate (round 34) ...: PASS|FAIL = stale
  ranges N + LET OFF M ...`. They fail the gate unless they are wc's and judged by the snapshots (next point).
- `VICTORY_TOLD_CHECK_HOT=1` (default off; `_KB` 16384): the bound wc ranges' hot parts (told since the drain, in a lock
  window open at it or live now) are snapshotted just before and just after the submission's write-watch asking
  (`watch::ask_once`) and compared whole at the check. **Definite STALE** = bytes equal in both snapshots and now, not
  in the copy (present at the asking, never taken). Otherwise "written during or after the asking" (copy mode's race
  with the title; counted, not failing).
- **Named regression** (with HOT): the job tree's 0x74-byte record ring (Ghidra findings 2 Q1; checked in the exe:
  0x1416ef933 stores the base in `[0x1484063d8]`, 0x1416ef93a the u16 count in `[0x14840d918]`): its written part
  `[base, base+count*0x74)` is compared at every submission that binds it: `REGRESSION the headless guard's ring ...:
  pieces, STALE n (0 is a pass), written during or after the asking n`.
- **Reproduce the headless guard**: prison save (`-Saves bench-saves`), 240 s, the ### 32 baseline +
  `VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_TOLD_CHECK_HOT=1` +
  `VICTORY_TOLD_WC2_NOTE=1;VICTORY_TOLD_WC_LIVE_WINDOWS=1` + `VICTORY_CAPTURE=<dir>` (run.ps1 does not add it). Look at
  frames 3450, 3950, 4150 (guard in the cell doorway), 4250 (close-ups). Reproduced in `r34-hot-h1-prison` (also the
  player's face broken at 4250) and `r34-snap-h1-prison`; control head right (`r33-base1-prison` 3950).
- **What the runs prove, plainly:**
  | run | config | gate windows FAIL | stale / let off | picture |
  |---|---|---|---|---|
  | `r34-gate-h1-prison` (h1) | headless config | 0 of 70 | 0 / 0 | no captures |
  | `r34-gate-base-prison` (h1) | baseline | 0 of 72 | 0 / 0 | - |
  | `r34-hot-h1-prison` (h2) | headless + HOT | **62 of 71** | 0 / 254,659 | **headless** |
  | `r34-hot-base-prison` (h2) | baseline + HOT | **63 of 72** | 0 / 306,441 | - |
  | `r34-snap-h1-prison` (h4) | headless + snapshots | 3 of 70 (B0 `+0xa8` fields, "bound as other") | 506 / 45 | **headless** at 3450-4150 |
  | `r34-snap-base-prison` (h5) | baseline + snapshots + ring | 4 of 69 (1-2 wc ranges, 0.6-1.3 KB) | 4 / 7 | - |
  So: (1) the let-off count is not a detector (27,688 in r33-h1, 0 in the rerun; with HOT the baseline has as many as
  the headless run: copy mode always races the title's writes after the drain); (2) the snapshot verdict is
  definite but did not catch the headless case: the head's bytes arrive after `ask_once` (race class); (3) the ring
  sensor: baseline **STALE 0, race 0 in 69 of 69 windows** (0.8 pieces, 0.24 MiB a frame). **Not shown: that the
  ring sensor fails on the headless config** (its h5 run was refused: label existed). One run settles it:
  `r34-ring-h1-prison` (build `r34-engineer-h5`, the reproduce string above): a pass for the regression test means
  ring STALE + race = 0 as in the baseline; the expectation is nonzero there. The gate also FAILS on the baseline in
  4/69 windows (round 32's B0-type differences, now judged definite): the gate as built does not pass the baseline
  cleanly; those fields ("other" binds of the 3 x 0x2e000 ring) need a ruling (does any draw read them?) before the
  gate can be "PASS required".

**Item 2, the in-place arena.** Merge: `git cherry-pick inplace` onto `main` 8acc470 had one textual conflict
(`ledger\told.rs`, whole file by line endings): main's file kept, the 3-line texture-tells hook added at the head of
`told::tell`; the rest merged cleanly and builds. With `=1` the arena registers no told region, so rounds 28-33's wc
machinery (modes 2/3, nets, lock windows, WC_SLOTS tells) sees nothing there; `VICTORY_DEMAND_READBACK`'s `wc+` windows
do not resolve (nothing to read back: GPU writes land in the arena). `told_check` skips in-place copies ("in place").
Allocation as in 28B (`cpu=0xff80000000`, below 2^40, +1277 MiB of card memory).

**Hazards.**
- Late waits / relay (4c56dd1): placed copies declare no shader writes to the flights, so our CPU steps
  (`blocked_by`: title copies, fills, texture uploads, planes, placed copies) and value waits (`late_met`) did not wait
  for a flight's shaders writing the arena. The title itself is safe: fences and bottom-of-pipe values are told only
  after the card ran the work (`late()` doc). **Guarded** (bfc781d, `VICTORY_WC_INPLACE_FLIGHTS`, on with `=1`, `=0`
  off): each flight's arena write ranges (`HostList::arena_gpu_writes`; a list past 4096 ranges now collapses to one
  covering range instead of dropping them) join `line.written` in `send_late` and `execute_own`. Measured: 10-13 of
  15-16 flights a frame declare 200-218 MiB; settles 0.0 ms in every =1 run. Not audited: shader writes into the arena
  by any path other than `Shadow::gpu_writes` for a placed copy.
- CBV rewrite (28B.6, 0.02 a frame): in place the card reads the arena when it runs, as the console's card does; copy
  mode reads as at the refresh. A title rewrite of a CBV a submitted draw reads is a race on the console too; frame-
  paced reuse is held by the frame throttle (waits 0, timed out 0 in every =1 run). **Argued, not measured in place**
  (`VICTORY_WC_INPLACE=1;VICTORY_FILL_FROM_CARD=verify`, 28B's run 1, still not run).

**What it removes** (per frame, medians of the gameplay lines; "S prison" = the no-check timing pair, "S open world" =
the runs with the told/card/HOT checks on):
| | S prison off `r34-t-off1` | S prison =1 `r34-t-on1` | S open world off `r34-ip-off-mandy` | S open world =1 `r34-ip-on-mandy` |
|---|---|---|---|---|
| all kernel askings (MB), kernel ms | 311 (454), 3.3 | **26 (71), 0.5** | 369 (418), 2.4 | **28 (66), 0.5** |
| wc askings (MiB) | 253 (257) | **0** | 303 (212) | **0** |
| the nets' askings (MiB) | 37 (144) | 7.5 (21) | 41.5 (154) | 5.4 (14) |
| cached GPU memory (row C) | 20 (50) | 18.5 (50) | 24 (55) | 23 (52) |
| copies ms / MB | 13.6 / 49.1 | **9.4 / 35.1** | 12.9 / 51.9 | **11.8 / 40.4** |
| copying back ms / MB | 10.2 / 15.2 | 7.0 / 12.2 | 6.8 / 9.8 | 5.0 / 5.5 |
| `told::tick and feed` ms | 3.37 | **0.79** | 2.82 | **0.77** |
| frame ms (draws) | 43.3 (4,960) | 34.8 (3,160) | 75.8 (7,322) | 67.9 (5,990) |
In place: binds 2,800-4,200 a frame (0.96-1.03 GiB bound), our CPU reads of the arena 58-59 KB in 0.3-0.4 ms, title
copies on the card 23-26, on the CPU 0, frame throttle waits 0. **Series X: not measured** (its runs were queued and
cancelled at the end of my budget).

**Frame time.** One whole-run pair only (`r34-t-off1-prison` then `r34-t-on1-prison`, 420 s each, the other engineer's
runs between them, my builds not running during either): `pairfit.py` over the phase lines (37 phases, >= 3000 draws):
**=1 -6.1 ms median (mean -7.8, p90 -10.4), sd 3.7**. Above the baseline spread (~3.8 ms range) but **one pair, not
the A,B,A,B series: suggestive, not a gain proven.** Open world (checks on, one pair): 67.9 vs 75.8 ms at fewer draws.
**A slow stretch, not explained:** `r34-ip-on-prison` (=1 with the checks and the census) spent ~4 min at 260-510 ms a
frame between frames ~2300 and ~3450 (loading art at 2250, black at 2750), title-bound ("nothing of ours queued ~280
ms ... the title had not submitted", card ~7% busy), then 66 ms; `r34-ip-on-mandy` had a short such stretch. The
timing run `r34-t-on1-prison` (no checks) did not show it (the armed profiler never fired). Candidate (unproven): the
title's own uncached reads of the card memory in some load/scene (round 27's census cannot sample in place).

**Pictures** (full size): in place, prison `captures-r34-t-on1-prison` frames 5700 and 6200: **the doorway guard with
his head** (the scene comes later than in copy mode: 3450-4250 are still the window scene, back and hair right); 4750
the cellmate whole. Open world `captures-r34-ip-on-mandy` 3450: the player's face close-up right (off control at 3450
shows another moment, face right). `captures-r34-ip-on-prison`: loading art at 2250, black 2750, window scene
3450-4200 right. Told check gate PASS in all windows of `r34-ip-on-prison` (81) and `r34-ip-on-mandy` (69) (wc is not
compared in place), THE BUG 0 in both.

**Item 3 (short, from these logs).** Copying back is the relay thread's landing time beside the submitting thread
("settles above are waits of other threads for it"), not the submitting thread's. In place it drops 10.2 -> 7.0 ms /
15 -> 12 MB (S prison) and 6.8 -> 5.0 ms / 9.8 -> 5.5 MB (S open world): part of it is the wc arena's GPU-written
buffers (the `VICTORY_DEMAND_READBACK` `wc+` windows: 46 MB + 21 MB + 5 MB armed at frame 2048), which in place land
directly. Series X's 21 ms / 43 MB was not re-measured. Row C (cached GPU memory, ~20 askings / 50 MiB a frame) is
unchanged by in place; doing the same there would put CPU-cached title memory (game state the title reads) behind
BAR (uncached reads ~1-2.4 us each): not advisable without a census of the title's reads of it.

**Not done / not verified:** the ring sensor's FAIL on the headless config (one run, above); Series X before/after and
its frame time; the A,B,A,B timing series (only one pair); the slow stretch's cause; the CBV hazard measured in place;
a ruling on the B0 "other" fields the snapshot gate fails on in the baseline.

## Round 28A (cached GPU memory, ring entry 0)

Built (under the bench mutex, no game running): `cargo +1.98.1 build ... --profile diag ...`: `Finished diag profile [optimized + debuginfo] target(s)`; `cargo +1.98.1 check ... --release ...`: `Finished release profile [optimized + debuginfo] target(s) in 12.47s`; no warning in a touched line (release: the old `shadow.rs` 5566/5575 and `watch.rs` `line` ones). Backups `*.bak-r27` beside `ledger.rs`, `ledger\wide.rs`, `ledger\told.rs`, `watch.rs`, `shadow.rs`
(and this file). **No machine code changed**: every new tell comes from a hook that already exists, so there is no new
pattern and no stub to test natively (`fault-sites\tools\ledger_patterns.py`: 23 of 23 hit once, file and loaded). My runs
used `candidate-5080-r28a\victory.exe` (a folder of my own, so the other engineer's installs could not swap the exe under a
queued run); the final build is also copied over `candidate-5080-ledger\victory.exe`. Scratchpad `...\scratchpad\r28a\`:
`d.py` (disassembly), `agg.py` (F23 stacks by pages), `entries2.py` (the ring wrappers' callers by entry), the edit
scripts, the pdb of each installed build.

**Files changed** (under `crates\victory-gpu\src`): `ledger\wide.rs` (the cached verify's split, mode 1, the net, the entries line, the ring's bytes by entry, the cursor label, the discovery line), `ledger\told.rs` (`tell` forwards hooked tells to cached memory; `hooked_elsewhere`, entry 0's line; the fed set holds cached memory; `with_cause` and `CAUSE_ON` visible to `wide`), `ledger.rs` (`told_src` → cached and the views; `cached_bound`/`cached_declared`/`cached_asker`; the drain calls `cached_drain`; `=2` sets `VICTORY_TOLD_CACHED=1`), `watch.rs` (`ask_ahead`, `writes`, `writes_since` mark what they ask), `shadow.rs` (`Shadow::refresh` declares sized ranges and tails); this file.

### Runs (open world, umbrella `VICTORY_NATIVE_UPLOADS=1` + the usual shader switches, diag build)

| label | extra switches | what it showed (per frame) |
|---|---|---|
| `r28a-cached-bound` | `VICTORY_TOLD_CACHED_PROBE=1 VICTORY_LEDGER_ALLOC_SITES=1` | cached: found 920, ours 265, UNKNOWN 660 = 61 inside a range a refresh asked about + 600 CPU-side; entry 0's copy is `0x143400000+0x300000`, in the streaming CPU view |
| `r28a-verify-mix` | + `VICTORY_TOLD_VIEWS=verify VICTORY_LEDGER_WIDE=verify` | of the 61: sized ranges 11-13, root-view tails 4, copy envelopes 22; the sized pages' writers (probe): half 0x140c169f0's lock/memcpy/unlock; entry 0: 450 KiB told to the views, 0 guard faults in it; D (entries 4, 5): 122 faults, 0 missed |
| `r28a-cached-verify2` | as run 1, the unlock's tells routed | UNKNOWN 510: sized 2.2, tails 2.3 (+0.6 later), copy envelopes 24 (+12 later), CPU-side 482; the title's hooked writers 11.2; entry 0: no host copy over it at either view address (52 of 52 lines) |
| `r28a-cached-on` | `VICTORY_TOLD_CACHED=1 VICTORY_TOLD_CACHED_FAIL=0 VICTORY_TOLD_CACHED_PROBE=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1` | mode 1 on at 15:04:53 (4 allocations, 1618 MiB, 34,221 pages noted at the switch in 3.4 ms); cached askings 0 / faults 0.1 outside the nets; the net 1 asking / 16 MiB; net MISSES 0.15 (the same ~13 pages each pass); pictures right |

### Item 1: the title's cached GPU memory (heaps 0 and 4)

**What the kernel finds there, and who.** The readers' askings (`watch::ask_ahead`) cover each copy's *envelope* (the
batch joins a copy's refreshed ranges into `[min, max)`, `host.rs` `refreshes`), widened to 64 KiB blocks and joined across
8 MiB gaps: ~50 MiB a frame asked for ~37 MiB the lists declare. New this round, per 4 KiB page: the frame a sized range
(`Shadow::refresh`, with an end before the buffer's) last held it, root views' tails apart (no size: to the buffer's end;
their first 64 KiB counted as sized), the asking's epoch. An unknown page is *GPU-relevant* if a declared range held it this
frame or the one before; else it is CPU-side.

| family (probe stack head < caller) | what it is | where | card reads it? |
|---|---|---|---|
| 0x144dbd7e0 < 0x144dbcf5c (0x144dbd700) and 0x144dbdeb6 < 0x144dbd6f6 (0x144dbda30) | the engine's per-type chunk tables: 0x144dbd700 bumps a chunk from `[r14+0x121b0]` (base, `+0x121b8` size, `+0x121c0` used), stores its pointer in the type's table (`[r13+rdi*8]`, `[global 0x14a943ac0 + type*8 - 8]`) and links it (`[r14+0x12760]`); 0x144dbda30 fills a new chunk's 8-byte entries | 0x91a/0x91d/0x91e/0x920 | no, but for 0.5-1 page a frame inside a sized range |
| 0x14325fca7 < 0x14325f638 (0x14325fc80), 0x143f5857f, 0x14291ffaa, 0x1407dexxx, 0x14524ddf0, 0x144da9d84, ... (jobs under 0x140063e78 < 0x144eaa05a) | game systems' state: 0x14325fc80 clears two dword arrays (`[rcx+0x38]`, `[rcx+0x58]`, `[rcx+0x10c]` long) of 0x460-byte objects in a global table; free links; counters | 0x905/0x919/0x91a | no (CPU-side or copy-envelope gaps) |
| 0x140c169f0 (from 0x142e79649): lock 0x144db7900, memcpy 0x145f40560, unlock 0x144e8abd0 → **0x144e8abe0 (hooked)** of two buffers | GPU data, filled under a lock | 0x91e | **yes**: half the sized-range unknowns of run 2. Their unlock was told all along, but `told::tell` drops tells outside its regions |
| 0x140e81c80 (0x140e81ec6/eba/ee3) < 0x1429267c3 | a lock-free pool under 0x1429266f0 (which also allocates from ring entry 0) | 0x91d | some (part of the 2.2 left) |
| 0x144fe7080 (0x144fe70f6) < 0x1439da205/25b/331 (in 0x1439d9bb0) | a 0x180-byte record (scaled 4x4 matrices, `rcx = base + i*0x180`) | 0x920 | some (part of the 2.2 left) |
| 0x1401ab400 < 0x1401a7a9c | not read | 0x91e | some (part of the 2.2 left) |
| ours (`victory_safe_merge_at` < `land::piece` < `Shadow::land_card` < `relay_card_back`; `host::read_here` < `Placed::prepare`; r26's victory.exe+0x9d7bc2) | the relay's landings | 0x91e/0x920 | noted: `watch::landing` → `pagekinds::ours` before the bytes. The probe names the *next* writer of a page it armed, so r26's "the relay bypasses ours" was the probe's artefact: nothing to fix |

**Built (`ledger\wide.rs` "(Round 28A)", `ledger\told.rs` `tell`, `ledger.rs` `told_src`/`drain`, `watch.rs`,
`shadow.rs` `refresh`):**
- **The tells there.** `told::tell`'s non-ours tells (the unlock, the Bink flush, the half fill; held as their source
  says) and `ledger::told_src`'s (the ring, copy and flush stubs, the slot fills: an allocation held `hold()-1` drains, at
  the write one, after its bytes none) are stamped in cached memory (`cached_hooked`); ours as before (`cached_ours`).
- **`VICTORY_TOLD_CACHED=verify`** (and `_PROBE=1`): the round-26 line, plus "by the title's hooked writers", the
  GPU-relevant split and "GPU-RELEVANT UNKNOWN" (the gate: 0 is the goal), a second line by how the lists read the pages
  (sized / tail / neither, found now and held later, by the asking's caller) and the ring's bytes by entry. The probe now
  arms only GPU-relevant (sized) unknown pages, so F23 lines name the writers that matter.
- **`VICTORY_TOLD_CACHED=1`** (and `VICTORY_NATIVE_UPLOADS=2`): live at a drain once the pool's mode is `1` (one kernel
  asking of every allocation first, cause "a class turned on"); the allocations join the journal-fed set
  (`told::fed_build`), so `ledger::outside`/`untracked` keep the readers off the kernel there; every tell above is noted at
  the drains with its hold (`cached_drain`). A page nobody tells is never noted, so never taken again: the CPU-side pages
  are neither asked nor uploaded. **The net** (`VICTORY_TOLD_CACHED_NET_MB`, default 16 MiB a frame, `0` off; the nets'
  cause): the allocations in turn, asked, noted (a repair) and judged; a page a sized range read since the net last looked
  at it, written with no tell, is a **MISS**; **the first fails the class closed for good** (back to the old path at the
  next drain) unless `VICTORY_TOLD_CACHED_FAIL=0`. Lines: `told cached GPU memory: ON (VICTORY_TOLD_CACHED=1, round 28A)`;
  every 5 s `told cached GPU memory (VICTORY_TOLD_CACHED=1, round 28A), per frame ...: on|FAILED CLOSED; tells noted ...; the
  net ...: MISSES M ...`; `discovery (round 26)` gains "cached GPU memory's net misses" (part of the goal).

**Verify numbers (`r28a-cached-verify2`):** found 774 a frame: ours 253, the title's hooked writers 11.2, UNKNOWN 510; of
it in sized ranges 2.2 (+0.0 later), root-view tails 2.3 (+0.6), copy envelopes 24 (+12: CPU-side, never declared), the
rest CPU-side 482. **GPU-relevant unknown 2.2-4.5 a frame, not 0**: the four families above (0x140e81c80, 0x144fe7080,
0x1401ab400, the chunk tables where they share a sized range).

**Mode 1 (`r28a-cached-on`, `VICTORY_TOLD_CACHED_FAIL=0` to count, not fail):** `told cached GPU memory: ON
(VICTORY_TOLD_CACHED=1, round 28A) ... allocations=4 mib=1618 pages_found=34221 ms=3.38`. Per frame: the readers' askings 0;
tells noted: ours 18.7 (1.2 MiB), the title's hooked writers 4.1 (2.1 MiB); 1,046 parts of 4 KiB noted (312 held); the net 1.0
asking, 16 MiB, ~350-480 pages found: told since their last look 0.3-14, CPU-side 340-470, tails 0.0, **MISSES 0.15** (317
over the run: the same ~13 pages every pass of ~100 frames, e.g. 0x91942b000, 0x91a38e000, 0x91a38f000, 0x91a424000,
0x91de8b000, 0x91dea7000, 0x91dec1000, 0x91e97f000: the four families' pages, stale on the card up to a net pass). The told
check: `stale ranges 0` in every window (but it does not judge this class: not a told region). Pictures (captures
`captures-r28a-cached-on`, frames 2250-3950 after the switch) right against `captures-mandy-r21-all-ab` (no spikes, quads
or stale geometry seen; the replay's timing differs, so frames are compared by content). Frame 70.3 ms (verify run 3: 58.6;
not comparable: the told check runs here).


### Item 2: ring entry 0

- **What it is.** One copy, `0x143400000+0x300000` (3 MiB), in the **streaming CPU view** (`0x100000000..0x500000000`):
  the layout 0x140cc8170 allocates it itself (`call 0x140f83c30` with `rcx = 0x1477ae4a0`, stored at 0x140cc826a into the
  copy table 0x1477ae1d0) before its loop over entries 1-5. Not in E: the "entry 0 (E)" label of the cursor line was
  hard-coded (fixed: it says "apart from D and E").
- **Who allocates.** The ring core 0x140031e30 takes the entry as its 5th argument: the bottom wrapper 0x144e333d0 passes
  `r9d`, the top one 0x144e319c0 `r8d`. 49 bottom-wrapper sites pass `xor r9d, r9d` (entry 0; `entries2.py`), e.g.
  0x140229fbc, 0x14022a054, 0x140dd8xxx, 0x140ddadxx, 0x1429267e6, 0x1435a472c, 0x144f1471a, 0x145122a11. **All of them are
  already redirected by the ring stub** (told at allocation, 220-230 tells, 330-580 KiB a frame), but `ledger::told_src`
  cut every tell to C, D and E, so entry 0's ended unheard.
- **The hook.** None new: a hooked tell that meets neither exempt memory nor D/E now goes to the told views
  (`told::hooked_elsewhere`: an allocation as a block handed out, held `hold()` drains; at the write a drain more; after
  its bytes once), journal-fed while the views are told, stamped in their verify. Line `told views, the title's hooked
  tells into them (round 28A ...)`.
- **The card does not read it through a copy**: no host copy lies over it at its CPU-view address or at the GPU view's
  twin (`0x543400000..`) in any of run 3's 52 lines; the views' verify (run 2) saw 0 guard faults in it (the guards are
  armed where copies ask). So entry 0 is CPU-only objects, as round 13 guessed; it was never one of the D/E holes and never
  faulted. Its tells now reach the views' journal anyway (a by-address read would see them).
- **What is left of the D/E holes**: the D fixed region (`0x25f80000+0x1200000` in the runs), written cell by cell by
  0x1450ebad0 with nothing told, carries every hole fault: 3.5-3.8 a frame in both modes, while D's tracked part (entries
  4 and 5 included in the wide verify) had 122 faults, 0 missed (run 2). Entry 4: 1.6-2.3 MiB used a frame, 0.69 MiB of it
  the six GPU sites' (no CPU writes, so no faults); entry 5: 0.1 KiB a frame untold (not named).
- **Card unknown and entry 4.** Round 20b's marks make compare-before-send safe over lines a declared GPU write touched: a
  later fresh tell there goes up whole. So entry 4 can be exempt **per allocation** if (1) every GPU write there is
  declared (the census counts starts; root UAVs are bounded by `root_write_end`, the ring allocation with
  `VICTORY_LEDGER_ALLOC_SITES=1`, else the entry's copy), and (2) the six GPU sites' allocations stay untold (the ring stub
  skips them already): nothing is compared there until a CPU allocation's fresh tell, which is sent whole over marked
  lines. It needs an exempt map by allocation (dynamic holes) and its own verify: not built. The fixed region needs a tell
  for 0x1450ebad0 (cell stores, no chokepoint seen) before it can leave the holes.

### Item 3: the scoreboard and `VICTORY_NATIVE_UPLOADS=2`

`=2` now also sets `VICTORY_TOLD_CACHED=1` (fail closed). `discovery (round 26)` (`r28a-cached-on`, mode 1 with `FAIL=0`): **cached GPU memory
0.0 askings / 0.0 MiB / 0.1 faults / 0.0 blocks** outside the nets (r28a-cached-verify2, old path: 22.8 / 50.3 / 0.3 / 0.0);
its net (in "the nets") 1.0 asking / 16 MiB a frame, its finds "cached GPU memory's net misses 0.16" (so the goal line reads
"not met" while they are not 0). D/E holes 0.0 / 0.0 / 3.7 / 1.6 (the fixed region, unchanged). Ring entry 0 was never in
the holes: it had no askings and no faults to remove (its 220-230 tells a frame now reach the views' journal). With `=2`
(default fail closed) the cached class turns off at the net's first miss (about one net pass, ~100 frames, after it turns
on) and is asked again as before: the scoreboard then shows its old askings. wc and the rest: unchanged (wc 292 askings /
190 MiB in mode 2, as r26).

### Risks (blunt)

- **"CPU-side" is measured, not proven**: a page counts as read by the card only if a declared range held it this frame
  or the one before. A buffer read by an index the layer never sees (directly indexed heaps keep their first copy anyway),
  or a sized view much larger than what its shader reads, blurs it both ways. Mode 1's net is the backstop and fails
  closed at its first miss.
- **Mode 1 with the four families untold** misses up to a few pages a frame the card reads (2.2 sized + 2.3 tails in
  run 3): with the default (fail closed) mode 1 runs only until the net's first miss. Hooks for 0x140e81c80, 0x144fe7080 and
  0x1401ab400 (call-site stubs, natively tested) are the next step; the chunk tables need RE of what the GPU reads there.
- **Root-view tails** count as read only for their first 64 KiB in mode 1's judge; a shader reading further into an
  unsized root view with untold CPU writes there would be missed by the judge (not by the net's repair).
- **Merges under GPU writes** (`merge_under_writes`) ask `watch::writes` about title writes under declared GPU writes:
  in mode 1 the journal answers, so an untold title write there is invisible to them (the relay's 3-way merge by
  snapshot is not affected).
- **Pictures checked**: only one mode-1 run (`r28a-cached-on`); `=2` was not run.
- Cost: the verify's marks are per 4 KiB page of every declared range (16 MiB at most a range) on the recording threads.


### 28A2 (status: stopped at the round-28A build for lack of room; nothing new built)

The round-28A build is the one installed (`candidate-5080-ledger` and `candidate-5080-r28a`); no source changed in 28A2.
One run: `r28a2-native2-mandy` (`VICTORY_NATIVE_UPLOADS=2 VICTORY_TOLD_CHECK=1 VICTORY_CARD_CHECK=1`, open world): cached mode 1 ON at 15:51:16, **failed closed at 15:51:44** (the net's first miss, as designed) and OFF (old path) for the rest. `discovery (round 26)`, last window, outside the nets (askings / MiB / faults / blocks a frame): wc 57.7 / 155.2 / 0.0 / 0.0 (mode 3), cached GPU memory 21.5 / 57.2 / 0.0 / 0.0 (failed closed: the old path), D/E holes 0.0 / 0.0 / 7.6 / 1.5, own, pool, D/E, views, descriptors, elsewhere 0; in all 79.1 askings (212 MiB), 7.6 faults (not met). The nets: 51.3 askings (135 MiB); finds: wc mode 3's net misses 5.8 a frame, the views' digest 0.000, the cached net 0.00 (off). Told check `stale ranges 0`; card check `THE BUG 0`, `unmarked 0`. 12.2 fps. Picture right (`captures-r28a2-native2-mandy` frame 3450 against `captures-mandy-r21-all-ab`).
Not run: the prison save, the hooks' verify.

**1. The last untold GPU-read writers in cached memory: specified, not built.**
- **0x144fe7080** (the 0x180-byte record: stores up to `[rdi+0x17c]`, `rdi = rcx`): three calls in 0x1439d9bb0
  (0x1439da200, 0x1439da25b, 0x1439da331; `rcx = base + i*0x180`). Cheapest correct tell: an **entry hook** with the
  existing natively tested `told::entry_stub` template (the half-float fill's way: told at entry, `SRC_HOOK_BEFORE`, held a
  drain more; the record is written within the call). Its replay: `push r15; push r14; push r13` (6 bytes, `41 57 41 56 41
  55`), replay unwind = three `UWOP_PUSH_NONVOL`; tell `[rcx, rcx+0x180)`; needs a free 0x100 slot in the told stub page
  (0x000/0x100/0x200/0x700 taken; 0x300-0x6ff to be checked against H-V1's instance stubs) and a native test of the new
  replay's unwind. 0x1439d9bb0 itself also stores a 0xf0-stride array right after the third call (`imul rcx, rsi, 0xf0`):
  read its stores before trusting the record hook alone.
- **0x140e81c80** (0x140e81ec6/eba/ee3 < 0x1429267c3): a lock-free pool (`lock cmpxchg` on the words at 0x1476b26d8)
  under 0x1429266f0, which also allocates from ring entry 0; what it stores and where its blocks come from: not read.
- **0x1401ab400 < 0x1401a7a9c**: not read.
- **The chunk tables** (0x144dbd700's table store at 0x144dbd7e0 and 0x144dbda30's fill at 0x144dbdeb6): the chunk's base
  and length are known at 0x144dbd7d5-0x144dbd7e0 (`r12` = the chunk, 8-aligned; its length `rax` (0x144dbd8f0's result) + 4); a tell per chunk
  there (a call-site stub on `call 0x144dbd870` at 0x144dbd7db, after it) plus a tell of the table slot `[r13+rdi*8]`
  would cover both; "only where a sized range covers the page" is the verify's own stamp (`CachedV::sized`), cheap to test
  in the Rust callee.
- Gate not met: GPU-RELEVANT UNKNOWN is 2.2 (sized) + 2.3 (tails) a frame (round 28A run 3), so `=2` fails the cached
  class closed after about one net pass.

**2. Root-view tails.** A root SRV/UAV has no size: the refresh and the declaration run to the buffer's end, and the verify
counts only its first 64 KiB as read. Judging them properly needs the extent the shader reads: either the title's
allocation the view starts in (heaps 0 and 4 are general sub-allocators, vtable 0x146188a00 set up by 0x141d14170 /
0x141cff250: hook their allocate and free, keep `[start, end)` by address, and bound a tail to its allocation, as round
20b's `root_write_end` bounds root UAVs by the ring allocation), or the shader's own bound (raw buffers carry none). Not
small: not done.

**3. D's fixed region** (`[0x1477ae380]`, `[0x1477ae388]`; 0x25f80000+0x1200000 in the runs): 0x1450ebad0 writes it
cell by cell; all 3.5-3.8 hole faults a frame are its. Not read this round, not hooked. What GPU writes land there is not
known (the census of round 20 counts starts in exempt memory only; the fixed region is a hole, so it was never counted):
run the census with `VICTORY_LEDGER_GPU_CENSUS=1` after making the region trackable in verify, then hook 0x1450ebad0.

**4. `merge_under_writes` in mode 1 (by the code).** It asks `watch::writes` about title writes under ranges a flight
still declares written, to bring those pages into the copy before the flight settles. In mode 1 the journal answers, so a
title write there with no tell is not brought in: the copy (and so the card) keeps the older bytes, the same exposure as any
untold write (the net's miss, fail closed). It does not decide a shader result's copy-back: the relay's merge
(`relay_merge`, `card_merge*`, `land::piece`) is a 3-way merge of the card's bytes against the snapshot taken when the
range was sent, writing only bytes the card changed, with no write-watch involved. So no shader result is lost; an untold
title write under an in-flight GPU write can stay off the card until the net repairs it. Bound: as any mode-1 miss.

**5.** The open-world run above; the prison save not run.

## Round 26

Built: diag build and release check pass; in the touched files no warning but the old `watch.rs` `line` (lists:
`scratchpad\r26\w-diag26.txt`, `w-rel26.txt`). `fault-sites\tools\ledger_patterns.py`: all patterns hit once (no pattern
added: no new hook). **Not run.** Measured base: `bench-mandy-r25-discovery-census` (umbrella, open world).

### What r25 says (per frame)

- wc: 328 askings / 397 MiB; told 834 ranges / **26.0 MiB** while the kernel finds **2,723 pages = 10.6 MiB** written
  (ours 1,702, hooked writers 1,005, unknown 15). So the tells are ~2.5x what is written: noting them whole is round 14's
  cost; the big ones (a lock's whole range at its unlock) are what mode 3 compares instead.
- Lock windows: 94 entered, 87 closed by the unlock, **14.8 open at a drain over 49 blocks**, of which the palette
  instance is 40 (2.5 MiB, open all frame, its filler's memcpys tell it exactly: 61 tells, 61 parts a frame); the
  other ~14 windows ~9 blocks (~0.6 MiB). 105 records a line are forgotten (no unlock seen in 4 frames).
- Retained set 299 blocks: palette seed 120, askings' finds 178, expired windows 1. The readers' 103.6 askings / 216 MiB
  are this set plus the open windows.
- All kernel askings cost **2.3 ms a frame** (host line: 358 askings, 466 MB): mode 3 is not a speed-up by itself.

### Item 1: `VICTORY_TOLD_WC=3` (built) and `VICTORY_TOLD_WC3=verify` (built)

Mode 2's machinery stays (lock windows, retained set, net, sweep); what it asked is replaced (`ledger\told.rs`,
section "(Round 26)", `feed`, `tell`, `locks_rebuild`, `binder_*`, `kernel_found`):
- **Tells**: no wc bits; every tell is noted at the drain by its exact range (ours and tells-before-bytes again at the
  next drain, mode 1's hold). **Ours are also noted at the write** (`watch::note_told_try`, from the `pagekinds::ours`
  chokepoint via `told::tell`): it takes the journal only if free (`try_write`, never waits: the chokepoint can be
  reached with the journal held), else the drain notes it (counted "left to the drain").
- **Big hooked tells** (`SRC_HOOK` of `VICTORY_TOLD_WC3_COMPARE_KB` = 64 KiB or more: an unlock's whole lock range, Bink
  planes): not noted whole; compared by 4 KiB page with a **baseline** (our copy of the bytes we last saw there,
  `SNAPS`); changed pages and pages with no baseline are noted. Smaller ones are noted whole.
- **Lock windows open at the drain** (the palette's excepted, below) and **windows closed since the drain before**:
  compared the same way (no kernel asking of closed windows). Their blocks are journal-fed now (`binder_block`/
  `binder_next` drop `OPEN` in mode 3): the readers no longer ask them. The net still covers them (`told_blocks`).
- **Baselines** of every page a tell notes are brought up to date first (so "differs" means "changed since we noted it").
  Cap `VICTORY_TOLD_WC3_SNAP_MB` (128); `VICTORY_TOLD_WC3_DRAIN_MB` (16) compared a drain at most, the rest noted whole;
  reads only where `VirtualQuery` says committed and readable.
- **The palette** (record 0x147be0330): not seeded into the retained set (with the lock hook in) and not compared at the
  drains: its writes are its filler's exact tells. Its unlock's tell is compared; pages changed with no tell since their
  baseline are counted ("the palette's untold changes", 0 is the goal) and, at the first, the palette is compared at every
  drain from then on (warning, fail closed). `VICTORY_TOLD_WC3_PALETTE=compare` does that from the start.
- **Still asked**: the retained set by its readers (blocks found written untold: the old path, fail closed), the net and
  the sweep. Their misses are counted (0 is the goal), sampled, probed (`VICTORY_TOLD_WC_PROBE=1`) and retained.
- **Fail closed**: live only once the generic lock and the unlock are hooked (`wc3_decide`; else warning "wc runs as
  mode 2"); off when wc fails closed (retained cap, refused block), as mode 2.
- **Verify** (`VICTORY_TOLD_WC3=verify`, with `2`): mode 2 runs unchanged; each drain, before its askings, the same notes
  and compares are made into per-4 KiB stamps only (`v3_drain`); every wc page any asking finds is judged (`v3_judge`):
  covered if mode 3 would have noted it since the kernel last found it; else, if its bytes equal mode 3's baseline, a
  same-value write (not a miss); else a **miss** (by readers / in retained blocks; sampled, probed).

Lines: `told: wc mode 3 on (VICTORY_TOLD_WC=3, round 26): ...`; every 5 s `told wc mode 3 (VICTORY_TOLD_WC=3, round 26),
per frame ...: on; ours noted at the write N pages (left to the drain ...); compares (compare-walks, not kernel askings) X
MiB a frame in Y ms ...; the palette's untold changes at its unlock P (0 is the goal ...); the net's and the sweep's
misses M (... 0 is the goal ...)`, or `told wc mode 3 verify (VICTORY_TOLD_WC3=verify, round 26; mode 2 runs) ...: pages
mode 2's askings found written F: covered C, MISSED M (0 is the goal; ...), written with the bytes mode 3 last saw there
S, first looks ...`.

**(c) The 187 F23 lines** (pages faulting while armed; stack heads summed): 0x140b5c854 (0x140b5c7b0, lock-memcpy-unlock)
165; **memmove < 0x14544adda < 0x140a05d72: 142**; 0x1416ef290's job (0x1416efec0, 0x140075885 < 0x1416efb5d,
0x1416ef941, 0x1416f053c/07fd/0358/063d, 0x140292719) ~180; 0x14501ea20's frame windows (0x14501eaf7/ebe7/eb50/eb93/...)
~110; 0x14550d130 34; 0x140264784 < 0x14512596f 35; 0x14006dd10 < 0x140ad0b5c 15; 0x1450e2bea/0x1450e343b/0x140217d1a <
0x1450e27ec ~10; small: 0x14337c7fd, 0x140ffc828, 0x1427b047d, 0x144f6a06a, 0x1450e23ed, 0x143259358, 0x1416c8c46,
0x1402049e8. Most are known lock windows (writes before their unlock's tell; armed because a mode-2 asking caught the
window open between `locks_rebuild` and the asking, or a forgotten record). The new big one, **0x140a05ce0**, locks two
buffers with the **inner** lock 0x145121690 directly (+0x4f, +0x70: untracked windows), calls `[rax+0x18]` (0x14544ad90,
memcpy thunk 0x145f40580 at +0x45) and unlocks both through the hooked unlock (+0x98, +0xa0): told after its bytes,
inside one call, no submission between, so mode 3 covers it by the unlock's tell; mode 2 retains it only through the race.
The rest are not proven told: the verify run counts and samples them (`VICTORY_TOLD_WC_PROBE=1` names their writers).
Hooking the inner lock (24 direct callers) is the next step if the verify shows misses there; not built (a new title
patch needs a pattern, a stub and a native test).

### Item 2: cached GPU memory, `VICTORY_TOLD_CACHED=verify` and `VICTORY_TOLD_CACHED_PROBE=1` (built; `1` not built)

- `ledger\wide.rs`: per cached allocation (xmem 0x22004: `0x900000000+1162 MiB`, `0x998800000+194 MiB`) a told stamp
  (our writers, from `ledger::ours`, at the write) and a found stamp per 4 KiB page; `told::kernel_found` judges every
  page found there: ours since its last look / first look / **UNKNOWN**. The probe (implies verify) puts unknown pages'
  blocks on the writer probe (`lockmeter::probe_also`, 16 blocks a second; `told_probes` also reads
  `VICTORY_TOLD_CACHED_PROBE`), so `F23 probe` lines name the writers by stack.
- Lines: `told cached GPU memory (VICTORY_TOLD_CACHED=verify, round 26): on for this allocation ...` (one per allocation);
  every 5 s `told cached GPU memory (... round 26), per frame ...: 4 KiB pages the kernel found written F: written by our
  own writers since their last look O, first looks X, UNKNOWN U (...); unknown by 16 MiB: ...`.
- **What lives there is not known statically**: the heap table 0x148ad45b8 (kind 0) / +0x20 (kind 4) has no rip-relative
  reference in .text (`xref.py`: 0 for both): users reach the heaps by index (round 18). So the writers wait for the probe
  run. `VICTORY_TOLD_CACHED=1` warns and runs as verify.

### Item 3: D/E holes (6.8 faults, 1.7 blocks a frame): specified, not built

The holes are D's fixed region (0x1450ebad0 writes it cell by cell), entry 4 (all six GPU-output sites), entry 5, entry
0's copy. Their faults are **title CPU writes** the guards catch (no log names them; the where-meter has them only as
"D/E holes"). Round 20b's "card unknown" makes compare-before-send safe over GPU-written lines, but it tells no CPU write:
exempting a hole needs a tell for each of its CPU writers. Making them exempt now would drop those writes (stale bytes).
Not safe; `VICTORY_LEDGER_WIDE_HOLES` not built. Needed first: the writers, by `VICTORY_NATIVE_UPLOADS=1
VICTORY_LEDGER_WIDE=verify` (the old path in all of D/E, untold writers named, round 6) and, per writer, a hook or a
lock-window rule as for wc; then `HOLES=verify` would keep the guards and judge the faults against those tells.

### Item 4: the scoreboard and `VICTORY_NATIVE_UPLOADS=2` (built)

- Every 5 s with the umbrella (`wide::native_left`): `discovery (round 26), per frame ..., GOAL 0 kernel askings and 0
  guard faults outside the nets and the nets' finds 0 (met|not met): kernel askings A (M MiB asked), guard faults F, blocks
  made read-only R; by class (askings / MiB / faults / blocks): wc ..., cached GPU memory ..., own ..., D/E holes ..., pool
  ..., D/E ..., views ..., descriptors ..., elsewhere ...; the nets (not counted above): K kernel askings (MiB), their finds:
  wc's misses W, the views' digest V; compare-walks C MiB a frame: the ledger net (pool, D, E) ..., the views' digest ...,
  the descriptors' net ..., wc mode 3's compares ...; wc mode 3 ...`. "Kernel askings" are every cause but the net's and
  the sweep's (told blocks included).
- `VICTORY_NATIVE_UPLOADS=2`: the umbrella with `VICTORY_TOLD_WC=3` (the only new mode with a verify); its line reads
  `native uploads: on (VICTORY_NATIVE_UPLOADS=2) ... VICTORY_TOLD_WC=3 ...`. `1` is unchanged.

### Expected after this round (umbrella `=2`, open world, from r25's numbers; not measured)

| class | r25 | round 26 |
|---|---|---|
| wc, outside the nets | 293 askings / 259 MiB | told blocks 0, closed windows 0, readers: the retained set only (starts empty; grows by real misses and expired records); compare-walks ~10-30 MiB a frame |
| wc nets | 35.5 / 138 MiB | unchanged (misses: 0 is the goal) |
| cached GPU memory | 21.2 / 57.5 MiB | unchanged (verify only) |
| own | 5.3 (its net) | unchanged (`VICTORY_TOLD_OWN_NET=0`: 0) |
| D/E holes | 6.8 faults, 1.7 blocks | unchanged |

### Runs (diag build, open-world save, 2+ min outdoors; never two games at once)

1. **wc verify**: `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_WC3=verify VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1
   VICTORY_TOLD_WC_PROBE=1`. Proof: `told wc mode 3 verify ... MISSED 0.0` (and "the palette's untold changes ... 0.0"); the
   samples and F23 lines name any writer.
2. **Cached probe**: `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CACHED_PROBE=1` (no wc probe: they share 16 slots). Read
   `told cached GPU memory ... UNKNOWN` and the F23 lines on addresses in 0x900000000..0x948a00000 and 0x998800000..0x9a4a00000.
3. **Holes' writers**: `VICTORY_NATIVE_UPLOADS=1 VICTORY_LEDGER_WIDE=verify`.
4. **On**: `VICTORY_NATIVE_UPLOADS=2 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1`. Proof: `told: wc mode 3 on`; `told
   wc mode 3 ...: the net's and the sweep's misses 0.0`; `told check ... stale ranges 0`; `discovery (round 26) ... wc
   0.0/0.0/...` (or only the retained set's readers); picture right. Then without `VICTORY_TOLD_CHECK` for the frame time.

### Risks (blunt)

- **Compares are weaker than write-watch**: a page changed A→B→A between our look and a copy's take is skipped (ABA);
  a same-value rewrite is skipped (harmless unless a copy took between). The verify counts the first as a miss and the
  second apart.
- **Writes into an open window after a drain** (another thread) reach the card at the next drain in mode 3; mode 2's
  readers asked at the refresh. The verify counts them ("by the readers' askings").
- **Mode 3's net is weaker**: nobody resets write-watch at the drains, so the net sees a frame of writes per page and
  calls a page told since its last look covered even if rewritten untold after the tell. It notes all it finds (a frame
  late repair). The verify (mode 2 resets at every drain) is the gate for that.
- **Cost**: compares on the drain thread (~1-3 ms a frame expected, against 2.3 ms for all askings now); baselines up to
  128 MiB.
- **The palette is trusted to its filler** between unlocks (fail closed on the first untold change).
- **Reads of title wc memory** are `VirtualQuery`-gated; a page freed between the query and the read would fault (the
  arena is one reservation of victory-hle, never freed while the title runs, by my reading).
- Not built: `VICTORY_TOLD_CACHED=1`, `VICTORY_LEDGER_WIDE_HOLES`, the inner lock's hook.

### 26b (after `bench-mandy-r26-wc3-verify` and `bench-mandy-r26-cached-probe`)

Backups of round 26's state: `ledger\told.rs.bak-r26`, `ledger\wide.rs.bak-r26`. Edit script `scratchpad\r26\e26b.py`.
Mode 2 stays the default (`=1`); mode 3 only by `VICTORY_TOLD_WC=3` or `VICTORY_NATIVE_UPLOADS=2`.

**The verify's 83-99 "misses" a frame: mostly the verify's own ordering, not untold writers (by the code).**
- `v3_drain` took the tells' list *before* the drain took mode 2's bits, then compared for ~7 ms a drain. Tells that
  came meanwhile set bits this drain asked; mode 2's judge called those pages told (stamp `now+1`), the verify missed
  them. That explains runs of consecutive pages (whole buffers told during the compare) found mostly by the drains (only
  14.7 of 98.8 by readers). Fixed: the verify notes after `wc_bits_take` (every taken bit's tell is already listed:
  `tell` lists before it sets a bit), and a page told during the drain that finds it (`now+1`) is counted apart ("told
  during the drain ...: for the next submission in both modes"), not as a miss. The palette's fail-closed (forced at
  12:41:28 by **1** page, which then compared 2.5 MiB at every drain) skips such pages too.
- The samples' writers (F23 in that log): 0x95d4/0x95d5 pages by 0x143259358/0x143259546 in **0x143259290**: four
  lock (thunk 0x144db7900) / write / unlock (0x144e8abd0 = `jmp` to the hooked unlock 0x144e8abe0) pairs on a stack
  record `rsp+0x80`. These are **texture locks**: `[rec+8]` is a row pitch, 72 rows of 512 B written. They are told at
  the unlock; if `[rec+0x18]` (the bytes we tell) is not the written extent for a texture lock, mode 2 found the rest
  only through the 64 KiB block another tell asked (the coordinator's "accident of sharing a block": then mode 2 misses
  such writes too when nothing else in the block is told). Not proven; the new verify split shows it: real misses left
  after the fix, sampled at 0x95d59xxxx, mean the told size is short. Fix then: tell texture unlocks by pitch × rows
  (needs the lock record's texture fields: not built blind). 0x95c1xxxxx pages: 0x1416ef290's job (known windows).

**Cost: 147 ms a frame was `VirtualQuery`, not the compares.** `readable_runs` queried each range; inside the arena's one
big region `VirtualQuery` walks to the region's end (round 11's 0.5-8 ms a call). Removed: ranges are clipped to
`wc_pieces()`, committed read-write by `wc_arena` and released only with the whole arena. Also: closed windows are no
longer compared (their unlock's tell is). Expected now: ~1 ms per 10 MiB compared (DRAM), so r26's 72 MiB (50 of it the
forced palette) → ~2-3 ms a frame steady without the palette forced: hooked tells ~15 MiB, open windows ~12 MiB
(0.6 MiB × 20 drains). **That is above the 1 ms goal; a compare-based mode 3 cannot reach it** while frame-long windows
are compared per drain and unlocks are compared by their whole lock range. To get there: (1) per-writer hooks with exact
sizes for the frame-long windows (0x14501ea20's two, as the palette) and for the big unlocks (the probe stacks list
them); (2) compare only windows a submission bound since the last compare (needs the refresh path's bound ranges: not
built). Otherwise those windows stay on mode 2's reader askings: ~14 windows / ~9 blocks a drain, the r25 readers' share
less the retained set (~30-60 askings a frame by r25's split; not measured apart).
- The mode-3 line now splits the ms: `... in X ms a frame on the drain thread (round 26b: hooked tells H ms, open windows
  W ms) ...`; `discovery (round 26)` prints `wc mode 3's compares M MiB in X ms on the drain thread`.

**Cached GPU memory (`bench-mandy-r26-cached-probe`):** found 904.7 pages a frame: ours 248.6, UNKNOWN 656.1, mostly
0x91e/0x920/0x91a/0x91d/0x919+16 MiB. Probe stacks (pages): 0x144dbdeb6 (147+55), 0x144dbd7e0 (79+63+59), 0x14325fca7
(91), 0x143f5857f (68), 0x14291ffaa (67), 0x144e9398e (52), ours `victory-relay` victory.exe+0x9d7bc2 (54).
- 0x144dbdeb6 is a vectorised loop in 0x144dbda30 storing a dword into every 8-byte entry (`[rax+rcx*8-0x38]`);
  0x144dbd7e0 (in 0x144dbd700, after `call 0x144dbd870`) stores a pointer per entry (`[r13+rdi*8]`) and keeps a count at
  `[r14+0x121c0]`: by shape an allocator's tables (entry arrays initialised and linked) inside the heap, i.e. CPU
  bookkeeping, like the views' virtual chunks. Whether the GPU reads them is **not shown**; the rest (0x14325fxxx under
  0x143d967e9, 0x143f58490, 0x14291ff70, 0x144e93230) not disassembled this round.
- Ours at victory.exe+0x9d7bc2 (the relay thread): the verify counts it only if it goes through `pagekinds::ours`; its
  54 pages are in UNKNOWN, so it is one of our writers that does not note (name it by the symbol of +0x9d7bc2 in the
  diag exe's pdb).
- `VICTORY_TOLD_CACHED=1` not built: no single chokepoint is proven yet. Remaining: name +0x9d7bc2 and route it through
  `pagekinds::ours`; RE 0x144dbd700/0x144dbda30's object (`[r14+0x121c0]`) to decide "bookkeeping, no tell" vs a tell at
  its allocate; then the four title families above.

**D/E holes (`bench-mandy-r26-hole-writers`, `VICTORY_LEDGER_WIDE=verify`):** ring entry 0 (E) 409.7 KiB a frame used,
**all of it untold, none left to the GPU**; entry 4 (D) 2272.7 used, 700.0 untold, all of it GPU output; entry 5 0.1
untold; entries 1-3 told. So the holes' faults are entry 0's CPU writer (no producer hooks it), and entry 4's CPU part
(1.57 MiB) is told already. Not built this round (out of time): (1) find entry 0's allocation sites with
`VICTORY_LEDGER_ALLOC_SITES=1` (`wide::ring` keeps site/entry per allocation; the net and the card check name them) and
hook its filler as the ring's other producers; then entry 0 leaves the holes behind `VICTORY_LEDGER_WIDE_HOLES=verify|told`.
(2) Entry 4 can become exempt only for its CPU-told allocations: its GPU-output allocations must stay off
compare-before-send; "card unknown" marks their lines when their writes are declared, which covers that, but it needs
the six GPU sites' allocations kept as holes per allocation (dynamic holes), not built. (3) Entry 5's 0.1 KiB: not named
(needs the verify's per-site sample line).

**Runs:** (1) verify again: run 1 of round 26 unchanged. Proof: `MISSED` near 0 with `told during the drain` > 0, the
palette not forced, the cost split. (2) If MISSED stays > 0 at 0x95d5xxxxx: texture unlocks' sizes (above).

## Round 20

### 20b: the fix ("card unknown"), after `bench-mandy-r20-cardcheck`

Built (diag build and release check pass, warnings round 19's exactly: `r20\w-diag20b.txt`, `w-rel20b.txt`), **not
run**. Backups of round 20's state: `*.bak-r20` beside `shadow.rs`, `ledger.rs`, `ledger\wide.rs`, `host.rs`,
`host\cardcheck.rs`. No machine code changed.

**What r20-cardcheck showed:** H1 in its compare-before-send form. In E's ring entry 1 (site 0x144e31e00, also
0x1435c7737, 0x1435d3946) table UAVs of their own length write counters (census: 8.5 a frame starting in exempt
memory); the title resets them; the told path compared the reset with the CPU side (0 = 0) and skipped it: card 0x22,
CPU 0, title 0, `last send by the told path of D and E`. Round 13's P5 (entry 1 is CPU-filled only) is wrong outdoors.

**The fix (default on; `VICTORY_CARD_UNKNOWN=0` turns it off, for an A/B only):**
- `Shadow::gpu_writes` (before NO_BACK's early return), for a copy in the card's memory, defers each declared write
  into its list (`HostList::defer_card_unknown`; a UAV of its own length, a copy's destination; a root UAV, declared
  to the copy's end, is bounded by `ledger::root_write_end`: its ring allocation with `VICTORY_LEDGER_ALLOC_SITES=1`,
  else its ring entry's copy, else the exempt range it starts in, else 64 KiB).
- `Host::submit`, after the submission's refreshes and before `card_before`: every list's writes mark their lines
  (64 bytes) of the copy **card unknown** with the submission's drain number g (`Shadow::card_unknown_mark`; only
  where sends compare: the told paths' exempt memory, or all of a copy that sends only what changed).
- The drains keep, by 64-byte line, the drain that last published a **fresh** tell (the drain's own ALLOC, AT_WRITE and
  AFTER runs, pool and D/E, before joining; never the hold's re-publications): `ledger::fresh_note`/`fresh_at`, a table
  over 256 MiB from the pool's start (a marked line outside it is forced: fail closed).
- `Shadow::compare_in` (the pool's and D/E's told paths): a marked line with a fresh tell newer than g goes up
  **whole**, not compared; a line sent whole is known again (cleared by compare-exchange, so a newer mark stays). A
  later GPU write marks anew. `Shadow::take`'s compare (`VICTORY_SEND_CHANGED`, copies of changes only: the old path
  and the journal-fed told classes, descriptors/wc/own/views, which take what they find written) sends marked lines
  whole always.
- Not compare-before-send, not covered: `merge_under_writes`, `relay_merge`, `card_merge`, the landings (they merge
  shader results or title bytes under declared in-flight writes; the graphics buffer has none under NO_BACK).

**The reverse hazard (item 2).** A tell published at or before g goes up ahead of the GPU writes: the writing
submission refreshes every range it declares written in the same list before the declaration (`draw.rs`: refresh,
then `gpu_writes`; `card_steps`: the copies' spans), and its sends precede its lists on the queue. So a reset the
title made before the GPU pass reaches the card first. Only tells published fresh after g are forced; the hold's
re-publications never update the fresh table, so a held re-send of the same tell is compared as before (equal:
skipped, the GPU's result stays). That is the old path's rule (pages sent again only when written again), at 64 bytes
instead of 4 KiB.

**Card check (20b):** each piece keeps, per line at recording, the mark and the fresh tell. K1 words of exempt pieces:
*GPU output, expected* (marked, no fresh tell since); *to come* (told after, view not clean); **THE BUG** (told after,
taken with no forced send, the tell held the line whole: 0 is the goal); *a shared line* (the same, a tell held the
line in part: a GPU output beside fresh bytes); *unmarked* (no GPU write declared since: an undeclared writer or a lost
send). With `VICTORY_CARD_UNKNOWN=0` every K1 reads "unmarked".

**Meter** (every 5 s, any build): `card unknown (round 20b), per frame over N frames: GPU writes declared W (root UAVs
R); bytes marked [the pool, D and E, elsewhere]; told runs forced whole (fresh tells over marked lines) [... KiB] in
[...] runs; the old path's compared takes forced [...]; lines known again [...]`. On lines: `card unknown
(VICTORY_CARD_UNKNOWN, round 20b): on ...`, `card unknown (round 20b): fresh tells kept by 64-byte line over this
range ...`.

**Gate run:** `VICTORY_GRAPHICS_NO_BACK=1 VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=1 VICTORY_CARD_CHECK=1
VICTORY_LEDGER_ALLOC_SITES=1` (open world, 2+ min outdoors). Proof: the census `starting in exempt memory` > 0; the
meter's `bytes marked [... D and E` > 0 and `told runs forced whole [... D and E` > 0 KiB; the card check's
`THE BUG, 0 is the goal) 0` and `unmarked ... 0` (or near); picture clean. Contrast: the same with
`VICTORY_CARD_UNKNOWN=0` (quads, K1 "unmarked").

**Risks:** 64-byte lines: a fresh tell beside a GPU output in one line sends the line whole (the old path sends the
page). The flush helper's tells count as fresh: a frame-end flush over GPU-written lines after the GPU write forces
them (a console CLWB of clean lines would not). Memory: 4 bytes per 64 of a marked copy (the graphics buffer ~11 MB) and
16 MB of fresh table. Cost: a line scan per told span of a marked copy.

### 20 (instruments)

Built: see "Build" at the end of this section. **Not run.** Scratchpad
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r20\`
(build logs, warning lists). `fault-sites\tools\ledger_patterns.py`: 23 of 23 pass (no pattern changed).

### What the r18c/r19 logs and the code establish (and what they do not)

- **Not the slabs, not block pool A** (r19-wide-slabs-hole: `block pool A's pops 0.0 a frame`; quads with the slab
  regions as holes). Left exempt: D's rest `0x25d80000..0x26790000` (10 MiB), E `0x26790000..0x2bc10000` (84.5 MiB),
  E's tail `0x2c790000..0x2cb90000` (4 MiB). One copy straddles it (the graphics buffer, 9 refreshes a frame); the
  told path reads ~19.5 MiB a frame of it as told and sends ~2.5 MiB that differed, in 200-400 runs.
- **The one place where wide and the old path put different bytes on the card for the same title writes**
  (code, certain): the old path sends what it finds written **whole** (`VICTORY_SEND_CHANGED` unset: `Shadow::take`
  → `copy`, every byte of the run card-dirty); the told paths compare with the CPU side first and send only the
  64-byte lines that differ (`compare_in`, "compare-before-send"). Under `VICTORY_GRAPHICS_NO_BACK` the graphics
  buffer's `gpu_writes` keeps nothing (no pending range, no compare after the lists), so the CPU side never learns what
  a shader wrote. Any byte a shader writes and the title later rewrites with the value the CPU side already holds (a
  counter reset to 0, the same constants landing again on ring bytes a GPU output used in between) goes up on the old
  path and is skipped by wide. Round 13's proof (P3/P4) excludes it only for the six known GPU-output sites (entry 4,
  a hole); **nothing counted GPU writes anywhere else**: the wide meter's "allocations of the GPU's sites in exempt
  memory" counts those six sites only. This is H1 in its compare-before-send form, now testable (`SEND=whole`).
- **Declared shader writes cannot bound GPU writes**: a root UAV is declared from its address to the copy's end
  (`draw.rs` 3138, `VICTORY_ROOT_UAV_MB` unset), so only declared *starts* say where a shader writes. The census counts
  by start.
- **The told check's "in flight" bucket does not separate the modes**: E 26,820-36,495 per 3 frames with wide
  (r19-wide-checkall) against "old path" 28,856-40,253 with the pool alone (r19-pool-checkall, D/E on the old path
  there): the title fills bound ring ranges after the refreshes either way. H2 is neither shown nor excluded by it.
- **H4 is unlikely**: the only `watch::writes` caller logged over exempt memory is `descriptor.rs:345` (the heap
  tracker, the pool), logged before wide turned on. Textures and by-address pages never asked about exempt memory.
- **H3**: nothing in the logs; the sends of wide (many runs ≤ 256 B, so mostly the pairs dispatch of `send.rs`) use
  the same path as the pool's, which is clean.

### Instruments (diagnostics builds unless said)

| switch | what | "on" line |
|---|---|---|
| `VICTORY_CARD_CHECK=1` (`_KB`, default 256; `_ROLL_KB`, default 512, KiB a submission, ≤ 16 MiB) | `host\cardcheck.rs`. At each submission, right after `card_before` put its sends on the queue and before its lists: bound ranges of copies in the card's memory (exempt D/E first, ≤ 64 KiB of a range at a rotating offset) and a rolling slice of exempt D/E (bound or not) are copied card → readback (own list and fence, 6 slots, nothing waits). Title bytes and CPU side taken at recording. Judged when landed, per word: **K1** card ≠ CPU side = title (GPU wrote since the last send, or a lost/mis-ranged send: H1/H3); **K2** all differ; **K3** card = CPU side ≠ title (not taken: with the view clean, an untold or late write, H2); **K4** card = title ≠ CPU side. Tags: place (pool / exempt D/E/slabs, bound or rolled / D/E hole / elsewhere), copy offset, ring entry and copy, ring allocation (with `VICTORY_LEDGER_ALLOC_SITES=1`), the block's last tell, the block's last send (drain and path: old path, wide's told path, the pool's, a CPU-done title copy), a declared GPU write near (4 frames), still dirty, view clean. Turns the census on. | `card check (VICTORY_CARD_CHECK=1, round 20): on ...` |
| (census) `VICTORY_LEDGER_GPU_CENSUS=1` or with the card check | `wide::gpu_census` from `Shadow::gpu_writes` (before NO_BACK's early return) and from the submission's `Step::Copy` destinations: per kind (to the copy's end = root UAV; sized = table UAV / copy destination; the title's buffer copies), counts starting in exempt memory and reaching into it from outside, KiB of exempt declared; first 12 distinct 64 KiB start places with kind, place, entry, allocation site. | `ledger wide: the GPU writers' census ... on` |
| `VICTORY_LEDGER_WIDE_ONLY=<lo>-<hi>[,...]` (any build; hex; offsets from D's start if below D..E's length, else absolute; widened to 64 KiB) | only these stay exempt; the rest of D/E is a hole (old path). Unreadable item: nothing exempt (warned). | `ledger wide: only these ranges are exempt (VICTORY_LEDGER_WIDE_ONLY, round 20): on [...]` |
| `VICTORY_LEDGER_WIDE_PRODUCERS=<list>` (any build) | `ring` (every copy of entries 1-3 a hole), `slabs` (both slab regions, = `SLABS=hole`), `index` (D's 48-byte slab). `flush`, `memcpy`/`memmove`/`memset`, `list`: not expressible as holes (they write into the ring entries and elsewhere), logged, left on: cut those by `ONLY`. | `ledger wide: producers dropped to the old path ... on` with the parsed bits |
| `VICTORY_LEDGER_WIDE_SEND=whole` / `block` (any build) | `whole`: told runs of exempt D/E go in and up whole, not compared (the old path's way); `block`: widened to their 64 KiB blocks (cut to the refreshed exempt piece) first, then whole. The pool keeps comparing. | `ledger wide: told runs ... go up whole ... (VICTORY_LEDGER_WIDE_SEND, round 20 ...): on` |
| `VICTORY_LEDGER_HOLD=<n>` (exists, 1..64, default 6; any build) | now logs when set. In wide: an ALLOC tell (ring, slab/slot pops, allocator thunks) is published at the drain that takes it and at the next n-1 **submission** drains; AT_WRITE at that drain and the next; AFTER once. **0 is clamped to 1, and 1 means published once**: a fill after the taking drain is never sent unless another tell covers it; with n < 3 the "copy inside the thread's last block" dedupe is off. 64 covers ~3 frames at ~20 submissions a frame. | `ledger: the hold (VICTORY_LEDGER_HOLD ...): on` |
| `VICTORY_LEDGER_NET_KB=0` (exists) | the net off: no repairs. | the net line disappears |

Also (always, wide registered): `ledger wide: the ring's entries as the layout's copy table has them (round 20):
[entry k copy c a..b (D|E|apart, +off from D)]` — the ranges for `ONLY`. Exempt-range capacity 12 → 32 pieces.

Lines every 5 s: `GPU writers in exempt memory (round 20, the census; H1 is live if any starts there): per frame [...]`
and `card check (VICTORY_CARD_CHECK=1, round 20), last N frames: ... words that differ, by place: ...; exempt pieces
with K1 ...: bound B, a declared GPU write near G, its block told and a send stamped T; exempt pieces with K3 ...:
nothing told left to take C, told and still to take P; samples: ...`; first 24 exempt pieces with K1/K2/K3-clean as
warnings `card check, a piece (n/24, round 20): ...`.

**No fix** this round: none is certain from the code alone. If the census shows starts in exempt memory and `SEND=whole`
removes the quads, the fix is to keep such memory off compare-before-send (dynamic holes for those allocations, or
per-line "a shader wrote here since the last send" marks consumed at the next real CPU write); not built blind.

### Run plan (open-world save, 2+ min outdoors each; always `VICTORY_GRAPHICS_NO_BACK=1`)

Base = `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=1 VICTORY_CARD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1`.
1. **Base.** Owner: quads (expected). Read the census line and the card check. (a) Census "starting in exempt memory"
   > 0 and K1 in exempt pieces with "a declared GPU write near": H1 live; the samples name the site (title 0x14...) and
   entry. (b) K1 with no GPU write near but "its block told and a send stamped": a lost or mis-ranged send (H3). (c)
   K3 "nothing told left to take" in bound exempt pieces: an untold or late write (H2); samples give the block's tell
   age and allocation. (d) All three 0 in exempt memory while the quads show: the card holds what the title holds in
   D/E: not buffer bytes there (H4, or the bisect of run 5 decides).
2. **Base + `VICTORY_LEDGER_WIDE_SEND=whole`.** Quads gone: compare-before-send over GPU-written bytes is the cause (H1
   counter/reuse); next round keeps those allocations off it. Quads stay: not that; more or other artefacts: told
   bytes re-sent over GPU outputs during the hold, which itself proves GPU writes in exempt memory.
3. **Base + `VICTORY_LEDGER_WIDE_SEND=block`** (only if 2 is not clean). Gone here but not in 2: tells narrower than
   their writes (H3 mis-ranging); the K3/K1 samples' blocks name the producer.
4. **Base + `VICTORY_LEDGER_HOLD=64`.** Gone: fills later than the hold (H2): tell those fills (their sites from
   run 1's K3-clean samples). Stays: the hold is not it.
5. **Base + `VICTORY_LEDGER_WIDE_PRODUCERS=ring`.** Gone: the cause is in the ring's entries 1-3; stays: D's rest or
   E's tail. Read the entries line for the ranges.
6. **Halve with `VICTORY_LEDGER_WIDE_ONLY=`** the half run 5 points at (e.g. one entry's copy, offsets from D), or
   `VICTORY_LEDGER_NET_KB=0` if run 1's `ledger net` shows finds in D/E (a repair over GPU data).

Control (optional, any time): the base without `VICTORY_LEDGER_WIDE` (pool alone, clean): its "elsewhere (bound)" K1
rate is what D/E's bound ranges show on the old path. Cost to expect: card check ~2-6 ms a frame (the line prints the
submitting thread's), the census negligible.

### Risks (blunt)

- **The card check puts a list of ours between the sends and the lists** (a copy from the card buffer, relying on the
  implicit COMMON → COPY_SOURCE promotion, as `upcheck::look` does). Untested live. Unset, nothing runs.
- **Title bytes are taken after the refreshes**: a word the title changed since its refresh reads K3 (view not clean)
  or K2. Rolled pieces include memory no draw bound yet: K3 "told and still to take" there is lazy by design.
- **K1 alone is not the stale value**: a GPU output nobody rewrote is K1 and right. It proves shaders write exempt
  memory; run 2 says whether the skip matters.
- **`SEND=whole|block` also send the bytes between told runs joined across `READ_GAP`**, and resend held ranges whole:
  over a GPU output in exempt memory that is a clobber (test switches, not for play).
- **Census lengths**: a root UAV's length is unknown; only starts count, and the tag assumes 64 KiB.
- Not built: dynamic holes, render-target/indirect outputs in the census (none are buffers of the title's here).

### Build

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir
  E:/crash/victory-scarlett-5080/target/noback`: `Finished diag profile [optimized + debuginfo] target(s) in 1m 55s`.
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/noback`:
  `Finished release profile [optimized + debuginfo] target(s) in 21.85s`.
- Warnings of both: round 19's exactly (`r20\w-diag20.txt` vs `r19\w-diag19.txt`, `w-rel20.txt` vs `w-rel19.txt`).
  No build left running.
- Files: `ledger\wide.rs` (ONLY, PRODUCERS, SEND, entries line, census, `place_of`/`entry_of`), `ledger.rs` (exports,
  `drain_no`, `wide_exempt_now`, `card_tags`, the hold's line), `ledger\check.rs` (`tags`), `shadow.rs` (census hook in
  `gpu_writes`, `take_told`/`compare_in` whole, SEND modes in `update_wide`, send stamps, `sent_at`, `wide_clean`),
  `host.rs` (`mod cardcheck`, `card_check_on`, the call after `card_before`), `host\cardcheck.rs` (new).

## Round 19

Built: see "Build" at the end of this section. **Not run.** Scratchpad
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r19\`:
`d.py` (disassembly), `gen_slot_a.py` (the new stub's bytes, words and layout from the sources), `slottest_a.rs` (the
native test, 41 checks), `e*.py` (the edits), build logs. `fault-sites\tools\ledger_patterns.py`: 23 of 23 pass (2 new).

### Item 1: who writes live slab slots untold in the open world

**The slab region is not only the 24 E pools.** The layout (0x140cc0f80) carves each pool `i` as `(count_i + 1) ·
element_i` bytes (counts from the config by hash, 0x1450cef10), and after pools 3, 6, 10 and 18 it calls a callback
from the table 0x148f23a30 that carves an *extra region* right behind the pool (its pointer in 0x148f236c8 + 8 + 8·n,
read back by 0x1403d0e10(i)):

| after pool | made by | what | its writer | told? |
|---|---|---|---|---|
| 3 | 0x145bfc550 | **block pool A** `[0x148fca1f8]` (+0x10 base, +0x18 count, +0x28 element, +0x30 free head) | **0x14374b700** (virtual, vtable 0x146500d28): if `[obj+0x28]==1`, frees the old slot (0x14374ba90, deferred), pops a fresh one through the generic pop 0x1401377e0 **at 0x14374b765**, then stores **16 records of 16 bytes** with inline `vmovups` (0x14374b7c5..0x14374ba6e), each `{8 bytes, dword, 0}` from the object's 20-byte inputs (16 points: xyz,0) | **no: nobody told them** |
| 6 | 0x1403d0d80 / 0x145d8c550 | two frame-parity arrays (0x1c-byte records, u16) | 0x144f3fc40, memcpy (IAT) | yes |
| 10 | 0x145bfc3b0 | the slab block pool `[0x148f05d20]` | 0x143747670 | yes, round 17's hook (0 pops a frame in r18c's open world) |
| 18 | 0x145b63dc0 | block pool B `[0x148fc3100]` | 0x144f3f8c0, memcpy 0x500 (IAT) | yes |

The E pools themselves are told: their only writer is 0x144f3f7b0's copy-on-write memcpy through the IAT thunk
0x145f40560 (one caller, the D index builder 0x144f3f640), plus 0x145244d50's free links (bookkeeping). Block pool A's
filler is the same shape as 0x143747670 (round 17): copy-on-write, a fresh slot each update, filled at once with inline
stores, the index (`slot·16`) stored at `[obj+0x20]`, where the GPU looks it up. Its slots are popped LIFO from the free
list, so the card's copy of a reused slot holds the *previous* occupant's 16 points (or the free link): stray
geometry drawn at another object's old place. In the indoor scene the filler does not run (no `+0x374b7xx` writer in
round 6's wide-verify run); in the open world it does.

**Why the net finds them only after the fact.** The net is a rolling compare of 1 MiB a frame of exempt memory
(`VICTORY_LEDGER_NET_KB`) over pool + D + E (~160 MiB): one walk is ~140-160 frames. A slot written with no tell stays
stale on the card until the walk reaches it (70 frames on average, ~145 at most), is a candidate, is still different
`NET_AFTER` (6) drains later, and is then told after its bytes. That is a repair, not a tell in time.

**Why the check missed it (round 17b-18c logic).** Three gaps; the first is the cause:
1. **Slot judged dead.** `wide::slab_pool(p)` took the pool whose start was the nearest below `p`. Block pool A lies
   right after E pool 3 (elem 8), so its addresses were called slots of pool 3, and their "in-use byte" was read at
   `map3 + (p - base3)/8`: past the end of pool 3's map (a heap block of `(count+3)&!3` bytes), i.e. somebody else's
   heap bytes, mostly 0. A slot with bit 0 clear is "a slab slot free at the check (its free link)": dead, not counted
   (r18c-native-check: 112-1292 such a window). The net read the same garbage: its "freed slot (bookkeeping)" and
   "live slot (untold: real)" counts in the slabs mixed real data and links. (The r18c samples `0x4a042590+0x8a`,
   `0x4a042dd8+0x22`, `0x4a043560+0x4a` lie in E pool 0, elem 8, which spans ≥ 0x2f000 bytes from the slab base:
   those are the net's other artefact, a run judged whole: freed slots' links joined across 64 bytes with a live slot
   between them that did not differ. Fixed too.)
2. **Sampling.** 1 in 4 ranges, ≤ 256 KiB of a range at a rotating offset, 2 MiB a submission: ~10 MiB a frame of
   ~9 GB of bound bytes (with repeats).
3. **Window copies never compared** (`copies not compared [window 4474-6324]`), and a window's difference could not be
   looked at again (the re-look went through the buffer table, which has no windows). Not the cause here (D and E are in
   copy #1; the wide meter shows one copy straddling exempt memory), but a gap for every class.
The in-flight classification is not the gap for block pool A: an untold slot stays different with nothing to take, so
it would have been stale had it not been judged dead first.

**Built:**
- **The tell** (`wide.rs` `slot_a`, `slot_stub_words`; `ledger.rs` install): pattern 12 (116 bytes, 0x14374b700,
  unique in the file and as loaded); its three loads at +0x39/+0x5a/+0x6a must name one global (the pool) and its call
  at +0x65 must reach 0x1401377e0, which must be the generic pop byte for byte (34 bytes), or it is left out. The call's
  rel32 goes to `SLOT_A_AT` 0x780 of the ledger's stub page (after the palette stub's 0x39 bytes; words W_COPIED+16/17 =
  27/28): round 17's slot stub with its own words (`call [fn]` with `rcx`/`rdx` untouched, `mov rcx, rax; call [told]`,
  `rax` kept), unwind `UWOP_ALLOC_SMALL 0x28`. `victory_ledger_slot_a(rax)` tells `[rax, +element)` (`[[0x148fca1f8]+0x28]`
  if 0x100..0x1000, else 0x100) as an allocation, held as the ring's (the 16 stores follow in the same function with no
  wait). Source "block pool A's slot fill (round 19)" in the wide meter.
- **Fail closed:** `VICTORY_LEDGER_WIDE=1` needs it (`hooks_in(... && slot_a ...)`, warning `block pool A's pop call
  ... not hooked: VICTORY_LEDGER_WIDE=1 stays off`).
- **`VICTORY_LEDGER_WIDE_SLOT_A=0`** (test only, never for play): hooked and counted, not told, wide let on: round 18c's
  told path, to show the check now sees it (warning `block pool A's slots NOT told`).
- **`VICTORY_LEDGER_WIDE_SLABS=hole`**: the E slab region and D's 48-byte slab are holes of exempt memory (old path), as
  D's fixed region is: the fail-safe and the bisect if anything in the slabs is still untold.
- **The classifiers** (`wide::slab_pool`, `wide::slab_cut`): an address is a pool's slot only inside the pool's own slots
  (`[base, base + count·element)`, count at +0x24 for E pools/D slab, +0x18 for block pools); block pools A and B are
  known; anything else in the slab region is in no known pool (not dead). The check's per-slot cut uses it; **the net now
  cuts its slab finds at slots too** (`shadow::net_read` reads both sides) and has two new classes: "slabs, a block
  pool's slot (untold: real)" and "slabs, in no known pool (untold: real)"; its samples name the pool and put real finds
  before bookkeeping ones.
- **`VICTORY_TOLD_CHECK=all`**: every refreshed range of every submission, merged per copy, compared whole (pieces of
  4 MiB), windows included; the re-look holds the copy weakly and compares it itself (`Shadow::told_check(.., windows)`),
  so windows and buffers are looked at again alike; up to 65536 re-looks queued. Slow on purpose (a gate). Line
  `told check (VICTORY_TOLD_CHECK=all, round 19) ... sampled N (1 in 1)`; `=1` keeps the sampling, with the fixed
  classifiers and the new re-look, line `told check (VICTORY_TOLD_CHECK=1, round 19)`.

**Expected:** with `VICTORY_LEDGER_WIDE_SLOT_A=0`, the open world's check reads stale ranges > 0, by class [slabs],
samples `... block pool A (filler 0x14374b700, round 19) slot ...`; the net's "a block pool's slot (untold: real)" > 0.
Without it: both 0, the wide meter's `block pool A's pops N a frame, told true` with N > 0 outdoors, the picture right.
If the quads stay with the tell in, `VICTORY_LEDGER_WIDE_SLABS=hole` says whether anything in the slabs is left, and
`VICTORY_TOLD_CHECK=all` finds it wherever it is.

### Item 2: the told bookkeeping on the submitting thread

| change | where | r18c (ms a frame) | expected |
|---|---|---|---|
| The journal-fed pieces built once per change (a generation bumped when a block enters wc's retained set, a lock window's block opens or closes, a region registers; the classes' on bits and `bound` in the key), kept per thread, answered by halving; `ledger::outside` cuts every range into one vector (`split_each` on the stack, no per-range vectors, no walk of wc's bitmaps per range); `fed_meeting` (for `untracked`) from the same set | `told::with_fed`/`FedSet`, `ledger::outside`, `split_each` | 4.3-4.7 | 0.2-0.5 (the set is rebuilt at most once a drain when windows open or close, ~10 µs) |
| The feed's parts as a sorted vector merged in place, not a `BTreeMap` with a node per page | `told::feed` | 2.5-3.1 | 2.1-2.7 (the held parts are still noted again each drain, and wc's told-block askings stay: they are most of it) |
| The told copies' compare to the wide workers from `VICTORY_TOLD_WIDE_KB` (default 1024 = unchanged) | `Shadow::take_told` | 1.9-3.3 | unchanged by default; A/B `=256` |
| Meter | `ledger.rs` `told_cost_line` | — | — |

**Total expected: about -4.5 ms a frame of the submitting thread's work** (frame -2.5 to -5 ms at R3's pass-through).
**Gate:** `VICTORY_TOLD_FED_CHECK=1` computes every `outside` answer round 18c's way too and compares (line part
`... answers compared with round 18c's walk, D differed (0 expected)`; first 8 differences logged as warnings).

**Not done, and why:**
- **"Note held parts once (a noted-until stamp)".** The journal's stamp is an asking number compared with each copy's
  take stamp; a future stamp would make every refresh in the same drain take the page again (several takes per drain
  instead of one), and `stalelog`/`copy_freshness` rely on stamps not ahead of `now`. Doing it right means a held-set
  lookup inside `copy_freshness` (every refresh, all threads): not safe to do blind. The re-notes stay; their cost is now
  the journal's own per page.
- **Compare off the submitting thread.** It already is for the wide takes (8 a frame of ~2.5 MiB each, all over the
  1 MiB threshold) and the submitting thread does its 1/7 share of `wide_each`; what is left is `View::clean` per
  refresh and the pool's small takes. The lever is fewer bytes: the hold re-reads ALLOC-told ranges up to 6 times (22 MiB
  read as told a frame for ~3.8 MiB the ring told). Dropping the hold of a part a later AFTER tell (the flush helper)
  covers would cut that, but `told_src` deduplicates such AFTER tells inside the thread's last block: not changed blind.

**Line** (every 5 s, diagnostics): `told cost (round 19), the submitting thread, ms a frame over N frames: ledger::outside
and told::fed_outside (the askings' cut-outs) X, told::tick and feed Y, the drain's own rest Z, the ledger net N, the
copies' told path (View::clean, update_exact/update_wide, take_told) C, the told check K; in all T (round 18c measured
about 12 ...); ledger::outside called M times a frame there, the journal-fed set built B times ...`.

### Item 3: allocation churn (`VICTORY_ALLOC`, `copystat.rs`, diagnostics builds: the `#[global_allocator]` is there)

Static: the submitting thread's per-submission vectors grow by doubling and are dropped every submission (the drain's
`new/now/after/segment` and the wide ones, `jobs_of`, `detach`, the askings' range lists; round 18c's `fed_outside` made
two per range: gone now). Their sizes run 4 KiB to a few MiB: the process heap serves those from its back end
(`RtlpFindEntry`/`RtlpInsertFreeBlock` under `realloc`), shared with the runtime, the driver and THIN, and fragmenting
over a run (9 → 27 ms a frame).

- `VICTORY_ALLOC` unset: unchanged (the system's allocator, the process heap).
- `VICTORY_ALLOC=cache`: blocks of 4 KiB-4 MiB (alignment ≤ 16) in power-of-two classes; a block let go goes to the
  letting thread's cache (≤ 32 a class, ≤ 16 MiB a thread), handed out again from there; a `realloc` inside a class
  stays in place (a block's class is always its layout's: a `realloc` across classes moves). Smaller, larger and
  over-aligned blocks: as before.
- `VICTORY_ALLOC=private`: everything with alignment ≤ 16 from a private growable heap (`HeapCreate(0,0,0)`, LFH),
  not the process heap. `private+cache`: both.
- Read once at the first allocation (`GetEnvironmentVariableW`, no allocation); cannot change during a run (selectable
  at start, A/B across runs). Line with every memory line: `allocator (VICTORY_ALLOC, round 19): on as <mode>; since
  the last line, blocks ... handed out from a thread's cache H, made anew M, kept when let go K, given back G, reallocs
  kept in place P, moved V`.
- **Expected (cache):** the submitting thread's heap time 9-14 ms → ~4-7 ms in the scored minutes, and most of the
  drift gone (the blocks that fragment the back end are reused, not given back); THIN's heap waits fall too. Memory:
  up to 2× on each cached block's size (25 % on average) and ≤ 16 MiB parked per thread that frees big blocks.

### Runs for the lead (diag build)

Open-world save (Mandy), each 2+ minutes outdoors:
1. **The proof the check sees it:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1
   VICTORY_TOLD_WC_GAP=3 VICTORY_LEDGER_WIDE_SLOT_A=0`. Expect the quads; `told check (VICTORY_TOLD_CHECK=1, round 19)`
   stale ranges > 0, by class [slabs ...], samples naming `block pool A (filler 0x14374b700, round 19)`; `ledger net`
   "slabs, a block pool's slot (untold: real)" > 0; `ledger wide mode 1 ... block pool A's pops N a frame, told false`.
2. **The fix:** the same without `VICTORY_LEDGER_WIDE_SLOT_A=0`. Expect: `ledger wide: the flush helper, ... slot_a=true
   slot_a_told=true`, `ledger wide: on`; picture right; stale ranges 0; the net's block-pool class 0; the wide meter's
   told list `block pool A's slot fill (round 19) N (KiB)` with N > 0.
3. **The full gate:** run 2 with `VICTORY_TOLD_CHECK=all` (slow): `told: check on, every bound range ...`; stale 0;
   no `window` in "copies not compared".
4. **Cost:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_WC_GAP=3 VICTORY_ALLOC=cache` (+ once `VICTORY_TOLD_FED_CHECK=1`):
   `told cost (round 19)` (outside ≤ 0.5), `allocator (VICTORY_ALLOC, round 19): on as cache` with H ≫ M, the frame
   against r18c's, its drift over 10+ minutes; `... differed 0` with the fed check.
5. If the quads stay in run 2: run 2 with `VICTORY_LEDGER_WIDE_SLABS=hole` (`... slab regions are holes ...: on`).

Indoor save: runs 2 and 4 (block pool A's pops ~0 there; stale 0; the cost lines).

### Risks (blunt)

- **A new title patch** at 0x14374b765 (one call operand), tested natively (41 checks), not live. A shape mismatch
  leaves it out and turns wide off (fail closed).
- **Block pool A is my reading of the code**, not seen live: if its pops are 0 outdoors, the quads come from elsewhere
  (then runs 3 and 5 locate it). The E pool 0 samples of r18c are a classifier artefact by my analysis, fixed but not
  proven live.
- **The fed set** is exact only if every change to wc's retained/open bitmaps bumps the generation (done at the three
  writers) — `VICTORY_TOLD_FED_CHECK=1` proves it live. A reader on another thread may use the previous set for one
  call during a change, the same race round 18c had with the bits themselves.
- **`VICTORY_ALLOC=cache`** rounds blocks up to a power of two and parks freed blocks per thread: more memory; a thread
  that only frees big blocks fills its cache once. Not the default.
- **`VICTORY_TOLD_CHECK=all`** costs hundreds of ms a frame: timing changes, a timing-dependent bug may hide; it is the
  correctness gate only.
- Not built: noted-until holds, dropping holds under AFTER tells (item 2, reasons above).

### Build

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir
  E:/crash/victory-scarlett-5080/target/noback`: `Finished diag profile [optimized + debuginfo] target(s) in 1m 07s`
  (exe `E:\crash\victory-scarlett-5080\target\noback\diag\victory.exe`, 01:00 local).
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/noback`:
  `Finished release profile [optimized + debuginfo] target(s) in 11.38s`.
- Warnings of both: round 18c's exactly (sorted and diffed: `r19\w-diag19.txt` vs `w-diag18c.txt`, `w-rel19.txt` vs
  `w-rel18c.txt`). No build left running.
- Files touched: `ledger.rs` (install, net classes, `outside`/`split_each`, the cost meter), `ledger\wide.rs` (patterns
  12/13, `slot_a`, `slab_pool`/`slab_cut`, the slabs hole, meter), `ledger\check.rs` (`all`, the re-look, slab pieces),
  `ledger\told.rs` (`FedSet`, generations, the feed's parts), `shadow.rs` (`net_read`, `told_check(.., windows)`,
  `VICTORY_TOLD_WIDE_KB`), `copystat.rs` (`VICTORY_ALLOC`).

## Round 18

Built: the diag build and `cargo check --release` pass. Their warnings are round 17's exactly (diffed). **Not run.**
Scratchpad `C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r18\`:
- `gen_lock.py`: takes the lock stub's bytes from `told.rs`, checks its layout row and its pattern against the exe;
- `locktest.rs`: the native test, 22 checks pass;
- `stacks.py`: r15-native-probe's writer stacks, summed;
- build logs.

Files touched: `ledger\told.rs` (most of it), `ledger\wide.rs` (the discovery line), `ledger.rs` (two counters).
`watch.rs`, `shadow.rs`, `check.rs` and `host.rs` are unchanged.

### Item 1: the kept-pointer wc writers are lock windows, told after the fact

**What the probe's chains are** (`r15-native-probe`; the r17b misses by 16 MiB: 0x98b ×2305, 0x973 ×958, 0x994 ×950,
0x983 ×112):

| chain | function | buffer | window | verdict |
|---|---|---|---|---|
| `memcpy < 0x140b5c854 < 0x140d3ae4e < 0x1443c4591` (0x98b…) | 0x140b5c7b0 | buffer object `[0x14983c140]` | under the mutex 0x14983c168: lock (stack record `rsp+0x20`); memcpy(ptr, `[0x14983c148]`, `[0x14983c150]·64`): an array of 64-byte entries, copied whole; unlock | told at the unlock, µs after the bytes |
| `0x1416ef941 <`, `0x140292719 < … < 0x1416efabb`, `0x14326569a < 0x1416efabb`, 0x14503bdbe, 0x14326795e, 0x1406aaef9, 0x14536e1d5, 0x140292d38 (0x973…) | 0x1416ef290, a render-prep job (`< 0x14093cda1 < 0x1443c4591`) | A = `[0x14840dcc0]` (record `rsp+0x190`, its pointer kept in the global 0x1484063e8); B = `[0x148406368]` (record `rsp+0x150`, pointer kept in 0x1484063d8), records of 0x74 bytes counted by the word 0x14840d918 (the first a 0xffc00000 sentinel) | lock A 0x1416ef85a, lock B 0x1416ef8f1; B's first records written at once (0x1416ef941); the job tree 0x143261fd0 (called at 0x1416efab6, same thread) writes A and B through the kept globals (13 functions read 0x1484063d8); unlock B 0x1416f0421, A 0x1416f04af. Seven more lock-memcpy-unlock pairs on `rsp+0x40` | told at the unlocks; the window is the job's length |
| `memcpy < 0x14550d130 < 0x1443c4591` (0x983…) | 0x14550c7c0 | two locks | lock 0x14550c8d4 … unlock 0x14550d087; lock 0x14550d0f3, memcpy 0x14550d12b, unlock 0x14550d133 | told at the unlocks |
| `memmove < 0x14501eaf7 < 0x140164479 < 0x140063e78 < 0x144eaa05a` (0x994…) | 0x14501ea20, a begin-frame | `[0x14ab1a5c0]` into the **global** record 0x14ab1a688, `[0x14ab1a5b8]` into 0x14ab1a6c8 | memset 0x1770 bytes of 0xff into the first; 0x80 entries of 0x5c0 bytes into the second; kept open all frame; unlocked by the frame end 0x14527ace0 (both via the unlock thunk, then their pointers zeroed) | **a frame-long window, as the palette's** |

- So none of these is a write with no tell. Each is a lock window, and its unlock (hooked since round 13) tells
  `[ptr, bytes)` after the bytes. They were "found" because a drain on another thread asked mid-window. The asker was
  most often the once-a-frame net, which asks blocks told in the last 64 drains, so it includes the instance told three
  frames ago. That made the find a "miss: told once, longer ago than the hold" (every r17b miss is that kind), which put
  the block in the retained set forever.
- Only the frame-long windows (0x14501ea20's two, the palette) have submissions inside them that read them. Their
  blocks really must be asked at those submissions.

**Built: lock windows** (`VICTORY_TOLD_WC_LOCKS`, default 1 with wc `2`; `told.rs` `lock_told`, `locks_rebuild`):
- **The hook.** The generic lock 0x145121550 is hooked at its entry. Its only caller is the thunk 0x144db7900, which has
  92 callers; every chain above goes through it.
  - Its prologue is Bink's byte for byte (`push rsi; push rdi; push rbx; sub rsp,0x20`). So the stub is
    `entry_stub(framed)` with `BINK_PROLOGUE`, at 0x700 of the told stubs' page, words 12/13, unwind at 0x818/0xa30.
  - Pattern: 50 bytes, 1 hit. Its 7 bytes are checked by `gen_lock.py`.
  - `lock_told(rcx = buffer, rdx = record)` puts the record into a 512-slot table (8 probes). `unlock_told` takes it out
    after its tell.
- **Each drain** (wc `2`, before anything is asked) reads each open record's +0 (pointer) and +0x18 (bytes):
  - directly for globals in the image, by `ReadProcessMemory` for stack records;
  - windows over wc set their blocks in `OPEN`;
  - blocks open at the drain before and not now are asked once by this drain (cause "lock windows closed"), then
    cleared.
- **A find in an open window** (or in that close asking) is no miss. It is counted, not retained.
- **Fail safe:**
  - A record not re-locked or unlocked for 4 frames is forgotten. If its window over wc was the same at two drains and
    is ≤ 16 MiB, its blocks join the retained set (reason "lock windows held").
  - A full table leaves the lock untracked, so finds there are retained as before.
  - Windows of the inner lock 0x145121690's 24 direct callers (Bink's planes among them) are not tracked, and their
    finds are retained.
- **Why reading the record at the drain is in time.** The title writes into a window after its lock returns, so after
  the inner lock filled the record. It writes before its submit call, and our drain comes after that call. So the drain
  that serves a submission reading the window sees the window open.
- The palette's window (record 0x147be0330, locked at the frame's start through the generic lock) is now tracked too.
  `VICTORY_TOLD_WC_SEED=0` drops the seed when either the palette filler's memcpys or the lock windows are hooked. The
  seed stays on by default.
- Native test (`r18\locktest.rs`, 22 checks), all at the stub's real place and words:
  - the told side gets rcx/rdx/r8/r9 with rsp%16 = 8;
  - the rest gets rax/rcx/rdx/r8-r11 and xmm0-5 as passed, its rsp below the replayed pushes and sub;
  - a second call works;
  - `RtlVirtualUnwind` from inside the Rust side reaches the stub after its call and then the caller;
  - a hand unwind works at 5 points of the stub's own frame, at each of the 5 replay boundaries, and at its `ret`.
- Lines:
  - `told: wc lock windows on (VICTORY_TOLD_WC_LOCKS=1, round 18) ...`, or `... off (VICTORY_TOLD_WC_LOCKS=0 ...)`;
  - the entry-hook line `hook="generic lock 0x145121550" ... hooked=true`;
  - every 5 s `told wc (round 18), per frame: ... locks entered, closed by the unlock hook, open at a drain N windows
    over wc (M blocks), records forgotten ... and locks not tracked ..., P pages found written in an open or closing
    window (not retained ...), blocks of closed windows asked by the drains, records read a drain; retained blocks from
    lock windows held over 4 frames K`.

### Item 2: the retained set asked by the submissions that read it, not by every drain

**Built:** `VICTORY_TOLD_WC_RETAINED=bound`, the default (`drain` gives round 16's behaviour).
- **Where the change is.** `told::fed_meeting` and `told::fed_outside` (behind `ledger::untracked` and
  `ledger::outside`) now cut the retained blocks and the open-window blocks out of wc's journal-fed pieces
  (`fed_run`, `binder_next`: word-wise bit scans).
- **What that does.** Every reader asks the kernel about the ones it reads, exactly as the old path asks any memory:
  - each submission's one asking of the spans its draws refresh (`watch::ask_once`: `ask_ahead` joins within 8 MiB and
    halves a refused run);
  - each texture refresh's `watch::writes`.
- **The drains ask none of them.** Their told blocks are left to the readers too. The net no longer lists them.
- **This is "at most once per drain, only if bound since".** A block no submission binds is asked by nobody, and the
  kernel keeps its written bits until someone asks.
- **"Ask the told pages, not whole blocks": not done.** An asking costs ~7 µs whatever its length, so splitting a run
  into exact 4 KiB pieces adds askings. The MiB asked falls by itself: the retained set leaves the drains.
- **Fail safe, extended.** A miss in wc found by a reader's asking (cause "readers", wc on) now joins the retained set
  too, unless it is in an open window. A joined `ask_ahead` resets fed wc memory between two retained blocks. Before,
  only the told code's own askings could retain, so such a find would have been lost to the drain for good. A class
  turning on asks under its own cause and never retains.
- Line once at wc on: `told: wc retained set asked by the submissions that bind it (VICTORY_TOLD_WC_RETAINED=bound,
  round 18) ...`, or `... at every drain (VICTORY_TOLD_WC_RETAINED=drain, round 16)`.

**Expected, per frame, from r17b's numbers** (a fresh run's retained set should be ~120, the palette seed, plus few):

| wc askings by cause | r17b | round 18 (estimate) |
|---|---|---|
| told blocks at the drains (incl. the retained set's 8074 block-askings, ~504 MiB) | 844 / 562 MiB | ~250-350 / ~60 MiB (the ~935 non-retained told blocks, gap 3) |
| lock windows closed | — | ~20-50 / ~5 MiB |
| readers (retained + open blocks bound, joined into each submission's asking) | (in the 235 "other") | ~20-70 / ~40-150 MiB |
| net + sweep | 61 / 104 + 32 MiB | ~45 / ~80 + 32 MiB |
| **total** | **1140 / 700 MiB** | **~350-500 / ~220-330 MiB** |

At ~7 µs an asking, that is about 4-5 ms a frame less on the submitting thread. "Outside the nets" for wc is the
readers' share only. It goes to 0 when the palette and 0x14501ea20's two buffers are told at write.

### Item 3: own's 186 askings are its net, refused at the upload arenas' borders

- **Who asks.** With `TOLD_OWN=1` nothing but the told net asks own's memory. Once a frame it asks the blocks told in
  the last 64 drains, in runs joined across 16 blocks.
- **Why so many askings.**
  - The upload arenas are 29 regions of 4 MiB, side by side, each its own allocation.
  - A run that reaches from one into the next is refused whole and then asked block by block: ~5 refused runs a frame,
    ~175 one-block askings. That is 186 askings for 24 MiB, ~2 blocks an asking.
  - The discovery line hid this: it took the net's runs (wc's and own's) off wc's count and gave own no split.
- **Fixed:**
  - the net's runs are cut where a registered region ends (`each_run_cut`): own's askings should fall to about 10-20 a
    frame, its 24 MiB unchanged, all of it net;
  - `VICTORY_TOLD_OWN_NET=0` (default 1) leaves own out of the net (line `told: own net off ...`), which takes own to 0.
    This is safe on the evidence: own's verify has found no miss since round 13 (r17b: 0 of 51.4 pages a frame), and
    its upload blocks are told at hand-out and again after their bytes at their list's submission. Run it with the
    check before making it a default.

### Item 4: the cached GPU memory (0x22004)

- **Who makes it.** 0x141e1cf60 is the engine's GPU heap set-up. It makes 9 heap kinds, sized from a static table
  (0x146186250, or 0x1461862a0 for the other console):
  | kind | size | protection | address |
  |---|---|---|---|
  | **0** | 1162 MiB | `XMemVirtualAlloc(…, MEM_RESERVE\|COMMIT\|LARGE, 0x183, 0x22004)` | **0x900000000** |
  | 2 | 1277 MiB | 0x2404 | the wc arena 0x948a00000, right after kind 0 |
  | **4** | 194 MiB | 0x22004 | **0x998800000**, right after the wc arena |
  | 5-8 | 258 / 568 / 4722 / 391 MiB | — | not allocated here |

  Each heap becomes a general sub-allocator (vtable 0x146188a00, set up by 0x141d14170 / 0x141cff250), stored in a table
  at 0x148ad45b8 + 8·kind. That table is only ever reached by index.
- **What lives there is not known statically.** The users pick a heap by its kind at run time. Whether draws read it
  from the CPU side is not answerable from the code read so far.
- **Built: the facts to decide it.** Every class in the discovery line now also says how many 4 KiB pages its askings
  found written (`W_FOUND`, from `ledger::kernel_found`).
  - If the cached class's askings find ~0 pages, nothing on the CPU writes there. Its ~20 askings / 50 MiB a frame are
    then pure overhead, and the tell is "none needed": exempt it as GPU-only memory (no asking; our own copy-backs
    noted), as `pagekinds` does with `VICTORY_GPU_ONLY`.
  - If they find pages, `VICTORY_ASK_CENSUS=1` names the allocations. The tell is then the heap's allocate and its
    fill, as for the pool.
  - Not built.

### Item 5: the discovery line

`discovery left (VICTORY_NATIVE_UPLOADS=1, round 18), per frame with the told modes on: GOAL 0 outside the nets: now A
kernel askings (B MiB) and F guard faults / R blocks made read-only outside the nets [wc …, own …, cached GPU memory …,
…: per class askings / faults]; D/E holes (the old path by design) H faults; asked because told T (… MiB); the nets N (…
MiB); pool: …; …; wc: … kernel askings / … MiB asked / … 4 KiB pages found written / … (askings by cause: readers (the
old path …) x (… MiB), told blocks at the drains …, the retained set and open lock windows at every drain …, lock windows
closed since the drain before …, the net …, the sweep …, a class turned on …); own: … (by cause …); …`.

- **How a cause is known.** `told::ASK_CAUSE`, a thread-local, is set around each of the told code's askings.
  Everything else counts as "readers". `ledger::asked_kernel` counts by class and cause (`wide::count_cause`).
- **What "outside the nets" means:** the readers' askings and the drain-mode retained askings. "Told" is the told blocks,
  the closed windows and a class turning on. "The nets" is the net and the sweep.
- The bracket says per class what is left, or `none: goal met`.

### Runs for the lead (diag build)

1. **The gate:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1 VICTORY_TOLD_WC_GAP=3`, 2+
   minutes with a scene load. Look for:
   - `told: an entry hook ... hook="generic lock 0x145121550" ... hooked=true` and `told: wc lock windows on`;
   - `told: wc retained set asked by the submissions that bind it (VICTORY_TOLD_WC_RETAINED=bound, round 18)`;
   - `told check (... round 17b) ... stale ranges 0` in every window;
   - `told wc (round 18)`: locks entered > 0, windows open at a drain > 0, "pages found written in an open or closing
     window" > 0 (the old false finds), "records read a drain" small (tens at most), table full 0;
   - `told wc (... round 16)`: the retained set's "from askings that found writes with no tell" far below r17b's 356;
   - `discovery left (... round 18)`: the GOAL bracket, wc's split by cause, and cached GPU memory's pages found;
   - NPCs and the player whole.
2. **The palette by its window alone, own's net off:** run 1 plus `VICTORY_TOLD_WC_SEED=0 VICTORY_TOLD_OWN_NET=0`. Look
   for `told: wc palette seed off ... lock_windows=true`, `told: own net off`, own 0 askings, stale ranges 0 (wc and
   own), and the player whole.
3. **Cost A/B, if wanted:** run 1 with `VICTORY_TOLD_WC_RETAINED=drain`. This is round 16's asking with the windows on.
   Compare the frame time and wc's askings.
4. **Naming the cached GPU memory**, only if run 1 shows pages found there: `VICTORY_NATIVE_UPLOADS=1
   VICTORY_ASK_CENSUS=1`.

### Risks (blunt)

- **A new title patch** at 0x145121550. It is tested natively, not live. A pattern miss leaves it out and wc runs as in
  17b (finds retained). It runs on every generic lock (its count is in the line). The cost is one stub and a table probe,
  ~50-100 ns a lock.
- **`bound` puts the retained and open blocks on the old path.** That is correct as the old path is. But `ask_ahead`'s
  8 MiB joins now reset journal-fed wc memory between them. What they find is noted, and a miss there is retained, so the
  retained set may grow faster. At its cap (4096) wc fails closed (off), never wrong.
- **A copy range spanning a retained block and the section window** is asked whole and refused, then guarded, as the old
  path does. A refusal there turns that copy to whole refreshes (cost).
- **Records are read across threads.** A stale stack record only opens more blocks, which costs and is never wrong. The
  timing argument (window writes come before the submit call, which comes before the drain) is from the title's
  structure, not proven for every caller. The check gates it.
- **Windows of the inner lock's direct callers are not tracked.** Their finds are retained, as in 17b.
- **The retained set never shrinks.** A leaked lock whose garbage record stays stable for 4 frames can add ≤ 16 MiB.
- **The estimates above are from r17b's counters and the code, not measured.**

### 18b (after `r18-native-check`)

Built: both builds pass, warnings round 17's exactly. **Not run.** Backups `*.bak-r18` beside `ledger.rs`,
`ledger\told.rs`, `ledger\wide.rs`, `ledger\check.rs` (check.rs unchanged). `locktest` still passes its 22 checks.

r18 live: picture right, `stale ranges 0` in 51 of 52 windows. wc 552 askings / 370 MiB a frame: the net 291 / 77 MiB,
told blocks 174 / 40, readers 87 / 221, sweep 1 / 32. Own 6.3. Cached GPU 21.5.

**1. The lock hook never went in** (`hits=0`).
- **Why.** Its pattern spelled out `mov r8, gs:[0x58]` (`65 4C 8B 04 25 58 00 00 00`). The loader rewrites every
  TLS-array load of the image as `call thunk; nop4` before we scan (`victory-loader` `tls.rs`, 53,246 sites). So the
  pattern hit the file once and the loaded image never. `gen_lock.py` had checked the file only.
- **Fixed.** The 9 bytes are wildcards now; the pattern (40 bytes) stops before the second TLS load.
- **New test, `fault-sites\tools\ledger_patterns.py`** (Python on the real exe):
  - it takes every pattern literal of victory-gpu's sources and scans the exe's executable sections twice, as the file
    has them and with the loader's TLS rewrite applied byte for byte;
  - each pattern must hit once in both, with no concrete byte on a rewritten call's rel32;
  - it exits 1 on any failure;
  - now: **21 of 21 pass**. On r18's `told.rs` it fails the lock pattern: file 1 hit, loaded 0.

**2. The wc net: 291 askings for 77 MiB were refusals.**
- **The cause.**
  - The net asked 58.7 runs a frame.
  - About 3 a frame were refused and asked again block by block, ~230 askings (`askings refused: runs 240` a line,
    "blocks alone 0").
  - r17b had the same; it was hidden in "other".
  - The arena's pieces are single allocations by `wc_arena.rs`, so something inside them splits a run. Not named
    statically.
- **Fixed (`ask_halving`, `WC_CUTS`):**
  - a refused run is asked again by halves; where both halves answer, the border is learned;
  - every later run (drains, net, sweep, own's net) is cut there first;
  - the first 16 borders are logged with `VirtualQuery` of both sides (allocation, region, state, protect, type), which
    names the cause;
  - a block refused alone still fails wc closed.
- **The net joined down to a few askings.**
  - After the 16-block joins, runs are joined across their smallest gaps, never across a piece's end or a learned
    border.
  - It stops at `VICTORY_TOLD_NET_RUNS` (default 16) runs, or when the blocks added would pass `VICTORY_TOLD_NET_EXTRA`
    × its own (default 1.0).
  - Each asking is a superset of what it joined, so the net catches all it did and more. Finds in the joined gaps are
    judged and retained as the sweep's.
- **Expected:** the net at ≤ 16 askings a frame (+ any new border's halving once), ≤ ~150 MiB. wc ~280 askings a frame
  in all.
- Line `told wc (round 18)` adds `(round 18b) askings refused N ..., askings asking them again by halves M, borders
  learned K (in all L ...), the wc net's runs joined away J a frame`. Also the `told: a border learned (round 18b)` lines.

**3. The pool difference** (`0x1d0ffd80+0x9`, `0x1d0ffda0+0x9`): **a real untold CPU write, not GPU counts.**
- **Where.** Copy #1 is the 174 MiB graphics buffer.
- **Why not GPU counts.** Under `VICTORY_GRAPHICS_NO_BACK=1` its shader writes stay on the card (`shadow.rs`, the
  170-180 MiB rule):
  - no pending range;
  - no copy-back into title memory;
  - no change to the copy's CPU side.

  So a GPU write leaves the title's bytes and the copy's equal, and cannot make this difference.
- **What it is.** The title's bytes were unchanged 8 drains later, while the copy still differed, and the block's last
  tell was 14 drains old (past the hold of 6).
  - Something on the CPU wrote the first 9 bytes of two 32-byte indirect-argument records of a pool C allocation after
    its tell's hold, once, at the first big gameplay frame.
  - The ledger net would deliver it late.
- **The check is right to count it. Not changed.**
- **To name the writer:** a short run with `VICTORY_LEDGER=verify` over the scene load (pool verify guards pool C, and
  its fault writers are recorded).

**4. Cached GPU memory: not GPU-only by this count.** r18 says 21.5 askings, 49.2 MiB and **430 pages of 4 KiB found
written a frame** there. So it cannot be exempted yet.
- **What may write it.** Our own landings write title memory too, 9126 pages a frame, 361 pieces of them through the
  title's addresses, which the kernel sees.
- **Built:** per class, the pages our own writers wrote (`W_OURS`, at `ledger::ours`, the `pagekinds::ours`
  chokepoint). The line now reads `... found written (round 18b: our own writers wrote X pages there) ...`.
- **How to read it:** if X ≥ the found pages, the title's CPU does not write the 0x22004 heaps. Exempt them as GPU-only
  with our writes noted. If not, `VICTORY_ASK_CENSUS=1` names the allocations.

**Runs:**
1. `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1 VICTORY_TOLD_WC_GAP=3`. Look for:
   - `hook="generic lock 0x145121550" ... hooked=true` and `told: wc lock windows on`;
   - `told wc (round 18)`: locks entered > 0, windows open > 0, finds in open windows > 0, table full 0, borders learned
     (and the `told: a border learned` lines);
   - discovery: wc's net ≤ 16 askings, cached GPU memory's "our own writers wrote";
   - `stale ranges 0`.
2. The same plus `VICTORY_TOLD_WC_SEED=0 VICTORY_TOLD_OWN_NET=0`.
3. `VICTORY_LEDGER=verify` (with the check off) over the scene load, for item 3's writer.

### 18c (after `r18b-native-check`: wc failed closed at 03:56:21)

Built: both builds pass, warnings round 17's exactly; `ledger_patterns.py` 21 of 21. **Not run.** Backup
`told.rs.bak-r18b`.

**What 0x960710000 is.** The arena is 0x948a00000 + 1277 MiB. 0x960710000 is its offset 0x17d10000, where
`VICTORY_WC_ARENA_WINDOW=0x17d10000,0x3220000` puts the shared section (`wc_arena: ... shared_base=0x960710000
shared_bytes=52559872`). That is a `MapViewOfFile3` view of a section: it has no write-watch, and the guards handle it.
`wc_pieces()` leaves it out, but it lies in the wc **region**.

**Why wc failed.**
- **How window blocks reach the net.** Tells over the window set wc bits, and lock windows over it close. Those blocks
  enter the drain's `told_blocks`, which feed the net. The drain's own askings drop them (pieces only), but the net put
  every block outside the pieces into `other`, the non-wc path.
- **Up to round 18:** that path asked them block by block and ignored refusals. That is r18's ~230 refused askings a
  frame of the net's 291, and its "refused runs".
- **In 18b:** the path used `ask_halving`. That called a refused block "wc" by its region and failed the mode closed.
- **Not the cause:** the 16-run join and the learned borders. Both stay inside pieces; no border was ever learned.

**Fixed:**
1. **Nothing outside write-watched memory is asked.**
   - The net drops wc-region blocks outside the pieces.
   - The non-wc net asks only blocks of registered own regions.
   - `ask_wc_runs` clips every run, joined or not, to the pieces before asking.
2. **A block refused alone fails wc closed only inside a wc piece.** Elsewhere it is counted in the round-18 line as
   `blocks refused alone outside wc's write-watched pieces N`, where 0 is expected.
3. **Every such refusal is logged**, the first 8: `told: the kernel refused an asking of one block (round 18c) ...
   watched=… system="allocation … (protect …) region …+… state … protect … type …"`. The fail-closed warning carries the
   same `system=`.
4. **The 16-ask net cap stays.** It was not the cause. Expected: the net at ≤ 16 askings a frame with no refusals, and
   wc ~200-280 askings a frame in all.

**Run:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1 VICTORY_TOLD_WC_GAP=3`. Look for:
- no `told: off ... class="wc" failed=true`;
- the `told wc` lines' `on now true` and `blocks alone 0`;
- round 18c's refused-outside count 0;
- wc's net ≤ 16 askings;
- `stale ranges 0`.

## Round 17

Built: the diag build and `cargo check --release` pass; their warnings are exactly round 16's (diffed). **Not run.**
Scratchpad `C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r17\`:
`gen_slot.py` (takes the slot stub's bytes, fixups and unwind codes from `wide.rs`/`ledger.rs`), `slottest.rs` (native
test, 38 checks), `disc.py` (averages a log's `discovery left` lines), `pat.py` (pattern uniqueness on the exe).

### Item 1: the check's D/E and pool differences

**Where they are.** Every D/E sample of both r16 runs lies in a slab region, but a handful:
- `r16-native-check`: E's slab region is 0x28bd0080..0x2974c200 (`ledger wide: tracked ranges`). Samples 0x28bd0300+0x2,
  0x28ea0308+0x4, 0x28dab500+0x4, 0x28e44a9c+0xa8c: all inside.
- `r16-wc2-check`: E's slab region 0x30e90080..0x31a0c200, D's 48-byte slab 0x2af10000..0x2affa600. 0x3106f6c0, 0x30e92260,
  0x2af2c3e0, 0x3143a7cc: inside. Outside: 0x2f9f3350+0x6ceb, 0x2fa147a0+0x5a0 (E proper), the pool's runs.
- "last tell never / not a told class" on every one was the check's own blind spot: D/E and the pool are ledger classes,
  whose tells `told::check_class` never sees. Not evidence of anything.

**What writes there** (round 6's `wide-verify` run, the only one with D/E writers named; summed over the run):

| writer | where | what | verdict |
|---|---|---|---|
| +0x5244e6d ×11954, +0x5244f39 ×2275 | slabs | 0x145244d50: a freed slot's 17-bit free link into its first dword, after clearing its in-use byte | **artefact** (bookkeeping, dead to the GPU: the pop reads it back) |
| +0x4ea5b89 ×390 slabs, ×50 E | slabs, E | **0x144ea5b80**: a block pool's free push, `[blk] = [pool+0x30]` (8 bytes), under the pool's lock; ~33 callers, e.g. the deferred free 0x1403d0e50 | **artefact** (dead). Its low dword is the "4-byte E write": high dwords of two links into one buffer are equal |
| +0x37476fe/70f/714/719/735/78c ×~300 | slabs | **0x143747670**: per dirty item, frees the old slot, pops a fresh one from the slab block pool `[0x148f05d20]` (0x14204e710, its only call 0x1437476d6), then fills it with 0x12c bytes (three 0x64-byte records) of inline `vmovups`; the index (`slot·3`) goes where the GPU's lookup finds it | **REAL, untold**. On the console only the frame-end CLWB of the whole slab region (0x142678298, which H1 filters) flushes it. **Hooked now** (below) |
| +0x4e4b780 (late) | E | the list writer 0x144e4b690 | told since round 8 |

- So the "slabs (free links)" 62 KB a window of the net was a mix: dead links, and live slots 0x143747670 had filled.
  The net told them all, which repaired the real ones a walk late (likely why nothing showed in the picture; not proven).
- **The E write at 0x31d91330+0x4** lies in E's tail past the slab region (0x31a0c200..0x31e10000). Its shape (the low
  dword of an aligned qword, like 0x280e85b0+0x4, 0x281461b0+0x4 in native-check, none in a ring allocation kept) is a
  0x144ea5b80 link. Most likely an artefact; the new classifier says so per find ("a free-list link by its shape").
- **The rest is in flight, by the code.** `VICTORY_ASYNC_SUBMIT=1`: the drain and the check run on our thread after the
  title's submit call. D/E's and the pool's tells come after the write on the writer's own thread (flush helper, memcpy,
  list writer, index builder) or at the allocation, just before its fill, with the hold. A write the title finished
  before its submit was told before our drain, and the refreshes took it. A difference after the refreshes is then a
  write finished after them: a ring or pool block filled for a later list, inside a bound range wider than what the draws
  read (a whole slab pool bound as one table view, a ring). Not a stale read, if a later drain takes it. The r16 logs do not
  say per range which it was; the new check does (re-look).
- **Not the old path, not a hole:** holes are not exempt, so `class_at` called them "old path", and no sample was one.
- GPU-written: excluded by the pending and landed tests (630-5356 runs a window "a pending shader write").

**The check, round 17** (`ledger\check.rs`, diag builds; `VICTORY_TOLD_CHECK=1`):
- **Dead bytes** (`ledger::dead_bytes`, also the net's classes): a pool page's trailer; in the 24 E slab pools and D's
  48-byte slab, any byte of a slot whose own in-use byte (`[pool+0]`, a byte per slot) is 0 (exact); in the slab block
  pool, the first qword of a slot whose value is 0 or an address in the buffer; elsewhere in D/E, one aligned qword of
  that shape ("by its shape": a heuristic, counted apart). The pool tables come from the exe by their bytes (0x144f3f960's
  `lea r14` gives 0x148f23600; 0x14204e710's operand gives 0x148f05d20).
- **Told classes** (wc, own, views) count at once, as in round 16 (their late tells are stale binds).
- **Ledger classes** (pool, D, E, slabs, D/E holes, old path) are **looked at again** `hold() + 2` submissions later,
  through the buffer table by copy id (`shadow::net_compare`, so a copy let go of is not read). Nothing different with
  nothing to take then: **in flight** (counted by class, not stale). Still different: **stale**, counted, sampled with the
  title bytes' digest (changed since or not), its block's last tell in segments (and whether told since), its ring
  allocation, its slab pool, slot, offset and in-use byte.
- The check's clock is its own (one a submission), so the control run without the ledger works too.
- `VICTORY_LEDGER_ALLOC_SITES=1`: the samples (check and net) now always say something: `allocated by title 0x... (entry
  N, M frames ago, at+len)` or `in no ring allocation kept (K kept)`. Round 16 printed nothing when none held the address
  (the slabs and E's tail are no ring allocations), which read as "off".
- Line: `told check (VICTORY_TOLD_CHECK=1, round 17) ...: stale ranges N (0 is the goal; ...: the told classes' at once, the
  ledger classes' still different K drains after the check with nothing to take; of them told and not taken, the title's
  bytes changed since, their block told since): by class [...] ...; not counted: in flight at the check (...) X of Y
  queued (by class [...]), still waiting, dropped; the title's bookkeeping in dead bytes [why n, ...]; ...; first: ...`.
  On line: `told: check on (VICTORY_TOLD_CHECK=1, round 17) ... relook_after_drains=K`.

**The hook for 0x143747670** (`wide.rs` `slot`, `slot_stub`; `ledger.rs` install):
- Found by bytes: pattern 10 (0x14204e710, unique), its pool global at +0x15; its calls must be exactly one, followed by
  `test rax,rax; jz` and, 9 bytes on, `mov ecx,[rdi]; test ecx,ecx; js` (0x1437476db), or it is left out.
- The call's rel32 goes to `SLOT_AT` 0x710 of the ledger's stub page (`redirect_call`: one aligned 16-byte chunk). The
  stub: `sub rsp,0x28; call [slot_fn]; mov [rsp+0x20],rax; mov rcx,rax; call [slotted]; mov rax,[rsp+0x20]; add
  rsp,0x28; ret`, unwind `UWOP_ALLOC_SMALL 0x28`.
- `victory_ledger_slot(rax)` tells `[rax, +elem)` (`[[0x148f05d20]+0x28]` if 0x12c..0x1000, else 0x12c) as an allocation
  (`ALLOC`, held like the ring's: the stores follow in the same function, before the index reaches anything).
- **Fail closed:** `VICTORY_LEDGER_WIDE=1` now needs it (`hooks_in(... && slot ...)`); without it wide stays off with the
  existing warning.
- Native test `slottest.rs`: 38 checks pass (rax kept for non-zero and zero, rcx passed through, the out index written,
  both callees entered with rsp%16 = 8 on the same frame, rsi/rdi/r12-r15 kept, an unwind from inside the Rust callee
  through the stub to its caller, by hand at every instruction).
- Lines: `ledger wide: found by their bytes (... slot_call=+0x37476d6 slot_pool=+0x8f05d20 e_pools=+0x8f23600)`; `ledger
  wide: ... (round 17) the slab block pool's pop call hooked ... slot=true`; the wide meter's told list gains `the slab
  slot fill (round 17) N (KiB)`.

### Item 2: wc as a told class (analysed, not built)

- The palette filler's two copies are **IAT memcpy calls** (thunk 0x145f40560 = `jmp [memcpy]`) at 0x14429aa85 (dst
  `[rbx+0x158] + 16·[[rbx+0x150]+0xc]`, src `[rbx+0x80]`, len r14) and 0x14429aabc (the second block, 8-aligned on). The
  ledger's copy stubs see them, but tell only `[C base, E end)`.
- Round 18 build, in order: (1) both calls redirected to a call-through stub (as `slot_stub`, keeping rcx/rdx/r8 for the
  real memcpy, telling `(rcx, r8)` after); (2) a wc tell kind "exact, after its bytes" that wc `2` notes from the tell
  (the journal-fed path) instead of asking the kernel; (3) a switch to drop the palette seed, used only after `told check`
  reads wc 0 with it off. The note at told.rs:774 says the palette is written by "0x144299dd0's memcpy and others": the
  others must be named first (the probe's stacks), or the seed stays.
- 0x1416ef290 (lock +0x661, unlock +0x1191, job tree 0x143261fd0/0x140292719 writing between) and 0x140b5c7b0 (lock,
  memcpy, unlock) need their writers' RE; not done. The retained set stays the fail-safe.

### Item 3: discovery still on the submitting thread (r16-native-check, second half, per frame)

| class | kernel askings | MiB asked | guard faults | blocks read-only |
|---|---|---|---|---|
| **wc** (told blocks 1000.1 / 522.3 MiB, net 60.4 / 103.0, outside these 222.3: the retained set and the sweep) | **1282.8** | **658.1** | 0 | 0 |
| own (`TOLD_OWN=1`) | 194.7 | 25.2 | 0 | 0 |
| title GPU memory, cached (0x900000000+1162 MiB, 0x998800000+194 MiB) | 19.9 | 52.2 | 0 | 0 |
| elsewhere | 0.4 | 0.0 | 0 | 0 |
| D/E holes (old path by design) | 0 | 0 | 5.8 | 1.7 |
| pool, D/E, descriptors, views | 0 | 0 | 0 | 0 |

- The 283 a frame of `per-draw-cost.md` was the r14 build. Round 16's reverts (no join gap, every run noted at once,
  runs cut at allocations) took wc's told-block askings from ~220 to ~1000 a frame: at ~7 us an asking, about 7 ms a
  frame. That is the biggest discovery left, and the slowdown round 16 bought.
- Built: `VICTORY_TOLD_WC_GAP=<blocks>` (default 0, as round 16; at most 16). Since round 16 `ask_wc` joins only inside
  one piece of `wc_pieces()`, so a gap can no longer be refused whole. Line once: `told: wc told blocks asked in runs joined
  across up to this many blocks, inside one allocation (VICTORY_TOLD_WC_GAP, round 17) gap=N`.
- The real tell for wc is item 2.
- Cached GPU memory: writers **not named**. The exe's `mov r9d, 0x2004` users are 0x140cbf8a0 (the graphics buffer's
  layout init) and 0x141caff30 (twice); neither is shown to allocate at 0x900000000. Needed: `VICTORY_NATIVE_UPLOADS=1
  VICTORY_ASK_CENSUS=1` (its "other private" lines name the asked allocations by size and caller). The hook is then the
  allocator's return plus its fill's tell, as for the pool; not built.
- own's 195 askings a frame: not looked at this round.

### Item 4: the ledger net's cost

- **Not a regression of round 15/16.** It grows with run time in every run since round 14, with bytes compared (1.06 MiB
  a frame), copies (1.0 a drain) and the table (~4000 entries, ~105 long) flat: r14-native-ab 48 -> 340 us a drain,
  r15-native-probe 57 -> 324, r16-native-check 52 -> 235. Round 14's 0.147 ms was the start of a run with the pool alone
  (0.1 MiB a frame).
- Cause, from the code: each `net_compare` took two 64 KiB vectors from the process heap (and the candidates' partition
  two more vectors a drain). The r14 sampler put ~5 ms a frame of the submitting thread in the heap (`RtlpFindEntry`),
  which slows as the heap fragments over a run.
- Fixed: the buffers are kept per thread (`shadow::NET_SCRATCH`), the candidates taken out in place; the check keeps its
  buffers too. The net line adds `round 17: of it the candidates looked at again X us a drain, the compare buffers kept
  per thread`.
- Expected: flat at the start-of-run figure, about 50 us a drain, ~0.85 ms a frame at 1 MiB a frame. **Under 0.3 ms a
  frame needs `VICTORY_LEDGER_NET_KB=256`** (the walk of D/E and the pool then takes ~12 s instead of ~3 s). The default is
  unchanged.

### Runs for the lead (diag build)

1. **Umbrella with the gate:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1`, 2+ minutes of
   gameplay. Look for:
   - `ledger wide: ... slot=true` and `ledger wide: on (VICTORY_LEDGER_WIDE=1)` (wide fails closed without the hook);
   - the wide meter's `the slab slot fill (round 17) N` > 0;
   - `told check (VICTORY_TOLD_CHECK=1, round 17) ...: stale ranges 0`, with `in flight ... X of Y queued` and `dead bytes
     [a freed slab slot ..., a pool page's trailer ...]` carrying what round 16 counted. Any stale range: send the line;
     its samples name slab slot, block history and ring allocation;
   - `ledger net (...)`: `us a drain` flat over the run; finds in "slabs, a live slot (untold: real)" 0;
   - NPCs and player whole.
2. **wc gap:** run 1 plus `VICTORY_TOLD_WC_GAP=3`. Compare `discovery left ... wc: N kernel askings` (expect ~1000 -> ~300
   told-block askings) and frame time; `told check` must stay 0 for wc.
3. **Net under 0.3 ms:** run 1 plus `VICTORY_LEDGER_NET_KB=256`.
4. **Naming the cached GPU memory:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_ASK_CENSUS=1`.

### Risks (blunt)

- **New patch in title code** (one call operand at 0x1437476d6), tested natively, not live. A wrong pattern match leaves
  it out and turns wide off (fail closed), which also turns D/E back to the old path's cost.
- The slot tell is at allocation with the hold. A slot filled more than `hold()` drains after its pop would be lost; the
  filler stores at once, so it is not expected. The check's re-look would count it stale.
- `dead_bytes` reads the title's pool tables. For an address in the slab region past the last pool's slots it takes that
  pool and can misread its in-use byte. The block-pool and "by its shape" links are heuristics (a live object whose first
  qword points into the buffer would be called dead); they are counted apart in both lines.
- The re-look calls a write finished after the refreshes "in flight" by the argument above (tells after the write on the
  writer's thread, before the title's submit). A writer that tells late on another thread would be missed by this
  classification. In D/E and the pool none is known.
- Not built: item 2's producers, the cached GPU memory's tell, own's askings.

### 17b (after `r17-native-check`)

Built: both builds pass, warnings exactly round 16's. **Not run.** Backups `*.bak-r17` beside `ledger.rs`, `ledger\check.rs`,
`ledger\wide.rs`, `ledger\told.rs`. New stub tested natively: scratchpad `r17\gen_pal.py` + `paltest.rs`, 29 checks pass
(`slottest.rs` still 38).

**The scene-load stale ranges are dead free links: artefact (b), a classifier bug.** All 147 stale samples of the run
(`r17\groups.py`) are in slab pools, start at +0 of a slot, and read "free". Their lengths are `k·elem + 1..4`:
- E pool 0 (elem 8): 0xa, 0x12, 0x1a, 0x22 ... 0x4a, 0x4da (≡ 2 mod 8), 84 samples;
- E pool 9 (0x20): 0x24, 0x44; E pool 7 (0x40): 0x44, 0x84, 0xc4, 0x144; D 48-byte slab (0x30): 0x32 (11);
  E pool 11 (8): 0x9, 0xc, 0x1c, 0x24, 0x2c.

That is the first 1-4 bytes (the 17-bit link) of each of k+1 adjacent slots, joined into one run because differences
are joined across 64 bytes. `dead_bytes` judged a run only if it fit in one slot, so these fell through. The same
windows count 2714-7966 single-slot links as dead. Mass frees at the scene load put freed slots side by side; later,
frees are sparse.

A draw binds the whole pool as one table view. It reads slots by index, so a freed slot is not read.

**Fixed:**
- In the check, a slab run is cut at its slots to the bytes that differ in each. Each slot's in-use byte is read
  **at the check**. A slot that is free then counts as dead ("a slab slot free at the check").
- A slot in use at the check is looked at again. It is not let off for being free later: it counts stale, with
  "its slot in use at the check".
- In the net, `dead_bytes` calls a run dead only if every slot it meets is free.
- Lines now say `round 17b`.

**wc producers (built):**
- The palette filler's first memcpy call (0x14429aa85; found by a unique 103-byte pattern; both calls must hit the same
  `jmp [rip]` thunk) goes through `palette_stub`. The stub calls the thunk, then
  `victory_ledger_palette(dst, len, rdi, r12)`.
  - That range is told `SRC_EXACT`: in wc `2` it is noted from the tell, not asked.
  - The second call, 0x14429aabc, can't be patched in one write: its operand spans two 16-byte chunks. Its range,
    `dst + ((edi+7)&0xfff8)` with `[[r12+0x1b0]+0xdc]` bytes, is told before its bytes (`SRC_HOOK_BEFORE`), so it is
    asked at this drain and the next.
- `VICTORY_TOLD_WC_SEED=0` turns the palette seed off, only while the hook is in. The default keeps it, because
  told.rs names other writers of the palette.
- Lines:
  - `told: the wc palette filler's copies told at write (round 17b) hooked=true`;
  - the wc line's `(round 17b) the palette filler's memcpys hooked true, their exact tells X a frame, ... parts noted ...,
    the palette seed on|off`.
- In r17, the retained set (471 blocks, 120 of them the palette) accounts for 8088 of the 9060 told blocks asked a
  frame. The 351 found blocks are other kept-pointer writers. Their writers (0x1416ef290's job tree, 0x140b5c7b0)
  are still not hooked, so told-block askings stay near 790 a frame until they are.

**own's 210 askings:** not looked at.

**Runs:**
1. `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1 VICTORY_TOLD_WC_GAP=3`, with a scene load.
   Look for:
   - `told check (... round 17b) ... stale ranges 0` through the load, with `a slab slot free at the check` in the dead bytes;
   - `hooked=true`.
2. The same plus `VICTORY_TOLD_WC_SEED=0`. Look for:
   - `told: wc palette seed off`;
   - the retained set's "seeded by the palette pool 0", retained blocks asked a frame about 2000 lower;
   - wc check 0;
   - the player whole.

## Round 16

Built: the diag build and `cargo check --release` pass, no new warning in a touched file. **Not run.**
Scratchpad (disassembly helpers `ctx.py`, `calls_in.py`, build logs):
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r16\`.

### What goes wrong in wc `2`

**The writer.** The probe's busiest wc writer, `memcpy < 0x14429aa8a < 0x142b9c2af < 0x14005af41`, writes one buffer:
- Buffer object at global 0x147be0328, made at start-up by 0x140cbc810 with 0x28000 entries of 16 bytes (2.5 MiB).
- Its lock record is a **global**, 0x147be0330 (+0 the CPU pointer, +0x18 the bytes).
- 0x142bd24f0 locks it at the **start of a frame** through the generic lock 0x145121550. That lock picks the instance
  `frame % N`, so there are 3 instances, 0x280000 apart.
- 0x142bd2570 unlocks it at the **end of the frame**. 0x140b87a50 calls the end (+0xda) and then the next frame's start
  (+0xe1).
- Between the two, 0x144299dd0 takes a range from the pool table 0x147be02c8 (0x144f9a2e0: base + start·16) and memcpys
  its entries (16-byte matrices or instance data, AVX-heavy) through the kept pointer.
- The probe saw it on 19 blocks in three groups, 0x95ff50000 / 0x9601d0000 / 0x960450000: the three instances.
- The verify's misses by 16 MiB in `r15-bisect-b2` name 0x95f000000 (e.g. 0x95ff52000) and 0x960000000 (e.g.
  0x960451000).

**Why wc `2` shows it stale.** wc `2` asks the kernel only about blocks told since the drain before, plus a once-a-frame
net over blocks told in the last 64 drains.
- This buffer's only tell is the end-of-frame unlock. That comes **after** every submission of its frame has been drained.
- So each submission reads the instance as it was last delivered, partly by the net a frame late.
- The pool is a linear per-frame allocator, so offsets belong to different objects from frame to frame. A stale or
  half-new instance gives skinned vertices the wrong matrices: spikes.
- The old path asks the kernel at each submission about every range the submission binds, so it never shows this.
- The probe's other chains are the same pattern: lock windows left open across submissions. Two examples:
  - 0x1416ef290 locks at +0x661 and unlocks at +0x1191, with the job tree 0x143261fd0/0x140292719 writing in between
    (0x973880000..);
  - lock, memcpy, unlock in 0x140b5c7b0 (0x98b4b0000..).
- The counters called all this "missed 15-30 pages a frame, delivered up to a frame late". That was never acceptable.

**Which round-14/15 change loses tells.** What the code shows:
1. **Round 14, joined runs (`WC_GAP` 3), and the net's 16-block joins, across allocations: a real loss.**
   - `VICTORY_WC_ARENA_WINDOW` makes the arena three allocations: private, a section view, private.
   - A run that reaches from one into the next is refused whole by `GetWriteWatch`.
   - `ask_kernel_noting_runs` and `ask_kernel_noting` dropped a refused run silently. The told bits were already
     consumed, and nothing was reset, so the run is asked again only by luck.
   - The palette's third instance ends at 0x9606d0000. The window begins at 0x960710000, 4 blocks away: inside the net's
     16-block join, so the net's run there was refused.
   - The same holds for own's net across upload arenas (separate allocations) since round 10.
2. **Round 14, one asking number per drain** (every run asked, then all noted at once).
   - The time between a page's reset and its note grew from one asking (about 7 us) to the whole drain's askings (1-2 ms
     at 220 askings).
   - A copy that reads the journal in between takes nothing until its next refresh. That is late, not lost.
3. **Round 14, the bitmap's "load, set only if clear".**
   - A plain load of an already-set bit does not order the title's data stores before the drain's `swap` (x86 store
     buffer).
   - Not shown to lose a write in practice, but not provably correct.
4. **Round 14, the net leaving out the same drain's blocks and the movie planes.** Not a loss for the palette. A non-Bink
   write into a registered plane was caught by nobody.
5. **Round 15: no change loses or moves a wc tell.**
   - `SORTED` is equivalent to the walk: regions do not overlap, are sorted by start, and are found with
     `partition_point(end <= at)`.
   - The per-thread batching and the 1-in-64 timing touch counters only.
   - Registering the views changes nothing for wc. The views and the arena are disjoint, and `pieces_of` is unchanged.

The honest reading:
- The palette is late in wc `2` in every round, by design.
- r13/r14's runs were A/B with 5-s phases, and each off phase asks everything again. r15's broken runs had wc `2` on all
  the time.
- One fact does not fit: `r13-wc2-ab` frame 2700, captured 1.3 s into an on phase, shows the player whole.
- I cannot prove from the logs what delivered the palette there. `VICTORY_TOLD_CHECK` (below) settles it per range.

### Fixed and reverted

In `ledger\told.rs` and `watch.rs`:
- **Reverted (round 14):**
  - `WC_GAP` back to 0;
  - each run asked and noted at once (`watch::ask_kernel_noting_or_refused`; `ask_kernel_noting_runs` is deleted);
  - the net no longer leaves out the same drain's blocks or the movie planes. `NET_LEFT_OUT` stays 0, and `bink_all` is
    unused.
- **Bitmap:** a tell is always a locked `fetch_or` (AcqRel), never "load, then set if clear". Proof: the tell's RMW and
  the drain's `swap` are RMWs of one word. Either the drain takes the bit after the title's stores are out, or the bit
  stays for the next drain.
- **No asking crosses an allocation:**
  - every wc asking (told blocks, retained set, net, sweep) goes in runs inside one piece of `wc_pieces()` (the arena
    less its window);
  - a refused run is asked again block by block;
  - a block refused alone stops wc for good (**fail closed**).
  - Own's net retries a refused run block by block too.
- **The retained set** (`RETAINED`, a bit per wc block): asked of the kernel **at every drain**, so its writes are on the
  card before the submission that reads them. Blocks enter:
  - from the **palette seed**. At each drain the title's global lock record 0x147be0330 gives the instance locked now (its
    pointer and bytes). Over 3 frames all three instances are in. Line once: `told: wc retained set seeded (round 16) ...`;
  - from **every wc asking** (told blocks, net, sweep) that finds a page written with no tell since its last look and
    told longer ago than the hold. These are kept-pointer writers and open lock windows. They are the old "missed", now
    asked at every drain from the first find on;
  - from **`VICTORY_TOLD_CHECK`** differences in wc.

  Blocks are never taken out. Over `VICTORY_TOLD_WC_RETAINED_MAX` (default 4096 blocks, 256 MiB) wc fails closed and
  turns itself off.
- **The sweep** (`VICTORY_TOLD_WC_SWEEP_MB`, default 32 MiB a frame): a rolling kernel asking of the whole arena, for
  blocks nobody told in 64 drains (the net never looked there). Its finds are noted and judged; untold ones join the
  retained set. The whole 1.2 GiB arena is covered about every 40 frames.
- New line every 5 s: `told wc (VICTORY_TOLD_WC=2, round 16), per frame: on now ...; retained set N blocks (seeded by the
  palette pool S, from askings ... F, from VICTORY_TOLD_CHECK C ...), R retained blocks asked a frame; askings refused:
  runs X ..., blocks alone Y (0 expected ...); the sweep ...; failed closed: no`.
- The wc on line now reads `mode="2 (round 16: ...)" retained=N`. The off line carries `failed=`.

**Not zero-late in one case:** a kept-pointer buffer not yet known.
- It is late until its first find (net: next frame; sweep: within about 40 frames). From then on it is asked at every
  drain.
- The palette, the visible case, is seeded before its first use.
- Hooking the writers at write time (0x144299dd0's two memcpys, 0x1416ef290's job tree) was not done this round. There
  are 30-odd writer chains, all through kept pointers inside long lock windows. A lock-window producer (the inner lock's
  return opens a range, the unlock closes it, open ranges asked at every drain) is the general fix. It needs
  `lockhook`'s lock hooks live outside the meter.

### `VICTORY_TOLD_CHECK=1` (diag builds): the gate for every told mode

New `ledger\check.rs`.
- At each submission, after its last refreshes (`host.rs`, after `ask_once_end`, before the lists go to the card), every
  `VICTORY_TOLD_CHECK_EVERY`-th (default 4) `Step::Refresh` is compared. These are the ranges draws bind.
- Each compare reads the title's bytes against the copy's CPU side (`Shadow::told_check`). It covers at most 256 KiB of a
  range, at a rotating offset, and `VICTORY_TOLD_CHECK_KB` (default 2048) KiB a submission.
- **Bound as** comes from `host::refresh_kind`, recorded at `defer_refresh`: vertex, index, root views, root UAVs, tables,
  indirect arguments, and so on.
- **Class:** pool, D/E, own, wc, views, or "old path" (the control group). **Age:** drains since the part's last tell.
- **Not counted** (each shown):
  - a pending shader write;
  - shaders' writes landed there in the last 2 frames;
  - the submission's own `Step::Copy` writes it;
  - its part was told since this drain (written after it: the next drain takes it).

  Copies whose CPU side is not the title's by design (mapped, in place, windows, changes-only) are listed as "not
  compared".
- A wc difference also puts its blocks in the retained set.
- Line every 5 s: `told check (VICTORY_TOLD_CHECK=1, round 16), last N frames: bound ranges ..., sampled ... (1 in 4), X
  MiB a frame compared in Y ms a frame; differing ranges D (0 is the goal ...): by class [...], bound as [...], last tell
  [...]; not counted: ...; first: <addr+len (class, bound as ..., copy #id span, last told K drains ago)>`.
- On line once: `told: check on (VICTORY_TOLD_CHECK=1, round 16) ...`. Cost: about 2 MiB of compares a submission. Raise
  `VICTORY_TOLD_CHECK_EVERY` if it is too slow.

### The untold E write at 0x31d91330+0x4 (`r15-native-probe`)

- It is E (0x2d2f0000..0x32770080 in that run), below the slabs, in buffer copy #1. One find in 75 frames.
- No log names its allocation or writer, and a static answer is not possible.
- Built: `VICTORY_LEDGER_ALLOC_SITES=1` keeps D and E's ring allocations by address (`wide::ring`: site, entry, frame).
  The ledger net's samples then read `..., allocated by title 0x... (entry N, M frames ago, at+len)`.
- Run it with the umbrella. For the writer, `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=verify` names untold D/E writers.
- Note: that line also showed the ledger net at **5.2 ms a frame** (round 14 expected under 0.3). Not looked at this
  round.

### Runs for the lead (diag build)

1. **Gate on the broken set:** `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=1 VICTORY_VIEW_SLOTS=1 VICTORY_TOLD_VIEWS=1
   VICTORY_TOLD_WC=2 VICTORY_TOLD_CHECK=1` (no A/B), gameplay of 2 minutes or more. Look for:
   - `told: check on`;
   - `told: wc arena on ... mode="2 (round 16 ..."`;
   - `told: wc retained set seeded (round 16)`;
   - every 5 s `told check ...: differing ranges 0`. Any non-zero count: send the line, which gives class, bound-as and
     samples;
   - `told wc (...round 16)`: `askings refused: runs 0 ..., blocks alone 0`, `failed closed: no`, and the retained set
     staying well under 4096;
   - the player whole at frames 2250/2700/2750/2825.
2. **Control:** the same run without `VICTORY_TOLD_WC=2`. `told check` must read 0 there too (the old path's own gate).
3. **Umbrella:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_CHECK=1 VICTORY_LEDGER_ALLOC_SITES=1`. Look for the same lines plus
   `native uploads: on`, NPCs whole, and the ledger net's `first:` samples naming allocation sites.

### Risks (blunt)

- **The retained set can grow** to every buffer whose lock window an asking catches open. Each block is one kernel asking
  of 64 KiB a drain. Cost may rise toward the old path's. The cap fails closed (wc off), never wrong.
- **New kept-pointer buffers are late until found** (the next frame by the net, or up to about 40 frames by the sweep),
  then never again. Only the palette is seeded. `told check` is what shows any that remain.
- The palette seed reads two title globals (0x147be0330, +0x18) every drain. Wrong values are ignored unless they lie in
  the arena.
- `told check` can count a range the title is rewriting at that moment, through a kept pointer, for a later use. Such a
  range looks like a stale bind. The age and the samples tell them apart.
- The round-14 reverts cost askings: about 220 a frame came from gap 3; gap 0 gives more and shorter runs, each noted at
  once. Not measured.

## Round 15

Built: the diag build and `cargo check --release` pass. No new warning in a touched file (the release check's warnings there
are the old ones: `pooltable.rs` 169/174, `shadow.rs` 5193/5202, `watch.rs` `line`). **Not run.** Backups of every file it
touched sit beside them as `*.bak-r14`: `ledger.rs`, `ledger\told.rs`, `ledger\wide.rs`, `watch.rs`, `pooltable.rs`,
`crates\victory-hle\src\modules\xmem.rs`. New file: `ledger\retstub.rs` (the store stubs' machine code, no crate items).
Native stub test: scratchpad `r15\storetest.rs` `include!`s `retstub.rs` unchanged. It runs **68 checks, all pass**: bits for
in-range and out-of-range stores, a store across a part and across a block, the last part, length 0, the half store
replayed, rax/rcx/rdx/r8/r9/rsp kept, and 8 threads marking at once. Rerun against the final source.
Scratchpad: `C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r15\`.

### Item 1: `VICTORY_TOLD_VIEWS=1` (built)

**+0x4f14866 is the instance-transform leaf.** 0x144f14830 (no .pdata: a leaf) stores a 3×4 matrix (0x30 bytes) at `rcx`,
transposed from a 4×4 at `rdx`. Its `vmovaps` at +0x4f14845/+0x55/+0x66 are verify's top missed view writers.
- It has 11 callers. The ones that write the views are 0x144fbbec0 and 0x145000690. Each writes record `i` of
  `[[obj+0x110]+0x90] + 64·i` (`i` < the u16 at `+0x98`), then marks the object dirty (0x144fcba90).
- The other two missed writers write the same 64-byte records:
  - +0xa12568 (0x140a124e0): `lock cmpxchg` adds a float, one of two constants, to record+0x2c. That looks like a hide/unhide
    offset on the translation.
  - +0x55c773c (0x1455c76f0): a half-float at record+0x3c.
- These are per-instance records for the BVH builder (XboxBvhBuilder). The layer has no builder ("probe rays: ... the builder
  is off"), so they are probably not read on the GPU. That is not proven, so they are told.

**Producers of the views in `1`:**
- ours: DirectStorage and file reads, landings, mappings;
- the Bink plane flush;
- the unlock and half-float hooks, where they meet the views;
- three new **store stubs** (`retstub.rs`), placed where each store is done:
  - the leaf's `ret` 0x144f1486b (`c3 cc cc cc cc`);
  - the hide add's `ret` 0x140a12573;
  - the half's `vcvtps2ph` 0x1455c7736 (the store and the jump to `ret` are replayed, then `ret`).

How the stubs work:
- Each marks the 4 KiB part and the 64 KiB block of the CPU view in two bitmaps of ours, with `bt` and then `lock bts` only if
  the bit is new. It uses only r10, r11 and flags, which are dead at a `ret`. There is no call, no stack and no .pdata: an
  unwind sees the leaf, return address at `[rsp]`.
- The jumps go in with `pooltable::jump_at`: inside one aligned 16-byte chunk, written by cmpxchg16b.
- Each site is found by a unique pattern, or it is left out and `1` stays off.
- The drain takes the bits (`views_bits_drain`: a 32 KiB block bitmap, the part bits read only where a block is set) and
  tells the parts. The stores are told after their bytes.

**The mode.** Journal-fed, as own and wc in `1` (`FED_ON[2]`; `told::fed_meeting`, so `ledger::untracked` and `outside` cut
the views):
- Tells meeting the views go to `FED_LIST` at both views' addresses (`SORTED` keeps each view's twin). They are noted at the
  next drain; ours are held one drain more.
- `watch::guard` and `protect_alias` never arm a told view block (`ledger::views_told_block`).
- An unguarded question about the told views is refused, as the kernel refused it before. The texture pass keeps its guarded
  question and its hash every eighth frame.
- A guard fault in the told views is told (counted, 0 expected after the switch).
- Landings beside the guards are left out of the feed (`ledger::noted_by_caller`). `landed_beside` notes them itself under
  the number `VICTORY_LAND_TAKEN` holds the copy at; noting them again would defeat that, and would have re-sent about 29 MB a
  frame.
- `VICTORY_REMAP_MARKS` marks for noted view pages, as `open` does.

Switching:
- **On**, at one drain: tells are noted from then on. The blocks the guards hold as written and not yet taken are noted
  (`watch::views_told_note`): not clean or beside, not absent, and with an H-V1 class, guarded, or just opened.
- At the next drain the same note again, which catches faults that were in the handler at the switch. Then every view guard
  is given back (`views_told_open`).
- **Off**: the views are guarded again. Every block is found written once (unguarded, not clean): **expect a one-time
  re-take of all view copies at each off switch.** Use long A/B phases.
- It needs `VICTORY_LEDGER=1` plus all of: views registered, H-V1 hooked, the Bink flush hooked, 3/3 store stubs, the bitmaps.
  If any is missing it fails closed with `told: VICTORY_TOLD_VIEWS=1 asked, but a producer it needs is not hooked: the views
  stay guarded`.
- A/B by name (`VICTORY_AB=<s>,VICTORY_TOLD_VIEWS`). The umbrella now sets it to `1`.

**The net** (`VICTORY_TOLD_VIEWS_NET_KB`, default 1024 KiB a frame; 0 = off):
- It is a rolling walk over CPU-view blocks, a direct index with no table walk, and looks only at the 4 KiB slots H-V1 marks
  physical.
- Each slot is read with `safecopy::copy`, which fails instead of faulting on a page that is gone. A 4-lane digest is kept per
  block, with its slot mask, beside the told drain of the look.
- A changed digest with no tell of either view since the last look is a **find**: counted, first address kept, and told, so
  the copies take it at that drain. A changed mask is a first look.
- Expected cost: about 0.25 ms a frame on the submitting thread, which the line measures.

**Verify gains the stubs too.** In `verify` the stubs are installed and their marks told, so the views verify should now
count the instance writers as covered.

Lines:
- `told: a views store stub (round 15, VICTORY_TOLD_VIEWS) ... hooked=true` ×3;
- `told: the views store stubs mark from now on`;
- `told: views on (VICTORY_TOLD_VIEWS=1, round 15): journal-fed ...` with `noted=`;
- `told: views' guards given back ... noted= opened=`;
- every 5 s `told views (VICTORY_TOLD_VIEWS=1, round 15), per frame: on now true; 4 KiB parts noted ... (of them marked by
  the instance-record store stubs X, 3 of 3 hooked); guard faults in the views while on F (0 expected after the switch); the
  digest net ...: M MiB hashed, T ms, ... finds N (0 is the goal) ...`.

**Outside-title writers now name their module.** `writer_name` resolves the 32 low bits against the loaded modules. It
prints e.g. `outside the title (0x987cc365: Bink2Scarlett.dll+0x1c365)` when exactly one module matches. The rings keep 32
bits, so "0x987cc365" was never a full address. This settles whether the physical-chunk writers outside the title are Bink
(told by the flush) or e.g. VCRT memcpy (not told into the views: see Risks).

### Item 2: the wc arena (analysed; `VICTORY_TOLD_WC=3` not built)

**Who misses.** The misses are not Bink planes:
- `r14-native-ab`: `pending (a playing movie's plane) 0.0` in every window, and `missed 9-20`.
- `r14-native-profile`: `missed 16-20 ... told once, longer ago than the hold`, all "a hooked writer 17-64 drains ago".
- They are buffers the unlock hook told 1-4 frames earlier and the title writes again with no lock or unlock in between:
  lock/unlock-at-once users (lockmeter's `UNLOCKS_AT_ONCE`) that keep the pointer.
- The sample pages repeat: 0x98b633000, 0x9739a2000, 0x9601d1000, 0x95ff51000, 0x95c52a000, 0x994c6b000. All 1024 sampled
  misses lie in a host copy's span.
- The probe was never set in any run, so there are no `F23 probe` lines anywhere.

**Probe run needed:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_WC_PROBE=1` (no A/B, gameplay of a minute or more). Optionally add
`VICTORY_LOCK_METER=1` for the at-once callers' table. Lines:
- `told: the wc net's writer probe is on`;
- `F23 probe (... copy #0: the told wc net's misses) ... TITLE run 0x...: armed n of m pages, faulted k: <n> pages by <thread> at <stack>`.

Send those stacks.

**Why `3` (no kernel asking) is not built.**
- Unlock tells cover whole lock ranges. That is 25-27 MB a frame told against about 8 MB the kernel finds (about 2,000 pages):
  see `told 713 ranges (26693 KiB)` against `2202 pages found`. Noting tells as they are (mode `1`) made copies take 4-9 times
  the bytes (round 13).
- Making them exact without the kernel means the pool's compare path: wc as a ledger exempt range, told runs compared with
  the copies' CPU sides. At 25 MB a frame that is about 2.5 ms of compare a frame, against `2`'s told-block askings of 1.2-1.6
  ms (`told self-check`).
- The late writers above would still need a net.
- Design for after the probe:
  1. a producer for the at-once buffers, found by the probe, e.g. their writer's `ret` stub as for the views;
  2. ours told exactly (noted, not asked);
  3. the unlock's ranges cut to what the lock record says was written, if it says so;
  4. only then drop the told-block askings.
- Without the probe, one cheap step: a "hot" set of blocks the net found missed, asked at every drain for N frames. That
  turns the 9-20 late pages from a frame late into the same drain, at a few askings a frame. Not built.

### Item 3: "elsewhere" and D/E's faults, named

"Elsewhere" in round 14's discovery line was three things:
1. **The streaming views, unregistered.** With `VICTORY_TOLD_VIEWS` unset the views are no told region, so `class_of` put
   their guard faults and read-only blocks in "elsewhere". `r14-native-ab`'s busiest "elsewhere" buckets are 0x26b000000 and
   0x123000000, inside the CPU view `0x100000000+16 GiB`. These were the 134-237 faults and 50-110 blocks a frame of the
   "elsewhere" class.
   - The umbrella now sets `VICTORY_TOLD_VIEWS=1`, so they count as views in both phases, and in `1` they go away.
2. **The title's cached GPU memory.**
   - `XMemVirtualAlloc` protection 0x22004 (the console's GPU bit 0x2000, not write-combined): `0x900000000+1162 MiB` and
     `0x998800000+194 MiB`.
   - It is write-watched private memory, so it is asked of the kernel: buckets 0x920000000 (17 MiB), 0x91d000000 (15.5),
     0x919000000 (10.1). That is about 20 askings and 50 MiB a frame.
   - Now its own class: xmem calls `ledger::gpu_cached_region`, and both discovery lines name it `title GPU memory, cached
     (xmem 0x2000, not write-combined)`.
   - Who writes it is not known. It needs `VICTORY_ASK_CENSUS=1`, whose "other private" lines give the askings by allocation.
   - The tell that would cover it is the allocator of whatever lives there (RE after the census). Not built.
3. **0xb33000000..0xb33ac0000**: our own write-watched memory below the first registered upload arena (0xb33ac0000). It is
   about 20 MiB a frame asked, and is not registered as own. The census names it.

**D/E's 3-6 faults a frame** are the holes, on the old path by design:
- the fixed region 0x23700000..0x24900000;
- entry 4 0x22500000..0x23500000 (the GPU-output sites);
- entry 5 0x23500000..0x23700000;
- entry 0's copy 0x143400000+0x300000.

No log names their writers. `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=verify` lists the untold writers of D and E with names.
Covering them means either a tell per writer, or arming entry 0's and the fixed region's copies as told once their writers
are known. Not built.

### Item 4: the tells' 2.98 ms (cut)

Where it went (`told::tell`, every telling thread):
- two clock reads per tell (`Timed`);
- a walk of **all 33 registered regions** (r14 registers 30 upload arenas, the directory, the by-address arena, wc and A/B)
  with a `OnceLock` load each;
- a second walk per view region to find its partner;
- two shared `fetch_add`s (`NT`) per region met, whose cache lines move between the telling threads.

Producers: ours on our threads (landings 1,100 a frame on 4 land threads, file and DirectStorage reads, mappings, descriptor
records: `told 4531 ranges` a frame for descriptors alone) and the unlock and half hooks on title threads. Every
`pagekinds::ours` call paid the timing and the walk even when it met no region.

Fixed:
- `SORTED`, the regions by start with each view's twin index, published on registration: a binary search, and nothing more for
  a tell that meets no region;
- one tell in 64 timed (scaled up);
- `NT` counts batched per thread (every 64 tells).

The self-check now splits tells and ms by producer: `tells X (round 15: one in 64 timed; by producer ... ours ... the title's
hooked writers ... blocks handed out or submitted ...)`. Expected: tells' ms under 0.5 a frame summed. Not measured.

### Item 5: the discovery-left line

`discovery left (VICTORY_NATIVE_UPLOADS=1, round 15)` adds:
- `views (VICTORY_TOLD_VIEWS=1, on: journal-fed)` or `(guarded ...)`, with the views net's MiB a frame and finds;
- `title GPU memory, cached (xmem 0x2000 ...)`, apart from "elsewhere".

The D and E lines carry the new class too. With the umbrella on, views should read 0 askings, 0 faults and 0 blocks outside
the net after the switch.

### Runs for the lead (diag build), in order

1. **Gate, views verify with the stubs:** `VICTORY_LEDGER=1 VICTORY_TOLD_VIEWS=verify VICTORY_VIEW_SLOTS=1`. Play gameplay, a
   streaming burst and a movie. Look for:
   - `told: a views store stub ... hooked=true` ×3 and `told: the views store stubs mark from now on`;
   - `told verify views ...`: missed near 0, and top missed writers no longer +0x4f14845/66, +0xa12568, +0x55c773c;
   - `told views (VICTORY_TOLD_VIEWS=verify, round 15) ... marked by the instance-record store stubs X` with X > 0;
   - the outside-title writers with their module names: send them.
2. **Views A/B:** `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=1 VICTORY_VIEW_SLOTS=1 VICTORY_TOLD_VIEWS=1 VICTORY_AB=20,VICTORY_TOLD_VIEWS`.
   Use long phases: each off switch re-takes every view copy once. Look for:
   - `told: views on ...`, then `told: views' guards given back ... opened=N` one drain later, and `told: views off ...`;
   - `told views ... on now true ... guard faults ... 0.00 ... finds ...`;
   - the picture in a streaming burst and in a movie;
   - frame time against the off phases, minus the switch hitches.
3. **Umbrella with the wc probe:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_TOLD_WC_PROBE=1` (no A/B; or `VICTORY_AB=20,VICTORY_NATIVE_UPLOADS`
   for parity). Look for:
   - `native uploads: on (...): ..., VICTORY_TOLD_VIEWS=1 (round 15)`;
   - `discovery left (VICTORY_NATIVE_UPLOADS=1, round 15)`;
   - `told self-check ... tells X (round 15: ... by producer ...)`, against 2.98;
   - `F23 probe` lines.
4. **Naming the rest:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_ASK_CENSUS=1` for cached GPU memory and 0xb33000000. Then
   `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=verify` for D/E's hole writers.

### Risks (blunt)

- **Untold CPU writers into physical slots are stale until the net walks by.** The net covers about 1 MiB a frame. A view
  write by anyone not hooked, such as a title `memcpy` into a view (the memcpy stubs tell only pool/D/E), is caught only by:
  - the net, which may take minutes over GiBs of resident data;
  - the texture pass's eighth-frame hash, for textures only.

  Run 1's verify and module names are the gate: "outside the title" writers that are not Bink planes would be such writers.
- **The switch:** a write in the fault handler exactly at the switch drain can be lost. The two-drain switch narrows this to a
  thread that stays in the handler for a whole drain. The off switch re-takes every view copy once.
- **Three new patches in title code**, two at `ret`s and one mid-function, with no unwind information (leaf semantics).
  Tested natively, not live.
- **The instance records' GPU relevance is assumed unknown, so they are told.** The hide add's early returns mark a page of
  their `rcx` for nothing. That costs a look and is not a fault.
- The tells' sampled timing reads one in 64, so the self-check's tells figure is an estimate.

## Round 14

Built: the diag build and `cargo check --release` pass. No new warning in a touched file (the release check's warnings
there are the old ones: `pooltable.rs` 169/174, `shadow.rs` 5193/5202, `watch.rs` `line`). **Not run.** No new machine
code this round (no stub changed), so there is no native stub test. Scratchpad:
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r14\`
(`netbench.rs`, the net lookup benchmark; `d.py`, a disassembly helper).

### Item 1: why the net cost 2.5-7 ms a frame, and the fix

**Found.** `shadow::net_compare` found the copies over its 64 KiB slice by walking the **whole** title-buffer table
(`BUFFERS`, a `BTreeMap` of every title buffer) under its read lock. It did this at every submission's drain (about 17 a
frame) and again for each candidate looked at again. The compare itself was about 1 copy and 64 KiB a drain.
- Evidence from `r13-wide-ab`: bytes compared (1.06 MiB a frame) and copies (1.0 a drain) stay flat. The cost rises
  from 2.2 to 7.0 ms a frame over the run, as the table grows. Before gameplay it was 0.13 ms.
- `netbench.rs` (a table shaped like the title's): a full walk costs **63 / 182 / 487 us a lookup** at 20k / 60k / 150k
  entries. At 17 lookups a frame that is 1-8 ms. A range lookup costs **0.4 / 1.4 / 4.5 us** and finds the same copies
  (asserted).
- The walk also held the table's read lock for 0.1-0.5 ms per drain. The recording threads' lookups that miss their
  cache wait behind it.

**Fix (`shadow.rs`).** Buffers longer than 1 MiB are also kept in `LONG_BUFFERS`, a set changed only under the table's
write lock (`register` / `unregister`). The net takes:
- the range `[(a - 1 MiB, 0), (b, 0))` of the table (short buffers only), plus
- the long ones that start below `b` and end above `a`.

That is exactly the set the walk found. Coverage, slice size and exclusions are unchanged.

The net's line now gives:
- the table size;
- us a drain and the longest drain;
- `round 14: the copies found by a range of the buffer table, N entries, M longer than 1 MiB`.

Expected: well under 0.3 ms a frame (about 17 × (a few us lookup + 64 KiB copy and compare)).

### Item 2: the WC arena

**(a) Why the probe logged nothing.** `victory-hle` `lockhook::install` returned at once unless `VICTORY_LOCK_METER=1` or
`VICTORY_KNOWN_WRITES` was set. The thread that runs `lockmeter::probe_round` once a second is spawned at the end of
`install`, so with only `VICTORY_TOLD_WC_PROBE=1` no probe round ever ran. Also, in `r13-wc2-ab`'s on phases the fed
askings missed only 2.3-4.9 pages a frame, so few blocks were queued.
- Fixed: with the probe asked for, `install` stores the base and starts the line thread without the lock hooks. The
  told unlock hook keeps 0x144e8abe0.
- Line: `told: the wc net's writer probe is on (VICTORY_TOLD_WC_PROBE=1): its thread runs without the lock meter's hooks`.

**The late writers, identified statically.** They are **Bink's movie planes in the WC arena**:
- 0x14442f760 is lockmeter's "unlocks at once" caller range (`UNLOCKS_AT_ONCE`). It walks a movie's frame-buffer sets
  (`[m+0x58]` sets, `[m+0x160]` textures, the plane slots at `m + 0x70 + 0x50·n + 0x10·k`). For each plane texture it
  does `lock(mode 2)` 0x145121690, stores the pointer and pitch into the slot, then calls `unlock` 0x144e8abe0 **at once**.
  Then it hands the table to Bink (`call [rip+0x2364862]`, the frame-buffer registration).
- These are the same movie fields our plane-flush hook reads (`bink_told`: +0x198, +0x58, +0x6c, +0x70, +0x160).
- From then on Bink2Scarlett's decode threads write the planes directly, with no lock and no unlock (the
  motion-compensation copy at RVA 0x1c360 and the rest; `re-view-writers.md` §1). The only tell after that is the plane
  flush 0x14532f140, per set, **after** the decode.
- So: a plane is told by the registration's unlock (the "hooked writer 17-64 drains ago") or by an earlier flush
  ("ours"/hooked long ago). It is then written by a decode before that set's next flush tells it. The verify and the net
  see the decode's pages first, as misses. The sample addresses repeat because the planes are fixed buffers.
- Not proven: that every "ours long ago" miss is a plane. The probe will name the writers.

**(b) The producer for them.** The plane flush is already the right tell: it comes after the decode, and in `2` the next
drain asks its blocks. What was missing is the judgment, and keeping the net off them.
- `bink_told` now records **every set's planes** of each playing movie (`BINK`, at most 16 movies; a movie not flushed for
  300 frames is forgotten).
- A wc page found written in a plane (`kernel_found`), or a views block (`guard_found`), with no tell since its last look
  is **pending** (`T_PENDING`). It is not missed and not probed.
- In `2` the wc net leaves out the plane blocks and the blocks asked at the same drain.
- Lines:
  - journal-fed line: `pending (round 14: a playing movie's plane before its set's flush) X; the net left out N blocks`;
  - wc verify line: `pending (round 14: ...) X`.
- Expected: the net's wc finds go to ~0 while a movie plays. What remains, the probe names. Not built: a check that a
  pending plane really gets its flush tell within a few drains (counted pending, never "late").

**(c) The told work: from the code.**
- In the on phases of `r13-wc2-ab` the drains' told work was 2.0-2.7 ms a frame, against 0.2 off. `tick` times
  everything in `feed`. That includes the kernel askings: ~255-268 told-block askings and ~55 net askings (63-75 MiB) a
  frame, each `GetWriteWatch` with reset plus a journal write lock. That is ~7 us an asking.
- The tells (1.0-1.3 ms a frame in both phases) took the `FED_LIST` mutex and pushed a `Vec` entry per tell, from every
  unlocking thread. They also rewrote the told/src stamps of every part.

Built:
1. **Producer-side coalescing.** In `2`, a wc tell sets a bit per 64 KiB block in `WC_BITS` (load, then `fetch_or` only
   if the bit is clear), plus a second bitmap for "told at or before its bytes, ask again next drain". It takes no lock and
   pushes nothing. The drain takes the words (~320 for the 1.3 GiB arena). A part's told/src stamps are written only if
   they change.
2. **Fewer askings.** Told blocks are asked in runs joined across up to 3 blocks (`WC_GAP`; the old code used 0).
   `watch::ask_kernel_noting_runs` asks every run, then notes everything found under **one** journal write lock and one
   asking number a drain (it was one lock per run).
3. **The net** skips the blocks the same drain asked and the movie planes.
4. **Self-check** splits out the askings: `told self-check ... (round 14: of it the kernel askings of the told wc blocks X
   and of the wc net Y), tells Z`. So the next run says where the rest goes.

Not measured. Expected: the tells' 1 ms falls to the stamps' cost; askings fall to roughly half.

What would cut further, not built:
- ask the told blocks of two drains at once (delays the picture by a drain);
- make the WC arena a ledger exempt range, so tells become segments and copies compare instead of the kernel being asked.
  This is the pool's path, and the biggest step.

### Item 3: the streaming views

**Why verify said "first looks" for everything.** The told classes stamped their looks with the ledger's `DRAIN_NO`,
which only moves with `VICTORY_LEDGER`. `r13-slots-verify` ran without the ledger, so every look was drain 0, and
`judge` called each one a first look (609.5 of 609.5).
- Fixed: the told classes count their own drains (`TOLD_NO`, at every `tick`). With the ledger the cadence is the same.
  The views (and own/wc) verify now judge real looks.

**Why most CPU-view faults were "no class told", and the fix.** The game **queues** its view mapping commands. 0x1400f7c20
→ 0x14221bad0 appends `kind<<29 | page<<8 | n-1` to a list at `[ctx+8]`; the list is carried out later. So a page's map
reaches `watch::title_memory_remapped` **after** H-V1 told its chunks. Round 13 cleared a page's classes at every map, so
fresh pages lost the classes they had just been told. The writers in "no class" are the metadata writers of
`re-view-writers.md`: +0x4e9d821/84f (model flags), +0x4e9d2ae (drawable flag), +0x4e4e3d4 (AddRef), +0x4dd1d87/d0f
(Release), +0x5537db7, +0x4f14845.., +0x4da64xx (placement).
- Now each page keeps, per view, the clock of its last map or unmapping, plus the clock and frame of its last tell. A map
  keeps the classes if a tell came after that view's last map or unmapping and within 8 frames. Otherwise it clears them.
  An unmapping always clears.
- In a reuse race the classes are lost, which is safe: the page is guarded whole.
- Line: `kept by a queued map after their tell K`.

**The slots line's units.** Its "per frame" figures were per five seconds: the told lines take the frame count first.
- So `r13-slots1-ab`'s "381 with a physical chunk, 9288 no class" are about 5 and 120-190 a frame.
- The slots line now counts its own frames, and its broken `\\` line breaks are fixed.

**The fault classes in `r13-slots1-ab`, and their tells:**

| class | who | tell |
|---|---|---|
| no class told (~120-190/frame) | metadata writers (above), whose classes the queued map wiped; plus resources placed before H-V1 was in | H-V1 classes (now kept): virtual, needs none |
| outside the title (verify run ~45-90/frame while a movie plays; 0-4 in slots1) | Bink2Scarlett.dll decode, RVA 0x1c360 family, into movie planes | plane flush 0x14532f140 (after); now judged pending |
| with a physical chunk (~5/frame) | **not identified**: the slots line now lists these writers apart (`writers in pages of a physical chunk`) | to be decided from that list. The RE expects none GPU-relevant |
| the layer's own (DirectStorage, file reads) | `pagekinds::ours` → `ledger::ours` → `told::tell(SRC_OURS)`, and they open the blocks | ours |

**`VICTORY_TOLD_VIEWS=1`: not built** (it still runs as verify, with its warning). Reasons:
- The verify that would gate it judged nothing until now.
- The physical-slot writers are not named.
- Dropping the views' guards needs the pool's machinery for them, which is a round's work in `watch.rs`/`ledger.rs`:
  1. a per-64-KiB-block stamp table over both views (like `ledger::Blocks`; 524,288 blocks), so `watch::writes` and the
     texture copies are answered from tells;
  2. `protect_alias` and guarding skipping view blocks while on (as `exempt_block` does for the pool);
  3. the tells (ours, plane flush, unlock) stamping blocks at the drain;
  4. a rolling digest net over physical-slot pages (`texture::Digest`, as `pagekinds::net_round`), whose finds are
     stamped.
- The gate: the fixed verify reads relevant untold 0 over gameplay, a streaming burst and a movie, and the physical-slot
  list is explained.
- The umbrella leaves `TOLD_VIEWS` alone.

### Item 4: switches

- `ledger::switch_env` / `ab_bit` / `ab_pick` are used by every told switch: LEDGER, LEDGER_WIDE, TOLD_DESCRIPTORS,
  TOLD_OWN, TOLD_WC, TOLD_VIEWS, VIEW_SLOTS.
- **`VICTORY_VIEW_SLOTS`** named in `VICTORY_AB` is `1` in its phases (`slots_now`). In an off phase, whole blocks are
  armed again at their next guarding.
- **`VICTORY_TOLD_WC`** named in `VICTORY_AB`, with no `1` asked for, is `2`.
- **`VICTORY_TOLD_VIEWS`** named in `VICTORY_AB` runs its verify.
- **`VICTORY_NATIVE_UPLOADS=1`** sets LEDGER=1, LEDGER_WIDE=1, TOLD_DESCRIPTORS=1, TOLD_WC=2, TOLD_OWN=1, VIEW_SLOTS=1. A
  switch's own variable wins over the umbrella's value.
  - With `VICTORY_AB=<s>,VICTORY_NATIVE_UPLOADS` they all go by the umbrella's one bit, unless one is named in `VICTORY_AB`
    itself.
  - Each class still fails closed and logs its own on line.
  - Line once: `native uploads: on (VICTORY_NATIVE_UPLOADS=1[, A/B as a whole]): VICTORY_LEDGER=1, ...`.
- **"discovery left"**: under the umbrella the where-meter is on (as with `VICTORY_DISCOVERY_LEFT=1`). Every 5 s, from
  the wide lines, in D and E's mode 1, one line gives for each class (pool, D/E, D/E holes, descriptors, wc, own, views,
  elsewhere): kernel askings / MiB asked / guard faults / blocks made read-only a frame.
  - The nets' share is given beside it: the compare net's MiB, wc's told-block and net askings with "outside these, N
    askings", the descriptors' net MiB.
  - `discovery left (VICTORY_NATIVE_UPLOADS=1, round 14), per frame with the told modes on: pool: ...`. The goal is 0
    outside the nets. The views stay guarded (no told mode).

### Runs for the lead (diag build)

1. **Net cost:** `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=1 VICTORY_AB=5,VICTORY_LEDGER_WIDE`. Look for:
   - `ledger net (... round 14: the copies found by a range of the buffer table ...)` with ms a frame < 0.3 and us a
     drain in single digits to tens;
   - finds still only the two bookkeeping classes.
2. **WC 2:** run 1 plus `VICTORY_TOLD_WC=2 VICTORY_TOLD_WC_PROBE=1 VICTORY_AB=5,VICTORY_TOLD_WC`, with a scene that plays a
   movie if possible. Look for:
   - `told: the wc net's writer probe is on`;
   - `told: wc arena on (VICTORY_TOLD_WC) mode="2 (...bitmap)"`;
   - `F23 probe (...)` lines naming writers;
   - `told self-check ... of it the kernel askings of the told wc blocks X and of the wc net Y`, against round 13's
     2.0-2.7 ms;
   - the journal-fed line's `missed` and `pending (... a playing movie's plane ...)`.
3. **Views verify:** `VICTORY_TOLD_VIEWS=verify VICTORY_VIEW_SLOTS=verify` (no ledger), with gameplay, a streaming burst and
   a movie. Look for:
   - `told verify views ...` with first looks near 0 after the start, and covered/missed/pending/metadata as real numbers;
   - `view slots (VICTORY_VIEW_SLOTS=verify, ... round 14: per frame over N frames) ... kept by a queued map after their
     tell K`: "no class told" should fall and "metadata" rise;
   - `writers in pages of a physical chunk: ...`: send me this list.
4. **Slots 1 A/B (now real):** `VICTORY_VIEW_SLOTS=1 VICTORY_AB=5,VICTORY_VIEW_SLOTS`. Look for `on in this phase true/false`
   alternating on the slots line, `sized copies' 4 KiB pages over virtual chunks only 0`, and the picture.
5. **The umbrella:** `VICTORY_NATIVE_UPLOADS=1 VICTORY_AB=5,VICTORY_NATIVE_UPLOADS` (add `VICTORY_TOLD_WC_PROBE=1`). Look for:
   - `native uploads: on (..., A/B as a whole)`;
   - every class's own on line;
   - `discovery left (VICTORY_NATIVE_UPLOADS=1, round 14)`.

### Risks (blunt)

- **Slot classes now survive their page's map.** That widens what `VIEW_SLOTS=1` leaves writable. A class goes stale if
  a page is reused by a non-chunk user within 8 frames with no unmapping seen. CPU writes to such a 4 KiB page would then
  go unseen. The gates: `sized copies over virtual chunks only 0`, and the picture.
- **Movie planes count as pending,** and in `2` the wc net skips them. A non-Bink write into a registered plane, before
  the movie is forgotten, is caught only if told.
- **One asking number for all of a drain's wc runs,** and runs joined across 3 blocks. Both are as the old path did per
  submission, but new here.
- The probe now runs without the lock meter. It makes WC pages read-only for a frame once a second, as round 13
  intended; kernel reads release them first (`lockmeter::note`).
- The umbrella turns six modes on at one present.
- In a `VIEW_SLOTS` off phase, pages left writable stay so until their block is guarded again (metadata only).
- The net fix changes which code holds the buffer table's lock and for how long (shorter), and adds a second small lock
  inside it. The order is always table, then long set.

## Round 13

Built: the diag build and `cargo check --release` pass, with no warning in a touched file (the release check's
warnings are the old ones: `pooltable.rs` 169/174, `shadow.rs` 5193/5202, `watch.rs` `line`). **Not run.** Native
stub tests (scratchpad `r13\`, `C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\r13\`):
`copytest.rs` (59 checks), `chunkstest.rs` (15), `replaytest.rs` (10), `entrytest13.rs` (the round-9 entry test
with the round-13 stub, 11). All pass, rerun against the final sources. Each `gen_*.py` there takes the stub bytes
straight from the source.

### Item 1: the review's findings

| # | Verdict | What |
|---|---|---|
| 1 | fixed (round 11) | |
| 2 | **fixed** | `watch::writes` over exempt memory is answered from the ledger (below) |
| 3 | fixed (round 11) | |
| 4 | **not a defect, under stated premises** (proof below) | |
| 5 | **fixed** | the import stubs call through and tell after the copy; a rolling compare net (below) |
| 6 | fixed | `LAST` is set only if some part of the block was pushed or spilled |
| 7 | fixed | A/B: copy check while on (every 64th drain), and at once when a copy's refresh meets them; `View::clean` says "not clean" for told pieces |
| 8 | fixed | a failed `RtlAddFunctionTable` means nothing is hooked, in verify too |
| 9 | fixed | a view that fell behind the 1024 segments takes only the 64 KiB blocks told since it last looked |
| 10 | deferred, not a defect in practice | "writes of ours" is 0.0 a frame in `wide-on-ab3`: no churn to save |
| 11 | deferred, not a defect now | 19 of 256 rings in use (`wide-on-ab3`); the meter prints the count |
| 12 | fixed | `replace16` compares against the bytes its patch was made from |
| 13 | fixed | page trailers are cut to exempt memory |
| 14 | fixed | Release on both spill bitmaps |
| 15 | fixed | `ledger::init` reads every switch at the first drain; `faulted` does nothing before it |
| 16 | fixed | a warning if `VICTORY_POOL_TABLE` or `VICTORY_POOL_EXACT` is set (environment or `VICTORY_AB`) |
| 17 | fixed | wide `1` needs all 6 GPU-output sites found |
| 18 | fixed, in part | the replayed instructions have their own function entry and unwind codes; Bink's way back is `push [resume]; ret`; the half-float fill (told at entry, before its stores) is held a drain more; the log says "at its entry". Not done: a call-through for the half-float fill |

**(5) The copy stubs.** `copy_stub` (ledger.rs): a destination outside `[lo, hi)` takes the tail jump as before (now
before the `sub rsp`, inside the declared prologue: a leaf to an unwind). One inside is called through: `sub rsp,0x38`,
the real function with rcx/rdx/r8/r9 as passed and rsp%16 = 8, then `victory_ledger_copied(rcx, r8)` with kind
`AFTER`, then the real function's rax. In the pool `AFTER` is now published once (a list of its own in the drain), as
in D/E. The "copy inside the thread's last block is not pushed" rule covers `AFTER` too. Native test: every case of
the old test, the call order (real, then told), both calls' alignment and arguments, rax, and `RtlVirtualUnwind` at
every instruction boundary class (prologue leaf, frame, `add` and `ret` as epilogue) and from inside both callees.
- Cost: the same one call into Rust per copy into `[lo, hi)` as before, plus a call/return; outside, unchanged.
- **Verify artifact to expect:** a guard fault now comes before its copy's tell. If a drain reads the fault ring while
  the copy is still running, verify judges that fault without its tell (late by 1 / never told) and the tell lands in
  the next segment. This inflates verify's memcpy misses slightly; mode 1 is not affected. Judge mode 1 by the net.

**(5) The net** (`VICTORY_LEDGER_NET_KB=<KiB a frame>`, default 1024 while the pool's mode is `1`; `0`: off).
- At each submission's drain, a sixteenth of the budget of exempt memory (pool, and D/E while wide is on) is compared,
  in a rolling walk, with every buffer copy's CPU side over it (`shadow::net_compare`). Copies that are mapped, in
  place, windows, or `changes_only` (their CPU side holds what is not the title's by design) are skipped.
- A difference where the copy's view is clean (nothing told is still to be taken) and no shader range is pending is a
  candidate. Six drains later it is compared again. If it still differs with nothing to take, it is a **find**: counted
  by class, sampled (address, copy, its block's last tell age in segments), and told (kind `AFTER`), so every copy takes
  it at the next drain. A write nobody told is then stale for at most one walk of exempt memory (about 140 MiB at
  1 MiB a frame: about 140 frames), not for good.
- Classes: "pool, a page's trailer" and "slabs (free links)" are the title's own bookkeeping, expected non-zero; any
  find in "pool, the rest", "D" or "E" is a real untold writer.
- Line every 5 s: `ledger net (VICTORY_LEDGER_NET_KB=..., round 13, review 5) ... finds N ...: <by class>; first: ...`.
- Cost: compare 1 MiB a frame (64 KiB a drain) of title memory against the CPU side on the submitting thread. Estimated
  0.1-0.3 ms a frame; the line prints the measured ms a frame. Set `VICTORY_LEDGER_NET_KB=0` for a run comparable to
  round 12.

**(2) Callers of `watch::writes` over exempt memory.** In mode 1 the journal notes nothing of exempt memory. So the
by-address pages (`memory.rs` 293/519), textures (`texture.rs` 1369/1376/1429/1468), the placed view heap's tracker
(`descriptor.rs` 1649, `Tracked::take`: the heap holds A, B and the pool C) and the diagnostics upcheck
(`shadow.rs` 789/814) used to get the journal as it was at the switch. Now:
- Per 64 KiB block of the pool's exempt range and of exempt D..E (`ledger::Blocks`), the ledger keeps the asking
  number (the journal's numbering) of the last publication of a tell of it while exempt. It is given at each drain,
  under the journal's write lock, so an asking either sees the number or was answered before it was drawn (no race).
- At the switch on (pool, wide) and after an overflow, every block counts as written once.
- `writes_since`'s exempt branch merges these stamps into its answer (the newer of journal and stamp per page), and
  `parts_written` answers WHOLE for a stamped page told since. Our own writes' mini-segments are stamped at the next
  drain, or by the next such asking (it stamps first).
- `watch::writes` is `#[track_caller]`: each caller place that asks about exempt memory is logged once,
  `ledger: a caller of watch::writes asked about exempt memory ... caller=<file:line>`. `Tracked::take` passes its
  caller through.
- `merge_under_writes` (`shadow.rs` 4457) never reaches it: `cut_busy` takes exempt parts out first. Wide's
  switch asking (`wide.rs` 819) runs before the memory is exempt.
- **Cost to expect:** the descriptor heap's tracker over C now sees the pool's told pages again, as on the old path, so
  `sync_heaps` reads them again. That is the old path's cost there, given up silently since round 1. If the heap's
  sync time rises in mode 1, that is why.

**(9) Views that fell behind.** Each block also keeps the number of the last segment of its store that told it, set
before the segment's own number is published. A view more than 1024 segments behind now takes the blocks told since
it last looked (`ledger::behind`), not its whole span. The meter lines say how many: `... fell behind and took only
the blocks told since`.

**(4) GPU overwrite against compare-before-send: proof, and its premises.** The ledger skips a told run where title
bytes equal the copy's CPU side. This is wrong only if the card holds a byte the GPU wrote there and the title then
rewrote the value the CPU side holds (a CPU-reset GPU counter is the example).
- P1: under `VICTORY_GRAPHICS_NO_BACK`, nothing puts card bytes into title memory or into this copy's CPU side
  (`shadow.rs` 3863-3880: shader writes "stay on the card"). The CPU side is what the title last wrote, as taken.
- P2: so the case needs a byte that the GPU writes and the CPU also writes, in exempt memory.
- P3: exempt memory is the pool and D/E minus the holes. The holes are the fixed region and every copy of entries 0, 4
  and 5. All six GPU-output allocation sites (and both candidates) allocate in entry 4. Since round 13 wide `1` needs
  all six found (review 17).
- P4: at runtime the wide meter counts any allocation by a GPU site that lands in exempt memory. It was **0 in all 137
  windows** of `wide-on-ab3`.
- P5: 0x144e31ddb's block (E entry 1) was called a GPU output only because "the CPU never fills it". Round 7 showed
  the list writer 0x144e4b690 fills it (verify faults there, cursor check). Nothing else marks it as GPU-written.
- P6: per the RE, no shader writes the pool (constants, descriptor tables read by draws).
- Under P1-P6 the case cannot arise. What would break it is a GPU-written allocation site in E entries 1-3, or the
  pool, that the RE missed. Note that the old path is no better there: under NO_BACK it re-uploads whole written pages,
  which overwrites any shader bytes in the same page.

### Item 2: the WC arena

**Reconciliation.** The net's "1354 pages a frame" was a label error. Until round 13 the journal-fed line printed
**every page the net's askings found** as "written after their tell's hold". The same askings were already judged by
`told::kernel_found`: in the wc-on phases the only kernel askings of the arena are the net's. Same window of
`told-wc-ab2` (21:30:12-17, mostly wc on):

| | per frame |
|---|---|
| journal-fed line: the net's pages found | 1355.2 |
| verify line (same askings, plus ~0.5 s of the off phase): pages found | 1529.5 |
| ...covered by a tell since their last look (ours 622.6, hooked writers 897.7) | 1520.3 |
| ...missed | 6.0 (0.39 %) |
| misses by who told the page last | ours 257-4096 drains ago 5.4; a hooked writer 17-64 drains ago 0.5 |

So the net agrees with verify's 99.3 %. The real gap is about 6-22 pages a frame (other windows: hooked writer 17-64
drains ago, 8.8-19.5). These are buffers that the unlock hook told 1-4 frames ago and the title writes again with no
lock/unlock through 0x144e8abe0. The sample addresses repeat (0x98b633000, 0x973886000, 0x95c4f6000). In mode 1 the
per-frame net does deliver them, up to a frame late. The "ours long ago" pages were last told by us long ago and written
since by a writer nobody tells.

Why told wc was 1.5 ms slower, from the same log:
- "told self-check" puts the drains' told work at **1.44 ms a frame** and tells at **0.86 ms**.
- The feed notes 7,760-17,840 parts of 4 KiB a frame into the journal (whole lock ranges, and ours held a drain),
  against the kernel's ~1,500-2,000 pages.
- The copies then take all of those parts whole, uncompared.

Built this round:
- **The net's finds are judged** (thread-local `FED_ASKING` around the net's and WC=2's askings). The journal-fed line
  now reads `... of the pages those askings found: first looks, told since their last look (ours, blocks handed out,
  hooked writers), late within the hold, missed (told once, longer ago than the hold / never told: ... 0 is the goal)`.
- **`VICTORY_TOLD_WC=2`** ("ask the kernel only over blocks told and not yet seen"). It is as `1`: the arena is cut
  from the submission's askings and answered from the journal, with the switch-on asking, the per-frame net, and the
  same fail-closed hooks. But wc's tells are **not noted**. At each drain, the kernel is asked (and what it finds noted,
  exactly as the old path notes it) about the 64 KiB blocks told since the drain before, plus those told at or before
  their bytes (ours, the half-float fill) at the drain before. It needs `VICTORY_LEDGER=1`, and it A/Bs by name like
  `1` (`VICTORY_TOLD_WC=2` with `VICTORY_AB=<s>,VICTORY_TOLD_WC`). Expected: journal notes fall from ~12k parts to the
  kernel's ~2k pages, and the copies take exact pages. Kernel MiB: the net's ~60-80 plus the told blocks' ~60-80 a frame,
  against the old path's ~600. The late writes are caught as in `1`, by the per-frame net (up to a frame late).
  **Numbers not measured.** The new lines show the asked blocks and askings per frame.
- **`VICTORY_TOLD_WC_PROBE=1`** (any build; works without the lock meter). Each wc page the net's askings find with no
  tell since its last look puts its 64 KiB block (16 a round at most) into `lockmeter`'s writer probe. Once a second,
  the probe makes them read-only for a frame and logs the writers' stacks: `F23 probe (VICTORY_LOCK_METER=1 or
  VICTORY_TOLD_WC_PROBE=1; copy #0: the told wc net's misses): ... TITLE run 0x...: armed n of m pages, faulted k: <n>
  pages by <thread> at <stack>`. The WC arena is plain PAGE_READWRITE private memory, which the probe arms. These
  stacks are what the "done with a block" producer needs: who writes WC buffers outside lock windows. **Not built:**
  that producer, which waits on the probe's answer.
- Not done: making `1`'s tells cheaper (0.86 ms a frame in `tell`).

**Own (item 4) gets the "done" signal.** Upload blocks are told again when their list is submitted
(`list.rs`, both detach paths, `ledger::told_submitted`, source `SRC_SUBMITTED`: after the bytes, once). This covers
a block that the title fills more than `hold()` drains after its hand-out.

### Item 3: H-V1 and `VICTORY_VIEW_SLOTS=verify|1`

**The hook.** Pattern (48 bytes, `told.rs` `CHUNKS_PATTERN`): one hit at 0x14014c7e5. The patch is at +0x1b =
0x14014c800, 16-aligned; its bytes are checked to be `mov [rsi+8],rax; mov sil,1`. `entry_jump` writes `jmp stub` plus
two `int3`. Branch targets nearby are 0x14014c7fc and 0x14014c807, outside the patch.
- Checked on the exe: rsp is 16-aligned there (4 pushes + 0x28). The function never addresses `[rsp+..]`, so its home
  area is free. After 0x14014c807 come only `lea rcx`, then the unlock 0x144d9dab0 (which reads only rcx), then
  `mov eax, esi`. The volatile registers are dead.
- The stub: `mov [rsi+8],rax; mov rcx,rsi; call chunks_told; mov sil,1; push [resume]; ret`.
- Its unwind information has no codes and chains (UNW_FLAG_CHAININFO) to the allocator's own function entry. That entry
  is found by `RtlLookupFunctionEntry` and re-based to the stub page: fail closed, so no entry means no hook.
- Native test (`chunkstest.rs`): a fake allocator with the real one's prologue and its unwind bytes from the exe's
  .pdata (`01 09 05 00 09 42 05 30 04 70 03 60 02 e0`). It checks the store, the map passed, `eax = esi` with `sil=1`,
  rsi restored by the allocator's pops, and `RtlVirtualUnwind` from inside the Rust callee and by hand at every
  instruction, through the chain to the caller. At the `ret` it gives the allocator itself behind the patch, then its
  caller.

**The classes.**
- `chunks_told(M)` takes V = `u8[M]` and P = `u8[M+1]`. For each chunk i, dest is `[M+0x18+0x18i]` and size
  `[M+0x20+0x18i]`. Each 4 KiB slot of `[dest, dest + size rounded to 4 KiB)` (64 KiB for large chunks) is marked
  virtual (i < V) or physical, clearing the other class.
- The masks are a u32 per 64 KiB page of the views (1 MiB for 16 GiB), covering both views at the same offsets.
- Unmapping and remapping (`watch::title_memory_unmapping`/`_remapped`) clear a page's classes.
- With `1`, a slot that goes from virtual to physical gives its CPU-view block's guard back, so it is armed anew.
- The geometry comes from the title's globals +0x9e1dac0/c8/d0, independent of `VICTORY_TOLD_VIEWS`.

**verify.** The guards are as today.
- A line every 5 s: `view slots (VICTORY_VIEW_SLOTS=..., H-V1 hooked ...)`. It gives maps told; chunks by class (small
  or large, virtual or physical, outside the views); pages with a class; CPU-view write faults per frame by their 4 KiB
  page's class (virtual chunks only = metadata; with a physical chunk; no class told), of those last two the ones from
  outside the title, and their top writers; **sized copies' (title buffers, not windows) 4 KiB pages over virtual
  chunks only: 0 expected**, with examples; and the self-test.
- With `VICTORY_TOLD_VIEWS=verify` too, a view fault in a page of virtual chunks only no longer sets its block's fault
  (counted as "metadata"). A missed view block whose last writer lies outside the title (Bink's decode) counts as
  "pending" (its tell is the plane flush's), not missed. Not built: a timed "pending, then late" check for Bink.

**`1`.** `watch::protect_alias`, for a CPU-view block with pages of virtual chunks only: `protect_alias_part` makes
only the other 4 KiB pages read-only, run by run. The block counts as guarded even when all 16 pages stay writable. If
any run fails, all are put back and the block is not guarded (as before). Counted on the slots line.

**Self-test on a real runtime section.** `victory-hle` `xmem::show` hands the section of its first successful view to
`ledger::runtime_view`. Once, with `VICTORY_VIEW_SLOTS`, that maps a view **of our own** of the same 64 KiB of the same
section, the way the runtime maps (placeholder + `MapViewOfFile3`). It makes the second 4 KiB read-only, asks
`VirtualQuery`, unmaps and frees. The title's views are never touched. Logged as `told: 4 KiB protection on a view of
the runtime's own physical section` and on the slots line.

### Item 4: own memory mode, re-read

What was checked:
- Every own writer: the zeroing in `Upload::new`, the hand-out in `allocate_upload`, `memory.rs` `take` (through
  `watch::wrote`), `merge` in `bring`, `fill`, `gone`, `map`, and landings through the `pagekinds::ours` chokepoint.
  Each tells after (or at) its write.
- Upload arenas made after the switch are journal-fed from birth. That is right: they are fresh, zeroed, and told.
- Switch-off: write-watch stayed on.

The one doubtful point was the hand-out hold: a list's block filled more than 6 drains after `allocate_upload`.
- In the round-9 verify, own found 0.5-0.7 pages a frame, all in the by-address arena. Round 10 fixed those (`merge`).
- Round 13 tells every upload block again at its list's submission (item 2 above). That closes the gap.
- Not checked live since round 10's fixes: own `1` has **never run**.

### Runs for the lead (diag build), and the lines that prove each mode is live

1. **Mode 1 with the round-13 fixes:** `VICTORY_LEDGER=1 VICTORY_LEDGER_WIDE=1`, A/B with
   `VICTORY_AB=5,VICTORY_LEDGER_WIDE`. Lines to look for:
   - `ledger: import slot ... hooked=true` ×3 and `... imports=3 ... unwind=true`;
   - `ledger wide: on`;
   - every 5 s `ledger net (...)`: finds outside the two bookkeeping classes should be 0;
   - `ledger: a caller of watch::writes asked about exempt memory ... caller=...`, once per place;
   - the meters' `fell behind and took only the blocks told since`.
   - For perf parity against round 12, add `VICTORY_LEDGER_NET_KB=0`.
2. **WC told 2:** add `VICTORY_TOLD_WC=2` to run 1's settings (or `VICTORY_AB=5,VICTORY_TOLD_WC` for the A/B), and
   optionally `VICTORY_TOLD_WC_PROBE=1`. Look for:
   - `told: on, journal-fed ... class="wc"`;
   - the `told journal-fed ...` line: the `(VICTORY_TOLD_WC=2) ... told blocks asked at the drains`, and `missed`
     (the goal is 0);
   - `told self-check` (the drains' told work);
   - with the probe, `F23 probe (...)` lines naming writers.
3. **View slots:** `VICTORY_TOLD_VIEWS=verify VICTORY_VIEW_SLOTS=verify` (no ledger needed). Look for:
   - `told: the resource chunk allocator's success path hooked (H-V1 ...) hooked=true`;
   - `told: the streaming views, for the resource chunks' slot classes`;
   - `told: 4 KiB protection on a view of the runtime's own physical section result=works...`;
   - `view slots (...)` with maps told > 0 and `sized copies' 4 KiB pages over virtual chunks only 0`;
   - `told verify views` with the metadata and pending counts.
   - Then `VICTORY_VIEW_SLOTS=1`: CPU-view faults should fall by the metadata share (about 340 title faults a
     frame, `re-view-writers.md` 3c). Check the picture, in a streaming burst and in a Bink movie.
4. **Own 1:** `VICTORY_LEDGER=1 VICTORY_TOLD_OWN=1` (A/B: `VICTORY_AB=5,VICTORY_TOLD_OWN`). Look for
   `told: on, journal-fed ... class="own"` and the journal-fed line's `missed` (0 expected).

### Risks for the next live runs (blunt)

- **The copy stubs changed shape** and are live in every ledger mode, verify too. A title thread is now inside our
  stub while memcpy runs. The stub is tested natively only. A wrong byte crashes at the first memcpy into the pool
  after the first drain.
- **The net tells what it finds.** If a copy's CPU side legitimately differs from title memory in a way not excluded
  here, the net "repairs" it with title bytes and can overwrite GPU data on the card. Excluded: mapped, in place,
  windows, changes-only, and pending shader ranges.
- **Stamps are new.** The descriptor heap's tracker and the other callers now see exempt pages written again. If any of
  them is costly per page, mode 1 gets slower by that much. The once-per-caller log line says who.
- **H-V1 is live once `VICTORY_VIEW_SLOTS` is set,** in verify too. It is a jump in the middle of a function, with a
  chained unwind into the game's .pdata. If `RtlLookupFunctionEntry` cannot find the allocator, it stays unhooked.
- **`VICTORY_VIEW_SLOTS=1` rests on an unproven premise:** that no GPU access reads bytes in a virtual chunk. Verify's
  sized-span count must read 0 first. Window copies over the GPU view are not checked (they cover whole cells). They
  will hold stale virtual-chunk bytes, which is harmless only under the same premise.
- **WC 2 and wc 1 both deliver the late writers up to a frame late** (the per-frame net). The old path does not.
- **The A/B copy check** now runs every 64th drain while desc mode 1 is on (it walks all copies' spans).
- The two bookkeeping classes in the net's finds will not be 0, by design.

## Round 12 (partial)

**The 5 ms creep.** It is not on the submitting thread. Its split is flat or lower on the round-11 build. Per frame, round 8 (wide-on-ab2) against round 11 (told-desc-ab2, off phases):

| meter | round 8 | round 11 |
|---|---|---|
| asking | 5.9 ms | 5.6 ms |
| lists' steps | 29.7 ms | 29.0 ms |
| refreshes | 15.4 ms | 14.7 ms |
| copies in the card's memory | 6.9 ms | 6.4 ms |
| ledger runs sent | 172 | 189 |
| ledger code on the submitting thread | 3.06 ms | 3.47 ms |

Old-path faults are lower too (elsewhere 1009 against 737 a frame).

What still ran on other threads with every told switch off was the where-meter's classification on every fault, asking and protection. It is now opt-in (`VICTORY_DISCOVERY_LEFT=1`) and otherwise costs one load. Whether it was the 5 ms is not measured; it may also be run-to-run variance between sessions.

**Not done this round** (context budget):
- item 2, WC net reconciliation and a done-with-block producer, or `VICTORY_TOLD_WC=2`;
- item 3, H-V1 / `VICTORY_VIEW_SLOTS`;
- item 4, review findings 2, 4 and 5 and the lesser ones.

Next step for item 2: split the net's finds by the page's last tell source and age, as the verify does, to see whether they are hand-out blocks the title keeps filling.

## Round 11: the round-10 regression, and the first review fixes

Built, both builds pass, not run.

### The regression: cause and fix

**Cause.** Round 10 added `told::by_allocation`, the census of "other private" memory by allocation. It ran on
**every kernel asking** of other private memory whenever any told class was on, even with `VICTORY_ASK_CENSUS`
unset. It called VirtualQuery each time.
- VirtualQuery walks the page tables to the end of the region to compute RegionSize. The guard code already measured
  this at 0.6 ms for the 174 MB heap.
- Inside the title's multi-GB private allocations that comes to about 8 ms per asking.

**Evidence from `bench-seriess-5080-gameplay-told-wc-ab`:**

| meter | slow run | healthy runs |
|---|---|---|
| "asking the write watch" on the submitting thread | 170-190 ms | 6-7 ms (ab2, and the round-9 descriptor A/B) |
| time inside the kernel | 3.1 ms | |
| "write-watch askings of a millisecond or more" | 19.2 a frame, 159.8 ms a frame (longest 29.3 ms) | |

That timer includes `ledger::kernel_found`, which is called between the kernel call and `slow()`. The regression is
in both phases because the told class is asked for in both phases.

**Fix.**
- `by_allocation` runs only with `VICTORY_ASK_CENSUS=1`.
- It looks an allocation up at most once per 16 MiB per 5 s window, through a cache.

**Self-check.** A new line every 5 s, "told self-check, ms a frame in told code (all threads)". It splits the time
into:
- kernel askings' checks;
- guard askings' checks;
- the drains' told work;
- tells.

A regression like this one shows there in one number.

**Round 9's descriptor A/B at ~72 ms in both phases.** Its asking was a normal 6-7 ms. The +17 ms is not explained by
the logs here; the self-check line will show whether told code is in it.

**WC "on"/"off" lines and "0 parts noted".** These are what the A/B produces. Each wc phase switches on (one
"told: on" line) and off. The journal-fed line prints per D/E mode, so a 5 s window spent mostly in wc-off phases
shows few or no parts noted.

### Review (`ledger-review.md`)

Fixed:
- **(1) Pool mode 1 not gated on its hooks.** Fixed: `POOL_HOOKS` holds mode 1 off, failing closed, unless all of
  these are in: the 3 allocator entries, the 3 imports, and the stubs' unwind registration. This also holds D/E and
  the told mode 1s off, since they need the pool's mode.
- **(3) The ledger's upload path not honouring "only changed dwords".** Fixed: in `compare_in`, a copy with
  `changes_only`, or with `VICTORY_SEND_CHANGED`, sends `dword_runs` with no joining across unchanged bytes.

Deferred to the next round. The review file was not fully worked through this round; the reason is context and time,
not a judgment that these findings are wrong.
- **(2) `watch::writes` callers other than the Shadow refresh.** By-address pages, textures and the descriptor
  heap's tracker can get a frozen journal answer for exempt memory. This needs each caller traced.
- **(4) Compare-before-send after a GPU overwrite of exempt memory.** It is mitigated: every known GPU-output site is
  in entries 4/5, which are holes, and 0x144e31ddb is CPU-filled (round 7). An exact "card wrote here" tracking is not
  built.
- **(5) memcpy, memmove and memset told before the copy.** This needs a call-through stub rewrite, its native test,
  and the rolling compare net.
- **The lesser findings:** the registration edge, descriptor regions treated as always clean once a copy exists, the
  performance items and the nits.

## Round 10: own and wc in mode 1 (journal-fed), late-miss analysis, census by allocation, discovery meter

Built, both builds pass, not run.

### Own: the missing writer

The 0xb37ac8000 misses come from `memory.rs` `merge()` (line ~546). It writes the by-address arena's dwords that
differ, and nothing told them. The directory's entry writes in `fill()` and `gone()` were untold too. All three now
go through `ledger::told_write`.

### Mode 1 for own and wc

The switches are `VICTORY_TOLD_OWN=1` and `VICTORY_TOLD_WC=1`.
- Each needs `VICTORY_LEDGER=1` and can be flipped live by its own name in `VICTORY_AB`.
- wc fails closed: it stays off unless both the unlock hook and the half-float hook are in.

The design is journal-fed, not D/E's views, so nothing of D/E changed. While a class is on:
- **No kernel askings.** Its memory is cut from every asking by `ledger::outside`. For wc that is the arena minus
  the `VICTORY_WC_ARENA_WINDOW` section window.
- **The journal answers.** `writes_since` answers that memory from the journal, via `ledger::untracked`.
- **Copies take told parts.** At each drain the class's tells are noted into the journal as 4 KiB parts
  (`watch::note_told`). Its copies then take exactly those parts through their unchanged old-path code.
- **The by-address arena** is still refreshed whole every frame, but it now takes only the noted parts.

How long a tell stays noted:
- ours: one drain more;
- blocks handed to the title: `hold()` drains;
- hooked writers: once.

**Switching on:** the mode is set first, then one kernel asking covers the whole class (`watch::ask_kernel_noting`).
That asking's ms is logged.

**Switching off:** `MEM_WRITE_WATCH` stays on this memory, so the next asking finds every page written meanwhile.

**The net:** every `VICTORY_TOLD_NET` frames (default 1, 0 = none) the kernel is asked about the 64 KiB pages told in
the last 64 drains. What it finds is counted on the "told journal-fed" line and judged by the verify lines. It should
be 0.

**Difference from D/E:** these copies take noted parts the way the old path takes them, as whole 4 KiB parts. That is
not compare-before-send.

### The late misses

Every own and wc miss is now counted by:
- who told the page last: never told, ours, a block handed to the title, or a hooked writer;
- how many drains ago.

A sample of misses is checked against the copies' spans.

There is no writer probe. Private memory gives no fault, and the one-frame read-only probe would need the fault
handler taught a new kind of block. That is not done.

### Census

"Other private" memory is now broken down by allocation (VirtualQuery). For the top 8 it gives base, protection,
askings, MiB and pages found.

### Discovery meter

A new "discovery left" line in the where-meter gives kernel askings, MiB asked, title write faults and blocks made
read-only, as totals and by class. The classes are C, D/E exempt, D/E holes, below the buffer, elsewhere, own, wc,
views and descriptors.
- It needs `VICTORY_LEDGER_WIDE` set to print.
- Guard waits stay on the host's asking line.

## Round 9: told classes beside the buffer (census, verify, descriptors mode 1)

New module `ledger\told.rs`. Default-off: when every switch is unset, the only cost is a load in `ledger::ours`, in
the fault handler and in `kernel_written`.

### Switches

| switch | values | what it does |
|---|---|---|
| `VICTORY_ASK_CENSUS=1` | diagnostics builds only | Every `kernel_written` call counted by kind of memory. It prints askings, MiB and 4 KiB pages found for: upload arenas, the by-address directory, the by-address arena, the WC GPU arena, other private memory. In the registered kinds it also gives who wrote the found pages: ours, the title in upload blocks handed to it, a hooked title writer, unknown. One line per 5 s per D/E mode. |
| `VICTORY_TOLD_OWN` | `verify` | Our upload arenas, directory and by-address arenas. They are registered at their `upload::reserve` call sites. `1` is not built and runs as verify. |
| `VICTORY_TOLD_WC` | `verify` | The title's 1,277 MB WC arena. It is registered by victory-hle's `wc_arena::map` site. |
| `VICTORY_TOLD_VIEWS` | `verify` | The streaming CPU and GPU views, from the title's globals +0x9e1dac0/c8/d0, read at a drain. |
| `VICTORY_TOLD_DESCRIPTORS` | `verify`, or `1` (needs `VICTORY_LEDGER=1`; A/B-flippable by name) | Regions A+B, `[placement, pool base)`. The placement comes from `descriptor::create_heap`, the pool base from `pooltable::pool()`. |

### Producers

- Every write of ours, through `ledger::ours`, as before.
- The upload zeroing (`upload.rs`) and the hand-out to the title (`list.rs` `allocate_upload`).
- `descriptor::record` (12 bytes) and `copy_simple` (count·32).
- Three entry hooks, installed only when wc or views verify is on. Each pattern is unique and 16-aligned on the exe.
  All three go through one generic stub. It keeps rcx, rdx, r8-r11, rax and xmm0-5, re-runs the replaced bytes and
  jumps back. The stub passes a native test with RtlVirtualUnwind.
  - Bink plane flush 0x14532f140: the 5 planes, told after.
  - Unlock 0x144e8abe0: `(L+0, L+0x18)` unless it is a read-back lock.
  - Half-float fill 0x145384fe0.

### Checks

A part is checked when the kernel or the guards find it written. Its verdict:
- covered: a tell came since the part's last check;
- late: a tell came within `hold()` before that check;
- missed: neither;
- first look: not judged.

The kernel check is in `watch::kernel_written`; the guard check is in `watch::guard`, which covers the views and the
descriptors.

The views record each title fault in the 64 KiB block it hits, and mirror it to the other view at the same offset.

Lines every 5 s, one per class:
- a headline of misses;
- covered by source, late and missed;
- misses by 16 MiB of address;
- for views and descriptors: the top missed writers. The A free link +0x4fb05b8 is labelled as bookkeeping.

Item 4: CPU-view faults by the kind of store, read from the writer's bytes:
- atomic (lock or xchg);
- a plain store at a small offset;
- a plain store;
- SIMD or rep;
- other.

The top 10 writers are listed.

Item 7: up to 4,096 sampled CPU-view fault pages, and their GPU-view twins, are checked against the union of
`shadow::spans()`. Those spans are buffers and windows; textures are not included. The line gives "in a copy's span"
against "in none".

At the views' registration, a one-time self-test makes a page-file section of 256 KiB, maps it, makes 4 KiB of it
read-only and asks VirtualQuery. It logs whether a 4 KiB page changed alone.

### Descriptors mode 1

A+B (cut in to 64 KiB) becomes exempt in `exempt_block`, `untracked`, `split`, `outside` and `cut_busy`:
- no guards (they are given back at the switch);
- no askings;
- no journal notes.

`sync_heaps` then finds nothing in A+B, and every write of ours there is already mirrored when it is made.

Mode 1 is refused while any host copy lies over A+B. A copy would take nothing there, so that is logged once and A+B
stay tracked.

The 1 Hz net reads 1 MiB of A+B slots a second, so all ~11 MiB are covered in about 11 s, at negligible cost. Each
slot's first dword must be one of:
- our record tag `vVIE`;
- 0;
- a free-link index (fewer than the slot count, or -1).

Anything else is counted and logged with its words.

### Not done

- **Own mode 1.** It needs the wide region set's views, segments and handover generalized to a second set, and doing
  that in a hurry risks the working D/E mode 1.
- **The F23 probes** that would name the writers of kernel-found misses in private memory. Own and wc misses are
  shown by 16 MiB bucket and sample address instead.
- **The WC title producers:** lock windows, and an IAT `[lo, hi)` widened to the arena. One far range would send
  every memcpy into Rust, so WC verify will show title CPU writes as misses.
- **Item-7 relevance against textures.**

### Risks for the first verify run

- The three entry patches go live as soon as wc or views verify is on.
- The view globals use this build's RVAs.
- Views verify allocates about 17 bytes per 64 KiB of view.
- The rest-re-note rule: blocks found "not clean" without a fault are counted, not judged.

## Round 8: the round-7 A/B never turned D and E on

### What the log shows

**D and E were never exempt.** In `bench-seriess-5080-gameplay-wide-on-ab\stderr.log`, line 1865 has this warning:

> `ledger wide: the copies of entries 0, 4 and 5 not all found ...: D and E stay on the old path`

The holes it lists are the fixed region, entry 4 and entry 5 ×2. Entry 0 is missing from that list.

- No `ledger wide: on` line follows anywhere in the log.
- Every wide meter line reads "mode 0", with every source at 0 ranges told. With the exempt list empty, nothing was
  told at all.

So all 69 phases ran the same configuration: pool in mode 1, D and E on the old path. The parity, the correct
picture and the p90 spread therefore say nothing about D and E.

**Medians over the gameplay phases (22-69, per frame):**

| meter | off | on |
|---|---|---|
| lists' steps | 29.5 ms | 29.85 ms |
| refreshes | 16.1 ms | 16.0 ms |
| refreshes known to copy nothing | 5,060 | 5,051 |
| asking the write watch | 4.6 ms | 4.6 ms |
| title bytes under flights' writes | 2.15 ms | 2.0 ms |
| copies in the card's memory | 7.05 ms | 7.0 ms |
| blocks made read-only | 174 | 174 |
| waiting for the guards | 5.8 ms | 5.55 ms |
| changing protections | 3.1 ms | 3.1 ms |
| kernel askings | 217 | 216 |
| the pool's ledger path | 4.55 ms (23.0 MB read as told) | 4.59 ms (22.6 MB) |
| frame median | 53.0 ms | 53.9 ms |
| frame p90 | 66.1 ms | 66.4 ms |

The p90 difference is pair-to-pair scene noise: the phases' medians are equal.

### Why registration refused

Entry 0's one copy is not carved from D or E. The layout function stores the result of its own allocation call
(0x140f83c30, at 0x140cc826a) into `[0x1477ae1d0]`, before its loop over entries 1-5. In that run the copy lay
outside D and E, and round 7 wrongly demanded it as a hole.

The fix: entry 0 is a hole only if its copy lies in D or E. A copy wholly apart from them needs none; one that
straddles them still refuses. If any entry is still missing, every copy as read is now logged. With this run's
addresses the exempt list would have been one range, `[0x5b60000, 0xca60000)`: 111 MiB, from just after the fixed
region to the end of E.

### Short-circuits for exempt copies (item 3)

**Already in place.** The refresh flush's known-clean look is `Shadow::nothing_new`. For exempt pieces it is
`View::clean`: a read lock, an epoch and sequence check, and two binary searches. A refresh step whose range is clean
goes no further.

**New.** `update_exact` and `update_wide` ask `clean` first, under the read lock. Before, every exempt piece took the
view's write lock, and the workers refreshing other pieces of the big copy waited on it. With D and E exempt, most of
the 174 MiB copy's pieces are of that kind. The result is the same; this saves lock waits on the workers.

**Not done: skipping refresh steps where they are queued.** Steps are queued while lists are recorded. That is before
the submission's drain, which publishes the tells for writes made up to the submission. A step skipped at queue time
would therefore miss writes told at its own drain. The check has to run when the step runs, which is where it is now.

**Not ledger work.** These do not depend on the ledger, so no ledger short-circuit can help them:
- hash and compare passes over card copies;
- title bytes under flights' writes;
- the step queue's "already queued" lookups.

### Where the old path still works (item 4)

There is a new meter, one line per wide mode every 5 s:

> `ledger wide mode {0|1}: where the old path still works, per frame (title write faults / blocks made read-only / MiB asked of the kernel)`

It splits these counts by class of memory:
- C (pool);
- D/E exempt;
- D/E holes;
- 32 MiB below the buffer;
- elsewhere.

It also lists the 8 busiest 16 MiB ranges with their classes.

It is fed by three hooks: `ledger::faulted` (already called for every title write fault), `watch::protect` and
`watch::kernel_written`. The last two are one line each in watch.rs. The 5,925 / 174 blocks made read-only and the
217 kernel askings above cannot be placed from that log: it has no per-range meter.

### Next run

Use the same A/B. Look for:
- `exempt memory while VICTORY_LEDGER_WIDE=1 is on [...]` with `copies=`;
- `ledger wide: on`, about every other phase;
- `ledger wide mode 1 ...`;
- the new where lines.

## Round 7: mode 1 for D and E (`VICTORY_LEDGER_WIDE=1`)

Built, offline-checked, not run. Both cargo builds pass, with no warning in a touched file. Unset, nothing is found
or hooked and the pool behaves exactly as in round 5.

### The two questions from the round-6 verify

**Writer +0x4e4b780 (3 E faults, "late fill, told 33 drains before").**
- It is not the flush helper. The helper is the 0x1e-byte leaf at 0x144e4b670. +0x4e4b780 is
  `mov [rax+rdx*4], ecx` in 0x144e4b690, the function laid out right after it.
- 0x144e4b690 has one caller, 0x144e4af00, the spec's "other GPU records" writer, which CLWBs a 0x5c-byte record.
- It runs only if bit 3 of `byte [r8+0xa4]` is set. It then appends dwords `(index | kind<<29)` to the array at
  `[r9+0x68]`, starting at index `[r9+0x14]`, and stores the new count back to `[r9+0x14]`. It never flushes.
- `[obj+0x68]` is the field that 0x144e31d70 (called from the culling path 0x1400317f0) fills from site
  0x144e31ddb: an E entry-1 top block of 4·`[obj+0x28]` bytes. The spec counted that site as the fifth strong GPU
  output, so round 6 skipped it and never told it. Its CPU fills therefore had only an older neighbour's tell in the
  same 4 KiB part, which is why they showed as "told 33 drains before".
- The cursor check's "untold, in allocations left to the GPU" bytes in entry 1 fit this.
- Fix:
  - 0x144e31ddb is no longer a GPU site. It is told at allocation, with the hold.
  - The writer's one call (0x144e4af37, unique) goes through a new stub. The stub tells exactly
    `[[obj+0x68] + 4·old, 4·(new−old))` after the writer returns (kind AFTER).
- Skipping that site in mode 1 would have left these lists stale on the card.

**The 87 slab block-level "late fill, no fault seen in the block, told 1 drain before".**
- These come from guard rests: `VICTORY_GUARD_REST`, on by default, 3 ms.
  - A block that a fault has just opened is left open, and "counts as written at each asking" until it is armed again.
  - Each such asking notes the block with no fault behind it.
  - The write that opened the block was told, and covered at the previous note. That is why the newest tell is
    exactly the segment current at that note ("1").
  - The re-note itself has nothing new in it.
- Slab blocks are written all the time (copy-on-write updates and free links), so they rest most often.
- At most, some are untold CPU-only writes into a block that is already open (free links, which no fault can
  attribute).
- They are not GPU-relevant misses. In mode 1 they cannot occur, because exempt blocks are never guarded.
- To check: with `VICTORY_GUARD_REST=0` they should vanish.

### GPU sites (verify and mode 1)

There are now six GPU sites, all in entry 4 (D):
- 0x144e31d9d, 0x144e31db6, 0x140b87e20 and 0x1435d398e, the strong ones;
- 0x1435c776d and 0x1403de965, the two candidates.

The two candidates count as GPU outputs because the CPU does nothing with their blocks except pass them on:
- `[0x1487ba5c0]` has 5 references. They store it, test it, and pass it with a 4-byte stride to the binding calls
  0x140a71dd0 and 0x144d9dcc0.
- `[rsi+0x48]` is only compared in 0x1403dea00.

Each 12-byte call context was checked unique among the 202 wrapper calls on the exe.

### What is built

**Switch.** `VICTORY_LEDGER_WIDE=1` needs `VICTORY_LEDGER=1`; without it, it warns and stays off. In diagnostics
builds it can also be flipped live with `VICTORY_AB=<s>,VICTORY_LEDGER_WIDE` (`crate::ab`).
- D and E are on only while the pool's mode is 1.
- The mode changes only at a drain (`wide::decide`), right after the pool's mode.
- It turns on only if every producer is hooked: flush helper, both ring calls, index, list and the three imports.

**Exempt ranges.** These are D and E minus the holes, widened outward to 64 KiB lines. They are logged as
`ledger wide: exempt memory while VICTORY_LEDGER_WIDE=1 is on [...]` with the holes listed.
- The holes stay on the old path, guarded and asked exactly as today:
  - the D fixed region;
  - every copy of entries 0, 4 and 5, read at registration from the layout's copy table and copy counts (core +0x9e
    and flip +0x12, checked on the exe).
- Entry 0 is a hole because it holds CPU-only objects and the old path uploads it today.
- Entries 4 and 5 are holes; the reasons are in (a) below.
- Registration waits for entry 5's last copy to be set. If any of the three entries is missing, nothing is exempt.

**Producers.** These are as in round 6, plus the list hook. Wide tells carry a source tag (bits 56–59). A full ring
now spills into a bitmap of D and E (4 KiB parts, held as allocations) instead of losing the tell.

**Segments.** D and E have their own store (`STORE_W`), published at every drain in both A/B phases. Pool views never
read it.
- Allocations are held `hold()` drains.
- Memcpy tells are held 2 drains.
- Tells that come after the write (flush helper, index, list) are published once, because they are already complete.

**Views.** Each copy's `View` now has a pool state and a separate D/E state. The routing is by address:
- `ledger::split` now returns D/E pieces as well.
- `update_exact` sends D/E pieces to `Shadow::update_wide`.
- `clean` routes the same way.

The D/E state works like the pool's: told runs are compared with the CPU side, and only the 64-byte lines that differ
go up.

**Old-path removal.** `exempt_block`, `split`, `outside`, `untracked` (it now returns the lowest exempt range met)
and `cut_busy` include D/E while it is on. As a result, exempt D/E memory gets no guard, no write-watch asking and no
journal note. A copy that straddles exempt and non-exempt memory is split into pieces, as for the pool.

**Meter.** One line per wide mode every 5 s: `ledger wide mode {0|1|2} ...`. It reports, per frame:
- ranges told, and KiB, per source: flush helper, ring, memcpy, index builder, list writer, others;
- parts spilled to the bitmap;
- segment runs and KiB;
- KiB read as told, KiB that differed and went up, runs sent, KiB taken whole;
- handover bytes and views, and views begun anew;
- ms in the copies' D/E path, and submitting-thread ms;
- refreshes of copies wholly in exempt memory, straddling it, or outside it, plus distinct copies of each kind in
  the window;
- allocations of the GPU's sites that landed in exempt memory (0 expected).

### (a) Exclusion of what the GPU writes

- **The GPU sites are holes.** All six sites allocate in entry 4. Entry 4 has one copy, so the same bytes are a CPU
  block one frame and a GPU block the next, and a drain cannot order a tell and a GPU allocation made on different
  threads within one drain period. Entries 4 and 5 (D's) are therefore holes, and no GPU-output allocation lies in
  exempt memory. A meter counts any that does.
- **Untold bytes never go up.** In exempt memory, a told run goes up only where title memory differs from the copy's
  CPU side. Under NO_BACK, the CPU side holds what the title last wrote and never holds shader output. So a byte the
  CPU did not write since the copy last took it never goes up, whatever the card wrote there. This is the rule
  "never upload title bytes over ranges the card wrote since their last told CPU write".
- **Why declared ranges are not used.** `gpu_writes` keeps no ranges under NO_BACK, only byte counts. Its
  declarations are "may write" ranges over the raw view of C+D+E, 376–411 MB a frame in the round-6 log. Cutting
  tells by them would drop every CPU tell.

### (c) The first take: lazy, and why it is exact

**The rule.** At the drain that turns D/E on, three things happen in order:
1. The old path asks once over the exempt ranges (`watch::writes`), before they count as exempt. The kernel's and
   the guards' knowledge, including blocks opened since their last asking, goes into the journal.
2. The number of the last wide segment is recorded.
3. The mode flips.

From then on, exempt blocks are never noted and their takes are not stamped. The journal and each copy's
`copied`/`ranged` stamps therefore stay frozen as of the switch. Any copy's D/E view, whenever it first syncs, begins
with:
- `whole`: the pages that copy was owed (`Shadow::old_owed`). These are pages never taken, or noted after the asking
  the copy last took them after, which is take_stale's rule.
- every wide segment from the switch drain's own onward. That segment includes everything still held from earlier
  drains.

**Why it is exact.** Up to the asking, the old path knew every write; that is its own correctness. After the asking,
every write is told and published in the switch's segment or a later one. The only exception is an allocation fill
more than `hold()` drains late, which is the same assumption the pool makes.

**What it costs.** No 147 MiB take. The first refresh takes only what the old path would have taken next anyway.

**Fallbacks.**
- A view that fell more than 1024 segments behind, or has more than 2^18 runs pending, takes its exempt memory whole.
  This is counted as "begun anew".
- The guards are given back 32 MiB a drain. Until then a write into a still-guarded block faults and is let through,
  as usual.

**ASK_ONCE caveat.** The asking is not cut short by a previous submission's ask-ahead, because `ask_ahead_done`
clears it. That holds unless `VICTORY_ASK_ONCE` keeps it (off in these runs).

### Offline checks

- All patterns were checked unique on the exe: list writer, list call, copy table and copy counts, and the two
  candidates' contexts.
- `gen_wide.py` now includes the list stub at 0x6c0 (71 bytes) and checks its words.
- `widetest.rs` passes all checks, including the new list-stub ones:
  - flag set: `listed(obj, old)`, with rcx, rdx, r8 and r9 kept into the writer;
  - flag clear: r9 is never read (an invalid r9 was passed);
  - rax kept;
  - rsp%16 = 8 at both calls;
  - RtlVirtualUnwind through the stub.

### Running it

Set `VICTORY_LEDGER=1` and `VICTORY_LEDGER_WIDE=1`. For an A/B run, set `VICTORY_LEDGER=1` and
`VICTORY_AB=<s>,VICTORY_LEDGER_WIDE`. Log lines to look for:
1. `found by their bytes (6 GPU-output sites, 2 wrapper calls, 1 index call, 1 list call expected)`
2. `... and the list writer's call hooked` with `list=true`. No `stays off` warning should appear.
3. `tracked ranges`, then `exempt memory while VICTORY_LEDGER_WIDE=1 is on [...]`, which lists the holes.
4. `ledger wide: on (...)` with `asked_ms`.
5. Every 5 s: `ledger wide mode 1 ...` and `ledger mode 1 ...`.

### Risks (blunt)

- **Completeness.** Mode 1 is only as good as verify's completeness. An untold CPU write into exempt D or E is never
  sent, and stays stale on the card. Writes into a block that is already open cannot be seen by verify at all.
- **Late fills.** A fill more than `hold()` (6) drains after its allocation is lost.
- **The list hook is new.** It is live-untested: its flag test copies the writer's own first test, and it reads
  `[r9+0x14]` and `[r9+0x68]`.
- **If the GPU also writes 0x144e31ddb's block.** The CPU's tells there are compared, so shader output survives
  except where the CPU rewrote it. A later CPU value equal to the stale CPU side over shader output would not go up.
- **Holes are read once, at registration.** If the layout moves later, the holes are wrong. Watch the meter's GPU
  allocations in exempt memory: it must stay 0.
- **Switching off (A/B) causes a hitch.** The exempt blocks come back unguarded and not clean. The old path's first
  asking finds all of D and E written, and every copy takes ~147 MiB whole once, a hitch of tens of ms. The A/B
  phase's first second is left out of its figures.
- **Switching on costs one asking of 147 MiB**, plus re-arming and then opening the guards over about 5 drains.
- **Volume.** The flush helper re-tells whole bottoms of entries 1–3 at frame end, and each is read and compared once.
  More calls go into Rust than in verify.

## Round 6: the wide range (D and E), verify only

The switch is `VICTORY_LEDGER_WIDE`. It is independent of `VICTORY_LEDGER`:
- unset or `0`: off. Nothing new is found, hooked or tracked, and the pool behaves exactly as in round 5.
- `verify`: D and E are tracked and checked. They stay on the old path (guards and journal); nothing about the
  copies changes.
- `1`: not built. It logs a warning and runs as `verify` (see "Not done" below).

It can run alone or together with `VICTORY_LEDGER=verify` or `1`. When it runs alone, the pool is not made exempt,
and MODE stays off.

Specs: `re-ring-hooks-spec.md`, `memcpy-callers.md`, `re-other-uploads.md`.

### Files touched this round

- `ledger\wide.rs` is new. To revert, delete it along with `ledger.rs`.
- `ledger.rs`:
  - `mod wide`.
  - `told_kind`, with the three kinds: ALLOC is held, AT_WRITE is held for 2 drains, AFTER is published once and not
    held. In the pool, AFTER counts as AT_WRITE.
  - Wide parts go into the same write rings. A full ring counts them as lost: meter counter 25, "wide parts lost
    to a full ring". Pool entries still spill to the bitmap.
  - New externs: `victory_ledger_flushed`, `victory_ledger_ring` and `victory_ledger_index`.
  - `drain_with`:
    - runs when either switch is on;
    - splits the rings into pool and wide;
    - `wide::register` runs at each drain until it succeeds;
    - `wide::drain` runs after the pool's verify;
    - `wide::lines` runs every 5 s.
  - `faulted`, `noted` and `bounds_changed` also cover the wide ranges.
  - Words 12–20 and three stubs: 0x500 CLWB, 0x600 ring, 0x680 index. Their unwind info sits beside the others'.
- `pooltable.rs` (backup is round 1's):
  - `rip` is now pub(crate);
  - `find_all` is a one-pass multi-pattern scan;
  - new `calls_to`, `redirect_call` and `entry_jump`, both of the latter patching with cmpxchg16b in one 16-byte
    slot;
  - the bookkeeping scan gained the slab free-link writer 0x145244d50, with its window widened to 40 bytes.
- No other file changed this round.

### Found by their bytes: each pattern unique on `game_scarlett_master.exe`

Every pattern is checked with `wide_pats.py` and `wide_chk.py` (scratchpad):

| Pattern | Address | What it yields |
|---|---|---|
| D/E globals copy | 0x145eb2480 | `[0x1475df148]`/`[..170]` D, `[..150]`/`[..178]` E |
| frame-end flush job | 0x142678250 | slab slots `[0x1477ae390]`/`[..398]` (at +0x41/+0x3a) |
| ring core | 0x140031e30 | current bases 0x1477ae310 (+0x89), cursors 0x1477ae340 (+0xb0) |
| flip | 0x1426784b0 | sizes 0x1477ae260 (+0x69) |
| D slab pop | 0x144f3fad0 | pool pointer 0x148f237c8 (+0xc) |
| flush helper | 0x144e4b670 | the CLWB hook point |
| ring wrapper (bottom) | 0x144e333d0 | call of the core at +0x14 |
| ring wrapper (top) | 0x144e319c0 | call of the core at +0x16 |
| D index-table builder | 0x144f3f640 | one call site, 0x14008fc48 |
| slab free link | 0x145244d50 | bookkeeping writer, class (a) |

At run time, the code also checks that:
- both wrapper calls target the core;
- exactly one call of the builder exists;
- the five GPU-output sites are found.

The GPU-output sites are matched by the 12 bytes before each call, and each 12-byte context is unique among the
202 wrapper call sites. Their return addresses are 0x144e31d9d, 0x144e31db6, 0x144e31ddb, 0x140b87e20 and
0x1435d398e.

The fixed-region slots and the D slab slots are not searched for. They are read as offsets from the slab slot:
- fixed region at −0x10/−0x8;
- D slab at −0x98 (u64) and −0x90 (u32).

These offsets match the layout function 0x140cc8170, which writes all six slots.

The disassembly confirms three more facts:
- The wrappers pass exactly 5 arguments; the 5th is a dword.
- The core reads only its entry `[rsp+0x28]`.
- 0x144f3f640 takes no stack arguments.

### Hooks

- **Flush helper.** Its first instruction (`lea rax,[rdx+rcx-1]`, 5 bytes) becomes a jump to the CLWB stub.
  - Fast path (no call): ranges outside the union of C, D and E, and the slab region's whole-region flush at frame
    end (rcx == slab base and rdx == slab size, the call that is dropped).
  - Otherwise it saves rcx, rdx, r8–r11 and xmm0–5, calls `flushed(rcx, rdx)` (kind AFTER), restores them, redoes
    the `lea`, and jumps back to +5.
- **Ring core.** The wrappers' two `call core` instructions are redirected to the ring stub. It:
  - copies the 5th argument;
  - keeps the size;
  - calls the core;
  - if rax ≠ 0, calls `ringed(rax, size, site, entry)` and returns the core's rax.

  `ring()` skips allocations from the five GPU sites and counts their bytes per entry. Every other allocation is
  told as ALLOC, with the hold.
- **Index builder.** Its one call site is redirected to the index stub. It calls the builder, then `indexed(eax)`,
  and returns the builder's rax. `index()` computes the slot as `[[pool]+0x10] + (idx & 0x3fffff)·0x30` and tells
  0x30 bytes, kind AFTER.
- **Copy-on-write.** The slab copy-on-write memcpy at 0x144f3f877 goes through the import stubs, whose `[lo, hi)`
  test now spans C to the end of E. This also applies to every other memcpy, memmove and memset into D and E.

### The tracked ranges: a list with holes

Registration waits for D and E to be set and for the layout to have filled the slab slot. It then builds:
- D, minus the fixed region (a hole: 0x1450ebad0 writes it cell by cell, so it stays on the old path), with the D
  slab as its own region, "slabs";
- E, with the slab region as region "slabs".

That gives at most 8 ranges, logged as `ledger wide: tracked ranges (verify) [...]`. The log line also shows:
- whether D and E are contiguous;
- whether the pool ends where D begins;
- which of the layer's graphics-buffer copies (`shadow::spans`) covers D through E. This is the cross-check.

Allocations at the GPU-output sites are not told, so verify can only show them as missed. GPU writes cannot fault on
the CPU's guards, so faults are not affected. A journal note in a block the GPU rewrote is counted as (c). The cursor
line shows how much of that comes from the skipped sites.

### Verify for the wide range

This works like the pool's verify, but on the wide segments (numbered separately) and with a 4 KiB told map over
D to E. Every 5 s it logs:
- One line per region (D, E, slabs): `GPU-relevant misses (b+c): N of M faults`, followed by:
  - parts and whole blocks;
  - covered;
  - told-and-renoted;
  - classes (a) bookkeeping, (b) late (by 1, by more) and (c) never told;
  - title write faults and their classes;
  - the lateness buckets.
- One line with the top-10 missing writers and the top-5 never-told writers (c), each tagged with its region.
- The cursor cross-check, one entry per sub-buffer (0–3 E, 4–5 D). A frame ends when an entry's base changes, its
  lo goes back, or its hi goes forward. At that point, the used span `[base, base+lo) ∪ [base+hi, base+size)` is
  compared with the union of what was told inside the entry during that frame. The line reports used and untold
  KiB per frame, and how much of the untold was the GPU sites' (skipped).

Bookkeeping, class (a), now has 5 writers: 2 page takes, 2 fence records, and 1 slab free link (0x145244d50).

### Offline checks this round

- Pattern uniqueness and offsets on the exe, as listed above.
- `gen_wide.py` disassembles the three stubs' bytes from `wide.rs` and checks every rip-relative word and branch
  target.
- `widetest.rs` runs all three stubs natively, with fakes for the helper's rest, the core, a wrapper as the game
  has it, and the builder. It covers:
  - the fast and slow paths and range edges;
  - the dropped whole-slab flush;
  - rax = rcx+rdx−1 into the rest, and every volatile register and xmm0–5 kept;
  - rsp%16 = 8 at each call;
  - the 5th argument reaching the core;
  - `ringed`'s site and entry;
  - rax kept, ecx = eax;
  - RtlVirtualUnwind through each stub while a Rust callee runs.

  All checks pass.
- Both cargo builds pass. The diag build has no warning in a touched file. The release check shows only the old
  `POOL_ASKS`/`frame` warnings.

### Not done

Mode 1 for D and E is not built. It would need:
- A consumer that sends what is told in D and E without the old path. Under NO_BACK, the shader writes into D and E
  must never be overwritten by a CPU copy. So the GPU-output allocations must be excluded exactly: the five sites
  plus the candidates 0x1435c776d and 0x1403de965, still unconfirmed, and anything else the GPU writes.
- A whole first take of about 147 MiB.
- A hold for D allocations against the GPU's use.
- Holes handled in the views.
- Verify showing (b+c) near zero over a long run.

### Risks for the first live verify run (blunt)

- **The hooks run live.** The flush helper's entry, both wrapper calls and the index call are patched in the
  game's code. A wrong byte crashes the game, not the layer. The stubs are tested only against fakes.
- **Volatile registers through the ring stub.** The ring stub does not keep them across the core call; it relies
  on the wrappers being ordinary functions, which the disassembly shows they are. `flushed` and the CLWB slow path
  do keep them.
- **More calls into Rust.** Every memcpy, memmove or memset into D or E, every flush-helper call and every ring
  allocation now calls into Rust. Expect a visible frame-time cost, and possibly full rings. The meter's "wide
  parts lost" count shows this; lost parts make verify report false misses.
- **Large tells.** Bottom-of-frame flushes (other than the whole slab region) can tell large ranges.
- **Only five GPU-output sites are skipped.** Any other GPU-written allocation is told, which is harmless in
  verify but would be fatal in mode 1. Its journal notes show up as (c).
- **Derived slots.** The fixed-region and D slab slots come from offsets, not patterns. If they are wrong, the hole
  is wrong, and the registration sanity check drops them (no hole, no slab region), with a log line.
- **Registration timing.** If the layout never runs, nothing registers and no wide lines appear.
- **Scan stall.** The one-time pattern scan stalls for about 0.2–0.5 s at the first drain.
- **Approximate cursor check.** It samples cursors at drains, not at the flip, so the last allocations of a frame
  can be missed or counted in the next frame.
- **Pool changes when both switches are on.** The pool then also receives the flush helper's tells: more told,
  never less. To measure the pool exactly as in round 5, leave `VICTORY_LEDGER_WIDE` unset.

### Running it

Set `VICTORY_LEDGER_WIDE=verify`, optionally with `VICTORY_LEDGER=verify`. Lines in order:
1. `ledger wide: found by their bytes (5 GPU-output sites, 2 wrapper calls, 1 index call expected)`
2. `ledger verify: bookkeeping writer, class (a)`, ×5
3. `ledger wide: the flush helper, the ring wrappers' calls ... hooked` (expect `clwb=true ring_calls=2 index=true`)
4. `ledger wide: tracked ranges (verify) [...]` (check `contiguous`, `pool_end_is_d` and `graphics_buffer`)
5. Every 5 s:
   - `ledger wide verify, region D|E|slabs, ...`
   - `ledger wide verify, last 5 s: top missing writers ...`
   - `ledger wide verify, cursors ...`

Warnings to look for:
- `a pattern is not unique`;
- `not every wide hook is in`;
- `not all 5 bookkeeping writers found`;
- the meter's wide-lost count.

## Round 5: the drain's cost, and what mode 1 still costs

The run was `bench-seriess-5080-gameplay-ledger-on-ab2`. Figures are medians of the one-second meter lines that lie
wholly inside a phase: 113 off, 114 on. Each phase is closed by its own phase line. The script is scratchpad
`ledger\phases.py`.

| per frame, submitting thread | off | on |
|---|---|---|
| asking the write watch | 10.8 ms | 10.15 ms |
| ...of it "finding what to ask" (holds the drain) | 7.5 | 7.2 |
| lists' steps | 28.4 | 35.1 |
| ...refreshes | 13.7 | 21.65 |
| ...known to copy nothing | 5025 / 5815 | 5018 / 5812 |
| copies in the card's memory: ranges, ms bytes taken / sends | 3218, 3.31 / 2.5 | 2988, 2.89 / 2.5 |
| all threads: kernel askings / MB | 221 / 1018 | 219.5 / 1019 |
| all threads: blocks made read-only | 300 | 167 |
| all threads: waiting for the guards / changing protections | 6.5 / 4.8 ms | 3.55 / 2.8 ms |

A run with no ledger at all (`...-graphics-noback-ab2`) spends 0.5-0.9 ms a frame "finding what to ask".

**The drain.** The drain costs about 6.5 ms a frame on the submitting thread, in both modes, because it also runs in
the off phases.
- The ledger line said 11.6 ms. It also counts the re-askings' drains, and it was mixed across phases.
- Its cost was roughly a fixed ~0.25 ms per drain plus ~0.27 µs per ring entry: 27.7k entries cost 11.6 ms and 11.7k
  entries 6.6 ms, at 17 drains a frame.
- **Not measured, inferred.** The fixed part fits the page-state diff, which read 3 words of every page record, two
  cache lines that the title's threads write all the time (refcounts on every addref), at every drain. The rest fits
  sorting and normalizing unjoined runs. The new sub-timers will confirm or refute this.

**Mode 1's remaining 3.4 ms.** Mode 1 spends +8 ms in refreshes. Mode 1 took about 8 refreshes a frame through the
ledger, and they read 26.5 MB "as told" in all, about 3.3 MB each, on one worker each: 7.4 ms of copy path. The
submitting thread waited for them. Mode 1 saves about 3 ms of guard work on all threads, and the drain is no
different between modes.

**Item 3: what mode 1 saves in guards and asking.** Guard work dropped by about the pool's share:
- blocks made read-only, -133 a frame (-44%);
- waiting for the guards, -2.95 ms;
- changing protections, -2.0 ms.

Kernel askings did not change. The pool is view memory, which the kernel was never asked about. Write-watch asking on
the submitting thread fell only 0.65 ms, because most of it is "finding what to ask", which holds the drain in both
modes. The pool's guard work was mostly on title threads (faults) and workers, not on the submitting thread.

**What changed**
- **Producer (`told`).** A write told at the moment of writing that lies inside the block the thread was given last
  is not pushed, while that block's hold still covers it (`DRAIN_NO + 3 <= d + hold()`; argued in the doc comment).
  That is the upload helpers' memcpy into the block they just allocated. Not pushed copies are counted.
- **Drain.**
  - While a ring is read, runs that lie within 512 B of the one before are joined straight away. A thread's blocks
    come one below the other.
  - Every list is then sorted and joined across 512 B in place (`join`), and so is the segment.
  - Held sets are kept joined.
  - Page states are read every 4th drain, the state word only (`pooltable::state`).
  - Joined segments mean views read and compare the gap bytes (≤512 B) too. That is harmless: they are title bytes,
    compared before they are sent.
- **Views.**
  - "Is this range clean", asked by every refresh on every worker, runs under a read lock while the view is up to
    date.
  - Bringing a view up to date merges the new runs into the pending ones in one pass (`merged`) instead of sorting
    everything again. It is joined across 512 B, which also bounds the pending list.
- **Copies (`take_told`).** More than 1 MiB to read is cut into 256 KiB pieces on the wide workers (`compare_in`), as
  `take_all` does for the old path, with one dirty-list call at the end.
- **Meter.**
  - The meter now keeps its counters per mode and prints one line per mode that had drains, with that mode's frames:
    `ledger mode N (...), F frames, per frame: ...`.
  - The line has: entries a drain, copies not pushed, runs a drain after joining and in the segment, drain ms each and
    a frame, split into rings, page states, and joining and publishing.
  - It also has the copy path, and the submitting thread's time in ledger code. That is the drains, plus, with
    diagnostics, view checks and ledger refreshes on threads that drain.
- `join` and `merged` were checked against a model in 20,000 random cases. Both builds pass with no new warnings.

**Expected, not measured.**
- Drains: from ~0.4-0.7 ms to about 0.1 ms each, about 1.5-2 ms a frame. The line's split will show whether the
  states or the joining dominated.
- Refreshes in mode 1: the 3.3 MB reads spread over the workers. I expect the +8 ms to fall to about 1-2 ms.
- Net: I expect mode 1 roughly even with off, or better. Separately, both modes are about 5 ms faster than armed
  round 4, from the drain.
- **Not done:** moving the drain off the submitting thread (item 1f). If the split shows the rings dominate, that is
  the next step.

**Ordering argument for 1f, for when it is needed.** A list's bytes are written, and told, before the list is closed;
the list is closed before its submission starts. So a segment published by a helper after the submission's start
would have to be waited for. The submission would take the helper's sequence number after making the helper drain
everything pushed before its start: a barrier. A free-running helper gives no such guarantee.

## Round 4: why mode 1 was 13 ms a frame slower, and the fix

The run was `bench-seriess-5080-gameplay-ledger-on-ab`: `VICTORY_AB=5,VICTORY_LEDGER`, `VICTORY_LEDGER_HOLD=6`, 69
phases. Each phase line closes its phase, and the layer's "preparing" meters come once a second. I compared phase 41
(on) with phase 42 (off), next to each other in the same scene, using only meter lines wholly inside each phase. Other
pairs look the same.

| per frame | mode 1 (on) | off |
|---|---|---|
| frame time, median | 69.1 ms | 57.5 ms |
| copies in the card's memory (submitting thread) | 19.9-20.0 ms | 7.7-7.8 ms |
| ...ranges | 35,000-36,800 | 3,200-5,700 |
| ...gathered / bytes taken / sends and hash passes recorded | 1.9-2.3 / 7.4-7.9 / 8.3-8.8 ms | 0.44-0.48 / 3.3-3.6 / 2.5-2.65 ms |
| bytes of submissions' own sent up (`SEND_OWN`) | 56-59 MB in ~14,000 runs, ~530,000 scatter words | 41-44 MB in 660-810 runs, 20-39k words |
| refreshes on the submitting thread | 19.1-19.2 ms | 12.9-14.5 ms |
| refreshes known to copy nothing | 5172 / 6011 | 5162-5210 / ~6000 |
| asking the write watch | 8.3-8.5 ms | 9.8-11.3 ms |
| ledger, copies "taken as told" | 26,587 KiB | (none) |
| ledger, segment | 1,885 KiB in 1,911 runs, 17 drains a frame | |

**Cause 1 (confirmed): the hold re-sent every range at each of its 6 drains, unchanged.**
- A segment is ~1.9 MB at hold 6, so ~0.3 MB a drain is new, ~5.3 MB a frame.
- The graphics copy took 26.6 MB a frame "as told". So every told byte was copied, and its run appended to the
  card's dirty list, about 5 times more than needed.
- That is where the extra 30,000+ card ranges a frame come from, and with them the ~14,000 `CopyBufferRegion` runs and
  ~500,000 scatter words.
- Every stage of the card path grows with it: about +12 ms. This was your suspicion (b).

**Cause 2 (confirmed, part of the same): one dirty-list call per told run.**
- About 35,000 `card_changed_runs` calls a frame, each taking `card.dirty`'s mutex on several workers, and the same
  number of `copy_mapped` calls.
- The submitting thread's refresh time grows about 5 ms. This was suspicions (a) and (e).

**Refuted:**
- (c), the fast path: known-clean refreshes are the same in both modes, 5172 and 5162-5210.
- (d), every shadow consuming every range: "taken as told" matches one copy taking ~85% of all published bytes. So in
  practice one shadow, the 174 MiB graphics copy, takes the ranges. Views find their part of a segment by binary
  search, not by a linear scan.

**What changed**
- **Repeats send nothing** (`Shadow::take_told`). For each refresh of exempt memory:
  - the told runs are joined into spans across gaps of up to 512 B (`ledger::READ_GAP`);
  - each span is read once and compared with the copy's CPU side (`lines_changed`: equal kilobyte lines are passed
    by memcmp, differing 64-byte lines are marked);
  - only differing lines are stored, joined into runs across gaps of up to 256 B (`ledger::SEND_GAP`);
  - those runs are handed to the dirty list in one call.

  This is correct because the CPU side is the card side's reference: no shader writes the pool. A repeat whose bytes
  did not change costs a read and a memcmp and sends nothing. Windows that are mapped card memory are copied as
  before, not read back. `lines_changed` matched a model in 20,000 random cases.
- **The hold depends on how a range was told.** Ring entries now carry a kind bit (`AT_WRITE`):
  - Allocations (allocator stubs, `victory_ledger_wrote`) are held `VICTORY_LEDGER_HOLD` drains, **default now 6**.
    Round 3 still saw the +0x325b4f0 writer up to 3 drains late at 3, and repeats are now cheap.
  - Ranges told at the write are held exactly 2 drains: the one that takes them and the next submission's. These are
    the import stubs, which now call a new `victory_ledger_copied`, `title_wrote`, our own writes and the trailers.
    The second drain is there because the import stub reports just before the copy.
  - The spill bitmap counts as allocations.
  - A re-asking's drain publishes what is held and does not count down.
- **The ledger line now also prints:**
  - new KiB a frame before the hold;
  - ms in drains;
  - refreshes that took something;
  - views that read segments;
  - of the told KiB, how much differed and went up, and in how many runs;
  - ms in the copies' ledger path, summed over threads.

  These are always on in verify and 1; no separate diagnostics line was needed.

**Expected effect, not measured.**
- Card ranges should fall from ~35,000 to roughly the new runs: about 320 a drain before joining, so ≲5,000 a frame,
  as in the off phases. "Copies in the card's memory" should drop by about 12 ms.
- The refresh path should go from 35,000 small copies plus lock calls to ~17 × (joined spans) reads and memcmps of
  ~27 MB a frame, spread over the wide workers, plus one dirty-list call per refresh. I expect it near the off-phase
  13-14 ms.
- Mode 1 keeps its ~2.5 ms saving in asking the write watch.
- Net: I expect mode 1 between about 2 ms faster and 2 ms slower than off.
- **If it is still slower,** read the new fields: "of the told KiB ... differed" should be about a sixth of "taken as
  told", and "ms in the copies' ledger path" should be a few ms. If the second is large, lower the hold by giving the
  +0x325b4f0 writer its own hook instead.

## Round 3 (after the second verify run)

Round 3 changes are all in `ledger.rs`:
- `Ring.faults` and the drain's ring order;
- `hold()`, whose default is now 3;
- `Counts.renoted` and the note check;
- `describe()` and `verify_line()`.

Both builds pass; nothing has been run yet.

**1. The 9+ "late fills" were most likely a verify artifact.** I believe I caused it in round 2, when faults got their
own ring.
- **The writers.** Each one writes a block that a hooked call reported a moment earlier:
  - `+0x4d9f25f`/`+0x4d9f264` are the inline `vmovups` stores of upload_cb2 (0x144d9f200). The destination is `rbx`,
    which comes from its own `call 0x144d9f3e0` at 0x144d9f22f (alloc + addref → 0x144d9f400 → slow path → the hooked
    fast-path thunk). The stores follow 7 instructions later.
  - `+0x4d9f059`/`+0x4d9f1a8` are the `vmovups` fills of 0x144d9efd0. Its destination is `r8`: 0x140032130 calls
    0x142484aa0 (`call 0x144d9f400`, hooked) and then calls 0x144d9efc0 with that block in `r8`.
  - `..9bf8c26f`/`..9bf8c283` are inside VCRUNTIME memcpy (bound at `0x7ff89bf8f020`). I checked every caller named
    by the fault book: 0x144d9f200, 0x1400378c0, 0x14004c100 and 0x1404f4210 call `0x145f40560` (`jmp [0x146794358]`,
    our hooked slot). 0x144e51a90 and 0x144e32330 make no import calls themselves; they pass the block to a callback.
    None of them has a `rep movs`/`stos`, and the only slots are the three we hook.
- **Why they still showed up.** The drain read the rings in the order they were made, so a thread's ring of writes
  could be read before its ring of faults. Here is the sequence:
  1. The drain reads the thread's ring of writes.
  2. The thread reports the block (allocation or memcpy stub), then its first store faults.
  3. The drain reads the ring of faults and sees the fault, but not the report.

  So the fault was judged against segments published before the report. The only earlier report of that address is
  from the page's last fill, which is the "~49 drains before". The report itself was published one drain later.
- **The fix.** The drain now reads every ring of faults first, then every ring of writes. A thread writes the head of
  its write ring before the head of its fault ring, and the heads are Release/Acquire, so once a fault is taken, the
  report made before it is taken too. If the fault comes after the drain's read of the fault rings, it is judged at
  the next drain against segments that include the held report.
- **Not done: the hooks you asked for.** I did not hook 0x144d9efd0 or 0x144d9f200:
  - Their destinations are exactly the allocations the allocator hook already reports, made just before they are
    filled.
  - 0x144d9f200's destination is not known at its entry or its return. It allocates inside, and `rax` on return is
    the view.
  - A hook at either would report the same range at the same moment, so it would add crash risk and no coverage.
  - If round 4 still shows these writers in class (b), the next step is a call-through stub on the
    descriptor-table-fill thunk 0x144d9efc0 (`add rcx,0x12780; jmp`, a 16-byte slot like the allocator thunks),
    reporting `[r8, r8+0x8000)` after the call. 0x8000 is the bound of `((e>>11)&0x7fe0)+0x20`.
- **The import stub's range test is right.** It checks `dest < hi && dest+len > lo`, so a destination that starts
  below the range, or a length that crosses its end, is told, and `told()` cuts the range to exempt memory. The round-1
  native test covered both cases.

**2. The 25 "late by 1 drain" faults and the 43 block misses "by one segment".**
- **The faults look real.** "Late by 1 drain" means the address was last published one drain before the drain that
  followed the write. With a hold of 2, that is the second publication, so the write came at least one full drain
  interval after the report (about 1 ms at 17 drains a frame). The thread did other work or was descheduled.
  Verify counts the hold exactly as the drain applies it: drain numbers include re-askings, and those publish and keep
  holding.
  - The default `VICTORY_LEDGER_HOLD` is now **3**. In mode 1 this costs a third more copied told bytes: about 457 KiB
    a segment at hold 2, an estimated ~680 KiB at 3, 17 segments a frame.
- **The block misses were re-reports, not missing tells.** 41 of the 43 had no title write fault since the block's
  previous note. A block the guards leave resting, or whose alias they cannot cover, is reported again at every asking
  until it is guarded. Several askings in one submission (`ask_once`, then each refresh's `writes_since`) re-report it
  with no segment published in between, so `newest == prev`: "late by one segment".
  - A note with no fault since the previous one and no segment between them is now counted as "told written again
    with nothing written since (not checked)". It is no longer a miss.

**3. Class (c) is listed on its own:** `top never-told writers (c): ...`, the top 5 by their class (c) count.

**4. The headline comes first:** `GPU-relevant misses (b+c): N of M faults (x.xx %)`, from the fault check only. Class
(a) is excluded, since it is the title's CPU-only bookkeeping.

What to expect in round 4 if this analysis holds:
- class (b) at 9+ drops to about 0;
- "late by 1 drain" drops to about 0 at hold 3;
- class (a) is unchanged at about 3000 per 5 s (trailers, by design);
- the 17-19 class (c) misses are named in their own list.

## Round 2 (after the first verify run)

Round 2 edits are all in `ledger.rs` (producers about lines 240-310, drain and hold about 620-815, verify 818-1160,
imports 1240-1350, install 1376-) and in `pooltable.rs` 241-283 (`bookkeeping()`).

**1. The import hooks did not install (`imports_found=0`). Fixed.**
- Cause: `victory-loader/src/prepare.rs` hands Windows a copy whose import data directory points at its own empty
  terminator, with size 20, because the loader binds the slots itself from the original bytes. My forward walk
  therefore found no descriptors.
- What survives: the descriptors and their INT (OriginalFirstThunk) arrays are untouched, just before that
  terminator.
- The fix: `import_slots` checks whether the directory starts with a terminator. If it does, it walks backwards from
  there. Each candidate must have its FirstThunk inside the IAT data directory (8-aligned), an INT RVA inside the image,
  and a printable name ending in `.dll`. The walk stops at the first candidate that fails, then reads forwards.
- Checked against the exe: on the exe with the directory rewritten exactly as `prepare.rs` does, a Python port of the
  walk recovers exactly the 68 original descriptors. It finds memcpy, memmove and memset from `VCRUNTIME140.dll` at
  the static slots `0x146794358`, `0x146794360` and `0x146794368`.
- Matching: DLL names are matched case-insensitively on `vcruntime*`, `api-ms-win-crt-*`, `ucrtbase.dll` and
  `msvcrt.dll`. Up to 6 slots get a stub each.
- Each slot is logged on its own line: `ledger: import slot function=... dll=... slot=+0x... bound=0x... hooked=...`.
  The summary line now carries `found=<how>`.

**2. Miss classes and the writer histogram.** Each miss, from notes or faults, now falls into one of three classes:
- **(a) bookkeeping:** the writer lies in one of four functions that write the title's own CPU-only records into the
  pool. `pooltable::bookkeeping()` finds them by their bytes, and the image's function table (`RtlLookupFunctionEntry`)
  gives their ranges. There are no hard-coded addresses. They are:
  - the two page-take cores, which write the trailer. Pattern: `mov r15d,[rip+size slot]; mov [r14],rax; test rbx,rbx;
    jz; lea r14,[r15+rax-0x18]`.
  - the two fence-record writers. Pattern: `mov edx,0x18; mov r8d,8; call; mov rbx,rax; sub rax,[rip+base slot]`.

  Checked on the exe: each pattern hits exactly two functions, 0x144e9b480/0x1450b8970 and 0x140188430/0x142474a90.
  Their pdata ranges hold every writer named in the run: +0x4e9b4e2/4e9/4f6, +0x18849c/504/50d and +0x2474b64/b6d.
  The four ranges are logged once.
- **(b) late fill:** told, but taken before the write.
- **(c) never told:** for faults, not told in the last 64 segments (`LOOK_BACK`).

For a note miss, the writer is the block's last title write fault since its previous note, if there was one.
Otherwise the writer is "(no fault seen in the block)".

The "first missed addresses" list is replaced by a top-10 histogram of missing writers. Each entry gives the
image-relative writer, the count, the dominant class, and the typical lateness: the median "told N drain(s) before",
or "never told".

**3. Late fills.** `VICTORY_LEDGER_HOLD=<drains>` (default 2 in round 2, 3 since round 3; range 1-64) sets how many submission drains publish
each range. For faults, the verify line gives late fills by how many drains late they were: 1, 2, 3, 4, 5-8, 9+.
- "Drains" are now real drain numbers, stored with each segment.
- Late by k means the range was last published k drains before the drain that followed the write. A hold of the
  current hold plus k would have covered it.
- For notes it stays "by one segment / by more", since segments are only roughly drains.

**4. Trailers.**
- The drain-time diff still misses trailers of pages taken again between two drains. That is the "told 13 drains
  before" pattern: the address was last told when the page was last seen newly taken.
- Those misses are now class (a) and counted separately.
- **Would mode 1 upload trailers?** Only those the diff sees: 24 bytes for each page found newly taken at a drain,
  plus the first whole take of the pool. A missed trailer leaves the copy's 24 bytes stale. Per the RE (inferred,
  not proven), the GPU never reads trailers, so that is harmless.
- The fence records are allocated through the hooked allocator, so they are told and uploaded like any block.
- If class (a) ever turns out to be read by the GPU, hook the take thunks `0x144e9b470`/`0x1450b8960` as
  `re-constants-upload.md` P4/P5 describes.

**5. Faults lost to a full ring.**
- Faults now have their own per-thread ring of 4096 entries, made only in verify. Before, a thread whose ring was full
  of writes dropped its faults; that caused the 35-188 per 5 s.
- The write ring grew from 4096 to 16384 entries, to cut the 90-143 spills per frame.
- The stats line now also prints the hold and the number of rings.

## Files touched

| File | Lines (new file) | What |
|---|---|---|
| `ledger.rs` | new, ~1500 lines | The whole feature: switch, exempt ranges, rings, spill bitmap, segments, views, drain, verify, stubs and install |
| `lib.rs` | 35-36 | `#[cfg(windows)] pub mod ledger;` |
| `pagekinds.rs` | 80-81 | `ours()` calls `crate::ledger::ours(at, len)` first. This is the chokepoint for all of our own writes |
| `watch.rs` | 76-80 | `Journal::note`: `if crate::ledger::noted(page, parts) { return <old stamp> }` |
| `watch.rs` | 651-653, 889-891, 971-973 | `ask_ahead`, `ask_rest`, `ask_once_guarded`: `ranges` passed through `ledger::outside` (exempt parts cut out) |
| `watch.rs` | 1245-1257 | `writes_since`: the `VICTORY_POOL_TABLE` branch is replaced by the ledger branch |
| `watch.rs` | 2558-2561 | `guard()`: the pool-table filter is replaced by `if ledger::on() { written.retain(!exempt_block) }` |
| `watch.rs` | 2721-2723 | `protect_alias`: refuses exempt blocks when on |
| `watch.rs` | 3031-3039 | New `exempt_opened(start, end)`: `open()` over the range if any of it is protected |
| `watch.rs` | 4284-4287 | Fault handler: `if ours.is_none() { ledger::faulted(at, rip) }` |
| `shadow.rs` | 187-188, 3792 | New field `ledger: crate::ledger::View` and its default |
| `shadow.rs` | 4331-4334 | `stale_under_writes`: `ledger::cut_busy` |
| `shadow.rs` | 4392-4399 | `merge_under_writes`: `ledger::cut_busy` |
| `shadow.rs` | 4734-4739 | `nothing_new`: exempt parts answered by the view |
| `shadow.rs` | 4816-4850 | `update_free` now splits by exempt. New `update_exact`. The old body is renamed `update_tracked` and is otherwise unchanged |
| `host.rs` | 6221-6222 | `Host::submit`: `crate::ledger::drain()` before the "asking the write watch" block |
| `host.rs` | 6054, 6065 | `settle_stale`: `crate::ledger::drain_again()` before each re-asking |
| `pooltable.rs` | 213-484 rewritten (1-212 unchanged); `bookkeeping()` at 241-283 (round 2) | See item 7 |

## How each item was met

### 1. The switch

`VICTORY_LEDGER` takes three values:
- unset or `0`: off;
- `verify`;
- `1`.

The mode in force is the atomic `MODE`. Only `ledger::drain()` changes it. `drain()` runs on the submitting thread at
the start of `Host::submit`, before that submission's asking and refreshes.

When the mode is off:
- `drain()` returns before doing anything.
- Every hook is a single relaxed load that returns at once. The hooks are `on()`, `noted()`, `faulted()`, `untracked()`,
  `split()`, `outside()` (returns `Cow::Borrowed`), `cut_busy()` (returns its input) and `ours()`, which checks that
  the exempt count is 0.
- Nothing is installed or allocated. The only cost is the new `View` field, a `Mutex` with empty `Vec`s, in each
  `Shadow`.

**A/B flipping is supported in diagnostics builds.** `VICTORY_AB=<s>,VICTORY_LEDGER` flips between `1` and off. I
believe this is safe:
- The mode is latched at the drain, so it never changes in the middle of a submission's refreshes.
- Producers keep recording in the off phases.
- Each change to `1` bumps `EPOCH`, so every view starts again and takes the whole pool, and the drain calls
  `watch::exempt_opened` to give the guards back.
- A change to off needs nothing. In mode 1 the exempt blocks were unguarded, so they are not in `g.clean`. The first
  `guard()` of the off phase therefore reports and notes all of them, and every copy takes them again under the old
  path.

Cost of each flip: every copy over the pool takes the pool whole again (about 27 MiB per copy). A flip to off also
re-guards about 432 blocks. A flip has never been run live. `verify` can only be set through the environment.

### 2. Exempt ranges

- `ledger::exempt(start, len)` rounds the range inward to 64 KiB lines. There are at most 4 ranges, stored in atomics;
  the count is written last with Release ordering.
- The only caller is `drain()`. It registers `pooltable::pool()` as `(base, count*size)` the first time the pool exists.
- Registration also sets up the spill bitmap and the verify arrays (for the first range), bumps `EPOCH`, and updates
  the stub bounds. If the mode is already 1, it also opens any guards in the range.

### 3. Producers

**The rings.** `title_wrote(at, len)` and `pub extern "system" fn victory_ledger_wrote(at, len)` are the same producer.
The extern one wraps the call in `catch_unwind`.
- A range outside every exempt range costs one loop over at most 4 pairs of atomics.
- Each thread gets a ring of 16384 two-word entries (256 KiB) for writes and, in verify only, a ring of 4096 for
  faults (round 2: before, faults shared the write ring and were lost when it was full). Rings are leaked; registering
  one is the only time a lock is taken. At most 256 rings exist.
- A push is two relaxed stores plus a Release store of `head`.

**When a ring is full,** or a thread has no ring: the range goes to a lock-free 4 KiB-granular bitmap over the first
exempt range (`fetch_or`). If even that cannot take it, an `OVERFLOW` flag makes the next drain bump `EPOCH`, so all
views take the pool whole. That is coarser, but never wrong.

**Our own writes** (`ours()`, from the `pagekinds::ours` chokepoint) go into the ring, and are also published at once
as a small segment of their own. The reason: a title buffer copy done at submission (`watch::wrote`) or a landing
must be seen by the refreshes that come later in the same submission. The old path got this from the journal note
under `kept`.

### 4. The consumer

**Drain.** `drain()` runs once per submission. It reads every ring (Acquire on `head`, then stores `tail`), the spill
bitmap and the page-trailer diff. It sorts and merges the ranges and publishes them as an immutable segment:
- Segments are `Arc<[(usize, usize)]>` in a `RwLock<VecDeque>`. The last 1024 are kept, numbered by `SEQ`.
- Readers take the read lock only when their view is behind `SEQ`.

**The hold.** Every range is published by the drain that took it and by the next submissions' drains:
`VICTORY_LEDGER_HOLD=<drains>` in all (default 6 since round 4, for allocations only; ranges told at the write: 2; clamped to 1..64). `drain_again()` (in `settle_stale`)
publishes and keeps holding, so a re-asking does not use up the hold.

I deviated from the coordinator here. The coordinator said memcpy ranges need only be delivered once. But the import
stub reports at the call, before the copy is made. A drain between the report and the copy would deliver the old
bytes, and nothing would deliver them again. The window is the length of the memcpy call, and this happens thousands
of times a frame. So everything is held, at the cost of copying small runs twice.

**Views.** Each `Shadow` has a `View`:
- It holds `epoch`, `seen`, `whole` (spans never taken) and `told` (sorted, disjoint byte runs).
- `sync()` pulls segments `seen+1..=SEQ`, clipped to the copy's span, into `told`.
- If the epoch changed, if `seen` is older than the oldest segment kept, or if more than 2^18 runs are pending, the
  view starts again: `whole` becomes the copy's exempt span and `seen = SEQ` is set before title memory is read.

**`update_exact(a, b)`:**
- Runs from `whole` go through `Shadow::take(a, b, known)`. `known` is true if any page was taken under the old path;
  this matches how the old path treats pages it never took.
- Runs from `told` go through `Shadow::copy(a, b)`: `copy_mapped` of exactly those bytes, then `changed()` and
  `card_changed()`.

**Rounding.** None. `copy_mapped` is a byte copy (ReadProcessMemory or safecopy), and `card_changed_runs` takes byte
runs. `send::take` sends a run that is not whole dwords, or is longer than 256 bytes, as a `CopyBufferRegion`, which
is byte-granular for buffers. An unaligned run therefore only loses the "pairs" fast path; nothing is rounded.

**`nothing_new`.** The exempt part is clean when, after `sync`, nothing in `whole` or `told` meets the range. Only the
copy's own view mutex is taken, plus the store read lock once per copy per drain.

**What mode 1 guarantees for exempt memory:**
- Never guarded: the `guard()` filter, plus `protect_alias` refusing exempt blocks.
- Never asked of write-watch: `writes_since` answers without asking, and the ask functions have the exempt ranges cut
  out.
- Never noted in the journal: `Journal::note` returns early for exempt blocks.

**Other callers of `writes`** (`Tracked::take`, `ask_early`, `guard_shown_elsewhere`) get a journal-only answer for
exempt memory, under a fresh asking number.

### 5. Verify mode

**Unchanged in verify mode:** guards, the journal and every old-path decision are exactly as today, because `on()`
is false. **Added:** the hooks are installed and the drain publishes segments. There are two checks.

**(a) The task's check: notes.** `Journal::note` queues every note of an exempt block, stamped with `SEQ` at the time
of the note. At the next drain, after its segment is published:
- A part is covered if some segment told any byte of it since the block's previous note (`told[part] > prev[block]`).
- A guard note is WHOLE, so it is one unit: covered if any part of the block was told.
- Misses are split into "never told" and "told but taken before the write". The second is split again by how many
  drains early: 1, or more.
- Misses are also counted by whether a title write actually faulted in the block since its last note. The guards
  also report blocks that are resting or have alias views they cannot cover, at every asking, with no write at all.
  The note check counts those as misses; they are noise, not missing hooks.

**(b) Writes that fault.** This check is more precise. The fault handler pushes `(address, writer RIP)` for every
write fault into exempt memory, except faults from our own safecopy. At the next drain:
- A fault is covered if a segment published since the previous drain contains the exact address.
- Otherwise it is classed by the last 64 segments: told N drains before the write (N counted in drains), or not told
  in the last 64.

Check (b) only sees the first write to each block after it is re-armed.

**Log line.** A line is logged every 5 s with the counts. Round 2 replaced the first missed addresses with the
three miss classes and a top-10 histogram of missing writers; see "Round 2" above.

### 6. Producers installed

`install()` runs once, at the first drain after `pool_init`. It allocates two pages within jump reach below the image:
the first holds code (read-execute), the second holds the stubs' data words (read-write).

**(a) The three allocator thunks.** Each is `add rcx,imm32; jmp core; int3 x4`.
- The thunks are found by `pooltable::allocators()`, by byte pattern:
  - core 1, `0x144d9d9a0`: the existing `find_core`;
  - core 16, `0x144e3cc00`: a new `find_core16`;
  - the thunks: `find_entries`.
- I checked the patterns against `game_scarlett_master.exe` with a Python scan. Each core matches exactly once, and
  both rip-relative loads resolve to the pool base slot `0x1475df1b8`. The entries found are exactly `0x144d9d990`
  (A, `0x12780`), `0x14555df00` (B, `0x12300`) and `0x144e3cbf0` (A16).
- Each thunk's `jmp rel32` is redirected to a call-through stub (`pooltable::make_stub`; one stub per core) with
  `replace16`, as before.

What the call-through stub does:
1. It runs after the thunk's `add rcx`, entered by `jmp` with the caller's return address on the stack.
2. `sub rsp,0xc8`. The stack is now 16-aligned, with 32 bytes of shadow space.
3. It saves `rdx` (the size) and `call [core]`, with `rcx`, `rdx` and `r8` untouched.
4. If `rax != 0`, it saves `rcx`/`rdx`/`r8`-`r11` and `xmm0`-`xmm5` as the core left them, calls
   `victory_ledger_wrote(rax, edx zero-extended)`, and restores them.
5. It returns the core's `rax`.

So the caller sees every register exactly as the core alone would have left it. The slow paths I disassembled only
use non-volatile registers after the call anyway.

**(b) The imports.** memcpy, memmove and memset from the C runtime DLLs (`vcruntime*`, `api-ms-win-crt-*`,
`ucrtbase.dll`, `msvcrt.dll`; in this build `VCRUNTIME140.dll`) are found through the import descriptors' INT names.
Round 2: the loader rewrites the mapped copy's import directory to its terminator, so the descriptors are found by
walking backwards from it (see "Round 2" above). Each IAT slot is replaced with an atomic 8-byte store, using `VirtualProtect`
RW (then WRITECOPY) and back. Each stub (`ledger::copy_stub`) does this:
1. `cmp rcx,[hi]; jae pass; lea rax,[rcx+r8]; cmp rax,[lo]; jbe pass`. This is 5 instructions on the fast path, plus
   the jump. Destinations that begin below the range but reach into it are told.
2. If the destination meets `[lo, hi)`: `sub rsp,0x48`, save `rcx`/`rdx`/`r8`/`r9`, call
   `victory_ledger_wrote(rcx, r8)`, restore, `add rsp,0x48`.
3. `jmp [real]`, where `real` is the slot's previous value. Every argument register and the stack are exactly as they
   were on entry, so the stub is never on the stack while memcpy runs.

This chains correctly if `VICTORY_COPY_BESIDE` or the timeline wrapper had already bound the slot to our own
function.

**(c) Unwind information.** Both kinds of stub have unwind info registered with `RtlAddFunctionTable`:
- the allocator stub: `UWOP_ALLOC_LARGE 0xc8`;
- the copy stub: `UWOP_ALLOC_SMALL 0x48`, with the prologue running to the `sub`.

**(d) Page trailers.** At each drain, any page whose state became `-2` since the previous drain adds
`[base+(i+1)*size-0x18, +0x18)`. `take_page` writes the trailer before it marks the page taken.

## What was verified offline

**Native stub test** (throwaway harness: scratchpad `ledger\stubtest.rs`, with `gen_consts.py` and `check_stubs.py`).
- **How it ran.** It took the exact stub bytes from `pooltable.rs` and `ledger.rs`, applied the same fixups, and ran
  them natively. The fake core, fake memcpy and fake `wrote` were written in machine code, and the fake `wrote`
  clobbers every volatile register and `xmm0`-`xmm5`.
- **Allocator stub, all passed:**
  - the core sees `rcx`/`rdx`/`r8` as passed;
  - the core and `wrote` are entered with `rsp % 16 == 8`;
  - `wrote` gets `(rax, size)` with the size zero-extended, and is not called when `rax == 0`;
  - the core's `rax` and its volatile registers come back, and `xmm0`-`xmm5` are kept.
- **Copy stub, all passed:**
  - `wrote` is told only on overlap (below, ending at `lo`, at `hi`, far above, starting below and overlapping, and
    memset-like);
  - the real function gets `rcx`/`rdx`/`r8`/`r9`, the caller's `rsp` and the caller's return address unchanged;
  - `rax` is the real function's.
- **Unwinding.** `RtlLookupFunctionEntry` and `RtlVirtualUnwind` (what exception dispatch and the layer's
  loadmeter/lockmeter walkers use) unwind through both stubs to the right return address and beyond.
  `RtlCaptureStackBackTrace` stops at the stub frame, as I expected: its lookup does not search dynamic function
  tables. Backtraces from `object.rs`, `timeline` and the kernel module are therefore cut short at our stub frames.
  That is harmless.

**Range helpers.** `normalize`, `cut`, `meets` and `contains` matched a brute-force model in 20,000 random cases.

## Risks, gaps and things I am unsure of

1. **The stubs are untested in the game.** The game is the target, and verify mode installs the hooks too, so verify
   is not risk-free either.
   - **Encodings:** I checked them by disassembly and by running them natively. If one is wrong, the game crashes at
     its first allocation or memcpy after the first drain that finds the pool.
   - **Missing pieces:** if a pattern or the IAT is not found, nothing is patched for that piece. You get a warn line;
     it does not crash.
   - **Page protection:** if the stub page cannot be made executable, nothing is patched at all.
2. **One-time stall.** At the first drain after `pool_init`, the submitting thread scans about 95 MB of `.text` four
   times (two cores, two entry scans), and once more in verify (`bookkeeping()`). I estimate 0.1-0.6 s. Round 1's log
   shows about 0.1 s from "exempt memory" to "hooked".
3. **Holes mode 1 cannot close yet. Verify mode is there to find them.**
   - Big blocks cached at arena+0x18 (0x14555df10/dea0) and 4 KiB sub-blocks at ctx+0x126b0 are sub-allocated without
     going through the thunks. Their later writes are told only if they go through memcpy/memset.
   - Fills deferred through callbacks, or done more than one submission after the allocation, fall outside the hold.
     They show up as "told but taken before the write".
   - Calls that bypass the IAT are not told: memcpy inlined by the compiler (`rep movsb`, vector stores), or calls
     through a copied function pointer.
   - A page freed and re-taken between two drains has its trailer missed. Per the RE, trailers are CPU-only
     bookkeeping.
   - **Do not enable `=1` until both "missed" counts in the verify line are 0 across scenes.**
4. **Mode 1 is conservative under shader-written ranges.** If exempt memory under a busy range has told bytes not yet
   taken, `stale_under_writes` and `merge_under_writes` answer "settle the flights" instead of merging. Per the RE,
   skinning output is in the ring area (117-138 MiB), not the pool, so this should be rare. Watch for more settles.
5. **Mode 1 does not update the old path's stamps.** It leaves `copied[]` and `ranged` alone for exempt pages. That is
   fine as long as nothing but `Shadow` refreshes reads the pool. Anything else that tracks pool memory through
   `watch::writes` (textures, descriptor heaps) would see journal-only answers in mode 1. I believe nothing does,
   since the pool holds constants, but I have not checked.
6. **Our own writes into the pool** each take the store's write lock to publish a mini-segment. If there are many
   (title GPU copies into the pool, copy-backs), segments churn: views fall behind the 1024 kept and take the pool
   whole again. Watch "views begun anew" in the stats line.
7. **The note-based verify count is noisy.** Trust the fault check, and the "with a title write fault" share of note
   misses, for hook coverage.
8. **Removed switches.** `VICTORY_POOL_TABLE` and `VICTORY_POOL_EXACT` no longer exist and are ignored. The
   `SEEN_ALLOCS`/`TRACK` journal path is gone. `VICTORY_POOL_METER` (`pooltable::frame`) is unchanged.
9. **Out of scope:** the ring allocator 0x140031e30 and its wrappers, as instructed. That memory is outside the
   pool's exempt range and keeps the old path.

## Running verify mode

Use the diag build at `E:\crash\victory-scarlett-5080\target\noback\diag\victory.exe`. Environment:

```
VICTORY_LEDGER=verify
```

Also:
- Do **not** name `VICTORY_LEDGER` in `VICTORY_AB`; that overrides `verify` with 1/off phases.
- Leave the rest of the usual candidate settings as they are (`VICTORY_GRAPHICS_NO_BACK` etc.).
- Optional: `VICTORY_POOL_METER=1` adds the pages-per-frame line.
- Optional (round 2): `VICTORY_LEDGER_HOLD=<drains>` sets the hold window for allocations (default 6 since round 4; ranges told at the write are always held 2). The verify line prints the
  hold in force.

## Log lines to look for, in order

1. `title page pool found: pool_init at +0x247ac20, slots base 0x...` (from `pooltable::slots`).
2. `ledger: exempt memory, told by its writers (VICTORY_LEDGER) start=0x... end=0x...`. The end minus the start should
   be about 27 MiB.
3. `ledger: the title's allocator entries and memcpy/memmove/memset imports hooked (VICTORY_LEDGER)`. Expect:
   - `core=+0x4d9d9a0 core16=+0x4e3cc00`
   - `entries=3 redirected=3`
   - `imports_found=3 imports=3 found=backwards from the loader's empty import directory`
   - `unwind=true`

   Before it, one `ledger: import slot` line per slot. Expect `function=memcpy dll=VCRUNTIME140.dll slot=+0x6794358
   hooked=true`, and likewise memmove at `+0x6794360` and memset at `+0x6794368`. In verify, four
   `ledger verify: bookkeeping writer, class (a)` lines:
   - page take: trailer, `+0x4e9b480..+0x4e9b515` and `+0x50b8970..+0x50b8a02`;
   - fence record, `+0x188430..+0x18857d` and `+0x2474a90..+0x2474bdd`.

   `ledger: not every hook found ...` (warn) means coverage is incomplete. The warns
   `... could not be made executable: nothing hooked` and `no memory for the stubs ...` mean nothing was patched.
4. `ledger: mode (0 off, 1 on, 2 verify) (VICTORY_LEDGER) was=0 now=2`.
5. Every 5 s, `ledger (VICTORY_LEDGER, mode 2) per frame: ...`. It reports drains, ranges told, KiB and runs per
   segment, trailers, writes of ours, spills and overflows. Overflows should stay 0; the copy counters stay 0 in
   verify.
6. Every 5 s, `ledger verify, last 5 s (hold H drains): ... missed: (a) bookkeeping ..., (b) late fills ...,
   (c) never told ...; T title write faults, C covered, X missed: (a) ..., (b) late fills ... (late by 1 drain: ..,
   2: .., 3: .., 4: .., 5-8: .., 9+: ..), (c) not told in the last 64 segments ...; ... faults not checked (ring
   full), ...; top missing writers: +0x... xN (class, typically told K drain(s) before); ...`.

How to read line 6:
- **Ready for `=1`:** the fault misses in classes (b) and (c) are 0 across scenes. Class (a) may stay non-zero if
  bookkeeping is accepted as GPU-irrelevant (see Round 2, item 4).
- **Class (b), late fills:** the late-by buckets give the smallest safe hold. A late-by-k fill needs
  `VICTORY_LEDGER_HOLD` of at least the current hold plus k. A writer that is late by many drains needs its own hook.
- **Class (c), never told:** a writer that is not hooked. The histogram names its RVA.
- **"faults not checked (ring full)"** should now be 0.
