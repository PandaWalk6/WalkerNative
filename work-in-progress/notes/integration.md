# I6 HAND-OVER (engineer I6, 2026-12-02; kept current; detail in section I6 at the end of this file)

- **Branch `all2`** (worktree `candidate-5080-all2`, local, not pushed) = `all` 7e08de1 + tex-told **ed3fc16** (the
  fix only; 58d520b / 4436805 are audit diagnostics, textold-12 never run) + freeze-sites **3c408b8** + 65cc2df (the
  hang watch back to default off). Every switch default off. Build **all2-1** (sha256 d140ec5f...), unit tests pass.
  Script `tools\i6\all2-build.sh` (only through safe-build.ps1), runs through `tools\i6\go.ps1`, gate reader
  `tools\i6\gate.py <label> [--ref <label>]`.
- **Gates (b) [M]:** city, prison, open world with I5's gate set + `VICTORY_TEX_TOLD=1;VICTORY_LIST_BUFFER_POOL=1`
  from the start: all PASS (stale 0, FAIL 0, THE BUG 0, pool K1-K3 0, left out hook 0, ERROR 0, no device-removed;
  shirt print, dorm, faces, deck right). The open world's black deck posts of all-gate-s-ow are wood in
  all2-gate-s-ow (not attributed).
- **Next:** (c) the quiet city pair `all-t2-*` and the meter table; (d) native binding on `all3` (dry run: host.rs,
  lib.rs, list/thin.rs conflict). Queue closed by the lead until "queue open".

# I5 HAND-OVER (engineer I5, 2026-12-02; kept current; detail in section I5 at the end of this file)

- **Branch `all`** (worktree `candidate-5080-all`, local, not pushed) = bench-build b594187 + upload-hooks 113e1a6
  (d76d661) + line e54ce81 (413641d) + pipes-ahead cbf941a (7e08de1). No conflicts. Build **all-1** (diag, sha256
  C9368669...6A1BDDC); unit tests pass (bcpack 15, pipeline:: + list::thin:: 35, warm:: 1). Every new switch default off.
- **City S [M]:** gate `all-gate-s-city` PASSES (stale 0, FAIL 0, THE BUG 0, pool K1-K3 0, 0 hook/ERROR/device removed,
  pictures right). Picture run `all-pic-on-s-city` (no checks) right; it was all-1's first run with SLOW=0: no collapse.
  Timing: 2 valid pairs, on - off median -4.61 (se 0.20), p99 -5.35 (0.20), over 50 ms -8.7 points (I5.3).
- **Step 2 DONE (I5.4):** `E:\crash\Play-5080-best-trial.cmd` delivered (all-1, cache `pipes-caches\best-trial-1`),
  Series X city 960 / city 1080 / prison checks pass, no-check X city median 35.3 ms (his trial 59.0). Not started.
  **UNVERIFIED IN THE OPEN WORLD** (lead told the owner): see the next line.
- **S open-world gate `all-gate-s-ow` FAILS on pictures (I5.5):** deck-rail posts solid black at 1450-2048 (wood in
  every earlier OW picture run); up-both1-s-ow (U4, uploads-6) has a solid black GRILL at 5950. Both had the checks
  on. Short all-1 picture runs: all-off clean, both-hooks-only (no checks) clean; queued: all-on no checks
  (`all-rail-on-s-ow`), all-off + checks (`all-rail-offchk-s-ow`). S prison gate PASSES.
- **Lead's decision (b), 2026-12-02 evening:** the black objects go to the hooks' lane (table I5.5; note at the top of
  upload-hooks.md). After the lead's "queue open", in this order: (1) `all-bx-ow` = ONE Series X open-world run, the
  launcher's exact settings + scripted input + captures, 600 s, no checks (`tools\i5\bx-ow.set`, cache copy
  `best-trial-1-verify-x-ow` made through safe-build); (2) the X control `all-tx-ctl-city-960`
  (`tx-ctl-city-960.set`, cache copy `-verify-x-city-1080`, spent once); (3) S pairs `all-t-off1/on1-s-ow` (600 s,
  bench-saves-mandy) and `all-t-off1/on1-s-prison` (300 s, bench-saves), t-off.set / t-on.set, with -Machine.
  Skip files removed. Then the final hand-over; a successor takes what remains.

# Integration: in place + pool pull + upload-after-copy on one branch (engineer I, 2026-11-30 evening)

**Status: handed back part-way** (22:15). Done: the merge (section 1), S correctness checks on both saves, S pictures in
the full configuration, S prison frame time (3 pairs). Partial: S open world (1 clean pair). Queued, not analysed:
the rest of section 8. Not started: Series X, items 5 (measurement) and 6.

Branch `integrate` (worktree `candidate-5080-integrate`, local, not pushed). Builds (diag, `--features diagnostics`,
960x540 window): `integrate-1` (= the merge). Runs `int-*`. Tags: **[M]** measured (run named), **[I]** inferred,
**[D]** read in the source. Every frame-time number here is the **diagnostics build at a 960x540 window**.

## 1. The merge

| step | commit | conflicts | resolution |
|---|---|---|---|
| `git worktree add ... -b integrate submit-work` | eb2711d | - | - |
| `git merge refresh-work` (4f63d6a) | **9ae65e4** | `host.rs`: the module list (submit-work's `mod stepmeter`, refresh-work's `pub(crate) mod pull`, both `#[cfg(feature = "diagnostics")]`, added at the same line) | both kept, side by side |
| `git merge 0b4bfa3` (planes fix + its ancestor fed0b3d; not the branch tip 5b8b19a/cbc1f00) | **9341d4d** | `texture.rs`: the whole file, because the planes commits store it with CRLF line ends (every line "changed") | three-way merge of the file with the planes side's CRs removed (base 64ad399, ours = submit-work + refresh-work, theirs = 0b4bfa3): **no line conflicted**; the result keeps main's LF and carries K's 132 added lines unchanged |

Merged cleanly (checked by reading the combined diff): `shadow.rs` (P: the demand module's gates removed for release
builds; R: refclass meters, `update_exact` handing pool told runs to the pull, the pool marks skipped, the told
check's let-off), `host.rs` beyond the module list (P: step meter, `VICTORY_IP_SKIP_REFRESH` /
`VICTORY_IP_PLACED_QUIET` in `run_deferred`; R: `card_before`'s pull after the sends, refclass stage marks; K: the
upload predicate slots in `Deferred`, `HostList::upload_predicate`), `draw.rs`, `list.rs`, `capture.rs`,
`pipeline.rs`, `texture\ahead.rs`, `queue\behind.rs`, `crittrace.rs`, `ledger.rs`, `lib.rs`.

Later commits on `integrate` (after `integrate-1` was built): **a621bde** merge of `main` d80c261 (window caption
"Panda", the coordinator's request; no conflicts), **ddf54e6** item 5 (`VICTORY_IP_SKIP_FRONT`, default off, section
6). Build `integrate-2` = ddf54e6 (diag `Finished` 1m 28s, 12 warnings; `cargo check --release` Finished, 72 warnings;
exe sha256 90786567...0A6B62B9). **00d795a**: the coordinator's note on unit tests: `cargo test --no-run -p victory-gpu`
**without** diagnostics failed at ddf54e6 (E0063, `inplace\shared_buffer.rs`'s test built `Views` with
`wc_windows` gated on diagnostics, while P made that field unconditional for the release demand windows); the gate
removed (test code only, no binary change) -> **both `cargo test --no-run -p victory-gpu` and the same with
`--features diagnostics` compile [M]** (not run). `inplace\demand_fixture.rs` needed nothing: `demand_layout` /
`demand_conflicts` are ungated on this branch, so it compiles in both.

**Why the behaviours do not collide [D].** Both P and R branch from `serial-inplace` + `copy-back` fc0cf66 + `main`
64ad399, so the demand module, its gating and the copy-back work are the same commits on both sides; P's change of
that gating (release builds) merged as is. The pull acts only on the graphics buffer's 174 MiB copy in the card's
memory (`pull::target`: carded, not shared, `GRAPHICS_BYTES`); in place acts on the wc arena's one placed copy
(`Shadow::in_place`), whose refresh is no work and which the pull never names. R's rule that a copy whose CPU side is
no longer written must be kept current (the ledger's net) is kept by the pull itself (`VICTORY_POOL_PULL_CPU`, on by
default: the card copies the pulled runs into the CPU side too); the in-place arena has no CPU side (it is the
card's memory) and no told region, so the net does not look at it. K's predicate is per texture upload and keys on
submission order (`COPY_SUBMITTED`); it touches neither the arena nor the pool.

**Builds [M].** At 9341d4d: diag (`--profile diag -p victory --features diagnostics`) `Finished diag profile
[optimized + debuginfo] in 2m 13s`, 12 warnings in victory-gpu (unused items, none an error); `cargo check --release -p
victory`: `Finished release profile in 30.72s`, 72 warnings (P's submit-work had 69; the 3 more are R's refclass code,
which is not diagnostics-gated, compiled in release: unused import/variable). Installed `integrate-1\` (exe sha256
A61EF59D...BD74962). Both builds ran inside a wrapper holding the game-slot mutex (`scratchpad\int\quiet.ps1`, the same
protocol as R's/K's `quiet.ps1`).

## 2. Correctness on Series S (in progress)

Configuration proved ("full S"): the brief's baseline switches + `VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1` on
`integrate-1` (K's `VICTORY_UPLOAD_AFTER_COPY` is on by default there, so it is in every run, baseline arms too).
Baseline pictures: no own baseline capture run on `integrate-1` (the slot was ~20 runs deep); the baseline references
are K's `pl-fix-1..5` (`planes-2` = main + K's fix, baseline switches, captures every 50th frame 3400-7000) and P's
`sub-pic4-off-prison` (copy mode, 1750/2825), which are the same switches on builds whose extra code does nothing in
copy mode.

### 2.1 Checks and counters [M]

| run | checks | told check gate | card check THE BUG | pool (bound) K1/K2/K3 (K4) | pool pull a frame | arena (cpu / gpu / bytes, above 2^40) | slow stretch | verdict |
|---|---|---|---|---|---|---|---|---|
| `int-chk-s-prison` (420 s, warm-up of the build) | told + card | **PASS 106 / FAIL 0** (11,026 frames) | **0** (107 lines) | **0 / 0 / 0** (K4 142 words in 4 pieces, one early window: card = title, CPU side behind) | 136 runs, 3.6 MiB, 0.20 ms recorded; refused 0; let-offs 120 | 0xff80000000 / 0x2e0000000 / 1,339,031,552, false | only the cold start (first 35 s, 1,238 pipelines being made) | **PASS** |
| `int-chk-s-ow` (420 s, open world) | told + card | **PASS 106 / FAIL 0** | **0** (107 lines) | **0 / 0 / 0** (K4 198 words in 2 pieces, window 12 only) | 169 runs, 5.9 MiB, 0.24 ms; refused 0; let-offs 71 | 0xff80000000 / 0x2e0000000 / 1,339,031,552, false | none (3 lines > 100 ms in the run) | **PASS** |

Arena address in every in-place S run so far (`int-chk-s-*`, `int-pic-full-s-*`, `int-t*-on-s-*`): **cpu
0xff80000000, below 2^40** (`above_2_40=false`), gpu 0x2e0000000, 1,339,031,552 bytes; identical in all, as round 28B
found. Open-world warnings beside the baseline: `a pipeline creation method that is not implemented` 29 and `a
texture picked by index changed after its upload` 200 (the cap) in the off arm `int-t1-off-s-ow`, the on arm and the
lead's baseline `uac-ow-pic` alike: baseline.

Common to every in-place run, from `int-chk-s-prison` and `int-pic-full-s-prison` (second halves): our CPU reads of
the arena 60 KB a frame in 0.25-0.32 ms; frame throttle waits 0, timed out 0; title copies into the arena on the card
(as P); 0 ERROR lines; upload-after-copy lines 64-65 a run, **every one `left_out=true`** (in all 8 S prison runs,
both arms: K's fix acting); the pull 136-193 runs / 3.6-4.0 MiB a frame, refused 0, pool lines left unmarked
44-49 MiB a frame.

Not new (seen before the merge): in every in-place run, ~120-135 lines `title memory by address: shaders touched pages
that had no copy (those accesses read 0 or were dropped) ... pages=1 some=["0x1fffff0000"]`, the same one 64 KiB page
from frame ~1200 to the end; 0 in copy-mode runs. P's `sub-pic4-on-prison` (136), `sub-p2/p3-on-prison` (128) and
round 34's `r34-t-on1-prison` (165) have it too; R's pull-only runs 0. So it comes with in place, not with this merge;
no picture fault has been tied to it. Not investigated (worth a ticket: which shader reads 0x1fffff0000).

**Pictures, `int-pic-full-s-prison`** (full S, captures 1750, 2825, 3950-5950 and 6200-6960 every 50; run 2 of the
build, warm) [M, viewed at full size so far: 1750, 2825, 4950, 5650, 6450, 6550, 6650, 6750, 6850, 6900, 6960, 8192]:
- 1750 the woman's face (pink-lit bar scene): whole, skin and eyes right. 2825 the player at the yard window:
  ponytail, "INMATE" lettering, yard inmates right.
- The doorway guard stands in the open door 5650-6550 (head whole at every frame viewed; 6550 the player's face
  close-up in front of him, right).
- 6850 the guard's face close-up in the corridor (B35): whole, right. 6960 the corridor walk, right. 8192 the C block,
  inmates' orange uniforms right (no bleaching).
- **6900: huge flat stretched slabs (orange and green-grey) across the frame in the corridor shot** = the known
  baseline "warped planes" (K's notes: corridor/C-block frames in `pl-base-2` 6850, `pl-fix-5` 6750 show the same
  class; engineer K2 is on them). Not counted against the combination.
- The guard's forearm at 6900 (2x crop): dark skin, no coloured blocks, not violet.
- In place shifts the replay: the corridor walk with the guard (copy mode `pl-fix-2` 6300-6950) starts only at ~6950
  here, so the corridor forearm shots and the corridor frames are after this run's capture window. **Open question from
  this run:** at 6900 the player's shirt front shows large black shapes with sharp edges, and at 6960 her upper back is
  dark with an irregular edge; `pl-fix-2` shows her plain orange shirt in the same scene (6250, 6350), but not at the same
  moment. Shadows of the warped slabs present in 6900 (inferred) or a texture fault? Settled by two queued runs: a
  baseline capture run on `integrate-1` (`int-pic-base-s-prison`, corridor 6000-7000 every 25) and a full-S run with the
  capture window moved to the corridor (`int-pic-full2-s-prison`, 6800-7800 every 25).

**Pictures, `int-pic-full-s-ow`** (full S, open world, captures 2250, 2750, 2825, 3450, 4000, 4750) [M, viewed at full
size: 2750, 3450, 4750; contact sheet: 2250, 2825, 4000, 8192]: 2250/2825 the deck, 4000 the player at the yard rail
with umbrella and bridge, 8192 the player by the house wall: right; 2750 the player leaning on the stilt house's deck rail, water, islands, boats, flag right;
3450 the house from the yard, the player on the deck, umbrella, ladder right; 4750 the player's face and beard close up,
T-shirt print, the bay right. No stray quads, no exploded meshes. (Baseline reference: the lead's `uac-ow-pic`,
`planes-4`, the same switches without in place / pull: its 4750 judged right by the lead.)

## 3. Frame time on Series S (diagnostics build, 960x540 window)

Whole-run alternating pairs on `integrate-1`, 300 s each, `VICTORY_AB=20,VICTORY_NOOP_PHASE` (phase lines only; no
checks, no captures, no trace), off = baseline switches, on = full S. Run back to back in this order with no other
engineer's run between them (20:31-21:14). Fit: `pairfit.py` (phase median ~ kdraws + switch + phase index; phases
>= 3000 draws) plus the standard error of the switch coefficient (`scratchpad\int\pairse.py`, the same fit).
"At pacing" = phase median <= 34.0 ms (the title's 30 fps cap is 33.3).

### 3.1 S prison [M]

| pair | off median (draws) | on median (draws) | on - off | phases at pacing off / on |
|---|---|---|---|---|
| 1 `int-t1-*` | 44.8 (5,126) | 36.8 (4,749) | -8.0 | 0/10 / 3/13 |
| 2 `int-t2-*` | 44.8 (5,098) | 35.0 (4,594) | -9.7 | 0/10 / 6/12 |
| 3 `int-t3-*` | 44.0 (4,699) | 36.1 (4,741) | -7.9 | 0/11 / 4/11 |

- **Fit (67 phases): median -9.17 ms (se 2.00)**; mean -15.6 (se 5.0); p90 -27.3 (se 10.5). Per-pair run-median
  differences -8.0 / -9.7 / -7.9: **mean -8.55 ms (se 0.58)**.
- Phases at the 33.3 ms pacing: **off 0 of 31 (0 %), on 13 of 36 (36 %)**. Run medians on: 36.8 / 35.0 / 36.1 ms.
- Against P's in-place-only pairs (submit-2, the afternoon: -7.6, se 1.5; medians 42.2-43.0 -> 34.1-35.0): the
  combination is at least as large a gain; both arms run ~1.5-2 ms slower here than P's (other build, other hour);
  the pull's own share inside the combination is section 3.3.

**`VICTORY_UPLOAD_AFTER_COPY` cannot be toggled inside a run [D]:** `texture::upload_after_copy()` reads the
environment once (`OnceLock`) and has no `crate::ab::pick`, so it is not a `VICTORY_AB` switch on this build. It is on
by default, so it is **on in both arms** of my whole-run pairs (baseline arm = the brief's baseline switches on
`integrate-1`, where K's fix is the default): those pairs measure in place + pull, and do **not** bound K's fix. Its
own cost is therefore not measured by me. The only data: the lead's single whole-run pair on `planes-4`
(`uac-off1` =0 against `uac-on1` default, S prison, `VICTORY_AB=20,VICTORY_NOOP_PHASE`): `pairfit.py` switch +0.33 ms
(sd 10.7, 26 phases; run medians 41.6 / 43.1 ms at 4,500 / 4,735 draws): one pair, noise-level, proves nothing either
way. [I] By construction its cost is two `SetPredication` calls and one submission-time step per texture upload of
title memory (tens a second).

### 3.2 S open world [M, partial]

| pair | off median (draws) | on median (draws) | on - off | phases at pacing off / on |
|---|---|---|---|---|
| 1 `int-t1-*-s-ow` (back to back, 21:31-21:45) | 53.0 (7,083) | 45.6 (7,134) | -7.4 | 0/18 / 0/18 |
| 2 `int-t2-*-s-ow` | **86.3 (7,526): outlier** | queued | | 0/18 / - |
| 3 `int-t3-*-s-ow` | queued | queued | | |

- Pair 1 alone (36 phases): median **-9.32 ms (se 1.26)**, mean -12.7 (se 3.6). One pair: not a result by our rule.
- **`int-t2-off-s-ow` is an outlier**: every phase 71-116 ms (whole run 87.6 ms, 0 pipelines pending), against 53 ms in
  `int-t1-off-s-ow` 30 min earlier with the same exe and switches. It ran 22:00-22:07, right after R2's 600-s run and
  when the queue rule changed (other engineers' jobs may have run outside the slot then: not known). It is not a fault
  of the combination (it is the baseline arm), but it would inflate pair 2's gain: **fit pair 2 only if its on half is
  checked for the same slowdown; otherwise re-run pair 2** (`int-t4-*-s-ow`).
- Interleaving: from 21:38 on, the queue rule makes engineers take turns, so pairs 2-3 (open world) have other
  engineers' runs between their halves (prison pairs 1-3 and open-world pair 1 did not).

### 3.3 Same-run A/B inside the full configuration

- `VICTORY_POOL_PULL` (`int-abpull-s-prison`, `VICTORY_AB=20,VICTORY_POOL_PULL`, 420 s): **queued, not run**. Analyse
  with `python fault-sites\tools\critfit.py int-abpull-s-prison` (phase lines; no trace).
- `VICTORY_UPLOAD_AFTER_COPY`: not A/B-able on this build (above); own cost unmeasured.

## 4. Series X: not started

Per the coordinator's queue rule (Series X only after the S numbers are reported), no X run was queued. The X list is
ready: `scratchpad\int\x1.txt` (2 base + 2 full picture runs with 1700-1800, 2250, 2825, 3450, 3950, 4250, 5400-6960
captures; X checks on prison and open world; 3 prison + 3 open-world whole-run pairs, base = baseline + C2's X tuning,
on = + in place + pull; build `integrate-2` would show the "Panda" caption the coordinator asked for, and its first run
must be a warm-up). The coordinator's extra: if 1750 still shows speckle with K's fix, one more X picture run with
`VICTORY_TEXTURE_NO_WAIT=0`.

## 5. Hazards left open by earlier rounds

- **(a) title rewrites of arena bytes a recorded list still reads.** What `VICTORY_WC_INPLACE_FLIGHTS` counts [D, M]:
  each flight's shader writes in the arena joined into the flights' written ranges, so our CPU steps and memory-value
  waits over them wait for the card; in full S 9.8-13.9 of 14.8-17.7 flights a frame declare 388-440 ranges, 210-221 MiB
  a frame (it guards our CPU against the card's writes, not the card against the title's rewrites). The frame throttle
  (the guard for frame-paced rings the title rewrites): **waits 0, timed out 0 in every in-place run** (prison and
  open world). Still to run (queued): `int-pic-nofl-s-prison` (pictures with the guard off) and `int-fv-s-ow`
  (`VICTORY_FILL_FROM_CARD=verify`: the CPU snapshot against the card's constant copy, the CBV-rewrite measurement
  round 28B left unrun).
- **(b) the four-minute slow stretch (checks on).** **Not seen** in either checks run of the combination
  (`int-chk-s-prison`: only the cold start's first 35 s; `int-chk-s-ow`: none) nor in any other in-place S run so far
  (no 5-s frame line > 100 ms lasting 20 s after the start).
- **(c) the arena's address.** cpu 0xff80000000 (below 2^40) in every in-place S run (section 2.1).

## 6. Item 5 (`VICTORY_IP_SKIP_FRONT`): built, not measured

ddf54e6, default off, A/B-able; in `integrate-2`. [D] What it can save is small: in the streamed planner (the base env
has `VICTORY_FRONT_STREAM=1`) an arena step costs one same-key check, the arena gives one hull and `nothing_new` answers
it at once for a placed copy; expected well under 1 ms. Not traced or A/B'd (no slot). To measure:
`run.ps1 int-ipf-s-prison 420 "<full S>;VICTORY_AB=20,VICTORY_IP_SKIP_FRONT;VICTORY_CRIT_TRACE=E:/crash/victory-scarlett-5080-runs/serial-traces/int-ipf-s-prison.bin" -Build integrate-2`
after one warm-up run of `integrate-2`, then `crit_ab.py int-ipf-s-prison --skip 120`.

## 7. Item 6 (ray-tracing builder with in place): not run

## 8. Runs still queued when I handed back (they run without me; results land in `bench-int-*`)

`int-t2-on-s-ow`, `int-t3-off-s-ow`, `int-t3-on-s-ow` (open-world pairs: `python scratchpad\int\pairse.py
int-t1-off-s-ow=0 int-t1-on-s-ow=1 int-t2-off-s-ow=0 int-t2-on-s-ow=1 int-t3-off-s-ow=0 int-t3-on-s-ow=1`, or
`fault-sites\tools\pairfit.py` with the same arguments), `int-pic-base-s-prison` + `int-pic-full2-s-prison` (the
corridor / shirt question of section 2 and the guard's forearms in the corridor), `int-abpull-s-prison`,
`int-pic-nofl-s-prison`, `int-fv-s-ow`. Per-run counters: `python scratchpad\int\checks.py <label>`.

## 9. Not verified

- Open-world frame time (one clean pair only; pair 2's off half is an outlier; pair 3 not run).
- The pull's share inside the combination (`int-abpull-s-prison` not run); K's fix's own cost (not A/B-able).
- The guard's forearms in the corridor and the player's shirt at 6900/6960 in full S (in place moves the corridor past
  the capture window; same-moment baseline comparison queued).
- Hazard (a) by pictures and by the fill verify (queued); Series X entirely; items 5 (measurement) and 6.
- Release build not run (only `cargo check --release`); unit tests compiled, not run.

# I2 (engineer I2, from 22:14; results appended as they arrive)

Same tags (**[M]** measured, run named; **[I]** inferred; **[D]** read in the source). Every frame-time number is the
**diagnostics build at a 960x540 window**. All runs on `integrate-1` unless named. My tools:
`scratchpad\i2\` (`runcmp.py`, `ffx.py`, `ffxlo.py`, `q.ps1` = the queue launcher with the brief's switch strings).

## I2.1 The `int-t2-off-s-ow` outlier: explained (a baseline slow path, not the machine)

- **Not other engineers' jobs [M].** Nothing else held the machine 22:00-22:07: engineer T's build of `textold-1` began
  at 22:07:05 (first file in `target\textold`), R2's trace walk of `r2-tn1-s-prison` (via its slot wrapper) at 22:10:51,
  `tx-v1-s-prison` at 22:15. And the run's own meters do not look like a crowded machine: the process ran 659 ms of
  CPU a frame (578 in `int-t1-off-s-ow`), translation 222 thread-ms a frame (233), asking the write watch *faster*.
- **What was slow [M]: one step kind.** The submitting thread's "lists' steps" were 52-54 ms a frame (25-28 in
  `int-t1-off-s-ow`); in the step meter all of it is **`ledger::ffx_unskip in Batch::add`: median 45.7 ms a frame
  (p90 60.8), 1,288 ns a call, ~36,700 calls a frame, from 22:00:49 (the first gameplay seconds) to the end**. In every
  other `int-*` run (13 runs, both arms, both saves) it is **0.2-0.6 ms a frame at 13-23 ns a call** (`ffx.py`).
- **Why [D, M].** `ledger::ffx::unskip` (called by `Batch::add` for every refresh a skip would leave out) first tests the
  range against one interval `[LO, HI)` = the lowest and highest address the FidelityFX DLL's copies were ever told at
  (`ffx.rs` `meets`); only inside it does it lock `TOLD` and look the range's pages up one by one. Where the DLL's
  working memory lies is decided per run by allocation. In `int-t2-off-s-ow` its first tells (22:00:47) set
  **LO = 0x606d092d4 (24 GiB)**, below the title's buffers (0x5c..-0xb7.. in its copy lines), so nearly every refresh
  took the lock and the page walk. Other runs: LO 0xb9fd8f97d4 (`int-t1-off-s-ow`), 0xeec30f9814 (`int-t1-off-s-prison`),
  ...: above the title's buffers, the test filters, 20 ns. Scan of the 143 runs today with the meter (`ffxlo.py`): **LO
  below 0x7_0000_0000 in exactly one, this run.** (P's arena refresh cost in in-place runs before his fix was the same
  test failing for the arena at 0xff80000000, which lies inside `[LO, HI)` in most runs.)
- **So:** a rare, layout-dependent slow path of a **baseline** switch (`VICTORY_TOLD_FFX=1`), equally possible in either
  arm; not the combination's. Pair 2 is void (its off half pays ~45 ms of it). **Gate for every timing run from here:
  `ffx.py <label>` must show ffx_unskip < 2 ms a frame.** Ticket for the owner of the told-FFX code (not fixed here):
  the cheap test should not depend on where the DLL's memory falls (e.g. a page bitmap read without the lock, or a
  sorted list of told 64 KiB blocks instead of one min/max span).
- **Queue:** pair 2 re-run as `int-t4-off-s-ow`, `int-t4-on-s-ow` (adjacent in my order). I tried to cancel the now moot
  waiter `int-t2-on-s-ow` (I's) and was refused by the permission system (killing a process); it will run, and I use it
  only as a consistency check of the on arm, not in the fit.

## I2.2 The recurring "shaders touched pages that had no copy ... 0x1fffff0000" (in-place runs only): named

- **What the page is [D].** Translated shaders that read title memory by raw 40-bit address (`memory.rs`, `lower.rs`
  `memory_parts`) find it through a directory of `MEMORY_PAGES` = 2^21 pages of 64 KiB = **2^37 bytes (128 GiB)**; the
  page number is clamped to the last entry, which "is never filled". **0x1fffff0000 is that last entry: every address at
  or above 128 GiB.** The host also only makes ready 40-bit addresses whose high dword is 1..=0x1F (`memory::ready`).
- **Who reads it [M, from the frame listings].** `CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar` (and the
  same shape in `CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar`) take title addresses in pairs
  of root constants (u12/u13, u14/u15, u18/u19). **Copy mode** (`captures-pl-cb-off-1`, 4000-4170): u12/u13 =
  0x5c8dae00 / **0x9** -> 0x9_5c8dae00, the wc arena below 128 GiB, held. **In place** (`captures-int-pic-full-s-prison`
  4600-6960, `captures-int-pic-full-s-ow` 4750): 0x93ed8500 / **0xff** -> 0xff_93ed8500, the in-place arena (cpu
  0xff80000000, 1 TiB) beyond the directory: those loads read 0. That is the one page, every frame, from the first frame
  with such a program (~1200), in every in-place run and in none in copy mode.
- **Does it matter [I].** With the builder off (`VICTORY_PROBE_RAYS=1`, the baseline) every node test answers as for an
  empty structure and "no node is read" (`intersect.rs`): the ray ends as a miss whatever those loads return, so the
  output should be the same; the pictures (I's and mine, below) are the check. **With the builder on it would matter**:
  structures or tables the title keeps in the arena would be out of reach of the builder and the walkers once the arena
  is at 0xff80000000 (X in place: 0xff00000000, the same). That is what item 3's builder run must show; a native fix
  would be a directory that reaches the arena (one more window of entries for the in-place arena, or the arena placed
  below 128 GiB if the title's 40-bit constraint allows it). No diagnostics run spent on it.

## I2.3 Runs read so far (state at the reboot call, 23:08)

| run | finished | result | gate (`ffx.py`) | use |
|---|---|---|---|---|
| `int-t2-on-s-ow` (full S, open world, 300 s, `VICTORY_AB=20,VICTORY_NOOP_PHASE`) | 22:44 | complete, exit 0; 18 phases, **median of phase medians 45.0 ms** at 7,138 draws (mean 45.3); at pacing 0/18 | ffx_unskip 0.41 ms a frame, 14 ns a call: clean | consistency check of the on arm only (its off half is void): `int-t1-on-s-ow` 45.6 ms at 7,134 draws, so the on arm reproduces within 0.6 ms |

Not run yet when the reboot was called: everything below. Open world therefore still has **one** clean pair
(`int-t1-*-s-ow`: 53.0 -> 45.6 ms, -7.4; fit -9.32, se 1.26, 36 phases).

**Commit figures and the outlier (the coordinator's question).** `fault-sites\commit-samples.txt` holds one sample only
(23:00:32: 67.9 of 73.3 GB committed, 5.5 left, with `tx-v1-s-ow`'s game at 22.3 GB private); there is no sample from
22:00-22:07, so the commit level during `int-t2-off-s-ow` is unknown. It is not needed to explain that run: the step
meter accounts for the extra time directly (ffx_unskip 45.7 ms of the ~33 ms-a-frame excess and more, I2.1), the cause
is the told range's low LO (an address-layout fact of that run, which commit pressure does not set), and the run's
other work (write-watch asking, translation, process CPU per frame) was not slower. Commit pressure may still have
slowed other things a little; it cannot be separated now.

## I2.4 Queued when the PC was rebooted (none of them had started; all lost with the reboot)

Exact command lines (verbatim, from the waiting `run.ps1` processes): `fault-sites\tools\i2\queued-at-reboot.txt`,
one per line, in queue order. Switch strings: **B** = the brief's baseline switches; **XT** =
`VICTORY_WC_ARENA_MB=2199;VICTORY_WC_ARENA_WINDOW=0x22210000,0x6600000;VICTORY_DEMAND_READBACK=wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048`;
**IP** = `VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1`; **T** = `VICTORY_AB=20,VICTORY_NOOP_PHASE`. All `-Build integrate-1`.
Relaunch each with `powershell -File fault-sites\tools\i2\q.ps1 <label> <s> <S-base|S-full|X-base|X-full> <saves>
<profile> integrate-1 "<extra>"` (it builds the same strings and skips labels already done or waiting).

Order I will use after the reboot (timing pairs first, the machine being fresh):

| # | label | s | switches | saves / profile | why |
|---|---|---|---|---|---|
| 1 | `int-t3-off-s-ow` | 300 | B;T | mandy / S | open-world pair 3 |
| 2 | `int-t3-on-s-ow` | 300 | B;IP;T | mandy / S | |
| 3 | `int-t4-off-s-ow` | 300 | B;T | mandy / S | pair 2 re-run (pair 2 void, I2.1) |
| 4 | `int-t4-on-s-ow` | 300 | B;IP;T | mandy / S | |
| 5 | `int-abpull-s-prison` | 420 | B;IP;`VICTORY_AB=20,VICTORY_POOL_PULL` | prison / S | the pull on top of in place |
| 6 | `int-pic-base-s-prison` | 400 | B; captures 1750,2825,3950-5950 /50, 6000-7000 /25 into `captures-int-pic-base-s-prison` | prison / S | corridor shirt question (baseline) |
| 7 | `int-pic-full2-s-prison` | 400 | B;IP; captures 6800-7800 /25, 8192 into `captures-int-pic-full2-s-prison` | prison / S | corridor shirt question (full S) |
| 8 | `int-pic-nofl-s-prison` | 400 | B;IP;`VICTORY_WC_INPLACE_FLIGHTS=0`; captures (see file) | prison / S | flights guard off |
| 9 | `int-fv-s-ow` | 300 | B;IP;`VICTORY_FILL_FROM_CARD=verify` | mandy / S | fill verify |
| 10 | `int-xpic-base-prison` | 450 | B;XT; captures 1700-1800 /25, 2250, 2825, 3450, 3950, 4250, 5400-7500 /50 | prison / X | X base pictures (1750 face) |
| 11 | `int-xpic-full-prison` | 450 | B;XT;IP; same captures | prison / X | X full pictures |
| 12 | `int-xchk-prison` | 420 | B;XT;IP;`VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1` | prison / X | X checks |
| 13 | `int-xchk-ow` | 420 | as 12 | mandy / X | X checks |

Then (not queued before the reboot, decided after the X pictures): X pairs `int-xt{1,2,3}-{off,on}-prison` and
`-ow` (B;XT;T against B;XT;IP;T, 300 s), `VICTORY_TEXTURE_NO_WAIT=0` X picture run only if 1750 still speckles, item 3.

Nothing changed in `candidate-5080-integrate` (clean at 00d795a); no build of mine; my tools copied from the scratchpad
to `fault-sites\tools\i2\` (with engineer I's `pairse.py`, `checks.py`, `sheet.py`, `crop.py`, `quiet.ps1`).

**After the reboot (23:16; 23:18 clean reading: commit 12.7 of 78.4 GB).** Re-queued at 23:19-23:20 in the order of
the table, with the open-world pairs first (`fault-sites\tools\i2\q.ps1`, `requeue.ps1`); no other engineer had a
test waiting, so pairs 3 and 4 run back to back on the fresh machine. Build `integrate-3` (I2.5) took the slot
23:26:43-23:28:46, between `int-t3-off-s-ow` and `int-t3-on-s-ow` (no game running).

## I2.6 Series S open world: fresh machine against aged machine [M]

All runs `integrate-1`, 300 s, `VICTORY_AB=20,VICTORY_NOOP_PHASE`, open-world save, diagnostics build, 960x540 window.
Every run passes the ffx gate (ffx_unskip 0.37-0.66 ms a frame, 14-17 ns a call). Fits: `fault-sites\tools\i2\pairse2.py`
(engineer I's `pairse.py` fit; phase number from the log as the phase regressor; optional dropped phases).

| pair | machine | off run median (draws) | on run median (draws) | on - off | beside the runs |
|---|---|---|---|---|---|
| 1 `int-t1-*` (21:31-21:45) | **aged** (5 GB of commit left at 23:00, nonpaged pool 5.1 GB) | 53.0 (7,083) | 45.6 (7,134) | -7.4 | nothing known |
| 2 `int-t2-*` | aged | void (I2.1) | 45.0 (7,138) | - | - |
| 3 `int-t3-*` (23:19-23:36) | **fresh** (rebooted 23:16; 23:34: 47.4 of 78.4 GB used with the game, nonpaged 1.5 GB) | 45.9 (6,854) | 42.3 (6,886) | -3.6 | my build `integrate-3` 23:26:43-23:28:46 between the halves, no game running; nothing beside either half |
| 4 `int-t4-*` (23:36-23:43, 23:52-23:59) | fresh (start of the on half: 21.4 of 78.4 GB used, nonpaged 1.5 GB) | 46.2 (7,226) | 40.4 (7,094, phases 2-5 dropped) | -5.8 | off half: nothing (the `sections` build began 23:42:47, 3 s after it ended); **on half: engineer K3's offline shader scan ran 23:52-23:55** (see below) |

- **Fresh machine (pairs 3 and 4): median -4.82 ms (se 0.53)**, 64 phases; mean -6.56 (se 0.84); p90 -9.79 (se 1.07);
  per-pair run-median differences -3.6 / -5.8 (mean -4.70, se 1.10). Run medians off 45.9 / 46.2, on 42.3 / 40.4 ms.
  Phases at the 33.3 ms pacing: off 0/32, on 1/32. (With nothing dropped: -5.03, se 0.54.)
- **Aged machine (pair 1 alone): -9.32 (se 1.26)**, run medians 53.0 -> 45.6. One pair; not a result on its own.
- All three clean pairs pooled: -6.43 (se 0.89); per-pair -7.4 / -3.6 / -5.8 (mean -5.58, se 1.09). Pooling mixes the
  two machine states; I give the fresh number as the open-world result.
- **K3's scan beside `int-t4-on-s-ow`.** It overlapped the load and phases 2-5 (ends 23:54:00-23:55:00): those phases
  ran 2.4-3.6 ms slower than the same phases of `int-t3-on-s-ow` at similar draws (46.6 / 40.2 / 36.3 / 37.3 against
  43.0 / 37.1 / 33.9 / 34.5), phase 6 (to 23:55:20) and later match (35.7 vs 36.6; 8-12 within 1 ms). **I dropped phases
  2-5 from both halves of pair 4** (the same phase numbers, so the pair stays balanced) rather than re-run the half:
  14 clean phases a half remain, and the fit moves by 0.2 ms either way (-4.82 dropped, -5.03 kept).

**What the reboot changed, stage by stage** (`fault-sites\tools\i2\prepcmp.py`: medians of the 1-s lines over the
gameplay phases; the submitting thread's "preparing per frame" stages, ms a frame):

| arm, run | frame (run median) | asking the write watch | flights' writes | lists' steps (of them refreshes / copies and fills) | copies in the card's memory | sending | sum of these | process CPU a frame user / kernel |
|---|---|---|---|---|---|---|---|---|
| off, aged `int-t1-off-s-ow` | 53.0 | 8.2 | 1.4 | 24.7 (11.5 / 4.7) | 10.3 | 2.3 | 46.9 | 502 / 77 |
| off, fresh `int-t3-off-s-ow` | 45.9 | 7.2 | 1.6 | 22.1 (10.2 / 4.3) | 9.5 | 2.1 | 42.5 | 486 / 81 |
| off, fresh `int-t4-off-s-ow` | 46.2 | 7.6 | 1.5 | 23.0 (10.6 / 4.4) | 9.8 | 2.1 | 44.0 | 477 / 85 |
| on, aged `int-t1-on-s-ow` | 45.6 | 4.5 | 1.2 | 18.2 (8.3 / 1.9) | 4.7 | 2.2 | 30.8 | 455 / 63 |
| on, aged `int-t2-on-s-ow` | 45.0 | 4.4 | 1.3 | 17.5 (8.0 / 2.0) | 4.7 | 2.2 | 30.1 | 472 / 59 |
| on, fresh `int-t3-on-s-ow` | 42.3 | 4.2 | 1.3 | 17.6 (8.3 / 1.9) | 4.7 | 2.1 | 29.9 | 474 / 73 |
| on, fresh `int-t4-on-s-ow` | 40.4 | 4.1 | 1.4 | 16.9 (7.8 / 1.8) | 4.5 | 2.1 | 29.0 | 437 / 67 |

- **Off arm, aged -> fresh: frame -7.0 ms (53.0 -> 46.05); its submitting-thread stages -3.6 ms** (46.9 -> 43.25):
  lists' steps -2.15 (refreshes -1.1, copies and fills -0.35, the rest -0.7), asking the write watch -0.8 (kernel
  askings 385 over 388 MB in 2.7 ms -> 365 over 341-383 MB in 2.1-2.4 ms), copies in the card's memory -0.65, sending
  -0.2; flights' writes +0.15.
- **On arm, aged -> fresh: frame -4.0 ms (45.3 -> 41.35); its stages -1.0 ms** (30.45 -> 29.45), spread thinly
  (lists' steps -0.6, asking -0.3, card copies -0.1).
- So the off arm's own submit work shrank 3.6x as much as the on arm's, and it is the work that moves the most bytes
  through title memory (the refresh copies, the write-watch askings over ~380 MB a frame, the card-memory sends: what
  in place and the pull remove). **[I]** On the aged machine (5 GB of commit left, 5.1 GB of nonpaged pool) those
  memory-heavy and kernel-heavy steps were slower, which penalised the baseline more than the combination. About half of
  each arm's frame change is outside these stages (the process used about the same CPU a frame, 560-580 ms, in less
  wall time): the rest of the path waited less too. The sampler (`fault-sites\tools\i2\sampler.ps1`) now writes a
  commit line into `fault-sites\commit-samples.txt` at the start of every int run, so a slide back can be seen.

## I2.7 Series S prison on the fresh machine [M]

Same set-up as I2.6 (prison save). The lead put the six runs next in the queue; other engineers' runs fell between
pairs, never between the halves of a pair. Commit at each start is in `fault-sites\commit-samples.txt` (20-35 GB used of
78.4, nonpaged pool 1.3-1.6 GB). Compilers and other processes beside each run are in `fault-sites\tools\i2\sampler.log`.

| pair | off run median (draws) | on run median (draws) | on - off | phases at pacing off / on | beside the runs |
|---|---|---|---|---|---|
| 5 `int-t5-*` (00:37-00:52) | 42.4 (4,744) | 33.4 (4,088) | -9.0 | 1/13 / 12/16 | nothing |
| 6 `int-t6-*` (01:05-01:19) | **void**: 46.9 | (33.6) | - | - | **engineer CC's diag build (`target\cardcopy`, rustc to 438 s of CPU) beside the off half from 01:08:18**, and its first gameplay phases 4-11 ms slow; the on half (33.6) is used only as a check |
| 7 `int-t7-*` (02:14-02:29) | 42.5 (4,709) | 33.4 (4,233) | -9.1 | 0/11 / 10/15 | a python process during the off half's load only (02:14:46-02:14:56, before the first measured phase); its first gameplay phase is slow (82 ms, 121 frames; cold pipelines, as in other runs' first phase) |
| 6b `int-t6b-*` (03:45-03:59) | 41.4 (4,670) | 33.4 (4,244) | -8.0 | 2/14 / 10/15 | nothing |

- **Fresh machine, pairs 5, 7, 6b: per-pair run-median differences -9.0 / -9.1 / -8.0, mean -8.68 ms (se 0.37)**;
  phase fit median -7.76 (se 1.20), 84 phases; mean -11.99 (se 2.90). Run medians off 42.4 / 42.5 / 41.4, on 33.4 / 33.4
  / 33.4 ms. **Phases at the 33.3 ms pacing: off 3/38 (8 %), on 32/46 (70 %).** Every run passes the ffx gate.
- **Aged machine, pairs 1-3** (20:31-21:14, refitted with the same tool): per-pair -8.0 / -9.7 / -7.9 (mean -8.55, se
  0.58); fit median -8.01 (se 1.93) [I's `pairse.py` with the in-run phase index: -9.17, se 2.00]. Run medians off 44.8 /
  44.8 / 44.0, on 36.8 / 35.0 / 36.1; at pacing on 13/36 (36 %).
- **So in the prison the gain is the same on both machines, about 8.6 ms of run median**; what changed is that the
  fresh machine takes both arms ~2.5 ms faster, and the combination now sits on the title's 30 fps cap in 70 % of the
  phases (the on arm's run median is 33.4 ms in all three pairs): the cap, not our work, now limits the prison gain.
- **Stages, prison** (`prepcmp.py`, ms a frame): off arm aged (pairs 1-3) ask 7.1, lists' steps 20.7 (refreshes 10.5),
  card copies 8.2, sending 1.7, flights 1.4 = 39.0; fresh (5, 7, 6b) 6.6, 20.3 (10.5), 8.1, 1.6, 1.3 = 37.9: **-1.1**.
  On arm aged 3.8, 16.2 (7.9), 4.8, 1.7, 1.2 = 27.7; fresh 3.3, 14.8 (7.4), 4.6, 1.7, 0.8 = 25.2: **-2.5**. In the prison
  the aged machine did not weigh on the baseline's submit work more than on the combination's (unlike the open world,
  I2.6, where the off arm's stages shrank 3.6 ms and the on arm's 1.0).

## I2.8 Series S verdict (03:59; pictures of the corridor still to come)

Numbers are the diagnostics build at a 960x540 window, `integrate-1`, baseline = the brief's switches, full S = + in
place + pull.

| | fresh machine (what a normally rebooted PC shows) | aged machine (175 h up, 5 GB of commit left) |
|---|---|---|
| prison, run medians | **42.1 -> 33.4 ms, -8.7 (se 0.4), 3 pairs**; on at the 33.3 ms pacing in 70 % of phases | 44.5 -> 36.0, -8.6 (se 0.6), 3 pairs; 36 % at pacing |
| open world, run medians | **46.05 -> 41.35 ms, -4.7 (se 1.1), 2 pairs** (fit -4.8, se 0.5); 1/32 phases at pacing | 53.0 -> 45.6, -7.4, 1 pair (not a result alone) |

- **The owner should expect the fresh-machine numbers**: the prison at the title's 30 fps pacing most of the time
  (33.4 ms run median) and the open world about 4.7 ms a frame faster (46 -> 41 ms, not yet at pacing). The aged
  machine's larger open-world gain came from a baseline slowed by the machine's state (I2.6), not from the combination.
- **Verified [M]:** checks clean on both saves (I: told check PASS 106/0, card check THE BUG 0, pool K1-K3 0, in
  `int-chk-s-prison` and `int-chk-s-ow`); the frame gains above; every timing run free of the told-FFX slow path; the
  arena below 2^40 in every in-place run; I's pictures of the prison (faces, ponytail, the doorway guard, C block) and
  the open world right apart from the known planes.
- **Not yet verified:** the corridor question (the dark shapes on the player's shirt at 6900/6960 in full S: my reading
  of the existing frames is that they are transient, the back is normal at 6950 and dark at 6960, the shirt shapes come
  in a frame with planes, so plane shadows [I]; the baseline/full pair that settles it, `int-pic-base-s-prison` and
  `int-pic-full2-s-prison`, is next in my queue); the pull's share on top of in place (`int-abpull-s-prison`); the
  fill verify (`int-fv-s-ow`). `int-pic-nofl-s-prison` withdrawn at 03:18 (the lead asked for moot runs to go; the
  flights guard stays on in the combination, so pictures with it off are not needed for this verdict). Release build
  not run.
- **[Superseded at 05:10 by I2.9: the condition failed; Series S: NOT YET.]** Verdict as written at 03:59: **fit to
  become the baseline on `main`**, with one condition: the corridor pair must show the
  shirt shapes in the baseline as well (or only in frames with planes). If the full configuration shows them in frames
  without planes and the baseline does not, the verdict becomes "not yet". Take also 81f13a5 (I2.5), a baseline bug
  that can cost any run 45 ms a frame by chance.
- **Which commits the verdict covers.** Measured: build `integrate-1` = **9341d4d** (every S number and picture above).
  On top of it on `integrate`: a621bde (merge of `main` d80c261, the "Panda" caption), ddf54e6
  (`VICTORY_IP_SKIP_FRONT`, default off: no change unless set), 00d795a (test code only), **81f13a5** (the told-FFX
  quick no, I2.5: the same answers, cheaper; unit-tested, its proof run `int-ffxfix-s-ow` queued) - these four are in
  the merge set (the first three change nothing measured; the fourth after its run). **Not in the merge set: 0f97598**
  (`VICTORY_WC_INPLACE_BELOW`, the item-3 prototype; default 40 = no change, but unchecked): merge `integrate` **at
  81f13a5**, not at its tip.

## I2.9 The corridor pair: the condition FAILS (05:10)

Runs (fresh machine, `integrate-1`, captures every 25 frames): `int-pic-base-s-prison` (baseline switches, 04:42-04:50,
captures 6000-7000 plus 1750, 2825, 3950-5950 every 50) and `int-pic-full2-s-prison` (full S, 04:51-04:59, captures
6800-7800, 8192). **`int-pic-full2-s-prison` ran beside engineer TH's 10-job pipeline warm** (started 04:51:13 through
safe-build, which allows it beside a picture run); `int-pic-base-s-prison` ran alone. Load does not excuse a picture
fault but it changes timing; the repeat `int-pic-full3-s-prison` (same settings) is queued to say whether the marks
need that load. Both complete, exit 0, 0 errors. **Warm:** no capture of either run has pipelines being made on the
nearest frame line (`fault-sites\tools\i2\align.py`; only full2's loading frames 1-512 do). All frames below viewed by
me at full size (side by side, `fault-sites\tools\i2\pair.py`) or at 640x360 (`grid.py`).

**Frame numbers do not line up between the two runs.** The combination draws more frames per second (33 against 42
ms) through the same real-time cutscene, so the same moment has a higher frame number: the corridor walk is base
5850-6425 and full2 6800-7450, with a growing offset (about +850 at its start, +1,025 at the STOP sign). I matched
moments by the subtitle on screen and the camera. Each row below is one moment.

| moment (subtitle / shot) | baseline frame(s) | shapes on a character | wall marks | planes | combination frame(s) | shapes on a character | wall marks | planes |
|---|---|---|---|---|---|---|---|---|
| "Yo, why's everything running so late?" (player ahead, doors both sides) | 5950 | no | no | no | 6800 | **yes**: her right forearm black, right thigh black to the knee | **yes**: black jagged line along the left wainscot, black crust on both door frames | no |
| same, later | (5950) | no | no | no | 6825 | no | **yes** (black jagged lines on the left wall) | no |
| "Shit, you haven't heard?" (guard left, player right) | 6000, 6025, 6050, 6075 | no | no | no | 6850, 6875 | no | **yes** (black crust along the right door frame and the ceiling line) | no |
| guard's hand on her back | 6100 | no | no | no | 6900 | no | **yes** (black lines on the left wall) | no |
| "Oh, shit. So who they got me with now?" | 6125-6200 | no | no | no | 6925, 6950, 6975 | no | yes, small (top of the walls) | no |
| "Somebody named Gates" (guard and player walking, doors with notices on the right) | 6225, 6250 | no | no | no | 7000, 7025, 7050, 7075 | no | **yes**: black slab above the right door, black shapes on the left wall top | no |
| "Yo, he didn't get caught for bringing" | 6275, 6300 | (player hidden) | no | no | 7100, 7125 | no | **yes** (black slab above the right door, beside the notice board that base 6150/6175 show clean) | no |
| (no baseline capture of this moment) | - | - | - | - | 7150, 7175 | **yes**: her upper back black from the shoulders to mid-back, ponytail visible on it (at 7125 the same back is orange with "INMATE") | **yes** | no |
| "Okay..." | (6325) | - | no | no | 7200, 7225 | (hidden) | **yes**: large black slabs above both doors | 7225: a diagonal plank |
| walking to the gate (no subtitle) | (6325) | no | no | no | 7250, 7275, 7300 | no | 7250: a dark slab on the right wall | 7250 (the slab) |
| "Nah, nah" / "Word is he got caught..." (at the gate) | 6350, 6375, 6400 (her head hidden behind the guard) | no | no | no | 7325-7425 | unclear: her hair light grey in the gate's back light (dark brown at 6800-7100 and 7650; no baseline frame shows her head here) | no | no |
| STOP sign | 6425 | no | no | no | 7450 | no | no | no |
| the window and cell door ("Dirty f...") | 6450, 6475, 6500 | no | no | no | 7475-7575 | no | no | **7475: a diagonal plank and a coloured quad; 7550: a slab** |
| C block entry | 6525, 6550, 6575 | no | no | 6575: a bright diagonal shape | 7600-7675 | no | no | no |

**Counts over the matched span** (baseline 5950-6575, 26 captures; combination 6800-7675, 36 captures):
- **frames with a shape on a skinned character: baseline 0 of 26; combination 3 of 36** (6800, 7150, 7175). In engineer
  I's aged full-S run the same class shows at 6900 (shirt front) and 6960 (back): 2 of the 11 corridor and door frames.
- **frames with black marks on the walls or door frames: baseline 0 of 26; combination 17 of 36** (6800-7125 every
  frame, 7150-7250). These are not planes: they sit still on the same places of the wall for 450 frames (6800-7250),
  follow the walls' and door frames' edges and the wainscot line like decals (soot and peeled paint drawn opaque black),
  and the baseline at the same moments shows those walls clean. Engineer I's aged full-S run shows the walls clean at
  6950/6960 (other moments): the wall marks are intermittent between runs.
- planes: baseline 1 (6575); combination 4 (7225, 7250, 7475, 7550): the known class, not counted.

**Verdict on the condition: FAILS.** At the same moments the combination shows black shapes on the player's clothes and
arm and black marks on the walls that the baseline does not show, and they are not the warped planes. So **Series S:
not yet** (I2.8's numbers stand; the picture gate does not pass). Inferred, not proved: a texture or decal input of
the combination's (a texture in the in-place arena whose new contents are not taken, or data the pull hands over
early/late) drawn with stale or zero texels; R3's finding (stale skinning bytes, section 0xe70) would explain
character shapes in both configurations but not wall decals that only the combination shows.

**Next runs that would say which half causes it** (not queued; for the lead to order): `int-pic-ip-s-prison` (baseline +
`VICTORY_WC_INPLACE=1` only, captures 6750-7500 every 25) and `int-pic-pull-s-prison` (baseline + `VICTORY_POOL_PULL=1`
only, captures 5850-6600 every 25), and a repeat of `int-pic-full2-s-prison` for the frequency. The frame listings
(`frame-N-ops.txt`) of full2 7100/7125 against base 6275/6300 can then name the decal draws and their textures.

## I2.10 The black marks: what can and cannot see them; state of the investigation (05:25)

**Why both checks passed on a build that draws this (the blind class, plain words).** The told check compares bound
*buffer* ranges (vertex, index, root views, tables, indirect arguments): title bytes against our CPU copy. The card
check reads back *buffer* copies in the card's memory against their CPU side and the title. **Nothing compares a
texture resource with the title bytes it was made from**, and **the in-place arena has no second copy to disagree
with**: it is the card's memory, the title writes it directly, and both checks leave it out. A texture in the arena
that the title filled after we last read it is invisible to both. A fix is not done until a check exists that would
have caught this.

**How in place keeps arena textures current [D]** (`texture.rs` `refresh_in_place`, `wcinplace.rs`): a texture in the
arena is read (de-tiled into our texture) at its first refresh and afterwards **only when a tell names its 64 KiB block
after its last read** (the title's hooked writers, kernel and our writes, the card's writes landed); otherwise it is
"passed over". A slow safety net hashes one texture in 64 frames within 256 KiB a frame, so **a texture over 256 KiB
is never checked by it**. full2 [M]: 21.3 arena-texture refreshes a frame, 20.3 passed over with no tell, 1.0 read;
the net hashed 2,254 bytes a frame and found 0; tells: title 118, kernel and ours 0.0, the card's 382 a frame.
Hypothesis to test: a decal/dirt texture in the arena, larger than 256 KiB, read once before the title (or a writer
no tell names) filled it, keeps zero or old texels: BC blocks of zeros decode to opaque black, which is what the
marks look like, and they would sit still for as long as the texture lives.

**Counts so far (others' captures, via the lead):** baseline 0 of 73 (K4) + 0 of 26 (mine); combination in the city 0
of 17 (T), `cc-chk2` 0 of 2, `th-pic1` 0 of 1; marks seen only in `int-pic-full2-s-prison` (walls and player) and, on
the player, in I's aged `int-pic-full-s-prison`.

**Runs in flight for it (in queue order; how to read each):**
1. `int-pic-ip-s-prison` (baseline + in place only; captures 6750-7500 /25) and `int-pic-pull-s-prison` (baseline + pull
   only; 5800-6600 /25): which switch carries the marks. Read like I2.9 (`fault-sites\tools\i2\grid.py`, `pair.py`
   against `int-pic-base-s-prison` matched by subtitle; walls above the right door beside the notice board, the
   left wainscot line, the door frames; the player's arms, legs and back).
2. `int-pic-full3-s-prison` (full2's settings verbatim): the frequency without TH's warm beside it.
3. `int-dump-full-s-prison` (full S, captures 6825, 7075, 7150, `VICTORY_DUMP_TARGETS=1`; on `integrate-1`, so its
   listings are partial): `python fault-sites\tools\th\dumpsheet.py <captures dir> <frame> <out.png>`; the first
   dumped target in order that carries the black names the pass; check DROPPED reasons in the ops file.
4. Then as before: `int-ffxfix-s-ow` (the told-FFX proof: `ffx.py` per phase; ONE_SPAN phases should cost ~45 ms,
   the others ~0.5), `int-abpull-s-prison` (`critfit.py`), `int-fv-s-ow` (`checks.py`), Series X pictures and checks.

**Code on `integrate` since the verdict build (local, not pushed):** 81f13a5 (told-FFX fix, merge set), 0f97598
(`VICTORY_WC_INPLACE_BELOW`, not in the merge set), **02e906d** (cherry-pick of planes cbc1f00,
`VICTORY_OPS_BY_RECORDING=1`: whole frame listings, diagnostics only, default off; not in the merge set), d4ab401 (its
release-build fix), **d811c46** (`VICTORY_WC_TEXTURE_AUDIT=1`, the arena texture audit; build `integrate-5`, used by
`int-dump-full-s-prison` with `VICTORY_OPS_BY_RECORDING=1`), **05d3826** (audit: who told last per block, the stale
texture's return, told re-reads with the same bytes, the title's write-lock window over a stale texture with
`VICTORY_LOCK_METER=1`; build `integrate-6`, used by `int-audit-s-prison`: full S + audit + lock meter + told and card
checks, 600 s, captures 5800-7600 every 50). All diagnostics, default off, none in the merge set. Read the audit with
`Select-String bench-int-audit-s-prison\stderr.log -Pattern 'AUDIT'` (the per-texture WARN lines, the 5-s counts). Next step planned: a diagnostics audit of arena textures (every passed-over texture re-hashed in turn, no size
limit, a change with no tell logged with its address, size, format, last read and last tell) - the check that would
have caught this - built with 02e906d as `integrate-5` for a dump run with whole listings.

## I2.11 The halves (05:42)

- **`int-pic-ip-s-prison`** (baseline + in place only, `integrate-1`, 05:21-05:31; captures 6750-7500 /25, 31 frames,
  viewed as a sheet and 6775/6850/6950/7000/7125/7200 at 640x360): the corridor walk is covered (subtitles "Shit, you
  haven't heard?" to the STOP sign). **Wall marks 0 of 31; shapes on the player 0 of 31**; walls above the right door
  beside the notice board clean (7000-7200, the spot full2 marked); planes at 6950 (a large dark diagonal plank), 7075,
  7425, 7500 (the known class).
- **`int-pic-pull-s-prison`** (baseline + pull only, 05:33-05:41; captures 5800-6600 /25): this run was further ahead
  than planned, so its window holds only the corridor's end (5800, 5825), the gate (5850-6050), the STOP sign, the door
  and window, and C block. **Wall marks 0 of 33, shapes on the player 0**; planes at 5800 and 6150/6200; 6100 shows
  the player with glowing eyes and light hair (the known baseline "glowing eyes" class). It does not test the walls
  where full2 marked them.
- So neither half alone reproduced the marks in these windows; together with the others' counts (0 in 73 + 26
  baseline frames, 0 in 20 combination frames elsewhere) the marks so far are a rare event of the full configuration
  (full2), plus the player shapes in I's aged run. `int-pic-full3-s-prison`, the dump and the audit run decide.
- **`int-pic-full3-s-prison`** (full2's settings verbatim, `integrate-1`, ~05:59-06:08, nothing heavy beside it per
  the queue): same corridor span (6800-7675), viewed as a sheet and 6825/6900/7050/7150/7200/7225 at 640x360 (the
  spots full2 marked: door frames, the left wainscot line, above the right door beside the notice board). **Wall marks
  0 of 36, shapes on the player 0 of 36**; planes at 7575 and 7650.
- **So the marks need the load that ran beside full2** (TH's 10-job warm): same build, same switches, same moments,
  clean when the machine is quiet [M, one repeat]. [I] That fits a race in the in-place texture path rather than a
  writer that is never told: a texture in the arena read (de-tiled) **after a tell was counted but before the bytes the
  tell announced were on the card** (a card copy or shader write noted when recorded/submitted, landing later) takes
  old or zero texels and records the tell as seen, so no later tell asks for it again; a busy machine (the warm's 10
  jobs) stretches that window. Engineer T's lock-window writer (textures filled through the title's inner lock, untold
  in place) is the other candidate; the audit run (`int-audit-s-prison`) logs, per stale texture, who told last and
  the lock window over it, which separates the two. If the audit reads zero on a quiet machine, the next audit run
  should run beside a synthetic load (a safe-build job of comparable size) to reproduce full2's condition.
- **`int-dump-full-s-prison`** (`integrate-5`: full S + audit + whole listings + target dumps at 6825/7075/7150; quiet
  machine, ~06:10-06:17): **missed the corridor** - this run was far ahead, already in C block at 6825 (the scene's
  frame number varies widely between in-place runs), so its dumps show no marks to trace. Its audit [M]: ~130-160
  arena textures hashed again every 5 s (**0.4-0.5 MiB**: the arena textures a refresh passes over are small, about
  20 a frame), **0 changed with no tell**, 0 distinct stale textures over the run; the meter: refreshes 20.5 a frame,
  passed over 19.5, read 1.0 (56 KB), tells title 93.5, kernel and ours 0.0, the card's 395 a frame. So on a quiet
  machine nothing in the arena is stale, and there is **no large arena texture** among those passed over - which
  weakens the "decal atlas over 256 KiB in the arena" reading.
- **`int-audit-load-s-prison`** (queued by the lead's order): `integrate-6`, full S + audit + `VICTORY_LOCK_METER=1` +
  whole listings + target dumps at 6800, 6850, 6900, 7000-7200 /50 (on this build a dump is taken at *every* capture
  frame, so the capture list is kept to these 8), no checks; beside TH's 10-job warm (`warm.ps1 -Build thin-4 -EnvFrom
  bench-lead-city-warm\env.txt -Add VICTORY_BIND_NATIVE=1 -Jobs 10`) against a scratch cache
  (`i2-warm-cache`, holding only a copy of TH's `early-pipelines.txt` book, so it translates and makes everything:
  at least as heavy as full2's neighbour), started through safe-build when the run's bench folder appears and stopped
  when its result appears (`fault-sites\tools\i2\loadrun.ps1`, log `loadrun.log`).

## I2.12 [WITHDRAWN at 06:55 - an artifact of my own diagnostics; see the correction below]

**Correction (engineer T found it; verified in the logs) [M].** In both audit runs `VICTORY_LOCK_METER=1` made
`victory-hle` lockhook hook the title's buffer unlock 0x144e8abe0 first (`F23: buffer unlock hooked`), and the told
port's own entry hook on the same function was then refused: `told: an entry hook's bytes are not found once ... left
out hook="buffer unlock 0x144e8abe0" hits=0` (11:17:56 in `int-audit-s-prison`, 11:30:11 in
`int-audit-load-s-prison`). That unlock hook is what tells every write window at its unlock - into `wcinplace::told`
among others. **So the five stale arena textures below were caused by the lock meter removing the tell, not by the
configuration under test.** Without the lock meter: `int-dump-full-s-prison` (audit on, no lock meter) found **0**
stale arena textures, and `int-pic-full2-s-prison` (the marked run) and T's `tx-unmap-s-prison` have the told unlock
hook installed; T's trace on 0xff94450000+0x660000 shows every unlock of those textures told as "the title's hooked
writers", with the audit reading 0. **The arena-texture path is not shown to be at fault; the black marks of full2
remain unexplained.** The next audit run must go without the lock meter (lock windows, if wanted, from T's
`VICTORY_LOCK_TELL=log` on textold-6/7, which hooks only the inner lock). The table is kept below as the record of what
the lock meter does to this configuration (a hazard for any diagnostics run that sets it).

### (withdrawn) The audit's finding with the lock meter on

`int-audit-s-prison` (`integrate-6`, full S + `VICTORY_WC_TEXTURE_AUDIT=1` + `VICTORY_LOCK_METER=1` + told and card
checks, 600 s, quiet machine, ~06:20-06:30; complete, exit 0; told check PASS 141 / FAIL 0, card check THE BUG 0, pool
K1-K3 0 - **both checks green while the audit counts stale textures**) [M]:

| texture (arena address) | bytes | shape / format | the title's write-lock window over it | first found stale | stale spells (found -> read again) |
|---|---|---|---|---|---|
| 0xff94450000 | 4,194,304 | 2048x2048 f65 (A8_UNORM), 1 mip | 0xff94450000..0xff94850000 (exactly the texture), last lock/unlock frame 3358 | 3371 | **never read again to the end of the run (~13,200)** |
| 0xff94850000 | 1,048,576 | 1024x1024 f65 (A8_UNORM), 1 mip | 0xff94850000..0xff94950000 (exactly), last lock frame 1349 | 1387 | **never read again** |
| 0xff949a0000 | 55,552 | 128x72 f41 (R32_FLOAT), 7 mips | 0xff949a4900..0xff949ad900, frame 1284 | 1286 | 18 spells: 3 to 3,123 frames (1750->4873, 6742->11023) |
| 0xff94a20000 | 55,552 | same | 0xff94a24900..0xff94a2d900, frame 1324 | 1326 | 17 spells: up to 4,410 (1550->5960) |
| 0xff94a90000 | 55,552 | same | 0xff94a94900..0xff94a9d900, frame 1334 | 1335 | 11 spells: up to 6,066 (5991->12057) |

- Every one: **changed with no tell since our last read; the last tell over its blocks was "kernel or ours"** (an old
  one); **and the title's inner lock had a write window over it two to forty frames before**. So the writer is the
  title's texture lock (0x145121690, texture case), which no tell covers in place - engineer T's reading, now
  measured. The two big ones are **A8 masks of 1 and 4 MiB, over the safety net's 256 KiB budget, never caught**;
  the 128x72 R32_FLOAT ones come back when a new staging object reads them (`reads asked by a tell` 0: their re-reads
  are first reads of a fresh object), after up to 6,066 frames.
- 5 distinct stale textures, 46 stale spells re-read; at the end "4 changed with no tell" in the last 5 s.
- [I] Two A8 masks of 1 and 4 MiB held stale for the rest of the run are the kind of input that draws fixed black
  shapes (a decal or dirt mask with old content); on a quiet machine the stale content may happen to be harmless or
  the masks not drawn in view, under load another fill state is frozen. The loaded run is meant to tie them to the
  marks: `int-audit-load-s-prison` (running 06:30; the load began 06:31:04, 61 s in, after a first warm attempt found
  no pipelines in a scratch cache holding only the text book; restarted with TH's `known-*.bin`/`host-pipelines.bin`
  copied and no `warm-done.txt`: 3,169 pipelines to make, 10 processes).
- **The fix in our direction** (not a bigger net): tell in place at the title's unlock of a texture lock that
  covers the arena (T's `VICTORY_LOCK_TELL`, prepared), so the next refresh re-reads it; and a check that would have
  caught it: this audit, kept as a diagnostics gate (stale arena textures = 0).

## I2.13 Under load, the one-second hitches, and the hand-over (06:45)

**`int-audit-load-s-prison`** (`integrate-6`, full S + audit + lock meter + whole listings + target dumps at 6800,
6850, 6900, 7000-7200 /50; no checks; 06:30:03-06:38:5x; beside TH's 10-job warm from 06:31:04 to 06:38:57, 1,000 of
3,169 pipelines made by 06:35, stopped by `loadrun.ps1` when the run ended) [M]:
- **Stale arena textures: the same five classes as the quiet run** - 0xff94850000 (1 MiB A8, lock window exactly over
  it, found at 1275), 0xff94450000 (4 MiB A8, found at 4427), and 128x72 R32_FLOAT ones at 0xff949a0000,
  0xff94a20000, 0xff94ac0000; each with the title's write-lock window over it; 23 stale spells re-read; "6 changed with
  no tell" in the last 5 s. So the untold lock writer is **every run, quiet or loaded** (two audits, both non-zero).
- **Marks at the captured frames: none** (8 of 8 clean; this run's corridor shots came in a different order - the
  player and guard facing the camera at 6800-7000, the walk from behind at 7050-7100, the gate at 7150-7200; the left
  wall's cracks at 7050 are the wall's own texture, present in base 5900 too). **The marks did not come back under the
  same load.** So far the wall marks are seen in **1 of 4** full-configuration corridor runs (full2 yes; full3 quiet
  no; the dump run missed the corridor; this loaded run no) and never in a baseline (0 of 99 frames).
- Stability (`fault-sites\tools\stability.py`; scored part; both audit runs carry the audit's hashing and the quiet
  one the told and card checks, so neither is a frame-time result): `int-audit-s-prison` median 43.3, p99 123.9, longest
  1,393 ms, 167 hitches; `int-audit-load-s-prison` median 35.5, p99 106.7, longest 5,051 ms, 150 hitches.

**[Corrected 06:55: the stale textures in both audit runs came from `VICTORY_LOCK_METER=1` displacing the told
port's unlock hook - see I2.12. Without it the audit reads 0. The paragraph below is superseded; what stands: the
marks are seen in 1 of 4 full-configuration corridor runs, cause unknown; next, an audit run without the lock meter,
under the same load, and a verbatim full2 + load repeat.]** **Reading of the evidence [I].** The stale A8 masks are proven and are a fault by the scalpel rule (a texture drawn
from old texels for thousands of frames) whatever they draw; but they are stale in every in-place run, including the
clean ones, so **they do not by themselves explain full2's marks**. Two possibilities remain: the masks' stale content
differs from run to run (what the title had written there before our last read) and only full2 froze a "black" state;
or full2's marks are another, rarer event. The lead's next step stands: **one more verbatim full2 + the same load**
(`integrate-1`, full2's command line from `queued-at-reboot.txt` renamed, TH's warm with the `.bin` books in a scratch
cache - see `loadrun2.ps1`) decides whether full2 was a one-off; and engineer T's `VICTORY_LOCK_TELL` (tell at the
unlock of a texture lock over the arena) should bring the audit's count to 0 - that is the fix to score, with the
audit as its gate.

**The one-second hitch in quiet combination runs** (the lead's finding: t7-on at title frame 6648, t6b-on 7068, full3
7918; none in full2 or the baselines). I located them in the logs (t6b-on ~08:57:03 UTC, full3 ~11:05:32, t7-on
~07:25:57) and looked at the lines around t6b-on's: nothing out of the ordinary in WARN/ERROR; the periodic lines near
it (the write journal every 30 s, `GPU-owned window readback deferred` from the demand windows) occur in every run,
baselines included, so they are not its cause. **Not identified** - left for the next engineer
(`fault-sites\tools\i2\around.py <label> <HH:MM:SS UTC> [span]` lists the window's messages and the largest gaps).

**Hand-over (I2 stops here; context limit).**
- Verdicts: **Series S: not yet** (I2.8 numbers stand; picture gate failed in I2.9; the arena-texture fault of I2.12 is
  proven and must be fixed and gated before the combination becomes the baseline). **Series X: no verdict** (not run).
- Still queued (mine; read as in I2.10): `int-ffxfix-s-ow` (the told-FFX fix's proof, `integrate-3`), `int-abpull-s-prison`,
  `int-fv-s-ow`, `int-xpic-base-prison`, `int-xpic-full-prison`, `int-xchk-prison`, `int-xchk-ow`. X pictures should also
  be audited (`VICTORY_WC_TEXTURE_AUDIT=1` on `integrate-6`) since X in place has the same path.
- Builds: `integrate-1` (9341d4d, the verdict build), `integrate-3` (81f13a5, + told-FFX fix), `integrate-4` (0f97598,
  + `VICTORY_WC_INPLACE_BELOW`), `integrate-5` (d811c46, + whole listings + audit), `integrate-6` (05d3826, + audit
  detail and lock windows). Merge set: up to **81f13a5** only, after `int-ffxfix-s-ow` reads as expected.
- My tools: `fault-sites\tools\i2\` (`q.ps1`, `requeue.ps1`, `ffx.py`, `ffxlo.py`, `pairse2.py`, `prepcmp.py`,
  `runcmp.py`, `align.py`, `pair.py`, `grid.py`, `opnames.py`, `around.py`, `loadrun*.ps1`, `sampler.ps1`); commit
  samples are in `fault-sites\commit-samples.txt`; `sampler.log` holds compilers seen beside int runs.

## I2.5 The told-FFX quick no fixed: commit **81f13a5** (branch `integrate`, local), build `integrate-3`

- **Change [D]** (`crates\victory-gpu\src\ledger\ffx.rs` only). `meets(a, b)`, the quick no in front of `told_ever` (the
  unskip in `Batch::add`) and `last` (the told check), kept `[LO, HI)` as an outer test and now also asks **the told
  64 KiB blocks**: sorted, disjoint runs kept under `TOLD`'s lock with the pages (`Spans`, joined when they touch; past
  256 runs the two nearest are joined, a superset, so the answer can only err towards "look"), published to readers
  through a sequence lock over fixed atomic slots (`SpanTable`: no lock on the read side, a binary search; written only
  when a block is told for the first time). A range that holds no told block is a no at once wherever the DLL's memory
  lies; one that does takes the lock and the page walk as before (same answers).
- **Diagnostics only:** `VICTORY_TOLD_FFX_ONE_SPAN=1` (A/B-able) brings back the old span test;
  `VICTORY_TOLD_FFX_FAKE=<hex>` makes one tell of a line there once the DLL is hooked (the low layout on demand); the
  5-s told-FFX line now ends "... in N runs of 64 KiB blocks (the quick no: the told blocks | the one span)".
- **Tests [M]:** `ledger::ffx::tests` (3: `int-t2-off-s-ow`'s layout, joining, 3,000 scattered tells coarsened to 256
  runs with the table agreeing with the runs at 20,000 points) **pass with and without `--features diagnostics`**; diag
  build `Finished` with the branch's usual warnings (none new), `integrate-3\victory.exe` sha256 bed3f91f...e208553e
  (built from the tree that is 81f13a5). Log: `fault-sites\tools\i2\build3.log`.
- **Run (queued, `int-ffxfix-s-ow`):** baseline switches, open world, `integrate-3`,
  `VICTORY_TOLD_FFX_FAKE=0x400000000;VICTORY_AB=20,VICTORY_TOLD_FFX_ONE_SPAN`: the fake tell at 16 GiB reproduces the
  outlier's layout; the A/B phases with the old test should show the ~45 ms ffx_unskip, those with the new one ~0.5 ms.

# I3 (engineer I3, from 06:45 on 2026-12-01; I2's successor; results appended as they arrive)

[M] = measured in the named logs, [D] = read in the code, [I] = inferred. My tools: `fault-sites\tools\i3\`
(`freeze.py` present gaps with wall-clock UTC, `count.py` presents in a window, `blockdiff.py` a window's log against
the minute before, `heaps.py` heap and block creations over a run).

## I3.0 Hand-over (kept current; read this first)

**I3 handed back at 08:40 (context).** At that moment: int-freeze1 had NOT started (the lead reordered the queue;
next= lines put it after tx-marks; waiter pid 11100 alive). Nothing of integrate-7's new code has run yet, so the
first check of freeze1 (meter installed, no crash) is still to do. Everything below is current.

- **The freeze (item 1):** NOT a pipeline wait (I3.1). In all four ~1 s stalls of the in-place + pull combination,
  our work stayed queued on the card unfinished for about 1 s while our threads sat inside driver calls. Which
  driver/OS event stops the card is not named. Next: a diagnostics commit (a hang watch under 1 s with every thread's
  stack, plus a driver-call meter) and the run `int-freeze1-s-prison` (I3.2).
- **The stale-texture finding of I2.12 is withdrawn** (the lock meter removed the told unlock hook; the correction is
  under I2.12). Lead's rule: never set `VICTORY_LOCK_METER`, `VICTORY_KNOWN_WRITES` or the copy-back censuses in a
  run whose result we rely on; grep every run read for `left out hook`.
- Queue at 06:47: all seven of I2's runs still waiting (alive). At ~07:05 I stopped I2's waiters for
  `int-xpic-full-prison`, `int-xchk-prison`, `int-xchk-ow` and requeued them verbatim on **`integrate-6` with
  `VICTORY_WC_TEXTURE_AUDIT=1`** (no lock meter; `i3\launch.log`). `int-xpic-base-prison` (no in place, nothing to
  audit) stays as I2 queued it on `integrate-1`. Queued by me: **`int-pic-full4-load-s-prison`** (`integrate-7`, full2's
  settings and 42 captures + audit + `VICTORY_DUMP_TARGETS=1` with `VICTORY_DUMP_FRAMES=6850,7000,7150,7300`; the load is
  `i3\loadrun4.ps1`, TH's 10-job warm on a fresh scratch cache `i3-warm-cache` holding only TH's four books, started when
  the run's bench folder appears and stopped when its result appears; log `i3\loadrun4.log`). int- order now:
  ffxfix (moved up), abpull, fv, xpic-base, full4, xpic-full, xchk-prison, xchk-ow.
- **Build `integrate-7` = commit f09548e** (branch `integrate`, local, not pushed; sha256 34c199c0...e01714; log
  `i3\build7.log`, release check clean). On top of 05d3826: **97dcade** `VICTORY_DUMP_FRAMES=<n,...>` (`capture.rs`:
  with `VICTORY_DUMP_TARGETS` only those captured frames dump; for T to cherry-pick into textold-8) and **f09548e**
  `VICTORY_HANG_WATCH_MS` / `_AFTER_S` / `_MAX` (`hangwatch.rs`: a stall under 1 s reported while it lasts, with
  every thread's stack and the driver calls in flight) + `VICTORY_DRIVER_SLOW_MS` (new `drvmeter.rs`, patched into the
  D3D12 runtime's interface tables right after the first queue in `host.rs`). All diagnostics-only, default off, not in
  the merge set.
- **Freeze runs queued** (lead placed them: freeze1 after th-share0 ~07:40, freeze2 after cc-ab5-s-city ~08:25; asked
  to keep both undisturbed): `int-freeze1-s-prison`, `int-freeze2-s-prison`, `integrate-7`, full S prison 600 s, +
  `VICTORY_FRAME_LOG=1; VICTORY_CRIT_TRACE=serial-traces\<label>.bin; VICTORY_HANG_WATCH_MS=400;
  VICTORY_HANG_WATCH_AFTER_S=100; VICTORY_HANG_WATCH_MAX=6; VICTORY_DRIVER_SLOW_MS=20; VICTORY_CARD_SPANS=1`.
  **First check freeze1's first seconds**: `driver call meter on ... patched` listed, and no crash. If it misbehaves,
  withdraw freeze2 (stop its waiting run.ps1, pid in `i3\launch.log`) and tell the lead. **Read them** with
  `python fault-sites\tools\i3\freezeread.py <label>` (+ `stability.py`). Answer first, as the lead asked: in the
  freeze second, was there ONE long submission of ours on the card (`the card's own stamps per frame: ... the longest`
  around 1,000 ms: name what it held) or were submissions not started (`idle between them` large, longest normal)?
  Then: the stacks (which driver/kernel call each thread sat in), the slow driver calls and what was in flight
  beside them, and the meter's cost per frame (its 5-s call counts × ~60 ns).
- **`int-marks-load-s-prison`** (lead's order): on T's textold-8 with T's (A)/(B) logs, full2's switches and captures,
  audit alone, dumps at 6850/7000/7150/7300, its own load. **Queued ~07:30** (last in the int- line): textold-8 (T's
  branch tex-told = integrate ddf54e6 + textures-told + the audit d811c46 as 87fe641 + 97dcade + T's race logs; it lacks
  81f13a5 as full2's integrate-1 did), `VICTORY_WC_TEXTURE_RACE=1` (T's logs (A) uploads over possible card texels,
  (B) a told re-read hashed again a frame later; line "texture race (VICTORY_WC_TEXTURE_RACE=1, engineer T)") +
  `VICTORY_WC_TEXTURE_AUDIT=1` + dumps + full2's switches and captures, 400 s. Load: a safe-build job (pid 15924, out
  `i3\cache2-sb.out`) copies the four books into `i3-warm-cache2` and starts `i3\loadrun4.ps1 -Label
  int-marks-load-s-prison -Cache i3-warm-cache2` (log `i3\loadrun4-int-marks-load-s-prison.log`); **check that log
  exists and says "waiting for bench-..." before the run starts** (it did at 07:20:55). textold-8 installed 07:35
  (T: branch tex-told c11c918). Read: `Select-String stderr.log -Pattern 'texture race'` - (A) "OVER POSSIBLE CARD
  TEXELS" with named cases, (B) "CHANGED WITH NO NEWER TELL"; a left-out told hook is now an ERROR line ("ITS TELLS
  ARE MISSING FOR THE RUN"). T runs the quiet twin `tx-marks-s-prison` (textold-8, RACE + AUDIT, full2's captures, 600 s).
  T's control `tx-audit-ctl-s-prison` (textold-7, quiet, no Unmap tell): audit 0 in all 135 periods; corridor clean.
  **T's quiet twin `tx-marks-s-prison` (textold-8, after I handed back) [T's report]:** race (A) 0 over card texels in
  684 periods, (B) 0 changed with no newer tell, audit 0, walls 0 of 42. So the loaded runs decide. Read them with
  `python fault-sites\tools\tx_race.py <bench folder> --ops <captures folder>` (per-frame counts, periods with events,
  named textures, the programs in the frame listings that write or read each). If marks show with (A) and (B) both 0,
  neither candidate is the cause and the target dumps name the draw. Look-alike (T): in T's 6825/6850, dark shapes on the
  guard and the player lie under large warped planes; check for planes before counting shapes on a character.
- **full4's load watcher** `i3\loadrun4.ps1` is running (pid 30188, started 07:12; log `i3\loadrun4.log`). It starts
  the warm when `bench-int-pic-full4-load-s-prison` appears and stops it at that run's `result.json`. If full4 is
  withdrawn, stop pid 30188 too. **Reading full4**: marks at full2's spots (I2.9 table: the left wainscot line, the door
  frames, above the right door beside the notice board; the player's arm, thigh and back), matched by subtitle; warm
  frames only (`th\capwarm.py`); the audit's `changed with no tell`; `left out hook`; its fps against full2's.
  **Caveat (lead):** full4 differs from full2 in build, audit and 4 dumps (1.5-5 s stalls that move the real-time
  cutscene), so no marks in full4 is weaker evidence that full2 was a one-off than a verbatim repeat would be.
- **Withdrawn at ~07:58 by the lead's order** (to be requeued once the marks and the freeze are settled):
  `int-abpull-s-prison`, `int-fv-s-ow`, `int-xpic-base-prison`, `int-xpic-full-prison`, `int-xchk-prison`,
  `int-xchk-ow`. Their exact lines: I2's in `i2\queued-at-reboot.txt` / `i2\launch.log`; the three X in-place runs as
  I requeued them (integrate-6 + `VICTORY_WC_TEXTURE_AUDIT=1`) in `i3\launch.log`. Still queued (lead's order after
  the owner's demo): r3-chk10, tx-marks, **int-freeze1**, r3-pic10, cc-ab5-s-city, cc-bar-ab-s-city, pl-alias-2,
  cc-ab4, tx-ab2-s-city, **int-freeze2**, **int-pic-full4-load**, **int-marks-load**, **int-ffxfix**.
- **I2's runs still to read when they are requeued** (as I2.10/I2.13 say): `int-ffxfix-s-ow` (the merge gate for 81f13a5: `i2\ffx.py`
  per phase, ONE_SPAN phases ~45 ms ffx_unskip, others ~0.5), `int-abpull-s-prison` (`critfit.py`), `int-fv-s-ow`
  (`i2\checks.py`), the X runs (checks: told PASS/FAIL, card check THE BUG, pool K1-K3; audit `changed with no tell`;
  warm pictures; stability; no X timing pairs until the lead says). Grep each for `left out hook`.

## I3.1 The one-second freeze of the combination: where the second goes (07:00)

**The moments (present traces, `i3\freeze.py`) [M].** Gaps between presents over 180 ms after 150 s, all int prison
runs: only these three, plus one in the audit run:

| run | gap | guest frame | presents before / after (UTC) |
|---|---|---|---|
| `int-t7-on-s-prison` | 947 ms | 6647 -> 6648 | 07:25:58.026 / 07:25:58.973 |
| `int-t6b-on-s-prison` | 944 ms | 7067 -> 7068 | 08:57:01.226 / 08:57:02.170 |
| `int-pic-full3-s-prison` | 1,304 ms | 7917 -> 7918 | 11:05:29.017 / 11:05:30.320 |
| `int-audit-s-prison` (audit + checks; lock meter, so voided for pictures/tells) | 1,393 ms | 3115 -> 3116 | 11:21:02.048 / 11:21:03.441 |

None in t5-on, t6-on, full2, ip-only, pull-only, base, or the off arms. So 4 of 7 quiet full-configuration prison
runs (t5-on, t6-on, t7-on, t6b-on, full2, full3, audit) have one; a single diagnostic run has about even odds.

**Not a pipeline wait [M].** At all three: `pipelines pending: 0 distinct (0 asked for by a draw)`,
`made in the last N frames: 0`, `workers busy 0 of 12`, frame line `dropped ~300 without a host pipeline (0 being
made)`, copystat `0.0 ms waiting for pipelines`. The drops are the steady left-out ray-tracing programs
(CS_RaytracingResolve ~590/frame, the BVH builder stage ~300/frame), the same before, during and after.
`int-pic-full2` at its marked frames (09:56:19-09:56:35) is the same: 0 pending, 0 being made, 0.0 ms waiting.
TH's city mechanism (draws awaiting a pipeline, `VICTORY_PIPELINE_WAIT_MS=500`) does not apply in the prison.

**Where the time goes [M]** (a 1-s block's per-frame figure × the presents in that block, from the trace):
- t6b-on: stepmeter `prelude: recording` 31.59 ms/frame × 31 frames (normal 1.0) = about 950 ms. That is the
  prelude's `ResourceBarrier` / twin copies, preludes without card fills (`host.rs` `prelude()`).
- t7-on: `sending the lists` 185.7 ms/frame × 5 (normal 1.6) = about 920 ms. That is `ExecuteCommandLists` +
  `Signal` (`host.rs` ~7110, split part 5). Relay: `188.7 ms for fetches of card copies' pieces` × 5 = about 940 ms.
- full3: `sending the lists` 125.5 × 5 = about 620 ms, and the heap pass's `textures` 132.5 × 5 = about 650 ms. Relay
  fetches 258 × 5 = about 1,290 ms. The texture-page mapping thread logged one `UpdateTileMappings` call of
  623,043 us in that 5 s window (the run's longest; normally under 8 ms).
- audit: submit stages normal. The relay `waited 159.1 ms for the card` per frame in the block.
- **The card was busy by our own idle clock** (`nothing of ours queued`) in each freeze block: t6b-on 86 %, t7-on
  93 %, full3 96 %, audit 89 % (normal 60-80 %). So for about 1 s our submitted work stayed queued on the card and
  did not finish. Our submit thread, the relay and (full3) the mapping thread were each blocked in or behind a driver
  call at the same time. [I] The primary event is below us (the card, or the OS's scheduling/paging of its work).
  Our threads blocking in `ExecuteCommandLists`, a prelude's barriers or `UpdateTileMappings` follows from it.
- Each freeze window also has a page-fault burst: copystat `page faults` 2,450-3,600 a frame over 5 s (normal
  300-400). Late in a run, only these windows pass 1,200 (baselines peak about 1,140). They fall around a
  texture-streaming burst (t7-on: 2,625 uploads, 280 MB in 5 s; soft views let go 7,990). But every run, baselines
  included, has such bursts at +200-300 s after the scene start without stalling.

**The heap-creation hypothesis (lead's item 3) [M, D].**
- (c) How a heap is made [D]: the texture-page pool (`pool\pages.rs` `Pages::make`) and the texture blocks
  (`pool.rs` `take_ripe`) each make a 64 MiB `D3D12_HEAP_TYPE_DEFAULT` heap with
  `ALLOW_ONLY_NON_RT_DS_TEXTURES | not_resident()`, **without `CREATE_NOT_ZEROED`**. It is made on demand, inside
  `take` under the pool's mutex, on the thread that needs pages. These runs set `VICTORY_WAIT_RESIDENT=0`, so the
  flag is NONE and there is no `MakeResident` and no mapped-wait. So the logs have no timer on these calls.
- (a) In the freeze windows [M]: t7-on made one page heap (55 -> 56) and one texture block (2,944 -> 3,008 MB) in the
  5 s holding the freeze. full3 made one page heap (53 -> 54). **t6b-on made none**: page heaps 53 from 08:56:50 to
  08:57:16, blocks 3,200 MB, staging blocks 20, windows 1,306, send buffers 10, committed copies unchanged.
- (b) Elsewhere [M] (`i3\heaps.py`, the monotonic `heaps made N`): **the baselines make far more heaps late in the
  run without any stall**: t7-off 54 -> 238 page heaps from +233 s to +358 s (up to 21 in 5 s), t6b-off 53 -> 201,
  t5-off 55 -> 249, pull-only 50 -> 221, against 8-10 a run in every in-place run (t5-on 54 -> 62, t6-on 55 -> 64,
  t7-on 55 -> 64, full2 64 -> 72, full3 50 -> 54).
- **So heap creation is not sufficient.** One freeze has none, and runs that make 20 heaps in 5 s do not stall. Not
  ruled out: a heap made while something else holds the system's paging work. The meter of I3.2 times these calls.

**Why only in place + pull (lead's item 5) [M where numbers].** OS figures from the copystat memory line: the
card's memory in use is about the same in both arms (11.6-12.5 GB of a 14.9 GB budget). The PC memory shared with
the card is +1.6-1.9 GB in the on arms (t5/t6/t7/t6b-on 9.8-10.2 GB against off 8.2-8.5 GB). [I] That fits the arena
(1,284 MiB routed) sitting in the shared group. The page pool churns in the baselines (heaps given back and made
again) and barely grows in the combination. No budget change was logged near any freeze. None of this separates the
freeze runs from t5-on, t6-on and full2, which share the memory profile and did not freeze. [I] It looks like a
stochastic trigger on top of something only the combination does. Candidates to tell apart: (1) a card-side wait
in our work that only the combination puts there (a wait for a memory value in the arena, `host.rs` ~3117, or the
page pool's `queue.Wait(&worker.fence, n)`, `pages.rs` 383/593); (2) the system's paging work (making resident,
moving memory) that our queue waits behind; (3) one very long piece of card work.

**What our submissions moved in the freeze second (lead's question; `i3\bytes.py`) [M].** Per frame in the 1-s
block that holds the freeze, against the run's median from +100 s. Our own bytes sent up: t6b 21.8 (median 23.7), t7
24.4 (23.2), full3 30.5 (24.7), audit 27.2 (23.3) MB. Pool pull: 3.7 (3.9), 2.9 (3.8), 4.5 (3.8), 4.6 (3.6) MiB.
Landed (copied back): 16.3 (18.2), 13.4 (17.9), 20.7 (19.0), 14.0 (17.2) MB. Submissions/frame normal (14-16.6). So **no
burst of sends, pulls or landings in the freeze second**. Texture uploads (5-s windows holding the freeze): t7 2,625
uploads / 280 MB, full3 1,828 / 144 MB, audit 1,838 / 221 MB, but **t6b 43 / 10 MB** (its burst of 335 MB was 12 s
earlier). Bursts of that size occur in every run, baselines included, without a stall. So the logs do not support
"spread the burst" as the lever. [I]

# I4 (engineer I4, from 08:40 on 2026-12-01; I3's successor; reads I3's five queued runs)

## I4.0 Hand-over (kept current; read this first)

- **08:41 queue check:** all five waiting, helpers alive. Waiters (run.ps1): int-freeze1 pid 11100 (7th in line,
  starts ~09:35), int-freeze2 37776, int-pic-full4-load 34408, int-marks-load 13204, int-ffxfix-s-ow 2856 (I2's,
  integrate-3). Load watchers: full4 `i3\loadrun4.ps1` pid 30188 (log `i3\loadrun4.log`, cache `i3-warm-cache`),
  marks-load pid 34752 (log `i3\loadrun4-int-marks-load-s-prison.log`, cache `i3-warm-cache2`); both said "waiting for
  bench-...". The safe-build job 15924 that started the second watcher has ended (as expected).
- Next: freeze1's first seconds in the game (meter line `driver call meter on ... patched`, no crash/hang). If it
  misbehaves: stop freeze2's waiter (37776) and tell the lead.
- **10:15-10:40 the lead's offline job done (I4.1):** the prison headline on R3's common window. It stands: per frame
  -8.4 ms (se 0.2) on common game time, I2's statistic -8.7 (se 0.2). Open world: the gain grows (-8.0 per frame, I2's
  statistic -6.8 against -4.7). Tool `i4\cwpairs.py`. Sent to the lead.
- **11:25-11:45 the lead's budget question done (I4.2):** budget changes are not linked to the freezes (none within
  10 s of the combination's four; 106 runs with changes and no freeze). Sent to the lead.
- **int-freeze1 started 12:37:55 (game pid 30900): first check PASSED** - the meter line lists the patched calls
  (`... Map patched ms=20.0`), the 5-s meter summaries and card-spans lines appear, first 1,000+-draw frame at +63 s
  (t7-on 53, full3 56, t6b-on 63 s), no panic or error. The meter's first find: the arena's 1,284 MiB `CreateHeap` at
  boot takes 7,477 ms on title-main (frame 0), then a 472 ms `Map`; boot length is as before, so it was always there.
  freeze2 stays queued.
- **freeze1 read (I4.3): no freeze; the hang watch never starts in this build line (no caller of
  `hangwatch::start`)**. Lead's decisions (I4.4): freeze2 requeued 12:54 with meter + spans only (waiter **35776**);
  the call committed as `ca37d3c` on integrate (not built). **~13:20 freeze2 WITHDRAWN** (lead: F's fz-sites runs supersede it, I4.5).
- Still to read: int-pic-full4-load (load waiter **30948**, restarted 14:43 from the fixed script, I4.6),
  int-marks-load (load waiter **18868**). (freeze2 withdrawn, I4.5.) **int-ffxfix-s-ow read 19:10: PASSES (I4.7).**
- **int-marks-load read 19:25 (I4.8): no marks 0/35, race (A) 0 / (B) 0, audit 0;** its warm lasted only 100 s (made
  everything, ended at the scored start). Counts sent to T (agent ad3cb58a5886e6ffa).
- **I4 HANDED BACK ~19:45 (context).** All five runs are read or withdrawn. **int-pic-full4-load read (I4.9): walls
  clean, but the PLAYER marks recur (7200: both forearms and thighs black with the shirt lit), and my I4.8 "0 player
  marks" in marks-load is corrected: 6975 shows black thighs.** Open for the successor: full-size player checks over
  both runs' corridor frames; marks-load's dump at 7000 (`th\dumpsheet.py`) to name the first target with the black
  thighs. The load in both runs ended within 100 s (I4.8/I4.9); T says a decisive loaded repeat needs the load through
  frames ~6800-7700 (lead's call). The two load waiters have ended; nothing of mine is queued or running.
- (was) **Left: int-pic-full4-load-s-prison** (next in the queue; load waiter 30948 alive). Read it like I4.8: capwarm,
  `i2\grid.py` sheets (frames sit ~150 later than full2's; match by subtitle), wall/player marks counted against
  full2's 17/36 and 3/36, `changed with no tell`, `left out hook`, pacing vs full2 (`r3\commonwin.py`), the dump-frame
  gaps; if marks appear, `th\dumpsheet.py captures-int-pic-full4-load-s-prison <6850|7000|7150|7300> <out.png>`.

## I4.1 The prison headline on R3's common window (beside I2.7; the lead's request at ~10:15; I2's text unchanged) [M]

Tool: `fault-sites\tools\i4\cwpairs.py <off> <on> ...` (outputs `i4\cw-prison.txt`, `i4\cw-ow.txt`,
`i4\cw-prison-aged.txt`). It cuts by title frame exactly as R3's `r3\commonwin.py` (it imports its `present()`: the
present trace's GuestFrame and QPC, anchor = result.json `scene_at`), per frame. It also gives I2's own statistic
(`i2\runcmp.py`: median of the gameplay A/B phases' medians, phases >= 3000 draws), which is what the headline is:
it reproduces I2.7 exactly on the whole run (-9.0 / -9.1 / -8.0, mean -8.68, se 0.37).

**The frame cut is not quite common game time [M].** Before frame 6500 the content follows real time, not frame
number: the draws a frame step at the same time after the anchor in both arms (+70 s, +140 s in all three pairs)
although the on arm draws about 25 % more frames. The time-keyed keys (`VICTORY_KEYS`, seconds after the title's
first input poll, `gameinput.rs` 1732) land within 3 s of each other in the two arms (anchor+118..+146 s). So the on
arm reaches frame 6500 at anchor+195..197 s, the off arm at +233..240 s. From the on arm's frame 6510 its player gets
the S key and the content parts: between the two arms' frame-6500 moments the off arm draws about 6,320 a frame and
the on arm about 3,600-3,800 (-40 %, all three pairs). R3's frame cut therefore gives the off arm about 40 s more game
time (218 / 220 / 213 s against 175 / 177 / 177 s), heavy content the on arm's window does not hold. **The common
game time** is anchor+20 s to the moment the FASTER arm passes frame 6500, cut by time in both arms. I give both;
the time cut is the clean one.

| fresh pair | cut | off s / frames | on s / frames | median off -> on | mean off -> on | over 35 ms | over 50 ms |
|---|---|---|---|---|---|---|---|
| t5 | frame (R3) | 218 / 4,898 | 175 / 4,899 | 42.66 -> 33.41 (-9.25) | 44.54 -> 35.73 (-8.80) | 95.4 -> 32.2 % | 17.72 -> 6.33 % |
| t5 | time (+20..+195 s) | 175 / 3,957 | 175 / 4,899 | 42.18 -> 33.41 (-8.77) | 44.22 -> 35.73 (-8.48) | 94.4 -> 32.2 % | 17.51 -> 6.33 % |
| t7 | frame (R3) | 220 / 4,999 | 177 / 4,900 | 42.42 -> 33.39 (-9.03) | 44.06 -> 36.04 (-8.03) | 93.9 -> 33.4 % | 16.86 -> 6.90 % |
| t7 | time (+20..+197 s) | 177 / 4,043 | 177 / 4,900 | 41.81 -> 33.39 (-8.42) | 43.67 -> 36.04 (-7.64) | 92.5 -> 33.4 % | 16.40 -> 6.90 % |
| t6b | frame (R3) | 213 / 4,888 | 177 / 4,902 | 42.09 -> 33.45 (-8.65) | 43.60 -> 36.21 (-7.39) | 92.3 -> 35.6 % | 15.65 -> 7.36 % |
| t6b | time (+20..+197 s) | 177 / 4,108 | 177 / 4,902 | 41.53 -> 33.45 (-8.08) | 43.21 -> 36.21 (-7.00) | 90.9 -> 35.6 % | 15.26 -> 7.36 % |

**Together (3 fresh pairs, mean of per-pair on - off, se = sd/sqrt 3):**
- time cut (common game time): **median -8.42 (se 0.20)**, arms 41.84 -> 33.42; mean -7.71 (se 0.43), 43.70 -> 35.99;
  over 35 ms -58.9 points (se 2.0), 92.6 -> 33.7 %; over 50 ms -9.5 points (se 0.95), 16.4 -> 6.9 %.
- frame cut (R3): median -8.98 (se 0.18), 42.39 -> 33.42; mean -8.08 (se 0.41), 44.07 -> 35.99; over 35 ms -60.2
  (se 1.9), 93.9 -> 33.7 %; over 50 ms -9.9 (se 0.9), 16.7 -> 6.9 %.
- I2's statistic: whole run -8.68 (se 0.37) [the headline]; on the common game time **-8.70 (se 0.23)** [-8.9, -9.0,
  -8.2]; on the frame cut -9.60 (se 0.13).
- Whole scored run, per frame (record only; it mixes different content): median -7.30 (se 0.26), mean -6.82 (se 0.28).
  So the headline's -8.7 was never a per-frame median; per frame the whole run says -7.3.
- **Draws a frame (10-s bins by time after the anchor):** inside the common time the per-bin difference has median
  3.1 / 2.6 / 1.4 % (off 4,609 / 4,656 / 4,640, on 4,672 / 4,638 / 4,834); the single bins up to 42-69 % apart are all in
  +20..+70 s (camera cuts a few seconds apart: the two arms' anchors sit up to 3 s apart against the input start). From
  +70 s to the end of the common time the bins agree within a few %. Between the frame-6500 moments: about -40 %
  (above). After both arms pass it: per-bin median 3.9 / 10.6 / 6.5 %, single bins up to 66 / 148 / 50 % (t7 +270 s:
  2,254 against 5,595).
- Robustness: ending earlier (title frame 5500, the faster arm at +157..159 s) gives median -7.06 (se 0.35) on common
  time and I2's statistic -5.4 (se 1.0, 4-6 phases an arm). The gain depends on the scene's weight: the on arm sits at
  the 33.4 ms pacing, so the gain is the off arm's excess over it, larger in the 6,000-draw stretch (+140..+195 s).

**Answer: on the common window the prison gain stands - per frame -8.4 ms (se 0.2) over the same game time (-9.0
with R3's frame cut, which flatters the gain by about 0.5 ms), and I2's own statistic gives -8.7 (se 0.2), the same
as the headline; it neither shrinks nor grows, but it is specific to this stretch of the scene.**

**Open world [M]:** the same frame-keyed input is set on `bench-saves-mandy` (env.txt of int-t3/t4-*-s-ow:
`VICTORY_KEYS_FRAME=6510-6545:S,...`, the same `VICTORY_KEYS`). Fresh pairs 3 and 4 (I2.6):

| fresh pair | cut | off s | on s | median off -> on | mean off -> on | over 35 ms | over 50 ms |
|---|---|---|---|---|---|---|---|
| t3-ow | time (+20..+214 s) | 194 | 194 | 45.08 -> 37.12 (-7.96) | 47.78 -> 39.44 (-8.35) | 100.0 -> 61.0 % | 26.71 -> 12.69 % |
| t3-ow | frame (R3) | 239 | 194 | 45.11 -> 37.12 (-7.99) | 47.83 -> 39.44 (-8.39) | 99.9 -> 61.0 % | 26.85 -> 12.69 % |
| t4-ow | time (+20..+220 s) | 200 | 200 | 45.89 -> 37.83 (-8.06) | 48.69 -> 40.38 (-8.32) | 99.9 -> 67.1 % | 27.49 -> 13.55 % |
| t4-ow | frame (R3) | 243 | 200 | 45.73 -> 37.83 (-7.90) | 48.48 -> 40.38 (-8.10) | 99.9 -> 67.1 % | 27.05 -> 13.55 % |

- Together (2 pairs): time cut median **-8.01 (se 0.05)**, mean -8.33 (se 0.01), over 35 ms -35.9 points (se 3.1),
  over 50 ms -14.0 (se 0.04); I2's statistic **-6.80 (se 0.10)** on common time against **-4.75 (se 1.15)** whole run
  (the I2.6 headline -4.7). Whole run per frame: median -5.84 (se 0.95).
- Draws: inside the common time per-bin median 2.7 / 2.2 %; but t4 already parts at +180..+210 s (on 25-40 % fewer
  draws, 4 bins) and t3 at +200 s (one bin), before the on arm's frame 6500. Ending at frame 5500 (draws within 1.3-2.7 %,
  max 10.7 / 31.4 %): median -7.77 (se 0.07), I2's statistic -6.35 (se 0.35). After both pass frame 6500 the on arm
  draws more (9,316 / 8,783 against 8,590 / 8,555): its later content is heavier, which is why the whole run
  understates the gain.
- Caveat: pair 4's on half had K3's shader scan 23:52-23:55 (I2.6 dropped phases 2-5), inside the first ~70 s of its
  window; I did not drop them; t3 and t4 agree within 0.1 ms.
- **So in the open world the gain GROWS on the common window: about -8 ms per frame (I2's statistic -6.8) against the
  headline -4.7.** Two pairs only.

**Aged prison pairs t1-t3 (for the record):** I2's statistic whole run -8.50 (se 0.61) -> common time -5.55 (se 0.26);
per frame median whole run -7.89 (se 0.37) -> common time -7.56 (se 0.89; t1 -5.8, t2 -8.2, t3 -8.7). Draws inside
the common time agree (per-bin median 1.4-1.9 %). On the aged machine the gain shrinks on the common window by I2's
statistic, little per frame.

**Note for R3's tool [I from the above]:** `commonwin.py` cuts each arm at its own frame 6500, so the slower arm's
window holds ~20-45 s more game time than the faster arm's (r3-t1: off 190 s against on 171 s); cutting both at the
faster arm's frame-6500 moment compares the same content.

## I4.2 Card-memory budget changes against the freezes (the lead's question at ~11:25; logs only) [M, D]

Tool `fault-sites\tools\i4\budgetscan.py` (present gaps after the scored start + every "the system changed the budget
of the card's memory" line; output for all 154 finished runs since 11-30 12:00 in `i4\budgetscan-all.txt`, gaps
>= 900 ms after scored start + 60 s, budget lines within 10 s of each gap).
- **The combination's four freezes: no budget change within 10 s of any.** t7-on 947 ms: the run's one budget line
  (15209 -> 14893) is 64 s before. t6b-on 944 ms: its one line 82 s before. full3 1,304 ms: 25 lines in the run, none
  within 10 s. audit 1,393 ms: a burst (15209 <-> 14235 every 1-2 s for ~25 s) starts 11.3 s AFTER. Also r3-pic10's
  1,681 ms: its burst ended 14 s before. Only r3-t2-off's 1,705 ms has them close (-1.3 s +282 MB, +1.7 s -319 MB).
- All runs: of ~17 isolated late 1-2 s freezes (not counting the ray-tracing runs' trains of 1-1.5 s frames or the
  dump runs' 5-7 s stalls), 3 have a budget line within 10 s (r3-t2-off; th-share0 1,556 ms, lines at -1.8..-1.1 s;
  km-smoke-1 1,024 ms, lines at -8..+4 s). **Reverse: 106 runs with budget changes and no freeze**, 55 of them with 5 or
  more (int-pic-full 102, int-t5-on 43 - a quiet full-configuration prison run -, r3-t2-on 11, ...). Runs with a
  freeze: 10 of 65 with 5+ changes (15 %), 19 of 70 with 1-4 (27 %). No association.
- **What the layer does [D]** (`host.rs` 11463-11482, `video_memory()`): the line is logged when the polled budget
  moved >= 256 MB since the last poll; it only logs (and one more query for the groups line). But the budget value
  feeds the per-second tick (`host.rs` 443-449): `pool::room` keeps extra spare texture blocks only while use < 85 %
  of the budget, else gives spares back (`reclaim`, under `try_lock`, so it never waits for the pool lock);
  `resource::room` (texture room) and `shadow` (card copies only while use + size < 97 %) read it too. In r3-t2-off
  (use 12,432 MB) the two changes moved use from 85.7 % to 84.0 % to 85.4 % of the budget, so the pool would start
  giving back spares right after the stall: an effect after it, since the change is seen by the first poll after
  the stall. [I] The budget move and that stall plausibly share a cause outside us (the system's video memory
  manager rebalancing or paging); the hang watch in int-freeze1/2 should show our threads inside D3D12/kernel calls.
- Nothing to add to int-freeze1/2: a budget move >= 256 MB is logged anyway; the hang watch and driver meter record
  the threads.

## I4.3 `int-freeze1-s-prison` (integrate-7, 12:37-12:48, complete, exit 0, no "left out hook") [M, D]

- **No one-second freeze.** Present gaps over 300 ms after 100 s (`i3\freezeread.py`, output `i4\freeze1-read.txt`):
  509 ms at +142 s (frame 3005) and 512 + 393 ms back to back at +184 s (frame 4221). In those blocks our side was idle:
  "nothing of ours queued 66.5 / 72.8 ms" a frame (card 28 % busy by our clock), mostly "while the title had not
  submitted"; the card's own stamps normal (15-16 submissions, the longest 6.7-8.2 ms). Title-side pauses, not the
  combination's class (card 86-96 % busy for ~1 s, I3.1).
- **The hang watch never ran [D, M]:** no "hang watch on" line. In `candidate-5080-integrate` at f09548e nothing calls
  `crate::hangwatch::start()` (`git grep`; `git log -S"hangwatch::start"` finds no commit that ever called it; its doc
  says `crate::frame` does). The line is missing in int-t7-on, r3-chk10, tx-audit-ctl, th-share0 too: the fox-port
  watch has never started in this line, so I3's sub-second mode cannot report. Meter and card spans work. Told the
  lead 12:5x; freeze2 left queued for the lead's decision (it records spans + meter only).
- **Slow driver calls (meter, >= 20 ms), 33 in the run:** boot: arena `CreateHeap` 1,284 MiB 7,477 ms and `Map` 472 ms
  (title-main, frame 0). Load (f1185-1246): clusters of 4-7 calls on different threads (`CreateCommittedResource`,
  `CreateHeap`, `Signal`, `Wait`, `UpdateTileMappings`) ending in the same millisecond after 35-56 ms - one blocking
  event below us; `CreateCommittedResource` 429 ms on victory-submit at f1185. Gameplay: 3 at f2454 (31-37 ms), 2 at
  f15179 (34 ms). At 17:48:01.9 (f15650, past the 600 s, likely the shutdown): `ExecuteCommandLists` 230 ms on BOTH
  victory-submit and victory-relay with `CreateCommittedResource` 221 / 203 ms on two list threads, ending together: a
  small copy of the freeze pattern (all threads in driver calls at once).
- **Diagnostics' cost:** the meter counts ~362,000 calls per 5 s (median; ResourceBarrier 312k, allocator Reset 46k,
  ExecuteCommandLists 7k, Signal 5.6k): ~2,400 a frame x ~60 ns = ~0.15 ms a frame. But the run as a whole is slower
  than the quiet on arms on R3's common window: median 35.7 against 33.4, mean 40.06 against 35.73-36.21, over 50 ms
  12.96 % against 6.33-7.36 %, hitches over 100 ms 45 against 6-14 (`r3\commonwin.py`): FRAME_LOG + CRIT_TRACE + spans
  + meter together, or the machine; not split. [I] So the diagnostics move the run off the 30 fps pacing and change its
  timing; they could change the odds of a freeze (one run without one says nothing: about even odds per run).

## I4.4 The lead's decisions after freeze1 (12:55-13:15) [M, D]

- **freeze2 requeued** (same label, waiter pid 35776, 12:54:17, `i3\launch.log`): integrate-7, 600 s, full S set +
  `VICTORY_DRIVER_SLOW_MS=20` + `VICTORY_CARD_SPANS=1` only (no FRAME_LOG, CRIT_TRACE, hang watch). Old waiter 37776
  stopped. Read it first for pacing against the quiet on arms (median ~33.4, over 50 ms ~6-7 %).
- **Hang watch call committed: `ca37d3c`** on `integrate` (local, in `candidate-5080-integrate`, on f09548e):
  `crate::hangwatch::start()` in `frame::wait` where a begun frame is counted. Not compiled (a check of the crate is a
  multi-minute build; not asked). Effect: every diagnostics build of `integrate` from here runs the watch by default
  (`VICTORY_HANG_WATCH_S` 8, a thread looking every 500 ms, reports only on 8 s stalls); `VICTORY_HANG_WATCH_S=0` off.
- **freeze1's slow calls after 100 s (meter; heap types: 1 default, 2 upload, 3 readback, 4 custom; all buffers):**

| time (UTC) | frame | thread | call | ms | what | in flight elsewhere at its end |
|---|---|---|---|---|---|---|
| 17:40:13.681 | 2454 | victory-list-1 | CreateCommittedResource | 37.2 | readback, 256 B | list-2, list-5 in CreateCommittedResource 36.9 / 31.0 ms |
| 17:40:13.681 | 2454 | victory-list-5 | CreateCommittedResource | 31.1 | custom, 32 KiB | list-2 37.0 ms |
| 17:40:13.681 | 2454 | victory-list-2 | CreateCommittedResource | 37.4 | default, 64 KiB | - |
| 17:47:42.732 | 15179 | victory-list-2 | CreateCommittedResource | 33.6 | upload, 64 MiB | views-2 in CreateCommittedResource 33.6 ms |
| 17:47:42.734 | 15179 | victory-views-2 | CreateCommittedResource | 34.7 | custom, 4 MiB | - |
| 17:48:01.915 | 15650 | victory-relay | ExecuteCommandLists | 230.5 | 1 list | list-0 221.0, list-1 202.5 ms in CreateCommittedResource |
| 17:48:01.915 | 15650 | victory-submit | ExecuteCommandLists | 230.4 | 1 list | the same |
| 17:48:01.916 | 15650 | victory-list-0 | CreateCommittedResource | 221.4 | custom, 32 KiB | list-1 202.9 ms |
| 17:48:01.916 | 15650 | victory-list-1 | CreateCommittedResource | 202.9 | readback, 256 B | none |
| 17:48:06.003 | 15740 | victory-list-2 | CreateCommittedResource | 42.7 | upload, 64 MiB | none |

  In each cluster the calls END within 2 ms of each other whatever their size (256 B or 64 MiB): one blocking event
  below us. At 15650 the two ExecuteCommandLists began first (~17:48:01.685), list-0's create ~10 ms later, list-1's
  ~30 ms later; which call starts the event is not shown. The meter does not record our call site: no log line says
  which of our paths made these buffers (the 64 MiB upload buffers fit the staging blocks [I]; a 256 B readback and
  32 KiB custom buffer on list threads are not named). Budget then 14,536 MB (15,209 at f2454).
- **I3's heap refutation (I3.1) covered only `CreateHeap`** of the texture-page pool and texture blocks (counted by
  "heaps made N", 64 MiB default heaps); committed resources made on list threads had no counter or timer then and are
  NOT covered.
- **The title-side pauses are ours [M]:** at frames 3006 and 4218-4223 the log shows first binds of new mesh/pixel
  programs, "shader translated", "a pipeline's draws ... begin to be dropped (no host pipeline yet)" and host mesh
  pipelines being made, through the pauses: the title's thread was in our first-bind / translation path, not idle.

## I4.5 int-freeze2 withdrawn (lead's order, ~13:20); engineer F's runs take the freeze question

- Waiter 35776 stopped (logged in `i3\launch.log`); no bench folder was made. Superseded by engineer F: run
  `fz-sites1-s-prison` (the same light set: combined set + driver meter + card spans, on a build that names our create
  sites) paced like the quiet on arms (median 33.3 ms, 5.66 % over 50 ms) and did not freeze; `fz-sites2-s-prison`
  queued next (lead's note).
- F's count (lead's note): 267 resource creates a second in steady play, 144 of them from two sites that make 3 and 2
  small buffers every frame: `HostList::upload` from `copy_texture_region`, and `read_back_buffer` from
  `list::read_back`. That fits freeze1's meter clusters (I4.4: 256 B readback and small custom/default buffers created on
  list threads, ending together with ExecuteCommandLists). Pools for those two are being built behind a switch.
- My remaining runs: int-pic-full4-load-s-prison, int-marks-load-s-prison, int-ffxfix-s-ow.

## I4.6 The load runs' watcher fixed (lead's order, from R5's find, 14:40); how another run gets the same load

- `i3\loadrun4.ps1`: the warm now starts through `safe-build.ps1 -BesideLabel <its label>` (before, safe-build held it
  for the whole quiet-listed run: no load at all); the stop step stops only this run's own safe-build and the
  processes naming its own cache path exactly (`i3-warm-cache` no longer matches `i3-warm-cache2`), with children.
  Dry-read: the launch lines carry `-BesideLabel int-pic-full4-load-s-prison` / `int-marks-load-s-prison`. Waiters
  restarted 14:43:49 from the fixed script: **full4 pid 30948** (was 30188), **marks-load pid 18868** (was 34752).
- **For another run (R5: `r3-chkl-off-s-ow`):** (1) a fresh cache with the four books only: through safe-build copy
  `early-pipelines.txt`, `known-pipelines.bin`, `known-shaders.bin`, `host-pipelines.bin` from
  `E:\crash\victory-scarlett-5080-runs\i3-warm-cache2\pipelines\` (I3's untouched copies of TH's books, 04:42 versions;
  take them BEFORE int-marks-load starts) or from TH's source `candidate-5080-thin\cache\pipelines\` (newer versions)
  into `E:\crash\victory-scarlett-5080-runs\<new name, e.g. r5-warm-cache>\pipelines\` (no `shaders\`, no warm-done.txt).
  (2) Start the waiter before the run starts: `Start-Process powershell -WindowStyle Hidden -ArgumentList "-NoProfile
  -ExecutionPolicy Bypass -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\i3\loadrun4.ps1 -Label
  r3-chkl-off-s-ow -Cache r5-warm-cache"`. (3) Its log `fault-sites\tools\i3\loadrun4-r3-chkl-off-s-ow.log` must say
  "waiting for bench-r3-chkl-off-s-ow"; it starts TH's 10-job warm beside that run only and stops it at result.json.

## I4.7 `int-ffxfix-s-ow` (integrate-3 = 81f13a5, 19:02-19:09, complete, exit 0, 0 errors, no "left out hook"): PASSES [M]

Baseline switches, open world, `VICTORY_TOLD_FFX_FAKE=0x400000000` (first tell logged at page 0x400000000: the
outlier's layout), `VICTORY_AB=20,VICTORY_TOLD_FFX_ONE_SPAN`. Per A/B phase (step meter `ffx_unskip in Batch::add`,
ms a frame, per-second lines assigned to the phase they fall in; gameplay phases >= 3000 draws):
- **New quick no (bit 0), 9 phases: median 0.66 ms a frame, p90 0.90** (phase medians 0.45-0.93); frame phase-median
  47.1 ms (I2.6's fresh baseline 46 ms).
- Old one-span test (bit 1, `ONE_SPAN`), 9 phases: median 39.75 ms a frame, p90 56.8, 171 of 172 lines over 2 ms
  (phase medians 32-65); frame phase-median 77.0 ms. The fake tell reproduced the slow path, and the fix removes it.
- The 6 new-test lines over 2 ms (2.3-34.3 ms) are each the FIRST line of a new-test phase, 0.1-0.9 s after the switch
  (the meter's 1-s window still holding old-test frames); every other new-test line is under 2 ms.
- `ffx.py` whole run (mixes both arms): 2.25 ms median, p90 52.3, 89 ns a call.
- **So the gate for 81f13a5 passes:** under 2 ms with the fix, no slow path in its phases.

## I4.8 `int-marks-load-s-prison` (T's textold-8, 19:09-19:18, complete, exit 0, 0 errors, no "left out hook", no "TELLS ARE MISSING"): no marks [M]

- **Load:** the fixed watcher started TH's 10-job warm beside the run at 19:09:09 (safe-build `-BesideLabel`); it made
  3,169 pipelines in 100 s and ended by itself at 19:10:59, about when the scored part began. So the load covered boot
  and loading only, not the marked moments (~4 min later). Whether full2's warm ran longer is not recorded where I
  looked; [I] the same books and job count suggest about the same 100 s.
- **Texture race (T's logs, `tx_race.py`):** 498 periods; (A) uploads over possible card texels **0** (card tell 0,
  same-block 0, first reads 0; uploads 0.41 a frame); (B) changed with no newer tell **0**, dropped 0; 0 named cases.
  T's quiet twin `tx-marks-s-prison`: 684 periods, (A) 0, (B) 0, no "left out hook". Audit here: 94 periods, 0 changed
  with no tell.
- **Pictures (all 45 captures warm, `th\capwarm.py`; viewed by me as 640x360 sheets against full2's 6800-7200):** the
  run's frames sit ~150 later than full2's for the same moment ("Yo, why's everything running so late?" 6950-7000
  against 6800; "Oh, shit. So who they got me with now?" 7100-7125 against 6925-6975; "Okay, so." 7250 against 7200;
  "Yo, he didn't get caught for bringing" 7375 against 7100; "Nah, nah" / "Word is he got caught" 7425-7550 against
  7325-7425; STOP sign / "Ugh. Dirty f..." 7550-7600; C block 7650-7800). **Frames with wall marks: 0 of 35** in the
  matched span 6950-7800 (full2: 17 of 36), plus 6800-6925 clean. **Frames with marks on the player: 0 of 35** (full2:
  3 of 36): forearm, thigh and back orange/normal through 7100-7175. Planes (known class, not counted): 6925, 7300,
  7375, 7725, 7750. Unclear: 7725, a band of dark speckles on the window glass (looks like the glass's grime under
  back light, not the opaque wall-decal class). With no marks, the dumps were not needed.
- **Pacing:** whole run median 33.4 ms, mean 37.5, over 50 ms 7.69 %; R3's common window median 34.5, over 50 ms
  12.72 % (full2 38.0 / 17.35 %, full3 40.0 / 20.75 %). Its two late gaps over 900 ms (1,267 ms at frame 6999->7000,
  1,584 ms at 7299->7300) are the target dumps, not freezes.
- **Caveat:** one run; it differs from full2 in build (textold-8, not integrate-1), the audit, the race logs and 4
  dumps (which stall 1.3-1.6 s and shift the real-time cutscene), and its load ended before the marked moments. So
  no marks here is weak evidence that full2 was a one-off.

## I4.9 `int-pic-full4-load-s-prison` (integrate-7, 19:18-19:26, complete, exit 0, no "left out hook") - the player marks RECUR; walls clean [M]

- **Load:** the warm started beside the run at 19:18:07 and made its 3,169 pipelines in 72 s (ended 19:19:27), so as in
  I4.8 it covered boot and loading only, not the marked moments. Audit: 94 periods, 0 changed with no tell. One ERROR
  line: the wc-in-place per-frame summary ("IN PLACE 1277 MiB ... binds in place 2234"), a status line logged at error
  level, not a fault. All 45 captures warm. Pacing on R3's window: median 34.0, over 50 ms 11.92 % (full2 38.0 / 17.35 %).
  Gaps over 900 ms after +60 s: 1,049 ms at 6849->6850 and 1,153 ms at 6999->7000, the target dumps.
- **Frames sit ~400 later than full2's** ("Yo, why's everything running so late?" 7200-7225 against 6800; "Shit, you
  haven't heard?" 7250-7350; "Okay..." 7450-7500; "Oh, shit. So who they got me with now?" 7550; "Somebody named Gates"
  7600-7650; "Yo, he didn't get caught for bringing" 7700; "Nah, nah, we're good" 7750). Captures end at 7800 (+8192), so
  the STOP sign / window / C block moments are not captured.
- **Walls: no marks** in the 28 corridor frames viewed (7125-7375 every 25, 7400-7800 every 50; 640x360 sheets; full2's
  wall marks were plain at that scale in its own sheet).
- **Player: marked at 7200 [viewed at full size, crop beside full2 6800]:** both forearms black and both thighs black to
  the knee while the shirt beside them is lit orange; at 7225 (the same moment, 25 frames later) the sleeves are white
  and the trousers orange. Same class as full2 6800 (right forearm and thigh black). Possible at 7450 (thighs dark at
  640x360, not checked at full size). Base 5950 (same subtitle) shows the arms light and the trousers orange.
- **Correction to I4.8:** the same full-size crop of `int-marks-load-s-prison` 6975 (same subtitle) shows both thighs
  black to the knee with the shirt lit (arms grey-white). My "player marks 0 of 35" there came from 640x360 sheets and
  is WRONG: at least 1 (6975). Its walls stay clean. So the player-mark class shows in full2, full4 (integrate) and
  marks-load (textold-8, race logs 0/0, audit 0); the wall marks only in full2.
- **Not done (context):** the per-frame player check at full size for the rest of both runs (only the "Yo, why's"
  moment was cropped); dumps: 7200 is not a dump frame (dumps 6850/7000/7150/7300); for marks-load 6975 the nearest dump
  is 7000 (`th\dumpsheet.py captures-int-marks-load-s-prison 7000 <out.png>`) - check whether the thighs are black there
  and which target first carries them. Crops: scratchpad `f4-arm-zoom.png` (full2 6800, full4 7200, full4 7225,
  marks-load 6975).

# I5 (engineer I5, 2026-12-02): everything built, together; then the Series X trial launcher

Tags: [M] measured (run named), [D] read in the source/scripts, [I] inferred. Tools: `tools\i5\` (go.ps1 = one run
through run.ps1 from a .set file, -Machine starts th\machine.ps1 beside it; xread.py = pacing/freezes/card busy/budget
over the scored part; startwin.py = PC1's first-120-s table; outside.py = other processes' load from machine.ps1;
benchenv.py = a bench run's settings against play-3070's plain path; prime-best.ps1; copy-verify.ps1).

## I5.1 The merge and build [M]
- `git worktree add candidate-5080-all -b all b594187`; `--no-ff` merges: **d76d661** upload-hooks 113e1a6,
  **413641d** line e54ce81, **7e08de1** pipes-ahead cbf941a. **No conflicts.** Checked: upload-hooks and line touch
  the same files only in draw.rs/host.rs, and line's hunks there are timeline spans (diagnostic); pipes-ahead's six
  files are byte-equal to RT1's merge 95b1428 (b594187 + cbf941a) except make.rs, which also has line's 2-line span.
  Every new switch default off (VICTORY_DE_AFTER, VICTORY_CB_PLACE, VICTORY_LINE_FIRST, VICTORY_SAMPLER_ORDER, store).
- Build **all-1** (`tools\i5\all-build.sh 1` through safe-build; target dir target\all; diag profile, diagnostics):
  rc 0, 5 m 15 s, 14 warnings; sha256 **C9368669FCA5A56304B21C4EA7E59F56712D8370FF1661BC534D34E4D6A1BDDC**.
  Tests: victory-formats bcpack 15 passed (2 ignored); victory-gpu `pipeline::` + `list::thin::` 35 passed (1 ignored;
  incl. the real-book key test and line's `wanted_recordings_go_to_the_front_in_order`); victory `warm::` 1 passed.

## I5.2 Series S city, all on: gate and picture runs [M]
"All on" = the full bench set + CB_PLACE=1, DE_AFTER=1 (built-in 4-site keep list), LINE_FIRST=1, METER_THREAD=1,
PIPELINE_SLOW=0 (`tools\i5\t-on.set`); "all off" = the bench set + PIPELINE_SLOW=0 (`t-off.set`).
- `all-gate-s-city` (+ told/card checks, LEDGER_ALLOC_SITES, REFCLASS, AB noop; captures 2000..14000 as up-both1):
  complete, exit 0, 20.7 fps; told check stale 0, gate PASS 141 / FAIL 0 / let-offs 0; card check THE BUG 0; pool
  (bound) K1-K3 0; 0 "left out hook", 0 ERROR, 0 device removed. One "elsewhere (bound)" K1 line (1,064 words, 1 piece,
  +9 s; lines of that class also in controls: up-hv1k0 3, tx-fix1 5, th-dp1 4). Pictures right; 2000 matches
  up-both1's view, 6000-14000 drifted (other places), right.
- `all-pic-on-s-city` (no checks: LINE_FIRST at its real rate; all-1's FIRST run): 27.0 fps; 0 hook/ERROR/device
  removed. Pictures against up-census2-s-city (all off, bench-build-2): 2000/4000/6000 same views, right; 8000-14000
  further along the route, right. **SLOW=0 on a fresh build: no collapse**: PIPELINES AT PLAY pending 552 (slow lane 0,
  10 of 12 makers), drained +52 s (COLD START by run.ps1's rule); first 120 s mean 48.1 / median 46.1 / p99 92 /
  longest 853 ms, >100 / >250 / >=500 ms: 17 / 7 / 3, all within +20 s (sl-pair1-off, cold 2 makers: 45.8 / 97 / 559;
  24 / 9 / 4; pc-slow0, warm driver cache: 40.7 / 75 / 269; 5 / 1 / 0); +120..600 s median 33.7, p99 75.3, longest 156.

## I5.3 Series S city timing, all off vs all on (all-1, no checks, no captures, 600 s, SLOW=0 both, off-on-on-off) [M]
TIME cut (r4\pairtime.py --last-frame 1e9 --warm 20: scored start +20 .. +664 s in both arms). No arm COLD START.

| | pair 1 off1 -> on1 | pair 2 off2 -> on2 |
|---|---|---|
| frames | 15,895 -> 17,495 | 15,996 -> 17,314 |
| median / mean ms | 38.4 -> 33.6 / 40.54 -> 36.83 | 38.1 -> 33.7 / 40.29 -> 37.22 |
| p99 ms | 74.9 -> 69.8 | 78.6 -> 73.1 |
| over 35 / 50 ms | 60.5 -> 41.6 % / 19.04 -> 9.17 % | 61.2 -> 41.5 % / 18.46 -> 11.04 % |
| over 100 ms | 0.24 -> 0.18 % (38 -> 32) | 0.39 -> 0.19 % (63 -> 33) |
| longest; frames >= 500 ms | 433 -> 568; 0 -> 3 | 186 -> 163; 0 -> 0 |
| submit thread work a frame | 27.3 -> 24.7 ms | 27.9 -> 24.8 ms |
| THIN a frame | 229.7 -> 192.3 ms | 213.2 -> 190.8 ms |
| other processes (machine.ps1) | 0.36 / 0.33 | 0.48 / 0.74 |
| card-budget changes | 1 / 2 | 11 / 7 |

On - off, mean of 2 (se): median -4.61 (0.20), mean -3.38 (0.32), p99 -5.35 (0.20), over 35 ms -19.3 points (0.4),
over 50 ms -8.7 (1.2), hitches -18 (12). Pair 1 valid; pair 2 valid by the brief's rule (no flag, load differs 0.26),
but both its arms ran beside a remote-desktop process (`remoting_network`, up to 0.8 processors) with budget-change
bursts (pairtime's own <= 2 rule would refuse it); no long frames came with them. on1's three >= 500 ms frames are one
cluster at +471-476 s (frames 13,823-13,865), the spot of pc-slow0's 1.7 s stall (Q1's signature T); not in on2.

## I5.4 Step 2: the Series X trial launcher `E:\crash\Play-5080-best-trial.cmd` (DELIVERED, not started) [M, D]
- **Program all-1** (the S city gate passed; it also carries the pipeline store, which bench-build-2 lacks).
- **Settings [D: run.ps1, play-3070.ps1, read only; `tools\i5\benchenv.py`]:** a bench run = play-3070's plain
  RTX5080 set, then -More = the base env.txt (bench-seriess-5080-gameplay-native-edge-repeat-ab) minus AB / CAPTURE /
  DATA_DIR / GAME_DIR / the Set's names, + GRAPHICS_NO_BACK, STORE_BESIDE, the Set; env.txt adds AUTO_INPUT. The
  base env carries 21 settings the plain path lacks: THIN=1, HEAP_SPAN_PARALLEL=1, WIDE_THREADS=6, LAND_THREADS=4,
  D3D12_BACKGROUND=0, LATE_WAIT=3, FRAME_LOG=0, MEMORY_MAP=0, CARD_COMPARE_KB=8, XMEM_DEFAULT_WATCH=0x1420000,0x30808000,
  XMEM_DEFAULT_SECTION=1, NARROW_WRITES=1, GRAPHICS_ORDERED_CONSTANTS=1, COMMITTED_POOL_MB=256,
  GRAPHICS_POOL_FIRST_MB=27, ONE_PAD=1 (= default), FRONT_STREAM=1, SUBMIT_HEAD_COST=1, PLACED_DESC_KEY_CLEAN=0,
  UNDER_FUSED=0, WINDOW_MAX=960x540. Left out of the launcher: paths (CACHE_DIR, PRESENT_TRACE_DIR), capture
  (CAPTURE_FRAMES), scripted input (KEYS, KEYS_ONLY=1 which would ignore his pad, KEYS_FRAME, AUTO_INPUT) and, by the
  lead's decision (b), WINDOW_MAX (no limit, as his launchers). -More = those 20 + the bench set + Series X's three +
  CB_PLACE=1, DE_AFTER=1, LINE_FIRST=1, METER_THREAD=1, PIPELINE_SLOW=0, SAMPLER_ORDER=1, STATIC_SAMPLER_BLOBS=1
  (52 settings). `-ShowSettings` (`tools\i5\launcher-settings.json`, 120 settings) against the X runs' env.txt: only
  paths, capture, input, the checks and WINDOW_MAX differ.
- **Cache `pipes-caches\best-trial-1`** (`tools\i5\prime-best.ps1` through safe-build, 13:17-13:34, log
  `tools\i5\prime-best.log`): book/used/slow/bad lists copied from owner-trial-3 (only read; equal by SHA256); used list
  + the bench cache's 35 it lacked (pb\union-used.py; book +1) = 3,876; shaders 207 s; `warm --used --store`: 3,876
  made and stored in 698 s (fingerprint c47600e27b96bc26), 2,009 ordered blobs; the launcher's own start steps after:
  shaders 1 s, warm "3876 made before ... 0 to make". Verify copies `-verify-x-city-960`, `-x-city-1080`, `-x-prison`
  (whole). Nothing ran on best-trial-1 itself.
- **Series X runs** (run.ps1, series-x, 600 s, all-1, the launcher's -More + scripted input; checks = told + card +
  LEDGER_ALLOC_SITES + REFCLASS + AB noop):

| | all-bx-city-960 (checks) | all-bx-city-1080 (checks) | all-bx-prison (checks) | all-tx-city-960 (NO checks) | pb-trial3-x-city | lead-bench-x-prison |
|---|---|---|---|---|---|---|
| gates (stale / FAIL / THE BUG / pool K1-K3 / hook / ERROR / dev. removed) | 0/0/0/0/0/0/0 | 0/0/0/0/0/0/0 | 0/0/0/0/0/0/0 | - (0 hook/ERROR/dev.) | - | - |
| median / p99 / p99.9 ms | 69.7 / 192.5 / 276.8 | 52.3 / 125.5 / 230.3 | 34.3 / 66.3 / 120.1 | **35.3 / 110.5 / 224.9** | 59.0 / 170.8 / 285.6 | 33.3 / 66.3 / 120.2 |
| over 35 / 50 / 100 ms | 96.2 / 87.4 / 10.04 % | 99.1 / 60.5 / 1.94 % | 41.6 / 6.0 / 0.15 % | **51.0 / 18.4 / 1.28 %** | 94.6 / 76.4 / 3.74 % | 15.8 / 4.5 / 0.17 % |
| frames >= 500 ms | 1,591 (+245 s) | 523, 518, 540 (+370-372 s) | 1,812 (+132 s) | 1,634 (+120 s) | 0 (longest 371) | 0 (longest 361) |
| card busy median (max) | 96 % (100): 68 % to min 4, 97-99 % after | 61 % (75) | 71 % (92) | 73 % (95) | 61 % (72) | 79 % (100) |
| budget changes (scored / run) | 7 / 8 | 0 / 1 | 0 / 1 | 0 / 1 | 0 / 1 | 118 / 122 |
| made in play after the start | 2 | 0 (first 12 lines) | 0 | 0 | 0 | - |

  (PB3's and the lead's runs re-read with `xread.py` over the scored part; PB3's own table 5i uses a wider window.)
- SLOW=0: the primed cache's first run (all-bx-city-960) had pending 0 at play, drained +0 s, first 120 s median 55.3,
  longest 305 ms: no start-up collapse -> SLOW=0 is in the launcher.
- all-bx-city-960 SATURATED the card after its +245 s freeze (a budget move 0.2 s before; the submitting thread then
  waited 7-11 ms a frame for the card to the end). V1's cardmem.py at that moment: raw 13.3 GB = 91 % of the 14.6 GB
  budget, a room sweep at the 88 % line let textures go 5.0 -> 3.3 GB, holes in our texture heaps 52 MB -> 1.3 GB,
  made-again 73 in 5 s; targets 2.5 GB, wc arena 2,199 MB, card copies 1,470 MB, section tiles 359 MB. The no-check
  run had the same sweep at +270 s (texture 5.2 -> 3.5 GB, holes 70 MB -> 1.0 GB, made-again 81) and did NOT saturate
  (66-83 % busy, submit waits 0.4-1.6 ms); nor did the 1080 run. Peak card raw: X runs of this configuration 13.5-13.7
  GB (lead-bench-x-play-city 13.8) against PB3's trial 11.1 GB: Series X with the combined configuration runs close
  to the 16 GB card's budget.
- One 1.6-1.8 s freeze in 3 of 4 X runs of all-1 (no budget change near two of them, no pipeline made, card 56-86 %);
  none in either reference (other builds). Not attributed; offered to the lead: an X no-check control on all-1 without
  CB_PLACE/DE_AFTER/LINE_FIRST/METER_THREAD.
- Pictures [M, viewed]: X city 2048/4450 same views as PB3's, the rest drifted, right; X 1080 right; X prison
  3950/4950/6450 same views as lead-bench-x-prison, right. Road markers black at 9000/12000 (the known old fault).
- The X prison check ran on the copy the no-check city run had used once (`-verify-x-prison`: used list, library, book
  equal to best-trial-1's; +25 city static-sampler blobs): the fresh copy's safe-build job was starved by the queue.
- Launcher file [D]: `fc` against Play-5080-candidate.cmd: header, PLAY_EXE (all-1), the added CACHE_DIR line, -More.
  Paths checked to exist. NOT started. all-1 and best-trial-1 must stay as they are while the launcher exists.

## I5.5 Series S open world and prison gates; the black objects [M]
- `all-gate-s-prison` (all on + checks, 600 s): told stale 0, PASS 140 / FAIL 0; THE BUG 0; pool K1-K3 0; 0 hook /
  ERROR / device removed; pictures right (2825, 4950, 6450 same views as up-both1-s-prison). **PASSES.**
- `all-gate-s-ow` (all on + checks, 600 s): told stale 0, PASS 140 / FAIL 0; THE BUG 0; pool K1-K3 0; 0 hook / ERROR
  / device removed; **pictures FAIL: the near deck-rail posts under the handrail solid black in every capture
  1450-2048** (wood in up-both1, up-cbon1, up-on1, sub-pic4 at the same view; lead confirmed at full size).
- Found while comparing: **up-both1-s-ow (U4, uploads-6, both hooks + checks) has a solid black GRILL at 5950**
  (U4's text calls 5950 clean).
- Short open-world picture runs on all-1 (180 s, bench-saves-mandy, captures 1450-2048 + every 250 to 7000; SLOW=0 in
  all; 0 hook / ERROR / device removed in all):

| run | hooks | checks | LINE_FIRST + METER_THREAD | black object |
|---|---|---|---|---|
| all-rail-off-s-ow | - | - | - | none |
| all-rail-hooks-s-ow | both | - | - | none |
| all-rail-on-s-ow | both | - | on | none |
| all-rail-offchk-s-ow | - | on | - | none |
| all-rail-hookschk-s-ow | both | on | - | none (stale 0, FAIL 0, THE BUG 0) |
| (600 s) all-gate-s-ow | both | on | on | rail posts |
| (600 s) up-both1-s-ow (uploads-6) | both | on | - | grill |
| (600 s) up-cbon1-s-ow / up-on1-s-ow | one each | on | - | none |

  Every black object came with both hooks + the checks (2 of 3 such runs); 0 of 6 other runs. LINE_FIRST, METER_THREAD,
  SLOW=0 and pipes-ahead are not needed for it. [I] Fits a late-data race needing a slow submitting thread (the checks
  cost ~17 ms a frame there); not proven. The draw and its black input are NOT named (6,728 draws in the frame's ops
  list, no per-draw outputs): that needs a reproducing run with target dumps.
- The Series X launcher carries both hooks (no checks): unverified in the open world (the lead told the owner).
