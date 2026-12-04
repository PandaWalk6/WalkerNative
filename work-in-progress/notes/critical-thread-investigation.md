# Critical-thread investigation: what the frame really waits for, and how to get it to 33.3 ms (2026-11-29)

Investigator: critical-thread agent. Own tree `candidate-5080-crit\source` (target `target\crit`), exe
`candidate-5080-crit\victory.exe`. Written as I go; sections marked (in progress) are not final.

## 0. Answer (final numbers of the full-stack runs in 8.1)

1. **What the frame really waits for.** Not one thread. Two serial walls that sit within 0-2 ms of each other in
   the bench's scenes - the submit thread's loop (jobs 40-46 ms in S, 51-62 in X; 31-47 ms of it on a processor,
   10-15 ms waiting inside jobs) and the four translating threads (THIN, 85-101 % inside translation, 78-82 % of
   that on a processor) - plus, in Series X, the card (34-37 ms busy). Underneath both walls: processors. The
   title's 15 job workers (13 HIGHEST, 1 TIME_CRITICAL, any processor) outrank all of our threads (10; the submit
   thread 11), preempt THIN, and make every woken helper wait ~65 us for a processor (wide helpers: as long ready
   as running). The machine is ~12 of 16 logical processors busy in gameplay, not "9 of 16".
2. **Why earlier fixes did not transfer.** Savings on one wall are capped by the other wall 0-2 ms behind it
   (JOIN_PARTS moved the submit wall down onto THIN's; round 24 then saved submit work while THIN was the wall;
   round 22's THIN fixes did not shorten THIN's wall per list call at all, 4.03 vs 3.90 us). What did transfer
   (mimalloc, joining, five submit switches) removed contention or fixed per-submission costs on both walls. And
   `VICTORY_CHAIN_PRIORITY`, recorded as "tried, no gain", never ran: its call sits behind the async present path's
   early return (fixed).
3. **Measured on the frame (same-run A/B, median frame ms at like draws):** our chain above the title + 6
   translating threads: -3.2 (prison S, clean, 15/16 pairs), -2.3..-5.7 (prison X, clean), -6.5 (open world S);
   the told-writes port on top of that: -3.4 (se 0.85, open world S, clean - parity in every earlier A/B), -2.9
   (prison X); round 23's five submit switches on top: -2.4 (se 2.1). Zero: kick threshold, core isolation,
   MMCSS, helper spinning.

Scope note (owner, via the coordinator, 2026-11-29): lowering the game's graphics/detail settings (lodScale,
cull threshold, presets, settings.xml, ApplySettings hooks, "fewer draws through the game's own settings") is
EXCLUDED at the owner's request; nothing of it is prototyped, run or ranked here. Game-side levers kept in scope
(picture identical): the 32-pending-lists kick threshold, what blocks joining, the job system's priorities and
affinity, the constant-block alignment literal, and the frame-end wait on GPU frame N-2.

## 1. Re-reading the existing logs: who is saturated (no new run)

`abphase.py` on runs made for other purposes (20 s phases; `worked` = the submit thread inside the line's jobs;
`thin_ms` = THIN's meter "list calls translated ... in N ms (all threads)", i.e. wall time inside chunk
translation, summed over the 4 threads):

| run (save) | draws | frame ms | submit worked | THIN in translation / (4 x frame) |
|---|---|---|---|---|
| mandy-r24-split-ab (open world, port on) | 5,178 | 51.7 | 44.3 | 199.0 / 206.8 = 0.96 |
| | 5,691 | 48.9 | 39.5 | 193.5 / 195.6 = 0.99 |
| | 9,258 | 62.8 | 39.9 | 250.8 / 251.2 = 1.00 |
| | 11,223 | 68.2 | 39.9 | 271.2 / 272.8 = 0.99 |
| mandy-r22-thin-none (open world, port off) | 5,358 | 46.6 | 36.0 | 180.6 / 186.4 = 0.97 |
| | 11,091 | 64.9 | 31.2 | 257.4 / 259.6 = 0.99 |
| mandy-r22-thin-all (THIN fixes on) | 9,191 | 63.2 | 35.7 | 248.7 / 252.8 = 0.98 |
| | 11,159 | 67.1 | 33.6 | 264.3 / 268.4 = 0.98 |
| copyprof-r3joinab (prison, JOIN on) | 5,238 | 43.4 | 37.8 | 170.3 / 173.6 = 0.98 |
| | 6,205 | 49.1 | 38.9 | 193.6 / 196.4 = 0.99 |
| copyprof-r3joinab (prison, JOIN off) | 5,234 | 44.7 | 42.5 | 157.6 / 178.8 = 0.88 |

Readings:
- With parts joined (the default), THIN is busy-in-translation 96-100 % in every phase; the frame's slope per draw
  (3.2-3.8 ms per 1,000 draws) is THIN's slope (thin-ms per draw / 4). The submit thread works ~35-45 ms whatever
  the draws, and at high draws it works LESS (it waits for THIN output: frame - worked grows from 6 to 28 ms).
- With parts not joined the submit thread is the limiter (JOIN off: 42.5 worked, THIN 88 %). Joining took the
  submit thread below THIN, so the frame now sits on THIN's wall. That is why the next submit-side savings
  (round 24) showed nothing: the submit thread is no longer the wall in most phases.
- THIN fixes (round 22) cut THIN CPU work but left THIN's in-translation thread-ms per draw unchanged
  (9.2k draws: 248.7 with fixes vs 242.7 without). So THIN's wall time is not its CPU work either: inside
  translation it waits or is not run. That is what section 2 measures.

## 2. New instruments (built in my tree)

- `VICTORY_CRIT_METER=1` (`crit.rs`): per frame, the submit thread's job wall time vs its own on-processor time
  (`QueryThreadCycleTime`), its whole loop and idle time; THIN chunks' wall vs on-processor time.
- `tools\schedstate.py`: an outside census of every game thread's scheduler state (Running / Ready / Waiting with the
  kernel's wait reason) and context switches, from `NtQuerySystemInformation(SystemProcessInformation)`, no
  elevation; ~80-150 samples a second (the call costs ~7 ms on this system). Tells (a)+(b) running, (c) ready,
  (d)/(e) waiting by reason (WrAlertByThreadId = SRW lock / condition variable / WaitOnAddress, UserRequest = an
  event or handle, Executive = a wait inside a kernel call, PageIn/WrPageIn = hard faults, WrPushLock = address-space
  lock), and when the submit thread is Ready how many threads run system-wide and whose.
- Scheduling prototypes, all A/B-able by name: `VICTORY_CRIT_PRIO` (ours at TIME_CRITICAL, title held at HIGHEST),
  `VICTORY_CRIT_MMCSS` (submit + THIN in the MMCSS "Games" class), `VICTORY_CRIT_ISO` + `VICTORY_CRIT_ISO_MODE`
  (iso1: submit alone on a physical core; iso5: submit and each THIN thread a core of their own, everyone else cores
  0-2; iso5s: as iso5, the rest also on the THIN cores' second processors).

A first look at another engineer's run (config unknown, 6 s): the title runs threads at priority 15 (TIME_CRITICAL)
and 12 (HIGHEST) in our ABOVE_NORMAL process; ours are 10, the submit thread 11. So title threads outrank all of ours.

## 3. Runs (in progress)

| run | save / profile | settings on top of the shipping set | purpose | result |
|---|---|---|---|---|
| crit-r1-prison-s | prison / S | CRIT_METER, AB=20 CRIT_PRIO + CRIT_ISO (iso5), census 200 s | census + scheduling A/B | census + meter good; **the PRIO/ISO switches never applied** (see 3.1) |
| crit-r2-mandy-s | open world / S | CRIT_METER, THIN_THREADS=6 BASE=4, AB=20 CRIT_PRIO + THIN_EXTRA, census 300 s | THIN capacity (4 vs 6) x priority | **6 THIN -6.5 ms (se 2.2), PRIO -4.1 (se 2.1), both -6.5** (3.3) |
| crit-r4-prison-x | prison / X | CRIT_METER, THIN_THREADS=6 BASE=4; AB=20 CRIT_PACK (= CRIT_PRIO + THIN_EXTRA) + CRIT_RENDER; census; stacks 60 s | the package on the owner's profile | **PACK -3.7 ms (se 2.5)**; RENDER found no thread (no-op, a free noise control: -0.3) (3.6) |
| crit-r5-prison-s | prison / S | CRIT_METER, THIN 6 (BASE 4); AB=20 CHAIN_PRIORITY (=2, the release form) + THIN_EXTRA; census | the package on indoor S, release code path | **CHAIN_PRIORITY=2 -2.8 (se 2.5), 6 THIN -3.7 (se 2.5), both -6.5**; release path applies (3.7) |
| crit-r6-mandy-s-port | open world / S | CHAIN_PRIORITY=2 + 6 THIN throughout; AB=20 NATIVE_UPLOADS + CRIT_MMCSS; census | does the port pay once the title is the next wall? MMCSS on top | **port -3.36 ms (se 0.85)**; MMCSS -0.4 (se 0.9) = 0 (3.8). First clean run |
| crit-r8-prison-x-pack | prison / X | THIN 6 (BASE 4); AB=20 CRIT_PACK (PRIO + THIN_EXTRA); no census | clean confirmation of the package on the owner's profile | **paired like-for-like -5.7 ms (sd 1.8, 5/5 faster)**; all 15 pairs draw-corrected -2.3 (median -3.3, 11/15); regression -3.6 (se 3.9: the replay's late scenes are not linear in draws) |
| crit-r10-prison-s-pack | prison / S | as r8, Series S | clean confirmation, indoor S | **paired draw-corrected -3.2 ms (sd 3.2, 15/16 faster); like-for-like -3.3 (sd 1.8, 8/8)**; regression -4.7 (se 3.0) |
| crit-r12-prison-s-full | prison / S | as r11 | full first stage, indoor S | **-6.4 ms (se 2.0); paired -5.4 (14/15); like-for-like -5.9 (sd 1.2, 7/7)**: 47.3 @ 4.4k -> 40.9 @ 4.5k |
| crit-r14-mandy-x-thin8 | open world / X | full stack on for the whole run (port, PRIO, round 23's five); THIN 8 vs 6 (AB THIN_EXTRA) | does THIN scale further where it is the wall? | **no: +1.0 (se 1.5)**, paired +0.6; with 8 the submit thread's idle falls 14.6 -> 3.1 ms and it becomes the wall (jobs 61 ms, 49 on a processor). 6 is the right count |
| crit-r13-prison-x-full | prison / X | as r11 | full first stage, indoor X | **-6.4 ms (se 3.1); paired -5.8 (14/15)**: 58.8 @ 4.7k -> 52.3 @ 4.5k |
| crit-r11-mandy-x-full | open world / X | ONE bit (`VICTORY_NATIVE_UPLOADS`, the package follows it via `VICTORY_CRIT_PACK_BIT`): port + PRIO + 6 THIN + round 23's five, against the shipping candidate | the whole first stage of the plan on the owner's profile | **-10.7 ms (se 2.2); paired draw-corrected -11.4 (15/16 faster); like-for-like -12.8 (sd 2.2, 10/10)**: 70.4 ms @ 8.3k draws -> 61.6 @ 8.8k |
| crit-r9-prison-x-port | prison / X | CHAIN_PRIORITY=2 + 6 THIN; AB=20 NATIVE_UPLOADS; no census | the port on top of the package, Series X | **port -3.6 (se 3.4); paired draw-corrected -2.9 (median -3.3, 10/16 faster)**; like-for-like -2.3 (5/8). My own rebuild overlapped its first ~3 phases |
| crit-r7-prison-x-r23 | prison / X | CHAIN_PRIORITY=2 + 6 THIN throughout; AB=20 CRIT_PACK (= round 23's five submit switches) + WIDE_SPIN=100 | the submit wall's per-submission costs and helper wake-ups | r23 five **-2.4 (se 2.1)**, WIDE_SPIN -1.1 (se 2.1); both small; sd 4.6 (Series X prison scenes swing) |
| crit-r3-prison-x | prison / X | CRIT_METER, CRIT_PRIO=1, THIN_THREADS=6 throughout; AB=20 CRIT_KICK (0x80) + CRIT_ISO (iso1), census | fewer submissions x submit thread alone on a core | KICK -1.0 (se 2.0) = 0; ISO1 +2.2 (se 2.0) = 0 or worse (3.4) |

### 3.1 A bug that voids an earlier "tried, no gain": `VICTORY_CHAIN_PRIORITY` never took effect

`chainprio::frame()` (and my first hook beside it) sits at the end of `queue.rs`'s present, but with
`VICTORY_ASYNC_SUBMIT=1` (always on in the bench) the present returns early (`behind::present(...); frame_ends();
return S_OK;`), so it was never called: no "the chain's threads' priority" line in any log that set it
(r21/r22 runs used it as a "no-effect switch" for exactly that reason, unknowingly). The memory note "tried, no
gain: CHAIN_PRIORITY" measured nothing. Fixed in my tree: `frame_ends()` now calls `crit::frame()` and, on the
async path, `chainprio::frame()`.

### 3.2 Run 1 (prison, Series S): the frame's anatomy with the new meters

Per phase (baseline phases, bits 0; `tools\critab.py crit-r1-prison-s --sched ..\crit
1.sched.npz`):

| draws | frame | submit jobs wall / on CPU (off) | submit idle in line | THIN in translation wall / on CPU (off), thread-ms | THIN wall / (4 x frame) |
|---|---|---|---|---|---|
| 4,735 | 44.2 | 40.4 / 29.9 (10.5) | 2.4 | 175.5 / 137.5 (38) | 0.93 |
| 4,483 | 46.5 | 43.3 / 32.0 (11.3) | 3.1 | 178.8 / 141.7 (37) | 0.96 |
| 6,375 | 55.0 | 42.3 / 32.3 (10.0) | 10.5 | 221.2 / 181.1 (40) | 1.01 |

Census (whole 200 s, 79 samples a second, threads' worth; baseline phases):

| group | running | ready (runnable, no CPU) | waiting | context switches/s |
|---|---|---|---|---|
| victory-submit | 0.68 | 0.02 | 0.30 (WrAlertByThreadId 28 % = locks, condvars, idle in line; Executive 1 %) | 2,336 |
| THIN x4 | 2.92 | 0.31 (last reason WrDispatchInt 5 % = preempted) | 0.77 (WrAlertByThreadId 12.5 %, Executive 3.8 % = kernel waits in resource creation) | 6,805 |
| wide x6 | 0.55 | **0.55** (woken, not yet run: WrAlertByThreadId 8 %) | 4.89 | 8,266 |
| title x76 | 3.31 | **1.76** | 89.1 (UserRequest 73 %, WrAlertByThreadId 13 %, Sleep 5 %) | 31,539 |
| relay | 0.18 | 0.10 | 0.72 | 1,372 |

Title thread priorities in our ABOVE_NORMAL process: 1, 9, 10, 11, 12 (HIGHEST) and **15 (TIME_CRITICAL)**, e.g. the
title's main thread; ours are 10 and the submit thread 11.

Readings:
- **Two walls within 0-2 ms of each other at 4-5k draws, THIN alone above ~5.5k.** At 4.7k draws the submit
  thread's loop (jobs 40.4 + serve 3 + idle 2.4) and THIN (93 %) both fill the 44 ms frame. At 6.4k THIN is
  101 % and the submit thread idles 10.5 ms waiting for its output. A saving on one wall alone moves the frame by
  at most the gap to the other: 0-2 ms in the 4-5k draw scenes the bench mostly scores, ~0 on the submit side above
  5.5k. That is the discrepancy (section 4).
- **THIN is mostly on a processor (78-82 % of its translation time), so THIN is CPU work**, 29 us of processor
  time per draw over 4 threads; 18-22 % is off a processor: ~16 thread-ms ready (preempted, WrDispatchInt), ~20
  waiting on locks/condvars, ~8 in kernel waits.
- **The submit thread is on a processor 74 % of its job time** (32 of 42 ms); its 10 ms off inside jobs are
  waits (joins on the wide workers, locks), not preemption (ready only 2 %).
- **Wake-ups are slow for everything at normal priority**: the wide workers spend as long ready-but-not-running
  as running (0.55/0.55: ~65 us per wake at 8,266 wakes/s), the title's threads 1.76 threads' worth ready. This is
  the "waiting for the last helper jobs" of the copy anatomy: a woken helper waits ~65 us for a processor.

### 3.3 Run 2 (open world, Series S): THIN capacity and priority are real levers now

`VICTORY_AB=20,VICTORY_CRIT_PRIO,VICTORY_THIN_EXTRA` with `VICTORY_THIN_THREADS=6;VICTORY_THIN_BASE=4` (bit0 = our
threads at TIME_CRITICAL and the title's held at HIGHEST; bit1 = 6 translating threads instead of 4). The replay's
scenes swing 4k-11k draws, so the fit is over the 20 phases with 4,000-9,500 draws, median frame ms:

`median = 37.8 + 2.72/kdraw - 4.09 (se 2.08) PRIO - 6.51 (se 2.22) THIN6 + 4.08 (se 3.0) PRIO x THIN6`, sd 3.3, n 20.

| bits | phases | median | draws | submit jobs wall / CPU | submit idle in line | THIN wall / CPU (thread-ms) | census THIN ready | wide ready |
|---|---|---|---|---|---|---|---|---|
| 0 (4 THIN, normal prio) | 6 | 57.9 | 7,184 | 40.4 / 30.6 | 16.7 | 235.6 / 194.7 | 0.17 | 0.15 |
| 1 (PRIO) | 6 | 53.4 | 6,976 | 39.1 / 30.6 | 13.7 | 219.2 / 198.1 | **0.02** | 0.05 |
| 2 (6 THIN) | 6 | 56.6 | 7,977 | 53.8 / 38.2 | 24.7 | 359.8 / 230.6 | 0.25 | 0.32 |
| 3 (both) | 6 | 47.3 | 5,875 | 44.9 / 33.5 | **1.7** | 220.1 / 192.4 | 0.02 | 0.06 |

Like-for-like phases at 5.5-5.9k draws: 50.3 (0), 49.5 (PRIO), 48.1 (6 THIN), 46.5 (both); at 4.1-4.3k: 45.2 (0)
vs 42.1 (both).

Readings:
- **THIN is a wall on the open world, and adding translating threads helps now** (the old "4 vs 6: no gain" was
  measured when the submit thread was the only wall). With 6 threads and priority, the submit thread stops
  waiting for THIN (idle in line 16.7 -> 1.7 ms) and becomes the wall again.
- **Priority removes THIN's preemption** (ready 0.17 -> 0.02 threads' worth) and the wide helpers' wake-up wait
  (0.15 -> 0.05). The title's threads pay (ready 0.73 -> 2.1): they have the slack (they wait at presents).
- **Cost of more THIN threads on the submit thread: its job CPU rises 30.6 -> 33.5 ms** (shared cores, the same
  effect as `native-uploads-budget.md` R4). So the next wall is the submit thread's own work, inflated by sharing.
- Combined gain on the frame at like draws: about -3.5 to -6.5 ms (open world, Series S). Not additive: once THIN
  is relieved the submit thread holds the frame.
- The census's "idle processors" count (System Idle threads in state Running) is not meaningful (idle threads keep
  that state); excluded. Threads running system-wide outside the idle process: 12.0 on average (incl. the sampler).

### 3.7 Run 5 (prison, Series S): the release form of priority, and 6 THIN

`VICTORY_CHAIN_PRIORITY=2` (release-capable code in `chainprio.rs`, now also called on the async present path) with
`VICTORY_AB=20,VICTORY_CHAIN_PRIORITY,VICTORY_THIN_EXTRA`. 17 phases >= 2,500 draws (`tools\critfit.py`):
`median = 47.9 + 1.67/kdraw - 2.82 (se 2.50) PRIO - 3.72 (se 2.52) THIN6`, sd 5.1 (interaction -1.4, se 5.3).

| bits | phases | median | draws | submit jobs wall / CPU | idle in line | THIN wall / CPU | card idle | census THIN / wide ready | title ready |
|---|---|---|---|---|---|---|---|---|---|
| 0 | 5 | 50.3 | 4,362 | 46.3 / 32.1 | 3.0 | 178.7 / 141.4 | 28.2 | 0.19 / 0.21 | 0.97 |
| PRIO | 4 | 49.2 | 4,628 | 45.1 / 33.3 | 4.0 | 175.3 / 159.6 | 24.8 | 0.02 / 0.05 | 2.87 |
| 6 THIN | 4 | 47.4 | 4,416 | 45.6 / 31.5 | 0.0 | 196.7 / 147.3 | 23.7 | 0.15 / 0.20 | 0.81 |
| both | 4 | **42.9** | 4,180 | 40.8 / 31.2 | 0.8 | 161.1 / 146.2 | 19.5 | 0.02 / 0.06 | 3.32 |

Note on noise: runs 1-5 (until ~11:45) shared the machine with other engineers' builds; from run 6 on the slot and
the machine are reserved for this investigation. The conclusions that carry weight (the package) are repeated
cleanly in the confirmation runs (section 3.9).

### 3.8 Run 6 (open world, Series S, clean machine): the port pays now

Base for the whole run: `VICTORY_CHAIN_PRIORITY=2` + 6 translating threads. `VICTORY_AB=20,VICTORY_NATIVE_UPLOADS,
VICTORY_CRIT_MMCSS`. 25 phases at 3.5-9.5k draws: `median = 41.9 + 1.97/kdraw - 3.36 (se 0.85) PORT - 0.39 (se 0.86)
MMCSS`, **sd 2.1** (the machine to myself: half the noise of runs 1-5).

| bits | phases | median | draws | submit jobs wall / CPU | THIN wall / CPU | card idle | title running / ready |
|---|---|---|---|---|---|---|---|
| 0 | 7 | 53.9 | 7,947 | 49.6 / 38.0 | 269.6 / 238.4 | 26.5 | 3.42 / 2.93 |
| PORT | 6 | 50.5 | 7,718 | 48.5 / 41.6 | 260.2 / 228.0 | 23.4 | 3.03 / 2.76 |
| MMCSS | 7 | 55.3 | 8,536 | 51.5 / 38.8 | 297.2 / 254.3 | 30.5 | 3.29 / 3.00 |
| both | 7 | 51.3 | 8,502 | 48.6 / 41.6 | 272.7 / 241.2 | 23.3 | 3.06 / 2.83 |

Readings:
- **`VICTORY_NATIVE_UPLOADS` (the told-writes port), parity in every earlier A/B, now gives -3.4 ms (4 se).** The
  submit thread's own CPU even rises with it (38 -> 41.6 ms: the told bookkeeping), but its waits fall and the
  title, now the next wall, spends 0.4 processor less (guards and faults gone). That is the port's purpose
  ("the enabling layer") finally showing in frame time - once our chain outranks the title. Picture: not
  captured in this run (the runner drops captures); the umbrella was picture-clean on this save in mandy-r21-all-ab.
- MMCSS on top of TIME_CRITICAL priority adds nothing.

## 4. Why the earlier fixes did not shorten the frame (the discrepancy, explained)

1. **There are two walls, not one, and they sit within 0-2 ms of each other in the bench's typical scenes.**
   The frame is the later of (a) the submit thread's loop (jobs + serve + idle; jobs = 40-45 ms of which 30-33 on
   a processor) and (b) THIN's wall (4 threads x 93-101 % in translation; 78-82 % of it on a processor). At 4-5k
   draws they coincide; above ~5.5k THIN is 5-15 ms later and the submit thread idles waiting for its output.
   Joining (`JOIN_PARTS`) paid in full because, then, the submit thread was the only wall (THIN 88 %); it brought
   the submit wall down to the THIN wall. After it, a saving on either wall alone is capped by the gap to the
   other: 0-2 ms. Round 24 (clean counts, refresh tail) saved submit work in phases where THIN was the wall: 0.
2. **"ms on the thread" from stack samples is not "ms of the wall".** The submit thread spends 25-30 % of its
   wall waiting (wide joins, locks, heap sync, idle in line), and the stages measured as "preparing" include those
   waits. Removing CPU work that overlaps a wait (e.g. work done while the last wide job runs) shortens nothing.
3. **Contention transfers, work mostly does not.** The changes that did pay (mimalloc -3.1, JOIN -4.5, five
   switches -1, and now priority -4 and 6 THIN threads -6.5) all remove contention or per-submission serial
   steps that hit BOTH walls (the process-heap lock was taken by THIN and the submit thread; joining removes fixed
   costs on the submit thread while THIN was below; priority stops the title's 13 HIGHEST + 1 TIME_CRITICAL job
   workers from preempting THIN and the wide helpers). Pure CPU savings on one wall (THIN fixes of round 22,
   round 24) do not.
4. **The round-22 THIN fixes did not even shorten THIN.** THIN's wall time per list call was 4.03 us with the
   fixes and 3.90 us without (`bench-mandy-r22-thin-all/-none`, 346/350 one-second lines at >= 4k draws). So they
   removed little of THIN's wall (their meters measured micro-costs, not THIN's wall). Not re-measured with the new
   on-processor meter (would cost a start-time pair).
5. **One earlier "no gain" measured nothing:** `VICTORY_CHAIN_PRIORITY` never applied on the async path (3.1).

## 5. Options, judged (without self-censorship; measured where marked M, else estimated E)

The frame needs BOTH walls down: THIN (translation of the title's ~45-60k list calls a frame on our threads) and
the submit thread's loop. Gains on the frame below are at like draws.

| # | option | mechanism | evidence | frame gain | effort | picture risk |
|---|---|---|---|---|---|---|
| 1 | **Priority for our chain, title job workers held at HIGHEST** (`VICTORY_CRIT_PRIO`) | the title's 13 HIGHEST + 1 TIME_CRITICAL job workers run on every processor and preempt THIN (priority 10) and the wide helpers; ours at TIME_CRITICAL stop that | M run 2: THIN ready 0.17 -> 0.02, wide 0.15 -> 0.05; frame -4.1 (se 2.1) with 4 THIN | **-3..-4 alone; not additive with #2 once THIN is relieved** | done (switch) | none (title threads keep their relative order below ours; audio not checked) |
| 2 | **6 translating threads instead of 4** (`VICTORY_THIN_THREADS=6`) | THIN is 96-101 % in translation; more threads now pay (they did not when the submit thread was the only wall) | M run 2: -6.5 (se 2.2) alone; with #1 -6.5 total | **-4..-6.5** | env only | none |
| 3 | title kick threshold 0x20 -> 0x80 (`VICTORY_CRIT_KICK`) | fewer title submissions | M run 3: only 1.6 of 28.6 title submissions go, host submissions unchanged (JOIN_PARTS already joins them) | **0** (-1.0, se 2.0) | done | none |
| 4 | submit thread alone on a physical core (`VICTORY_CRIT_ISO=iso1`); iso5 (submit + each THIN a core) | SMT sharing inflates the submit thread's CPU | M run 3 (iso1): +2.2 (se 2.0); run 1 iso5 never applied | **0 or worse**: the machine has no spare core to give | done | none |
| 5 | title's render + submitting threads raised (`VICTORY_CRIT_RENDER`) | under PRIO they are the lowest busy threads (render thread made at BELOW_NORMAL) | run 4 | (run 4) | done | none |
| 6 | run preparation on the GAME's threads while they wait at Present | the title's threads have 17-37 ms of slack a frame, but that slack is time, not free processors: the machine is ~12/16 busy, and under PRIO the title's slack falls to 4-12 ms | census 3.5 | **E: ~0 by itself** (it moves work between threads on saturated cores; only the serial order matters, and the order is per submission) | large | medium |
| 7 | N parallel preparers with a hazard rule (built-on-port A1/A2) | preparation of submission N+1 overlaps N; the serial chain shrinks to the hazards | design study; the wall is the submit thread in Series X (jobs 55 ms of 58) | **E: -5..-8 ms Series X, less in S** (THIN and the title catch up within ~5 ms) | large (2-3 weeks) | medium (hazards) |
| 8 | two submit lanes / second D3D12 queue / second device | the serial work is CPU-side preparation, not the queue; the card is idle 22-30 ms in S | SUBMIT_HEADS meter: queue-parallel dispatch bounds at ~2.7 ms; D3D12 refuses mixed list types (foxhound plan) | **E: <=1-2 ms** | large | medium |
| 9 | join more / answer fences early | joins already take all threshold kicks (run 3); the rest are fence/readback/present kicks | rea-game-levers B.3 | **E: ~0-1 ms** | medium | high (fences early = wrong reads) |
| 10 | in-place constants: constant-block alignment literal 16 -> 256 (0x144d9f532, 0x144d9f225, 0x144eecb65, 0x144eeccd2) + bind CBV at the pool's GPU address | removes the per-draw fills (submit 3.3 ms + meter 1.4) and THIN's per-draw CB slots (~13.5 thread-ms) | rea C.3; foxhound PORT_CONSTANTS: submit -4 ms but their card went to 98 % (ours idles 22-30 ms in S, ~22 in X) | **E: -2..-4 S; X limited by the card** | medium (1 week) | medium (pool pressure; reading past a block) |
| 11 | game memory on the card in place (wc arena in BAR) | removes refresh/askings over the arena | wc-inplace-notes: blocked by CPU reads (4.7 MiB/frame stay) | E: -3..-5 submit when unblocked | large (another engineer) | high |
| 12 | decouple presentation (present the last finished frame on a timer) | display pacing only | n/a | **0 rendered frames** - it would show 30 Hz with repeated frames; not "30 fps rendered" | small | none |
| 13 | fewer draws through the game's settings | | | excluded at the owner's request | | |

### 3.4 Run 3 (prison, Series X, PRIO + 6 THIN throughout): the submit thread is the wall; kick threshold and core isolation do nothing

| bits | phases | median | draws | submit jobs wall / CPU | idle in line | THIN % of 4 threads | title subs / joined a frame | card idle (of the frame) |
|---|---|---|---|---|---|---|---|---|
| 0 | 5 | 58.9 | 5,319 | 56.1 / 41.5 | 1.9 | 0.86 | 28.6 / 12.5 | 22.3 |
| 1 (KICK 0x80) | 3 | 55.7 | 5,524 | 54.5 / 39.3 | 1.7 | 0.93 | 27.0 / 10.7 | 19.6 |
| 2 (ISO1) | 3 | 64.8 | 6,313 | 61.3 / 42.7 | 2.0 | 0.93 | 28.5 / 12.4 | 24.9 |
| 3 (both) | 5 | 57.8 | 5,075 | 54.6 / 39.4 | 1.8 | 0.92 | 26.2 / 10.4 | 22.8 |

Fit (16 phases >= 2,500 draws): `median = 55.2 + 2.06/kdraw - 1.03 (se 2.03) KICK + 2.18 (se 1.95) ISO1`, sd 3.7.

Readings:
- **Series X: the submit thread is the wall** (jobs 54-61 ms of a 56-65 ms frame, idle in line 2 ms; THIN with 6
  threads has slack). Its jobs are 14-15 ms OFF a processor (wall 56 vs CPU 41.5): waits, not preemption (census:
  ready 2-4 %). Series X does ~10 ms more submit CPU than Series S at like draws (bigger targets and copies).
- **The card is busy ~34-37 ms of the Series X frame** (frame minus "nothing of ours queued"). That alone is above
  33.3 ms: in the Series X profile the GPU is a third wall right behind the CPU walls.
- **Kick threshold: no effect.** Raising 0x20 -> 0x80 removed only 1.6 of 28.6 title submissions a frame, and the
  host submissions stayed ~16 because `JOIN_PARTS` already joined exactly those threshold kicks (joined 12.5 ->
  10.7). Dead end while JOIN_PARTS=8 is on.
- **Submit thread alone on a core (iso1): no gain**, possibly a loss (the title, already short of processors under
  PRIO, loses a core).
- **Under PRIO the title's slack shrinks**: the title waited at presents only 4-12 ms a frame (vs 17-37 ms
  normally), with 2.9-3.7 title threads' worth ready and not running. The title is becoming the next wall.

### 3.5 The machine is not half idle: total processor time

From the census's per-thread cycle counts (`QueryThreadCycleTime`, exact) over 200-300 s of gameplay:

| run | process, logical CPUs busy | title threads | THIN | submit | wide | our other threads | of it kernel |
|---|---|---|---|---|---|---|---|
| r1 (prison S, 4 THIN) | 9.9 | 4.3 | 2.9 | 0.66 | 0.71 | 1.33 | 1.6 |
| r2 (open world S, 4/6 THIN) | 10.7 | 4.4 | 3.7 | 0.66 | 0.86 | 1.12 | 2.0 |
| r3 (prison X, 6 THIN, PRIO) | 10.4 | 4.2 | 2.9 | 0.72 | 1.15 | 1.47 | 1.7 |

Plus the system, SignalRgb, audio and the desktop (~1.2 CPUs) and my sampler (~1): the machine runs **~12 of 16
logical processors busy during gameplay** (measured from the processors' idle time with another engineer's game:
13.0-14.4 busy, that process alone 11.1). With 8 physical cores, 12 busy logical processors means every core is
busy and about half run two threads at once, where SMT gives ~1.2-1.3x, not 2x. The "9 of 16" figure was the
process's GetThreadTimes in older builds. **A frame today costs ~500-530 processor-ms** (10.5 CPUs x 48-50 ms).
At 33.3 ms that is ~15-16 busy logical processors at today's per-thread speed, which this CPU cannot supply.
So 33.3 ms needs, besides breaking the serial walls, about a third less processor time per frame.

### 3.6 Run 4 (prison, Series X): the package against the candidate on the owner's profile

`VICTORY_AB=20,VICTORY_CRIT_PACK,VICTORY_CRIT_RENDER` (PACK = PRIO + the two extra translating threads; RENDER
looked for the title's render/submit threads by their entry address but found none - the HLE starts title threads
through its own trampoline - so its bit is a no-op and doubles as a noise control).

Fit over 22 phases >= 2,500 draws: `median = 60.0 + 1.75/kdraw - 3.68 (se 2.53) PACK - 0.31 (se 2.48) RENDER(no-op)`, sd 5.7.

| bits | phases | median | draws | submit jobs wall / CPU | idle in line | title waits at presents | card idle |
|---|---|---|---|---|---|---|---|
| 0 | 5 | 63.4 | 5,472 | 56.9 / 40.6 | 6.1 | 17.5-35.7 | 30.9 |
| PACK (1, 3) | 12 | 53.7 / 54.8 | 4,485 / 4,074 | 51.5 / 38.7 | 1.7 | 4.0-12.3 | 20.9-24.0 |

Stacks of the submit thread (60 s, prof.py + analyze.py with the exact PDB; mixed phases, 43 ms frames in that
window): on a processor 32.7 ms a frame: ours 14.5, ntdll/kernelbase 8.2 (of it `NtGetWriteWatch` 4.2), NVIDIA
6.6 (Close 1.9, Reset 1.5, ExecuteCommandLists 1.1, CopyBufferRegion 0.6, barriers 0.5), copies 4.1, D3D12 1.1.
Waiting 8.1 ms: joining the wide helpers 4.0 (refresh_front 2.2, flush_all/texture refresh 1.4, copy_all 0.3),
heap-sync drop 1.0, `Asking::hold` 0.4, idle/serve 0.7, journal rwlock 0.4, guards 0.3. Our hot inclusive:
refresh_front 8.1, `watch::ask_once` 4.7 (kernel_written 4.2), `host::read` 4.3, copy_mapped 3.9.

## 6. What the frame is really waiting for (summary of sections 1-3)

Per frame, in the bench scenes (4-7k draws), on this 8-core / 16-thread CPU:
- **Processor time, first of all.** The process keeps ~10-10.7 logical processors busy (title threads ~4.3, THIN
  2.9-3.7, our other threads ~2.5-3.3), the rest of the machine ~1-1.5 more: ~12 of 16, i.e. all 8 cores and
  about half of them running two threads. Our threads at priority 10 (THIN, wide) are preempted by the title's 13
  HIGHEST + 1 TIME_CRITICAL job workers that may run on every processor; woken helpers wait ~65 us for a
  processor (wide: as long ready as running).
- **Then whichever serial wall is later**: the submit thread's loop (Series S ~44-48 ms, Series X ~55-60 ms: 38-43
  ms on a processor, 10-15 ms waits inside jobs - 4 ms joining the wide helpers, 1 ms heap sync, the rest locks
  and the write watch) or THIN's 4 threads (open world, >5.5k draws). The card (Series S ~22-28 ms, Series X ~34-37
  ms busy a frame) is not the wall in S, and is right at 33 ms in X.
- **Not**: page faults (the process takes ~10-17k soft faults a second, ~0.5-1 per ms; kernel time 1.6-2.0 CPUs over
  all threads, mostly the title's), not the GPU in S, not Present, not the title's own N-2 frame wait (the title
  waits at OUR present: it is a frame ahead of us).
- Chain of waits to the root: title thread at Present -> waits for the submit thread to send the previous present
  -> the submit thread waits for (a) THIN's translation of the lists it must send (open world) and (b) its wide
  helpers' last refresh jobs, which wait for a processor -> processors are taken by title job workers at HIGHEST
  and by THIN; THIN itself is preempted by the same job workers. With our chain raised above the title (PRIO) the
  root moves to the title: its threads are then ready-but-not-running 2.7-3.7 threads' worth and its slack at
  presents falls from 17-37 ms to 4-12 ms. The machine runs out of processors.

## 7. The honest answer on 30 rendered fps (draft; numbers updated as runs land)

Floor arithmetic at 5-6k draws, after the measured package (priority + 6 translating threads):
- Series S indoor/open world: ~45-47 ms. Series X indoor: ~54-55 ms.
- Processor time: ~500 processor-ms a frame (10.5 logical processors x ~48 ms). 33.3 ms at today's cost needs ~15
  busy logical processors at today's per-thread speed; on 8 SMT cores that is not available (12 of 16 are
  already busy and the second thread of a core adds ~25 %, not 100 %).
- Card: Series S ~22-28 ms busy (fine); Series X ~33-36 ms busy at 4-5k draws, i.e. **Series X is GPU-bound at
  ~33-36 ms even with an infinitely fast CPU side**, unless the card's own work (title passes at 2560x1440 + our
  hash/compare/scatter passes) is cut.

So 33.3 ms requires all three at once: (1) the submit thread's loop under ~31 ms (today 44-48 S, 55-60 X), (2)
THIN under ~31 ms wall (today 45-55 at 4 threads; ~37-40 with 6), (3) about a third less processor time per frame
overall, and in Series X (4) the card's work under ~31 ms. I found nothing that does (3) cheaply: the measured
levers (priority, thread counts, mimalloc, joining) re-distribute processor time, they do not remove it.

### 7.1 Correction after the knockout engineer's first results (`knockout-ceilings.md` section 3, prison S)

- FLOOR (no draw translated and the submit stages off) = **16.0 ms**; THIN off alone = 21.7 ms (the frame is then
  the submit thread's fixed part, 19.2 ms); with the card off, all submit stages off = THIN's wall (~23-32 ms at
  5-9k draws, 4 threads at 100 %). "Both are saturated at once" - the same two-wall picture as section 4.
- So the title's own critical path fits in ~16 ms. Yet the title's threads burn 4.2-4.4 logical processors in
  EVERY run, whatever the frame (r1 52 ms, r2 50, r3 58): their processor time is constant per second, not per
  frame, so **much of it is not per-frame work that must be done** (a likely reading, not proven by stacks: its 15
  job workers - 13 at HIGHEST, 1 TIME_CRITICAL, on every processor - wait actively or poll, and take whatever is
  free; the census shows them in Sleep/yield states as well as event waits). They do it at a priority above THIN
  and the wide helpers. That is why the machine looks ~12/16 busy, why our woken helpers wait for a processor, and
  why priority (#1) pays: it does not need more processors, it takes them back from title workers that can wait.
- Revised arithmetic: the processor time that must exist per frame is ours (THIN ~180-230 thread-ms, submit ~35-43,
  wide/relay/land/other ~60-80) plus the title's real work (well under its 200 processor-ms). With our chain above
  the title, a 33.3 ms frame needs THIN <= ~31 ms wall and the submit loop <= ~31 ms - not a third less processor
  time overall. The capacity argument above (7) overstated the problem; the serial walls are the problem.

### 7.2 Series X and the card (knockout-ceilings.md section 4 + my card-idle meters)

With the card not running the title's lists (`VICTORY_KO_EXEC=1`) the Series X indoor frame is 45.5 ms against
~55-60 with it, and my "nothing of ours queued" meter puts the card at 34-37 ms busy a Series X frame (20-28 in S).
With every submit stage knocked out as well, Series X falls to THIN's wall, 30-34 ms at 5-9k draws with 4 threads.
So Series X has THREE walls within a few ms of each other: submit (~51-56 ms), card (~34-37 ms), THIN (~30-34 ms at
4 threads, less with 6). 30 fps in the Series X profile needs the card's work cut as well (title passes at
2560x1440 plus our own hash/compare/scatter passes and card copies) - nothing on the CPU side alone gets there.

## 8. Ranked plan to 33.3 ms (items 1-3 measured together in 8.1: -6.4 prison S, -6.4 prison X, -10.7 open world X)

Ranked by measured frame gain per unit of effort and risk. "Frame" = median frame ms at like draws, same-run A/B.

1. **Our chain above the title + 6 translating threads** (`VICTORY_CHAIN_PRIORITY=2`, release code in
   `chainprio.rs` + the missing call in `queue.rs`'s async present path; `VICTORY_THIN_THREADS=6`). Mechanism: the
   title's 13 HIGHEST + 1 TIME_CRITICAL job workers stop preempting THIN and the wide helpers (THIN ready 0.17-0.19
   -> 0.02 threads' worth, wide 0.15-0.21 -> 0.05); THIN's wall falls below the submit thread's. Measured: -6.5
   (open world S), -6.5 (prison S), -3.7 (prison X), each ~2.5 se; clean confirmation in 8.1. Effort: hours (two
   files). Picture risk: none (no data path changes). Other risk: the title's own threads lose processors (their
   slack at presents 17-37 -> 4-12 ms) - audio and streaming must be soak-tested (the title's TIME_CRITICAL worker
   runs at HIGHEST meanwhile). Depends on nothing.
2. **The told-writes port on top** (`VICTORY_NATIVE_UPLOADS=1`): -3.4 ms (se 0.85) open world S on the clean
   machine, where it was parity before #1. Effort: already built (needs its picture gate on every save + soak).
   Picture risk: the port's known history (quads, wc) - gate with captures. Depends on #1.
3. **Round 23's five submit-path switches** (batch reuse, fresh lists left open, heap-sync at submit, narrower
   asking lock, retired objects freed aside): run 7 (8.1). They target the Series X wall (Close/Reset 3.4 ms,
   heap sync 1 ms on the submit thread).
4. **The card in Series X** (34-37 ms busy): profile the card's work by pass (our hash/compare/scatter passes vs
   the title's 1440p passes). Without it the Series X profile cannot reach 33.3 ms. Effort: a GPU timing pass
   (timestamps exist in the timeline), then targeted cuts. Not started here.
5. **The submit thread's remaining serial work** (Series S ~40-45 ms jobs, X ~48-52): look-ahead preparation (A1
   in built-on-port-design.md: refreshes/fills/textures of submission N+1 while N is sent, under the hazard rule);
   its waits are ~10 ms (helpers' tails 4, heap sync 1, write-watch kernel calls 4.2 ms CPU). E: -5..-8 ms.
   Effort 2-3 weeks. Picture risk medium (hazards; needs the told-check gate).
6. **THIN's per-draw cost** (~29 us of processor per draw over 4-6 threads): persistent/bindless descriptor tables
   so a draw binds an offset instead of building a table (the structural fix; tables are rebuilt per draw today,
   thin-profile.md). E: THIN -40..-60 %; Effort: weeks; Risk: medium-high. Needed for >7k-draw scenes.
7. In-place constants via the alignment literal (rea C.3): E -2..-4 S; limited by the card in X.

Dead ends measured here (do not repeat): kick threshold (0: JOIN_PARTS already joins those kicks); the submit
thread alone on a core (0/worse); MMCSS on top of TIME_CRITICAL (0); the title's render thread by entry address
(not findable: the HLE's trampoline - replaced by "the thread that presents", untested).
Excluded at the owner's request: fewer draws through the game's own graphics settings.

### 8.1 The first stage, measured as one switch against the shipping candidate (clean machine)

One A/B bit (`VICTORY_AB=20,VICTORY_NATIVE_UPLOADS` with `VICTORY_CRIT_PACK_BIT=VICTORY_NATIVE_UPLOADS` and
`VICTORY_CRIT_PACK_OF=VICTORY_CRIT_PRIO,VICTORY_THIN_EXTRA,VICTORY_SPARE_BATCH,VICTORY_FRESH_OPEN,
VICTORY_HEAP_SYNC_AT_SUBMIT,VICTORY_ASK_HOLD_PAGES,VICTORY_BURY_ASIDE`; `VICTORY_THIN_THREADS=6;VICTORY_THIN_BASE=4`)
turns on together: our chain at TIME_CRITICAL with the title held at HIGHEST, 6 translating threads instead of 4,
the told-writes port, and round 23's five submit-path switches. Off = the shipping candidate. 600 s each, 20 s
phases, `tools\critfit.py` (paired = each "on" phase against its two "off" neighbours, draw-corrected).

| run | save / profile | candidate (median, draws) | first stage | regression | paired, all | paired, like-for-like draws |
|---|---|---|---|---|---|---|
| crit-r11-mandy-x-full | open world / X | 70.4 @ 8.3k | 61.6 @ 8.8k | **-10.7 (se 2.2)** | -11.4 (15/16) | -12.8 (sd 2.2, 10/10) |
| crit-r12-prison-s-full | prison / S | 47.3 @ 4.4k | 40.9 @ 4.5k | **-6.4 (se 2.0)** | -5.4 (14/15) | -5.9 (sd 1.2, 7/7) |
| crit-r13-prison-x-full | prison / X | 58.8 @ 4.7k | 52.3 @ 4.5k | **-6.4 (se 3.1)** | -5.8 (14/15) | -6.0 (sd 3.2, 7/8) |

Where each profile stands with the first stage on (meters of the "on" phases):

| | prison S (r12) | prison X (r13) | open world X (r11) |
|---|---|---|---|
| frame (median) | 40.9 | 52.3 | 61.6 |
| submit jobs wall / CPU, idle in line | 41.4 / 35.8, 0.8 | 52.5 / 44.9, 3.6 | 58.7 / 49.9, 12.9 |
| THIN (6 threads) busy | 0.65 a thread | 0.60 | 0.91 |
| card busy (frame - nothing queued) | ~24 | ~31 | ~31 |
| the wall now | **the submit thread** | **the submit thread**, card 2nd | **THIN and the submit thread** |
| gap to 33.3 | 7.6 | 19 | 28 |

## 9. Recommendation for the next two weeks, and the honest answer on 30 fps

**Days 1-3 - ship the first stage (measured -6 to -11 ms, picture unchanged by its scheduling part).**
- Merge into the shipping tree: `chainprio.rs` level 2 + the `queue.rs` call on the async present path (release
  code, `cargo check --release` passes in my tree); set `VICTORY_CHAIN_PRIORITY=2`, `VICTORY_THIN_THREADS=6`,
  round 23's five switches =1, and `VICTORY_NATIVE_UPLOADS=1`.
- Gates before the launcher: the port's picture on both saves and both profiles at full size (captures - my runs
  had none); a 30-minute soak per profile listening for audio crackle and streaming hitches (the title's
  TIME_CRITICAL worker runs at HIGHEST while ours run above it; its threads' slack at presents shrinks to 4-12 ms);
  then a release-build A/B pair through the play path.
- Expected after it: prison S ~41 ms (24 fps), prison X ~52 ms (19 fps), open world X ~62 ms at 8-9k draws (16 fps).

**Days 3-10 - the submit thread is now the wall indoors (THIN has 35-40 % slack with 6 threads and priority),
so submit-thread work finally transfers to the frame. In order:**
1. The write-watch askings still on the submit thread (`NtGetWriteWatch` 4.2 ms CPU + `ask_once` bookkeeping;
   knockout ASK -5.7 S / -7.6 X card-off): finish the told classes for the wc arena and cached GPU memory, or
   move the remaining kernel askings to a helper that asks for submission N+1 while N is prepared (the asking is
   per submission and its pages are the next submission's).
2. Look-ahead preparation (A1 in `built-on-port-design.md`) for fills and texture refreshes first, then
   refreshes: the helpers' tails (4 ms of waits) and part of the 36-45 ms of CPU leave the serial chain.
   E: -4..-7 ms.
3. Re-measure the knockout ceilings with the first stage on: the ceilings above were measured while THIN capped
   them (knockout-ceilings.md 9: "with a cheaper THIN a stage's ceiling would be larger").

**Days 10-14 - Series X's card (~31 ms busy).** Time the card by pass (timestamps already in the timeline) to
split the title's 1440p passes from our own hash/compare/scatter passes. (More than 6 translating threads: measured,
no gain - run 14; THIN's per-draw cost matters again only once the submit thread is ~10 ms faster.)

**The honest answer.** 33.3 ms rendered frames are within reach ONLY for the indoor Series S profile, and only
after the next stage: the first stage leaves it at ~41 ms with the submit thread as the sole wall (~36 ms of
processor work + ~5 ms of waits), and the knockouts say the submit stages hold 10-14 ms - enough, if the
look-ahead/askings work transfers at ~0.7-1.0 per ms as the joining did. Realistic two-week target there:
**33-36 ms**. The owner's profile (Series X) indoors needs ~19 ms more: the submit thread (52 ms jobs, 45 on a
processor) AND the card (~31 ms) both stand in the way - **~44-48 ms (21-23 fps) is what I expect reachable in two
weeks; 30 fps there needs the THIN/descriptor and submit restructurings (weeks) plus card work, and I found no
lever that gets Series X under 33.3 ms on this CPU with the layer's current architecture.** The open world in Series
X (61.6 ms at 8.8k draws, THIN and submit both saturated) is further still: ~50-55 ms reachable in two weeks.
Frame generation and lower game settings are excluded; presenting old frames on a timer would not be rendered fps.

## 10. Files

My tree `candidate-5080-crit\source\cratesictory-gpu\src` (backups `*.bak-crit` beside each edited file):
- `crit.rs` (new, diagnostics only): `VICTORY_CRIT_METER` (wall vs on-processor time of the submit thread's jobs and
  THIN's chunks); `VICTORY_CRIT_PRIO`, `VICTORY_CRIT_MMCSS`, `VICTORY_CRIT_ISO` (+`_MODE` iso1/iso5/iso5s),
  `VICTORY_CRIT_KICK` (+`_N`, live 1-byte patch of the title's kick threshold, found by its bytes),
  `VICTORY_CRIT_RENDER` (title's presenting thread to TIME_CRITICAL; the entry-address lookup finds nothing),
  `VICTORY_CRIT_PACK` (+`_OF`, `_BIT`: several switches on one A/B bit, incl. round 23's and THIN_EXTRA).
- `chainprio.rs`: `VICTORY_CHAIN_PRIORITY=2` (release-capable: ours incl. THIN at TIME_CRITICAL, title threads
  above HIGHEST held at HIGHEST and given back); `victory-list` added to the chain's names.
- `queue.rs`: `chainprio::frame()` and `crit::presenter()` on the async present path (the old call was unreachable
  there); `crit::frame()` in `frame_ends`; `crit::line()` on the frame line.
- `queueehind.rs`: crit meter around `Job::go` and the serve loop; MMCSS tick.
- `list	hin.rs`: crit meter around each chunk; MMCSS tick; `extra_on` follows the package.
- `round23.rs`: `Switch::mode` follows the package when named in it.
- `lib.rs`: `mod crit`.
Builds: `target\crit\diagictory.exe`, installed in `candidate-5080-crit\` (runs 1-10) and
`candidate-5080-crit-b\` (runs 11-14). `cargo check --release` of the tree passes.

Tools (`fault-sites	ools\`): `schedstate.py` (scheduler-state census + per-thread cycles + processors' idle time,
no elevation), `critab.py` (per-phase table of the crit meter, behind/THIN/card meters, census by bits),
`critfit.py` (regression with interaction + paired neighbour analysis). Data: `fault-sites\crit\` (census npz,
r4 stacks `r4.prof.json/.txt`, runner logs). Benches: `bench-crit-r1..r14-*`.

Not done: REA on the D3D12 runtime / NVIDIA driver (the new Ghidra CLI goes through `npx -y rea-agents@6.7.0`,
which fetches a package; I did not download anything). Per-pass GPU timing for Series X.
