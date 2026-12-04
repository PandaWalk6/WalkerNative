# The title late, and the late 1-2 s freezes (engineer Q1, 2026-12-02)

Tags: [M] measured (run named), [D] read from code or a document, [I] inferred.

## Hand-over (read this first)

- **A (the title late): both, about half each, and the title is starved where it waits on its workers.** In the
  title-late stretches of 50-100 ms frames the title's submitting thread (11572) is on a processor 49 % of the time,
  waits on its own events 46 %, is ready-and-not-run only 2 %; meanwhile the title's other threads are 5.6 ready vs 4.1
  running and its recorders 1.6 ready vs 0.5 running, the machine at 15.2 of 16, ours at priority 15 never waiting.
  The title's workers are pinned (recorders to logical 8-12, pool 0 to 0-7) while ours float at TIME_CRITICAL. Cheapest
  lever: `VICTORY_AFFINITY=free` (existing switch) pair; next: translating threads at TIME_CRITICAL only for wanted
  lists. Section A.
- **B (freezes): two signatures, cause not proven.** T = card idle, title stops, budget change 1.2-1.5 s before,
  our card-copy sends and fetches jump just before (pc-slow0 1.7 s, rt-demo 15:54 1.0 s). C = card 85-99 % busy with a
  page-fault burst 5-15x normal and our reads back from the card stalled (up-hv1f 0.9 s, rt-demo 16:00, the old prison
  freezes). Not periodic, not memory/commit, not pipelines. Candidates and tests: B.3. q-sched did not freeze.
- **Then (lead's go-ahead): the affinity pair and the two freeze tests.** `VICTORY_AFFINITY=free` pair is positive and counts (A.6: median 37.5 -> 34.7, p99 88.7 -> 74.6, > 50 ms 19.8 -> 9.25 %, hitches 94 -> 48, title-late class 39.3 -> 18.1 per 1,000; our priority-10 audio decoder waits more). Freeze tests T (B.5) and C (B.6): neither froze; not repeated. Proposal 2: design only (A.5).
- **Runs:** `q-sched-s-city` (line-2 = e54ce81, LINE_FIRST off, city, series-s, 600 s, full bench set +
  `VICTORY_PIPELINE_SLOW=0` + crit trace + `VICTORY_CRIT_PIECES=250` + `VICTORY_AB=20,VICTORY_NOOP_PHASE`, the same
  trace configuration as S1's `sl-pieces-s-city`), with `tools\q1\runstate.py` beside it. No build, no branch, no commit.
- **Tools (`fault-sites\tools\q1\`):** `runstate.py` (the game's threads' scheduler state sampled from outside at 25 Hz,
  at priority 15 so a saturated machine does not starve the sampler, raw QPC = the crit trace's clock; ~0.13
  processor); `lineattr_q1.py` (S1's `lineattr.py` + `--dump-title`: every idle stretch of the submitting thread with
  its cause, the submission that ended it, its pusher and recording threads); `joinstate.py` (the join: per class of
  long frame, what the title's threads and ours were doing in the title-caused stretches); `freezestate.py` (states
  inside every present gap over N ms). Outputs `attr-`, `stretches-`, `join-`, `freeze-q-sched-s-city.*`.

## A. "The game itself is late": working, or ready and not run?

### A.1 What the existing data could and could not say
- [D] The crit trace has no thread state for the title's threads: `LIST_BEGIN`, `HAND`, `LIST_CLOSE` are written with
  `crittrace::ev` (no cycles; `list\thin.rs` 146 / 265 / 290); only our translating threads' pieces, the submitting
  thread's jobs and the relay carry cycles. The per-present `SYS` event is system-wide only. So `sl-pieces-s-city`,
  `sl-first2`, `tx-ab2/3` cannot tell "working" from "ready and not run".
- [M] The machine was full in S1's run: `th\machine-sl-pieces-s-city.txt`, the game 12.0-12.8 processors a minute,
  outside ~1.0, the perf-counter snapshot 15.8-16.0 of 16 in 7 of 11 samples.
- [D] The 11-29 census (`critical-thread-investigation.md` 3.3, 3.7, 3.8, older builds, prison / open world):
  priority raised the title's ready time from 0.7-1.0 to 2.1-3.3 threads' worth; run 6 (CHAIN_PRIORITY=2 + 6
  THIN): title running 3.0-3.4, ready 2.8-3.0. Its sampler ran at normal priority (under-counts Ready).
- [D] **The title's threads are pinned** (`worker-pool-experiments.md`, `hle\modules\affinity.rs`; `VICTORY_AFFINITY`
  unset = "console", the masks go to Windows): pool 0's 8 workers 0xff (logical 0-7), **pool 1's 5 workers = the
  command-list recorders 0x1f00 (logical 8-12)**, pool 3 0x2000, pool 2 0x3fff. Ours (six `victory-list-*`, submit,
  wide, relay, views, aside...) are not pinned and run at TIME_CRITICAL (15); the title's at 10-12.

So a sampled run state was needed; `tools\q1\runstate.py` (no build) beside one city run.

### A.2 `q-sched-s-city` [M] (complete, exit 0, "left out hook" 0, ERROR 0, THE BUG 0; whole scored part median 41.7,
p99 90.3, > 50 ms 28.7 %, longest 327 ms, no late freeze; sampler 0.18 processor at 25 Hz, 17,500 samples)

Title threads from the trace: **11572 puts every submission in the line** (all `SUB_PUSH`, its presents and pacing
waits); **recording threads** 29620 (the most lists; also its GPU-token wait) and 26944, 31132, 7140, 28528, 29052
(the five pool-1 recorders). Warm window (+150..+650 s of the sampler, 12,500 samples):

| threads | running | ready (not run) | mostly |
|---|---|---|---|
| the machine | 15.5 of 16 logical processors busy (>= 15 in 82 % of samples, >= 15.9 in 44 %) | | |
| each pool-1 recorder | 0.19-0.21 | **0.33-0.36** | waiting (UserRequest) 43-45 %, Ready (WrDispatchInt) 23-25 % |
| recorder 29620 | 0.11 | 0.25 | waiting 65 % |
| title submitting thread 11572 | 0.04 | 0.07 | waiting (UserRequest) 85 % |
| title, other 79 threads (incl. driver/system) | 5.1 | 8.9 | |
| ours: 6 translating | **4.84 (prio 15)** | 0.04 | running 81 % |
| ours: submit / wide / relay / views / aside | 0.62 / 0.55 / 0.10 / 0.12 / 0.07 (prio 15) | <= 0.06 each | |
| the game as a whole | 12.3 (ours 6.9) | 12.0 | |

**When the recorders are ready, our threads are on the processors [M]:**

| pool-1 recorders ready | share of samples | machine busy | ours running (translating) | recorders running |
|---|---|---|---|---|
| 0 of 5 | 38.0 % | 15.35 | 6.00 (4.18) | 0.16 |
| 2 of 5 | 17.5 % | 15.54 | 6.84 (5.33) | 2.46 |
| 4 of 5 | 11.7 % | 15.63 | 8.21 (5.17) | 0.76 |
| 5 of 5 | 6.7 % | 15.63 | 8.42 (5.12) | 0.00 |

Our threads never wait for a processor (ready <= 0.06 per group); the title's recorders spend MORE time ready than
running. The title is starved, not idle.

### A.3 Inside the stretches where the line waited for the title [M] (`join-q-sched-s-city.txt`)

Attribution of this run (`attr-q-sched-s-city.txt`, warm): title-caused idle 56.9 s "submission put in the line" +
23.8 s "empty line". Of the 2,265 title stretches over 10 ms (median 30.0 ms, p90 32.9), 1,492 end with the frame's
first graphics submission (Q0, one list that never went through the translating path: no `LIST_BEGIN`, no translated
calls), the rest with one-list submissions on the four compute queues; **all pushed by 11572**. Samples falling in
those stretches, by the class lineattr gives the frame:

| frames (samples / stretches) | title submitting thread 11572 | the title's other threads run / ready | 6 recorders run / ready / wait | ours running (translating) | machine |
|---|---|---|---|---|---|
| 50-100 ms, class **title** (432 / 391) | **Running 49 %, waiting on its own events 46 % (UserRequest), push lock 4 %, Ready 2 %** | 4.09 / **5.55** | 0.49 / 1.62 / 3.89 | 4.39 (3.65) | 15.2 of 16 |
| > 100 ms, class title (20 / 11; few) | Running 50 %, **push lock 40 %**, UserRequest 10 % | 2.80 / 2.75 | 0.10 / 0.50 / 5.40 | 4.15 (2.15) | 14.1 |
| 50-100 ms, class translate (294) | waiting 94 %, Ready 5 % | 4.87 / 7.57 | 1.05 / 2.50 / 2.45 | 5.77 (4.90) | 15.5 |
| <= 35 ms, any class (566) | waiting 99 % (its pacing slack) | 1.60 / 0.96 | 0.07 / 0.15 / 5.78 | 1.84 (0.46) | 5.2 |
| every warm sample (16,765) | waiting 90 %, Ready 7 %, Running 4 % | 4.21 / 7.39 | 1.09 / 1.92 / 2.99 | 6.67 (4.66) | 15.1 |

Reading [M + I]:
- **In the title-late class the title is working, and slowed by starvation of its helpers, not of itself.** The
  thread whose call the line waits for (11572) is on a processor half of the stretch (normally 4 %) and is almost
  never ready-and-not-run (2 %). The other half it waits on the title's own events (UserRequest), while the title's
  other threads are more ready than running (5.6 vs 4.1) and the recorders 1.6 ready vs 0.5 running: the work it
  waits for sits on starved, pinned workers. [I] So roughly half of each title-late stretch is the title's own CPU
  work on its render-submit thread at the start of a frame (its update before the frame's first graphics submission),
  and half is the title's job system being starved by a full machine.
- In the > 100 ms title frames (11 stretches only) 11572 waits 40 % on a push lock (WrPushLock): a kernel lock such
  as the process's address-space lock, which our protection changes / mappings also take [I, not verified, small sample].
- Our threads never wait for a processor (ready <= 0.06 per group); ours run 4.4-6.9 processors at priority 15, the six
  translating threads 3.7-4.9 of them, S1 found them mostly on lists not needed yet (60-69 %).

### A.4 What would help, and what it costs (not built, not measured)
1. **`VICTORY_AFFINITY=free`** (existing switch in `hle\modules\affinity.rs`, default "console"; no build): the title's
   workers stop being pinned (pool 0 to logical 0-7, the recorders to 8-12, pool 3 to 13) and can take whatever
   processor is free instead of waiting behind our TIME_CRITICAL threads on their own few. The switch's own note:
   recording 210 -> 165 ms summed a frame with the masks lifted. Cost: one off/on pair (city, warm by +20 s). Risk: the
   title's code that reads its masks back (the switch answers with what the title set).
2. **Two-tier priority for the translating threads** (small change in `list\thin.rs` + `chainprio.rs`, on top of
   `VICTORY_LINE_FIRST`, which already knows which recordings the line waits for): TIME_CRITICAL only while translating
   a wanted recording, the title's level or below while translating lists not needed yet. Gives the starved title
   workers ~3-4 processors in exactly these moments without delaying the line's next list. Cost: one
   `SetThreadPriority` per change (~1 us), a build and a pair.
3. Fewer translating threads in those frames: blunt (11-29: 6 THIN beat 4 by 3.7-6.5 ms); not recommended alone.
4. Pinning ours off 8-12 instead: collides with pool 0 (0-7) and leaves ours 3 logical processors; (1) is simpler.
5. "Nothing, the title has more work": true for about half of the stretch (11572's own running); the late submission
   is the frame's first graphics one (Q0, not recorded through the translating path, so no pass or draw count can be
   named from the trace) and the compute one-list submissions on Q1-Q4.

## B. The late 1-2 s freezes

### B.1 The moments [M] (present traces, `stability.load`, UTC)

| run | build, scene | gap | from (UTC) | after the scored start |
|---|---|---|---|---|
| `pc-slow0-s-city` | line-2, city S, quiet bench set | 486 / **1,709** / 607 ms | 15:10:16.33 / **15:10:18.78** / 15:10:21.24 | +463 / **+467** / +468 s |
| `up-hv1f-s-city` | views-writer-3, city S, told + card checks (52 ms frames) | **929 ms** | 14:46:00.63 | +490 s |
| `rt-demo-chk-prison` | rays-6, rays on, prison 1920x1080, idle scene | 459 / **1,039** / 574 ms | 15:54:01.94 / **15:54:02.40** / 15:54:04.27 | +145 / +146 / +147 s |
| `rt-demo-chk-prison` | (same) | 716, 402, **1,363**, 439, 753, 805 ms back to back | 16:00:06.1 - 16:00:10.7 | +509 - +513 s |

Not the same title frame (pc-slow0 frame ~13,530-13,560, up-hv1f present ~10,200, rt-demo ~5,120 and ~14,800) and
not the same period (+467, +490, +146, +511 s): no fixed periodic job of ours lines up [M]. None of the traced city
runs (`sl-pieces`, `sl-first`, `sl-first2`, `sl-pair1-off/on`) has a late gap over 700 ms; their only long gap is the
load at +43 s [M].

### B.2 Two signatures, not one [M] (the 1-s meter blocks around each gap; `i3\blockdiff.py` against the minute before)

**T - "the title stops, the card idles" (pc-slow0 1.7 s; rt-demo 15:54 1.0 s).** Same sequence in both:
1. 1-2 s before: the submitting thread's "snapshots ... for copies in the card's memory" jumps 2.4 -> 20-22 ms a frame
   and "sends and hash passes recorded" 1.5 -> 20 ms; the relay's "waited ... for fetches of card copies' pieces"
   0.5 -> 15.6 / 16.6 ms a frame; the title waits 46.0 / 46.2 ms a frame at presents (normally 0-3): for that second
   WE are the wall. A ~0.5 s hitch (486 / 459-511 ms).
2. A card-memory budget change is logged within 1.2-1.5 s before the long gap: pc-slow0 14,517 -> 14,856 MB at
   15:10:17.64; rt-demo four changes in 0.26 s (14,717 -> 15,209 -> 14,812 -> 15,209 -> 14,877) at 15:54:01.0-01.25 and
   one more (14,827 -> 14,571) at 15:54:03.43, inside the gap.
3. The gap block: "nothing of ours queued" 94.4 ms a frame (card 21 % busy) / 1,006.7 ms (3 %); the submitting thread
   worked 27.5 / 36.9 ms a frame; the title waited 1.8 / 0.0 ms at presents and 0 for room and drains; translated list
   calls 3,123 a frame in rt-demo's gap block (normal ~50,000): **the title did not submit, and was not in any of its
   waits on us.** rt-demo's relay waited 490.2 ms a frame for fetches of card copies' pieces in that block (pc-slow0's
   2.6). Then a ~0.6 s hitch (607 / 574 ms; pc-slow0's relay fetches 60.2 ms a frame there).
4. Nothing else: page faults normal (484 / 221-360 a frame against 360-760), no heap or window made, staging blocks
   unchanged, PC memory 23-25 GB free and 49-53 GB commit left, process time normal; DirectStorage holders unchanged.
- In both runs this is the ONLY place after the scored start where the card-copy snapshot jump, slow relay fetches and
  a budget change coincide. Their other budget changes (pc-slow0 +395, +574 s; rt-demo +38, +544, +624 s) and other
  snapshot jumps (rt-demo +5, +64, +510 s) come alone, without a stall [M, `marks.py` in my scratch].

**C - "the card is full and we wait on it" (up-hv1f 0.9 s; rt-demo 16:00 cluster; the old prison freezes).**
- up-hv1f's gap block: card 85 % busy; the submitting thread waited 58.2 ms a frame for flights (0.56 waits: "a
  buffer copy at its place +0x800" in shader writes declared over 0xffc457e1f0+0x1800; settles "title memory read"
  58.2) and worked 150.1 ms a frame; the relay waited 102.7 ms a frame for fetches of card copies' pieces (the only
  slow fetch line of the run); **page faults 5,785 a frame** (run 1,000-1,300). No budget change within 74 s.
- rt-demo 16:00:04-10: card 74-99 % busy; the relay waited 315-651 ms a frame for the card with nothing to land;
  settles 108-533 ms a frame; **page faults 17,545 a frame** (normal 600-1,000), the process ran 1,168 ms user + 237 ms
  kernel a frame, private bytes in memory +1.7 GB in 10 s, page heaps 503 -> 522 -> 542 (+20 a 5 s), windows 75 / 53
  made, soft views kept 17,398 in 5 s. Commit fine (25 GB free, 49 GB left).
- The combination's prison freezes (integration.md I3.1, I4.4) were this shape: card 86-96 % busy, relay fetches
  ~940 ms, page faults 2,450-3,600 a frame, and our threads ending driver calls together.

### B.3 What the evidence names, and the cheapest tests

Common to all [M]: no pipeline pending or made, no commit or RAM pressure (23-26 GB free, 48-53 GB commit left), no
DirectStorage change, not a fixed frame or period. In every freeze one of our reads back from the card stalls for
hundreds of ms (relay "fetches of card copies' pieces" 103-490 ms a frame, or "waited for the card with nothing to
land" 315-651, or the submitting thread's flight waits 58 ms) while the title is in none of its waits on us. The
q-sched run did not freeze (no gap over 330 ms after the scored start), so no scheduler state of a freeze exists yet.

**T (card idle, title stopped; pc-slow0, rt-demo 15:54): the two most likely causes.**
1. [I] **The system's video-memory manager rebalancing** (the budget lines; rt-demo's four in 0.26 s) holds the card's
   copy that our fetch of a card copy waits for, and the title is blocked on those bytes in a path of ours that the
   line does not count as a title wait (a landing / a guarded read). Predicts: in the gap the relay sits in one long
   card wait for a fetch (crit trace `RELAY_WAIT`), the title's threads Waiting (UserRequest / WrAlertByThreadId)
   inside our code, a budget line within ~2 s every time. For it: rt-demo's 490 ms of fetch in the gap block; the
   budget lines in both. Against: pc-slow0's gap block has only 2.6 ms a frame of fetch (~50 ms in all).
2. [I] **A pause of the title's own** (a streaming or memory step of its own) whose writes first made our card-copy
   sends jump (the 20 ms snapshots, the fetches) and which the system answers with a budget move. Predicts: the
   title's threads Running or waiting on each other (title job sync, its workers Running/Ready) during the gap, the
   relay idle.
- **Cheapest test (no build):** repeat a run that froze with `tools\q1\runstate.py` beside it (and the crit trace):
  `pc-slow0-s-city`'s exact settings on line-2 (about even odds of a freeze per run, I3.1); then
  `python -I tools\q1\freezestate.py <label> --min-ms 400` names every thread's state and wait reason in the gap, and
  the trace's relay waits say whether a fetch was in flight. Cost: one 600 s run + a trace walk.

**C (card busy 85-99 %, page-fault burst; up-hv1f, rt-demo 16:00, the old prison freezes): the two most likely.**
1. [I] **Residency / paging work below us while the card is full**: the page-fault burst (5.8k-17.5k a frame against
   0.6-1.3k), new page heaps and windows (rt-demo +20 heaps, +128 windows in 10 s) and I4.4's clusters of driver calls
   ending together (`CreateCommittedResource` 256 B-64 MiB, `ExecuteCommandLists`) after 200-600 ms. Predicts: with
   F's create-site meter, several of our driver calls end in the same millisecond in the gap.
2. [I] **One long piece of card work of ours** (an upload/copy burst queued ahead of the fetch). Predicts: the card's
   own stamps show one submission of ~0.5-1 s in the gap.
- **Cheapest test:** F's `freeze-2` build with `VICTORY_DRIVER_SLOW_MS=20;VICTORY_CARD_SPANS=1` (+ the list buffer pool
  A/B already queued by F) and `runstate.py` beside, on the rays prison demo (two type-C episodes in one run).

### B.4 The submitting thread in each freeze [M] (1-s meter blocks; no crit trace in these runs)
- pc-slow0 (T): worked 27.5 ms a frame (normal 21-24), otherwise idle on an empty line; no flight or card wait (0.0);
  the card idle 79 % by our clock.
- rt-demo 15:54 (T): worked 36.9 ms a frame; the line empty; 3 % card use; the relay in its fetch wait (490 ms a frame).
- up-hv1f (C): worked 150.1 ms a frame, of it 58.2 ms waiting for flights (settles for "title memory read": a buffer
  copy at its place under declared shader writes); the relay 102.7 ms a frame in fetches.
- rt-demo 16:00 (C): worked 138-594 ms a frame, settles 108-533 ms a frame (title memory read), the relay 315-651 ms
  a frame waiting for the card.

## Not verified
- A: the split "own work / waiting on its workers" of 11572 is from 25 Hz samples (432 in 391 stretches, ~1 per
  stretch), one run, one scene; the > 100 ms class has 20 samples. What 11572 runs while Running (title code or a
  hook of ours on its thread) is not known: no stacks were taken. The push-lock reading is an inference.
- A: the sampler costs ~0.18 processor at priority 15 on a full machine; this run is slower than S1's
  (whole-run median 41.7 vs 40.8, > 50 ms 28.7 vs 22.8 %), so absolute ready counts may be a little high.
- A.4's levers are not built or measured; `VICTORY_AFFINITY=free` has no recent pair in this line.
- B: no freeze has a scheduler census or a crit trace yet; both signatures' causes are candidates only. The prison
  combination freezes are compared from integration.md's numbers, not re-read.

## A.5 Proposal 2, design only (the lead's order: not built)
Two-tier priority for the translating threads, switch `VICTORY_THIN_TIERS=1` (default off), on top of `VICTORY_LINE_FIRST`:
1. `chainprio.rs` leaves `victory-list-*` out of its TIME_CRITICAL set when on; in `list\thin.rs` `Recording::run`
   (~545) a thread sets its own priority when it takes a recording: TIME_CRITICAL if `recording.wanted` (LINE_FIRST's
   mark from `want()`), else THREAD_PRIORITY_NORMAL (10 in our ABOVE_NORMAL process, the recorders' level); only on a
   change (a thread-local last level), so ~1 us per switch.
2. A recording that becomes wanted while a NORMAL thread translates it: `want()` sets a per-recording "raise" flag the
   thread reads at the next piece boundary (where LINE_FIRST already looks, ~558), so it is raised within one piece
   (0.1-0.5 ms); the submitting thread, relay and helpers stay TIME_CRITICAL.
3. Measure as this pair: runstate.py (recorders' ready share, ours ready), LINE_FIRST's per-second counters (wanted
   waits must not grow), queued/translating waits by lineattr class, then an untraced off/on pair; risk: a non-wanted
   list left at NORMAL behind the title's threads becomes wanted mid-piece and waits up to one piece longer.

## A.6 The affinity pair (proposal 1, the lead's go-ahead) [M]
`q-t-aff-off-s-city` (VICTORY_AFFINITY unset) then `q-t-aff-on-s-city` (`=free`), line-2, city, series-s, 600 s, full
bench set + PIPELINE_SLOW=0 + LINE_FIRST=1 + METER_THREAD=1, no checks; both also with the crit trace + CRIT_PIECES=250
(for the class counts) and runstate.py + machine.ps1 beside. [D] `free` only stops the title's own SetThreadGroupAffinity /
SetThreadAffinityMask / SetThreadIdealProcessorEx reaching Windows (answers as if applied); ours and all priorities
untouched. On arm: "80 set calls ignored, masks seen: 0xffff x33, 0x3fff x12, 0x1f00 x11, 0xff x8 ...; 4 ideal-processor
calls ignored". Both complete, exit 0, hook 0, ERROR 0, THE BUG 0, no new WARN kinds; neither COLD START ("pending 0,
queue drained at +0 s"); outside load 1.09 vs 0.73 processors (difference 0.36 < 0.5): **the pair counts**. Same
seconds: 52..711 s after each arm's first present (`q1\pair.py`); class counts from the same second (lineattr
`--warm-epoch`).

| | off (pinned) | on (free) |
|---|---|---|
| frames in the window | 16,050 | 17,406 |
| median / mean / p99 / p99.9 / longest ms | 37.5 / 41.1 / 88.7 / 145.3 / 311 | **34.7 / 37.9 / 74.6 / 116.8 / 246** |
| over 35 / 50 / 100 ms | 58.4 / 19.8 / 0.586 % | **48.7 / 9.25 / 0.276 %** |
| hitches over 100 ms | 94 | **48** |
| steady (within 2 ms of the median) | 12.9 % | **33.6 %** |
| title-late class per 1,000 warm frames (50-100 / > 100) | 39.3 / 0.99 | **18.1 / 0.40** |
| translate classes per 1,000 (50-100 and > 100) | 117.2 | 48.0 |
| busy class per 1,000 | 37.1 | 25.7 |
| line idle, ms in all: translate / title | 128,126 / 101,656 | 91,090 / 100,807 |
| translation threads (all six), ms a frame (meter median) | 212.1 | 198.4 |
| submitting thread worked, ms a frame | 28.4 | 28.2 |
| run state running / ready: recorders (6) | 1.08 / 1.72 | 1.02 / 2.42 |
| title's other threads | 4.32 / 7.39 | **5.00** / 6.11 |
| ours at TIME_CRITICAL (translating / submit / wide) | 4.71 / 0.63 / 0.53, ready <= 0.08 | 4.70 / 0.68 / 0.51, ready <= 0.06 |
| ours at priority 10: audio decoder ("victory XMA decoder"), late-wait | ready 0.32, 0.24 | **ready 0.51, 0.51** |
| machine busy (16) | 15.36 | 15.17 |

Reading: unpinning gives the title's other threads (job workers) +0.7 processor and the frame much better pacing
(p99 -14 ms, > 50 ms halved, hitches halved, steady 13 -> 34 %); the title-late class halves and the translate class
falls by 60 %. The recorders do not run more (1.0-1.1 in both; more of them ready): the gain is in the title's
workers. Worse: our priority-10 threads wait more for a processor (the audio decoder's ready share 0.32 -> 0.51 of
the time, late-wait 0.24 -> 0.51); no audio warning in either log, but nobody listened. Not verified: one pair, both
traced (the trace's own load makes absolute figures ~3 ms higher than untraced bench runs), arms 50 minutes apart.

## B.5 Freeze test T: `q-t-frzt-s-city` (pc-slow0-s-city's exact settings, verified identical, on line-2 + crit trace; runstate.py + machine.ps1 beside) [M]
Complete, exit 0, hook 0, ERROR 0, THE BUG 0, not cold; scored part median 38.4, p99 84.1, > 50 ms 20.4 %.
**No 1-2 s freeze; not repeated (the lead's rule).** Its only stall: 350 / 513 / 496 ms at +256 s after the scored
start (21:30:47.7-50.4 UTC). `freezestate.py`: all our threads idle (translating, submit, relay waiting), one title
thread running through the gap and a pipeline maker (`victory-pipelines-9`) running in 13 of 13 samples; the log has
first binds and "shader translated" at frames 7004-7016 right there. A pipeline stall, not the T class (no budget
line, card-copy sends normal). Nothing about T is ruled in or out by this run. With q-sched (the same settings + CRIT_PIECES,
no freeze) that is 0 freezes in 2 runs of pc-slow0's configuration.

What the layer could do about T (if candidate 1 holds) [D for the facts, I for the remedies]: the fetch cannot skip
the card's copy once the bytes exist only in the card copy, but (a) the layer never calls `SetResidencyPriority`
(only `MakeResident` in `host.rs` 337, `indirect.rs` 2011-2018): giving the card copies and the readback/landing
buffers D3D12_RESIDENCY_PRIORITY_MAXIMUM asks the system to evict others first when it rebalances (one call per heap
at creation); (b) `RegisterVideoMemoryBudgetChangeNotificationEvent` would let the relay know a rebalance is under way
(today the budget is polled once a second and logged afterwards); (c) for pieces the title reads back often, keep the
PC-side copy current at landing so the title's read needs no fetch.

## B.6 Freeze test C: `q-t-frzc-s-prison` (F's freeze-2 build, F's fz-sites1 combined set with DRIVER_SLOW_MS=20, CARD_SPANS=1, CREATE_SITES=1, + PIPELINE_SLOW=0, prison, series-s, 600 s; runstate.py + machine.ps1 beside) [M]
Why this configuration: freeze-2 has no ray-tracing code (rays-6 = e254fa1 has CARD_SPANS but not the driver meter,
`git merge-base`), so the rays demo could not run with both meters; the prison in-place + pull combination is where
the C freezes were first found (I3.1, 4 of 7 runs) and freeze-2 carries both switches. Complete, exit 0, hook 0, ERROR
0, THE BUG 0, meter on, not cold. **No freeze**: scored part median 33.3, p99 64.0, > 50 ms 4.35 %, longest 167 ms,
23 hitches; slow driver calls after the scored start: 2 (CreateCommittedResource 32 ms on victory-list-2, Signal 22 ms
on the texture-pages thread). Nothing about C is ruled in or out; one more data point that the C freeze is rare in
the prison on the current set (F's freeze-1/2 runs: one 0.8 s stall in 4 runs).

What makes the heaps/windows burst in C (rt-demo 16:00) [M counts, I reading]: in the 10 s holding the cluster the
texture-page mapping thread went from 123 to 383 mapping calls a 5 s (1,281 -> 3,418 pages), page heaps 503 -> 542,
windows 75 + 53 made (588 MB), soft views kept 17,398 in 5 s, page faults 17.5k a frame, private bytes in memory +1.7
GB: the title streaming in new tiled-texture pages and new buffer memory, and the layer answering on the hot path.
[D] Each page heap is a 64 MiB `D3D12_HEAP_TYPE_DEFAULT` heap made on demand inside `take` under the pool's mutex
(`pool\pages.rs` 250-258) **without `D3D12_HEAP_FLAG_CREATE_NOT_ZEROED`** (only `texture.rs` 2819 uses it), so the
system zeroes 64 MiB per heap while the card is full. What the layer could do [I]: make page heaps ahead on a
background thread (a few spare ones while under the budget's 85 %), create them `CREATE_NOT_ZEROED` (texture pages are
written before they are read), and take windows for new buffer memory from a pool instead of a new committed buffer on
first use; F's list buffer pool already covers the small per-frame creates.
