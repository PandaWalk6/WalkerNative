# DLSS Super Resolution, Quality mode (engineer DL1, from 2026-12-03)

Owner's request: "Implement Quality DLSS" = DLSS Super Resolution at Quality (scene at 2/3 of the output per axis), no
frame generation. Branch `dlss` (worktree `candidate-5080-dlss`, from `chainscan` b4c94cc). Switch `VICTORY_DLSS`
(`quality`; unset = off, nothing changes).

Labels used below: MEASURED = from our own logs or files on this PC; READ = from someone else's notes (Darner's docs,
code comments); GUESS = mine.

## 1. What the title does today

| | Series X profile | Series S profile |
|---|---|---|
| Output (what we present) | 3840x2160, R8G8B8A8 (MEASURED: `presenting to a window width=3840 height=2160 format=28`, bench-rt-hwx1-prison) | 1920x1080, R8G8B8A8 (MEASURED: bench-all2-gate-s-prison) |
| Scene size | 2560x1440 (MEASURED: depth 2560x1440 in the same log; READ: Darner, temporal scene scale 2/3 at title+0x28f1e7e) | 1280x720 (MEASURED: depth 1280x720) |
| Scale | 2/3 per axis = **exactly DLSS Quality's scale** | 2/3 = exactly Quality's |
| Dynamic resolution | none seen: only these sizes in our logs (MEASURED); Darner reads the scale as a constant in the image (READ) | same |
| Upscaling pass | the title's own temporal pass ("renderer 6"): `CS_TAA2_Resolve_dcad0c81`, compute hash `df11dcd012cd7382`, one dispatch a frame, **0.27-0.32 ms of card time a frame** on this RTX 5080 (MEASURED by someone's pass-times run, bench-seriesx-5080-thin-room-pass-times, 2026-11-27). Helpers: `CS_TAA2_UnpackEntityMask` 838fb79614179d81, `CS_TAA2_CopyEntityMask` b96b3ab77f910800, `CS_TAA2_PrepareFrameStats` e535cfd7baac93b8 | AMD FidelityFX ("renderer 7"): the title calls `ffxDispatch` of `amd_fidelityfx_loader_xbox.dll` (a console DLL our loader maps; the upscaler `amd_fidelityfx_upscaler_xbox.dll` runs translated). READ (Darner): its shipping FSR4 accepts only 1280x720 -> 1920x1080 |
| Inputs | in the title's constant buffers and descriptor tables; not decoded by anyone (colour, depth, motion vectors bound to the dispatch; the jitter is in the title's own constants, place unknown) | ALL handed over in one structure at `ffxDispatch` (type 0x10001, layout read by Darner, 0x1b0 bytes): colour, depth, motion vectors, exposure (none: auto exposure), reactive mask, transparency mask, output; jitter (render pixels), motion-vector scale, render and output size, pre-exposure, reset, near/far/fov; context flags (HDR, inverted depth, auto exposure, display-size motion vectors, jittered vectors). Motion vectors look like R16G16_FLOAT at 1280x720 (MEASURED in the haze study's op dump, as inputs of `CS_TemporalResolve2_Opaque_FrameStatistics`) |

**Consequence (the main finding):** the title already renders its scene at Quality's 2/3 on both profiles. DLSS Quality at
the title's own output therefore shades **the same number of pixels as today**; it replaces a 0.3 ms TAA pass (Series X)
or the FSR pass (Series S) by DLSS, which at a 4K output costs more card time, not less (GUESS: 1-2 ms on a 5080; to be
measured). Fewer pixels need either a smaller output with Quality (Darner's default: 2560x1440 output, scene 1707x960 =
44 % of today's 2560x1440) or a lower mode at 4K (Balanced 2227x1253 = 76 %, Performance 1920x1080 = 56 %). That is the
owner's / lead's choice; this work builds the path that any of them uses.

## 2. How Darner does it (READ: its docs and code; GPL-3.0; design only, nothing copied, never built or run)

- **Inputs:** none are dug out of the title's passes. It binds the title's imports of `amd_fidelityfx_loader_xbox.dll`
  to its own five functions (`darner_hle::modules::fidelityfx::Interpose`), forwards everything to the title's DLL, and
  takes only the upscale `ffxDispatch` (type 0x10001): every DLSS input comes from that description (see the table).
- **Series X:** the stock Series X picks renderer 6 (own TAA). Darner patches the exe (`native_1440p::prepare_upscaler`,
  checked against the stock bytes of retail build b99f876b..., which is ours too): renderer selection at title+0x7e9421
  forced to 7 (the FidelityFX path), the FidelityFX path's render-size code at +0x28ef69a takes the scaled branch with
  the mode's scale, and the temporal scene scale +0x28f1e7e set to the same. The title computes the render size itself
  (scale x output, truncated), so all its passes follow one size. Its FSR4 context only accepts Series S sizes, so the
  title's context is created at 1280x720/1920x1080 while DLSS takes every dispatch at the real sizes.
- **Smaller scene:** by those scale constants only; DLAA at a 4K output does not fit the title's own memory (it stops at
  +0x2219650) and Series S cannot go above its 1280x720 scene. Its 1440p output needs more patches (UI pool, a settings
  cave writing Series S's UI flags).
- **Output:** DLSS writes the very texture the title gave FidelityFX as output, recorded at that place of the title's
  command list (a boxed closure written into the list's stream, run in order where the list is translated:
  `list::external` / `thin::put_external`), then the title's bindings are set again before its next draw.
- **NVIDIA runtime:** Streamline (`sl.interposer.dll` + plugins + `nvngx_dlss.dll`) from a folder the user downloads
  (NVIDIA RTX SDK licence), Authenticode-checked, manual hooking; project id `6f0d7b2e-...`, engine version "Darner
  0.1": no NVIDIA application id.
- **Switches:** `DARNER_DLSS=1`, `DARNER_DLSS_MODE`, `_PRESET`, `_JITTER x,y` and `_MV x,y` (sign/scale multipliers, default
  1,1), `_REACTIVE`, `_PLANES_ORDER`, `DARNER_SHARPEN` (NIS after DLSS), `DARNER_STREAMLINE_DIR`.
- **Its claims:** speed: DLSS Performance at a 1440p output CPU-bound at 21-25 fps vs native 1440p GPU-bound at 13.7-14.5 fps
  on an RTX 3080 (different builds, not one A/B); the title's FSR4 cost 3.4 ms vs its TAA 1.6 ms on an RTX 3060; a
  synthetic DLSS SR evaluate 0.5-1.1 ms host-timed on an RTX 5090. Picture: smearing inside character silhouettes (wrong
  motion from the heat-haze pass 731a39171b568298, which it leaves out by default); jitter/motion sign and scale knobs
  exist because they were unsure; DLSS's own sharpness does nothing (NIS added); Series S DLAA stops the title.

## 3. NVIDIA files on this PC (MEASURED; names, signatures and versions read; nothing copied)

- NGX core: `_nvngx.dll` (and `nvngx.dll`) in `C:\Windows\System32\DriverStore\FileRepository\nvmdi.inf_amd64_71355298a494368d`
  (the folder `HKLM\SOFTWARE\NVIDIA Corporation\Global\NGXCore\FullPath` names), file version 32.0.16.2101, signature
  valid (Microsoft WHQL). It exports the D3D12 entry points (Init_ProjectID, GetCapabilityParameters, CreateFeature,
  EvaluateFeature, ReleaseFeature, Shutdown1). The driver also ships `nvngx_dlssg.dll` (frame generation; not used) and
  `ngx-builtins\nvngx_dlssd.dll` (ray reconstruction 310.9.0; not used). **No `nvngx_dlss.dll` (Super Resolution) in the
  driver.**
- DLSS SR as NVIDIA's updater placed it: `C:\ProgramData\NVIDIA\NGX\models\dlss\versions\20318480\files\160_E658700.bin`
  = nvngx_dlss 310.9.16, NVIDIA-signed (valid). Whether NGX loads it for a process with no `nvngx_dlss.dll` beside it is
  what stage (a) shows first.
- `nvngx_dlss.dll` in installed games: two third-party copies (a repack's 3.1.11, an OptiScaler bundle's 310.9.16), both
  NVIDIA-signed; not sources we should use.
- **Possibly missing: `nvngx_dlss.dll`** (only if NGX will not take the updater's copy). Official source: NVIDIA's DLSS
  SDK (github.com/NVIDIA/DLSS, `lib/Windows_x86_64/rel/nvngx_dlss.dll`) or the Streamline SDK; licence: NVIDIA RTX SDKs
  licence (redistributable with an application under its terms). Owner's decision; nothing downloaded.
- No NVIDIA application id needed: NGX's `Init_ProjectID` takes a project id we make up (custom engine).
- The NGX API structures are not on this PC (no SDK headers). The few needed are declared by hand; the parameter
  object's vtable order was read from NVIDIA's own code (the DLSS DLL reads "Jitter.Offset.X" through slot 0x70 =
  Get(float), "Color" through 0x40 = Get(void*), sets "OutWidth" through 0x20 = Set(unsigned)): overloads in reverse
  declaration order, as MSVC lays them out. Init's argument order read from `_nvngx.dll`'s entry code.

## 4. Plan

- **(a)** `VICTORY_DLSS=quality`: at device creation load `_nvngx.dll` from the NGXCore path (signature checked), Init
  with a project id, read SuperSampling.Available / FeatureInitResult, ask the Quality render size for the title's output
  (expect 2560x1440 for 3840x2160, 1280x720 for 1920x1080), create the DLSS feature on our device in a list of our own.
  Proven by log lines; no picture change. Every NGX call in `crates/victory-gpu/src/dlss.rs`.
- **(b)** Series S first (the title already calls FidelityFX): our `ffxDispatch` in front of the title's records one DLSS
  evaluate at that place of the title's list (written into the thin stream in order), from the title's own colour,
  depth, motion vectors, jitter, scale and flags into the title's own output; bindings restored after. Captures; switch
  off = the import is bound exactly as today. Series X needs renderer 7 (Darner's patch, same 2/3 scale): proposed as (b2).
- **(c)** (not started without your word) the scene smaller: renderer 7 + the scale constants (Balanced/Performance at
  4K, or Quality at a 1440p output with the UI patches), every dependent pass following the title's own size code.
- **(d)** captures vs `fault-sites\prison-reference` stills, sign/scale knobs for jitter and motion vectors, card time
  per frame (pass times), p99 and missed frames.

Risks: motion-vector scale/sign (knobs as Darner has), jitter sign (knob), the heat-haze pass's wrong motion (smears),
passes that assume full size (Series X UI and pause map: Darner needed UI pool patches for a 1440p output), the interface
is drawn after the upscale on both profiles (fine for SR), ray tracing passes at scene size (they follow the scene), card
memory (DLSS feature at 4K about 100-300 MB, GUESS), the thin stream (the evaluate must run in the list's order),
DLSS changing the list's descriptor heaps and root signatures (we must restore ours), and NGX's own updater possibly
contacting NVIDIA when we initialise (driver behaviour as for any DLSS game; cannot be turned off from the API as far as I
know).

## Does NGX go online when we initialise it? (for the owner's decision, lead's question of 2026-12-03)

No DOCUMENTED NGX parameter or path option that keeps its updater offline is known to me (the DLSS SDK documents none
that I remember; Streamline's `eAllowOTA` preference only decides whether Streamline itself calls NGX's
`NVSDK_NGX_OTA_UPDATES_*` functions, which we never call). What the driver's NGX core itself says (READ from the
strings and code of `_nvngx.dll` 32.0.16.2101, not documented by NVIDIA, behaviour not yet observed):
- It can start NVIDIA's updater `nvngx_update.exe` (`-api update -cmsid ...`) to fetch newer DLSS files for a project.
- It has the message "app ships no %ls snippet and has no override enabled - not launching the NGX Updater". We ship no
  `nvngx_dlss.dll`, so for us it should NOT launch the updater, unless an override is on for victory.exe (the NVIDIA app's
  "DLSS Override" for that program). Its other messages ("unable to launch NGX Updater ... Can only use files that have
  already been downloaded to the cache") suggest the cached copy in ProgramData is still used.
- An environment variable `__NGX_DISABLE_UPDATER` is read right before the message "OTA disabled by environment. Using
  embedded snippet only". Undocumented. Caution: "embedded snippet only" may mean the cached copy is NOT used either,
  and then we have no DLSS file at all (the driver ships none for Super Resolution).
- Observable in our run: our log callback receives NGX's own lines; "process for NGX Updater created" would show a launch,
  "not launching the NGX Updater" the opposite. I log every NGX line at info.
Options for the owner: (1) run as is (expected: no launch, by the core's own rule above); (2) also set
`__NGX_DISABLE_UPDATER=1` for the run (undocumented; may leave DLSS without its file); (3) no DLSS run.

## STATE (written at the pause of 2026-12-03 ~23:00; the owner then said "restart dlss too": work goes on, see the Log)

- Code: branch `dlss`, worktree `candidate-5080-dlss` (commit: see the Log at the end). Build folder: see the Log.
- NEVER RUN IN THE GAME: no dl- run was ever queued. Stages (a), (b2) and the 1440p evaluate are written but
  unproven in the title. The owner's OK for NGX going online at init was given (lead, 2026-12-03); Series S runs are
  forbidden (owner); only Series X.
- Tested by unit tests only (results in the Log): NGX result names, FFX->DLSS flag and state mapping, the feature size
  rule (`fitted`), the multiplier knobs, the NGX core found and its signature valid offline (reads the file only), the
  thin-stream op taken out once and never split, the FidelityFX description layouts and the chain walk, the context
  clamp rule, the Series X sites (UI pool size, cave jump there and back, sizing jump, all-or-nothing) and their stock
  bytes against the retail exe (read-only).
- NOT tested: anything of NVIDIA's actually loaded or called (Init_ProjectID, the capability names, the hand-declared
  parameter vtable, CreateFeature/EvaluateFeature), whether NGX loads the updater's DLSS copy from ProgramData for us,
  the evaluate's states/bindings in a real list, jitter and motion-vector signs, the 1440p output's UI/pause map.
- NEXT STEP for whoever picks this up: one Series X run with the build named in the Log:
  `powershell -File fault-sites\tools\dl\dl-run.ps1 dl-x1-prison -Build <build> -Extra "VICTORY_DLSS=quality;VICTORY_DLSS_OUTPUT=2560x1440" -Seconds 240`
  then `bash fault-sites/tools/dl/dl-read.sh dl-x1-prison`. Read in order: stdout `dlss` line (places changed or why
  not); `DLSS: the driver's NGX core loaded`; `NGX started on our device?` (which SDK version took); `DLSS Super
  Resolution on this PC` (Available=1; FeatureInitResult 0xbad00004 = no DLSS file found: then stop and ask the owner,
  the only official source is NVIDIA's DLSS SDK); `render size for this output` (expect 1707x960 for 2560x1440);
  `a feature was made on our device` (stage a); NGX's own lines on the updater (note what it did: lead's request);
  `the title made its FidelityFX upscaler` (clamped=true, asked 1706x960->2560x1440); `the first upscaling evaluated`
  (formats, states); the 5-second `DLSS since the start` counters (evaluated vs failed); captures vs
  `captures-lead-bench-x-prison` (same frame numbers) and `fault-sites\prison-reference`. If the parameter vtable
  were wrong it shows as a crash or failed calls at the first Set/Get: the order was read from NVIDIA's DLSS code
  (see section 3), not from headers.
- Known gaps: a dispatch DLSS does not take on the shrunk Series X context runs nothing (the output keeps its last
  picture; Darner had a bilinear fallback); the Series X arena window/readback offsets may move with a 1440p output
  (section "What assumes the 4K output", item 7); captures are half size (1280x720 at a 1440p output).

## For the owner: what DLSS still needs (2026-12-04), three routes

NGX (the driver's runtime) started on our device, but found no DLSS Super Resolution file for us (run dl-x1-prison).
It looks for `nvngx_dlss.dll` in the folder of the program that called it (NGX's log: "called from module victory.exe
at E:\crash\victory-scarlett-5080-runs\dlss-1"), then in its own cache under ProgramData under two ids it gave our
project (876232C, E658703). Any ONE of these routes would give it the file; each is the owner's decision.

1. **NVIDIA's DLSS SDK (the official route).** What he provides: the file `nvngx_dlss.dll` from NVIDIA's DLSS SDK
   (github.com/NVIDIA/DLSS, folder `lib/Windows_x86_64/rel/`), put beside victory.exe in the build folder the run uses
   (e.g. `E:\crash\victory-scarlett-5080-runs\dlss-2\nvngx_dlss.dll`). Version: a 310.x release; the one NVIDIA's own
   updater already put on this PC is 310.9.16, and this driver's NGX core (32.0.16.2101) accepted interface version
   0x15 from us, so a 310.x DLL fits (a much older 2.x/3.x DLL would also load but with older models). What he would
   be agreeing to: the licence in that repository, as I recall it the "NVIDIA RTX SDKs License" (its LICENSE file at
   github.com/NVIDIA/DLSS; he should read the page itself before agreeing). Nothing is installed: one file in a build
   folder (not in our source tree, not pushed anywhere).
2. **The NVIDIA app's DLSS override for victory.exe** (no download by us; whether it works is a GUESS from NGX's own
   messages: "app ships no snippet and has no override enabled - not launching the NGX Updater", and the override
   copy `models\dlss_override\...\160_E658700` exists here). Steps he would take himself: NVIDIA app -> Graphics ->
   Program Settings -> Add -> pick `victory.exe` of the build folder -> under DLSS Override, Super Resolution, choose
   "Latest" (or a model preset) -> close the app. With an override on, NGX may also start NVIDIA's updater
   (nvngx_update.exe) to fetch files for that program: that is a download by NVIDIA's software.
3. **Copying the updater's file** `C:\ProgramData\NVIDIA\NGX\models\dlss\versions\20318480\files\160_E658700.bin`
   (NVIDIA-signed, DLSS 310.9.16) to `<build folder>\nvngx_dlss.dll`. No download, but it is a copy of an NVIDIA file
   outside the way NVIDIA delivers it; under which terms it may be used that way is not stated anywhere I have seen.

Also for him: at init NGX itself rewrote the access list of `C:\ProgramData\NVIDIA\NGX\models` ("NGX cache should now
be usable by all authenticated users", its own log line, run dl-x1-prison); it did not start its updater and changed
no file's date there.

**What would be run first once the file is there** (build dlss-2, file beside it): one Series X run
`powershell -File fault-sites\tools\dl\dl-run.ps1 dl-x3-prison -Build dlss-2 -Extra "VICTORY_DLSS=quality;VICTORY_DLSS_OUTPUT=2560x1440" -Seconds 240`,
read with `bash fault-sites/tools/dl/dl-read.sh dl-x3-prison`: expect "a DLSS Super Resolution file is where NGX looks",
"5 places changed", Available=Some(1), render size 1707x960 for 2560x1440, "a feature was made on our device" (stage a),
"feature made in the title's list", "the first upscaling evaluated" (formats and states), the counters with evaluated
rising and failed 0; captures at the frames of lead-bench-x-prison (2048 ... 6450) for the lead. Then one DLSS-off
control run with the same build and captures, then the jitter/motion-vector sign checks (VICTORY_DLSS_JITTER,
VICTORY_DLSS_MV) on stills.

## What was built (branch `dlss`)

- `crates/victory-gpu/src/dlss.rs`: every NGX call. `VICTORY_DLSS=quality` (anything else = off). At the first
  present a thread of ours loads `_nvngx.dll` from the NGXCore registry path (Authenticode checked offline), calls
  `NVSDK_NGX_D3D12_Init_ProjectID` (custom engine, our own project id, SDK versions 0x15/0x14/0x13 tried in turn,
  NGX's own log lines into ours), reads SuperSampling.Available/FeatureInitResult, asks the Quality render size for
  the presented size, makes one feature on a queue of its own and lets it go (stage a). Stage b: `upscale()` puts an
  evaluation at the place of the title's FidelityFX dispatch in its list (thin stream op `EXTERNAL`, `list::external`),
  inputs prepared as a compute shader's (alias copy, upload, depth twin), states moved for DLSS and back to the
  title's, bindings replayed after. 30 failed evaluations in a row: the title's own upscaling for the rest of the run.
  Knobs: `VICTORY_DLSS_JITTER=x,y`, `VICTORY_DLSS_MV=x,y` (multipliers, default 1,1), `VICTORY_DLSS_REACTIVE=1` (the
  title's reactive mask as DLSS's bias mask; default off), `VICTORY_DLSS_DATA` (NGX's folder; default `ngx` beside
  victory.exe).
- `crates/victory-hle/src/fidelityfx.rs`: with DLSS asked, the exe's imports of `ffxCreateContext`,
  `ffxDestroyContext`, `ffxDispatch` from `amd_fidelityfx_loader_xbox.dll` are bound to ours (`apps/victory/src/run.rs`);
  unset, the binding is exactly as before. A context asked at other sizes than 1280x720->1920x1080 (Series X with
  the renderer changed) is made at those (the shipping FSR4 refuses others, READ Darner); then a dispatch DLSS does
  not take runs nothing (the output keeps its last picture) rather than the title's FSR at wrong sizes.
- `crates/victory-loader/src/upscaler_sites.rs` (Series X only, with `VICTORY_DLSS=quality`): in the MAPPED image only
  (files on disk and the image cache untouched), every place compared with the stock bytes first, all or nothing:
  renderer selection +0x7e9421 -> 7 (FidelityFX path), its render-size code +0x28ef69a -> "quality, scaled (2/3)".
  With `VICTORY_DLSS_OUTPUT=2560x1440` (only that size is accepted): UI pool +0x247ad4a 0x4000000 -> 0x5e00000, the
  settings store +0x1d70b98 -> our code in padding at +0x55ff285 (legacy UI flag 1, legacy UI size 3840x2160, output
  2560x1440, as the Series S preset does). Checked, not changed: scaled load +0x28ef6b2, constant 2/3 +0x615d95c,
  temporal scale 2/3 +0x28f1e7e, SDR mode 3840x2160@60 +0x615c100. Stock bytes read from the game exe (read-only)
  matched Darner's description at every place (2026-12-03).

## What assumes the 4K output on Series X (READ from Darner unless marked)

1. UI memory pool (+0x247ad4a): sized for the stock layout; with a 1440p output and the legacy UI the title stopped at
   its allocator's check (int3 +0x56a2afd). Grown (above).
2. Menu/HUD layout: without the legacy UI flag, laid out on a 2560x1440 stage with 4K content, 1.5x too large.
   Flag + legacy size written (above).
3. Pause map targets and the title's screen size (+0x92d7924) follow the legacy UI size: kept 3840x2160.
4. SDR display mode stays 3840x2160 (the layout size); our layer also still reports a 3840x2160 display.
5. Outputs other than 2560x1440: wider ones broke the picture past 2560 columns (seam at 74.4 %, ghosted half-head);
   other shapes made smaller UI targets and stopped at +0x247af2d. Only 2560x1440 accepted here.
6. Settings preview panels' viewport (+0x58048d4) loads the legacy UI size: right with the flag set (left stock).
7. (OURS, a risk, not seen yet) the Series X bench settings name fixed offsets in the title's 2199 MB render-target
   arena (`VICTORY_WC_ARENA_WINDOW`, `VICTORY_DEMAND_READBACK`, diag-only copy-back saving); smaller targets may move
   what lies there. A first 1440p run uses them as every X run does; if the picture shows faults, try without.

## Log
- 2026-12-03: stage 0 written; worktree `candidate-5080-dlss` made (branch `dlss` from chainscan b4c94cc).
- 2026-12-03: lead: go on with (a)/(b), Series S first, output size a parameter; NO game run with VICTORY_DLSS until
  the owner answers on going online; only NVIDIA's driver/updater files; no renderer patch, (b2) or (c) without word.
- 2026-12-03: owner: Quality at a 2560x1440 OUTPUT on Series X; (b2) and (c) allowed (in memory at load, stock bytes
  checked); NGX going online at init: "Yes, that's fine"; then "no more series s tests" (Series X only).
- 2026-12-03 23:47: build `dlss-1` (victory.exe sha256 82d87e0c...aa0de), commit `22497d9` on branch `dlss`. Unit tests
  (through safe-build): victory-gpu dlss:: + list::thin:: 17 passed, victory-hle fidelityfx:: 5 passed,
  victory-loader upscaler_sites:: 6 passed (incl. every Series X place's stock bytes in the retail exe, read only).
  No build warnings in the new code.
- ~23:00 paused by the owner ("everything native"), then "restart dlss too": work goes on; dl- back in the queue.
- 2026-12-04 ~00:20: my first queueing of dl-x1-prison was invisible to the others' queue scan (dl-run.ps1 called
  run.ps1 inside its own process, whose command line reads "dl-run.ps1": run.ps1 only counts "\run.ps1 <label>").
  Stopped it (it held nothing) and requeued with run.ps1 in a process of its own, as route-run.ps1 does now.
- 2026-12-04 01:02-01:08 RUN dl-x1-prison (dlss-1, Series X, prison, VICTORY_DLSS=quality, VICTORY_DLSS_OUTPUT=2560x1440,
  240 s; complete, exit 0). MEASURED in its log:
  - (b2)+(c) load: "5 places changed in memory"; the title presented 2560x1440; it made its FidelityFX upscaler asking
    1706x960 -> 2560x1440, flags 0x29 (HDR, inverted depth, auto exposure), clamped to the shipping sizes (made, code 0);
    its dispatches: render 1706x960, output 2560x1440, motion_scale 1,1, near 10000 / far 0.15, fov_y 0.583.
  - (a): the driver's NGX core loaded (signature checked); Init_ProjectID SUCCEEDED at SDK 0x15; our hand-declared
    parameter calls returned sensible values. DLSS Super Resolution NOT AVAILABLE: Available=0, FeatureInitResult
    0xbad00004 "feature not found". NGX's own lines: it maps our custom-engine project to cms id 876232C and looked
    for `160_876232C.bin` and `160_E658703.bin` in `ProgramData\NVIDIA\NGX\models\dlss\versions\0\files` (and
    beside victory.exe for nvngx_dlss.dll): none there. The updater's DLSS SR copy on this PC is filed as
    `160_E658700.bin` (versions\20318480): NGX does not take it for our project.
  - Consequence: every FidelityFX dispatch went untaken ("left_to_the_title" ~2000) and on the shrunk context nothing
    ran: the scene was never upscaled; captures are black (the black-frame watch saved 889 of them, 137 MB, in
    captures-dl-x1-prison). Timing meaningless (cold pipeline start too).
  - What NGX did at init (lead's request): read its config and project mapping files in ProgramData; "updated access
    control list for NGX cache (NGX cache should now be usable by all authenticated users)" on
    C:\ProgramData\NVIDIA\NGX\models (NGX's own doing, at its init); opened the NVIDIA "override" shared memory;
    loaded the snippets it found for other features (dlisp, vsr from the cache; frame generation nvngx_dlssg 310.2.1
    and ray reconstruction nvngx_dlssd 310.9.0 from the driver) - loaded only, we use neither; wrote its logs to
    dlss-1\ngx\. NO updater launch line, no nvngx_update process seen after, no file under ProgramData\NVIDIA\NGX
    changed (mtime) since 00:55. NvAPI_DRS_FindApplicationByName -166 (no driver profile for victory.exe).
- MISSING FILE (stop, lead's rule): `nvngx_dlss.dll`, DLSS Super Resolution, for NGX to find either beside victory.exe
  or in its cache under the ids above. Official source: NVIDIA's DLSS SDK (github.com/NVIDIA/DLSS,
  lib/Windows_x86_64/rel/nvngx_dlss.dll), NVIDIA RTX SDKs licence. Not downloaded, not copied; the owner decides.
  (Not done, for the record: copying or renaming the updater's 160_E658700.bin; using another product's NVIDIA app id;
  turning on the NVIDIA app's DLSS override for victory.exe - each is a copy or a settings change only the owner may
  allow.)
- 2026-12-04 01:40 SHARED TARGET HAZARD (found by dlss-2's first build failing; lead confirmed: one fingerprint set of
  victory-* in target\all\diag for all worktrees; crates without a build.rs, victory-loader first, are exposed).
  Consequence for others: my dlss-1 build (target\all, 23:25-23:29 on 2026-12-03) put MY victory-loader there; builds
  of other worktrees made after that and before someone rebuilt victory-loader (somewhen before 01:35) may have linked
  it. What it is: chainscan b4c94cc's victory-loader plus ONE new module (`upscaler_sites.rs`) and its `pub mod` line;
  no other line of victory-loader differs (git diff b4c94cc 22497d9 -- crates/victory-loader). That module has no
  static, no initialiser, reads no environment by itself; its functions run only when called, and the only caller is
  my apps/victory/src/run.rs, behind VICTORY_DLSS=quality AND the Series X profile. Another branch's victory.exe that
  linked it never calls it (its run.rs has no such call): nothing of mine runs there, no scan, no stock-bytes check, no
  patch. What such a build WOULD lose is its own branch's victory-loader changes, if it has any against b4c94cc
  (replaced by chainscan's without a compile error wherever its app's calls exist in both).
  From now on my builds use their own target folder (runs\target-dlss); dlss-2 rebuilt there, every workspace crate
  compiled from this worktree.
- 2026-12-04 01:51: build `dlss-2` (own target folder runs\target-dlss; victory.exe sha256 d1afcd92f37418c1...),
  commit `f964f55`. Tests: 18 + 5 + 6 passed. With VICTORY_DLSS UNSET nothing of this runs (by the code): `mode()` is
  None, so run.rs binds every import with the same resolver as before, the Series X places are not called, NGX is
  never loaded (`output_known` returns at its first line), `dlss::upscale` and `list::external` are never reached,
  no EXTERNAL op is ever written into a stream. (A run with it unset was not made: the lead's limit of one run.)
- 2026-12-04 04:12 RUN dl-x2-prison (dlss-2, Series X, prison, VICTORY_DLSS=quality + VICTORY_DLSS_OUTPUT=2560x1440,
  180 s; complete, exit 0): the fallback. MEASURED: stdout "dlss Series X: nothing changed (... no DLSS Super
  Resolution file where NGX looks for it ...); the title's own temporal pass stays" (the message's prefix "no NGX core"
  is worded loosely: the core is there, the file is not); the title presented its own 3840x2160; "NGX not started";
  no NGX line, no nvngx.log written (dlss-2 has no ngx folder). Captures in captures-dl-x2-prison (half size,
  1920x1080; the listed ones 2048, 2825, 3450, 3950, 4450): frame-3450 shows the cell scene with its HUD prompt (for
  the lead to judge). Timing not usable (cold pipeline start, captures every 8-16 frames: the capture set saves far
  more than the listed frames, cause not looked into). The FidelityFX imports are still bound to ours with the switch
  set (harmless: the stock Series X renderer never calls them).
- 2026-12-04: STOPPED on the lead's word: no further builds or runs until he messages. Waiting on the owner's choice
  of route (section "For the owner").
- 2026-12-04 (morning): OWNER'S YES (lead's message): "download nvngx_dlss.dll from NVIDIA's official DLSS SDK on
  GitHub and accept the NVIDIA RTX SDKs licence". The LEAD downloaded it: nvngx_dlss.dll 310.9.16 from
  github.com/NVIDIA/DLSS commit 9981c6350dc5, 58,956,912 bytes, SHA-256 d00b5b0a...6123e, in
  runs\nvidia-dlss-sdk\ (with LICENSE.txt and his note), copied by him into dlss-2. I checked (read only): signature
  valid (NVIDIA Corporation), 310.9.16, the same hash. Rules: test build folders only (I copy it into later dlss-N
  from nvidia-dlss-sdk), never committed, never in target\ship or target\release, nothing else downloaded.
- Queued dl-x3-prison (dlss-2, DLSS on, 2560x1440, 240 s). Building dlss-3 = dlss-2 + two diagnostics: the address
  space before/after NGX starts (Darner's warning: NGX 36,864 MB + CUDA 20,480 MB at fixed addresses in its window
  [4 GiB, 128 GiB); ours gives title memory [4 GiB, 1 TiB)) and pass-time stamps around the DLSS evaluate
  (VICTORY_PASS_TIMES=1: "DLSS evaluate (NGX)" next to CS_TAA2_Resolve). dl-run.ps1 no longer sets
  VICTORY_CAPTURE_WORLD (it saved every 8th frame).
- 2026-12-04 04:55-05:02 RUN dl-x3-prison (dlss-2 + the SDK's nvngx_dlss.dll, Series X, DLSS on, 2560x1440, 240 s;
  complete, exit 0, forced shutdown at the end). MEASURED: preflight found dlss-2\nvngx_dlss.dll; NGX Available=1;
  Quality size for 2560x1440 = 1707x960 (range 1280x720-2560x1440); probe feature made (flags 0x2) and released; NGX
  ready 7.5 s after the first present. The title's FidelityFX context 1706x960 -> 2560x1440 (flags 0x29, clamped).
  First dispatch: jitter [-0, -0], motion_scale 1,1, near 10000 / far 0.05, fov_y 0.865; textures colour 1706x960
  f10 (RGBA16F), depth f19 (R32G8X24), motion f34 (RG16F), output 2560x1440 f26 (R11G11B10F); FFX states 0xc (read)
  for the inputs, 0x2 (UAV) for the output; DLSS flags 0x4b; feature made in the title's list at 1707x960. 5579
  upscalings taken, 5579 evaluated, 0 failed, 0 left. Captures (half size) at 2048 ... 6450: frame 3450 = the cell
  window shot (ref-01-window), a 3D picture (for the lead). Frame times NOT usable: cold pipeline start (2059 pending,
  drained +172 s) and my dlss-3 compile beside the run: median 34.2, p99 510 ms, stalls up to 10.1 s in the world's
  first minute while pipelines were made; nothing DLSS-specific logged there.
- dlss-3 (b9cc609's parent: pass times + address space) and dlss-4 = commit b9cc609 (+ jitter statistics), both in
  runs\target-dlss, tests 18+5+6 each. nvngx_dlss.dll copied by me into dlss-4 from nvidia-dlss-sdk (hash checked).
  dl- is now first in the queue and on the quiet list (lead). Queued: dl-x4-prison (DLSS on, VICTORY_PASS_TIMES=1,
  300 s) and dl-x5-prison (DLSS off, same build and settings, 300 s).
- RUNS dl-x4-prison (DLSS on) / dl-x5-prison (off), dlss-4, VICTORY_PASS_TIMES=1 (lead: pass times make per-list
  query heaps on Series X, +3.9 GB, card ~99 % busy: their fps 10.2 / 7.1 are DISTORTED; only card ms and pictures
  count, against each other). DLSS evaluate 0.69-0.70 ms a frame (longest 0.70-0.86) at the 2560x1440 output;
  CS_TAA2_Resolve 0.37-0.52 ms (longest 0.65-1.65) at the 4K output. Jitter: 3412 of 3615 dispatches jittered,
  x -0.32..0.49, y -0.42..0.45 (render pixels). Address space while NGX started (x4): new 69,632 MB at 64 GiB,
  20,480 MB at 132 GiB (Darner's CUDA figure), ~7 GB twice inside [4,128 GiB) (maybe the title's own, made meanwhile),
  1, 6, 8 GB elsewhere; largest free in [4 GiB, 128 GiB) 69,227 -> 1,232 MB; in our [4 GiB, 1 TiB) 696,538 MB left;
  no refused XMem allocation. Both ended within the harness's 10 s.
- dl-x3's forced_shutdown: the harness's timed close; the title suspended and our layer ended it (library saved,
  trace flushed, TerminateProcess(self, 0) -> exit code 0); the process then outlived the 10 s wait and the harness
  killed it. NGX is never shut down by us (no Shutdown call); x4/x5/x6/x7 ended in time.
- CLEAN PAIR dl-x6 (on) / dl-x7 (off), dlss-4, warm (0 pending), no pass times, no captures, 300 s each:
  on: 30 fps, median 33.3, p95 51.4, p99 83.9, p99.9 429.8, longest 950 ms, >35 ms 22.3 %, >100 ms 0.69 %, card busy
  median 70 %, card memory median 12.5 GB (max 13.8) of 14.8 GB. off: 30 fps, 33.4 / 55.8 / 84.9 / 132.5 / 239 ms,
  25.4 %, 0.50 %, busy 81.5 %, 13.6 GB (max 13.7) of 14.9 GB. DLSS frees ~11 points of card time (~3.8 ms) and ~1 GB.
  The on-run's long stalls: 21 of 47 over 120 ms at frame % 64 == 2 = the VICTORY_CHAIN_PRIORITY repeated thread scan
  on the presenting path (my wrapper lacked VICTORY_CHAIN_PRIORITY_SCAN=aside, which route-run.ps1 sets); with NGX and
  CUDA's threads in the process it grows to hundreds of ms. Queued dl-x8/x9 with SCAN=aside.
- FAIR PAIR dl-x8 (on) / dl-x9 (off), dlss-4, both VICTORY_CHAIN_PRIORITY_SCAN=aside, warm, no instrumentation, 300 s:
  on: 30 fps, median 33.4, p95 50.7, p99 78.5, p99.9 137.3, longest 264 ms, >35 ms 23.2 %, >100 ms 0.46 %, steady
  63.4 %, card busy median 71 %, card memory 12.5 GB (max 13.5) of 14.9 GB; 10,300 upscalings, all DLSS.
  off: 30 fps, 33.4 / 48.8 / 80.4 / 213.1 / 600 ms, 20.4 %, 0.56 %, steady 69.0 %, busy 82 %, 13.5 GB.
  Pacing about equal (single runs); DLSS gives back ~11 points of card time and ~1 GB of card memory at the same
  capped 30 fps. PLAY SETTINGS: VICTORY_DLSS=quality;VICTORY_DLSS_OUTPUT=2560x1440;VICTORY_CHAIN_PRIORITY_SCAN=aside
  and nvngx_dlss.dll beside victory.exe.
- Lead merged dlss b9cc609 into branch "play" (worktree candidate-5080-play, on chainscan 5833344) -> build play-1.
- dlss-5 = commit 34bd9d8: VICTORY_CAPTURE_FULL=1 (captures at full size; unset: half size). Picture pair dl-p1 (on)
  / dl-p0 (off) queued: frames 2825 (HUD), 3450/4450/5450 (window), Esc 5600-5604, 5640/5690 (pause menu).
- PICTURE PAIR dl-p1 (on) / dl-p0 (off), dlss-5, VICTORY_CAPTURE_FULL=1, SCAN=aside, Esc held at frames 5600-5604,
  240 s each, both complete, exit 0, in time (timing not usable: captures). Full-size captures: captures-dl-p1-prison
  (2560x1440) and captures-dl-p0-prison (3840x2160), frames 2825, 3450, 4450, 5450, 5640, 5690. Matched moments only at
  3450 (window) and 5450 (cell) and the pause menu 5640/5690; 2825 and 4450 fall on different cutscene moments in the
  two runs (overview: fault-sites\dlss-sheets\overview-p1-p0.png). SHEET: fault-sites\dlss-sheets\dlss-p1-p0-sheet.png
  (tools\dl\dl-sheet.py): per row DLSS 1:1 | off scaled to 2560x1440 (what a 1440p monitor shows of the 4K output) |
  off 1:1; rows ponytail, fence mesh and people, far tower, HUD hint (DLSS run only), curly hair, ceiling lights,
  door/window edges, bunk edges, pause menu left and right. Small camera offsets remain inside matched frames. The pause
  menu opened at 1440p with "Map" selected (the map page itself needs one more A press; not captured).
- Fix after the run (in dlss-2): the load-time preflight also requires a DLSS file where NGX looks (nvngx_dlss.dll
  beside victory.exe, or 160_{876232C,E658703}.bin in the cache); without one the Series X renderer is NOT changed
  and the title keeps its own temporal pass (no black scene).
