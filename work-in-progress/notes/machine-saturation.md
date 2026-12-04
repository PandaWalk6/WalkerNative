# The machine is saturated: where the processors go, and what of ours can give way (engineer M1, 2026-12-02)

Tags: [M] measured (run named), [D] read from code (`candidate-5080-all` 7e08de1, the source of `all-1`), [I] inferred.

## Hand-over

- **Ours are working, not spinning.** City, all-1 (`m-sat-s-city`): the game process uses 531 processor-ms a frame
  (13.5 processors): **ours 285, the title 245, the NVIDIA driver's own threads 0.4**. The translation threads alone
  are 202.5 (5.3 processors at priority 15). Inside their running time ours do work: translation 96 % in pieces, the
  wide helpers ~100 % in jobs, the submit thread ~95 % in jobs (line-2 crit trace). No loop of ours spins or polls by
  default; switches are at most about one per piece of work. So "turning spins into waits" frees ~0.
- **The title is starved where it is pinned.** Its pool 0 (8 workers on logical 0-7) runs 2.75 and is ready 3.06; its
  pool 1 (recorders, logical 8-12) runs 1.90, ready 2.22; its single busy thread pinned to logical 13 is ready 16 % of
  its time. In half the samples 8 or more title threads are ready while our six translators run 5.65 processors at
  priority 15. Translation is also the group with time the line does not wait for: 16-19 of ~207 lists a frame are
  waited for (LINE_FIRST's meter).
- **What frees our processor time is less work**: shared card memory (-17.5, other lane), native binding (-8, other
  lane), `VICTORY_THIN_KEEP` (-7, exists), `VICTORY_HASH_WORDS` (-4 to -6, exists). The rest is under 2 each.
- **What frees processors for the title is placement: `VICTORY_AFFINITY=free`.** On the merged build's "all on" set
  (section 6) it gives the same median as pinned and a better tail: p99 64.1 against 67.9 ms, over 50 ms 4.9 against
  7.6 %, hitches 17.5 against 29. On each of these the ranges of the two arms do not overlap. **Verdict: turn it on for
  that set.**
- **`VICTORY_THIN_TIERS` was built, then tried and dropped** (sections 4 and 6). Branch `tiers` 6065f2a is left
  unmerged. At level 10 it loses both pinned and unpinned: unpinned, the median is +7 ms and the line waits for twice as
  many lists. A translation thread at 10 sits under every ready title thread, so lists that are not yet wanted stop
  being translated ahead. Once wanted, they still have all their translation ahead of them. The early "pinned gain" came
  from a cold first arm.
- **A warning about the instrument**: the 0.18-processor sampler at priority 15 made this run 3.8 ms slower in median
  than I5's two unsampled runs with the same settings. Frame numbers come only from unsampled pairs.

## 1. Instruments and runs

- `tools\m1\runcpu.py` (no build): Q1's `runstate.py` (every game thread's scheduler state at 25 Hz from outside, at
  priority 15, raw QPC) plus, every 5th sample, each thread's kernel and user time and context switches, once per
  thread its Win32 start address (to tell the driver's and the system's threads from the title's), every 10 s each
  thread's affinity mask (to find the title's pools) and the game's modules. Reads only.
- `tools\m1\census.py <label> [--per-thread]`: the table in section 2. Window: scored start + 30 s to the last present
  - 10 s. Processor-ms a frame = kernel + user time over the window / frames in it. Output of this run:
  `tools\m1\census-m-sat-s-city.txt`.
- `tools\m1\queue-m.ps1` + `settings-m-sat-s-city.txt`: the run. Settings are bench-all-pic-on-s-city's set without
  the picture captures. `VICTORY_AB=20,VICTORY_NOOP_PHASE` is kept so the run waits for builds.
- **Runs used: 1 of 2.** `m-sat-s-city`: all-1, city, series-s, 600 s. Complete, exit 0, ERROR / THE BUG / left-out
  hook 0, 7,966 draws. Window 626 s, 15,891 frames: **median 37.4, mean 39.4, p99 76.2 ms; over 35 / 50 / 100 ms 58.6
  / 15.1 / 0.26 %**. Machine 14.95 of 16 busy (589 processor-ms a frame); the sampler 0.178 processors.
- Existing data also used:
  - Q1's `runstate-q-sched-s-city.npz` and its crit trace (line-2, LINE_FIRST off). They show what the threads do
    inside their running time (cycle-counted pieces and jobs).
  - Q1's pair `q-t-aff-off/on-s-city` (line-2).
  - I5's `all-t-on1/on2` and `all-t-off1/off2` (all-1, no sampler) for the frame.
- No all-1 run had a sampler or a thread meter before this one. all-1 has no meter of all threads:
  `VICTORY_METER_THREAD` only moves the frame meter's lines to a thread of their own. The all-t arms carry no thread
  meter.

## 2. The table (city, all-1, `m-sat-s-city`) [M]

Processor-ms a frame. Kernel is the part of it spent in the kernel. Running, ready and waiting are threads on average
(25 Hz states). A ready thread is runnable but not on a processor. Switches are context switches a frame.
Priority is the usual one while running. Frame mean 39.4 ms.

| group | threads | processor-ms a frame | of it kernel | running | ready | waiting | switches a frame | priority |
|---|---|---|---|---|---|---|---|---|
| **title: pool 0** (mask 0xff = logical 0-7) | 8 | **120.1** | 21.8 | 2.75 | **3.06** | 2.19 | 813 | 12 |
| **title: pool 1** (0x1f00 = 8-12; the recorders among them) | 10 | **78.8** | 1.3 | 1.90 | **2.22** | 5.88 | 258 | 10 |
| title: pool 3 (0x2000 = logical 13; ONE thread, its busiest) | 1 | 27.0 | 0.1 | 0.67 | 0.16 | 0.17 | 18 | 12 |
| title: pool 2 (0x3fff) | 11 | 14.7 | 3.6 | 0.34 | 1.37 | 9.29 | 155 | 11 |
| title: title-main | 1 | 1.0 | 0.4 | 0.02 | 0.12 | 0.86 | 27 | 12 |
| title: other threads (not narrowed; start in the title's image) | 26 | 3.3 | 0.3 | 0.08 | 0.72 | 25 | 73 | 9 |
| **title, all** | 57 | **~245** | 27.5 | **5.76** | **7.65** | | | |
| **ours: translation** `victory-list` | 6 | **202.5** | 19.9 | **5.28** | 0.04 | 0.69 | 85 | 15 |
| ours: submit `victory-submit` | 1 | 24.6 | 3.1 | 0.61 | 0.02 | 0.37 | 80 | 15 |
| ours: wide helpers `victory-wide` | 6 | 22.3 | 3.8 | 0.39 * | 0.08 | 5.53 | 131 | 15 |
| ours: DirectStorage workers `dstorage` | 16 | 7.8 | 1.3 | 0.18 | **0.44** | 15.38 | 58 | 10 |
| ours: view pool `victory-views` | 3 | 6.2 | 0.1 | 0.11 | 0.00 | 2.88 | 7 | 15 |
| ours: audio `victory XMA decoder` | 1 | 6.0 | 0.6 | 0.16 | **0.33** | 0.52 | 45 | 10 |
| ours: `victory-late-wait` (resets landed lists) | 1 | 5.7 | 0.5 | 0.15 | 0.19 | 0.66 | 44 | 10 |
| ours: relay | 1 | 4.1 | 0.4 | 0.10 | 0.01 | 0.89 | 17 | 15 |
| ours: aside (heap pass for a list's close) | 1 | 3.5 | 0.1 | 0.06 | 0.00 | 0.94 | 3 | 15 |
| ours: heap-sync | 1 | 0.9 | 0.4 | 0.02 | 0.01 | 0.97 | 22 | 15 |
| ours: uploads ahead, bury, texture pages | 4 | 1.2 | 0.3 | 0.02 | 0.18 | | 25 | 10 |
| ours: meter, card clock, log, present trace (diagnostics) | 4 | 0.5 | 0.3 | 0.01 | 0.19 | | 12 | 10 |
| ours: pipeline makers (12), land (3), under (5), records (5) | 25 | 0.1 | 0.0 | 0.00 | 0.02 | 25 | 6 | 8 / 15 |
| **ours, all** (with 5 idle others: main, known, caption, library-trim, pool-discard) | 75 | **285.4** | 30.6 | **7.10** | 1.51 | | | |
| NVIDIA driver's own threads (`nvwgf2umx.dll`) | 11 | 0.4 | 0.1 | 0.01 | 0.39 | 9.6 | 31 | 1 |
| system pool and other unnamed (ntdll 13, inputhost, crypt32, nvspcap64, 6 starting in victory.exe) | 22 | 0.1 | 0.0 | 0.00 | 0.12 | | 5 | 10 |
| **the game process** | 165 | **530.7** | | | | | | |
| outside the game (other programs, the sampler 0.18 = 7 ms) | | ~58 | | | | | | |

\* The wide helpers' sampled running share undercounts their short jobs; their thread times (22.3 ms) are the measure.

Notes [M]:
- The driver's real cost runs inside our threads' D3D12 calls, mostly in translation and submit. `processor-budget.md`
  put it at ~60-70 ms. It cannot be split from outside without stacks.
- The title's pinned groups are the starved ones: pool 0 has 8 logical processors, runs 2.75 and is ready 3.06; pool 1
  runs 1.90 and is ready 2.22.
- The title's pool 3 is one thread pinned alone to logical 13, at 27 ms a frame. It is ready 16 % of its time. [I] It
  is probably the title's main game thread: it has no list events in Q1's trace (as `28688` in q-sched: run 0.68,
  ready 0.16, priority 12).
- Ours are never short of a processor: ready 0.04 for translation and 0.02 for submit. The ones that wait for a
  processor are at priority 10: DirectStorage 0.44, audio 0.33, late-wait 0.19.

| title threads ready | share of samples | title running | ours running (translation) | pool 0 run / ready | pool 1 run / ready |
|---|---|---|---|---|---|
| 0-1 | 15.8 % | 2.60 | 5.72 (4.17) | 0.49 / 0.04 | 0.62 / 0.08 |
| 2-4 | 11.8 % | 5.73 | 6.64 (4.84) | 2.28 / 1.21 | 2.09 / 1.45 |
| 5-7 | 21.9 % | 6.53 | 7.07 (5.50) | 3.28 / 3.44 | 2.12 / 1.74 |
| **8-11** | **39.3 %** | 6.64 | 7.40 (**5.65**) | 3.48 / 4.16 | 2.36 / 2.86 |
| 12+ | 11.2 % | 5.12 | 8.73 (5.66) | 2.93 / 4.83 | 1.65 / 5.58 |

### 2.1 Inside our running time: useful work, spinning, woken for nothing

| group | useful work | spinning or busy-waiting | woken for nothing |
|---|---|---|---|
| translation (6) | [M line-2 trace] 775 of ~807 running ms a second per thread are inside translated pieces (96 %), 1,460 pieces a second each; [M all-1] 207 lists and ~440 pieces a frame | **none** [D]. Idle threads block on the `WORK` condvar (`list\thin.rs` 846). The only poll is the extras' 2 ms sleep, and it runs only with `VICTORY_THIN_EXTRA=0` (823-825, not set). | 85 switches a frame for ~440 pieces: none to speak of. **But only 16-19 of the ~207 lists a frame are ones the line waits for (LINE_FIRST's meter); the rest run at TIME_CRITICAL ahead of need.** |
| submit (1) | [M line-2] 590 cycle-ms a second in its jobs of ~600-620 running (~95 %) | none [D]. The waits on helpers are condvars. `spin()` only with `VICTORY_WIDE_SPIN` (default 0, `shadow.rs` 1738). The yield loop `steal_until` only with `VICTORY_REFRESH_TAIL=1` (1928-1953, not set). | 80 a frame |
| wide helpers (6) | [M line-2] 4,516 jobs a second, 732 cycle-ms a second in them = 0.73 processors, against 0.71 by thread times: ~all | none (condvar, `shadow.rs` 1813) | 4,098 switches a second for 4,516 jobs (~0.9 per job): [I] few or no empty wakes. `wide()` wakes one helper per job beyond the first (1883-1887). |
| relay (1) | [M line-2] 284 landings a second, 106 ms; card waits block on a fence event (184 a second, 429 ms a second asleep) | none. The 1 ms sleep only runs if `SetEventOnCompletion` fails (`host.rs` 4408). | 17 a frame |
| late-wait (1) | resets landed lists (`land()`) and wakes the queue thread | none (condvar + fence event, `host.rs` 4171-4224) | 44 a frame; not TIME_CRITICAL (not in `chainprio.rs` NAMES), ready 0.19 |
| views / land / under / records pools | caller-joined work (`land.rs` Pool::each) | none | `notify_all` per call (`land.rs` 290) wakes every helper, but they total 7 switches a frame: nothing to gain |
| pipeline makers (12) | 0.0 ms a frame after start-up (slow lane off, `VICTORY_PIPELINE_SLOW=0`) | none | 1 a frame |
| DirectStorage (16) | reads, inflates and unpacks the title's requests | none. Its 1 ms poll is only for a page list not yet filled (`dstorage.rs` 2005, rare). | 58 a frame. **16 workers = every logical processor: `VICTORY_DSTORAGE_WORKERS` unset falls to `logical` (555-558), although the comment above says physical (8) is "our tree's default"** |
| audio, XMA decoder (1) | decodes | **a 2 ms timed poll**: `park_timeout(2 ms)` in a loop (`audio.rs` 694-698), ~500 wake-ups a second | most of its 45 a frame |
| diagnostics threads | meter 0.3, card clock 0.1, log 0.1, present trace 0.0 | none | |

The title's own waste [M line-2]: its render thread's frame-end wait for GPU token N-1 polls with MWAITX (made a
`pause`) and `Sleep(0)`. It happens once a frame, 97 ms of wall a second. Inside it the thread is Running 48 %,
Ready 52 % and Waiting 0.3 % (1,206 samples), so ~2 processor-ms a frame. The title's pool 0 spends 21.8 ms a frame
in the kernel at 813 switches a frame: its job system sleeping and waking, passed to the host unchanged by our HLE.

## 3. What can go, ranked by our processor-ms a frame freed

| # | change | ours freed a frame | risk to the frame | needs the title's pinning lifted? |
|---|---|---|---|---|
| 1 | shared card memory (other lane) | **-17.5** (lead's figure) | that lane's | no |
| 2 | native binding (other lane) | **-8** (lead's figure) | the flecks (`binding-rewrite-design.md` 16.3) | no |
| 3 | `VICTORY_THIN_KEEP=1` (exists, default off, no build): per-list containers emptied in place | **-7.0 (2.6)** thread-ms measured in the prison (TH, 16.2 #2), frame -1.5 (0.7) ms over 18 pairs; city [E] -5 to -8 | picture not verified (TH's 4-cut run; bisect cancelled) | no |
| 4 | `VICTORY_HASH_WORDS=1` (exists): an 8-byte-a-round map hasher, and a per-thread memo | [E] **-4 to -6** | very low | no |
| 5 | `VICTORY_BUFFER_VIEW_CACHE=1` (exists, has a verify mode) | [E] -1 to -3 | needs its verify run | no |
| 6 | translation's kernel time | 19.9 a frame (10 % of translation; 85 switches a frame explain ~0.1) | unknown: measure first; the cause needs stacks (page faults or driver kernel calls) | - |
| 7 | `VICTORY_DSTORAGE_WORKERS=physical` (exists): 16 to 8 workers | [I] 0-2 (same work; fewer threads ready at priority 10, 0.44) | streaming speed. The code's author measured faster copy-back with 8 on an 8-core / 16-thread PC. | no |
| 8 | the audio decoder's 2 ms poll, woken only on enable / read | [I] <= 1 | audio underrun if a wake is missed | no |
| 9 | diagnostics build | meter threads 0.5 measured; per-call meters inside translation and submit **not measured** (all-1 is built with diagnostics; spans are gated off) | none; a meter-free build of all-1 and one pair would tell | no |
| 10 | spin and poll loops turned into waits | **0**: none is on by default | - | - |
| 11 | helper pools sized to the work (wide, makers, land / under / records) | **~0**: idle helpers block; wakes are about one per job; the makers are idle after start-up | - | - |
| 12 | fewer translation threads | **0** processor time (the work is the same; TH 16.2 #10). Six beat four by 3.7-6.5 ms of frame. | slows the frame | - |
| 13 | the title's token poll as a blocking wait (a hook on 0x144fb0a50) | ~2 of the title's own, not ours | low; a title hook | no |

**Priority and placement.** These free no processor-ms of ours. They hand processors to the title's ready threads,
which is the starvation the order names.

| # | change | what it moves | risk | pinning |
|---|---|---|---|---|
| P1 | `VICTORY_AFFINITY=free` (exists; Q1's lane) | the title's workers may use any free processor | [M] Q1's pair (line-2, sampled both): median 37.3 to 34.7, p99 88.5 to 74.7, over 50 ms 19.5 to 9.6 %, over 100 ms 0.58 to 0.27 %. Q1 owns the reading. | it IS the lift |
| P2 | **TIME_CRITICAL only where the line waits** (`VICTORY_THIN_TIERS`, section 4) | translation of lists the line is not yet waiting for (~190 of ~207 a frame) drops below the title's job workers. That is up to ~5 processors whenever 8+ title threads are ready (50 % of samples). | a list not yet wanted may finish later and become wanted. The raise must be at once (section 4). | helps either way. With the masks on, pools 0 and 1 get their own processors back; with them off, any. |
| P3 | which of ours keep TIME_CRITICAL | needed: submit, wide (submit waits for its jobs), relay (the title's reads wait for landings), views / land / under / records (callers wait), aside (a list's close waits), heap-sync (submit waits for the heaps' records), translation while wanted. **Not needed: translation of lists not yet wanted.** Already below: late-wait, DirectStorage, audio (10). | - | - |
| P4 | with the masks kept: our threads kept off logical 13 (CPU sets) | the title's single pinned thread (ready 16 %) | small; moot after P1 | only while pinned |

Why priority matters more than the processor-ms suggest [M]: `m-sat-s-city` has the same settings as I5's
`all-t-on1/on2` (no sampler), apart from the no-op A/B phase that `all-pic-on` also had. With the 0.18-processor
sampler at priority 15 beside it, its median was 37.5 against 33.6 / 33.7. Its over-50 ms share was 15.5 against 9.7 /
11.6 %. [I] About 7 processor-ms a frame taken at the top priority cost ~4 ms of frame. The cost lands on the
starved title's chain, not on spare processors.

## 4. The first change to build: `VICTORY_THIN_TIERS=<level>` (one switch, default off)

Q1's A.5 design (`late-and-freezes.md`), with three points made definite:
1. **Two levels.** With the switch on, `chainprio.rs` leaves `victory-list` out of its TIME_CRITICAL set; otherwise
   its pass every 64 frames would undo the levels. A translation thread sets its own priority when it takes a
   recording (`thin.rs` worker, ~837): TIME_CRITICAL if `recording.wanted`, else `<level>`. The level is 10 (the
   recorders' level, `THREAD_PRIORITY_NORMAL` in our above-normal process) or 9. It is set only on a change
   (thread-local last level).
2. **The raise is at once, not at the next piece.** Each worker keeps a real handle to itself in a static slot. The
   recording it runs carries the slot number while it runs. `want()` (`thin.rs` 356) raises the thread of every
   recording that is newly wanted and already being translated (`SetThreadPriority` from the wanting thread,
   ~1-2 us; 16-19 a frame). The put-back between pieces (558-574) stays as it is.
3. **A meter line every 5 s**: recordings taken at each level, raises, ms translated at the low level, and LINE_FIRST's
   "recordings the line waited for". Everything else of ours keeps its level (P3).

**How it is judged.** The pairs are city, all-1, with `VICTORY_AFFINITY` the same in both arms (the lead's choice
after Q1's pair).
- First an off/on pair with `runcpu.py` beside it and the crit trace (`VICTORY_CRIT_TRACE`, `VICTORY_CRIT_PIECES=250`),
  for:
  - (a) the title's pool 0 and pool 1 ready shares (`census.py`). The "title late" class per 1,000 frames
    (`tools\q1\lineattr_q1.py --dump-title`, then `joinstate.py`) must go down.
  - (b) the "translate" class per 1,000 frames and LINE_FIRST's waited-for recordings a frame must NOT go up.
  - (c) our groups' processor-ms within +-2 (the work is the same; translation's ready share will rise, which is
    intended).
- Then an unsampled, untraced off/on pair for the frame: median, p99, and the share over 35 / 50 / 100 ms (`stability.py`).
  It passes only if none of these is worse.
- No build needed before it: `VICTORY_THIN_KEEP=1;VICTORY_HASH_WORDS=1` as an off/on pair, on the same base, judged by
  translation's processor-ms and the same frame figures (TH's picture check of KEEP first).

## 5. Not verified

- One run, one scene. The table is from a sampled run. Its absolute frame times are ~4 ms slower in median than
  unsampled runs (section 3). Shares and processor-ms are what it is for.
- The split of running time into work and waste (2.1) comes from line-2's crit trace (`q-sched-s-city`), not all-1's.
  all-1's own run has switch counts only.
- The title's groups are named by their affinity masks, not by role. Pool 1 has 10 threads with the recorders' mask
  (Q1 names 5 recorders + its render thread). The title's submitting thread is not identified in this run (copystat's
  busiest "thread N submitted" is our `victory-submit`). Pool 3's thread as the game's main thread is an inference.
- The driver's cost inside our threads, translation's kernel time (19.9 ms a frame) and the diagnostics' per-call
  meters are not split.
- The THIN_KEEP / HASH_WORDS figures are TH's prison measurements and estimates, not city.
- P2 is not built, and its gain is an upper bound from the samples: up to the translation running while title threads
  are ready.
- The sampler's ~4 ms frame cost is one run against two I5 runs, not a pair.

## 6. `VICTORY_THIN_TIERS` built and timed; the affinity verdict (the lead's go-ahead, 2026-12-02 afternoon)

**Build** [D]:
- Branch `tiers` from `all` 7e08de1, worktree `candidate-5080-tiers`, commit 6065f2a, **not merged**.
- The diag build went through `safe-build.ps1` (`tools\m1\tiers-build.sh`) into `tiers-1\victory.exe` (sha256
  effe02e9...). There are no warnings in the touched files, and the `list::thin` + `chainprio` tests pass (5).
- The switch is `VICTORY_THIN_TIERS=<absolute priority>`, default off. It needs `VICTORY_LINE_FIRST=1`.
  - A translation thread gives itself TIME_CRITICAL for a recording the line waits for, and the given priority for
    any other.
  - `want()` raises a thread at once when the recording it is translating becomes wanted.
  - `chainprio` leaves `victory-list` alone while the switch is in force.
  - A 5-s meter line counts recordings taken below / at TIME_CRITICAL, raises and priority changes.
- In the runs: ~180 recordings a frame below, ~27 at TIME_CRITICAL, 4.5-5.3 raises, ~20 priority changes. The base
  priority read was 10 (our above-normal process).

**Runs.** No sampler and no trace. All are tiers-1 or all-1, city, series-s, 600 s, the "all on" set (`i5\t-on.set` =
bench-all-t-on1's), with `th\machine.ps1` beside. One window for all arms: 82..709 s after each arm's first present
(the latest scored start + 30 s, to the shortest arm's end), 627 s. Tool: `tools\m1\pairs.py`.
- None was flagged COLD START.
- Other processes' load is 0.23-0.28 processors in my arms. I5's `all-t-on1` has 0.35 and `all-t-on2` 0.73.
  `all-t-on2` is shown but not counted: it is 0.50 away from the free arms.
- `all-t3-tiers-off` was the first run of the new exe: 287 pipelines pending at play, drained +26 s, and a 1.07 s
  freeze cluster at 202-207 s. It is shown but not counted; its warm repeat is `all-t3-tiers-off2`.

| cell | arms | median | mean | p99 | over 35 % | over 50 % | over 100 % | hitches | steady % | translation ms a frame | line waited for (recordings a frame) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **pinned, tiers off** | `all-t3-tiers-off2`, `all-t-on1` | **33.5** (33.4-33.6) | 36.2 (35.7-36.7) | **67.9** (66.2-69.6) | 36.4 (31.7-41.1) | **7.6** (6.4-8.8) | **0.168** (0.148-0.187) | **29** (26-32) | 46.7 (39.8-53.5) | 185 (179-191) | 15.7 |
| (not counted) | `all-t-on2` | 33.6 | 37.1 | 72.8 | 40.7 | 10.6 | 0.195 | 33 | 40.2 | 190 | 14.8 |
| (not counted, cold) | `all-t3-tiers-off` | 35.3 | 38.8 | 74.8 | 50.8 | 14.2 | 0.291 | 47 | 23.6 | 221 | 17.0 |
| pinned, tiers 10 | `all-t3-tiers-on` | 33.8 | 38.1 | 69.0 | 45.6 | 8.1 | 0.310 | 51 | 45.1 | 206 | **31.7** |
| free, tiers 10 | `all-t3-free-on` | **40.5** | 40.6 | 72.9 | **68.4** | 9.0 | 0.362 | 56 | 22.2 | **252** | **32.1** |
| **free, tiers off** | `all-t3-free-off`, `all-t3-free-off2` | **33.5** (33.5-33.5) | 35.7 (35.5-35.8) | **64.1** (63.4-64.7) | 32.3 (30.5-34.1) | **4.9** (4.8-5.0) | **0.100** (0.097-0.102) | **17.5** (17-18) | 53.3 (52.0-54.6) | 179 (177-182) | **3.9** |

Each value is the mean of the arms; the range is in brackets.

**Verdict on `VICTORY_AFFINITY=free` for the "all on" set [M]:**
- The median is equal (33.5 / 33.5), and the over-35 ms share is a little better (32.3 against 36.4; the ranges
  overlap).
- The tail is clearly better, with no overlap between the arms' ranges:
  - p99 -3.8 ms;
  - over 50 ms 4.9 against 7.6 %;
  - over 100 ms 0.100 against 0.168 %;
  - hitches 17.5 against 29.
- The line waits for 3.9 recordings a frame instead of 15.7: unpinned, the title's own work leaves translation room to
  stay ahead.
- Nothing is worse in the frame. **Turn it on for that set.**
- Not measured here: the ready share of our priority-10 threads (audio decoder, late-wait, DirectStorage) in the free
  arms. A sampler beside a free arm would not cost the frame nothing: ours costs ~4 ms of median (section 3), so it was
  skipped.
  - Q1's sampled line-2 pair (`late-and-freezes.md` A.6) saw the audio decoder's ready share go 0.32 → 0.51 and
    late-wait's 0.24 → 0.51 under free.
  - There is no audio warning in any of these logs, but the audio code has no info-level starvation meter, and nobody
    listened.

**Why level 10 fails once the title is unpinned [M + I]:**
- The title's threads run at 12 (pool 0), 11 (pool 2, title-main) and 10 (pool 1, the recorders).
- At 10, the translation of a list the line does not yet wait for sits under every ready title thread. Unpinned, those
  threads can take any processor, and they are ready most of the time (section 2: 8 or more title threads ready in half
  the samples).
- So translation no longer runs ahead. The line then waits for 32 recordings a frame instead of 3-4. Each is raised
  only when wanted, with its whole translation (~0.9 ms a list on average) still ahead of it.
- Translation's wall time grows to 252 ms a frame (preempted), against 177-182 for the same work.
- The median rises 7 ms: the frame moves from waiting for the title to waiting for translation.
- Pinned, the same happens in part: 31.7 recordings waited for against ~15, and more hitches (51 against 29).
- [I] Most lists the line "does not yet wait for" are needed within the same frame, so translating them ahead is
  useful work. S1's 60-69 % "not needed yet" is a moment's state, not slack.
- A higher level (11) would sit under pool 0 only. It is not tried: unpinning already gives the title its processors,
  and the free-off cell leaves no translate waits to win back.

**Not verified:**
- Two counted arms a cell for the off cells and one for each tiers cell; one scene.
- The pinned cell mixes tiers-1 with the switch unset (`off2`) and all-1 (`all-t-on1`). The code paths are the same
  when off [D]: a `OnceLock` read per take.
- The audio and priority-10 effect of free is from Q1's line-2 pair, not this build.
