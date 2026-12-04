# Copy-cost anatomy: what the submit thread's "copies" are made of, and what would shrink them (2026-11-29)

Build: the frozen `candidate-5080-measure\victory.exe` (round 23 diagnostics build), sha256 3B4FC43D...CC35.
**PDB verified**: `tools\pdbmatch.py` reads RSDS GUID 2f3d42d7-114e-4992-9447-8861dc0f23c2, age 1, in both the exe and
`victory.pdb` (MATCH). Every function name below comes from that PDB, with inline frames (dbghelp inline trace) and
file:line. The sampler's fast unwinder agreed with StackWalk64 on 200 of 200 check samples in both sampled runs.
Source was read, not edited (`candidate-5080-graphics-noback\source`; the build is newer than every `.rs` it uses).
No cargo. All runs use the runner `run-measure.ps1` (indoor prison save, scripted replay, Series S profile, ray
tracing off) with the shipping set `VICTORY_ALLOC=mimalloc;VICTORY_PLACED_NORMAL=1;VICTORY_LDS_FIRST_INIT=1;
VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1`. Port OFF unless stated; port ON adds
`VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3`.

## 0. Answer

**Measured scene:** prison save, about 5,000 draws, frame about 49 ms (run 1, sampler window). The frame line's
"copies" is 18.7 ms for 59.8 MB.

**It is not a copy rate.** "copies" is the submitting thread's **wall time** in four stages:
- the refreshes done in front of each submission's steps (`Batch::refresh_front`) and the texture refreshes inside them;
- the constant fills (`Batch::fill`);
- the title copies;
- the flushes.

Inside it, **only 3.8 ms (21 %) is moving bytes** (`victory_safe_copy_at` rep movsb, memcpy through the soft views).
The rest:
- **5.0 ms waiting for the wide workers' last jobs.** The workers are 88 % idle, so this is a tail, not a full queue.
- **2.2 ms waiting on locks** inside the submit thread's own refresh jobs: the guards' global lock, `Asking::hold`, the
  journal.
- **about 3 ms of bookkeeping** per refresh: journal looks for clean copies, page walks, batch and shadow notes,
  texture digests 0.5.
- **1 ms of kernel calls**: VirtualProtect to arm the guards again, QueryWorkingSetEx for textures.
- **about 1.8 ms of meter and diagnostics overhead**. This is not in a release build.

So the ~3 MB/ms is a latency-bound critical path divided by the bytes that happen to sit on it.
- The ~18 copies a frame that dominate the time cost **about 250 µs fixed per refresh**, plus 0.11 ns per byte taken
  and 64 ns per 64 KiB page walked (per-copy fit, R² 0.92). Bytes run at 4-9 GB/s.
- That fixed part is the guard askings: 86 a frame at 163 µs each, 14 thread-ms. They serialize on one mutex.
- A journal asking costs 6 µs; a clean look 1.0 µs.

The intervention confirms it. Joining submission parts (`VICTORY_JOIN_PARTS` 8 vs 1, same-run A/B):
- It cut the pages walked by 19 %, the bytes taken by 11 % and the submissions by 40 %.
- "copies" **rose** by 0.8 ms (like-for-like pairs), while "preparing" fell by 4.3 ms. That 4.3 ms is per-submission
  fixed cost, not copies.

With the port ON, "copies" stays the same, 18.6 ms for 44.8 MB.
- The guard and descriptor costs disappear.
- Clean copies are no longer recognised as clean: 611 known-clean of 5,847, against 4,999 with the port OFF. So 5,074
  refreshes walk 64k pages a frame.
- The told path still reads and compares 42.5 MB of told runs a frame to find the 7.1 MB (17 %) that changed.

**Redundancy, port OFF** (run 4 meters):
- 85 % of refreshes find nothing changed.
- **72 % of the 51 MB taken a frame is unchanged at dword level**, and is sent to the card all the same.
- 23 % of what the 174 MiB buffer's hull takes lies outside every range the submission's draws name.
- The existing clean stamp would answer only 3 % of clean looks.

**Top changes** (section 6; estimates are ms of submit-thread work a frame, pass-through to the frame is 0.5-1.1):

1. Stop waiting for the refresh tail: −2.5..−4.
2. Take the guards out of view refreshes: −2..−3.
3. An O(1) clean check pushed from the journal and the tells (B1): −1.5 port OFF, −3..−4 port ON.
4. Send the CPU sides to the card without the staging memcpy: −1.5..−2.5.
5. Send only changed bytes, or narrow the 174 MiB buffer's hull to what the draws name: −1..−2.

## 1. Runs

| run (bench-seriess-5080-gameplay-copyprof-*) | settings on top of the shipping set | for | result.json |
|---|---|---|---|
| R1 `r1off` | `VICTORY_REFRESH_SPLIT=1`; sampler `copyprof.py` 240 s: submit 150 Hz, wide workers / heap-sync / relay 50 Hz each | anatomy, port OFF | 45.5 ms median @ 5,221 draws, complete, exit 0 |
| R2 `r2on` | port ON + `VICTORY_REFRESH_SPLIT=1`; same sampler | anatomy, port ON | 42.7 ms @ 4,518, complete, exit 0 |
| R3 `r3joinab` | `VICTORY_REFRESH_SPLIT=1;VICTORY_REFRESH_ACCOUNT=1;VICTORY_AB=20,VICTORY_JOIN_PARTS` (420 s) | intervention + per-copy account | 43.75 ms @ 5,084, complete, exit 0; 10 pairs (6 like-for-like) |
| R4 `r4meters` | `VICTORY_REFRESH_SPLIT=1;VICTORY_REFRESH_ACCOUNT=1;VICTORY_REFRESH_PAGES=verify;VICTORY_SEND_CHANGED=1;VICTORY_CLEAN_STAMP=verify` | redundancy counts only (the verify modes do double work: 57.9 ms median, copies 33 ms; not a timing run) | 57.9 ms @ 5,198, complete, exit 0 |

Sampler window, R1: 48.7 ms a frame (harmonic mean of 47 frame lines), 5,047 draws. R2: 45.4 ms, 4,861 draws.
The two runs are separate, so their absolute frame times differ by scene and drift. Compare their shapes, not their
ms. Sampler cost: 0.14-0.16 ms per stop. At 150 Hz that is 2.1-2.4 % of the submit thread's time.

## 2. Anatomy of "copies" (R1, port OFF; ms a frame of the submit thread)

**What the meter is.** `host.rs` `PREPARING[0]`/`[1]` hold the copies' time and bytes.
- Time: the wall time of `refresh_front`'s `wide_each`, `Batch::fill` and the flushes. Each wide stage counts its
  elapsed wall time; the summed `Batch::update` times are subtracted and the elapsed time added back. Title
  copies/fills/placed in `HostList::run_deferred` add their own time.
- Bytes: what `Shadow::update` reports copied, plus the title copy and fill bytes.

In the sampler window the 5-s meter means are 18.66 ms and 59.8 MB.

| stage (innermost stage function on the stack) | ms | of it, by kind of work |
|---|---|---|
| **buffer refreshes in front of the steps** (`host::impl$41::refresh_front` → `wide_each` → `Batch::update` → `Shadow::update_tracked`) | **11.37** | wait for the last wide jobs **3.28**; lock waits inside its own jobs **2.17** (guards' mutex `watch.rs:2466` 1.55, journal rwlock 0.30, `Asking::hold` 0.17); bytes moved **2.48** (rep movsb in `Shadow::copy` 2.02, soft-view memcpy 0.46); journal looks 1.27 (`copy_freshness` of clean copies, `written_since`); VirtualProtect arming guards again 0.62; shadow and batch notes 0.49; other ours 0.48; meter clocks 0.36; alloc 0.20 |
| **texture refreshes** (`texture::Staging::refresh`, in front 1.45 and at flushes 1.5) | **2.96** | bytes 1.03 (`xmem::soft::read`); waiting for workers 0.87; `texture::digest` hashing 0.49; QueryWorkingSetEx 0.39 |
| **fills** (`Batch::fill`, constant snapshots into upload memory, 7-12k of about 500 B) | **3.34** | waiting for workers 0.89; **meter overhead 1.37** (`copystep::rsplit`: QPC plus one contended atomic a read, `VICTORY_REFRESH_SPLIT`); diagnostics clocks in `copy_mapped`/`read_here` 0.4; **bytes 0.27** |
| title copies, placed copies, `title_written_at` | ~0.5 | |
| **sum** | **~18.2** | against 18.66 on the meter |

Over the whole of "copies", by kind:
- moving bytes 3.8 (21 %);
- waiting for wide workers 5.0 (27 %);
- lock waits 2.2 (12 %);
- bookkeeping ~3.0;
- kernel 1.0;
- meter and diagnostics ~1.8;
- alloc ~0.3.

Where the submit thread's bytes are moved (`copyan.py` section 7):
- `Shadow::copy` ← `take_all` 1.16 + 0.38 + 0.22;
- the soft-view reads of textures 0.85;
- `merge_page_under_writes` 0.28;
- the fills 0.14.

There is almost no byte compare on the old path: `word_runs_avx2` 0.21, in title bytes under flights.

**The wide workers** (6 threads, the same R1 window) are 12 % busy: 35 thread-ms a frame busy, 243 idle.
- Their work: bytes moved 15.2 (safecopy 7.1, card staging `copy_jobs` 3.5, soft reads 3.1).
- Waits inside jobs: 12.4 (**the guards' lock 9.2**, journal 2.1).
- The meter (`rsplit`) 3.4, `copy_freshness` 1.9.

So the parallel stage is not short of threads. It is waiting for its longest single jobs and its lock.
- The longest jobs are one refresh of the 174 MiB buffer's hull, 755 µs on one thread (ask, walk, then a parallel
  take), and the guarded view copies, 400-1,000 µs each (section 4).
- Every guard asking serializes on one mutex.

### The rest of "preparing" (R1, submit thread; frame 48.7 ms = busy 33.5 + waiting 15.2)

| piece | ms | detail |
|---|---|---|
| copies (above) | 18.2 | |
| copies in the card's memory (`Host::card_before`) | 7.09 | memcpy of changed runs from the CPU sides into the send buffers: `shadow::copy_all`/`copy_jobs` 2.19 on this thread (+3.5 on workers), waiting for those workers 0.70; D3D12 2.07 (`CopyBufferRegion` 0.73 in `send::Own::record`, its list's Reset 0.46, ExecuteCommandLists 0.31, Close 0.17, allocator 0.10); hwqueue submits 0.27 |
| asking the write watch (`watch::ask_once` / `ask_ahead`) | 3.78 | `NtGetWriteWatch` 2.76 (all threads: 209 kernel askings a frame over 911 MB; 50 of them inside refreshes); `Asking::hold` waits 0.60 |
| own lists, outside the stages | ~3.6 | Reset 1.0, ExecuteCommandLists 1.4, ResourceBarrier 0.55, Close 0.36, allocator Reset 0.24 |
| heap-sync wait (`descriptor::impl$1::drop`, descriptor.rs:351) | 1.96 | a lock wait for the descriptor heaps' sync |
| title bytes under flights' writes (`stale_under_flights`) | 1.58 | `merge_under_writes` 1.0, `FlightRefreshes::add` 0.55 |
| `Host::submit` own code, `send_copied` 0.7, `blocked_by` 0.33, `FrontSpanPlan` 0.32, alloc | ~3.5 | |
| outside `Host::submit`: **idle in the line** 3.8, `HostList::close` (D3D12 Close 1.43), serve loop | 7.9 | |

### Port ON (R2) against port OFF (R1), submit thread, inclusive ms a frame

| | OFF | ON | |
|---|---|---|---|
| "copies" (meter, window mean) | 18.66 / 59.8 MB | 18.59 / 44.8 MB | unchanged |
| `refresh_front` (incl. texture jobs) | 12.82 (wait 5.46) | 12.70 (wait 3.74) | |
| guards (`watch::guard`, `publish`, `protect`) | 2.60 | 0.08 | removed by the told views |
| old-path ask (`watch::buffer_writes`) | 3.01 (wait 1.94) | 0.91 | |
| told path (`update_exact` + `update_wide`; `compare_in` 2.97 of it) | 0 | **5.21** | reads and compares the told runs |
| ledger drain (`ledger::drain_with`; `told::tick/feed` 2.8, wc told-block askings 1.8) | 0.01 | **4.20** | |
| `card_unknown_mark` (round 20b) | 0 | 1.71 | |
| `nothing_new` (clean looks) | 1.77 | 0.77 | but 5,074 refreshes now walk instead of being known clean |
| heap-sync wait (`descriptor` drop) | 1.96 | 0.09 | told descriptors |
| `watch::ask_once` | 3.78 | 1.49 | |
| card copies (`card_before`) | 7.09 | 6.01 | fewer MB sent |
| idle in the line | 3.8 | 1.1 | |
| busy / waiting | 33.5 / 15.2 | 37.5 / 7.8 | |

Wide workers with the port ON: 45 thread-ms busy (against 35), lock waits 2.2 (against 12.4).
`compare_in` is 4.9 thread-ms there.

## 3. Counts per frame (5-s meter windows inside the sampler window; R1 OFF / R2 ON)

Definitions are from the source.
- *refresh steps*: copystat `C::Refreshes`, the `Step::Refresh` entries the draws' tables queued
  (`HostList::defer_refresh`).
- *refreshes*: the per-copy hulls a submission's batch made of them (`Batch::add` keeps one `[min, max)` per host copy
  per flush).
- *known clean*: `Shadow::nothing_new` answered "nothing new" from the journal.
- *walks*: `Shadow::copy_stale` calls.
- *checked/unchanged*: copystat, the range bytes of refreshes and the part not copied.
- *taken*: bytes copied into CPU sides.
- *sent*: bytes put in the send buffers for the card copies.

| per frame | OFF (R1) | ON (R2) |
|---|---|---|
| refresh steps queued by draws (bytes named, overlapping) | 23.3k (20.9-25.9 GB) | 23.4k |
| submissions / flushes | 18.5 / 21 | 18.5 / 21 |
| refreshes (per copy per flush) | 5,856 | 5,847 |
| known clean by the journal (no walk) | **4,999 (85 %)** | **611 (10 %)** |
| old-path walks / pages of 64 KiB walked | 713 / 23.1k (1.51 GB) | 5,074 / 63.9k (4.19 GB) |
| askings (split meter): all / guard askings / kernel | 715 / **86 (14.0 ms, 163 µs each)** / 50 | 5,080 (6.3 ms) / 3 / 4 |
| bytes checked / unchanged (copystat) | 6.48 GB / 6.42 GB | 4.71 GB / 4.68 GB |
| pages taken / bytes taken by the old path | 1,480 / **53.2 MB** | 1,186 / 32.2 MB |
| told runs read and compared / differed (pool + D/E) | 0 | **42.5 MB / 7.1 MB** (22.1→4.1, 20.4→3.0) |
| title copies and fills | 12.3k, 5.2 MB | 12.3k, 5.2 MB |
| reads of title memory (all callers): count, ms all threads, MB | 15.0k, 20.1 ms, 59 MB | 14.1k, 21.9 ms, 91 MB |
| sent up to card copies | 45.3 MB in 4,797 ranges | 31.6 MB in 5,721 ranges |
| card compare pieces / fetched back | 65.1k / 983 (34 MB) | 65.1k / 925 (31 MB) |
| wait for the write trackers' locks, all threads (incl. title threads at guard faults) | guards 206 waits **49.4 ms** | ~0 |

**Distinct host copies.** About 316 copies are refreshed per submission: 5,856 refreshes over 18.5 submissions.
The account meter (R3) saw 800-1,130 distinct copies refreshed per 5-s window on the old path.

### By class of memory (R3, port OFF, `VICTORY_REFRESH_ACCOUNT=1`: top-10 copies by time per 5-s window, all threads)

| class (address) | refreshes | asked (hull) MB | taken MB | ms | µs a refresh | pages taken again (of them after our landings) |
|---|---|---|---|---|---|---|
| **graphics buffer C/D/E** (one 174 MiB host copy: constants pool C + rings D/E) | 6.1 | **1,004** | 19.1 | **4.57** | **755** | 252 (0) |
| **WC GPU views** (the title's 1,790 MB placeholder of 64 KiB physical views at 0xac2420000; 25-50 MiB copies) | 4.0 | 107 | 14.4 | 2.49 | ~620 | 214 (**214**) |
| streaming GPU view (0x5_0000_0000-0x9_0000_0000; 4 MiB copies) | 6.3 | 19.6 | 0.65 | 1.82 | ~290 | 11 |
| wc arena (1,277 MiB) | 1.6 | 2.3 | 0.99 | 0.54 | ~340 | 20 (10) |
| whole account (every old-path refresh) | ~700 | | 51-56 | 20-22 | | |

Copystat's top-10 refreshed ranges by bytes agree (R1):
- C/D/E: 4.2 refreshes, 766 MB of hull, 4.7 ms.
- WC GPU views: 8.3, 258 MB, 3.2 ms.
- wc: 5.3, 88 MB, 0.15 ms.

Copies whole of unwatched memory: 0.1 ms a frame in 120 ranges.
- The layer's own memory and by-address pages do not reach any top list. Below 0.1 ms each.
- On the old path, constants pool C and D/E cannot be split: one host copy spans all three.

**The WC GPU views' "taken again after a landing", 214 pages (14 MB) a frame, are our own copy-backs re-taken.**
- What the card wrote and we landed in title memory is taken into the CPU side again.
- `VICTORY_LAND_ECHO` exists for this (compares 4 KiB first).

## 4. Why ~3 MB/ms: per refresh, not per byte

1. **Per copy** (R3: 899 copy-window rows of the refresh account, old path):
   `ms = 248 µs × refreshes + 0.112 ms/MB taken + 1.0 µs/MB asked` (R² 0.92; without the asked term, 272 µs and
   0.148 ms/MB).
   - Expensive copies pay about **250 µs fixed a refresh**.
   - Bytes cost **0.11 ns/B (about 9 GB/s)**.
   - Walking costs **64 ns a 64 KiB page**.
   - By copy size: 4 MiB copies 336 µs a refresh for 0.19 MB taken; 4-64 MiB 663 µs for 3.8 MB; the 174 MiB buffer
     762 µs for 3.1 MB.
2. **The fixed part is the guards.** The split meter (R1) gives 86 guard askings a frame at **163 µs** each, 14.0
   thread-ms; the other 629 askings take 6.4 µs each.
   - The guards' mutex makes them serial: workers 9.2 thread-ms, submit 1.55 ms waiting on it.
   - Each guard asking re-arms its blocks with VirtualProtect: 0.6 ms on submit, 0.9 on workers.
3. **Clean looks**: 6,150 a frame at 0.95-1.0 µs, 5.8 thread-ms, 1.6 ms of them on the submit thread (R3/R4
   "clean looks" line).
4. **Bytes**: the reads meter (all threads) fits `read_ms = −5.4 + 0.34 µs × reads + 0.346 ms/MB` (R² 0.91), so
   0.35 ns/B, 2.9 GB/s.
   - The sampler's copy instructions are 14.1 thread-ms for about 59 MB: 0.24 ns/B, 4.2 GB/s.
   - The per-copy fit says 0.11 ns/B for the big takes, which run in parallel 256 KiB parts.
   - Either way the bytes are **6-14 thread-ms a frame**, mostly on the workers. On the submit thread they are 3.8 ms.
5. **Across 5-s windows** (R1, 61 windows, copies vs a single term):
   - MB alone: 0.31 ms/MB, R² 0.69.
   - Guard askings alone: R² 0.72.
   - MB + guard askings + walks: R² 0.88.
   - MB and guard askings correlate at 0.70: bursts of title writes bring both.
   - Port ON, MB alone: R² 0.43.
6. **The causal check (R3, section 7).** Joining parts takes out 19 % of pages walked, 11 % of bytes taken and 17 %
   of bytes checked, and copies get **slower** (+0.8 ms). Bytes do not set the copies' time. Its critical path does:
   the longest serial refresh plus the tail and lock waits of the wide stage.

**Verdict.**
- On the submit thread "copies" is about 21 % bytes, 27 % waiting for worker tails, 12 % lock waits and 40 %
  per-refresh bookkeeping, kernel and meters.
- In µs: ~1 µs a clean look, ~6 µs a journal asking, ~163 µs a guard asking, ~250 µs fixed per expensive copy,
  0.1-0.35 ns per byte.
- A faster memcpy (non-temporal or wider) would save at most the 3.8 ms on this thread, and less in frame time.

## 5. How much of the checking is redundant

**Clean refreshes.**
- Port OFF: 85 % of refreshes (4,999 of 5,856) find nothing changed, at 1 µs each: 5.8 thread-ms, 1.6 ms on the
  submit thread.
- Port ON: only 611 are recognised clean. The other ~4,400 clean ones walk instead, and walks plus asks are 2.3 µs
  each.
- R4 `VICTORY_CLEAN_STAMP=verify` (the existing O(1) answer): of 8,656 clean looks a frame, a stamp would answer
  **only 268 (3 %)**, with 0 wrong. A stamp must fit one published 64 KiB block, and refresh ranges rarely do. As
  built it is not the B1 fix.

**The same copy refreshed several times a frame.**
- The 174 MiB buffer is refreshed 4-6 times a frame (once per submission that binds it), as a 160-180 MB hull each
  time. 1 GB is asked to take 19 MB.
- 316 copies are refreshed in each of 18.5 submissions; within one submission `VICTORY_REFRESH_ONCE` already keeps
  repeats out (skipped 0).

**Ranges no draw of the submission reads** (R4, `VICTORY_REFRESH_PAGES=verify`: refresh the union of the steps'
ranges, then the old hull, counting what the hull still took):
- The union is 91 % of the hull (9.25 of 10.14 GB asked a frame). The draws' views cover the copies nearly end to end,
  so narrowing what is *looked at* buys little.
- The union took 48.4 MB. **The hull took 14.4 MB more after it** (23 % of 62.8 MB): bytes that changed where no draw
  of that submission reads.
- A later submission that names them takes them anyway, so the saving is between 0 and 23 % of bytes taken.
- The verify itself raises the refresh count (9.4k against 5.9k), so take the ratios, not the absolutes.

**Bytes taken that did not change** (R4, `VICTORY_SEND_CHANGED=1`: each taken page compared by dword with the CPU
side):
- Of 51.1 MB of taken pages compared, 13.9 MB (27 %) are whole pages that held the same.
- **Only 14.5 MB (28 %) differed.** So 72 % of the bytes the old path copies, and then sends to the card, are unchanged.
- With the switch the card sends fall from 45 to 15.5 MB a frame, but the runs rise from 4.8k to **197k a frame**.
- The write watch and the guards mark a whole 4 KiB part as written on any store; the title rewrites constants with
  equal values.

**What the port's tells identify.**
- With the port ON the told path reads **42.5 MB a frame of told runs to find 7.1 MB (17 %) changed**: pool C 22.1 →
  4.1 MB, D/E 20.4 → 3.0 MB.
- The rest are repeats of the hold: `VICTORY_LEDGER_HOLD` re-tells a run for 6 drains.
- So the port ON still compares (`Shadow::compare_in` → `lines_changed`), 3.0 ms on the submit thread and 4.9 on the
  workers.
- It also stops answering "clean" for most copies: `nothing_new` → `ledger.clean` is false for exempt memory with
  any told run held.
- The tells do pick out exactly where to look: 7 MB of 4.7 GB of range. What is missing is (a) exact-once delivery
  and (b) a clean answer for copies with no new tell.

## 6. The changes, ranked (estimates: ms a frame of submit-thread work; the frame follows by 0.5-1.1 per ms, THIN is 2-3 ms behind at 6k draws)

1. **Do not wait for the refresh tail on the submit thread** (A1-like).
   - `host.rs` `Batch::refresh_front` (`shadow::wide_each`) and `Batch::fill`/`refresh_textures`; `shadow::wide`.
   - Basis: the submit thread waits 5.0 ms for the last wide jobs while the workers are 88 % idle. The longest jobs
     are single copies: the 174 MiB buffer's hull, 755 µs (its ask and the 2,700-page walk run on one thread), and
     the guarded view copies, 400-1,000 µs.
   - Change: (a) cut the 174 MiB buffer's refresh into 4-16 MiB pieces (`copy_stale` walks and asks per piece; the
     take is already split); (b) let the submit thread record the card sends of copies already done, and Reset/Close
     its own lists, while the last jobs finish. `card_before` and the list calls are 7-10 ms that need only the copies
     they name.
   - **Est. −2.5..−4 ms** submit; frame −1.5..−3.
   - Risk: low for (a), which is the same bytes. Medium for (b), which needs a per-copy done flag before its send.
2. **Take the guards out of view refreshes.**
   - `watch.rs` `writes_since` → `guard`/`guards` (the global mutex at `watch.rs:2466`) and `publish`/`protect`;
     ledger `TOLD_VIEWS`.
   - Basis: 86 guard askings a frame, 14 thread-ms. On the submit thread: lock waits 1.55, VirtualProtect 0.6, and
     most of the tail in (1). Title threads also wait 49 ms a frame on that lock.
   - Port ON removes them (2.60 → 0.08 ms). Shipping `VICTORY_TOLD_VIEWS=1` without the rest of the umbrella was
     measured at parity before (r15). Today's data says its saving is real but is eaten by the told path's costs.
   - **Est. −2..−3 ms**, only if (3) comes with it.
   - Risk: the views' picture gate (TOLD_CHECK, the views' net).
3. **An O(1) clean check, pushed (B1).**
   - `shadow.rs` `Shadow::nothing_new`, `watch::copy_freshness`; `ledger` `clean`.
   - Change: a per-copy dirty generation. The journal's `note` and the ledger's tells bump it for the copies their
     pages lie in (a page → copies map exists in `shadow::buffers`). A refresh compares one counter.
   - Port OFF: −1.6 ms submit (5,000 clean looks) plus ~4 thread-ms on workers. The existing `VICTORY_CLEAN_STAMP`
     does part of it; R4's verify says how much.
   - Port ON: brings known-clean from 611 back to ~5,000, removing ~4,400 walk+ask pairs (2.3 µs each, 10 thread-ms;
     submit `refresh_front` 0.9 + 1.2 + part of 3.9), and lets the hold re-tells be skipped. Of `compare_in`'s 3.0 ms,
     ~80 % compares unchanged repeats.
   - **Est. −1.5 (OFF) / −3..−4 ms (ON)**.
   - Risk: medium. A missed bump is a stale buffer. Gate with a verify that still walks and counts misses.
4. **Drop the staging memcpy for card copies.**
   - `host::Host::card_before` → `send::take` → `shadow::copy_all`/`copy_jobs`.
   - Basis: 45 MB a frame copied CPU side → send buffer, 2.2 ms on submit + 3.5 thread-ms on workers + 0.7 ms waiting.
     The CPU sides are already GPU-readable (custom heap, write-back, L0: `Host::shared_buffer`).
   - Change: `CopyBufferRegion` straight from the CPU side, with a fence-held ring so the next refresh cannot overwrite
     bytes the card has not read. Or refresh straight into the send buffer.
   - **Est. −1.5..−2.5 ms**.
   - Risk: medium (lifetime of CPU-side bytes against the card).
5. **Send and take less.**
   - (a) `VICTORY_SEND_CHANGED`: 72 % of bytes taken are unchanged (R4); sends fall 45 → 15.5 MB. But it compares
     51 MB a frame (~3-5 thread-ms) and makes 197k runs a frame. Joining runs across small gaps (as the told path's
     `SEND_GAP`) is needed before it can pay.
   - (b) Narrow the 174 MiB buffer's hull to the union (`VICTORY_REFRESH_PAGES=1`): it asks only 9 % less, and
     leaves 23 % of bytes for a later submission or for no one.
   - **Est. −1..−2 ms** together, mostly card copies and workers' bytes.
   - Risk: (a) many tiny runs cost CopyBufferRegion calls; (b) the verify must show the hull's extra is read later by
     no one.

**What the frame would then be limited by.**
- 1-4 together are about 8-12 ms of submit work at 5k draws.
- THIN is 2-3 ms behind the submit thread at 6k draws, ~5 ms at 4-5k (`native-uploads-budget.md` R4).
- So the frame would gain roughly 4-7 ms and then be THIN-bound in heavy scenes. Pass-through is ~1:1 at 4k draws,
  ~0.5 at 6k.
- The next submit-side items after these: per-submission fixed costs (JOIN_PARTS: 0.36 ms a submission), the own
  lists' D3D12 Reset/Close/ExecuteCommandLists (~3.6 ms), and asking the write watch (3.8 ms OFF, 1.5 ON).

Not worth doing for this cost:
- A faster memcpy or non-temporal copies on the refresh path: 3.8 ms ceiling on the submit thread, bytes run at 4-9 GB/s.
- More wide threads: the workers are 88 % idle.
- Coalescing refreshes per submission (`VICTORY_JOIN_PARTS`): copies did not shrink (section 7); it saves
  per-submission cost elsewhere.

**Diagnostics in these numbers.** The release build lacks them: `copystat::range`'s global mutex per refresh (0.6 ms
ON), `copy_mapped`'s clocks (0.4), and in these runs `VICTORY_REFRESH_SPLIT` (1.5 ms submit, 5 thread-ms workers).
A release "copies" is probably 2-3 ms lower.

## 7. Intervention: `VICTORY_AB=20,VICTORY_JOIN_PARTS` (8 vs 1 parts joined), port OFF (R3)

10 pairs (each ON phase against its two OFF neighbours); 6 like-for-like (draws within 500).

| per frame (like-for-like means) | joined (8) | not (1) | Δ |
|---|---|---|---|
| A/B phase median frame | | | **−0.65 ms** median of Δ (mean −0.92), 3 of 6 faster; all 10: +0.35 / −0.67 |
| submissions | 17.6 | 29.7 | −12.0 |
| flushes | 20.1 | 25.1 | −5.0 |
| "preparing" (frame line) | 34.4 | 38.7 | **−4.33** |
| **"copies"** | 16.25 | 15.41 | **+0.84** (all 10: +1.71) |
| refreshes | 5,760 | 5,619 | +141 |
| walks / pages walked | 649 / 21.9k | 702 / 26.9k | −53 / **−19 %** |
| bytes taken (old path) | 50.6 MB | 57.1 MB | **−11 %** |
| bytes checked | 6.45 GB | 7.74 GB | −17 % |
| takes' time, all threads | 12.3 ms | 9.8 ms | +2.5 |
| card copies / asking | 6.69 / 3.87 | 7.71 / 4.30 | −1.02 / −0.43 |

Reading:
- **Fewer bytes walked, taken and checked did not make "copies" shorter.** It got 0.8 ms longer: the joined fronts are
  bigger, and the takes in them contend.
- What joining saves is **per submission**: −4.3 ms of preparing for 12 fewer submissions, 0.36 ms each (card sends,
  asking, heaps' records, lists).
- This is the per-refresh/critical-path model, not a per-byte one.
- The frame moved less than preparing did (−0.65 ms): THIN is 2-3 ms behind at 5-6k draws, and these 20-s phases
  carry ±2 ms of scene noise.
- The earlier port-ON measurement of the same switch was −4.56 ms (6/6; `native-uploads-budget.md` R3).

## 8. Confidence, and what was not measured

- **Names: high.** The PDB matches. Inline frames are expanded. `refresh_front`'s and `run_deferred`'s bodies are
  partly inlined into `Host::submit`, so ~0.5 ms of title copies sits under `Host::submit` own code.
- **Shares: high above 0.3 ms a frame.** 36,000 submit samples a run; ±0.1 ms at 1 ms.
- **The ms of "copies" against the sampler: medium-high.** The stage sum, 18.2, is within 3 % of the meter's 18.66.
- **Per-copy and per-byte fits: medium.** The account lists only the top 10 copies by time in each window; the cheap
  ~600 refreshes are outside the fit. The three byte-rate estimates disagree within 0.11-0.35 ns/B. The memcpy rate
  itself was not micro-benchmarked against these memory kinds.
- **Port ON vs OFF: separate runs.** Their shapes are comparable, their absolute frame times are not (scene and drift).
  The R2/R1 frame difference is not a port result.
- **Diagnostics and meter overhead are in every number.** It is roughly 2-3 ms of "copies" (section 6).
- **No ETW (no elevation).** Wake-up latency of the workers and core sharing are inferred, not seen per core.
- **Estimates in section 6 are arithmetic** on measured time × an assumed removal fraction. Nothing was built.
- **"Same range refreshed twice in a frame" is counted per copy, not per byte.** The meters key refreshes by
  copy/flush, not by byte range across submissions.
- All four runs exited normally (exit 0, not forced). No game of mine is left running.

## 9. Files

- Tools (`fault-sites\tools\`):
  - `copyprof.py` (new): thinprof's sampler for `victory-submit`, with secondary threads every Nth round.
  - `copyan.py` (new): exact symbols with inline frames; kinds of work; stages of a submission × kinds; compact trees;
    waits by class and call chain.
  - `copyfit.py` (new): the copy meters per 5-s window, fits.
  - `copyab.py` (new): the copy meters split by A/B phase, pairs.
  - `copyclass.py` (new): refreshes by class of memory (copystat ranges, refresh account).
  - `copyredund.py` (new): the redundancy meters (REFRESH_PAGES verify, SEND_CHANGED, clean stamps, account) averaged
    over gameplay.
- Data (`fault-sites\copy\`):
  - `r1off.json`, `r2on.json`: samples.
  - `r1off-submit.txt`, `r2on-submit.txt`: reports.
  - `r1off-wide.txt`, `r2on-wide.txt`: workers.
  - `*.stacks.json`: logical stacks.
  - `r1off-windows.csv`, `r2on-windows.csv`.
  - `r3joinab-ab.txt`, `r4meters-redundancy.txt`, `r1off-redundancy.txt`.
  - Runner and sampler logs.
- Benches: `bench-seriess-5080-gameplay-copyprof-{r1off,r2on,r3joinab,r4meters}`.
