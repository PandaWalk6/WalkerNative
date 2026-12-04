# Pipeline waits: the half-second freezes on first-met pipelines (engineer PW1, 2026-12-03/04)

Job (lead): remove the half-second freezes caused by waiting for never-seen pipelines (ST1's `stutter-causes.md`:
26 of the 33 gameplay frames over 300 ms of `st-trace1-x-city`). Scalpel, behind switches that are off by default.
[M] measured, [I] inferred, [code] read. Written as the work goes; the verdict is at the end.

## 1. Why the wait exists, and what is there already [code, logs]

- **The wait.** Decision 0007 moved host-pipeline making off the title's recording threads onto workers (a first world
  frame wanting 1,200 new pipelines took more than 30 s and the title's watchdog ended the run). A first use queues
  the pipeline and waits for it within a budget per title frame, so cheap ones (menus, one-off passes) are there at once;
  past the budget the draw or dispatch is dropped, as an untranslated one is (`pipeline\make.rs` module docs, `ready()`,
  `wait()`). Since the translating threads (`victory-list-N`) translate the title's lists, the wait now sits on them:
  the list cannot finish, `victory-submit` idles (`queue\behind.rs` serve), the present is held, the title's threads stop.
- **500 ms.** The upstream default (`wait_budget()`). `play-3070.ps1` sets 20 ms in its 3070 block (:118) and 500 for
  `-GpuProfile RTX5080` (:183), the owner's launcher's profile (not in git; origin not recorded). Earlier change: the
  budget is shared by all threads (`VICTORY_PIPELINE_WAIT_SHARED`, after runs 34-49 waited 2.5 s a frame, five threads x
  500 ms). Passes over the screen and the title's one-shot set-up work get 10 s (`VICTORY_SCREEN_WAIT_MS`,
  `VICTORY_BAKE_CHAIN`): dropped, they are lost for good (lamps for a whole run; faces in `missing-heads.md`).
- **The budget has no memory and leaks across the title's frames.** It is keyed by `frame::current()`, which advances
  when the title BEGINS a frame; the title runs a frame ahead of our translation, so one list piece can wait under two
  numbers (rec 2563582 of T3: 503 + 502 ms before the present it held, `fv691.txt`). And nothing remembers that a
  pipeline was waited for already: a pipeline that takes 4 s costs about eight frames of 500 ms.
- **What a dropped draw looks like.** The object or effect is not drawn in that frame; there is no stand-in. A pass
  drawn every frame comes back when the pipeline is made; one-shot work (bakes, character set-up, lighting tables)
  is lost until the title redoes it. In the T-events every 500 ms frame dropped those draws anyway after its wait.
- **What exists to make pipelines before they are needed.**
  - the used list `pipelines\early-pipelines.txt` (4,449 keys at the traced run's start): every pipeline a draw asked for
    in any earlier run (`library::note_used`, saved by the workers at most every 20 s, when the queue drains and at
    exit); the next run starts those at the title's CREATION of them (`make::early`), i.e. during loading;
  - the pipeline library `host-pipelines.bin` (95 MB here) and the stored static-sampler blobs (graphics only, bench
    setting `VICTORY_STATIC_SAMPLER_BLOBS=graphics`); compute pipelines with static samplers are made again every run
    (`VICTORY_SAMPLERS_MADE=1`), from the used list during loading;
  - the book `known-pipelines.bin` (88,825 pipelines the title has created) and `victory warm` (driver cache / with
    `--store` the library): the owner's launcher runs `warm --used` (only what earlier sessions drew); route runs warm
    nothing;
  - the makers: 10 workers (two thirds of 16 logical processors) + 2 for passes over the screen, at
    THREAD_PRIORITY_LOWEST (`VICTORY_PIPELINE_LOWEST`), below the title and far below our chain threads, which the
    route's `VICTORY_CHAIN_PRIORITY=2` runs at TIME_CRITICAL; slow lane off (`VICTORY_PIPELINE_SLOW=0`).
- **Why the T-pipelines were not in it.** No earlier run had drawn with them (ST1: none of these shaders in any other
  route run's log). Since `st-trace1-x-city` they ARE in the shared used list: the next runs start them during loading,
  which is why a warm cache hides the freezes.

## 2. How long they take, and why seconds [M, `st-trace1-x-city` log; `tools\pw\unready.py`]

`unready.py` lists the pipelines first bound in play whose host pipeline was made after the bind: 30 had shaders
translated only after their first bind (never seen), the rest were known ones created by the title moments before use.
- Not queueing: the 5-second report around T1/T3 says "pipelines pending: 0 distinct ... workers busy 0 of 12".
- From first bind: translation +0.01-0.44 s (fresh shaders), then the host pipeline 0.25-3.9 s later:
  `CS_UpdateAttachMeshParticles` translated +0.36, made +4.28 s; `CS_Emit_Dynamic_Model_EdgeHashGrid` +0.44 / +1.09;
  ped mesh skins (`MSNC_VS_PedTransformSkinD_Packed` + pixel, 3 static samplers) 0.95-2.0 s when four came together
  (683 s) and 2.3-3.8 s when eleven came together at 699 s on ten workers (the VFX skins then stood "queued" and took
  0.72-0.86 s against 0.25 s at 683 s).
- PB's priming measured cold driver compiles of our translations at a median of 2.7 s (graphics) / 3.2 s (compute),
  p99 45 s (`pipelines-ahead.md` 1d).
- Whether the LOWEST-priority workers are starved during a compile is not in the log: the pwait build logs, per
  pipeline a draw asked for before it was made, translation and compile wall time and the worker's processor time.

## 3. What was built (branch `pwait`, worktree `candidate-5080-pwait`, from chainscan 10dc357)

All off by default. In `pipeline\make.rs` unless said.
- `VICTORY_PIPELINE_HURRY=<n>`: a pipeline a draw asks for goes to the FRONT of the requests (the frame asking now waits
  for it now), and the worker making it runs at THREAD_PRIORITY_NORMAL (the title's base) instead of LOWEST until it is
  made, at most n workers at once (raised by the waiting draw if a worker has it, or by the worker that takes it).
- `VICTORY_PIPELINE_START_IN_PLAY=1`: a pipeline the title creates after the first present of 1,000 draws is started at
  creation in a lane of its own (after all other kinds, at most half of the workers).
- `VICTORY_PIPELINE_WAIT_ONCE_MS=<ms>`: the most one pipeline is waited for over the whole run; past it, its draws and
  dispatches are dropped at once until it is made. Passes over the screen and one-shot set-up work keep their 10 s.
- `VICTORY_PIPELINE_FRAME_MS=<ms>`: the budget of all other draws counted between two of OUR presents, over all
  threads (in place of 500 ms per frame the title begins).
- Diagnostics (log lines): "first bind" gains `created_ms_ago`, `made`, `created_in_play`; per pipeline asked for before
  it was made, at its making: "a pipeline a draw asked for before it was made is made (PW1)" with state at the ask,
  created->ask, ask->picked, ask->made, translate, compile, worker processor time, raised, waits, waited ms, asks
  skipped without a wait, draws dropped; a 5-second line "pipelines (PW1)" (created, created in play, started in
  play, workers raised).
- Test only: `VICTORY_PIPELINE_UNSEEN=<shaders+shaders,...>` (the reproduction, section 4) and
  `VICTORY_PIPELINE_CAPTURES=<n>` (with `VICTORY_CAPTURE`: a picture 3 presents after a pipeline's first drop in play
  and 3 after it is made; `capture::ask`).

Prior art (ideas only, read, no code taken): foxhound ef0b06b (`buildwatch-study\buildwatch-findings.md` idea 2: no
re-wait, waited pipeline to the front, one frame-wide cap; their stated cost "a few frames of a missing object instead of
a freeze"; the study records no measurement of the fix and nothing that went wrong after it); Darner (`darner-study`:
`DARNER_PIPELINE_WAIT_ONCE_MS`, `DARNER_PIPELINE_BOOST` raising the maker while a draw waits, `DARNER_PIPELINE_WAITED_FIRST`;
their warnings: cutting the waits of compute dispatches left a cold run's shadowed surfaces black (#2580, reverted);
dropped draws made "whole stands of trees" vanish for about a second, so they now wait for every draw by default).
Credited in `make.rs` (`wait_once`). The lead's note: Darner raises the NVIDIA shader heap (512 MiB -> 1-2 GiB) after
device losses 0x887A0005 at 2,100-2,700 pipelines with ray tracing; every PW1 run log is checked for a device loss.

## 4. The reproduction

A warm cache hides the freezes, so the runs treat the 30 never-seen pipelines of `st-trace1-x-city` as unseen
(`VICTORY_PIPELINE_UNSEEN`): not started from the used list; their shaders translated without the translation cache
(and not written to it); made by the driver without the library or a stored blob (and not stored); and with one unused
root constant of the process's own in their root signature, so that the driver's own disk cache (which met them in
the traced run) cannot answer either. Each run uses its own cache folder `pw-caches\<label>`, made by
`tools\pw\pw-cache.sh` from one snapshot `pw-caches\gold` of the shared `cache-async-study`.

The cache copy shares file contents with the original (hard links), so every write a run makes into it was checked
[code]: the book `known-pipelines.bin` / `known-shaders.bin` is appended in place (`known.rs` flush) -> COPIED; the used
and slow lists are written then renamed (`library::write_atomically`) -> copied anyway; the library is serialised to
`host-pipelines.tmp` and renamed over (`library::save`, `replace_library`), and only ever mapped read-only; stored blobs
`write_atomically`; translations `victory-pipeline\src\cache.rs:62` (create-new staging file, then rename); image dlls
`victory-loader\src\publish.rs` (staging, then rename); the static-sampler list `static-samplers.txt` is written in place
but only with `VICTORY_SAMPLER_ORDER=1` (off in these runs) and is copied anyway. So a hard link is never written
through; stray staging files are not linked.

Made (safe-build 00:27-00:49): `pw-caches\gold` from `cache-async-study` (167,941 files; only
`launcher-shaders-verified.txt` not carried over), then `pw-base1-x-city`, `pw-fix1/2/3-x-city` from gold.
Build `pwait-1` = commit 1b600d4 (sha256 0da2ed39...4b61e), 15 pipeline unit tests pass. Runs go through
`tools\pw\pw-run.ps1 <label> <build> [more]` (route-run.ps1, 720 s; the unseen list, own cache, captures).
Runs are `-Seconds 600` (play-3070's most; the score starts 60 s after the scene, so a run reaches ~720 s after the
first present, as the traced run did). Build folders (lead's rule of 2026-12-04, `tools\BUILD-FOLDERS.txt`):
`pwait-1` and `pwait-2` (39d5fac: + the "not asked for again" line) were built in the shared `target\all`, so their leaf
crates without a build.rs (victory-loader, victory-pipeline, ...) may be another branch's; the branch changes only
victory-gpu (`git diff --stat chainscan -- crates apps`: capture.rs, host.rs, pipeline.rs, pipeline/{host,library,
make}.rs), which is rebuilt per worktree. To keep base and fix comparable, every PW1 run uses the same exe `pwait-1`;
`pwait-2` is not used. Later builds: `target-pwait`.
Reader: `python tools\pw\pwreport.py <label> [--from S]` (frames over 150/300 ms without picture-save frames, the
pipeline lines before each, the PW1 account per pipeline, frames during raised compiles).

## 6. Run 1 `pw-base1-x-city` (pwait-1, all fixes off, the 30 listed unseen; 02:04-02:16 local) [M]

Complete, exit 0, no device loss. Start: 906 pipelines pending at play, queue drained +57 s ("cold start"): the
NVIDIA driver's disk cache is per executable and `pwait-1` had never run, so the ~369 static-sampler compute pipelines
made every run were compiled cold (library 1,819 loaded, translations 0 misses: our caches were warm).
- **The route did not repeat.** Of the 30 listed first visits only one was asked for (7ce179c7 at 160 s: 1,495 ms to
  make, 6 waits = 2,550 ms summed over threads, two frames of 517 ms). The replay diverged: at 677 s the player threw a
  grenade (frame 14446: the throw prompt) and died (14462: "wasted"); the T-event effects were never drawn.
- It met first visits of its own instead. After 120 s, 813 pipelines were first bound: 742 made already, **71 not made at
  their first bind, created by the title a median 309 s before** (10 % 121 s, 90 % 693 s); only 26 first binds in play
  were of pipelines created in play. So the title creates them at load: starting pipelines created in play
  (`START_IN_PLAY`) cannot help, and the time to make a first visit exists, minutes of it, but nothing tells which of the
  84,000 created will be drawn.
- **Why seconds, answered:** in play the worker's processor time during a compile equals its wall time (CS_Tree_BatchCull
  1,684 ms wall / 1,938 ms processor; PropFoliageSkinDeferredFire 2,112 / 2,062; 7ce179c7 1,417 / 1,328): the driver's
  own compile of our translated code, on the worker, not queueing and not starvation. Starved only during loading
  (63 s: 929 ms wall, 328 ms processor; 66 s: 802 / 641). Translation from our cache 1-461 ms.
- Frames, 120-719 s, picture-save frames left out (31): 12,824 frames, median 38.7 ms, p99 142.9, longest 988; over
  150 ms 105 (21.7 s); **over 300 ms 7 (3.5 s), four of them pipeline waits**: 456 ms (140 s, a known pipeline created
  just before use), 517 + 517 ms (161 s, the unseen 7ce179c7), 988 ms (678 s: fire and tree pipelines, six waits on
  several threads summing 2.9 s; the per-frame budget did not bound the frame).
- Waited in all: 11.5 s over 100 pipelines asked for before they were made.
- Picture (captures 14446-14462, viewed): the frames around the 677 s drops show the grenade throw and the death screen;
  no missing object can be told apart in them (fire not yet burning in 14446).

Consequence for the method: a list of one run's first visits is not a reproduction; and a second run of the same exe
finds this run's first visits in the driver's cache. `pwait-3` (fac5d70, own target folder) adds `VICTORY_PIPELINE_UNSEEN`
`new` (every pipeline not in the used list is made with the per-run root signature, so the driver's cache misses it in
every run) and `share:N` (1 in N used pipelines, by key, made as unseen: first visits spread over whatever the run
draws). Passes over the screen and one-shot set-up work are never made unseen. Base and fix then run on the same exe.

## 7. Runs 2 and 3: the same first visits, without and with the fixes (pwait-3 = fac5d70, sha256 71d429e7...a509)

Both: `pw-run.ps1 <label> pwait-3 [...] -AlsoUnseen "new,share:8"` (the 30 listed, every pipeline not in the used list,
and 1 in 8 used ones made as first visits), own cache copies `pw-sbase-x-city` / `pw-sfix-x-city` from gold, pictures
around first drops and makings (`VICTORY_PIPELINE_CAPTURES=40`).
- `pw-sbase-x-city`: all fixes off (today's 500 ms per frame begun).
- `pw-sfix-x-city`: `VICTORY_PIPELINE_HURRY=2;VICTORY_PIPELINE_WAIT_ONCE_MS=100;VICTORY_PIPELINE_FRAME_MS=100`
  (`START_IN_PLAY` off: run 1 showed first visits are created at load, a median 309 s before their first draw).
Known bias: pw-sbase is pwait-3's first run (the driver's cache is cold for the ~369 static-sampler compute pipelines
made at every start), pw-sfix its second (warm for those): start-up only; first visits are cold in both (`new`, `share`).
Counted from 120 s.

### Run 2 `pw-sbase-x-city` (fixes off; 04:30-04:42 local) [M, `pwreport.py --summary`]
Complete, exit 0, no device loss. 311 pending at play, drained +33 s.
- 12,313 frames (120-720 s, 6 picture-save frames left out), median 37.6 ms, p99 192.4, longest **1,735 ms**.
- **over 300 ms: 63 frames (32.3 s), 56 of them pipeline frames (27.8 s)**; over 500 ms 34 (20.1 s), 29 pipeline;
  over 150 ms 197 (58.6 s), 84 pipeline. ("Pipeline frame": overlaps the first-ask-to-made time of a pipeline some
  draw waited for, or has a first drop in the 1.5 s before it.)
- 141 pipelines asked for before they were made (132 unseen): ask->made median 364 ms, p90 911, max 6,027; compile
  median 272 ms, p90 1,020, max 5,886, processor time p90 938 (again close to wall time); waited 50.9 s in all over 176
  waits; 980 draws dropped; 932 asks answered without a wait (budget of the frame spent).
- One-shot check: 6 pipelines whose draws were dropped were not asked for again within 3 s of being made (ped skins
  at 133, 395, 406, 432 s): with today's waits too. The fix arm is compared against this count.
- Pictures: all 40 event pictures went to the world's first frames (1350-1354): the fly-over is a white-out with
  blocky buildings while 311 pipelines (1 in 8 of the used ones on purpose, compute passes like `CS_SkyAtmosphereLUT`,
  `CS_AmbientCubeIBR` among them) are made; by 4096 the picture is normal (the player at a door). The wall lamp's glass
  at 4096 is white with black specks: no pipeline was dropped in the 10 s before that frame, so not from the waits;
  not judged further.

### Run 3 `pw-sfix-x-city` (HURRY=2, WAIT_ONCE_MS=100, FRAME_MS=100; 05:15-05:28 local) [M]
Complete, exit 0, no device loss; pending 0 at play (pwait-3's second run: the driver's cache warm for the start).
| from 120 s, picture-save frames out | pw-sbase (fixes off) | **pw-sfix (fixes on)** |
|---|---|---|
| frames / median / p99 / longest | 12,313 / 37.6 / 192.4 / 1,735 ms | 12,151 / 41.3 / 154.4 / **833 ms** |
| over 300 ms (pipeline frames) | 63, 32.3 s (56, 27.8 s) | **5, 2.1 s (3, 1.4 s)** |
| over 500 ms (pipeline frames) | 34 (29) | **1 (1)** |
| over 150 ms (pipeline frames) | 197, 58.6 s (84) | 134, 25.7 s (43) |
| pipelines asked for before made / unseen | 141 / 132 | 129 / 120 (108 workers raised) |
| ask -> made median / p90 / max | 364 / 911 / 6,027 ms | 532 / 3,587 / 14,393 ms |
| compile median / p90; processor p90 | 272 / 1,020; 938 ms | 511 / 3,586; 1,891 ms |
| waited in all / most per pipeline | 50.9 s / 2,361 ms | 11.3 s / 200 ms |
| draws dropped / asks without a wait | 980 / 932 | **4,405** / 4,300 |
| dropped, then not asked for again 3 s after made | 6 | **22** |
- The medians are not comparable (the replay's path differs; two replays differed by 8 ms of median before).
- Picture cost: 4.5x the dropped draws; 22 pipelines dropped and not asked for again (most ped and vehicle meshes, likely
  out of view by then), among them a compute `CS_InitSimBuffer` (dropped twice after its 100 ms; made 485 ms after its
  first ask: today's wait would have had it), a likely one-shot initialisation: Darner's warned class (dispatches). Not
  seen in a picture (no in-play captures: all 40 went to the start; the picture run was withdrawn for the store work).
- HURRY: not shown to help. With draws no longer waiting, more pipelines compile at once and each takes longer (above);
  frames while a raised worker compiled: median 56.8 ms (run 41.3), p90 112.6, 164 over 100 ms (those windows also hold
  new content: an upper bound on its cost). Recommendation: HURRY off; WAIT_ONCE + FRAME as the safety net, with a longer
  first wait for dispatches than for draws.

## 8. The owner's order (2026-12-04 ~05:00): "I want all pipelines loaded before play" -> "every one loaded at start"

### 8a. What "all" is [M/code/I] (sent to the lead)
- The book: 88,825 pipelines = the union of every Series S and X run (all write the same cache). One Series X run
  creates 84,312 (pw-sbase's PW1 line), 67 of them in play; the used list 4,493. Format variants: 0 made in these runs.
  Not makeable: ~1,000 ray-tracing resolves left out by name, ~200 shaders that do not translate, geometry/hull stages.
- `victory warm` without `--used` already makes ALL (resumable: warm-done.txt per fingerprint, warm-bad.txt, idle-priority
  child processes of 40). Its `--store` into the library does not scale (400 per process, the whole library written
  each time).
- Cost [I, PB's cold priming: 800 in 451 s, 400 in 172 s at 8 processes]: ~0.4-0.6 s of wall time per pipeline -> ~9-14 h
  for 88k (to be measured: first slice).
- Size [M per item]: graphics static-sampler blobs ~116 KB each (3,803 files, 442 MB), library ~50 KB per pipeline
  (97 MB); all: ~6-8 GB [I].
- Load: a stored pipeline is made again in ~9 ms (PB: median 8.9 ms) -> 84k on 10 workers ~80 s more start-up [I].
- Heap: our runs hold ~3,700 live pipelines (no ray tracing) without a device loss; 84k live at ~50-116 KB of code each is
  several GB against NVIDIA's 512 MiB default shader heap (Darner: filled at 2,100-2,700 ray-tracing pipelines; 1-2 GiB
  held 3,400+) -> "every one live" may end in a lost device unless the heap is raised [I]: the step-wise test finds it.
- Truly new pipelines still appear: pw-sbase wrote 35 new book entries late in play, pw-base1 3.
- The lead's conditions: Series X only (84,312, not the union); used first, then created in play, then the rest; resumable;
  slices only in gaps, a long block from ~07:00; on-demand loads capped at 25 ms (then wait-once) and logged; the
  step-wise "used + N" option, run only on the lead's word. The owner then decided "every one loaded at start": the
  gate loads EVERYTHING; the steps (used + 10k, 20k, 40k, all) find our real heap limit; if it fails below all, write down
  the driver profile change for the owner (0x001ABC0F shader heap) - we change no driver setting.

### 8b. Built: pwait-5 = 7c15422 (all off by default)
- `VICTORY_PIPELINE_STORE=1` (`library.rs`): every host pipeline is a file of its own (the driver's cached blob,
  `GetCachedBlob`) in `pipelines\pipeline-store-v1[-ordered-<sampler list>]`, made from it again by the driver; written
  once, atomically, by whichever process made it. Static-sampler pipelines only with `VICTORY_SAMPLER_ORDER=1` (PB's
  banding hazard otherwise). Comes before the unseen test's bypass, and the unseen root-signature nonce is off with it.
  Runs with it keep `created-<console>.txt` / `created-in-play-<console>.txt` (at most every 20 s and at exit).
- `victory warm --created <console>` (`apps\victory\src\warm.rs`): only that console's pipelines, ordered used ->
  created in play -> rest by key. With `VICTORY_PIPELINE_STORE=1` its processes fill the store; the warm's fingerprint
  includes the store, so earlier driver-cache-only warms are not taken for it.
- `VICTORY_PIPELINE_GATE=used | used,extra:<n> | all` (`make.rs`, hook in `queue::present`): once the world is on screen
  the title's presents are held (<= 900 ms each, the title's watchdog needs its frame tick; `VICTORY_PIPELINE_GATE_S`,
  300 s, in all) until every pipeline started at creation is made or loaded; `extra:n` starts n more of the console's
  list (created in play first), `all` every one the title creates. Lines: "pipeline gate: still being made or loaded"
  (pending, live count, process and card memory) every second, "pipeline gate open" (held ms, from store, made, live,
  memory). 5-second line "pipeline store (PW1)".
- Scripts: `tools\pw\pw-warm.ps1` (the route run's environment from `bench-pw-sbase-x-city\env.txt` + STORE, SAMPLER_ORDER,
  SAMPLERS_MADE; only `pw-caches\...` folders), `tools\pw\pw-slice.ps1` (cache `pw-caches\store-x` from gold if absent,
  then one slice).

### 8c. The lead's decisions after pw-sfix (05:30) and the candidate
- HURRY off. Wait-once for DRAWS only, as a rule in the code (287758a): with `WAIT_ONCE_MS` or `FRAME_MS` on, a compute
  dispatch waits as a pass over the screen does (`VICTORY_SCREEN_WAIT_MS`, 10 s a frame) and is never cut short; passes
  over the screen and one-shot set-up work wait so anyway. Draws: `WAIT_ONCE_MS=25` with `FRAME_MS=100`.
- The made line gains `missing_ms` (first dropped draw -> made); event pictures in play only, in pairs (b318f52).
- chainscan 5833344 merged into pwait (5045bb1; one trivial conflict in `make::wait`, both kept). Build `pwait-6` =
  5045bb1 (sha256 6cbf583e...371c), own target folder, 15 tests pass. Crates: victory-gpu, apps/victory (both rebuilt per
  worktree).
- Picture run `pw-pic1-x-city` (pwait-6, WAIT_ONCE_MS=25, FRAME_MS=100, UNSEEN new,share:8, 16 pictures) and store slice 1
  (`pw-slice.ps1 -Limit 1500 -Used`, through safe-build) queued 05:47.

### 8d. Picture run `pw-pic1-x-city` (pwait-6; draws WAIT_ONCE_MS=25, FRAME_MS=100; dispatches long; 05:58-06:10) [M]
Complete, exit 0, no device loss. From 120 s, 43 picture frames out: 12,279 frames, median 42.7, p99 150.9, longest 582 ms;
over 300 ms 4 (1.8 s, all pipeline frames), over 500 ms 1, over 150 ms 128. Waited 6.2 s in all.
- Draws dropped 3,051 of 89 pipelines; object missing median 1.4 s, p90 3.9 s, longest 13.5 s (ped alpha skin), vehicle
  bodies / liveries up to 8.3 s, a capsule light proxy 7.1 s. Cold compiles (pwait-6's first run): compile p90 3.7 s,
  processor p90 1.4 s.
- Dispatches on the long budget: up to 7.5 s at the world's first frame (cold start), up to 1.45 s in play.
- 29 dropped and not asked for again 3 s after made: draws only (meshes, shadows, a light proxy), no dispatch.
- Sheets: `captures-pw-pic1-x-city\sheet-1.png`, `sheet-2.png` (`tools\pw\pairsheet.py`): 8 pairs, no obviously missing large
  object (small props, particles, minimap water, debug draw, aim-mode entity masks).
- **Unexplained picture fault (reported, not judged):** the "SPIN ON THIS" laundry van is white with its livery at 2450
  and black with blocky square patches at 2456 (same place), and stays so at 2594 and 3147-3194. At 2449 the log has a
  decoration bake ("flushed deferred texture stand-ins before decoration bake") and texture warnings ("an upload of title
  memory into a texture submitted after a host copy into it"). No van pipeline was missing (its livery pipelines were made
  50 s before) and no bake pipeline was dropped. Likely the texture side; not proven; not checked with the switches off.

### 8e. Control run, bake rule, store slice 1 (06:11-06:30)
- NT1 (texture engineer) read 2449-2456: the texture warning names a reused bake TARGET whose stale upload was rightly left
  out (routine in every run); so the black is what the bake put into its target at 2449 (a bake draw or an input dropped
  or null at that frame) - not settled.
- Control `pw-ctl1-x-city` queued: pwait-6, pw-pic1's settings without WAIT_ONCE/FRAME (the old 500 ms), UNSEEN new,share:8,
  16 event pictures, plain pictures every 10 frames over 2400-2700 and every 100 up to 6000, `VICTORY_CHAIN_OPS=1` (every
  decoration bake draw with its pipeline, targets and input slots in `chain-ops.txt`). Cache `pw-caches\pw-ctl1-x-city` from
  gold.
- Bake rule (e53d69d): while a decoration bake is bound at the title's call (written-down lists, `list\thin.rs`
  set_pipeline) or translated (`draw::State::early_textures`) in the current title frame or the two before, no draw is cut
  short by the draws' safety net. Not covered: a draw translated before the bake's bind was recorded. Line "a decoration
  bake draw (PW1)" with the draws dropped near it. Build pwait-7.
- **Store slice 1 [M]:** `pw-slice.ps1 -Limit 1500 -Used` on `pw-caches\store-x` (made from gold first), 8 processes:
  **1,500 made in 129 s (11.6/s), ms each median 143, p90 1,767, p99 5,410, most 7,057; 0 failed; 1,372 store files**.
  Optimistic: the driver's disk cache is per executable and pwait-6 had compiled many used pipelines in pw-pic1. Cold rate
  (PB): 1.8/s at 8 processes. Whole: ~2-13 h. Commands: one slice `safe-build.ps1 -Shell powershell -Who 'PW1 (pipeline
  store slice)' "& powershell -NoProfile -ExecutionPolicy Bypass -File '...\tools\pw\pw-slice.ps1' -Limit 1500; exit
  `$LASTEXITCODE"`; the whole: `-Limit 0 -Jobs 12` (+ `-Created series-x` once a store run wrote that list).

- **Store slice 2 [M]** (06:41-06:47, 8 processes; my pwait-7 build ran beside its first 4 min): 4,500 more in 316 s, 0
  failed; the remaining 2,993 used ones ~270 s (~11/s), the first 1,507 past the used list (by key, never compiled by this
  exe) ~45 s (~33/s); ms each median 26, p90 1,125, p99 7,033, longest 27.6 s; store files 5,265. The pipelines no run
  drew are mostly cheap. Estimate for the Series X remainder (~78k) at 12 processes: ~40-90 min [I].
- Build pwait-7 = 6e2431c (+ the uncovered-case counter), sha256 98fe171d...b5. `pw-store1-x-city` queued (pwait-7, cache
  store-x, STORE=1, SAMPLER_ORDER=1, GATE=used, WAIT_ONCE_MS=25, FRAME_MS=100, UNSEEN new,share:8, 16 pictures; the lead
  lifted the run limit for this work).

### 8f. Control run `pw-ctl1-x-city` (pwait-6, the old 500 ms waits, same UNSEEN; 07:06-07:19) [M]
Complete, exit 0, no device loss. **The laundry van stays white with its livery** through 2460-2700 (grid
`captures-pw-ctl1-x-city\grid-2400-2700.png`; the replay on the same path, the van in view 2460-2620). So the black van of
pw-pic1 follows the safety net (one sample each way). Timing reproduces the baseline: from 120 s, 59 frames over 300 ms
(29.3 s; 58 pipeline frames), 29 over 500 ms, longest 1,050 ms; waited 53.7 s.
- chain-ops.txt: the van's decoration bake at title frames 2434-2435, one list: `MSNC_VS_BakeDecorations` + `PS_BakeDecorations`
  into a 256x256 depth target and 2048x2048 targets (f27, f28), then `CS_DecorationDilate`, then `CS_CompressBC3Mip0` x8 with
  copies into a 256x256 BC3 texture (NT1's target). In pw-pic1 the same bake was at 2449. All its pipelines were protected in
  pw-pic1 (bake geometry and BC3 compress on the one-shot list; dilate a dispatch): the difference must be in what the bake
  read. Leading guess [I]: an input texture slot null or not yet uploaded because draws that would have brought its upload
  were skipped. pw-pic1 had no chain-ops: its bake's inputs are not recorded.
- Proposed `pw-pic2-x-city`: pwait-7 (bake rule), pw-pic1's settings, chain-ops, the same dense pictures. Queued ahead of
  pw-store1 (the lead), with `VICTORY_LIST_SLOTS=name:bakedecorations,name:decorationdilate,name:compressbc`: every bake draw's
  index-picked heap slots with the title's view, the host slot ("null" if never made) and its upload queue state.
- Frame 2450 of the control is a real black frame the player sees ("a black frame after a frame that was not frame=2450,
  draws=7309"): the cut where the phone screen closes (2400-2440 phone up, 2460 the street); old waits, so not from PW1.
- Upload side [code]: `draw::State::early_textures` runs the stock pass for every bake draw whatever happened to earlier draws
  (`flush_for_bake`, then `heap_textures` with the bake's budget), except that `VICTORY_BAKE_EXACT` skips `heap_textures` when
  nothing new was noted since the last served bake.
- Store slice 3: 1,500 in 70 s (7,500 made, 6,675 store files).

### 8g. Store run `pw-store1-x-city` (pwait-7, store-x with 7,500 of the book, STORE=1, SAMPLER_ORDER=1, GATE=used,
WAIT_ONCE_MS=25, FRAME_MS=100, UNSEEN new,share:8; 12:36-12:48 UTC; moved up by the lead) [M]
Complete, exit 0, no device loss.
- Start-up: process start -> world on screen 69.1 s (control pw-ctl1 65.9 s); the gate held the world's frames 6.8 s
  (247 pending at the world, 0 at opening); at opening 3,369 made from the store, 0 refused, 25 made without a file (written),
  3,394 live; process 24.7 GB in memory, 26.1 GB committed; card 10.1 GB of a 15.2 GB budget. Slowest load from the store
  7.9 s (during the start; not explained yet). The control showed the world with 104 still being made (drained +17 s).
- Play (120-723 s): 13,463 frames, median 38.5, p99 141.6, longest 555 ms; **over 300 ms 6 (2.5 s; 5 pipeline frames)**,
  over 500 ms 3. Loads from the store in play 126 (0 refused), made without a file 5. Asked before made 120 (110 unseen):
  ask->made median 25 ms, p90 427, max 2.9 s. **Pipeline waits over 20 ms: 65, 6.1 s in all** (mostly the 25 ms cap;
  longest 2,036 ms a puddle mesh spared by the bake rule, 658 ms, 277 ms a dispatch on the long budget).
- Bake rule: 291 bakes seen, 96 asks spared; the uncovered case 8 times (12 draws dropped before a bake's bind was seen).
- `created-series-x.txt` written: 83,580 Series X keys (27 created in play).
- **The laundry van is black again** (2656-2660, from behind; `captures-pw-store1-x-city\crop-2656.png`): 2 of 2 runs with
  the safety net black, 1 of 1 control white. The bake rule as built does not prevent it. pw-pic2 (chain-ops + the bake's
  slot lines) queued. Proposed candidate path: store complete + GATE=all with NO safety net (pw-store2).

### 8h. The lead's decisions after pw-store1 (07:50)
- The safety net (wait-once) is parked out of the candidate: 2 of 2 runs with it showed the black van. pw-pic2 withdrawn
  (requeued only if the store alone does not remove the freezes; its cache copy kept).
- The lead started the whole Series X warm (`pw-slice.ps1 -Limit 0 -Jobs 12 -Created series-x`) through safe-build.
- Next: `pw-store2-x-city` = the candidate path and the first heap step: pwait-8 (c1f116a: slow store loads named with wall
  and processor ms; the made line says store / made+stored / library-or-driver; live count and memory in the 5-s store line),
  store-x, STORE=1, SAMPLER_ORDER=1, GATE=all, GATE_S=600, no safety net, no unseen list, 16 event pictures + the van frames.

- **The whole Series X warm [M]** (started by the lead, 08:12-08:29:55, 12 processes, `-Created series-x`): 76,758 made
  in 1,065 s (17.8 min; rate 3,281 a minute measured mid-way); 5 without a host pipeline, 0 processes ended; ms each median
  4.9, p90 194, p99 3,260, longest 38 s; store files 74,773. With slices 1-3 every Series X pipeline of the book is stored.
  `pw-store2-x-city` queued 08:31 (pwait-8 = c1f116a, sha256 554c4977...c20e).

### 8i. Store run `pw-store2-x-city` (pwait-8, store-x complete, STORE=1, SAMPLER_ORDER=1, GATE=all, GATE_S=600, no safety net, no unseen list) [M]
Complete, exit 0, **no device loss, no ERROR line**.
- Start-up: process start -> world 72.5 s (first present -> world 49.5 s); 20,944 pending at the world; **the gate held
  218.8 s**, opened 268.3 s after the first present (about 4.9 min to play against about 1.2 min without the gate).
- **Live at opening 83,236** (83,231 from the store, 0 refused, 5 made); at the end 83,252.
- Memory, process in memory / committed, card of budget: at the world 24.7 / 26.1 GB, card 10.1 GB; at opening
  32.4 / 33.6 GB, card 11.7 of 14.8 GB; at the end 35.05 / 37.8 GB, card 14.1 of 14.87 GB (95 %), PC shared 8.6 GB.
  Heap: all loaded at the driver's default shader heap without a device loss, so no profile change is needed for this
  (no RT); the card ends at 95 % of its budget, which RT on top would have to fit into.
- Play after the gate: loads from the store 16, made 0, **pipeline waits 0**; over 300 ms 1 frame (420 ms, not a
  pipeline), over 150 ms 50 (none pipeline), median 34.6, p99 126.5.
- Slow loads (500 ms or more): 200, all in the gate; 118 processor-bound (about 0.7 s on blobs of about 191 KB), 14 mostly
  waiting (max 6.4 s) while 10 workers and the title's loading compete. So store1's 7.9 s single load was start contention.
- **Caveat: off the route.** The pad replay is anchored at the first frame of 1000+ draws (`victory-hle` gameinput.rs
  `since_anchor`), which came before the gate, so the route played out while the gate held. After the gate the player is
  crouched by a house wall (frames 2800-6000, `captures-pw-store2-x-city\grid-2800-6000.png`); the van is never in view. The
  play numbers come from a quiet scene, so "0 waits" proves only that nothing was missing there. No picture faults in
  `grid-2400-2700.png` / `grid-2800-6000.png`.
- Proposed (awaiting the lead): the pad anchor waits for the gate to open, then `pw-store3-x-city` with the same settings
  for a fair route comparison with pw-sbase and pw-ctl1. pw-pic2 stays withdrawn.

### 8j. The lead's decisions after pw-store2 (~09:30): the owner's comparison pair
- The owner's price of "all at start": +3.7 min to playable, +8-10 GB process memory, about +1.6 GB card memory at
  opening, ending at 95 % of the card's budget. The owner sees it beside the alternative, then decides; his order stands.
- Pair (queue-pairs.txt `pw-store3-x-city;pw-store4-x-city`), both pwait-9, old waits, no safety net, no unseen list:
  store3 = STORE + GATE=all (cache copy store3); store4 = STORE + GATE=used, everything else loaded from the store at
  first use (cache copy store4). Both cache copies were made from store-x as it stood after pw-store2.
- pwait-9 (85c3642) = c1f116a +
  - 186c887: the pad route's anchor waits for the gate to open.
  - adbca12: option C, the lead's choice. While the gate holds the world's frames, the 5-s frame line reads
    "fps (held by the start-up gate, not play)". So play-3070's scene and its 600-s score window start at the gate's
    opening and the run reaches the late route (525-680 s, where pw-sbase froze). The time to playable is given
    separately: process start to the gate's opening.
  - 85c3642: a line for every store load in play, with its wall/processor ms.
- Crates against chainscan: victory-gpu, victory-hle (gameinput.rs; it depends on victory-gpu, so it is rebuilt per
  worktree and not exposed).
- Pictures: dense frames around the van, shifted by the gate's frames (store2: frames 1356 -> 1601 during the gate):
  store3 every 10 from 2600 to 3000, store4 every 10 from 2400 to 2760. Then every 100 to about 6000, and every 500 from
  6500 to 21000 to check that both runs follow the same route. 16 event pictures each.
- Tools: `tools\pw\pw-extract.sh <label> <name>` (through safe-build), then `pairsum.py <label> x\<name>.log` and
  `pwreport.py <label> --summary --log x\<name>.log`.

### 8k. The owner's decision (~09:40): "All at start". pw-store4 dropped; pw-store3 is the play candidate's acceptance test
- Only `pw-store3-x-city`. The pair was removed from queue-pairs.txt, and the store4 cache copy is not used.
- pwait-9 also has 79b000a: the store loads by kind (mesh / graphics / compute: count, read ms, driver wall and processor
  ms, over 100 ms, longest, MB) in the gate's opening line and the 5-s store line.
- Where the gate's time went in store2 (5-s store lines): 51,335 were loaded 29 s after the process started, during
  the title's own loading. After that the rate was 345/s, then 47-163/s through the gate. 195 of the 200 slow loads
  (500 ms or more) were mesh pipelines (MS+PS). Of the 200, 118 took about 0.7 s of processor time each, which is the
  driver compiling again although it accepted the stored blob.

### 8l. The outside reviewer's points (gptlong.md, read 2026-12-04 ~10:00), checked [code, logs]
1. **Store2's five runtime failures: confirmed, and named.** They are five COMPUTE shaders the converter does not
   translate ("shader does not translate ... a descriptor read only as data is not supported"): hashes 002e93a6cc2aa355,
   07c93bfb77fecebb, 0e64f14fae060d04, 96ccb14ef981fd85, dbdbf36298727135. pw-ctl1 and pw-sbase have none: GATE=all makes
   every created pipeline, including these five, which the route never draws (ctl1 would have had to translate them at
   first use). They are very likely the warm's "5 without a host pipeline", but the warm's receipts cannot show it,
   because those keys were written as done. So store2's "83,236 live, 0 pending" means the queue drained with 5
   failures. It does not mean all were ready.
   **The warm (fixed, 14b2234):** a key without a host pipeline was written to warm-done.txt. It now goes to
   warm-bad.txt, by name, with "no host pipeline". A child process that ended well, or never started, was counted as
   having made every key it was given. Now only the keys it reported count, and the rest are counted and left for the
   next warm.
   **Failures by name at runtime (415c406):** every failed host pipeline gets a WARN line with its shaders and key.
   **On a timeout** (VICTORY_PIPELINE_GATE_S, default 300 s; the runs use 600), the gate opens with pipelines still
   pending. Its line then says "VICTORY_PIPELINE_GATE_S held: opened with pipelines still being made", and a draw that
   needs one of them waits as before (500 ms a frame). Never read that as "all ready".
2. **Pending library promoted before it is checked: real (library.rs Blob::of), fixed (415c406).** An empty
   host-pipelines.next is set aside, never renamed over the good library. A promoted one keeps the old library as .prev
   until the host has taken the new one, and the old one comes back if the host refuses it. Unit test added.
   **pw-cache.sh and store folders:** the old script did not carry pipeline-store-v1* folders at all (warm receipts
   without blobs). Since 2026-12-04 ~09:30 it hard-links them and copies created-*.txt. Inventory after the store3
   clone: 257,892 files in the source, 257,892 in the copy.
3. **Bake path (draw.rs, stock code): real, fixed on pwait (1906058).** The served marker was ONE static for all heaps,
   set from the write count read at the END of the pass (`texture_news().0 + 1`). A slot written by another thread
   during the pass counted as served, so the frame's next bake skipped its pass and sampled that slot un-uploaded. A
   heap whose count equalled another heap's served one skipped too. Now:
   - the count is read under the queue lock with the due slots (texture_slots_due returns it);
   - a pass that served all it took publishes that count and the frame into its own heap's queue (texture_bake_served);
   - a bake needs a pass if anything was written since, the frame changed, or memory was noted (bake_pass_needed).

   Unit test: two heaps with the same count, a write from another thread during the pass, and a slot due only in a
   later frame. **Not shown:** that this caused the black van. Wait-once shortens the waits, which plausibly makes a
   write land during a bake's pass more often, but no log ties a skipped pass to the van. The test is a run with the
   safety net on and this fix (both of the earlier two were black).
4. **Store load timing split (79b000a + 415c406):** by kind, the time queued before a worker took it, the file read, and
   the driver's create (wall and processor). The per-load lines in play carry read_ms and queued_ms. pwait-9 (the
   store3 run) has all of this except the queue time. pwait-10 has everything.
- pwait-10 = b26343b (1906058 bake fix, 415c406, 14b2234 + b26343b warm), sha256 87a781a8...50c6. Tests: 20 of 20,
  including the two new ones. cargo check --release without diagnostics: clean apart from warnings.
- **Compute pipelines and the store (the lead's question 10:10):** with VICTORY_PIPELINE_STORE=1 and SAMPLER_ORDER=1,
  library::pipeline goes to the store before the graphics-only sampler-blob rule, for every kind. Compute
  static-sampler pipelines are stored and loaded like the rest, under pipeline-store-v1-ordered-<sampler list>. They
  are made again every run only if the sampler list cannot be opened (samplers::list_broken; then neither graphics nor
  compute static-sampler pipelines are stored). Counts are in pw-store3's by_kind field.

### 8m. pw-store3-x-city, the start (pwait-9, cache store3, STORE + GATE=all, old waits; 10:30 local) [M]
- The gate began with 20,879 pending at the world (15:31:28 UTC) and **opened after 197.4 s** with 0 pending
  (15:34:46): 83,235 from the store, 0 refused, 1 made without a file, 83,236 live. Memory at opening: process
  32.6 / 33.4 GB, card 11.5 of 14.9 GB, shared 8.0 GB.
- The anchor works: the pad route's anchor came 3 ms after the opening, and the harness's "3D scene" at 15:34:48
  (option C: 36 frame lines were named as held by the gate).
- **Where the gate's time goes, by kind (store loads since the start):**

  | kind | loads | file read | driver wall | driver processor | over 100 ms | longest | blobs |
  |---|---|---|---|---|---|---|---|
  | mesh | 25,479 | 7.1 s | 2,261.7 s | 1,861.1 s (82 %) | 5,803 | 5,081 ms | 1,786 MB |
  | graphics | 56,023 | 44.8 s | 51.1 s | 31.6 s | 24 | 494 ms | 416 MB |
  | compute | 1,733 | 0.5 s | 35.9 s | 24.6 s | 50 | 983 ms | 80 MB |

  Mesh pipelines are 31 % of the loads but 96 % of the driver's time. The NVIDIA driver accepts their stored blobs
  and still compiles: about 89 ms each, at 82 % processor. File reading is about 2 % of the total. With 10 workers that
  is ~235 s of driver work, which is the gate. Compute pipelines are stored and loaded like the rest (1,733 from the
  store, no compute pipeline compiled at start).

## 9. Candidate facts for branch play (chainscan 5833344 + dlss) [git]
- `git merge-tree --write-tree play pwait`: no conflicts. Changed against chainscan: victory-gpu (capture, draw,
  descriptor/host, host, list/thin, pipeline, pipeline/{host,known,library,make}, queue), victory-hle (gameinput),
  apps/victory (main, warm).
- **They do not separate as commits.** 1b600d4 holds the present count the gate needs (make::presented, in_play, the
  Meter hook) together with hurry, wait-once, the frame budget and start-in-play. 7c15422 (store, gate, warm --created)
  builds on 1b600d4's per-pipeline account. Reverting the safety net (1b600d4, 287758a, e53d69d) conflicts in make.rs,
  pipeline.rs, pipeline/host.rs and library.rs. Only b318f52 (event-picture pairs), fac5d70 (unseen new/share) and
  6e2431c (uncovered count) revert cleanly, and their bases stay in 1b600d4. The smallest clean set is therefore the
  whole branch. What the candidate must not have is off unless switched on:
  - the safety net: VICTORY_PIPELINE_HURRY, _WAIT_ONCE_MS, _FRAME_MS, _START_IN_PLAY;
  - the unseen test switch: VICTORY_PIPELINE_UNSEEN;
  - event pictures: diagnostics builds only, with VICTORY_PIPELINE_CAPTURES.

  With all of these unset, the waits are the old path. pw-ctl1, pw-store2 and pw-store3 ran it, and pw-ctl1's van was
  white. Taking the code out would need a hand-written removal commit, and then a run of its own.
- Switches for the owner: VICTORY_PIPELINE_STORE=1, VICTORY_SAMPLER_ORDER=1 (required: without it static-sampler
  pipelines are not stored), VICTORY_PIPELINE_GATE=all, VICTORY_PIPELINE_GATE_S=600 (default 300).
- Where the store is: `<VICTORY_CACHE_DIR>\pipelines\pipeline-store-v1-ordered-<sampler list id>\<host name>.bin`.
  - Each file is named by the hash of the host description: kind, root signature, DXIL and state. Different settings
    therefore only cause misses, which are made and written. Never a wrong load.
  - The owner's launcher (play-3070 RTX5080, no -Fast) uses `%LOCALAPPDATA%\victory-scarlett-5080\cache` unless
    VICTORY_CACHE_DIR is set. The build finds the store through that folder (use_shader_cache -> pipelines).
  - Filling it: one `victory warm --created series-x --jobs 12` run with the owner's own settings plus the switches
    above (~18 min). It needs a book (known-pipelines.bin) and a created-series-x.txt in his pipelines folder. The
    created list holds title keys, the same whatever the settings. Copying ours in is the owner's or the lead's call.
  - After a driver update the driver refuses the blobs. The gate's line then shows "refused" and they are made again
    at the gate, a long first start; a warm after the driver update avoids that.

## 5. Reference: the traced run as it was (`st-trace1-x-city`, chainscan-7, truly first visit) [M, pwreport.py]
- scored part (52-719 s): 13,259 frames, median 42.7 ms, p99 161.4, longest 610; over 150 ms 175 frames (41.8 s), over
  300 ms 33 (15.5 s).
- 560-719 s (the events): over 150 ms 66 (20.3 s), over 300 ms 23 (11.8 s): T2 576.25 (558 ms), T1 682.1-686.2 (seven
  frames 477-610 ms), T3 690.5-694.3 (seven 495-556 ms), and the fourth from 699.8 s.
