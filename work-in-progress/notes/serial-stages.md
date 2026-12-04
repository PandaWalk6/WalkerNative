# Serial stages: what the frame waits on, frame by frame (engineer S, 2026-11-30)

Owner's question: "Maybe we should work on bypassing or doing something different so that two threads don't
bottleneck everything." Branch `serial-stages` (worktree `candidate-5080-serial`, from `main` 64ad399), commits
1dab62b (trace), 37e8cbf (`VICTORY_WIDE_OWN`), 7c3c2de (`VICTORY_LAND_ASIDE`). Not pushed. Exes `serial-1` (trace),
`serial-2` (trace + helper-queue spans), `serial-3`, `serial-4` (prototypes), `serial-5` (in place + trace). Traces
(~50 MB a minute) and the queue scripts in `serial-traces\`. Tools `fault-sites\tools\crittrace.py` (the walk),
`crit_fit2.py` (two-switch A/B: frame and path stages per phase), `crit_parents.py` (spans by parent), `crit_ab.py`.

## 0. Answer

1. **What the frame waits on (measured, every frame, three configurations).** One thread: `victory-submit`. It is
   94.6 % (Series S prison), 96.1 % (Series X prison) and 93.2 % (Series X open world) of the critical path, and
   99-100 % of it in most single frames. The title is 1.2-2.7 %, the card and present 2.2-4.1 %, the translation of
   lists 0.2-1.5 %, threads woken but not yet running 0.00.
2. **"Two threads bottleneck everything" is partly true: one thread does, and translation is not the second.** The
   longest list takes 17-26 ms to translate (~20x the mean), but lists are done 4-10 ms (median) after the title closes
   them while each submission waits 31-37 ms in the line before the submitting thread reaches it. What makes the one
   thread expensive is a saturated machine: 14.2-15.5 of 16 logical processors busy, helpers 94-96 % on a processor.
3. **So moving work off the submitting thread does not pay today; removing it does (measured).** Two scalpel
   prototypes took exactly what they aimed at off the path (`VICTORY_WIDE_OWN`: 1.4-3.4 ms of other callers' helper
   jobs; `VICTORY_LAND_ASIDE`: 0.5-1.2 ms of list resets) and the frame did not move beyond noise (WIDE_OWN: +0.4 se
   0.6 S, -0.1 se 0.9 and -0.1 se 1.9 X; LAND_ASIDE: -1.6 se 1.8 S, -2.6 se 1.6 and +0.5 se 1.75 X): the time came
   back as waits for saturated helpers. This is the brief's fact 1 at work: with 534-574 processor-ms of work for 16
   logical processors, total work decides whether a serial stage can be relieved at all. The in place arena, traced: ~7.6 ms of stage time removed, ~4.2 ms added back
   inside "the lists' steps" (CPU reads of card memory, inferred) and ~1 ms of title - which is why it gave ~1-2 ms.
4. **Ranking** (section 4): ruled out by the trace - split long lists / inline translation, overlapping frames, the
   token poll as a frame-time lever. Supported - remove (not move) the submitting thread's work: in place's last
   ~4 ms, the remaining askings (5-6 ms in X), the ledger drain (2-6 ms), the card-copy stage (8.6-10.6 ms); per-list
   refresh on other threads only for told-at-submit blocks and only once processors are freed.
5. Commits on `serial-stages` (local, not pushed): 1dab62b trace, 37e8cbf `VICTORY_WIDE_OWN`, 7c3c2de
   `VICTORY_LAND_ASIDE` (both default off, A/B-able by name). Branch `serial-inplace` 67a2be5 (in place + trace, local).

## 1. Method: `VICTORY_CRIT_TRACE` (diagnostics builds only)

`VICTORY_CRIT_TRACE=<file>` records every frame (`VICTORY_TIMELINE` records a few). Each event is 48 bytes (two
performance-counter times, three words, the thread, a kind), put in a 1 M-slot ring with one atomic add; a thread of
its own (`victory-crit-trace`) writes the ring to `<file>` every 50 ms, names (spans, threads, kinds, measured costs) to
`<file>.names.txt`. `VICTORY_CRIT_TRACE` is also a live `VICTORY_AB` switch (bit on = recording), so a run measures
the trace's own cost. New files `crates\victory-gpu\src\crittrace.rs`, `crates\victory-hle\src\crittrace_hook.rs`;
small hooks in `queue\behind.rs`, `list\thin.rs`, `queue.rs`, `fence.rs`, `frame.rs`, `host.rs`, `shadow.rs`,
`timeline\record.rs`, `ab.rs`, `crit.rs`, `lib.rs`, `apps\victory\src\run.rs`.

| who | what is recorded |
|---|---|
| title | each list's recording begun / closed; each 1024-word piece handed to the translating threads (and whether it put the list in the ready line); each submission put in the line, with its lists; its present call (put in the line + its wait for the previous present to be sent); its waits for room in the line and for drains; its frame-pacing wait (`frame::wait`); **its frame-end wait for GPU token N-1**, timed by a call-site hook at 0x1424747aa in the throttle 0x142474740 (`call 0x144fb0a50`, bytes checked); every value told to it (`fence::set`, bottom-of-pipe writes) |
| translating threads (`victory-list-N`, THIN) | each piece translated: start, end, list, calls, words, whether it closed the list, thread cycles |
| submitting thread (`victory-submit`) | each idle stretch with what the head of the line stood at (empty line / a list not translated, which one / a fence or value wait); each job (run, joined runs, present, signal) with cycles; every span of ours it runs (the "submit: ..." stages and what nests in them; the per-copy spans left out); in `shadow::wide`: its own jobs, other callers' jobs, its wait for the helpers; the ledger drain; each ExecuteCommandLists with its fence value; busy logical processors (`GetSystemTimes`) at each present |
| relay, wide helpers | the relay's waits for the card and its landings; each helper job with cycles |

**The walk** (`crittrace.py`): from the end of the submitting thread's Present job N back to Present job N-1, every
moment is given to one cause, following whatever released each wait:
- submitting thread working: its innermost span, and (separately) its stage (the "submit: ..." span it is in);
- idle on a list not translated: back through the list's pieces; a piece that began well after it was handed over
  waited for a free translating thread ("queued"); a piece begun at once goes back to the title that recorded it; the
  gap between "list translated" and the submitting thread running again is "wake";
- idle on an empty line: back to the title's push ("wake"), then title work back to its last release from a wait on
  us: a present wait (-> submitting thread), a token wait (-> the tell that ended it -> the relay's landing -> the card
  from the send -> the submitting thread at the send), its pacing wait;
- idle at a fence or value wait: "card".
Per frame it also gives translation thread-ms (wall and on a processor), the longest list against the mean, the
submitting thread's jobs (wall / on a processor) and idle by reason, the title's token, present and pacing waits, the
helpers' jobs, and busy logical processors. Frames kept: >= 20,000 translated list calls (gameplay), <= 150 ms, after
the first 60 s.

**Limits.** The walk does not follow into a wide helper while the submitting thread waits for one (that time stays
"submit: work spread: waiting for the helpers"); it does not see the title's internal job graph (title time between
its release and its push is "title: work"); card time runs from the send to the relay seeing the fence (it includes
queueing on the card and the relay's wake). None of these matter for the result below: the walk almost never leaves
the submitting thread.

**Cost.** Measured at start on this machine: an event 26 ns, a thread cycle count 356-391 ns. Volume (Series X
prison): 2,534 events a frame, 660 of them on the submitting thread with 33 cycle-count pairs, so ~0.1 ms a frame on
the submitting thread; ~0.3 thread-ms on the translating threads, ~0.2 on the helpers. Same-run A/B of the trace
itself (`ser-t1-s-prison`, `VICTORY_AB=20,VICTORY_CRIT_TRACE`, `critfit.py`): **+0.8 ms (sd 1.1, 6 pairs, se ~0.45;
like-for-like +0.65, 4 pairs)** - within noise of zero, at most ~1 ms. The file is ~50 MB a minute.

## 2. What the frame waits on (baseline settings, diagnostics build, 960x540 window, trace on)

Runs: `ser-t1-s-prison` (Series S, prison, trace on in the odd 20-s phases: 2,907 gameplay frames),
`ser-t2-x-prison` (Series X, prison, 6,127 frames), `ser-t2-x-ow` (Series X, open world, 5,903 frames). Baseline switch
string of the brief on every run. Frame = present to present on the submitting thread.

### 2.1 Critical path, share of frame time (ms a frame)

| cause | S prison | X prison | X open world |
|---|---|---|---|
| frames kept | 2,907 | 6,127 | 5,903 |
| frame (mean / median) | 47.0 / 43.9 | 55.0 / 52.9 | 58.2 / 54.8 |
| translated list calls a frame | 44.6k | 44.1k | 58.2k |
| **(c) submitting thread's own work** | **44.3 (94.6 %)** | **52.6 (96.1 %)** | **54.0 (93.2 %)** |
| (d) card / present (host Present, value and fence waits) | 1.2 (2.5 %) | 1.2 (2.2 %) | 2.4 (4.1 %) |
| (a) title (its work while nothing was in the line) | 1.3 (2.7 %) | 0.8 (1.4 %) | 0.7 (1.2 %) |
| (b) translation of a list (incl. queued for a thread) | 0.09 (0.2 %) | 0.17 (0.3 %) | 0.87 (1.5 %) |
| (e) wake latencies (released, not yet running) | 0.00 | 0.00 | 0.00 |

Per frame, the submitting thread is 99-100 % of the path in most frames (share p10 / median: S 0.99 / 1.00, X prison
1.00 / 1.00, X open world 0.84 / 1.00). Only the heaviest frames bring anything else in: S frames > 70 ms (4 %) carry
28.6 ms of title work (hitches); open-world frames > 70 ms (15 %, ~83k list calls) carry translation 3.7 ms and card
5.7 ms, the submitting thread still 66 ms of them.

### 2.2 The submitting thread on the path, by stage (ms a frame)

| stage ("submit: ...") | S prison | X prison | X open world | what it is |
|---|---|---|---|---|
| refreshes ahead of writes | 11.5 | 15.2 | 13.6 | title memory -> host copies for what the lists read (`Batch::refresh_front`, spread over the helpers) |
| copies in the card's memory | 8.6 | 9.4 | 10.6 | dirty pieces of VRAM-resident copies taken (2.4 / 3.1 / 0.8+) and the sync list recorded (3.0 / 3.1 / 3.3) |
| the lists' steps | 8.3 | 9.2 | 9.3 | `run_deferred` per list: title copies, fills, placed copies, refreshes between steps |
| gathering what to ask about | 6.4 | 3.9 | 4.2 | of it the ledger drain (told writes): ~5.8 (S, told-cost meter) / 2.8 / 2.9 (span) |
| asking the write watch | 1.7 | 5.9 | 5.2 | kernel askings left |
| landed lists reset and given back | 0.7 | 1.1 | **3.0** | `land()` at the end of each submission (list `Reset` in the driver) |
| sending (ExecuteCommandLists + Signal) | 1.75 | 1.9 | 2.1 | |
| title bytes under flights' writes | 1.5 | 2.1 | 1.9 | hazard check, landings |
| line bookkeeping | 1.6 | 1.7 | 2.0 | the line's own steps between jobs |
| the last refreshes (textures) | 1.1 | 1.1 | 1.0 | |
| host Present + frame meter | 0.8 | 0.8 | 0.8 | |
| the rest (sweep, steps given to the card, flights, lock, noting) | 0.8 | 1.0 | 1.0 | |

Inside the helpers' queue (`shadow::wide`): the submitting thread runs its own batch's jobs (X prison 13.9 ms incl.
nested, open world 9.8), **runs other callers' jobs** (X prison 3.4 ms, open world 2.35: the relay's landings, which
nothing on the frame's path waits for), and waits for helpers still running its jobs (4.1 / 4.15 ms). Helpers: 294 /
336 jobs, 79 / 70 thread-ms a frame, 94 % on a processor.

### 2.3 Side statistics

| | S prison | X prison | X open world |
|---|---|---|---|
| submitting thread jobs: wall / on a processor | 43.7 / 37.4 (86 %) | 52.0 / 45.4 (87 %) | 53.6 / 46.0 (86 %) |
| submitting thread idle a frame (by what the line's head stood at) | 1.6 (empty 1.2, value 0.4, list 0.05) | 1.2 (0.7, 0.4, 0.1) | 2.7 (value 1.6, empty 0.6, list 0.4) |
| lists translated a frame | 213 | 213 | 226 |
| THIN thread-ms a frame (wall / on a processor), 6 threads | 183.5 / 164.0 | 196.9 / 173.2 | 271.4 / 234.8 |
| longest list's translation vs the mean list | 17.0 ms vs 0.90 | 18.0 vs 0.97 | 26.2 vs 1.27 |
| most path time any one list held (mean / p90) | 0.08 / 0.00 | 0.15 / 0.00 | 0.65 / 0.00 |
| a list: closed -> translated (median / p90 / p99) | 4.9 / 14.7 / 28.5 ms | 3.5 / 14.4 / 35.2 | 10.1 / 25.5 / 48.4 |
| a submission waits in the line before the submitting thread takes it (median / p90) | 31 / 56 ms | 33 / 62 | 37 / 64 |
| title's frame-end token wait / present wait / pacing wait | 13.4 / 7.3 / 0.6 | 17.8 / 7.8 / 0.2 | 19.1 / 8.8 / 0.1 |
| busy logical processors (of 16) | 15.5 | 14.5 | 14.2 |

## 3. Is "two threads bottleneck everything" true?

**Partly true, and the wrong two.** One thread holds the frame: `victory-submit`, 93-96 % of every gameplay frame's
critical path in all three configurations (99-100 % in most frames). Draw translation (THIN, the "second thread")
is **not** a serial stage today: 0.2-0.3 % of the path indoors, 1.5 % in the open world (3.7 ms only in its
heaviest frames). Its lists are translated ~5 ms (median) after the title closes
them while each submission waits ~31 ms in the line before the submitting thread even reaches it, so even the
longest list (17-18 ms of translation on one thread, 18x the mean) finishes long before it is needed. The six THIN
threads are 65-78 % busy (184-271 thread-ms a frame) and cost processors, not time on the path. (The knockout runs that
named THIN a wall were taken before the first stage - 6 threads and our chain above the title - existed.)

What makes the one thread hurt is that **the machine is saturated**: 14.2-15.5 of 16 logical processors are busy, so
the submitting thread shares its physical core most of the time (it is on a processor 86-87 % of its job time; the
rest is mostly its own waits for helpers, ~4 ms, and ~2 ms not explained by any wait span: preemption, faults,
kernel waits). Neither wake-ups (0.00 ms on the path) nor THIN queueing (0.00) cost anything measurable.

**Why the in-place arena gave ~1.2 ms instead of ~4 + 2.8.** Not measured with this trace on that branch (owed, section
6). What the trace says about the mechanism: the frame is the submitting thread's *wall time on the path*, which
includes its waits for helper jobs ("copies" in the frame line is the refreshes' wall time, much of it on the helpers)
and its other-callers' jobs; a meter that sums copy time over threads, or kernel time, is not path time. Only a change
to the submitting thread's own stage times (section 2.2) moves the frame; this trace measures exactly those, so the
next "-4 ms" claim can be checked against it before building.

## 4. Structural options, ranked by what the trace says they could save

Savings are upper bounds read off the path (section 2.2): a change shortens the frame only by what it takes off the
submitting thread's path time, and only while that thread stays the path (it is 93-96 % of it now, so close to 1:1
for the first several ms). Total processor work matters separately: the machine is 14-15.5 of 16 busy, so work moved
off the submitting thread needs processors elsewhere; the title has room (it waits 13-19 ms a frame for its GPU token
and 7-9 ms at its present, and our chain runs above it).

| # | option | trace verdict | path time it can take (S / X prison / X open world, ms a frame) | risk | effort |
|---|---|---|---|---|---|
| 5 | **submitting thread runs only its own helper jobs** (`VICTORY_WIDE_OWN`, prototyped) | supported: it runs the relay's landing jobs on the path | up to ~1.5 / 3.4 / 2.4, plus part of its helper waits (4.1) with its jobs queued first | none to the picture (same jobs, once each, other thread); the relay lands later (the title waits 13-19 ms on tokens anyway) | done |
| 6 | **landed lists reset off the submitting thread** (`VICTORY_LAND_ASIDE`, prototyped) | supported | 0.7 / 1.1 / 3.0 | none to the picture (same resets, same order, later); more lists alive if the helper lags | done |
| 1 | per-list memory refresh on the translation threads | partly: refresh + steps are 20 / 24 / 23 ms of the path, but most of it is order-bound (below) | the told-at-submit pool blocks' share only: est. 1-3 / 2-4 / 2-4 | medium-high (stale constants = exploding meshes, as `VICTORY_TOLD_WC=2` did) | 2-3 weeks |
| 9 | ledger / told bookkeeping drained continuously by a thread of its own, the submission's drain only takes the rest | supported | up to ~5 / 2.8 / 2.9 (the drain span), realistically half | medium (drain order rules: faults before writes, holds, wc mode-2 askings) | 1 week |
| 7 | write-watch askings for submission N+1 asked by a helper while N is prepared (A1's first part) | supported in X | 1.7 / 5.9 / 5.2 | medium (an asking resets dirty state other copies' refreshes rely on) | 1-2 weeks; or remove the askings (in-place arena, zero askings work) |
| 8 | prepare/emit split (A2): card-copy list recording, sending, noting, resets on a second thread pipelined with the next preparation | supported | ~6-8 / 7-8 / 8-9 of emit work, overlap efficiency ~0.6: -4 / -5 / -5 | medium-high (card copies' "taken" must precede the next refresh of the same copies; tickets, fail paths) | 1-2 weeks |
| 4 | title's token poll -> event wait | not on the path (the title waits on us, not we on it) | 0 on the path; frees 3-10 ms of a processor a frame (processor-budget.md) | low | 1 day |
| 3 | overlap frames (N+1 prepared while N executes) | ruled out: the submitting thread idles only 1.2-2.7 ms a frame and the title is already a frame ahead (submissions wait ~31 ms in the line) | <= 1 | | |
| 2 | split long lists / translate inline on the title's threads | ruled out: translation is 0.2-1.5 % of the path; the longest list (17-26 ms, ~20x the mean) is done long before it is needed | ~0 now (0.9 ms in the open world, 3.7 in its heaviest frames) | | |

**Option 1 in detail: which refresh work is order-dependent, and why.** A submission's refreshes copy title memory
into host copies (`Shadow`s) that are shared by every list and every submission, and are read by the card when the
lists run. What forces the submission order:
- *The write-watch asking* (`watch::ask_once`, per copy, one per submission) resets the kernel's dirty state for the
  whole span it asks; the journal then says which pages changed since the previous asking. Two lists refreshed on two
  threads would ask (and reset) the same spans concurrently: one of them loses the other's changes. Told classes
  (`ledger.rs`) avoid the asking, but their drain (`ledger::drain`, once per submission) publishes all tells since the
  previous drain in ring order (faults before writes), which is also a per-submission global step.
- *Title copies inside lists* (`Step::Copy`, the console's GPU copies done by the CPU in `run_deferred`) write title
  memory; a later list's refresh of that memory must see them, so steps run in list order within a submission and in
  submission order across them.
- *Flights in the air*: a refresh must not overwrite host-copy bytes that a flight's shaders are still writing and the
  relay has not landed ("title bytes under flights' writes", "waiting for flights it reads from"); and it must not run
  before the landing of earlier flights into title memory it copies.
- *Copies in the card's memory*: the dirty pieces a submission sends are taken from the host copy "as it is now"; a
  later list's refresh run early would put its bytes into the earlier submission's send (harmless only if the earlier
  lists never read them) and the dirty bookkeeping would credit them to the earlier send.
- *Descriptor heaps' records rounds* (`heap_marks`) and fills (per-draw constant snapshots) are numbered per
  submission.
What is not order-dependent: pool blocks told at submit (`ledger\submit.rs`, round 30): a block allocated while a list
is recorded is final when that list is submitted and is written by nobody else until the title's fence; refreshing it
when its list's translation ends (or at the title's ExecuteCommandLists, on the title's thread that waits on us
anyway) needs no asking and no global pass. That share (5.2 MiB a frame read as told in S prison, 1.2-1.8 ms of
"copies' ledger path") is what option 1 can take off the path safely; the rest stays serial unless the host copies
become versioned per submission (a different design: zero-copy/in-place).

## 5. Prototypes and measurements

The trace supports options that take time off the submitting thread's path without touching data, so the two
smallest such cuts were built (default off, A/B-able by name) and measured with the trace on in the same run, which
shows not only the frame but where the time went.

- `VICTORY_WIDE_OWN=0|1|2` (`shadow.rs` `wide`, commit 37e8cbf): in the helpers' shared queue the submitting thread
  runs only its own batch's jobs (1), and puts its batch first (2). The same jobs run once each; only the thread
  changes.
- `VICTORY_LAND_ASIDE=1` (`host.rs` end of `execute_parts`, commit 7c3c2de): the landed lists' resets go to the
  late-wait helper (poked) instead of the submitting thread.

Runs: `VICTORY_AB=20,VICTORY_WIDE_OWN,VICTORY_LAND_ASIDE` with `VICTORY_WIDE_OWN=2`, build `serial-4`, 420 s:
`ser-own-x-prison` (Series X, trace accidentally off: a PowerShell array bug left `VICTORY_CRIT_TRACE` empty),
`ser-own-s-prison` (Series S, trace on), `ser-own-x2-prison` (Series X, trace on). Fits: frame median of each 20-s phase
(>= 2,500 draws) against kdraws + both bits + phase index (`critfit.py`), and within each 4-phase cycle the on phase
against its off neighbour, draw-corrected; stage times from the trace per phase (`crit_fit2.py`).

### 5.1 Series S prison (`ser-own-s-prison`, 21 phases, trace on in all)

| | WIDE_OWN (bit 0) | LAND_ASIDE (bit 1) |
|---|---|---|
| frame median, regression over phases (se) | -0.16 (1.61) | -1.21 (1.55) |
| frame median, within-cycle draw-corrected: mean / median (se, n, faster) | +0.40 / +0.10 (0.61, 10, 5/10) | -1.64 / -1.46 (1.82, 9, 6/9) |
| on the path (trace, per-phase fit, se): what the switch targets | **other callers' jobs run by the submitting thread -1.38 (0.11)** | **list resets -0.48 (0.05)** |
| on the path: where it went | **waiting for the helpers +1.16 (0.14)**, own jobs run here +0.40 (0.36): submit group +0.53 (1.41) | other stages +0.1-0.2 each (noise level); submit group +0.06 (1.41) |

**Reading (measured).** Both switches did what they were built to do, and the trace shows why the frame barely moved:
with `WIDE_OWN` the submitting thread stopped running the relay's jobs (-1.4 ms), and waited the same time longer
for its own jobs, which the helpers - already 94 % on a processor - now reach later (+1.2 ms). The helpers are a
saturated pool: moving work between the serial thread and them is zero-sum. `LAND_ASIDE` took 0.5 ms of list
resets off the path in S (3.0 ms is at stake in the open world, where resets are bigger); the frame difference is
inside the noise (-0.4 to -1.6, se ~1.5).

### 5.1b Series X prison

`ser-own-x-prison` (trace off by mistake, 21 phases): WIDE_OWN -0.10 within-cycle (se 0.94, n 9), regression +0.40
(se 1.93); LAND_ASIDE -2.60 / median -1.09 within-cycle (se 1.61, n 8, 7/8 faster), regression -1.39 (se 1.96).
"That thread worked" (the submitting thread's busy ms a frame, its own meter) tracks the phase's frame median within
~1 ms in every phase - an independent confirmation that the frame is that thread.

`ser-own-x2-prison` (trace on, 24 phases):

| | WIDE_OWN (bit 0) | LAND_ASIDE (bit 1) |
|---|---|---|
| frame median, regression (se) | -0.60 (2.17) | +0.51 (2.14) |
| frame median, within-cycle mean / median (se, n, faster) | -0.14 / -0.56 (1.87, 12, 8/12) | +0.51 / -0.30 (1.75, 12, 7/12) |
| on the path, what it targets | **other callers' jobs -3.42 (0.22)** | **list resets -1.22 (0.07)** |
| on the path, where it went | **waiting for the helpers +1.99 (0.17), own jobs here +1.04 (0.51)**; submit group -0.95 (1.95); its processor time -2.8 (1.5) | refreshes +0.62 (0.66), card copies +0.48 (0.47) (each within noise); submit group +0.56 (1.92) |

**Verdict on the prototypes (measured).** Both do exactly what they target on the path (WIDE_OWN -1.4 / -3.4 ms of
other callers' jobs; LAND_ASIDE -0.5 / -1.2 ms of list resets), and neither moves the frame beyond noise (pooled over
the three runs: WIDE_OWN ~0, LAND_ASIDE ~-1 ms with se ~1). WIDE_OWN's time comes straight back as waiting for the
saturated helpers - a zero-sum move, now shown stage by stage. LAND_ASIDE's comes back spread thinly over the other
stages (each within noise; a driver lock shared by list `Reset` on the helper and the submitting thread's own D3D12
calls is a plausible cause, not checked). Both stay default off; neither is worth shipping on this evidence.

### 5.2 Picture (`ser-own-pic-prison`: Series S prison, `VICTORY_WIDE_OWN=2` + `VICTORY_LAND_ASIDE=1` the whole run, captures)

Viewed myself at full size: frame 1750 (the woman's face in profile, hair; the man behind) correct; frame 3950 (the
player's hair from behind) correct; frames 5450, 5700, 6200 (the doorway guard) - the guard has his head, the
player's ponytail is right. `piccheck.py --auto`: 1 BAD (5450, a "local blemish" at x 340-360, y 360-380) and LOOKs
in the late corridor frames; I compared 5450 with the reference it was scored against (`captures-r30b-ab-prison\
frame-5200.png`): the same scene with the player turned slightly differently (more of the shirt's lettering shows,
a hair curl in another place) - a pose difference, not a defect. The tool also marks the run COLD (one capture taken
while pipelines were still being made). Neither switch changes what is drawn, only which thread runs a job or a reset.

### 5.3 The in-place arena, traced (why ~1.2 ms instead of ~4 + 2.8)

Branch `serial-inplace` = `inplace-r34` 2f51f40 + the trace (cherry-pick 67a2be5; local only), build `serial-5`.
Series S prison, 300 s each, trace on: `ser-ip-off2-prison` (baseline) and `ser-ip-on-prison` (`VICTORY_WC_INPLACE=1`).
(`ser-ip-off-prison` was discarded: my own 9-minute analysis ran beside it.) One pair only: the frame difference is
not a measurement of the gain (3 pairs said -1.16, se ~0.9); the stage changes are what this pair shows.

| on the path, ms a frame | off | on | change |
|---|---|---|---|
| frame mean / median | 41.5 / 39.9 | 39.1 / 37.0 | -2.3 / -2.9 |
| submitting thread on the path | 38.1 | 34.75 | -3.4 |
| refreshes ahead of writes | 10.2 | 8.4 | -1.8 |
| copies in the card's memory | 7.6 | 6.0 | -1.7 |
| gathering what to ask about (ledger drain 4.3 -> 2.2) | 5.0 | 2.6 | -2.4 |
| asking the write watch | 1.5 | 0.5 | -1.0 |
| the last refreshes, title bytes under flights' writes | 2.3 | 1.6 | -0.7 |
| **the lists' steps** | **7.0** | **11.2** | **+4.2** |
| landed lists reset | 0.6 | 0.8 | +0.2 |
| title on the path | 2.3 | 3.3 | +1.0 |
| helpers' jobs (thread-ms) / busy processors | 52 / 13.8 | 44 / 13.9 | |

**Reading (measured, one pair).** In place took ~7.6 ms of stage time off the submitting thread's path - more than
the 4 + 2.8 ms the meters promised - but ~4.2 ms came back inside "the lists' steps", outside its refreshes and
fills (the stage's own meter: refreshes 8.0 -> 7.3, copies and fills 2.6 -> 1.9, the rest 5.0 -> 9.1 ms), plus ~1 ms
of title work on the path. My reading (inferred, not proven): CPU reads of the arena, now write-combined card memory
(BAR), by the placed and copy steps of `run_deferred` (`VICTORY_FILL_FROM_CARD` is implied on, so per-draw fills are
not it) and by the title. Finding that step with the trace's spans (a span per step kind in `run_deferred`) is the
cheapest next win: it is worth up to ~4 ms on top of in place's current ~1-2.

## 6. What was not verified

- Open world in Series S, and the open world with the prototypes: not run (the open world X baseline was traced).
- Release builds: everything here is the diagnostics build at 960x540; the trace itself costs ~0.8 ms (se 0.45).
- The walk does not follow into the wide helpers or the title's job graph (section 1, limits); card time is send to
  relay-seen, not GPU timestamps. These never carry more than ~4 % of the path, so they do not change the verdict.
- In place: one off/on pair only; which `run_deferred` step grew by ~4 ms is inferred (no span per step kind yet).
- LAND_ASIDE's give-back on other stages (driver lock?) is a guess; its open-world effect (3.0 ms of resets on the
  path there) was not measured.
- The SMT cost to the submitting thread (it runs on a shared core most of the time) cannot be seen in thread cycles
  (`QueryThreadCycleTime` counts time on a processor, not work done); not measured.
- The picture was checked only for the prototype run (Series S prison); the trace runs change no data path.
- `fault-sites\switch-catalogue.md` not updated with `VICTORY_CRIT_TRACE`, `VICTORY_WIDE_OWN`, `VICTORY_LAND_ASIDE`.

## 7. Recommendation

1. **Stop treating THIN as a serial wall.** Translation is not on the path (0.2-1.5 %); options 2 and 3 are ruled out
   by the trace. THIN still matters as the biggest *processor* consumer (184-271 thread-ms a frame), i.e. through
   saturation, not through waiting.
2. **The single point of failure is `victory-submit`, and with the machine saturated, only removing its work pays;
   moving it to other threads does not** (measured twice today: WIDE_OWN zero-sum, LAND_ASIDE within noise; and the
   in place arena's own gain was half eaten by new work on the same thread). So, in order:
   - finish the in-place arena's last mile: put a span per step kind in `run_deferred`, find the ~4 ms of CPU reads
     of card memory it added, move that step to the card (worth up to ~4 ms on top of in place's 1-2; the trace
     shows the result directly);
   - the remaining write-watch askings (Series X 5-6 ms on the path) and the ledger drain (2-6 ms): remove, not move;
   - the card-copies stage (8.6-10.6 ms): what is taken and recorded each submission, and why so much;
   - free processors before any work-moving design (A2 prepare/emit split, refresh on other threads): hold the
     speculative pipeline compiles (17-28 processor-ms, built: `VICTORY_PIPELINE_SLOW_HOLD`), the title's token poll
     (3-10), THIN's own cost. Only then can a second preparing thread run without waiting for a processor.
3. **Use the trace as the gate for every claimed saving**: `VICTORY_CRIT_TRACE` + `VICTORY_AB` + `crit_fit2.py` show
   per phase whether a change shortened the submitting thread's path stages and where any time went. Three of the
   last "N ms on a meter" claims would have been caught before building.
