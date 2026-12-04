# THIN round 22: three measured cuts (+ the retire batch), built behind switches (2026-11-29)

Tree: `candidate-5080-graphics-noback\source` (round 21 → round 22). Paths are relative to `crates\victory-gpu\src`;
line numbers are of this tree after the change. Every edited file has a `.bak-r21` copy beside it (draw.rs, host.rs,
list.rs, list\thin.rs, descriptor\host.rs, shadow.rs, resource.rs, copystat.rs, lib.rs, host\card_steps.rs). New file:
`round22.rs` (switches, caps, counters, the 5 s meter lines). Nothing was run in the game. Build results at the end.

All four switches are off by default; with all off the old code runs (the only always-on differences: one TLS counter
increment per allocation in the diagnostics allocator, `copystat.rs:342`; a run counter in `ListViews`; a bool test per
hash op in `AddressHash`; one `fetch_add` when `LOOSE` is write-locked to change it). Each is A/B-able by name in
`VICTORY_AB` (diagnostics builds; `round22.rs` `Switch::mode` looks the switch's bit up once and then reads it as
`ab::pick` does). With any of them set or named in `VICTORY_AB`, the first meter line is preceded by one
`ROUND 22 SWITCH ON: NAME=value` warning per switch, and five lines come every 5 s (`round22::line`, called from the
1 s frame-rate block, `host.rs:11153`): `round22 thin`, `round22 thin-keep`, `round22 hash-words`,
`round22 buffer-view-cache`, `round22 retire-batch`. Each says the switch's state "now" and flags a window in which an
A/B phase changed a switch.

`round22 thin` (all modes, the common yardstick): per frame chunks, list calls, THIN ms in translation and µs a call,
and **allocator blocks asked on THIN threads** (a per-thread count in the diagnostics allocator, read around each chunk
in `Recording::run`, `list\thin.rs:265-294`).

## 1. `VICTORY_THIN_KEEP=1` — per-list containers kept (profile: ~31 thread-ms a frame)

What the code did: `State::reset` (`*self = State::default()`) and `HostList::reset` (`*deferred = Deferred::default()`)
dropped every map and vec. Worse, the state that grew was not even the one reset: `list::detach`/`parts`
`mem::take` the state into the `Detached` (the list gets an empty one), and `list::recycle` drops it on the late-wait
thread, so every list started from empty containers on THIN.

What it does now:
- `draw.rs:1999` `State::clear_keep`: dynamic slots given back first (as the drop gave them back), then a **new default
  takes the old state's emptied containers** (`round22::Keep`, `round22.rs` ~140) and replaces it. Every non-container
  field is the default's by construction; the struct is destructured exhaustively, so a field added later fails to
  compile until decided. Kept: graphics/compute roots, targets, handles, viewports, scissors, user, ambient tables, given
  roots, `fresh_tables`, `dynamic`, root SRV/UAV slot maps, `entry_memo`, `view_memo`, `fresh_contents`, the copy batch
  (`descriptor\host.rs:6566`).
- `draw.rs:1943` `State::spare` / `draw.rs:1959` `State::give_back` and `SPARES` (`draw.rs:1922`, ≤128 states):
  `list.rs:325` recycle gives the state back (emptied on late-wait, as the drop was), `list.rs:584`/`:662` detach and
  parts hand the next recording a spare instead of `mem::take`'s empty one.
- `host.rs:2780` `Deferred::clear_keep` (same pattern; its `Drop` — upload chunks given back, `ALIVE` counts — still runs
  on the old one), used by `HostList::reset` (`host.rs:7336`). Host lists are already pooled (`IDLE`), so the deferred
  work keeps its capacity with its list.
- `draw.rs:5735`: a new table's slots made whole come from a static `0..4096` (`round22::IOTA`) instead of a
  `Vec` per table (12.6k a frame).
- Caps: a container keeps ≤ 256 KB (`ONE_CAP`), an object ≤ 1 MB in all (`ALL_CAP`), else it goes as before (counted).
  AddressBuild maps of the other hash mode (A/B) are not kept.
- Proof of "clear == default": `State::clean` (`draw.rs:2087`) and `Deferred::clean` (`host.rs:2842`) compare every
  field with the default's (capacity aside; `target_formats` is the default whole and has no comparison). With the
  meter on every kept reset is checked and counted (**NOT CLEAN must be 0**, else a warning "NOT SAFE"); `debug_assert`
  too; unit tests `draw.rs:7277`, `host.rs:13222` (not run: one build only).

Meter: `round22 thin-keep (... ON now) per frame: list states reset in place N (µs each) / dropped as before N (µs
each); spare states taken, none to take, given back, dropped; host lists' deferred work reset in place / as before
(µs each); resets keeping capacity, KB kept a reset; containers let go over 256 KB, objects over 1024 KB; NOT CLEAN`.
The gain shows in `round22 thin`: allocator blocks asked on THIN a frame (and per list call), and THIN ms.

Risk: memory held by spare states and idle host lists (bounded: 128 spares + ≤512 idle lists, ≤1 MB each; typical
tens of KB, the line says KB kept a reset). Iteration order of a kept HashMap differs from a fresh one's (no code may
rely on hash order; none found that does). Expected **−15 to −22 thread-ms** a frame (profile), plus 1-3 ms less
heap-lock wait on the submit thread.

## 2. `VICTORY_HASH_WORDS=1` — word hashing (profile: ~14 thread-ms a frame)

What the code did: `host::AddressHash::write` hashed one byte a round; `[u64; 4]` (table memo) and `[u32; 3]`
(listed views) keys came through `write` (32 and 12 rounds).

What it does now (`host.rs:8622-8730`): `AddressBuild` (a `BuildHasher` holding the mode) replaces
`BuildHasherDefault<AddressHash>` everywhere (draw.rs, descriptor\host.rs, host.rs, host\card_steps.rs; `ByCopy`). The
mode is fixed **when a table is made**, so a table never mixes the functions (an A/B flip affects tables made after
it). Words mode: `write_u8/u16/u32/u64/usize` and `write` 8 bytes at a time (tail zero-padded with its length in the
top bits), each folded with a 64×64→128 multiply whose halves are xored (wyhash's fold, odd constant), seeded:
every input bit reaches both the low bits hashbrown picks buckets by and the top 7 it keeps as control bytes.
Deterministic within (and across) runs. Off: bit-for-bit the old function (test `host.rs:13222`).
Every use was checked: all are in-memory tables; no hash is kept on disk or compared across processes, so no old
function had to be kept for such uses.

Memo checks' lock: `PLACED_TEXTURES` (a global `Mutex<BTreeMap>`) only grows — no entry is ever removed or replaced
("placed textures are kept for the run"; every lock site read). So `texture_at` answers from a per-thread
direct-mapped front (1,024 slots, keyed by address and the description words as given, `resource.rs:4133`, used at
`:4184`): a hit is exactly what the table would give, and the filler-twin count has seen those words already. Also
`memo_copy` looks a placed view's texture up once instead of twice (`draw.rs:~612`). Trivially safe; under this switch.

Meter: `round22 hash-words (... now): a table-memo key hashed byte by byte X ns, by words Y ns` (a 4,096-key
micro-benchmark at each line, both functions, same keys), `fullest of 1024 buckets ... old / new` (low-bit spread,
~4 is ideal), `placed-texture lookups answered by the thread's front N, through the table's lock M; memo entries of
placed views looked up once N`.

Risk: low. Hash quality (the line's bucket figure shows it). Tables made before an A/B flip keep the other function
(by design). Expected **−9 to −12 thread-ms** (byte loop ~10.5 + part of texture_at 3.6).

## 3. `VICTORY_BUFFER_VIEW_CACHE=1|verify` — buffer views across lists (profile: ~25 thread-ms a frame)

What the code did: `make_listed_in` (`descriptor\host.rs:3262`) keeps a thread's views only for one run (one
recording's chunks in a row; `made.clear()` at every turn), so 13.4k buffer views a frame were made again at 1.35 µs
(two `CreateShaderResourceView`, `shadow::find`, `view_home`, GetDesc).

What it does now: `BufViews` (`descriptor\host.rs:6824`), per thread, a CPU-only heap of 16,384 pairs (descriptor +
raw twin; `VICTORY_BUFFER_VIEW_CACHE_PAIRS`, 1,024..262,144), entries keyed by the record words.
- Which views: `buffer_ask` (`:6789`) mirrors `make_twinned`'s buffer paths exactly (buffer resources' SRV/UAV with a
  description, placed buffer views of non-zero length) and gives the title memory `find` is asked for.
- Key and what making reads: the record's words → `view_at` (compared whole with the kept `View`), the ask, the host
  copy `shadow::find` gives for it (held **weakly**: a copy let go is not kept alive and its descriptor is never copied
  again), the copy's fixed fields, and `view_home` (a pure function of view and copy; views made on a copy of their own
  bytes are **not** kept, `buffer_srv/uav` now report that through `make_twinned_on`, `:4674`).
- Validity (`look`, `:6909`): upgrade the weak copy, fence, read `shadow::find_epoch()` (`shadow.rs:7653`: the change
  counts of `BUFFERS` — existing `BUFFERS_CHANGED` — and of `LOOSE`, new `LOOSE_CHANGED` bumped when its writers' lock is
  taken to change it, `shadow.rs:7639-7650`, at the four mutating sites). Unchanged since the make → a hit "at once";
  changed → `find` is asked again and the entry stands only if it gives the same copy ("after asking again"); else it
  is let go and made anew. A hit on a window notes what `find` would have noted (`found_again`, `shadow.rs:7661`: used
  time, asked range), so idle windows are not let go under cached views.
- Use: a hit's `ListView` gets `from` = the cache's slots (`:6542`); the table's existing `CopyDescriptorsSimple`
  copies from there (no extra copy at all; a miss adds two CPU→CPU copies into the cache). The hold is the copy's
  buffer, as `make_twinned` gave.
- Lifetime/eviction: never evicts an entry the current run used (`ListViews::run`, `:3277`; batched copies and `made`
  entries may still point at its slots); when full, a sweep lets go entries unused this frame and the last, then (if
  that freed < 1/16) those unused this frame; if nothing is freed the new view is just not kept (no wipe) and no sweep
  runs again that frame.
- `verify`: every would-be hit is made the old way into the run's own pair, descriptor (and twin) bytes compared with the
  kept ones, the resource and the copy compared; mismatches counted (warning, first 20 logged), the entry dropped, **the
  fresh one used**.

Meter: `round22 buffer-view-cache (... now) per frame: buffer views asked first in a list run N, HITS N (%; at once,
after asking for the copy again), misses: first seen, view gone or other, host copy other, host copy gone; made the old
way N (µs each), a hit's check µs, SAVED thread-ms a frame (verify: would be); not kept: own bytes, no view, no room;
evicted in sweeps, full; entries now (cap a thread); verify: compared N, made µs each, BYTES DIFFER, RESOURCE DIFFERS
(both must be 0)`. One in four hits/misses is clocked.

Risk: medium. A make input missed would give a stale view (verify is the gate). `LOOSE`'s change count moves at each
submission's idle sweep (`let_go_idle` takes the writers' lock), so window-backed hits after it are "after asking
again" (~0.25 µs, still cheap). Reading descriptor bytes in verify relies on CPU descriptor handles being memory (as
`move_raw` already does). Memory: ~1 MB heap + ~3.5 MB entries a thread. Diagnostic counts of refused views/twins
count once per make, not per list, with the cache on. Expected **−10 to −15 thread-ms** (if ≥85 % recur).

## 4. `VICTORY_RETIRE_BATCH=1` — retired slot holds batched (profile: `retire_resource` 2.3 + 2.5 ms waits)

`retire_resource` (`host.rs:492`) pushed each old slot hold into the global `RETIRED` deque under its mutex. Now, on a
thread inside a `RetireBatch` (THIN's `Recording::run`, `list\thin.rs:265`), it is kept with **the submission number it
had** in a thread-local batch (`host.rs:528`), flushed into `RETIRED` at each chunk's end (`list\thin.rs:294`), at 256,
and when the run ends or unwinds (`RetireBatch` drop, `host.rs:574`). Safe: an object is dropped later than it could
be, never earlier (`bury` drains in line order; one put behind a later number waits for it); nothing stays on a thread
(the batch is only filled inside the scope). The immediate-drop path (nothing running) is unchanged.
Meter: `round22 retire-batch: let go one at a time N (µs each under its lock), in batches N in M flushes (a flush, µs
a flush, µs a resource)`. Expected **−2 to −4 thread-ms** (lock and its waits; the per-slot mutex and AddRef stay).

## 5. Read, not built

- **Buffers made on THIN (9.2 ms, 5.5 waiting in the driver)**: `HostList::upload` (`host.rs:~8081`, "shortcut: one
  buffer per copy; pool them"), called per `copy_texture_region` (`list.rs:1245`), plus `read_back_buffer`
  (`host.rs:~10890`) and `uav_buffer`. Pool: size classes (powers of two from 64 KB), the list's `uploads` handed to the
  pool at `HostList::reset` instead of released (the list has run by then), `upload()` takes from it; cap the pool's
  bytes (e.g. 256 MB) and count `ALIVE[6/7]` as now. Est. −7 to −8 thread-ms.
- **`shadow::find` again and again (9.1 ms)**: the same view's copy is looked up in `buffer_srv`, `readable →
  buffer_copy` (`descriptor\host.rs:~4105`) and `execute_indirect`. The cache removes the make's lookup on fast hits.
  Next: `shadow::lookup`'s per-thread `FOUND` front only covers `BUFFERS`; windows (`loose`) take the `LOOSE` read lock
  every time. With `LOOSE_CHANGED` now there, `FOUND` can cover windows too (answer + both counts; the hit must still do
  `note`). Est. −3 to −4.
- **Per-draw constant buffers (13.5 ms)**: `constant_at` (`descriptor\host.rs:~3550`) → `keep` (`:3410`: per-slot mutex +
  AddRef + retire of the old hold). The retire part is batched (§4); the slot mutex (3.2) and AddRef stay; the
  structural fix (root CBVs) needs shader/root-signature work.

## 6. Live runs (my proposal)

1. Verify first: `VICTORY_BUFFER_VIEW_CACHE=verify` (+ the three others =1 for their checks): `BYTES DIFFER 0`,
   `RESOURCE DIFFERS 0`, `NOT CLEAN 0`.
2. A/B: `VICTORY_AB=20,VICTORY_THIN_KEEP,VICTORY_HASH_WORDS,VICTORY_BUFFER_VIEW_CACHE,VICTORY_RETIRE_BATCH` (16
   combinations of 20 s phases; or one switch per run with `VICTORY_AB=20,<switch>`).

## 7. Build (once, with no victory.exe running)

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir E:/crash/victory-scarlett-5080/target/noback`
  → `Finished `diag` profile [optimized + debuginfo] target(s) in 1m 06s` (exe `E:\crash\victory-scarlett-5080\target\noback\diag\victory.exe`)
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/noback`
  → `Finished `release` profile [optimized + debuginfo] target(s) in 11.71s`
- No new warnings (all 11 diag / 68 release warnings are in code round 22 did not touch). Unit tests written, not run.
