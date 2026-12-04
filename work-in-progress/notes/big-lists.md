# Big lists: one big list on one translating thread (engineer B1, 2026-12-02; DESIGN AND MEASUREMENT ONLY)

Tags: [M] measured (run named), [D] read from code (worktree `candidate-5080-line`, branch `line` e54ce81), [I] inferred.
No build, no game run, no commit. Readers: `tools\bl\big.py` (what the big lists are), `bnd.py` (bounds),
`reg.py` (time by kind of call), `avail.py` (what the other threads do meanwhile; reads the trace). All read only
lineattr's json (`tools\sl\attr-<run>.json`) and, for `avail.py`, the existing trace.

## 0. Answer

- **What a big list is [M]:** a graphics list (kind 0) on Q0, one of ~32 in its submission, recorded by the five
  title recording threads T1-T5 in equal shares, running the deferred geometry pass (`MS_VS_TransformD` +
  `PS_DeferredTextured`, `MSNC_VS_TransformSkinD`, vehicles, cables) and, in the earlier run, the shadow cascades
  (`MS_VS_CascadeShadows_*`, hair strands). ~6,000 calls (p10-p90 4,560-7,320) in ~23 pieces of ~260 calls:
  ~1,070 indirect executions (mesh dispatches), ~60 dispatches, ~240 pipeline binds, ~4,560 table/root-argument
  calls. **24 ms on a processor (96 %), 22.7 us per execution, 4.3 us per call.**
- **Its time is in the ~1,130 executions, not in the 4,560 table/root calls [D]:** those (and the pipeline binds)
  only write the title's state; the table builds, refreshes and driver calls are done at the execution's bind.
- **The title records it ~4-5x faster than we translate it [M]:** recorded in 5.8 ms median; only 1.3 ms of the
  24 ms is translated before the close; 22.7 ms is our own work after the last piece arrived (close -> done 25 ms),
  plus 4-6 ms queued for a thread (mostly before its first piece). Waiting for the title: ~0.
- **Why one thread [D]:** one recording = one host command list + one `draw::State` (the title's binding state,
  call after call) + list-scoped caches and per-list obligations; `scheduled` lets one thread at a time take its
  pieces (section 2).
- **Ranked designs** (bounds: LINE_FIRST on, `sl-first2-on-s-city`, per 1,000 warm frames, 50-100 / > 100 / p99;
  today 126 / 3.5 / 76.8): **(b) split a big list into several host lists at pipeline binds, translated in parallel
  (K=2: 70 / 3.5 / 75.4; K=3: 61; ceiling 50)**; (c) cheaper per execution (native binding 5-23 %: 118-88 / 3.4-2.6
  / 75.8-72.5; the only one that moves p99 and > 100); (d) the line's idle thread translates a part (B's 3rd stage);
  (a) two-phase translation last (decode is 2 % of the time; the rest is list-scoped). None of them touches > 100
  (that is the texture passes, option D of the-line.md).
- **First step:** (b) with K=2, `VICTORY_SPLIT_BIG` (default off; `verify` = compute and check the second part's
  starting state without splitting). Done = section 4.

## 1. What a big list is made of [M]

Runs: `sl-first2-on-s-city` (build line-2, LINE_FIRST + METER_THREAD + trace + CRIT_PIECES, no checks, 10 warm
minutes, 15,533 warm frames) and `sl-pieces-s-city` (build line-1, LINE_FIRST off, 5.8 warm minutes; title slower
there, outside load ~1.0 processor). "Big" = the frame's most-waited list (lineattr's `top`) with >= 3,000 calls,
on Q0, no piece of 20 ms or more. In first2 that is 9,195 of 13,376 frames with a waited list, 1,227 of the frames
of 50-100 ms, 2 of the > 100.

**Who.** All kind 0 (graphics), Q0, median 32 lists in its submission. Recording thread: T1 1,910, T3 1,870, T5
1,856, T4 1,804, T2 1,755 (the title spreads the pass over its five recording threads). Programs (from the "slow
piece" log lines, i.e. only pieces of 4 ms or more of these lists, a sample): `MS_VS_TransformD_* +
PS_DeferredTextured_*`, `MSNC_VS_TransformSkinD_*`, `MS_VS_TransformSkinD_DetailMapsOff_* +
PS_VehicleLivery*Deferred*`, `MSNC_VS_Cable + PS_Cable_Deferred` (the deferred geometry pass); in `sl-pieces`
also `MS(NC)_VS_CascadeShadows_*`, `VS_HairStrandGeometry + PS_SmhCascadeSh*` (shadow cascades).

**Size over the run** (first2, per minute: big lists that were waited for, median calls, on a processor ms, close
-> done ms, line held ms, frame ms): 0: 1,074 6,438 28.1 27.4 7.7 40.5 | 1: 1,269 6,705 29.6 28.7 8.1 40.1 | 2: 1,009
6,630 26.1 27.2 7.1 38.3 | 3: 730 5,030 20.8 20.1 5.1 34.6 | 4: 663 4,613 20.3 19.2 5.1 36.7 | 5: 779 5,316 22.1 22.7
6.3 38.6 | 6: 883 6,590 23.2 25.9 7.1 39.9 | 7: 1,010 6,771 24.7 29.2 7.7 41.2 | 8: 949 5,507 23.2 23.6 6.3 39.0 | 9:
798 5,742 23.7 22.9 6.4 38.3. The frame median follows the big list's size.

**Composition (mean per list, first2 / sl-pieces):** draws 2 / 5, dispatches 57 / 109, indirect executions 1,071 /
929, pipeline binds 238 / 333, table/root-argument calls 4,562 / 4,119, copies 0 / 0, barriers 1 / 2, other 21 /
24. So ~1,130 executions with ~4.0 table/root calls each.

**Where the 24 ms go, by kind of call.**
- [D] A table or root-argument call on a translating thread is `state::compute_table` etc. (`list.rs:2011-2048`) ->
  `State::set_table / set_view / set_constants` (`draw.rs:2249-2270`): a write into `State.graphics/compute` under
  the State's mutex, nothing on the host list. A pipeline bind is `set_pipeline` (`list.rs:1787-1790`): the same.
  The work they stand for is done at the next execution: `prepare_for_once` -> `bind` -> `bind_rest` / `tables`
  (`draw.rs:2711, 3042, 5500`), and `execute_indirect` (`draw.rs:6430`).
- [M] So the list's time is per execution: **22.7 us on a processor per execution** (median, both runs; p10-p90
  14.5-24.3), 4.3 us per call. A least-squares fit of list time on its calls by kind (10,893 lists, `reg.py`)
  cannot separate tables from executions (4.0-4.3 table calls per execution, collinear: negative coefficients);
  without the table term, indirect 21.4 us each, R^2 0.965.
- [M, other run] Inside an execution, the only profile with a split (`binding-rewrite-design.md` 16.1, prison,
  `=1`): descriptor tables and views ~49 % (of it hashing ~30-40 % inclusive), resource state and obligations ~19 %,
  the driver ~19 %, our glue ~8 % (of it **decoding the stream 2 %**), allocation 3 %. [I] For a 24 ms list: tables
  ~12 ms, obligations ~4.5, driver ~4.5, glue ~2, decode ~0.5.
- Uploads: none (copies 0; an UPLOAD op is a push into the list's vector, `thin.rs:1254-1260`). Long spans inside
  (first2, per list): the frame's early texture pass 0.37 ms, the heap pass 0.05; in the 50-100 frames 0.87 / 0.22.
- `VICTORY_TABLE_MEMO=1` is in the full set (env.txt) and finds 81 % of table entries done earlier in the same list
  (warm line: 52,605 of 64,902 a frame; misses "first in the list" 8,907): a per-list cache (matters for B).

**How its pieces overlap the title's recording** (first2: all 9,195 / those in 50-100 frames; ms, median (p90)):

| | all big | in 50-100 frames | sl-pieces (all big) |
|---|---|---|---|
| title begin -> close (recording) | 5.8 (17.6) | 10.4 (25.4) | 19.7 (32.1) |
| first piece handed, after begin | 0.18 | 0.21 | 0.21 |
| first hand -> its translation starts (queued) | 4.4 (13.3) | 1.8 (11.1) | 0.7 (9.7) |
| queued, all pieces | 6.5 (15.4) | 6.7 (15.2) | 6.0 (14.8) |
| translation, sum of pieces (on a processor) | 25.1 (24.2) | 28.1 (27.1) | 22.0 (20.8) |
| translated before the close | 1.3 (7.6) | 2.7 (9.2) | 5.8 (13.7) |
| **left at the close** | **22.7** (30.3) | **24.2** (31.1) | 15.5 (25.6) |
| close -> done | 25.1 (35.6) | 26.0 (35.9) | 17.6 (28.3) |
| the line held by it | 6.9 (13.8) | 12.3 (23.2) | 7.2 (16.5) |
| translating threads it used | 1 (2) | 1 (2) | 2 (3) |

So the title is not what the list waits for: it hands all its pieces in ~5 ms (0.15-0.2 ms per piece) while we take
~1.1 ms per piece. ~90 % of the translation runs after the close, on one thread; another 4-6 ms the pieces are
handed but no thread has the recording (with LINE_FIRST the list is only moved forward once the line waits for it).

**The other threads meanwhile** (`avail.py`, the trace of first2; window = close (or first piece) -> last piece of
each big most-waited list; thread-equivalents of the six): not measured yet, see 3.0a.

## 2. Why one thread: what makes a list's pieces strictly sequential [D]

1. **One thread per recording at a time.** `Front::hand_over` (`thin.rs:246-279`) queues the recording in `READY`
   only if it was not `scheduled`; `Recording::run` (`thin.rs:545-644`) pops its pieces in order under `inner` and
   clears `scheduled` only when it runs dry (`thin.rs:553-557`); LINE_FIRST's give-back keeps it scheduled
   ("only this thread could take its pieces until then", `thin.rs:558-574`).
2. **One host command list.** `inner.back` (`thin.rs:433, 580-583`): every piece is translated onto the same
   `List` of ours, whose `host: Option<HostList>` (`list.rs:125`) is the D3D12 list being recorded (single-threaded
   by D3D12's contract).
3. **The title's binding state, call after call.** `List.state: Mutex<draw::State>` (`list.rs:127`; fields
   `draw.rs:492-586`): pipeline, heaps, graphics/compute root arguments, vertex/index views, targets and their
   handles/formats, topology, viewports, scissors, blend, stencil, depth bounds. Each execution reads what all calls
   before it set.
4. **What the host list already has, and list-scoped caches**, in the same State: `host_pipeline`, `host_roots`,
   `given` (root arguments given), `host_heaps`; `fresh_tables` (tables made in this list), `dynamic` (dynamic
   descriptor slots held until the list has run, `tables_done`, `list.rs:184-195`), `root_srv_slots` /
   `root_uav_slots` (later draws of the list bring that slot up to date), `entry_memo` / `view_memo`
   (TABLE_MEMO: "made readable in this list", with the list's epoch), `last_bind` (BIND_SAME), `window` / `batch`
   (indirect records clamped; a window ends at "another host list", `draw.rs:338-348`), `copy_batch`.
5. **Per-host-list obligations**: the list's epoch (`HostList::changed_something`, `host.rs:7889`); resource states
   (`HostList::transition`, `host.rs:7927-7957`: "the list's first use of a texture records nothing: its prelude
   brings the texture there at submission"); `first_use` / `keep` (`host.rs:8905-8913`); the heap pass's buffers
   "made ready, once per list" (`draw.rs:3634-3644`); the indirect budget, one per host list, zeroed at each
   submission (`host.rs:8678`).
6. **Upload blocks**: UPLOAD pushes into the list's `uploads` (`thin.rs:1254-1260`), kept until reset, given with the
   last part (`list.rs:585`). **Words kept**: render-target records are read from the stream's own words
   (`thin.rs:1298-1307`), so all pieces are kept until the recording is done (`inner.kept`, `thin.rs:428, 627-639`).
7. **The bake chain** (`thin.rs:79-102, 164-205`, `VICTORY_THIN_BAKE`, not in the bench set) and the frame's texture
   passes (`early_textures` `draw.rs:3886-3895`, `heap_textures` 4117, `flush_for_bake` 3729): a due texture slot is
   uploaded into whichever list takes it first; inside ONE list translation order = GPU order, so the upload always
   precedes the list's first draw that samples it.
8. **The list is already cut into several host lists, sequentially**, at the title's waits for memory values:
   `cut` / `cut_recording` (`list.rs:413-462`) close the host list, keep it as a `Part`, open a fresh one and
   `State::replay` (`draw.rs:2448-2478`) re-sets topology, targets, viewports, scissors, blend, stencil, depth
   bounds and forgets what the host list had (so the next bind is whole). `detach_parts` (`list.rs:546-614`) gives
   the queue the parts in order; host lists without waits join the entry before them (one batch). In first2 this
   ran (the log's first 4 "a list is cut at a wait" lines; it logs only 4).

Nothing in 1-8 is a reason the title's order needs one thread; 2-5 are "one host list, one State", and 8 shows the
code already knows how to continue a title list on a new host list. What is missing for parallel parts is the
State at the split point BEFORE the part before it is translated, and the per-list knowledge of 4-7.

## 3. Designs, ranked

### 3.0 Bounds (`bnd.py`; each option removes only its own part of each frame, nothing else grows)

First2 (LINE_FIRST on), 15,517 warm frames without a pipeline made; 9,291 of them wait most for a big list.
Per 1,000 warm frames. Split cost taken as 0.3 ms per split.

| option | p99 | <= 35 | 35-50 | 50-100 | > 100 | longest |
|---|---|---|---|---|---|---|
| today (LINE_FIRST on) | 76.8 | 429 | 441 | **126.3** | **3.5** | 221 |
| **(b) big lists split in 2** | 75.4 | 575 | 353 | **69.5** | 3.5 | 221 |
| (b) split in 3 | 75.0 | 632 | 304 | 60.6 | 3.5 | 221 |
| (b) split in 4 | 75.0 | 654 | 285 | 57.9 | 3.5 | 221 |
| (c) every translation 5 % cheaper (native binding, the lead's prison figure) | 75.8 | 443 | 436 | 117.5 | 3.4 | 221 |
| (c) every translation 23 % cheaper (TH's per-call `=0`->`=1`, 2a build) | 72.5 | 497 | 412 | 88.3 | 2.6 | 220 |
| big list never queued for a thread | 76.1 | 608 | 304 | 83.8 | 3.5 | 221 |
| (b) 2 + (c) 5 % | 75.0 | 587 | 343 | 66.9 | 3.3 | 221 |
| ceiling: big lists translated in 0 ms | 75.0 | 755 | 191 | 50.2 | 3.5 | 221 |
| all translation waits gone | 60.6 | 852 | 126 | 21.9 | 0.3 | 218 |

(`sl-pieces-s-city`, LINE_FIRST off, same model: today 179 / 7.7 / 94.8; split in 2: 147 / 7.6 / 92.8.)
Reading: the big list is the 35-100 ms class (it halves 50-100 at K=2), not p99 (set by the title, busy and the
texture-pass frames) and not > 100 (option D of the-line.md). K=3 adds little over K=2 (61 vs 70).

**3.0a Are threads free for a second part? [M]** (`tools\bl\avail.py` on the trace of `sl-first2-on-s-city`, output
`tools\bl\avail-first2.txt`; window = each big most-waited list's translation after its close, sampled every 0.25 ms):

| class | lists | window median | on it | idle | on lists the line needs after it | before it | a thread idle | idle or on a later list | big lists at once (mean / median max / >= 5) |
|---|---|---|---|---|---|---|---|---|---|
| <= 35 | 2,759 | 21.1 ms | 0.95 | 0.23 | 2.92 | 1.91 | 10 % | 80 % | 2.23 / 3 / 0 % |
| 35-50 | 5,267 | 24.2 ms | 0.96 | 0.16 | 3.09 | 1.80 | 8 % | 82 % | 2.44 / 4 / 1 % |
| 50-100 | 1,232 | 25.2 ms | 0.95 | 0.20 | 3.52 | 1.33 | 10 % | 89 % | 2.57 / 4 / 2 % |

So a truly idle thread is rare (8-10 %), but a thread on a list the line needs later is there 80-89 % of the time:
a second part takes it at that list's next piece boundary (LINE_FIRST's move), which delays that later list. The big
lists overlap only partly (2.2-2.6 at once, rarely 5). The bound of 3.0 holds only to the extent that the later lists
are not themselves on the critical path; the =1 run measures it. (Older text of this paragraph, kept:)
NOT MEASURED YET at first. `tools\bl\avail.py` (reads the existing trace
`serial-traces\sl-first2-on-s-city.bin`, 2.9 GB, and the json; no game run) gives, per class, how many of the six
threads are on the big list, idle, on lists submitted after it or not yet (a part would take them at their next piece
under LINE_FIRST), or on lists submitted before it (not available). Queued 11:16 through `tools\sl\slqueue.ps1`; timing
tests held the slot back to back until at least 12:20. To run it again:
`powershell -File ...\tools\sl\slqueue.ps1 -Who "engineer B1" -Job "& python -I 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\bl\avail.py' sl-first2-on-s-city *> 'E:\crash\victory-scarlett-5080-runs\fault-sites\tools\bl\avail-first2.txt'; exit `$LASTEXITCODE"`.
Why it matters [I]: the title spreads the pass over five recording threads, so up to five big lists may be translated
at once on five of the six threads; then a split finds no free thread and only (c) helps.

### (b) RANK 1. Split a big list into host lists at pipeline binds, the parts translated in parallel

What: when a recording has at least P untranslated pieces beyond the one being translated (e.g. P = 6, ~1,500 calls,
~6 ms) and a translating thread is free or would take a less urgent list, that thread takes the TAIL: from the first
pipeline bind in the untranslated pieces on, the words belong to part 2. Part 1's thread translates up to that bind,
closes its host list there (as `cut_recording` does) and stops. Part 2's thread:
1. builds part 2's starting State by a state-only pass over all words before the split (decode + the State
   setters, no host list: thin.rs `seed`, new; `with_state` cannot be reused, it returns without a host list,
   `list.rs:165`); [I] ~0.15 us a call: ~0.45 ms for a split at 3,000 calls;
2. opens a fresh host list (`fresh_list`), `State::replay` on it, and translates its pieces; part 2 can be split
   again (K parts).
At the close: the recording is done when every part is; `earlier` gets the parts in order, the last part is
`host`; each earlier split part keeps ITS State in `Detached::_state` (the field exists, `list.rs:598-602`) so its
dynamic slots live until it has run; words kept until all parts are done. Parts of a wanted recording are wanted
(LINE_FIRST moves them forward).

Why at a pipeline bind: the next execution binds whole anyway (pipeline changes), so a split there costs no extra
bind; ~240 binds a list = a point every ~100 us of translation. [D]

Same commands, same order: the title's calls go to D3D12 in their order, in consecutive host lists of the same
batch (`detach_parts` joins lists without waits into one entry). Ours that change: one more list open/close per
split; at part start the replayed state (<= 8 calls) and a whole bind; each part's prelude of resource states at
submission (as for any list); part 2's caches start cold (TABLE_MEMO, fresh tables, root SRV/UAV slots, clamp
windows: more of our work, the same contents) and `heap_buffers` once per part.

Per-split cost [I, not measured]: close + open ~0.05-0.1 ms, replay + whole bind ~0.02, seed scan ~0.15 us x calls
before the point, cold TABLE_MEMO on part 2 +5-15 % of its time (memo hits 81 % today), more steps for the
submitting thread at submission (preludes, refreshes of what part 1 already refreshed).

Hazards and what must be proven:
- H1 the seed equals the State the sequential translation has at the split point (every title-set field);
- H2 **texture slots** (new inside a list): if part 2 is translated first and takes a due slot that part 1's draws
  also sample, the upload lands in part 2 and part 1 reads the old texels (a one-frame pop; across lists this can
  already happen today). Rule: a part k > 0 that reaches slot-taking texture work (`early_textures`,
  `heap_textures`, `flush_for_bake`, the slot takes in `tables`) first waits until parts < k are done (as
  `caught_up` does), and is counted;
- H3 the indirect budget is per host list (`host.rs:8678`): K parts allow K x 2^27. Records refused for budget are
  0.00 a frame in all 695 lines of first2, so it never binds; keep it shared or prove refusals stay 0;
- H4 the bake chain: never split a list holding a bake draw, or one in `here` mode;
- H5 a split is never placed between a value-wait cut and its part (a cut is itself a split point);
- H6 an abandoned recording stops all its parts (`left()`), and the recording is `done` only when all are.
Verify mode `VICTORY_SPLIT_BIG=verify`: no split. At the point where it would split, the seed is computed from the
words as part 2 would; when the single thread reaches that point it compares its live State's title fields with the
seed (mismatches: must be 0), counts what would cross (H2: slot-taking texture work in the would-be part 2 while
part 1 was not done; H4/H5 refusals) and times the scan. Pictures cannot change in that mode.
Size [I]: ~400-600 lines (thin.rs run/steal/part/seed, list.rs parts with states, draw.rs a seed constructor and the
slot gate), 1-2 weeks with the gates.

### (c) RANK 2. Cheaper executions (no split needed for part of the gain)

- [D] Removing the 4,560 table/root calls is worth nothing: they are state writes. Only cheaper BINDS count.
- Native binding (`VICTORY_BIND_NATIVE=1`, other lane; I did not set it): per-draw CBV descriptors and their slots
  gone, tables found by content. Bound: 5 % -> 50-100 117.5, 23 % -> 88.3, > 100 3.4-2.6, p99 75.8-72.5: the only
  option here that moves p99 and > 100, because every list gets cheaper, and it needs no free thread. Risk: its own
  (the flecks, 16.3 of binding-rewrite-design.md).
- Others from 16.2 there, small, existing switches: `VICTORY_THIN_KEEP` (-1.4 % a call, measured), `VICTORY_HASH_WORDS`
  (-2.5 to -3.5 % [E]), carrying `shadow::find` through a draw (-2 to -3 % [E]); a table key without the per-bind
  walk (-12 to -18 % [E], large). None of these is in the full bench set (env.txt of first2).
- A table cache across lists: tables recur across lists only 4-5 % (2a census, 16.2): no.
(b) and (c) multiply: with (c) at 23 %, a K=2 split saves ~9 ms a big list instead of ~12.

### (d) RANK 3 (B's later stage). The line's idle thread translates a part

While the line waits for a wanted recording that has an untaken part, the submitting thread translates that part
itself (A2 of the-line.md, kept in reserve there). It adds a 7th thread exactly when the line is idle (12 ms median
in the 50-100 frames). Only after (b): without parts it would take the whole list from the translating thread's
place. Risk: D3D12 recording on the line's thread while it idles; it must give the part back at its next piece
boundary when the line has work. Verify as (b).
Also seen: the big list's pieces wait 4-6 ms for a thread before the line needs it (table above); the bound for
"never queued" is 83.8 per 1,000 in 50-100, but only reachable if the threads were busy with less urgent lists:
not worth a design before 3.0a says what they were doing.

### (a) RANK 4. Two-phase translation (parallel state-independent work, then a sequential replay)

[M] The state-independent part of today's work is small: decoding the stream is ~2 % (16.1: 3.8 of 184 thread-ms).
To gain, phase 1 would have to build the tables (~49 %) ahead: they depend on the title's state at the call
(derivable by the same scan as (b)), on title memory at translation time (as today), and on per-list state (the
memo with the list's epoch, fresh-table dedupe, dynamic slots); the sequential replay keeps obligations, driver
and glue (~46 %). Upper bound per list ~2.2x, i.e. about (b) at K=2, by rewriting `bind_rest`/`tables`, the most
intricate code here, with TABLE_MEMO's verify semantics to keep. Risk high. Not recommended.

## 4. The first step: (b) with K = 2, `VICTORY_SPLIT_BIG` (default off)

Build (branch from `line` e54ce81, safe-build): `=verify` and `=1` as in (b), K = 2, P = 6 pieces, split only lists of
kind 0 at a pipeline bind, never within the first 2 pieces (the frame's early texture pass runs at the first draw),
the H2 slot gate on, counters in the frame lines: splits a frame, parts translated on another thread, seed
mismatches (verify), slot-gate waits and their ms, seed scan ms, parts' total processor time vs the list's.

Before building: 3.0a (offline). If in the 50-100 frames less than ~1 thread-equivalent is idle or on less urgent
lists while the big list translates, (b) cannot reach its bound; (c) goes first.

Gates, in order (all city, series-s, 600 s, `VICTORY_PIPELINE_SLOW=0`, `VICTORY_LINE_FIRST=1`, switch set from the start):
1. unit tests: a stream split at a bind gives the same calls in the same order to two lists as unsplit to one;
   the seed of a stream equals the State after running it;
2. `=verify` traced run: seed mismatches 0, would-be splits ~1 per big list, slot-gate crossings counted (expected
   rare: early texture pass 0.37 ms a big list), ERROR 0, hook 0, THE BUG 0;
3. `=1` traced run, same trace config as `sl-first2-on-s-city` (no told/card checks: they hide the line's waits):
   **done = 50-100 ms frames per 1,000 warm frames 126 -> <= 95 (bound 70); > 100 not above 4; p99 not above 77;
   big lists' close -> done median 25 -> <= 15 ms**; submitting thread's busy (refreshes ahead of writes + the
   lists' steps) not up by more than 1 ms a frame; translation processor time a frame not up by more than 5 %;
4. a correctness run with the told and card checks and captures (2000/8000/14000) against `=0` of the same build:
   told stale ranges 0, card checks as `=0`, no new defect by eye;
5. pairs off/on, both warm by +20 s (`up\warmwin.py`), `stability.py`: p99 and the > 50 share better in each.
If 3 shows parts mostly waiting for a thread (3.0a), stop at K = 2 and go to (d).

## 5. Not verified

- 3.0a (what the other threads do while a big list is translated) is pending; the bounds assume a free thread.
- The time split by kind of call is from code and a prison profile, not a city profile; the per-split cost, the
  cold-memo cost and the extra submission steps are estimates.
- That parts translated out of order give the same picture beyond H1-H6: resource states are fixed by each part's
  prelude at submission [D, host.rs:7927-7930], as for separate lists today; refreshes and texture-slot order rest on
  the same rules as between lists, which the-line.md section 5 already relies on. Only the verify run and captures
  can show it.
- The open world: not looked at.
- Programs of the big lists are known only from their slow pieces (>= 4 ms), a sample.

## 6. Built (lead's go-ahead 2026-12-02 midday): `VICTORY_SPLIT_BIG`, branch `split-big` fea91d3, build `bl-1` [D]

Worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-split` (branch `split-big` from `line` e54ce81); build
`bl-1` (sha256 ebe589d7...502050, 13 warnings as line-2) through `tools\sl\slqueue.ps1` + safe-build with
`tools\bl\build.sh 1 list::thin::tests`: 8 tests pass (`tools\bl\test-1.log`), 3 new ones for the state rebuild.
- `draw.rs`: `TitleState` (what the title set: pipeline, heaps, root arguments, vertex/index, topology, target and
  depth handles, viewports, scissors, blend, stencil, depth bounds; floats as bits), its setters (the same effect as
  `State`'s, shared `constants_into`), `State::title` / `set_title`, `TitleState::differs` (first differing field;
  a lent view heap is not a difference). Hooks before the frame's early texture pass and heap pass are claimed.
- `list.rs`: `List::split_before` (first part's host list and state), run right before the list's host list in the
  same batch by `detach` and `detach_parts`; cleared by reset; `join_split`; `split_texture_pass`.
- `thin.rs`: `split_mode` (`1`, `verify`), the decision between pieces (`plan_split`: graphics list, title closed,
  >= 2 pieces translated, >= 6 left, nothing never split across, first pipeline bind in the second half of what is
  left), `seed_more` (the title's state from the words, decoded exactly as `translate` does), `=1`: the second part is
  a `Recording` of its own (`second_of`, `start_second`: reset, `set_title`, `replay`), the first part closes its host
  list at the split point and runs the second itself if no thread took it (`first_part_done`), `join` by whichever ends
  last (checks the second part's starting state against the first part's end); `texture_pass` gate (at most 50 ms);
  `verify`: the would-be point noted with its rebuilt state, the live state compared when the translation gets there.
  A frame line: "big lists in two parts (VICTORY_SPLIT_BIG=...)".
- Run queued 13:25: `bl-verify-s-city` (sl-first2's set + `VICTORY_PIPELINE_SLOW=0` + `VICTORY_SPLIT_BIG=verify`,
  trace `serial-traces\bl-verify-s-city.bin`, captures `captures-bl-verify-s-city`), `tools\bl\run-bl-verify-s-city.out`.
