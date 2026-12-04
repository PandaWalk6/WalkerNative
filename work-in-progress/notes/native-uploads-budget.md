# Where the time saved by VICTORY_NATIVE_UPLOADS goes: on/off budget of the critical chain (2026-11-29, 04:25-05:30 UTC)

Build: the frozen `candidate-5080-measure\victory.exe`, sha256 9ACE5A7E..., byte-identical to the r18c A/B's exe;
**PDB verified this time** (`tools\pdbmatch.py`: RSDS GUID 3fa13622-af92-4984-a0e5-04216e70ba35 age 1 in both, MATCH),
so every function name below is exact (397/397 exact fingerprint matches; `fpmap` cache `chain\fpmap-r18c.pkl`).
Source read (not edited) at `candidate-5080-graphics-noback\source` (newest `.rs` 23:02, older than the exe). No cargo.
All runs: the runner's base env + `VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3` (as r18c), Series S, ray tracing off.

## 0. Answer in one paragraph

The frame is the submit thread. In every phase it is busy or waiting inside its own jobs for 98-99 % of the frame:
it is idle in the line only 0.35-0.9 ms a frame. Across 26 same-scene ON/OFF pairs the frame moved
1.11 ms for each 1 ms of the submit thread's job time (residual 0.32 ms). The umbrella does take work off that
thread: 8-9 ms a frame of old-path discovery code, plus ~3 ms less waiting for the wide workers. But it adds back
**10-11 ms a frame of told-path code on the same thread**: `ledger::outside`/`told::fed_outside` 4.3-4.7 ms,
`told::tick/feed` 2.5-3.1, the copies' told path 1.9-3.3, the drain itself 1.9. Most of what the umbrella removes
is off the chain: about 17 ms CPU and 23 ms of guard-lock waits on the title's threads, 8-16 ms on the wide workers,
2-11 thread-ms on THIN. So (a) and (b) are both true and together explain it. (c) is false: the submit thread, not THIN
and not the title, paces the frame. With the umbrella ON, the timeline shows the title's threads are off the chain,
and their slot is taken by the submit thread's own told work. (d) does not explain the parity. Switching costs bias
5 s phases by at most ~0.7 ms, and in ON's favour. The real effect depends on the scene: about parity
(+0.65 ms, 7 like-for-like pairs) in the scored replay scenes at 4.5-6.3k draws; -2 to -4.5 ms (22/26 faster overall)
in a long static 3.9k-draw scene. Separately, the frame grows ~1.2 ms a minute at constant draws on both sides,
because the NT process heap fragments (submit thread heap time 9 → 27 ms a frame).
Two interventions with the umbrella ON prove the limiter (section 4):
- Taking 4-5.5 ms of work off the submit thread (`VICTORY_JOIN_PARTS`) shortens the frame in 6/6 pairs, by
  0.45-1.1 ms per ms; the low end is in the 6k-draw scenes.
- Removing a THIN thread (4 → 3) saturates THIN (0.98 busy per thread), so the submit thread starts waiting
  10-19 ms a frame. Yet the frame is only 1.8 ms longer, because with one THIN thread fewer the submit thread's own
  work is 3-9 ms shorter: they share cores.

The limiter is the submit thread's serial job time, with THIN 2-3 ms behind it in heavy scenes.

## 1. Runs

| run (bench-seriess-5080-gameplay-chain-*) | settings on top | what for | result |
|---|---|---|---|
| R1 `ab20prof` | `VICTORY_AB=20,VICTORY_NATIVE_UPLOADS` + phase sampler (`tools\abprof.py`, 11 s of `prof.py` inside every 20 s phase from phase 6) | budget ON vs OFF: meters + sampler per phase | 75 phases, 26 usable pairs; ran 25 min (see note) |
| R2 `tl2` | same A/B + `VICTORY_TIMELINE=150+170+190+210+230+250,4` (3 recordings in ON phases 7/9/11, 3 in OFF phases 8/10/12) | the chain each present came out of, ON vs OFF | complete, 57.0 ms @ 5,214 draws, clean exit |
| R3 `joinab` | umbrella ON; `VICTORY_AB=20,VICTORY_JOIN_PARTS` (8 vs 1 parts joined) | intervention: change the submit thread's work, watch the frame | complete, 51.3 ms @ 4,475 draws, clean exit; 6 pairs |
| R4 `thin34` | umbrella ON; `VICTORY_THIN_THREADS=4;VICTORY_THIN_BASE=3;VICTORY_AB=20,VICTORY_THIN_EXTRA` (3 vs 4 translating threads) | intervention: change THIN capacity, find the THIN wall | complete, 50.7 ms @ 4,423 draws, clean exit; 6 pairs |
| r18c `native-ab` (re-read) | the original 5 s A/B | 1 s meters split by phase; phase transients | 21 pairs >= 3000 draws |

Note on R1: the log was written with ANSI colour codes (the runner was started from a shell with `TERM` set and
no `NO_COLOR`). The bench's score regex is anchored at line start, so it never saw the scene and ran to its
25-minute deadline. It then closed the window normally (exit 0, not forced) with `complete: false`. My tools strip
the codes. R2-R4 were started with `NO_COLOR=1` and score normally. Useful side effect: R1 has 14 minutes of a
static 3.9k-draw scene after the scripted replay.

Phases: 20 s; a meter window (1 s lines and 5 s lines) is used only when it lies wholly inside one phase
(`tools\abphase.py`). Pairs: each ON phase against the mean of its two OFF neighbours.

## 2. Side-by-side per-frame budget (same scene, R1)

Two scenes: "heavy" = R1 phases 9-13 (6.0-6.2k draws, the replay's scored part, minutes 3-5);
"static" = phases 32-51 (3.92k draws, standing scene, minutes 11-18).

### 2a. The submit thread by stage (the build's own 1 s meters, ms a frame)

| stage | heavy ON | heavy OFF | static ON | static OFF |
|---|---|---|---|---|
| frame (A/B phase line, mean) | 59.00 | 58.85 | 55.46 | 56.97 |
| draws a frame | 6,007 | 6,221 | 3,924 | 3,919 |
| **submit thread "worked" (inside the line's jobs)** | **52.59** | **52.58** | **49.36** | **50.84** |
| asking the write watch | 9.31 | 6.79 | 10.01 | 6.37 |
| of it "finding what to ask" (holds the ledger drain) | 6.16 | 2.75 | 6.69 | 2.49 |
| title bytes under flights' writes | 2.32 | 2.64 | 2.11 | 2.64 |
| lists' steps | 29.76 | 30.13 | 27.26 | 29.26 |
| of them refreshes | 15.01 | 14.74 | 15.04 | 16.82 |
| of them copies and fills | 7.24 | 7.48 | 4.86 | 5.13 |
| copies in the card's memory | 6.97 | 7.74 | 6.67 | 7.86 |
| sending the lists | 1.45 | 1.49 | 1.37 | 1.43 |
| waiting for the heaps' records at the end | 0.03 | 0.81 | 0.00 | 1.22 |
| outside the jobs (frame - worked): serve loop, `unfold`/`jobs_of`, idle | 6.4 | 6.3 | 6.1 | 6.1 |
| title's threads waiting at presents (for the submit thread) | 32.2 | 25.2 | 27.9 | 23.8 |
| card: nothing of ours queued (of it while the submit thread worked) | 27.8 (25.6) | 27.2 (25.3) | 30.1 (28.5) | 31.5 (29.8) |
| submit thread waiting for the card | 0.00 | 0.00 | 0.00 | 0.02 |
| kernel askings / MiB asked (all threads) | 328 / 447 | 230 / 1,039 | 336 / 511 | 215 / 933 |
| guard waits / protection changes, all threads | 0.03 / 0.11 | 7.88 / 4.84 | 0.01 / 0.11 | 15.22 / 5.32 |

ledger meter (5 s, per mode): drains 2.73 ms a frame in mode 1 against 1.13 in mode 0 (same 22k ring entries:
the "off" side still runs every hook and a drain). Told self-check: drains' told work 3.88 ms (mode 1) vs 0.52.

### 2b. The submit thread by function (sampler; busy = not in a wait system call; ms a frame)

| | heavy ON | heavy OFF | static ON | static OFF |
|---|---|---|---|---|
| on CPU (GetThreadTimes) | 45.96 | 41.60 | 45.08 | 42.03 |
| sampled busy | 46.29 | 40.63 | 44.97 | 42.75 |
| sampled waiting | 12.71 | 18.22 | 10.49 | 14.22 |
| **told-path code** (stacks holding `ledger::*`, `Shadow::update_exact/take_told/compare_in/update_free`, `net_compare`) | **12.42** | 1.19 | **11.85** | 1.65 |
| - `ledger::outside` + `told::fed_outside` (what lies outside the told classes, per asking; 4.2 ms of it is a flattened `Vec<(usize,usize)>` collect) | 4.25 | 0 | 4.67 | 0 |
| - copies' told path | 3.26 | 0 | 1.93 | 0 |
| - `told::tick/feed` (journal feed each drain; 61 % of the parts noted are re-noted holds) | 2.55 | 0 | 3.08 | 0.72 |
| - `ledger::drain_with` rest (rings, decide, publish) | 1.89 | ~0.9 | 1.87 | 0.79 |
| - nets | 0.47 | 0 | 0.30 | 0.14 |
| **old-path discovery code** (`watch::guard/writes_since/copy_freshness/ask_run/buffer_writes`, `Shadow::nothing_new/take_all/copy_stale/copy`, `copy_all`, `send::take`) | 6.33 | **14.59** | 5.88 | **14.99** |
| waits: joining the wide workers | 3.31 | 6.28 | 3.37 | 6.26 |
| waits: process-heap lock (allocator) | 4.16 | 4.96 | 3.29 | 2.74 |
| waits: other critical sections | 2.83 | 3.77 | 1.62 | 1.47 |
| waits: descriptor drop (for heap sync) / guards and journal / `Asking::hold` | 0.00 | 0.49+0.63 | 0.08 | 0.75+0.20+0.22 |
| waits: **idle in the line** (nothing free to run, incl. waiting for THIN output) | **0.90** | **0.35** | **0.70** | **0.77** |
| heap functions, leaf (ntdll) | 9.68 | 8.87 | 10.21 | 9.57 |

Net on the thread: told code +10.2/+11.2, old code -9.1/-8.3, waits -3.7/-5.5 → busy+waits -1.5 ms (static),
~0 (heavy), which is what the frame did.

### 2c. Helpers, THIN, title threads (sampler, ms a frame summed over the group's threads)

| group | heavy ON | heavy OFF | static ON | static OFF | notes |
|---|---|---|---|---|---|
| wide workers (6): CPU | 47.8 | 43.0 | 42.7 | 38.0 | ON adds `Shadow::compare_in` 8.9 (static) + told copies ~7; removes `copy`/`nothing_new`/`take_all`/`copy_freshness`/`copy_stale` ~16.5 |
| relay: CPU / landing | 11.2 | 11.8 | 8.7 / 13.0 | 8.9 / 14.3 | landing -1.3 ms with ON |
| land (3): CPU | - | - | 9.0 | 9.7 | |
| THIN (4): CPU (GetThreadTimes) | 163.8 | 174.8 | 120.0 | 122.5 | ±15 %: CPU runs 10-30 % above the sampled run share |
| THIN: idle waiting for work | 25.8 | 15.7 | 78.2 | 76.4 | 7-11 % of 4 threads' wall in the heavy scene, 35 % in the static one |
| THIN: heap-lock waits / heap leaf | 14.7 / 17.1 | 17.4 / 18.2 | 7.6 / 10.1 | 7.5 / 9.9 | |
| THIN meter "in translation" (1 s lines) | 214 | 221 | 172 | 174 | the meter's clock includes waits inside translation |
| title threads (22-23): CPU | 218.6 | 238.3 | 251.8 | 268.7 | **-17 to -20 ms CPU with ON** |
| title: waits on the write trackers' locks | 0.0 | 18.6 | 0.4 | 23.3 | |
| title: held up by faults + guards' lock, top 5 threads each (5 s meter) | - | - | 0.6-1.0 | 9.6-10.9 | |
| title: cost of the tells (title's hooked writers, all threads) | - | - | 0.21 (113 tells) | 0.08 | the hooks themselves are free |
| whole process CPU (5 s meter, user+kernel) | - | - | 515.9 | 537.4 | ON saves 21.5 ms CPU a frame, 13.4 of it kernel |

### 2d. The chain each present came out of (R2 timeline, 3 recordings x 4 frames a side, ms a frame)

| | ON (150/190/230 s) | OFF (170/210/250 s) |
|---|---|---|
| recorded frame | 44.3 / 60.3 / 56.9 → 53.8 | 47.0 / 62.1 / 57.6 → 55.6 |
| victory-submit | 20.6 / 19.6 / 28.8 → **23.0** | 16.3 / 12.7 / 14.1 → **14.4** |
| helpers (wide, heap-sync, relay, land, under, records) | 15.3 / 17.7 / 19.3 → 17.4 | 13.6 / 15.7 / 6.6 → 12.0 |
| the card running submissions | 8.3 / 10.5 / 8.9 → 9.2 | 4.1 / 5.5 / 2.4 → 4.0 |
| title threads | 0.0 / 10.9 / 0.0 → **3.6** | 13.0 / 28.2 / 29.2 → **23.5** |
| THIN | 0.0 / 1.6 / 0.0 → 0.5 | 0.0 / 0.0 / 5.2 → 1.8 |

In the OFF frames the chain runs through many title worker threads. It appears as "outside our spans" and "woken, not
running yet", and it enters our side through `victory-heap-sync` and the wide workers. That is the coupling through
the guards' lock that faulting title threads hold (72 ms a frame of guard-lock waits over all threads, 5 s meter,
static OFF). ON removes that coupling: the title threads leave the chain. But the slot is refilled by the submit
thread's own told work (+8.6 ms), more helper work (+5.4) and more waiting on card round trips (+5.2). The
recorded frames are 0.7-2.7 ms shorter with ON in each of the three pairs.

## 3. Verdicts

**(a) The saved work was on parallel threads, not on the chain: TRUE for most of it.** Of what the umbrella
removes, ~17-20 ms CPU and 19-23 ms of lock waits per frame are on the title's threads, which wait 24-36 ms at every
present anyway. Another 16 ms is old-path copy work on the wide workers and 2-11 thread-ms on THIN. On the submit
thread it removes 8.3-9.1 ms of discovery code and 2.9-3.0 ms of waiting for the wide workers. In OFF, part of the
title-side cost does reach the chain, through the guard lock (2d). The umbrella takes it off the chain.

**(b) The told path adds equal cost on the chain: TRUE.** On the submit thread the told-path code is 11.9-12.4 ms a
frame ON vs 1.2-1.7 OFF (+10.2 to +11.2). It is more than the 8.3-9.1 ms of discovery code it replaces. What saves
the 1.5 ms in the static scene is the shorter wait for wide workers. The biggest pieces are in 2b. The kernel-asking
savings are tiny: GetWriteWatch over 990 → 450 MiB saves 0.3-0.5 ms a frame (all threads). The cost is per written
run, not per MiB. copystat's "watches" stage (21.8 → 2.7 ms, static) counts only the kernel calls and guard askings
on all threads, so it does not measure the chain.

**(c) The chain is not the limiter, THIN or the title pace the frame: FALSE.** The submit thread is idle in the line
0.35-0.9 ms a frame (sampler) and waits for the card 0.00-0.02 ms. Its job time predicts the frame with slope 1.11
(21 pairs, residual 0.32 ms). THIN is 0.5-1.8 ms of the chain and sits idle for work 16-78 thread-ms a frame. The
title's threads wait at presents 24-36 ms a frame. With ON they are off the chain; with OFF they are on it only
through the guard-lock coupling, which ON removes. The card is 43-57 % busy.
Causal evidence in section 4: the frame moves with the submit thread's work (R3). Cutting THIN capacity makes THIN
the limiter, but it only costs 1.8 ms (R4).

**(d) Phase effects: NOT the explanation.** The A/B leaves out each phase's first second. The r18c 5 s log split by
second (`tools\abtrans.py`): in the first second after ON→OFF the submit thread works 60.5 ms (steady 47.3), and in
the second second +2.7 ms. So the 5 s OFF phases carry up to ~0.7 ms of switching cost, which favours ON. After
OFF→ON: +2 ms in the first second, then flat. With 20 s phases the scored-scene pairs are still at parity
(+0.65 ms mean over 7 like-for-like pairs from R1 and R2). What varies is the scene: at 4.5-6.3k draws the told path
cancels the saving (heavy: busy +5.7, waits -5.5), while in the static 3.9k scene refreshes shrink by 1.5-5 ms with
ON and the pairs are -0.8 to -4.6 ms (19/19 faster). R1 overall: **-2.06 ms (median -2.05), 22 of 26 pairs faster.**

**Also found: the frame grows ~1.2 ms a minute at a constant scene, on both sides.** In R1's static stretch (3.95k
draws throughout, phases 32-74) OFF goes 51.9 → 69.6 ms and ON 49.3 → 65.8 ms. Sampler, OFF, early vs late: the
submit thread's NT-heap leaf time rises 7.7 → 17.3 ms (`RtlpFindEntry` under `realloc`/`alloc` 2.4 → 8.0,
`RtlpInsertFreeBlock` 1.2 → 4.1). Its heap-lock waits rise 1.5 → 9.5 ms and other critical sections 0.6 → 4.2.
That is heap fragmentation. THIN's idle grows meanwhile (62 → 156 thread-ms): only the submit thread slowed.

## 4. The true limiter with the umbrella ON, by intervention

Both runs keep the umbrella ON on both sides and use 20 s phases. "Like-for-like" pairs differ by < 200 draws.

**R3: change the submit thread's work (`VICTORY_JOIN_PARTS` 8 vs 1, the base is 8).** Joining parts takes
4.0-5.5 ms a frame of preparing off the submit thread (its "worked" meter). The frame follows in the same direction,
in every pair:

| pair (ON = joined) | draws | Δ frame | Δ submit worked | frame / worked |
|---|---|---|---|---|
| 7 | 4.5k | -4.20 | -5.47 | 0.77 |
| 9 | 5.5k | -2.15 | -3.96 | 0.54 |
| 11 | 6.2k | -2.30 | -5.15 | 0.45 |
| all 6 pairs | | **-4.56 (6/6)** | -6.54 | |

THIN's meter busy fraction per thread rises from 0.81 to 0.87-0.89 in the heavy joined phases. So the submit
thread is the limiter, and in the 6k-draw scenes about half of any saving on it is absorbed by the next wall within
~2-3 ms. Saving 1 ms of submit work removed 1.1 ms of frame across the umbrella pairs (R1, 3.9k draws, slope 1.11).

**R4: change THIN capacity (`VICTORY_THIN_EXTRA`, 3 vs 4 translating threads).**

| | 3 threads (heavy phases 10/12) | 4 threads (heavy phases 11/13) |
|---|---|---|
| frame | 60.6 / 64.0 | 59.2 / 59.7 |
| THIN busy per thread (meter) | **0.98 / 0.99** (saturated) | 0.90 / 0.90 |
| THIN "in translation", all threads | 179 / 189 | 213 / 215 (+15 % a call: contention) |
| submit "worked" | 43.5 / 45.0 | 53.2 / 53.6 |
| frame - worked (outside jobs; with 3 threads mostly waiting for THIN output) | **17.1 / 19.0** | 6.0 / 6.1 (serve loop + unfold) |

Pairs: 4 vs 3 threads = **frame -1.82 ms (5/6 faster)** (like-for-like -3.35, -0.85, -3.10). Submit "worked"
**+5.66 ms** (+2.9 to +8.9): with a 4th THIN thread every submit stage is slower (lists' steps +3.8, refreshes +2.1,
fills +0.9, card copies +0.8).

Reading: at 3 threads THIN is the limiter. At 4 the submit thread is the limiter, but it runs 10-17 % slower than with
3. The 4th THIN thread shares the CPU's 8 cores with it: the process keeps 9.0-9.6 logical CPUs busy (title 3.7-4.7,
THIN 2.2-3.0, ours ~1.9). The two limits are within ~1-3 ms of each other in heavy scenes. This is the earlier report's
"THIN is the next wall", now located: ~2-3 ms below the frame at 6k draws, ~5+ ms at 4k draws.

**So the frame with the umbrella ON is limited by the submit thread's serial job time, ~53 ms of 59 at 6k draws.**
That time is its own work: lists' steps 30, told bookkeeping 12, NT-heap time ~14 of it spread through everything,
card copies 7, remaining discovery 6. It runs on cores shared with THIN and title threads, which inflates it by
~10-17 %. THIN is the second wall a few ms behind. The GPU (43-57 % busy, 0.00-0.02 ms waited for), the title's
threads (24-36 ms a frame of slack at presents) and Present are not limiters.

## 5. Top 3 changes to shorten the frame (umbrella ON)

Pass-through: 1 ms off the submit thread is ~1 ms of frame at 4k draws and ~0.5 ms at 6k draws until THIN is also
cut (R3). Hence #3.

1. **Make the told bookkeeping on the submit thread cheap: 12 ms → ~4 ms of its job time.**
   - `ledger::outside` → `told::fed_outside` (4.3-4.7 ms) recomputes, for every asked range, the cut-out of every fed
     region. For wc it walks `fed_run` block by block and collects a fresh `Vec` per range (`FlatMap` collect 4.2 ms).
     Build the fed/exempt complement once per drain (a sorted interval list, plus the retained-set runs) and
     subtract by binary search into a reused buffer.
   - `told::tick/feed` (2.5-3.1 ms) re-notes held parts every drain: 4,732 of 7,720 parts a frame are holds from
     earlier drains (r18c meter). Note a part once and age it.
   - Push `compare_in`/`take_told` of the copies' told path (1.9-3.3 ms on the submit thread, 9 ms on workers) wholly
     onto the wide workers.
   - Est. **-7 to -8 ms of submit work → frame -4 ms (6k draws) to -7 ms (4k draws)**. Risk low: pure bookkeeping, the
     same ranges come out. Gate it with a mode that computes old and new outputs and compares them, and with
     `VICTORY_TOLD_CHECK=1`.
2. **Get our allocations off the NT process heap (and reuse the per-submission vectors).** On the submit thread,
   heap leaf time plus heap-lock waits are 14 ms a frame in the scored scenes. They grow with play time from 9 to 27 ms
   at constant draws (`RtlpFindEntry`/`RtlpInsertFreeBlock` under `realloc`: fragmentation). This is the ~1.2 ms a
   minute frame growth. THIN spends 32 thread-ms a frame on heap work at 6k draws (17 leaf + 15 waiting on the heap
   lock). Releases use `System` = the same process heap; the counting allocator only forwards to it. Options: a
   scalable allocator for the whole binary (mimalloc-style thread caches), or keep capacity in `jobs_of`, `detach`,
   `fed_outside`, the drain segments and `stale_under_flights`, whose `finish_grow`/`realloc` show 5-9 ms.
   - Est. **-5 to -8 ms in the scored minutes, -15 ms or more after 15-20 min of play** (it removes the drift). Also
     cuts THIN by ~15-20 thread-ms, which lifts the THIN wall.
   - Risk low-medium: a build-level change; memory footprint and fragmentation behaviour change; no picture risk.
3. **Cut THIN's per-draw descriptor-table work so the 4th thread stops costing the submit thread.** THIN is
   2.2-3.0 CPUs: `bind_rest` 87-91 thread-ms a frame, `build_slots` 43-45, `make_twinned` 12-13, driver 30. R4 shows
   one THIN thread's worth of load (~0.8 CPU) costs the submit thread 3-9 ms of job time and makes every list call
   ~15 % dearer.
   - Fix: a cross-recording view cache keyed by record words + resource generation, whole-table copies, and the
     heap-lock relief from #2. Cutting THIN by 40-60 thread-ms (~0.8 CPU) does two things: it keeps 4 threads'
     capacity at roughly 3 threads' contention, and it moves the THIN wall ~10 ms away.
   - Est. **-3 to -5 ms on its own**, and it lets #1 and #2 pass through at ~1:1 in heavy scenes. Risk: medium
     difficulty, low picture risk.

Not top-3 but measured: the serve loop's own `unfold`/`jobs_of` (~4.5-5 ms busy+wait) and `show_planes` (1.8-3.3)
are on the chain too. The remaining old-path discovery on the submit thread is 6 ms (wc readers' askings, cached GPU
memory). Refreshes are 15 ms; skipping refreshes of buffers with no tell since the last one is the bigger prize,
but it carries picture risk.

## 6. What I could not measure, and confidence

- **No ETW / no elevation:** no scheduler data, so the core sharing behind R4 (the submit thread 10-17 % slower with
  a 4th THIN thread) is inferred from the build's own stage meters, not seen per core. Medium confidence on the
  mechanism, high on the numbers.
- **"Off" is not "no umbrella":** the A/B's OFF side still runs every hook, the rings and a mode-0 drain (1.1-1.4 ms
  on the submit thread, tells 0.6 ms on all threads). A run without the umbrella can only be compared across runs
  (±5 ms machine drift), so I did not.
- **Timeline (R2):** 3 recordings × 4 frames a side, under wrappers that also record every fault. High confidence
  that OFF chains run through title threads via `victory-heap-sync` and the wide workers and that ON chains do not.
  Low-medium confidence on the exact ms: the wrappers may inflate the title's fault cost. The sampler does not show
  the submit thread idling for the title (≤0.8 ms).
- **Scored-scene effect of the umbrella:** 7 like-for-like pairs, +0.65 ms mean: parity ±1 ms. The -2.06 ms (22/26)
  comes mostly from R1's static scene after the scripted replay (minutes 11-25), which is not the bench's scored part.
- **Sampler:** ~22 Hz per focus thread, 0.17 ms stop per sample, 11 s per phase; ±1-2 % of a thread's time on the big
  shares. Names exact (matching PDB). THIN's GetThreadTimes CPU runs 10-30 % above its sampled run share (coarse
  accounting or spinning inside waits): THIN CPU ±15 %. The wait classes are from user-mode stacks (who ended a wait
  is only in the timeline).
- **Stage meters:** the build's own; "worked" includes waits inside jobs (on wide workers, heap-sync, locks). High
  confidence.
- **Savings in section 5 are estimates** from measured time on the chain × the pass-through measured in R3. No fix
  was built (no cargo, no source edits).
- R1 ran 25 min instead of ~11 because of the colour codes (see 1). Every run exited normally (exit 0, not forced).
  No game of mine is left running; the instance running at the end is the other person's.

## 7. Files

- Tools (`fault-sites\tools\`):
  - `abphase.py`: splits a VICTORY_AB log's meters by phase, pairs ON against its OFF neighbours, dumps both sides.
  - `abprof.py`: runs `prof.py` inside every A/B phase, and `merge` sums one side.
  - `abtrans.py`: per-second meters after a switch.
  - `chaindiff.py`: two stack dumps of a thread group, waits by class, functions by difference.
  - `analyze.py` gained `--fpcache` and `--dump-stacks` (defaults unchanged).
- Data (`fault-sites\chain\`):
  - R1 phase samples `r1.pNN.json`, `r1.phases.json`/`.csv`; merged sides `r1.{on,off}.{late,heavy}.json`,
    `r1.off.{e,l}.json`, `r1.on.l.json`, with their `.txt` reports and `.stacks.json`.
  - `r1.late.meters.txt`; timelines `tl2.{150..250}.{json,txt}`; `r2/r3/r4.phases.csv`; runner logs
    `fault-sites\chain-*.runner.txt`.
- Benches: `bench-seriess-5080-gameplay-chain-{ab20prof,tl2,joinab,thin34}`.
