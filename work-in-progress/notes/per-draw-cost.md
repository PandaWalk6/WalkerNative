# Where a frame's time goes, per draw — measurement (2026-11-28, 20:00-20:50)

Build: the frozen `candidate-5080-measure\victory.exe` (sha256 0FD3A54C..., byte-identical to
`candidate-5080-ledger\victory.exe`, the r14 build). Every run: `VICTORY_NATIVE_UPLOADS=1` on top of the
runner's base env. No source touched, no cargo.

## 0. Answer in one paragraph

The frame waits on **one serial chain: the `victory-submit` thread and the helper threads it fans work out
to and waits for** (`victory-wide-*` refresh workers, `victory-heap-sync`, `victory-relay` landing), not on
the GPU (it is idle 55-60 % of the frame) and, at 4 translation threads, not on the translation threads
(`victory-list-*`, "THIN"): in the timeline's critical chain of 6 frames THIN threads and title threads
contribute **0.0 ms**. The submit thread is on the chain for 25-33 ms of a ~55 ms frame itself and its
helpers for another ~15 ms. **The hypothesis "the time is now per-draw translation" is refuted for the
critical path**: the per-draw binding work (`bind_rest`, `build_slots`, `make_listed_in`, driver calls) runs
on the THIN threads, which are off the chain. But it is *not* free: THIN threads are 89 % of their wall time
inside translation, and **halving them (4 -> 2) makes the frame +30 ms (+43 %, 5/5 pairs)**, so they are the
next wall. The per-draw cost that *is* on the critical path is indirect: the refreshes, constant fills and
texture refreshes that each draw's descriptor tables queue for the submit thread (~30 ms of its ~54 ms).

## 1. What the frame waits on (evidence)

Runs (all `seriess-5080-gameplay-draw-*`): **A** `prof-a` (sampler, 180 s scored), **C** `calls-thinab`
(`VICTORY_LIST_CALLS=1`, `VICTORY_BIND_SAME=verify`, live A/B 2 vs 4 THIN threads), **B** `timeline-b`
(`VICTORY_TIMELINE` at 150 s and 200 s, 3 frames each, plus a 45 s sample), **D** `thin46-ab` (live A/B
4 vs 6 THIN threads), **E** `sibling-ab` (live A/B of the submit thread's core sibling, affinity only).

Frame (run A, scoring window, 35 frame-rate lines): **64.3 ms/frame, 15.7 fps, 5,521 draws/frame**
(result.json medians: 65.6 ms, 15.3 fps, 5,884 draws).

| meter (run A, mean per frame) | value |
|---|---|
| submit thread "worked" (time inside the line's jobs, `queue/behind.rs` BUSY) | **54.0 ms** of 64.3 |
| title threads waited at presents (for the submit thread) | **34.9 ms** |
| card with nothing of ours queued | 36.4 ms (card ~44 % busy); 30.3 ms of it while the submit thread was working |
| submit thread waiting for the card | 0.09 ms |
| THIN: time inside translation, all 4 threads | 245 ms (of 4 x 64.3 = 257 thread-ms: **95 %** in this window, 89-91 % in others) |

Thread table (run A sampler, 90 s, 34,190 stack samples; CPU = exact GetThreadTimes; "run%" = samples not
in a wait system call):

| thread | CPU | run% | wait% | where the CPU is |
|---|---|---|---|---|
| victory-submit | 0.72 | 76 % | 24 % | ours 43 %, ntdll 29 % (heap, write watch), NVIDIA 17 % |
| victory-list-0..3 (THIN) | 0.55-0.62 each, 2.27 total | 73-77 % | 23-27 % | ours 55 %, NVIDIA 25 %, ntdll 11 % |
| title render thread (unnamed, 16628) | 0.39 | 37 % | 63 % (59 % in the title's own WaitForSingleObject) | title code |
| victory-relay | 0.18 | 27 % | 73 % | |
| victory-wide-0..5 | 0.50 total | ~10 % each | | refresh copies |
| whole process | **8.2 CPUs** of 16 logical (8 cores) | | | title 3.25, ours 4.8 |

What the submit thread does when it waits (15.0 ms of a 61.9 ms frame in the sampling window):

| wait site | ms/frame |
|---|---|
| idle in the line (`queue::behind` serve: nothing free to run) | 5.0 |
| joining the wide refresh workers (`shadow::wide_each` refresh_front / fill) | 4.7 |
| process-heap lock (`RtlpEnterCriticalSectionContended` under our counting allocator) | ~1.0 |
| descriptor drop, ledger drain, D3DKMT waits, journal rwlock, misc | ~4.3 |

**Timeline (run B, 6 frames, 51.5 and 58.9 ms a frame under its wrappers)** — the chain each present came
out of, per frame, by thread: victory-submit **24.7 / 32.9 ms**, victory-wide-* 10.6 / 12.6, card 5.9 / 3.3,
victory-relay 4.2 / 7.6, victory-heap-sync 4.9 / 1.6, victory-land-* ~1; **victory-list-* 0.0, title 0.0**.
By cause (mean of both): the lists' steps 5.6, a texture's refresh 5.3, a job for another thread 4.0,
gathering what to ask about 3.9, card running 4.4, work spread over threads 2.9, landing 3-5, copies in the
card's memory ~3.4, woken-not-running 2.6, ExecuteCommandLists 1.2, closing a host list 1.0, asking the
write watch 1.0. (Files: `timeline\draw-b.150.txt`, `timeline\draw-b.200.txt`.)

**Causal checks (live A/B in one run, same scene, adjacent 20 s phases):**
- 2 vs 4 THIN threads (run C, phases with >= 4,000 draws): 83.3/54.0, 85.0/64.4, 103.6/73.7, 109.0/77.1,
  115.3/76.8 ms -> **2 threads +30 ms (+43 %), 5 of 5**. THIN is near-critical: little slack at 4.
- 4 vs 6 THIN threads (run D): see section 6.
- Core sibling of the submit thread free vs shared (run E): see section 6.

So: one serial thread (submit) plus its fan-out is the frame; the GPU is half idle; THIN has ~10 % slack.

## 2. Budget of the critical thread (victory-submit), per frame

### 2a. By stage (the build's own meter "preparing per frame, the submitting thread", run A scoring window)

| stage | ms/frame | per draw |
|---|---|---|
| asking the write watch (with NATIVE_UPLOADS: ledger drains, told bookkeeping; "finding what to ask" 7.5 of it; kernel askings 1.7 ms) | 10.1 | 1.8 us |
| putting title bytes under flights' writes | 2.1 | |
| lists' steps: **buffer refreshes** (5,894 refreshes in 19.9 flushes; 1,704 known to copy nothing; queued by draws: 20k steps/frame) | **16.3** | 3.0 us |
| lists' steps: **copies and fills** (13.4k title copies/fills, 5.6 MB: the per-draw constant snapshots) | **6.5** | 1.2 us |
| lists' steps: the rest (barriers, steps given to the card, ...) | 7.0 | |
| copies in the card's memory (217 copies with changes, 3.5k ranges) | 6.9 | |
| sending the lists (ExecuteCommandLists, 17.3 submissions/frame) | 1.7 | |
| other inside the line's jobs | 3.4 | |
| **sum = "worked"** | **54.0** | 9.8 us |
| outside jobs (idle in the line + serve loop) | 10.3 | |

### 2b. By module (sampler, run A, 61.9 ms frame in its window; exact module attribution, ms/frame)

| where | ms/frame | notes |
|---|---|---|
| our code (victory.exe) | 20.1 | Host::submit inclusive 40.3 busy + 9.3 waiting |
| ntdll/kernelbase | 13.3 | heap alloc/free ~5 (RtlpFindEntry, LFH, InsertFreeBlock, via `copystat` counting allocator), NtGetWriteWatch 1.9, NtQueryVirtualMemory 0.5, events/submit syscalls ~1 |
| NVIDIA driver (nvwgf2umx) | 8.1 | by D3D12 entry: Close 2.1, Reset 1.6, ExecuteCommandLists 1.4, CopyBufferRegion 0.9, ResourceBarrier 0.6, allocator Reset 0.3, direct 0.7 |
| D3D12 runtime (D3D12Core, named from the local PDB) | 0.9 | |
| copies (vcruntime memcpy body + our safe copies) | 4.3 | |
| waiting (section 1) | 15.0 | |
| (preempted while runnable: not-waiting minus CPU) | 2.3 | |

Our hot functions on the submit thread (inclusive, busy): Host::submit 40.3; wide_each(refresh_front)
8.2 (+3.9 waiting for workers); copy_mapped 5.6; Batch::update 5.1; host::read 4.4; ledger::drain_with 4.1;
ledger::told::fed_outside 3.4; watch::ask_ahead 3.4; watch::ask_once 3.2; queue unfold 3.3; Batch::fill
2.3; stale_under_flights 2.2; send::Own::record 1.3.

## 3. The translation threads (off the chain, but the next wall)

THIN, run A sampler (4 threads x 61.9 ms = 248 thread-ms/frame): on CPU 141; not waiting 183; idle for
work 27; waits inside translation 38 (process-heap lock ~8, D3D paging waits inside resource creation
`PerNodePagingOperation::Wait` ~5.4, `aside::Coming::wait` at list close 4.2, line-wake mutex 2.3, pipeline
ready 2.0, list locks ~4, `HostHeap::dynamic`/`retire_resource` locks 2).
By module (busy): ours 101, **NVIDIA 45.5**, ntdll 20, D3D12 runtime 12.7, copies 1.3.
Driver+runtime by entry point: **driver called directly from our code (command-list recording calls the
runtime forwards without a frame: Set*Root*, Draw/Dispatch, IASet...) 20.6**, CreateShaderResourceView 11.1,
ExecuteIndirect 5.1, command list Reset 3.2, AddRef/Release/QI ~4, ResourceBarrier 3.2, CreateUAV 2.2,
CopyTextureRegion 2.0, Close 1.5, CopyDescriptorsSimple 0.4.
By our function (inclusive, busy): translate 182; **bind 139 (bind_rest 136, 155 with waits)**;
execute_indirect 112; build_slots 66 (75 with waits); make_listed_in 33; readable 17; dispatch 35;
dispatch_mesh 14; root_srv_table 7; shadow::lookup 8.6.

## 4. Per-draw figures

| figure | value | source |
|---|---|---|
| draws a frame (frame line) | 5,521 (A), 5,450 (C) | meters |
| host draw calls a frame | ExecuteIndirect 5,237, Draw 394, DrawIndexed 77, Dispatch 3,422, DispatchMesh 845 | C, LIST_CALLS |
| binds a frame (draws + dispatches that bind) | 9,140 | C |
| guest list calls a frame | 45.8k (~5 per bind, 8.3 per draw) | THIN meter |
| **critical thread per draw** | **9.8 us** all of it (54.0 ms / 5,521); per-draw-driven part (lists' steps) **5.4 us** | A |
| THIN per draw | 44 us wall, ~26 us CPU (245 ms / 141 ms CPU per frame); 20.1 us per bind | A, C |
| list call cost | ExecuteIndirect 26.0 us, DispatchMesh 35.8, DrawIndexed 33.7, Draw 16.8, Dispatch 11.1, Reset 18.0; state setters (11.2k table, 5.1k constants, 4.3k views, 4.2k pipeline) 0.05 us each | C |
| bind split per bind | **descriptor tables 15.95 us (79 %)**, pipeline/picks 1.37, root views 1.33, user data 0.64, textures by index 0.38, heaps/root signature 0.35 | C |
| descriptor-table work a frame | 13.1k table calls; **11.07k new tables (1.2 per bind) with 47.7k slots (5.2 per bind)**: 30.8k copied from a view made earlier in the same list, ~17k made from the title's descriptor (make_at/constant/null); 43k direct entries (82 % memo hits); 4.9k fresh tables made readable again | C |
| table work split a frame (thread-ms) | key hashing + new-slot search 43.8 (3.3 us a table); make_listed 29.5; make_at 24.3; new slots made readable 15.7; fresh tables made readable again 12.9; direct entries 12.6 | C |
| redundant binds | **0 %** identical consecutive binds (9,064 looked at); 79 % change pipeline / root signature / heaps vs the bind before | C, BIND_SAME=verify |
| tables reusable across frames | 20.7 % of new tables have the same records as one of the frame before (5.2 % of slots) | C |
| D3D12 calls per draw | not counted (no hook). Estimate from code + counts: SetPipelineState in ~79 % of binds, 1 root-constant set per stage, 0.4 root views, 3.4 CopyDescriptorsSimple (x2 with raw twins), ~1.9 view creations, barriers as needed, the draw: **~8-12 calls a bind**, 6.4 us of runtime+driver time a bind | estimate |
| refresh steps queued by draws | ~20k a frame (table buffer views 12.4k, root SRV tables 3.3k, indirect args 4.4k) = 3.7 a draw -> 5.9k refreshes on the submit thread | A, C |
| command lists / submissions | 215 lists translated a frame; 28.6 title submissions -> 17.3 host submissions (12.4 joined) | A |

## 5. Top causes of per-draw (and per-frame) cost, ranked by frame-time saved

Saving estimates are for the frame (critical chain), not CPU time, assuming the chain shortens by what is
removed from it; anything beyond ~7 ms runs into the THIN ceiling (section 6) unless THIN is cut too.

1. **Buffer refreshes the draws queue, done serially on the submit thread** (lists' steps: refreshes
   16.3 ms + 4.7 ms waiting for the wide workers it spreads them to; chain: "lists' steps" + "a job for
   another thread" + "work spread over threads" ~12.5 ms). 20k steps a frame from table buffer views/root SRV
   tables/indirect args, 5.9k refreshes, 1.7k of them copying nothing; 44 MB/frame moved at only ~2 GB/s,
   i.e. per-range overhead, not bandwidth. With told uploads the ledger already knows what was written:
   skip refreshes of ranges with no tell since the last refresh, and do one copy per buffer per submission.
   **Est. 6-12 ms/frame. Medium difficulty; picture risk (stale buffer) -> needs a verify mode.**
2. **Leftover discovery on the submit thread** ("asking the write watch" 10.1 ms, of it "finding what to
   ask" 7.5; ~283 kernel askings over 142 MB a frame still happen with NATIVE_UPLOADS=1; chain: gathering
   what to ask about 3.9 + asking 1.0). Not per draw. **Est. 4-8 ms/frame. Medium (it is the ledger
   engineer's area).**
3. **Texture refreshes on the chain** ("a texture's refresh" 5.3 ms/frame of the chain; texture refreshes
   8.4 ms/frame all threads; ~25 MB of texture data hashed a frame of which ~0.5 MB changed). Textures the
   draws read are re-hashed per submission. Skip textures the ledger was not told about. **Est. 3-5
   ms/frame. Medium; picture risk.**
4. **Allocation churn and the process-heap lock** (submit: ~5 ms in ntdll heap + ~1 ms waiting on its lock;
   THIN: ~6 ms in heap + ~8 ms waiting; relay ~1.5). Vec/HashMap growth per submission and per list
   (fresh_tables, entry_memo rehash, net_compare, send_copied), all through the diagnostics counting
   allocator into one process heap. Reuse buffers across submissions/lists; a per-thread allocator.
   **Est. 3-5 ms/frame on the chain (+~10 thread-ms on THIN). Easy-medium, low risk.**
5. **Descriptor tables rebuilt for every draw on THIN** (79 % of a bind, 146 thread-ms/frame): any table
   holding a constant buffer is made afresh per draw (CBV alignment), 11k new tables/frame; views are
   re-created per recording (`ListViews` cleared for every new recording: CreateShaderResourceView 11 ms,
   make_at 24 ms), per slot CopyDescriptorsSimple + a COM AddRef (keep ~5 ms), table key hashing 44 ms.
   Not on the chain today, so **~0 ms now**, but it sets the THIN ceiling: a cross-recording view cache
   (key: record words + resource generation) and whole-table copies could cut ~40-60 of THIN's ~245
   thread-ms/frame (~20 %), which is what lets fixes 1-4 show. Medium difficulty, low picture risk.
6. Driver work on the submit thread (Close 2.1, Reset 1.6 + 0.3, ECL 1.4, CopyBufferRegion 0.9): moving
   our own lists' Reset/Close off the submit thread: **est. 2-3 ms**. Low risk.

Not causes (measured): redundant state re-sets (0 identical binds; pipeline/root signature/root
constants/root views already filtered); GPU wait (0.09 ms); Present (the title waits for us, not for the
swap chain); lock contention on the submit thread beyond the heap lock (< 1 ms total).

## 6. Thread-count and core-sibling checks

Live A/B, 20 s phases, one run each (`VICTORY_AB=20,VICTORY_THIN_EXTRA` with `VICTORY_THIN_BASE`), mean
frame ms of each phase (first second of a phase left out), gameplay phases only:

| run | pair (fewer threads / more threads), draws a frame | result |
|---|---|---|
| C: 2 vs 4 | 83.3/54.0 (4.6k), 85.0/64.4 (4.7k/5.5k), 103.6/73.7 (6.0k/6.2k), 109.0/77.1 (6.4k), 115.3/76.8 (6.4k/6.2k) | **2 threads +30 ms (+43 %), 5/5** |
| D: 4 vs 6 | 50.7/51.6 (4.6k/4.5k), 51.1/59.9 (4.7k/5.5k, scene changed), 63.3/68.0 (6.1k/6.2k), 68.3/71.9 (6.4k/6.3k), 70.0/64.5 (5.5k/3.4k, scene changed) | **6 threads no faster**; same-scene pairs 0 to +5 ms *slower* |

Reading: with 4 THIN threads translation has a little slack (it is 89-95 % of their wall time; the
timeline never puts them on the chain); more threads only add CPU contention (8.2 of 16 logical CPUs busy
on 8 cores), fewer make translation the bottleneck at once. The earlier claim "6 vs 4 makes no difference"
holds; "THIN is not critical" holds only at exactly this balance — cutting the submit thread by more than
~5-7 ms will make THIN the limit unless its per-draw cost falls too.

**Core sibling (run E, `tools\sibling-ab.py`, thread affinities only, 12 phases of 20 s):** both phases pin
victory-submit to logical CPU 14; A lets every other thread use CPU 15 (the same core's other half), B keeps
them off 14 and 15. Pairs (A/B ms): 73.8/53.3, 50.9/55.8, 61.1/77.3, 81.1/79.6, 86.2/70.4, 62.4/74.5 ->
**mean -0.8 ms with the core to itself, 3 of 6 faster: no effect visible** above the scene noise (draws
moved by up to 1.6k between paired phases; only 3 frame-rate lines a phase). Pinning itself looks harmful:
at 6.2-6.4k draws E's frames were 77-86 ms against 63-72 ms in run D's 4-thread phases. Affinity is not a
lever. (Low confidence on the sibling effect; it would need ~3x more pairs to see a 3 ms effect.)

## 7. What I could not measure, and confidence

- **No matching PDB for the frozen exe.** `candidate-5080-measure\victory.pdb` has GUID 362b31da..., the exe
  wants bcf6fba0... (MISMATCH); `target\noback\diag` was rebuilt at 19:46 (GUID c253ab32..., also a
  mismatch). Our function names come from fingerprint matching (`tools\fpmap.py`) against a copy of the
  19:46 diag build, which matches its own PDB: of the functions seen, ~60 % exact code matches, ~20 %
  mnemonic-only ("~" prefix), ~10 % by call graph ("=" prefix, "callees N % alike"), ~15 % unnamed
  (`fn_<rva>`). Module attribution (ours/runtime/driver/ntdll) is exact. ntdll, kernel32 and D3D12Core names
  are exact (matching PDBs in the local cache `C:\ProgramData\dbg\sym`; no network). NVIDIA driver has no
  symbols: only module + the D3D12 entry point above it.
- No ETW: kernel tracing needs elevation (xperf: access denied). Waits are classified from user-mode stacks
  (wait syscall stubs), so *who* releases a lock is only known from the timeline (run B), not from samples.
- Sampling: suspend/copy-stack/resume, ~22 Hz per thread, each sample stops the thread ~0.35 ms (~1 % of the
  submit thread's time). +-1-2 % of a thread's time on the big shares, noisier below 1 ms/frame.
- GetThreadTimes and QueryThreadCycleTime agree on relative CPU (ratio 1.38 +- 0.02 on every thread); the
  cycle counter's absolute rate could not be calibrated, so "runnable but not running" (THIN 31-42
  thread-ms/frame) is approximate.
- D3D12 calls per draw are an estimate from code and counts, not a count of calls.
- The sampler window of run A began 30 s into gameplay (some pipeline compiling, 61.9 ms frames, 4.6k
  draws); the meter tables use the scoring window (64.3 ms, 5.5k draws). Shares agree within a few %.
- Run C's per-call times average its 2-thread and 4-thread phases; counts are unaffected.
- Savings in section 5 are estimates from the measured time of each item on the chain, not measured fixes.
- The timeline (run B) adds its own threads (victory-sample, victory-timeline: ~1.5 CPUs while recording)
  and wraps every wait; its 6 frames are evidence for *which threads* the chain runs through, less so for
  exact ms. Its "by cause" split rests on the build's own span names.
- Run E changed the affinity of the title's threads too (both phases alike); restored to all CPUs at the
  end; the game exited normally (no forced shutdown) in every run.
- Confidence: high that the frame is the submit chain and not GPU/Present (meters, sampler and timeline
  agree); high that THIN is near-critical (2-vs-4 A/B, 5/5); medium on the stage split of the submit thread
  (the build's meters; they sum to its measured busy time); medium-low on per-function names (fingerprint
  matching) and on D3D12 calls per draw (estimate).

## Files

- `tools\prof.py` (sampler: modules, thread names, exact CPU, stack copies), `tools\analyze.py` (offline
  symbols and the reports), `tools\fpmap.py` (names without a PDB), `tools\pdbmatch.py`, `tools\meters.py`
  (averages the build's meter lines over a window), `tools\when-gameplay.py`, `tools\sibling-ab.py`,
  `tools\sibling-read.py`.
- Benches: `bench-seriess-5080-gameplay-draw-{prof-a,calls-thinab,timeline-b,thin46-ab,sibling-ab}`;
  `sibling-e.txt` (phase times of run E).
- Data: `prof-a.json`/`prof-a-report.txt`/`prof-a-thin.txt`/`prof-a-submit.txt`/`prof-a-meters-score.txt`,
  `prof-b.json`/`prof-b-report.txt`, `calls-c-meters.txt`, `timeline\draw-b.150.*`, `timeline\draw-b.200.*`.
