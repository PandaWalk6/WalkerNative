# Series X: garbled blocks along the bottom / in dark areas (round 25)

Status: FIXED in the round-25 source (default on, kill switch `VICTORY_INDIRECT_WIDE=0`); verified Series X + Series S.

## Symptom
Series X console profile only: a strip of coarse blocks and stripes along the bottom of the picture
(bottom-left, bottom-middle/right) and smeared blocky patches in dark lower areas. Old defect: also in the shipped
build (`smoke-control-game.png`). Series S, same scene: clean.

Evidence before the fix:
- `captures-prison-r24-seriesx-strip\frame-2700.png` (strip of garbage blocks, blue slabs and poster pieces, from
  capture row ~960 of 1080 down, x 0-85 and 1020-1920), `frame-2048.png` (smeared blocks in the dark lower-left and
  right regions).
- `smoke-candidate-game.png`, `smoke-control-game.png` (launcher, both builds).
- Series S clean: `captures-prison-r22-candidate-check\frame-2700.png`.

## What differs between the profiles in OUR code
`--console` only changes (a) the device type the title reads (`xsystem.rs` ConsoleMode 0x64 X / 0x60 S) and
(b) the title-memory figures (`console.rs`). Everything else is the title's own choice. From the ops files:
- Series X scene targets are 2560x1440 (f27/f28/f19/f34), output 3840x2160 (captures are half size: 1920x1080).
- Series S scene targets are 1280x720, output 1920x1080 (captures 960x540).
- Series X takes the title's own temporal upscaler (renderer 6); Series S takes FidelityFX (renderer 7,
  `amd_fidelityfx_upscaler_xbox.dll` loaded only on Series S) - foxhound `docs/dlss.md`.

## Cause (verified by the A/B runs below)
The title classifies the picture into 8x4-pixel tiles and runs one INDIRECT compute group per tile of each class.
At 2560x1440 there are 115,200 tiles; one class list can hold more than 65,535 (foxhound captured 67,440 and
47,760 for programs 2dc364df5d3278b8 / 940c2635dc1312f4). Our argument clamp (`indirect.rs` SOURCE and
`indirect/batch.rs`) cut x to 65,535 on every card but AMD (`widest()`), so the LAST tiles of the list - the
lowest rows of the picture - never ran: their pixels keep stale/aliased memory = the bottom strip and the blocks.
Series S: 1280x720 = 28,800 tiles in all, never over 65,535 -> clean. Foxhound fixed it for AMD only
("Blocky patches: indirect dispatches cut at 65,535 groups"; "Other cards stay at 65,535").

## Fix
`VICTORY_INDIRECT_WIDE` (indirect.rs `widest(vendor)`): unset -> wide (2^20 groups in x) on AMD **and NVIDIA**;
`=0` -> 65,535 on every card (old NVIDIA behaviour, kill switch); `=all` -> wide on any card.
New diagnostics (both clamps write budget words 5-7; host.rs frame line): "indirect compute records over 65535
groups in x: N a frame, the largest L, C a frame cut to fewer".
Tests: `card_runs_wide_indirect_dispatches` (hardware adapter; now runs on NVIDIA too, checks every group once
under its own number + the notes), `warp_notes_cut_wide_dispatches` (WARP, both clamps, cut vs wide).

The two tile programs in OUR Series X run (`captures-prison-r24-seriesx-strip\frame-1950-ops.txt`, ops 947/948):
`2dc364df5d3278b8` and `940c2635dc1312f4`, both `indirect kind 2` (indirect compute), reading the G-buffer
(2560x1440 f27/f28, depth f19, a 460,800-byte = 115,200 x u32 tile list) and writing 2560x1440 f26
(R11G11B10 float, lit colour) / f62 / f42 UAVs = the deferred lighting by tile class. A tile whose group never
runs keeps whatever the lit-colour memory held -> blocks.

## Hardware proof that the RTX 5080 runs wide indirect dispatches
`cargo test -p victory-gpu --lib --features diagnostics -- indirect::tests::card_runs_wide_indirect_dispatches
--nocapture` (driver 32.0.16.2101): vendor 0x10de, asked 67,440 / 115,200 / 1,048,576 groups in x through
ExecuteIndirect, single clamp and batched clamp: every group ran exactly once under its own SV_GroupID
(max group id and max thread id = asked-1); 1,048,577 (past 2^20, garbage) still cut to 65,535.
`warp_notes_cut_wide_dispatches` and `warp_batch_clamps_as_the_clamp_of_one_does`: ok.

## Runs (round-25 diag build, sha256 49410aa6...7a96, installed in candidate-5080-ledger; prison save
`bench-saves`, 60 s, base env + LDS/LOOPS fixes, PLACED_NORMAL, mimalloc)
| label | profile | VICTORY_INDIRECT_WIDE | records > 65,535 in x | cut | largest | ms/frame | picture |
|---|---|---|---|---|---|---|---|
| sx-strip-wide-on | Series X | unset (new default: wide) | ~0.98 a frame in 125 s (from the diner on) | 0 | 104,360 | 52.9 | clean |
| sx-strip-wide-off | Series X | 0 (old NVIDIA behaviour) | ~0.98 a frame in 119 s | ALL of them (0.98 a frame) | 102,920 | 52.8 | strip + blocks |
| sx-strip-seriess-wide-on | Series S | unset (new default) | 0 in 160 s | 0 | 0 | 39.95 | as r22 (unchanged) |
| sx-strip-final (installed exe) | Series X | unset | ~0.98 a frame in 124 s | 0 | 108,016 | 54.3 | clean |

So a tile-class list of up to ~104k tiles (of 115,200) runs EVERY frame of the 3D scenes in Series X and lost up
to ~39k tiles a frame before. The lost tiles are mostly - not only - the lowest of the picture: where the
camera holds still they show stale lighting from an earlier frame (looks plausible), where the memory never
held this frame's lighting they show garbage (aliased memory: blue slabs, poster pieces, stripes).

Captures (same frame numbers, same build, only the switch differs):
- `captures-sx-strip-wide-off\frame-2250/2700/2825.png`: the bottom strip (as `captures-prison-r24-seriesx-strip`);
  `frame-2048.png`: garbage blocks + a blue streak mid-right over the dark locker area.
- `captures-sx-strip-wide-on\frame-2048/2250/2700/2825.png`: bottom and right side clean.
- Note: in sx-strip-wide-on a person-shaped dark shadow lies on the cell's left wall (frames 2250-2825: head,
  shoulder, body - the cellmate standing in the window light, off camera). In sx-strip-final (same switch, same
  source) the wall is plain, as in wide-off and Series S. So it varies from run to run with the NPC, not with
  the switch: scene content, not a defect.
- Frame time unchanged (52.9 vs 52.8 ms): the extra tile groups are GPU work, the frame is CPU/submit-bound.
- sx-strip-final (the installed exe, sha256 9ea880c8...c6ff2, rebuilt from the same source): Series X, 124 s with
  a record over 65,535 (~0.98 a frame, largest 108,016), 0 cut, 54.3 ms/frame, exit 0;
  `captures-sx-strip-final\frame-2048/2250/2700/2825.png` clean.

Series S check (`captures-sx-strip-seriess-wide-on` vs `captures-prison-r22-candidate-check`): frames 1450, 2250,
2700, 2825 match; 2048 falls on the cutscene's white fade in the new run (timing), not a defect. In Series S no
record ever exceeds 65,535, so the change cannot act there (only the never-taken diagnostics branch is new).

## Switch and default
Pure bug fix, proven on both profiles -> default ON for NVIDIA (AMD already was), kill switch
`VICTORY_INDIRECT_WIDE=0` (65,535 on every card), `=all` for other vendors (Intel untested).
Still bounded: 2^20 groups per dispatch, records past that (the title's unfilled all-ones slots) still run
65,535, and the per-list budget (2^27 threads) is unchanged.

## Files changed (round 25; `.bak-r24` beside each)
- `crates\victory-gpu\src\indirect.rs`: `widest(vendor)`, `vendor()`, `AMD`/`NVIDIA`, `make_from_with`,
  clamp diagnostics (budget words 5-7), tests `card_runs_wide_indirect_dispatches` (now NVIDIA too, + notes,
  prints what ran) and new `warp_notes_cut_wide_dispatches`.
- `crates\victory-gpu\src\indirect\batch.rs`: same diagnostics in the batched clamp.
- `crates\victory-gpu\src\host.rs`: `WIDE_DISPATCHES`; words 5-7 read/zeroed with the mesh notes; card budget
  zeroes 8 words and copies 28 bytes out; the per-second "indirect mesh dispatches" line now ends with
  "indirect compute records over 65535 groups in x: N a frame, the largest L, C a frame cut to fewer".

## Tests / builds
- `cargo test -p victory-gpu --lib --features diagnostics -- indirect::`: 16 passed, 2 failed, 10 ignored. The 2
  failures (`host_list_budget_starts_empty_at_each_submission`, `warp_batch_charges_every_execution`) are
  PRE-EXISTING: same failures with the `.bak-r24` sources rebuilt (15 passed, 2 failed). Not touched here.
  (Plain `cargo test` without `--features diagnostics` does not compile: `inplace\demand_fixture.rs` needs it;
  also pre-existing.)
- diag build + release check pass (see the report).

## Foxhound
They documented exactly this ("Blocky patches: indirect dispatches cut at 65,535 groups"; `indirect.rs` doc:
"the first list lost its last 1,905 tiles, the lowest of the picture") and fixed it for AMD only; NVIDIA
"stays at 65,535" in their tree too. Their Series X notes: Series X uses the title's own temporal upscaler
(renderer 6), FidelityFX only on Series S; they render Series X at native 1440p. Their heat-haze pass
`731a39171b568298` note is about wrong motion vectors smearing with DLSS - a different defect; not needed here.

## Risks / open
- Wide indirect dispatches were never run on NVIDIA in the game before today: 2 Series X runs with it on (60 s each) clean,
  no device loss, frame time unchanged. Longer sessions / other scenes (open world) not yet checked.
- The cellmate's shadow on the left wall in one wide-on run is scene content (absent in the next wide-on run).
- Open world (Mandy save) not run in Series X with this fix; the old Series X horizon/water notes may partly be
  this same cut (dark/stale tiles) - worth one Series X Mandy capture run.
- Intel / other cards keep 65,535 unless `VICTORY_INDIRECT_WIDE=all`.
- Release build for the launcher not rebuilt (only `cargo check --release`); the shipped Play-5080 exe still has the defect.
