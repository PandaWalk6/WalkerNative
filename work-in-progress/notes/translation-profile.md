# Translation profile: where the drawing commands' translation time goes (engineer TP1, 2026-12-03/04)

Owner's order: make the handling of the game's drawing commands native. This file is the map the other engineers
work from: exactly where the translation threads' (`victory-list-N`, THIN) time goes on the Series X moving route.
Diagnosis only, no fix. Tags: [M] measured (run named), [D] read in the code, [I] inferred, [E] estimate.

Status: runs `tp-prof1-x-city` and `tp-prof2-x-city` read (sections 0-4); `tp-prof3-x-city` (kernel time with the
allocator's purge off) queued. Branch `tprof` (local), builds `tprof-1` (f5b0863), `tprof-2` (6411931).

## 0. Tables first

### 0.1 Translation by kind of call [M] (`tp-prof1-x-city`, `VICTORY_TPROF=1`, `tools\tp\tprof-tp-prof1-x-city.txt`)

Run: Series X, the owner's moving route, build `tprof-1` (branch `tprof` f5b0863), 420 s, complete, exit 0, with
`VICTORY_CRIT_TRACE` + `VICTORY_CRIT_PIECES` and the sampler beside it in 240-330 s. First run of the build folder:
1,282 pipelines pending at play, drained at +68 s. Window: 305 one-second meter lines, 120-535 s after the first meter
line, the sampler's stretch (222-322 s) left out. **The rows sum to 262.7 thread-ms a frame; the THIN meter says 265.2
in the same window** (55,237 calls, 200.7 lists, 374.7 pieces a frame). The meter's own work (kernel samples, census,
flushes) is 2.8 thread-ms a frame, outside the rows.

| kind of call | calls / frame | us / call | thread-ms / frame | share | kernel us / call | kernel ms / frame |
|---|---|---|---|---|---|---|
| ExecuteIndirect, mesh dispatch | 5,337 | 23.29 | 124.28 | 47.3 % | 1.34 | 7.15 |
| DispatchMesh (direct) | 1,291 | 29.36 | 37.90 | 14.4 % | 1.53 | 1.98 |
| Dispatch (direct) | 1,787 | 19.12 | 34.19 | 13.0 % | 0.76 | 1.36 |
| ExecuteIndirect, dispatch | 1,208 | 15.36 | 18.56 | 7.1 % | 0.84 | 1.02 |
| ExecuteIndirect, indexed draw | 330 | 28.44 | 9.38 | 3.6 % | 2.33 | 0.77 |
| ExecuteIndirect, draw | 260 | 34.50 | 8.96 | 3.4 % | 1.87 | 0.49 |
| Draw | 202 | 34.62 | 6.99 | 2.7 % | 1.23 | 0.25 |
| Close (list end) | 201 | 31.52 | 6.33 | 2.4 % | 0.42 | 0.08 |
| DrawIndexed | 128 | 33.70 | 4.30 | 1.6 % | 0.82 | 0.11 |
| CopyTextureRegion | 7 | 369.99 | 2.66 | 1.0 % | 20.79 | 0.15 |
| barrier groups / barriers | 760 | 1.72 | 1.31 | 0.5 % | 0.11 | 0.08 |
| decoding the stream, the loop (between calls) | 55,237 | 0.02 | 1.30 | 0.5 % | | |
| a piece's bookkeeping outside `translate` | 375 | 3.34 | 1.25 | 0.5 % | | |
| graphics tables set | 16,557 | 0.05 | 0.80 | 0.3 % | | |
| Reset (list begin) | 201 | 3.75 | 0.75 | 0.3 % | 0.00 | 0.00 |
| targets | 104 | 5.61 | 0.58 | 0.2 % | 0.20 | 0.02 |
| graphics root constants | 6,761 | 0.09 | 0.58 | 0.2 % | | |
| pipeline set | 5,330 | 0.07 | 0.38 | 0.1 % | | |
| graphics root views | 6,835 | 0.05 | 0.33 | 0.1 % | | |
| clears (RTV 47, DSV 8), copies (buffer 34, resource 6), waits, writes, other state (~27 kinds) | ~10,000 | | 1.6 | 0.6 % | | 0.1 |
| **all** | **55,237** | **4.76** | **262.7** | | | **~13.5** |

Draw-like calls (ExecuteIndirect of all kinds, Dispatch, DispatchMesh, Draw, DrawIndexed) are **244.7 thread-ms, 93 %**;
the ~47,000 state calls (tables, constants, views, pipelines, buffers) are 2.5 ms, 1 %: they only write the list's state
and the work is done at the next draw's bind.

### 0.2 Inside the calls [M] (same run; parts nest inside the rows above, do not add them to the rows)

| part | count / frame | us each | thread-ms / frame |
|---|---|---|---|
| **bind, whole** (draws' `prepare` 170.0 + direct dispatches 29.3 + indirect dispatches) | 9,559 binds | 22.1 | **~211 (80 % of all)** |
| - descriptor tables (`State::tables`) | 15,106 tables calls | 10.0 | **151.2** |
| -- new tables' slots: a view made earlier in the list found and copied (`make_listed`) | 51,917 slots | 0.94 | 48.9 |
| -- new slots made readable (or known ready) | 51,917 | 0.43 | 22.2 |
| -- new slots made from the title's view (`make_at`, constants, nulls) | | | 20.1 |
| -- keys hashed (records' words) and new tables' slots found | 14,353 new tables | | 18.6 |
| -- direct entries (tables read in the mirrored heap) | 67,095 entries | 0.25 | 17.0 |
| -- fresh tables made readable again | 8,148 | 2.04 | 16.6 |
| -- slot notes, groups, the rest, fresh tables taken whole | | | 6.4 |
| - root views | 15,106 | 1.65 | 25.0 |
| - pipeline, half places, picks | 15,106 | 1.11 | 16.8 |
| - early textures picked by index (incl. the early pass and bake uploads below) | 9,559 | 1.27 | 12.2 |
| - memory by address, user data | | | 4.4 |
| - heaps, depth, root signature / twins written | | | 1.2 / 0.6 |
| indirect: argument refresh, batch, window, clamp | 6,337 | 1.18 | 7.5 |
| D3D12 calls themselves: ExecuteIndirect / Dispatch / DispatchMesh / Draw* | 6,337 / 1,600 / 1,291 / 330 | 1.03 / 2.82 / 0.54 / 1.07 | 6.5 / 4.5 / 0.7 / 0.4 |
| prepare outside bind: targets to their states / vertex and index buffers / pipeline lookup | 7,547 | | 3.1 / 1.0 / 0.7 |

### 0.3 The stutter engineer's two gates as rows (steady share) [M] (`stutter-causes.md`)

| part (inside some list's translation) | how often | ms each | thread-ms / frame (mean) |
|---|---|---|---|
| TEXTURES: the heap pass's textures (`heap_buffers` -> `heap_textures`) | once a frame | 10.3 | 10.3 |
| TEXTURES: the frame's early texture pass (`early_textures`) | once a frame | 9.0 | 9.0 |
| TEXTURES: the decoration bake's synchronous uploads | ~0.08 a frame | 33.6 | 2.5 |
| **texture work inside translation, together** | | | **21.8 (8.3 %)** |
| PIPELINE WAIT (`pipeline::make::wait`, budget `VICTORY_PIPELINE_WAIT_MS=500`) | rare | up to 500 | 1.3 |
| a list's close waits for the heap's views found aside | ~1 a frame | 0.65 | 0.65 |

Each texture pass lands whole on ONE list (the first that binds the heap that frame), so it adds 9-10 ms to that list's
translation every frame; the bake and the pipeline wait add 34 ms and up to 500 ms to one list when they occur.

### 0.4 Repeats against the frame before [M] (census, 163 frame pairs; share of the counted frames' translation time)

| key (one-for-one match against all calls of the frame before) | all calls: time / count | ExecuteIndirect mesh (time) |
|---|---|---|
| the call's own words | 64.6 % / 49.4 % | 42.6 % |
| + the state the list's calls set before it (pipeline, tables, constants, views, buffers, targets ...) | **1.8 % / 1.8 %** | 0.0 % |
| + state, root view addresses left out | 1.9 % / 1.8 % | 0.0 % |
| kind + state without tables, root constants, root views and the call's own words | 92.2 % / 91.8 % | 97.6 % |

Graphics-table calls repeat their words 0.0 % (the title's table handles are new every frame), root view addresses 97.4 %,
graphics root constants 54.8 %, pipeline sets 97.7 %. So **the same call with the same arguments and state recurs for
1.8 % of the time**: a cache keyed by what the title passes cannot remove more. Whether the tables' CONTENTS recur is
measured by run `tp-prof2-x-city` (keys with the tables' records hashed instead of their handles; section 3).

### 0.4b Run 2 `tp-prof2-x-city` [M] (build `tprof-2`, 6411931: census of tables, the longest list, clamp passes)

Series X route, 420 s, complete, exit 0; cold start (1,290 pending, drained +64 s); read 120 s on (401 lines). Rows sum
260.0 thread-ms a frame (THIN meter 272.5: the census's own work inside the pieces, 13.6 ms a frame, is the
difference; it is taken off the rows). The table by kind agrees with 0.1 within 2-3 % per row (`tools\tp\tprof-tp-prof2-x-city.txt`).

**Tables census** (census frames only: the counts below are per census frame; the census is in 2 of every 64 frames):

| tables bound a frame | count | slots (up to the last read) by what they hold |
|---|---|---|
| read in the title's mirrored slots | 12.0k | placed buffer 637k, buffer views 222k, textures 193k, placed textures 132k |
| made, holding a constant view | 24.3k | (made tables together:) placed buffer 183k (35 %), textures 137k (26 %), |
| made, past the mirrored range (no constant view) | 1.2k | placed textures 103k (19 %), buffer views 69k (13 %), constants 39k (7 %) |

| `State::tables` calls by what their tables are (census frames) | calls | us each | ms a frame |
|---|---|---|---|
| a table made with **placed buffer views** (per-draw data by address) | 14.9k | 10.1 | **151** |
| a table made with constant views, no placed buffer view | 0.46k | 11.8 | 5.4 |
| a table made of long-lived views only | 0.23k | 7.3 | 1.7 |
| every table read in the mirrored slots | 0.57k | 1.8 | 1.0 |

- **Tables changed between our bind and the end of the list's translation: 47 of 37.5k (0.13 %)**: the title has written
  its tables before we read them (our read is late: the list is closed when most of it is translated).
- **Repeats by what the tables hold** (keys 5 and 6: state without table handles + the records the bind read):
  **4.8 % of the time (5.6 % without the call's own words); ExecuteIndirect mesh 0.0 %, DispatchMesh 0.0 %,
  Dispatch 9.2 %.** The binds' tables hold new records every frame (per-draw placed buffer views at new addresses).

**Clamp passes in front of indirect executions** (every frame, `VICTORY_INDIRECT_BATCH=2` of the base set):

| per frame | count | cost |
|---|---|---|
| records taken from an open batch (no pass) | 6,259 of 6,438 | |
| batches opened (a pass each: compute dispatch, barriers) | **179** | 14.4 us each, 2.57 thread-ms |
| windows clamped / records clamped on their own | 0 / 0 | |
| batch ended by: the title waiting after a dispatch / another host list or a record it cannot take / a draw whose shaders store / a copy | 103 / 32 / 14.8 / 0.4 | |
| pipeline set again with only our pass (or a new host list) between / another pipeline | 249 / 2,823 | SetPipelineState ~3.6 us [E] |
| root signature set again after our pass (or a new host list) / another | 230 / 1,143 | |

**The frame's longest list, by the meter** (every frame's lists by time, the longest kept; 8,960 frames of >= 20 lists):
**32.9 ms** (the frame's 198 lists 247.6 ms). By kind: ExecuteIndirect mesh 21.2, DispatchMesh 4.7, Dispatch 3.9, Draw
1.1, EI indexed 0.5, Close 0.5, EI dispatch 0.5. Inside: descriptor tables 18.4 (views copied 5.9, direct entries 2.9,
made readable 2.9, made from the title's view 2.3, keys 2.2, fresh again 1.6), **texture passes 7.1** (heap pass 3.1 of
the frame's 4.4 in this window, early pass 2.0, bake 2.0), root views 5.0, pipeline wait 1.5 (mean; rare, up to 500 ms),
pipeline and picks 0.9, clamp 0.7, the D3D12 ExecuteIndirect 0.6.

Texture passes' own kernel time (thread kernel time read at both ends of each pass): heap pass 0.62, early pass 0.57,
bake 0.11 ms a frame: **1.3 of the ~21 ms of kernel time**. Process page faults (meter, once a second): median 1,441,
mean 1,700 a frame.

### 0.5 From the existing moving-route trace `st-trace1-x-city` [M] (chainscan-7, `tools\tp\pieces.py`)

10,745 gameplay frames (>= 20,000 translated calls, after 60 s); frame mean 55.6 ms, median 47.4.

| per frame | value |
|---|---|
| pieces / calls / lists | 397 / 54,269 / 233 |
| translation wall / on a processor (6 threads) | 257.6 / 228.8 thread-ms (89 %) |
| per call wall / on a processor | 4.75 / 4.22 us |
| calls by class | tables and root arguments 36,098; indirect 7,055; pipelines set 5,286; dispatches 3,088; other 1,536; barriers 834; draws 321; copies 49 |

A least-squares split of each piece's processor time over its calls by class has R^2 0.21 only (pieces carry texture
passes and pipeline waits that the counts do not see) and gives table and root-argument calls 3 us each, which the code
contradicts (they only write the list's state; their work is done at the next draw's bind, [D] `draw.rs`
`set_table`/`set_view`/`set_constants`): **not usable as the table by kind**; the meter is.

**The longest list of each frame [M]:** 27.9 ms wall (median 22.4, p90 44.1), 19.2 ms on a processor, against a mean
list of 1.09 ms; 3,937 calls (median 4,198): indirect executions 665, dispatches 76, draws 5, pipelines set 262, table
and root-argument calls 2,905, barriers 7, copies 1, other 17; 15.1 pieces on 1.25 threads; 4.86 us a call on a
processor. The title records it in 4.3 ms (begin -> close, median); our translation ends 22.2 ms after its close
(median; p90 45.9). It holds 10.4 % of its frame's translation. By minute its size follows the scene (2,345-5,506 calls).
The same reading of `tp-prof1-x-city`'s trace (7,500 kept frames, `tools\tp\pieces-tp-prof1-x-city.txt`): longest list
30.2 ms wall (median 26.0, p90 46.1), 23.6 on a processor, 4,872 calls (indirect 799, dispatches 103, pipelines set
369, table/root calls 3,570), 18.4 pieces on 1.35 threads, translation ends 28.4 ms after the title closes it.

## 1. Where the time is spent inside the expensive kinds [M] (sampler, `tp-prof1-x-city` 240-330 s, `tools\tp\thinan-tp1.txt`)

67,500 stack samples of the six threads (125 Hz each; each sample stopped a thread 0.24 ms), 90 s, 49.7 ms frames.
Thread wall 299 ms a frame: busy 218.6, idle for work 61.9, waiting inside translation 17.8.

| busy, by module of the leaf frame | thread-ms / frame |
|---|---|
| ours (victory.exe) | 145.6 |
| NVIDIA user-mode driver | 43.1 |
| D3D12 runtime (D3D12Core) | 14.9 |
| system (ntdll, kernelbase: kernel-call stubs, SRW locks) | 8.8 |
| C runtime (memcpy, memset) | 6.3 |

The four top kinds (ExecuteIndirect mesh and dispatch, DispatchMesh, Dispatch: 215 thread-ms) are the same work: the
**bind** (`draw::State::bind` -> `bind_rest` -> `tables` -> `build_slots`). By cost centre (exclusive, ms a frame):
- **descriptor tables and views ~90**: `bind_rest` own lines 26.2 (the table key's walk over every slot's record,
  inlined), `make_listed_in` 20.5 (the per-list map of views already made, a copy per slot), the table memo
  (`entry_begin/end`) 12.9, `build_slots` own 9.7, `CreateShaderResourceView` 13.9 in the runtime+driver (of it
  `buffer_srv` 7.0: buffer views made per draw), view lookups (`descriptor::view_at`) 4.1, dynamic slot search 3.3,
  slot holds (`HostHeap::keep`, `retire_resource`) 4.3, COM AddRef/Release 5.1;
- **resource state and obligations ~35**: `shadow::find/lookup` 10.9 (the host copy of a buffer by address), resource
  lookups (`texture_at`, `hosted`) 8.9, list steps and scratch (`defer_refresh`) 6.6, list bookkeeping (`keep`,
  `first_use`, `transition`) 5.5, `readable` 4.2;
- **the driver for the commands themselves ~25**: `SetPipelineState` 11.2 (called directly from `bind_rest`
  draw.rs:4530), `ExecuteIndirect` 5.3, `Dispatch` 3.5, `ResourceBarrier` 3.0, `Close` 2.3, root constants 1.4;
- textures picked by index 7.2; decoding the stream (with what is inlined into `translate`) 8.8; allocator (mimalloc) 6.1
  (2 %, no lock waits); hashing is inside the table key walk and the memo (no separate centre at this build).

**Locks, waits inside translation (17.8 ms a frame):** `texture::ahead::wait_or_take` (a texture's upload ahead in
flight) 4.3; `shadow::loose` 1.8; `resource::texture_at`'s mutex 1.1; `descriptor::views_read` 0.9; `HostHeap::mirror` /
`queue` / `dynamic` 1.8 together; `retire_resource` 0.7; creating committed buffers in the driver 1.2; the rest small.
No spinning. **Shared atomics** per draw (read in the code [D]): `list::count_draw` (DRAWS), `draw::DRAWN`/`DISPATCHED`,
`crate::frame` reads; not separable in the samples (no centre above 0.3 %).

**Kernel time [M + I]:** `GetThreadTimes` over the sampler run: **21.9 thread-ms a frame kernel**, 188 user. Of it:
- in system calls (samples whose leaf is a non-wait kernel-call stub): 5.0 ms, of which **2.3 the meter's own**
  `GetThreadTimes` and 0.6 the trace's cycle reads; the game's own: `NtGdiDdDDICreateAllocation`/`DestroyAllocation`/
  `MapGpuVirtualAddress` (read-back, shared and UAV buffers made by `Host::shared_buffer` / `read_back_buffer` /
  `uav_buffer`) ~1.2, `NtGdiDdDDIGetDeviceState` 0.42 (`GetDeviceRemovedReason` from `descriptor::host::device_removed`
  on the bind path), mimalloc decommits (`NtFreeVirtualMemory` from `_mi_prim_decommit`) 0.35;
- context switches of the six threads: 207 a frame (693 a second each), ~1 ms [E];
- **the rest, ~14-16 ms, is kernel time outside system calls**: page faults are the remaining source (the process takes
  2,260 a frame, 45,000 a second) [I]. By kind of call (tick samples, 0.1): ExecuteIndirect mesh 7.2 ms, DispatchMesh 2.0,
  Dispatch 1.4, EI dispatch 1.0, EI draws 1.3, draws 0.4, CopyTextureRegion 0.15 (21 us each). Runs `tp-prof2` (the
  texture passes' own kernel time) and `tp-prof3` (mimalloc never giving memory back) test where the faults come from.

## 2. What repeats from one frame to the next [M] (sections 0.4, 0.4b)

- The same call with the same arguments and the same state words: **1.6-1.8 % of the time** (both runs).
- With the tables' handles replaced by what the tables hold (their records, hashed at the bind): **4.8 %**;
  ExecuteIndirect mesh and DispatchMesh **0.0 %**, Dispatch 9.2 %. A cache of whole binds across frames can remove at
  most ~12 thread-ms a frame.
- What does repeat: the call words of most kinds (DispatchMesh 97 %, ExecuteIndirect draws 99 %), root view addresses
  97 %, pipeline sets 97 %, and the kind with its pipeline, targets and buffers 92-93 %. Title table handles never
  repeat (new ring slots every frame); the records in them change because the per-draw placed buffer views point at
  new data every frame. So caching by content helps only for the parts that are not per-draw: root views (97 % of
  addresses repeat) and the long-lived views copied into every new table.

## 3. The longest list [M] (0.4b, 0.5)

The frame's longest list is the deferred geometry pass (`MS_VS_Transform*` + `PS_*Deferred*`, `MSNC_VS_TransformSkin*`,
vehicles; big-lists.md and the slow-piece lines): ~4,000-5,300 calls, ~670-800 indirect mesh executions, 260-370
pipeline sets, one recording on one thread (1.25-1.35 threads over its pieces). By the meter 32.9 ms a frame; by the
trace 28-30 ms wall, ending 22-28 ms after the title closes it. Its time: tables 18.4 (56 %), texture passes 7.1 (22 %),
root views 5.0, pipeline wait 1.5, the rest ~1. **Why it is not split:** `VICTORY_SPLIT_BIG` exists and was measured
on this route tonight by the lead: worse (median 39.7 -> 42.8 ms; the machine is saturated, a second thread is not
free); some lists are never split (waits for memory values, bakes). **Why it is not shortened:** it is the frame's
largest pass and every one of its executions binds anew (tables with per-draw placed views); and the frame's texture
passes land on it (the first list that binds the view heap each frame): 70 % of the heap pass's time is on the longest
list.

## 4. Ranked removal candidates (thread-ms a frame of ~260; measured parts, estimates marked)

| # | what (where) | measured part | could remove [E] | of the long list | risk to the picture | how verified |
|---|---|---|---|---|---|---|
| 1 | **root views memo across lists** (`draw::State::root_srv_table` / `root_uav` / `root_view_memo`): keyed by host copy + offset + size; the per-list memo hits 14.6 %, addresses repeat 97 % | 24.7 | 10-18 | 2-4 of 5.0 | low-medium (host copy moved or remade; each list keeps its refresh) | tprof parts, told/card checks, captures |
| 2 | **long-lived views copied into every new table** (`descriptor::host::make_listed_in`, `build_slots`): one host descriptor per (resource, view) kept across lists, copied in batches | 48.9 (52k slots at 0.93 us; map 20.5) | 15-25 | 3-4 of 5.9 | low-medium (resource lifetime, generation) | tprof tables parts, checks, captures; TB1's bench |
| 3 | **placed buffer views out of the tables** (per-draw argument block, binding-rewrite-design 14.8) | tables with placed views 151 | 60-90 | 10-12 of 18.4 | high (translator, bounds of per-draw data) | weeks; verify mode + pictures |
| 4 | **texture passes inside translation** (`heap_buffers` -> `heap_textures`, `early_textures`, bake uploads): skip textures not told written | 21.7 | 10-20 | 4-7 of 7.1 | medium (stale textures) | texture engineers' checks; the passes' rows |
| 5 | **kernel time inside calls** (tick samples: 13.5 run 1, 21 run 2; texture passes 1.3; system calls ~2; the rest outside system calls) | ~13-21 | ? (run 3: allocator purge) | | | `tp-prof3-x-city` |
| 6 | `GetDeviceRemovedReason` on the bind path (`descriptor::host::device_removed`) | 0.4 | 0.4 | | none | sampler |
| 7 | `VICTORY_INDIRECT_BATCH=4` (Mandy, foxhound PR #553): we already run 179 passes a frame (their after); passes 2.6 + forced re-sets ~1.5; its case (draws that store) ends 15 batches | 2.6 (+1.5) | <= 0.3 | < 0.1 | low | tprof clamp rows |

Not candidates (measured): the index-for-index mirror (closed: driver limit 1,000,000; and tables of long-lived views
only carry 2.7 ms); native binding (-1 %); state calls (1 %); decoding (0.7 %); the allocator (2 %, no lock waits);
whole-bind caching across frames (<= 4.8 %); D3D12 recording calls themselves (~12 ms).

## 5. Item 1 built: one-view root SRV slots kept across lists (`VICTORY_ROOT_MEMO`), and item 6 (`VICTORY_REMOVED_EVERY`)

The lead's decisions after section 4 (2026-12-04): item 7 closed; item 4 with the texture engineer; item 2 to TB1 with
TN1; item 3 to TN1 (design, bench probe); items 1 and 6 to TP1.

**Where a root view bind's time is [M]** (sampler subtree, `tools\tp\thinan-tp1-rootviews.txt`): the root views part is
24.7 thread-ms a frame (1.62 us a stage, 2.55 us a bind). One-view SRV tables (`State::root_srv_table`, the default form
since `bounded_root_srvs`) are 10.6: `CreateShaderResourceView` 2.0, the slot's hold (`HostHeap::keep`: a mutex and an
AddRef) 1.2, the rest of `raw_at` 0.8, `shadow::find` 1.6, the dynamic slot 1.0, the refresh obligation 0.9, the per-list
maps 1.4. The other ~14 are the root CBVs (`root_view_memo` -> `root_view`, inlined into `bind_rest`): the lookup, the
refresh obligation, fills of constants not 256-aligned. `shadow::find` already has a per-thread memo
(`VICTORY_QUICK_FIND`, on). So the memo's reach is the view-making and slot of the SRV tables plus a lookup:
**realistically 5-8 thread-ms, not the 10-18 first estimated** (sent to the lead before building).

**What it does** (commit 3565538, `draw.rs` `root_memo`, `State::root_srv_table`): the view of a one-view table is made
once in a dynamic slot kept for the process; every list that binds the same view takes that slot. Key: the host view
heap (its address and its first title slot), the host buffer, the view's first byte, its length, its bias, or a view of
nothing. Each list still finds the host copy and still brings it up to date (the refresh obligation is the list's own).

**What could make a kept slot wrong, and what is done:**
| hazard | handling |
|---|---|
| the host copy moved or remade (another copy for the same title range) | another buffer, so another key; the old entry is let go when its copy is gone |
| the copy let go by the room rule or the sweep | its entry's `Weak` is dead: let go a few at a time (every 64th slot made): the slot's hold on the buffer is retired through `retire_resource` (a submission running may still read it), the slot is never used again (leaked, counted) |
| a different stride or format behind the same address | none exists for a root SRV: the view is raw (no stride, no format), the same for any |
| the in-place arena against copied memory | the arena's buffer is another buffer: another key |
| the slot written by someone else | a kept slot is taken from the dynamic slots and never given back, so nothing else is put in it; the check mode looks that it still holds its key's buffer |
| the title's heap remade at another's address | since 6b4489a the key holds the host heap's number (`memo_id`, never given twice), not its address |
| too many slots | at most 32,768 kept; past that, lists make their own slot as before (counted) |

`VICTORY_ROOT_MEMO=check`: every list makes its own slot and binds it as before (the picture cannot change); the memo is
asked beside it and its slot must hold the buffer of the list's view (DIFFERENT counted; must read 0). Follows
`VICTORY_AB` by name (safe between lists: a list keeps whichever slot it took). Parts in `VICTORY_TPROF`: SRV tables
whole, their misses, root CBVs whole, and the memo's counts: before/after per bind.

**Item 6:** `VICTORY_REMOVED_EVERY=<n>` (1 unless given; follows `VICTORY_AB`): the texture passes ask
`GetDeviceRemovedReason` (a system call, 0.42 thread-ms a frame) at every n-th texture made ready on a thread instead of
at each; a removal is then named within n textures of the one that did it.

Runs: build `tprof-3` (3565538, own target folder `target-tprof`); `tp-tb-memo1-x-city` (TB1's bench at route 150 s,
`VICTORY_AB=10,VICTORY_ROOT_MEMO,VICTORY_REMOVED_EVERY`), then `tp-rvcheck-x-city` (route, `=check`, told and card
checks, captures) on build `tprof-4`.

**Bench `tp-tb-memo1-x-city` [M]** (tprof-3; frame 4026, 200 lists, 74,429 calls, 6 threads, 30 paired rounds a phase;
the bench's own load rule called the machine "disturbed"; `bench-tp-tb-memo1-x-city\tbench\`):
- `VICTORY_ROOT_MEMO` on - off: **-18.45 thread-ms (-4.7 %), 95 % interval -27.4 .. -9.5**, -0.25 us a call.
- `VICTORY_REMOVED_EVERY=32`: +7.3 thread-ms, interval -7.9 .. +22.5: not resolved (keep 1).
- Per bind (timed loops, ms a loop off -> on): the root views part 37.3 -> 9.6 (**1.90 -> 0.49 us a stage bind**);
  `root_srv_table` 35.3 -> 7.5 (**3.50 -> 0.74 us a call**, 10,083 a loop); its per-list miss 32.5 -> 4.6 (3.9 -> 0.55
  us, 8,323 a loop, all found across lists with the memo on).
- **Side effect:** "tables: keys hashed and new tables' slots found" +13 .. +26 ms a loop with the memo on: single
  slots kept for the process, scattered through the dynamic slots, cut the free runs the tables need (the slot search
  scans further). Fixed in 06d2242: kept slots come from blocks of 2,048 (build 4).
- For moving per-draw placed buffer views into root views (`=2`): those views point at new offsets every frame (0 %
  repeat by content, 0.4b), so each would be a miss (0.55 us made with the memo's path) rather than a 0.74 us hit.

**The reviewer's findings on 3565538** (`E:\crash\gptlong.md`), closed in 6b4489a: kept slots keyed and let go by the
host heap's NUMBER (`HostHeap::memo_id`, never given twice) instead of its address (a heap made later at a gone heap's
address could have been handed an old slot number, and the sweep could let one go in the new heap); the check compares
a signature of the exact view, which the heap marks when the memo makes it and clears at any later write, instead of the
buffer held only (two ranges of one buffer passed). Unit tests: a heap at an old heap's address, two ranges of one
buffer, a slot never made against a view of nothing (`draw::root_memo::tests`, run with build 4).

**`tp-prof3-x-city` [M]** (tprof-2, mimalloc's purge off the whole run, census off): warm (0 pending), 29.1 fps, but
35.9k calls a frame against 55.9k: another moment of the route. Kernel time a call did not fall (ExecuteIndirect mesh
2.20 us against 1.98 / 1.34); process page faults median 569 a frame against 1,441. Not a measurement of the allocator:
build 4 makes the purge delay follow `VICTORY_AB` so one run can pair it.

## 6. `tb-play1-x-city` (HASH_WORDS=1 from the start) against `tn-eq0-x-city` [M] (lead's request, 2026-12-04)

Read with `tools\stability.py` (presents, from each run's scored start) and `tools\tp\thin-per-call.py` (the
`VICTORY_THIN` meter lines from the scored start, 642 lines each). Both runs: told and card checks, captures.

| | tb-play1 | tn-eq0 |
|---|---|---|
| build, start | chainscan-7, warm; `VICTORY_HASH_WORDS=1`, `VICTORY_CRIT_METER=1` | tnative-3, cold (473 pending, drained +42 s) |
| draws a frame (result.json) | 7,089 | 6,041 |
| list calls a frame | 52,646 | 47,101 |
| translation thread-ms a frame | 268.9 | 255.0 |
| **thread-us a call** | **5.11** | **5.41** |
| native median / p95 / p99 ms | 54.1 / 99.3 / 167.3 | 51.0 / 87.1 / 156.7 |
| frames over 50 / 100 ms | 65.8 % / 4.93 % (552) | 53.2 % / 3.07 % (366) |
| longest | 847 ms at 579 s | 645 ms at 342 s |

Not a pair: different builds, cache folders, warm against cold, the crit meter on one side, and 17 % more draws and
12 % more calls a frame on tb-play1 (another load of the same route). Per call tb-play1 is 5.5 % cheaper; per frame it
translates 5 % more and presents worse. What `HASH_WORDS=1` is worth must come from a paired switch (TB1's bench), not
from these two runs.

## Method

- Branch `tprof` (worktree `candidate-5080-tprof`, from `chainscan` 10dc357), commit dfeeee6: `VICTORY_TPROF=1`
  (diagnostics, default off), new file `crates\victory-gpu\src\tprof.rs`, hooks in `list\thin.rs` (`translate`,
  `Recording::run`), `list.rs` (`execute_indirect`: the argument kind), `draw.rs` (`TableSplit`, `prepare_for_once`,
  the D3D12 draw/dispatch/mesh calls), `copystep.rs` (`BindSplit`, `EiSplit`).
  - every call of the stream: the time-stamp counter before and after, into a per-thread table by kind (the op code;
    ExecuteIndirect by argument kind), flushed into shared totals once per piece; the time between calls (decoding,
    the loop) and a piece's bookkeeping outside `translate` are rows of their own, so the rows sum to the threads'
    translation time;
  - parts inside calls on the same counter: bind (7 parts), ExecuteIndirect (7), tables (11 + counts), prepare (4),
    the D3D12 Draw/Dispatch/DispatchMesh calls;
  - kernel time by kind: every 8th call of a kind that records host commands, `GetThreadTimes` before and after
    (charged a clock tick at a time: unbiased over many calls); an empty pair every 16th piece gives the reads' own
    kernel time, which is taken off;
  - repeats from one frame to the next (`VICTORY_TPROF_CENSUS`, every 64th frame pair): per call four keys (its words;
    + the state the list's calls set before it; the same without root view addresses; the kind + the state without
    tables, root constants and root views), matched one for one against the frame before's on a thread of its own.
  - Own cost: per call two counter reads (~10-20 ns); the kernel samples, the census and the flushes are timed and
    reported as the meter's own line (outside the rows).
- Sampler: `tools\tp\thinprof_tp.py` (a copy of TH's `thinprof.py`: suspend, copy the stack, resume, ~125 Hz a
  thread; plus the process's page faults and every thread's context switches over the window), analysed by
  `tools\tp\thinan_tp.py` (TH's `thinan.py` + kernel-call stubs at the leaf, time by list method). Not ETW.
- Trace: `VICTORY_CRIT_TRACE` + `VICTORY_CRIT_PIECES` (serial-stages.md), read by `tools\tp\pieces.py`.
