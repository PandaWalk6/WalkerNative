# Processor budget: where the ~530-575 processor-ms a frame go, and how much of it spins (2026-11-30, overnight)

Investigator: processor-budget agent. Tree `candidate-5080-cpubudget\source`, branch `cpu-budget` (from `main` 18a2ddf
+ the pool-meter commits of `job-pools` cherry-picked; my commits 7447553 meters, dfea4c2 pipeline hold; not pushed).
Exes `cpubudget-1\` (meters) and `cpubudget-2\` (+ hold), diag profile. `cargo check --release` passes.
Runs: `bench-cpu-prison-a` (prison, Series S, 220 s), `bench-cpu-mandy-a` (open world, Series S, 300 s,
`VICTORY_AB=30,VICTORY_PIPELINE_SLOW_HOLD`). Both: stage 1 (`ledger-implementation-notes.md` section 32, told check off)
+ `VICTORY_CRIT_METER=1;VICTORY_POOL_METER=1;VICTORY_THREAD_METER=1;VICTORY_JOB_METER=1;VICTORY_SYNC_METER=1`.
**No frame-time conclusion is drawn here** (shared slot; the machine was 14.5-16.0 of 16 processors busy).

## 0. Answer

- **The budget adds up**: the sum over every thread (cycle counts) is 534.2 processor-ms a frame in the prison
  (48.6 ms frames, 5,340 draws; `GetProcessTimes` 529.4) and 574.3 in the open world (49.0 ms, 6,413 draws; 570.7).
  **Title ~200 ms, ours 335-375 ms, the NVIDIA driver's own threads 0.4-0.5 ms.** The driver's real cost (~60-70 ms)
  runs inside our threads' D3D12 calls.
- **Spinning or polling is small: ~5-11 processor-ms a frame (1-2 %).** Almost all of it is one title poll: the
  render thread's frame-end wait for GPU token N-1 (MONITORX/MWAITX + `Sleep(0)`, 2,500 laps a frame in the prison
  and 8,000 in the open world; 3-5 and ~7-10 ms). The title's job workers never spin. Idle workers block on an event
  at once, and no job ever asked to be polled (0 requeues). Our HLE passes every title wait, sleep and lock to the
  host unchanged. No thread of ours spins by default. Everything idle blocks.
- **Not spinning, but optional:** two pipeline makers compile known-slow pipelines ahead of any draw for the whole
  session: 16.7 (prison) and 27.6 (open world) ms a frame, ~50 while their queue has work.
- **The rest is work** (THIN 172-198, job workers 130-137, wide helpers 53-57, submit 40, other title threads
  45-62). It includes **~61-83 ms of kernel time**: THIN 13.5-21.7, title pool 0 18.3-18.6, wide 8.8-10.1, submit
  5.8-8.6. That kernel time comes from fine-grained sleep/wake (pool 0: 900-940 switches a frame) and faults.
- **Give-backs, ranked:** (1) hold the speculative slow pipeline compiles: 17-28 ms a frame, built and measured
  (27.6 -> 0.2); (2) make the render thread's token poll a blocking wait: ~3-10 ms; (3) the known THIN work cuts of
  `thin-profile.md`: 25-37 thread-ms, on the serial stage itself. Nothing is to be had from the title's worker idle
  path or the driver's threads.

## 1. Instruments (my tree; diagnostics feature only; all off unless asked for)

- `VICTORY_THREAD_METER=1` (`crates\victory-gpu\src\threadmeter.rs`, called beside `poolmeter::line` in
  `queue.rs` `behind_line`). It runs every `VICTORY_THREAD_METER_EVERY` (10) frame-rate lines and covers every thread
  of the process:
  - processor time (`QueryThreadCycleTime`, at the 3,395 cycles/us rate the meters measure);
  - kernel/user time and context switches (`NtQuerySystemInformation(SystemProcessInformation)`);
  - base priority;
  - name (`GetThreadDescription`) and start (`ThreadQuerySetWin32StartAddress`, as `module+rva`).

  Groups: the title's job pools (handles in the pool objects), named threads by name, the rest by start address.
  Threads that end are counted until their last cycle (handles kept). Lines: window total vs `GetProcessTimes`, one
  per group, the 48 busiest threads. Cost: one ~7 ms system query every 10 s on the thread that logs the frame line.
  Tool: `fault-sites\tools\budget.py <label> [--ab-bit 0 --ab on|off] [--threads]`, which averages the gameplay
  windows (>= 3,000 draws, <= 90 ms frames) and keeps only windows inside one A/B phase.
- `VICTORY_JOB_METER=1` (`crates\victory-hle\src\jobmeter.rs`). Six call-site hooks in the worker loop 0x14221c1f0:
  - the three pops (0x14221c25c, 0x14221c38a, 0x14221c3a0);
  - the requeue of a job that returned "not done" (0x14221c34a);
  - the idle sleep (0x14221c3bd);
  - the wake request (0x14221c36b).

  Per worker it counts jobs finished and their pop-to-pop wall time, polls, empty pops, sleeps and time asleep, and
  wakes. It also keeps the top job functions. A dependant handed straight to the same worker (0x14221c331, no pop) is
  counted with the job before it.
- `VICTORY_SYNC_METER=1` (`crates\victory-hle\src\modules\synchmeter.rs`, registered only with the switch). The
  title's synch imports bind to counting pass-through wrappers:
  - `Sleep` by milliseconds;
  - `WaitForSingleObject[Ex]` and `WaitForMultipleObjects` by timeout, with the time waited and timeouts;
  - `SetEvent`, `ReleaseSemaphore` and `ResetEvent`;
  - `EnterCriticalSection` and `AcquireSRWLockExclusive`, with contention found by a try first;
  - the spin counts of `InitializeCriticalSectionAndSpinCount`.

  Callers come from `RtlCaptureStackBackTrace`. That makes each counted `Sleep(0)` dearer: it inflates the render
  thread's row by ~2 ms in the prison.

## 2. The budget

### 2.1 Prison (`budget.py cpu-prison-a`; 20 windows; 48.6 ms, 5,340 draws; machine 15.93 busy)

| row | threads | ms a frame | share | kernel ms | switches a frame | ms a run | priority |
|---|---|---|---|---|---|---|---|
| THIN `victory-list-*` | 6 | **172.1** | 32.2 % | 13.5 | 94 | 1.84 | 15 |
| title job pool 0 (cores 0-3) | 8 | **92.8** | 17.4 % | **18.3** | 937 | 0.10 | 12 |
| wide helpers `victory-wide-*` | 6 | **57.1** | 10.7 % | 8.8 | 322 | 0.18 | 15 |
| title, other threads (start `title+0x2215ea0`: render thread 8.0, a prio-11 thread 10.2, 5 at prio 10 ~6.5 each) | 34 | 44.8 | 8.4 % | 5.0 | 422 | 0.11 | 9-12 |
| `victory-submit` | 1 | 39.8 | 7.4 % | 5.8 | 60 | 0.66 | 15 |
| title job pool 1 (logical 8-12) | 5 | 35.6 | 6.7 % | 1.1 | 176 | 0.20 | 12 |
| pipeline makers `victory-pipelines-*` | 12 | **16.7** | 3.1 % | 1.5 | 116 | 0.14 | 8 |
| title job pool 3 (logical 13) | 1 | 14.7 | 2.8 % | 0.1 | 25 | 0.60 | 12 (asked 15, held) |
| `victory-land-*` | 3 | 13.9 | 2.6 % | 1.0 | 36 | 0.39 | 15 |
| `victory-relay` | 1 | 10.6 | 2.0 % | 1.2 | 35 | 0.31 | 15 |
| Bink2Scarlett.dll threads (video) | 6 | 9.7 | 1.8 % | 2.1 | 70 | 0.14 | 9-12 |
| `victory-late-wait` | 1 | 7.3 | 1.4 % | 0.5 | 61 | 0.12 | 10 |
| `victory-views-*` | 3 | 5.7 | 1.1 % | 1.1 | 8 | 0.74 | 15 |
| `dstorage *` (our DirectStorage) | 16 | 4.0 | 0.8 % | 0.9 | 33 | 0.12 | 10 |
| `victory-aside` | 1 | 3.3 | 0.6 % | 0.1 | 4 | 0.87 | 15 |
| `victory-under-*`, `-heap-sync`, `-bury` | 7 | 3.3 | 0.6 % | 1.1 | 73 | 0.05 | 10-15 |
| `title-main` | 1 | 1.0 | 0.2 % | 0.4 | 28 | 0.04 | 12 |
| `victory XMA decoder` | 1 | 0.6 | 0.1 % | 0.1 | 26 | 0.03 | 10 |
| **NVIDIA driver's threads** (`nvwgf2umx.dll+0xfd2cfc`) | 10 | **0.4** | 0.1 % | 0.1 | 25 | 0.02 | 1, 10 |
| rest (log, card clock, texture pages, uploads ahead, threadpool, 19 quiet groups) | ~40 | 0.7 | 0.1 % | | | | |
| **sum = process** | 147 | **534.2** | 100 % | ~61 | ~2,600 | | |

### 2.2 Open world (`budget.py cpu-mandy-a --ab-bit 0 --ab off`: hold-off phases; 11 windows; 49.0 ms, 6,413 draws; machine 14.62)

| row | threads | ms a frame | kernel | switches a frame | priority |
|---|---|---|---|---|---|
| THIN | 6 | **198.3** | 21.7 | 128 | 15 |
| title job pool 0 | 8 | 82.1 | 18.6 | 904 | 12 |
| title, other threads (render thread 20372: 21.7 ms, 116 switches) | 34 | 62.4 | 8.2 | 515 | 9-12 |
| wide helpers | 6 | 52.8 | 10.1 | 319 | 15 |
| `victory-submit` | 1 | 40.8 | 8.6 | 59 | 15 |
| title job pool 1 | 5 | 30.9 | 1.1 | 183 | 12 |
| pipeline makers | 12 | **27.6** | 3.7 | 155 | 8 |
| title job pool 3 | 1 | 23.4 | 0.2 | 33 | 12 |
| `victory-relay` | 1 | 11.4 | 2.6 | 42 | 15 |
| `dstorage *` | 16 | 9.4 | 1.8 | 64 | 10 |
| `victory-late-wait` | 1 | 7.9 | 1.7 | 102 | 10 |
| `victory-land-*` | 3 | 7.2 | 1.7 | 24 | 15 |
| `victory XMA decoder` | 1 | 5.5 | 1.5 | 53 | 10 |
| `victory-views-*` | 3 | 5.4 | 0.2 | 8 | 15 |
| `victory-aside`, `-under`, `-heap-sync`, `-bury` | 8 | 6.5 | 1.2 | 80 | 10-15 |
| `title-main`, pool 2 | 2 | 1.2 | 0.4 | 29 | 9-12 |
| NVIDIA driver's threads | 10 | **0.5** | 0.2 | 46 | 1, 10 |
| rest | ~45 | 1.2 | | | |
| **sum = process** | 147 | **574.3** | ~83 | | |

By owner (prison / open world): **title 199 / 200** (job workers 143 / 137, other title threads 45 / 62, Bink 10 / -,
main 1 / 1). **Ours 335 / 374**: THIN 172 / 198, wide 57 / 53, submit 40 / 41, pipelines 17 / 28, the rest 49 / 54.
**Driver threads 0.4 / 0.5.**

Where the driver runs instead. In the r4 stack sample (`crit\r4.prof.txt`):

| thread | ours | NVIDIA | other |
|---|---|---|---|
| THIN | 58 % | 34 % | D3D12 runtime 7 % |
| submit | 41 % | 19 % | ntdll/kernelbase 24 % |
| late-wait | | 61 % (list resets) | |

That is ~60-70 processor-ms a frame of driver code on our threads. Our code on the title's threads: 10.8 % of
in-job samples are in `victory.exe` (open world, `cpubudget\mandy-a.prof.json`). That is ~15 ms of the workers'
time, mostly list-call recording.

## 3. Spinning and polling

### 3.1 The title's job workers (Ghidra: `ghidra\out\0x14221c1f0.c`, batches `bcpu1`/`bcpu2`; job meter)

- **Idle = block.** Each worker owns an auto-reset event (`CreateEventA(0, FALSE, FALSE, 0)`, 0x1419ecd00, record
  +0x18) and an awake flag (+0x10). With nothing to pop, the worker:
  1. clears the flag;
  2. pops once more;
  3. calls `WaitForSingleObject(event, INFINITE)` at 0x14221c3bd (thunk 0x1401784d0, the host's kernel32).

  There is no pause loop, no Sleep(0), no timed wait, and no spin before sleeping.
- **Wakes are coalesced by the title.** 0x144da4200 -> 0x144da4240 wants `ceil(pending/16)` workers awake, counts
  the awake flags and `SetEvent`s the rest. Overflow goes to the pool at +0x28.
- **Polls: none.** A job that returns false would be requeued one level lower (0x144da41a0 at 0x14221c34a) and popped
  again. That is the only place the loop could busy-wait, and the meter counts **0 polls in every window** of both
  runs.
- **Measured per frame (prison / open world):**
  - pool 0: 4,669 / 4,856 jobs (~26 / 20 us pop-to-pop), 1,425 / 1,507 empty pops, 637 / 655 sleeps;
  - asleep 263 / 292 ms summed over 8 workers (68 / 74 %);
  - pool 1: 81 % / 84 % asleep; pool 3: 55 % / 36 %.
  - The r4 sample agrees: 86 % of worker wall time at the idle wait 0x14221c3c2, 13.8 % in jobs, 0.2 % in the loop
    and queue code.
  - The cost of the granularity is kernel time (pool 0: 18.3 of 92.8 ms), not spinning.
- Top job functions (rva, jobs a frame, ms): 0x2570310 2,478-2,630 / 40-46; 0x4eaa040 922-952 / 32-35;
  0x256fa70 451-461 / 25-28. These are generic parallel-for and task wrappers (`bcpu4`).

### 3.2 The title's waits and sleeps (sync meter)

| what | calls a frame (prison / open world) | wall in it | caller |
|---|---|---|---|
| `Sleep(0)` | 1,900-4,750 / **~8,000** | 10-14 / 9.5 ms | **0x144fb0c27 only**: the GPU-token wait 0x144fb0ad0 |
| `Sleep(1)` | 8 / 10 | 18 ms | 0x141e951bb (0x141e95040) |
| waits with a 1-2 ms timeout | 26 / 31 (22 / 30 time out) | 48-50 ms | 0x14222511f (0x142224f50): one thread looks every ~2 ms |
| waits INFINITE | 920 / 959 | | job events, other events |
| SetEvent / ReleaseSemaphore | 865 / 889, 46 / 72 | | |
| EnterCriticalSection | 40 / 0, never contended; SRW import unused | | |

**The one title poll that matters is the render thread's frame-end wait.** The stack is the same in both runs:
`NtDelayExecution` <- SleepEx <- 0x144fb0c27 <- 0x144fb0ac4 (0x144fb0a90) <- **0x1424747af, the frame throttle
0x142474740** <- frame end 0x1424848c5. The thread starts under the render entry 0x1423cefb0.

0x144fb0ad0 (`bcpu3`) waits for token N-1, the GPU's finish of the previous frame, which our layer signals. While it
waits it loops:
1. `MONITORX` on the token;
2. re-check;
3. `MWAITX` (ecx 2: timed);
4. re-check;
5. 0x144fb0e90 -> `Sleep(0)`;
6. backoff step 0x14010a0c0.

MONITORX/MWAITX run natively on Zen 3: `crash.rs:146`'s emulation is never entered, and samples do land in that title
loop.

| | prison (tid 23016) | open world (tid 20372) |
|---|---|---|
| render thread on a processor | 8.0 ms a frame | 21.7 ms a frame (0.32 processors sampled) |
| its samples in the throttle | 59 % | 43 % |
| poll cost | ~3-5 ms a frame | ~7-10 ms a frame |

The other title waits cost a wake each: under 0.5 ms a frame together.

### 3.3 Our HLE

The title's synch imports pass through to the host untouched:
- imports (`tools\imports.py`): Sleep, WaitForSingleObject[Ex], WaitForMultipleObjects, events, semaphores,
  critical sections incl. spin-count init, SRW exclusive;
- no SwitchToThread, WaitOnAddress or yield import exists;
- victory-hle registers no export of those names (`registry::lookup`), and the shared API sets go to the host
  (`victory-hle\src\lib.rs:106-118`).

So the title's `Sleep(0)` is the host's `Sleep(0)`: nothing of ours makes it return early or spin. Deviations:
- `SetThreadPriority` maps IDLE..LOWEST to BELOW_NORMAL (`modules\kernel.rs:418`);
- affinity goes through `modules\affinity.rs`;
- AMD-only instructions are emulated only on a fault (`victory-loader\src\crash.rs:146`), which is cold here.

HLE threads of ours that poll:
- the XMA decoder `park_timeout(2 ms)` (`modules\audio.rs:697`; 0.6 / 5.5 ms a frame, most of it decoding);
- DirectStorage 1 ms retry sleeps (`modules\dstorage.rs:1862`, only while a page list is unknown);
- GameInput polling (`gameinput.rs:822`).

XTaskQueue waits on a condition variable (`xasync.rs:142`).

### 3.4 Our own threads: no default-on spin

| site | idle behaviour | default |
|---|---|---|
| THIN `list\thin.rs:560` | condvar `WORK.wait` (extras with `VICTORY_THIN_EXTRA` off: 2 ms sleep loop, `thin.rs:542`) | block |
| wide `shadow.rs:1781-1788` | `spin()` (`shadow.rs:1713`) then condvar | `VICTORY_WIDE_SPIN` **0** = no spin |
| wide caller `shadow.rs:1887` `steal_until` | 256 x 16 pauses then `yield_now` loop | `VICTORY_REFRESH_TAIL` **off** |
| submit serve `queue\behind.rs:313` | `wait_timeout(1 ms)` only at a CPU-written wait | <= 1,000 wakes/s at such items |
| late-wait `host.rs:4055`, relay `host.rs:4214` | `SetEventOnCompletion` + INFINITE wait; relay `sleep(1 ms)` only after a failed wait | block |
| land/under/views/records `land.rs:256/304` | condvars | block |
| pipeline makers `pipeline\make.rs:606` | condvar; but see 3.5 | block |
| `watch.rs:3797` `change_over` | spins <= 2 ms during a write-watch mapping change | rare with the port on |
| card awake `host\awake.rs` | | `VICTORY_CARD_AWAKE=0` |

Wakes for nothing: wide helpers are woken one per job (`shadow.rs:1853`). One that finds the queue drained sleeps
again. Upper bound 322 switches x ~8 us = **<= 2.6 ms a frame** (not counted).

### 3.5 Speculative work: the pipeline makers

The make queue shows `pipelines pending 246-1,200 ... slow 470-1,160, workers busy 2 of 12, made in the last 20
frames: 5-20`. "Slow" pipelines are title pipelines used in this or the last run (`library::wanted_early`) and known
to take long (`library::slow`). `slow_limit` lets 2 workers make them ahead of any draw. In the bench the slow queue
lasts most of the session (in the open world it emptied after ~3 min), so two threads compile in `nvgpucomp64.dll`
the whole time. That is the leaf of 20 of the 24 busy pipeline-thread samples in the prison profile.

Their priority (8) keeps them off processors our chain wants, but not off the SMT sibling of a processor THIN or the
submit thread runs on, nor out of the shared L3. The play path runs `victory warm --used` before each run and the
bench does not, so the play share may be smaller (not measured).

### 3.6 The NVIDIA driver

Its own 10 threads use 0.4-0.5 ms a frame: there is nothing to pin or park. Its cost is in our calls:
- THIN: SetPipelineState 10.7, Dispatch 7.0, ExecuteIndirect 4.8 thread-ms (`thin-profile.md`);
- submit: Close 1.9, Reset 1.5, ExecuteCommandLists 1.1 ms (`critical-thread-investigation.md` 3.6);
- late-wait: list resets;
- pipeline compiles on the makers.

## 4. What can be given back, ranked by processor-ms a frame

| # | change | processor-ms a frame | to whom | risk | how to verify |
|---|---|---|---|---|---|
| 1 | **Hold the speculative slow pipeline compiles** in gameplay (`VICTORY_PIPELINE_SLOW_HOLD=1`, built; or run them only while frames have slack or during loading; or prewarm the bench as the play path does) | **17-28 avg, ~50 while the slow queue has work** (measured 27.6 -> 0.2, section 5) | SMT siblings and L3 of THIN/submit; the title's prio 9-10 threads | a draw that first needs a held pipeline waits up to `VICTORY_PIPELINE_WAIT_MS` (500) or is dropped: a first-use hitch or a missing draw | thread meter row; `draws and dispatches dropped ... for want of a host pipeline` per phase; pipeline wait ms; hitch count; frame-time A/B on a quiet machine |
| 2 | **Render thread's frame-end token poll -> blocking wait**: hook the `call 0x144fb0e90` at 0x144fb0c22 (or 0x144fb0a90) to wait on an event our layer sets when it writes a title token, with a 1 ms timeout as a net | **~3-10** (2,500-8,000 `Sleep(0)` a frame) | the cores the render thread shares | a missed wake costs <= 1 ms at the title's frame end (the title runs a frame ahead); must cover every token writer | sync meter `Sleep(0)` -> ~0; render thread's row -5 ms; token-to-wake latency counter |
| 3 | **THIN's own work** (`thin-profile.md`): per-list allocation churn -15..-22, buffer-view cache -10..-15, hashing -9..-12 thread-ms; resource pooling ~7-8 of THIN's 13.5-21.7 kernel ms | **25-45** | THIN itself (a serial stage) | listed there (picture: views must stay exact) | thread meter THIN row; THIN wall per draw |
| 4 | Title job wake/sleep churn (pool 0: 900+ switches, 18 ms kernel a frame) | uncertain | | fewer wakes (the `+0xf >> 4` divisor in 0x144da4200) add job latency; spin-before-sleep adds processor time | job meter sleeps/wakes; pool kernel ms |
| 5 | XMA decoder: event-driven instead of a 2 ms pump | <= 1 (most of its 0.6-5.5 ms is decoding) | | audio underruns | XMA row; audio |
| 6 | Wide helpers: wake min(jobs-1, k) or not past the caller's drain | <= 2.6 (upper bound) | submit's helpers | the submit thread's join waits get longer | wide row and switches; submit join ms |
| - | Pin or park the driver's threads | 0 (0.5 ms total) | | | |

## 5. Implemented: `VICTORY_PIPELINE_SLOW_HOLD` (commit dfea4c2, default off, A/B-able)

`crates\victory-gpu\src\pipeline\make.rs` `slow_held()` / `next()`. While held, `pop` gets a slow limit of 0: no
known-slow pipeline is started for nobody. A draw's request still goes to the requested queue and is made by any
worker. Idle workers re-check every 250 ms only when the switch is live through `VICTORY_AB`; otherwise behaviour is
unchanged.

Meter result in `bench-cpu-mandy-a` (`VICTORY_AB=30`, bit 0 = hold):

| phases | pipeline makers' processor-ms a frame | windows |
|---|---|---|
| off | **27.6** (whole windows inside a phase: 79, 52, 50, 51, 11 while the queue had work; 0 once it emptied, ~06:35:46) | 11 |
| on | **0.2** (0.03-0.20 in every whole window) | 9 |

The process total moved only 574.3 -> 569.6: the on phases had more draws (6,798 vs 6,413), and THIN took more
(198 -> 207). So the freed processor time did not show up as an idle processor. Whether it shortens the frame needs
the frame-time A/B on a quiet machine, and a hitch check: a held slow pipeline is made at first use.

## 6. Not known

- The kernel time split (page faults vs switches vs our VirtualProtect/write-watch calls) without ETW.
- Whether the held slow pipelines are needed later in a session, and how often a first use then waits or drops.
- The mechanism of the +21 ms of `worker-pool-experiments.md` p1: no thread of ours spins by default, so it is not
  a spin of ours.
- Series X; the play path with its pre-warm; frame time of anything here.
- Our meters' own cost: the job meter's six hooks cost ~100 ns each per job; the sync meter's stack capture per
  `Sleep(0)` inflates the render thread.
- A first prison sampler run with 48 threads every round stalled the game for one window (dropped). Use prof.py's
  defaults.

## 7. Files

- Code: `crates\victory-gpu\src\threadmeter.rs`, `crates\victory-hle\src\jobmeter.rs`,
  `crates\victory-hle\src\modules\synchmeter.rs`, `crates\victory-gpu\src\pipeline\make.rs`.
- Tools: `fault-sites\tools\budget.py`; scratchpad helpers `workerleaf.py`, `jobleaf.py`, `whohas.py`,
  `nearexp.py`, `censusbudget.py`.
- Ghidra batches `bcpu1`-`bcpu4`.
- Data: `fault-sites\cpubudget\` (prison-a / mandy-a `.prof.json`).

## 8. `VICTORY_TITLE_PRIORITY_MAX` (PR1, 2026-12-04): the title's thread priorities capped at NORMAL. No gain

Idea from Darner (`DARNER_TITLE_PRIORITY_MAX=0`, their claim -4 ms frame / -5 ms p99 on Series S); our own code, branch
`tprio` 008d2bc (from chainscan), build `tprio-1`, `crates\victory-hle\src\modules\titleprio.rs`. The title's
`SetThreadPriority` requests above the level are held at it; follows `VICTORY_AB` (at a flip each capped thread is
set again from its asked priority; off = as before, incl. CHAIN_PRIORITY=2's hold at HIGHEST). Audio threads are
kept: a thread that calls the audio hardware HLE (AcpHal queues, XApu, XDsp) 100 times is audio. A 5 s line counts
the title's threads by asked priority. Unset: unchanged.

What the title asks (all through its thread-create function, image+0x1ad10c9, except one 0 request): 15 (TIME_CRITICAL)
7 threads, 2 of them audio by hardware calls; 2 (HIGHEST) 14; 1 three; 0 eleven; -1 eight; -2 seven; -15 six. So
the cap at 0 held 22 threads (5 x 15, 14 x 2, 3 x 1); the two audio threads (asked 15) kept theirs.

Run `pr-tprio1-x-city` (route, Series X city, 600 s, all-on base + `VICTORY_TITLE_PRIORITY_MAX=0;VICTORY_AB=10,
VICTORY_TITLE_PRIORITY_MAX;VICTORY_CRIT_METER=1`; cold start: pipelines pending until +57 s, so read from 100 s;
28 adjacent phase pairs, se over pairs):

| | off | cap on | on - off |
|---|---|---|---|
| frame median ms | 41.2 | 42.3 | +2.5 (se 1.5) |
| mean ms | 48.1 | 48.4 | +1.3 (se 1.4) |
| p99 ms | 149.0 | 147.7 | -17.9 (se 12.4) (phase p99s) |
| frames > 100 ms | 4.13 % | 4.48 % | +0.9 pp (se 1.0) |
| submitting thread on a processor (crit meter) | 83.3 % (se 0.7) | 85.9 % (se 0.5) | +2.6 pp |
| submitting jobs wall / on a processor, ms a frame | 30.5 / 25.3 | 28.2 / 24.2 | |
| title threads' processor time (those that set a priority) | 258 ms a frame | 243 | -15 |

Same from 180 s. Verdict: the mechanism moves (the submitting thread waits less for a processor, the title runs a
little less) but the frame does not get faster: median and mean slightly worse, all within ~1.7 se. Not worth a
second run; switch stays off. No audio warnings in the log; sound was NOT checked by ear.
