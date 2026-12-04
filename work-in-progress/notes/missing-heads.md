# Missing heads (prison doorway guard, player's hair): engineer J, 2026-11-30 night

**Summary.** The defect is a run-long loss of the characters' faces (not drawn at all: eyes and teeth float, hair
strands without a scalp) from the diner cutscene on. Cause: the title's one-shot dispatch
**`CS_ComputeBlendshapeMappings`** (compute 61e54e90adccaf6a) is dropped at the world's first frame (~1194-1202)
because its host pipeline is still being made and the per-frame pipeline wait budget is spent; it never runs again
for those characters. It happens when pipeline creation is slow at that moment (first run of a freshly installed
exe = cold driver cache, cold translation cache, a busy machine; workers run at lowest priority). **No told-check,
card-check, wc-mode, binding or B0 factor is involved.** Fix: main `64ad399` (`VICTORY_BAKE_CHAIN`, default on, `=0`
old behaviour): the dispatch's pipeline is prepared at creation and waited for. Gate: unfixed 3 of 3 MISSING (the
dispatch dropped in each), fixed 5 of 5 right on fresh exes (2 under 4 pipeline workers). Sections below.

(The first part of this file was written before the runs; "Mechanism" was first thought to be the texture bake.
That was refuted by run 1; the blendshape finding and the gate are in "Runs" and "Fix and gate".)

## What the defect is (seen, not inferred)
Bad runs are bad **from the first character close-up on, for the whole run**, not just in the doorway shot:
- diner cutscene (frames ~1550-2048): faces are **black with the eyeballs and teeth drawn** (e.g. `pf-base-1` 1650/1700,
  `r33-h1-prison` 1650, `r34-hot-base-prison` 1650, `pf-lane-1` 1600, `pf-div-1` 1650/2048);
- cell window (1950-2825): the player's hair is drawn loose and dark (no ponytail, the bright hair mass missing);
- doorway (3450-4250): the guard's head is a black shape against the dark corridor (eye dots only), player's hair as above.
- A face that is first baked later is right: the guard's close-up at 4150 (`r33-h1`), 3950 (`r33-m3probe1`).
Black skin + correct eyes/teeth + wrong hair alpha = the title's **per-character baked textures** (skin, hair) holding
nothing. The title bakes each character's textures on the GPU when the character is loaded (ped baker draws, vertex
`089d6271be6650ef`, into 2048x2048 5-target atlases f27/f28) and then compresses the atlas into the final textures with
compute dispatches (`CS_CompressBC1Mip0` 4e296b1885c37b29, `CS_CompressBC3Mip0` 95988cc1e16f1d89, and five more compute
programs that read the atlases: ba2ea928faffd2b0, 13dfdd3b1136e407, dc33a831d92addd1, 88994c3496045f51, b68f0931f1f47e61;
`captures-pf-off-1\frame-17*-ops.txt`). This is done once per character load. Anything of that chain that does not run
is lost for as long as the character stays loaded (draw.rs already says so for the bake's source textures).

## Census (all prison capture folders with a bench folder; verdict by eye from contact sheets of frames 1550-4250)
Columns: build folder (result.json), nth = the how-manyth run of that exact exe (path + sha256, all saves), switches
(TC told check, HOT `VICTORY_TOLD_CHECK_HOT`, CC card check, NOTE/LIVE `VICTORY_TOLD_WC2_NOTE`/`_LIVE_WINDOWS`, WC=3 mode 3,
INPLACE, BINDN `VICTORY_BIND_NATIVE`, PWIDE `VICTORY_BIND_PLACED_WIDE`, AB), translation cache misses first->last
("hits=... misses=..." lines), pipelines being made when frames 2048/3450 were written (the per-frame line's
"(N being made)"), told check windows with stale ranges / windows, of them B-ring (0x994c6e580/9c580/cca580) windows,
round-32 let-offs ("written after the drain (told since it)"), round-34 gate FAIL/windows, card check THE BUG/windows,
HEAD (MISSING / present). `cb-*`, `cpu-*`, `ipq-*`, `r34-t-on2` wrote no captures (no VICTORY_CAPTURE); `pool-m-*`
are open-world only; `pf-*` capture only the diner (to 2048), judged there; `bind-t4-bis-*` captured 2048/2825/4096.

| run | time | build | nth | switches | cache misses | made @2048/@3450 | told stale win | B-ring win | let-offs r32 | gate FAIL | THE BUG | HEAD |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| seriess-5080-gameplay-graphics-noback-ab2 | 11-28 09:36 | candidate-5080-graphics-noback | 2 | AB=GRAPHICS_NO_BACK | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-noback-rest-ab | 11-28 09:43 | candidate-5080-graphics-noback | 1 | AB=GRAPHICS_NO_BACK | 0->0 | 0/- | - | - | 0 | - | - | present |
| seriess-5080-gameplay-beside-ab | 11-28 09:58 | candidate-5080-graphics-noback | 2 | AB=STORE_BESIDE | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-thin-threads-ab | 11-28 10:03 | candidate-5080-graphics-noback | 1 | AB=THIN_EXTRA | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-fault-sites | 11-28 10:16 | candidate-5080-graphics-noback | 2 | base | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-pool-table-ab | 11-28 10:38 | candidate-5080-pool-table | 1 | AB=POOL_TABLE | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-pool-cursor-ab | 11-28 10:53 | candidate-5080-pool-table | 1 | AB=POOL_TABLE | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-listbatch-ab | 11-28 11:19 | candidate-5080-pool-table | 1 | AB=LIST_BATCH | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-pool-exact-ab | 11-28 11:41 | candidate-5080-pool-table | 1 | AB=POOL_TABLE | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-ledger-on-ab | 11-28 13:10 | candidate-5080-ledger | 2 | AB=LEDGER | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-ledger-on-ab2 | 11-28 13:24 | candidate-5080-ledger | 1 | AB=LEDGER | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-wide-on-ab | 11-28 14:52 | candidate-5080-ledger | 1 | AB=LEDGER_WIDE | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-wide-on-ab2 | 11-28 15:06 | candidate-5080-ledger | 1 | AB=LEDGER_WIDE | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-told-desc-ab | 11-28 16:04 | candidate-5080-ledger | 2 | AB=TOLD_DESCRIPTORS | 0->0 | 0/0 | - | - | 0 | - | - | present |
| seriess-5080-gameplay-told-wc-ab | 11-28 16:21 | candidate-5080-ledger | 1 | AB=TOLD_WC | 0->0 | 0/- | - | - | 0 | - | - | present |
| seriess-5080-gameplay-told-wc-ab2 | 11-28 16:35 | candidate-5080-ledger | 1 | AB=TOLD_WC | 0->0 | 0/0 | - | - | 0 | - | - | present |
| prison-r22-candidate-check | 11-29 03:51 | candidate-5080-ledger | 5 | base | 0->0 | 0/0 | - | - | 0 | - | - | present |
| prison-r24-seriesx-strip (Series X) | 11-29 06:18 | candidate-5080-ledger | 5 | base | 4->4 | 0/- | - | - | 0 | - | - | present |
| sx-strip-wide-on (X) | 11-29 06:37 | candidate-5080-ledger | 1 | base | 0->0 | 0/- | - | - | 0 | - | - | present |
| sx-strip-wide-off (X) | 11-29 06:41 | candidate-5080-ledger | 2 | base | 0->0 | 0/- | - | - | 0 | - | - | present |
| sx-strip-seriess-wide-on | 11-29 06:45 | candidate-5080-ledger | 3 | base | 0->0 | 0/0 | - | - | 0 | - | - | present |
| sx-strip-final (X) | 11-29 06:53 | candidate-5080-ledger | 1 | base | 0->0 | 0/- | - | - | 0 | - | - | present |
| wcip-verify-prison | 11-29 08:43 | candidate-5080-ledger | 1 | INPLACE=verify | 0->0 | 0/0 | - | - | 0 | - | - | present |
| wcip-verify2-prison | 11-29 08:53 | candidate-5080-ledger | 2 | INPLACE=verify | 0->0 | 0/- | - | - | 0 | - | - | present |
| r28b-on-prison | 11-29 10:29 | candidate-5080-inplace | 3 | INPLACE=1 | 0->0 | 0/0 | - | - | 0 | - | - | present |
| prison-r30-submit-tell-on | 11-29 14:50 | candidate-5080-ledger | 2 | TC=1 | 0->0 | 0/0 | 10/51 | 0 | 7 | - | - | present |
| r30b-prison-on | 11-29 15:02 | candidate-5080-ledger | 1 | TC=1 CC=1 | 0->0 | 0/0 | 1/45 | 0 | 0 | - | 0/47 | present |
| r30b-ab-prison | 11-29 15:17 | candidate-5080-ledger | 1 | TC=1 AB=LEDGER_SUBMIT_TELL | 0->0 | 0/0 | 18/56 | 0 | 0 | - | - | present |
| r31-probe-prison | 11-29 15:26 | candidate-5080-ledger | 1 | TC=1 | 0->0 | 0/0 | 0/45 | 0 | 0 | - | - | present |
| r31-ffx4-prison | 11-29 16:11 | candidate-5080-ledger | 3 | TC=1 CC=1 | 0->0 | 0/0 | 1/58 | 0 | 0 | - | 0/60 | present |
| r31-ffx-ab-prison | 11-29 16:21 | candidate-5080-ledger | 5 | TC=1 AB=TOLD_FFX | 0->0 | 0/0 | 1/56 | 0 | 0 | - | - | present |
| r31-pw1-prison | 11-29 16:42 | candidate-5080-ledger | 2 | TC=1 CC=1 | 0->0 | 0/0 | 0/58 | 0 | 0 | - | 0/60 | present |
| r31-rebind-ab-prison | 11-29 16:53 | candidate-5080-ledger | 2 | TC=1 AB=LEDGER_SUBMIT_REBIND | 0->0 | 0/0 | 44/57 | **44** | 10771 | - | - | present |
| bind-s1-pic-prison | 11-29 17:53 | candidate-5080-bind | 2 | TC=1 CC=1 BINDN=1 | 0->0 | 0/0 | 8/102 | 0 | 1651 | - | 0/104 | present |
| bind-s1-off-prison | 11-29 18:23 | candidate-5080-bind | 4 | TC=1 CC=1 | 797->2942 | 209/0 | 4/101 | 4 | 20715 | - | 0/103 | present |
| r32-pic-prison | 11-29 19:33 | r32-engineer-e4 | 7 | TC=1 CC=1 | 0->0 | 0/0 | 0/51 | 0 | 0 | - | 0/53 | present |
| r33-m3probe1-prison | 11-29 20:37 | r33-engineer-f2 | 1 | TC=1 CC=1 WC=3 | 0->0 | 25/0 | 0/69 | 0 | 1 | - | 0/71 | **MISSING** |
| r33-h1-prison | 11-29 21:13 | r33-engineer-f5 | 1 | TC=1 CC=1 NOTE=1 LIVE=1 | 0->0 | 174/0 | 0/69 | 0 | 27688 | - | 0/71 | **MISSING** |
| bind-s2c-pic-on-prison | 11-29 21:32 | candidate-5080-bind | 1 | TC=1 CC=1 BINDN=2 | 1234->2942 | 0/0 | 0/94 | 0 | 0 | - | 0/96 | present |
| bind-s2c-pic-off-prison | 11-29 23:01 | candidate-5080-bind | 2 | TC=1 CC=1 BINDN=1 | 1204->2942 | 0/0 | 1/92 | 0 | 0 | - | 0/94 | present |
| r33-base1-prison | 11-29 23:08 | r33-engineer-f6 | 2 | TC=1 CC=1 | 0->0 | 0/0 | 0/68 | 0 | 0 | - | 0/70 | present |
| r33-note1-prison | 11-29 23:14 | r33-engineer-f6 | 3 | TC=1 CC=1 NOTE=1 | 0->0 | 0/0 | 0/69 | 0 | 87 | - | 0/71 | present |
| bind-t4-off3-prison | 11-29 23:22 | bind-t4-3 | 3 | TC=1 CC=1 BINDN=1 | 1197->2942 | 61/0 | 0/93 | 0 | 0 | - | 0/95 | present |
| bind-t4-on4-prison | 11-29 23:30 | bind-t4-4 | 1 | TC=1 CC=1 BINDN=2 | 1168->2942 | 256/0 | 0/92 | 0 | 22 | - | 0/94 | **MISSING** |
| r33-ab-note-prison | 11-29 23:36 | r33-engineer-f6 | 4 | TC=1 CC=1 AB=TOLD_WC2_NOTE | 0->0 | 0/0 | 0/68 | 0 | 0 | - | 0/70 | present |
| bind-t4-bis-scalar-prison | 11-30 00:10 | bind-t4-4 | 3 | BINDN=2 | 720->2814 | 244/- | - | - | 0 | - | - | **MISSING** |
| r34-hot-h1-prison | 11-30 00:23 | r34-engineer-h2 | 1 | TC=1 HOT=1 CC=1 NOTE=1 LIVE=1 | 0->0 | 88/0 | 0/70 | 0 | 254659 | 62/71 | 0/72 | **MISSING** |
| bind-t4-bis-compute-prison | 11-30 00:27 | bind-t4-4 | 4 | BINDN=2 | 1185->2942 | 301/- | - | - | 0 | - | - | **MISSING** |
| r34-ip-on-prison | 11-30 00:36 | r34-engineer-h3 | 1 | TC=1 HOT=1 CC=1 INPLACE=1 | 0->1 | 1275/295 | 0/80 | 0 | 0 | 0/81 | 0/82 | present (window scene, hair right) |
| r34-hot-base-prison | 11-30 00:43 | r34-engineer-h2 | 2 | TC=1 HOT=1 CC=1 | 0->1 | 96/0 | 0/71 | 0 | 306441 | 63/72 | 0/72 | **MISSING** |
| bind-t4-bis-main-prison | 11-30 00:54 | bind-t4-5 | 1 | BINDN=2 | 0->0 | 289/- | - | - | 0 | - | - | present |
| pf-base-1 | 11-30 01:05 | picfix-0 | 1 | TC=1 | 0->0 | 172/- | 0/36 | 0 | 127 | - | - | **MISSING** (diner) |
| r34-snap-h1-prison | 11-30 01:12 | r34-engineer-h4 | 1 | TC=1 HOT=1 CC=1 NOTE=1 LIVE=1 | 0->0 | 54/0 | 2/69 | 2 | 45 | 3/70 | 0/71 | **MISSING** |
| pf-off-1 | 11-30 01:15 | picfix-1 | 1 | TC=1 | 950->2768 | 173/- | 0/35 | 0 | 0 | - | - | present (diner) |
| r34-t-off1-prison | 11-30 01:22 | r34-engineer-h3 | 3 | AB=NOOP_PHASE | 0->0 | 233/67 | - | - | 0 | - | - | present |
| bind-t4-bis-wide-prison | 11-30 01:28 | bind-t4-5 | 2 | BINDN=2 PWIDE=0 | 0->0 | 120/- | - | - | 0 | - | - | present |
| pf-base-2 | 11-30 01:51 | picfix-0 | 2 | TC=1 | 0->0 | 0/- | 0/36 | 0 | 128 | - | - | present (diner) |
| pf-div-1 | 11-30 01:54 | picfix-1 | 2 | TC=1 | 948->2852 | 76/- | 1/35 | 0 | 8151 | - | - | **MISSING** (diner) |
| r34-t-on1-prison | 11-30 02:01 | r34-engineer-h3 | 5 | INPLACE=1 AB=NOOP_PHASE | 0->0 | 3/0 | - | - | 0 | - | - | present (5700/6200) |
| pf-base-3 | 11-30 02:11 | picfix-0 | 3 | TC=1 | 0->0 | 0/- | 0/36 | 0 | 0 | - | - | present (diner) |
| pf-lane-1 | 11-30 02:15 | picfix-1 | 3 | TC=1 | 932->2919 | 40/- | 1/36 | 0 | 0 | - | - | **MISSING** (diner) |
| r34-snap-base-prison | 11-30 02:22 | r34-engineer-h5 | 1 | TC=1 HOT=1 CC=1 | 0->0 | 31/0 | 3/68 | 0 | 7 | 4/69 | 0/70 | **MISSING** |
| bind-t4-on7-prison | 11-30 02:44 | bind-t4-7 | 1 | TC=1 CC=1 BINDN=2 | 0->0 | 82/0 | 12/94 | 0 | 8307 | - | 0/96 | **MISSING** |

Tools (session scratchpad, not kept): `census.py` (this table's log columns), `exes.py` (nth run of an exe),
`sheet.py` (contact sheets), `opsdiff.py`. The picture audit's `picaudit.json` was not needed.

## Correlation (counts: MISSING of runs)
- **Before 11-29 20:30: 0 of 36** (all 25 pre-round-30 prison runs incl. Series X, and the 11 round 30-32 runs).
  Since then: **13 of 26**. First appearance: `r33-m3probe1-prison` 11-29 20:37.
- **Pipelines still being made at frame 2048 (>= 25): 13 of 20. Fewer than 10: 0 of 42** (0 of 17 since round 30).
  Every MISSING run was still making pipelines during and after the bake (frames ~1080-1450).
- First run of a freshly installed exe (nth = 1), since round 30: 8 of 15; later runs: 5 of 22 (the 5 are cold in another
  way: `pf-div-1`/`pf-lane-1`/`bis-scalar`/`bis-compute` had a cold translation cache, `r34-hot-base` 96 being made).
  So: a cold driver/translation cache raises the risk; the variable that is present in all 13 is "pipelines being made".
- `VICTORY_TOLD_CHECK` on: 11 of 31; off: 2 of 6. `VICTORY_CARD_CHECK` on: 8 of 21; off: 5 of 16. **`VICTORY_TOLD_CHECK_HOT`
  on: 4 of 5** (all four were first or second runs of new exes with 31-96 being made; the fifth is in place):
  confounded, not separable from these data; the pf runs (no HOT, no card check) show the defect without it.
- `NOTE+LIVE` (round 33 "h1"): 3 of 3, all nth-1 runs with 54-174 being made; `NOTE` alone 0 of 2; mode 3: 1 of 1 (nth 1).
- `BIND_NATIVE=2`: 4 of 7; `=1`: 0 of 3; `PLACED_WIDE=0` (`bis-wide`): 0 of 1, but `bis-main` (same build, PLACED_WIDE
  default) is also right and `bind-t4-on7` (later bind build) is MISSING: the "PLACED_WIDE fixed it" was coincidence.
- In place (`WC_INPLACE=1`): 0 of 3 (`r28b-on`, `r34-ip-on`, `r34-t-on1`), but `r34-t-on1` had 3 being made at 2048 and
  `r34-ip-on` reached no doorway (window scene right): too few to credit in place.
- **B-ring (round 32's B0/B1/B2) stale windows: `r31-rebind-ab-prison` 44 of 57 windows (the whole-run pattern) = head
  present; `bind-s1-off` 4 = present; `r34-snap-h1` 2 = MISSING.** The whole-run B0 staleness does **not** coincide with
  the missing heads. Round 34's ring regression sensor read STALE 0 in the MISSING `r34-snap-base-prison`.
- Time to scene: MISSING runs are often "ahead" (the diner/window content arrives at lower frame numbers): a slow
  start (frames taking longer while pipelines are made) shifts content to lower frame numbers. A consequence of the same
  slowness, not a cause.

## Mechanism (evidence so far; the runs below test it)
- `pipeline::make::ready` waits for a missing host pipeline only out of a per-frame budget (`VICTORY_PIPELINE_WAIT_MS`,
  500 ms, shared by all threads; screen passes and the "scene inputs" 10 s), then the draw or dispatch is **dropped**
  (`draw.rs` dispatch: "a dispatch without a host pipeline dropped"). Per-frame work recovers next frame; one-shot work
  does not.
- `make::scene_input` (made at creation even on a cold cache, 10 s wait) covers 6 named producers and the 7 decoration
  bake pixel shaders (`draw::BAKE_PIXEL_SHADERS`), **not** the bake's other permutations (e.g. pixel `22d21ee7c2852275`
  with the ped baker vertex `089d6271be6650ef`; `draw::is_bake_draw` knows the geometry stages, `scene_input` does not)
  and **not the atlas compression dispatches** (`CS_CompressBC1Mip0`, `CS_CompressBC3Mip0`, ...). In the MISSING runs
  pixel 22d21 was made 16 s (`r34-snap-base`) / 39 s (`r34-hot-base`) after the ped-baker binds, in present runs 0.2 s
  (`r33-note1`) / 4 s (`r33-base1`); `ba2ea928faffd2b0` (atlas reader) 20-32 s after the first bake in MISSING and 15-17 s in
  two present runs. Single drops of these never reach the drop report's top ten, so the logs cannot name them: the
  diagnostics below add a first-drop line per pipeline.
- The pipeline workers run at THREAD_PRIORITY_LOWEST; with a cold driver cache (each new install folder) or other
  engineers' processes on the CPU they fall behind, which is why the rate rose from 11-29 evening on.

### Run 1 (`hd-stress-off`, build `heads-1`, first run of that exe): the bake-chain idea is refuted
- Meant as "fix off + 4 pipeline workers"; Git Bash turned the `;` of the switch string into a space, so it ran with
  `VICTORY_BAKE_CHAIN` effectively **on** (log `on=true`; 29 bake pipelines prepared at creation: 11 more
  `PS_DecorationBlend_*` with the ped baker vertex, 15 `PS_BakeDecorations_*` with the decoration mesh, `CS_CompressBC1/
  BC1Fast/BC3/BC5/BC7Mip0`) and the default 10 workers; 19 pipelines being made at 2048.
- **Heads still MISSING** (diner 1650/1750, window 1950-2825, doorway 3450/3950). None of the bake chain's pipelines
  had a draw or dispatch dropped (first-drop lines). So the texture bake is not it.
- Full-size crop of 1750: the face is **not drawn at all** (the wall shows through between the floating eyeballs and
  teeth; hair strands hang in the air). Geometry, not texture.
- The new first-drop lines (779, one per pipeline) at the world's first frames (1202-1203): among the character
  programs, `CS_PedStandardSkinning_*`, `CS_InterpolateStrands` (hair), `CS_GenerateAccessories0/1` and
  **`CS_ComputeBlendshapeMappings` (compute 61e54e90adccaf6a)**. Skinning, strands and accessories recur in captured
  frames (GenerateAccessories in 37 / 23 ops files); **`CS_ComputeBlendshapeMappings` is in no ops file of ~170
  capture folders**: a one-shot set-up dispatch. A face (blendshape) mesh whose mappings were never computed has no
  valid vertices; eyes and teeth are separate rigid meshes; the hair strands follow the (missing) scalp. This fits
  every picture, including the later close-ups (characters set up after the pipeline existed are right).
- The rule is extended (`make::bake_chain`, same switch): `CS_ComputeBlendshapeMappings` prepared at creation and
  waited for. Build `heads-3` (installed as `heads-3a`..`heads-3f`, one fresh folder per run, so every run is the
  first run of its exe = the cold-driver-cache condition with the highest natural rate).

### Runs 2-4
- `hd-stress-on` (`heads-2` = `heads-1`, first run; same switch mangling: bake chain on, blendshape NOT covered, 10
  workers): **MISSING**; first-drop line `frame=1194 CS_ComputeBlendshapeMappings` (and GenerateAccessories0/1).
- My launcher script had a second bug (PowerShell: `$over` and the `[string]$Over` parameter are one variable, so
  the list was joined by spaces again): `hd-s4-off-1` and `hd-s4-on-1` both ran with the switch effectively **on**
  (value "0 VICTORY_PIPELINE_WORKERS=4" is not "0") and 10 workers. Both `heads-3*`, first runs: **heads present**
  in both (diner 1650/1750 faces drawn, ponytail 1950-3950, guard in the doorway at 3950), **no first-drop line for
  `CS_ComputeBlendshapeMappings`** (made at creation).
- So far: blendshape mappings dropped at the world's first frame -> MISSING (2 of 2); not dropped -> present (2 of 2).

### Runs 5-7 (switches now passed correctly; `heads-3*`, each the first run of its own exe folder)
| run | switch | pipeline workers | `CS_ComputeBlendshapeMappings` first drop | heads |
|---|---|---|---|---|
| `hd-stress-off` (`heads-1`, no blendshape rule) | (on, mangled) | 10 | frame 1202 | **MISSING** |
| `hd-stress-on` (`heads-2`, no blendshape rule) | (on, mangled) | 10 | frame 1194 | **MISSING** |
| `hd-s4-off-1` | (on, mangled) | 10 | none | present |
| `hd-s4-on-1` | (on, mangled) | 10 | none | present |
| `hd-s4-on-2` | (on, mangled) | 10 | none | present |
| `hd-s4-off-2` | `VICTORY_BAKE_CHAIN=0` | 4 | frame 1198 | **MISSING** (diner/window hair, headless guard 3950) |
| `hd-s4-on-3` | `=1` | 4 | none | present (guard's head at 3450/3950) |
| `hd-s4-on-4` | `=1` | 4 | none | present (guard's head at 3450/3950) |

## Fix and gate
- **Fix** (main tree, commit `64ad399`, local, not pushed): `pipeline\make.rs` `scene_input` also takes `bake_chain()`:
  compute programs named `CS_ComputeBlendshapeMappings` (the one that matters) and `CS_CompressBC*`, and every pipeline
  with a stage in `draw::BAKE_GEOMETRY_SHADERS` (11 more `PS_DecorationBlend_*`, 15 `PS_BakeDecorations_*`; made
  `pub(crate)`). Such pipelines are started at the title's creation of them (screen workers) and a draw/dispatch waits
  for them out of the 10 s screen budget instead of being dropped. `VICTORY_BAKE_CHAIN=0` = before. Diagnostics: one
  line per pipeline when its draws or dispatches begin to be dropped ("begin to be dropped"), which is what named it.
  Builds: diag `Finished diag profile [optimized + debuginfo] target(s) in 2m 51s` (12 warnings, none in a touched
  line), release check `Finished release profile ... in 33.52s` (the only make.rs warning is the existing
  never-read `Pending` fields). Installed: `heads-4\` (= the commit; `heads-3*` differ only in comment/log text).
- **Gate:** the fixed build right in **5 of 5 consecutive** fresh-exe runs (3 with the default 10 workers, 2 with
  `VICTORY_PIPELINE_WORKERS=4` stress), the dispatch never dropped; unfixed in the same conditions **3 of 3 MISSING**,
  the dispatch dropped in each. Luck bound: with the natural first-run rate from the census (8 of 15, p = 0.53),
  passing 5 by luck = 0.47^5 = 2.3 % (< 5 %; N = 4 would be 4.9 %); Fisher exact, 3/3 vs 0/5: 1/56 = 1.8 %.
- Not measured: frame time (the change only moves ~30 pipelines to creation time; no per-frame cost expected; the
  screen budget wait only applies while one of them is not made), Series X, the open-world save (its faces depend on
  the same dispatch; not run).

## Earlier conclusions this overturns
- Round 32 "B0 whole-run staleness is a check artefact": that verdict may still stand, but it is **unrelated to the
  heads**: the one whole-run B0 run (`r31-rebind-ab-prison`, 44 of 57 windows) drew the heads right.
- Round 33 "mode 3 / `LIVE_WINDOWS` broke the guard" and round 34's ring regression sensor: the runs were first runs of
  new exes with pipelines being made; baselines of the same rounds (`r34-hot-base`, `r34-snap-base`) show the same.
  The "0x74-byte job ring" reading is not supported (ring STALE 0 in a MISSING run).
- Binding round "`PLACED_WIDE` broke heads, `bis-wide` fixed it": `bis-main` (PLACED_WIDE default, same build) is right,
  `bis-scalar`/`bis-compute` (cold translation cache) and the later `bind-t4-on7` are MISSING: coincidence.
- "Cold shader caches": half right. Not the translation cache's hits/misses (MISSING runs with 0 misses), but
  pipeline creation being slow at the world's first frame (driver cache of a new exe, CPU load).

## The user's launchers
- `Play-5080-candidate.cmd` (round-25 release, `E:\crash\victory-scarlett-5080\target\ship\release`) and the shipped
  `Play-5080.cmd` both use the same drop-while-being-made logic (`make.rs` `scene_input` identical in the round-25
  source; `VICTORY_PIPELINE_WAIT_MS=500` for RTX5080), so they are **exposed in principle**. Both pass `-Pipelines`,
  which runs `victory.exe warm --used --jobs 4` before the game (the used pipelines, this dispatch among them, built
  into the driver cache first): that makes the world's first frames find pipelines quickly, the condition under which
  the census shows 0 of 42. **The census has no capture of those release builds**, so whether a player has met it is
  not known from data. Most likely moments: the first launch after a new build or driver update, or with other heavy
  work on the PC. Porting `64ad399` to the ship tree is a one-function change (not done: not my tree).

## Not known / not done
- Whether other one-shot dispatches dropped at the world's first frame cause other run-long defects: the first-drop
  lines show e.g. `CS_LUT3DBakeColorGradingAdjustments` (frame 67), `CS_BakeACESWithGamutCompressLUT_*` (1203),
  `CS_DirectionalLightTransmittanceLUT` (1203). Not judged (they may be redone every frame). The general hazard
  (any dropped one-shot work is lost) remains for programs nobody has named.
- The texture-bake part of the rule is precautionary (never seen dropped).
- Open world and Series X not run with the fix.
- `picaudit`/`piccheck` were not used for verdicts (contact sheets by eye); the 4 COLD/uncertain bind runs were judged
  from 2048/2825/4096.
