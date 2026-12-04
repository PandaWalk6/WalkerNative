# Picture fixes from Vertex and HotScarlett + the eyes bisect (overnight 2026-11-30)

Worktree `candidate-5080-picfix\source`, branch `picture-fixes` (from `main` 8acc470). Local commits only, not pushed.
Builds in `E:\crash\victory-scarlett-5080-runs\picfix-<n>\` (own cache `candidate-5080-picfix\cache`). Run labels `pf-*`.
Sources (read only, nothing built or run from them): Vertex `vertex-study\repo` (main 021a6ea / PR #7 head c8b7ba1),
HotScarlett `hotscarlett-study\repo` (head b108ddd).

Status (2026-11-30 ~07:30 UTC): Part 1 DONE (12 commits, tests pass). Part 2 STOPPED EARLY on the coordinator's
instruction (usage limit): baseline reproduced; the bisect itself has no valid run yet (list of runs still owed below).
Harm check NOT done.

## Part 1: the ports

Rule used: a switch per fix, default OFF, unless it is an unambiguous bug fix with a unit test (then default ON with a
kill switch). Every port carries a code comment naming the source project, file:line and commit.

| # | Fix | Source | What was wrong in ours | Ported | Switch, default | Tests |
|---|---|---|---|---|---|---|
| 1 | `v_div_fixup_f32` priority | Vertex `crates/victory-shader/src/emit/lower.rs:9374-9420`, main 021a6ea (AscilCH) | `lower.rs:9465-9475` (before): `q_nan` folded into `make_inf` and applied after `make_zero`, so `x/±Inf` (emulated quotient NaN: `rcp(Inf)=0`, `fma(-Inf,0,1)=NaN`) gave ±Inf, not ±0; `0/x` the same whenever the quotient came out NaN | Vertex's order: n NaN > d NaN > invalid > (n Inf or d 0) > (d Inf or n 0) > q NaN (±Inf) > q | `VICTORY_DIV_FIXUP_ORDER`, ON; `=0` old order | new `valu_tests::v_div_fixup_f32_gives_zero_for_an_infinite_denominator_or_a_zero_numerator` (19 cases, hardware + WARP) |
| 2 | Lane bit in `halves` | HotScarlett `crates/victory-shader/src/emit/lower.rs:4698` (`console_lane`), `:4925` (`lane_bit`), commit 9093067 (after trustno1 c1d8179, Diego Casares) | `lower.rs:4658`, `:4886` (before) took the console lane only with `exchange`/`twin`; in `halves` (a console wave64 program run as two host waves of 32, no exchange: cross-lane code inside halves only) a constant or opaque 64-bit mask read by `v_cndmask_b32` gave lanes 32-63 the LOW dword's bits | the two conditions also for `halves` | `VICTORY_HALVES_LANE_BIT`, ON; `=0` host lane | new hardware test `wave64_tests::a_lane_mask_in_halves_gives_lanes_32_to_63_the_high_dword` |
| 3 | Tables re-made after a cut | HotScarlett `crates/victory-gpu/src/draw.rs:939-961`, `:2448-2458`, `:5962`, `:6127` (from OP-lite c14ec06, after AnyXboxX a4f706a) | `draw.rs:2437` `replay` kept `fresh_tables` across a cut at a value wait: a table made in part A (constant views in A's scratch) is reused by part B; A's host list is detached and held/run as its own `Held::Run` (`queue.rs:200`), and its scratch chunks go back to the pool when it is reset, possibly before B (waiting for a value) runs | clear `fresh_tables` at `replay`; part number per table; meter line "lists cut at waits per frame" (counts reuse across a cut even with the switch off) | `VICTORY_CUT_TABLES=1`, OFF | none (needs a device + recording; the meter line is the evidence) |
| 4 | Ambient stand-in: NaN/Inf/negative channels dropped | HotScarlett `crates/victory-gpu/src/ambient.rs:573` (raise HLSL), commit 59ed272 (after VIctory-NVIDIA 3e803d8 / e1681b6) | `ambient.rs:320-324`: `found` goes straight to `pack()`, whose `clamp(c, 0, 65408)` turns NaN into 65408 (min/max skip NaN) and Inf into 65408: one bad channel = full-bright speck. BUT the stand-in runs only with `VICTORY_AMBIENT` set; the RTX5080 profile (`play-3070.ps1:232-238`) sets `VICTORY_PROBE_RAYS=1` and NOT `VICTORY_AMBIENT`, so in all our bench/eyes runs this pass never runs | per-channel drop in `raise` under `#define SCRUB` (tested on the bits with `asuint`, not `isnan`/`isinf`, which FXC may fold); only the 6 lines of the raise, not HotScarlett's `AMBIENT_ALPHA`/`VIOLET`/`REFLECT_FIX` | `VICTORY_AMBIENT_SCRUB=1`, OFF | none (HLSL compiled at run time); a no-op in the RTX5080 profile |
| 5a | Texture upload predicated (confetti faces) | HotScarlett `crates/victory-gpu/src/texture.rs` (`record_upload`), `host.rs:9020-9043` (`upload_predicate`), commit 72568ab (after VIctory-NVIDIA 3f6ba01) | `texture.rs:1055` `record_upload` (same design: uploads recorded into the list at once; `host_wrote` exists at `:693` but nothing re-checks at submission): a list recorded before the list whose GPU copy bakes a skin texture and submitted after it overwrote the bake with never-filled title memory | `upload_predicate` (8-byte slots in a 4 KiB chunk of the list's upload memory, held in `plane_uploads`, `Deferred::predicates`), copies under `SetPredication(NOT_EQUAL_ZERO)`, slot set at submission (`defer_host`) when `host_wrote`; warning "an upload of a texture the host wrote after its list was recorded left out at submission" | `VICTORY_PRELUDE_RECHECK=1`, OFF (HotScarlett: on) | none (needs a device); `Deferred::clean`/`clear_keep` name the new field |
| 5b | Small UAV-only textures made with their view (black ground/cloth) | HotScarlett `crates/victory-gpu/src/descriptor.rs:1265-1300`, `resource.rs:1625-1671`, commit e66e902 (after VIctory-NVIDIA cfa18bf) | `descriptor.rs:1342` `wait_for`: a texture reached only by index never gets a host copy (slot waits forever) | `made_with_view` / `made_with_its_view` + the `wait_for` branch | `VICTORY_UNORDERED_NOW_KB=<KiB>` (HotScarlett default 1024), OFF (unset/0) | ported `resource::tests::small_unordered_textures_are_made_with_their_views` |
| 6a | Float `wavePrefixOp` kind | Vertex `lower.rs:2532-2534`, main 021a6ea (AscilCH) | `lower.rs:2399` passed sop=1 (unsigned) for f32 prefix sums; DXC emits 0 | kind 0 for floats | `VICTORY_PREFIX_FLOAT_SIGNED=1`, OFF (no result difference known; DXIL form only, no test) | none |
| 6b | `v_cvt_u16/i16_f16` NaN test on bits | Vertex `lower.rs:10627`, main 021a6ea (AscilCH) | `lower.rs:10414` used `fcmp uno` (foldable under fast math: i16 NaN would give -32768) | `is_nan_f32` (integer test) | `VICTORY_CVT16_NAN_BITS`, ON; `=0` old | existing `valu_tests::v_cvt_u16_and_i16_f16_saturate` (NaN rows) |
| 6c | Spill guard (`SV_GroupID` clobber) | Vertex `crates/victory-shader/src/spill.rs:50`, tests `:415-426`, commit 2ce6c1f (AscilCH) | `spill.rs:39-54`: hybrid layouts passed `is_spilled` (lowering underflows `user_data - 16`); no `initialized_sgprs() <= 16` check (spilled index 16 aliased the group id's register); pre-existing entry values at s16+ reused | both checks, checked offset arithmetic, own map for synthetic entries | `VICTORY_SPILL_GUARD`, ON; `=0` old (only XboxBvhBuilder programs are spilled: builder off in our runs) | ported `spill::tests::hybrid_layout_with_register_and_spilled_params_is_rejected`, `system_sgpr_reaching_s16_is_rejected` |
| 6d | DS wrap / global addtid decoding | Vertex `crates/victory-shader/src/gfx10/fields.rs:313-320`, `:409`, commit c45c9ff (AscilCH) | `fields.rs:316`: `ds_wrap_rtn_b32` decoded one data operand; `global_*_addtid` made up a v0 address read | both | `VICTORY_DECODE_FIXES`, ON; `=0` old | ported `gfx10::fields::tests::ds_wrap_rtn_decodes_both_data_operands_and_global_addtid_has_no_vaddr` |
| 6e | DXC validator GetStatus + null blob | Vertex `crates/victory-shader/src/emit/validator.rs`, commit c45c9ff (AscilCH) | `validator.rs:190` ignored GetStatus's HRESULT (a failed call read as "valid"); `from_raw_parts` on a possibly null error blob | HRESULT checked; `blob_bytes` guard | `VICTORY_VALIDATOR_STATUS`, ON; `=0` HRESULT ignored (the null guard has no switch: same result for valid pointers) | ported `emit::validator::tests::blob_bytes_handles_null_or_empty_without_ub` |
| 6f | Hardware TEST: console thread ids in a multi-wave 2-D group (upstream #1243) | Vertex `crates/victory-shader/src/emit/wave64_tests.rs:1846-1890`, main 021a6ea | (test only; Vertex's fix `VICTORY_THREAD_TICKET` NOT ported) | the test, adapted (no switch) | n/a | see result below |

### Commits (branch `picture-fixes`, local only)

765b703 (1 div fixup), 69835e0 (2 lane bit), bb14bf7 (3 cut tables), 71bee76 (4 ambient scrub), b4d0869 (5a prelude
recheck), 2ab2bb1 (5b unordered now), be41b94 (6a prefix kind), 2f9a6e5 (6b cvt16 NaN), c50c0ae (6c spill guard),
e0d3a48 (6d decode), 0697d40 (6e validator), 723175e (6f thread-id test, ignored). Builds: `picfix-0` = unmodified
8acc470; `picfix-1` = 723175e (all of the above; the last commit only marks a test).

### Tests (`cargo +1.98.1 test --offline --locked -p victory-shader`, RTX 5080 + WARP)

- Unmodified tree: 309 passed, 5 ignored (632 s). With the ports: **315 passed, 0 failed, 6 ignored** (655 s).
- `cargo test -p victory-gpu --features diagnostics --lib -- small_unordered_textures_are_made_with_their_views`: ok
  (the gpu crate's lib tests do not compile without `--features diagnostics`: `demand_layout`/`demand_conflicts` are
  diagnostics-only; pre-existing, not ours). Diag build: no new warnings. `check --release`: Finished, no errors.
- Each new test was also run with its kill switch set (old behaviour), to show ours had the bug:
  - `VICTORY_DIV_FIXUP_ORDER=0`: FAILS on the hardware: `v_div_fixup_f32(q NaN, den inf, num 1.0) = inf (0x7f800000),
    want 0`. So **x/Inf really came out +Inf on the 5080**.
  - `VICTORY_HALVES_LANE_BIT=0`: FAILS: thread 32 read the mask's low dword (0, console 1).
  - `VICTORY_SPILL_GUARD=0`: both spill tests FAIL; `VICTORY_DECODE_FIXES=0`: the decode test FAILS.
  - `VICTORY_CVT16_NAN_BITS=0`: the existing NaN rows still PASS on the 5080 and WARP (no folding seen): 6b is hardening.
- **6f (thread ids in a 32x2 group, Vertex's hardware test) FAILS on the 5080 with our code: dwords 32-63 (all of row
  y=1) are never written, i.e. both host waves of the group take console ids 0-31.** So upstream #1243 is a real bug in
  ours for console-lane compute programs in 2-D groups wider than one host wave. The test is committed `#[ignore]`d
  (reason in the attribute); the fix (Vertex `VICTORY_THREAD_TICKET`, `lower.rs:377-381`, `:1610-1615`, `:2027-2031`,
  `:4873-4890`, `:5426`) was NOT ported (out of scope): recommended as the next port, with this test as its gate.

## Part 2: the eyes

How it was judged: captures every 10-25 frames over 1525-1850 (prison save, stage 1 of `ledger-implementation-notes.md`
§32 incl. `VICTORY_TOLD_CHECK=1`, Series S, 960x540, own cache `candidate-5080-picfix\cache`); the "Just water" shot
found by similarity to `captures-prison-r22-candidate-check\frame-1650.png` (mean abs diff of a 96x54 grey thumbnail:
shot frames 0-14, every other frame >= 23.8); eye region (600..800, 110..190) viewed at 2x; a helper count of pixels with
B > R+15 in that region (glow 24-46, normal brown 0). Scripts: scratchpad `pf\eyes.py`, `pf\pend.py`, `pf\sheet.py`.

Findings:
- **The "normal brown eyes" references never captured this shot.** `captures-r16-native-check` and
  `captures-r18c-native-check` (frames 1250-2250) show other shots of the diner (overhead-lit close-up, waitress);
  similarity to the shot >= 24.7 in every frame. So there is no evidence the glow ever went away: not shown to be a
  regression of the fox ports.
- **The glow is constant, not intermittent, in every run that captured the shot: 4 of 4** (two references + two of my
  baseline runs). The shot's frame numbers move by up to ~100 frames between runs (r22: 1650; mine: ~1540-1580).
- **First run of any new translation configuration is cold and unusable**: the shader cache is keyed on every
  `VICTORY_*` switch the translator reads, so a new combination re-translates; those runs had 66-311 pipelines "being
  made" during the shot (the reference r22: 0), faces/heads missing (floating eyes and teeth), and the shot fell outside
  the capture window. Only a config's 2nd+ run counts. (~2,500-2,900 draws/frame "dropped without a host pipeline" is
  normal: the reference has the same; it is the left-out ray-tracing work.)

| Configuration (build) | Runs | Valid (shot captured, faces drawn) | Glowing | Frames viewed |
|---|---|---|---|---|
| Reference `prison-r22-candidate-check` (candidate build) | 1 | 1 | **1 of 1** | 1650 |
| Reference `sx-strip-seriess-wide-on` | 1 | 1 | **1 of 1** | 1650 |
| Stage 1 baseline, unmodified 8acc470 (`picfix-0`) | pf-base-1, -2, -3 | 2 (base-1 cold, shot missed) | **2 of 2** | base-2 1550-1575 (1550 eyes shut, 1575 glow); base-3 1550, 1560 |
| All Part 1 fixes off via kill switches (`picfix-1`) | pf-off-1 | 0 (cold) | 0 of 0 | 1525-1800, no shot |
| Division fixup only (`picfix-1`) | pf-div-1 | 0 (cold; shot before 1550) | 0 of 0 | 1550-1850, no shot |
| Lane bit only (`picfix-1`) | pf-lane-1 | 0 (cold) | 0 of 0 | 1550-1850, no shot |
| BC7_ROTATION_ALL=1; LDS_FIRST_INIT/LOOPS_WAVE/LDS_LOOP_ATOMICS/LDS_BOUNDS off; PLACED_NORMAL off; ambient scrub; all Part 1 on | not run | - | - | - |

**Verdict: cause NOT found.** Defect reproduced on the unmodified baseline (2 of 2 valid runs), constant. No bisect
configuration has a valid run yet. Strongest remaining candidate by mechanism: rays answered as misses
(`VICTORY_PROBE_RAYS=1`, set by the RTX5080 profile) feeding `CS_RayMiss`'s sky light into the eyes' reflections -
HotScarlett's comment describes exactly "a frosty blue-white glaze on ... eyes indoors", and the glaze seen here is
blue-violet on the eyes only. Second: the division fixup (unit test proves x/Inf gave +Inf on the 5080).
The ambient scrub (fix 4) cannot matter in this profile: `VICTORY_AMBIENT` is unset, so the stand-in never runs.

### Runs still owed (for a fresh engineer; ~5-6 min each when the slot is free)

Common to all: `fault-sites\tools\run.ps1 <label> 70 "<stage 1>;<extra>;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-picfix\cache;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-<label>;VICTORY_CAPTURE_FRAMES=1480,1490,...,1720" -Build <build> -Saves bench-saves`
(stage 1 = §32 baseline string incl. `VICTORY_TOLD_CHECK=1`; helper `scratchpad\pf\pfrun.sh <label> <build> "<extra>"`
does all of this; its default frames are already 1480-1720 step 10). Count a run only if `pend.py` shows ~0 "being
made" during the shot and the faces are drawn. Shell strings (`scratchpad\pf\cfg.sh`):
OFFALL = `VICTORY_DIV_FIXUP_ORDER=0;VICTORY_HALVES_LANE_BIT=0;VICTORY_CVT16_NAN_BITS=0;VICTORY_SPILL_GUARD=0;VICTORY_DECODE_FIXES=0;VICTORY_VALIDATOR_STATUS=0`;
DIVONLY = OFFALL + `;VICTORY_DIV_FIXUP_ORDER=1`; LANEONLY = OFFALL + `;VICTORY_HALVES_LANE_BIT=1`;
ALLON = `VICTORY_CUT_TABLES=1;VICTORY_AMBIENT_SCRUB=1;VICTORY_PRELUDE_RECHECK=1;VICTORY_UNORDERED_NOW_KB=1024;VICTORY_PREFIX_FLOAT_SIGNED=1`.

1. `pf-div-2`, `pf-div-3` (picfix-1, DIVONLY) - first priority (its warm-up pf-div-1 is done).
2. `pf-off-2` (picfix-1, OFFALL) - control: must glow like picfix-0.
3. `pf-lane-2`, `pf-lane-3` (picfix-1, LANEONLY).
4. `pf-allon-1` (warm-up, discard), `pf-allon-2`, `pf-allon-3` (picfix-1, ALLON).
5. `pf-bc7all-1`, `-2` (picfix-0, `VICTORY_BC7_ROTATION_ALL=1`) and `pf-placedoff-1`, `-2` (picfix-0,
   `VICTORY_PLACED_NORMAL=0`): no translation change, no warm-up needed.
6. One warm-up then one counted run each (picfix-0): `pf-ldsinit0-*` (`VICTORY_LDS_FIRST_INIT=0`), `pf-loops0-*`
   (`VICTORY_LOOPS_WAVE=0`), `pf-ldsatom0-*` (`VICTORY_LDS_LOOP_ATOMICS=0`), `pf-ldsbounds0-*` (`VICTORY_LDS_BOUNDS=0`).
7. If none of 1-6 removes the glow (expected if it is the miss program): owner's decision on the CS_RayMiss skip (below);
   a no-code pointer first: `pf-probe0-1` (warm-up), `-2` (picfix-0, `VICTORY_PROBE_RAYS=0`: ray activation left out
   instead of rays answered as misses).
8. Glowing counts: 1 glow of 2 valid runs or a clean 0 of 2 is enough to call a fix (the baseline is 4 of 4).

## Harm check

NOT done (stopped for usage). Owed: `pf-harm-off-prison` (picfix-1, OFFALL + `VICTORY_CARD_CHECK=1`) and
`pf-harm-on-prison` (picfix-1, ALLON + `VICTORY_CARD_CHECK=1`), 180 s, frames
`1250,1350,1450,1550,1650,1750,1850,1950,2048,2250,2700,2750,2825,3450,3950,4150,4250`, same on `-Saves
bench-saves-mandy` (`pf-harm-off-mandy`, `pf-harm-on-mandy`), each config preceded by one warm-up run on that save;
compare faces/skin at the same frame numbers; card check line "THE BUG" must be 0. Not seen so far: in the cold
pf-div-1 / pf-lane-1 / pf-off-1 runs nothing new was visible beyond the missing-pipeline heads every cold run shows
(including the unmodified pf-base-1); all exited 0, `complete: true`.

## CS_RayMiss: what the skip would do (for the owner; NOT ported)

Source: HotScarlett commit 4eafc31 ("Floors: the reflections' miss program left out for opaque and transparent surfaces
while rays find nothing", after VIctory-NVIDIA e2d7854); `crates/victory-gpu/src/ambient.rs` (`is_miss`,
`MISS_OPAQUE`/`MISS_ALPHA`), `draw.rs:5538` (`sky_miss_left_out`, `miss_layer`), `pipeline.rs` (`sky_miss` flag on the
translated stage). 65 lines.

Exactly what it does:
- At translation, a compute container whose name holds `CS_RayMiss_` followed by 8 hex digits and `_` is marked
  `sky_miss` (not `CS_RayMiss_Volumetrics`, not the screen probes' miss programs).
- At every dispatch (and indirect dispatch) of such a pipeline, it reads the dispatch's first root constant (the layer:
  0 = opaque surfaces, 1 = transparent surfaces, higher = water). If the layer is 0 or 1 AND the ray-tracing structure
  builder is not running (`!builder_runs()`, i.e. our RTX5080 profile, where `VICTORY_PROBE_RAYS=1` answers every ray as
  a miss), the dispatch is NOT recorded at all (dropped; logged once). Water's dispatches still run.
  `VICTORY_RAYMISS_KEEP=1` turns the skip off.
- Effect on the picture: with rays answered as misses, nearly every reflection ray that the screen-space march did not
  resolve reaches the miss program, which writes the SKY's light for it. Left out, those rays keep whatever the
  screen-space passes found (or what the buffer held). HotScarlett's comment (their `ambient.rs:61`) names "a frosty
  blue-white glaze on floors, table tops, glass and eyes indoors" as the symptom of the sky light; the commit itself
  names "a white grain and frosted gloss on floors at grazing angles".
- Why it needs the owner: it is a left-out pass (our rule: no left-out passes without a decision). It changes the
  title's output (sky reflections disappear also where they would be right, e.g. glossy surfaces facing a window or
  outdoors), and with ray tracing ON (builder running) it does nothing.
- Cost: none measurable (fewer dispatches). Risk: what the reflection buffer holds where the miss program no longer
  writes (HotScarlett keeps water's because without them water "holds earlier frames' bytes"; the same could show on
  other surfaces if the title does not clear that buffer).
