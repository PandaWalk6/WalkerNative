# Stutter causes: the three worst stutters of the moving route (engineer ST1, 2026-12-03)

Owner's question: "find the exact cause of the 3 worst stutters from the last run". Diagnosis only, no fixes.
Run: `lead-mv-texpar-x-city` (build chainscan-7, Series X city, the owner's recorded controller replayed;
`VICTORY_TEX_PASS_PAR` flipped every 10 s by `VICTORY_AB`). Times are seconds after the run's first present
(02:12:48.666 UTC = 21:12:48.666 local), as `stability.py` counts them. Scripts: `fault-sites\tools\st\`.
(Written as the work goes; the final verdict is at the end.)

## Step 1: the evidence in the run's own files (no game run)

Tools: `st\stutters.py` (events = frames over 150 ms within 2 s of each other, phase from the "A/B phase" lines;
note a phase's line is logged at its END, `ab.rs`), `st\logwin.py`, `st\rare.py` (lines rare in the run near an
event), `st\meters.py` (the five-second meters beside each interval's frames), `st\sweepcorr.py`.

40 events with a frame over 150 ms. By the longest frame the three worst are:

| event | worst frame | frames > 150 ms in it | A/B phase | live chart |
|---|---|---|---|---|
| E1 | 337 ms, 270.32-270.66 s | 2 (164 ms at 271.08) | 27, TEX_PASS_PAR **on**, 1.1 s into it | not shown open (see below) |
| E2 | 312 ms, 55.62-55.93 s | 1 (113 ms at 56.06) | 5, TEX_PASS_PAR **on**, 6.4 s into it | not shown open |
| E3 | 303 ms (+291, 238, 204, 188, 177, 161), 582.3-586.6 s | 7, 1564 ms in them | 58, TEX_PASS_PAR **off** | **open**: a second instance ran exactly then |

(Fourth: 298 ms at 125.60 s, 5 frames > 150 ms, phase 12 off. The lead's 291 ms at 583 s is part of E3.)

What the player was doing (`st\padat.py`: the replayed pad file around each event, +-3 s; the route's clock starts
at the log's "pad route: the anchor", +45.1 s): **E1** route 225 s, standing, **turning the camera hard** (right
stick past 0.3 for 78 % of the time); **E2** route 10.7 s, nothing pressed (the first 64 s of the recording are
idle: the world had been on screen for 10 s); **E3** route 539 s, **driving** (left stick 100 %, right trigger
44 %, left trigger 52 %, camera 76 %). (E4: route 80 s, a little walking and camera, LS/RB/RS pressed.)

**The live chart.** The PowerShell event log (Microsoft-Windows-PowerShell/Operational, kept from 21:20:05 = +437 s
only; `st\pslog.ps1`, `st\psblocks.ps1`) shows `live-chart.ps1` started four times during the run: pid 1128 at
+514 s (2 s), pid 19628 +525..+560 s, pid 26496 from +562.5 s (still running at 22:00), and **pid 25636
21:22:32-21:22:36 local = +583.3..+587.5 s, inside E3**. A start reads the whole log so far (~20 MB) and the
present file in PowerShell loops and compiles C# (`Add-Type`, a csc.exe child), all at below-normal priority.
Whether a chart was open before +437 s (E1, E2) cannot be read from the event log (it does not reach back).
Also running all through the run: three `safe-build.ps1` processes (pids 4256, 6168, 26292: builds waiting for the
game slot; their compilers ran after the run, build logs 21:27-21:29), the banner and the queue window.

### What the log shows near each event (suspects, not proof)

The log's meters are five-second sums except two one-second lines (the heap views pass, texture refreshes) and a
few maxima, so this step gives suspects.

- **E1 (270.3 s).** In the one-second line covering the 337 ms frame the heap views pass spent **34.2 ms a frame on
  textures** and texture refreshes on all threads **30.2 ms a frame** (the run's usual: 5-20). Uploads 265.6-270.7
  s: 8825, 879 MB, 323 made again after being let go. A room-rule sweep (#8: 5135 copies, 473 MB let go) ran in
  269.5-274.6 s, and in the same five seconds **the pool lock was waited on for 125 ms** (1-2 ms in the windows
  before). Page mappings 264.3-269.5: a call up to 12.2 ms, a fence signal up to 12.9 ms. Card waits small (longest
  7.8 ms). No pipeline pending. Nothing rare in the log.
- **E2 (55.6 s, 10 s after the scored start).** The title's **decoration bake** at frames 1425-1426 (54.5 s) and
  1445-1446 (55.35 s): "flushed deferred texture stand-ins before decoration bake ... flushes=16 drained_ahead=832
  flipped=420 promoted_from_lists=1769", then **"WARN a black frame after a frame that was not frame=1450"** at
  55.52 s, right before the 312 ms frame. The system cut the card's memory budget by 717 MB at 54.58 s (15209 ->
  14492 MB). Pool lock waits 86 ms in 52.3-57.5 s; page mappings: a call up to 10 ms, a 33 ms window holding 13.9 ms of
  them. 574 pipelines first bound in that interval (made earlier: none pending).
- **E3 (582-587 s).** The system cut the card's budget twice in it (581.97 s: 14882 -> 14616 MB; 583.64 s: 14844
  -> 14559 MB) with 13.6 GB of the card and 13.1-13.2 GB of the PC's memory shared with the card in use. Texture
  refreshes **61 ms a frame** in the second ending 579.6 s, 24-33 ms a frame through the event. Uploads "made again
  after let go" 1015 / 898 / 1515 per five seconds (among the run's highest). A room sweep (#26, 535 MB) in
  584.1-589.2 s. And the second chart instance (above), +583.3..+587.5 s.

Across the run (`st\sweepcorr.py`, five-second windows): frames over 150 ms are 0.75 % of frames in windows with a
room sweep vs 0.45 % without; 1.19 % with a budget cut vs 0.44 %; **1.15 % in windows with >= 50 MB made again vs
0.25 %** - all three move with streaming into new parts of the city, so they are suspects that travel together,
not causes.

**Step 1 verdict: suspects only.** Common to all three: heavy texture work in the frame (the heap views pass's
textures, refreshes, uploads, copies made again after the room rule let them go) under card-memory pressure. E2
adds the title's decoration bake; E3 adds the chart's second start and two budget cuts. Proof needs the trace.

## Step 2: the traced run `st-trace1-x-city`

Build chainscan-7, `VICTORY_CRIT_TRACE` + `VICTORY_CRIT_PIECES=250` (+ `VICTORY_FRAME_LOG=1`, which turned out to
log nothing: `framelog::frame()` has no caller in this base). Game 23:01:11-23:13:21 local, first present
04:01:22.087 UTC, scored from +52 s, **complete, exit code 0, no crash**; trace 2.15 GB, 47.0 M events, 3 lost.
Frames: median 42.7 ms, p99 161, longest 610 ms (texpar: 34.4 / 125 / 337; the traced run carries the trace and
had no TEX_PASS_PAR phases).

**Disturbance (the lead):** a du/find over `cache-async-study` ran at about 23:00-23:03 local = the traced run's
first ~98 s (to +98 s). Stutters before +98 s are "possibly disturbed". The lead's live chart (pid 26496, below
normal) ran beside the whole run.

Tools (all read the trace through slices or one memory-mapped pass): `st\traceslice.py` (cut a stretch),
`st\frameview.py` (every thread in a stretch; **merges the submitting thread's 1-ms idle looks and follows each idle
to what ended it**: the next unfold -> the submission's last list translated -> its pieces and the spans in them),
`st\critframes.py` (the walker on a slice), `st\gates.py` (the same follow for every frame of the run), `st\census.py`.

### The three worst events of the traced run (all proven by the trace)

The mechanism is the same in all three. A draw or dispatch names a pipeline whose shaders were never seen before
(first bind -> shader translated -> host pipeline compiled). The translating thread (`victory-list-N`) translating
that list waits in `pipeline::make::wait` (`crates\victory-gpu\src\pipeline\make.rs:465`, span at :492, called from
`ready()` :423) for up to the frame's budget, **`VICTORY_PIPELINE_WAIT_MS=500`** (`wait_budget()` :324), then drops
the draw ("begin to be dropped (no host pipeline yet)" in the log). The submitting thread (`victory-submit`) sits
idle in `queue\behind.rs` serve() (:316-338) until that list is translated; **the walker labels this idle "card:
value wait"** (e.g. 485 ms of the 558 ms frame) - wrong: the idle ends at the unfold of the submission whose last list
is the one in the pipeline wait. The title's render thread waits in its present ("waited 518 ms for the previous to
be sent", `queue\behind.rs:1250`) and its other threads in the GPU-token wait; all title threads show no event for
~500 ms.

- **T1: 681.5-686.3 s, 7 frames of 477-610 ms (worst 610 ms ending 685.13), 3.7 s.** Route 632-637 s, driving
  (left stick 94 %, left trigger 68 %). Every one of the 7 frames: a 440-560 ms idle ended by a list whose piece sat
  500 ms (twice: 1002 ms over two frames' budgets) in the pipeline wait. Pipelines: `CS_Emit_Dynamic_Model_EdgeHashGrid`
  (first bind 681.634, shader translated 682.072, made 682.721), four `VS_TransformSkin_VfxVBuffer` (made 684.25-684.37),
  four ped `MSNC_VS_PedTransformSkinD_Packed` + `PS_DeferredPedTexturedNC_Packed` (first bind 683.996/684.497, made
  685.445-686.379, up to 2.0 s after first bind). The 610 ms frame also holds a **61 ms `submit: the sweep`** (`host.rs:446`) on the
  submitting thread. The smaller frames between (94-141 ms) are texture-pass gates (below), not pipelines.
- **T2: 575.69-576.25 s, one frame of 558 ms (+180 ms at 576.45, also a pipeline wait).** Route 526 s, driving.
  Idle 575.706-576.195 (489.5 ms, head "value wait") ended by the unfold of submission 209273 (32 lists), whose last
  list rec 2092405 finished 507.9 ms after the title closed it: one piece of 501.9 ms on victory-list-2, 500.6 ms of it
  in the pipeline wait (victory-list-5 waited 500 ms too). Pipeline mesh `MS_VS_Transform_0c91b99b` + pixel
  `PS_DeferredTextured_f2c1f659`: first bind 575.696, translated 575.754/.767, made 576.405. The neighbours (100-270 ms
  at 573.7-581.9 s) are texture-pass gates.
- **T3: 690.0-694.3 s, 7 frames of 495-556 ms (worst 556 ms ending 691.10) + 299 ms, 4.1 s with a 159 ms at 688.5.** Route 641 s, driving.
  Each frame: an idle of 460-535 ms on one list whose piece (compute, 71 indirect executions) waited 500 ms. Pipeline
  compute `CS_UpdateAttachMeshParticles_5e6b644d`: first bind 690.027, shader translated 690.392, **made 694.304 (4.3 s)**;
  both waiting threads were released together at 694.300 and the series stopped there. (Also
  `CS_Emit_Dynamic_Model(_AttachMesh)`, made 691.09/691.62.)
- (Fourth, same kind: 699.8-703.5 s, 6 frames of 516-555 ms: VFX skin and ped pipelines again.)

None of these shaders appears in any other route run's log (texpar, split, upfix, keep-warm/-off/-k4): this replay
reached effects and peds (particles attached to meshes, VFX skins, ped skins) the others never drew. Run-wide
(`st\gates.py`, every frame over 150 ms followed to its gate): **pipeline waits: 30 frames, 14.1 s, 26 of the 33
gameplay frames over 300 ms**; texture pass: 103 frames, 22.8 s (3 gameplay frames over 300 ms); the title's
decoration bake: 13 frames, 2.8 s (3 over 300 ms); the submitting thread's own work (sweep, landings): 8; title
(empty line): 12; plain long translation: 5; not followed: 11. Over 90 ms: texture pass 441 frames (61 s), pipeline 38
(15 s), bake 61 (8 s).

### The texture pass (the commonest gate) - checked on one frame

578.74 s, 270 ms: idle 578.500-578.681 (181 ms, head "value wait") ended by the unfold of submission 210215; its last
list rec 2100781 had one piece of 178.6 ms on victory-list-4, **177.6 ms of it in "the heap pass: textures"**
(`draw.rs:5081`, `heap_buffers` -> `heap_textures` :5509), 131.8 ms on a processor (work, not waiting). The frame's
early texture pass (`draw.rs:5414`) and "a list's close waits for the heap's views" (`host\aside.rs:28`) are the same
work in other places.

### Back to `lead-mv-texpar-x-city`: what its three events were (likely, not proven)

No pipeline was translated or made near any of the three (no "shader translated", "host pipeline", "begin to be
dropped" lines; "made in the last N frames: 0-1"), so they were **not** pipeline waits. The traced run at the same
route times shows:
- texpar E1 (route 225 s, camera turning) <-> traced 273.4-279.3 s: texture-pass gates of 161-263 ms (275.74 s: 263
  ms). The texpar one-second line over E1: heap views pass 34.2 ms a frame on textures (usual 5-20). **E1 = the texture
  pass on the gating list's translation, likely.**
- texpar E2 (route 10.8 s) <-> traced 60.36 s (306 ms) and 60.93 s (356 ms): the first is **the title's decoration
  bake** - the gating list rec 35707 spent 244.7 + 38.8 ms in "translate: a bake draw's textures uploaded first"
  (`draw.rs:5320`, with `VICTORY_BAKE_TEXTURES_MS=10000` as its budget) incl. 37.4 ms "a bake's uploads run on the card,
  waited for" (:5365), 254 ms on a processor; the second: a list's close waited 247 ms for the heap's views. Texpar's
  log has the bake lines at 54.5 and 55.35 s. **E2 = the decoration bake / texture pass, likely.** (The traced 60 s
  frames are inside the du/find stretch: possibly disturbed.)
- texpar E3 (route 537-541 s, driving) <-> traced 586.8 / 590.6 / 590.8 s: texture-pass gates of 215-233 ms. Texpar's
  one-second lines: texture refreshes 61 ms a frame just before, heap textures up to 44.8 ms a frame. **E3 = the
  texture pass, likely**, made worse by load: the second chart start (+583.3..+587.5 s) and two card-budget cuts fall
  inside it (the traced run, without a chart start there, peaked at 233 ms at that point vs texpar's 303).
- Size: texpar's 303-337 ms equal the traced run's texture-pass/bake maxima (315, 314, 303; bake 360, 330, 306); the
  traced run's own worst (480-610 ms series) are a different kind, pipeline waits, which texpar did not meet.

### Later runs on the same route (finished before this write-up)

Clearly worse single frames than texpar's 337 ms: `mk-keep-off-x-city` (warm start) 648 ms at 62 s, 606 / 572 ms at
117-118 s, 581 ms at 128 s, 572 ms at 534 s; `lead-mv-upfix-x-city` (COLD start, 907 pipelines pending at play) 766 ms
at 54 s and 461 ms at 426 s; `mk-keep-warm-x-city` (cold) 967 / 719 ms at 59-63 s and four 515-531 ms at 316-318 s.
Their logs carry "begin to be dropped" lines (mk-keep-off 10, upfix 107; texpar 6, the traced run 33). In
mk-keep-off every one of its worst frames sits on one: drops at 117.06 s -> 572 / 606 ms frames ending 117.46 /
118.07; 128.16 -> 581 ms ending 128.22; 533.7-533.9 (ped `EntityMask` skins) -> 544 / 572 ms ending 533.75 / 534.32.
So the later runs' worst stutters are very likely the traced run's kind (pipeline waits), not texpar's (log only, not
traced). A drop line alone does not prove a stall: texpar's drop of the same pipeline at 114.07 s came with a 149 ms
frame at most. The same never-cached pipeline (mesh b19773d0143027ec `MSNC_VS_TransformSkin` + `PS_Textured_Eight`)
is "compiling" and dropped in texpar (114 s), mk-keep-off (117 s) and the traced run (302 s): it is made anew every run.

## Verdict

The three worst stutters of the traced run were each the frame's translation of one list waiting the full 500 ms
pipeline budget (`VICTORY_PIPELINE_WAIT_MS`) for a never-seen pipeline being compiled - proven by the trace, per
frame. The texpar run's three (303-337 ms) were not pipeline waits; by its own meters and by the same route moments
in the trace they were the texture work done inside a list's translation (the heap views pass's textures; the
decoration bake's synchronous uploads for E2) - likely, not proven. Common to all: the submitting thread idles on
OUR translation of one list, and the walker's "card: value wait" hides it. The single change that would remove the
most stutter overall is bounding the texture pass inside a list's translation (the gate of 103 of 182 frames over
150 ms and of texpar's events); the one that removes the worst single frames is the 500 ms per-frame pipeline wait
budget (26 of 33 gameplay frames over 300 ms here). Not built.

## Processes I ran while another run was in the game

- `rt-hwx1-prison` (21:47:51-~22:00): my log scripts on `lead-mv-texpar-x-city` (`st\stutters.py`, `logwin.py`,
  `meters.py`, `rare.py`, `sweepcorr.py`, `padat.py`, `guestframes.py`, `stability.py`; a few seconds of one core
  each), event-log reads (`Get-WinEvent`, `st\pslog.ps1`, `st\psblocks.ps1`); my queued `route-run.ps1` (idle).
- `mk-keep-off-x-city`, `lead-mv-upfix-x-city`, `rt-hwxv8-prison`, `rt-hwx2-prison`, `mk-keep-k4-x-city`
  (22:00-23:01): only my waiters (a Bash loop testing for a folder every 10 s; a PowerShell loop every 15 s for 3 min,
  stopped) and the queued `route-run.ps1`; small file reads and edits of this file.
- my own `st-trace1-x-city` (23:01-23:13): `stability.py` over five finished runs and three `pipelines-at-play.txt`
  reads (~2 s, at about 23:02 - inside the du/find stretch already).
- `nm-map-x-city` (from 23:13:30): trace slicing, `frameview.py`, `critframes.py` (the walker on a 26 MB slice),
  `census.py` (9 s) and `gates.py` (one pass over the 2.15 GB trace, ~40 s, run three times), log greps over five
  runs' logs.
