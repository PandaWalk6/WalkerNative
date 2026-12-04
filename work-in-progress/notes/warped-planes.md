# Warped planes and garbage skin (prison corridor): engineer K, 2026-11-30 evening

**Summary.** Two defects, two causes; one solved.

1. **Garbage skin: SOLVED (mechanism proven by a log line, fix gated: "Fix", "Gate").** The prison guard's tattooed
   forearms as coloured 4x4 blocks, violet/blue ("purple arms"), reddish noise, or a few coloured blocks at the
   elbow; prisoners' uniforms bleached white with red blotches. All are the title's **per-character baked
   decoration/skin textures**: the bake (`PS_BakeDecorations_*`, `PS_DecorationBlend_*`, `CS_DecorationCopy`,
   `CS_DecorationDilate`, `CS_Texture2DMipmap2_RGBA`, `CS_CompressBC1/BC3/BC7Mip0`) ends with the title's **copies
   of the compressed tiles into textures of its own** (128x128 to 1024x1024, BC1/BC3/BC7, every level), which it
   never fills from the processor. Under `VICTORY_THIN` our threads translate the title's lists several at a time
   and later than its calls: a list the title records *after* the bake's list can be translated *before* the
   bake's copy is, find the texture's slot due, and record an **upload of the texture's title memory** (whatever
   lay there before: other textures' blocks, a normal map, zeros). The texture is marked host-written only when the
   copy is translated, too late. Submitted after the bake's list, that upload ran **after the copy on the card** and
   replaced the baked texels for as long as the character stays loaded. Proving line (new): `an upload of title
   memory into a texture runs after a host copy into it ... (recorded before the copy, submitted after it)`, **52
   times in the unfixed `pl-diag-1`**, whose guard has coloured blocks over both forearms. Fix: branch `planes`
   **0b4bfa3**, `VICTORY_UPLOAD_AFTER_COPY` (default on; `=0` before). Gate: see "Gate".
2. **Warped planes: NOT solved.** Huge flat polygons with sharp edges, textured with the set's and characters'
   textures, lasting a frame or a few. They are **in every run**: behind the guard in the cell's doorway shot in
   15-35 % of captured frames (R's dense burst: 32 of 111), plus single frames at other shots (the owner saw them
   live in pl-fix-3; its captures show them in 7 of 23 doorway frames). Geometry, not the texture race (equally
   frequent with the skin fix), not ray tracing, not a dropped pipeline, not seen by the told/card checks (both
   sample). One measured pointer: they go with frames whose geometry was recorded ahead of our submission line.
   Leads, the diagnostics built for them and the runs still owed: "Planes: what is known".

## What the defects are (seen, not inferred)
- **Skin**: in bad runs the guard's forearms (the tattooed part; the upper arms are under the sleeves) are covered
  in multicoloured 4x4 blocks (BC blocks decoded from bytes that are not this texture's), or are flat violet-blue
  with shading (rt-on2 3450-4096, sub-ip-pic 6500-6960, tb2-1 6730/6960), or both in one run at different distances
  (tb2-1: blocks at 6450, red noise at 6500, violet at 6730/6960; ser-own 6450 violet hand, 6960 blocks and a red
  check). A run shows it for the whole scene: the texture is wrong from the character's load on. Milder: a handful
  of coloured blocks at the elbow (`pl-base-1` 6200). The same class on another character: a prisoner's orange
  uniform bleached white with red blotches, "LDC" print intact (bind-s2c-pic-off, bind-t4-on7, bind-t5-pic-w1,
  bind-t5-pic-bd, frames 5700-6960). Faces are not affected in these runs.
- **Planes**: the cell doorway, behind the guard: dark diagonal planes over the sunlit window of the room beyond,
  a red slab (the owner's screenshot; burst 5710, pl-off-1 5000, pl-diag-1 4650), white slivers, changing every 10
  frames with a static camera (`fault-sites\refresh-work-doorway-burst.png`). Single frames elsewhere: tb2-1 6450
  (brown mottled and striped planes over the door shot), rt-on2 3450 (a smear over the corridor end), sub-ip-pic0
  6450 and pl-fix-1 6650 (the same door shot: orange striped slabs, dark planes cutting the sunlit window),
  pl-fix-1 5800 (a blue-white band over the guard's close-up), pl-base-2 6850 (C block: a red-striped panel and
  slivers). Owner's screenshots: `user-reports\2026-11-30-1345-rt-on-corridor.webp`, `...-1400-shapes-behind-
  guard.png`.

## Census (skin)
Prison save, capture folders since 11-28 that show the guard's forearms close enough to judge (corridor, or the
doorway when "ahead") or the C-block prisoner; verdicts by eye from contact sheets and full-size crops
(`pl\sheet.py`, `pl\crops.py`). Threads = `VICTORY_THIN_THREADS` (every run `VICTORY_THIN=1`). Runs whose corridor
and C block were not captured (most 11-29 runs end at 4250-4950, several were captured in the dark) are left out.
Planes are counted separately (next section): they are in every run.

| run | time | build | thin threads | arms (guard's forearms) | frames judged | other character textures | hazard lines |
|---|---|---|---|---|---|---|---|
| seriess-5080-gameplay-beside-ab | 11-28 09:58 | candidate-5080-graphics-noback | 4 | ok | 5700, 5950 | - | - |
| seriess-5080-gameplay-fault-sites | 11-28 10:16 | candidate-5080-graphics-noback | 4 | ok | 5950 | - | - |
| seriess-5080-gameplay-pool-table-ab | 11-28 10:38 | candidate-5080-pool-table | 4 | ok | 5700 | - | - |
| seriess-5080-gameplay-wide-on-ab | 11-28 14:52 | candidate-5080-ledger | 4 | ok | 5950 | - | - |
| bind-s1-pic-prison | 11-29 17:53 | candidate-5080-bind | 6 | ok | 4750 | - | - |
| bind-s2c-pic-on-prison | 11-29 21:32 | candidate-5080-bind | 4 | **BAD** (coloured blocks) | 4750 | prisoner orange | - |
| bind-s2c-pic-off-prison | 11-29 23:01 | candidate-5080-bind | 4 | ok | 4750 | **prisoner's uniform bleached** (5700-6960) | - |
| r33-base1-prison | 11-29 23:08 | r33-engineer-f6 | 6 | ok | 4950 | - | - |
| r33-note1-prison | 11-29 23:14 | r33-engineer-f6 | 6 | ok | 4750 | - | - |
| r33-ab-note-prison | 11-29 23:36 | r33-engineer-f6 | 6 | **BAD** (coloured blocks) | 4950 | - | - |
| r34-t-off1-prison | 11-30 01:22 | r34-engineer-h3 | 6 | **BAD** (coloured blocks, both forearms) | 5950, 6200 | - | - |
| bind-t4-on7-prison | 11-30 02:44 | bind-t4-7 | 6 | n/a (corridor not captured) | - | **prisoner bleached** (5700-6560) | - |
| bind-t5-pic-w1-prison | 11-30 07:26 | bind-t5-1 | 6 | n/a | - | **prisoner bleached** (5700-6960) | - |
| ser-own-pic-prison | 11-30 09:08 | serial-4 | 6 | **BAD** (violet hand 6450, blocks + red check 6960) | 6450, 6730, 6960 | - | - |
| bind-t5-pic-bd-prison | 11-30 09:30 | bind-t5-3 | 6 | n/a | - | **prisoner bleached** (5700-6960) | - |
| sub-ip-pic-prison | 11-30 11:40 | submit-2 | 6 | **BAD** (violet) | 6500, 6730, 6960 | - | - |
| sub-ip-pic0-prison | 11-30 12:47 | submit-3 | 6 | ok? (6730 partly hidden) | 6730 | player's face missing (heads defect, old base) | - |
| ref-pp4-s-prison | 11-30 13:32 | refresh-4 | 6 | ok | 6960 | - | - |
| rt-off-prison | 11-30 13:21 | heads-4 | 6 | **BAD** (coloured blocks) | 6200 | - | - |
| rt-on-prison | 11-30 13:40 | heads-4 | 6 | ok | 3450-3850 | - | - |
| sub-pic4-off-prison | 11-30 13:48 | submit-4 | 6 | ok | 5950-6350 | - | - |
| rt-on2-prison | 11-30 14:06 | heads-4 | 6 | **BAD** (violet) | 3450-4096 | - | - |
| tb2-1-prison | 11-30 14:24 | heads-4 (THIN_BAKE=2) | 6 | **BAD** (blocks 6450, red 6500, violet 6730/6960) | 6450-6960 | - | - |
| sub-picref-prison | 11-30 14:40 | heads-3f | 6 | **BAD** (coloured blocks) | 6350 | - | - |
| tb2-2-prison | 11-30 15:02 | heads-4 (THIN_BAKE=2) | 6 | ok | 6450-6960 | - | - |
| pl-base-1 (mine) | 11-30 15:24 | planes-0 = heads-4 | 6 | mild: a few coloured blocks at the elbow | 6050-6650 | - | - |
| pl-base-2 (mine, TC+CC) | 11-30 15:49 | planes-0 = heads-4 | 6 | ok | 4650-4900 | - | - |
| pl-diag-1 (mine; names, chain ops, slots) | 11-30 16:16 | planes-1b (64ad399 + diagnostics) | 6 | **BAD** (coloured blocks, both forearms) | 5650-5900 | - | 52 (unfixed) |
| pl-off-1 (mine; fix off) | 11-30 16:51 | planes-2, `VICTORY_UPLOAD_AFTER_COPY=0` | 6 | ok | 6450-6850 | - | 64-127 (unfixed) |
| pl-off-2 (mine; fix off) | 11-30 17:24 | planes-2, `VICTORY_UPLOAD_AFTER_COPY=0` | 6 | **BAD** (coloured blocks, both forearms) | 6100-6300 | - | 64 (unfixed) |

Open world (`captures-*-mandy`/`-ow`): no texture garbage and no planes seen in sub-pic4-ow, bind-t5-pic-nd-mandy,
r34-tx-on1-mandy, bind-t4-on7-mandy, r34-ip-off-mandy (about 200 frames; one character mostly, few bakes).

## Correlation (skin; counts)
- **Other engineers' runs since 11-29 17:53 with a verdict: 13 bad of 21** (arms alone 9 of 18); with my five
  unfixed runs **16 of 26**; the heads-4 exe family (heads-4, planes-0/1b, planes-2 with the fix off): **6 of 10**.
  The 11-28 runs: 0 of 4 (one or two frames of the guard each).
- Not a build line: bad on candidate-5080-bind, r33-engineer-f6, r34-engineer-h3, serial-4, submit-2, heads-3f,
  heads-4, bind-t4-7, bind-t5-1/3, planes-0, planes-1b; clean runs on the same exes (heads-4: tb2-2, rt-on).
- Not `VICTORY_THIN_BAKE=2` (tb2-1 bad, tb2-2 clean), not ray tracing (rt-off and rt-on2 bad, rt-on clean), not the
  told/card checks (r33-ab-note bad with both, r33-base1 clean with both), not cold pipelines (tb2-1's first-drop
  lines name no bake program and fewer pipelines than the clean tb2-2; the bake chain is prepared at creation since
  64ad399).
- The unfixed runs that logged the race (pl-diag-1 52 lines, pl-off-1 64, pl-off-2 64) are bad in 2 of 3: the race
  happens in every run (dozens of times, mostly at the world's first character loads, title frames 1196-1540, and
  again as characters arrive), and only shows where an overwritten texture is on screen **and** its title memory
  held non-zero bytes (zeros = a decoration silently missing).

## Mechanism (skin)

### The title's bake, as the new chain listing shows it
`VICTORY_CHAIN_OPS=1` (`captures-pl-diag-1\chain-ops.txt`, 3.2 MB) lists every draw/dispatch of the set-up chain
and every copy into a block-compressed texture, with names. A character load is, per texture: `PS_BakeDecorations`
draws (decoration projection mesh) into the 2048x2048 5-target atlas, `CS_DecorationCopy` / `CS_DecorationDilate`
(and `CS_Texture2DMipmap2_RGBA` for the big ones), then per level `CS_Compress{BC1,BC3,BC7}Mip0` into a 32x32
R32G32B32A32_UINT (BC3/BC7) or R32G32_UINT (BC1) scratch texture and a **CopyTextureRegion of the scratch into the
character's texture** (`copy to <obj> 128x128 f78 ... from <scratch>`), one per level: 8 copies for a 128x128 BC3
decoration texture, 11 for a 1024x1024 one. E.g. title frame 1169: 56 BC3 and 16 BC1 copies; 1186: 33 into
1024x1024 BC3 and 10 into 512x512 BC3; 1248: BC7 into 128x128 f99. The bakes run at title frames 1081-1645 (the
world's characters) and again when characters arrive (2993, 3127, 3371, 5335, 6515, 6857 ...).

### What our layer does with that copy
`list.rs` `copy_texture_region`: the destination's host copy is zeroed first if no list used or staged it
(`VICTORY_COPY_OVER_TITLE`, round-n01 fix), the copy is recorded, and `texture::host_written(dst)` marks the texture:
from then on `texture::upload_from` never records an upload of its title memory (the shortcut "a texture the host
copied into keeps the host's contents"). The title's texture is also picked by index (a bindless slot), so the
texture pass (`draw.rs` `heap_textures`, run at a frame's first draw and before bake draws) uploads it from title
memory when its slot is due.

### The race
Under `VICTORY_THIN=1` the title's calls are written down and translated by 6 (here) threads, several lists at a
time (`list\thin.rs` header). The mark is set when the *copy* is translated, not at the title's call. A list the
title records after the bake's list (same or next frame) can be translated first: its texture pass finds the
texture's slot due, `host_wrote` is still false, and it records an upload of title memory. Submissions keep the
title's order (`queue::behind`), so that list is submitted **after** the bake's list: on the card the upload runs
after the copy and the texture holds title memory from then on. Nothing uploads a host-written texture again, so it
stays wrong for as long as the character is loaded: whole forearms in coloured blocks or violet (inferred: the
forearm decoration textures are among the 128x128 BC3 tiles in the lines, and a texture whose memory held another
texture's BC blocks decodes to blocks, one that held a normal map's to violet); where it held zeros, the
decoration is merely missing (invisible). `VICTORY_THIN_BAKE=2` translates the bake's *draws* at the call, but the
compress dispatches and the copies bind other pipelines and are written down again, so it does not cover this.

### The proving line
New in `planes` fed0b3d (diagnostics; in 0b4bfa3 for all builds): at the submission of a list that holds a host
copy into a texture, `copy_submitted` notes it; at the submission of a list that uploads title memory into a texture,
`upload_submitted` checks whether a list with a host copy into it was submitted before. Unfixed run `pl-diag-1`
(exe `planes-1b`, the 64ad399 baseline + diagnostics, baseline switches): **52 lines**
`an upload of title memory into a texture runs after a host copy into it: the copy's texels are overwritten
(recorded before the copy, submitted after it)`, e.g.
`resource=0x1fd9a4e0a80 width=128 height=128 format=78 recorded_frame=1196 copy_submitted_frame=1196
submitted_frame=1196`; 42 distinct textures; by kind (lines): 28 128x128 BC3, 4 128x128 BC1, 3 128x128 BC7,
7 1024x1024 BC3, 6 512x512 BC3, 3 256x256 BC1, 1 256x256 BC7; the upload was recorded in the copy's frame and
submitted in it (23) or the next (29).
That run's guard has coloured blocks over both forearms (5650-5900). Only BC textures appear: every one a bake
output.
Also logged: `the first host copy into a texture of the title's ... starts_as="zeros"` 49 times and
`starts_as="title memory"` (staged before, by a list translated out of order) 6 times; for these textures every
level is copied, so the start does not show.

## Fix (planes 0b4bfa3; switch `VICTORY_UPLOAD_AFTER_COPY`, default on, `=0` before)
The right data at the right time: the bake's copy is the texture's content on the console, and an upload recorded
before the copy reached our translation must not run after it on the card. The order that matters is the
submission order, known when the list is submitted:
- `texture::record_upload`: an upload of title memory is predicated (`SetPredication`, NOT_EQUAL_ZERO) on an 8-byte
  slot of the list's own upload memory (`HostList::upload_predicate`, slots in a 4 KiB chunk held until the list is
  reset; the slot design as HotScarlett 72568ab, after VIctory-NVIDIA 3f6ba01 "confetti faces"). At the list's
  submission (`defer_host` step) the slot is set to 1 if a list with a host copy into the texture was submitted
  before (`COPY_SUBMITTED`, set by the copy list's own submission step, cleared when the title releases the
  texture), else 0. An upload submitted before the copy still runs (the copy then writes over it, as the console
  order has it); one submitted after it is left out, and the texture keeps the baked texels.
- `texture::ahead::copied_into`: a host copy into a texture waits for an upload-ahead of it still on the copy queue
  (`VICTORY_UPLOAD_AHEAD=1`) to land first; same race on the other queue. (Not seen to matter: the bake's
  destinations are made level by level, which upload-ahead turns down; kept as the same rule.)
- Host lists carry no predication of the title's (its `SetPredication` is not recorded), so turning predication off
  after the copies changes nothing else. Cost: two `SetPredication` calls and one closure per texture upload (tens a
  second).
- Differences to the HotScarlett port on `picture-fixes` (b4d0869, `VICTORY_PRELUDE_RECHECK`, off, not in main):
  that one leaves an upload out when the texture was *recorded* as host-written by submission time; this one when
  the copy's list was *submitted* before (the exact condition for the upload landing after it), and it covers
  upload-ahead. Not merged with it; `VICTORY_PRELUDE_RECHECK` is not in this tree.
- Builds: diag `Finished diag profile [optimized + debuginfo] target(s) in 3m 22s` (warnings unchanged; none in a
  touched line). Installed `planes-2\` (= 0b4bfa3).

## Gate (skin)
One exe (`planes-2` = 0b4bfa3), baseline switches, prison save, captures every 50th frame 3400-7000 (73 frames),
the switch the only difference. Verdict by eye on full-size crops of the guard's forearms in the corridor (5650-
6900, wherever the run reached it) and the C-block prisoner. "Lines" = the run's `... host copy into it` lines and
their `left_out` field.

| run | switch | lines (left out) | guard's forearms | other |
|---|---|---|---|---|
| pl-fix-1 | on (default) | 64 (64) | **clean** (6100-6350) | no bleached uniforms |
| pl-fix-2 | on | 64 (64) | **clean** (6450-6650) | - |
| pl-fix-3 | on | 65 (65) | **clean** (6400-6650) | - |
| pl-fix-4 | on | 64 (64) | **clean** (6400-6700; the dark-shirt uniform variant) | - |
| pl-fix-5 | on | 64 (64) | **clean** (6150-6400) | - |
| pl-off-1 | `VICTORY_UPLOAD_AFTER_COPY=0` | 64 (0) | clean (6450-6850) | - |
| pl-off-2 | `=0` | 64 (0) | **BAD** (coloured blocks, both forearms, 6100-6300) | - |
| pl-diag-1 | (64ad399 + diagnostics: no fix) | 52 (-) | **BAD** (coloured blocks, 5650-5900) | - |

- **Fixed: 5 of 5 clean** (consecutive runs, each 6-7 minutes, the guard judged in 4-6 captures each). In every
  fixed run every upload that would have landed after the bake's copy was left out (left_out=true in all lines); the race itself is as frequent as in the unfixed runs (52-65 such uploads a run).
- Unfixed rate on this exe family (heads-4/planes-0/planes-1b/planes-2 with the fix off): rt-off bad, rt-on ok,
  rt-on2 bad, tb2-1 bad, tb2-2 ok, pl-base-1 bad (mild), pl-base-2 ok, pl-diag-1 bad, pl-off-1 ok, pl-off-2 bad:
  **6 of 10**; other engineers' runs since 11-29 17:53: 13 of 21; with my unfixed runs 16 of 26.
- **Luck bound**: with the unfixed rate taken as 0.5 (lower than measured), 5 clean fixed runs by luck =
  0.5^5 = **3.1 %** (with the measured 0.6: 1.0 %). Fisher exact, fixed 0/5 against unfixed 6/10: 210/5005 = **4.2 %**. Both
  under 5 %.
- Not measured: frame time (a predicate per texture upload: two `SetPredication` calls and one submission-time
  step; uploads run tens a second); Series X; the open world with the fix.

## Planes: what is known (open)
- **They are in every run, in the doorway shot, and frequent.** In the cell's doorway shot (the guard standing in
  the door, a static camera; frames ~3600-6400 depending on the run) dark diagonal planes cut the sunlit window of
  the room behind him, a red slab appears low left (the owner's "red block"), white slivers, changing from one
  captured frame to the next (`fault-sites\refresh-work-doorway-burst.png`). A metric on the door region (the window
  behind the guard is ~2400 orange pixels at 960x540 when clear; "shapes" = under 1800, or a red slab; it misses
  thin dark shapes, so it undercounts): **R's burst (every 10th frame) 32 of 111 doorway frames; my runs (every 50th)
  pl-fix-2 8/23, pl-fix-3 7/23, pl-fix-4 6/22, pl-fix-5 several (its doorway is lit differently; 5050, 5150,
  5700, 5900), pl-off-2 8/22, pl-diag-1 3/21, pl-off-1 3/18, pl-base-2 2/17,
  pl-base-1 2/7; sub-pic4-on 8/17, sub-pic4-off 3/5.** Elsewhere single frames, mostly the first capture of a new
  shot (tb2-1 6450, rt-on2 3450, sub-ip-pic0 6450, pl-base-2 6850, pl-fix-1 5800/6650, pl-fix-5 6750: a large dark
  triangle and black stripes over the player in the C-block entrance). The owner's live report on
  pl-fix-3 ("this run still has warped planes") matches its captures: 7 of its 23 doorway captures have them
  (5050, 5200, 5300, 5750, 5950, 6000, 6050); none in its corridor captures at thumbnail size. At every 50th frame
  a run shows 2-8; they last a frame or a few, so a viewer sees them far more often than the stills.
- **Independent of the skin defect**: as frequent with the skin fix on (pl-fix-2/3/4) as off (pl-off-2).
- **Geometry, not an image effect**: sharp straight edges that occlude what is behind them (the window light), and
  textures of the set (stairs, walls, the room behind) and of characters (orange uniforms). Not the temporal
  upscaler's history.
- **Not**: ray tracing (rt-off and rt-on2 both), a dropped pipeline (pl-fix-1's first-drop lines are all at title
  frames 1000-2100), the told check at 1 in 4 (`pl-base-2`: stale ranges 0 in all windows, planes at 6850) or the
  card check (THE BUG 0) - both sample, so they do not exclude stale bytes; nor the A/B of `VICTORY_POOL_PULL` (R's
  burst: both phases).
- **Why the frame listings could not name the draw (and the change that lets them)**: a listing held what was
  translated while that frame was being presented: 500-3000 of a frame's ~4700 draws, the rest in a neighbour's
  file. The coordinator's suggestion, a diff of a shape frame against its neighbours ten frames apart in R's burst,
  therefore compares partial lists. It shows one thing: **in 30 of 32 shape frames the main G-buffer draws
  (`mesh 3a087a87f2a2ad3c`) are absent from the frame's own listing, against 60 of 79 clean frames** (shape rate
  2/21 when they are in it, 30/90 when not): shapes go with frames whose geometry lists were translated before the
  previous present was processed, i.e. **the title recording a frame ahead of our submission line**. A pacing
  condition and a pointer (per-frame data shared between the frame being submitted and the one being recorded),
  not a cause. `planes` cbc1f00 adds `VICTORY_OPS_BY_RECORDING=1`: each thin recording carries the frame it was
  begun in and its listing goes there, so a burst's listings are whole and a draw can be named by presence.
- **Leads, in order**: (a) **per-frame data overwritten for the next frame before this frame's lists have taken it**
  (the pacing finding); (b) **tables read across a list's cut at a wait** (HotScarlett's `VICTORY_CUT_TABLES`): a
  table made before the cut keeps constant views in the earlier part's scratch (480-byte transform records among
  them); that part runs and is reset on its own, and its scratch is reused before the later part runs. Built
  (`planes` 5b8b19a: a submission-time check that warns when such a table's list was reset before the later part was
  submitted; the meter line "lists cut at waits per frame"; the switch, off). (c) the wc arena's untold pages (the
  told verify: 20-30 pages a frame written untold, regions 0x98b000000/0x973000000, in every run).
- **Not done (handed over)**: the A/B of `VICTORY_CUT_TABLES` over burst runs and the named-draw diff. Ready to run
  (exe `planes-4` = cbc1f00, installed): `pl\plburst.ps1`-style runs = the baseline switches + `VICTORY_OPS_BY_
  RECORDING=1` + `VICTORY_CAPTURE_FRAMES` every 10th frame 4000-6900, as `pl-cb-off-N` and `pl-cb-on-N`
  (`VICTORY_CUT_TABLES=1`), three each; count doorway frames with shapes (metric above) and read the "lists cut at
  waits per frame" line and the warning "a table made before a list's cut is read after it, and the part that made
  it was reset ..." (its count says whether lead (b) happens at all). Then diff whole listings of a shape frame and
  its clean neighbours by the draws with scissor/targets over the door (G-buffer `3a087a87f2a2ad3c`/`89069e131eabee03`
  and the ped/set mesh programs), and compare each draw's vertex/index/table addresses between the pair.

## Earlier conclusions this overturns or narrows
- **`VICTORY_THIN_BAKE=2` ("wrong colours baked into clothes or faces")** covers the bake's *draws* only (it is chosen
  at the bind of a bake pipeline); the compress dispatches and the copies of the compressed tiles bind other
  pipelines and are written down and translated later again, so the race on the bake's *output* stays (tb2-1 bad,
  tb2-2 clean, both with it). It is not wrong, just not this.
- **`draw.rs`'s bake notes** (BAKE_EXACT, flush_for_bake, synchronous bake uploads) protect the bake's *inputs*
  (source textures picked by index). This defect is on the bake's *output*; the inputs were right (the decoration
  shapes are where they belong, only the texels are another texture's).
- **picture-fixes #5a (`VICTORY_PRELUDE_RECHECK`, HotScarlett "confetti faces")** was ported off, on its branch only,
  untested on a device ("none (needs a device)"). This finding shows the class is live in main and visible every
  other run; the fix here keys on the submission order of the copy and covers upload-ahead.
- **"Intermittent like the heads"**: the variable is not pipeline creation (the heads' cause) but the order in which
  our translation threads reach the bake's list and a later list: scheduling noise, every run. It is not tied to
  cold caches, exe age, ray tracing or the told/card checks (told paths off not tried).
- **The owner's "not new"**: his screenshots are of our bench runs (named after rt-on / rt-on2, taken during them),
  which all run `VICTORY_THIN=1` (`run.ps1`'s base environment). The class itself is old: HotScarlett and
  VIctory-NVIDIA met it as "confetti faces"; the 11-28 bench runs were 0 of 4, but they show the guard in 1-2 frames
  each.

## The user's launchers
- `Play-5080-candidate.cmd` (round-22 release, `target\ship\release`) calls `play-3070.ps1` **without `-Fast`**, so
  `VICTORY_THIN` stays unset (`play-3070.ps1:186-188` sets it only in fast mode): lists are translated at the title's
  calls, and the out-of-order translation that makes this race frequent is absent. The same hazard remains possible
  when the title's own recording threads record a list before the bake's copy call and submit it after the bake's
  list (the HotScarlett case); that source has the same `upload_from` shortcut and no predicate
  (`E:\crash\victory-scarlett-5080\crates\victory-gpu\src\texture.rs:784`, scarlett-fox 74e7621). Not run, so whether
  a player meets it there is not known from data. Porting the fix = `texture::record_upload`'s predicate,
  `upload_submitted` / `copy_submitted`, `HostList::upload_predicate` + the `predicates` field of `Deferred`, the copy
  path's `copy_submitted` step and `ahead::copied_into` (planes 0b4bfa3). Not done: not my tree.

## Not known / not done
- **Planes: cause not found**; no fix, no gate; the CUT_TABLES A/B and the whole-listing diff are not run (see the
  end of "Planes: what is known" for how).
- The direct link "this hazard line is the guard's forearm texture" is not made: the partial listings never caught
  the guard's skin/decal draws in the corridor frames (`VICTORY_LIST_SLOTS=name:peddecal,name:pedtextured` in
  pl-off-2 listed none of the overwritten textures' memory). The causal evidence is the switch A/B on one exe plus
  the mechanism line; `VICTORY_OPS_BY_RECORDING=1` with `VICTORY_LIST_SLOTS=name:peddecal` would close it.
- Frame time not measured (two `SetPredication` calls and one submission-time step per texture upload).
- Series X and the open world not run with the fix (open world: no character-texture garbage seen in ~200 frames).
- The 6 "first copy starts as title memory" textures a run: harmless for the bake (every level is copied), but a
  texture the title fills partly by the processor and partly by copies would keep title memory where the copies do
  not reach (`VICTORY_COPY_OVER_TITLE`); not looked into.
- Note for viewers of the gate: the guard's uniform has two variants (pale shirt; dark green shirt, e.g. sub-ip-pic
  and pl-fix-4); a game variation, seen with and without the fix.

## Files and tools
- Branch `planes` (worktree `candidate-5080-planes`, local, not pushed): fed0b3d diagnostics, **0b4bfa3 the fix**,
  5b8b19a cut-table check + `VICTORY_CUT_TABLES` (off), cbc1f00 `VICTORY_OPS_BY_RECORDING` (diagnostics). Builds
  (diag profile, each in its own folder): `planes-0` (= heads-4 = main 64ad399), `planes-1` (names + chain ops),
  `planes-1b` (+ `name:` slots, upload-over-copy and first-copy lines), `planes-2` (0b4bfa3), `planes-3`
  (5b8b19a), `planes-4` (cbc1f00).
- Runs (labels `pl-*`): bench/captures folders in `E:\crash\victory-scarlett-5080-runs`.
- Scratchpad tools (session, not kept): `pl\sheet.py` (contact sheets), `pl\crops.py`, `pl\census.py`,
  `pl\door3.py` (the doorway metric), `pl\ops.py` (frame-listing parser), `pl\diag.py` (first-copy / hazard /
  chain-ops summary), `pl\plrun.ps1` / `pl\plburst.ps1` (baseline switches + dense captures), `pl\quiet.ps1`
  (compile holding the bench mutex, R's protocol; my later compiles ran while my own picture run held the slot).

## K2 (2026-11-30, 18:00-21:40): lead (b) ruled out; the planes need our thin translation; the draw is not named yet

**Summary.** Measured, on exe `planes-4` (cbc1f00), prison save, a capture every 10th frame:
- Planes run at **25 %** of doorway frames with the baseline switches (21 of 83).
- **With `VICTORY_CUT_TABLES=1` they are just as frequent (27 of 110).** In that run no table is read across a cut,
  so **lead (b) is ruled out**.
- **With `VICTORY_THIN=0` (translation at the title's call): 0 of 70 doorway frames.**
- With whole frame listings every 10th frame they are also gone: 0 of 76. That listing changes nothing in the data
  path; it slows the translation threads, which take one lock per listed operation.

So the planes need our thin translation (lists translated later than the title's call, several at a time), or
something that comes with its speed: both runs without planes were also slower (12 and 17.6 frames a second against
22-24).

Not known yet: the draw that makes a plane, and the input it reads wrong. Two runs are prepared and queued for that:
`pl-dump-2` names the draw and compares its inputs on the card with title memory; `pl-stv-1` tests lead (a). Both
were queued again at 21:38 under the turn-taking script. How to read them: "Reading pl-dump-2 and pl-stv-1" below.

### The doorway metric (door4)
- **Span.** The doorway shot moves with the frame rate and from run to run. I took each run's span by eye from a
  sheet of door crops (box 520,170,625,385 at 960x540).
- **Shape frame.** Inside the span, a frame counts when any of these holds:
  - the orange of the window behind the guard (r>200, g>120) is below 75 % of the span's median;
  - a red slab covers more than 150 px;
  - 1,000 px or more differ by more than 150 from the span's median crop.
- **Calibration.** R's `ref-burst5-s-prison` 5200-6230 scores 32 of 104, the same frames as R's by-eye list (K's
  door3: 32 of 111).
- **Limit.** Like K's metric it misses small slivers. Seen by eye in pl-cb-off-1: a red patch on the floor at 4930,
  a light band at 4970.

### Runs (measured)
| run | switches beyond the baseline | fps | doorway span | shape frames | cut-table hazard (K's warning) |
|---|---|---|---|---|---|
| pl-cb-off-1 | `VICTORY_OPS_BY_RECORDING=1` (whole listings every 10th) | 17.6 | 4870-5620 | **0 / 76** (2 slivers by eye) | 2-4 a frame |
| pl-cb-off-2 | none (old partial listings) | 22.2 | 4000-4810 | **21 / 83 (25.3 %)** | 0.3-8.5 a frame |
| pl-cb-on-2 | `VICTORY_CUT_TABLES=1` | 24.05 | 4910-6000 | **27 / 110 (24.5 %)** | 0 (no table read across a cut; up to 35 a frame let go) |
| pl-tt1-1 | `VICTORY_THIN_THREADS=1` | 8.95 | 3500-3580 (the shot fell mostly before the captures) | 0 / 9 | not judged (too few frames) |
| pl-thin0-1 | `VICTORY_THIN=0` | 12.05 | 3860-4540 | **0 / 70** | - |

- **Tests** (Fisher exact, one-sided; the two light baseline runs pooled: 48 of 193):
  - THIN=0, 0 of 70 against 48 of 193: p = 6e-8;
  - whole listings, 0 of 76 against 48 of 193: p = 2e-8;
  - CUT_TABLES on against off (two-sided): p = 1.0.
- **The planes are not confined to the room behind the door.**
  - pl-cb-on-2 4660-4750: a large dark (once pink) wedge stands in the middle of the cell, in front of the closed
    door, in 7 of 10 captures.
  - K's pl-fix-5 6750 and tb2-1 6450: giant triangles across the screen.
  - Zoomed doorway frames (pl-cb-off-2 4070, 4430, 4580) show rigid geometry at wrong places and angles: a staircase
    with steps and stringer, beams, a flat pale wall filling the doorway at 4260.
  - Inferred from the pictures: whole meshes drawn with wrong transforms, not texture garbage and not exploded skin.
- **K's pacing pointer does not replicate** (measured, same method, old partial listings). Shape frames whose own
  listing lacks the main G-buffer draws (`3a087a87f2a2ad3c`), against clean frames that lack them:
  - pl-cb-off-2: 16 of 21 against 54 of 61;
  - pl-cb-on-2: 24 of 27 against 70 of 83.
- **Joined submissions** ("RUN n parts of submissions in one"): no difference. The mean largest join is 2.8 parts in
  shape frames and 2.8-2.9 in clean frames.
- **Unresolved views do not occur.** Plane frames' listings hold 0 "no view" entries among 6,507 G-buffer-pass draws
  (13,300+ with the clean frames). A view of a resource the title released between its call and our translation
  therefore does not show there. The check is partial, as the listings are.

### Lead (b): ruled out (measured)
- **The hazard is real.** K's check warns 2-8 times a frame. Later parts of cut lists read tables made before the cut
  every frame, in 13 programs:
  - lighting and tiling passes (`CS_Tiling_Generate_Opaque`, `CS_RayBudgeting_*`, `CS_MaterialTiles`,
    `CS_ClearShadowMask`, …);
  - `CS_BatchCullMeshlets`, whose table holds no constant view (so the scratch hazard does not apply to it); its
    warnings begin with the cell shot (4074) and end after it (5760).
- **But it does not make the planes.** With `VICTORY_CUT_TABLES=1` no table is read across a cut, and the planes stay
  (27/110 against 21/83).
- **Open.** The lighting passes' constant views in reused scratch may justify the switch on its own. Not measured:
  there are no planes or light defects to judge it by.

### The thin translation path, read for what can be resolved out of order (code: `list\thin.rs`, `draw.rs`)
- **Copied at the title's call, into the word stream:**
  - root constants and root view addresses;
  - table handles (the address, not the slots);
  - index and vertex buffer views;
  - render-target and depth records (`record()`);
  - viewports, scissors, heaps, barriers, copy locations, indirect argument addresses;
  - upload blocks (their memory is ours and is kept).
- **Resolved when our thread translates** (later, and out of order across lists):
  - **T1, table slots:** the descriptor slots a table handle points at (`descriptor::view(table + 32k)`). Per-draw
    tables are fresh pool-C allocations that the binder fills and binds at once (ghidra Q2). Prebuilt object tables
    are rewritten only when the object changes.
  - **T2, bindless texture slots** (`heap_textures`); textures only.
  - **T3, the view table.** Each entry is immutable: constant and placed views carry address and size in their words,
    and other views are interned by value with a generation. A released resource makes its views stale, and the slot
    becomes null.
  - **T4, host copies by address** (`shadow::find`), and placed textures by address and shape
    (`resource::texture_at_made`).
- **Read at our submission, later still:** every data byte the draw reads:
  - refreshes of buffers;
  - fills of constant views into scratch, the 480-byte transform records in pool C among them;
  - told takes;
  - indirect arguments, and the clamp on the card.
- **What the title rewrites per frame among these:**
  - pool-C per-draw tables and transform records: new allocations each draw, pages recycled after their fence;
  - E/D ring data, for instance the window-emissive instance data and arguments at the start of E, which move every
    frame;
  - the 0x98b wc arena (64-byte entries copied whole under a mutex, told at the unlock), where the G-buffer draws bind
    `s1+56` and their root `u8`;
  - GPU-written cull outputs: arguments and meshlet lists in the wc arena and E.

### Candidates still alive, and the run that confirms or kills each
1. **C1, lead (a) proper.** The title reuses a pool block (transform record, table) of a submitted list before our
   late submission reads it.
   - Where it could happen: captured frames drain the line at their present (`queue::present`, `before_sync`), so in
     them N+1 cannot overwrite N, yet the planes show in captured frames at 25 %. If C1 holds, the reuse is therefore
     within a frame or across queues (inferred): a gated part (a list cut at a wait) submitted late, after a fence on
     another queue let the title recycle the page.
   - **Run `pl-stv-1`** (planes-4, `VICTORY_LEDGER_SUBMIT_TELL=verify`). Its line `submit tell ... VERIFY ... REWRITTEN
     SINCE THEIR LIST'S SUBMISSION (0 is the goal)` counts exactly this.
   - Verdict: confirmed if that count is clearly above 0 in the doorway frames; killed at about 0. Verify mode feeds
     the copies by the hold, so the run's plane rate is a lever too.
2. **C2.** A draw's CPU-written input is not on the card when the draw runs: a refresh missed it or came late (untold
   wc pages, lead (c); E bottom-part data; a refresh-once skip).
   - **Run `pl-dump-2`** (planes-7; `VICTORY_DRAW_DUMP=TransformD_8f670aab,TransformD_c5fd36bb,DistantWindowEmissives`,
     `VICTORY_DRAW_DUMP_CAPTURED=1`).
   - What it records: for every indirect draw of those programs in a captured frame, the arguments and every table
     buffer range of 256 KiB or less are copied at the draw's place in the list; title memory of the same ranges is
     taken at the submission, after the refreshes.
   - Output in `captures-pl-dump-2\draw-dumps.txt`:
     - a `summary op_frame=N ... dumps= ranges= differing=` line per host list;
     - a full line for every dump with a differing range: program, label `xxxx:sS+O`, address, bytes, and the first
       differing words, card against title.
   - Verdict: confirmed if the plane frames (door4 on its span, matched by `op_frame`) carry differing CPU-written
     ranges that clean frames do not. That names the draw (`pipe=`) and the input (label, address). Killed if the
     differing counts are the same in plane and clean frames.
3. **C3.** A GPU-written input (cull arguments, meshlet or instance lists) is wrong at the draw, because a send
   clobbered it or the draw read it before it was written.
   - Same run: the arguments' words, card and title, are on every full line.
   - Not done: with `VICTORY_DRAW_DUMP_ALL=1` they would be on every dump; left off to keep the run light.
4. **Lower priority:**
   - **C4, descriptor slots written after our read.** `VICTORY_DESC_LATE_CHECK=1` is in planes-5..7 but not run; its
     prior is low per ghidra Q2.
   - **C5, the window-emissive pass.** Its arguments' address (E+0x13320 in that run) moved in 7 of 11 shape frames
     against 4 of 21 clean ones (pl-cb-off-2). The THIN=0 run moves it in most frames with no planes, so the move is
     not a cause by itself. pl-dump-2 includes the pass.

### Not run, cancelled, or left (state at hand-back)
- **Cancelled at the owner's request** (after the THIN=0 result they could no longer change the next step):
  - `pl-rc0-1` (`VICTORY_RELAY_COPY=0`), `pl-fc1-1` (`VICTORY_FETCH_CHECK=1`), `pl-upc-1` (`VICTORY_UPCOPY_CHECK=1`),
    `pl-nu0-1` (`VICTORY_NATIVE_UPLOADS=0`);
  - `pl-skipwin-1` (window emissives left out, for naming only);
  - `pl-dump-1` (a window-only dump on planes-6);
  - `pl-rov-1` (`VICTORY_REFRESH_ONCE=verify`), replaced by pl-stv-1, since pl-dump-2 already shows a refresh-once
    miss as a differing range.
  - Their questions stay answerable if pl-dump-2 and pl-stv-1 leave C1-C3 open. After C1-C3, the next candidate is
    torn fetches on the relay's copy queue (`host\torn.rs` describes the hazard; its switch is off by default).
- **Not done:**
  - the named-draw diff with whole listings, because whole listing suppresses the planes;
  - the every-frame bursts;
  - a fix and a gate;
  - an open-world regression check;
  - frame time.
- **The fps confound is open.** This tree has no frame-rate limiter, so THIN=1 at 12 fps could not be run. The
  THIN_THREADS=1 run (9 fps) missed the doorway shot. Running THIN_THREADS=1 again with captures from frame 1500 would
  show whether translation order (one thread) or speed matters.

### Code (branch `planes`, worktree candidate-5080-planes, local, not pushed)
- **becf3bd**: diagnostics, all off. Built as `planes-5` (before the merge).
  - `VICTORY_OPS_FRAMES=<list>`: only these captured frames are listed.
  - `VICTORY_CUT_TABLES_VERIFY=1`: the constant views of tables read across a cut, compared with title memory at the
    later part's submission.
  - `VICTORY_DESC_LATE_CHECK=1`: a table's title slots at the list's submission, against our read.
- **0fdec7c**: merge of main d80c261 (window caption "Panda"), as the coordinator asked.
- **0219fa5**: `VICTORY_DRAW_DUMP=<hashes>`. Built as `planes-6`.
- **b1c1678**: `VICTORY_DRAW_DUMP` by program name, `VICTORY_DRAW_DUMP_CAPTURED=1`, one buffer per list, lean output.
  Built as `planes-7`.
- **Builds:** diag `Finished diag profile [optimized + debuginfo]` in 1m 22s, 2m 58s and 3m 07s; warnings unchanged,
  none in a touched line. Compiles ran in the quiet slot or during non-timing integration check runs (int-chk).
### Reading pl-dump-2 and pl-stv-1 (for whoever finds them finished)
Both runs were queued again at 21:38, with the same arguments, under the turn-taking script. Arguments:
- the baseline switches;
- `VICTORY_CAPTURE_FRAMES` = every 10th frame from 3500 to 6900;
- no whole listings;
- 420 s;
- `-Saves bench-saves`.

| run | build | extra switches |
|---|---|---|
| `pl-dump-2` | planes-7 | `VICTORY_DRAW_DUMP=TransformD_8f670aab,TransformD_c5fd36bb,DistantWindowEmissives;VICTORY_DRAW_DUMP_CAPTURED=1` |
| `pl-stv-1` | planes-4 | `VICTORY_LEDGER_SUBMIT_TELL=verify` |

Reader: `fault-sites\tools\k2read.py`. It holds the door4 metric and both readers; run it from that folder. The span
moves from run to run: read it off the sheet first.

```
python k2read.py sheet pl-dump-2 3500 6900 pl-dump-2-door.png   # door crops: note the first and last frame of the guard in the open door
python k2read.py door  pl-dump-2 <lo> <hi>                      # shape frames in the span (the plane rate of the run)
python k2read.py dump  pl-dump-2 <lo> <hi>                      # C2 / C3
python k2read.py sheet pl-stv-1 3500 6900 pl-stv-1-door.png
python k2read.py door  pl-stv-1 <lo> <hi>
python k2read.py stv   pl-stv-1 <lo> <hi>                       # C1
```

**C1 (lead a): `stv`.**
- What it prints: every meter window's `REWRITTEN SINCE THEIR LIST'S SUBMISSION` count (pool blocks rewritten
  between the title's submit call and our refresh), with its first samples. Windows that fall in the doorway shot
  (by the captures' file times) are marked `DOOR`.
- **Confirmed** if the DOOR windows read clearly above 0 (0.5 a frame or more): the sample addresses are then the
  pool blocks (transform records, tables) read too late.
- **Killed** below 0.05 a frame.
- The `door` line of the same run says whether verify mode (copies fed by the hold) also moved the plane rate. The
  baseline is 25 %.

**C2: `dump`.** It prints three things:
- for shape and for clean frames: the number of differing table ranges per frame (card at the draw against title
  memory after the submission's refreshes), and how many frames have any;
- each (program, table range `shader:sSlot+offset`) that differs, with the share of shape frames and of clean
  frames that have it;
- the `pipe=` and the address, which are on the full lines of `captures-pl-dump-2\draw-dumps.txt`.

Verdicts:
- **Confirmed** if one (program, range) differs in at least half of the shape frames and in at most 1 in 10 clean
  frames. That names the draw and the input, and the full line shows which words.
- **Killed** if shape and clean frames have the same differing rate and no range separates them.

**C3: `dump`, its last block.**
- What it prints: argument words (card) that appear only in shape frames, per program.
- **Confirmed** if a program's argument words in shape frames (instance or index counts, start offsets) take values
  that clean frames never show.
- **Killed** if they are all among the clean frames' values.
- Limit: only dumps with a differing range carry their arguments, unless the run is repeated with
  `VICTORY_DRAW_DUMP_ALL=1`.

**If all three are killed:** the next runs are the cancelled ones, in this order:
1. `VICTORY_FETCH_CHECK=1` (torn fetches on the relay's copy queue, `host\torn.rs`);
2. `VICTORY_RELAY_COPY=0`;
3. `VICTORY_THIN_THREADS=1` with captures from frame 1500 (translation order against speed).

- **Tools** (session scratchpad `k2\`, not kept; `fault-sites\tools\k2read.py` is kept):
  - `door4.py` (the metric), `doorsheet.py` (sheet of door crops);
  - `ops2.py`, `gdiff.py`, `cmp3.py`, `orphan.py` (listing parsers and diffs);
  - `winargs.py`, `wincorr.py` (window-emissive arguments);
  - `kburst.ps1` (baseline switches + captures; `-Base no` for partial listings);
  - `build.sh`, `quiet.ps1`.

## K3 (2026-11-30, from 22:56): state at the 23:08 reboot
- **Nothing run, built or committed yet** (`candidate-5080-planes` clean at b1c1678). Part 1 (BCPack) came first;
  see `fault-sites\bcpack-fix.md`.
- **Queue at the reboot** (all plane runs were still waiting; none had started): `lead-ro0-1` (planes-4,
  `VICTORY_REFRESH_ONCE=0`, moved up by the owner, captures 4000-6900), `pl-dump-2` (planes-7), `pl-stv-1`
  (planes-4), `pl-relay1-1` (planes-4). Their exact command lines, verbatim from the waiting run.ps1 processes:
  `fault-sites\k3-requeue-before-reboot.txt`. Re-queue them from that file (PowerShell tool, NO_COLOR=1, the switch
  list quoted). `pl-ro0-1` no longer exists (replaced by `lead-ro0-1`).
- **Planned, not started:** the speed/order split (`VICTORY_THIN=1` paced to ~12 fps with
  `VICTORY_FRAME_INTERVAL_MS`), and the reading of the four runs above with `k2read.py`.
- **After the reboot (23:16):** the lead read `lead-ro0-1` (`VICTORY_REFRESH_ONCE=0`, planes-4, ran almost to its end
  before the reboot): doorway span 4740-5770, **28 of 104 frames with shapes (26.9 %)**, the same as the baseline
  (21/83, 27/110); the owner saw them live. **REFRESH_ONCE is ruled out** (not requeued). In that run shapes also
  stand in front of the closed door at frames 4510-4590 (`captures-lead-ro0-1`).
- 23:21: `pl-dump-2` requeued (same arguments, planes-7). The others follow one at a time.
- 00:00: the queue is the natives' until about 03:50 (my four water runs for the owner moved up by the lead, then
  `pl-dump-2`). The plane runs still owed, in order of value, one at a time: `pl-dump-2` (waiting, planes-7), then the
  paced run, `pl-stv-1`, `pl-relay1-1` (command lines: `fault-sites\k3-requeue-before-reboot.txt`; the paced run:
  `fault-sites\tools\k3\k3run.ps1 -Label pl-pace-1 -Seconds 600 -Extra "VICTORY_FRAME_INTERVAL_MS=83;VICTORY_BCPACK_CHECK=1000000@3000" -From 3500 -To 6900 -Step 10 -Build planes-8 -Saves bench-saves`).
- What the paced run tells (planned reading): `VICTORY_FRAME_INTERVAL_MS=83` holds the title at the flip until the
  tick, so our threads finish translating and submitting a frame before the title records the next one. Planes at
  the baseline rate there: neither the frame rate nor the title recording ahead of our submission is the cause (order
  within a frame is). Planes gone: the title running ahead of our late translation is needed (lead (a)/C1, or per-frame
  data reused across frames), and `pl-stv-1` says which buffer.

### K3 hand-over (planes): what is done, what waits
- **Measured tonight:** `lead-ro0-1` (REFRESH_ONCE=0) 28/104 = 26.9 %, the baseline rate: **REFRESH_ONCE killed**
  (the lead's reading). Nothing else on the planes ran: the night's slots went to the native engineers and, moved up
  by the lead, to the owner's water question and the BCPack decoder (both found real faults: `water-shoreline.md`,
  `bcpack-fix.md`).
- **Verdicts so far:** C1 (pool block reused before our late submission) open; C2/C3 (CPU-/GPU-written input wrong at
  the draw) open; relay stage 2 (address-only waits, aliases) open; REFRESH_ONCE killed; CUT_TABLES killed (K2);
  speed against order open.
- **Waiting / to queue, in order of value** (each answers a candidate; read with `fault-sites\tools\k2read.py` as
  K2's section says: `sheet` for the doorway span, `door` for the rate, `dump`, `stv`):
  1. `pl-dump-2` (queued, planes-7): names the draw and its input (C2/C3).
  2. `pl-pace-1` (paced, speed against order): **queued 02:20** behind `pl-dump-2`, planes-4 (the build of K2's
     baselines), baseline + `VICTORY_THIN=1;VICTORY_FRAME_INTERVAL_MS=83`, captures every 10th frame 3500-6900, 600 s
     (`fault-sites\tools\k3\k3run.ps1`). Read: `python k2read.py sheet pl-pace-1 3500 6900 out.png`, then
     `door pl-pace-1 <lo> <hi>`; check the fps in `bench-pl-pace-1\result.json` (~12). Planes at ~25 %: speed is not
     the cause; gone: the title running ahead of our translation is needed.
  3. `pl-stv-1` and 4. `pl-relay1-1`: command lines in `fault-sites\k3-requeue-before-reboot.txt` (planes-4).
- **Note for every planes run from now on:** planes-4/7 decode BC7 textures with the old (wrong) dictionary reading;
  textures differ from planes-10's. The plane metric looks at geometry, so the rate should not move, but compare
  runs of one build only.

## K4 (2026-12-01, from 02:21)
- **Queued** (planes-4, K2's exact switch lists from `k3-requeue-before-reboot.txt`): `pl-stv-1` (C1,
  `VICTORY_LEDGER_SUBMIT_TELL=verify`) and `pl-relay1-1` (`VICTORY_RELAY=1`). The lead moved `pl-relay1-1` up
  (about 04:00). K3's `pl-dump-2` (planes-7) and `pl-pace-1` (planes-4) are still waiting behind the natives.
- **Why relay first** (inferred): the title gives the same physical pages more than one address (pool view and
  tiled heap: `xmem::map_alias`, `CopyPageMappingsBatchX`; the GPU-view class of R3's census). RELAY=2 waits for
  in-flight writes by address. R3 has since **measured** the lag from the other side (`sections-card-memory.md`
  §4.2, `r3-v-s-prison`): about 28 pages a frame are brought up to date for one alias while another alias's write
  over the same physical page, which changes bytes, is still in the air (writers: the skinning output 0xa76460000,
  then 0xaa5170000 / 0xaa42b0000; readers among others 0xa9db40000 and 0xaa04f0000). Reading plan, as one experiment
  with R3's `r3-on1-s-prison` (one card memory per physical page): plane frames (door4) on warm frames against the same
  capture frames of planes-4 baselines (`pl-cb-off-2` 21/83, `pl-cb-on-2` 27/110, `lead-ro0-1` 28/104). A second run
  must confirm before any conclusion (an alias-aware written-range check as a switch, A/B'd in one run).
- **Another candidate seen in the code (not measured):** `queue.rs` `copy_page_mappings` applies the title's
  `CopyPageMappingsBatchX` at the title's call ("Done at once: every earlier submission has run"). With `THIN=1` the
  lists the title submitted before that call are translated and their copies refreshed later, so they could read
  the new mapping. R3's census counts "mapping changes under members" 0 for the GPU-view class, so this would
  concern only the tiled heap the title streams into (textures, maybe streamed mesh data). A count at
  `copy_page_mappings` of title-submitted lists not yet refreshed that bind the remapped range would settle it. Not
  built.

### K4: `pl-relay1-1` read (04:20)
- **Measured:** planes-4, `VICTORY_RELAY=1`, warm, complete, 20.95 fps. Doorway span 4520-5570 (from the sheet,
  `scratchpad k4\relay1-door.png`): **31 of 106 frames with planes (29.2 %)**: 4520 4590 4650 4670 4710 4790 4820
  4840 4890 4910 4920 4940 4980 5020 5040 5060 5080 5100 5110 5180 5190 5250 5330 5340 5350 5480 5510 5520 5530 5540
  5560. Baselines on the same build and capture step: pl-cb-off-2 21/83, pl-cb-on-2 27/110, lead-ro0-1 28/104. By
  eye there are also red slabs in front of the closed door at 4320, 4330, 4350, 4380.
- **Verdict:** relay stage 2's narrower wait (only the flights that declared the address read) is **killed**.
- **What this run does not test (code read, `host.rs` `late_blocked` / `blocked_by`):** both stages wait only when
  the reader's address matches the declared writes (`line.written`). A reader through another alias of the same
  physical page (R3's measured lag class, `sections-card-memory.md` §4.2) waits in neither stage. The alias lag
  is therefore still open; R3's mode 1 (`VICTORY_SECTION_CARD=1`) is the run that removes it.
- **`r3-on1-s-prison` (R3, sections-7, mode 1, every 50th frame):** 0 of 10 doorway frames (span 3950-4350; that
  run ran about 1,700 frames ahead of the replay), against 4 of 18 in its reference `int-pic-full-s-prison`
  (5450-6500: 5850 5900 6250 6400). One-sided Fisher: p = 0.17 (0.08 against the pooled planes-4 rate). Consistent
  with a fix, not evidence. Next: R3's replay-aligned `r3-pic8-s-prison` (int-pic-full's frames), counted the same
  way. If it drops clearly, the confirming A/B is R3's alias-aware wait (settle the writer's flight before the
  reader's take, keyed on the physical page as `sections::refreshing` finds it) as a switch.
- **Alias-aware wait built (04:40), commit 6991027, `VICTORY_RELAY_ALIAS=1` (off by default), build planes-13.**
  R3's lag is a *refresh* of a host copy (`Step::Refresh` → `Shadow::update`), which `blocked_by` does not cover. The
  refreshes are gated by `stale_under_flights` / `FlightRefreshes`, which looks only at the copy's own pending
  writes (code read). With the switch, `FlightRefreshes` keeps every refreshed span. For each page that the title
  shows at another address (`inplace::shown_elsewhere`), the copies there (`shadow::copies_over`) with writes pending
  over the page join the spans `settle_stale` waits for. Counted every 5 s: `relay alias waits
  (VICTORY_RELAY_ALIAS=1)` (refresh checks held a frame, pages a frame, top reader/writer pairs, to compare with
  `sections-lag-pairs.txt`). Not covered: a write and a read of the same page in one submission (R3's
  same-submission class, mode 1 only).
- **Queued `pl-alias-1`** (planes-13): `pl-relay1-1`'s switches with RELAY=2 plus `VICTORY_RELAY_ALIAS=1` and
  `VICTORY_BCPACK_READING=dict-second` (planes-4's textures), captures every 10th frame 4000-6900, 420 s. Read: first
  the alias lines (held > 0 in the doorway shot, else the run means nothing), then `k2read.py sheet/door`, fps.

### K4: `pl-alias-1` read (06:05)
- **Measured:** planes-13, `VICTORY_RELAY_ALIAS=1`, complete, **8.8 fps (113 ms a frame)** against pl-relay1-1's
  20.95 fps (48 ms) and planes-4's 21-24. The cutscene (real time) reached the doorway shot before frame 4000. The
  captures show the corridor and the A102 bars at 4000-4320 and the dark cell from 4330 until the end (5240):
  **0 doorway frames, no plane count.**
- **The switch engages** (95 meter lines in gameplay): mean **1.22 refreshes held a frame** (of 15.9 checked),
  **196 pages a frame** waited for. The top pairs are the ping-pong buffers (`+0x5ac5ac` read while `+0x5a82d4`,
  `+0x5a42d2` and `+0x800000` wrote; `+0xc00000` / `+0x1800000`), which R3 found change no bytes. The skinning output
  (`+0x3200000`, R3's byte-changing writer) is in none of the top-6 lists. Addresses differ from R3's run; the
  sizes match.
- **Cost (inferred, no control yet):** the frame time more than doubles; the same build with the switch off has not
  run.
- **Confound:** slower runs had no planes before (THIN=0 at 12 fps 0/70; whole listings at 17.6 fps 0/76). A slow
  alias run cannot separate the alias lag from speed without the paced run (`pl-pace-1`).
- **Proposed to the lead:** `pl-pace-1` first; then `pl-alias-2` (captures 2500-4100 every 10th, where the
  doorway shot falls at this speed) and `pl-alias-0` (switch off, same build). Not queued without the lead's word.
- **Narrowed (lead's instruction), commits f7e12a2 + 6aefec6, build planes-14 (pending a slot):**
  `VICTORY_RELAY_ALIAS_WRITERS=<writer bytes>[:<reader bytes>],...` waits only for writer copies of those sizes
  (sizes stay from run to run, addresses do not). R3's byte-changing writers: `0x3200000` (skinning output),
  `0xc00000:0x1800000`, `0x6c0000:0x1800000`. Other writers are counted as "left". The meter line now gives ms a
  frame. `shadow::copies_over` now returns every title buffer over an aliased page, not only the innermost:
  pl-alias-1 may have missed the skinning output because its declared write is on the outer 50 MiB buffer
  (inferred). planes-14 needs no new warm-up: its translator is planes-13's.
- **pl-alias-2 (to queue when planes-14 is installed):** pl-alias-1's switches plus
  `VICTORY_RELAY_ALIAS_WRITERS=0x3200000,0xc00000:0x1800000,0x6c0000:0x1800000`, captures every 10th frame
  2500-5600. **Readable only if** fps is within about 10 % of 20.95 AND the meter shows waits on the skinning pairs
  (`+0x3200000 wrote`). Otherwise stop: mode 1 (R3's r3-pic9) is the only clean test. `pl-alias-0` (switch off,
  same build) only if alias-2 is readable and shows a clear drop.
- **The planes carry the player's textures (looked at, 06:15; the owner's clue):** 9 frames at full size and 4x
  (pl-relay1-1 4330 4590 4650 4840 5180; int-pic-full 5850 5900 6250 6400). 5 of 8 planes show character colour:
  4590 and 4650 are flat pale salmon-orange wedges (the jumpsuit in the back light), 4840 and 5850 are orange-brown
  slabs with fine parallel diagonal lines (the player's hair strands; K2 read them as a staircase), 6250 is an
  orange bar. 3 are dark brown and flat (4330, 5180, 6400): too dark to say. None shows the guard's uniform or a
  clear set material. The player stands in the left foreground of every doorway frame. **Inferred:** hair cards and
  jumpsuit panels of the player's skinned mesh drawn with wrong vertex positions, not set geometry at a wrong
  transform. That fits R3's lag on readers of the skinning output and K2's choice of `TransformD_*` (the ped
  transform programs) for `pl-dump-2`. At 960x540 the INMATE print or cloth weave cannot be resolved; a
  1920x1080 doorway capture would settle it.
- **planes-14 installed 06:12; `pl-alias-2` queued** (lead places it): pl-alias-1's switches plus
  `VICTORY_RELAY_ALIAS_WRITERS=0x3200000,0xc00000:0x1800000,0x6c0000:0x1800000`, captures every 10th frame
  2500-5600. Reading: `grep "relay alias waits" bench-pl-alias-2\stderr.log` (ms a frame, pages waited, "+0x3200000
  wrote" pairs); fps in result.json; then `k2read.py sheet pl-alias-2 2500 5600 out.png` and `door` on the span.
  Readable only if fps is within about 10 % of 20.95 and the skinning pairs engage. pl-alias-0 (same build, the
  switch off) only after a clear drop.
- Owner's second clue: many NPCs near the player wear the same orange. In pl-dump-2, note for each plane-painting
  draw its ped (player or NPC) and whether the plane sits near it or far: far means another mesh's vertices (a
  reused region of the skinning output), not last frame's pose.

### K4 hand-over (06:20; K4 hands back about 07:00)
**Still to read, in queue order (times are the lead's estimates):**
1. `pl-pace-1` (K3's; planes-4, `VICTORY_THIN=1;VICTORY_FRAME_INTERVAL_MS=83`, captures every 10th frame
   3500-6900, about 06:30). Read: `python k2read.py sheet pl-pace-1 3500 6900 out.png` → find the doorway span
   (guard in the open door) → `python k2read.py door pl-pace-1 <lo> <hi>`; fps in `bench-pl-pace-1\result.json`
   (about 12 expected). **Planes at about 25 %**: speed alone does not remove them, and slow runs can be read.
   **None**: every slow run tonight (pl-alias-1 at 8.8 fps, r3-on1 at 19 fps with checks) says nothing about the
   planes.
2. `pl-dump-2` (K2's; planes-7, `VICTORY_DRAW_DUMP=TransformD_8f670aab,TransformD_c5fd36bb,DistantWindowEmissives`,
   captures every 10th frame 3500-6900, about 06:50). Read with `python k2read.py dump pl-dump-2 <lo> <hi>` after
   `sheet` and `door` (verdict rules under "Reading pl-dump-2 and pl-stv-1" above). Lead's questions: which draw
   paints a plane (program, skinned or not, texture, vertex buffer: inside the skinning output or one of its
   readers?), and which ped (player or NPC), near or far from it. If the dump frames miss the planes, give a capture
   list that catches one.
3. `pl-alias-2` (mine; planes-14, narrowed alias wait, captures every 10th frame 2500-5600, about 07:05). Read the
   meter first (`relay alias waits` lines: ms a frame, pages waited, `+0x3200000 wrote` pairs), then fps, then
   sheet/door. **Readable only if** fps is within about 10 % of 20.95 AND the skinning pairs engage. Planes clearly
   down → queue `pl-alias-0` (same set with `VICTORY_RELAY_ALIAS=1` and `_WRITERS` removed, planes-14) and tell the
   lead. Planes staying while it engages → the alias lag is not the planes. Engaging only at a large cost → stop;
   mode 1 (R3's r3-pic9) is the clean test.
4. `pl-stv-1` (C1, planes-4, `LEDGER_SUBMIT_TELL=verify`): still behind the natives. Read with `k2read.py stv`.
5. Count R3's `r3-pic8-s-prison` / `r3-pic9` the same way (door4 on its doorway span against `int-pic-full-s-prison`
   5450-6500: 4 of 18) and send the numbers to R3 and the lead.
**Decoder and water runs (see `bcpack-fix.md` and `water-shoreline.md`, K4 sections):** `pl-bcx-old-1` /
`pl-bcx-new-1` (merge gate for d90afc4 + ecd9aa0: the face at 1650-1850 with `sidebyside.py ... 600,150,1300,700
1700-1800/10`, full frames 2250 2825 3450 3950 4250; `tools\k4\framediff.py pl-bcx-old-1 pl-bcx-new-1 0,0,1920,1080`
lists frame-by-frame differences; crops to `user-reports\bcpack\`), then `pl-wat-aw-2`, `pl-wat-dec-1`,
`pl-wat-pf-1` (water; reading lines in `water-shoreline.md`). `pl-wat-both-1` was withdrawn.
- **R3's binding data (sections-card-memory.md §5.3, 06:3x), and what it changes (inferred):** the skinning output
  0xa76460000+0x3200000 is written whole by `CS_PosOnlyLodSkinning`, `CS_PedStandardSkinning_*` and
  `CS_PosOnlyLodSkinningSecmo`. It is read whole as a raw SRV (per-mesh offsets in constants) by
  `MS_VS_LinearDepthPreSkin_*`, `MS_VS_CascadeShadows_PedTransformPreSkinD`, `MS_VS_PedTransformPreSkinD_PositionOnly`
  and **`MS_VS_PedTransformPreSkinD_Packed` + `PS_DeferredPedTexturedNC_Packed` (the textured ped G-buffer draw)**.
  Its "readers" in R3's lag list are ray-tracing shader-bin buffers (`CS_*GenerateShaderBin*`, read by
  `CS_DummyResolve`) on the same physical pages. So the plane mechanism this points at runs the other way: the
  skinning output is the copy brought up to date, over pages whose title memory holds the shader-bin buffers' landed
  bytes, and ped draws then read bins as positions (garbage vertices, right UVs and textures: orange planes and hair
  cards). Waiting for the writer's flight (the alias wait) does not cure that: after the wait the refresh takes the
  shader-bin bytes all the same. Only one card memory per physical page (R3's mode 1) gives console order.
  `pl-alias-2` as queued waits only where the skinning output is the writer; it can still rule that direction in or
  out if it stays near 21 fps. For `pl-dump-2`, check first whether K2's `TransformD_8f670aab` / `_c5fd36bb` are the
  PreSkinD_Packed draws (the `pipe=` field of `captures-pl-dump-2\draw-dumps.txt`). If they are not, dumping
  `MS_VS_PedTransformPreSkinD_Packed` is the next capture to ask for.
- **Correction (R3, 06:4x):** the shader-bin buffers never change a byte (0.00 MiB fetched), so the paragraph above
  about bins is superseded. The members that land bytes on the shared pages: the skinning output 0xa76460000 (7.31
  MiB a frame), a second ped skinning output 0xaa5170000+0xc00000 (2.39), screen-probe ray bins
  0xa9ab70000+0x300000 (0.43) and `CSGenerateHairVB` 0xaa42b0000+0x6c0000 (0.24). A ped draw reading the skinning
  output while one of these wrote the same physical page fits the orange and hair planes, and a wait in that
  direction gives console order (inferred). **`pl-alias-2` requeued (same label, planes-14, same frames) with
  `VICTORY_RELAY_ALIAS_WRITERS=0x3200000,0xc00000:0x3200000,0x6c0000:0x3200000,0x300000:0x3200000,0xc00000:0x1800000,0x6c0000:0x1800000`**
  (set in `scratchpad k4\alias2-set.txt`). For `pl-dump-2`: check whether the plane draw's SRV is 0xa76460000 or
  0xaa5170000 / 0xaa42b0000.
- **`pl-pace-1` read (07:00):** planes-4, `THIN=1` paced to 83 ms, complete, 12.0 fps, 696 captures 3500-6900. **The
  doorway shot came before frame 3500** (3500-3760 is already the corridor, 4000-5520 the dark cell): 0 doorway
  frames, no answer on speed against order. To redo: the same set with captures every 10th frame 2000-3600 (doorway
  about 2600-3400 at 12 fps, inferred), label `pl-pace-2`; not queued. Every slow run needs its window moved
  earlier: the cutscene keeps wall time. pl-alias-2's 2500-5600 covers both 21 and 12 fps.
- **Queue at K4's hand-back (07:00):** pl-dump-2 (4), pl-alias-2 (6; requeued 07:00 as a detached process with
  `tools\k4\alias2-set.txt`), pl-bcx-old-1 / pl-bcx-new-1 (12/13), pl-wat-aw-2 (15), pl-wat-dec-1 (16),
  pl-wat-pf-1 (17), pl-stv-1 (26). If a waiting process of K4's is gone, requeue (PowerShell, NO_COLOR=1):
  - pl-wat-dec-1: `powershell -File fault-sites\tools\k3\k3run.ps1 -Label pl-wat-dec-1 -Seconds 600 -Extra
    "VICTORY_BCPACK_CHECK=1000000@1950" -From 2000 -To 6000 -Step 50 -Build planes-10 -Saves bench-saves-mandy
    -Console series-x -Window 1920x1080`
  - pl-wat-pf-1: the same with `-Label pl-wat-pf-1 -Build planes-12 -Extra
    "VICTORY_BCPACK_CHECK=1000000@1950;VICTORY_BCPACK_READING=dict-second;VICTORY_PAIRS_FIRST_TAGS=dd96a4a916a162b7,8ea43934218a8a8f"`
    (cache warmed for it at 03:02)
  - pl-stv-1 / pl-alias-2: `run.ps1 <label> 420 "<contents of tools\k4\stv-set.txt or alias2-set.txt>" -Build planes-4 /
    planes-14 -Saves bench-saves`.

## K5 (2026-12-01, from 07:00)
### K5 hand-over (kept current)
- **07:02 queue check:** none of K3's / K4's runs had died: pl-dump-2, pl-alias-2 (detached), pl-bcx-old-1 / -new-1,
  pl-wat-aw-2, pl-wat-dec-1, pl-wat-pf-1, pl-stv-1 all waiting. Nothing requeued.
- **Queued 07:02 `pl-pace-2`** (detached; set `tools\k5\pace2-set.txt`, launcher `tools\k5\q-pace2.ps1`): planes-4,
  pl-pace-1's exact switches (K3 base + `VICTORY_THIN=1;VICTORY_FRAME_INTERVAL_MS=83`), captures every 10th frame
  2000-3600, 420 s (pl-pace-1 reached frame 3500 about 230 s after the scene anchor), bench-saves, Series S. Not moved
  up; the lead places it. Read: `k2read.py sheet pl-pace-2 2000 3600 out.png`, doorway span, `door`, capwarm, fps.
- **pl-dump-2 withdrawn (07:05, the lead's word):** its programs are not the ped draws (checked in pl-cb-off-2's
  listings: `TransformD_8f670aab` = `MS_VS_TransformD_8f670aab` + `PS_DeferredTextured_edc1bca3`, 2372 draws,
  `TransformD_c5fd36bb` = `MS_VS_TransformD_c5fd36bb` + `PS_DeferredTextured_942fcba4`: set geometry), and K2's dump
  keeps only views of 256 KiB or less without constant views, so the 50 MiB skinning output and the per-mesh offset
  were out of it either way. Its waiting run.ps1 (pid 20348) was stopped.
- **The ped draw, read from its code** (`MS_VS_PedTransformPreSkinD_6a40bffd` #093c64546c55554e, `_Packed_` twin
  #41b1fbed3ee9b8ff; unpacked from `shaders.rpf@0x11098b3` / `@0x110bad5` with zlib raw deflate after the SGD5 marker,
  disassembled with `victory shader-info --disasm`; files in K5's scratchpad `k5\`): the mesh's place is the word at
  **+0x54 of the 128-byte record `Srv8` (slot 1 table +0)**: low 24 bits x 16 = byte offset; bits 24-25 zero = read
  `Srv285` (s0+672, the 50 MiB skinning output), else `Srv284` (s0+264, 25 MiB, which in pl-cb-off-2 sits right after
  it: 0xac6160000 + 0x3200000 = 0xac9360000); bit 29 = 12 bytes a vertex (float3), else bit 28 = 4, else 8, after a
  32-byte head at the offset. Ped G-buffer draws are 668 + 161 indirect and 103 direct mesh dispatches in pl-cb-off-2's
  partial listings. **The hair alpha draws (`MSNC_VS_PedTransformSkinAlpha_*`) do not read the skinning output**
  (they skin in the shader); strand hair is `VS_HairStrandGeometry` (a plain vertex draw, 45 MiB raw buffer).
- **Built planes-15 (9d66fdd, `VICTORY_PED_DUMP=<name parts>`, diagnostics, off by default):** in captured frames
  only, for indirect and direct mesh draws of the named programs: every view as the draw binds it (address and size,
  big ones too; constant views; root constants; textures) and title memory of views of 512 bytes or less at the list's
  submission (after its refreshes). No card bytes, no hook, writer thread fed by a channel (`ped-dumps.txt` in the
  capture folder). Build 07:12-07:16 beside r3-chk9 (`tools\k5\k5-build15.sh`, log `build15.log`), diag exit 0.
- **Queued 07:16 `pl-dump-3`** (detached; `tools\k5\dump3-set.txt`, `q-dump3.ps1`): planes-15, K3 base +
  `VICTORY_BCPACK_READING=dict-second` + `VICTORY_PED_DUMP=6a40bffd,b1a27fc2,SkinAlpha`, captures every 10th frame
  3800-6200, 420 s, bench-saves, Series S. The lead's next= line puts it after tx-audit-ctl (about 07:30). Readable
  only near 21 fps and with planes in its doorway span. Read: fps; `left out hook`; `k2read.py sheet/door`; then
  the dump (reader to be written: per plane frame and neighbours, each ped draw's buffer, offset, span; overlaps).
- "left out hook" grep (07:20): 0 in pl-pace-1, pl-alias-1, pl-relay1-1, pl-cb-off-2, pl-cb-on-2, lead-ro0-1.
- **pl-alias-2 requeued 07:55 (lead's word):** K4's writer list had no entry for 0x1900000 (the 25 MiB output all
  near peds read) or its partner 0x564000, so their refreshes would only be counted as "left". The old waiting process
  (pid 18276) was stopped before it ran; requeued same label, planes-14, same frames, with `,0x1900000,
  0x564000:0x1900000,0xc00000:0x1900000` added (`tools\k5\alias2b-set.txt`, `q-alias2b.ps1`, detached). Readable only
  if near 21 fps AND the meter's pairs show the 25 MiB / 50 MiB copies waited for.
- Two owner demo runs go first (lead): pl-alias-2 about 08:50, r3-pic10 about 09:00.
- **Withdrawn 08:05 (lead's word, to shorten the queue):** pl-stv-1 (requeue: `run.ps1 pl-stv-1 420 "<tools\k4\stv-set.txt>"
  -Build planes-4 -Saves bench-saves`), pl-wat-aw-2 (line in `k3-queued-runs.txt`), pl-pace-2 (`tools\k5\q-pace2.ps1`;
  requeue only if r3-pic10 still shows planes).
- **Uncommitted, not built:** `VICTORY_PED_DUMP_SLIM=1` in `draw.rs` (only s1+0, s1+40, s0+672, s0+264 written), for a
  consecutive-frame dump run (option (b)) if r3-pic10 still shows planes. Build it through safe-build and commit before
  use; if not wanted, `git checkout crates/victory-gpu/src/draw.rs` in candidate-5080-planes.
- Still to read: pl-alias-2, pl-pace-2, R3's r3-pic10-s-prison (both skinning outputs in its group), pl-bcx pair,
  water runs, pl-stv-1.

### K5: `pl-dump-3` read (07:58)
- **Run (measured):** planes-15, complete, exit 0, **22.1 fps** (pl-relay1-1 20.95), "left out hook" 0. Captures
  3800-4100 cold (84-100 pipelines being made), warm from 4110 (`th\capwarm.py`). Sheet: the guard stands in the open
  doorway from before 3800 to 4820.
- **Planes (door4, `k2read.py door`):** warm 4110-4820 **17 of 72 (23.6 %)**: 4110 4140 4190 4230 4240 4300 4360 4380
  4410 4450 4470 4500 4530 4640 4730 4770 4820; whole shot 3800-4820 28 of 104 (26.9 %). The baseline rate: the dump
  does not suppress them. Seen at full size: 4140 a dark red slab filling the doorway behind the guard; 4360 and 4530
  pale diagonal wedges in the doorway; 4130 / 4350 / 4520 clean.
- **The dump (318 MB; `tools\k5\pedcache.py` makes a pickle, `peddump.py` reads):** 331 ped G-buffer draws a captured
  frame (`MS_VS_PedTransformPreSkinD_6a40bffd` / `_b1a27fc2` and their `_Packed_` forms; 5 `MS_VS_PedTransformD`, 12
  hair alpha). Base addresses: 50 MiB output 0xac6160000, 25 MiB output 0xac9360000 (as planes-4's pl-cb-off-2).
  - **Buffer by ped (fixed across frames):** the six peds nearest the camera (camera-relative world translation in
    `Srv2:s1+40` words 12-14: (0.6,-0.4) with 37 draws, most likely the player (inferred); (3.0,-0.4), (4.2,-0.6),
    (5.9,-1.0), (4.9,-2.8), (2.9,-5.8)) read the **25 MiB second skinning output** (bits 24-25 = 1), 174 draws a frame;
    the six far peds (y -8 to -10) read the 50 MiB one.
  - **The layout moves every frame:** each ped's sub-mesh sits at a new offset in every captured frame, in both
    buffers, clean and plane frames alike (near ped, sub-mesh 0xb: 0x47c980 at 4120, 0x3b6b60 at 4130, 0x455260 at
    4140, 0x52b4e0 at 4150). Record words 12-13 change per frame; 14-15 (0x1ea), 18 (sub-mesh), 29 (0x721/0x722/0x72b)
    and the textures do not. So a region read one landing late holds another mesh's vertices, not an old pose
    (inferred).
  - **R3's shared pages:** 9728 of 12528 warm 25 MiB draws (78 %) start inside pages 19-97 (0x130000-0x61ffff); the
    buffer's used range is 0x0-0x646100.
  - **Plane frames against clean: no difference** in draw count (331), buffer split (174), share on the shared pages
    (75.9 % against 78.2 %), highest offsets, or submission lag (0 frames: captured frames drain at their present).
  - **Not answered:** which draw paints the plane (needs positions and the camera). Options: card bytes at the draw for
    a sample of near-ped draws (head + first vertices) checked for positions that fit the ped; or captures on
    consecutive frames to test whether planes come exactly when a layout moved from the frame before. Recommended
    first: R3's r3-pic10 (both outputs in its group), the direct test.

### K5: shared pages, the owner's rays-on frames, a metric for moving shots (08:25)
- **R3's shared-page runs (r3-chk10 census, sections-10; 64 KiB pages from each base):** 25 MiB output: 19-35, 36, 37-97
  with 0xa9ba20000+0x564000 (written by `CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar`; lands
  0.96 MiB a frame rays off, 0.77 rays on), 360-364 with 0xa95050000; 50 MiB output: 466 of 800, all in 208-799.
- **On pl-dump-3 (same page indices assumed in planes-15; bases differ):** near peds (25 MiB): **9728 of 12528 draws
  (77.7 %) start on a shared page** (highest start page 100). Far peds (50 MiB): **0 of 11304** (highest start page 44;
  shared pages begin at 208). So only the near peds' vertices sit on memory the title also uses for screen-probe ray
  binning (inferred: today's path can carry ray-binning bytes into their card copy one landing late).
- **The owner's video (`user-reports\planes-rt-demo-0816\`, lead-demo-rt3-prison, rays on, mess hall ~6510-6700):**
  looked at sheet0, f0040, f0110. Opaque textured triangles and quads (f0110 a pale mottled quad overhead and a brown
  slab over the right half; f10 / f50 dark wedges and a white slab): the same class as the doorway planes (inferred).
  **f0040: thin dark lines fan out from the player's head to the left edge**: strand hair (`VS_HairStrandGeometry`,
  vertices from `CSGenerateHairVB`) with some vertices far off (inferred). R3: the hair vertex buffer 0xaa42b0000 is a
  member of chk10's group.
- **`tools\k5\transient.py`** (planes in shots with a moving camera): a frame counts when its largest blob of pixels
  differing from BOTH captured neighbours (while the neighbours agree) covers >= --min % of the box. Calibrated on
  pl-dump-3's doorway with `--box 520,170,625,385`: door4's frames score 3-11 % of the box. It also flags a clean frame
  between two shape frames (4460 between 4450 and 4470, checked by eye), so it is a pre-filter: count by eye on its
  flags. Full frame at --min 0.2: 26 flags against door4's 17 (over-counts). Threshold for the mess hall: to be set on
  lead-rtbase-prison by eye.

### K5: `r3-pic10-s-prison` counted (08:55): 0 planes in 93 warm doorway frames
- **Run (measured):** R3's sections-10, `VICTORY_SECTION_CARD=1` with the wider group (both skinning outputs, the hair
  vertices 0xaa42b0000 and the velocity output are members, per R3's chk10), rays off, int-pic-full's settings;
  complete, exit 0, **30 fps**, "left out hook" 0; all doorway captures warm (cold: 1024 1750 2048 2825).
- **Count:** guard in the open doorway 5610-6530 (93 captures, every 10th). door4: 1 of 93 (6530 = the shot cut, the
  player's head swings into the camera; by eye not a plane). `k5\transient.py` door box: 0 of 91; full frame --min 0.3:
  6 flags (5720 5730 5740 5770 6030 6220), all head motion, doorway clean (looked at each). **0 of 93.**
- **Tests (one-sided Fisher):** against pl-dump-3 warm 17/72 p = 2e-7; planes-4 pooled 107/403 p = 1e-11; its own
  reference int-pic-full-s-prison 4/18 p = 0.001.
- **Caveats:** faster than every baseline (30 against 21-24 fps; only slow runs were known to lose planes); a different
  build (sections-10). The clean control is the same build and frames with `VICTORY_SECTION_CARD=0`. The second scene
  is r3-pic10rt (rays on, mess hall), counted with `transient.py` + eye against lead-rtbase-prison.

### K5: `lead-rtbase-prison` (rays on, mess hall) read (09:05): the window missed the owner's moment
- **Run (measured):** integrate-2, lead-demo-rt3-prison's switches, complete, exit 0, 24.5 fps overall, "left out hook"
  0, all 101 window captures (6450-6750 every 3rd) warm. Frame lines 13:51:34-13:52:05 UTC: 17.4-23.5 fps (17.4-17.8
  while 6605-6750 were drawn).
- **Subtitles in the window:** "Let me see that phone for a minute?", "Uh-uh, bitch", "You gotta drive careful out
  there, bro", "They will pick you up for ... anything": the table conversation. The owner's clip lines ("Hold up a
  minute", "Seriously?", "They want you over on C block", "Yeah, okay") are NOT in it; most likely after 6750 at this
  pace (inferred). Move the window later (e.g. every 3rd frame 6750-7100) and match pic10rt by subtitle.
- **Count 6450-6750:** `transient.py --min 1.0` flags 27; by eye no clear triangle plane: near pillars / walls in fog
  passing (6612-6621, 6663-6669 persist over several captures), people close to the camera (6492, 6537); 6636 (dark
  jagged edge, left) undecidable. **6738: a one-frame fault of another shape** (rounded black / white tiles in blocks
  across the middle; 6735, 6741 clean); inferred a tiled screen pass (rays / denoise?), not the planes class.
- The neighbour metric cannot count a walking shot alone (27 flags against 0-2 real ones): use it to list candidates,
  decide by eye with neighbours at 480x270 or larger.

### K5 hand-over (09:05, K5 hands back at its context limit)
**Where the planes stand (measured unless marked):**
- pl-dump-3 (planes-15, 22.1 fps, planes 17/72 warm): the six near peds draw from the 25 MiB second skinning output,
  the far six from the 50 MiB one; every sub-mesh sits at a new offset in every captured frame; 77.7 % of the near peds'
  draws start on pages shared with the screen-probe ray-binning buffer, 0 % of the far peds'; nothing in addresses or
  offsets separates a plane frame.
- **r3-pic10 (sections-10, mode 1 with both skinning outputs and the hair vertices in the group, rays off, 30 fps):
  0 planes in 93 warm doorway frames** (p = 2e-7 against pl-dump-3). Caveats: faster run, other build. **The control
  r3-pic10off-s-prison (same build and frames, `VICTORY_SECTION_CARD=0`) is queued: count it like pic10** (door4 on the
  guard-in-door span + eye; `k2read.py sheet r3-pic10off-s-prison 4000 6800 out.png` to find the span first). Planes at
  ~25 % there = mode 1 is the cure; none = speed or build confound.
- Owner's rays-on clip: same class by appearance; thin lines from the player's head = strand hair (inferred).
**Waiting, in queue order (lead's order at 09:00):** r3-pic10rt-s-prison (in the game since 08:58; count at matching
subtitles against a moved rtbase window, see above), r3-pic10off-s-prison, pl-bcx-new-1, CC's runs, pl-alias-2
(planes-14, requeued with the 25 MiB entries; readable only near 21 fps AND the meter shows waits on the skinning
copies: `grep "relay alias waits" bench-pl-alias-2\stderr.log`), pl-wat-dec-1, pl-wat-pf-1.
**Decoder pair:** pl-bcx-old-1 done (complete, 17.85 fps, Series X 1920x1080, dict-second, warm from 4000, captures
4000-6900/10, NOT K3's face frames); pl-bcx-new-1 has the same frames. Verdict: `python tools\k4\framediff.py
pl-bcx-old-1 pl-bcx-new-1 0,0,1920,1080`, crops of the largest differences with `tools\k3\sidebyside.py`, warm frames
only. The lead: a clear verdict merges d90afc4 + ecd9aa0; ambiguous, then a short 1650-1850 pair.
**Withdrawn (lead):** pl-stv-1, pl-wat-aw-2, pl-pace-2 (requeue lines above).
**Code (branch `planes`):** 9d66fdd (`VICTORY_PED_DUMP`, built as planes-15). Uncommitted in the worktree:
`VICTORY_PED_DUMP_SLIM=1` in `draw.rs` (not built). Tools: `tools\k5\peddump.py`, `pedcache.py`, `transient.py`;
sets and launchers `tools\k5\*.txt / q-*.ps1`. Scratch (pickle, shader disassembly) in K5's scratchpad `k5\`.

## K6 (2026-12-01, from 09:01)
### K6 hand-over (kept current)
- **09:20:** control r3-pic10off counted (K5) and confirmed by eye (K6, below): planes 16/77 like-for-like, 23/109
  whole shot, against pic10's 0/93; lead and R3 told.
- **10:35:** decoder pair read (`bcpack-fix.md`, K6): no texture change where the runs match, nothing worse; lead told.
  Waiting: pl-alias-2 (queue place 18, about 13:30), pl-wat-dec-1, pl-wat-pf-1 (19, 20; queue empty about 14:15).
  Picture tools for drifting replays: `k6\pairdiff.py`, `medmap.py`, `regmap.py` (see bcpack-fix.md K6).
- **16:45:** pl-wat-dec-1 read (it ran 13:13; my watch was only on pl-alias-2): dark water tiles remain with the
  fixed decoder (`water-shoreline.md`, K6). Still waiting: pl-alias-2 and pl-wat-pf-1 (queue places 16-17 at 16:30).
  pl-alias-2 likely decides nothing now (mode 1 cures the planes); asked the lead whether to withdraw it.
- **16:50 (K6 hands back, context about three quarters used):** pl-alias-2 WITHDRAWN at the lead's word (its waiting
  run.ps1, pid 14428 under K5's `q-alias2b.ps1` pid 31928, stopped; both gone; requeue with `tools\k5\q-alias2b.ps1`
  if ever wanted). Open for the next picture engineer: `pl-wat-pf-1` (queue place 16, starts about 19:21): how to
  read it is in `water-shoreline.md` under K6. Rays-on runs (r3-pic10rt, lead-rtbase-prison) uncounted, on hold.
  No test run by K6, nothing built, nothing committed; K5's uncommitted `VICTORY_PED_DUMP_SLIM` edit in
  candidate-5080-planes left alone (lead's word).
- **New tools (`tools\k6\`):** `subs.py <label> <lo> <hi> out.png` (subtitle band y 440-540 of each capture, grouped
  over consecutive captures with the same text, one crop a group: read the lines to match moments between runs);
  `sheet.py <label> <lo> <hi> out.png [--every N] [--w 192]` (whole-frame contact sheet); `fisher.py a n b m`
  (one-sided Fisher exact, no scipy on this PC); `crops.py <label> x0,y0,x1,y1 a,b,c out.png` (one region of several
  captures side by side at full size: the cheap way to confirm planes by eye).
- **pic10's doorway shot by subtitle** (captures every 10th): "Alright, come on" 5650, objective "Go with the prison
  guard" 5680-5850, "Caminos! By the door." 5930-5970, "'Ey! Caminos. Get your ass over here." 6180-6260, "You, you're
  up." 6280-6300, "Don't fuck around with me, Caminos. Let's move." 6460-6500, the cut 6530, "Your guy's here" 6560.
- **Rays on, on hold (lead 09:06, the owner's word: ray tracing on hold, focus on native work):** item 2 dropped.
  `r3-pic10rt-s-prison` (mode 1, rays on, captures every 3rd frame 6450-6750, every 10th 6760-6900, every 25th
  6925-7500) and `lead-rtbase-prison` (mode off, rays on, 6450-6750 every 3rd) exist UNCOUNTED. K5's finding stands:
  the baseline's window caught the table conversation, not the owner's lines ("Hold up a minute", "Seriously?", "They
  want you over on C block", "Yeah, okay"; their frames `user-reports\planes-rt-demo-0816\sheet0.png`). To resume:
  `k6\subs.py` over pic10rt 6000-7500 to place the owner's lines, then a baseline window at the same lines (rtbase ran
  ~24 fps), count with `k5\transient.py` + eye. Also open: K5's rtbase 6738 (rounded black/white tiles in blocks).

### K5: control `r3-pic10off-s-prison` counted (after hand-back): 23 of 109 planes
- sections-10, `VICTORY_SECTION_CARD=0`, otherwise r3-pic10's settings and frames; complete, exit 0, 26.2 fps, "left
  out hook" 0, doorway captures warm (cold up to 4150). Guard in the open doorway 5040-6120 (109 captures). door4:
  **23 of 109 (21.1 %)**: 5090 5100 5180 5220 5280 5300 5320 5440 5470 5480 5530 5580 5680 5700 5720 5770 5840 5880
  5900 5930 5940 6000 6060; the sheet shows the diagonal shapes.
- **Against r3-pic10 (mode 1) 0 of 93: one-sided Fisher p = 2e-7, same build and frames.** The control is slower (26.2
  against 30 fps) and keeps the baseline rate, so speed did not remove them. Mode 1 removes the planes on this shot
  (measured, one run each); the mechanism (near peds' 25 MiB output on pages shared with the ray binning) is inferred.

### K6: the control confirmed by eye, and the like-for-like span (09:20)
- **Same build, one switch (measured):** the running control's command line is `sections-10\victory.exe`; its env.txt
  against r3-pic10's (CR stripped, label replaced) differs in one line, `VICTORY_SECTION_CARD=0` against `=1`.
- **By eye at full size (`k6\crops.py`, box 440,120,720,420):** 9 of 9 door4 frames checked are planes: 5090 5100
  (dark textured slab filling the lit doorway behind the guard), 5180 (dark red slab, upper doorway), 5220, 5300 (pale
  wedge + dark slab), 5480 (dark green-brown surface, pale green patch at the top), 5720 (pale pink slab crossing the
  door frame low left), 5940 (dark band over the lower two thirds), 6060 (dark slab with a red edge). Unflagged 5080
  5110 5170 5190 5710 clean; **unflagged 6070 has a dark diagonal band in the doorway** (door4 undercounts slightly).
- **pic10:** door4 over 5610-6530 flags only 6530 (the shot cut K5 noted); nothing else.
- **The span by subtitle:** control "Alright, come on" 5080 (pic10 5650), "Go with the prison guard" 5120-5250
  (5680-5850), "Caminos! By the door." 5310-5350 (5930-5970), "'Ey! Caminos..." 5510-5580 (6180-6260), "You, you're up."
  5600-5620 (6280-6300), "Don't fuck around with me..." 5740-5780 (6460-6500), "Your guy's here" 5830-5840 (6560-6570,
  where pic10's camera has already moved), "What you doing? Ass over here!" 5970-6000 (6740-6780), close-up "Alright,
  Caminos, let's move." 6140 (6975). **The input is keyed by FRAME number** (`VICTORY_KEYS_FRAME=6510-6545:S,...`): in
  pic10 the S press at 6510 moves the player and ends the doorway shot at 6530; in the slower control frame 6510 comes
  after the scene, so its shot runs on to the scripted close-up at 6130. So the like-for-like span is control
  5040-5800 (pic10 5610-6530): **16 of 77 (20.8 %) against 0 of 93, one-sided p = 1.2e-6**; whole shot 23/109, p = 2.1e-7.
  (inferred: runs at different speeds do not play identical gameplay after a frame-keyed input; match by subtitle.)
- **Speed:** whole run 26.2 against 30.0 fps; doorway span (`th\capwarm.py` ms per frame, captures every 10th in both)
  19.4 against 25.0 fps. All 121 control captures 5000-6200 warm; "left out hook" 0 in both.
- **Verdict (measured, one run each):** with mode 1 off on the same build, planes come back at the baseline rate;
  with it on, none. The only setting that differs is mode 1, so the faster run is mode 1's own effect.
