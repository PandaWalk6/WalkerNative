# Fox port, round 2 (round 23): submit-thread and stability items from foxhound

Tree: `E:\crash\victory-scarlett-5080-runs\candidate-5080-graphics-noback\source` (round 22 state: ledger port, round-1
fox ports, mimalloc option, THIN switches). Backups: every edited file has a `<file>.bak-r22` beside it (made before the
first edit). Source of the ports: foxhound v0.8 (readmet3xt-lab/foxhound, head 4349ab5, GPL-3.0-or-later), read only,
at `foxhound-study\repo`; nothing from it was built, run or executed. Each ported block names its foxhound file:line
in a comment.

Paths: **F:** `foxhound-study\repo\crates\victory-gpu\src\...`, **O:** `candidate-5080-graphics-noback\source\crates\victory-gpu\src\...`.

Every switch is **off by default** (unset = today's behaviour). Where the effect can change while the title runs it
is A/B-able by name in diagnostics builds (`VICTORY_AB=<s>,<NAME>`; the bit is looked up once and read as
`crate::ab::pick` reads it). All switches, their "on" lines and the 5-second meter lines live in the new
**O: `round23.rs`**; the meter line of a switch is said whenever its variable is **set to any value, `0` included**
(so an "off" run of a two-run comparison is metered too) or named in `VICTORY_AB`; `VICTORY_ROUND23_METER=1` says all
of them. On line (once, at the first meter line): `ROUND 23 SWITCH ON: VICTORY_<NAME>=<mode> (round23.rs; meter lines
'round23 ...' every 5 s)` (with `, turned on and off by VICTORY_AB` when named there); a set-but-off switch logs
`round 23 switch <NAME> is set but OFF (metered as the 'off' side)`. Every meter line says `<NAME> ON(n) now`/`off now`
and `(A/B: a switch changed inside this window)` when a phase boundary fell inside its 5 s.

Context for the expected effects: `fault-sites\native-uploads-budget.md` (submit thread ~53 ms of job time at 6k draws,
1 ms off it ≈ 0.5-1.1 ms of frame).

---

## Item 1a. Reuse the submission's Batch — PORTED, `VICTORY_SPARE_BATCH=1`

- **Foxhound:** F: `host.rs:8477-8483` (thread-local `SPARE_BATCH`), `:8705-8723` (`Batch::reused`,
  `Batch::give_back`), used at `:6007` and `:6182`/`:6332`. Always on there (no switch; name taken from its static).
- **Ours:**
  - O: `host.rs:6548` `let mut batch = Batch::taken();` (was `Batch::default()`).
  - O: `host.rs:6760` `batch.done();` right after the last use of the batch (`batch.placed.drain(..)`), before both
    exits of `submit` (the early `return Some(..)` and the end).
  - O: `host.rs:9126-9200` (`impl Batch` at `:9139`): `allocs_at` (diagnostics meter field), `thread_local! SPARE_BATCH`, `Batch::taken`,
    `Batch::done`. `done` clears **every** field of our Batch, which has more than foxhound's: `refreshes, index,
    textures, due, placed, fills, ahead, front=false, once, narrow_checks, runs, ahead_runs` (foxhound's `spans,
    spans_at, ranges, touches` do not exist here). A kept batch equals `Batch::default()` but for capacity. With the
    switch off `done` drops it there, as before (timed for the meter).
  - Note: `fill()`, `refresh_textures()`, `flush_all()` move `fills`/`due`/`refreshes` into the wide workers' closures
    (`std::mem::take`), so those three keep no capacity; the hash tables (`index`, `textures`, `ahead`, `once`,
    `ahead_runs`), `placed`, `runs` and `narrow_checks` do. Same as foxhound.
- **A/B:** live (`VICTORY_AB=20,VICTORY_SPARE_BATCH`): read at each submission's start and end.
- **Proof line:** `round23 spare-batch (VICTORY_SPARE_BATCH ON(1) now) per frame ...: submissions' batches N (reused R,
  made anew M); their end on the submitting thread X ms (...); allocator blocks asked by the submitting thread while a
  batch lived B (b a submission; diagnostics builds only); KB kept by a reused batch K`. ON: `made anew` ~0, `B`/`b`
  and `X` down.
- **Expected:** −0.3 to −1.5 ms of submit job a frame (rehash-as-they-grow + frees of ~28 batches a frame; foxhound:
  hash tables 2.4 % of the submit thread). Less with `VICTORY_ALLOC=mimalloc`. Also less NT-heap fragmentation (the
  1.2 ms/min drift).
- **Picture risk:** none (memory reuse only; every field emptied). Memory: one batch's capacity kept per submitting
  thread (the meter's KB).

## Item 1b. Leave fresh host lists open — PORTED, `VICTORY_FRESH_OPEN=1`

- **Foxhound:** F: `host.rs:1497-1525` (switch, counters, line), `:6705` (`close` clears the mark), `:6758-6800`
  (`leave_open`, `close_if_left_open`, `still_left_open`), `:6828`/`:6861` (`reset`); `list.rs:485,493` (`detach_parts`)
  and `:559,568` (`detach`). On by default there.
- **Ours:**
  - O: `host.rs:1515` field `HostList::left_open` (epoch + 1 at leave_open; 0 = not left open), init 0 in `make_list`.
  - O: `host.rs:7358` `close()` clears it first.
  - O: `host.rs:7423-7480` `leave_open`, `close_if_left_open`, `still_left_open`.
  - O: `host.rs:7487`, `:7543` `reset()`: `still_left_open()` before the epoch moves on; if it holds, the allocator's and
    list's `Reset` are skipped (the list is open and empty since it was made or last reset); else as before (timed).
  - O: `list.rs:566-578` (`detach_parts`) and `:648-661` (`detach`): `fresh.close()` → `fresh.leave_open()`, and the
    host taken from the title's list gets `close_if_left_open()` (submitted again without a reset: it runs closed and
    empty, as before).
  - O: `host.rs:6408` start of `submit`: `close_if_left_open()` on every run (covers the non-detaching
    `execute(&now)` path of `queue.rs`, so no open list ever reaches `ExecuteCommandLists`).
  - **Difference from foxhound (deliberate):** foxhound also compares a per-list count of title calls (`title_call`,
    incremented by every recording call in its `list.rs`); this tree has no such count. `still_left_open` instead
    requires: epoch unchanged, `untouched()` (no step, upload, kept, texture, write, back, state, twin), no pipeline
    noted, and (diagnostics) no marker note. Anything else closes the list raw and resets it as before (counted as
    "closed after all"). Only pure state-setting calls recorded into a submitted-but-not-reset list would be missed;
    that is invalid D3D12 use (recording into a closed list), which the old code could not survive either (its Close
    would fail). Under THIN every recording starts with `RESET`, so the back lists cannot see it at all.
- **A/B:** live: decided at each detach (`leave_open`); the reset side looks only at the list's own mark.
- **Proof line:** `round23 fresh-open (VICTORY_FRESH_OPEN ON(1) now) per frame: new host lists of submitted lists CLOSED
  AT ONCE on the submitting thread N (X ms), LEFT OPEN M; resets that found one so and skipped the allocator's and
  list's Reset K, closed after all C; Resets that ran R (Y ms, title or THIN threads)`. OFF: N≈200, X≈1 ms; ON: N=0,
  M≈200, K≈M, C≈0, R and Y down.
- **Expected:** −0.5 to −1.5 ms of submit job a frame (~200 empty `Close` ≈ 5 µs each, plus our `close()`'s own
  walk); also ~200 fewer allocator+list `Reset` a frame on the THIN threads.
- **Picture risk:** very low (the same empty lists run, or none). Failure mode to watch: a device removal or
  "did not close"/"did not reset" fail line, which would mean a left-open list reached a path not covered.

## Item 2. `VICTORY_HEAP_SYNC_AT_SUBMIT` — PORTED

- **Foxhound:** F: `heap_marks.rs` (190 lines, from Belobug 673be0e/a609a2f); `descriptor.rs:458-545`
  (`begin_sync_heaps_after`, `round_after_now`, `round_mark`, `in_shader_heap`); `queue/behind.rs:87-108` (Work trait
  marks), `:134-150` (floors), `:184-198` (put/push), `:303-309` (unfold), `:366-373`, `:408-427` (step), `:516-539`
  (Job impl), `:692` (mark cleared); `host.rs:5896-5900`, `:5934-5948` (submit), `:6115-6118` (wait timed),
  `:8016-8018`, `:8048`, `:8077` (`prep_wrote` at steps writing title memory). Off by default there too.
- **Ours:**
  - O: `heap_marks.rs` NEW (port; `on()` reads `crate::round23`; foxhound's tests copied).
  - O: `descriptor.rs:271-340` the four functions (our heap-sync rounds machinery, `SYNC_ROUNDS`, is the same code).
  - O: `queue/behind.rs:91-110` trait defaults; `:117` `Entry::heap_mark`; `:154-175` `State::floors`/`floor`/
    `raise`; `:218-230` put/push (mark taken before the line's lock when the pushed work runs); `:347` unfold keeps
    it; `:404-412`, `:450-460`, `:487-492` step (wait floors, taken-along marks, `marked` before `go`); `:729-755`
    Job's `mark_now`/`mark_later`/`raises` (a `Value` wait raises only if met in memory)/`marked`; `:880` cleared after
    `go`; tests' `Entry` literals get `heap_mark: 0`.
  - O: `host.rs:6440-6445` `heaps_mark = needed()` (late submissions only), HEAP_SYNC_FIRST only without a mark;
    `:6489-6495` `begin_sync_heaps_after(mark)` unless the submission waited for flights; `:6767-6770` the wait timed
    (either way, for the meter); `:8663`, `:8694`, `:8723` `prep_wrote()` in `run_deferred` (`Step::Copy` into a
    shader heap, `Step::Placed` into one, any `Step::Run`), as foxhound.
- **A/B:** live; each use is safe either way (marks are 0 when off; a stale floor only asks for a later round).
- **Proof line:** `round23 heap-sync-at-submit (... ON(1) now) per frame: the submitting thread WAITED FOR THE HEAPS'
  RECORDS X ms in N submissions; rounds asked for at a title's submit a, preparings that found theirs asked earlier
  e, asked it at the preparing l, had no mark n; preparings that wrote a heap's memory w`. ON: X down, `e` high.
- **Expected:** small for us. Our budget measured this wait at **0.00-0.03 ms a frame with `VICTORY_NATIVE_UPLOADS=1`**
  and 0.81-1.22 ms with it off (foxhound waited 2.7-5.8 ms, Belobug 4.5-5.2 → −2.4). So ≈0 with the umbrella on,
  up to −1 ms without it. It also asks extra heap-sync rounds (at most one waiting at a time), a little more CPU on
  `victory-heap-sync`.
- **Picture risk:** a descriptor record the title writes for a submission **after** its submit call (or behind a met
  wait, before the line saw it met) is left to a later round (the console's card could miss it as well). Landings of
  flights the submission did not wait for are not covered (foxhound neither); heaps are not GPU-written. Watch for a
  frame of wrong/missing textures.

## Item 3. Write-watch askings that hold only their own pages — PORTED, `VICTORY_ASK_HOLD_PAGES=1`

- **Foxhound:** F: `watch.rs:255-330` (`hold_pages`, `Askings`, `hold_or_all`, `overlaps`, `merged`), `:445` (ask_ahead
  holds its runs), `:643-655` (ask_rest reads, not takes, the journal's ranges and holds its own). Default on there;
  `VICTORY_ASK_HOLD_ALL=1` restores. **Here:** `VICTORY_ASK_HOLD_PAGES=1`, or foxhound's spelling
  `VICTORY_ASK_HOLD_ALL=0` (alias); A/B name `VICTORY_ASK_HOLD_PAGES`.
- **Ours:** O: `watch.rs:556-697` (`Asking::hold_counted` with the meter, `hold_all` counted, then the ported `hold_pages`,
  `Askings`, `Held`, `hold_or_all`, `overlaps`, `merged`, `Held::covers`); `:788-830` `ask_ahead` builds its runs first, then holds
  exactly the runs' pages (what the kernel walks and resets) — or all memory with the switch off; `:1034-1075`
  `ask_rest`: with the switch, reads `journal().ahead` (clone) and holds only the ranges it will ask ("alone"); without
  it, holds all and takes the journal's ranges, as before; `:1136` `ask_once_guarded` (ours, Coder W; not in
  foxhound) holds its merged pages likewise. All holds are all-or-none (no circular waits); ASKING is still taken
  before the journal's lock, never under it. All writers of `j.ahead` are on the submitting thread (checked).
- **A/B:** live: per asking.
- **Proof line:** `round23 ask-hold-pages (... ON(1) now) per frame: the submission's askings holding ALL memory a,
  holding their pages p (r ranges each); they waited w times, x ms; other threads' askings (copies, textures, heaps) o,
  WAITED k times, y ms`. ON: a=0, `k`/`y` down (the others no longer stand behind the submission's askings).
- **Expected:** 0 to −1 ms on the submit thread, indirectly (wide workers' and heap-sync's askings no longer wait for
  the submission's; the submit thread waits 3.3 ms a frame for wide workers). The budget shows the submit thread's own
  `Asking::hold` waits ≈0 with the umbrella on.
- **Picture risk:** low-medium (concurrency in the write journal): other threads now ask the kernel about other pages
  while the submission's askings run, and the journal answers them for `ask_ahead`'s ranges during `ask_rest`. The
  pages each asking resets are held through its noting, which is the invariant. A fault would show as a buffer stale
  for a frame (flicker).

## Item 4a. `VICTORY_PLANE_SAME` — CONFIRMED, now A/B-able and metered

- Reachable: O: `texture.rs` `plane_same()` (was `crate::switch::on`, read once) now reads `crate::round23::plane_same()`
  (A/B-able by name; its old "on" line is kept, said once). The skip at `texture.rs:~915` is unchanged.
- Meter: `PLANES` gained the uploaded bytes (`[3]`); `texture::plane_counts()` gives deltas; the plane fill closure is
  timed (it runs on the submit thread at `Step::Plane`). Line: `round23 plane-same (VICTORY_PLANE_SAME ON(1) now) per
  frame: linear planes the CPU writes UPLOADED u (MB; their fills on the submitting thread f, x ms), LEFT OUT as
  unchanged l (MB)`. The old 20,000th-skip line still comes.
- After an "off" phase a plane is digested anew and uploaded once (its old digest no longer matches), so toggling is
  safe. Expected and risk as round 1 (0-5 ms where planes are many, in cutscenes; a plane changed between digest and
  fill keeps older bytes until it changes again).

## Item 4b. Retired objects dropped on their own thread — PORTED, `VICTORY_BURY_ASIDE=1`

- **Foxhound:** F: `host.rs:505-600` (`bury` hands batches to `victory-bury` over a channel while fewer than
  `BURY_MOST` = 1,000,000 wait), `:613-654` (`bury_timed`, diagnostics). On by default there.
- **Ours:** O: `host.rs:626-700` `bury(finished, site)`: the same mechanism (thread made at the first use with the
  switch on, normal priority, bound 1,000,000); off → dropped on the caller as before. Sites tagged for the meter:
  O: `host.rs:5849` relay landing (`relay_land`, 0), `:6333` `settle` (1, mostly the submitting thread), `:6912`
  submission waited for (2, submitting thread). `Retired` was already `Send` here.
- **A/B:** live: per call.
- **Proof line:** `round23 bury-aside (... ON(1) now) per frame: retired objects DROPPED BY THE CALLER: landing n in c
  (x ms), settle n in c (x ms), submit n in c (x ms); handed to victory-bury n in c (x ms dropping there); caller
  dropped its own as more than the bound waited o; waiting now w, at most m`. ON: the caller's ms ≈0, moved to
  `victory-bury`.
- **Expected:** 0 to −2 ms steady on the landing/submit threads; fewer 10-27 ms stalls at scene starts (foxhound: 533
  ms in 60 frames with 12 stalls → ~100 ms).
- **Risk:** memory (and VRAM) held a little longer; past the bound the caller drops its own. No picture risk.

## Item 5. `VICTORY_SAMPLER_ORDER` — PORTED (start-time only)

- **Foxhound:** F: `pipeline/samplers.rs` (287 lines); `prime` from `host.rs:1083` (device made), `know` from
  `pipeline/host.rs:576` and `shader_cache.rs:140`, `use_folder` from `shader_cache.rs:28`, `order()` in
  `pipeline/known.rs:208`. On by default there.
- **Ours:** O: `pipeline/samplers.rs` NEW (port; `on()` reads `crate::round23::sampler_order()`, not live: the driver's
  table is the process's; meter counters and a `Timed` guard added); O: `pipeline.rs:828` `mod samplers`;
  O: `host.rs:1052` `host_made()` (any build); `host.rs:1170` `prime(&device)` right after the device is made (before
  `VICTORY_D3D12_BACKGROUND` and anything else with a static sampler); O: `pipeline/host.rs:705` `know()` before the
  root signature's static samplers; `:737` `Timed` for pipelines with static samplers; O: `shader_cache.rs`
  `use_shader_cache` → `use_folder(dir.with_file_name("pipelines"))`, `host_shader` → `know()` after translation;
  O: `pipeline/known.rs:209` `order()` in `fingerprint()` (empty when off; that fingerprint has no caller in this tree).
  The list file: `<cache>\pipelines\static-samplers.txt` (one sampler per line, hex words).
  It fits with `VICTORY_SAMPLERS_MADE` (ours, from foxhound 7fa0e95): that one decides whether such pipelines go
  through our library; this one makes the driver's sampler places the same in every run, so the driver's own disk
  cache finds those pipelines again (and library entries stored under the list stay right in later runs).
- **Proof:** at device creation `ROUND 23 SWITCH ON: VICTORY_SAMPLER_ORDER=1: static samplers made in the order of the
  cache's list samplers=N list=...`; every 5 s `round23 sampler-order (...) in 5 s: static samplers made from the
  cache's list p, added to it a (ms of root signatures); PIPELINES WITH STATIC SAMPLERS made or loaded n in x ms`.
- **Expected:** no steady-state change. First run with it on writes the list (compiles as before). From the second run
  on the `x ms` of the first minutes should drop several-fold (foxhound: 13.6 s cold vs 0.6 s same order), and so the
  CPU contention/hitches of the first minutes. Measure with two back-to-back runs **both with the switch on** after one
  priming run, against two with it off.
- **Risk:** none for the picture beyond today's (it fixes the cross-run sampler places that `VICTORY_SAMPLERS_MADE`
  works around). One file read/append under an exclusive open at start (10 s timeout, then this process's own order).

## Item 6. `VICTORY_THIN_BAKE=1|2` — PORTED

- **Read both:** our `list/thin.rs` (1020 lines) and foxhound's (1233). The 468 differing lines are, on our side,
  `chunk_words` (`VICTORY_THIN_CHUNK_WORDS`), the diagnostics pass frame, round 22's `RetireBatch`/meter, the extra
  threads (`VICTORY_THIN_EXTRA`/`_BASE`), uploads allocated outside the stream; on theirs, the bake ordering, `LIVE`,
  `EXTERNAL` work and the tests. The THIN core (Front/Recording/Inner, `hand_over`, `run`, `translate`, back lists,
  Drop) is the same code, so the bake ordering ports onto it without changing anything else.
- **Foxhound:** F: `list/thin.rs:55-91` (`in_order`, `bakes`), `:107-171` (`Front::here`, `begin` → `bound`), `:173-
  220` (`run_here`, `put`/`put_with`), `:224-238` (`handed`), `:260` (`LIVE`), `:298-304` (Inner `handed`, `translated`,
  `waiters`), `:350-372` (`caught_up`, `translate_one`), `:408-428` (`translated` counted), `:683-687` (`set_pipeline`
  wrapper); `draw.rs:344-357` (`bake_pipeline`); `pipeline.rs:466` (`shaders_any`). 2 by default there.
- **Ours:** O: `list/thin.rs:79-103` (`in_order` = `crate::round23::thin_bake()`, `bakes`); `:112`, `:118` `Front::here`;
  `:143-157` `begin` registers the recording in `LIVE` (only when `VICTORY_THIN_BAKE` is named) and calls `bound`;
  `:161-201` `bound`, `run_here`; `put`/`put_with` translate at the call when `here`; `:254` `handed`; `:281-293` `LIVE`,
  `live_kept`; `:327-333` Inner counters; `:364-420` `caught_up`, `translate_one` (our per-chunk bookkeeping copied:
  passtimes frame, STATS, retire flush, close → done/`line_moved`); `:450-454` `run` counts and notifies; `:744`
  `set_pipeline` wrapper (the `plain!` entry renamed `put_pipeline`; the vtable still points at `set_pipeline`).
  O: `draw.rs:278-289` `bake_pipeline` (our `BAKE_PIXEL_SHADERS` + `BAKE_GEOMETRY_SHADERS`); O: `pipeline.rs:832`
  `shaders_any`.
- **Why it is safe to add here:** order within a recording is kept (before turning to `here`, the front hands over and
  waits for its own handed chunks; afterwards nothing of it is handed until another pipeline is bound, and those later
  words go to the workers after the inline ones were done). The waits (`caught_up`) hold no lock of ours and wait only
  for THIN workers, which never wait for a title thread. Translating on the title's thread is what the non-THIN path
  does for every call. Our `flush_for_bake` (synchronous bake uploads, `draw.rs:3703`) still runs; it is a second,
  independent guard.
- **Difference:** the bind-time test sees shader hashes only; our draw-time `is_bake_draw` also catches depth-less
  4+-target square atlas bakes by their targets, which a bind cannot know — those still go the old way (and still get
  `flush_for_bake`).
- **A/B:** live (`VICTORY_AB=20,VICTORY_THIN_BAKE` → mode 2 in on phases unless the variable says 1); a phase change
  takes effect at the next pipeline bind of each list.
- **Proof line:** `round23 thin-bake (VICTORY_THIN_BAKE ON(2) now) per frame: binds of a bake pipeline that turned to
  translating at the call b (the title waited x ms for what was handed over before), calls translated at the call c
  (y ms), draws among them d`. In the picture: the opening of a new game / character load — no blocks of coloured noise
  baked into clothes and faces.
- **Expected:** no steady-state submit change; bakes are a handful of draws a frame while characters load. Cost: the
  title thread that records a bake waits for THIN to catch up (`x ms`).
- **Risk:** a slower title thread during loads (mode 2 waits for every list's handed-over work); a stall if a THIN
  worker were ever blocked on that title thread (none known: analysed above).

## Item 7. Others from the study's table

Checked our tree against the table: #1 placed-view normalisation, #3 mimalloc, #7 BC7, #8 sweep used=0, #9 PLANE_SAME,
#15 library save, and the 32-lane shader fixes (#6) are in already (round 1). What remains is not "measured work off
the submit thread": #2 build profile (no source change; `lto="fat"`, `codegen-units=1`, `-C target-cpu=x86-64-v3` would
be a Cargo profile + RUSTFLAGS decision for you), #14 fault path (title threads, conflicts with the ledger), #16 texture
pass cap (picture risk), #18 `SCRATCH_WB` (scratch written mostly on THIN threads, unmeasured; needs a write-back L0
buffer maker this tree does not have). Not ported.

---

## Live runs (diag build; each as two back-to-back 5-minute runs or one A/B by name)

Base env as usual (`VICTORY_THIN=1`, `VICTORY_NATIVE_UPLOADS=1`, ...). For a two-run comparison set the variable to
`1` and to `0` (`0` keeps the meter on). For an A/B in one run use 20 s phases with one switch at a time:

| item | run A / phase on | run B / phase off | A/B by name |
|---|---|---|---|
| 1a | `VICTORY_SPARE_BATCH=1` | `VICTORY_SPARE_BATCH=0` | `VICTORY_AB=20,VICTORY_SPARE_BATCH` |
| 1b | `VICTORY_FRESH_OPEN=1` | `VICTORY_FRESH_OPEN=0` | `VICTORY_AB=20,VICTORY_FRESH_OPEN` |
| 2 | `VICTORY_HEAP_SYNC_AT_SUBMIT=1` | `=0` | `VICTORY_AB=20,VICTORY_HEAP_SYNC_AT_SUBMIT` |
| 3 | `VICTORY_ASK_HOLD_PAGES=1` | `=0` | `VICTORY_AB=20,VICTORY_ASK_HOLD_PAGES` |
| 4a | `VICTORY_PLANE_SAME=1` | `=0` | `VICTORY_AB=20,VICTORY_PLANE_SAME` |
| 4b | `VICTORY_BURY_ASIDE=1` | `=0` | `VICTORY_AB=20,VICTORY_BURY_ASIDE` |
| 5 | one priming run with `=1`, then two runs `=1` | two runs `=0` | not live |
| 6 | `VICTORY_THIN_BAKE=2` (picture: new game / character load) | `=0` | `VICTORY_AB=20,VICTORY_THIN_BAKE` |

1a+1b together (both act on the same submissions): `VICTORY_AB=20,VICTORY_SPARE_BATCH,VICTORY_FRESH_OPEN` cycles the
four combinations.

## Files changed or added

- NEW: `crates/victory-gpu/src/round23.rs`, `heap_marks.rs`, `pipeline/samplers.rs`.
- `lib.rs` (mods), `host.rs` (1a, 1b, 2, 4b, 5, meter call), `list.rs` (1b), `watch.rs` (3), `descriptor.rs` (2),
  `queue/behind.rs` (2), `list/thin.rs` (6), `draw.rs` (6), `pipeline.rs` (5, 6), `pipeline/host.rs` (5),
  `pipeline/known.rs` (5), `shader_cache.rs` (5), `texture.rs` (4a). Each has `.bak-r22`.

## Build results (one build each, after `tasklist` showed no `victory.exe`)

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir
  E:/crash/victory-scarlett-5080/target/noback`: **`Finished `diag` profile [optimized + debuginfo] target(s) in 1m
  10s`**. 11 warnings, all pre-existing (host.rs `flush_all_pages` import, indirect.rs, hangwatch.rs, book.rs,
  host.rs `defer`/`Title`, pipeline/known.rs drops); none in the changed code.
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/noback`:
  **`Finished `release` profile [optimized + debuginfo] target(s)`** (68 warnings, all in code this round did not
  touch: copystep.rs, hangwatch.rs, watch.rs `line`, draw.rs `ts`, shadow.rs; none in round23.rs, heap_marks.rs,
  samplers.rs or the edited functions).
- Tests not run (one build was the brief). New tests to run when convenient: `heap_marks::tests` (2, foxhound's),
  `pipeline::samplers::tests` (1), `round23::tests` (1); `queue::behind` tests had their `Entry` literals updated.
- No new crates; Cargo.toml/Cargo.lock untouched. Line endings kept (watch.rs CRLF, the rest LF).

## Review notes made while waiting for the build slot

- `ask_rest` (item 3), switch on: a range is asked only if it lies in what this asking holds (`Held::covers`); a range
  that was published when the pages were picked and opened by a fault since is left to `writes` instead of being
  asked or guarded unheld.
- `queue/behind.rs` (item 2): the line's lock for a wait's floor is taken only when a mark was taken (`later != 0`),
  so with the switch off a wait costs what it did; one extra uncontended lock per submission remains (the floor read
  before `go`).
