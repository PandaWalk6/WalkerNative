# Translation bench (`VICTORY_TBENCH`) - engineer TB1, 2026-12-03/04

## HOW TO RUN IT (one page)

**What it is.** One real frame of the Series X moving route, its ~200 lists and all their calls, translated again by
the real code (`list/thin.rs` `run_one`, the list methods, `draw.rs`, `descriptor*`, `host.rs`) on N threads, many
loops in a row, with the title held at that frame's present. It reports thread-ms a frame and microseconds a call,
in total and by kind of call, with the spread between loops, and A/B of any switch named in `VICTORY_AB` loop by loop
in the same frozen frame. Then the process ends itself. It needs the game (all the state translation reads lives in
the game process), but a run is about 4-5 minutes, not 10, and the frame is a fixed input for every loop.

**1. Your build must contain the bench.** It is in `chainscan` from 5833344 (the lead's merge of tbench 75a2ea3, with
TP1's `VICTORY_TPROF` part timers): branch from there, or merge `chainscan` into your branch. Module
`crates\victory-gpu\src\list\thin\bench.rs` + small hooks (`thin.rs`, `queue.rs`, `ab.rs`, `draw.rs`, `tprof.rs`). Build
the usual diagnostics build through `safe-build.ps1`, in your own target folder (`tools\BUILD-FOLDERS.txt`). Nothing
runs and nothing changes unless `VICTORY_TBENCH` is set. (Branch `tbench` goes on after the merge: 30a8f0b/17807e2
the parts inside one new slot and the 6-against-12-thread timed loops, 4164b22 `VICTORY_SLOT_LEAN`; section 6.)

**2. Run it** (it waits its turn like any test; labels as usual, Series X city only):

    powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\route-run.ps1 <you>-tb-<what>-x-city -Build <your build folder> -Extra "VICTORY_TBENCH=150;VICTORY_AB=10,VICTORY_<YOUR_SWITCH>" -Seconds 300

- `VICTORY_TBENCH=<route seconds>[,<loop seconds>[,<threads>[,<threads2>]]]`: freeze the frame at that time on the owner's route
  (seconds after the route's anchor; the first 64 s are idle, 150 is walking with the camera moving, 225 a hard camera
  turn, 539 driving - but keep route time + ~80 s under the run's length). `f<frame>` instead of seconds freezes a frame
  by number. Loops run for 12 s by default (at most 20: the title's watchdog ends a frame that takes 30 s); threads
  default to `VICTORY_THIN_THREADS` (6 in the route settings); `<threads2>` (optional) also runs every untimed round
  on that many threads (what sharing the cores costs a call).
- `VICTORY_AB=10,<switch>[,<switch>..]` (optional but recommended): the bench runs every phase of these switches loop by
  loop and prints each switch ON minus OFF, paired round by round. It also makes the run a timing test, so
  `safe-build.ps1` starts no compiler beside it (without it, ask the lead to put `tb-` / your prefix on the quiet list).
  The switch must follow `VICTORY_AB` (`crate::ab::pick` / `ab::bit`) and must be safe to change between two lists
  (state per list). The game's own phases meanwhile give the game's view of the same switch (step 3).
- Comparing two BUILDS (not a switch): one run each at the same route time. The frames then differ (the route drifts a
  few metres between runs), so read microseconds a call and the per-kind table, not thread-ms a frame; repeat runs to
  see how much the frame alone moves it (section 3).

**3. Read it.**
- `bench-<label>\tbench\tbench-report.txt` (also in stderr.log as `tbench|` lines): the frame, loop 0, the later loops
  by phase with spread, each switch's paired A/B, the table by kind of call, and the fidelity (bench time over the
  game's own time for each of the same lists), and inside the heaviest kinds TP1's parts (bind, indirect, tables,
  prepare, the D3D12 calls). `tbench-loops.csv`, `tbench-lists.csv`, `tbench-kinds.csv`, `tbench-parts.csv`: raw.
- `python E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tbench\tbgame.py E:\crash\victory-scarlett-5080-runs\bench-<label> VICTORY_<SWITCH>`:
  the game's own A/B of the switch on the moving route before the freeze (us a call, ON phases against their OFF
  neighbours), then the bench report.
- Valid only if the machine's load outside our process during the loops is not more than ~0.3 cores above its load
  at rest just before (both on the first line; this PC shows ~3 cores busy outside the game at all times, section 5).

**Cost.** One game run through the queue (route-run.ps1, one game at a time): ~60 s to the anchor + the route time +
~15-20 s held for the bench, then the process ends; the loops use N threads for 12 s while the title is held. Nothing
is written but the report (a few hundred KB); the frame's streams (a few MB) stay in memory.

(Results, fidelity and what it leaves out: below.)

---

## 1. Why not the existing replay (answer sent to the lead before building)

`crates\victory-gpu\src\replay\` (`VICTORY_RECORD=<folder>`, `victory replay <capture>`) hooks the HOST D3D12 device
and lists (vtable shims, `hook.rs`) and records what our translation already produced: host objects, descriptor slots,
buffer and texture contents, host commands. `victory replay` makes those host objects again and re-issues the host
commands to time the CARD (per list / per command), plus pixel, diverge and upcopies tools. No thin stream, list
method, `draw::State`, descriptor mirror or shadow refresh runs in it: it sits below the translation. Running the
real translation outside the game would need the whole process: the streams hold raw pointers to our live objects
(pipelines with their host variants, resources and twins, heaps, signatures, upload blocks), draws read descriptor
records in the title's heap memory, look up title GPU addresses in the shadow registry, and take slots from per-frame
texture passes. Restoring GBs of title memory and our object graph in another process with every pointer remapped is
weeks of work. Hence the smallest thing that can: the frame frozen INSIDE the game process (lead agreed, 23:10).

## 2. What it measures, and what it leaves out

Measured: the translating threads' work for every call of the frame's lists, through the same `run_one` the game's
`translate` uses (the game's loop now calls it too; nothing else of the game path changed), the same list methods,
the same objects, title memory, driver and host device; on N threads taking whole lists from a shared queue as the
game's threads do; wall time per piece exactly where the game's `list calls translated` line measures it, plus the
thread's processor cycles (`QueryThreadCycleTime`), plus per call `rdtsc` by kind every fourth round.

What a second translation of a stream changes, and how each is held (condition 1 of the lead):
| state | what a repeat does | held how |
|---|---|---|
| the list's draw state, fresh tables, table and root-view memos (`entry_memo`, `view_memo`, list epoch) | rebuilt | the stream's first call is the title's Reset: `list::reset` -> `HostList::reset` + `State::reset` (a new `State`): each loop starts from the same empty state |
| dynamic descriptor slots of the list's tables | taken again | given back by the old state's drop at that reset (`release_dynamic`) |
| the host list's queued refreshes, CPU copies, value writes, fills, texture states, twins, upload scratch, cut parts | queued again | never submitted; dropped at the reset (`Deferred` cleared, scratch chunks given back, `earlier` cleared) |
| `AllocateUpload` blocks | would be taken twice (a double free) | left out of every loop (counted: `AllocateUpload left out`) |
| host descriptors mirrored from the title's records, host pipelines and their variants, textures due in the frame's texture passes, host copies of new title memory | made once for the process, by the game's own translation of the frame | NOT made again by any loop: this first-time work is outside the bench (see fidelity) |
| counters (draws, memo hits, refresh census) | count on | harmless; the process ends after the bench |
| objects retired by the translation | go to the retired line, which only presents drain | bounded by the loops; committed memory is read every round and reported |
| `VICTORY_AB` phase bits | set by the bench between loops | restored to the game's phase before the report |

## 3. Run 1: tb-bench1-x-city (build tbench-1 = branch tbench 709e807, 2026-12-03 23:47, Series X city, owner's route)

Settings: route settings + `VICTORY_TBENCH=150;VICTORY_AB=10,VICTORY_TABLE_MEMO`, -Seconds 300. Anchor at frame 1433
(04:48:05Z); armed at route 150.0 s; title held at the present of frame 4100 (walking, camera moving); 199 lists
(1 lost: closed before arming), 56,881 calls, 30 `AllocateUpload` left out; streams kept 4.8 MB (in memory only);
held 12.7 s in all (340 ms to settle, 12.0 s of loops), then the process ended itself (exit 0). Committed memory
34,809 MB before the loops, 35,024 at most, 34,875 after: no growth.

| | thread-ms a frame | us a call |
|---|---|---|
| THE GAME, the same 199 lists (its own translation of frame 4100, `TABLE_MEMO=0` phase) | 230.6 (218.6 on a processor) | 4.05 |
| bench loop 0 (`TABLE_MEMO=0`) | 296.5 | 5.21 |
| bench later loops, `TABLE_MEMO=0` (140 loops, median; sd 12 %, min 157, max 286) | 173.5 | 3.05 |
| bench later loops, `TABLE_MEMO=1` (140 loops) | 166.7 | 2.93 |

- Loop 0 and the first ~10 rounds are SLOW (296 -> 250 -> 223 -> ... -> ~170 by round 12; processor time falls the
  same way): the bench's own new host lists grew their command allocators, and each list started with a full D3D12
  Reset (`Reset` row: 54.7 us a call, 10.9 ms a frame). In the game the translating threads take host lists from the
  pool, already grown and left open by the submitting thread (`detach_parts`), whose Reset costs nothing on the
  translating thread. Fixed in tbench-2 (the bench now sends and recycles each list as the submitting thread does).
- A/B `VICTORY_TABLE_MEMO`, paired in 140 rounds in the frozen frame: on minus off -8.37 thread-ms = **-4.6 %**
  (95 % interval -3.4 % .. -6.2 %), -0.147 us a call. The interval is +-1.4 %: a 3 % change is resolved.
- The game's own A/B on the same route before the freeze (`tbgame.py`, 10-s phases from 10 s after the anchor to the
  arming, 7 ON phases against their OFF neighbours): **-4.3 %** a call (-0.198 us), 95 % interval -10 % .. +1.2 %.
  (With the anchor's first phase in: -7.0 %.) Same direction, same size in per cent; the game's absolute effect is
  larger by about the game/bench cost ratio (1.37).
- FIDELITY, list by list (bench median, game's phase, over the game's own time for the same list): all lists 0.726
  (167.4 of 230.6 thread-ms); lists over 0.1 ms (69): median 0.694, p10 0.526, p90 1.116. On a processor (thread
  cycles): 0.730 - the game's lists were on a processor 95 % of their time, so the gap is processor work, not waiting.
  Candidates: (a) the game's threads share cores with the title's 5 recording threads and our submit thread (SMT
  sibling and cache sharing); (b) first-time work the game did for this frame and no loop repeats (section 2);
  (c) the repeated frame keeps caches and branch predictors warm. tbench-2 runs a second thread count to size (a).
- The long list: in the frame. Most calls: #91, 6,970 calls, game 21.9 ms, bench 14.9; longest in the game: #57,
  5,268 calls, 25.2 ms, bench 17.6.
- Machine: 3.54 cores busy outside our process during the loops (see section 5); our other threads 0.57 cores.

Per kind (TP1's names; bench, timed loops, TABLE_MEMO=0; full table in `bench-tb-bench1-x-city\tbench\`):
ExecuteIndirect mesh 5,552 calls 16.2 us = 90.1 ms (49.8 %); DispatchMesh 1,488 x 16.7 = 24.9 (13.7 %);
ExecuteIndirect dispatch 1,115 x 13.4 = 14.9 (8.2 %); Dispatch 1,615 x 8.4 = 13.5 (7.5 %); Reset 199 x 54.7 = 10.9
(6.0 %, artifact, above); ExecuteIndirect indexed 441 x 18.1 = 8.0; ExecuteIndirect draw 263 x 23.7 = 6.2; Draw 187 x
10.2 = 1.9; DrawIndexed 117 x 14.2 = 1.7; WaitValue64 21 x 82 = 1.7 (a new host list per cut: artifact, fixed);
CopyTextureRegion 6 x 274 = 1.7; Close 199 x 6.5 = 1.3; between calls 0.8; barrier groups 692 x 1.0 = 0.7; every
state setter together ~1.6 ms (graphics table 17,761 x 0.035 us, graphics constants 7,153 x 0.043, graphics root view
7,325 x 0.020, pipeline set 5,384 x 0.068). About 97 % of translation is the bind work of draws and dispatches.

## 4. Run 2: tb-bench2-x-city (build tbench-2 = branch tbench 75a2ea3, 2026-12-04 03:25, Series X city, owner's route)

tbench-2 = tbench-1 + TP1's tprof (f5b0863) merged + the submitting thread's `detach_parts`/`recycle` between lists
(untimed) + TP1's part timers in the timed loops + a second thread count + the machine's load at rest.
Settings: `VICTORY_TBENCH=225,12,6,12;VICTORY_AB=10,VICTORY_TABLE_MEMO`. Frozen at route 225.2 s (the hard camera
turn), frame 6164: 200 lists (1 lost), 73,634 calls, 33 `AllocateUpload` left out; held 12.8 s, process ended
itself. Committed memory 37,141 MB before, 37,976 most, 37,774 after (+0.6 GB: the retired line; no present drains it).

| | thread-ms a frame | us a call |
|---|---|---|
| THE GAME, the same 200 lists (`TABLE_MEMO=1` phase) | 504.6 (438.9 on a processor) | 6.85 |
| bench loop 0 (`TABLE_MEMO=0`) | 217.9 | 2.96 |
| bench later loops, `TABLE_MEMO=0` (76 loops; sd 5.9 %; first half 185, second half 186) | 185.3 | 2.52 |
| bench later loops, `TABLE_MEMO=1` (76 loops; sd 7.8 %) | 179.6 | 2.44 |
| same loops on 12 threads instead of 6 (76 rounds, memo off / on) | 252.1 / 239.7 | x1.35 / x1.33 a call |

- The loop-0 artifact is gone (Reset 1.1 us a call, was 54.7; WaitValue64 2.1 us, was 82): loop 0 is within 18 % of
  the later loops, the later loops drift by under 1 % between halves.
- **A/B `TABLE_MEMO`, bench:** -5.62 thread-ms = **-3.0 %** (95 % interval -1.3 .. -4.8 %), -0.076 us a call.
  **Game (tbgame.py, 10 pairs on the route before the freeze):** **-4.6 %** a call (interval -0.4 .. -8.3 %).
- **FIDELITY:** all lists 0.349 (176.1 of 504.6 thread-ms), but that is two lists: #6 (6,505 calls) 162.2 ms in the
  game, 7.8 in the bench; #43 (85 calls) 41.1 ms against 0.5. Those are the turn's first-time work (textures coming
  into view uploaded inside the list's translation, the stutter engineer's texture passes, or pipelines), which no
  repeat makes again. Without them 0.557. Lists over 0.1 ms (69): median 0.554, p10 0.332, p90 0.658. On a processor:
  0.394 (game lists on a processor 87 % of their time here; 98 % in the bench).
- **Core sharing is most of the steady gap:** the same loops on 12 threads (8 cores / 16 logical, about the game's
  load) cost 1.35x a call. Steady bench/game 0.55-0.60 x 1.35 = 0.74-0.81: the remaining 20-25 % is first-time work
  in ordinary lists and the warm caches of a frame translated again and again (the 5800X3D's 96 MB L3 holds one
  frame's whole working set; in the game the title's threads share it).
- Machine: busy outside our process 1.51 cores at rest just before the loops, 2.16 during them (+0.65).

Per kind (TABLE_MEMO=1, the game's setting; 25 timed loops): ExecuteIndirect mesh 7,749 x 13.5 us = 104 ms (57 %);
DispatchMesh 1,895 x 17.2 = 32.6; Dispatch 2,172 x 7.0 = 15.1; ExecuteIndirect dispatch 1,147 x 8.5 = 9.7;
ExecuteIndirect indexed 380 x 15.2 = 5.8; ExecuteIndirect draw 263 x 21.7 = 5.7; CopyTextureRegion 6 x 321 = 1.9;
DrawIndexed 113 x 16.1 = 1.8; Draw 163 x 10.5 = 1.7; Close 200 x 6.0 = 1.2; the rest under 1 ms each.

**Inside the calls (TP1's parts, us a call; nested: "prepare: bind" / "indirect: prepare" contain the bind parts, which
contain the tables parts):**

| part | EI mesh (13.5) | DispatchMesh (17.2) | Dispatch (7.0) | EI indexed (15.2) | EI draw (21.7) |
|---|---|---|---|---|---|
| bind: descriptor tables | 9.51 | 13.28 | 4.32 | 12.32 | 12.98 |
| - new slots: a view made before copied (make_listed) | 2.91 | 3.59 | 1.11 | 3.38 | 0.83 |
| - new slots: made from the title's view (make_at, constants, nulls) | 1.43 | 1.90 | 1.08 | 2.95 | 0.31 |
| - new slots: made readable (or known ready) | 1.33 | 1.72 | 0.88 | 1.87 | 0.70 |
| - direct entries | 1.38 | 1.19 | 0.42 | 0.14 | 0.68 |
| - keys hashed and new tables' slots found | 1.10 | 1.93 | 0.40 | 1.75 | 1.67 |
| - fresh tables made readable again | 0.87 | 2.13 | 0.19 | 1.50 | 8.13 |
| bind: root views | 1.28 | 1.28 | 0.10 | 0.28 | 0.05 |
| bind: pipeline, half places, picks | 0.65 | 1.20 | 0.55 | 0.46 | 4.01 |
| bind: memory by address, user data | 0.24 | 0.30 | 0.17 | 0.23 | 0.40 |
| indirect: refresh/batch/window/clamp | 0.50 | - | - | 0.57 | 0.82 |
| targets and depth to their states | 0.33 | 0.27 | - | 0.21 | 0.19 |
| the D3D12 call itself | 0.33 | 0.33 | 1.27 | 0.41 | 0.69 |
| new tables / new slots a call | 1.76 / 7.6 | 2.32 / 9.9 | 0.51 / 2.3 | 1.06 / 10.8 | 0.09 / 0.95 |

Binds a call: 1.65 (EI mesh), 1.89 (DispatchMesh), 0.90 (Dispatch), 2.0 (EI draws). About 70 % of the heavy calls is
building descriptor tables (new slots ~0.4-0.6 us each); the D3D12 recording calls are 2-7 %; root views ~10 % of
the mesh calls. (Driver time inside the slot parts - CopyDescriptors / Create*View - is not split out.)

## 5. The ~3 cores busy outside the game process (for the owner)

How measured: (a) inside the bench (`list/thin/bench.rs`), the machine's busy time from `GetSystemTimes` (kernel + user -
idle, all processors) minus our process's from `GetProcessTimes`, over the 12 s of loops and over 300 ms of rest just
before them (title held, our threads idle); (b) `fault-sites\tools\tbench\busy-outside.ps1`: the `% Processor Time`
counter of every process (protected ones included), DPC and interrupt time, over 5 s.

| when | game state | busy outside the game process | what showed |
|---|---|---|---|
| 2026-12-03 23:50:36Z+12 s (tb-bench1 loops) | title held, 6 bench threads | 3.54 cores (a) | - |
| 2026-12-04 00:0x (tn-sh1-x-city, TN1's run) | playing | 3.02 cores (a, by a 5-s Python probe: machine 14.85, victory 11.82) | Get-Process: SignalRGB 0.38, Claude Code processes ~0.6 together, audiodg 0.07; nothing else over 0.05 (Get-Process cannot read protected processes) |
| 2026-12-04 03:29Z (tb-bench2) | title held, at rest / during loops | 1.51 / 2.16 cores (a) | - |
| 2026-12-04 03:31 local (nt-map2-x-city, NT1's run) | playing | 12.33 busy - victory 10.35 = ~2.0 cores (b) | signalrgb 0.32, audiodg 0.31, claude 0.17, wmiprvse 0.11 (the probe itself), system 0.07, svchost 0.05+0.03, bdservicehost 0.03, nvdisplay.container 0.02, dwm 0.02; DPC 0.08, interrupts 0.08 |

Reading: 1.5-3.5 cores of the 16 logical are busy outside the game during runs, spread over many small consumers: the
RGB lighting software SignalRGB (0.3-0.4 core, always), the audio engine audiodg (0.07-0.3, the game's sound), the
engineers' Claude Code sessions and their monitors (0.2-0.6), WMI/svchost/the antivirus service (bdservicehost) and
the display container (each under 0.1); DPC and interrupt time are small (0.16). No compiler: builds wait for timing
tests. Between the probes' totals and the named processes ~0.5-1 core stays unnamed (short-lived processes, counter
rounding). The largest single fixed consumer that is not part of the test is SignalRGB.

## 6. Using the bench: the cost of one new table slot, and item 2 (kept texture views)

The lead's next job (04:00): tables are ~70 % of the expensive calls; find where one new slot's ~1.25 us goes, and
build the cheapest fixes behind default-off switches, measured on the bench. Then (04:30) item 2 of TP1's ranking.

**Instruments added (branch tbench, all diagnostics-only, timed only in the bench's timed loops or with
`VICTORY_TPROF=1`):** tprof parts 49-61 inside one slot - the title's record read (`build_slots`), `make_listed_in`'s
lookup / miss (a view made for the list) / descriptor copies / twin flag + stride + holds, the dynamic slots' lock and
search (`HostHeap::dynamic`), `make_at`'s view and its copy/twin/stride/hold, and `readable()` in five steps (placed
texture lookup, buffer range, alias + host copy lookup, upload check, twin + state); counts 62-63 for kept views. The
timed loops run at the base and the second thread count (SCALING table: a part that costs more a call on 12 threads
than on 6 holds shared state).

**Candidates in the bench run (all default off, all follow `VICTORY_AB`, all safe to change between two lists):**
- `VICTORY_LIST_BATCH` (exists, Fox T): one `CopyDescriptors` per new table instead of one or two
  `CopyDescriptorsSimple` per slot.
- `VICTORY_HASH_WORDS` (exists, round 22): an 8-byte-a-round hash for the per-slot map lookups and the
  placed-texture front.
- `VICTORY_SLOT_LEAN` (new, 4164b22): `clear_twin` reads the twin flag before its locked swap (every texture slot did a
  locked read-modify-write on a flag array whose cache lines the six threads share).
- `VICTORY_VIEW_KEEP=1|verify` (new, bb3b202 + cb7594d; item 2): texture shader resource views' descriptors kept across
  lists per thread. Life cycle and invalidation (each checked at a list's first use of the view):
  - the title rewrites the view slot -> a new generation in the record: the key never matches again;
  - the title frees the resource -> its views are freed: the record is never read again;
  - the host copy remade (other size/format), grown into another texture, let go by the room rule (and made again
    later), or let go with the resource -> `resource::made_copy` gives another `HostTexture` or none (compared by
    address; the entry holds only a `Weak`, so the copy is freed as before and its address cannot be reused while the
    entry lives) -> a miss: made the old way and kept anew;
  - levels on demand (a level given memory or taken away) -> `resource::first_shown` differs -> a miss;
  - all else the descriptor is made from is the record's own or fixed for the run (format fit, the E5 stand-in), or
    comes with the copy (`base`); a miss whose copy or first level changed while it was made is not kept.
  - Kept: texture SRVs only (`View::Shader` of a non-buffer). Buffer views (round 22's cache), UAVs, placed views and
    constant views go the old way. The per-list state (ready/tabled, the list's hold of the texture) is unchanged.
    The thread's kept heap has 32,768 slots and is emptied at a list's start when 7/8 full (no copy from it pending).
  - `verify`: every would-be hit is also made the old way into the list's slot, compared byte for byte (and its held
    texture), and the fresh one used; a difference is logged and the entry dropped. Frame line: `kept views
    (VICTORY_VIEW_KEEP=..) per frame: ... verify: same N, DIFFERENT n since the start`.

**Runs:** `tb-slot2-x-city` (tbench-5 = tbench cb7594d, route 150 s, `VICTORY_TBENCH=150,16,6,12`,
`VICTORY_AB=10,VICTORY_LIST_BATCH,VICTORY_SLOT_LEAN,VICTORY_HASH_WORDS,VICTORY_VIEW_KEEP`: each switch on minus off,
paired by rounds over all 16 phases); then `tb-keepv-x-city` (tbench-5, `VICTORY_VIEW_KEEP=verify`, told + card checks,
captures every 250 frames from 1,500 to 13,000 over the whole route, 600 s). (Withdrawn before they started:
`tb-bench3` (spread: the loops' spread and the paired intervals already answer it), `tb-slot1` on tbench-3/tbench-4,
`tb-keep1`: folded into `tb-slot2` at the lead's word.)

### 6.1 `tb-slot2-x-city` (tbench-5 = tbench cb7594d, 2026-12-04 08:08, route 150 s, frame 4265) [M]

204 lists, 64,403 calls (283 `AllocateUpload` left out), 16 phases x 16 rounds (+ the same at 12 threads), 16 s of
loops; the same 6,113 draws and dispatches run in every phase (nothing dropped). The game, same lists: 213.4 thread-ms
(3.31 us a call); bench base phase 124.8 thread-ms (1.94 us a call; sd 4.8 %); loop 0 144.8. Machine outside our
process 2.55 cores at rest, 2.53 during the loops (no rise). One loop of 287 ms (phase LIST_BATCH=1 + VIEW_KEEP=1)
was a disturbance: the robust estimate below is the median over rounds of (median on - median off), with a bootstrap
interval (the report's mean-based line is printed beside it).

| switch (on minus off, paired in 16 rounds) | robust | 95 % (bootstrap) | report's mean line |
|---|---|---|---|
| `VICTORY_HASH_WORDS=1` | **-8.4 thread-ms, -6.7 %** | -5.2 .. -8.0 % | -7.2 % (-5.4 .. -9.1) |
| `VICTORY_SLOT_LEAN=1` | -1.4 ms, -1.2 % | -2.4 .. +1.2 % | -2.5 % |
| `VICTORY_LIST_BATCH=1` | +1.1 ms, +0.9 % | -0.2 .. +3.0 % | +2.4 % |
| `VICTORY_VIEW_KEEP=1` | -1.5 ms, -1.3 % | -3.2 .. +2.6 % | +1.3 % |

- `VIEW_KEEP` keeps what it should (game phases: ~700 first uses a frame taken from kept descriptors, 0 made after
  warm-up; verify never ran here) but there is little to keep: texture views' first uses in a list are ~700 a frame,
  ~0.5 thread-ms at 0.8 us. **Item 2's estimate (15-25 ms) does not hold**: `make_listed`'s cost is not long-lived views.
- **Where a new slot's time goes** (ExecuteIndirect mesh, base phase, 6 threads; 6.75 `make_listed` slots a call):
  first uses in the list ("miss": a view made for the list) 2.59 a call at 0.87 us = 2.25 us (17 % of the call) - the
  per-draw placed buffer views (new every draw; item 3); the list's map lookup 0.074 us a slot; the D3D12 descriptor
  copy 0.033 us a slot; twin flag + stride word + holds 0.031 us a slot; the title's record read 0.009 us a slot; the
  dynamic run's lock and search 0.16 us a table. `readable()`: a buffer view's range (shadow lookup, refresh queued)
  0.16 us an entry; the placed-texture lookup 0.024 us; the texture parts small in this frame.
- **SCALING (12 threads against 6, same phase):** every part costs 1.24-1.5x a call (SMT siblings and caches); the
  dynamic slots' lock 1.88x (0.28 -> 0.53 us a call): the one part with a shared lock, small in absolute terms.
- `HASH_WORDS` (round 22, existing) moves direct entries 1.89 -> 1.08 us a call (mesh), the placed-texture lookups and
  every map probe: the one cheap change with a clear gain.
