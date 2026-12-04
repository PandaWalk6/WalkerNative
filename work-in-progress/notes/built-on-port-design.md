# What to build on the told-writes port to raise the frame rate: a design study (2026-11-29)

This is a read-only study. I did not edit source, run cargo or start the game.

- Code read: `candidate-5080-graphics-noback\source\crates\victory-gpu\src` (paths below are relative to it).
- Measurements re-read: `per-draw-cost.md` (r14 build) and `native-uploads-budget.md` (r18c build; sections 0-6 were complete
  when I read them).
- Log re-read: `bench-seriess-5080-gameplay-r18c-native-ab\stderr.log`, with its 5 s meter lines.
- Timelines re-read: `chain\tl2.*.txt` and `chain\r3/r4.phases.csv`.
- `zero-copy-feasibility.md` appeared at 00:32, near the end of this study. I read sections 0, 2, 3, 5 and 8; sections 4.4 and 6
  are written against its verdicts.

Wherever I give an estimate, it rests on the measured cost of a stage and on the measured pass-through:

- Joining parts (R3): 1 ms of submit work removed takes **0.45-0.54 ms** off the frame at 5.5-6.2k draws, **0.77** at 4.5k, and
  **1.11** at 3.9k.
- Fewer THIN threads (R4): with a 4th THIN thread every submit stage runs **10-17 % slower**.

Every estimate here is an estimate; nothing was built.

---

## 0. Summary

1. **The frame today is one ordered consumer.** The `victory-submit` thread takes the line of the title's submissions in call
   order (`queue/behind.rs`, `Lane::serve` → `step` → `Job::go`). For each of ~17 host submissions it runs `Host::submit`
   (`host.rs:6087`) under the submission lock, fanning work out to `victory-wide-*` and `victory-heap-sync` and joining it.
   Around it:
   - the title already runs one frame ahead (`VICTORY_SUBMIT_FRAMES=1`);
   - the card runs up to two frames behind (`VICTORY_LATE_WAIT=3`, `VICTORY_RELAY=2`, 0 settles a frame);
   - THIN translates beside it at 89-98 % busy.

   So the "two frames in flight" of the outside summary **already exists end to end**. That was the fox fork's idea, ported
   (`behind.rs` header). What is serial is the **preparation itself**.
2. **What told writes unlock** (2.2 has the full table). Discovery had to read title memory at each submission's turn, in order, under the journal: a
   write-watch asking is a destructive global read, and the title keeps writing the next frame's data into the same pages.
   - Tells change that. A submission's inputs are fixed from the title's submit call until our late fence. The exceptions are
     memory that our own CPU emulation of earlier lists writes (title copies, steps of ours) and memory that earlier flights'
     shaders write.
   - Those writers are all known after translation. So most reads can move **earlier** (look-ahead over the ~15 entries
     waiting in the line) and run **in parallel**.
   - Bookkeeping (nets, feeds, ageing) can move **later**.
   - Dirtiness can be **pushed** at tell or note time, instead of pulled by 20k bind-time range checks.
3. **Design A, pipelined submission.**
   - A1, look-ahead preparation of queued submissions under a hazard rule: **-6 to -8 ms** of serial work once B1 is in,
     -8 to -12 without it.
   - A2, a prepare/emit split onto a second thread: **-5 to -7 ms**.
4. **Design B, eager work at tell time.**
   - B1, push *dirtiness* per host copy, so a clean refresh is O(1) without a journal walk: **-6 to -10 ms** of serial work,
     and it removes CPU rather than moving it. Most of its target is the wc arena's buffer copies, which zero-copy's first step
     puts in place, so it is conditional.
   - B2, push *bytes* at tell: only ~half of the told bytes are final when told, and zero-copy makes it moot: **-1 to -3 ms**.
5. **Design C, settles and micro-stalls.** The logs show **0 settles** and value waits costing 0.0 ms. What is left:
   - the sweep's settle every ~1-1.5 s (a 5-8 ms hitch);
   - title threads' blocking fence waits that wait for the whole line (0.1-2 ms a frame);
   - synchronous submissions;
   - `merge_under_writes` (1.3-2.3 ms).

   Together: **-1.5 to -4 ms mean**, and most of each second's hitch.
6. **The wall behind all of it is THIN.** In heavy scenes it is only **2-3 ms below** the frame.
   - At 6k draws, A+B+C alone move the frame from ~59 to **~48-51 ms**.
   - With THIN's per-draw work cut by 60-80 thread-ms, they reach **~32-36 ms**.
   - At 4.5k draws the projection is **~27-31 ms**.
   - Total CPU is the risk after that: the title alone burns 218-268 CPU-ms a frame.
7. **Order.**
   - Stage 0, in the port first: close the correctness gaps behind the stray geometry, and cut the told bookkeeping and the heap
     cost (the sibling report's #1 and #2).
   - Stage 1: A1 for fills and textures, with the hazard census.
   - Then C, then B1 *if* the wc arena stays a copy (the zero-copy report puts the wc arena in place first; that removes most of
     B1's target), A1 for refreshes, the THIN cuts in parallel, and A2 last.
   - **The first stage is `VICTORY_AHEAD=fills,textures|verify`** (section 6.3). It is the part no zero-copy step touches: the
     zero-copy report keeps "copies and fills" and the CPU detiling of textures.

---

## 1. A frame today

### 1.1 Stages, threads, what each reads, where it blocks

Figures are from the r18c heavy scene with the umbrella on (`native-uploads-budget.md` 2a/2b), ms a frame, unless marked.

| # | stage | thread(s) | reads | writes | blocks on |
|---|---|---|---|---|---|
| T | the title records frame F+1 (list calls become words in `list/thin.rs` `Front::put`); its writers tell (allocator stubs, memcpy imports, unlock hook, flush helper, slab pop...) into per-thread rings (`ledger.rs` `push`) | ~22 title threads, 218-268 CPU-ms | its own state | title memory, rings | its present: `behind::present` → `wait_presents(1)`, **23-35 ms**; its own fence and event waits |
| X | translation: bind, descriptor tables, views, draws; queues `Step::Refresh`/`Fill`/`Copy`/`Texture`/`Run` into `HostList.deferred` (`defer_refresh` host.rs:7709) | `victory-list-0..3` (THIN), 164 CPU-ms, meter 213 thread-ms, 0.90 busy a thread | title descriptor records, list words, pipelines | host lists and tables, steps | heap lock (14.7), paging waits, `aside::Coming::wait` at close (2-4), slot exhaustion (`settle_for_fence`, rare) |
| L | the line: unfolds `Job::Lists` once translated (`jobs_of` → `list::detach`), joins parts (`take_along`, `VICTORY_JOIN_PARTS=8`: 28 title submissions → 17 host, 12 joined) | victory-submit | `Lane` state | `Job`s | THIN output (idle 0.35-0.9 ms); outside jobs **6.4** |
| P | `Host::submit` preparation, under `self.submitted`: card-steps plan; `late_blocked`; heap-sync round begun; `ledger::drain`; `watch::ask_once` (the wc readers, cached GPU memory); `stale_under_flights` → `merge_under_writes`; `Batch::refresh_front` (wide); `run_deferred` (Copy, Fill, Refresh, Run, Texture, Placed; flushed to wide at every title write); `batch.fill`/`flush`; `ask_once_end`; snapshots | victory-submit + wide ×6 | **title memory** (refreshes, fills, copies, textures), ledger segments, journal, kernel write watch | copies' CPU sides, `card.dirty`, title memory (Copy dst), list upload memory | wide joins **3.3**; heap lock **4.2**; other locks 2.8 |
| E | `card_before` (host.rs:4773): `card_dirty(sent_as)` under `QUEUE_ORDER`, `send::take` (bytes into the submission's own memory), the sync list (sends, scatter pairs, rehash) executed at once, compare list after; `drop(heaps_synced)`; `make_waiting`; `ExecuteCommandLists` per part + `Signal`; `Flight` into `LINE`; `land()` resets recycled lists | victory-submit | copies' CPU sides, taken runs | the card's queue | heap-sync join (0.03); driver Close/Reset ~2 |
| R | the relay (`relay_worker` host.rs:3901): waits for the card, fetches card copies' pieces (copy queue), merges what shaders wrote (29.8 MB a frame, `victory-land-*`), read-backs, bottom-of-pipe writes, fence signals, **in line order** | `victory-relay` + `victory-land-1..3` | card copies, references | title memory, fences | the card (14 ms waiting with nothing to land), fetches (3.7) |
| G | the GPU: one direct queue + the copy queue for fetches | card | | | idle **27.8 ms of 59**, 25.6 of it while the submit thread worked |

Stage meter of the submit thread, heavy ON, ms a frame (it sums to the frame):

| item | ms |
|---|---|
| jobs ("worked") | 52.6 |
| asking the write watch | 9.3 (of it "finding what to ask" 6.2) |
| title bytes under flights' writes | 2.3 |
| lists' steps | 29.8 (refreshes 15.0, copies and fills 7.2, the rest 7.6) |
| copies in the card's memory | 7.0 |
| sending | 1.45 |
| outside jobs | 6.4 |
| **frame** | **59.0** |

Sampler, the same thread: told-path code 12.4, old-path discovery 6.3, NT heap leaf 9.7, plus 4.2 ms waiting on the heap lock.

### 1.2 Timeline of one heavy frame (~59 ms, 6k draws)

```
ms               0        10        20        30        40        50      59
title thr.     [record F+1: list calls -> words; tells -> rings .....][wait in Present(F+1) for Present(F) to be sent 23-35]
THIN x4        [translate F+1 as 1024-word chunks arrive: tables, views, draws; queue steps ....................] 0.90 busy
line           F: ~15 entries waiting when one is added (most 36); 28 title submissions -> 17 host; then Present(F)
victory-submit [S1 ][S2  ][S3 ] ... [S17 ][Present F]  every Si = L+P+E, strictly in line order, one at a time
  one Si:        drain|ask|under|front refr.|steps: copy fill refr. tex|snap|card sends+hash+cmp|heap join|ECL|land()
wide x6             ***     ****   **  ***           (joined inside Si: 3.3 ms of waiting a frame)
heap-sync        r   r   r   (rounds early every 4 ms: VICTORY_HEAP_SYNC_EARLY; joined at "the heaps' records")
GPU direct          [S1]   [S2] [S3]    ...       idle 27.8 ms, 25.6 of it "behind us"
copy queue                [fetch]       [fetch]
relay + land        [land S1: fetch, merge, read-backs, bottom-of-pipe, fences][land S2] ...   (in order)
title waits    <----- fences / values set by the relay (a "blocking fence wait" now and then; in tl2.190 frame 1
                      the chain ran land-1 22 ms -> relay "telling the title" -> title 40 ms -> THIN -> submit)
```

The chain each present came out of (R2 timeline, ON, ms a frame):

| group | ms |
|---|---|
| victory-submit | 23.0 |
| helpers (wide, heap-sync, relay, land) | 17.4 |
| card | 9.2 |
| title | 3.6 |
| THIN | 0.5 |

### 1.3 What really orders the 17 submissions

**On the GPU,** the order is a single host direct queue, in title-call order. The title's cross-queue waits for memory values
(18 a frame) are met by a flight's bottom-of-pipe write without a CPU wait: `late_met_known` (host.rs:3669) and `take_along`.
The frame account reads "waits for memory values: 36 looks 0.0 ms" and "0.0 held submissions run at the present". No CPU time
goes here.

**True data dependencies on the CPU side**, which any reordering must keep:

1. **Our CPU emulation of the title's GPU copies and our own steps writes title memory when a submission is prepared.**
   - `Step::Copy`, `Step::Placed` and `Step::Run` do this; `Run`'s write set is unknown.
   - Every later read of that memory (refresh, fill, texture, copy source) must come after them.
   - This is why `send::take` keeps each submission's bytes as they were when it was prepared (`host/send.rs` header: "a value to
     a buffer, a draw that reads it" twice in a row).
2. **Memory written by earlier flights' shaders,** and texture read-backs, must have landed before the CPU reads it:
   `late_blocked`/`blocked_by` (host.rs:3154/3403), `stale_under_flights`, `relay_wait` (0 settles a frame now).
3. **Card sends must stay in order** with the hash and compare passes and with the relay's fetch numbering: `QUEUE_ORDER`
   (host.rs:2879), `card_dirty(sent_as)`, `card_merge_relay`.
4. **The title's raw descriptor copies must be mirrored** before the lists that index those slots run (heap-sync, once a
   submission).
5. **Fences and values the title waits for** are set only after their flight and every earlier flight has landed. They are
   never set early.

**Implementation order only** (not data):

| constraint | where |
|---|---|
| one preparation at a time, under one lock | `self.submitted`; `shadow::PREPARED` says "the submission being prepared" |
| one write-watch asking a submission | `VICTORY_ASK_ONCE` |
| one ledger drain a submission; the hold counted in drains | `ledger.rs:1739` |
| every pending refresh flushed at every title write | `Batch::title_written_at`; `VICTORY_NARROW_WRITES` off |
| a sync list and a compare list per submission | `card_before` |
| the present done on the submit thread | `show_planes`, 1.8-3.3 ms |
| joins stop at an untranslated `Job::Lists`, a present, an unmet fence, or a `Copy`/`Run` in the next part | `joinable` |

### 1.4 Where the floors are (heavy scene, 6k draws)

| limiter | today | evidence |
|---|---|---|
| submit chain | **59** (52.6 jobs + 6.4 line) | slope 1.11 (R1), 6/6 pairs (R3) |
| THIN, 4 threads | **~56-57** (2-3 ms below the frame); 0.98-0.99 busy at 3 threads | R4 |
| GPU | ~25-31 ms of work (43-57 % busy), including our 177 hash and 392 compare passes and the scatter | card clock line |
| title | 23-35 ms of slack at every present | behind line |
| total CPU | 8.3-9.6 logical CPUs busy of 16 (8 cores); title 3.7-4.7, THIN 2.2-3.0, ours ~1.9 | R4 text |

At 4-4.5k draws the THIN wall is ~5 ms or more below the frame, so savings pass through more fully (R3: 0.77-1.11).

---

## 2. Why discovery serialized, and what told writes permit

### 2.1 What discovery forced to happen "now", in order

- **The write watch is a destructive global read.**
  - `GetWriteWatch` with reset (`watch::kernel_written`) hands out "written since the last asking" once. That has to be noted
    in one journal under an asking number (`JOURNAL` write lock).
  - Every copy's take is judged against those numbers (`copy_stale`: `write > taken`).
  - It has to be asked after the title's submit call (the writes are done) and copied right after. The title is a frame ahead
    and keeps writing the same pages for later frames, and whatever lands after the asking belongs to the next submission.
  - Asking earlier was tried and dropped: `VICTORY_ASK_EARLY` (watch.rs:742) asked 650 more times a frame, "12 to 18 ms where 9
    were", because the title rewrote what was asked.
- **Guards fault on the first write after a re-arm.** The re-arm (`VirtualProtect`) is done at the submission under the guards'
  lock, which faulting title threads also take. That couples title threads to the submit thread: R2 OFF has the title on the
  chain for 23.5 ms.
- **A refresh is a pull by binding.** Each bound range asks "what changed here since this copy last looked": 20k steps and
  ~13 GB of ranges a frame → 5.8k refreshes → page walks over the journal. A range can only be answered after the asking.

So reads of title memory for submission N could only be done at N's turn, by the thread that owns the asking: serially.

### 2.2 What the tells change

A tell gives an exact range and a moment. There are two kinds (`ledger.rs:412-420`, `ledger/told.rs:78-89`):

- **Told after the bytes:**
  - `AFTER`: the flush helper, the index builder, the memcpy imports since round 13;
  - `AT_WRITE`: our own writes, page trailers;
  - `SRC_EXACT`: the palette filler;
  - `SRC_SUBMITTED`: upload blocks at their list's submission;
  - lock windows told at the unlock (round 18).

  The bytes are final at the tell, until the next tell.
- **Told at allocation, before the fill:**
  - `ALLOC`: the pool allocators, the ring, the slab pop;
  - `SRC_HANDOUT`, `SRC_HOOK_BEFORE`.

  The bytes are final only by the title's submit call of the list that reads them. That is why the hold re-publishes them for 6
  submission drains (`hold()`).

Three facts make reordering legal:

1. **The title's own discipline (console semantics).** The title does not rewrite memory a submitted list reads until a fence
   behind that list is reached. Our fences are set only after landing, so later than on the console. So from the title's submit
   call of job J until J lands, J's inputs change only through (a) our CPU emulation of earlier jobs (`Copy`/`Placed`/`Run`, read-
   backs), and (b) earlier flights' shader writes landing. Both are known once the earlier jobs are translated: their steps are in
   `HostList.deferred` and their declared writes in `LINE.written`.
2. **The ledger's segment number (`SEQ`) is an epoch.** A view records what it has `seen` (`View`, ledger.rs:1348). A read done
   at epoch s needs only the tells after s at the serial point (`View::clean` is O(runs)).
3. **Compare-before-send makes repeats cheap.** `compare_in` sends only changed 64-byte lines, so a pass done early and again
   later sends nothing twice.

What can move where, read kind by read kind:

| read at submission today | earlier (look-ahead, after the title's submit call) | at the tell | later (after the send) | in parallel across submissions |
|---|---|---|---|---|
| refresh of exempt memory (pool, D/E) | yes (view, epoch) | dirtiness yes; bytes only for after-write tells | no | yes, per copy |
| refresh of wc/own/views (journal-fed) | yes, once the readers' askings of those blocks are done | dirtiness at the journal note | no | yes, per copy |
| fills (constants → list upload memory, ~10k a frame) | **yes**: the destination is the list's own memory | no (alloc tells not final) | no | yes |
| textures (hash, detile into staging) | yes | dirtiness yes | no | yes, a lock per texture |
| `Step::Copy`/`Placed`/`Run` | no: they *are* the hazards | | | no: in order |
| merge of title bytes under flights' writes | told runs ∩ declared ranges are exact | | | |
| ledger drain, told tick/feed, nets | rings can drain continuously | | **nets, feeds, ageing** | |
| card sends (take, record, execute) | no: `send::take` stays in order | | record and execute can trail | ordered tickets |

### 2.3 What stays ordered (the true constraints)

1. **GPU-written memory read back:**
   - landing merges into title memory (29.8 MB a frame);
   - texture read-backs (`backs`, `texture_backs`);
   - queries and timestamps (`Written::GpuTimestamp`, written at landing).

   Readers wait for the flights that declared it (`relay_wait` with `blocked_by`).
2. **Our CPU emulation of the title's GPU copies** (`Step::Copy`, `Run`, `Placed`): in line order relative to later reads.
3. **Render-target and texture reuse:** ordered by the single host queue and translation-time state (`HostTexture.state`). No CPU
   wait.
4. **Descriptor heap state:** heap-sync before each submission's lists. Dynamic slots are freed only when flights land
   (`release_tables`); when they run out, THIN calls `settle_for_fence` (draw.rs:3182).
5. **Fences and values the title waits for:** set after landing, in order (`landable`).
6. **Card copy sends, hash and compare passes, and fetches:** in ticket order (`QUEUE_ORDER`).

### 2.4 Existing switches and earlier attempts

| switch | in this tree | state in r18c | what it says about pipelining |
|---|---|---|---|
| `VICTORY_ASYNC_SUBMIT` | `queue/behind.rs`: the line, the submit thread, `frames_most` (`VICTORY_SUBMIT_FRAMES`, 1) and `runs_most` (`VICTORY_SUBMIT_DEPTH`, 64) | on | the title→submit stage is pipelined already; the title waits 23-35 ms at presents, so more title lead buys nothing |
| `VICTORY_QUEUE2` | **not in this source**: another fork's name for `VICTORY_RELAY_COPY` (`tools\docs\fox-port-C.md`) | set in env, does nothing | — |
| `VICTORY_RELAY` (default on, 2) / `VICTORY_RELAY_COPY=1` | the relay thread lands flights in order; stage 2 waits only for flights that declared what is read; fetches on the copy queue (on the drawing queue a fetch "stood 48 ms of a 120 ms frame") | on | submit→card→landing are pipelined; 17 flights, 0 settles |
| `VICTORY_LATE_WAIT` 1/2/3 | 1: flights not waited for; 2: title bytes merged under flights' writes; 3: present sent ahead | 3 | stage 1 left "172 ms a frame of waiting of 200" (run 92); stage 3 removed the present as a settle point |
| `VICTORY_LATE_WAIT_LISTS` | lists in the air before a settle (256; 1024 in env) | 1024 | 128 "stopped the submitting thread twice a frame for 92-103 ms" |
| `VICTORY_LATE_WAIT_WRITES`, `VICTORY_LATE_WAITS` | tell the title at once / sleep to the next tick | defaults | — |
| `VICTORY_JOIN_PARTS` (8) | parts of submissions prepared as one (fox 39731795) | on | R3: -4.56 ms frame, 6/6; fewer per-submission fixed costs |
| `VICTORY_REFRESH_AHEAD`/`_FRONT`, `VICTORY_FRONT_PLAN_CLOSE` | refreshes in front of the steps, wide; the plan folded at list close on THIN | front on | "measured on its own at nothing (17.1 vs 18.3 ms)"; the plan-at-close is the seed of A1's "plan ahead" |
| `VICTORY_HEAP_SYNC_ASIDE`/`_EARLY` (4 ms)/`_FIRST` | heap records on their own thread, early rounds between submissions | on | **the working precedent for look-ahead**: "the first submission of a frame found all of them: 8 ms waited for; a round made meanwhile leaves it those written since" |
| `VICTORY_ASK_EARLY` | a thread asks hot pieces between submissions | off | **abandoned**: speculative early asking multiplies the askings. Lesson: early work must be keyed to tells, not guesses |
| `VICTORY_ASK_KEPT_EARLY` | skips redundant `ask_ahead` while the submission's asking stands | off | small |
| `VICTORY_UPLOAD_AHEAD` (`texture/ahead.rs`) | a texture's first upload on a copy queue as soon as it is made | on | an eager upload that works: 1.8 ms from asking to there, 4,308 waited for by lists |
| `VICTORY_SHOW_AFTER` (`descriptor/host.rs:329`) | a slot shows a new texture only after its upload's submission finished | on | correctness (page faults in textures shown too early); the cost is 0.55 frames of neutral texture |
| `VICTORY_LIST_HOLD` (`descriptor/host.rs:6521`) | holds a view's resource once a list, not a slot | on | THIN cost, not pipelining |
| `VICTORY_FILL_TITLE` (host.rs:3165) | a small fill does not wait for flights if the title wrote the block since it was taken, or no landing touched it in 600 frames | **on** | the "tiny update waits for a heavy pass" stall, found before: "one fill of 480 bytes a frame ... 30 ms of a 130 ms frame". **A heuristic that can read stale bytes** (its own doc says so) |
| `VICTORY_CARD_STEPS=2` | reads done on the card behind flights instead of waiting | on | 0 used a frame (nothing waits now) |
| `VICTORY_SUBMIT_HEADS`/`_HEAD_COST` | half-built meter: could another queue's head be dispatched beside the one running? | on | 88 % of dispatches have another queue head before the next present. The measured upper bound of head start is **~2.7 ms a frame** (241-327 ms delay per 5 s), and 0 standalone. So **parallel dispatch by queue is a small prize**; parallel preparation is the big one |

---

## 3. Design A: pipelined submission

Two parts that compose: **A1**, look-ahead preparation of queued submissions, and **A2**, a prepare/emit split.

### 3.1 A1: look-ahead preparation (`VICTORY_AHEAD=0|1|verify`)

**Idea.** When a job joins the line, ~15 entries wait ahead of it (behind line: "14.8 in the line when one was added, at most
36"). The title has submitted those jobs, so their inputs are fixed (2.2, fact 1), except for hazards that are known once the jobs
before them are translated. Look-ahead workers do the order-free reads for jobs N+1..N+k while the submit thread does N. This
includes frame F+1's jobs while F's last submissions and its present go: the present writes no title memory and is no hazard.

**Hazard rule H.** Ahead work for job J may read title range R only when all of these hold:

1. every job before J in the line is translated (its steps are known); an untranslated `Job::Lists` is a barrier;
2. no step before J's read point (in earlier jobs, or earlier in J's own lists) is a `Step::Run` with an unknown write set (a
   barrier), or a `Copy`/`Placed` whose destination meets R, or a texture read-back or bottom-of-pipe write into R;
3. R does not meet `LINE.written`, the declared writes of flights in the air or landing (the `blocked_by` test). With A2 it must
   not meet the declared writes of prepared-but-unsent submissions either;
4. for a host copy: `update()` already cuts around `pending` (ranges shaders write), and ahead work does the same.

Rule H is the same test `late_blocked`/`blocked_by` (host.rs:3154-3482) run today against flights, extended to "jobs not yet
prepared". The union of hazards is a sorted interval list, rebuilt incrementally as jobs join and leave the line.

**What the workers do** (all idempotent; each leaves state the serial pass will find clean):

- **Fills:** `Step::Fill` into the list's own upload memory. Nothing else reads it before the list runs. Marked done per step
  index; `run_deferred` already skips steps by index through `taken(i)` (host.rs:8172).
- **Textures:** `Staging::refresh` already runs on wide threads and on title threads, with a lock per texture. Mark the job's
  `Batch.textures` set.
- **Host-copy refreshes:** `Shadow::update(from, len)` through a new per-copy `refreshing` try-lock (skip if busy). Without B1
  the serial pass still pays a `nothing_new` look per range. With B1 that look is O(1).
- **Told copies of exempt memory:** `View::take` + `take_told` (the same function the refresh calls).
- **The refresh plan:** `front_spans` folded per list (`VICTORY_FRONT_PLAN_CLOSE` already does it at list close).

**Epoching, binding tells to the submission that must see them.**

- Ahead work stamps what it read with the ledger `SEQ` and the journal asking number current when it read.
- At the job's serial turn, `ledger::drain()` publishes the cut `s_cut(N)`: every tell before the title's submit call of N, by
  ring order plus the title's own synchronisation between its threads.
- The serial pass then takes only what was told or noted after the ahead stamp: views do this already (`View.seen`), the journal
  by asking numbers.
- Alloc tells keep their hold, counted in *submission* drains, so a late fill is still caught at N's own drain.

**Data ownership and handoff.**

| owner | data |
|---|---|
| per `HostList` (new) | `AheadState { epoch: HostList::epoch(), fills_done: bitset, textures_done: bitset, pending: AtomicUsize, done: Condvar }`, cleared in `HostList::reset` |
| the scheduler | a `victory-ahead` thread woken by `line_moved()`; or a short pass in `Lane::serve` between `step`s; or both. It walks `LANE.state.items` from the front, keeps the hazard union, and posts work to the existing `wide_each` pool (6 threads, ~10 % busy each) |
| the serial thread | `Host::submit` waits on `pending` of its runs (counted as "waited for ahead work"), then runs as today, with ahead-done steps skipped |

**Compare-before-send and the nets** are unchanged:

- ahead refreshes go through `compare_in`/`take`, so only changed bytes go to `card.dirty`;
- the ledger net, the wc net and sweep, the views digest net and the descriptors' 1 Hz net still run at drains, and their finds
  become tells.

**Fail-closed paths.** A1 is an accelerator over the same state machines, so the serial pass stays authoritative. Look-ahead stops
for the rest of the frame, and the serial path does everything as today, on any of these:

- the ledger mode leaves 1, or `EPOCH` is bumped (ring overflow, A/B switch);
- wc or wide fails closed;
- `upcheck::on()` or `demand` diagnostics are on;
- a device is removed;
- in verify mode, a difference is found.

Views of an old epoch are left for the serial pass, which takes them whole as today. Ahead workers never take a whole span.

**Verify.** At the serial point, an ahead-done fill re-reads its source and compares a hash kept at ahead time; an ahead-done
refresh is refreshed again and must take 0 bytes. Proof line every 5 s:

```
look-ahead (VICTORY_AHEAD=1), per frame: J jobs looked at, K ready; fills done ahead F of T (B KiB),
left by reason [behind an unknown step R, under an earlier copy's destination C, under flights' declared
writes W, after a title write in their list L, not translated N]; textures X of Y; refreshes Q of P;
the submitting thread found them done D, waited E ms; ahead workers Z ms;
verify: fills differing 0, refreshes that took bytes after ahead 0 (MUST BE 0)
```

### 3.2 A2: prepare/emit split (`VICTORY_EMIT_THREAD=0|1`)

- **P** (victory-submit) stops after `send::take`. The bytes are then in the submission's own memory: "the bytes as they are now,
  whatever later submissions put there" (host.rs:4838).
- P hands a `Prepared` record to **E** (new `victory-emit`) through a bounded queue (depth 2). The record holds: the command
  lists, the part cuts, the `card_steps` own list, `send::Own`, the per-copy dirty ranges taken, the `sent_as` ticket, the
  declared and picked writes, the texture-back ranges, the bottom-of-pipe writes and the heap-sync ticket.
- E records the sync and compare lists, joins heap-sync, runs `make_waiting` and `ExecuteCommandLists` + `Signal`, pushes the
  `Flight`, runs `land()` (driver resets), and does `show_planes` for presents.
- E's cost today: sends and hash passes recorded 2.5, compare planned 0.7, sending 1.45, resets ~1.9, the present 1.8-3.3 once a
  frame. That is ~8.6-10 ms a frame.
- **What must change:**
  - `QUEUE_ORDER` must mean "sends on the queue", not "sends taken". P takes tickets; E executes strictly in ticket order and
    moves an `executed` counter under the mutex that the relay's fetch reads (`card_merge_relay`'s `fetched_after`).
  - P(N+1)'s `late_blocked` must also see N's declared writes before N is in `LINE`: P registers them in a
    `PREPARED_WRITTEN` set that E moves into `LINE.written`.
  - `settle`/`relay_wait` (sweep, sync submissions, title fence waits) first wait for E's queue to empty.
  - `shadow::PREPARED` stays P's.
- **Latency:** at most one submission's E time (~0.5 ms) a frame. `frames_most` counts presents not yet *sent by E*. Pacing is
  otherwise unchanged; no extra frame of lag.

### 3.3 Estimate for A (heavy, 6k draws; arithmetic)

**A1, look-ahead.** Let f be the hazard-free fraction, assumed **0.6-0.8**; I could not measure it (section 7). Movable time on
the serial thread a frame, after Stage 0:

| item | ms | moved at f = 0.7 |
|---|---|---|
| refreshes | 15.0 (5-9 if B1 is in first) | 3-6 with B1; ~10 without |
| fills (`Batch::fill` 2.3 + its join) | ~2.5 | 1.8 |
| textures on the chain | ~3.4 (tl2 average; up to 14.7 in one frame) | 2.4 |
| told copies (`take_told`) | 1.9-3.3 | ~1.8 |

- Less re-validation at the serial point (~1) and the scheduler (~0.5).
- Plus ~10 % contention on the moved ~9 ms (0.15 CPU, far below R4's 0.8-CPU thread).
- **A1: -6 to -8 ms with B1 first; -8 to -12 without.**

**A2, emit split.** E ≈ 8.6-10 ms. Overlap efficiency ~0.6-0.7: E waits for handoffs, P stalls when the queue is full, and there
is the ticket. **A2: -5 to -7 ms.**

**A together: -11 to -15 ms of serial chain.**

- At 6k draws, the frame moves by `min(saving, gap to the THIN wall)`. That gap is 2-3 ms today, ~6-9 ms after Stage 0's heap
  relief. So the frame moves **-3 to -6 ms** unless THIN is cut.
- At 4.5k draws: **-8 to -11 ms** (slope ~0.77).

### 3.4 The next limiter: THIN, and what to do about it

THIN's work ≈ 213 thread-ms a frame at 6k draws (meter; 164 CPU-ms). It is 79 % descriptor tables per bind (`per-draw-cost.md`
§3-4):

| part | thread-ms a frame |
|---|---|
| key hashing and new-slot search | 43.8 |
| `make_listed` | 29.5 |
| `make_at` | 24.3 |
| `CreateShaderResourceView` | 11 |
| heap lock and leaf | 15 + 17 |

Built on the port:

- **T1, told-generation table memo.**
  - Descriptor regions A and B are told (our `record`/`copy_simple`), and the title's raw copies are mirrored by heap-sync, with
    the written slots known.
  - Give each title slot a generation, bumped by the tell or mirror. A host table built from slots S1..Sn is reused across
    recordings while their generations and the resources' generations are unchanged.
  - That replaces record hashing with a generation compare. 20.7 % of new tables repeat the frame before's; more repeat within
    a frame (30.8k slots copied from a view made earlier in the same list).
  - Est. **-25 to -40 thread-ms**.
- **T2, cross-recording view cache** keyed by (record words, resource generation): `make_at` and `CreateShaderResourceView`
  are no longer done per recording. Est. **-15 to -25 thread-ms**.
- **T3, the allocator** (Stage 0 #2): **-15 to -20 thread-ms**.
- **T4, skip queuing `Step::Refresh` at bind time** when the copy has no pending told or noted range (with B1's dirty sets): fewer
  of the 20k steps to plan. Small for THIN, and it shrinks P's planning.

T1+T2+T3 ≈ -55 to -85 thread-ms → THIN wall ≈ (213 - 70) / 4 ≈ **31-36 ms** at 6k draws.

---

## 4. Design B: eager work at tell time

### 4.1 What is final when told

Told bytes a frame, from the r18c gameplay lines (`ledger mode 1`, `ledger wide mode 1`):

| producer (memory) | told a frame | final at the tell? |
|---|---|---|
| D/E flush helper (`AFTER`) | 3.6 MB | **yes** |
| D/E memcpy imports (`AFTER` since round 13) | 0.6 MB | **yes** |
| D/E index builder (`AFTER`), list writer | 0.12 MB | **yes** |
| D/E ring (`ALLOC`, hold 6) | 4.0 MB | no: filled after the tell |
| pool allocators (`ALLOC`, hold 6) | 5.7 MB new | no |
| wc lock windows (at unlock), palette (`SRC_EXACT`) | blocks, then asked of the kernel (wc mode 2) | yes, but wc's bytes are found by kernel askings, not by the tell |
| own upload blocks (`SRC_SUBMITTED`) | at their list's submission | yes |
| views, descriptors | journal-fed | yes |

So about half of the exempt bytes are final when told. The rest needs the submit call, or the hold.

The hold makes the copy path re-read ~9× what changes:

- pool: 32 MB read as told, 3.7 MB differed;
- D/E: 24 MB read, 2.9 MB differed.

Most refreshes are not of exempt memory at all: "refreshes of copies wholly in exempt memory 1, straddling it 9, outside 5239
(copies 11, 1, 4146)". The 5.8k refreshes a frame are mostly wc-arena buffer views, judged by the journal.

### 4.2 B1: push dirtiness, not bytes (`VICTORY_REFRESH_TOLD=0|1|verify`)

**What it does.**

- At every published ledger segment, every journal note of a fed class (wc, own, views), and every write of ours: stab the buffer
  table (`shadow::buffers`, ~4,000 entries) and add the range to each copy's `told_dirty` run list.
- `Shadow::nothing_new` for a copy wholly in told or fed classes answers from `told_dirty ∩ [from, to)`: O(log n), no
  `copy_freshness` walk and no `JOURNAL` lock. `update` removes what it took.

**Why it is correct at tell time for every producer.** A dirty mark is conservative.

- An alloc tell marks the range before the fill. The submission's refresh then reads the filled bytes, and the hold marks it again
  at the next 5 drains.
- A range is called clean only if nothing was told or noted there since the copy last took it. That is the same fact the
  journal walk establishes today, without the walk.
- The order that matters: wc's readers' askings (retained set, open lock windows) run in `ask_once` before the refreshes and note
  into the journal, which pushes. So pushes precede the clean checks on the same thread.
- **Not covered:** classes that are neither told nor fed (cached GPU memory 0x22004, "elsewhere"). They keep the old path.

**What it removes** (r18c: 5.8k refreshes, 632-822 known clean on the submit thread, 5.67k on workers, 2,481 walks over
40,887 pages taking 1,461, 3.6 %):

- ~5.5k O(1) answers on the submit thread before anything is dispatched;
- most of the refreshes' 15.0 ms (including the 3.3 ms of wide joins);
- ~8 thread-ms of worker walks.

Est. **-6 to -10 ms of serial work**, and the CPU is **removed**: the "known clean (few)" check and dispatch become a loop of
O(1) answers.

**Verify.** Every refresh the push calls clean is refreshed the old way anyway. It must take 0 bytes. The line:

```
refreshes by told dirtiness (VICTORY_REFRESH_TOLD=verify), per frame: R refreshes, C answered clean by the push,
W walked, T took bytes; pushes: segments S runs, journal notes J parts, ours O;
MUST BE 0: refreshes the push called clean that took bytes N (K bytes), first: <copy, range, class, last push>
```

This check covers 100 % of refreshes, not 1 bind in 4.

### 4.3 B2: push bytes at tell time (limited value)

- **For after-write tells into carded copies,** a drainer thread (B-drain, below) runs `View::take` + `take_told` as soon as the
  segment is published, so the submission's refresh finds the view clean. **Alloc tells must not be pushed eagerly**; the hold
  keeps them on the submission drains.
- **Expected:** the told copies' path on the submit thread (1.9-3.3 ms) minus what A1 already moves: **-1 to -3 ms**.
- **Doing the copy inside the title's hook** (on the title's thread) is not recommended. Title CPU competes for the same 8 cores
  (R4), and a mid-window copy of a lock window would be wasted.
- **B-drain, the part of "at tell time" that pays.** Drain the rings continuously on a `victory-ledger` thread every ~0.5-1 ms,
  with `told::tick/feed` and the nets.
  - The submission's `drain()` becomes a cut: wait until the drainer has passed a pass begun after the job's submit call, then
    publish what is held, with the hold counted per submission.
  - Est. **-2 to -4 ms**; -1.5 to -2.5 if Stage 0's bookkeeping fix is in.

### 4.4 Interaction with zero-copy (`zero-copy-feasibility.md`)

**The zero-copy report's verdicts:**

| class | verdict | gain on the submitting thread |
|---|---|---|
| wc arena | **in place, first**: a GPU upload heap (BAR) whose `Map()` pointer the HLE returns as the arena | -9 to -13 ms |
| pool C | maybe, in system memory (gated on one measurement) | |
| D/E | not feasible: stay copies | |
| descriptor records | CPU-only for us; stop uploading them | |

Its frame gain is capped at ~5-7 ms by THIN, the same wall found here.

**How each design here composes with it:**

- **B1 and wc in place compete for the same milliseconds.**
  - Most host copies in the card's memory lie in the wc arena: of the "host copy is in the card's memory" lines in r18c, 1,947
    start at 0x98b…, 882 at 0x95c… and 828 at 0x98a…, all inside 0x948a00000-0x998700000.
  - Most of the 5.8k refreshes a frame are of those copies.
  - With wc in place, B1 is left with own, views and pool/D/E (~10 refreshes a frame). The cached GPU heaps (0x900000000,
    0x998800000) are not a told class, so B1 cannot cover them without a tell.
  - So **B1 is worth building only if wc in place fails its step 0 (BAR placement and alignment, CPU read cost) or is far off.**
- **Untouched by any zero-copy step,** so they stay worth building:
  - A1 for fills (the report: "copies and fills unchanged by in-place"; direct CBVs are "a separate project");
  - A1 for textures ("a texture inside BAR memory ... must be refused, or detiled on the card");
  - C (the sweep, fence waits, bake lists);
  - A2 (its E stage shrinks: fewer card sends, hash and compare passes);
  - the THIN work.

  That is why the first stage is A1 for fills and textures.
- **B2 and A1's refreshes** are moot for in-place memory, and so are `merge_under_writes` (C5) and the landing of that class
  (C6). The relay's landing of 29.8-35 MB a frame shrinks by the wc share, which shortens "card done → title told".
- **Hazards that A must respect:**
  - `Step::Copy` done on the CPU at P(N+1) writes title memory that flight N may still read *in place*; today `send::take`
    protects card copies from this. In-place regions need the title's copies done on the card (the report's "plain card copies
    between placed buffers"). Rule H must treat in-place memory read by flights in the air as a hazard for CPU writes.
  - The report's per-class pipelining depth (the palette rotates 3 instances by `frame % 3`: depth ≤ 2) also bounds A. A1 and
    A2 do not add frames in flight: the title stays one present ahead, and the card stays as far behind as `LATE_WAIT=3` lets
    it be today. They must keep it so. The report's counted throttle covers both.

---

## 5. Design C: settles and micro-stalls

### 5.1 What the logs say (r18c, gameplay, 5 s lines)

| item | measured | verdict |
|---|---|---|
| "submissions sent ahead per frame: 17.0 in 0.0 settles"; waits for the card in settles | 0.0 ms | settles are gone |
| waits for memory values | "36 looks 0.0 ms"; 18 a frame met by a flight's bottom-of-pipe write | no stall |
| held submissions run at the present with waits not met | 0.0 | none |
| submit thread waiting for the card | 0.00-0.02 ms | none |
| "waited for flights ... a synchronous submission, a present or the sweep" (in gameplay: the 1.5 s sweep, and THIN's bake lists through `execute_sync_internal`) | 0.2-2.6 ms a frame in 0.04-1.09 waits (~2.5-8 ms each) | **left: hitches** |
| "waited for flights ... a blocking fence wait" | 0.1-2.0 ms a frame | **left: title threads** |
| title bytes put in under flights' writes (`merge_under_writes`) | 1.3-2.3 ms; 39-68 pages, 101-2,150 runs | **left** |
| the "10 ms idle" of the r14 build | now 0.35-0.9 ms idle; the rest of "outside jobs" (6.4) is serve, unfold, `jobs_of` and the present | not a stall: line bookkeeping (allocator) |
| "card idle behind us" | 25.6 ms | not a settle: the serial thread is too slow |

The outside summary's "a 32-500 byte update forces a wait for a heavy GPU pass" was real here: the 480-byte constant ring, 30 ms
of a 130 ms frame. It is masked today by `VICTORY_FILL_TITLE=1`, a heuristic.

### 5.2 Fixes

- **C1, title fence waits** (`fence.rs` `set_event_on_completion` with a null event → `settle_for_fence`).
  - Today: `settle_now` takes the **submission lock** and `relay_wait`s until the whole line is empty, then waits for the value.
  - Fix: if the fence's signal is already in `LINE` (`Late::Signal`), wait only until the relay passes it: the existing
    `WaitOnAddress` loop, without the lock and without a settle. If it is still in the `Lane`, `before_sync()` and then the same
    loop.
  - Est. **-0.1 to -2 ms a frame of title-thread wait**. It reaches the frame only when the title is on the chain (tl2.190
    frame 1: "telling the title" followed by 40 ms of title).
- **C2, the sweep without a settle** (host.rs:6189-6198: every 1.5 s `self.settle(WHY_SYNC)` on the submit thread, with two
  frames in the air).
  - `let_go_idle` hands objects to `retire` (bury by submission number, `bury_lag`) instead of needing nothing in the air.
  - Est. **-0.3 to -0.5 ms mean**, and it removes a 2.5-8 ms stall each second (p90).
- **C3, synchronous submissions as flights.**
  - In gameplay the synchronous `execute`s are THIN's texture bake lists (`execute_sync_internal`, draw.rs:3658). Each runs on
    a THIN thread, takes the submission lock and settles everything, so it also stalls the submit thread.
  - Presents always go as flights under `VICTORY_LATE_WAIT=3`: `present_planes` makes an `ahead` slot on demand. The other
    `execute` callers I found are tests or capture.
  - Fix: send bake lists as flights (as `execute_own` does) and publish their slots when the flight lands (`show_after`'s
    mechanism), instead of settling.
  - Est. **-0.3 to -1.5 ms**, plus the stall they cause on the submit thread.
- **C4, `VICTORY_FILL_TITLE` made exact for told memory.**
  - A fill or copy source under declared flight writes needs no wait when every byte of it was told written by the title after
    the declaring flight was prepared (tell `SEQ` > the flight's prepare `SEQ`), and no landing touched it since.
  - The bytes are then provably the title's, newer than any shader write the flight could make. The heuristic stays only for
    untold memory.
  - **0 ms** (FILL_TITLE already avoids the wait), but it **removes a known source of stale reads.** It is a candidate for the
    stray geometry (6.0).
- **C5, `merge_under_writes` with told runs.**
  - For exempt memory with told runs not yet taken under declared shader ranges, today returns "settle" (`cut_busy` → `Err`,
    shadow.rs:4425).
  - Instead, merge `told ∩ declared` into the card copy's dirty runs directly: they are the title's changed bytes, so there is no
    page compare and no settle.
  - Est. **-0.5 to -1.2 ms**.
- **C6, fence latency to the title** (the relay lands strictly in order; fetch → merge → read-backs → signals).
  - Flights with nothing to bring back (`back`, `card`, `texture_back_ranges` and writes all empty: copystat's "NothingBack") set
    their signals as soon as the card has passed them and every earlier flight has landed.
  - Split very long flights' fetches per part.
  - The real fix is zero-copy for GPU-written ranges.
  - Est. **0-5 ms**, only in frames where the title waits.

### 5.3 Estimate for C

C1-C5: **-1.5 to -4 ms mean frame** (much of it on title threads); p90 improves by ~5-8 ms in seconds with a sweep. Risk low;
C4 lowers picture risk.

---

## 6. Ranking and plan

### 6.0 Fix first in the port (Stage 0)

**Correctness: the stray geometry in the open-world scene.** A1 and B1 change *when* bytes are read, so the gate must be strong
first. Candidates, from code and notes:

| candidate | why it fits | how to test |
|---|---|---|
| (a) the pool C indirect-argument records written after their hold (18b item 3: "a real untold CPU write") | stale draw arguments show as stray triangles | name it with `VICTORY_LEDGER=verify` over a scene load; then tell it, or always compare indirect-argument binds (3.9k steps, ~0 MB: free) |
| (b) wc kept-pointer buffers "late until found" (the next frame by the net, up to ~40 frames by the sweep) | an open world makes new ones all the time. The inner lock 0x145121690's 24 direct callers are not tracked (round 18) | hook that lock's windows as the generic lock's; count finds "late until found" a frame (must be 0) |
| (c) `VICTORY_FILL_TITLE=1` | its documented failure is a stale constant | an A/B with it off in that scene; C4 replaces it |
| (d) the check's blind spots | window copies (`told_check` returns `Err("window")`), changes-only copies, 1 in 4 binds, 256 KiB of a range, 2 MiB a submission, and nothing on the card side | compare windows and changes-only copies outside `pending`; check vertex, index, indirect and root-constant binds 1:1 (they are small); add a once-a-second readback of N random sent ranges of card copies against their CPU side (catches send, scatter and numbering errors, which A2 stresses); and `VICTORY_TOLD_CHECK_EVERY=1` in the bad scene |

**Cost** (the sibling report's #1 and #2):

- told bookkeeping 12 → ~4 ms: `ledger::outside`/`told::fed_outside` built once a drain, held parts aged rather than re-noted,
  `take_told` wholly on wide workers;
- the allocator: 14 ms of heap time on the submit thread, 32 thread-ms on THIN, and the ~1.2 ms-a-minute drift.

Together **-12 to -16 ms of submit work**. They come first because more threads (A) make the heap lock worse.

### 6.1 Ranking (ms saved per unit of risk)

Serial ms: heavy scene, after Stage 0. Frame ms: with THIN as it is → with THIN cut.

| item | serial ms | frame ms (6k draws) | risk | ms per risk | note |
|---|---|---|---|---|---|
| **A1a** look-ahead: fills, textures | -4 to -6 | -2 to -3 → -4 to -6 | low-medium (the destination is list-owned memory; textures are already refreshed concurrently) | **high** | no zero-copy step touches it; builds the scheduler and the census |
| **C1-C5** | -1.5 to -4 | -1 to -3, plus p90 | low | high | C4 reduces risk |
| **B1** push dirtiness | -6 to -10 (if wc stays a copy) / ~-1 (if wc is in place) | -3 to -5 → -6 to -10 | medium (picture), gated by 100 % verify | high, **conditional** | removes CPU; overlaps wc in place |
| **A1b** look-ahead: refreshes, told copies | -6 to -8 (after B1) / -8 to -12 (without B1) | -2 to -4 → -6 to -8 | medium | medium | per-copy try-lock; reuses A1a |
| **T1-T3** THIN | THIN -55 to -85 thread-ms | lets every item above pass through | medium (T1/T2), low (T3) | high | the wall behind everything |
| B-drain | -1.5 to -2.5 | ~-1 | low-medium | medium | |
| **A2** emit split | -5 to -7 | ~0 → -4 to -6 | medium-high (tickets, fail paths) | low | last |
| B2 bytes at tell | -1 to -3 | ~0-1 | medium | low | subsumed by A1; moot under zero-copy |
| zero-copy (sibling) | removes B1/B2/A1 refreshes over its regions, card sends, most of landing | — | its own | — | decide B1's scope after it |

**Projection at 6k draws**, arithmetic from the measured parts:

1. Today: 59.
2. After Stage 0: serial ~43-47; THIN wall ~51-53 → **~51-53**.
3. Plus B1, C and A1: serial ~27-32 → still THIN-bound, minus ~2-3 ms of contention relief → **~48-51**.
4. Plus T1-T3: THIN ~31-36 → **~32-36**. Then A2: serial ~22-27 → still ~32-35. The GPU at ~25-31 ms is close behind.

**At 4.5k draws:** 44-47 → **~27-31**.

**Beating the console's 30 fps** at 6k draws therefore needs THIN at ≤ ~28 ms (~110 thread-ms, half of today's), the GPU passes of
ours cut (zero-copy), and the total CPU to fit (section 7). The title also needs `VICTORY_FRAME_INTERVAL_MS=16.667`, or it keeps
its own 30 fps limiter (`frame.rs` header).

### 6.2 Staged plan

Each stage sits behind its own switch, is A/B-able in one run (`VICTORY_AB=20,<switch>`; 20 s phases; the like-for-like pairs of
`tools\abphase.py`), and is correct alone.

| stage | switch | proof lines | expected |
|---|---|---|---|
| 0a | (port) check extensions; `VICTORY_LEDGER=verify` scene-load run; inner-lock windows | `told check ... stale ranges 0` with windows and 1:1 small binds; the card-side sample differing 0; "late until found 0" | 0 ms; the picture right in the open world |
| 0b | (port) the sibling report's #1 (bookkeeping), #2 (allocator) | "preparing per frame ... asking the write watch" 9.3 → ~5; sampler told-path 12 → 4; heap leaf + lock 14 → <5 | -12 to -16 serial |
| **1** | **`VICTORY_AHEAD=0\|fills,textures\|verify`** (A1a + census) | the look-ahead line and the census line (6.3) | **-4 to -6 serial**; f measured |
| 2 | `VICTORY_FENCE_WAIT_EXACT`, `VICTORY_SWEEP_RETIRE`, `VICTORY_BAKE_FLIGHT`, `VICTORY_FILL_TOLD`, `VICTORY_UNDER_TOLD` (C1-C5) | "waited for flights ... sweep" → 0; "... blocking fence wait" → <0.2; "title bytes put in under flights' writes" pages → ~0 for exempt memory | -1.5 to -4, plus p90 |
| 3 | `VICTORY_REFRESH_TOLD=0\|1\|verify` (B1), only if wc stays a copy | "refreshes by told dirtiness" (4.2); "preparing ... refreshes" 15 → 5-9; copystep "refresh walks" 2,481 → <500 | -6 to -10 serial |
| 4 | `VICTORY_AHEAD=1` (A1b: refreshes and told copies too) | the look-ahead line's refreshes; verify "refreshes that took bytes after ahead 0" | -6 to -8 serial (after B1 or wc in place) |
| 5 | T1 `VICTORY_TABLE_GEN=0\|1\|verify`, T2 `VICTORY_VIEW_CACHE` | THIN "list calls translated ... in X ms (all threads)" 213 → ~150; R4-style A/B 3 vs 4 threads shows the wall moving | THIN -40 to -65 thread-ms |
| 6 | `VICTORY_EMIT_THREAD=0\|1` (A2) | behind line "that thread worked" splits P and E; card clock "idle behind us" falls; the relay's fetch-numbering check (`VICTORY_FETCH_CHECK`) differing 0 | -5 to -7 serial |

The zero-copy steps (its census, C in system memory, `VICTORY_WC_INPLACE`) run in their own track beside stages 1-2. Stage 3
waits for its step 0 verdict.

### 6.3 The first stage, precisely: A1a, `VICTORY_AHEAD=fills,textures`

**Modes.**

- `0`: the default.
- `fills,textures`: the look-ahead does those two step kinds.
- `verify`: as `fills,textures`, plus checks at the serial point.
- `census`: no behaviour change; only the hazard census line (section 7).

It is A/B-able through `crate::ab::pick("VICTORY_AHEAD")`, decided at a job's serial turn. A job marked ahead under one phase is
still honoured in the next: the marks are per list and per recording epoch.

**Files and functions:**

- **New `host/ahead.rs`** (a module of `host.rs`, as `place`, `send` and `card_steps` are). It holds:
  - `struct Hazards` (sorted interval list, plus a `barrier` flag);
  - `fn hazards_of(list: &HostList, upto: usize)`: `Step::Copy` and `Placed` destinations, a `Step::Run` as the barrier,
    `deferred().backs` and `texture_backs` ranges, `deferred().writes`;
  - `fn free(&Hazards, from, to) -> bool`, which also tests `line().written` with the same `touches()` that `blocked_by` uses;
  - `fn post(job_lists, hazards)`, which hands to `crate::shadow::wide_each`:
    - each `Step::Fill(dst, src, len, None)` before the list's first title-writing step whose `src..src + len` is free:
      `copy_mapped(dst, src, len, false)`, with a 64-bit hash of src kept under `verify`;
    - each `Step::Texture(staging)` before that point whose `staging.memory()` is free: `staging.refresh()`.
- **`HostList`** (host.rs:1287) gains `ahead: AheadState`, cleared in `HostList::reset` (7054). It holds:
  - `epoch` (`HostList::epoch()`);
  - `fills: bitset` by step index;
  - `textures: bitset`;
  - `pending: AtomicUsize`;
  - a `Condvar`.
- **`queue/behind.rs`:** a new `Lane::look_ahead(&self)`, called in `serve()` before `self.look(limit)` and after each
  `step()`, at most once per 0.5 ms. It walks `state.items` from the front:
  - it stops at the first `Job::Lists` whose recordings are not all `done()`, and at any barrier;
  - it builds the hazard union from every job it passes, starting with the one `running`;
  - it posts each `Job::Run`/`Job::Joined` (and each `Job::Lists` already done, through `r.back()`'s host lists) that is not
    yet posted.

  The walk only reads under the lane lock and posts outside it.
- **`host.rs` `run_deferred` (8163):** the `taken` predicate becomes `|i| own.takes(list, i) || list.ahead.fill_done(i)`.
  `Step::Texture` checks `list.ahead.texture_done(i)` and inserts the staging into `batch.textures`, so a later list of the
  submission does not refresh it again.
- **`host.rs` `Host::submit` (6087):** before `refresh_front`, `ahead::wait(runs)` blocks on `pending` for this submission's
  lists. It is counted as "waited for ahead work".

**Proof lines** (every 5 s):

- The look-ahead line (3.1) for fills and textures: `MUST BE 0` reads 0 across a scene load and the open world.
- The census line (section 7).
- "preparing per frame ... copies and fills" falls by the fills done ahead (~2-3 ms); the timeline span "a texture's refresh" on
  `victory-submit` falls (~2-4 ms).
- "texture refreshes per frame, all threads" stays about equal: the work moved, it was not removed.
- The A/B phase line: frame **-2 to -3 ms at 6k draws, -3 to -5 ms at 4-4.5k**.
- THIN's "list calls translated ... in X ms" must not rise by more than ~3 %. That is the contention check.

**Correct on its own.** Rule H plus the title's submit call make an ahead fill read the bytes the serial fill would read. The
destination is list-owned memory. Textures are already refreshed concurrently under their own locks. Every fail-closed event
switches the look-ahead off (3.1).

**Stage 3, B1 (`VICTORY_REFRESH_TOLD`), if the wc arena stays a copy.** Specification:

- **Modes.** `0` (default), `1`, `verify` (diagnostics builds; every push-clean refresh is refreshed the old way and must take
  0 bytes). It is A/B-able: `crate::ab::pick("VICTORY_REFRESH_TOLD")`, decided at a drain like the ledger's modes. A switch
  between phases bumps a generation, so copies begin with `told_dirty` = "unknown, use the old path".
- **Files and functions:**
  - **`shadow.rs`.** `Shadow` gains `told: Mutex<ToldDirty { generation, runs: Vec<(usize, usize)> }>` and a fast
    `told_class: AtomicBool`, set when the copy's span lies wholly in exempt or fed memory (`ledger::split` / `fed_meeting`).
    - New `pub(crate) fn mark_told(runs: &[(usize, usize)])`: stab `buffers_read()` per run; the table is sorted by start, so a
      run is a `range(..end)` walk that stops at copies ending before it.
    - In `nothing_new` (4751), before the ledger split: if on and `told_class` and the generation is current, answer
      `!meets(told.runs, from, to)`.
    - In `update_free`/`update_exact`/`update_tracked`: after a take, cut `[from, to)` out of `told.runs`.
  - **`ledger.rs` `drain_with`** (1739): after `publish(&mut store, segment)`, `crate::shadow::mark_told(&segment)`. The same
    in `wide::publish_drain`, and in `drain_again`.
  - **`ledger/told.rs`:** where fed classes note parts into the journal (`feed`, the journal-fed noting of wc's told blocks and
    readers' askings, own, views), `mark_told` with the noted parts.
  - **`watch.rs`:** at the journal's note chokepoint, for blocks in fed classes only (`told::fed_meeting`), `mark_told`. That
    covers readers' askings in `ask_once` before the refreshes.
  - **`pagekinds::ours` / `ledger::ours`:** our own writes, including landings into title memory and mapping changes (whole
    range), also `mark_told`.
  - **`host.rs` `Batch::flush_all` (9973) and `refresh_front` (9576):** with the switch on, run the `nothing_new` filter on the
    submit thread for *all* refreshes (it is O(1) now) before choosing the wide path, instead of only up to `FEW = 256`.
- **What must hold:** every writer of a told or fed class pushes. The verify mode is what proves it. A class turning on, or a
  view begun anew, sets the copy's state to "unknown" (the old path) until its next full take.
- **Proof lines:**
  - the B1 line (4.2), with `MUST BE 0` at 0 over the bad scene and a scene load;
  - "preparing per frame, the submitting thread: ... refreshes" 12.7-19.9 → ~4-8;
  - copystep "refresh walks per frame" 2,481 → a few hundred;
  - "wide refreshes per frame ... workers that ran" falls;
  - the A/B phase line: frame **-3 to -5 ms at 6k draws, -5 to -8 ms at 3.9-4.5k** (R3 slopes 0.45-0.54 and 0.77-1.11, plus
    less contention, since CPU is removed).
- **Risk:** picture, if a producer does not push. Verify covers 100 % of refreshes, so adopt `1` only after `verify` reads 0
  across a scene load, the open world and two minutes of play.

---

## 7. Assumptions I could not verify, and the measurement that settles most

**Assumptions:**

1. **The title's console discipline:** no rewrite of submitted inputs before the fence. Our late fences make it hold here. A
   title that rewrites before its fence (a console race) would be broken today too, but A1 would expose it sooner. The verify
   modes catch it.
2. **f = 0.6-0.8,** the hazard-free fraction for A1. `Step::Run` with unknown writes (57 a frame) may block more than assumed;
   `defer_title_copy` gives most of them a known range in diagnostics only.
3. **B1's coverage:** that every writer of wc, own and views memory reaches the journal or a tell before the refreshes. Kernel-
   asked wc blocks are noted in `ask_once`, which runs before the refreshes; I traced this in code but did not test it.
4. **Contention:** that moving ~10-20 ms of serial work onto the six wide workers costs ≤10-15 % (scaled from R4's 0.8-CPU
   thread). Moving CPU on an 8-core machine at 9-9.6 busy logical CPUs is never free.
5. **Every measurement here is from diagnostics builds** (meters, the counting allocator, spans). A release build may shift
   every share by a few %.
6. **The THIN wall estimate** (2-3 ms below at 6k draws, 5+ at 4k) comes from R3/R4. THIN's own waits (heap lock, paging) may
   shrink more than I assumed once the submit thread allocates less.
7. **Total CPU:** the title's 218-268 CPU-ms a frame may be fixed work or partly spinning. At 33 ms a frame it would need
   6.6-8 logical CPUs on its own. If it is work, ~35-40 ms is the practical floor on this CPU whatever we do.

**The single measurement that would most reduce the uncertainty: a look-ahead hazard census** (`VICTORY_AHEAD=census`, part of
stage 1). It is a diagnostic in the line that changes nothing.

- **How it works:**
  - when a job's lists are translated and every job before it is too, classify each of its steps by rule H as hazard-free or
    blocked (by an unknown `Run`, an earlier `Copy` or `Placed` destination, flights' declared writes, or a title write
    earlier in its own list);
  - later, sum the submit thread's existing per-step timers (`preparing`, `copystep::flushed`, the texture split) by that class.
- **Output:** a line "ms a frame of the submitting thread in steps that were hazard-free when their job became ready: refreshes
  A, fills B, textures C, told copies D; blocked: by unknown steps E, by copies F, by flights G".
- **What it settles:** f directly, which turns A1's estimate from "-6 to -12" into one number. With B1's verify run, the same
  run also shows how many refreshes B1 answers clean. One 5-minute run, no A/B needed.

The second most useful number: the title's CPU per frame at two frame caps (`VICTORY_FRAME_INTERVAL_MS=66` against uncapped,
from the "the process ran X ms user + Y ms kernel" line). It tells whether the CPU wall after THIN is real.

---

## Sources

| source | what in it |
|---|---|
| `queue.rs` | `execute`, `present`, `release_held`, `Held` |
| `queue/behind.rs` | `Lane`, `Job`, `take_along`, `present`, `frames_most`, `runs_most`, the head-cost meters |
| `host.rs` | `late`/`relay`/`relay_exact`/`relay_copy` docs (2677-2862), `LINE`, `late_blocked`/`blocked_by`, `stale_under_flights`, `joins`/`joinable`, `late_met_known`, `settle_now`, `relay_worker`, `execute_parts`/`send_late`, `settle`, `settle_stale`, `submit` (6087-6624), `card_before`, `run_deferred`, `Batch::*`, the sweep at 6189 |
| `host/send.rs` | the send-own header |
| `host/aside.rs` | the heap pass beside |
| `shadow.rs` | `relay`, `PREPARED`, `update`, `nothing_new`, `update_free`/`update_exact`/`take_told`/`compare_in`, `stale_under_writes`/`merge_under_writes`, `told_check` |
| `ledger.rs` | header, `AT_WRITE`/`AFTER`/`ALLOC`, `outside`/`split`/`cut_busy`, `View`/`sync`, `drain_with`, `hold` |
| `ledger/told.rs` | `SRC_*`, `fed_meeting`/`fed_outside` |
| `ledger/check.rs` | the check's header |
| `descriptor.rs` | `sync_aside`, `sync_early`, `begin_sync_heaps` |
| `descriptor/host.rs` | `show_after`, `list_hold` |
| `texture.rs` | `refresh_timed` |
| `texture/ahead.rs` | `VICTORY_UPLOAD_AHEAD` |
| `watch.rs` | `early` |
| `fence.rs` | `set_event_on_completion` |
| `frame.rs` | header |
| `list/thin.rs` | header |
| `copystat.rs` | the counting allocator over `System` |
| `bench-seriess-5080-gameplay-r18c-native-ab\stderr.log` | 04:12:00-04:13:55: the preparing, relay, land, ledger, ledger wide, discovery left, told wc, copies, copystep, card clock, behind, head-cost and frame-account lines |
| `fault-sites` | `chain\tl2.190.txt`, `chain\r3.phases.csv`, `chain\r4.phases.csv`, `per-draw-cost.md`, `native-uploads-budget.md`, `ledger-implementation-notes.md` (rounds 16-18c), `layer-known-writes-design.md`, `candidate-descriptor-copy-check\source\tools\docs\fox-port-C.md` (`VICTORY_QUEUE2`) |
