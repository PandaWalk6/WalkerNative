# THIN descriptor-table work: what a bind recomputes, and the caches built (2026-11-29)

Tree: `candidate-5080-thin\source` (round-18c copy). Paths below are relative to `crates\victory-gpu\src`, line numbers
are of this tree after the change. Nothing was run in the game; both cargo commands pass (end of file).

## 1. The bind path today, and what it recomputes

`State::bind_rest` (draw.rs:2753) walks each stage's tables: `self.tables(list, &t.tables, compute)` (draw.rs:2866) →
`State::tables_walk` (draw.rs:5175). Per stage:

1. **Groups** (`needs_snapshot`, half twins). A table group holding a constant buffer the shader reads (`has_cbv`), or
   reaching past the host's title slots, or with a 16-bit twin, is a **fresh table**: made in dynamic slots. Others are
   read in the title's own (mirrored) slots: `table_entry` → `table_entry_whole` (draw.rs:5125) → `HostHeap::mirror` +
   `readable` ("direct entries", 43k a frame, already memoised in the list by `VICTORY_TABLE_MEMO=1`, 82 % hits).
2. **Key of a fresh table** (draw.rs:5278): an FNV hash of the n records (12 bytes each), plus constant snapshot
   generations; lookup in `State::fresh_tables` (per list, cleared in `tables_done`, draw.rs:1249).
   - Found: entries made readable again (`readable`, epoch-memoised); no slots made (draw.rs:5325).
   - Not found (11.07k a frame, 1.2 a bind): `HostHeap::dynamic(n)` (descriptor/host.rs:2068, one mutex, ring search;
     **only 1.1-1.4 ms a frame** live, copystat line of `chain-thin34`), title slots noted, then `build_slots`.
3. **`build_slots`** (draw.rs:5653), per slot (47.7k a frame, 4.3 a table):
   - a record naming a view → `HostHeap::make_listed_in` (descriptor/host.rs:3262): per-thread `ListViews` (CPU-only
     heap of 8192 descriptors, hash by record words via `AddressHash`); **the view is made (`make_twinned`,
     descriptor/host.rs:4654: `host_copy`, `first_shown`, `fits`/GetDesc, `CreateShaderResourceView`) the first time
     in a "run"**, then `CopyDescriptorsSimple` into the dynamic slot, stride word, twin, hold (`keep` / `list.keep`);
   - a constant buffer → `list.scratch_held` + `defer_constants` + `HostHeap::constant_at` (descriptor/host.rs:3563:
     a CBV **and** a raw twin SRV, two copies, a slot mutex) — per draw by construction (the CBV points at the list's
     own 256-byte-aligned snapshot);
   - other views → `make_at` (made from the title's view each time); then `readable` for what the shader reads, and
     title-slot notes (`texture_slot_tabled`, `mirror_after`, `note_listed`).

**What depends only on (record bytes, layout, heap) and is recomputed anyway:**

- **The host view of a record.** `ListViews` is thread-local and **cleared whenever the thread turns to another
  recording** (`views.recording != recording`). THIN threads take whole recordings but give them back whenever the
  title has not handed over the next 1024-word chunk, so a thread turns many times a frame (215 lists, ~280 pieces).
  Each turn re-makes every view of the next tables: `view_at` (VIEWS read lock + clone), `host_copy`/`first_shown`
  locks, GetDesc, `CreateShaderResourceView`. That is the bulk of "make_listed 29.45 ms" (2.27 µs a call for 30.8k
  slots; a copy alone is ~0.3 µs) and of THIN's 11.1 ms of `CreateShaderResourceView`. A record `(i, generation)`
  names one view for the life of its resource (`forget`, descriptor.rs:1335, moves the generation), so the view itself
  is a pure function of the record; the host descriptor additionally depends on the host copy and its first level.
- **The whole table** (records → n descriptors): recomputed per list. But the data says whole tables do not recur:
  `0.17 %` of new tables are at the same address as a table of the frame before (the per-draw tables live in the
  constants pool, a ring), `20.7 %` have the same records (5.2 % of slots), and a table is fresh *because* it holds a
  per-draw constant buffer whose host CBV points at list-owned memory. So a told-generation memo keyed by table
  address (design doc T1) would hit ~0 %; keyed by content it is capped near 20 %, and only tables **without** a CBV
  can be shared across lists at all. Hashing the records costs ~20-50 ns a table; replacing it with a told-stamp
  compare buys nothing (the 43.8 ms "keys hashed and slots found" bucket was measured with `VICTORY_LIST_CALLS=1`,
  whose own `cross_frame_seen` (global mutex, three HashSets, a Vec per slot) and per-slot `descriptor::view` decode
  sit inside that bucket; the slot search itself is 1.1-1.4 ms).
- **Not cacheable across lists:** CBV slots (per draw, list memory), `readable` (per-list obligations: refresh steps,
  texture states — already memoised within a list), title-slot notes (frame stamps).
- **"The heap lock" (14.7 ms):** the NT process-heap lock of the counting allocator, not a descriptor lock. The view
  cache removes allocations per re-made view (View clones in `view_at`, HashMap growth after each clear), so it should
  shrink a little; not measured separately.

## 2. What is built

### 2.1 `VICTORY_VIEW_CACHE=1|verify` (T2, the real gain) — `descriptor/host.rs` `ListViews`, `descriptor/cache.rs`

- Off (default): exactly the old path (entries cleared at every turn; slot pairs given out in order).
- On: entries **stay across runs**. A run = one recording's chunks in a row on a thread (`ListViews::turned`,
  descriptor/host.rs:6645). An entry made or checked in the current run is used as before (no check: today's
  semantics). An entry from an earlier run is checked once in the new run (`ListViews::look_up`, :6739):
  1. `record_live(i, generation)` (descriptor.rs:1381): the record's generation is still the view's (else the record
     names no view any more: removed, `None`, exactly what `view_at` would give);
  2. `cache::print(view)` equals the stored `Print` (descriptor/cache.rs): title texture, its host copy (`made_copy`
     Arc pointer), that copy's host texture pointer, `first_shown`, `base`, e5 stand-in. Only **shader views of
     textures** (direct, or placed in memory via `placed_texture`) have a print; buffer views, UAVs and anything else
     are re-made per run as before ("kind not kept").
  3. Hit: the descriptor is not made; the entry's per-list state (`listed.ready`, `tabled`, `list_kept`) starts afresh
     when the recording differs; a re-made entry also resets `ready`/`list_kept`.
- Making records its print **before and after** `make_twinned` and keeps it only if both agree and name the texture
  the descriptor holds (`make_printed`, :6713): a copy or first level changed by another thread meanwhile leaves the
  entry to be re-made next run (closes the race, at the cost of one extra make on a texture's very first use).
- Bounds: entries unused for 4 frames are swept at turns (they hold their host texture); when the 8192-slot heap is
  full the cache is cleared (copies already in dynamic slots are by value). With a meter on, the top pair is the
  verify scratch.
- Verify: every would-be hit is made again into the scratch pair; descriptor bytes (and twin bytes) compared byte by
  byte, plus held resource, stride word, twin flag; **the new one is copied in and used** (fail closed).

### 2.2 `VICTORY_TABLE_CACHE=1|verify` (T1, smallest safe version) — `draw.rs` `table_cache_look`/`_keep`, `cache.rs`

- Tables cannot outlive a list today: their dynamic slots are the list's `State::dynamic`, given back in
  `tables_done` when the flight lands (`Detached::release_tables`, host.rs:5515/6006). What had to change: a
  **refcounted run** `cache::SharedRun` (held by the per-thread cache and by every list that binds it, in the new
  `State::shared`; `tables_done` drops the list's holds). The last holder gives the slots back — only to the host heap
  they came from (it holds that `ID3D12DescriptorHeap`, so no ABA), and the run holds the textures its slots view.
- Eligible: no CBV entry, no unsigned twins, no root-constant-picked slots, n ≤ 64, every slot a live texture-view
  record with a print (`cache::slots_of`). Key: (title heap, n, records hash); hit needs the same host heap, the same
  records (compared whole) and the same prints. A hit is inserted into `fresh_tables` and then takes the existing
  "made before in the list" path (entries made readable per list); title slots are noted as `build_slots` would.
- A kept table is built whole (not named-only) and kept only if `slots_of` after the build equals before.
- Verify: would-be hits are counted and built the old way; the rebuilt table's records/prints are compared with the
  kept ones (`verify differ`). Descriptor-level equality of the run's slots rests on the view-cache verify (the run's
  slots are copies of the same `ListViews` descriptors); host shader-visible memory is not read back.
- Every new table is counted by why it cannot be kept (constant buffer, twins, picked, big, a slot not kept).

### 2.3 Meters

- One line at start: `table cache ON: VICTORY_VIEW_CACHE=... , VICTORY_TABLE_CACHE=...`.
- Every 5 s (driven from `draw::table_memo_line`, so host.rs is untouched): `table cache (VICTORY_VIEW_CACHE=X,
  VICTORY_TABLE_CACHE=Y now) per frame over N frames: binds; table walks with a cache on (µs each, ms all threads)
  vs with both off; dynamic slot search ms; VIEWS: lookups, same run, from an earlier run, hits %, misses (first seen,
  view released, view changed, kind not kept), views made (µs each), checks (µs each), runs, swept, full; verify
  compared / bytes differ / resource-stride-twin differ (must be 0); TABLES: new, KB hashed, with a CBV (%), twins,
  picked, >64, a slot not kept, eligible, hits (% of new), misses (first seen, records differ, view released, view
  changed, other heap), verify differ (must be 0), runs made / given back / slots held now / swept`.
- A `warn` "the cache is NOT safe as built" whenever a verify counter is non-zero; the first 20 differing views are
  logged with their `View`.
- Meters (and per-walk clocks) run only when either switch is set or named in `VICTORY_AB`.

## 3. Validity sketch

- Record → view: a `(i, generation)` record names entry i only while its generation is current (`forget` bumps it
  and frees i; a reused entry keeps the bumped generation, descriptor.rs `Views::entry`); placed and constant records
  hold their view whole, and shapes are never taken back. So `record_live` + the stored `View` = `view_at` now.
- View → host descriptor (`make_twinned`, texture SRV branch): inputs are the view words, `host_copy(r)` (texture and
  `base`), `first_shown(r)`, `fits` (texture description: fixed per host texture), e5 stand-in; placed views resolve
  through `placed_texture` first. All are in the print. ABA: the entry holds the host texture (`kept`), so no other
  texture can occupy that address; the HostTexture Arc pointer is compared with the texture pointer together.
- Lifetime: a cached descriptor is copied by value into dynamic slots; the host texture stays alive while the entry,
  a list (`list.keep` / slot `keep`) or a shared run holds it. A shared run's slots are written only by its build
  (dynamic slots are exclusive while taken) and released only when no list or cache holds them.
- Window: what the old code already accepted inside one run (a level change mid-run is not seen) is unchanged; across
  runs everything is checked once per run.
- Fail closed: no print → made as before; any mismatch → made again; verify always uses the freshly made view.
- Not proven: that CPU descriptor bytes of identical inputs are identical (the verify mode measures it; it also reads
  CPU-only descriptor memory directly, which D3D12 does not promise but NVIDIA/WARP give as plain memory).

## 4. Expected effect (estimates, not measured)

- Views made today ≈ 8-10k a frame (from make_listed's 2.27 µs a call vs ~0.3 µs for a copy). Views recur across
  frames whatever the bind order (key = record, not bind): expect **85-95 % of earlier-run checks to hit** once warm
  (misses: levels on demand moving `first_shown`, new or re-placed textures), minus the share of buffer views/UAVs
  ("kind not kept"). Saving ≈ 9k × (2.0-2.5 µs made − 0.2-0.3 µs check) ≈ **12-25 thread-ms a frame** of THIN's 213,
  plus less allocator traffic.
- Table cache: expected **< 2 thread-ms**: the census should show ≥ 90 % of new tables "with a constant buffer". It is
  there to prove or refute that, and is the frame for sharing more once CBVs are bound another way (root CBVs or a
  persistent, ordered constant copy — the biggest remaining per-draw item is `constant_at`: 2 creations per CBV slot,
  in the 24.3 ms "made from the title's view" bucket).
- Frame: THIN wall at 6k draws moves ~3-6 ms; the frame moves only by contention relief (R4: a 4th thread's load
  costs the submit stages 10-17 %), so **-0.5 to -2 ms** of frame now, more once A/B/C cut the submit thread.

## 5. Built / not built

- Built: view cache with verify; table cache (CBV-free tables) with verify; census; meters; live A/B.
- Not built: caching buffer views and UAVs across runs (their host descriptor depends on `shadow::find`, `view_home`
  own-bytes copies and twins: needs a shadow generation from shadow.rs, which another engineer owns); any CBV
  sharing; per-thread dynamic slot blocks (the search is only ~1.4 ms); a told-stamp replacement of record hashing
  (no gain, see 1).

## 6. Risks

- A print input missed → stale texture view across frames (verify mode is the gate: bytes/resource must be 0).
- Memory: cached entries hold host textures up to ~4-6 frames after their last use (swept only when a thread turns;
  during a long idle stretch nothing is swept); shared runs pin ≤ 4096 dynamic slots per THIN thread (of 524,288) for
  ≤ 8 frames, and hold their textures, which delays `let_go_idle` (it requires refcount 1) for those frames.
- Off-phase A/B: an off phase clears the view cache at the next turn, so each on phase starts cold (first frames).
- Verify costs more than off (views made twice): judge speed only from on vs off.

## 7. Files changed / added

- added `crates\victory-gpu\src\descriptor\cache.rs`
- changed `crates\victory-gpu\src\descriptor.rs` (module `cache`; `record_live`)
- changed `crates\victory-gpu\src\descriptor\host.rs` (`ListView`/`ListViews` fields and methods; `make_listed_in`)
- changed `crates\victory-gpu\src\draw.rs` (`State::shared`, `KeepAs`, `tables` → timed wrapper + `tables_walk`,
  `table_cache_look`, `table_cache_keep`, bind counter in `bind_rest`, `tables_done`, dynamic search clock, the line
  hook in `table_memo_line`)
- None of the eight files the other engineer is editing (ledger*, watch, shadow, copystat, host.rs) were touched.

## 8. Build

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/thin`
  → `Finished `diag` profile [optimized + debuginfo] target(s) in 1m 55s` (exe: `E:\crash\victory-scarlett-5080\target\thin\diag\victory.exe`)
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/thin`
  → `Finished `release` profile [optimized + debuginfo] target(s) in 1m 03s`
- No new warnings from the changed code (the `ts` unused warning in `build_slots` of the release check is old).

## 9. Verify run 1 (`bench-mandy-thin-cache-verify`) and the fix

What the 39 lines say (steady open world, per frame): lookups 79k = constant-buffer records ~17.8k (counted as
"first seen", never entries) + same run 34.6k + first seen ~25k + earlier run 1.6k; views made 25k at 1.13 µs
(28.3 ms); **full 5.7** a frame; swept 0; verify compared 437, bytes 0, resource 0.

- **Not the key.** The key is the record's words (view index + generation, or placed address + shape), stable while
  the resource lives; "view released 0" and "view changed 0" confirm nothing moves per frame.
- **The size.** Each thread's heap held 4,095 views; full 5.7 × 4,095 ≈ 23.3k ≈ every insert of the frame. A thread
  meets ~6k distinct texture views a frame (25k made / 4 threads), so the cache filled, was cleared whole, and
  refilled: classic thrash, ~0 cross-run hits. The old code made the same views once per run (85 runs, ~300 views
  each); they are repeats, not new views.
- **The meter.** Verify counted would-be hits as "compared" only (hits 0); constant records inflated "first seen".

Fix (descriptor/host.rs `ListViews`, descriptor/cache.rs):
- per-thread heap `VICTORY_VIEW_CACHE_SLOTS` descriptors (default 65,536 = 32,767 views; 2 MB CPU-only heap + ~8 MB
  of entries a thread) when a cache meter is on (old 8,192 otherwise);
- when full: let go the entries this frame has not used ("evicted"); clear whole only if that frees nothing ("full");
- constant-buffer records leave before the lookup ("constant buffer records", as before never entries);
- verify counts would-be hits as hits; new: WARM HIT RATE = hits / (hits + texture views made for want of an entry),
  views made by kind (texture objects, placed textures, buffers, unordered, other) with the texture kinds' µs,
  texture views made without a print, SAVED µs a hit (texture make − check) and thread-ms a frame (verify: "would
  be"), entries now and the cap.
- Expected: warm hit rate 85-95 %, ~20-25k hits × ~1.0 µs ≈ **20-25 thread-ms a frame** in this scene. If "first seen"
  stays high with "evicted" ~0, the views really are new each frame (then the kinds split says which).

Build after the fix: diag `Finished `diag` profile [optimized + debuginfo] target(s) in 1m 08s`; release check
`Finished `release` profile [optimized + debuginfo] target(s) in 12.00s`.
