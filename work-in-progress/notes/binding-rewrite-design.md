# Binding rewrite: bind per draw the way a native PC renderer does (design + step 1, 2026-11-29)

**Latest (engineer TN1, 2026-12-04, section 17):** native binding (`=1`) was made A/B-able as a whole switch
(`VICTORY_AB=..,VICTORY_BIND_NATIVE`, branch `tnative`) and measured on Series X: on TB1's frozen-frame bench it is
**-0.98 % translation (95 % interval -2.2 % .. +0.3 %)**; it moves ~10 ms a frame from CBV slots to root-CBV binds
rather than removing it. Table sharing alone: 0 per call on the X route. **Closed:** a host heap mirroring the title's
index for index (this driver takes exactly 1,000,000 shader-visible descriptors; the binder's pool spans ~915k slots up
to 1,245,183 and arrives as byte copies). **Open:** black (and lighter) tile-shaped ground in
shade, seen at `=0`, stock and probably `=1`: a tiled-lighting classification fault, not the binding form (section 19,
with the run and reading steps to take it up; parked 05:20 at the owner's order).

Engineer T, branch `bind-rewrite`, tree `candidate-5080-bind\source` (paths below relative to `crates\`; line
numbers of that tree after step 1). Build installed in `candidate-5080-bind\victory.exe`. Switch: `VICTORY_BIND_NATIVE`.

## 0. Summary

- **Today every draw builds its own descriptor table because the table holds the draw's constant buffer.** 93 % of
  the ~12.6k new tables a frame hold a CBV (census, `thin-table-cache-notes.md` §9 / `bench-mandy-thin-cache-ab`:
  16,213 of 17,298 new tables, 93.7 %), and the table key also holds the title table's own address, which is a
  per-draw ring slot (0.14-0.17 % of new tables repeat at the same address). So a table is never found again.
- **Chosen design: table CBVs become root CBVs** (bound by GPU address with `Set*RootConstantBufferView`), so a
  table holds only SRVs/UAVs/samplers, is keyed by what it holds (not where the title put it), and repeats.
  Step 1 (built, measured, section 5) does this end to end for every pipeline whose CBV reads are at fixed places
  and whose root signature fits (2,465 shaders; 60 fall back): **new tables -31 to -33 %, slots made -25 to -38 %,
  CBV descriptors -100 % for those stages, THIN -23 thread-ms a frame at 6.2k (prison) and 9.6k (open world) draws,
  frame -1.3 ms (prison S, 16 of 17 pairs) / -3.4 ms (open world S, checks on, not resolved)**; pictures and the
  told/card checks clean. Step 2 shares those CBV-free tables across lists and frames (persistent content-keyed
  tables: the remaining new tables and most views made), step 3 drops the snapshot copy where alignment allows.
  The game's own binder (Ghidra Q2, section 3.4) confirms the cause and supports the choice.
- **Step 2a (section 9-10): the step-2 premise does not hold as designed.** Content-keyed tables recur across lists
  and frames for only 4-5 % of the new tables, because 82-86 % of the slots still made are placed buffer views at
  per-frame addresses; without them ~99 % of the new tables would match an earlier one. 2b not built; next: placed
  buffer views out of the tables (step 5, measured), then step 3.
- Rejected: a cache of CBV-holding tables (dead end, measured), buffer-view/table caches with the CBV in the key
  (dead ends), a bindless indirection (the shaders already are bindless; the cost is not the binding model but the
  per-draw table copies), root SRVs for per-draw buffers (no bounds: device-removal risk the code already avoids).

## 1. How binding works today (file:line)

**Title root signature -> host root signature.** The title's root signature object (`victory-gpu\src\root.rs`) is
only serialized for the title's API; it does not shape the host's. The host root signature is derived from the
*translated shaders* of each pipeline (`victory-gpu\src\pipeline\host.rs:600-744`, `HostPipeline::new`), stage by stage:
- user data (the console's user SGPRs: root constants, table addresses, our words) as **root constants** `b0
  space 0`, `user_data_dwords` of them (`pipeline\host.rs:617-631`);
- the title's root CBVs as **root CBVs** `b<param> space 1`; root SRVs/UAVs as one-view tables (bounded) unless
  `VICTORY_ROOT_SRV_DIRECT=1` (`:632-708`, `bounded_root_srvs` `:480`);
- static samplers; flags `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED` (`root_signature`,
  `:1203`).
No descriptor table is declared at all: the translated code is **bindless (SM 6.6)**. A descriptor the console code
loads from a table is read as `ResourceDescriptorHeap[(user-data table address + offset) >> 5]`
(`victory-shader\src\emit\lower.rs` `heap_index`, `handle`; scheme in `emit\mod.rs:14-24`). A "table" on the host is
therefore just a run of heap slots whose first index (x 32) is written into the stage's root constants.

**Where tables and views are built (per bind, on THIN).** `State::bind_rest` (`victory-gpu\src\draw.rs:3058`): heaps,
root signature, PSO, then per stage `State::tables` (`draw.rs:5456`):
1. A table group is **direct** (read in the title's own mirrored slots: `table_entry_whole` `:5427` ->
   `HostHeap::mirror` `descriptor\host.rs:3717`) unless it holds a CBV the shader reads, reaches past the host's title
   slots, or needs 16-bit twins: then it is **fresh** (`:5467-5478`).
2. A fresh table's key is (title table address, slot count, hash of the 12-byte records, snapshot generation,
   direct flag) (`:5571-5603`), looked up in the per-list `fresh_tables`. Found: entries made readable again
   (`:5611-5736`). Not found: `HostHeap::dynamic(n)` (`descriptor\host.rs:2068`) and `build_slots` (`draw.rs:5880`).
3. `build_slots` per slot: a record seen earlier in this thread's run -> `make_listed` (per-thread `ListViews`, the
   view made by `make_twinned` the first time in the run, then `CopyDescriptorsSimple` + raw twin + stride word +
   holds); a **CBV** -> `scratch_held` + `defer_constants` (a `Step::Fill` at submission, `FillTo::Slot`: the card
   steps may do the fill on the GPU and re-point the slot, `host\card_steps.rs:896`) + `HostHeap::constant_at` (CBV
   + raw twin, slot mutex, AddRef, retire; `descriptor\host.rs:3560`); anything else -> `make_at`.
4. The table's dynamic offset goes into the stage's root constants (`draw.rs:3201-3225`).

**Why per draw.** Two things poison the key: the CBV record (a per-draw constant block in the constants pool) and
the title table's address (the title writes each draw's table into a ring). With both in the key no new table
repeats within a list (fresh-table hits are 15.0k table calls - 12.6k new = 2.4k a frame, nearly all CBV-free), and
the per-draw work (`build_slots` 79 thread-ms, 6.3 us a table) is paid 12.6k times a frame.

## 2. The volume (thin-profile.md, prison, Series S, 6.2k draws, 10.4k binds, 59.8 ms frames)

| per frame | count | thread-ms (heavy window) |
|---|---|---|
| new tables | 12.6-12.8k (93 % with a CBV) | `tables` 132.7 incl. `build_slots` 79.4 |
| slots built | 54.3k: CBV 15.6k, `make_listed` 34.2k, `make_at`/null 4.4k | 1.46 us a slot |
| buffer views made | 13.4k (+1.6k texture views) | `make_twinned` 19.2-22.0 |
| CBV slots (`constant_at`) | 15.6k | 8.2 + `defer_constants` 4.0 + scratch 1.3 |
| table key/memo work | 72.8k entries | entry_begin/end 20.8, own code 11.9 |

## 3. Mechanisms evaluated against the code

### 3.1 Table CBVs as root CBVs (chosen)

What changes:
- **Translator** (`victory-shader\src\emit\lower.rs` `handle` / `table_cbv`, `emit\mod.rs` around the main
  `lower::lower` call). A constant-buffer handle (DXIL resource kind 13) whose descriptor is loaded from a table at
  a fixed place (no SGPR offset, no computed part, and the used-resource list names a CBV exactly there) becomes
  `createHandleFromBinding(b<128+n>, space 1)` instead of a heap handle. `HostShader::table_cbvs` lists (root
  parameter, descriptor) for n = 0, 1, ... If any table CBV is still read through the heap (picked by control flow
  or per lane), or the stage's root parameters would pass its budget (30 dwords a graphics stage, 60 compute, with
  table root CBVs at 2 each, at most 6), the shader is lowered again without table root CBVs: such a shader keeps
  the old path whole. The switch is read by the translator, so it is in the shader cache key
  (`switch_fingerprint`), and the cache format carries the new list (`victory-gpu\src\shader_cache.rs`, key text
  bumped `bindN 1`).
- **Host root signature** (`pipeline\host.rs` after the root views): one root CBV parameter per `table_cbvs`
  entry, `b<128+n> space 1`, the stage's visibility. Register spaces of everything else are untouched: no other
  binding moves, so pipelines without table CBVs keep their DXIL and their PSOs.
- **Bind** (`draw.rs` `table_root_cbvs`, `table_cbv_gpu`): after the stage's tables, per entry the title's table
  address (root argument) + descriptor -> the title's CBV record (`View::Constant(address, size)`) -> the GPU
  address of the bytes as of submission, exactly as `build_slots` made them for the slot: the live host buffer
  for read-only pipelines (`direct_graphics_constant`), the ordered snapshot (`ordered_graphics_constant`), else
  a list fill (`HostList::fill_scratch`: scratch upload memory, one `Step::Fill` per title range a list, filled
  on the CPU at submission). Then `Set{Graphics,Compute}RootConstantBufferView` (filtered when the same).
- **Tables** (`draw.rs` `tables`): a group whose every CBV is a root CBV (`TableGroup::cbvs_by_root`) is still a
  fresh table, but its key leaves out the CBV records **and the title table's address** (heap + slot count stand
  for it), and its CBV slots are not made. So two draws of a list with the same textures/buffers share one table,
  wherever the title wrote theirs. Found at another title table: that table's title slots are noted as a table's
  (`slot_tabled`), as making it would have.

Constraints checked:
- **64-dword root signature.** Today a stage takes `user_data_dwords` (root constants, rounded to 4) + 2 a root
  view + 1 a one-view table. The translator's budget keeps (user data + 2 x every root view + 2 x table CBVs) <=
  30 a graphics stage (two stages: <= 60) and <= 60 for compute, conservatively counting one-view tables as 2.
  Over budget: lowered again without (counted: "lowered again without" in the meter line).
- **PSO/shader remap.** Only shaders with fixed-place table CBV reads change; their pipelines get new root
  signatures and PSOs once (first run cold: the translator's source hash changed anyway, so every translation is
  made again once per build; my runs use their own cache folder `candidate-5080-bind\cache`, a copy of
  `cache-async-study`'s images and pipeline books, so nothing of mine lands in the shared one).
- **Lifetime of constants at execute time.** A root CBV is an address baked into the command list. The bytes it
  points at must exist and be final when the list runs, and must never be moved by someone else. All three sources
  are list-held (the scratch chunk, the ordered snapshot, or a buffer the list keeps). The one source that is NOT
  usable is today's `defer_constants` with `FillTo::Slot`: with `VICTORY_CARD_STEPS=2` the card may do that fill
  into a buffer of its own and re-point the *descriptor slot* (`card_steps.rs:896`, `descriptor::constant_slot`), which a
  root CBV would not follow. So root CBV fills are plain CPU fills (`FillTo` none). Cost moves from the card steps'
  fills to the submit thread's "copies and fills" (measured in section 6).
- **Bounds.** A descriptor CBV reads zeros past its size; a root CBV has none. The shader reads at most its
  declared constant-buffer size (fixed offsets); per-lane indexed reads (the one dynamic case) go through
  `buffer`/`handle` the same way. Reads past the title's size land in the same scratch chunk (garbage, not a fault).
  Risk: a shader that relies on zeros past the end of a short CBV. Not seen; the picture check is the gate.
- **Alignment.** Root CBV addresses are 256-aligned in all three sources (scratch rounds to 256, the snapshot and
  live paths are what `constant_at` already used for CBV descriptors).
- **Compute**: same path (`SetComputeRootConstantBufferView`), same budget at 60.
- **ExecuteIndirect**: tables and root views are bound once per call before `ExecuteIndirect`; the title's
  command signatures change root constants/views, not tables. Unchanged.

### 3.2 Persistent tables keyed by content (step 2, after 3.1)

Once the CBV is out, a table is (heap, n, records of SRVs/UAVs). Records name views by (index, generation) in the
VIEWS table, stable while the resource lives (`thin-table-cache-notes.md` §3). Such a table can live across lists
and frames in one large region of the host heap, keyed by the record tuple, refcounted by the lists that bind it
(the `cache::SharedRun` machinery of `VICTORY_TABLE_CACHE` already does the refcount and the release to the right
heap). Why it differs from the failed TABLE cache: that cache was eligible only for CBV-free tables, which were
6 of 17,298 new tables a frame (`bench-mandy-thin-cache-ab`: "with a constant buffer 93.7 %", "eligible 6"),
and it required every slot to be a texture view with a print; buffer views were "kind not kept". With root CBVs
the 93 % become eligible; buffer views need a validity stamp (`shadow::find` copy identity + `view_home`), which
`VICTORY_BUFFER_VIEW_CACHE` built (46 % warm hits: many buffer views are per-draw pool views, see 3.4).

### 3.3 Rejected

- **Cache of CBV-holding tables / table memo by address or told generation** (dead end): 0.14 % same address,
  20.7 % same records across frames, and those are fresh because of the CBV (thin-profile §0 "would NOT help").
- **VIEW_CACHE / BUFFER_VIEW_CACHE** (dead ends as measured): they cut the *cost of a view* (texture views are ~2 of
  22 ms; buffer views 46 % warm hits, 3.3 thread-ms saved) but not the *number of tables and slots*; and round 22's
  CPU cuts (THIN_KEEP, HASH_WORDS, RETIRE_BATCH) did not shorten THIN's wall per list call (4.03 vs 3.90 us,
  critical-thread-investigation §1): with the title's 15 job workers above our threads, THIN's wall was preemption,
  not its CPU. Stage 1 now runs our chain above the title (`VICTORY_CHAIN_PRIORITY=2`), so removing work should
  transfer better than then, but the lesson stands: remove whole units of work (tables, slots, views), not cents.
- **A bindless indirection** (one persistent slot per view, the shader looks up an index table): the translated
  code already is bindless (SM 6.6 heap indexing at the console's table offsets). What costs is that a console
  table is a contiguous run of slots, so per-draw content means per-draw runs. An index table would add a memory
  load per descriptor in every translated shader and change every shader's DXIL; the same sharing comes from
  3.1 + 3.2 without that.
- **Direct (mirrored) tables for CBV-free groups.** With the CBV gone, a group could read the title's own mirrored
  slots. But those are ring slots rewritten per draw: `HostHeap::mirror` makes a view whenever a slot's record
  changes (`descriptor\host.rs:3764`), i.e. per slot per draw, while `make_listed` makes each distinct view once per
  run and copies it. Kept fresh.
- **Root SRVs for per-draw buffer views** (pool views): root descriptors have no size; the code binds root SRVs
  as bounded one-view tables on purpose (`bounded_root_srvs`, device removal upstream #493). Not without a bound.
- **Cloning a table with the CBV slot rewritten** (no shader change): saves the per-slot `make_listed` bookkeeping
  of repeated tables, keeps a new run of dynamic slots, n copies and the CBV descriptor per draw. Less than 3.1,
  and it leaves 3.2 impossible.

### 3.4 What the game's own binder does (Ghidra, `ghidra\ghidra-findings.md` Q2), and whether it changes the choice

The title's graphics binder (0x140032130, compute twin 0x14248c2a0) builds a **new pool table for a stage only when
that stage's dirty bits are set** (`(mask >> s) & 0x1011`: class A, B = views/samplers, C = constants); otherwise
it re-emits the table cached at `ctx+0x32180+s*8` (or a static one at `ctx+0x32160+s*8`). Setting per-object constants
(0x140487810, class C, or 0x1404877b0) sets those bits, so nearly every draw gets a fresh table whose **view part is
the previous table's and whose CBV entry is new**. The binder never binds a root CBV (title list slot 0x150 unused):
tables, root SRVs, root UAVs and root constants only.

What it means here:
- It is the mechanism behind the measured numbers: with the CBV out of the key, 45-60 % of the native stages'
  tables are found again *within a list* (step 1), and "found at another title table" (5.8k of 9.6k found at 6.2k
  draws) is exactly the binder's "same views, new pool table" case.
- **It does not change the choice; it strengthens it.** The CBV is the only per-draw entry, so it must leave the
  table for the table to repeat, and since the title never binds root CBVs, a root CBV of ours collides with nothing.
- It suggests two cheap additions (not built): (a) a per-stage "previous table" fast path, comparing the new table's
  non-CBV records with the last one of that stage before hashing (saves the hash and map lookup, ~0.05-0.1 us a table:
  small, the hash is not the cost); (b) **a hook at the binder** (0x140032130 entry: `rdx` = dirty mask) that tells the
  layer, per stage, "only class C changed": then a table's view part is known unchanged without reading its records,
  and, more usefully for step 2, the game's own cached table (`ctx+0x32180+s*8`) persists across the context's lists,
  which predicts a high cross-list hit rate for persistent content-keyed tables. The hook is a title patch (risk and
  verification of the ledger kind); the content key needs no hook and is self-checking, so step 2 starts with the key
  and keeps the hook as an option if the census shows hashing or `record_live` checks matter.
- Side finding: Q1.8 (the 0x2e000 buffer of 128 x 0x5c0-byte effect records rewritten each frame, told only at its
  unlock) matches the told check's "wc ... bound as other, copy 0x...+0x2e000, 4-byte words at a 0x5c0 stride"
  windows seen in `bench-bind-s1-pic-prison` (section 5): a pre-existing untold writer, not this change.

## 4. What each mechanism removes, and the expected ms

Base: thin-profile heavy window (prison S, 6.2k draws): 12.6k new tables, 54.3k slots (15.6k CBV), 13.4k buffer
views + 1.6k texture views made, `tables` 132.7 thread-ms of THIN's 239. The frame waits on two serial stages, the
submit thread and THIN (6 threads at stage 1; prison: the submit thread is the wall, THIN 0-2 ms behind; open world:
both). THIN work removed shows on the frame as less core contention for the submit thread (thin-profile §0: ~60
thread-ms ~ -3 to -6 ms) and directly where THIN is the wall.

| mechanism | tables removed | slots removed | CBV descriptors | views made | THIN (6.2k draws) | frame |
|---|---|---|---|---|---|---|
| 1. root CBVs + tables keyed by content within a list (**step 1, measured**) | -31 % (11.5-12.2k -> 7.9k) | -38 % (45.8-48.8k -> 30.2k) | all of the shaders' that qualify (~16-25k a frame -> 0) | not counted; views are made once a thread run in both, so ~unchanged | **-23 thread-ms (-9.5 %)**; -9.2 (-6.8 %) at 3.15k draws | **-1.3 ms median, 16 of 17 pairs** (prison S) |
| 2. persistent tables keyed by content, across lists and frames (step 2) | the 7.9k first-in-their-list tables, if ~80 % recur: -6k more | -24k more (30.2k -> ~6k) | - | most of the 13.4k + 1.6k: a hit needs no `make_listed`, and views are only made to build tables | est. -30 to -45 (slots at 1.3 us + views at 1.35 us) | est. -2 to -5 ms (prison S), more in the open world where THIN is the wall |
| 3. no per-draw snapshot (step 3) | - | - | - | - | est. -4 to -5 (`fill_scratch` ~0.2 us x 22k) | submit thread: "copies and fills" 2.8 ms -> ~1 (refresh obligations instead, deduped by the ledger) |

The step-2 hit rate is the one number not measured yet; its census is step 2a below.

## 5. Step 1 measured (`VICTORY_BIND_NATIVE=1`, A/B bit `VICTORY_BIND_SHARE`)

Conditions: stage 1 of `ledger-implementation-notes.md` 30b (`VICTORY_CHAIN_PRIORITY=2; VICTORY_THIN_THREADS=6;
VICTORY_NATIVE_UPLOADS=1; VICTORY_TOLD_WC_GAP=3; VICTORY_SPARE_BATCH=1; VICTORY_FRESH_OPEN=1;
VICTORY_HEAP_SYNC_AT_SUBMIT=1; VICTORY_ASK_HOLD_PAGES=1; VICTORY_BURY_ASIDE=1; VICTORY_LEDGER_SUBMIT_TELL=1`) +
`VICTORY_BIND_NATIVE=1` + own cache folder, Series S profile. Both A/B sides run the same translated shaders and
PSOs (table CBVs as root CBVs); OFF makes the tables exactly the old way (CBV slots in them, key with the title
address and the CBV records) and sets the root CBVs from the table's own snapshot; ON keeps tables by content.
So the A/B isolates the table work on THIN. The machine was shared (another engineer's runs queued between mine;
noise between phases ~2-2.5 ms), so counters carry the result more than frame times.
Analysis: `fault-sites\tools\bindab.py <stderr.log>` (phase medians; THIN = the 1 s "list calls translated ... ms (all threads)"
lines inside a phase, first 3 s left out; bind counters = the 1 s "bind native" lines inside a phase).

**Prison (`bench-bind-s1-ab-prison`, 600 s, no checks; 35 phases).** Per frame, median of phase values:

| | OFF (old tables) | ON (kept by content) | change |
|---|---|---|---|
| gameplay, like draws (phases 10-12, 6.0-6.3k draws) | new tables 11.5-12.2k, slots made 45.8-48.8k, THIN 238-243 thread-ms | phase 11: new 7.9k (+0.2k old-way), found again 3.7k same table + 5.8k at another title table, slots 30.2k, THIN 217.8 | new tables -31 %, slots -38 %, THIN -23 thread-ms (-9.5 %), frame 52.3 vs 54.8 (-2.5) |
| steady tail (phases 19-35, 3.15k draws, 9 like pairs) | new 5.4k, slots 20.8k, THIN 135.6, submit steps 17.7 ms (fills 3.5) | new 4.0k, found 2.1k + 1.9k, slots 13.8k, THIN 126.6, submit steps 17.0 (fills 2.8) | new -26 %, slots -34 %, **THIN -9.2 thread-ms (-6.8 %), frame -1.2 ms (36.6 vs 37.9), 9 of 9 pairs** |
| all 17 gameplay pairs (draws >= 2000) | | | frame median -1.3 ms (16 of 17 faster); THIN median -9.4 thread-ms |

CBV descriptors made: OFF ~1 per root CBV (`constant_at`, 10.4-22.9k a frame); ON 0 for the stages with table root
CBVs ("constant buffers left out" 8.2k in new tables, plus every found table's). Root CBVs set: 10.4k (3.15k draws)
to 25k (6.0k draws) a frame, never filtered as the same (each draw has its own constants). Fills: ON one per title
range a list (`fill_scratch` dedupe), so the submit thread's "copies and fills" went 3.5 -> 2.8 ms.
Cost per slot removed, net of the root CBV work: 9.2 thread-ms / 7.0k slots = 1.3 us (thin-profile: 1.46 us a slot).

**Open world (`bench-bind-s1-ab-mandy`, 600 s, told check + card check ON in both sides, captures; 34 phases;
frames 66-118 ms because of the checks).** At 9.6k draws (phases 10-12 / 17-19): OFF new tables 16.9-17.1k, slots
74.4-77.4k; ON new 11.1-11.6k (+0.3k old-way), found again 7.2-7.4k same table + 9.3-9.8k at another, slots
55.3-57.7k: **new tables -33 %, slots -25 %**. Like pairs: phase 11 (9.6k vs 9.3k draws) THIN 288.8 vs 332.8 (-44),
frame -3.8 ms; phase 25 (8.3k vs 8.4k) THIN -33, frame -7.0; phase 27 (8.2k vs 8.1k) THIN -19, frame -2.5.
Regression over 30 gameplay phases (median ~ draws + switch): **THIN -23.0 thread-ms (residual sd 25)**, frame -3.4
ms (residual sd 12.7: not resolved with the checks on). Submit "copies and fills" 4.3-5.4 -> 3.2-3.8 ms.
Told check `stale ranges 0` in all 143 windows (both sides); card check THE BUG 0 in all 1,112 windows.
(Prison by the same regression: THIN -4.0 thread-ms, residual sd 12.4, frame -1.2 ms; the like-for-like pairs above
are the better measure there: the replay's draws swing 2-6k between neighbouring early phases.)

**Pictures.** Prison, ON throughout (`captures-bind-s1-pic-prison`, frames 2048, 2750, 2825, 3450, 3950, 4450, 6560
viewed at full size) against `captures-r30b-prison-on` / `captures-prison-r22-candidate-check`: same scenes, lighting,
hair, glass, crowd and fog right, a HUD marker drawn (6560); no corruption. The replay's frame numbers land on
slightly different moments run to run (the references disagree with each other at 3450 too); at 3450 the r30b
reference shows a tutorial hint box ("Approach a cellmate...") that mine does not: a timed hint, most likely timing,
not verified. Open world (`captures-bind-s1-ab-mandy`, frames taken in ON phases: 2750 = phase 9, 4250 = phase 15)
against `captures-mandy-r29-stage1-picture`: a close face (skin, beard, eyes, hair), the money HUD, glass
reflections, foliage, water and a cutscene wide shot all right.

Prison warm-up (`bench-bind-s1-warm-prison`, ON throughout, told check + card check, 420 s, 4.1k draws, 67-70 ms
frames with the checks): 2,465 shaders translated with table root CBVs, 60 lowered again without; 9.5k stages a frame
with table root CBVs, 15.4k root CBVs, new tables 5.9k vs 5.5k found again; **told check: 108 windows `stale ranges 0`,
1 window with 1 range** (wc arena, 324 B, "bound as other", last told 704 drains before, at 22:24:36 early in the
run: not a constant or table path; the wc class has had such single windows before); **card check THE BUG 0 in all 834
windows**; no error, no device removal.
Prison picture run (`bench-bind-s1-pic-prison`, ON throughout, checks): card check THE BUG 0 in all 794 windows;
told check 96 windows 0 and **9 windows stale (22:45:49-22:46:54, early gameplay), every one class "wc", bound as
"other"** (a copy source, not a table view, not a root view, not a constant fill), 4-byte words at a 0x5c0 stride in
copy `0x994cca580+0x2e000`: the Q1.8 buffer (section 3.4), whose writer is untold; root CBV fills read title memory
directly and queue no refresh, so they cannot leave a host copy stale. Control run without the switch:
`bench-bind-s1-off-prison` (see section 8).

## 6. Risks

| risk | where | how it is held |
|---|---|---|
| Root signature over 64 dwords | `pipeline\host.rs` root params | translator budget (30 a graphics stage, 60 compute), else lowered again without; counted ("lowered again without") |
| Wrong CBV matched to a load | `lower.rs` `table_cbv` | exact match with the used-resource entry (root parameter, dword offset, kind CBV), fixed place only; anything else stays a heap read and turns the shader back to the old path |
| Card steps re-pointing a slot the root CBV does not follow | `card_steps.rs:896` | root-CBV fills never carry `FillTo::Slot` (both A/B phases): CPU fills at submission |
| Bytes moved/freed before execute | root CBV address | only list-held memory (scratch chunk, ordered snapshot, read-only pipeline's live buffer) |
| Reads past a short CBV (zeros on a descriptor, garbage on a root CBV) | root CBVs have no size | not seen in pictures; a per-pipeline opt-out would be the fallback |
| Table found at another title address: title-slot notes | `tables` found path | `slot_tabled` redone for the new title slots; texture-slot notes (`texture_slot_tabled`, `mirror_after`) are not redone: those slots may be made by the texture pass instead (more work elsewhere, not a wrong picture) |
| 64-bit content hash collision across addresses | key without address | same 64-bit hash the per-list key already trusted; the key keeps heap and slot count |
| Cold caches after any translator change | shader cache key | own cache folder; one warm-up run a build |
| Submit thread: CPU fills instead of card fills | `HostList::fill_scratch` | measured ("copies and fills" ms in the A/B) |
| PSO count | every pipeline with table CBVs gets a new root signature once | 2,465 shaders translated with table root CBVs, 60 lowered again without (prison warm-up) |

## 7. Step plan (each step its own switch value or switch, A/B-able, measured by counters first)

| step | what | switch | measure | expected |
|---|---|---|---|---|
| 1 (done) | table CBVs as root CBVs; tables keyed by content within a list | `VICTORY_BIND_NATIVE=1`, A/B `VICTORY_BIND_SHARE` | "bind native" line: new / found tables, slots, root CBVs; THIN ms | measured: tables -31 %, slots -38 %, THIN -9.5 %, frame -1.3 ms (prison S) |
| 2a | census for step 2: per thread, a map of the content keys of tables made in earlier lists (this frame and the last two), counted only | `VICTORY_BIND_CENSUS=1` (diagnostics) | "would be found across lists" % of the new tables, and their slots | decides 2b's size |
| 2b | persistent content-keyed tables: a refcounted run in a reserved region of the host view heap (reuse `cache::SharedRun` of `VICTORY_TABLE_CACHE`: holds, release to the right heap), key (heap, n, records), valid while every record is live (`record_live`) and every buffer view's host copy is the same (the `BUFFER_VIEW_CACHE` stamp: `shadow::find_epoch`, weak copy); readable obligations still per list (found path) | `VICTORY_BIND_NATIVE=2` (A/B `VICTORY_BIND_KEEP`), with a `verify` that builds and compares | new tables, slots, views made a frame; THIN ms | THIN -30 to -45 thread-ms at 6k draws |
| 3 | no per-draw snapshot: bind the host copy of the constant block when its host address is 256-aligned (as `root_view` does for the title's root CBVs, with a refresh of `size` bytes), else a card fill into a per-list arena at a known offset (`FillTo::At`), so card steps can take root-CBV fills again | `VICTORY_BIND_NATIVE=3` | submit "copies and fills" ms, fills a frame, THIN `fill_scratch` time; told check over the bound constant ranges | submit -1 to -2 ms, THIN -4 to -5 |
| 4 | direct (mirrored) reads for tables that only held the CBV and are not in a ring (persistent material tables): no dynamic slots at all | `VICTORY_BIND_NATIVE=4` | direct entries vs new tables | small; only after 2 |
| 5 | per-draw pool buffer views (the other per-draw poison: buffer views into the constants pool, ~half of "first seen" buffer views) as bounded raw views made once per pool page (a view per 64 KiB window, offset passed as a root constant) | translator + host, later | buffer views made | the rest of the 13.4k buffer views |

## 8. Builds, runs, files

- Commit `cf0de78` on `bind-rewrite` (step 1). Files: `victory-shader\src\emit\{lower.rs, mod.rs, shader.rs}` (+ the
  new `HostShader` field in the test literals), `victory-gpu\src\{draw.rs, pipeline.rs, pipeline\host.rs,
  shader_cache.rs}`.
- Builds: diag `Finished diag profile [optimized + debuginfo]`; release check `Finished release profile`; no warning in
  a touched file. Installed: `candidate-5080-bind\victory.exe` (+ pdb). Target dir `E:\crash\victory-scarlett-5080\target\bind`.
- Runs: `bench-bind-s1-warm-prison` (ON, checks, cold), `bench-bind-s1-ab-prison` (A/B, no checks),
  `bench-bind-s1-pic-prison` (ON, checks, captures), `bench-bind-s1-ab-mandy` (A/B, checks, captures),
  `bench-bind-s1-off-prison` (switch unset: control for the told check and the default path).
- Control run result: no "bind native" line (default path untouched), card check THE BUG 0 in 786 windows, told
  check 99 windows 0 and **3 windows with the same "wc ... bound as other" stale ranges (128-132)** as the picture
  run: pre-existing (Ghidra Q1.8's buffer), not this change. Card-step fills 0 a frame here too, so moving root-CBV
  fills off `FillTo::Slot` costs nothing today. (Its 115.8 ms frames are a cold cache for the default translations
  in my folder: not a timing reference.)
- Cache: `candidate-5080-bind\cache` (copies of `cache-async-study`'s images and pipeline books; translations and
  host pipelines of this build only).

## 9. Step 2a results (engineer T2, 2026-11-29; commit `b789e75` on `bind-rewrite`)

**Census switch `VICTORY_BIND_CENSUS=1` (diagnostics; counts only, needs `VICTORY_BIND_NATIVE=1`).** Code: `draw.rs`
`mod census` (called at the new-table point of `State::tables`, after `build_slots`), `descriptor\host.rs`
`VIEW_CENSUS` (in `make_twinned_on` and the first-in-a-recording branch of `make_listed_in`), `pipeline.rs`
`translate` (why a shader reading table CBVs got none). Lines every 1 s: `bind census ... per frame: new tables kept by
what they hold`, `... NOT kept`, `bind census 2 ...`. Key = the step-1 content key (heap, slot count, hash of the
records' words without the root-CBV slots), kept in a global sharded map (frame, recording) and a per-thread map;
a new table "hits" when its key was made by another list in this frame, else in one of the two frames before.
Records are interned (`descriptor::Views::entry`: the same view description gets the same index and generation;
a placed view's record carries its address), so a records key is a content key.

**Result: content-keyed tables almost never recur across lists or frames: 4-5 % of the new tables.**

| per frame (median of 1 s lines, gameplay) | prison S (`bench-bind-s2-census-prison`) | open world S (`bench-bind-s2-census-mandy`) |
|---|---|---|
| new tables kept by content (step-1 ON) | 5.3k, 22.4k slots (heavy part: 7.6-8.1k, 29-30k slots) | 7.3k, 37.0k slots (heavy: 11.9-12.7k) |
| (a) made by another list earlier in the frame | 1.1 % of tables (heavy 0.8-1.0 %); this thread's own 0.6 % | 1.3 % (heavy 0.7 %); own 0.8 % |
| (b) else made in one of the 2 frames before | 3.7 % (heavy 2.8-3.2 %) | 3.2 % (heavy 2.0-2.2 %) |
| any list/thread, this frame or 2 before | **4.9 % of tables, 4.6 % of slots** (heavy 3.7-4.0 / 3.7-3.9 %) | **4.7 % of tables, 3.3 % of slots** (heavy 2.6-2.9 / 1.9-2.0 %) |
| this thread's own earlier lists only (a per-thread store) | 1.6 % (heavy 1.3-1.5 %) | 1.8 % |
| keys new to the map | 5.0k of 5.3k (heavy 7.35k of 7.65k) | 6.9k of 7.3k |
| **views made** (`make_twinned_on`, all callers) | **13.8k** (heavy 17.0-17.6k): constant 36, buffer 1.7k, texture 2.0k, **placed/other 10.1k (heavy 12.5-13k)**; first made in a recording (`make_listed`) 12.6k (heavy 15.6k) | **21.2k** (heavy 34.5-35.1k): buffer 2.1k, texture 3.0k, **placed/other 15.8k**; first in a recording 19.7k |
| new tables not kept by content: with a CBV, shader without table root CBVs | 95-106 (1.6-1.8k slots: big tables) | 206 (2.7k slots) |
| ... with table root CBVs but not for this table / CBV-free fresh tables (title address key) | 11 (0.1k) / 630-870 (1.5-2.1k slots) | 26 (0.3k) / 826 (1.8k) |

(The prison census run translated every shader again: my build's translator fingerprint differs from the step-1
exe's, `cache and translated so far hits=0 misses=2940`; counts are not affected, its 57 ms frames are not a
timing. The open-world run was warm: `hits=2940 misses=2`.)

**Decision: step 2b as designed (persistent tables keyed by the records) is not built.** At 4-5 % (prison) and
3-5 % (open world, 2-3 % in the heavy part) its upper bound is ~1.2k of 30k slots a frame (~1.5 thread-ms at
1.3 us a slot), before paying a validity check per slot, a refcount per list and a global lock per new table, and
with persistent slots competing for the dynamic region. Why it misses: the per-draw part of a table after step 1 is
the **placed buffer views** (the "placed/other" views: 10-13k a frame in prison, 16k in the open world, ~70-75 % of
all views made): buffer views the title writes with a GPU address into its per-frame memory, so their records (which
carry the address) differ draw to draw and frame to frame. Within a list the step-1 key finds 45-60 % again; across
lists and frames the address has moved.

**Census 2: what the new tables hold, and what they would match without their placed buffer views** (prison S,
`bench-bind-s2-census2-prison`, 240 s, warm `hits=2940 misses=0`; median of the 275 one-second windows with >= 2k new
tables a frame; same build adds the "census 2" line):

| per frame | median (min-max) |
|---|---|
| new tables kept by content / slots made in them | 5.75k / 22.8k |
| slots by kind | **placed buffer 19.6k (86 %)**, other placed 0.7k, buffer 1.65k, texture 0.95k |
| tables holding a placed buffer view | 84.8 % of tables (96.5 % of slots) |
| made before in another list (frame or 2 before), keyed by what the views *describe* | 9.0 % (4.5 % of slots): the description key is no better, as expected (records are interned) |
| **keyed by the records with placed buffer views left out**: made before in the same list | **69.2 % (56-79 %)**, slots 68.1 % |
| ... made before in another list or the 2 frames before | **30.2 % (20-43 %)**, slots 30.5 % |
| ... neither | ~0.6 % |
| records key (census 1 line, same run) | 4.8 % (same frame 1.1 %, frames before 3.7 %); views made 13.9k, placed/other 10.2k |

Open world S (`bench-bind-s2-census2-mandy`, 240 s, warm, 290 windows >= 2k new tables): new 6.7k (34.5k slots;
heavy 14.2k / 65k); placed buffer 28.2k slots (82 %), other placed 1.5k, buffer 3.2k, texture 1.4k; tables holding a
placed buffer view 92.2 % (97 % of slots); description key 5.6 %; **without placed buffer views: same list 74.8 %,
another list or frame 24.4 %** (together 99.2 %).

So the placed buffer views are the whole remaining per-draw part: without them, ~99 % of today's new tables match an
earlier table (an upper bound: a table counts as matched when its other slots match). The THIN figure of the census
runs (212-245 thread-ms) includes the census's own locks; not a timing.

**Fallback shaders (the 60 "lowered again without").** `pipeline.rs` census, prison: all 58 logged are **over the cap
of 6 table root CBVs** (`TABLE_CBVS_MAX`), none is a CBV picked by control flow or per lane: compute 7-9 table CBVs
(32 shaders: 8 user dwords, 0-1 root views: 22-26 of 60 dwords with every CBV as a root CBV, so they fit the dword
budget) and pixel 7-8 table CBVs (26 shaders: 12-16 user dwords; 24 fit 30 dwords, 2 (16 user dwords + 8 CBVs = 32)
do not). Draws they cover: their tables are new for every draw (the CBV is in them): **91-106 new tables a frame,
1.55-1.8k slots (prison), 206 tables, 2.7k slots (open world)**, i.e. 1.6-2.8 % of new tables but 6-7 % of slots (big
tables). Fix (not built: a translator change, so one cold warm-up run): `TABLE_CBVS_MAX` 6 -> 9, the dword budget
unchanged: 56 of 58 qualify; est. -2 to -3.5 thread-ms.

**Short constant buffers under a root CBV (risk in section 6): not resolved.** What the paths do: the old CBV
descriptor is `constant_bytes(size)` = size rounded up to 256 over a scratch copy of `size` bytes, so a shader reading
past `size` saw scratch leftovers up to the 256 boundary and zeros past it; the root CBV (`table_cbv_gpu` ->
`fill_scratch(address, size)`, or the live/ordered host copy) gives the same leftovers up to the boundary and the next
fill's (or the title's neighbouring) bytes past it. So only reads past round256(size) differ. Finding them needs the
translator: per table root CBV, the highest byte read at a fixed offset (`s_buffer_load` immediate + width) and a flag
for per-lane offsets, in `HostShader` (cache format + fingerprint change); at bind, when round256(size) < that extent,
fill a zero-padded scratch of `extent` bytes (and leave the live/ordered paths for the fill path), counted per frame.
Not built here (translator change + cold warm-up + picture run did not fit); the pictures so far show no symptom.

**Timing baseline, switch off vs on, warm** (prison S, 420 s, stage-1 set, no checks, no captures, same exe, own cache
folder; result.json = the score window from the first 3D report of >= 1000 draws + 60 s; THIN = median of the 1 s
"list calls translated ... ms (all threads)" lines in windows of the run; submit = "preparing per frame, the
submitting thread ... in the lists' steps / copies and fills"):

| run | translations | frame (fps) | draws in score | THIN 60-200 s / 200-330 s / 330-460 s | submit steps / fills (same windows) |
|---|---|---|---|---|---|
| `bench-bind-s2-base-off-prison` (off) | **cold** (misses 2940) | 55.1 ms (18.2) | 3478 | 210 / 277 / 82 | 26.1 / 28.1 / 19.1 ms; 7.2 / 10.2 / 4.4 |
| `bench-bind-s2-base-on-prison` (`VICTORY_BIND_NATIVE=1`) | warm | **46.2 ms (21.7)** | 3593 | 174 / 228 / 88 | 20.8 / 23.4 / 15.6; 3.9 / 5.0 / 3.0 |
| `bench-bind-s2-base-off2-prison` (off) | warm | **49.0 ms (20.4)** | 4063 | 184 / 253 / 138 | 21.1 / 25.1 / 18.7; 5.5 / 8.7 / 5.1 |

Warm, on vs off: frame -2.8 ms (-5.7 %), THIN -10 / -25 thread-ms in the two gameplay windows, submit steps -0.3 /
-1.7 ms, copies and fills -1.6 / -3.7 ms. **Not a clean A/B**: separate runs on a shared PC, and the replay put 13 %
more draws a frame in the off run's score window (4.06k vs 3.59k; the 330-460 s window differs most), so part of the
2.8 ms is content. The same-run A/B of section 5 (-1.3 ms, 16 of 17 pairs) stays the frame measure; this table
confirms the direction warm and shows what a cold control costs (+6 ms vs warm off: the colleague's 115.8 ms control
was cold *and* had the checks on).

**Hint box at frame 3450: timing, not this change.** Same frame, same settings (told + card checks, captures), switch
off (`captures-bind-s1-off-prison\frame-3450.png`) vs on (`captures-bind-s1-pic-prison\frame-3450.png`): neither shows
the hint box, and the two land on different moments (off: the guard standing in the open doorway; on: the door
closed, the player turned further). The r30b reference that has the box is a third moment. The replay's frame
numbers are not tied to game time; the switch-off control shows the same absence.

## 10. Step 2b: not built (2a does not justify it); the better next step

Persistent content-keyed tables would find 4-5 % of the new tables (section 9), worth ~1-2 thread-ms before their own
costs. Not built. What 2a shows instead: after step 1, **86 % of the slots made and ~85-93 % of the new tables are
there because of placed buffer views** (buffer views the title writes with a GPU address into per-frame memory;
10-13k views made a frame in prison, 16k in the open world, 35k at its heavy part), and without them ~99 % of the new
tables match one made before (69 % in the same list, 30 % in another list or the 2 frames before). So the placed
buffer views are to step 2 what the CBV was to step 1: the per-draw entry that must leave the table.

Next steps, in order:
1. **Placed buffer views out of the tables (the design's step 5, now measured).** Translator: a placed buffer view
   loaded from a table at a fixed place is read by address, not through the table: raw/structured ones as a root
   SRV/UAV by GPU address with the bound done in the shader (the element count, or byte size, as a root constant;
   reads past it give 0 as the console's and a descriptor's do: no unbounded root view, the #493 concern); typed ones
   (if any: count them first, a root SRV cannot convert formats) through a view made once per (shape, 64 KiB window)
   kept across frames, with the element offset and count as root constants. Same budget machinery as table root CBVs
   (`root_cost`, lowered again without when over). Then step 1's content key finds ~69 % more of the remaining tables
   within the list, and a persistent store (2b, as designed in section 7, with the validity rule below) becomes worth
   building for the other ~30 %. Expected (prison S, 5.7k new tables, 22.8k slots, 10-13k views): slots made
   -19.6k a frame, views made -10..13k (prison) / -16..35k (open world); at ~1.3 us a slot and ~1.35 us a view,
   **THIN -35 to -45 thread-ms in prison, more in the open world** (where THIN is the wall), plus the root views'
   own cost (2 dwords + 1 constant a view, set per draw: ~0.1 us each). Measure first: per placed buffer view, raw
   vs structured vs typed, and how many a stage reads (root budget).
2. **Step 3 (no per-draw snapshot) on the submit thread**, which is the wall in prison: "copies and fills" is still
   3.0-5.0 ms a frame with the switch on (above); est. submit -1 to -2 ms, THIN -4 to -5.
   Cheap side item: `TABLE_CBVS_MAX` 6 -> 9 (section 9, fallback shaders: 56 of 58 qualify, ~100-200 tables and
   1.6-2.7k slots a frame).

The binder hook (Ghidra Q2) is not the better next step: it tells "only constants changed", which step 1 already
gets by content within a list; it cannot make placed buffer views repeat.

**Validity rule for a persistent store, when it is built after step 5** (written down so it is not lost): key = (title
heap, slot count, the records' words of the slots made); records are interned (`descriptor::Views::entry`), so equal
words name an equal view description at an equal generation; a record whose view died fails `view_at` (generation)
and so cannot match a live table's words. What the words do not pin is the *host* object the descriptor was made on:
a texture's host copy (`resource::host_copy`) or a buffer's host copy (`shadow::find` -> `Arc<Shadow>`, or its own copy
via `view_home`). So each kept table stores, per slot, a strong reference to that host object (no ABA: it cannot be
freed and replaced at the same address while held) and is valid only while, per slot, the current host object (the
one `readable`/`buffer_copy` already looks up on the found path) is that same object and the view is not on an own
copy; any mismatch retires the table (removed from the map, slots released when the last list holding it is reset:
one atomic count with a "gone" bit so exactly one releaser). The found path keeps doing `readable` per entry per
list (refreshes, writes), and the store's tables are written (and their batched copies flushed) before they are
published in the map. A `verify` mode builds the table afresh beside every hit, compares descriptor bytes, twin and
stride word slot by slot, counts mismatches and binds the fresh one. That rule cannot show stale content: content =
f(view description, host object), the description is pinned by the words, the host object by identity, and anything
else (refresh of the bytes) is per list as today.

**Builds, runs, files (step 2a).** Commits on `bind-rewrite`: `b789e75` (census: `draw.rs` `mod census` + call in
`tables`, `descriptor\host.rs` `VIEW_CENSUS`/`view_census`, `pipeline.rs` fallback reason), `ffaaf0f` (release warning in
`build_slots`). Nothing in `victory-shader` or `shader_cache.rs` changed, so the translator fingerprint and the cache
stay as they are (the first census run was cold only because the step-1 exe's fingerprint differed from this tree's).
No rendering path changed (every addition is under `feature = "diagnostics"` and `VICTORY_BIND_CENSUS=1`), so no
picture, told or card check was run for it. Diag build `Finished diag profile [optimized + debuginfo]`, `check
--release` `Finished release profile`, no warning in a touched file; installed `candidate-5080-bind\victory.exe` (+pdb).
Runs (all Series S, stage-1 set, own cache folder, `NO_COLOR=1`, `VICTORY_CACHE_DIR=...candidate-5080-bind\cache`):
`bench-bind-s2-census-prison` (300 s, census, cold), `bench-bind-s2-census-mandy` (300 s, census), `bench-bind-s2-census2-prison`
/ `-census2-mandy` (240 s, census 2), `bench-bind-s2-base-off-prison` (cold), `-base-on-prison`, `-base-off2-prison` (420 s,
no checks). Analysis: `fault-sites\tools\bindcensus.py <stderr.log> [skip]` (census lines), `bindcensus2.py <stderr.log>
[min new tables]` (census 2), `bindbase.py <run dir>...` (result.json + THIN/submit by window).

## 11. Step 2c: placed buffer views — characterisation (engineer T3, 2026-11-29)

**Census 3** (`VICTORY_BIND_CENSUS=1`, diagnostics, needs `VICTORY_BIND_NATIVE=1`; `draw.rs` `census::placed` at the
new-table point, `descriptor\host.rs` `placed_buffer_shape`; line `bind census 3 ... per frame, placed buffer views in
new tables kept by what they hold`). Per placed buffer view slot made in a new content-keyed table: SRV/UAV; raw /
structured (stride) / typed (host format); bytes; start alignment in title memory and in its host copy; the
shader's used-resource entry at that place; stage; placed buffer slots per table; distinct addresses, title buffers
and host copies a frame. Runs `bench-bind-s2c-census3-prison` / `-mandy` (Series S, 240 s, warm, own cache folder),
median of the 1 s windows with >= 2k placed slots a frame (274 / 275 windows):

| per frame | prison S | open world S |
|---|---|---|
| placed buffer view slots (SRV / UAV) | **19.6k / 23** | **41.4k / 30** |
| raw | 13.5k (69 %) | 25.2k (61 %) |
| structured | 6.1k (31 %): stride 4 3.8k, 64 1.8k, 16 0.3k, 128, 80, 576, 32, 2048 | 16.0k (39 %): stride 4 8.1k, 64 4.7k, 80 1.3k, 16 0.8k, 128, 84, 32, 372 |
| typed | 110 (0.6 %): R32G32B32A32_FLOAT, R16G16B16A16_FLOAT, R32_UINT, R16_UINT | 253 (0.6 %), same formats |
| bytes <=256 / <=4K / <=64K / <=1M / more | 52 / 39 / 8 / 1.4 / 0.7 % | 53 / 38 / 7 / 1.6 / 1.1 % |
| start on 256 / on 16 / on 4 only (title = host copy) | 17 / 81 / 2.2 % | 19 / 80 / 2.1 % |
| used-resource entry there | SRV with a stride, always (UAV 23) | same (UAV 30) |
| graphics / compute | 98 / 2 % | 99 / 1 % |
| tables with 1 / 2 / 3 / 4 / 5 / 6+ placed buffer slots | 256 / 899 / 1250 / 1292 / 493 / 939 | 289 / 1706 / 1189 / 2039 / 521 / 2961 |
| distinct addresses = distinct title "buffers" / host copies | 6.4k / **325** | 13.4k / **355** |
| no host copy | 3 | 3 |

What they are: per-draw, per-frame **read-only SRVs, almost all raw or structured (99.4 %), small (91 % <= 4 KiB)**,
each its own placed "resource" at its own address, all inside ~330-360 host copies a frame (the title's per-frame
upload/ring memory), 98 % starting on 16 bytes and all on 4. Typed ones (format conversion needed) are 0.6 %; UAVs
0.1 %. The tables hold 3-4 of them on average (prison 3.4, open world 3.9), and a quarter (prison) to a third (open
world) of the new tables hold 6 or more.

How the shaders read them (translator, from the first lowering of every shader in the cold warm-up runs, `bind placed`
line): the accesses that go through the raw twin (`buffer_load_dword*` at a byte, structured by index as raw bytes at
index x stride, stride-1 by index) are the bounded kind; typed format loads, `tbuffer` format loads, byte/short
loads, scalar (`s_buffer_load`) reads and size queries (`GetDimensions` via the descriptor's words) of the same place
are counted per place ("places read through the heap by ..."), and such a place keeps the old path (see results).

## 12. Step 2c: mechanism

**Chosen: bounded table root SRVs** (`VICTORY_BIND_NATIVE=2`; `=1` is step 1 unchanged, unset is the old path).
A table buffer view read as raw bytes at a fixed place becomes a root SRV bound by GPU address, and every read through
it is bounded *in the translated code* by the view's byte count, a host word in the root constants:
- Why this one: 99.4 % of the slots are raw/structured, which a raw root SRV serves exactly (the translator already
  reads structured views as raw bytes at index x stride + offset through the raw twin). It removes the slot, the view
  and its twin outright, and the slot leaves the table key the way step 1's CBV did (`by_root`), so the step-1 key
  finds the ~70 % same-list repeats census 2 measured. Window views (one view per host copy + offset) would also make
  tables repeat, but they keep a slot and a copy per table per draw, need the same in-code bound, and need a
  window-identity key: more work for less.
- Out-of-bounds semantics kept: the old path read through the raw twin, a raw view of exactly the view's bytes (cut
  at the host copy's end), so a read past it gave zeros. Now the code tests `4*count <= size && off <= size -
  4*count` and reads at `off` (else at 0) and selects zeros when out (`Lower::srv_bound`); `size` = the view's bytes cut
  at the host copy's end, whole dwords (`draw.rs` `table_srv_bytes`). Negative/huge offsets are out. The one
  difference: a read that straddles the end gives zeros in all its dwords, where the view gave those below the end
  (a vec read across a view's end; not expected of vertex/instance data). The address the code reads when out is
  the root SRV's start, so the host binds one only where 16 bytes follow it in the copy (else a fill of the bytes
  into upload memory, counted), and binds 256 zero bytes with size 0 where no buffer view with a host copy is there
  (a null view's zeros). No unbounded root view (#493's concern) is ever read past its bytes.
- Root budget: 2 dwords a root SRV + 1 user-data word for its size, inside the same 30/60-dword budget as step 1's
  root CBVs (`root_cost`). Over it, the translator keeps the first places that fit (`TABLE_SRVS_MAX` 8, cap lowered
  until it fits; the rest stay heap reads) instead of refusing the shader. A shader that reads a chosen place any
  other way (typed, scalar, byte/short, size query, per lane) is lowered again without table root SRVs.
- Host: root signature `t<128+n> space 1` per entry (`pipeline\host.rs`); bind after the tables (`table_root_srvs`):
  view -> `buffer_copy` (the copy `make` would use) -> refresh of the view's range for the list (what `readable`
  did per entry; the list's refresh step holds the copy) -> `SetGraphicsRootShaderResourceView(copy VA + offset)`;
  sizes for the host word `USER_TABLE_SRV_SIZE` from the same lookup. Tables: the slots are not made and not keyed
  (`by_root`), direct tables do not mirror them, the found path does not refresh them twice.
- Shader cache: entry gains `table_srvs`; key `bindN 2`; the switch value is in the translator's fingerprint.
- Typed (0.6 %), UAV (0.1 %) and the places other accesses read keep the old path (fallback).
- `verify`: not built. A per-draw check would have to compare GPU reads; instead the address and size are taken from
  the same functions the descriptor path uses (`buffer_copy` = `shadow::find(base, width)` + `view_home`, offset in
  the copy, bytes cut at the copy's end as `twin_window` does), and the picture/told/card checks are the gate.

## 13. Step 2c results (engineer T4, 2026-11-30; commits `3190032`, `250d332`, `ab60700` on `bind-rewrite`)

**As built in `91dce87` it did nothing.** `bench-bind-s2c-pic-on-prison`: 0 shaders with table root SRVs; all 1,940
candidates were lowered again without them. Cause: `Lower::descriptor_data` makes a heap handle at *every* descriptor
`s_load` (for dwords read as numbers; dead code otherwise). That counted each candidate place as "read through the
heap". It is the source of the typed / raw / structured buckets. "Other" is image sampling of texture places, which
are never candidates.

**Fixes (translator `lower.rs`, `mod.rs`; host `draw.rs`, `host.rs`, `descriptor\host.rs`):**
- `descriptor_data`: a candidate place whose dwords nothing reads as numbers gets no handle (`loaded_words_read`).
- Per place, not per shader: a place another access reads through the heap is kept off (`TABLE_SRVS_OUT`) and the
  program is lowered again; its other places stay.
- Scalar `s_buffer_load_dword*` through such a place is bounded too (`raw_dwords` and the per-dword path).
- Bounds per dword, as the console's range check of a 2-4 dword load. A read that straddles the end keeps the
  dwords below it (91dce87 gave all zeros). It reads the view's last `count` dwords, or its first 16 bytes when the
  view is shorter, and picks the wanted dwords by a shift (`SrvBound`, `srv_pick`). So no read leaves the view's
  bytes or its first 16, and the host rule stays "16 readable bytes from the start". Fills (a view beginning in its
  copy's last 16 bytes) copy the view's bytes plus 16 zero bytes (`fill_scratch_padded`).
  - First try, `3190032`: "12 readable bytes past the view". It sent every whole-buffer view to a per-draw fill of
    all its bytes. Prison ran out of upload memory and the device was removed at the first 3D frame
    (`bench-bind-t4-on3-prison`); the open world crashed in title code at 45 s (`-on3-mandy`). Fixed in `250d332`.
- WARP test `table_root_srv_loads_are_bounded_dword_by_dword`: x1/x2/x3/x4 vector and x4/x2 scalar loads at
  in-range, straddling, past-end and huge offsets. Passes plain and with `VICTORY_SHADER_OPT=127`.
- Counters: the `bind placed` line adds heap reads by lowering line/kind and binds on own copies
  (`fault-sites\tools\bindplaced.py <run dir>...` gives the medians).
- Bisect switches:
  - `VICTORY_BIND_PLACED_SKIP=compute,graphics,scalar` (translator fingerprint).
  - `VICTORY_BIND_PLACED_MAIN=1` (host).
  - `VICTORY_BIND_PLACED_WIDE=1` (host, see the picture result).

**Picture fault found and removed.** `bench-bind-t4-on4-prison` (cold, told and card checks, captures) was valid by
every check: card check THE BUG 0 in all 807 lines; told check 0 stale in all 94 windows; no ERROR; 0 pipelines
failed; no device removal. The open world was the same (`-on4-mandy`: 813 BUG-0 lines, 94 told windows 0). **But
the pictures were wrong in prison.** Frames 2048 and 2825 show character heads missing, hair floating off the head
(the ponytail misplaced) and a headless guard in the doorway. Bisect, prison, 240 s, captures 2048/2825:

| run | change | heads and hair |
|---|---|---|
| `bis-scalar` | scalar loads skipped | still wrong |
| `bis-compute` | compute skipped | still wrong |
| `bis-main` | binds never on own copies | own copies are 0 a frame anyway |
| `bis-wide` (`VICTORY_BIND_PLACED_WIDE=0`) | host widening off | **right** (ponytail and head as with the switch off) |

The widening (my addition) made tables with no constant buffer content-keyed when they hold root-SRV places. It is
now off by default (`ab60700`); the cause of the fault is not found, so do not turn it on.
The open-world on4 frames looked right (2750, wide shot); the fault there was not looked for.

**Counters.** Median of the 1 s windows (>= 60 s, >= 2,000 list calls). Machine shared; prison Series S, stage-1
set, own cache folder.

| prison | =0 (`s2-base-off`, 2a build) | =1 (`s2-base-on`, 2a build) | =1 (`t4-off3`, checks, cold) | =2 no widening (`t4-bis-wide`, warm, no checks, 240 s) |
|---|---|---|---|---|
| list calls a frame | 34.6k | 37.5k | 39.4k | 42.4k |
| THIN thread-ms (per 1k calls) | 196 (5.67) | 164 (4.37) | 165 (4.19) | 181 (4.26) |
| new tables / found same / found other | n/a | 4.36k / 2.31k / 2.94k | 5.09k / 2.93k / 3.70k | 4.88k / 1.75k / 5.68k |
| slots made in new tables | n/a | 15.5k | 19.8k | 17.5k |
| raw twins (views) made | 7.1k | 7.4k | 8.8k | 6.6k |
| root SRVs set (on the copy / zeros) | | | | 19.7k (19.5k / 0.09k) |
| placed slots left out of new tables | | | | **3.7k** |
| submit copies and fills ms | 6.8 | 3.8 | 2.9 | 4.2 |

The open world at =2 with the widening (`t4-on4-mandy`, cold, checks): 19.9k root SRVs a frame and 6.6k slots left
out of new tables. Against =1 (`t4-off3-mandy`, 53.8k calls vs 43.7k): twins 10.1k vs 21.0k, slots made 28.5k vs
47.0k. The loads differ (different calls), so this is not a like-for-like comparison.

**What it means.** 2c now binds almost every placed buffer view by address: 19.7k root SRVs a frame against census
3's 19.6k placed slots. Only typed reads (~2.0k places in shaders) and size queries (~0.8k) keep the old path; 356
translations were cut by the root budget. But only **3.7k placed slots a frame leave new tables in prison**, because
most draws now find their table again rather than make it. New tables did not fall (4.9k vs 4.4-5.1k at =1), so the
census-2 premise ("without placed views ~99 % of new tables repeat") does not hold. Twins made fall only 10-25 %.
THIN per 1k calls is 4.26 vs 4.19-4.37 at =1: no gain beyond noise. **The tables stay new for another reason: not
found.** First suspects are the texture views (alias copies) and typed placed views; census 2 should be re-run with
=2 to find it.

**Timing.** Nothing trusted. The frames above come from runs of different lengths, checks and cache states on a
shared machine. No warm like-for-like 0/1/2 runs and no same-run A/B were made.

**Not done.**
- Pictures of the final build (widening off) on both saves with checks: `bench-bind-t4-on7-prison` / `-on7-mandy`,
  queued at hand-back on `bind-t4-7`.
- Warm timing runs 0/1/2 per save.
- `VICTORY_AB=20,VICTORY_BIND_SHARE` with =2.
- Full shader tests after `250d332` (the new test passes; the last full run, 310 passed, was before the scalar and
  shift forms).
- `TABLE_CBVS_MAX` 9; step 2b.

**Builds:** `bind-t4-1` .. `bind-t4-7` (`-7` = final: `250d332` + widening off + zeros diagnostics).
**Runs:**
- `bench-bind-t4-on3-*`: failed.
- `-on4-*`: widening on, heads wrong.
- `-off3-*`: =1 controls.
- `-bis-{scalar,compute,main,wide}-prison`.
- Captures: `captures-bind-t4-*`.


## 14. Engineer T5 (2026-11-30): merge, why tables stay new at `=2`, the "written once" model, the plain cuts

Branch `bind-rewrite`, tree `candidate-5080-bind\source`. Commits: `d76a7c9` merge of `main` 64ad399 (the missing-heads
fix, `VICTORY_BAKE_CHAIN` default on; no conflict: main touched `draw.rs` (one `pub(crate)`), `host.rs` (told-check
snapshots, wc3 take guard), `pipeline\make.rs`, the ledger); `891af42` census 4 + `VICTORY_BIND_KEY_NAMED`,
`VICTORY_BIND_DIRECT`, `VICTORY_UPLOAD_POOL` (all default off) + `VICTORY_BIND_PLACED_WIDE` A/B-able; `2d5cea4`
`VICTORY_BIND_KEY_BOTH` (default off). Builds (diag; `check --release` clean, no new warning): `bind-t5-1` (merge only),
`bind-t5-2` (`891af42`), `bind-t5-3` (`2d5cea4`). Every folder had its first run thrown away as the warm-up
(`bind-t5-warm1-prison`; for `-2` the two census runs, for `-3` `bind-t5-warm3-prison`). All runs Series S, the
baseline switch set of the brief + `VICTORY_BIND_NATIVE=2` + own cache folder (`candidate-5080-bind\cache`). Tools
(new): `fault-sites\tools\bindcensus4.py` (census 4 medians), `bindab5.py` (A/B of any switch: frame, THIN ms and per
1k calls, new tables, pairs with standard errors), `abfact.py` (factorial A/B: one least-squares term per switch).

**Summary (verified facts; M = measured, I = inferred).**
- M: merged `main` (64ad399) cleanly; at `=2` with the fix, heads, faces, hair and the doorway guard are right in
  every run looked at (prison and open world). T4's heads blame is gone.
- M: what still makes a table new at `=2`: **placed buffer views still in the tables** (80-84 % of the slots made;
  with them masked 99.3-99.6 % of new tables would be found again; 89-92 % of the differing views hold new bytes) and
  **slots the program never reads in the key** (25-29 % of new tables differ only there). I: the placed views stay
  because mesh and pixel shaders with table CBVs are at the 30-dword root budget (17-18 dwords of user data), so 2c
  gives them 1-2 root SRVs.
- M: keying by the slots read (KEY_BOTH) -25-38 % new tables, DIRECT -45-55 % slots made: **no THIN gain in prison**
  (per 1k calls +0.3 % (0.8) and -1.1 % (0.8)); KEY_NAMED -4 % per call in the open world (5 pairs). Frame: nothing
  beyond noise in any of them.
- M: "written once" is already how the layer mirrors the title's heap (14.3); I: it cannot serve the binder's pool
  tables, which lie beyond the 500,000 title slots the 1,000,000-descriptor host heap mirrors.
- M: WIDE re-tested: heads right; **`=2` itself has an intermittent fault** (white flecks on a shirt, 6 of 11 `=2`
  runs, never `=0/=1`), checks blind to it. The cuts run showed dark smudges around a face's eyes, not bisected.
- M: plain cuts: three already existed (round 22); the upload pool was built (removes ~1.6-2.2 thread-ms a frame
  of buffer creation); only THIN_KEEP shows a signal (-7.0 (2.6) thread-ms a frame).

### 14.1 Pictures at `=2` with the heads fix in (measured)

`bind-t5-pic-w0-prison` (`bind-t5-1`, `=2`, widening off, told + card checks, captures, warm): **right**. Looked at
1750 (close face), 2048 and 2825 (ponytail on the head), 3950 (the doorway guard with his head), 6960 (crowd): all
heads, faces and hair in place. Card check THE BUG 0 in all 112 lines, told check `stale ranges 0` in all 177 windows,
no ERROR. piccheck: 43 frames, 9 flagged; 6450-6960 are moments the 14 reference runs do not have (best matches are
their frames 5450-5700), 1750/5200 are tiles at a car wheel and the top edge (moment drift); none is a fault by eye.
So T4's "heads missing at `=2`" was the dropped one-shot compute (`missing-heads.md`), as the brief says.

### 14.2 What still makes a table new at `=2` (census 4, measured)

Census 4 (`VICTORY_BIND_CENSUS=1`, `draw.rs` `census::why_new`, line `bind census 4`) looks at every new table kept by
what it holds (step-1 key) and asks (1) which keys would have found it, made before in this list or in another list /
the 2 frames before: the slots the program reads only (with their places); that with the placed buffer views still in
the table masked; and with textures masked too; (2) against the last table of the same shape in this list (heap,
slot count, slots read): which slots differ, read or not, the read ones by kind; for a placed buffer view whether its
first 4 KiB are the same bytes at the new address, for a texture view whether it is the same texture.
Runs `bench-bind-t5-census-prison` / `-census-mandy` (300 s, `bind-t5-2`, `=2`), medians of the 1 s windows with
>= 1,000 new tables, first 60 s left out (343 / 337 windows):

| per frame | prison S | open world S |
|---|---|---|
| new tables kept by what they hold / read slots made in them | 7.0k / 21.9k | 6.9k / 26.3k |
| read slots made, by kind: placed buffer / other placed / buffer / texture | **18.4k (84 %)** / 0.84k / 1.38k / 0.97k | **20.9k (80 %)** / 1.60k / 2.31k / 1.44k |
| found by a key of the slots read only: same list / other list or 2 frames before | 23.4 % / 13.4 % | 25.2 % / 9.4 % |
| ... with the placed buffer views masked | **69.3 % / 30.3 % (99.6 %)** | **77.2 % / 22.1 % (99.3 %)** |
| ... and textures masked too | 69.4 % / 30.1 % | 77.4 % / 22.0 % |
| vs the last table of its shape in the list: first of its shape | 9.8 % | 10.8 % |
| ... only slots the program does not read differ | 29.1 % | 25.4 % |
| ... read slots differ | 60.6 %: only placed buffers 57.4 %, only textures 0.2 %, only buffers 1.1 %, more kinds 1.9 % | 64.2 %: 59.9 / 0.4 / 0.8 / 2.8 % |
| read slots that differ: placed buffer (same first 4 KiB at the new address) | 8.6k (0.69k, 8 %) | 9.4k (1.02k, 11 %) |
| ... buffer / texture same resource / texture another / none | 0.29k / 26 / 41 / 0 | 0.41k / 28 / 113 / 0 |
| slots NOT read that differ | 8.4k | 8.0k |


**Answer: two causes, both measured.**
1. **Placed buffer views are still in the tables** (84 % / 80 % of the slots made): 57-60 % of new tables differ from
   the last table of their shape only in read placed buffer views, and with those masked 99.3-99.6 % of new tables
   would be found again (69-77 % in the same list). The rest (textures, buffers) hardly matters: masking textures too
   adds 0.1 %. The differing placed views are really new content: 89-92 % have different bytes at the new address
   (only 8-11 % are the same data re-uploaded). So "same content at a new address" is not the lever; the views are
   per-draw data (instance and bone data in the title's per-frame ring memory).
2. **Slots the program does not read** are in the key (`tables` hashed every slot up to the last one read; with
   `VICTORY_TABLE_NAMED_ONLY=1` only the read ones are made): 25-29 % of new tables differ from their shape's last
   table only there (8.0-8.4k unread slots a frame differ), and a key of the read slots alone finds 23-25 % of the
   new tables in the same list.

**Why step 2c left the placed views in these tables (measured + inferred).** At `=2` the root SRVs are set (prison
23.2k a frame, open world 17.4k), and only 5.0k / 5.6k placed slots a frame leave new tables (the `bind placed` line:
note its "direct entries not mirrored" equals "ROOT SRVS set" because the counter is taken before the fresh test, so it
does not mean those root SRVs are in direct tables). The tables that stay new belong to shaders with table root CBVs,
and those are at the root budget: the bind cache (`candidate-5080-bind\cache\shaders`: the merge changed the translator's
fingerprint, so `bind-t5-warm1-prison` translated every prison shader afresh at `=2`: 2,964 entries, decoded by
`fault-sites\tools\bindcache.py <cache\shaders> '2026-11-30 06:00'`): of the **mesh** shaders with table root
CBVs 463 of 740 cost >= 28 of their 30 dwords (user data 18.3 dwords on average, 1.9 table CBVs), 250 have no table
root SRV at all and the others 1.5 on average; **pixel** 721 of 1,092 at >= 28 (17.0 user dwords, 2.8 table CBVs;
2.1 root SRVs where any); vertex 34 of 173; compute none (60-dword budget). The translator keeps the first root SRVs
that fit and reads the rest through the table (`emit\mod.rs` ~1524): with 3 dwords a root SRV (2 + its size word) and
17-18 dwords of user data, a mesh or pixel stage fits 1-2. Census 3 at `=1` counted 3.4-3.9 placed views a table and
a quarter to a third of tables with 6+. So the budget, not the kind of access, keeps them (they are "SRV strided",
raw or structured: the kinds 2c serves). Inferred, not counted per draw: a per-table count of "placed places over
the budget" was not added.

### 14.3 The "written once" model: what the layer already does (read in the code)

**The host heap already mirrors the title's heap as the title writes it.** The title's "create view" calls end in
`descriptor::record` and its descriptor copies (the binder's pool tables, 0x140032130) in `descriptor::copy_simple` /
`copy`; both are ours, and both call `descriptor::mirror` -> `HostHeap::mirror(index, handle, for_draw = false)`
(`descriptor\host.rs` ~3721) on the title's thread. At that moment
- a **texture view** (with a host copy) is made in the host slot of the same index, twin and all: written once;
- a **buffer view** (constant, placed, or of a buffer resource) is left null and made by the first draw that reads the
  slot (`for_draw`), because it points into a host copy of title memory (`shadow::find` + `view_home`) that is chosen,
  and may be made, only then;
- records the title copies as plain bytes are made by the heap sync at submit (`VICTORY_HEAP_SYNC_AT_SUBMIT`).
A table read "direct" (`State::table_entry`) is therefore already "a base pointer into a heap that mirrors the
title's": the title's table offset stays in the root constants, and per entry the bind does the mirror check (an
atomic compare when the record did not change: `quick_mirror`) and `readable` (memoised per list by
`VICTORY_TABLE_MEMO`). What is *not* a base pointer are the fresh tables (walk, key, dynamic slots, slots copied),
and a table is fresh for one of: (a) a constant buffer the shader reads through it (the 256-byte host alignment:
the snapshot); (b) it reaches past the host heap's title slots; (c) a 16-bit view the shader moves as integers (an
unsigned twin); and, with `=1`/`=2`, nothing else.

**Prototype `VICTORY_BIND_DIRECT=1` (default off, A/B-able; `draw.rs` `TableGroup::direct_ok`, `tables`).** With
`=1`/`=2` and share on, a table whose constant buffers are all root CBVs (`cbvs_by_root`), with no descriptor picked by
a root constant (`indexed` empty) and every descriptor the program reads in its used-resource list or read through a
root view, is not fresh: it is read in the title's mirrored slots like a CBV-free table; its root-CBV entries are not
mirrored (the root CBVs show them), its root-SRV entries are not either (as before). Counted in the `bind t5` line:
tables read direct, root-CBV entries skipped, entries walked, eligible tables made fresh all the same (b or c).

**Which binds it serves and which it cannot, and why.**
- Serves: graphics and compute tables whose only reason to be fresh was the constant buffer (a): after step 1 that
  is every table of a shader with table root CBVs that names all it reads. No dynamic slots, no key, no slot made or
  copied on THIN: textures were made at write time on the title's thread; buffer views are made in the title's
  slot at the first draw that reads it after the title wrote it.
- Cannot: (1) shaders without table root CBVs (over the CBV cap of 6 or read through the heap: 82-199 tables a frame,
  census line "NOT kept"); (2) descriptors picked by a root constant (the walk would not bring them up to date);
  (3) programs reading slots their used-resource list does not name (`table_reads` beyond the entries: nothing
  would bring those up to date for the draw); (4) tables past the host heap's title slots; (5) 16-bit twins.
- And what no descriptor model removes: **per-list data obligations**. `readable` per entry per list refreshes the
  host copy of the title bytes a buffer view shows, uploads/aliases textures and records their states, and tracks the
  depth target a draw tests. These depend on what the title wrote into the *resources* since the list began, not on
  the descriptors, so they cannot move to descriptor-write time. A native renderer has none of them (its buffers live
  on the card); here they are the ledger's job (told writes), and the walk over a table's entries stays for them,
  memoised per list.
- The cost direct reading moves rather than removes: a **placed buffer view in a ring slot** (the binder writes a
  new pool table per draw, `ghidra-findings.md` Q2) is a new record per draw, so the mirror makes it (`make_twinned`,
  ~1.35 us) per slot per draw, where the fresh path's `make_listed` makes it once a run and copies it. Census 4 says
  these are 8.6-9.4k changed read slots a frame. That is the measured question for the A/B (14.5).

### 14.4 Keying by the slots read: `VICTORY_BIND_KEY_NAMED` / `VICTORY_BIND_KEY_BOTH` (measured)

`bench-bind-t5-ab-keyn-prison` (`bind-t5-2`, 420 s, `VICTORY_AB=20,VICTORY_BIND_KEY_NAMED`, no checks; pairs = each ON
phase against the mean of its OFF neighbours, gameplay phases (>= 2,000 draws) from phase 5 on, `bindab5.py ... 2000 5`):

| KEY_NAMED ON - OFF | mean (se), n 11 pairs |
|---|---|
| new tables a frame | **-1,301 (201)**, 11 of 11 lower (-18 to -33 %) |
| slots made in new tables | **+2,952 (752)**, 1 of 11 lower |
| THIN ms per 1k list calls | +0.043 (0.055) |
| THIN thread-ms a frame | -2.5 (5.5) |
| frame median | -0.41 (0.50) ms |

Fewer, bigger tables, and no THIN gain: keyed by its own reads, a program no longer finds the table another program
made from the same descriptors (with the old key it found it and only made the slots it lacked), so the tables it
loses are bigger than the ones it gains (the named-only line: slots left unmade in new tables 45.6k vs 36.1k a
frame, phases 9-13). Not a gain as built.
`VICTORY_BIND_KEY_BOTH=1` (`2d5cea4`): looked up by the old key first, then by the key of the slots read; a new table
is kept under both. `bench-bind-t5-ab-both-prison` (`bind-t5-3`, warm, 420 s, `VICTORY_AB=20,VICTORY_BIND_KEY_BOTH`;
pairs from phase 5 on, n 11):

| KEY_BOTH ON - OFF | mean (se) |
|---|---|
| new tables a frame | **-1,544 (187)**, 11 of 11 (-25 to -38 %) |
| slots made in new tables | **-1,855 (701)**, 10 of 11 |
| THIN ms per 1k list calls | +0.013 (0.032), 3 of 11 lower |
| THIN thread-ms a frame | -2.4 (5.6) |
| frame median | -0.30 (0.45) ms |

It does what census 4 predicted for the count (a quarter to a third of the new tables found), and **THIN does not
move**. (Its warm-up run `bind-t5-warm3-prison`, same A/B: new -1,800 (193), 8 of 8.) Correctness: pictures with
KEY_BOTH + DIRECT in 14.5.

### 14.5 Reading root-CBV tables in the mirrored heap: `VICTORY_BIND_DIRECT` (measured)

`bench-bind-t5-ab-direct-prison` (`bind-t5-2`, 420 s, `VICTORY_BIND_KEY_NAMED=1` both sides,
`VICTORY_AB=20,VICTORY_BIND_DIRECT`, no checks; pairs from phase 5 on):

| DIRECT ON - OFF | mean (se), n 11 pairs |
|---|---|
| new tables a frame | **-975 (184)**, 11 of 11 |
| slots made in new tables | **-8,188 (738)**, 11 of 11 (-45 to -55 %) |
| THIN ms per 1k list calls | **-0.044 (0.031)** (-1.1 %), 7 of 11 lower |
| THIN thread-ms a frame | -3.8 (5.5); steady tail (phases 17-25, 3.0k draws, 5 pairs) -2.4 to -3.5 |
| frame median | -0.38 (0.57) ms |

Tables read direct: 1.7-3.7k a frame (ON phases; root-CBV entries skipped 2.0-5.1k, entries walked 12.7-21.7k). **But
2.8k-13.9k eligible tables a frame stay fresh**, 70-79 % of the eligible: (b) past the host heap's title slots.
The host view heap is capped (`host view heap capped at 1000000; ... count=1245184`, `dynamic descriptor slots on a
capped view heap slots=499999 title_in_place=500000`): the title's heap has 1,245,184 slots, the host mirrors the
first 500,000 and keeps 499,999 for dynamic tables. The binder's per-draw pool tables live above (inferred from
the share; (b) and (c) were not counted apart). So "written once" into a host heap that mirrors the title's cannot
serve the pool tables as the heap is laid out: they would need host room the cap does not give, or the pool region
mirrored modulo a host ring (the table's base is ours to choose: it is a root constant) with the ring's lifetime
tied to the lists in flight (not built).
The other measured fact: removing 8.2k slots made a frame bought ~1 % of THIN, because direct reading moves the
per-draw work rather than removing it: the per-draw placed buffer views at ring slots are now made by the mirror
(`make_twinned`) per slot per draw instead of by `make_listed` (once a run, then copied). The slot was never the
cost; the per-draw view is.

**Pictures, KEY_NAMED + DIRECT both on** (`bench-bind-t5-pic-nd-prison`, `bind-t5-2`, told + card checks, captures):
**right**. Looked at 1750 / 2048 (faces in the cutscene), 2825 (ponytail on the head, shirt plain), 3950 / 4150 (the
doorway guard with his head at 4150; at 3950 the door is shut, a moment drift), 6730 (crowd, every head there).
Card check THE BUG 0 in all lines ("unmarked" non-zero in 293 of 675 lines here, 283 / 265 in the w0 / w1 runs:
pre-existing), told check `stale ranges 0` in all 177 windows, no ERROR. piccheck flags 9 of 43, all moments the
reference pool lacks (6450-6960 matched to its 5450-5700) or drift; none a fault by eye. Open world, same switches
(`bench-bind-t5-pic-nd-mandy`, 8.5k draws): **right** (1850 close face, beard and hair, the money HUD; 2750 / 4250 /
6500 the deck, the man, water, foliage, the weights); card check THE BUG 0 in 672 lines, told 0 in 175 windows, no
ERROR; piccheck 9 of 41 flagged, coarse tiles at moments the pool matches at other frame numbers.

**Pictures, KEY_BOTH + DIRECT** (`bench-bind-t5-pic-bd-prison`, `bind-t5-3`, checks, captures): heads, faces, hair and
the doorway guard right (1750, 2048, 2825, 4150); card check THE BUG 0 in 674 lines, told `stale ranges 0` in 177
windows, no ERROR; piccheck 8 of 43 flagged (6450-6960 + 2750, moments). **But frame 2048 shows white flecks by the
"TE" of INMATE and white smears along the shirt's hem** — see 14.6: it is not these switches.

#### Open world: KEY_NAMED x DIRECT (measured)

`bench-bind-t5-ab-nd-mandy` (`bind-t5-2`, 480 s, `VICTORY_AB=20,VICTORY_BIND_KEY_NAMED,VICTORY_BIND_DIRECT`, no checks;
26 gameplay phases, median 6.6k draws). Two estimates: phase pairs that differ in one switch only with draws within
15 % (clean but few), and the least-squares fit over all phases (frame / THIN ~ kdraws + switches + phase order;
`abfact.py ... 2000 3`):

| ON - OFF | KEY_NAMED: pairs (5) | KEY_NAMED: fit | DIRECT: pairs (6) | DIRECT: fit |
|---|---|---|---|---|
| new tables a frame | -2,453 (154) | -2,074 (244) | -1,134 (272) | -1,297 (246) |
| slots made in new tables | -2,352 (1,213) | | -7,134 (1,617) | |
| THIN ms per 1k list calls | **-0.159 (0.041)** | -0.101 (0.055) | -0.033 (0.056) | +0.095 (0.055) |
| THIN thread-ms a frame | **-9.0 (1.0)** | -2.3 (3.1) | +2.4 (2.9) | +1.5 (3.1) |
| frame median | -2.48 (0.66) ms | -0.17 (1.29) ms | -1.28 (1.00) ms | -0.35 (1.30) ms |

In the open world the named key does lower the slots made too (unlike prison: there fewer programs share a table's
descriptors there), and THIN by ~4 % per call in the clean pairs; the fit over all phases does not resolve it. DIRECT
shows nothing on THIN here either. KEY_BOTH (the prison winner on counts) was not run in the open world.

### 14.6 `VICTORY_BIND_PLACED_WIDE=1` re-tested, and an intermittent fault of `=2` itself (measured, cause not found)

`bench-bind-t5-pic-w1-prison` (`bind-t5-1`, `=2` + `VICTORY_BIND_PLACED_WIDE=1`, checks, captures): heads, faces, hair
and the doorway guard right (2048, 2825, 3950: the heads blame is gone for good); card check THE BUG 0 in all lines,
told `stale ranges 0` in 177 windows, no ERROR. piccheck flags 2700 and 2825 (local blemish, bottom-left of the
shirt) and the late moments. By eye: **white flecks by "TE" and white smears along the hem of the prisoner's shirt**
at 2048, 2700, 2825.
Is it the widening? No. The same flecks, at the same places, are in other `=2` runs with the widening OFF, and in no
`=0`/`=1` run. Crops of the shirt at frames 2048 and 2825 (the scene at the barred window), by run:

| switch | runs with the flecks | runs without |
|---|---|---|
| `=0` / `=1` (and older references) | none | `bind-s1-pic`, `bind-s1-off`, `bind-t4-off3`, `prison-r22-candidate-check`, `r30b-prison-on`, `r31-pw1`, `r31-probe`, `r31-rebind-ab`, `r31-ffx4`, `r31-ffx-ab`, `r33-base1`, `r33-note1`, `r33-ab-note` |
| `=2`, widening off | `bind-t4-on7` (2048), `bind-t4-bis-wide` (2825), `bind-t4-bis-compute` (both), `bind-t4-bis-main` (both), `bind-t5-pic-bd` (2048) | `bind-t5-pic-w0` (2048), `bind-t5-pic-nd` (2825), `bind-t4-bis-scalar` (both: another moment, strong light) |
| `=2`, widening on | `bind-t5-pic-w1` (2048, 2700, 2825) | `bind-t4-on4` (2048), `bind-t5-pic-w1b` (2048, 2700, 2825: the repeat, `bind-t5-3`) |

The repeat with the widening on (`bench-bind-t5-pic-w1b-prison`) is clean at all three frames, heads, faces and the
doorway guard right (1750, 3950), checks clean (THE BUG 0 in 680 lines, told 0 in 177 windows), piccheck only the
late moments. So **step 2c (`=2`) has an intermittent picture fault** (white flecks and smears on the shirt; small, in 6 of 11
`=2` runs; the heads were the other, now fixed, fault), and the widening neither causes nor cures it. The checks do
not see it (card and told checks clean in every one of these runs), like the heads before. Not bisected. First
suspects, for whoever takes it: a root SRV whose bytes are read before their refresh lands (`table_srv_bytes` ->
`home.refresh` on the list; the told check covers ranges, not this read order), and the scalar-load bound
(`bis-scalar` is the only `=2` run clean at both frames, at another moment, so weak evidence). Until it is found, `=2`
is not picture-clean, and nothing built on it (KEY_*, DIRECT, WIDE) can be called picture-clean either.

### 14.7 The plain cuts of thin-profile.md's top list (code read; measured)

| thin-profile item (thread-ms then) | in the code? | switch |
|---|---|---|
| per-list container churn (~31) | **yes**, round 22: `State::clear_keep` / `spare` / `give_back`, `Deferred::clear_keep` (covers step 1's `bind_cbvs`) | `VICTORY_THIN_KEEP=1` (off) |
| byte-at-a-time `AddressHash::write` (~10) + `placed_texture` lookups | **yes**, round 22 | `VICTORY_HASH_WORDS=1` (off) |
| buffer views re-made for every list (~25) | **yes**, round 22, a per-thread CPU heap of views across lists, `verify` mode | `VICTORY_BUFFER_VIEW_CACHE=1` (off) |
| upload buffers made on THIN (~7-8) | **no** ("shortcut: pool them") -> **built**: `host.rs` `upload_pool` | `VICTORY_UPLOAD_POOL=1` (off, new) |

Round 22 measured the first three as "no gain on THIN's wall per call" (4.03 vs 3.90 us), but under the old priority
(the title's workers above THIN) and the process heap; the current set runs the chain above the title
(`VICTORY_CHAIN_PRIORITY=2`) on mimalloc (`VICTORY_ALLOC=mimalloc`), so they were measured again.

`VICTORY_UPLOAD_POOL=1`: `HostList::upload` makes its buffer at a size class (powers of two, 64 KiB-16 MiB) and the
list's `Deferred` drop hands it back once the list has run, if nothing else holds it (a COM count check), up to 256 MiB;
steps that may name it are dropped first. Its line: `upload pool ... per frame`. Today it is small: **3.0 upload buffers a
frame, 1.6-2.2 thread-ms a frame inside `HostList::upload`** with the switch off (census runs, both saves), 0.003 ms with
it on (3.0 of 3.0 taken from the pool, 3.0 given back, none held by another; `bench-bind-t5-ab-cuts-prison`). So it
removes ~1.6-2.2 thread-ms a frame of buffer creation (measured by its own timer), not the 7-8 of the old profile
(that build made one buffer per copy far more often).

Measured together first (`bench-bind-t5-ab-cuts-prison`, `bind-t5-3`, 600 s, `VICTORY_AB=20` over all four: 16
combinations, 31 gameplay phases): the four-term fit is unusable for the slow bits (BUFFER_VIEW_CACHE and UPLOAD_POOL
stay on for 4 and 8 phases in a row and alias with the replay's content: UPLOAD_POOL "+0.34 (0.14) ms per 1k calls"
is content, its own timer says it saves). Phase pairs that differ in one switch only and have draws within 15 %:

| switch ON - OFF (pairs) | THIN ms per 1k calls | THIN thread-ms a frame | frame median |
|---|---|---|---|
| THIN_KEEP (8) | -0.055 (0.030) | -7.6 (3.1) | -1.78 (0.99) ms |
| HASH_WORDS (7) | -0.198 (0.072) | -3.3 (6.0) | +1.07 (2.00) ms |
| BUFFER_VIEW_CACHE (3) | -0.086 (0.125) | +5.2 (8.6) | +3.1 (4.7) ms |
| UPLOAD_POOL (2) | too few pairs | | |

Then two-switch runs (both bits alternate within a 4-phase cycle; 600 s each, `bind-t5-3`; `abpairs.py`):
`bench-bind-t5-ab-cuts2a-prison` (THIN_KEEP x HASH_WORDS, 31 gameplay phases), `-cuts2b-prison` (BUFFER_VIEW_CACHE x
UPLOAD_POOL):

| switch ON - OFF | pairs | THIN ms per 1k calls | THIN thread-ms a frame | frame median |
|---|---|---|---|---|
| THIN_KEEP (cuts2a) | 10 | -0.064 (0.073), 8 of 10 lower | -5.9 (4.5) | -1.19 (1.01) ms, 8 of 10 |
| **THIN_KEEP, both runs pooled** | 18 | **-0.056 (0.028)** (-1.4 %) | **-7.0 (2.6)** | **-1.5 (0.7) ms** |
| HASH_WORDS (cuts2a) | 6 | -0.041 (0.096) | -2.6 (1.8) | +0.38 (0.40) ms |
| BUFFER_VIEW_CACHE (cuts2b) | 10 | +0.076 (0.057), 3 of 10 lower | -0.4 (2.8) | -0.81 (1.16) ms |
| UPLOAD_POOL (cuts2b) | 8 | -0.084 (0.157) | -4.6 (4.0), 7 of 8 lower | +0.79 (1.13) ms |

BUFFER_VIEW_CACHE's own meter at `=2`: 5.4k buffer views asked first in a list run a frame, 36.7 % hits, "SAVED 1.05
thread-ms a frame" (a hit's check 0.93 us against 1.46 us a view made): step 2c already took most buffer views out,
so there is little left for it. THIN_KEEP's own meter: 229 list states and 453 deferreds reset in place a frame, "NOT CLEAN after a reset 0" in
every line (the round-22 safety counter). The fit over all phases (`abfact.py`) does not resolve any of them
(residual sd 0.41 ms per 1k calls: the replay's content); the pairs are the measure.

**Pictures with all four cuts on** (`bench-bind-t5-pic-cuts-prison`, `bind-t5-2`, `=2`, THIN_KEEP + HASH_WORDS +
BUFFER_VIEW_CACHE + UPLOAD_POOL, checks, captures): card check THE BUG 0 in 675 lines, told 0 in 177 windows, no
ERROR, "NOT CLEAN after a reset 0" in all 85 lines; the pool took 3.0 of 3.0 upload buffers a frame, 22 MB kept.
Heads, hair and the doorway guard right (2048, 2825, 4150). **But frame 1750 (the cutscene close-up at the table)
shows dark smudges around both of the woman's eyes**; the same shot in `r31-pw1-prison` (frame 1850) and the face in
every other run looked at has clean eyes. piccheck did not flag the eyes (it flags a tile at the table's edge).
Not resolved: the two bisect runs (`bind-t5-pic-pool-prison`: the pool alone; `-pic-r22-prison`: the three round-22
cuts) were queued and **cancelled unstarted** at the owner's change of priority. Read of the pool's code: buffers go
back only when the list is reset ("only after the list's last submission finished"), only when no one else holds them,
and the texture paths zero their staging before use (`texture.rs` ~1221, ~1291); `copy_texture_region`'s staging is
filled whole by its deferred fill. No hazard found by reading, so the eyes may be the `=2` fault of 14.6 (also a
character-detail look: flecks on cloth, smudges on a face) — not shown. **None of the four cuts is picture-verified.**

### 14.8 What this says about "more things PC native" on THIN (inferred from the measurements above)

- **Tables are no longer what THIN's time follows.** At `=2` in prison, KEY_BOTH removes 25-38 % of the new tables
  and DIRECT 45-55 % of the slots made, each 11 of 11 pairs, and THIN per 1k list calls moves +0.3 % and -1.1 %
  (standard errors 0.8 % each). Step 1 bought -23 % THIN per call (5.67 -> ~4.3) by removing the per-draw CBV
  descriptor *and* its snapshot slot work; what is left in the table path is cheap per unit, or moves elsewhere
  when removed (DIRECT: the per-draw placed views are then made by the mirror).
- **The per-draw part that is left is data, not binding**: 18-21k placed buffer views a frame in new tables (and
  17-23k root SRVs set) are per-draw instance/bone data at new addresses with new bytes (89-92 %). A PC-native
  renderer passes such data by offset into a buffer it owns, not by a descriptor a draw. The layer's equivalent is
  a **per-draw argument block** (not built; translator work): one root CBV per stage holding, per placed place,
  (index of a persistent raw view of the host copy, byte offset, byte size); the persistent raw view made once per
  host copy (the 116-355 host copies a frame of census 3: "written once"); the shader reads
  `ByteAddressBuffer(ResourceDescriptorHeap[index])` at offset + address with the same per-dword bound as 2c
  (`Lower::srv_bound`). It costs 2 root dwords a stage whatever the number of places (2c: 3 a place, which is why
  mesh and pixel shaders fit 1-2), so every placed place leaves the tables; census 4 says 99.3-99.6 % of the new
  tables would then be found again, and no placed view is made per draw (~1.3 us each today, 18-21k a frame:
  an upper bound of ~25 thread-ms, about 12 % of THIN). Risks: host copies remade/moved while a list holds an
  index (the persistent view must live as long as the copy, released through the retire line), and the told /
  refresh obligations of each place stay per list as today.
- **The host heap cap limits "written once" for tables**: the host view heap holds 1,000,000 descriptors, the
  title's heap 1,245,184; the layer mirrors the first 500,000 title slots and keeps 499,999 for dynamic tables.
  The binder's per-draw pool tables appear to lie above the mirrored part (70-79 % of DIRECT-eligible tables
  stayed fresh). With fewer fresh tables (KEY_BOTH, DIRECT) the dynamic part could shrink, but not enough to
  mirror all 1.245M.

### 14.9 Not measured, not done

- No THIN profile (sampler) at `=2`: where THIN's ~3.8-4.2 us a list call goes now is the open question; the
  table counts no longer predict it.
- KEY_BOTH in the open world; any of these on Series X.
- The bisect of the dark eye smudges (14.7): two picture runs cancelled unstarted.
- The `=2` flecks: not bisected (14.6).
- `VICTORY_BIND_PLACED_WIDE`: counts and THIN not A/B'd (only pictures); it stays off on its picture record anyway
  (no evidence of a gain, and the `=2` fault is open).
- Per-table count of "placed places over the root budget": inferred from the cache scan, not counted per draw.
- No release build run; diag builds only (`check --release` compiles clean).
- Nothing merged to `main`, nothing pushed.

### 14.10 Recommendation, and where this work stops

Concluded at the owner's change of priority (2026-11-30): a critical-path trace (`serial-stages.md`) puts translation
at 0.2-1.5 % of what the frame waits on and `victory-submit` at 93-96 %, which fits everything above (THIN work
removed did not move the frame beyond its noise). So:
- **Merge nothing of 14.4-14.7 for speed.** KEY_BOTH and DIRECT are right in pictures as far as `=2` is (14.5) and cut
  tables and slots a lot, but buy no THIN per call in prison; KEY_NAMED's open-world -4 % per call (5 pairs) is the
  only THIN gain of this round, and it is not worth carrying while THIN is not on the critical path. THIN_KEEP
  (-1.4 % per call, -7.0 (2.6) thread-ms, -1.5 (0.7) ms frame over 18 pairs) is the only cut with a signal, and it is
  not picture-verified (the eyes, 14.7).
- **`=2` must not be merged as it is**: it has an intermittent picture fault (14.6) the checks do not see.
- If binding work resumes: (1) bisect the `=2` flecks first (`VICTORY_BIND_PLACED_SKIP=scalar|compute|graphics`, one
  switch per picture run, several runs each: the fault shows in about half the runs); (2) finish the eyes bisect
  (`bind-t5-pic-pool-prison` / `-pic-r22-prison`, as queued in `scratchpad q7`, re-make from 14.7); (3) a THIN profile at
  `=2` (`thinprof.py`) before any more table work; (4) only then the per-draw argument block (14.8).
- Default-off switches left in the tree: `VICTORY_BIND_KEY_NAMED`, `VICTORY_BIND_KEY_BOTH`, `VICTORY_BIND_DIRECT`,
  `VICTORY_UPLOAD_POOL`; census 4 under `VICTORY_BIND_CENSUS=1`. With all unset the paths are as before (one extra
  `bind t5` and `upload pool` line every 5 s with `VICTORY_BIND_NATIVE` set; `HostList::upload` times itself).

**Runs** (all `bench-bind-t5-*`, Series S, own cache folder): `warm1-prison` (bind-t5-1, warm-up; it translated every
prison shader afresh), `pic-w0-prison`, `pic-w1-prison` (bind-t5-1); `census-prison`, `census-mandy`,
`ab-keyn-prison`, `ab-direct-prison`, `pic-nd-prison`, `pic-nd-mandy`, `ab-nd-mandy`, `pic-cuts-prison` (bind-t5-2);
`warm3-prison`, `ab-both-prison`, `pic-bd-prison`, `pic-w1b-prison`, `ab-cuts-prison`, `ab-cuts2a-prison`,
`ab-cuts2b-prison` (bind-t5-3). Captures `captures-bind-t5-*` with `.piccheck.html` beside them. The first
`ab-cuts-prison` launch (660 s) was refused by the runner (600 s is its most) and run again at 600 s.
**Tools** (`fault-sites\tools`, new): `bindcensus4.py`, `bindab5.py`, `abfact.py`, `abpairs.py`, `bindcache.py`.

## 15. Engineer TH (2026-12-01, night): translation on tonight's build, step 1 brought in

Tree `candidate-5080-thin\native` (git worktree, branch `thin-native`, local, not pushed), made from `integrate`
0f97598 (81f13a5 + `VICTORY_WC_INPLACE_BELOW`, default 40 = no change). Builds `thin-N` (diag, `--features
diagnostics`, target dir `target\thin`). Own cache folder `candidate-5080-thin\cache` (copies of
`cache-async-study`'s `images` and `pipelines`; translations of this tree only). Tags: **[M]** measured (run named),
**[I]** inferred, **[D]** read in the source. Every frame time here is the **diagnostics build at a 960x540 window**.

### 15.0 The merge (commit `50b5106`) [D]

`git merge bind-rewrite` (2d5cea4) into `integrate` 0f97598: 18 files, +2,452. One textual conflict, `draw.rs`
`build_slots` (the table CBV's CPU fill): bind-rewrite made a root CBV's fill a plain `defer_fill` (never
`FillTo::Slot`), integrate added round 28B's `card_constant_twin` and the in-place extent note after
`defer_constants`; both kept. `host.rs` and `pipeline.rs` merged by themselves (integrate's changes there do not
touch bind-rewrite's: the upload pool, `fill_scratch(_padded)`, the census). Two **semantic** conflicts the markers did
not show, both from round 28B (`VICTORY_FILL_FROM_CARD`, implied on by `VICTORY_WC_INPLACE=1`: a constant buffer in
the wc arena is bound on the arena where 256-aligned, else copied by the card into the list's constant memory,
because in place a CPU fill reads the card's memory through the bus, ~25 ns a byte):
- `build_slots`: the card's branch `continue`d before the root CBV was noted (`bind_cbvs`): with `VICTORY_BIND_SHARE`
  off, a table CBV in the arena read as a root CBV got its address from `table_cbv_gpu` instead (a CPU fill: right
  bytes, slow). Now noted, as the other branches do.
- `table_cbv_gpu` (the shared tables' root CBVs, `VICTORY_BIND_NATIVE>=1`): went live / ordered snapshot / **CPU
  fill**; it now asks `card_constant` first, as `build_slots` and `root_view` do, with the verify twin and the extent
  note of the fill path. Counted at the end of the `bind native` line ("root CBVs brought by the card").
Build `thin-1` = 50b5106: diag `Finished` 3m 30s, 12 warnings in victory-gpu (as `integrate`), none new.

### 15.1 Step 1 of the brief: does translation matter now? The city, traced [M]

Run `th-crit-s-city`: build `integrate-2` (tonight's combined build, warm in the shared cache), city save, Series S,
the full S switch set + `VICTORY_CRIT_TRACE` (whole run), 360 s. Walk `crittrace.py th-crit-s-city --skip 60` (all
9,959 frames after the first 60 s with >= 20,000 list calls; the run's whole-run score 37.35 ms, 4,576 draws) and
`tools\th\critlag.py` (close -> translated). Output: `serial-traces\th-crit-s-city.walk.txt` (trace deleted after).
For comparison the two Series S / X columns of `serial-stages.md` 2.1-2.3 (older build, before tonight's memory work).

| | **city S, tonight** | prison S (serial-stages) | open world X (serial-stages) |
|---|---|---|---|
| frame mean / median / p90 | 38.8 / 35.2 / 51.6 ms | 47.0 / 43.9 | 58.2 / 54.8 |
| translated list calls a frame | 43.7k | 44.6k | 58.2k |
| **submitting thread** on the path | **25.1 ms (65.0 %)** | 44.3 (94.6 %) | 54.0 (93.2 %) |
| title (its work while nothing waited) | 7.7 ms (20.0 %), of it **3.7 its own frame-pacing wait**, 4.0 work | 1.3 (2.7 %) | 0.7 (1.2 %) |
| card / present | 4.1 ms (10.6 %), of it 3.5 value wait | 1.2 (2.5 %) | 2.4 (4.1 %) |
| **translation** (queued + translating + pending) | **1.71 ms (4.4 %)**: queued for a free thread 0.87, a list being translated 0.51, a list not translated yet 0.33 | 0.09 (0.2 %) | 0.87 (1.5 %) |
| THIN a frame: wall / on a processor | 180.4 / **167.6 thread-ms** (93 %) = **3.84 processor-ms per 1k list calls** | 183.5 / 164.0 | 271.4 / 234.8 |
| longest list vs mean list | 15.7 ms vs 0.84 | 17.0 vs 0.90 | 26.2 vs 1.27 |
| most path time any one list held (mean / p90) | 1.38 / 4.43 ms | 0.08 / 0.00 | 0.65 / 0.00 |
| a list: title's close -> translated (median / p90 / p99) | 5.9 / 15.7 / 29.0 ms (4.4 % > 20 ms, 0.6 % > 33 ms) | 4.9 / 14.7 / 28.5 | 10.1 / 25.5 / 48.4 |
| submitting thread: jobs wall / on a processor; idle | 29.8 / 26.5 ms (89 %); idle 7.3 (value 3.8, empty line 2.6, lists not translated 0.96) | 43.7 / 37.4; 1.6 | 53.6 / 46.0; 2.7 |
| helpers (wide) | 199 jobs, 36.2 thread-ms | 294 / 79 | 336 / 70 |
| title's token / present / pacing wait | 4.6 / 2.1 / **6.3 ms** | 13.4 / 7.3 / 0.6 | 19.1 / 8.8 / 0.1 |
| busy logical processors (of 16) | **15.2** | 15.5 | 14.2 |

**Reading [M, with the inference marked I].** On tonight's build the city frame is no longer held by the submitting
thread alone: it is 65 % of the path (25 ms), the title's own work and frame pacing 20 % (the title waits 6.3 ms a
frame for its own pacing: in the light half of this replay the frame sits at the 30 fps cap; I: the pacing share would
vanish in heavier scenes), the card 10.6 %. **Translation is 4.4 % of the city's path (1.7 ms a frame), up from
0.2-1.5 %**, and half of it is a piece *queued for a free translating thread* (0.87 ms): with 15.2 of 16 logical
processors busy, the six THIN threads have no idle core to start on. THIN itself costs 167.6 processor-ms a frame
(3.84 per 1k calls), the same per call as the prison trace on the older build. So [I] translation is now on the path
in the city by ~1.7 ms, and work removed from THIN can show on the frame two ways: directly (shorter queueing and
translation on the path) and through the submitting thread's core (it shares cores with THIN). The prison and open
world were not re-traced tonight (one slot; 15.4).
The city replay's draws swing 2,700-8,900 a frame (heavy part 6,300-8,900 at 38-51 ms, light part 3,000-4,800 at
32-35 ms, the 30 fps cap); a split of the path by heaviness was not walked (the `--json` rows were not kept).

### 15.2 Step 1 (`VICTORY_BIND_NATIVE=1`) on tonight's build: checks, counters, pictures

**Warming without the game slot (tried; half works) [M].** `fault-sites\tools\th\warm.ps1` runs `victory warm --used`
(the 3,167 pipelines earlier runs drew with first, `early-pipelines.txt` of the cache's book) with exactly a bench
run's environment (`env.txt` of `lead-city-warm`) + `VICTORY_BIND_NATIVE=1` + my cache folder, through safe-build beside
a picture test: 3,167 made in 661 s, 0 failed. The next run found its **translations** warm (`hits=740 misses=22`), but
the **host pipelines** were not: 1,000-1,600 "being made" for ~80 s from the diner cutscene on (07:39:40-07:41:00 in
`th-pic1-s-prison`, frames ~1750-2300) with 300 ms frames, where a warm run makes ~0-160. So the driver's cache did not
keep (or never got) what the warm processes made (I: evicted between 02:14 and 02:38 by other builds' pipelines, or
keyed per process). The first run of a new build folder is still the warm-up; the offline warm only saves the
translations' share.

**`th-pic1-s-prison`** (thin-1, prison S, full S + `VICTORY_BIND_NATIVE=1` + told and card checks, captures, 480 s):
- Checks [M]: card check **THE BUG 0 in all 147 lines**; told check **`stale ranges 0` in all 247 windows**; no ERROR;
  no device removal.
- Counters, warm window 07:42-07:48 (median of the 1 s `bind native` lines; `tools\th\bindline.py`) [M]: stages with
  table root CBVs 7.5k a frame; root CBVs set 12.5k (from the table's own snapshot 4, CPU fills 10.5k, **brought by the
  card 2.0k** = the wc-arena constants the merge fix routes through `card_constant`, ordered 0, live 0, zeros 0); new
  tables kept by content 4.5k, found again 2.2k at the same title table + 2.7k at another; made the old way 141 new /
  215 found (shaders without table root CBVs); slots made in new tables 15.0k; constant buffers left out 6.2k; THIN
  4.13 ms per 1k list calls (with the checks on: not a timing). The same shape as T's step-1 numbers (section 5).
- Pictures [M, by eye at full size]: 2700 / 2825 (the INMATE shirt: plain, no flecks), 3950 / 4150 / 4450 (the
  doorway guard, head on), 4950-5950 (crowd, hazy interiors: known) right. **Frame 2048 (the diner cutscene, the
  waitress from the front) shows dark, hard-edged blotches on her pink shirt** (lower front, the sleeve); the same shot
  in `bind-s1-pic-prison` 1750 (=1, older build) and `bind-t5-pic-bd-prison` 1750 (=2) is clean, and no run on
  tonight's integrate build has captured that shot. Frame 1750 was still the loading picture. piccheck: LOOK (4 of 23
  flagged: 256 and 2048 "COLD" (pipelines being made), 4096 a corner blemish at x=940-960, 5950 a moment no reference
  has); it did not flag the shirt.
- **Why 2048 is not a verdict [M]:** it was saved at 07:40:40, inside the pipeline storm above (749 being made, ~2,400
  draws a frame dropped for want of a host pipeline). Note that every prison run drops ~2,500 draws a frame in this
  cutscene even warm (`int-pic-full-s-prison` 2,467-2,877 at 1750/2048 with 81-162 being made; T5's runs 2,497-2,577 at
  1750 with 0 being made), and ~270 a frame elsewhere: the diner is the one scene where a pipeline storm can change
  *which* draws are missing. The warm repeat with captures every 25 frames over 1600-2300 is `th-pic1b-s-prison`.

**The city path by load [M]** (`crittrace.py --json` rows split by the frame's translated list calls,
`tools\th\rowsplit.py`; `serial-traces\th-crit-s-city.split.txt`):

| list calls a frame | frames | frame mean | submit | title | card | **translation** (queued / translating / pending) | THIN processor-ms (per 1k) | busy |
|---|---|---|---|---|---|---|---|---|
| < 40k (30.7k) | 5,218 | 32.8 ms (the 30 fps cap) | 66.1 % | 27.0 % | 4.6 % | **2.2 %, 0.73 ms** (0.37 / 0.20 / 0.17) | 125.0 (4.07) | 15.0 |
| 40-55k (46.8k) | 2,401 | 40.0 ms | 69.9 % | 14.0 % | 11.1 % | **4.9 %, 1.97 ms** (1.04 / 0.53 / 0.40) | 178.8 (3.82) | 15.5 |
| 55-65k (59.6k) | 1,054 | 46.1 ms | 63.5 % | 15.1 % | 15.7 % | **5.7 %, 2.63 ms** (1.33 / 0.71 / 0.59) | 220.1 (3.69) | 15.3 |
| >= 65k (77.4k) | 1,286 | 54.5 ms | 56.5 % | 14.3 % | 21.0 % | **8.2 %, 4.44 ms** (2.19 / 1.62 / 0.62) | 276.0 (3.57) | 15.4 |

So the heavier the city frame, the more of it waits on translation: 4.4 ms in the heaviest eighth, half of it a piece
waiting for a free translating thread on a machine with no idle processor. THIN work removed now has a direct path to
the frame in the city's heavy frames, besides the core it frees for the submitting thread.

**`th-pic1b-s-prison`** (thin-1, the same settings warm: translations `hits=3029 misses=0`; captures every 25 frames
1600-2300, then 2700, 2825, 3950, 4450) [M]: card check THE BUG 0 in all 129 lines, told check 0 in all 211 windows,
no ERROR. The pipeline storm still came at the start (1,000-1,500 being made, 300 ms frames 08:37:07-08:37:18 UTC) but
was over by the diner (78-314 being made at 1600-2050, 0 from 2275).
- The diner, frame for frame: the waitress's front shot is frame 1925 here; **her shirt is clean pink**, and the faces
  1750-2075 (eyes included) are right. pic1's blotches were the cold storm, not the merge.
- **Frame 2825 (the cell window): white flecks above the "TE" of INMATE and white smears on the shirt's left edge** —
  the fault T5 found in 6 of 11 `=2` runs (14.6) and in none of 13 `=0`/`=1` runs. Side by side at 2825
  (`scratchpad` crops, same region): thin-1 `=1` flecked; `int-pic-full-s-prison` (integrate-1, `=0`, tonight) clean;
  `bind-s1-pic-prison` (T's `=1`, before the main merge) clean; `bind-t5-pic-w1-prison` (`=2`) flecked alike. 2700
  shows the same spot more faintly. Doorway guard (3950 / 4450): right.

### 15.3 The white flecks are a fault of the table root CBVs, not of `=2` [M + I]

- [M] They appear at `=1` on tonight's build (one warm run of one, frame 2825), exactly where and as T5's `=2` runs show
  them. [D] T5 never pictured `=1` after merging main (d76a7c9, the missing-heads fix `VICTORY_BAKE_CHAIN` on by
  default); every `=1` run in T5's clean list predates it. So "6 of 11 at `=2`, 0 of 13 at `=0`/`=1`" compared `=2`
  after the bake fix with `=1` before it.
- [I] What `=1` and `=2` share and `=0` does not is the table root CBV: the translator reads a table's constant
  buffer through a root CBV bound by address (`lower.rs` `table_cbv`), the host chooses that address per draw
  (`draw.rs` `table_root_cbvs` -> `table_cbv_gpu`: live, card, ordered, CPU fill) and keys tables without the CBV
  slots and the title's table address (`tables`, `cbvs_by_root`, the found-at-another-table path). The flecks sit on
  the INMATE print, which the title bakes into the character's texture atlas once per character load (ped baker draws,
  then `CS_CompressBC1Mip0`/`BC3Mip0` and five more compute programs, `missing-heads.md`); since the bake fix that chain
  runs every time, through these paths.
- **Step 1 must not be merged until this is found** (the lead agreed, 03:50).

**First suspect: reads past the bound buffer (T2's open risk, section 9).** A CBV descriptor bounds reads (the old
path: the buffer's 256-byte round, zeros past it); a root CBV has no size, so a program that reads past the buffer the
title bound reads the next bytes: the next fill in the list's scratch, or in place the wc arena's next per-draw data,
which differ from run to run (an intermittent picture). [I] The console's buffer resource has a record count, and a
scalar buffer load past it returns zero, so zeros past the title's size are the console's answer, not a mask.
Built (branch `thin-reach`, commit `c0ef3ef`, build `thin-2`; plus a per-program tally, build `thin-3`):
- translator: per table root CBV, how far the program's reads at fixed places reach (`s_buffer_load` immediate +
  width; `u32::MAX` when one is at a computed address): `HostShader::table_cbv_reach`, cache key `bindN 3`;
- host: `State::cbv_reach`: when the title's record is shorter than that reach past its 256-byte round, the root CBV
  gets a copy of the bytes followed by zeros up to the reach (at most 64 KiB) at submission (`VICTORY_BIND_CBV_REACH`,
  on with `=1` unless `=0`); counts at the end of the `bind native` line (looked at / computed / SHORTER / KB lacking /
  padded) and, every 5 s, `bind reach by program`: the top 12 (program name, hash, descriptor, binds a frame, bytes
  bound, reach). Computed-place reads are counted and named, not padded.
Run `th-reach1-s-prison` (=1 on that build, checks, captures 1800-2050 and 2500-3100 every 50, 3950, 4450).
**If the flecks stay**, the next suspect in the code `=1` and `=2` share is, in order: (1) the found-at-another-table
path of `tables` with sharing on, which notes the new table's title slots (`slot_tabled`) but not its texture slots
(`texture_slot_tabled`, `mirror_after`), so a texture the bake also reads by index may not be brought up to date for
that draw; (2) `table_cbv_gpu`'s choice of bytes (a CPU fill deduplicated per list by `fill_scratch`, where `=0` filled
per slot). (1) is separated from the root CBV itself without a new build: `VICTORY_AB=1000,VICTORY_BIND_SHARE` keeps
sharing OFF for a whole run (phase 0 never ends) while the shaders still read root CBVs.

### 15.4 Reads past the bound buffer: ruled out at fixed places; reads at computed places remain [M]

**`th-reach1-s-prison`** (build `thin-3` = `thin-reach` 7fd799d: `=1` + the reach padding + the per-program tally;
translations warm from the offline warm, 735 hits / 22 misses; told + card checks; 480 s):
- Checks: card check THE BUG 0 in all 146 lines; told check 0 in all 245 windows; no ERROR.
- **Table root CBVs bound shorter than the program's fixed-place reads (past the 256-byte round): 0 in all 573
  lines; nothing padded.** So the padding changes nothing and is not the cause (the lead's rule: a count of 0 rules
  it out whatever the picture shows). `tools\th\reach1-sum.txt` (`reachsum.py`).
- The bake chain's programs read inside their buffers: `CS_CompressBC1Mip0` / `BC3Mip0` / `BC7Mip0` bound 16 B,
  read to 12 B; `CS_Texture2DMipmap2/3/4_RGBA` bound 96 B, read to 16 B. The ped baker's vertex program has no table
  root CBV bind in the tally.
- **Reads at computed places** (no bound covers them on a root CBV): 341 binds a frame (median; max 521), 36 programs,
  e.g. `ptfx_CS_PreRenderSprite` (~1,800 binds a frame when particles are up, bound 736 B), the ray-binning /
  ray-traced shadow compute programs (832 B), `CS_Primary_Schedule` / `CS_IrradianceCache_Schedule` (560 B),
  `PS_CalculateGhosts` (lens-flare ghosts, 2,704 B), `PS_FogVolumeProxy` and the fog/lighting gathers (32,304 B),
  `CS_ClusterLightsWorldSpace` (4,112 B), `CS_ShadowTileClassify` (656 B), `ps_light_proxy_conservative` (bound
  **0-128 B**), `VS_draw` (144 B), the UI batchers.
- **Pictures: the white flecks above the "TE" of INMATE look the same** (the cell-window moment fell at frame 2000
  in this run), **but that frame was taken at 830 pipelines being made** (a new exe folder: pipelines cold until
  ~frame 3950), so by the warm rule (below) it is not a verdict; the warm `=1` observations stay 1 of 1 (pic1b 2825). (This run is `=1` as far as rendering goes: nothing was
  padded.) In the op listing of that frame (partial: 797 named draws of 294 programs) the computed-read programs present
  are `PS_CalculateGhosts`, `CS_WorldSpaceFogVolumeClusters` and `VS_draw`; none of the bake chain's.
- [I] So the flecks are most likely made after the bake, by a lighting or lens-flare pass in that sunlit shot reading
  past its constant buffer at a computed place (garbage on a root CBV, zeros on the descriptor and on the console),
  not in the baked decal. Not shown yet: the dumps of the next run should place them.

**Next run, queued: `th-share0-s-prison`** (thin-3, `=1`, `VICTORY_AB=1000,VICTORY_BIND_SHARE`: table sharing off for
the whole run, the shaders still reading root CBVs, which then show the table's own bytes; `VICTORY_DUMP_TARGETS=1`:
every target written in frames 1950, 2000, 2050, 2100, 2650, 2700, 2750, 2825, 3950; `VICTORY_CHAIN_OPS=1`).
Rule: flecks gone in the window frames = the shared-table path (a lead, not a verdict: count the warm fleck-moment
frames); flecks there = the root CBV read itself, and the dumps name the first target that carries them.

**Built for that case, not run (`thin-4`, branch `thin-reach`):** `VICTORY_BIND_CBV_COMPUTED` (translator; unset or
`heap` = on): a program that reads a table constant buffer at a computed place is lowered again without table root
CBVs (its constant buffers stay descriptors, bounded as before and as on the console); counted in the `bind native`
line ("of them for a read at a computed place"). Cost: those programs' tables stay per draw (the 36 programs above;
~340 binds a frame in prison). A finer version would keep only the computed-read places off (as `TABLE_SRVS_OUT` does
for 2c).

### 15.5 Where THIN's time goes at `=1` (sampled; with the checks on) [M]

`thinprof.py` for 60 s of `th-pic1-s-prison` (07:41:27-07:42:27 UTC, warm part; thin-1 `=1`, told + card checks on, so
the told check's lock is in it), analysed by `thinan.py` with the PDB: `fault-sites\th-prof-pic1.txt`. 51.1 ms frames,
6,038 draws, 49.6k list calls a frame; THIN 178.7 processor-ms a frame (3.50 CPUs), the six threads 33 % idle waiting
for recordings.
- `draw::State::bind` 155 thread-ms a frame (busy 143) of THIN's 307 wall; in it **`tables` 110 (busy 101)**: the
  table key's walk over every slot's record and its hash, the found path's per-entry `readable` (memoised), and for the
  4.5k new tables a frame `build_slots` 64 (`make_listed_in` 33: views made 18, of them `CreateShaderResourceView` 10).
- Hashing: `make_hash` 11, three `hash` impls 25, `AddressHash::old` 7.3 (byte at a time) + `write` 8.2: ~40 thread-ms
  a frame of THIN is hashing table keys and memo keys; `VICTORY_HASH_WORDS` addresses the byte-at-a-time part.
- `readable` 26 (of it the told check's `ledger::check::bound` 17, a check cost, not THIN's own), `defer_refresh` 22
  (12 of it waiting on that check's lock), `shadow::find/lookup` 9.8, the table memo 11.5, the driver: draw/dispatch and
  state calls ~17 direct + `CreateShaderResourceView` 10.
- So after step 1 the bind still walks: per bind, every slot of every table is read and hashed to find the table again
  (`tables` own code + hashing ~45 of the 101 busy), and per list each entry is made readable. "A bind should walk
  nothing" needs the key without the walk: the binder hook of 3.4(b) (only class C changed: the view part is the last
  table's) or the per-draw argument block of 14.8 for the placed views; neither was built tonight (15.6).

**`=0` on tonight's build at the same frame [M]:** `int-pic-base-s-prison` (integrate-1, 05:00 tonight) frame 2825: the
INMATE shirt clean, like `int-pic-full-s-prison`. So tonight: `=0` 2 of 2 clean, `=1` 2 of 2 flecked.

**Process lessons of the night (for whoever continues):** (1) check that a queued run has not started before
withdrawing it (I stopped my own `th-pic0` 3 minutes in); (2) an offline `victory warm --used` warms the translations
but not the driver's pipelines, takes 10-20 minutes, and holds the game slot after the picture test it runs beside
ends (`run.ps1` waits while any `victory.exe` lives): only start it where it can finish inside that test; (3) prison
frame numbers drift by 500+ between runs (the A presses can skip parts of cutscenes): capture densely around a moment.

**The warm rule, and which frames of tonight's runs pass it [M]** (a picture is judged only when fewer than 50 host
pipelines were being made at its capture; `tools\th\capwarm.py <label> [frames]`, full table
`tools\th\capwarm-tonight.txt`):
- `th-pic1-s-prison` (thin-1, first run of the folder): not warm at 1024-2825 (1,588 -> 187 being made); warm from 3950
  on (3950, 4096, 4150, 4450, 4950, 5450, 5950, 8192). Its 2048 diner blotches are therefore no verdict.
- `th-pic1b-s-prison` (thin-1, second run): not warm 1024-2100 (1,487 -> 78; the diner shot 1925 at 82); warm from 2125
  on (2125-2300, **2700, 2825**, 3950, 4096, 4450, 8192). **The flecks at 2825 are a warm observation.**
- `th-reach1-s-prison` (thin-3, first run of the folder): not warm 1024-3100 (1,882 -> 144; **the window frame 2000 at
  830**); warm 3950, 4096, 4450, 8192.
- References used, all warm: `int-pic-full-s-prison` 2825 (0; its 1750/2048 are not: 162/81), `int-pic-base-s-prison`
  1750 and 2825 (0), `bind-t5-pic-w1-prison` 2048/2825 (0), `bind-s1-pic-prison` 1750/2825 (0).
- So: warm `=1` on tonight's build, window shot: **1 of 1 flecked** (pic1b 2825); warm `=0` tonight: 2 of 2 clean;
  warm `=2` (T5): flecked in 6 of 11.

### 15.6 Commits, builds, runs and files (engineer TH)

- Branch `thin-native` (worktree `candidate-5080-thin\native`, local, not pushed): **`50b5106`** = `integrate` 0f97598
  + `bind-rewrite` 2d5cea4 (the merge, with its two round-28B fixes; 15.0). Build `thin-1`.
- Branch `thin-reach` (from 50b5106): `c0ef3ef` table root CBV reach (translator `HostShader::table_cbv_reach`, cache
  key `bindN 3`; host padding `VICTORY_BIND_CBV_REACH`) = build `thin-2` (not run); `7fd799d` the per-program tally
  (diagnostics) = build `thin-3`; `b76ff53` `VICTORY_BIND_CBV_COMPUTED` (translator, default on with `=1`) = build
  `thin-4`. All diag builds `Finished`, 12 warnings in victory-gpu as on `integrate`; `cargo check --release -p
  victory` clean at 50b5106 and at b76ff53 (71 warnings, none new).
- Runs (all Series S, full S + `VICTORY_BIND_NATIVE=1` unless said, own cache folder): `th-crit-s-city` (integrate-2,
  trace), `th-pic1-s-prison`, `th-pic1b-s-prison` (thin-1, checks, captures), `th-reach1-s-prison` (thin-3), `th-share0-s-prison`
  (thin-3, sharing off, target dumps), `th-cbvc1-s-prison` (thin-4). `th-pic0-s-prison` (integrate-2 control) was
  stopped by me 3 minutes in (no pictures). The city A/B `th-ab1-s-city` was withdrawn before it started: no timing for
  a build with a picture fault.
- Tools (`fault-sites\tools\th\`): `warm.ps1` / `warm-pieces.ps1` (offline translation warm in pieces that end inside a
  non-timing test), `walk.sh`, `critlag.py`, `rowsplit.py` (critical path by frame load), `bindline.py` (bind native
  medians), `reachsum.py` (reach counters and the per-program tally), `capwarm.py` (pipelines being made at each
  capture: the warm rule), `dumpsheet.py` (contact sheet of `VICTORY_DUMP_TARGETS` output), `prof-during.ps1`
  (THIN sampler beside a run of mine). Trace kept as rows only (`serial-traces\th-crit-s-city.rows.json`, walk, split).

### 15.7 Where this stands, and the next step (engineer TH, hand-back)

**Verified (measured):**
- Translation is on the city's critical path on tonight's build: 4.4 % of the path (1.7 ms a frame), 8.2 % (4.4 ms) in
  its heaviest frames, half of it waiting for a free translating thread; THIN 168 processor-ms a frame (3.84 per 1k
  calls) on a machine 15.2 of 16 busy. Work removed from THIN can now reach the city's frame directly.
- Step 1 merges onto `integrate` (`50b5106`, two round-28B semantic fixes) and passes the told and card checks in
  every run (3 runs), with its counters as in T's section 5.
- **Step 1 is not picture-clean on tonight's build**: warm `=1`, the cell-window shot, frame 2825: white flecks above
  the "TE" of INMATE (1 of 1 warm; `=0` tonight 2 of 2 clean; T5's `=2` 6 of 11). It is a fault of the table root CBV
  path shared by `=1` and `=2` (T5 never pictured `=1` after the bake fix).
- Reads past the bound buffer at fixed places: 0 binds (padding is not the cause). Reads at computed places: 341 binds
  a frame, 36 programs.

**Safe to merge: nothing** from this work. `thin-native` 50b5106 with the switch unset should render as `integrate`
(every bind-rewrite path is behind `VICTORY_BIND_NATIVE`), but no `=0` run of that build was pictured, and merging it
makes every translation cold once (translator source and cache key change).

**Not done:** the frame A/B of step 1 on any save (withdrawn: no timing for a build with a picture fault); the
open-world trace; THIN_KEEP's picture bisect (its eye smudge was in a `=2` run, so it may be this same fault); the `=2`
flecks bisect as such (superseded: the fault is `=1`'s too); the per-draw argument block and the binder hook (15.5).

**Next step, in order:**
1. `th-share0-s-prison` (queued; thin-3, sharing off for the whole run, target dumps at 1950-2100 / 2650-2825, chain
   ops). Judge only frames that pass the warm rule (`tools\th\capwarm.py th-share0-s-prison`). Flecks gone in warm window
   frames: the shared-table path (the moved-table path's texture-slot notes first). Flecks there: the root CBV read
   itself; then open the dumps of a warm fleck frame (`tools\th\dumpsheet.py`) and find the first target carrying them
   (G-buffer, lighting, flare), and its writer in `frame-<n>-ops.txt`.
2. `th-cbvc1-s-prison` (queued; thin-4, computed-read table CBVs kept as descriptors; translations warm, pipelines not):
   withdraw it if share0's warm window frames are clean; if it gives no warm window frame, requeue once as
   `th-cbvc2-s-prison`. Flecks gone in warm frames across 2-3 runs = the fix candidate; then picture the city and open
   world, then the same-run A/B (`VICTORY_AB=20,VICTORY_BIND_SHARE,VICTORY_THIN_KEEP`) on the three saves.
3. Only after the picture is clean: the step-1 A/B, THIN_KEEP pictured alone at `=1`, then the binder-hook or argument
   block work of 15.5 / 14.8.

**Stability (the owner's rule of 06:30) [M from `th-crit-s-city`; I where said]:**
- The city frame itself (`stability.py th-crit-s-city`, integrate-2, trace on): median 34.7 ms, mean 39.8, p95 60.5,
  p99 96.0, p99.9 520; 48.8 % of frames over 35 ms, 11.2 % over 50 ms, 0.9 % over 100 ms; 25.5 % within 2 ms of the
  median; 94 hitches (longest 980 ms at 318 s).
- **Translation on the city's path is uneven, not a steady 1.7 ms** (per frame, 9,959 frames, from the rows):
  "queued for a free translating thread" mean 0.87, p50 0, p90 1.85, **p99 13.9, p99.9 20.1, worst 59 ms**; all
  translation on the path mean 1.71, p90 6.2, **p99 20.0, p99.9 64, worst 115 ms**; 11.7 % of frames carry > 5 ms of
  it, 5.7 % > 10 ms, 1.0 % > 20 ms. In the slowest 1 % of frames (p99 86 ms) it is 12.8 ms of the frame (12.4 %).
  So translation shows up as uneven frames: in a tenth of the frames a list waits for a free translating thread or is
  still being translated when the submitting thread reaches it.
- [I] Native binding would narrow that spread if its THIN saving holds tonight (T measured -23 % thread-ms per 1k
  calls for step 1): the waits are queueing on six saturated threads (15.2 of 16 processors busy), and queueing time
  grows faster than the load near saturation, so the tail should shrink more than the mean. Not measured: step 1 has
  no clean picture yet, so no run with it was traced or timed.
- **Cold-pipeline storms are a stability item of their own [M]**: every first run of a new build folder spent its first
  minutes with 1,000-1,900 host pipelines being made, frames of 300 ms and up to 4,000 draws a frame dropped
  (`th-pic1`: 07:39:40-07:41:00; `th-reach1`: until ~frame 3950) — what a player would feel after every update. The
  offline `victory warm --used` makes the translations warm (0 misses afterwards) but not the driver's pipelines: the
  game process still compiled them. [I] What would make it an offline step: have the warm write the compiled pipelines
  into a D3D12 pipeline library (`ID3D12PipelineLibrary`, keyed by the build's translation fingerprint and the driver)
  and the game load it at start (today `warm.rs` relies on the driver's own disk cache, which tonight did not carry
  over: likely evicted by the many builds made tonight, or keyed per process); and/or a larger driver shader cache.

### 15.8 What holds the city's half-second stalls (from `th-crit-s-city`; the lead's question, 06:50) [M + I]

The trace cannot say it directly any more: the walk keeps frames of at most 150 ms (`crittrace.py --max-ms 150`, the
default) and the trace file was deleted after the walk. What the run's present trace
(`frame-meter\native-present-32492-*.csv`) and its log say instead:
- 73 frames over 200 ms in the run (159 over 100 ms), most of them loading (before ~100 s). In gameplay:

| stall (present to present) | guest frame | time | what the log says at that frame |
|---|---|---|---|
| 2,355 ms | 2209 | 07:30:47 | gameplay's first frames: **577 pipelines** begin to be dropped at frame 2210 ("no host pipeline yet", state queued), 1,008 being made |
| 887 ms | 2241 | 07:30:58 | pipelines begin to be dropped at frames 2235 (5), 2236 (2), 2240 (1); 866-841 being made |
| 637 ms | 2264 | 07:31:04 | frames 2247 (7), 2249 (37), 2250 (2) |
| 541 ms | 4381 | 07:32:41 | **1 pipeline** begins to be dropped at frame 4381, state **compiling**: `MSR_VS_TransformSkinD_DetailMapsOff` + `PS_VehicleLiveryOnDetailMapsOffDeferred` |
| 980 ms | 7088 | 07:34:27-28 | **2 pipelines** at frame 7089, both compiling: `MSNC_VS_PedTransformSkinD_Packed` + `PS_DeferredPedTexturedNC_Packed`, `MSNC_VS_PedTransformSkinD` + `PS_DeferredPedTexturedNC` |

- [M] Every gameplay stall of half a second or more falls on a frame where a draw met a pipeline that was not made
  yet, and its length is about 500 ms a pipeline awaited (541 for one, 980 for two): the run has
  `VICTORY_PIPELINE_WAIT_MS=500`. [I] So the path in those frames is the translating thread blocked in
  `pipeline::make::ready` (the THIN profile's condvar wait class, 15.5) for a pipeline the compiler is still making,
  then dropping its draws; the submitting thread waits for that list ("lists not translated"), and nothing is sent:
  CPU side, as CC found. These are pipelines first met mid-run (a vehicle livery, ped variants) that the warm book's
  "used" set did not hold.
- To confirm from the trace: one traced city run walked with `crittrace.py <label> --max-ms 3000 --frames 20` (prints
  the worst frames walked in full: the cause would read "translate: a list being translated" with the THIN piece's
  thread in its wait). Levers [I]: make such pipelines ahead (`victory warm` of the whole known book, not only
  `--used`, or the pipeline library of 15.7) or a smaller wait budget (fewer stalled ms, more draws missing for a few
  frames: a picture cost, so not a free fix).

**Making the whole known pipeline book ahead of play, the driver's side included, as an offline step [D + M + I]:**
- What exists [D]: the book of every title pipeline earlier runs met (`<cache>\pipelines\known-*.bin`: 83,607
  pipelines, 19,135 shaders tonight) and the list of those runs drew with first (`early-pipelines.txt`, 3,167); `victory
  warm [--used]` (`apps\victory\src\warm.rs`) translates and makes them in child processes; and the game's own host
  pipeline library (`pipeline\library.rs`: an `ID3D12PipelineLibrary` saved under the cache folder, entries named by a
  hash of the host description, refused on another adapter or driver), which the game loads pipelines from.
- Why the warm did not carry over tonight [M + D]: `warm.rs` makes the pipelines but does not store them in that
  library ("what is made here is the driver's to keep"); it relies on the driver's disk cache, and the game run after a
  complete warm still made 1,000-1,600 pipelines in its first minutes. The translations did carry over (0 misses).
- What it would take [I]: (1) let `victory warm` store every pipeline it makes into the same host pipeline library and
  save it (one writer: the children hand their compiled pipelines back, or each child writes a library of its own that
  the parent merges by loading and storing; the library is per adapter + driver, so it is remade after a driver
  update); (2) warm the whole book, not only `--used`, so pipelines first met in the middle of play (the city's
  stalls, 15.8) are there too: at tonight's rate beside a game (5 a second with 10 processes) 83,607 take ~4.5 h, on an
  idle machine roughly half that, once per build whose translations change and per driver; the used-first order keeps
  the first minutes covered early; (3) run it as the install step of every build (the launcher's `-Pipelines` hook is
  where `warm --used` already runs), and check its effect by the first run's "being made" counts (`capwarm.py`). Disk:
  not measured (the shared library file is 79 MB for the pipelines made so far).

### 15.9 `th-share0-s-prison`: with table sharing off the flecks are gone (4 of 4 warm frames) [M]

thin-3, `=1`, `VICTORY_AB=1000,VICTORY_BIND_SHARE` (the `bind native` line says "VICTORY_BIND_SHARE OFF now" in all 569
lines), told + card checks, target dumps and chain ops, 480 s (07:42-07:52 local). Checks: card THE BUG 0 in 141 lines,
told 0 in 235 windows, no ERROR. Warm from frame 2048 on (capwarm: 0 being made). The cell-window shot fell at 2650,
2700, 2750, 2825: **the INMATE shirt is clean in all four**, as `int-pic-base` (`=0`) 2825, where `th-pic1b` (`=1`,
sharing on) 2825 is flecked. The shaders still read root CBVs here (from the table's own snapshot), so by the rule of
15.4 this points at the **shared-table path**, not the root CBV read itself and not reads at computed places. One run:
a lead, not a verdict (warm `=1` with sharing: 1 of 1 flecked; without: 0 of 4 frames in 1 run).
`th-cbvc1-s-prison` (thin-4) was withdrawn before it started, as agreed. The dumps of this run are of a clean picture;
to place the specks, dump a sharing-ON run (`VICTORY_DUMP_TARGETS=1`, frames of the window shot) and compare target by
target with this run's dumps (`captures-th-share0-s-prison`, `tools\th\dumpsheet.py`).
**Next suspect, read in the code (15.3, 14 risk table):** a table found again by content at *another* title table
(`tables`, the `moved` branch) notes that table's title slots (`slot_tabled`) but not its texture slots
(`texture_slot_tabled`, `mirror_after`), which the first table's making did for its own title slots; a program that
also picks those textures by index from the title's mirrored slots, or the texture pass that waits for those notes,
could then read a slot not brought up to date for that draw. Test without a new build is not possible; a host-only
change that redoes those notes in the moved branch (or a switch that disables "found at another title table" while
keeping same-address finds) would separate it.

## 16. Engineer TH2 (2026-12-01, day): translation threads' processor time, and unblocking native binding

The owner's order of the morning: ray tracing on hold; native work and **lower usage of the translation threads**. My
part is the second: fewer processor-ms on THIN at an unchanged picture. Headline numbers: THIN processor-ms a frame and
per 1,000 list calls; beside them frame time and `stability.py`. Tags as in 15: [M] measured (run named), [I] inferred,
[D] read in the source, [E] estimate.

### 16.0 Hand-over (kept current)

- **State:** step 1 (where the time goes), step 2 (ranked list) and the whole-machine table written below (16.1,
  16.2, 16.2a) and sent to the lead (the lead agreed, 09:20). Step 3: build `thin-5` made (16.3); runs queued:
  `th-mv1-s-prison` (`=notes`, first run of the folder, cold), `th-on2-s-prison` (`=count`: sharing as before, with
  dumps at the window pairs).
- **Now (13:05):** `th-mv1`, `th-on2`, `th-on4`, `th-mv3` done (16.3). The mechanism (A) is shown by count: every
  texture slot of a find at another title table is stale in the mirror when found (21 of 21 a frame), the INMATE bake
  chain among them; `=notes` makes them, the bake chain's left stale ~0 (3 of 533 lines), checks clean. Residue of 6 a
  frame in other programs: `58bbaba` splits show-after deferrals from truly left and adds the normal path as control
  (in `thin-6` = `thin-city` `496c06e`). The lead's lean city plan is 16.4a.
- **14:08: `th-cw1-s-city` done: checks clean, bake chain 0, but the city's ROAD RENDERS BLACK at `=1` (16.5).** The
  timing pairs are on hold. **The lead approved `th-z0c-s-city` and `th-sh0c-s-city` (14:15): exact commands, reading
  and the open items are at the end of 16.5. Not queued: for my successor.**
- **Engineer TH3 continues (from 14:05).** At 14:08 TH3 queued `th-z0c-s-city` and `th-sh0c-s-city`, with
  `th\machine.ps1` beside each. The exact -Set strings, and how they differ from 16.5's, are in 16.6. The lead placed
  both runs behind the plane fix's five gate runs, expecting th-z0c at about 15:15 and th-sh0c at about 15:40. The
  readings from existing files are in 16.6: no banding; the black is exact 0 and lies on the asphalt only where the
  sun is fully shadowed; `b76ff53` is not in thin-6. The read of the two runs goes in 16.7. No code changed and
  nothing built.
- **18:49: th-z0c is done and clean (16.7).** Its road is grey in sun and in shadow, so the black is =1's. It is
  warm from frame 4096 and makes 0 pipelines in play, so it counts as the =0 warm-up.
- **19:02: th-sh0c is done and clean, and its road is BLACK with sharing off (16.7).** By TH2's rule the cause is
  the root-CBV path itself, not sharing. TH3 has proposed the next step to the lead (16.7) and waits for the answer.
  Nothing is built or queued.
- **19:30: the lead said go for (A) (16.8).** `thin-city` gained commit `213f24f`, which is `b76ff53` merged by hand
  (local, not pushed). Build `thin-7` has sha 32C9DCFA...AD1F. Its run is `th-cc1-s-city`. On a grey road, the pairs
  go on with thin-7 and TH3 brings the four `pr` labels. On a black road, the next step is (B), the dump pair on
  thin-6, and TH3 asks the lead first. `th\capwarm.py` now works for runs that cross midnight UTC.
- **20:17: th-cc1 is done. Checks are clean and the switch works as built: no root CBV is read at a computed place,
  and 377 programs keep descriptors. But the asphalt is STILL BLACK in 3 of 7 warm captures, and it comes and goes
  at the same spot (16.9).** So `CBV_COMPUTED` is not the fix. thin-7 is a test build only; `CBV_COMPUTED` stays
  out of the pairs build (the lead).
- **20:21: two runs queued on thin-6, both on the lead's quiet list (16.10).** First `th-ip0-s-city`: th-cw1's set
  with `VICTORY_WC_INPLACE=0`. It tests the suspect that a root CBV in live arena memory is read after the title has
  rewritten it. Then `th-dp1-s-city`: the dump pairs at 5000,5001 and 7000,7001. If th-ip0 comes back grey before
  th-dp1 starts, TH3 withdraws th-dp1.
- **20:30: the PC reset; TH3's session was lost; every waiting test was lost. `th-ip0` (in place off) is NOT to be
  rerun without the owner's word (the lead, 21:10).**
- **Engineer TH4 continues (from 21:10). CAUSE FOUND (16.11):** the city's asphalt programs
  (`MS_VS_TransformD_062b2704` / `PS_TexturedDeferred_062b2704`, `MS_VS_TransformLit_a21df8c7` /
  `PS_TexturedDeferred_62941270`; the draws with stencil reference 4) read a table constant buffer that the title
  binds as a view of **0 bytes** (`Constant(0, 0)`, mesh stage). At `=0` its CBV descriptor of 0 bytes reads zeros
  (as the console does); at `=1` the root CBV pointed at a fill of 0 bytes, i.e. 256 bytes of upload memory nothing
  wrote: stale bytes, and in some frames the asphalt draws leave nothing in the G-buffer. `th-dp1-s-city` (thin-6)
  ran 21:25-21:37, checks clean: road grey at 5000 and 7000, BLACK at 5001 and 7001 (the frame after each dump);
  stencil class 4 texels 113,850 -> 1,505 and 156,819 -> 1,663 [M]. Fix: `thin-city` **`45e31ed`** (a 0-byte view's
  root CBV binds zeros). Build **`thin-8`**; its run `th-zb1-s-city` (16.11 has the exact command). **The lead
  ended th-zb1 at 22:32:50, 45 s into the game, for the owner's ray-tracing run (not a fault of the build; its
  folder is incomplete, ignore it). Requeued 22:36 as `th-zb1b-s-city`, same settings, captures to
  `captures-th-zb1b-s-city`** (the same label is refused: play-3070.ps1:352 "Benchmark exists"); lead told.
- **23:21: `th-zb1b-s-city` (thin-8) done: THE ROAD IS RIGHT AT `=1` (16.11, end).** Complete, exit 0; checks clean
  (left-out hook 0, THE BUG 0 of 144, told stale 0 of 289, ERROR 0); bind native "zeros" ~100 a frame (the fix
  acts). Stencil class 4 holds across the dump frames (243,728 -> 243,585 at 5000/5001; 145,438 -> 145,455 at
  7000/7001; th-dp1 lost 99 % there); 5000, 5001, 7000, 7001 grey asphalt in sun and shade by eye. Warm from 5500.
- **State at 23:27 (PC restart at ~23:30):** nothing of mine in flight or queued. Code: `thin-city` `45e31ed`
  (committed, not pushed, not merged). Build `thin-8` sha 35840F15...7707.
- **Next (for the successor):** (1) look at th-zb1b's other warm captures by eye (5500-8000, 8192; only 5000/5001/
  7000/7001 were looked at; pixel shares say no black beyond the letterbox); (2) a second `=1` city picture run
  without dumps (th-cw1's set + `VICTORY_BIND_CBV_COMPUTED=root`, -Build thin-8, captures 1500-8000) to see the road
  over a normal run, the lead to decide; (3) then the pairs of 16.4a on thin-8 with `=root` (CBV_COMPUTED stays
  out); (4) the 0-byte views of the particle (`ptfx_*`) and cascade-shadow (`MS_VS_CascadeShadows_drawskinned`)
  programs were also fed stale bytes before the fix: worth a look at particles and character shadows in the old
  `=1` captures.
- **Engineer TH5 continues (from 23:30, after the planned restart). The lead narrowed the scope (allowance 70 %
  spent): th-zb1b's remaining captures by eye, then ONE clean `=1` city run on thin-8 without dumps; report and stop.
  Prison, the timing pairs and S1's note wait for the lead's word.** Run `th-cl1-s-city` (16.12): zb1b's set without
  the three dump lines (`VICTORY_DUMP_TARGETS`, `VICTORY_DUMP_FRAMES`, `VICTORY_OPS_BY_RECORDING`), told/card checks,
  captures 1500-8000 every 250, `-Build thin-8` (sha 35840F15...7707 checked 23:33). No code change: `thin-city` is
  still `45e31ed`, clean. Queued ~23:36 with `th\machine.ps1` beside it.
- **00:22: `th-cl1-s-city` done and PASSES (16.12):** complete, exit 0, sha 35840F15...7707; left-out hook 0, THE BUG
  0 of 146, told stale 0 of 293, ERROR 0; zeros 119 a frame; warm from 3000. Road grey in all 23 warm captures
  (exact black 0.00 % inside the picture in every one), character shadows present, no particles in view. th-zb1b's
  other warm captures: the same. Stopped there by the lead's order; nothing queued, nothing built.
- **00:35: the lead accepted and gave one more stage: the prison picture run on thin-8, then (if it passes) the four
  prison arms 0-1-1-0, 300 s, quiet (16.12).** Queued: `th-pp1-s-prison` (=1 + notes, checks, captures), then
  `th-pw0-s-prison` (=0 warm-up: thin-8's translator hash is thin-7's, on which `=0` never ran). Asked the lead for
  the quiet prefix `th-pr`. No city pairs, no step 4.
- **03:15: prison stage done (16.12).** `th-pp1` passes (checks clean, bake chain 0, no fleck seen; the fleck spot
  was in view only in a cold frame). Pairs `th-pr0a/pr1a`, `th-pr0b/pr1b`: `=1` takes ~8 processor-ms a frame (5 %)
  off the translation threads and ~13 off the game's; frame median −0.4 ms, over 35 ms −7 points; p99 and long
  hitches not better. Pair B counts by both load measures, pair A by machine.ps1 only. Stopped by the lead's
  order; nothing queued; code still `45e31ed`.
- **Fleck fix as it stands:** with `VICTORY_BIND_MOVED=notes` the bake chain leaves 0 stale slots in all 639 city
  lines (3 of 533 prison lines in `th-mv3`); the control shows the normal path also leaves 1.9 % of its texture slots
  not made from their record; `notes`' own residue (4 a frame: particles, RT distant-shadow, `CS_ShadowRenderTiledMisc`)
  is unexplained. `notes` is still a switch: making it the default under sharing is needed before `=1` could merge.
- **For whoever continues:** worktree `candidate-5080-thin\native` is on branch `thin-city` (`496c06e`); `thin-moved`
  (`58bbaba`) holds the fix and counters without the meter. Builds: `thin-5` (prison; its exe is `2087586`, see the
  sha table in 16.3), `thin-6` (`496c06e`). Cache for thin-6: `cache6`. Build script:
  `tools\th\th2-build.sh <folder> [noinstall]` (release check: `th2-check.sh <tag>`), run through safe-build. My
  tools are in `tools\th\` (16.3). Nothing merged, nothing pushed; all commits local.
- **Next (the lead's decision, 11:15):** if `th-on4` shows stale-in-the-mirror events: queue `th-mv3-s-prison` (`=notes`)
  only; the fix's test is then deterministic (the same counter must read 0 under `=notes`, with THE BUG 0, told 0, no
  left-out hook). If it reads ~0: (A) is refuted; bring (B)'s deterministic check before asking for runs. [D] (B) as
  read: `table_cbv_gpu` and `build_slots` choose the bytes by the same chain (direct for read-only pipelines, the
  card's copy, the ordered snapshot, else a CPU fill at submission), and `fill_scratch`'s per-list dedupe keys
  (address, length) with every fill done at submission: same bytes by construction. The next suspect then is (C): the
  found path's "ready once" skip (`ready_once`, `known.ready`/`epoch`), which sharing makes far more frequent; its
  check would be a verify that calls `readable` on each skip and counts those that changed the list (as the table
  memo's verify does). `th-off5` is not to be queued (one sighting run per arm proves nothing).
  After a clean fix: the city A/B (bundle and single: sharing, then `HASH_WORDS` on top; THIN_KEEP only after its own
  warm picture run), with `VICTORY_THREAD_METER=1` for the by-group budget (the lead agreed) and `th\machine.ps1`
  beside it (what else runs: the lead asks how much of the machine's 15 of 16 is the game). **The thread meter is
  only on `cpu-budget` (7447553, with the pool-meter commits of `job-pools` it groups by): cherry-pick it into the
  step-4 build.** `=0` vs `=1` cannot alternate within a run (the translator decides), so that part is whole-run
  pairs; `VICTORY_BIND_SHARE` and `VICTORY_HASH_WORDS` alternate within a run.
- **Engineer PB** (pipelines before play, `pipelines-ahead.md`): the pipeline makers' processor time is in 16.2a; my
  message to PB did not reach (no agent of that name), so it went to the lead to pass on.

### 16.4a The lean city plan (the lead's decision, 13:07): six runs, at most two of mine waiting

`thin-6` = `thin-city` **`496c06e`** (fix `VICTORY_BIND_MOVED=notes` + counters with the control `58bbaba` + the thread
meter), **sha256 `32AD18E50BA7658A7793417C079584B4FC07302CCF6392155962D85EAFB40B33`**. Cache for every thin-6 run:
**`candidate-5080-thin\cache6`**, made by `tools\pb\make-cache.sh` from the shared cache (hard links; PB showed linked
files are only replaced by rename) plus TH's `=1` translations hard-linked in without overwriting (`cp -aln`; folder
`00`: 615 + 43 = 658 files); log `th\cache6.log`.
1. **`th-cw1-s-city`** (queued 13:20; after R4's pair 3): `=1` + `notes`, told/card checks, thread + crit meters,
   captures 1500-8000 every 500, 600 s: the correctness gate (checks, LEFT STALE vs the control, pictures) and the
   `=1` warm-up. No separate `=0` warm-up: if the first `=0` run still makes pipelines in play, it counts as the
   warm-up and the lead grants one more.
2. After `th-cw1` is clean: **`th-pr0a`, `th-pr1a`, `th-pr1b`, `th-pr0b` (`-s-city`)**, `=0` vs `=1` + sharing +
   `notes`, order 0-1-1-0, thread + crit meters, no checks, `th\machine.ps1` and `r3\cpusample.py` beside each; the
   lead places them as two pairs. Analysis: the common-window cut (`r4\pairtime.py`, which uses `cpu-samples.csv`, or
   `i4\cwpairs.py`), THIN processor-ms a frame and per 1k calls, frame median / mean, `stability.py`; a pair counts
   for pacing only if outside load differs by < 0.5 processors between its arms. Before queueing: one line that all
   four use thin-6's sha above.
3. Then **`th-ab1-s-city`**: `=1` + `notes`, `VICTORY_AB=20,VICTORY_BIND_SHARE`: is sharing worth keeping at all (if
   `=1` without sharing saves nearly as much, `=1` with sharing off is the simplest shippable form, no fleck question).
4. Dropped for now: `th-cw0`, `th-ab2` (HASH_WORDS), prison and open-world repeats.
Every run: exact settings in the report, "left out hook" 0, `bands.py` on warm captures where there are captures.

### 16.5 `th-cw1-s-city`: checks clean, counters as in prison, but **the city's road is black at `=1`** [M]

thin-6 (sha 32AD18E5...0B33 checked), cache6, `=1` + sharing + `notes`, told/card checks, thread + crit meters, 600 s,
13:50-14:02. Warm from frame 5000 (capwarm: 1,793 being made at 1024 down to 16 at 5000, 0 from 5500; the `=1` city
translations and pipelines were new).
- Checks: no left-out hook; THE BUG 0 in 143 lines; told 0 in 287 windows; no ERROR; frame 55.9 ms, 7.0k draws.
- Counter (medians of 639 lines): 1,099 finds at another title table a frame, 23 texture slots, 21 stale when found,
  23 made in place by `notes`, **0 shown after the list**, **left stale after the find 4 a frame, the bake chain's 0
  in all 639 lines** (none named). **Control, the normal path (`build_slots` for new tables): 1,099 texture slots made
  in place a frame, 0 shown after the list, 21 still not made from their record (1.9 %)**: so `mirror_after` leaves
  some slots not made in the normal path too (no host copy kept); `notes`' residue (4 of 23, in `CS_UpdateParticles`,
  the RT distant-shadow and `CS_ShadowRenderTiledMisc` programs, not character programs) is of that kind; its higher
  rate is not explained.
- Budget (thread meter, `budget.py`, 54 gameplay windows incl. cold ones, checks on): game 641 processor-ms a frame
  (11.1 processors) at 57.8 ms / 6.7k draws; **THIN 210.0 (32.8 %)**, title job pools 205.8, other title threads 57.5,
  submit 51.6, helpers 40.9, pipeline makers 15.7, audio 10.8, DirectStorage 10.7, relay+landing+late-wait+views+aside
  ~28; machine 15.08 busy. `th\machine-th-cw1-s-city.txt`: a build (lock 5372) ran beside it most of the time, outside
  the game 0.4-3.8 processors (2-4 while the build ran, 0.5-0.7 without).
- **Pictures: the asphalt of the street renders BLACK** in the warm frames 5000, 6500, 7000, 7500 (pavement, kerbs,
  people, buildings right); the same frames of `lead-city-warm` and `tx-ab1-s-city` (`=0` builds) show a grey road.
  So `=1` (native binding) is NOT picture-clean in the city, whatever the flecks. The log's warnings match the `=0`
  city runs (textures picked by index re-uploaded 203 vs 204-205, pages with no copy 144 vs 97-167, unimplemented
  pipeline method 29 vs 29). Cause not placed.
- **Consequence: the timing pairs (16.4a step 2) must not run until the road is right** (no timing for a build with
  a picture fault). Not queued.

**Next (proposed to the lead, 14:08):** two picture runs on thin-6 / cache6, checks on, captures 5000-8000 every 500:
(1) `th-z0c-s-city`: `=0` (is the road black on thin-6 / cache6 at all? It also serves as the `=0` warm-up for the
pairs); (2) `th-sh0c-s-city`: `=1` with sharing off for the whole run (`VICTORY_AB=1000,VICTORY_BIND_SHARE`).
Road grey at `=0` and black with sharing off = the root-CBV path itself (then TH's `VICTORY_BIND_CBV_COMPUTED`,
`b76ff53` on `thin-reach`, keeps programs that read table constants at computed places on descriptors; the road's
programs may be among the 36 of 15.4); grey with sharing off = the sharing path. Then a dump PAIR (`VICTORY_DUMP_FRAMES`)
of a road frame to find the first target where the road goes black, and its writer in the ops listing.
**The lead approved both runs (14:15) and confirmed the black asphalt himself (6500, 7500); my successor queues them.**

**What the black looks like [M, by eye, `th-cw1` 6500 / 7500]:** the asphalt is black in large pieces with straight,
polygon-like edges (whole road meshes or tiles, not pixel noise); the lane markings and kerb lines are drawn on top
(decals right); some patches of road are grey (a rectangular repair patch and a manhole square in 6500; the far side of
the road in 7500): so it follows draws (some road meshes black, others right), not the screen. **Which program draws the
road is not named**: `th-cw1`'s frame listings (`captures-th-cw1-s-city\frame-<n>-ops.txt`, by the frame being
presented, so partial: 2.1-7.8k lines) name no terrain / road / asphalt program; the frequent pixel programs there are
`PS_OctaSLODReZ`, `PS_DeferredTextured(_AlphaClip)`, `PS_CascadeShadows_texture`, and at 7000 `PS_PuddleDetect*` (road
wetness). Use `VICTORY_OPS_BY_RECORDING=1` (cherry-picked in thin-6) for full listings in the dump-pair run.

**The two approved runs, exact** (both build `thin-6`, sha `32AD18E50BA7658A7793417C079584B4FC07302CCF6392155962D85EAFB40B33`
= `thin-city` `496c06e`; cache `E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6`; city save; 600 s;
captures the same frames as `th-cw1` so they compare one to one; `th\machine.ps1 -Label <label>` beside each). From the
PowerShell tool, `$env:NO_COLOR=1`, in the background:
```
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 th-z0c-s-city 600 "VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-z0c-s-city;VICTORY_CAPTURE_FRAMES=1500,2000,2500,3000,3500,4000,4500,5000,5500,6000,6500,7000,7500,8000" -Build thin-6 -Saves bench-saves-city -ConsoleProfile series-s -Who "TRANSLATION THREADS - <successor>"

powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 th-sh0c-s-city 600 "VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1;VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_AB=1000,VICTORY_BIND_SHARE;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-sh0c-s-city;VICTORY_CAPTURE_FRAMES=1500,2000,2500,3000,3500,4000,4500,5000,5500,6000,6500,7000,7500,8000" -Build thin-6 -Saves bench-saves-city -ConsoleProfile series-s -Who "TRANSLATION THREADS - <successor>"
```
`th-z0c` sets no `VICTORY_BIND_NATIVE` (= `=0`). `th-sh0c` is `th-cw1`'s set with sharing held off for the whole run
(phase 0 never ends; its "bind native" lines say "VICTORY_BIND_SHARE OFF now"); `notes` does nothing with sharing off
(no finds at another title table) and is kept so the two `=1` runs differ in sharing alone. `VICTORY_AB=` makes run.ps1
treat it as a timing test (it waits for build locks): harmless. `th-z0c`'s `=0` pipelines come from cache6's host library;
if it still makes pipelines after play begins, it counts as the `=0` warm-up and the lead grants one more (his rule).
Read each with `th\runcheck.py`, `th\capwarm.py`, `th\machine-<label>.txt`; compare the road at 5000-8000 against
`th-cw1` and `lead-city-warm` / `tx-ab1-s-city`. **Reading:** grey at `=0` and black with sharing off = the root-CBV path
itself: first try TH's `VICTORY_BIND_CBV_COMPUTED` (`b76ff53` on `thin-reach`, translator, on with `=1` unless set
otherwise: programs that read table constants at computed places keep descriptors); grey with sharing off = the
sharing path; black at `=0` = thin-6 / cache6 itself (not native binding). Then a dump pair of a road frame
(`VICTORY_DUMP_TARGETS=1;VICTORY_DUMP_FRAMES=<n>,<n+1>;VICTORY_OPS_BY_RECORDING=1`) to find the first target where the
road goes black, and its writer.

**Open item, no work yet (from engineer W, `value-waits.md`):** in the city's 20 long frames with no pipeline event, the
main queue's slowest single translations were 56-108 ms (entries 372063, 518852, 227895, 212986, 220445, 212359,
208142). Slow single-list translations are the translation threads' business: to be looked at after the road.

**The lean plan as it stands:** (1) the gate `th-cw1-s-city`: done, **FAILED on the picture** (black road), counters
and checks clean; (2) the `th-pr0a` / `th-pr1a` / `th-pr1b` / `th-pr0b` pairs (0-1-1-0), only after a picture-clean
`=1` configuration exists in the city; (3) then `th-ab1-s-city`. **For the record: `th-cw1` ran with another engineer's
build beside it (2-4 processors outside the game), so its budget figures are not timing figures.**

### 16.6 Engineer TH3: the two picture runs as queued, and what th-cw1's files already say about the black road

**Queued at 14:08 from the PowerShell tool, in the background, with NO_COLOR=1 in the environment [M].** Build
`thin-6`: TH3 checked its sha, 32AD18E5...0B33, which is also the executable_sha256 in th-cw1's result.json [M]. Both
runs: cache6, city save, Series S, 600 s, `-Who "NATIVE BINDING - engineer TH3"`, `th\machine.ps1 -Label <label>`
beside each. TH3 built the -Set strings from th-cw1's result.json `settings`: everything after
`VICTORY_STORE_BESIDE=1`, which is where run.ps1 appends -Set [D run.ps1:130-135]. This differs from 16.5's commands
in four ways:
- **Captures:** 5000-8000 every 500, as the lead ordered. 16.5 has 1500-8000.
- **`-Who`:** as above.
- **th-z0c sets `VICTORY_BIND_NATIVE=0` explicitly.** This is the same as leaving it unset, because only "1" or "2"
  turn binding on [D emit/mod.rs:520].
- **th-z0c keeps `VICTORY_BIND_MOVED=notes`.** It cannot change the picture: the moved mode is taken only when
  `plan.native && shared` [D draw.rs:7132], and `moved_control` only counts. At =0 the moved line is never printed,
  because `bind_native_line` returns first [D draw.rs:1164].

`VICTORY_AB=1000,VICTORY_BIND_SHARE`: a phase lasts 1000 s and the switch is on only in odd phases, so the 600 s run
stays in phase 0 with sharing OFF [D ab.rs:2-7,98-102; draw.rs:787].
```
th-z0c-s-city: VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1;VICTORY_BIND_NATIVE=0;VICTORY_BIND_MOVED=notes;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-z0c-s-city;VICTORY_CAPTURE_FRAMES=5000,5500,6000,6500,7000,7500,8000
th-sh0c-s-city: (the same through VICTORY_POOL_PULL=1);VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_AB=1000,VICTORY_BIND_SHARE;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-sh0c-s-city;VICTORY_CAPTURE_FRAMES=5000,5500,6000,6500,7000,7500,8000
```
**(a) Banding: none [M].** `pb\bands.py` scores for th-cw1's frames 5000-8000:
- th-cw1: top quarter 0.045-0.064, whole picture 0.029-0.061.
- The `=0` runs `lead-city-warm` and `tx-ab1-s-city`: top quarter 0.043-0.072, whole picture 0.022-0.046.

The scores overlap, so there is no sign of pipelines read through the wrong samplers. The log line is
`static sampler pipeline blobs used=1095 rejected=0 saved=99` (its last of 192, counted since start) [M]. The `=0`
runs give used=1115 / rejected=0 / saved=24 and used=1160 / 0 / 11 [M]. th-cw1's 99 saved blobs are the new `=1`
pipelines, now in cache6.

**(b) What the black follows [M by eye and by pixel, frames 5000, 6500, 7500; crops in
`user-reports\road-black\th-cw1-*.png`]:**
- **The black pixels are exactly (0,0,0)** [M]. The grey road beside them is (70,69,57) to (116,115,94).
- **The black is the asphalt where the sun is fully shadowed.**
  - In 6500, the black region's edge continues the shops' shadow edge from the pavement.
  - A black lobe beside the car has the shape of the car's shadow.
  - The edges are stair-stepped like shadow-map texels.
  - The thin pole's soft shadow on the sunlit asphalt is dark grey, not black.
  - The grey far side of the road in 7500 is in sunlight.

  So direct sun on the asphalt is right, and everything else that lights the asphalt (sky, GI, ambient) comes out as
  exact 0 [I]. The pavement, kerbs, lane markings and repair or manhole patches in the same shadow are lit; they are
  other programs and other G-buffer writers. So the black follows a material together with the shadow, not screen
  tiles or distance [I].
- **No program is named "road"**: 562 distinct names in th-cw1's 5000/6500/7000/7500 listings, none of them terrain,
  road or asphalt [M]. The base pass is `PS_DeferredTextured(_AlphaClip)` (600 uses). Lighting is the game's tiled
  and ray-traced GI: `CS_GenerateMaterialMasks`, `CS_MaterialTiles`, `CS_GenerateShaderBins_Tiled`,
  `CS_Primary_Shade`, `CS_ScreenProbes_*`, `CS_IrradianceCache_*`, `CS_LightMixer_SampleIrradianceCache`,
  `CS_ScreenSpaceBentConesCheckerboard`, `CS_SkyRadianceCache_*` [M].
- **Suspects [I]:**
  - The asphalt's G-buffer writer puts 0 into the channel the indirect lighting reads (occlusion, sky visibility,
    material mask or bin).
  - A material-bin shading program that only this material reaches.

**(c) `VICTORY_BIND_CBV_COMPUTED` [D, `git show b76ff53`]:**
- At `=1`, a program that reads a table constant buffer at a computed place is lowered again without table root
  CBVs, so those constant buffers stay descriptors.
- A descriptor is bounded at the buffer's 256-byte round and reads zeros past it, as at `=0` and on the console. A
  root CBV has no size, so it reads whatever bytes follow (prison: 341 such binds a frame, 36 programs).
- **It is NOT in thin-6**: `b76ff53` is not an ancestor of `496c06e`, and `git grep` finds no
  `VICTORY_BIND_CBV_COMPUTED` there [M]. It is on `thin-reach` only, built as thin-4, never run.

**What `=1` changes that a road material would meet and the pavement would not [I]:**
- A constant read at a computed index, for example a per-layer or per-material array indexed by a vertex value or
  material id. Past the bound size this reads 0 at `=0` but other bytes at `=1`.
- A table the sharing key joins with another draw's table, because the CBVs are left out of the key. th-sh0c tests
  this.
- The found path's "ready once" skip ((C) in 16.0).

### 16.7 Engineer TH3: `th-z0c-s-city` and `th-sh0c-s-city` read. The black is the `=1` root-CBV path, not sharing

Both runs used thin-6: TH3 checked the sha 32AD18E5 in each result.json. Both completed with exit 0, no forced
shutdown and an empty errors list [M]. Crops and contact sheets are in `fault-sites\user-reports\road-black\`; the
`*-sheet-zero-magenta.png` sheets paint exact (0,0,0) magenta.

**A tool fault:** `th\capwarm.py` compares only the clock time (`line[11:23]`). th-sh0c ran across midnight UTC, so
the tool gave the same line for every capture. TH3 read the warm frames with the full timestamp instead
(scratchpad `capwarm2.py`).

**The two runs [M]:**

| | `th-z0c` (`=0`) | `th-sh0c` (`=1`, sharing OFF) |
|---|---|---|
| Time (local) | 18:38-18:49 | 18:50-19:01 |
| Checks: left out hook, THE BUG, told stale, ERROR, device removal | 0 / 0 of 141 / 0 of 283 / 0 / 0 | 0 / 0 of 142 / 0 of 285 / 0 / 0 |
| Warm from | frame 4096; 0 pipelines being made from 4096 to 8192 | frame 4096; same |
| Frame, draws | 52.2 ms, 7.2k | 50.6 ms, 6.9k |
| THIN wall per 1k calls (checks on; not a timing figure) | 4.49 | 4.70 |
| Outside the game | 0.4-0.8 processors, no build | 0.3-0.5 processors, no build |
| Sharing state in the log | - | every "bind native" line says "VICTORY_BIND_SHARE OFF now"; "TABLES kept by what they hold": new 0, found 0 |
| bind moved line | - | finds at another title table 0, as expected |
| Exact-black share, frames 5000-8000 | 0 / 0 / 1.9 / 2.9 / 0 / 0 / 0.8 % | 0 / 0 / 8.1 / 0.7 / 10.6 / 12.6 / 5.5 % |
| Bands, top quarter | 0.050-0.087 | 0.056-0.085 |
| Bands, whole picture | 0.025-0.032 | 0.036-0.054 |

th-cw1, for comparison: exact black 10.9 / 0.2 / 0 / 9.5 / 11.4 / 11.1 / 0 %; `lead-city-warm` and `tx-ab1` 0-0.4 %.
The scenes differ from run to run, so bands do not compare between them; no banding was seen in the sky [M by eye].

**The pictures [M by eye]:**
- **th-z0c (`=0`):** grey asphalt in sun and in shadow in all seven captures; at 5000 the man's and the pole's
  shadows on the road are dark grey. Its few exact zeros are grain-speckled deep shade under a parked car, not solid
  patches (`th-z0c-6500-undercar.png`).
- **th-sh0c (`=1`, sharing off):** at 6000, 7000, 7500 and 8000 the asphalt in shade is black, (0,0,0) or (8,9,5),
  while the sunlit far end of the same alley is grey (74,74,61) (`th-sh0c-7500-alley.png`). The concrete kerb, the
  grass and the wall in the same shade are lit. This is th-cw1's picture.
- **The replay walks elsewhere in each run.** th-z0c shows side streets and a parking lot, th-sh0c an alley, th-cw1
  the main street. They are not the same stretch of road [M], so the `=0` statement is about asphalt in general [I].

**Verdict by TH2's rule:** grey at `=0` and black with sharing off means the cause is the `=1` root-CBV path itself,
not the sharing path and not thin-6 or cache6.

**A lead in the same log [M]:** th-sh0c's "bind reach by program" line (table root CBVs read SHORTER or at computed
places; top 12 of 315). Its entries are the game's ray-traced-GI binning programs, each 2 a frame, reading an 832 B
buffer at computed places:
- `CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar`
- `CS_RayBudgeting_Cull_RayBinning` and `CS_RayBudgeting_Accumulate`
- `CS_GenerateRayBins`, `CS_GenerateRayBinOffsets`, `CS_ClearRayBins`, `CS_ClearRayCounts`
- `CS_Primary_Schedule` and `CS_IrradianceCache_Schedule` (560 B)

th-cw1's line adds `PS_NormalsTopDown` and `PS_FlowDirection` (752 B) and `VS_draw` (144 B).

What fits [I]: the symptom is the asphalt's indirect light being exactly 0, and these programs read past the buffer
the title bound. At `=0` and on the console such a read gives zeros; at `=1` it gives whatever bytes follow. A
material-binned GI pass that indexes per-bin constants is a natural way to hit one material only. This is not shown.

**Proposed next step (sent to the lead; nothing built or queued):**
1. **First, the switch `VICTORY_BIND_CBV_COMPUTED` (`b76ff53`).**
   - The build: `git apply --check` fails on one context line, the `pub use lower::{..}` line in
     `emit/mod.rs:124`, so it needs a small hand merge onto `thin-city`. Then one diag build, `thin-7`, through
     safe-build (about 2.5 min of compiling).
   - The run: one 600 s picture run, `th-cc1-s-city`, with th-cw1's set (`=1` + sharing + `notes`, checks, captures
     5000-8000). The changed programs are translated again; on cache6 it should still be warm by about 4096 [I].
   - What it costs `=1`'s savings is small [E]: prison counted 341 such binds a frame, against about 17k root CBVs
     set a frame in th-sh0c.
   - Reading: grey road means the computed-place reads are the cause, and the pairs can go on with thin-7. Black
     road means go to step 2.
2. **Then, if needed, a dump pair on thin-6 at `=1`.** Settings: `VICTORY_DUMP_TARGETS=1;VICTORY_DUMP_FRAMES=7000,7001;VICTORY_OPS_BY_RECORDING=1`.
   - Asphalt in shade was in view at 7000 and 7500 in both `=1` runs.
   - Cost: no build, one run, about 0.7 GB (as `pl-dump-3`; E: has 221 GB free), and 1-2 h of reading. The reading
     follows an asphalt pixel from the G-buffer through the material masks and bins and the GI to the composite, to
     find the first target where it goes to 0 and the program that writes it.

### 16.8 Engineer TH3: `thin-7` = `thin-city` + `VICTORY_BIND_CBV_COMPUTED`, and the run `th-cc1-s-city`

The lead approved (A) at about 19:30.

**The commit.** `thin-city` **`213f24f`** = `496c06e` + `b76ff53`, committed under the repo's identity, not pushed.
`git cherry-pick --no-commit` merged it in three ways without a conflict, so no hand edit was needed. The plain
`git apply` had failed only on the context of the `pub use lower::{..}` line.

**What the switch does [D, `emit/mod.rs` `emit_program_plain`, translator]:**
- **The test.** After lowering, the translator checks whether a program has table root CBVs
  (`l.table_cbvs` not empty) and whether one of them is read at a computed place (`table_cbv_reach` holds `u32::MAX`).
- **The effect.** Such a program is lowered again with table root CBVs off: all of its table constant buffers stay
  descriptors, as at `=0`. Other programs keep their root CBVs.
- **The count.** Each such program is counted in the bind native line as "lowered again without: N, of them for a
  read at a computed place: M". M is the number of programs that keep descriptors.
- **On by default in thin-7.** It is on whenever `VICTORY_BIND_CBV_COMPUTED` is unset or has any value but `root`;
  `root` turns it off. It has no effect at `=0`, where there are no table root CBVs (`with_table_cbvs(bind_native())`,
  mod.rs:1543).
- **Translation cache.** The cache keys on the translator's source hash and every `VICTORY_*` switch the translator
  reads (`build.rs`). thin-7's translator source changed, so every translation in cache6 is new to thin-7
  [D, build.rs:41-74]. th-cc1 translates the whole city again, a cold translation run like th-cw1, which was warm
  from 5000.

**How many programs, before the run [M, th-cw1 and th-sh0c logs]:**
- The "bind reach by program" line lists 315 programs whose table root CBVs are read SHORTER or at a computed place.
  It names only the top 12, so it gives no count of the computed-only programs.
- Binds read at a computed place: median 403 a frame of 21.4k root CBVs set (th-cw1) and 396 of 22.7k (th-sh0c), that
  is 1.8 %. This is the most that the switch moves back to descriptors.
- th-cc1's M gives the number of programs.

**Build `thin-7`** (`th\th2-build.sh thin-7` through safe-build, 19:39-19:41, diag + diagnostics, exit 0):
- Exe `E:\crash\victory-scarlett-5080-runs\thin-7\victory.exe`.
- **sha256 `32C9DCFAB6C44AA1375B9ED2BD7EC4C4352145BC9B5BB0CEE3C4D023103CAD1F`**.
- Log `th\build-thin-7.log`.
- Unit tests of `victory-shader` `emit::` (`th\th3-test.sh emit:: thin-7`, log `th\test-thin-7.log`): **189 passed, 0 failed, 5
  ignored** [M]. They took 526 s, 19:42-19:52.

**th-cc1-s-city as queued.** The settings are th-cw1's -Set with three changes:
- `VICTORY_BIND_CBV_COMPUTED=heap` added, which spells out the default.
- Captures go to their own folder, frames 5000-8000 every 500.
- `-Build thin-7`.

So the run is `=1` + sharing + `notes`, with checks and the thread and crit meters, on cache6, for 600 s, with
`th\machine.ps1` beside it.

### 16.9 `th-cc1-s-city` (thin-7, `CBV_COMPUTED` on): the switch acts, but the asphalt still goes black [M]

Times are local, 20:05-20:16. The exe sha 32C9DCFA is in result.json; the run completed with exit 0 and no errors
[M].

**Checks (runcheck) [M]:**
- Left-out hook 0; THE BUG 0 of 141 lines; told stale 0 of 283 windows; ERROR 0.
- Frame 52.3 ms, 7.2k draws. THIN wall 4.61 per 1k calls (checks on, not a timing figure).
- Outside the game 0.2-0.6 processors; no build beside it.

**Warm from frame 4096 [M]** (capwarm, fixed): 0 pipelines being made from 4096 to 8192, so the cold translation
was done in time.

**Fleck counters, as in th-cw1 [M]:**
- 1,193 finds at another title table a frame, 15 texture slots, 14 stale when found, 15 made in place by `notes`.
- **Bake chain left stale: 0.**
- Left stale after the find: 4 (th-cw1: 4).
- Control: still not made from their record 21 (th-cw1: 21).

**The switch [M, bind native lines]:**
- Root CBVs read at a computed place: **0 a frame, median and max over 686 lines** (th-cw1 403, th-sh0c 396).
- Shaders translated with table root CBVs: 2,329 (th-cw1 2,646).
- Lowered again without: 430, **of them for a read at a computed place: 377 programs**. These keep all their table
  CBVs as descriptors.
- Root CBVs set a frame: median 22.9k (th-cw1 21.4k). Stages with table root CBVs: 12.2k (th-cw1 11.2k).
- The scenes differ, so the binds a frame that moved to the descriptor path are not counted directly. They are at
  least the 400 a frame read at computed places [I].

**The picture [M by eye and by pixel; `user-reports\road-black\th-cc1-*`]:**
- Exact black, frames 5000-8000: **3.7 / 3.6 / 0 / 0 / 5.1 / 0 / 0 %**.
- **5000:** the parking lot asphalt in shade and the road at bottom right are black. th-z0c's frame 5000, at about
  the same place, is grey there.
- **5500:** the street in shade in front of the camera (against the sun) is black.
- **6000, 6500 and 7500:** the main street is grey in sun and in shade.
- **7000 and 7500, about the same view** (`th-cc1-7000-over-7500.png`): at 7000 a block of shaded asphalt right of
  the man is black, with hatched, stippled diagonal edges. **At 7500 the same asphalt is grey.**
- Bands: top quarter 0.053-0.065, except 5500 at 0.144, whose top quarter is a sun-glare sky mostly above the tool's
  200 limit. The crop shows no steps, so the 0.144 is not banding [M by eye]. Whole picture 0.026-0.040.

**Verdict:** the black asphalt remains with no root CBV read at a computed place. So the computed-place reads are
not the cause, or not the whole cause. **Black means (B).**

The new facts point at something that varies over time, not at a fixed per-material translation fault [I]:
- the black comes and goes at the same spot within 500 frames;
- its edges are hatched;
- it lies only in shade.

Suspects for the dump [I]:
- a temporal or history input of the indirect light (screen probes' temporal resolve, irradiance cache,
  checkerboard bent cones, the upscaler's history) taking a bad value on some frames;
- a root CBV whose bytes change before the GPU reads them: the "root CBVs brought by the card (wc arena)", about 213
  a frame, which point into live memory.

**`CBV_COMPUTED` stays a switch.** thin-7 has it on by default; `VICTORY_BIND_CBV_COMPUTED=root` turns it off.
Nothing shows it helps, and it costs 377 programs their root CBVs, so it should not go into the pairs build as
it stands.

### 16.10 The live-arena root CBV test (`th-ip0`) and the dump pairs (`th-dp1`), as queued at 20:21

**The suspect (the lead's choice) [I].** With in place on, a root CBV aimed at the wc arena reads whatever the
title has written there by the time the card runs. A constant block caught half-rewritten would fit a black that
flickers in one spot and in one lighting input.

**"Root CBVs brought by the card (wc arena)", a frame [M, medians over each run's lines]:**
- th-cw1: 2,809 (max 4,298)
- th-sh0c: 213 (max 579)
- th-cc1: 2,303

(16.7's "213" was th-sh0c's figure.) The black appeared at 213 a frame too.

**A caveat [D, draw.rs:6700 comment].** With in place on, `build_slots` and `root_view` also bind arena constant
buffers in place where they are 256-aligned. So `=0`'s table CBVs may read live memory as well.

**`th-ip0-s-city`:**
- thin-6, th-cw1's set with **only `VICTORY_WC_INPLACE=1` -> `0`**.
- Captures 5000-8000 every 500, checks on.
- `VICTORY_POOL_PULL=1` is kept: `host\pull.rs` never refers to `wcinplace`, nothing calls both [D, grep], and it
  opens the graphics buffer's own section [M, th-cw1 log].
- **Reading:**
  - Shaded asphalt grey in every warm capture: the live-memory root CBV is the cause. The fix: such root CBVs are
    bound from a snapshot, or stay descriptors, while in place is on.
  - Black: not that.

**`th-dp1-s-city`:**
- thin-6, th-cw1's set (in place on) plus
  `VICTORY_DUMP_TARGETS=1;VICTORY_DUMP_FRAMES=5000,5001,7000,7001;VICTORY_OPS_BY_RECORDING=1`.
- Captures 5000, 5001, 5500, 6500, 7000, 7001, 7500.
- If th-ip0 is grey before th-dp1 starts, TH3 stops its own waiting run.ps1. Others are safe: run.ps1:73 catches an
  abandoned mutex.

### 16.11 Engineer TH4: the black road is a table constant view of 0 bytes read through a root CBV

The PC reset at 20:30 took TH3's session and both queued runs. The lead's orders (21:10): queue `th-dp1` as 16.10
says, do not run `th-ip0` or anything with in place off, fix at the cause, build `thin-8`, run the city at `=1`.

**`th-dp1-s-city` as run [M].** Queued 21:13, ran 21:25:55-21:37 (it waited behind two lead runs). thin-6, sha
32AD18E5...0B33 checked before queueing. The -Set is th-cw1's (from its result.json, everything after
`VICTORY_STORE_BESIDE=1`) with the captures changed and the dumps added; `env.txt` equals th-cw1's but for the
capture and dump lines [M, diff]. 16.10 asks for no `=0` partner, so none was run. `th\machine.ps1` beside it.
```
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 th-dp1-s-city 600 "VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1;VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_DUMP_TARGETS=1;VICTORY_DUMP_FRAMES=5000,5001,7000,7001;VICTORY_OPS_BY_RECORDING=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-dp1-s-city;VICTORY_CAPTURE_FRAMES=5000,5001,5500,6500,7000,7001,7500" -Build thin-6 -Saves bench-saves-city -ConsoleProfile series-s -Who "NATIVE BINDING - engineer TH4"
```
- Checks (`th\runcheck.py`): left-out hook 0; THE BUG 0 of 141 lines; told stale 0 of 283 windows; ERROR 0; device
  removal 0. THIN 4.65 per 1k calls (checks on). Fleck counters as in th-cw1 (bake chain left stale 0).
- **The pictures: a clean reproducer.** 5000 grey road, 5001 the road and the parking lot BLACK; 7000 grey, 7001
  BLACK (same views, consecutive frames). The black comes in the frame after each dump (a dump reads back ~280
  targets at the present and holds them) [M]; why that frame is not shown, see "why it flickers" below.

**Where the black starts [M, dumps, `scratchpad boxstat.py`: boxes on the street and the parking lot, sidewalk as
control].** In 5001 the G-buffer itself is empty on the asphalt: albedo (`0x103931f54e0`, f27) and the other
G-buffer targets (`...5320`, `...5400`, `...5240`) are exact 0 on 43-59 % of the asphalt boxes (0 % in 5000); the
sidewalk box is the same in both frames. Lane markings, tyre marks, a repair strip and the gutter (decals and other
meshes) are drawn on the black. The depth (prepass) is there. So the asphalt's own G-buffer draws wrote nothing.

**Which draws [M].** The main depth's stencil plane (logged by the dump): value 4 holds 113,850 texels in 5000 and
1,505 in 5001; 156,819 in 7000 and 1,663 in 7001; value 0 grows by the same amount. The draws made with stencil
reference 4 (`STENCIL REF 0x4` of their list, `scratchpad stref.py`) on the main depth are exactly two programs,
in both frames, recorded the same in 5000 and 5001 (same counts, same constant addresses, no drops):
- `MS_VS_TransformD_062b2704` / `PS_TexturedDeferred_062b2704` (52 with reference 4, 113 in the G-buffer pass);
- `MS_VS_TransformLit_a21df8c7` / `PS_TexturedDeferred_62941270` (25).

**The input that differs [M listing, D code].** Both programs' mesh stages read a table constant buffer that the
title binds as a view of 0 bytes: `Cbv s1+48: Constant(0, 0)` (mesh `adb3ace598f95ee2`, `84f26a52a0d16172`,
`480d53fc48107a50`) and `Cbv s1+72: Constant(0, 0)` (mesh `da22b2adfd4f76d3`). In 5001's listing 152 binds a frame
are of 0-byte views; besides the asphalt programs only 13 particle draws (`ptfx_*`), one `MS_VS_CascadeShadows_
drawskinned_851ca1bb` and two compute programs. th-z0c's `=0` listings (by the frame presented, so partial) hold
`Constant(0, 0)` binds too, of the cascade-shadow programs [M]; the asphalt programs are not in them. The view is
the title's descriptor, which our mode does not change, so the asphalt reads it at `=0` as well [I], and there its
road is grey.
- `=0` [D, `build_slots`]: the descriptor is made by `constant_at(index, buffer, gpu, 0)`, i.e. a CBV of
  `SizeInBytes` 0 (`constant_bytes(0)` = 0): its reads give zeros, as the console's reads of a V# of 0 records do.
- `=1` [D, `table_cbv_gpu`]: not direct (size 0), not the arena (address 0), not ordered (length 0), so
  `fill_scratch(0, 0)`: 256 bytes of upload memory (`scratch_at` rounds up) and a fill of 0 bytes into them. The
  root CBV has no size, so the mesh stage reads 256 bytes that nothing wrote this recording: what an earlier list
  left in that pooled chunk. `cbv_reach` does not catch it: it returns early for reads within 256 bytes ("every
  bound buffer covers its first 256 bytes", untrue for 0 bytes). With sharing off (`th-sh0c`) the same: `build_slots`
  hands the root CBV that same unwritten scratch (`by_root`, `defer_fill` of 0 bytes).
- So the address range is the difference: 0 bytes at `=0`, 256 unwritten bytes at `=1`; the contents follow.

**Why it flickers [I].** The bytes are whatever an earlier list left in a pooled upload chunk, so they change from
frame to frame; when they happen to be benign (zeros, fresh chunks) the road is right. A dump creates and maps ~280
readback buffers and changes what the chunks held, which fits the black frame after each dump. That the black
followed the shade in th-cw1 is not explained by this [I: probably which asphalt meshes the views were in, not
shown]. Not shown either: what the mesh stage reads there (a per-draw parameter; garbage culls or misplaces the
meshlets).

**The fix (`thin-city` `45e31ed`, on `213f24f`) [D].** A table constant view of 0 bytes gives its root CBV zeros:
- `table_cbv_gpu`: `size == 0` gives `None`; the caller (`table_root_cbvs`) then binds zeros, as for no view.
- `table_root_cbvs`' zeros cover the program's reach (`table_cbv_reach`, at least 256 bytes, at most 64 KiB; a read
  at a computed place 64 KiB), not 256 bytes only.
- `build_slots`: `by_root` is false for a 0-byte view, so its slot is made exactly as at `=0` and its fill of
  nothing is not handed to the root CBV (also for tables found again the old way, whose `known.cbvs` come from it).
- The bind native line's "zeros" counts these binds: ~150 a frame expected in the city (it was 0 in th-cw1).

**Build `thin-8`** (`th\th2-build.sh thin-8` through safe-build, 21:40-21:47, diag + diagnostics, exit 0) [M]:
exe `E:\crash\victory-scarlett-5080-runs\thin-8\victory.exe`, **sha256
`35840F152FC99C7A50F065E4F6022173D78242CAC63593C3C2855832C9787707`** = `thin-city` `45e31ed`; log
`th\build-thin-8.log`. Only `victory-gpu` changed, so the translator's source hash is thin-7's; no unit test was
run (none covers `table_root_cbvs`, which needs a live list). th-dp1's bind native line had "zeros 0" a frame [M].

**Run `th-zb1-s-city` (thin-8)**: th-dp1's set (dumps at 5000,5001,7000,7001, so the frame after each dump is the
test) plus `VICTORY_BIND_CBV_COMPUTED=root`, which turns `213f24f`'s switch off, so the translator behaves as
thin-6's and the only change from th-dp1 is `45e31ed`; captures 1500-8000 every 500 and 5001, 7001. With `=root`
the translation cache has no hits (thin-7's source hash, another switch value), so the city is translated cold, as
in th-cc1 (warm by about 4096). Queued 21:47 with `th\machine.ps1` beside it:
```
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 th-zb1-s-city 600 "<th-dp1's set through VICTORY_BIND_MOVED=notes>;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_DUMP_TARGETS=1;VICTORY_DUMP_FRAMES=5000,5001,7000,7001;VICTORY_OPS_BY_RECORDING=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-zb1-s-city;VICTORY_CAPTURE_FRAMES=1500,2000,2500,3000,3500,4000,4500,5000,5001,5500,6000,6500,7000,7001,7500,8000" -Build thin-8 -Saves bench-saves-city -ConsoleProfile series-s -Who "NATIVE BINDING - engineer TH4 (0-byte view fix)"
```
**Reading:** checks clean (runcheck), warm (capwarm); bind native "zeros" ~150 a frame; stencil class 4 in
5001 and 7001 near 5000's and 7000's (not ~1.5k); the road grey in 5001, 7001 and every warm capture.

**`th-zb1` was ended by the lead at 22:32:50** (the owner's ray-tracing run); its folder is incomplete, ignore it.
**`th-zb1b-s-city` (requeued 22:36 with captures to `captures-th-zb1b-s-city`, otherwise the command above; ran
23:08-23:21) [M]:**
- result.json complete, exit 0, sha 35840F15...7707, frame 59.8 ms. env.txt = th-cw1's but for the capture and dump
  lines and `VICTORY_BIND_CBV_COMPUTED=root` [M, diff].
- Checks (runcheck): left-out hook 0; THE BUG 0 of 144 lines; told stale 0 of 289 windows; ERROR 0; device removal
  0. THIN 4.83 per 1k calls (checks on). Fleck counters as before (bake chain left stale 0).
- capwarm: 176 / 114 pipelines being made at 5000 / 5001 (the cold translation of `=root`), 38 at 5500, 0 from 6500.
- Bind native: **zeros ~100 a frame** (0 in th-dp1): the 0-byte views now get zeros.
- **Main depth stencil class 4 (the asphalt): 243,728 at 5000 and 243,585 at 5001; 145,438 at 7000 and 145,455 at
  7001.** In th-dp1 the frame after each dump lost 99 % of it. The scenes differ from th-dp1 (replay drift).
- By eye: 5000, 5001, 7000, 7001: asphalt grey in sun and in shade (the poles' shadows dark grey on it). The other
  captures were not looked at by eye for lack of time; their exact-black share is the letterbox (11.1 %) [M].
- **Verdict: the road is right at `=1` with `45e31ed`.** Not yet verified: a run without dumps, and the other warm
  captures by eye.

**Open, not part of this fix [D]:** a view of 1-255 bytes is read to its 256-byte round at `=0` and `=1` alike
(the rest of a scratch slot or of the arena), where the console gives zeros past its size: the same in both modes,
so not `=1`'s fault.

### 16.12 Engineer TH5: th-zb1b's warm captures by eye, and the clean `=1` city run `th-cl1-s-city`

**`th-cl1-s-city`** (thin-8, first run of thin-8 without dumps; queued ~23:36, `th\machine.ps1` beside it):
```
powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\run.ps1 th-cl1-s-city 600 "VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1;VICTORY_PLACED_NORMAL=1;VICTORY_ALLOC=mimalloc;VICTORY_CHAIN_PRIORITY=2;VICTORY_THIN_THREADS=6;VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3;VICTORY_SPARE_BATCH=1;VICTORY_FRESH_OPEN=1;VICTORY_HEAP_SYNC_AT_SUBMIT=1;VICTORY_ASK_HOLD_PAGES=1;VICTORY_BURY_ASIDE=1;VICTORY_LEDGER_SUBMIT_TELL=1;VICTORY_TOLD_FFX=1;VICTORY_TOLD_WC_SLOTS=1;VICTORY_WC_INPLACE=1;VICTORY_POOL_PULL=1;VICTORY_BIND_NATIVE=1;VICTORY_BIND_MOVED=notes;VICTORY_BIND_CBV_COMPUTED=root;VICTORY_CACHE_DIR=E:\crash\victory-scarlett-5080-runs\candidate-5080-thin\cache6;VICTORY_TOLD_CHECK=1;VICTORY_CARD_CHECK=1;VICTORY_THREAD_METER=1;VICTORY_CRIT_METER=1;VICTORY_CAPTURE=E:/crash/victory-scarlett-5080-runs/captures-th-cl1-s-city;VICTORY_CAPTURE_FRAMES=1500,1750,2000,2250,2500,2750,3000,3250,3500,3750,4000,4250,4500,4750,5000,5250,5500,5750,6000,6250,6500,6750,7000,7250,7500,7750,8000" -Build thin-8 -Saves bench-saves-city -ConsoleProfile series-s -Who "NATIVE BINDING - engineer TH5 (clean =1 city run, no dumps)"
```
Pass: the road right in every warm frame, nothing worse than `=0` on matched views, runcheck clean (left-out hook
0, THE BUG 0, told 0, ERROR 0).

**Result (ran 00:09-00:21 on 2026-12-02) [M]:** result.json complete, exit 0, not forced, sha 35840F15...7707, frame
52.3 ms (checks on: not a timing), 7.25k draws. env.txt = zb1b's but for the capture lines and the three dump lines
[M, diff]. runcheck: left-out hook 0; THE BUG 0 of 146 lines; told stale 0 of 293 windows; ERROR 0; device removal
0; THIN 4.52 per 1k calls (checks on). Bind native: zeros 119 a frame (the fix acts). Fleck counters as in th-cw1
(bake chain left stale 0). capwarm: 287 being made at 2750, 4 at 3000, 0 from 3250 on (the `=root` translations
zb1b stored are hit now). machine.ps1: builds beside it in the first ~7 minutes (outside the game up to 11.5
processors at the load, 1.8-4.9 later), quiet (0.2) from ~00:16; fine for pictures, not for a timing.

**Pictures [M, by eye at full size].** All 23 warm captures (3000-8000 every 250, 4096, 8192), looked at as 960x540
pairs: the asphalt grey in sun and in shade everywhere: the street with the mural building (5500-6250), the street
by the tan two-storey house (6750), the parking lots and the alley. Exact-black share inside the picture 0.00 % in
every warm frame (letterbox rows aside). The player's shadow is on the ground where the sun reaches him (4250, 5000,
8192). No smoke, fire or particle effect is in view in any warm capture, so particles are not judged.
Matched views at `=0` (other engineers' `=0` runs of the city; th-z0c has no view of these streets): cl1 6000 vs
tx-pic 6000, cl1 6750 vs pb-trial 6960, cl1 7250's street vs pb-own-prime 5950: same road, same lighting, nothing
worse. **A defect seen in both modes:** close to the camera the raised road markers are drawn as flat black blobs
(tx-pic 6000, pb-trial 6960, pb-own-prime 5950, r3-pic-s-city-off 7000 at `=0`; cl1 6750 at `=1`); farther away
they are small tan markers (cl1 6000, zb1b 7500). Not native binding's; not looked into.

**th-zb1b's other warm captures (5500, 6000, 6500, 7500, 8000, 8192) [M, by eye at full size]:** asphalt grey in
every one, the poles' shadows dark grey on it; the player's shadow beside his legs at 8000 and on the grass at 5500;
no particles in view. Its shadow cascades in the 5000/5001 dumps (target 20, 1280x5120, R16) are hard to read as
dumped and were not used.

**Not verified:** particles (`ptfx_*`, none in view in either run); the prison on thin-8; any timing.

**`th-pp1-s-prison`** (the lead's go, 00:35; thin-8, cl1's set with `-Saves bench-saves`, captures
2550-2950 every 50, 3950, 4450; 600 s; ran ~00:58-01:10) [M]: result.json complete, exit 0, not forced, sha
35840F15...7707, frame 42.2 ms (checks on), 3.9k draws. runcheck: left-out hook 0; THE BUG 0 of 146; told stale 0 of
293; ERROR 0; device removal 0; THIN 4.24 per 1k calls. Bind native zeros 106 a frame. Bind moved (medians of 646
lines): 366 finds at another title table, 16 texture slots, 14 stale when found, 16 made in place by `notes`, left
stale 6, **the bake chain's 0 in every line**. capwarm: 119 being made at 2550, 64 at 2700-2750, 28 at 2800, 0
from 2900. Pictures: the window shot fell at ~2550 (cold); its shirt is clean above "TE" at 2x (sighting only, not
warm). From 2600 the camera is behind her in the cell block: the shirt's left side and right shoulder clean in every
warm frame (2800-2950, 3950); 4450 the corridor. Matched view at `=0`: pp1 2900 vs r3-pic10off 5070, the same look
(the pale, strongly lit shirt with orange-red "INM" is the scene's light in both). **Passes**; no fleck seen, but
the fleck spot was in view only in the cold frame.

**Prison timing arms (the lead's go, 00:35; `th-pr` put on the quiet list by the lead):** first `th-pw0-s-prison`
(=0 warm-up, 300 s, meters, no checks: thin-8's translator hash is thin-7's and `=0` never ran on it), then
`th-pr0a`, `th-pr1a`, `th-pr1b`, `th-pr0b` (`-s-prison`), 300 s each, queued 01:13 in that order through
`scratchpad arm.ps1` (cl1's set minus checks and captures, `VICTORY_BIND_NATIVE` = 0 / 1, the rest identical;
`r3\cpusample.py` and `th\machine.ps1` beside each). Analysis: `r4\pairtime.py th-pr0a th-pr1a th-pr0b th-pr1b`.

**The prison pairs [M]** (ran 01:57-03:15; all four complete, exit 0, not forced, sha 35840F15...7707, left-out
hook 0, ERROR 0, 0 pipelines being made in play; `th-pw0` warm-up complete, 0 being made by its end). TIME cut
(`pairtime.py`, scored start + 20 s to the second the faster arm passes frame 6500: 184 s pair A, 190 s pair B).
THIN = the log's VICTORY_THIN line (wall in translation summed over the 6 threads); `[victory-list]` and
`[victory-submit]` = the thread meter's processor time (medians of its ~10-s windows in the same cut).

| | A: pr0a `=0` | A: pr1a `=1` | B: pr0b `=0` | B: pr1b `=1` | `=1` − `=0`, mean of 2 (se) |
|---|---|---|---|---|---|
| translation threads `[victory-list]`, processor-ms a frame | 154.2 | 146.5 | 158.1 | 150.3 | −7.8 (−5 %) |
| THIN log line, ms a frame | 170.4 | 163.4 | 177.2 | 167.3 | −8.4 (1.4) |
| submit thread `[victory-submit]`, processor-ms a frame | 28.1 | 26.7 | 27.8 | 28.0 | −0.6 |
| submit thread, log ("that thread worked") | 30.8 | 28.9 | 30.7 | 29.9 | −1.3 (0.6) |
| `[victory-wide]`, processor-ms a frame | 38.0 | 33.3 | 38.8 | 34.4 | −4.6 |
| the game, processors (cpusample) | 12.61 | 12.64 | 12.79 | 12.66 | −0.05 (0.08) |
| the game, processor-ms a frame | 476 | 464 | 485 | 471 | −13.2 (1.3) |
| frame median, ms | 33.8 | 33.4 | 34.0 | 33.5 | −0.44 (0.04) |
| frame mean, ms | 37.76 | 36.73 | 37.93 | 37.18 | −0.89 (0.15) |
| frame p99, ms | 78.7 | 78.1 | 78.0 | 81.0 | +1.2 (1.9) |
| over 35 ms, % | 44.0 | 35.5 | 45.2 | 39.5 | −7.1 (1.3) |
| over 50 ms, % | 10.59 | 9.68 | 11.52 | 9.85 | −1.3 (0.4) |
| hitches over 100 ms | 20 | 17 | 17 | 25 | +2.5 (5.5) |
| other processes (machine.ps1), processors | 0.2-0.4 | 0.2-0.3 | 0.1-0.2 | 0.2-0.4 | |
| outside load (pairtime: machine less game) | 1.84 | 1.08 | 1.42 | 1.42 | |

**Validity.** By the per-process sampler (`machine.ps1`, the lead's rule: other processes' time) both pairs count:
0.1-0.4 processors outside the game in every arm (audiodg ~0.09, claude, powershell), no build lock, no warm job.
By `pairtime.py`'s idle-counter measure (machine busy less the game, which also holds time no process is charged
with) pair A differs by 0.76 and does NOT count for pacing; pair B (1.42 / 1.42) does. So pair B is the clean pair
by both measures; pair A counts by the lead's measure only.

**Reading [M + I].** `=1` takes ~8 processor-ms a frame (5 %) off the six translation threads, ~4.5 off the wide
threads and ~13 off the game's processor-ms a frame, the same in both pairs; the game's processors busy do not
change (12.6-12.8). The frame median is 0.4 ms lower and the share over 35 ms ~7 points lower in both pairs; p99 and
hitches over 100 ms go either way (A: 78.7 -> 78.1, 20 -> 17; B: 78.0 -> 81.0, 17 -> 25): no pacing gain shown. Two
pairs; a small, consistent processor saving, not a frame-time change.

### 16.4 The city A/B plan (first draft, superseded by 16.4a)

What it must say: the translation threads' processor-ms a frame and per 1k list calls, frame time and `stability.py`'s
pacing, per arm, with what else ran on the machine. Build `thin-6` (branch `thin-city` rebased on `2087586`: the fix as
`VICTORY_BIND_MOVED=notes` + its counters + the thread meter), a new folder, so warm-ups come first. No checks in timing
runs; every run grepped for "left out hook"; `th\machine.ps1` beside each; all city save, Series S, 600 s.
1. `th-cw1-s-city`: `=1` + sharing + `notes`, told/card checks, captures, thread meter: warm-up of `=1` in the city,
   the city's pictures and counters (LEFT STALE 0), the by-group budget (with checks).
2. `th-cw0-s-city`: `=0`, no checks: warm-up of `=0` (its translations and pipelines differ).
3. `th-ab1-s-city`: `=1` + `notes`, `VICTORY_AB=20,VICTORY_BIND_SHARE`, thread meter + crit meter: what sharing with the
   fix buys at `=1`, same run (`bindab.py` phase pairs, `budget.py --ab-bit`, `th\abstab.py` per arm, `bands.py` on
   warm captures of both arms).
4. `th-pr0a`, `th-pr1a`, `th-pr1b`, `th-pr0b` (`-s-city`): whole-run pairs `=0` vs `=1` + sharing + `notes`, order
   0-1-1-0, thread meter + crit meter: what native binding buys against today's default (`=0`/`=1` cannot alternate
   within a run: the translator decides). Per run: THIN processor-ms per 1k calls (crit meter, warm 1-s windows),
   frame median / mean, `stability.py`.
5. `th-ab2-s-city`: `=1` + sharing + `notes`, `VICTORY_AB=20,VICTORY_HASH_WORDS`: HASH_WORDS on top.
Then the same-run sharing A/B in prison and the open world. THIN_KEEP only after its own warm picture run.

### 16.3 Step 3: placing the flecks (`VICTORY_BIND_MOVED`)

**Two differences between sharing ON and OFF, read in the code [D].** `th-share0` (sharing off: clean in 4 of 4 warm
frames) does not separate them:
- (A) **A table found by content at another title table** (`tables`, the `moved` branch). The title slots of that
  title table are stamped as a table's (`slot_tabled` = `texture_slot_tabled(read = false)`), but what `build_slots`
  does for the texture slots of a table it makes is not done: `texture_slot_tabled(title + k, read = true)` (the slot
  leaves the queue of textures picked by index) and `mirror_after` (the title's host slot made from its record, or
  shown after the list for a texture made a moment ago). The stamp says "a draw will make this slot", so for the next
  frames a write of it waits in that queue (`TABLED_GRACE` = 8 frames), a copied record waits (`COPIED_GRACE`), and
  remaps of its placed texture are "left to their draws" (`texture_slots_remapped`, `_short`), while no draw makes
  it. Anything that reads the title's mirrored slot (a program picking textures by index, a direct table) then sees
  the slot's old view for frames: a stale read the checks do not see (they check bytes, not which view a slot shows).
- (B) **The root CBVs' bytes**: OFF from the table's own snapshot (`build_slots`' constant fill per slot), ON from
  `table_cbv_gpu` (a per-list deduplicated `fill_scratch`, or the card's copy / the ordered snapshot). Both fill at
  submission from the same memory, so [I] the bytes should be the same; not shown.

**The switch** (branch `thin-moved` from thin-3's `7fd799d` + cherry-picks `07b289d` = 02e906d
`VICTORY_OPS_BY_RECORDING`, `ebd1aca` = 97dcade `VICTORY_DUMP_FRAMES`; my commit **`f26f780`**; build **`thin-5`**,
diag `Finished` 3m 12s, 12 warnings in victory-gpu as before): `VICTORY_BIND_MOVED` (host only, `draw.rs`, default
unset = as before; A/B-able): `notes` = in the moved branch, the same slots as `build_slots` would make (those the
program names with `VICTORY_TABLE_NAMED_ONLY=1`, never the root CBVs'), each texture slot `texture_slot_tabled(read)`
and, read, `mirror_after` (the candidate exact fix); `off` = such finds are not taken, the table is made anew (separates
A from B); `count` = as before, counted. Line `bind moved` every 5 s: finds at another title table, their texture
slots, read ones, made in place, refused.

**Rules for the verdict:** only frames that pass `capwarm.py` (< 50 pipelines being made); crops of the shirt with
`tools\th\shirtcrop.py` (x 80-480, y 330-480, doubled) against `th-pic1b` 2825 (flecked) and `th-share0` /
`int-pic-base` 2825 (clean). (A) is it if `notes` and `off` are both clean in warm window frames over 2-3 runs while
sharing-on stays flecked; `off` clean but `notes` flecked = the moved find is wrong some other way; `off` flecked = (B).

| run | build | `VICTORY_BIND_MOVED` | what for | state |
|---|---|---|---|---|
| `th-mv1-s-prison` | thin-5 | notes | first run of the folder (cold; counters), captures 1900-2950 every 50, 3950, 4450 | **done 09:35-09:45**: checks clean (no left-out hook, THE BUG 0 in 120, told 0 in 241, no ERROR); `bind moved` medians: 341 finds at another title table a frame, **13 texture slots in them, all read, all 13 made in place**; the window shot fell at 2050-2550, all cold (520-530 being made): shirt clean at 2150/2300/2450/2500 (no verdict; TH's cold sharing-on `th-reach1` was flecked at its window frame 2000); frame 48.2 ms, THIN 4.50 per 1k calls (checks on) |
| `th-on2-s-prison` | thin-5 | count | sharing on, dumps at 2700/2701 and 2825/2826 (`VICTORY_DUMP_FRAMES`), ops by recording, captures 2600-2900 every 25 | **done 10:35-10:46**: checks clean (THE BUG 0 in 120, told 0 in 241, no ERROR, no left-out hook); warm from 2600 (0 being made); 294 finds at another title table a frame, 16 texture slots in them; **the window shot fell at 2600-2725 with the camera to her right: the spot of `th-pic1b`'s flecks (above "TE", right of the ponytail) is out of view; where the shirt shows (left edge, shoulders, 4 frames) it is clean**; the walking shot after it (2750-2900) clean, as `th-mv1`'s; so the dumps (286 / 236 / 296 / 252 targets at 2700 / 2701 / 2825 / 2826) have no fleck to place. frame 42.8 ms |

**Reading after `th-on2` [M + I]:** warm sharing-on is now flecked in 1 run (`th-pic1b`, 2700 and 2825) and not seen in 1
(`th-on2`, spot out of view); the window shot's camera differs from run to run (the player has control there), so
frame counts must be of frames where the spot shows. [I] Like `=2`'s 6 of 11, the fault is intermittent; telling
`notes` from unchanged needs several warm runs each. A deterministic check comes first: **commit `24e6419`** counts,
for every texture slot of a find at another title table, whether the title's host slot is made from the record there
now (`texture_slot_made_from`; "STALE in the mirror when found", and of them read), with the first 200 such events
named (frame, title slot, pipeline). If that count is ~0, (A) leaves nothing stale and cannot make the flecks: then
(B). **thin-5's two executables** (the lead's condition: never compare two thin-5 runs without checking
`executable_sha256` in each `result.json`): **`f26f780` = sha256 `9D6C5EE4A53978577EC30B07B275B1B08595639D0D3DFF3811EE255861BBD0D9`**
(runs `th-mv1`, `th-on2`); **`24e6419` = sha256 `D45A4A95E777ADA81F142EE03B70C86AACA1A23AD582933D0F2B711E83DEE0BF`**
(built 11:25, 12 warnings as before; run `th-on4`); **`2087586`** (= `56b4081` + every left-stale slot named under
`=notes`) **= sha256 `3BB95931F70E416BE6B07FB091D1A33965E3EE2F9F43DD47113CFDB284BC8C71`** (built 12:20, 12 warnings,
installed 12:21; runs from `th-mv3` on). **thin-5 rebuilt in place** with it (counters only; the rendering code is f26f780's; a run's exe is told apart by
`executable_sha256` in its `result.json`): a new folder would cost another cold first run.

**`th-on4-s-prison`** (thin-5 = `24e6419`, `=count`, crit meter, checks; 11:55-12:05) [M]: no left-out hook, THE BUG 0
in 118 lines, told 0 in 237 windows, no ERROR. **Counter: 512 finds at another title table a frame, 21 texture slots
in them, all read, and all 21 STALE in the mirror when found.** The 200 named events (frames 1242-1272, the load's
character bake) include **`CS_CompressBC3Mip0` (40) and `MSNC_VS_BakeDecorations` + `PS_BakeDecorations` (11)**, the
programs that bake the print into the atlas and compress it, besides particles, `CS_DrawBatch`, `CS_LightMap` and the
RT distant-shadow programs; title slots 364k-499k (the top of the mirrored range). **THIN with sharing on (checks on):
151.7 processor-ms a frame median (mean 160.2; p10 124.5, p90 189.8), 3.87 per 1k calls (sd 0.24, se 0.03), 71 warm
1-s windows** at 4.7k draws, 39.5k calls, 46.5 ms frames. Pictures: the window shot 2550-2950 with the camera behind
her, all 17 frames warm: the shirt clean (crops 2575/2700/2825/2950). So sharing-on warm with the spot in view:
flecked 1 of 2 runs (intermittent). Then (commit **`56b4081`**, counters only): "LEFT STALE after the find, read"
(re-checked after `mirror_after`; with `=count` it equals the stale-when-found count) and its bake-chain share, every
bake-chain event named: the measure `=notes` must bring to 0 (`th-mv3`).

**`th-mv3-s-prison`** (thin-5 = `2087586`, sha 3BB95931...84BC8C71 checked; `=notes`, crit meter, checks; 12:50-13:00)
[M]: no left-out hook, THE BUG 0 in 121 lines, told 0 in 243 windows, no ERROR. Counter (medians of 533 lines): 617
finds at another title table a frame, 16 texture slots, 14 stale when found, 16 made in place by `notes`; **left
stale after the find: 6 a frame, none of the bake chain's in 530 of 533 lines**; 3 lines (12:59:34-36, a bake late in
the run) show the bake chain at 0.04-0.20 a frame (~7 slot-events in all; unnamed: the 2,000-event cap was reached by
12:52). The named residue is the ped skinning compute programs (`CS_PedStandardSkinning_*`, 1,428 of the 2,000),
`CS_UpdateParticles` (466), the RT distant-shadow and shadow-mask programs. [I] Those are what `mirror_after` leaves on
purpose (a texture made a moment ago is shown after the list) or slots with no host copy yet; this exe cannot tell
which. THIN (crit meter, checks on): 179.3 processor-ms a frame median, **3.60 per 1k calls** (sd 0.22, se 0.026, n 72)
at 50.9k calls and 6.2k draws, against `th-on4`'s 3.87 at 39.5k calls and 4.7k draws: different loads (per 1k falls as
load grows, 15.2), so these two runs say nothing about `notes`' cost; by its counter it is ~16 `mirror_after` calls a
frame. Pictures (sighting only): the window shot 2550-2950 behind her, all warm: the shirt clean (crops 2550 / 2700 /
2850 / 2950). **Commit `58bbaba`** (counters only; `mirror_after` now says whether it deferred): `notes`' show-after
deferrals counted apart from slots truly left, and a **control**: the same counts for the texture slots `build_slots`
notes for the tables it makes (the normal path). Built into `thin-6` (`thin-city` rebased on it: `496c06e`) for the
city, so the city's first run says whether the residue is what the normal path leaves too.

Tools added (`fault-sites\tools\th\`): `shirtcrop.py` (the shirt crops), `abstab.py <label> <switch>` (stability.py's
figures per arm of a same-run A/B; checked on `tx-ab1-s-city`), `machine.ps1 -Label <label>` (beside a run: processor
time of every process each minute, the game's share, busy processors, live build locks, into
`th\machine-<label>.txt`; the lead's question of what else runs on the machine), `runcheck.py <label>` (the house
checks of a run's log: left-out hooks, THE BUG, stale ranges, ERROR; THIN per 1k calls; `bind moved` medians),
`dumpcrop.py` (the shirt's region in every screen-sized dumped target of a frame, side by side).
Release check: `f26f780` failed on the cherry-picked `op_frame` initializer (02e906d without integrate's fix), so
integrate's fix d4ab401 is cherry-picked too (**`82c0cac`**, diagnostics only; thin-5's exe is unaffected):
`cargo check --release` passes (`th\check-release-82c0cac.log`).
**Branch `thin-city`** (from `82c0cac`): + **`70fbb44`** = cpu-budget's 7447553 (thread, job and sync meters, all off
by default; the job-pools experiment's poolmeter / creditwait / jobpoolinit lines left out) for the step-4 city
budget; build **`thin-6`**. Note (16.3 share0 dumps): `th-share0`'s 2825 dump holds 12 targets, nearly all black
(the frame's early lists only), while its 2650 dump holds ~45 with content: H's lesson in practice.

### 16.1 Where THIN's processor time goes, and whether any of it spins [M from existing profiles; no new run]

**At `=1`** (`th-prof-pic1.txt`, TH's sampler: 60 s of `th-pic1-s-prison`, prison, thin-1, told + card checks on;
51.1 ms frames, 6,038 draws, 49.6k list calls a frame). Six threads = 307 thread-ms of wall a frame:
- **on a processor 178.7** (GetThreadTimes); busy (not in a wait call) 183.7, so 5.0 runnable-not-running;
- **waiting inside translation 20.4** (not processor time): the told check's lock 11.7 (a check, absent in play), a
  pipeline not made yet 2.6, the driver making a buffer 1.6, the descriptor mirror/queue locks 1.5, aside 0.5, rest 2.5;
- **idle, no recording to translate: 102.4 (33 %)**, blocked (below).

The 183.7 busy, by what it does (`th-prof-pic1.txt` section 9, exclusive cost centres, grouped by me):

| what | thread-ms a frame | share | the centres in it |
|---|---|---|---|
| **descriptor tables and views** | **~89** | 49 % | `bind_rest` own lines (the inlined `tables` key walk) 28.7, `make_listed_in` 15.3, table memo 11.5, CreateShaderResourceView/UAV ~11, `build_slots` own 5.3, view lookups 3.6, view making 3.3, dynamic slot search 2.5, root views 1.6, slot holds + title-slot notes 2.0, COM counts ~1.7 |
| of it **hashing** (inclusive, overlaps the row above) | ~30-40 | | `make_hash` 11.1, hash impls 9.4 / 8.9 / 6.9, `AddressHash::old` 7.3 (a byte at a time) |
| **resource state and obligations** | **~35** | 19 % | refresh steps and scratch 11.5, `shadow::find/lookup` 9.8, resource lookups 6.2, keep/first_use/transition 5.4, `readable` own 2.5 (+ ~5 of the told check's own work: check only) |
| **the driver for the commands themselves** | **~34** | 19 % | SetPipelineState and root arguments (driver direct from `bind_rest`) ~13, Dispatch 6.1, ExecuteIndirect 4.2, Close 2.5, barriers 2.6, copies 1.5, COM ~1.5 |
| our glue outside bind | ~15 | 8 % | **decoding the title's list ("translate") 3.8**, execute_indirect outside bind 5.0, draw/dispatch outside bind 3.2, prepare_for 1.9, reset/close 0.6 |
| allocation (mimalloc) | 5.9 | 3 % | its lock: 0.01 |
| pipeline lookup | < 1 | | not a centre of its own; the wait for a pipeline being made is above (2.6) |
| rest | ~4 | | |

Without the checks (a play run) that is ~-5 processor-ms (the check's own work) and -12 ms of lock waits [I].

**Spinning: none on THIN [D + M].** A translating thread with no recording blocks in `WORK.wait` (`list\thin.rs:605`, a
std condvar = WaitOnAddress): 102.4 thread-ms a frame of wall in it with 0.10 busy. The submit thread waiting for a
list blocks in `Recording::wait` (a condvar). The only spin is std's bounded spin before a contended mutex parks
(`Mutex::spin` 0.6 thread-ms a frame). The extra threads (past `VICTORY_THIN_BASE` 4 of 6) sleep-poll every 2 ms only
with `VICTORY_THIN_EXTRA=0` (not set). `processor-budget.md` 3.4 found the same for every thread of ours. So there is no
cheap win in spinning. **Kernel time is a real part, not explained:** the thread meter (`processor-budget.md` 2.1/2.2,
the Nov-30 build, `=0`) gave THIN 172-198 processor-ms a frame of which **13.5-21.7 kernel**, with 94-128 context
switches a frame (~1 ms of it); the rest is page faults or the driver's kernel calls; the sampler cannot split it.

**At `=0`:** no profile of today's build. The only one is `thin-profile.md` (Nov 29 build, 4 threads, process heap;
prison 6.3k draws; 239 wall / ~160-165 on a processor): bind 168 wall (tables 133, of it `build_slots` 79), allocator
18.3 + heap-lock waits 9.6, buffer views ~25 (13.4k a frame), per-draw CBV slots ~13.5, byte-at-a-time hashing ~14,
driver 61 busy, decode 5.5, idle 9.7. Since then mimalloc (allocator 28 -> 6), six threads and the upload pool came
in, so that split is not today's `=0`. Today's per-call figures from separate runs (median of the 1 s THIN lines,
wall in translation per 1k calls, prison, `tools\th\thin1k.py`): `=0` `int-pic-base-s-prison` 4.14 and
`int-pic-full-s-prison` 4.10 (no checks); `=1` `th-pic1b` 4.11 and `th-pic1` 4.22 (checks on, ~0.5 of it the check);
`=1` sharing off `th-share0` 4.39 (checks). So [I] `=1` with sharing is ~10 % below `=0` per call on today's build,
sharing alone ~6-9 % (T: -9.5 % at 6k draws, section 5). **The run that would give today's `=0` split:** a THIN
sampler (`th\prof-during.ps1`, 60 s) beside a warm `=0` run of the same exe with no checks (`th-prof0-s-prison`), and
its `=1` twin. Not queued: it would not change the order below, and the flecks come first.

### 16.2 Ways to lower THIN's processor time, ranked (sent to the lead before building)

City at ~168 processor-ms a frame. "Measured" = a run named in this file; [E] = estimate from the profile.

| # | change | what it removes | processor-ms a frame | picture risk | size |
|---|---|---|---|---|---|
| 1 | **native binding `=1` with sharing** (after the fleck fix) | per-draw CBV descriptors and their snapshot slots; tables found again by content (-31 % new tables, -38 % slots) | measured: `=0`->`=1` -23 % per call (2a build, separate runs), sharing on vs off -23 thread-ms at 6k draws (-9.5 %), -9.2 at 3.15k, frame -1.3 ms 16 of 17 pairs; today [E] **-15 to -25** | **the flecks (open: 16.3)** | exists; the fix host-only, small |
| 2 | `VICTORY_THIN_KEEP` (per-list containers emptied in place, capacity kept) | allocation and rehash churn of `draw::State` / `Deferred` per list | measured **-7.0 (2.6)** thread-ms, -1.4 % per call, frame -1.5 (0.7) ms, 18 pairs (`=2`, prison, mimalloc) | not verified (the eye smudges of a 4-cut `=2` run, bisect cancelled); its safety counter "NOT CLEAN after a reset" was 0 | a switch |
| 3 | `VICTORY_HASH_WORDS` (`AddressHash` 8 bytes a round; a per-thread exact memo of `texture_at`) | the byte-at-a-time hasher of the memo / view maps | profile: `AddressHash::old` 7.3; measured -2.6 (1.8) and -3.3 (6.0) (not resolved); [E] **-4 to -6** | very low: a map hasher, and an exact-compare memo of a table that only grows | a switch |
| 4 | carry `shadow::find`'s answer through a draw (new code) | the same host copy looked up again in `buffer_srv`, `readable -> buffer_copy`, `execute_indirect` | find/lookup 9.8 at `=1`; [E] -3 to -5 | low (the same answer within one draw) | small-medium |
| 5 | `VICTORY_UPLOAD_POOL` | upload buffers made on THIN | measured -1.6 to -2.2 (its own timer) | not verified alone | a switch |
| 6 | `VICTORY_BUFFER_VIEW_CACHE` | buffer views re-made per list | at `=2` saved 1.05 (36.7 % hits); at `=1` [E] -1 to -3 | needs its verify mode | a switch |
| 7 | the table key without the walk (the title binder's hook, 3.4(b)) | the per-bind walk and hash of every slot (~45 of `tables`' 101 busy) | [E] -20 to -30 | moderate | large (Ghidra + hook) |
| 8 | per-draw argument block for placed views (14.8) | per-draw placed buffer views (18-21k a frame at ~1.3 us) | [E] up to -25 | high (translator) | large |
| 9 | THIN's kernel time | 13.5-21.7 processor-ms a frame not explained by switches | unknown | - | measure first |
| 10 | number of threads | - | **0**: lock waits at `=1` are small (descriptor mirror 0.8, queue 0.7, the rest < 0.3; the told check's 11.7 is a check) and idle blocks, so fewer threads save no processor time; measured 6 vs 4 -6.5 (2.2) ms frame, 8 vs 6 +1.0 (1.5); half of THIN's critical-path share is a list queued for a free thread (15.1), so fewer would cost frame time. **Keep six.** | - | - |

Redone every frame that could be kept: tables across lists recur 4-5 % (2a census): no; buffer views across lists:
#6; readable obligations: per list by design; what is left per draw is per-draw data at new addresses (89-92 % new
bytes, 14.8), which only #8 removes. Outside THIN but the process's largest give-back: the speculative slow pipeline
compiles (`VICTORY_PIPELINE_SLOW_HOLD`, 17-28 processor-ms a frame, `processor-budget.md` 5).

### 16.2a The whole machine, by group (the lead's question: why is the processor load so high)

Processor-ms a frame. The city column is what today's trace measured (`th-crit-s-city`, integrate-2, 38.8 ms frames,
`serial-traces\th-crit-s-city.walk.txt`); no city run had the thread meter, so the other groups come from
`processor-budget.md` (Nov-30 build, `VICTORY_THREAD_METER`, bench without the play path's pre-warm).

| group | city, today [M] | prison (`cpu-prison-a`, 48.6 ms) [M] | open world (`cpu-mandy-a`, 49.0 ms) [M] |
|---|---|---|---|
| the title's own threads (job workers, render thread, others, video) | not measured | **199** (job pools 143, others 45, video 10) | **200** (137, 62) |
| **translation threads** `victory-list-*` (6) | **167.6** | **172.1** | **198.3** |
| `victory-submit` | 26.5 in its jobs (its whole thread: ~40 in the budget) | 39.8 | 40.8 |
| the submit thread's helpers `victory-wide-*` (6) | 35.0 | 57.1 | 52.8 |
| relay, landing, late-wait, aside, views, under, heap-sync, bury | not measured | 44.1 (relay 10.6, landing 13.9, late-wait 7.3) | 38.4 (11.4, 7.2, 7.9) |
| pipeline makers `victory-pipelines-*` (12) | not measured | 16.7 | 27.6 (~50 while their slow queue has work) |
| the rest (DirectStorage, audio decoder, log, ...) | not measured | 5.3 | 16.1 |
| the NVIDIA driver's own threads | | 0.4 | 0.5 (its real cost, ~60-70, runs inside our D3D12 calls) |
| **the game process** | not measured | **534** (ours 335) | **574** (ours 374) |
| **logical processors busy, whole machine** | **15.2 of 16** (= ~590 processor-ms a frame) | 15.93 (= ~774) | 14.62 (= ~716) |

Reading [M, I marked]: the translation threads are the largest single group (a third of the game process's processor
time); the title's own work is about the same again; the submit thread and its helpers ~60-100; the pipeline makers
17-28. [I] In the two budget runs the machine was busier than the game process by 140-240 processor-ms a frame: other
processes on the shared machine during those runs (not measured by group), so "15-16 of 16 busy" in our runs is not all
the game's. **The run that gives the city's by-group budget:** `VICTORY_THREAD_METER=1` in a city run (`budget.py`,
which can split by A/B arm): I propose to carry it in the city A/B of step 4 (both arms alike; its cost is one ~7 ms
system query every 10 s on the frame-line thread).

**`VICTORY_PIPELINE_SLOW_HOLD` (commit dfea4c2 on `cpu-budget`, default off, A/B-able; `processor-budget.md` 3.5, 5)
[D + M]:** two of the twelve makers compile "known-slow" pipelines (title pipelines used in this or the last run and
known to take long: `library::slow`, `wanted_early`) ahead of any draw for most of a session (compiler leaf
`nvgpucomp64.dll`). Held, no slow pipeline is started for nobody; a draw's own request is still made by any worker.
Gives back: measured 27.6 -> 0.2 processor-ms a frame (open world; ~50 while that queue has work). Risk: a draw that
first meets a held pipeline waits up to `VICTORY_PIPELINE_WAIT_MS` (500) and then is dropped: the city's half-second
stalls of 15.8 are exactly that (one stall per pipeline awaited), so holding trades processor time for first-use
hitches unless the pipelines are made before play (engineer PB's work). In that run the freed time did not show as
idle processors (THIN took more, at more draws). Not frame-timed.

## 17. Engineer TN1 (2026-12-03/04, night): native binding on Series X, the whole switch A/B-able

The owner's order of the night: make the handling of the drawing commands native (Series X moving route: 60-70k list
calls a frame, ~277 thread-ms of translation on six threads). My part: native binding, parked since 16.12. Worktree
`candidate-5080-tnative`, branch `tnative` (from `chainscan` 10dc357), local commits only. Tags as in 15/16.

### 17.0 State of play as found (sent to the lead before any run) [D]

- `=1`: the translator turns every table constant buffer read at a fixed place into a root CBV (shader-cache key);
  at bind the bytes go by address (list fill, ordered snapshot, live, or the card's copy in the wc arena; a 0-byte
  view gets zeros, 45e31ed); the CBV-free table is kept by content in the list (`BIND_SHARE`) and found again at the
  same or another title table (`BIND_MOVED=notes` re-notes the other title table's texture slots: the fleck fix).
- Still the old way: (a) shaders with a table CBV read through the heap or over the root budget (60 of 2,465 in
  prison); with `CBV_COMPUTED` unset (=heap) every program reading a table CBV at a computed place (377 in city),
  `=root` binds those too (TH's clean runs used it); (b) every new table is still built per list (slots, key walk,
  a view per slot) and tables do not repeat across lists (4-5 %) because of the per-draw placed buffer views in them
  (80-84 % of slots made); (c) the per-list readable obligations per entry; (d) the CBV bytes copied per list at
  submission (step 3 not built). `=2`: intermittent fleck fault, parked.
- A/B: `BIND_NATIVE` and `CBV_COMPUTED` are translator switches (in the cache key) and did NOT follow `VICTORY_AB`;
  `BIND_SHARE` (A/B only), `BIND_MOVED`, `BIND_CBV_REACH`, T5's `DIRECT`/`KEY_*`/`PLACED_WIDE` do (diag builds).
  `TABLE_MEMO`, `TABLE_NAMED_ONLY`, `LIST_ALIAS_EXACT` are env-only and ON in every route run already.

### 17.1 The whole switch made A/B-able (commit `8b1e63a`, build `tnative-1`) [D]

`VICTORY_BIND_NATIVE=1` with `VICTORY_AB=<s>,VICTORY_BIND_NATIVE` (diagnostics builds): each list binds, by the A/B
phase at its first look at a pipeline (`State::bind_off`, kept to the list's end), the =1 form of its pipelines or the
=0 form. The =0 form: the same shaders translated as with `VICTORY_BIND_NATIVE` unset
(`victory_shader::emit::with_bind_native_off`, a thread-local the translator reads instead of the variable;
`Shader::translated_as`), cached under the key a run without native binding's three switches has
(`shader_cache::build_as`, `switch_fingerprint_without`), and host pipelines made from them (`make::as_bound`: a
second `Pending` per title pipeline, keyed apart, made by the workers like any; one none of whose shaders has another
form is the =1 pipeline itself, `ready_as`). Pipelines of a =0 form that an earlier run bound are started early too
(`make::early`). Without the A/B nothing changes but the translator's source hash (one cold translation cache).
`VICTORY_CAPTURE_AB=<k>`: around every k-th change of phase the frame presented 1-3 frames before it and the 4th
after it are saved (`ab::before_change`), logged as "A/B capture (engineer TN1...)"; `tools\tn\abcap.py` pairs them.
Unit tests (all pass, `tn\tnative-1-test*.log`): `emit::bind_native_off_tests` (2), `make::tests::the_zero_form_is_
another_pipeline_keyed_apart`, `ab::tests::the_frame_before_a_change_is_chosen_with_a_frame_to_spare`, and the
existing `ab::`, `pipeline::`, `shader_cache::`, `draw::round22_keep_tests::` (36 passed).
tnative-1 sha256 `52BA2FB2...96A5D` (`E:\crash\victory-scarlett-5080-runs\tnative-1\victory.exe`).

### 17.2 R1 `tn-sh1-x-city`: table sharing on/off on the X route (chainscan-7, no build) [M]

Settings: route-run base + `VICTORY_BIND_NATIVE=1; VICTORY_BIND_MOVED=notes; VICTORY_BIND_CBV_COMPUTED=root;
VICTORY_CRIT_METER=1; VICTORY_CACHE_DIR=tnative-cache; VICTORY_AB=10,VICTORY_BIND_SHARE`, 600 s, 23:50-00:03.
COLD START for the =1 forms (1,855 pipelines pending at play, drained at +169 s): read only from 04:55Z (20 pairs).

| after 04:55Z, 20 pairs (ON phase - mean of OFF neighbours) | mean (se) | ON lower in |
|---|---|---|
| frame median (phase line) | +1.47 ms (1.17) | 6 of 20 |
| THIN ms per 1k list calls | +0.03 (0.18) | 14 of 20 |
| translation thread-ms a frame (crit, wall) | +19.2 (9.4) at +3,750 (1,540) calls | 7 of 20 |
| translation on a processor | +12.4 (6.6) | 8 of 20 |
| submitting thread jobs on a processor | +0.71 (0.41) | 8 of 20 |

Arms (same window): OFF 22 phases, frame median 38.6 ms, 36.4k calls, THIN 175.9 thread-ms (158.5 on a processor),
4.85 per 1k; ON 20 phases, 39.7 ms, 39.1k calls, 190.7 (166.6), 4.89 per 1k. Bind native line medians: OFF 7.1k
stages with table root CBVs, 6.4k new tables made the old way + 4.6k found, 30.7k slots; ON 8.8k stages, 5.4k new +
3.5k found at the same title table + 4.1k at another, 27.4k slots (-28 % slots per stage), root CBVs from the card's
copy 11.4k and CPU fills 4.3k a frame. Checks (runcheck): left-out hook 0, ERROR 0, no device removal; bind moved:
130 finds a frame at another title table, bake chain left stale 0. **Reading: on the X route, keeping =1's tables by
content does not lower translation per call (as T5 found in prison, 14.8: tables no longer predict THIN).**

### 17.3 Where the translation time is (TP1's `tp-prof1-x-city`, `=0`, chainscan + tprof) and the lead's question [M + D]

TP1's part timers on the X route (`tools\tn\tparts.py tp-prof1-x-city`, medians of the gameplay lines): ExecuteIndirect
mesh 5.6-6.5k calls a frame at 23 us; a bind is 21.6 us, and DESCRIPTOR TABLES are 9.8 us of every stage's bind (169 ms
a frame of ~263): new slots copied from a view made before in the list (`make_listed`, 59.6k at 0.92 us) 55 ms, new
slots made readable 23, made from the title's view (make_at, constants, nulls: 95.5k at 0.23 us) 22, keys hashed and
slots searched 21, direct entries 19, fresh tables made readable again (10k at 1.96 us) 19. Root views 22, pipeline
and picks 18.

The lead asked (00:58) what stops a host heap that mirrors the title's index for index, bound by base + offset. The
answer sent (each blocker read in the code):
- **Heap size: needs a fallback.** This 5080 refuses a 2^21 view heap (`probe_view_limit`), so the host heap is
  1,000,000: 500,000 title slots in place, 499,999 dynamic; the title's heap is 1,245,184 (log "capped at 1000000").
  The code notes the title's highest used slot at ~720k; `VICTORY_DYNAMIC_SLOTS` moves the split. Tables past the
  mirror stay fresh as today (T5's DIRECT lost 70-79 % of its tables to this alone, 14.5).
- **Records the title copies as bytes: just work.** Caught by the heap sync at submission (`sync_heaps`).
- **Buffer views, incl. the per-draw placed views (80-84 % of slots): needs a fallback.** The mirror leaves a buffer
  view's slot null and makes it at the first draw that reads it (its host copy is chosen then): a per-draw ring slot
  is then made per draw (`make_twinned`, ~1.35 us), which is why DIRECT bought -1.1 % for -45-55 % slots. New placed
  views (89-92 % new bytes) must be made once whatever the model; re-made copies of a view are avoidable.
- **Samplers: not a blocker** (sampler heaps never take the fresh path).
- **Readable obligations: just work, substantial** (per list by design; TABLE_MEMO already skips ~80 % of entries).
- **Six threads and the frame overlap: a risk.** The host's root signatures declare no tables: shaders index the
  heaps directly (SM 6.6, `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED`), so a slot is read when the list executes, with volatile
  semantics. A direct table is right only if the title slot is not rewritten between our translation of a list that
  reads it and that list's execution on the card; the title's ring reuse waits on its own fences, which must signal
  on host completion. `VICTORY_SHOW_AFTER` exists because lists already on the card read slots by index while they were
  made (descriptor/host.rs 329). A counter "slot rewritten while a list that read it is in flight" is needed before
  any picture run of direct tables (not built).
- **Tried: DIRECT** (above), **KEY_NAMED/KEY_BOTH** (keys, not work), **PLACED_WIDE / =2** (root SRVs for placed views,
  no gain), **sharing** (R1: 0).
Design, smallest first: (a) a census (built, 17.4); (b) re-made views copied from a host descriptor already made for
the same record, instead of made per ring slot; (c) the in-place split moved over the binder's pool; (d) DIRECT
generalized to CBV-free fresh tables. Expected, if the pool fits under the mirror: -60 to -90 thread-ms of 263; if it
lies past ~1M: near 0.

### 17.4 R2 `tn-pic1-x-city`: the whole switch on/off every 10 s, checks, flip captures (tnative-3) [M]

Settings: route-run base + `VICTORY_BIND_NATIVE=1; BIND_MOVED=notes; BIND_CBV_COMPUTED=root; CRIT_METER=1; TOLD_CHECK=1;
CARD_CHECK=1; LIST_CALLS=1; CAPTURE=captures-tn-pic1-x-city; CAPTURE_AB=3; CAPTURE_FRAMES=0; CACHE_DIR=tnative-cache;
VICTORY_AB=10,VICTORY_BIND_NATIVE`, 600 s, 02:41-02:54; exe sha256 9B6E019A...E2D7. Cold start (new translator hash):
1,573 pending at play, drained at +110 s; read from 07:45Z (24 pairs).
- Checks (runcheck): left-out hook 0; card check THE BUG 0 of 142 lines; told stale 0 of 285 windows; ERROR 0; device
  removal 0; bind moved: bake chain left stale 0. Bind native A/B line: lists of each form per frame as planned (=1
  phases 73 lists a frame of the =1 form and 0 of the =0; =0 phases the reverse); 1,746 shaders with a second form;
  1,900 =0 forms of title pipelines made (246 the =1 form itself).
- Per arm (checks on, so not timing): THIN per 1k list calls 6.58 (=0) vs 6.23 (=1); pairs -0.32 (se 0.12), =1 lower
  in 19 of 24; translation wall -9.9 (12.6), on a processor +4.2 (7.7); frame median -1.4 (1.3) ms. LIST_CALLS: the
  tables' "made from the title's view (constants)" 26.3 -> 8.1 ms a frame; the rest within noise.
- **Pictures: a fault on the =0 SIDE.** `captures-tn-pic1-x-city\pairs\change-045.png` and `change-048.png` (=0 left,
  =1 right, 5 frames apart, same view): in the =0 frames (7774, route 398 s; 8518, 428 s) the shaded ground strip of an
  alley is BLACK in large straight-edged blocks; in the =1 frames the same ground is right. Other warm pairs (021,
  039, 063, montage-a: 027-066) show nothing; 018 and 030 are not matched views (fast camera). The lead compared stock
  =0 replays (`lead-rep-owner1` 5500/8500, nm-ab1): the same kind of black blocks at ground level in shade.

### 17.5 R4 `tn-tb1-x-city`: TB1's frozen-frame bench + the mirror census (tnative-3) [M]

Settings: route-run base + `VICTORY_BIND_NATIVE=1; BIND_MOVED=notes; BIND_CBV_COMPUTED=root; CRIT_METER=1;
MIRROR_CENSUS=1; CACHE_DIR=tnative-cache; VICTORY_TBENCH=150; VICTORY_AB=10,VICTORY_BIND_NATIVE,VICTORY_BIND_DIRECT`,
300 s, 02:54-02:58. Bench frame 4442 (route 150.1 s), 199 lists, 63,176 calls, 6 threads, 12.1 s of loops, 71 loops a
phase; the machine 2.42 cores busy outside the game during the loops (1.35 just before: a rise, so "disturbed" by
the bench's own rule; the A/B is paired loop by loop, which holds against slow drift). Report:
`bench-tn-tb1-x-city\tbench\tbench-report.txt`, parts `tbench-parts.csv`.

| A/B, paired over 71 rounds | on - off | 95 % interval |
|---|---|---|
| `VICTORY_BIND_NATIVE` (the whole switch) | **-1.58 thread-ms (-0.98 %)**, -0.025 us a call | -3.63 .. +0.46 ms |
| `VICTORY_BIND_DIRECT` | +0.01 thread-ms (+0.01 %) | -2.24 .. +2.27 ms |

Phases (median thread-ms a loop): 0/0 158.85, 1/0 159.28, 0/1 161.65, 1/1 158.28. Parts (ms a loop, summed over kinds;
`=0,DIRECT0` -> `=1,DIRECT0` -> `=1,DIRECT1`): descriptor tables 109.2 -> 99.0 -> 97.5; of them "made from the title's
view" (the CBV descriptors) 15.8 -> 5.6 -> 4.6, direct entries 12.5 -> 12.5 -> 23.1, fresh tables made readable again
12.6 -> 11.7 -> 7.7, keys 12.4 -> 12.4 -> 9.5, views copied (make_listed) 32.0 -> 32.2 -> 29.9; **"memory by address /
user data", where table root CBVs are bound, 2.9 -> 12.3 -> 12.2.** Native binding moves ~10 ms from CBV slots to root-CBV
binds; DIRECT moves ~11 ms from fresh tables to direct entries. ExecuteIndirect mesh (6.6k calls, 55 % of the loop) is
13.6 us at `=0`: tables 9.5, root views 1.3, pipeline and picks 0.7, clamp 0.5, the D3D12 call 0.4; at `=1` tables 8.5
and root CBVs +1.0.

The census (medians of the 1-s lines during the route before the freeze, by phase): ~33-41k table groups bound a
frame. `=0`: 12.6k direct; fresh for a constant buffer only 5.6k, for a constant buffer AND lying past the mirrored
title slots 19.3k, past the mirror only 1.1k. `=1`: 21.1k groups whose constant buffers are all root CBVs, all
DIRECT-eligible by content. `=1 + DIRECT`: 18.6k direct, **21.5k fresh only because they lie past the mirrored
500,000 title slots**, 0.6k fresh for a constant buffer. The fresh tables start evenly over title slots ~330k to
1,245,183 (64K buckets 5-18, 1.4-1.9k a bucket a frame), the direct ones in 330-393k; the highest title slot a table
reaches is the heap's last, 1,245,183. The title's own CopyDescriptors bring ~4.1-4.2k slots a frame, all below 393k:
the binder's per-draw tables arrive as byte copies (heap sync). **This driver takes a shader-visible view heap of
exactly 1,000,000 descriptors: 1,000,001, 1,048,576, 1,245,184, 1,310,720, 1,507,328, 1,900,000 and 2,097,151 are all
refused** (`probe_view_limit` with the census).

**Closed (the lead, 03:10):** (1) a host heap mirroring the title's index for index: the binder's pool spans ~915k
slots up to 1,245,183 against a hard limit of 1,000,000 shader-visible slots, so it cannot be mirrored in place, and
copies at the title's CopyDescriptors cannot reach it (byte copies). (2) Native binding (`=1`) as a speed change:
-0.98 % on the bench with 0 inside the interval; on the route -5 % per call with the checks on (17.4). It stays
interesting for the picture (17.6), not for time.

### 17.6 The black shaded ground on the =0 side, and R5 `tn-eq0-x-city` (plain =0) [M + D]

**R5** (the lead's run 5): tnative-3, `VICTORY_BIND_NATIVE` unset, no A/B, told + card checks (as R2, so the frame pace
matches), `VICTORY_OPS_BY_RECORDING=1`, captures every 250 frames over 4000-6000 and every 125 over 6500-9500, 03:12-03:25.
Checks clean (THE BUG 0 of 141, told 0 of 283, ERROR 0, left-out hook 0). **Inconclusive:** none of its 36 captures
shows black blocks (shaded sidewalks 7250-7875, an intersection in shade 8500-8875 looked at full size), but the replay
drifted and never entered R2's alley (at route 391-430 s it stood at an intersection: `captures-tn-eq0-x-city\cmp-398-428.png`).
The lead's comparison of stock `=0` replays (`lead-rep-owner1` 5500, 8500: black blocks at ground level in shade) is
the only sign that `=0` does this without the A/B.

**What differs between the two forms for one draw [D].** `=0`: the table's constant buffer is a descriptor in a per-draw
dynamic table keyed by its title address (19.3k groups a frame fresh for a CBV and past the mirror), made from the
record by `build_slots` (direct for a read-only pipeline, the card's copy in the wc arena, the ordered snapshot, else a
CPU fill queued as `defer_constants` with `FillTo::Slot`, which with `VICTORY_CARD_STEPS=2` the card may do into a buffer
of its own and then RE-POINT THE SLOT at submission: `host\card_steps.rs` ~896, `descriptor::constant_slot`). `=1`: a root
CBV by GPU address chosen at translation, a plain CPU fill when one is needed, never re-pointed; the table holds no CBV.
A view of 0 bytes reads zeros in both now (`=0`: a CBV of `SizeInBytes` 0, `constant_bytes(0) = 0`; `=1`: zeros since
45e31ed). So TH's black road (=1 on unwritten scratch) and this are not one mechanism seen from two sides, as far as the
code goes; this one needs an `=0`-only path (candidates: the card steps' slot re-point; the per-draw dynamic CBV slots).
Not shown: no "found no free slots" or "exceeds the available span" in R2, R5, R1 or `lead-rep-owner1`. The programs
that shade the black area are not named (R2 has no draw listing at its flip frames).

### 17.7 Code, builds, tools (engineer TN1) [D]

Branch `tnative` (worktree `candidate-5080-tnative`, local commits, not pushed, not merged). Changes against chainscan
only in `victory-gpu` and `victory-shader` (`git diff --stat chainscan -- crates apps`), so no run relied on an exposed
leaf crate. Commits: `8b1e63a` BIND_NATIVE follows VICTORY_AB + VICTORY_CAPTURE_AB; `76de027` + `e4943fe` merge of
`tbench` 75a2ea3 (TB1's bench with TP1's part timers; the merge commit held conflict markers, fixed in the next);
`016cbe0` VICTORY_MIRROR_CENSUS + the heap-size probe; `0f860d0` placed heaps say whether their records can straddle
the watch's 4 KiB parts (buildwatch lead 1: NOT real here: the view heap is placed at 0x36aa0000 / 0x1b9d0000, records
of 32 bytes, "no record straddles two" logged in R2; the sampler heap is not placed); `0e6df8c` VICTORY_SLOT_INFLIGHT
(title slots made again while a list that read them through a direct table is translated and not yet run: must read
0 before direct tables carry pictures; not run yet); `a73d0da` VICTORY_KO_TABLES (the bench's table knockout) + the census of
fresh-table slots by kind and memory class; `16089bc` VICTORY_CAPTURE_AB_LIST (the flip captures listed too). All
default off. Unit tests: `emit::bind_native_off_tests` (2), `make::tests::the_zero_form_is_another_pipeline_keyed_apart`,
`ab::tests::the_frame_before_a_change_is_chosen_with_a_frame_to_spare`, `draw::mirror_census::tests::slots_past_the_
mirror_and_buckets`, `descriptor::tests::records_straddle_watch_parts_only_from_an_unaligned_start`, with the existing
`ab::`, `pipeline::`, `shader_cache::`, `draw::round22_keep_tests::` (38 passed, `tn\tnative-3-test.log`).
Builds (`tools\tn\tnative-build.sh N` through safe-build; diag + diagnostics): `tnative-1` (target\all, withdrawn from
runs: built in the shared folder), `tnative-3` sha256 9B6E019A...E2D7 (own folder `target-tnative`), `tnative-5`.
Cache `tnative-cache`: PB's `make-cache.sh` hard links of cache-async-study; every write to a linked file is a new file
renamed over it (checked in the code: victory-pipeline cache, library, blobs, loader publish), so the shared cache is
untouched. Tools (`fault-sites\tools\tn\`): `abcrit.py` (translation per A/B arm, pairs, the bind native and tables
lines), `abcap.py` (flip-capture pairs and sheets), `tparts.py` (TP1's TPROF lines), `blackblocks.py` (near-black
block count), run scripts `r1`-`r7`.

## 18. Engineer TB1 (2026-12-04, night): who edits what in the descriptor code (item 2 of TP1's ranking)

The lead (04:30) gave item 2 of `translation-profile.md` section 4 to TB1: **one host descriptor per texture view kept
across lists** (`VICTORY_VIEW_KEEP=1|verify`, branch `tbench` from 4164b22, default off, follows `VICTORY_AB`;
`translation-bench.md` section 6). Ownership, to keep two engineers out of the same functions:

| area | owner | functions |
|---|---|---|
| kept views across lists (item 2) | **TB1** | `descriptor/host.rs`: `ListViews` (+ its new `kept`/`keep` fields), `ListViews::kept_view`, `KeptViews`, `view_keep`, `kept_views_line`; the run's start inside `make_listed_in` (one block) and its view-making `match` (one arm). Nothing in `make_at`, `make_twinned*`, `buffer_srv/uav`, `mirror*`, `build_slots`. |
| per-slot timers inside a new slot (tprof parts 49-63) | TB1 | `make_listed_in`, `make_at`, `readable`, `build_slots`'s record read, `tables`' dynamic call: laps only (no behaviour). **TN1's 1b7c801 also adds tprof parts**: the two sets will need renumbering at the merge; TB1 will take TN1's numbers if TN1 merges first. |
| `VICTORY_SLOT_LEAN` | TB1 | `HostHeap::clear_twin` (one condition) |
| placed buffer views out of the tables (item 3), knockout, black-ground pictures, census, slot inflight | **TN1** | `make_at`, `make_twinned*`, `buffer_srv/uav`, `mirror*`, `build_slots` beyond the record read, `draw::tables` |
| root views memo across lists (item 1) | **TP1** | `draw::State::root_view_memo` / `root_srv_table` / `root_uav` |

If item 3 changes what `make_listed_in` is given (placed buffer views leaving the tables), TB1's kept views are not
affected: they take texture shader resource views only (`View::Shader` of a non-buffer), and leave every other view
to the old path.

## 19. Engineer TN1 (2026-12-04, 05:20): the tile-shaped ground fault (black and lighter), state and how to take it up

Stopped by the lead at the owner's order (tonight: DLSS, stutter and fps, ray tracing). Nothing below was run after
05:10; tn-pic2, tn-ko1 and tn-p2a were withdrawn before they started. Tags as in 15-17.

**Samples [M by eye].**
- `tn-pic1-x-city` (tnative-3, `VICTORY_AB=10,VICTORY_BIND_NATIVE`):
  - =0 frames 7774 (change 045) and 8518 (048): shaded alley ground BLACK in straight-edged blocks; the =1 frame 5 frames away is right.
  - =1 frame 9170 (change 051, behind the player, under the dumpster): ground exact black (0-2 in every channel). The =0 frame is not the same view, so this pair is not counted.
- The lead's stock replays (`lead-rep-owner1` 5500/8500, `nm-ab1`): the same black blocks at ground level in shade.
- `captures-nm-co2-x-city\frame-10000.png` (stock binding, alley ground in shade): a LIGHTER patch with stair-stepped edges of ~16-32 px, on the same tile grid. NM1's notes say stock references show it too.
- `tn-eq0-x-city` (plain =0): none in 36 captures, but the replay drifted away from the alley.
- **Reading [I]:** the fault is not tied to the binding form (stock, =0 and probably =1 show it). 17.6's "=0 side only" stands for two pairs only.

**Suspect [D from the listings of `captures-tn-eq0-x-city\frame-8500-ops.txt`; nothing caught has been listed yet].**
- The deferred lighting is tiled: one indirect draw per material tile class, each into 0x22c1ea50000 2560x1440 f10 (scene colour) and 0x1037efaa640 f42.
  - Programs: `VS_TiledLighting_{fdbb4ddc,fbbe4c3c,6ab2dd90}` with `TL_PS_[NoDir_]PBR_MATERIAL_<STANDARD|CLEARCOAT|ANISOTROPY|IRIDESCENCE|EMISSIVE|TRANSLUCENCY|HAIR|SHEEN>[_WETNESS|_UNDERWATER]`.
  - Plus 12 draws of `VS_TiledLighting_44ece319` / `PS_SSSResolve`.
  - Tile classes come from `CS_GenerateShaderBins_Tiled` and `CS_SetMaterialTileIndirectArgs` (`CS_AmbientMapClassify16_32` beside them).
- Black blocks are tiles drawn by no class; the lighter patch is tiles drawn by a wrong class.
  - First suspect: the shaded ground's class (`TL_PS_NoDir_PBR_MATERIAL_STANDARD*`).
  - First mechanism: an input of the classification (tile lists, indirect arguments, the shadow or ambient mask it classifies by) read a frame late, or through a host copy refreshed after the dispatch that writes it.
  - Not shown: the told and card checks were clean in every run with the fault; they check ranges, not the order of such reads.

**To take it up (exact steps).**
1. Run: `powershell -File E:\crash\victory-scarlett-5080-runs\fault-sites\tools\tn\r8.ps1`.
   - Label `tn-pic2-x-city`, build `tnative-5`, 600 s, warm cache `tnative-cache`.
   - It runs the BIND_NATIVE A/B with a capture pair at every change (`VICTORY_CAPTURE_AB=1`, ~60 pairs) and the draw listing of every capture (`VICTORY_CAPTURE_AB_LIST=1`, `VICTORY_OPS_BY_RECORDING=1`, 16-38 MB each), told and card checks on.
   - Since the fault is also stock, a plain run as R5 (`r5.ps1`: captures every 125 frames with listings) serves as well, if it reaches the alley (route 390-460 s).
2. Pairs, through safe-build: `bash fault-sites/tools/tn/abpairs-job.sh tn-pic2-x-city`.
   - Output: `captures-tn-pic2-x-city\pairs\abpairs.txt` and `look-NN.png` (=0 left, =1 right).
   - Per pair it gives: the same-view score (matched if >= 0.85 and warm), cells near-black on one side only (boxed red =0 / cyan =1), and cells lit clearly brighter on one side after the best whole-cell shift (boxed yellow; >= 12 cells with a straight edge >= 4).
   - Its last two lines are the counts each way; confirm every flagged pair by eye.
   - On tn-pic1 it flags 045 and 048, and 051 as doubtful.
3. For a caught pair: `python fault-sites/tools/tn/opsdiff.py tn-pic2-x-city <frame =0> <frame =1>`. It gives the draw groups that differ and the tiled-lighting draws with their tables.
   - Then `--match SetMaterialTileIndirectArgs` and `--match GenerateShaderBins_Tiled`: their UAVs (what they write) against the placed SRVs and indirect argument addresses the `TL_PS_*` draws read.
   - The question: whether those reads see this frame's writes.

**Code left (branch `tnative`, local commits, not pushed):**
- `1b7c801`: TPROF rows timed inside the table parts: D3D12 descriptor calls, host copies found, slot holds. Build `tnative-6`, sha256 5b702f44...; 39 gpu tests pass.
- `8575e18`: `VICTORY_BIND_NATIVE_AB_OFF=1` (=2 against =1 in the A/B). Build `tnative-7`, sha256 c4b1919f...; new translator hash; 3 shader tests pass.
- Both are default off. Unused until the lead asks: `tn\r6b.ps1` (tn-ko1, knockout + census on tnative-6) and `tn\r9.ps1` (tn-p2a, the =2 probe on tnative-7).
- TB1's section 18: both of us added tprof parts from 49, to be renumbered at the merge.
