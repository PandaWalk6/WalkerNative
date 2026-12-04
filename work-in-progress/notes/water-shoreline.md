# Water at the shoreline (engineer K3, from 2026-11-30 23:30)

**The owner's question** (watching the open-world save): "do we have a fix for water? seems to have issues where it
touches land". Screenshot `user-reports\2026-11-30-2335-water-shoreline.png`: the bay seen from the deck, pale flat
bands and a darker blocky patch on the water along the far shore. The same class in an older capture:
`captures-ref-pp5-x-ow\frame-3450.png` (Series X): under the island's shore a dark blotchy strip on the water, and a
hard horizontal edge across the bay between a lighter teal band and a darker blue one (seen).

## Two candidates, neither run before
1. **`VICTORY_UNORDERED_NOW_KB=<KiB>`** (branch `picture-fixes` 2ab2bb1, cherry-picked onto `planes` as 3a0d2e9; off
   by default). From HotScarlett e66e902 / VIctory-NVIDIA cfa18bf; foxhound's 39e33eb does the same. A small texture
   written and read through unordered access only by index is never named by a list, so its descriptor slot waited
   for a host copy for the whole run and read as nothing. Their case: the terrain's virtual texture page table
   (256x256 R16_UINT, six levels): "ground next to water drawn from one atlas tile". Cause understood (by them and in
   our code: `descriptor.rs` `wait_for`). Value used: 1024 (HotScarlett's default).
2. **`VICTORY_WATER_ALL_WRITE=1`** (port of foxhound 85b56b9; off by default). In
   `water_shading:CS_TransmissionVolumetrics_Tiled` and `_Tiled_LocalLights` (the two digests our translator widens
   by default, `emit/mod.rs` `scene_kernel`) three `s_and_saveexec_b64` -> `s_mov_b64 sD, exec`, so every lane stores
   the tile's froxel column (wave sums, the same in every lane) instead of the one lane picked by the farthest depth.
   foxhound's replay: 384 of 3,334 tiles unlit -> 10. Effect precise, cause in the translation not found (theirs).
   Port (planes-9): `victory-gpu` `water_writers.rs` reads the switch and appends a mark after the two programs'
   container bytes (the shader cache keys on the bytes, so only these two translate apart); `victory-shader`
   `emit/water_writers.rs` rewrites the unpacked program when it sees the mark. (planes-8's first try patched the
   container bytes and could not work: the code is packed. `pl-wat-aw-1` / `-both-1` moved to planes-9.) Not ported: `VICTORY_WATER_LOCAL_PLAIN` (drops the local lights' glow: a
   cut), `VICTORY_WATER_TILE_APPEND` (no measured change there).

## Where the lanes disagree in `WATER_ALL_WRITE`'s programs (code read, inferred)
Containers unpacked from `game\shaders.rpf` (SGD5 records `@0xf6c8f7f` `..._Tiled_ff333313_Wrapped` #5dc3b25986622949,
`@0xf6cc867` `..._Tiled_LocalLights_...` #6f225b641c5b0708) into `k3-water\` (title data: not for the repository);
disassembly `victory shader-info --disasm` (`k3-water\tiled.disasm.txt`). The native code is packed inside the
container (12,216-byte container, 14,528 bytes of code), so a byte patch of the container cannot work; the port rewrites
the unpacked program in the translator (see "Port").
- The lane that stores is chosen early (`_Tiled` 0x4c4-0x54c): `ds_read2_b32 v[19:20]` reads two packed words the group
  left in LDS (the x/y of the tile's nearest and farthest pixel, bytes 0 and 1); `v_cmp_eq_u32 v0/v1 == byte` per lane,
  `s_and_b64` gives the 64-bit mask of the one lane at that pixel, and the mask is **kept in VGPR lanes**:
  `v_writelane_b32 v100, s6, 0` / `v_writelane_b32 v100, s7, 1` (an SGPR pair spilled to lanes 0 and 1).
- At each of the three patched sites (0x2da4, 0x31c0, 0x3644) the mask is **read back from those lanes**:
  `v_readlane_b32 s6, v100, 0; v_readlane_b32 s7, v100, 1; s_and_saveexec_b64 ...`, each right after
  `s_mov_b64 exec, s[..]` has narrowed EXEC again (after wave sums taken with `s_or_saveexec -1`), and the first one
  inside the slab loop (back edge 0x2ec0 -> 0x1e40), where lanes leave as their depth runs out.
- On the console `v_readlane` / `v_writelane` ignore EXEC: lanes 0 and 1 give and keep the mask whether or not they are
  active. In our translation (`lower.rs` `"v_readlane_b32"`, a console wave as two host waves of 32) a constant-lane
  read whose lane may be in the other host wave is a **hand-over through LDS stored only by the host lane that holds
  it, if that lane runs the block**; `"v_writelane_b32"` is a select written to the lanes that run the block. When
  console lane 0 or 1 (the tile's top-left pixels) is not running there (not water: **a tile at the shore**, or out of
  the slab loop already), nothing is stored, the readers take a stale LDS word, the mask names no lane, and nobody stores
  the tile's column: the tile stays unlit (dark). This fits foxhound's "the one lane it picks ... was in none of the
  lanes" and the owner's "where it touches land".
- So `WATER_ALL_WRITE` works around it (every lane stores; the values are wave sums, the same in each lane). The precise
  fix is in the translation of the SGPR-spill idiom: a constant-lane `v_writelane` / `v_readlane` pair on a VGPR used
  only that way must behave as on the console (regardless of EXEC), e.g. keep the spilled value as a scalar shared by
  both host waves. Not done yet; first a GPU test (`emit/wave64_tests.rs`, WARP): write lanes 0/1, narrow EXEC to
  exclude lane 0, read lane 0 in both halves.

## Runs (Series X, open world `bench-saves-mandy`, 1920x1080, captures every 50th frame 2000-6000)
All with the baseline + Series X switches and `VICTORY_BCPACK_CHECK=1000000@1950` (stops before the captures).
Frames are paired by view, not number (`fault-sites\tools\k3\match.py`): the camera's timing differs between runs.
| run | build | switch | fps | shoreline | other |
|---|---|---|---|---|---|
| `pl-wat-base-1` | planes-8 | - | 14.8 | grey/dark square blocks (8x8 px tiles) along every island's waterline and around boats (2800, 3000, 3150) | - |
| `pl-wat-un-1` | planes-8 | `VICTORY_UNORDERED_NOW_KB=1024` | - | **the same blocks** (2700, 3050, 3250) | **the man's face skin black in every close-up (2050-2400)**; normal in base |
| `pl-wat-aw-1` | planes-9 | `VICTORY_WATER_ALL_WRITE=1` | - | **clean: no blocks under the waterlines** (2900, 3250, 3100 against base 2300, 2550, 2400, matched by view) | cold shader cache: the two water programs dropped from frame 2224 to ~2750 (compared frames are after); the yacht darker in 3100 (not looked into) |
Crops: `user-reports\water\base-vs-un-bay.png`, `base-vs-un-shore-2x.png`, `base-vs-un-face.png`, `base-vs-aw-shore-2x.png`, `base-vs-aw-bay.png`.

## Verdicts
- **`VICTORY_WATER_ALL_WRITE=1`: fixes the shoreline blocks** (measured, 3 view-matched pairs). Cause understood from the
  code (inferred, see above): a workaround of the translation of the console's EXEC-independent lane spill; the root
  fix (in `lower.rs` `v_writelane`/`v_readlane`) not done.
- **`VICTORY_UNORDERED_NOW_KB=1024`: changes nothing on the water; makes something worse** (a character's face black).
  Cause of the face not looked into (the switch makes a small unordered-access texture's host copy when its view is
  written, before whatever fills it). Not for shipping.

## The root fix: state and plan (K3, 02:10)
- **Scale (measured, offline scan through safe-build, `fault-sites\tools\k3\spillscan.sh`):** 1,173 of the title's
  26,503 programs keep a value in a VGPR lane and read it back (`v_writelane_b32 vN, sM, <const>` and
  `v_readlane_b32 sK, vN, <const>` on the same vN): 780 compute, 337 pixel, 56 mesh; list `k3-water\spill-scan.txt`
  (title data, not for the repository). Among them five `water_shading:CS_TransmissionVolumetrics*` programs.
- **How `_Tiled` is translated (offline, `victory translate --list` with `VICTORY_WAVE_WHY=1`, host wave 32, baseline
  translator switches):** the wave-wide form, branches B57, B58 (`s_cbranch_scc0`), B63 (`s_cbranch_vccnz`), B94
  (`s_cbranch_execz`) taken wave-wide, and then `VICTORY_LOOPS_WAVE=1` (fox port, baseline) takes 3 loop branches
  "by each host wave together". With `VICTORY_LOOPS_WAVE=0` the same program translates to other DXIL.
- **Candidates for the exact fault (to be settled by the test below):** (a) the constant-lane hand-over
  (`lower.rs` `"v_readlane_b32"`: a guarded LDS store by the holding lane, `group_sync`, load) runs inside a loop that
  one host wave has already left (LOOPS_WAVE), so the store never happens and the reader takes a stale slot;
  (b) `"v_writelane_b32"` / the hand-over are under the lane-active guard, while the console ignores EXEC for both.
- **Plan:** (1) a GPU test in `emit/wave64_tests.rs` (runs on the host card, waves of 32; through safe-build) of the
  exact pattern: `v_writelane v100, s6, 0` / `s7, 1` under a narrowed EXEC, a per-lane loop whose lanes of host wave A
  leave first, `v_readlane s, v100, 0/1` inside it, `s_and_saveexec` on the read mask, a store; expected: the console's
  result (the mask's lane stores in every iteration). It must FAIL on today's translation with LOOPS_WAVE=1 and say
  whether =0 passes (culprit or trigger). (2) The fix in the lowering behind a default-off switch (keep a lane
  hand-over inside a loop wave-wide, or make the spill lanes EXEC-independent scalars). (3) Re-translate only the
  1,173 programs offline with the switch on and off and list those whose DXIL changes, by family. (4) Picture runs.
- Until then `VICTORY_WATER_ALL_WRITE=1` (two programs, measured) is the fallback.

## Waiting at hand-back (02:20)
- `pl-wat-both-1` (both switches, planes-9) and `pl-wat-aw-2` (ALL_WRITE, warm cache: frame numbers should match base;
  settles the yacht: compare its hull at the same frame in base and aw-2). Reading: `python
  fault-sites\tools\k3\match.py pl-wat-base-1 <label> 2000 3300 1500` to pair views, then crops as in
  `user-reports\water\` (shoreline box 1100,510,1700,600 at 2x for the man-close views; yacht box ~1540,510,1760,570).
- Queue lines if the waiting processes are gone: `fault-sites\k3-queued-runs.txt`.

## K4 (2026-12-01, from 02:21)
### The spill-lane theory does not apply to the water (measured offline)
- In both water programs, `ir::unspill` turns the parked lanes into scalar moves: `v100` in `_Tiled` (2 writes, 6
  reads) and `v155` in `_Tiled_LocalLights` (33 writes), because those VGPRs hold nothing else. Measured with
  `victory translate --list` and `VICTORY_WAVE_WHY=1` (planes-10, host waves of 32, baseline translator switches).
  The reasons each program keeps 64-lane waves list `v_readlane` (the lane 32/0 reads of the wave sums on v2/v3)
  and never `v_writelane`. So the IR has no lane write left, and the lane hand-over in `lower.rs` never sees the mask.
- `VICTORY_SPILL_LANES=1` (planes-11, the fix for the general fault, see below) leaves `_Tiled`'s translation as it is
  (emitted hash 049e3f2ed2098678 off and on).
- The translated DXIL (`dxc -dumpbin` of `VICTORY_EMIT_DUMP`) shows, in order: a group barrier, the LDS init by thread
  0 (`VICTORY_LDS_FIRST_INIT`, unconditional), a barrier, `atomicrmw umin`, a barrier, `atomicrmw umax`, a barrier,
  the two loads. All of this is in flattened code that every thread runs. The picked-lane mask at each use is
  `(x == byte0(far)) & (y == byte1(far)) & EXEC-at-use`, which reads right (inferred, from reading the code).
- The form the program takes (`WAVE_WHY` with offsets, planes-11): "without skips, scalars followed", then 4
  branches taken wave-wide (B57@0x1ee0, B58@0x1f18 = the slab loop's exits; B63@0x20b4; B94@0x2e6c = site 1's inner
  store loop), then `VICTORY_LOOPS_WAVE` takes 3 loop latches by host wave: B18@0x80c (the first store loop), and
  **B106@0x32dc and B114@0x377c: the store loops at sites 2 and 3, inside the picked-lane regions**.
- Not yet settled: where the translation and the console differ. The decisive run is `pl-wat-pf-1` (queued): the
  two programs alone in the exact paired form (`VICTORY_PAIRS_FIRST_TAGS=dd96a4a916a162b7,8ea43934218a8a8f`,
  commit 9198469, planes-12), ALL_WRITE off. Shoreline clean: the wave-wide form (barriers + host-wide loops) is
  at fault, and the precise fix is the paired form for these two programs. Blocks still there: the fault lies in
  something both forms share.
- The DXIL of the site-2 store loop reads right (inferred from reading it): host-wide latch `waveAnyTrue(continue)`,
  stores guarded by the lane's own EXEC bit, slice `v1` carried through the phi and `v17 = v1 + 1`, exit at
  `v1 >= v0`. Every block the picked-lane mask reaches reads like the console's code.
- **A second explanation, from the data side** (inferred): the tile stores only if its farthest water pixel (the
  ds_max over every water lane) is also in the main body (`v14 != 0`, 0x454/0x470). `v14` is bit 7 of the alpha
  that `image_sample_lz ... dmask:0x8` (0x30c) returns. Every water run so far (base/un/aw, planes-8/9) decoded BC7
  with the old, wrong dictionary reading (`bcpack-fix.md`: 73 % of BC7 blocks wrong). If that texture is BC7, wrong
  alpha bits could leave the farthest pixel outside the main body, and the tile stays unlit. ALL_WRITE would hide
  that too. Queued `pl-wat-dec-1`: planes-10 (fixed decoder), no water switch, K3's base setup otherwise.
- So the two queued runs split the causes: `pl-wat-dec-1` (decoder) and `pl-wat-pf-1` (the translated form,
  with the old decode kept on purpose via `VICTORY_BCPACK_READING=dict-second`). Reading: `python
  fault-sites\tools\k3\match.py pl-wat-base-1 <label> 2000 3300 1500`, then the shoreline crops as in
  `user-reports\water\base-vs-aw-shore-2x.png` (K3's boxes).

### K4: the spill-lane fault in the translator (the general one): test, fix, census
- **Commits** (branch `planes`, local, not pushed): e811a70 (`VICTORY_SPILL_LANES`, tests), 9198469
  (`VICTORY_PAIRS_FIRST_TAGS`, `VICTORY_LANE_CENSUS`, `WAVE_WHY` offsets), 05a692a (`VICTORY_LOOP_LATCH_LANES`,
  tests). Builds: planes-11 (e811a70 + the census/offsets, without the tags), planes-12 (05a692a; every switch off =
  the same translations as planes-9/10).
- **Card tests** (`emit/wave64_tests.rs`, RTX 5080, measured; 22 pass):
  - `a_lane_written_outside_exec_holds_the_scalar_the_console_put_there`: lanes 0/1 of a VGPR that also holds the
    thread's number are written while EXEC holds lanes 32-63 only. **Off: wrong in the chosen form and in the paired
    form** (thread 0 reads 0, console 0x5eed0000). **`VICTORY_SPILL_LANES=1`: the console's result.** Fix in
    `lower.rs` `"v_writelane_b32"`: the guard becomes `EXEC | (this lane is the lane written)`.
  - `a_parked_lane_mask_picks_its_lane_in_a_loop_the_halves_leave_apart`: the water's idiom (a mask parked in lanes
    0/1 of a VGPR used only for that, read in a loop lanes 0-31 leave after one round and 32-63 after three). It is
    the console's in both loop forms (`LOOPS_WAVE` off and on), because unspill makes the parking scalar moves.
  - `a_lane_read_in_a_loop_the_holders_half_has_left_is_lowered`: a lane hand-over in a one-block loop is lowered
    with group barriers inside the loop, in both loop forms. This is K3's candidate (a); `lane_regions` leaves the
    branch's own block out of its region. With `VICTORY_LOOP_LATCH_LANES=1` it is refused in both forms. The card
    run of it (`..._on_the_card`, ignored, `VICTORY_K4_CARD=1`) has not run yet: it waits for a slot beside one of
    our own runs.
- **Census (measured, planes-11, the 1,173 programs of K3's scan, 1,167 translations):** only **40 programs, all
  compute,** keep lane writes after unspill: 25 `rtdirectionalshadows:CS_RTShadowTrace32*`, 5 `sr_tracing`, 5
  `shadowmask:CS_TraceShadowRays_*` (4 of them do not translate at all: "a descriptor read only as data"), 3
  `indirect_diffuse_lighting` (screen-probe BVH traces, `CS_DeferredGather_Shared_Wave32`), 2 `deferred_tiled`
  (`CS_LaserLightShadowRaytracing`, `CS_ComputeClosestDepth`). **`VICTORY_SPILL_LANES=1` changes 0 of the 1,167
  translations**: in this title every lane write happens with its lane in EXEC. The 337 pixel and 56 mesh programs
  keep no lane write. So the fault is real in the translator but does not show in this title: it is not behind the
  water, the planes, the hazy interiors or the eye glow. The switch stays off (no picture run needed: nothing changes).
  Reader: `fault-sites\tools\k4\census.py`; data `k4-spill\` (title-derived).
- The census of `VICTORY_LOOP_LATCH_LANES` (every program, off/on) waits in safe-build (`tools\k4\k4-latch-census.sh`,
  output `k4-spill\latch-*.txt`).
- **Census of `VICTORY_LOOP_LATCH_LANES=1` (measured, planes-12, every program of `shaders.rpf`, 25,689
  translations):** **20 change** and none stops translating. All 20 are compute programs with code that needs both
  host waves (a group barrier, an exchange) in the block that closes a per-lane loop, so their barriers stand inside a
  loop the host waves leave apart. GPU particles 9 (`GpuParticleEmit:CS_Emit_Dynamic_Model*` incl. Skinned/AttachMesh/
  EdgeHashGrid, `CS_EmitCounts_Dynamic_Triangle`, `GpuParticleUpdate:CS_Update*AttachMesh*Particles`), fire 3
  (`firevbuffer:CS_EntityFireClassify`, `CS_EntityFireReduceClassification_Scalarized`,
  `firevbuffer_emissive:CS_EntityFireResolve_Scalarized`), projected decal trails 2, shadow mask 3
  (`CS_DenoiseShadowMaskPoissonDisc(Packed)`, `CS_TraceShadowRays_Fullres`), and one each of `RiverSimPacket`,
  `sr_tracing:CS_Tiling_Generate_Opaque` and `scattering_transmittance_system:CS_SortRayTiles`. Neither water
  program changes. Candidate (a) is therefore real in the title, but in these families, not in the water.
  The form each takes with the switch on is checked next (`tools\k4\k4-latch-forms.sh`): without
  `VICTORY_WAVE_PAIRS_FIRST` the chain may end in the approximate per-half form. Hashes:
  `k4-spill\latch-changed-hashes.txt`.
- **Forms of the 20 (measured, planes-12, `VICTORY_WAVE_WHY=1`):** `VICTORY_LOOP_LATCH_LANES=1` alone sends about
  10 of them into the approximate per-half forms ("local waves (APPROXIMATE...)"; with the switch off 1 is there
  already, and 6 take "loose LDS (APPROXIMATE)" either way). So the switch alone is not a fix. Together with
  `VICTORY_WAVE_PAIRS_FIRST=1`, 17 of the 20 take the exact paired form ("paired lanes, before an approximate
  form" / "before cool_fox's wave-wide default"), and the other 3 an exact "without skips" form. A precise fix for
  this class is therefore the latch switch plus the paired form first, for these programs at least. Not run in
  pictures (it needs its own picture run: GPU particles, fire, decal trails, shadow-mask denoise).
- `pl-wat-both-1` withdrawn at 04:5x at the lead's request: its waiting run.ps1 was stopped. With UNORDERED_NOW_KB
  rejected, "both" could add nothing to aw-2, dec-1 and pf-1.
- **Not run (K4, optional):** the card run of the candidate-(a) test,
  `a_lane_read_in_a_loop_the_holders_half_has_left_on_the_card` (ignored; it runs group barriers in a loop one host
  wave has left, so run it alone or beside one of our own view-matched runs): `bash
  fault-sites\tools\k4\k4-cardtest.sh` through safe-build, while `pl-wat-dec-1` or `pl-wat-pf-1` is in the game.
  The lowering test (both loop forms lowered; refused with `VICTORY_LOOP_LATCH_LANES=1`) passes.

## K5 (2026-12-01, from 07:00)
- 08:05: `pl-wat-aw-2` withdrawn at the lead's word (its waiting run.ps1 stopped; requeue line in
  `k3-queued-runs.txt`). It was the warm check of the workaround (and of the darker yacht K3 saw in the cold aw-1); it
  matters only if `VICTORY_WATER_ALL_WRITE` is ever shipped, i.e. if `pl-wat-dec-1` and `pl-wat-pf-1` both fail.
- Still queued: `pl-wat-dec-1` (planes-10, fixed decoder, no water switch) and `pl-wat-pf-1` (planes-12, paired form,
  old decode). Reading as K4 wrote it: `python fault-sites\tools\k3\match.py pl-wat-base-1 <label> 2000 3300 1500`,
  then K3's shoreline crops.

## K6 (2026-12-01): `pl-wat-dec-1` read (16:45; it ran 13:13, read late: K6's watch was set on pl-alias-2)
- **Run (measured):** planes-10 (fixed BC7 reading), env identical to `pl-wat-base-1` (planes-8); complete, 15.6 fps
  (base 14.8), "left out hook" 0, no ERROR, no panic. The decoder check in its log: the VIcious reading differs from
  the decode used in **0 blocks** (base: 1,907,131), so the fixed reading was in effect. Warm from 3200 (base from 3750).
- **The dark tiles are still there** with the fixed decoder: grey/dark rectangles under the island waterlines in WARM
  frames 3600-3800 (3700: a dark band under the left island; 3750: grey blocks along the far island's waterline, seen
  at 2x, crop box 1000,500,1600,570). So the old BC7 reading is not their cause (measured, one run); `pl-wat-pf-1`
  (paired form) still decides between the wave-wide form and a cause both forms share.
- **No warm view pair with base exists:** the shoreline views K3 used are 2000-2650 in both runs, with 360-700
  pipelines being made (cold); base's warm frames (3750-6000) show the deck and the aerials from other camera places
  (re-aimed deck medians still 14.5 % > 40, not the same view). So BC7 texture changes against base cannot be measured
  in this pair. bands.py (PB) on warm deck frames: base 4200 / dec 4600 0.023 / 0.023 (top quarter), 0.016 / 0.018
  (whole); base 4400 / dec 4800 0.020 / 0.020, 0.014 / 0.015: no banding difference.
- **Standing state (lead, 16:50):** the dark tiles under the waterlines are NOT the decoder: with the fixed reading in
  effect (0 blocks differ from the VIcious reading) they are still there in warm frames. The decoder fix itself is
  merged on main (d90afc4 + ecd9aa0 as 7fe2bfc + 4b02ce6). The BC7 picture change could not be measured in this pair:
  the views both runs share are cold.
- **To read `pl-wat-pf-1` (planes-12, paired form for the two water programs, old decode `dict-second`, ALL_WRITE off;
  queue place 16 at 16:50, starts about 19:21, 600 s):** checks: `result.json` complete + fps, `grep -c "left out
  hook"` and ` ERROR ` / panic in `bench-pl-wat-pf-1\stderr.log`, `th\capwarm.py pl-wat-pf-1` (warm frames). The
  question: are the dark tiles under the island waterlines gone in its WARM frames of the same view as pl-wat-dec-1's
  3600-3800 (deck, man with arms crossed, palms, islands and a yacht behind)? The replay drifts: find that view by
  picture (`k6\sheet.py pl-wat-pf-1 3000 4400 out.png --every 50 --w 160 --cols 10`), not by number. Then one crop
  pair: `k6\crops.py pl-wat-dec-1 700,480,1900,600 3700,3750 out.png --cols 1` and the same box on pf-1's matching
  frames (2x: box 1000,500,1600,570 `--scale 2`). dec-1's tiles: 3700 a dark band under the left island, 3750 grey
  blocks along the far island's waterline. Yes (clean) = the wave-wide form is at fault and the paired form is the
  precise fix; no = a cause both forms share. bands.py: `python tools\pb\bands.py <pf frame> <dec frame>` on the
  matched pair (top quarter and `--all`).
