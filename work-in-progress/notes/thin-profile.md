# THIN profile: where the four translation threads spend their time, by function (2026-11-29)

Build: the frozen `candidate-5080-measure\victory.exe` (sha256 9ACE5A7E..., round 18c diagnostics). **PDB verified**:
`tools\pdbmatch.py` and `thinan.py` both read RSDS GUID 3fa13622-af92-4984-a0e5-04216e70ba35 age 1 in the exe and in
`victory.pdb` (MATCH). Every name below comes straight from that PDB, **with inline frames** (dbghelp
`SymAddrIncludeInlineTrace`/`SymFromInlineContext`) and file:line. System names come from the local symbol cache
(ntdll, kernel32, D3D12Core). The NVIDIA driver has no symbols, so its time is given by the D3D12 call it serves.
Source was read, not edited, no cargo. Line numbers: `draw.rs`/`descriptor/host.rs`/`list.rs` of
`candidate-5080-graphics-noback\source` (these match the PDB's line table). `host.rs` is the `.bak-r18c` copy (the
live file was edited after the build). All runs used the runner's base env plus `VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3`.
Scene: the runner's indoor prison save, scripted replay, Series S profile, ray tracing off.

**Windows used.** "Heavy" is run B, 100-200 s of the sampler: **6,275 draws, 59.8 ms a frame**, about 10.5k binds.
"Mid" is run B, 30-80 s: 4,549 draws, 51.5 ms. "Thread-ms a frame" means a sample share × frame ms × 4 threads; the
heavy-window wall is **239 thread-ms a frame**. "Per bind" uses 10.4k binds at 6.19k draws (1.68 binds a draw,
run C meter); per draw uses the frame line's draws.

## 0. Answer

The THIN threads spend **239 thread-ms a frame** (heavy window). Of it: on CPU ~160, runnable but not on a CPU ~35-40,
waiting inside translation 30.5, idle (no recording to translate) only 9.7. **70 % of the wall (168 ms, 16.0 µs a
bind) is `draw::State::bind`**; 55 % (133 ms, 12.6 µs a bind) is the descriptor-table walk `State::tables`, inlined in
`bind_rest` at draw.rs:2843. Within the tables, `build_slots` is 79 ms: 6.3 µs a new table, 1.46 µs a slot.

**Top 5 costs on THIN (heavy window, thread-ms a frame), and the change for each:**

| # | cost | thread-ms | evidence (sections 3-7) | change | estimate |
|---|---|---|---|---|---|
| 1 | **Heap allocation churn from per-list containers** | **~31** (allocator 18.3 busy + 9.6 waiting on the process-heap lock + ~3 of rehash work) | `reserve_rehash` 14.8 ms; call sites `tables`' `fresh_tables` 8.8, `defer_refresh` 6.4, `entry_memo` 3.8, `defer_constants` 3.6 (busy+wait). Heap-lock holders when THIN waits: other THIN threads 18 %, `victory-submit` 10 %, `victory-late-wait` 8 % freeing a reset list (`*self.deferred() = Deferred::default()`, `list::recycle drop(_state)`) | `State::reset` (draw.rs:1894 `*self = State::default()`) and `HostList::reset` (host.rs:7061 `Deferred::default()`) throw away every HashMap/Vec for each of 222 lists a frame. Clear them in place (keep capacity), or keep one set per thread and swap. | **−15 to −22**, plus 1-3 ms less heap-lock wait on the submit thread |
| 2 | **Buffer views re-made for every list** | **~25** (make_twinned under make_listed_in 19.2; view_at 2.3; ListViews map 3-4) | 13.4k buffer views made a frame (raw-twin meter) at **1.35 µs each**: 2 × CreateShaderResourceView (view + raw twin), `shadow::find` 3.2, `view_home` 1.3. Texture views are only ~2 ms of it, which is why the texture-view cache bought 1.2 ms. | Cross-list cache for **buffer** views: key = record words + host-copy identity/generation (`shadow::find` result, `view_home` window); check ≈ 0.25 µs | **−10 to −15** (if ≥ 85 % of buffer views recur across lists, as the texture census says views do) |
| 3 | **Driver state and draw calls** | **22.5** (SetPipelineState 10.7; Dispatch 7.0; ExecuteIndirect 4.8) | No redundant state: the bind filter already removes repeats (0 identical binds, earlier run). SetPipelineState is ~1.1 µs a bind; Dispatch ~2 µs a call | **Nothing cheap.** This is NVIDIA's per-PSO and per-dispatch work. Fewer host PSOs, or recording fewer, larger lists, would be the only levers | ~0 now |
| 4 | **Per-draw constant buffers in every table** | **~13.5 direct** (constant_at 8.2: slot hold 5.7 of it; defer_constants 4.0; scratch 1.3) **+ structural** | 15.6k CBV slots a frame (2.5 a draw, 1.5 a bind) at 0.86 µs each. The slot hold is a Mutex + AddRef + `retire_resource` (global `RETIRED` mutex: 2.5 ms of waits). The CBV is why 93 % of new tables are fresh (12.6k a frame) | Bind per-draw constants as a root CBV (or one big dynamic buffer + offset in root constants) instead of a CBV descriptor in the table. This needs shader and root-signature work. The snapshot copy (`defer_constants`) stays; the descriptor, raw twin, staged copies and slot hold go; a root CBV set costs ~0.2 µs. An existing switch, `VICTORY_SLOT_HOLDS=0`, drops the hold's AddRef and retire (~3 ms). It carries the device-loss risk its comment describes | Direct **−5 to −8**. Structural: tables without CBVs can be reused within and across lists, which attacks the 79 ms of `build_slots`. Not measured (needs the census with CBVs excluded) |
| 5 | **Byte-at-a-time key hashing + memo checks** | **~14** (`AddressHash::write` 10.5; `copy_stands` → `placed_texture` → `texture_at` 3.6) | `AddressHash::write` (host.rs:8322-8326 of the r18c source) loops `write_usize` **per byte**. `[u64;4]`/`[u32;3]` keys reach it through `hash_slice`. It costs 5.0 ms in `entry_begin`, 1.7 `entry_end`, 2.2 `make_listed_in`, 0.6 `listed_view`, 0.4 `note_listed`. Each memo hit also takes the global `PLACED_TEXTURES` mutex (0.7 ms waits) | `write()` 8 bytes at a time (a few lines); skip `placed_texture` in `copy_stands` for non-placed records; one `entry()` lookup instead of the 4-6 lookups per slot in `make_listed_in`/`listed_view`/`note_listed` | **−9 to −12** |

Next in line (each measured, each smaller): `tables`' own inlined code 11.9 (record hashing, groups, fresh-table
lookups; no inline frames, see §9); resource **creation** on THIN 9.2: `CreateCommittedResource` from
`copy_texture_region → HostList::upload` (one new buffer per copy; the code's own "shortcut: pool them"),
`read_back`, `batch_place`, 5.5 of it waiting in the driver; pooling would remove ~7-8. Then `shadow::find/lookup` 9.1
(the same view's host copy is looked up again in `buffer_srv`, `readable → buffer_copy` and `execute_indirect`):
carry it through, ~−4. `readable` 20 inclusive (refresh bookkeeping, `buffer_copy`, texture states; mostly per-list obligations that
cannot be shared, see §3).

**What would NOT help (measured):**
- A table memo, by address or by told generation. 0.14 % of new tables repeat at the same address. 21 % share
  records with a table of the frame before, and those tables are fresh because they hold a CBV.
- A texture-view cache alone. Texture views are ~2 ms of the 22 ms of views made.
- More THIN threads. 3→4 helps (run d), but the earlier 4-vs-6 A/B was no faster. THIN is already 14-17 %
  runnable-not-running: the process keeps 8.8 logical CPUs busy on 8 cores. Each extra thread makes every draw dearer.
- Batching descriptor copies (`VICTORY_LIST_BATCH`). CopyDescriptorsSimple is 0.9 ms in all.
- Redundant-state filtering. Already done: Set*Root32BitConstants is 2.0 ms, root signatures 0.2.
- Faster dynamic-slot search. `HostHeap::dynamic` is 4.3 ms with its mutex.

**Sum of 1, 2, 4 (direct), 5 and resource pooling: ~45-65 thread-ms a frame (19-27 % of THIN's wall).** What that
does to the frame: THIN is 2-3 ms behind the submit thread at 6k draws and costs it by core sharing. In R4 one THIN
thread's worth of load (~0.8 CPU) cost the submit thread 3-9 ms of job time. So ~60 thread-ms less is ~1 CPU less load:
**−3 to −6 ms of frame** through contention, more once submit-side cuts make THIN the wall.

**Intervention (run d, section 10):** 4 vs 3 translating threads, live A/B → **−3.9 ms a frame, 6 of 7 pairs**
(like-for-like −3.15). At 3 threads THIN is saturated (97 % occupied). The 4th thread makes each draw ~10 % dearer
on THIN, mostly through the allocator: heap-lock waits ×1.7.

## 1. Method and runs

| run (bench-seriess-5080-gameplay-thinprof-*) | settings on top | what for | result |
|---|---|---|---|
| a | sampler with mass lock-holder probes | first look, tools check | **discarded for numbers.** Freezing ~20 threads per probe stalled the game (probe p90 34 ms, max 96 ms; 140-340 ms frames). Kept as a symbols/tools check |
| **b** | sampler 100 Hz a THIN thread, 200 s, heap-lock owner reads | **the profile** | 80,000 samples; smooth: 59.8 ms @ 6,275 draws (heavy), 51.5 @ 4,549 (mid); median 55.8 ms; clean exit |
| c | `VICTORY_LIST_CALLS=1` (no sampler) | counts (binds, tables, slots, list calls) | 65.3 ms median (meter overhead), 6.19k draws in its heavy window; counts only |
| d | `VICTORY_THIN_THREADS=4;VICTORY_THIN_BASE=3;VICTORY_AB=20,VICTORY_THIN_EXTRA` + sampler, 5 s bins | intervention: 3 vs 4 THIN threads | 4 threads −3.9 ms (6/7 pairs), section 10; median 50.0 ms @ 4,582; clean exit |

Sampler (`tools\thinprof.py`, new):
- It samples only `victory-list-0..3`, round robin, at a fixed 100 Hz a thread.
- Each sample: suspend, `GetThreadContext`, copy the used stack, resume. The stack is walked afterwards by a new unwinder
  over the images' `.pdata`/`.xdata` (`tools\unwind.py`). It handles prolog, epilog, chained and frame-pointer cases and is
  ~20× faster than StackWalk64 in Python.
- **Walk check: 200 of 200 first samples identical to StackWalk64** in run b (199/200 in run a: one walk stopped 3 frames
  early).
- Wait vs CPU: a sample is "waiting" when its leaf is a wait syscall stub, and the class comes from the frames above.
- On every THIN lock-wait sample, the process heap's `RTL_CRITICAL_SECTION` (found from PEB→ProcessHeap; `_HEAP+0x160`
  points at the lock at `+0x2c8`) is read for its `OwningThread`. That one thread is sampled at once ("who holds it").
- Thread stop time: median < 0.1 ms; mean 0.43 ms. The tail is the suspension waiting for a thread to leave a kernel call.
- Exact CPU: GetThreadTimes and QueryThreadCycleTime agree (2.54 vs 2.63 CPUs over 200 s).
- Analysis: `tools\thinan.py` (new) gives the call tree, flat inclusive/self, exclusive cost centres, D3D12 by API (the
  outermost D3D12Core frame, or the source line of our call when the runtime tail-jumps to the driver), allocator call
  sites, callers-of, and heap-lock owners. `tools\thinkeys.py` (new) gives the inclusive pieces of the bind path.

## 2. THIN's wall per frame

| | heavy (6,275 draws, 59.8 ms) | mid (4,549 draws, 51.5 ms) |
|---|---|---|
| wall, 4 threads | 239.2 thread-ms | 206.1 |
| busy (not in a wait call) | 198.9 (83 %) | 162.9 (79 %) |
| of it on a CPU (GetThreadTimes, whole 200 s: 0.635 a thread) | ~160-165 | ~131 |
| runnable, not on a CPU (busy − CPU) | ~35-40 | ~32 |
| waiting inside translation | 30.5 | 20.8 |
| idle, waiting for a recording | 9.7 (4 %) | 22.5 (11 %) |
| busy by module: ours / NVIDIA / ntdll+kernelbase / D3D12 runtime / CRT | 113.1 / 47.7 / 21.5 / 13.7 / 2.9 | 94.4 / 41.7 / 13.1 / 11.1 / 2.6 |
| THIN meter "in translation" (1 s lines) | 224.3 ms, 50.5k list calls, 222 lists, 374 pieces | 195.2, 39.8k, 204, 323 |

Waits inside translation (heavy, ms a frame):

| wait | ms | where and who holds it |
|---|---|---|
| process-heap lock | 9.6 | `RtlpEnterCriticalSectionContended` under the allocator (§6) |
| `aside::Coming::wait` | 4.9 | `HostList::take_coming` (host.rs:7044) at list close, waiting for the aside thread |
| inside the driver: CreateCommittedResource | 5.5 | `shared_buffer` (`copy_texture_region` uploads), `read_back_buffer`, `uav_buffer` |
| `retire_resource` | 2.5 | the global `RETIRED` VecDeque mutex (host.rs:501), pushed by every slot whose hold changes |
| `queue::behind::Lane::lock` | 2.1 | `Lane::wake` (behind.rs:207) after a recording finishes, against the submit thread's serve loop |
| `resource::texture_at` | 1.6 | global `PLACED_TEXTURES` mutex (resource.rs:4125) |
| `HostHeap::dynamic` | 1.0 | the dynamic-slot ring mutex (descriptor/host.rs:2076) |
| `descriptor::views_read` | 0.9 | the VIEWS RwLock (descriptor.rs:1159) |
| other | ~2.4 | `shadow::lookup/loose`, critical sections around resource creation |

## 3. Call tree (inclusive over all call paths, heavy window)

Columns: thread-ms a frame (busy + waiting), µs a draw, µs a bind; "alloc" is the part spent inside the allocator.

```
Recording::run                                   229.4 (198.9 + 30.5)  36.6/draw  21.9/bind  [alloc 15.1 + 10.2 wait]
 thin::translate -> run_plain                    226.8
  list::execute_indirect (5.7k title EIs)        122.9   -> prepare_for -> bind ...; ExecuteIndirect itself 4.8
  State::dispatch (title Dispatch)                43.1   (driver Dispatch 7.0)
  State::dispatch_mesh                            25.5
  State::draw / draw_indexed                       8.4
  list reset/close/recycle                        12.9   (5.2 waiting: aside, Reset/Close 5.0 in D3D12)
 State::bind (all callers, 10.5k binds)          168.4 (150.9 + 17.5)  26.8/draw  16.0/bind  [alloc 12.8 + 9.3]
  bind_rest                                      166.1
   tables (inlined; draw.rs:2843)                132.7 (117.0 + 15.8)            12.6/bind  [alloc 10.8 + 8.4]
    own code (groups, RecordHash, fresh_tables)   11.9 self + fresh_tables growth 5.3
    build_slots (12.6k new tables, 54k slots)     79.4 (71.6 + 7.8)              7.5/bind  6.3 us/table  1.46 us/slot
     make_listed_in (34.2k copies a frame)        36.1  (0.27 us a copy apart from making views)
      make_twinned: a view made                   19.2  (22.0 with make_at's) -> buffer_srv 14.5, buffer_uav 1.2+, textures ~2
        CreateShaderResourceView main+twin 8.1, shadow::find 3.2, view_home 1.3, AddRef 0.4
      view_at (record -> View; VIEWS rwlock)       2.3  (5.0 over all callers)
      ListViews map: hashing 2.2, insert/get 2-3, CopyDescriptorsSimple 0.5, AddRef (list hold) 0.9
     constant_at (15.6k CBV slots)                 8.2  -> keep 5.7 (slot mutex 3.2, retire_resource 2.3), AddRef 0.8, CreateCBV 0.7
     readable (new slots)                          6.3  -> defer_refresh 3.8 (Vec/HashSet growth 2.6)
     defer_constants                               4.0  (Vec growth 1.6 + 1.9 waiting)
     make_at / make_null (~4.4k)                   4.3
     listed_view 2.4, scratch_held 1.3, slot notes ~1
    readable (direct entries + new slots)         20.0 (17.2 + 2.8)  -> Shadow::refresh/defer_refresh 6.3, buffer_copy 1.6, texture::alias 0.9
    entry_begin (72.8k entries, 82 % hits)        13.8  -> key hash 5.2 (byte loop), copy_stands -> texture_at 3.6
    entry_end                                      7.0  -> entry_memo insert/rehash 3.5 (1.3 waiting)
    HostHeap::dynamic                              4.3  (1.0 waiting)
    HostHeap::mirror (direct entries)              1.9
   SetPipelineState (draw.rs:2819, driver)        11.2   1.06/bind
   root_srv_table (3.6k root SRV tables)           9.0  -> raw_at (CreateSRV 1.5), refresh
   Set*Root32BitConstants (2915/2917)              2.0
   early_textures                                  1.9
cross-cutting (inclusive anywhere):
 shadow::find/lookup 9.1 | texture_at 5.8 (1.7 wait) | HostHeap::keep 8.6 (retire 3.0) | defer_refresh 9.0
 hashbrown reserve_rehash 14.8 (6.1 waiting on the heap lock) | COM AddRef/Release 5.1 | CreateCommittedResource 9.2 (5.5 wait)
```

The full trees are in `fault-sites\thin\b-heavy.txt` (top-down tree, flat inclusive and self, merged subtrees of
`bind_rest`/`build_slots`/`execute_indirect`) and `thin\b-heavy-sub.txt` (`make_listed_in`, `entry_begin`,
`readable`, `constant_at`).

## 4. Exclusive cost centres (each sample counted once; heavy; thread-ms a frame)

Rules: waits by class first; then allocator; then D3D12/driver by API and our caller; else the innermost of our
named functions. The 30 largest:

| ms | centre | ms | centre |
|---|---|---|---|
| 18.30 | allocator, all call sites | 4.94 | WAIT aside::Coming (list close) |
| 15.23 | make_listed_in own code | 4.90 | list steps and scratch (defer_refresh/constants) |
| 11.93 | tables own code (inlined) | 4.80 | D3D12 ExecuteIndirect |
| 11.10 | table memo (entry_begin/end) | 4.71 | execute_indirect outside bind |
| 10.40 | driver: SetPipelineState (draw.rs:2819) | 4.65 | view making own code (make_twinned, buffer_srv/uav) |
| 9.67 | WAIT idle | 4.11 | descriptor::view_at / views |
| 9.61 | WAIT process-heap lock | 3.74 | WAIT inside CreateCommittedResource |
| 8.71 | shadow::find/lookup | 3.49 | D3D12 CommandList Reset |
| 8.35 | resource lookups (texture_at, hosted, host_copy) | 3.29 | dynamic slot search |
| 8.15 | CreateShaderResourceView ← buffer_srv | 3.19 | draw/dispatch outside bind |
| 6.96 | driver: Dispatch (draw.rs:4488) | 2.46 | WAIT retire_resource |
| 6.13 | slot holds (keep, retire_resource) | 2.07 | WAIT Lane::lock |
| 5.94 | build_slots own code | 2.06 | CreateUnorderedAccessView ← buffer_uav |
| 5.72 | bind_rest own code (other lines) | 2.06 | readable own code |
| 5.61 | list bookkeeping (keep, first_use, transition) | 5.48 | translate (decoding) |

## 5. D3D12 runtime + driver time by API (heavy; thread-ms a frame; 61.4 busy in all = 26 % of THIN)

| API (our call site) | ms | API | ms |
|---|---|---|---|
| CreateShaderResourceView (buffer_srv 5.6 + its raw twin 2.7, raw_at 1.5, textures 1.2) | 10.95 | ResourceBarrier (barrier_groups 1.0, batch 0.6, ensure_state 0.6, ...) | 3.2 |
| **SetPipelineState** (driver directly, draw.rs:2819; + thunk 0.3) | 10.7 | CreateUnorderedAccessView (buffer_uav 2.0, textures 0.6) | 2.7 |
| Dispatch (driver, draw.rs:4488) | 6.96 | Set*Root32BitConstants (driver, 2915/2917) | 1.7 |
| CreateCommittedResource (5.5 of it waiting) | 5.8 | CopyTextureRegion | 1.6 |
| ExecuteIndirect | 4.8 | Close 1.5, CommandAllocator Reset 0.7 | 2.2 |
| COM AddRef / Release / QI (holds: make_listed 0.9, constant_at 0.8, scratch 0.45, buffer views 0.6) | 5.1 | CopyDescriptorsSimple | 0.9 |
| GraphicsCommandList Reset | 3.5 | CreateConstantBufferView | 0.7 |
| DispatchMesh 0.5, DrawInstanced 0.3, SetGraphicsRootDescriptorTable 0.3, SetDescriptorHeaps 0.2, GetDesc 0.5, GetGPUVirtualAddress 0.2, root signatures 0.2 | ~2.2 | | |

## 6. Allocation: call sites, and who holds the heap lock

Allocator busy 18.3 + waiting on the lock 10.2 (9.6 by the wait classifier). By kind: alloc 17.9, free 6.4, grow
(realloc) 4.2. By our call site (busy + waiting, ms a frame):

| call site | ms | what allocates |
|---|---|---|
| `tables` (bind_rest draw.rs:2843) | 5.96 + 2.84 | `fresh_tables` HashMap growth (insert after each list's reset); small Vecs (`selected`, `all`, `fill`, `half` clone) |
| `HostList::defer_refresh` (host.rs:7717/7721) | 3.85 + 2.58 | `refreshed` HashSet growth, `copies` Vec growth |
| `State::entry_end` (draw.rs:5011) | 1.80 + 2.00 | `entry_memo` HashMap growth |
| `HostList::defer_constants` (host.rs:7691) | 1.70 + 1.89 | `copies` Vec growth (`Step::Fill`) |
| `bind_pipeline`, `root_srv_table` (3268/3302), `batch::Table::place`, `keep`, `close`/`take_coming` | ~2.5 + 0.6 | per-list Vecs/maps |

All of these are containers that start empty for each list: `State::reset` replaces the State, and `HostList::reset`
replaces `Deferred`. Freeing them happens on `victory-late-wait` and `victory-submit` (`list::recycle`, `HostList::reset`).

Who holds the process-heap lock when a THIN thread waits for it (1,607 wait samples, OwningThread read at once):
**56 % already free when read** (holds are µs). Of the held: other THIN threads 18 %, `victory-submit` 10 %,
`victory-late-wait` 8 %, `victory-relay` 3 %, `victory-aside` 3 %, title/audio threads 1 %. Owners were caught in
`RtlpFindEntry`/`RtlpInsertFreeBlock` (NT heap free-list search). Examples: late-wait in `HostList::reset`'s
`Deferred::default()` and `list::recycle`'s `drop(_state)`. THIN in `defer_refresh`, `defer_constants`, `tables`, `entry_end`.

## 7. Locks and waits

See the table in section 2. None but the heap lock is above 5 ms. `aside::Coming::wait` (4.9) is the list close waiting
for the aside thread's refresh list. The Rust mutexes (`RETIRED`, `PLACED_TEXTURES`, `Lane`, dynamic ring, VIEWS rwlock)
total ~8 ms of waits. Rust's futex mutex records no owner, so holders are named from the code: the same lock's other
takers. Those are the THIN threads themselves for `RETIRED`, `PLACED_TEXTURES` and the dynamic ring, and the submit
thread's serve loop for `Lane`.

## 8. Counts a frame (heavy-scene meters; run c for the LIST_CALLS ones)

| count | per frame | per draw / bind | source |
|---|---|---|---|
| draws / binds | 6.19-6.28k / 10.4k | 1.68 binds a draw | frame line; c `bind per frame` |
| list calls translated | 50.5k in 222 lists, 374 pieces | 8.0 a draw | THIN meter |
| table calls / direct entries / made readable again / taken whole | 15.0k / 49.2k / 5.5k / 1.0k | 1.44 table calls a bind | c `descriptor tables` |
| **new tables (built)** | **12.6-12.8k** (93 % hold a CBV, thin-build census) | 1.2 a bind | named-only meter, c |
| slots built in new tables | 54.3k (+3.1k added to reused tables); 72.7k would be the whole ranges | 5.2 a bind | c |
| of them copied from a view made earlier in the list (make_listed) | 34.2k | 3.3 a bind | c |
| made from the title's view (constants, make_at, nulls) | ~20k: CBVs 15.6k, make_at/null ~4.4k | | c, copies meter |
| **views made** (make_twinned) | buffer views **13.4k** (raw-twin meter; 395 of them null twins); texture views ~1.6k (thin-build census: 1.1k objects + 0.5k placed) | 2.1 buffer views a draw | raw-twin meter |
| CBV slots (per-draw constant snapshots) | **15.6k**, 6.5 MB | 2.5 a draw, 1.5 a bind | copies meter (title copies) |
| table entries memo-checked | 72.8k, 82 % hits | | table memo meter |
| root SRV one-view tables | 3.6k | | refresh meter |
| refresh steps queued (table buffer views) | 13.7k (+14.5k already queued) | | refresh meter |
| title ExecuteIndirect / Dispatch-like calls | 5.7k EI (24.9 µs each with meters on) | | c list calls |

**D3D12 calls a frame on THIN (no meter counts calls; this is code path × counts above, low-medium confidence):**

| call | per frame | how |
|---|---|---|
| CreateShaderResourceView | ~47k | buffer views 13.4k × 2 (view + raw twin), CBV raw twins 15.6k, root SRV tables 3.6k, texture views ~1.6k |
| CreateConstantBufferView | ~15.6k | one per CBV slot (`constant_at`) |
| CreateUnorderedAccessView | a few k | buffer UAVs (+ twin) and texture UAVs among the views made |
| CopyDescriptorsSimple | ~90-100k | make_listed copy (+ twin) 34.2k × ~1.5, staged copies: constant_at 2 × 15.6k, make_at 1-2 × 4.4k, raw_at 3.6k |
| AddRef (+ Release later) | ~35k | CBV slot holds 15.6k, buffer views 13.4k, list holds, raw_at 3.6k |
| SetPipelineState | ≤ 10.4k (≈ 79 % of binds change pipeline/root/heaps, earlier BIND_SAME run: ~8k) | ~1.1-1.4 µs each in the driver |
| Set*Root32BitConstants | ~10k (≤ 1 a stage with user data a bind, filtered if same) | |
| Set*RootShaderResourceView/CBV, SetGraphicsRootDescriptorTable | ≤ 4.2k / 3.6k | root views |
| SetDescriptorHeaps, root signatures | ~222 + changes | per list |
| ExecuteIndirect / Dispatch / DispatchMesh / Draw* | 5.7k / ~3.5k / ~1.4k / ~0.5k | c list calls |
| Reset / Close | 222 / 222 | per list |
| **total** | **~230k a frame ≈ 37 a draw ≈ 22 a bind** | |

## 9. Confidence, and what I could not measure

- **Names: high.** The PDB matches. Inline frames are complete except one case: the body of `State::tables`, inlined into
  `bind_rest`, carries **no inline-site record**, so all its own code shows as `bind_rest` at draw.rs:2843. Its callees
  (`build_slots`, `entry_begin`, `readable`, hashbrown) are named. So "tables own code 11.9 ms" cannot be split further
  by symbols.
- **Shares: high for anything ≥ 1 ms a frame.** 40,000 samples in the heavy window; a 1 % share is ±5 % relative
  (±0.12 ms of 2.4 ms). ms-a-frame figures also carry the frame-time mean (19 frame lines, ±2 %).
- **CPU vs wall: medium.** CPU comes from GetThreadTimes over the whole 200 s, not per window. "Runnable not on a CPU"
  (~35-40 ms) mixes core contention with the sampler's own suspensions (mean stop 0.43 ms at 100 Hz: at most ~4 % of a
  thread). The sampler itself runs at above-normal priority and uses ~0.3 CPU.
- **Waits: high for the class, medium for "who".** The heap lock's owner is exact when read (44 % of reads). For Rust
  mutexes there is no owner field; holders are named from the code.
- **Counts: high where a meter exists** (binds, tables, slots, copies, CBV snapshots, buffer views made). **Low-medium for
  D3D12 calls a frame** (no hook: code path × counts). Not counted at all: SetPipelineState calls and barriers. Texture
  views made in this scene: I used the thin build's census from the open world.
- **Estimates in section 0 are arithmetic on measured time × an assumed removal fraction.** No fix was built. The frame
  effect rests on R4's and run d's contention coupling, not on a fix.
- Run a was perturbed by its mass probes and is used only as a tools check. Runs b-d probe one thread at a time.
- Scene: indoor prison save (runner default), replay at 4.4-6.5k draws. Not the open-world Mandy save the earlier
  table-walk figures came from (10.5k walks, 15.4k views).

## 10. Intervention: 3 vs 4 THIN threads in this build (run d)

Live A/B of 20 s phases: `VICTORY_THIN_THREADS=4;VICTORY_THIN_BASE=3;VICTORY_AB=20,VICTORY_THIN_EXTRA`. ON = 4 threads
translate; OFF = the 4th stands aside. The sampler ran through it with 5 s bins; the analysis uses bins wholly inside
a phase, skipping its first 5 s (`tools\abthin.py`).

Frame (phase means, phases ≥ 3,000 draws; each ON phase against the mean of its two OFF neighbours):

| phase | 4 threads | 3 threads | Δ |
|---|---|---|---|
| 7 (like) | 46.5 ms @ 4,460 | 49.5 @ 4,632 | −2.95 |
| 9 (like) | 52.5 @ 5,486 | 54.5 @ 5,380 | −1.95 |
| 11 (like) | 55.7 @ 6,222 | 60.2 @ 6,202 | −4.55 |
| 5, 13, 15, 17 | | | +0.60, −2.50, −5.75, −10.40 (draws differ by 0.9-1.9k) |
| **all 7** | | | **−3.93 ms, 6 of 7 faster**; like-for-like 3: **−3.15 ms** |

THIN in the two sides (sampler, thread-ms a frame; 3-thread phases 5,034 draws, 4-thread phases 5,375):

| | 3 threads | 4 threads |
|---|---|---|
| in translation (busy + waits) | 157.8 → **97 % of the 3 working threads' wall** (saturated) | 186.4 → 87 % of 4 threads; idle 26.5 |
| busy, µs a draw | 27.6 | 30.0 (+9 %) |
| `bind`, µs a draw | 23.2 | 26.5 (+14 %) |
| process-heap lock waits | 7.3 ms | **12.5 ms** |
| `reserve_rehash` (µs a draw) / its lock waits | 2.20 / 4.7 ms | 3.05 / 8.2 ms |
| `retire_resource` waits, `HostHeap::keep` µs a draw | 0.78 ms, 1.02 | 1.88 ms, 1.41 |

Reading:
- **This build's frame depends on THIN capacity.** Taking a quarter of it away costs 3-4 ms a frame at 4.5-6.2k draws.
  R4 measured +1.8 ms (5/6) in the same scene.
- At 3 threads THIN is saturated. At 4 it has ~12 % idle at ~5.4k draws and ~4 % at 6.3k (run b).
- The 4th thread makes **every draw ~10 % dearer on THIN**. The growth is mostly in the shared allocator: heap-lock
  waits ×1.7, `reserve_rehash` +39 % a draw. The global mutexes grow too (`RETIRED` ×2.4).
- So the allocator fix (#1) also takes out the part of THIN's cost that grows with thread count.
- Cutting ~50 thread-ms (≈ one thread's worth at 6k draws) buys THIN about the headroom of a 5th thread without its
  contention. That is why section 0 counts on contention relief, not on THIN's wall, for the frame now.

## 11. Files

- Tools (`fault-sites\tools\`), all new:
  - `thinprof.py`: THIN-only sampler with the fast unwinder, a StackWalk64 self-check, heap-lock owner reads, time bins,
    optional mass probes (do not use: they stall the game).
  - `unwind.py`: x64 unwinder over `.pdata`.
  - `thinan.py`: symbols with inline frames; reports 1-9, `--windows`, `--focus-fn`, `--callers-of`, `--dump`.
  - `thinkeys.py`: inclusive pieces of the bind path.
  - `abthin.py`: A/B phases → pairs, and sampler windows per side.
- Data (`fault-sites\thin\`):
  - samples `a.json` `b.json` `d.json`;
  - reports `b-heavy.txt`, `b-heavy-sub.txt`, `b-heavy-up.txt`, `b-mid.txt`, `b-all.txt`;
  - keys `b-heavy-keys.txt`, `b-mid-keys.txt`; stacks `b-heavy.stacks.json`, `b-mid.stacks.json`;
  - meters `c-heavy-meters.txt`;
  - run d: `d-three.txt`, `d-four.txt` (+ `*-keys.txt`, `*.stacks.json`);
  - runner/sampler logs.
- Benches: `bench-seriess-5080-gameplay-thinprof-{a,b,c,d}`.
