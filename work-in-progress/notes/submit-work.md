# Submit thread: taking work off `victory-submit` (engineer P, 2026-11-30)

Branch `submit-work` (worktree `candidate-5080-submit`, from `serial-inplace` 67a2be5 + merge of `copy-back` fc0cf66).
Not pushed. Builds (diag, `--features diagnostics`): `submit-1` (step meter), `submit-2` (+ the two in-place switches,
prelude keep, tick meter, demand in release), `submit-3` (= submit-2 with the switches on by default in place), `submit-4` (+ main's missing-heads fix; the only build valid for pictures). Runs
`sub-*`. Traces in `serial-traces\sub-*.bin` (deleted once analysed; the `.txt` / `.rows.json` summaries kept).
Tags: **[M]** measured (run named), **[I]** inferred, **[D]** read in the source.

Commits on `submit-work` (local):
- 2215d27 merge `copy-back` (one conflict, `ledger\check.rs`: C2's demand-window skip put ahead of round 34's accounting)
- 8288cb3 step meter: "the lists' steps" by step kind (diagnostics), crit-trace spans `steps: ...`
- 0fbe893 demand windows in release builds; release builds compile again (the crit-trace commit had broken them)
- a8030b0 `VICTORY_IP_SKIP_REFRESH`, `VICTORY_IP_PLACED_QUIET`, `VICTORY_PRELUDE_KEEP`, meters (also carries host.rs's
  half of the demand-in-release change: `git add` of the first commit missed host.rs)
- 990efa1 the two in-place switches on by default with `VICTORY_WC_INPLACE=1`
- eb2711d merge `main` (64ad399, the missing-heads fix); build `submit-4` = this commit

## 0. Answer (verified facts first)

1. **[M] The in-place arena's lost ~4 ms was not a CPU read of write-combined memory.** Bytes read from the arena,
   counted per step kind, were 0 (one ordinary placed copy: 2 KB). It was no-op bookkeeping: each of the 6,000-7,500
   refresh steps a frame that name the arena (whose refresh is no work) went through `Batch::add`, where
   `ledger::ffx_unskip` locked and walked the FidelityFX tell table page by page (~800 ns a step, 5-6 ms a frame);
   plus ~1.1 ms of title-write bookkeeping for card-only placed copies. Two switches remove it, on by default with
   `VICTORY_WC_INPLACE=1` (`VICTORY_IP_SKIP_REFRESH`, `VICTORY_IP_PLACED_QUIET`; commits a8030b0, 990efa1):
   `run_deferred` 9.2 → 3.0 ms a frame (same-run A/B), "the lists' steps" on the path 13.4 → 5.4 ms (trace).
2. **[M] In place + fix against copy mode, S prison: -7.6 ms a frame (se 1.5, 3 pairs, 75 phases); run medians 42.7 →
   34.6 ms**, at the title's 30 fps pacing for much of the scene (the pacing wait is now on the path, 7.8 ms). The
   submitting thread's path time 40.1 → 24.9 ms (trace, pair 1). Pictures right on the heads-fixed build (prison faces,
   hair, doorway guard; open world face).
3. **[M] Series X, C2's string, by stage:** the told arena trades asking (-4.3 ms) for wc mode 2's drain (+2.4) and
   steps (+1.4); the demand windows halve the landings' merge work and shorten every stage a little (-1.7 in all, no
   single stage). Demand windows now build in release (no behaviour change unset; release builds compiled again).
4. **[M] Discovery left:** on S in place 25 askings (75 MB, 0.5 ms), the largest class cached GPU memory (18, 54 MiB);
   on X with the tuning the wc arena (~310-370 askings, ~0.4 GB, `tick and feed` 3.6 ms). **X in place (first run on
   X) removes that class**: 26 askings, drain 5.0 → 2.6 ms, path 49.1 → 38.8 ms, frame 51.5 → 46.3 ms (one run, not an
   A/B). [M] Its frame 1750 shows a woman's face as coloured speckle — so does C2's tuned copy-mode X run, so not in
   place's; unexplained.
5. **[M] The owner's doorway report** (dark corridor, green smear behind the guard): present on main's heads-fixed
   reference build `heads-3f` (dense captures, frame 5600), so not this branch's or my switches'.

## 1. The in-place arena's lost 4 ms: found, not a CPU read of write-combined memory

### 1.1 The meter

`host\stepmeter.rs` (diagnostics): `run_deferred` (the stage "submit: the lists' steps") metered per step kind, one
line per frame-rate line `the lists' steps by kind per frame (VICTORY submit work): ...`: count, wall ms, of it the
refreshes / fills the step flushed first, and the bytes of the in-place arena each kind read and wrote **on the CPU**
(`wcinplace::overlap` of the step's source / destination). The arms that already timed themselves reuse that time; the
hot ones (refresh steps, ~20,000 a frame; fills noted, ~10,000) are timed with `rdtsc` and converted with
`run_deferred`'s own ns/tick. The lists' preludes are timed too (and their four driver calls). Crit-trace spans
`steps: a placed copy [into the arena]`, `steps: a title copy of ours`, `steps: a host step`, `steps: a plane`,
`steps: the list's prelude` place the rarer kinds on the path.

### 1.2 What it showed (S prison, `submit-1`, `sub-ip-off1-prison` / `sub-ip-on1-prison`, 300 s each, trace on)

| per frame (last 3/4 of each run) | off (copy mode) | on (in place) |
|---|---|---|
| `run_deferred` whole, ms (of it refreshes/fills flushed) | **4.71** (1.63) | **8.92** (1.31) |
| the kinds with their own clock, ms | 4.08 | 2.85 |
| left: the loop itself (refresh steps batched, fills noted) | **0.63** | **6.07** |
| preludes (count, ms) | 62, 3.09 | 66, 3.58 |
| CPU reads of the arena by any step | - | **0.0 KB** (placed copies outside it: 2 KB) |
| card-only placed copies into the arena | - | 24, 1.19 ms (0.21 flushed) |

**[M] No step reads write-combined memory** (bytes were counted per step kind, as the foxhound study's 0.03 GB/s figure suggests: at that rate ~130 KB a frame would explain 4 ms; the counters show 0 KB from every kind but one ordinary placed copy, 2 KB): every step kind's arena-read counter is 0 (the one ordinary placed copy
with its source in the arena reads 2 KB a frame). The ~4 ms is in the loop over the steps, and `submit-2`'s tick meter
names it (`sub-warm2-prison`, in place): **refresh steps of title memory in place: 6,000-7,500 a frame, 4.9-6.0 ms
(~800 ns each); refresh steps of host copies: 15,000-20,000 a frame, 0.6-0.8 ms (~40 ns each); and the time of the
first is all in `ledger::ffx_unskip` inside `Batch::add` (21,000-23,000 calls, 4.85-5.03 ms)**.

**[D] Why.** In place, every bind of the wc arena names one host copy, the arena's (`Shadow::placed`, `place.is_some()`):
its refresh is no work (`Shadow::update` returns 0, `nothing_new` is true). But the lists still record a refresh step
for every bind (`Shadow::refresh` → `defer_refresh`), and the steps still batch each one (`Batch::add`). The front
refresh (`refresh_front`) puts the arena copy's hull into `ahead`, so every arena refresh step passes the hull test and
then asks `ledger::ffx_unskip` whether the FidelityFX DLL ever told a write there (round 31's rule: a skip must not
leave out what FFX told). FFX's tells land in the arena, so `[LO, HI)` meets every arena range and `ffx::told_ever`
takes the `TOLD` lock and looks up every 4 KiB page of the range: ~800 ns a step, 6-7 thousand steps a frame, for a
refresh that does nothing. In copy mode the same binds name many small copies and the hull test sends them elsewhere:
`ffx_unskip` was not called at all in `sub-p1-off-prison`.

Second, smaller: a title copy into the arena (`Placed::card_only`, 24 a frame) is the card's, at its place in the list;
at submission the CPU writes no title memory for it, but the step still did `batch.fill()` + `title_written_at`
(flush, `VICTORY_NARROW_WRITES`'s view walk, `once`/texture bookkeeping): ~1.1 ms a frame.

### 1.3 The fix (native: no work the arena does not need)

- **`VICTORY_IP_SKIP_REFRESH`**: `run_deferred` does not batch refresh steps of title memory in place
  (`shadow.in_place()`); nothing else changes (the step stays recorded, so the copy is kept alive and every other
  reader of the steps sees it).
- **`VICTORY_IP_PLACED_QUIET`**: a card-only placed copy does not flush fills/refreshes or mark a title write; it still
  waits for flights as any placed copy (`Placed::waits`), and its upload-memory source is still filled at its place.
- Both A/B-able by name, **on by default with `VICTORY_WC_INPLACE=1`** (`wcinplace::implied`, as round 28B's switches),
  `0` turns each off; in copy mode both are off. (Commits a8030b0, 990efa1.)

**[M] Same-run A/B** (`sub-ip-ab1-prison`, `submit-2`, in place, `VICTORY_AB=20,VICTORY_IP_SKIP_REFRESH,
VICTORY_IP_PLACED_QUIET`, 420 s, trace on), the step meter by phase (`stepab.py`, all phases but the first):

| per frame | neither | SKIP_REFRESH | PLACED_QUIET | both |
|---|---|---|---|---|
| `run_deferred` whole, ms | 9.15 | 3.54 | 8.26 | **3.03** |
| refresh steps of title memory in place | 6,900 batched in 5.44 ms | 6,860 skipped in 0.17 ms | 6,750 batched in 5.59 ms | 6,780 skipped in 0.18 ms |
| card-only placed copies (24-26 a frame), ms | 1.09 | 1.18 | 0.01 | 0.01 |

So in place's `run_deferred` goes from 9.2 to 3.0 ms a frame, below copy mode's 4.7-5.3 ms.

(Path attribution from the trace, the off/on frame pairs and the pictures: below, filled as the runs finish.)

### 1.4 On the critical path (trace, S prison, one traced pair, 300 s each, `submit-2`)

`sub-p1-off-prison` (copy mode) and `sub-p1-on-prison` (in place + both switches), alternating whole runs with
`VICTORY_AB=20,VICTORY_NOOP_PHASE`, trace on in both; `sub-ip-on1-prison` (in place before the fix, `submit-1`) beside
them. `crittrace.py`, frames >= 20,000 list calls after the first 60 s:

| ms a frame | copy mode `p1-off` | in place, before (`ip-on1`) | in place + fix `p1-on` |
|---|---|---|---|
| frame mean / median | 42.6 / 41.1 | 43.8 / 41.3 | **36.8 / 33.7** |
| submitting thread on the path | 40.1 | 40.0 | **24.9** |
| title on the path (of it its frame pacing wait) | 0.6 (0) | 1.2 | **9.2 (7.8)** |
| submitting thread's jobs, wall / on a processor | 40.3 / 34.7 | 40.4 / 35.2 | 31.6 / 28.3 |
| title's pacing wait (all, not only on the path) | 0.4 | 0.6 | **12.1** |
| stage: refreshes ahead of writes | 10.52 | 9.60 | 7.12 |
| stage: **the lists' steps** | 8.52 | **13.37** | **5.44** |
| stage: copies in the card's memory | 8.00 | 6.67 | 4.86 |
| stage: gathering what to ask about (ledger drain) | 5.30 (4.43) | 3.16 (2.47) | 2.35 (1.84) |
| stage: asking the write watch | 1.53 | 0.64 | 0.50 |
| stage: sending | 1.63 | 1.73 | 1.31 |
| stage: the last refreshes | 1.11 | 0.79 | 0.06 |
| innermost "the lists' steps" (not in any nested span) | 2.91 | 6.73 | 1.33 |
| innermost "steps: the list's prelude" | 2.93 | 3.73 | 2.75 |

**[M] Reading.** The fix took the in-place arena's "lists' steps" from 13.4 to 5.4 ms on the path (below copy mode's
8.5), and with it in place's other savings now show: the submitting thread's path time is 24.9 ms against copy mode's
40.1, and **the frame median is at the title's own 30 fps pacing (33.3 ms)**: the title's frame-pacing wait (12.1 ms a
frame, 7.8 of it on the path) is now the largest single cause on the path in this scene. Frame-time A/B over whole
runs: section 1.5. (Stage times in the third column are lower partly because the frame is shorter; the submitting
thread's own job time, 40.3 → 31.6 ms wall, is the like-for-like figure.)

**Preludes, for the record (both modes):** 62-75 lists' preludes a frame cost 2.8-3.7 ms of the path (one per list
that needs state transitions, twin copies or card fills; `submit-2`'s split: list `Reset` ~20 µs, recording ~20 µs,
`Close` ~7 µs, allocator `Reset` ~5 µs each). `VICTORY_PRELUDE_KEEP=<n>` (reset the allocator every n-th time) is
built but would save only ~0.3 ms; not measured. Fewer preludes need a design change (barriers recorded where the
states are known), not attempted.

## 2. Series X settings (C2's arena tuning) — code part

**Demand windows in release builds (commits 0fbe893 + a8030b0).** `host\demand.rs` and everything it needs are no
longer `#[cfg(feature = "diagnostics")]`: the module itself, its ~30 call sites (`copy_mapped`, `host::read`,
`read_sparse`, `write_mapped`, the submission's queue guard, `arm`/`verify_return`, the readback planner's `defer`,
`Shadow::{update, nothing_new, stale_under_writes, merge_under_writes}` splits, new host copies, the watch's
protect/open/unguard/free/remap paths, `inplace::{beside, beside_page, title_memory_section_gone,
title_memory_view}`, the exception handler's `cpu_fault`), the wc arena's tagged windows (`inplace::Views::
wc_windows`, `ArenaWindow`, `wc_demand_window`), `DemandLayout`/`DemandConflicts`/`demand_conflicts`/
`demand_layout`/`isolated_demand_alias`, `watch::with_demand_guard`, the shadow's `demand_copy_kind`/
`with_demand_spans`/`demand_landed`, and the HLE's physical-access pins (`dstorage.rs`, `xmem.rs`). The shared-buffer
layout tracer stays diagnostics-only. **With `VICTORY_DEMAND_READBACK` unset nothing changes**: every hook returns on
one relaxed load (`ACTIVE_COUNT == 0`) or an empty owner list (`configuration()` parses nothing), and the exception
handler's extra test returns false the same way. `cargo check --release -p victory`: Finished, 69 warnings (none new in
the touched paths). Not run as a release build (no release exe was made or timed).

Found on the way: the serial-stages trace commit (67a2be5) had broken release builds (`queue\behind.rs` called the
diagnostics-only `Recording::trace_id`); fixed in 0fbe893.

**The S baseline already carries C2's S settings.** `run.ps1` builds every run's environment from
`bench-seriess-5080-gameplay-native-edge-repeat-ab\env.txt`, which sets `VICTORY_WC_ARENA_MB=1277`,
`VICTORY_WC_ARENA_WINDOW=0x17d10000,0x3220000` and S's three `VICTORY_DEMAND_READBACK` windows for every S run
(mine, engineer S's, the heads-fix reference `hd-s4-on-4`); my merge changed none of that. On Series X those S values do
not match X's arena (2199 MiB), so X runs without C2's X string have no told wc arena and no demand windows.

## 3. What is left of discovery (census by class, per frame; `disc.py` medians over each run's second half)

| | S prison copy mode `sub-p1-off` | **S prison in place `sub-p1-on`** | X prison, no arena tuning `cbq-x-off2` | X prison, C2's tuning `cbq-x-on2` |
|---|---|---|---|---|
| kernel askings, all threads (MB, kernel ms) | 309 (430, 2.6) | **25 (75, 0.5)** | 257 (1,409, 5.5) | 350 (486, 2.8) |
| wc arena: told class (mode 2) | 278 (369 MiB) | **0** (in place: not a class) | - (not recognised) | 322 (413 MiB) |
| - its readers (retained set + open lock windows, at each bind) | 82 (204 MiB) | 0 | | 92 (174 MiB) |
| - the drains' told blocks | 157 (34 MiB) | 0 | | 186 (61 MiB) |
| - closed lock windows | 7 (5 MiB) | 0 | | 9 (6.5 MiB) |
| "elsewhere" (the old path: every bind asked) | 0.3 | 0.4 | **229 (1,322 MiB)**: X's arena | 0.3 |
| cached GPU memory (heaps 0/4, old path readers) | ~19 (~54 MiB) | **18 (54 MiB)** | ~19 | 20 (53 MiB) |
| own (its net) | 8.6 (24 MiB) | 6.8 (22 MiB) | 7.4 (23 MiB) | 6.6 (20 MiB) |
| all nets | 40 (149 MiB) | 6.8 (22 MiB) | 7.4 | 41 (185 MiB) |
| told cost on the submitting thread, ms: outside / tick+feed / drain rest / net / copies' told path / all | 0.26 / 2.92 / 0.82 / 0.32 / 1.13 / 5.76 | 0.05 / **0.81** / 0.91 / 0.34 / **1.60** / **3.87** | 0.21 / 1.16 / 1.46 / 0.43 / 1.80 / 5.09 | 0.33 / **3.46** / 1.38 / 0.38 / 1.16 / **6.83** |
| ledger drains a frame, ring entries, KiB told, ms | 16.4, 5,969, 3,745, 1.14 | 15.5, 6,282, 4,017, 1.24 | 17.2, 10,488, 5,950, 1.94 | 17.3, 10,627, 5,599, 1.80 |
| tells (all threads, ms): ours n / hooked n / blocks handed out n | 1.21: 5,217 / 130 / 837 | 1.24: 4,620 / 6 / 876 | 2.72: 4,633 / 6 / 933 | 2.12: 5,697 / 135 / 889 |

**[M] What is asked / drained and why, by class:**
- **wc arena (copy mode, both profiles): the largest class by far.** Mode 2: the drains ask the 64 KiB blocks every
  tell named since the drain before (row A, ~160-190 askings, small MiB) and, at each submission's bind, the retained
  set and the lock windows open at the drain (row B, 82-92 askings, 174-204 MiB: load-bearing, round 33's headless
  guard), plus its net and sweep. On X with C2's tuning it also costs `told::tick and feed` 3.5 ms a frame on the
  submitting thread (1.2 without the tuning, when X's arena is "elsewhere" and every bind asks it instead: 229
  askings, 1.3 GB, 5.5 ms of kernel time).
- **In place (S), the wc class is gone** (0 askings, `tick and feed` 2.92 → 0.81 ms): the title writes the card's
  memory itself; nothing is discovered, nothing is drained for it.
- **Cached GPU memory** (heaps 0 and 4, 1.6 GiB): 18-20 askings, ~54 MiB a frame on every configuration: the old path,
  because `VICTORY_TOLD_CACHED=1` fails closed (round 32: untold writers — chunk tables 0x144dbd700/0x144dbda30, the
  memcpy stub's bounds, ~20 single sites). After in place this is the **largest remaining asking class** on S, but
  small: 0.5 ms of kernel time for all 25 askings.
- **own**: its net only (7-9 askings) — by design.
- **The ledger drain** (pool / D / E told classes): 15-17 drains a frame, 6-10k ring entries, 3.7-6.0 MiB told,
  1.1-1.9 ms a frame; plus the copies' told path 1.1-1.8 ms (reading what was told, in the refreshes). These are told
  classes already: what remains is bookkeeping of tells, not discovery.

(The X re-trace with the tuning, and whether in place removes the X wc class too: below, as the runs finish.)

### 1.4b Frame time: three off/on pairs (S prison, `submit-2`, whole runs alternating, 300 s each)

`sub-p1/p2/p3-off-prison` (copy mode) against `sub-p1/p2/p3-on-prison` (in place, both switches), each with
`VICTORY_AB=20,VICTORY_NOOP_PHASE` for 20-s phase lines; pair 1 traced (both arms), pairs 2-3 not. `pairfit.py`
(phase median ~ kdraws + switch + phase index, phases >= 3000 draws): **in place + fix: -7.6 ms a frame (se 1.5,
75 phases)**; phase means -11.9 (se 3.4). Run medians: 42.2 / 43.0 / 42.8 ms off against **34.6 / 34.1 / 35.0** on
(-8.1 ± 0.4 per pair, at 4,560-4,700 draws). The on runs sit at the title's 30 fps pacing (33.3 ms) for much of the
scene (section 1.4: the pacing wait is now on the path), so this is a lower bound for the submitting thread's saving.
For comparison, round 34's in place without the fix gave -1.2 (se ~0.9, 3 pairs) in the same scene.

### 1.5 Pictures (build `submit-4` = with the missing-heads fix; every earlier picture verdict of mine is void)

**Pre-fix builds:** `submit-1`, `submit-2`, `submit-3` lack main's missing-heads fix (64ad399, `VICTORY_BAKE_CHAIN`);
the runs on them (`sub-warm1`, `sub-ip-on1/off1`, `sub-ip-ab1`, `sub-warm2`, `sub-ip-pic`, `sub-ip-pic0`, `sub-p1-*`,
`sub-p2-off`, `sub-x-warm`) are valid for timing and stages only. `sub-ip-pic0-prison` (pre-fix, in place, switches
off) showed the player's face missing at 6960; `sub-ip-pic-prison` (pre-fix, switches on) showed the corridor guard's
forearms purple-blue at 6960 (engineer S's pre-fix copy-mode run `ser-own-pic-prison` shows the same arms red-mottled
at 6960): both void, the fixed runs below did not reach that corridor shot at 6960 (their replay timing differs), so
the forearms are **not re-checked on a fixed build**.

`submit-4` (merge eb2711d; `VICTORY_BAKE_CHAIN` "prepared at creation" line present in `sub-warm4-prison`), warm-up
`sub-warm4-prison`, then two capture runs with frames 3450-4450 and 5450-6500 every 50 (+1750, 2825, 6960):
- `sub-pic4-off-prison`: copy mode (my switches do nothing there; S's baseline env, which includes C2's S arena tuning
  and demand windows, as every S run since the base env file has them).
- `sub-pic4-on-prison`: in place with `VICTORY_IP_SKIP_REFRESH` and `VICTORY_IP_PLACED_QUIET` on (default with `=1`).

Looked at full size: 1750 (her face), 2825, 3950 (window scenes, hair), the doorway guard in every frame he stands in
(copy mode 5450-5650, in place 5700-6500): **faces, hair and the guard whole in both runs.** `piccheck --auto`: copy
mode 0 BAD, 9 LOOK; in place 1 BAD (6960: the reference pool has no frame of the window scene that late; viewed: right),
5 LOOK; both "COLD RUN" for 1-2 captures with >= 10 pipelines pending.

**The owner's doorway report (black corridor behind the guard, green patch on the door frame, `sub-p2-off-prison`,
pre-fix, copy mode).** On the fixed build:
- **(a) it appears with everything of mine off.** Copy mode `sub-pic4-off-prison`: behind the guard the far corridor is
  dark at 5450 and 5550 and lit orange (the window) at 5500, 5600, 5650. In place: dark/green-grey (a stairwell,
  no orange window) at 5800, 5950, 6000, **6050 (green-grey, the closest to the report)**, 6250, 6450, 6500; lit at the
  others. No green patch *on the door frame* in any of my frames.
- My switches are not involved: in copy mode they do not act at all, and the same alternation shows there.
- C2's S settings (`VICTORY_WC_ARENA_WINDOW`, `VICTORY_DEMAND_READBACK`) are in the S base env of every S run,
  including the heads-fix reference `hd-s4-on-4` (its env differs from mine only by the checks, `VICTORY_BAKE_CHAIN=1`,
  `VICTORY_PIPELINE_WORKERS=4` and the capture); my merge did not add them.
- Other runs' captures of the same shot (17 frames from 12 older runs, one frame each, mostly 3950-4250): 16 lit, 1 dark
  (`r31-ffx-ab-prison` 5200, a round-31 build). So the dark background is not new to this branch, but my dense
  captures show it more often than single frames of other runs did.
- **The reference build shows it too: so it is not this branch's.** `sub-picref-prison`: build `heads-3f` (the
  heads-fix reference build, main + the fix, none of `serial-inplace`, `copy-back` or my commits), copy mode, the same
  base env and the same dense frames. The doorway shot runs 5450-6200 there; behind the guard the corridor is lit at
  most frames and **dark at 5600 with a green-grey smear on the door-frame side right of his head** (the owner's
  description), green-grey streaks over the window at 6150, partly dark at 5500/5550/5950/6000. So the black corridor
  and the green patch are on main's fixed build with no switch of mine and no branch code: a defect (or a flicker) that
  predates this work, not explained by the heads defect. Not investigated further (outside this brief); worth a
  ticket: dense captures 5450-6200 on any S prison run reproduce it.
- **Open world** (`sub-pic4-ow`, `submit-4`, S, in place with both switches): 2250 (the player at the deck rail: face,
  beard, hair at 1:1), 2750, 2825 (the deck, water, boats, islands), 3450 (the house from the yard): right.

## 2b. Series X: which half of C2's string does what (counters; the X traces: section 2c)

Runs, X prison, copy mode, 300 s: the base (no X tuning) = engineer S's traced `ser-t2-x-prison` (build `serial-1`;
the extra code of my branch does nothing in copy mode on X) and C2's `cbq-x-off2`; **arena only**
`sub-x-arena2-prison` (`submit-3`: `VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;
VICTORY_DEMAND_READBACK=none` — the S base env's own demand string would otherwise have been applied to X's arena at
S's offsets); **both** = C2's `cbq-x-on2` and my traced `sub-x-demand-prison`. Medians over each run's second half:

| X prison, per frame | base `ser-t2` / `cbq-off2` | arena only `sub-x-arena2` | arena + demand `cbq-on2` |
|---|---|---|---|
| kernel askings (MB, kernel ms) | 248 / 257 (1,295-1,409, 5.0-5.5) | **337 (460, 2.9)** | 350 (486, 2.8) |
| of them X's arena: as "elsewhere" (every bind asked) / as the told wc class | 220-229 (1.2-1.3 GB) / - | - / **308 (390 MiB)** | - / 322 (413 MiB) |
| `told::tick and feed` on the submitting thread, ms | 1.0-1.2 | **3.6** | 3.5 |
| told cost in all, ms | 4.6-5.1 | 6.8 | 6.8 |
| relay: landing in all, ms | 25.4 / 28.2 | 24.1 | **18.6** |
| merge of fetched copies: ms (all threads, jobs) | 14.8-15.5 (55-58, 269-277) | 13.7 (51, 276) | **8.2 (29, 165)** |

**[M] So:** the **told arena** (`ARENA_MB` + `WINDOW`) changes discovery: X's arena stops being asked whole at every
bind (1.3 GB → 0.4 GB a frame, kernel time 5.5 → 2.9 ms) but becomes wc mode 2's work on the submitting thread
(`tick and feed` +2.4 ms); copy-back is unchanged by it. The **demand windows** change copy-back only: the merge of
fetched copies halves (51 → 29 thread-ms, 276 → 165 jobs) and the relay's landing drops 24 → 19 ms; discovery is
unchanged by them. Where the frame's 6.8 ms (C2's 3 pairs) comes from on the submitting thread's path: section 2c.

## 2c. Series X re-traced with C2's tuning (`submit-3`, copy mode, 300 s each, trace on; single runs)

Base = engineer S's `ser-t2-x-prison` / `ser-t2-x-ow` (`serial-1`, the morning; serial-stages.md §2.2). Arena only =
`sub-x-arena2-prison`; tuning = `sub-x-demand-prison` / `sub-x-demand-ow` (both GPU-owned windows armed at frame 2048
and never handed back in both runs: 2 "armed", 0 "returned to normal readback").

| on the path, ms a frame | X prison base | X prison arena only | **X prison tuned** | X open world base | **X open world tuned** |
|---|---|---|---|---|---|
| frame mean / median | 55.0 / 52.9 | 53.2 / 50.6 | **51.5 / 48.5** | 58.2 / 54.8 | 61.0 / 57.3 |
| submitting thread on the path | 52.6 | 50.8 | 49.1 | 54.0 | 56.7 |
| refreshes ahead of writes | 15.2 | 13.6 | 13.1 | 13.6 | 13.8 |
| the lists' steps | 9.2 | 10.6 | 10.1 | 9.3 | 11.1 |
| copies in the card's memory | 9.4 | 9.5 | 9.3 | 10.6 | 10.9 |
| gathering what to ask about (of it the ledger drain) | 3.9 (2.8) | 6.3 (5.2) | 6.0 (5.0) | 4.2 (2.9) | 6.9 (5.6) |
| asking the write watch | **5.9** | 1.6 | 1.6 | 5.2 | 1.7 |
| title bytes under flights' writes | 2.1 | 1.6 | 1.6 | 1.9 | 1.9 |
| landed lists reset | 1.1 | 1.3 | 1.3 | 3.0 | 3.5 |
| sending | 1.9 | 1.9 | 1.8 | 2.1 | 2.2 |
| helpers: jobs, thread-ms | 294, 79 | 295, 71 | 297, 69 | 336, 70 | 341, 73 |

**[M] By stage, which half does what (X prison):**
- **The told arena** (`ARENA_MB` + `WINDOW`, arena-only run against the base): asking the write watch **-4.3 ms**
  (X's arena no longer asked whole at each bind), refreshes ahead of writes -1.6; but the ledger drain **+2.4**
  (wc mode 2's tick and feed: the drains ask the told blocks) and the lists' steps +1.4; net about -1.8 ms of the
  submitting thread's path.
- **The demand windows** (tuned against arena only): no stage moves by more than 0.5 ms; every stage is a little
  shorter (refreshes -0.5, steps -0.5, gathering -0.3, ...), -1.7 ms in all, with the landings' merge work halved
  (51 → 29 thread-ms, 276 → 180 jobs) and the helpers' load down. Reading [I]: on a machine 14 of 16 processors busy,
  less copy-back work leaves more processor for the submitting thread and its helpers; nothing on the path waited for
  the copy-back itself.
- **X open world** (tuned against S's base): the same two mechanisms (asking -3.5 ms; drain +2.7, steps +1.8; merge of
  fetched copies 26.9 → 20.8 thread-ms, smaller than indoors as C2 found), and this single run's frame is *not*
  faster (61.0 against 58.2 ms, at 58.9k against 58.2k list calls; the open world's timing diverges by run). No
  open-world frame A/B of the tuning exists (C2's pairs are prison only).
- Single runs on different builds and times of day: these are mechanisms, not a frame-time measurement; C2's 3 pairs
  (-6.8 ms, se 1.1; `cbq-x-*`) remain the frame-time figure for X prison.
- **The current X stage table (tuned, copy mode)**, prison / open world: refreshes ahead of writes 13.1 / 13.8, the
  lists' steps 10.1 / 11.1, copies in the card's memory 9.3 / 10.9, gathering (drain) 6.0 (5.0) / 6.9 (5.6), asking
  1.6 / 1.7, list resets 1.3 / 3.5, sending 1.8 / 2.2. The drain is now X's third-largest removable stage after R's two.

## 3b. Removing the largest class: Series X's wc arena, in place (`sub-x-ip4-prison`, `submit-4`, one run)

The largest class left on X with C2's tuning is the wc arena (~310-370 askings, ~0.4 GB a frame, and `told::tick and
feed` 3.5-3.6 ms on the submitting thread). The writes are the title's own, into a 2.2 GB arena it maps and writes in
lock windows from ~130 call sites (ghidra-findings-2 Q1), round 33 showed wc mode 3 (compares) costs 8 ms more and the
readers' askings are load-bearing (the headless guard). The native way to have every one of those writes "told at
the moment it is written" is the one S already uses: the arena **is** the card's memory (`VICTORY_WC_INPLACE=1`), so
there is nothing to discover, drain, refresh or copy back for it. It had never been run on Series X.

**[M] It runs on X** (`VICTORY_WC_ARENA_MB=2199;VICTORY_WC_INPLACE=1`, prison, 300 s, captures, trace): `wc in place: ON
... cpu=0xff00000000 ... bytes=2305818624` (below 2^40, as the title's ray-tracing builder needs), complete, exit 0,
0 errors; binds in place 3,343 a frame (1.69 GiB bound); our CPU reads of the arena 58 KB in 0.34 ms; title copies
into the arena on the card 24, on the CPU 0. Per frame against the tuned copy mode (`sub-x-demand-prison`):

| X prison, per frame | tuned copy mode | **in place** |
|---|---|---|
| kernel askings (MB, kernel ms) | 344 (470, 2.6) | **26 (76, 0.6)** |
| wc class askings | 317 (394 MiB) | **0** |
| `told::tick and feed` / told cost in all, ms | 3.6 / 6.8 | **1.0 / 4.8** |
| relay landing / merge of fetched copies (thread-ms, jobs) | 18.3 / 29.1, 180 | 15.5 / 25.8, 139 |
| frame line (median of 5-s lines, second half) | 51.5 ms | **47.9 ms** |

What is left on X in place is what S in place has: cached GPU memory (19 askings, 52 MiB), own's net (8), and the
pool/D/E drain (1.6 ms) plus the copies' told path (2.0 ms).

**[M] On the path (trace, one run each; tuned = `sub-x-demand-prison`):**

| X prison, ms a frame | base (`ser-t2`) | tuned copy mode | **in place** |
|---|---|---|---|
| frame mean / median | 55.0 / 52.9 | 51.5 / 48.5 | **46.3 / 42.3** |
| submitting thread on the path | 52.6 | 49.1 | **38.8** (title 3.8, card 2.8) |
| refreshes ahead of writes | 15.2 | 13.1 | 11.1 |
| the lists' steps | 9.2 | 10.1 | 7.8 |
| copies in the card's memory | 9.4 | 9.3 | 7.1 |
| gathering what to ask about (ledger drain) | 3.9 (2.8) | 6.0 (5.0) | **3.4 (2.6)** |
| asking the write watch | 5.9 | 1.6 | **0.7** |
| list resets / sending | 1.1 / 1.9 | 1.3 / 1.8 | 1.8 / 1.8 |

One run, not an A/B: in place on X needs the A,B,A,B series (3 pairs, prison and open world) and the 1750 face
explained before it can be claimed. **Pictures** (`captures-sub-x-ip4-prison`, 1920x1080): the doorway guard at 5700 whole with the
orange corridor light; window scenes 2825/3450/3950 right; **frame 1750: the woman in the pink shirt has a face of
multicoloured speckle** — and so does C2's copy-mode X run with the tuning (`captures-cb2-x-prison-demand2\
frame-1750.png`, the same speckle on the same face), so it is not in place's; whether X without the tuning shows it
was not checked (no X base capture of that moment exists). Not a gain until that face is explained: one X base
capture run and one X tuned run on the heads-fixed build are the next two picture runs.

## 4. Item 4: dropped (the lead moved it to engineer R). Notes for R found in passing

- **`refresh_front` plans refreshes of title memory in place too.** In place every arena bind names the one arena host
  copy, `Shadow::placed` (refresh = no work), yet the lists record a refresh step for each (6,000-7,500 a frame in S
  prison) and `Batch::refresh_front` turns them into `Touch::Refresh` → `written_spans` → due spans → `wide_each`
  jobs whose `update` returns at once. `VICTORY_IP_SKIP_REFRESH` skips them only in `run_deferred`; the same test
  (`shadow.in_place()`) in the front planner, the asking gatherer and the submit guard's bound list would take the rest
  of that no-op work off "refreshes ahead of writes" and "gathering what to ask about". Not built (R's stage).
- **Preludes** (2.8-3.7 ms of the path in S, both modes): section 1.4.

## 5. Not done / not verified

- The same-run A/B's trace fit (`crit_fit2.py` on `sub-ip-ab1-prison`) was not run (the slot was never quiet long
  enough); its per-phase step meter and the traced pair 1 stand in for it. Its trace is deleted.
- `VICTORY_PRELUDE_KEEP` built, not measured (expected ~0.3 ms).
- Release build not *run*: only `cargo check --release`.
- X: no frame A/B of in place on X; the X face speckle at 1750 unexplained (3b); X open world in place not run.
- The guard's purple/red forearms in the late corridor shot (pre-fix runs only) not re-checked on a fixed build.
- The doorway's dark corridor / green smear: shown to be on main's fixed build (`heads-3f`) too; not investigated.
- Overlaps with others' runs: my crit_fit2 ran during the first ~3 min of R's `ref-c1-s-prison` (11:41-11:45, stopped
  as soon as I saw it), and a walk ran for ~10 s into the load of R's `ref-pp1-s-prison` (12:18). Everything after
  that went through a slot-holding wrapper (`quiet.ps1`: takes the bench mutex, waits for no game, runs, releases).

## 6. Recommendation

1. **Take in place + the two switches as S's configuration** (`VICTORY_WC_INPLACE=1`; the switches follow it): -7.6 ms
   (se 1.5) in S prison, at the 30 fps pacing; pictures right on the fixed build. Open-world S frame A/B still owed.
2. **Series X in place next**: it removes X's largest discovery class outright (no hooks needed) and shortens the path
   ~10 ms in one run. Before claiming it: explain the 1750 face speckle (one X base and one X tuned capture run on a
   heads-fixed build), then 3 prison + 3 open-world pairs against C2's tuned copy mode.
3. **The drain is the next removable stage on X tuned (5.0-5.6 ms) and is mostly wc mode 2's `tick and feed`**: in
   place takes it to 2.6 ms. What remains in place everywhere (pool/D/E drain ~1.2-1.6 ms, the copies' told path
   1.6-2.0 ms, cached GPU memory's ~19 askings) is told bookkeeping, not discovery; the cached class needs its
   writers told (round 32 list) before its askings can go.
4. For R: the same `in_place()` skip in `refresh_front`'s planning (section 4) is a native cut of no-op work in
   "refreshes ahead of writes" under in place.
