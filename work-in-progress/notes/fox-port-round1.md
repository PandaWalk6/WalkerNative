# Fox port, round 1: foxhound fixes ported into candidate-5080-fox

Tree: `E:\crash\victory-scarlett-5080-runs\candidate-5080-fox\source` (a copy of our round-19 state).
Source of the ports: foxhound v0.8 (readmet3xt-lab/foxhound, head 4349ab5, GPL-3.0-or-later), read only, at
`foxhound-study\repo`. Nothing from it was built or run. Each ported block says where it came from in a comment.
Paths: **F:** `foxhound-study\repo\crates\...`, **O:** `candidate-5080-fox\source\crates\...`.

Status: ported and built: items 1, 1b, all four of item 2, and four of the five small fixes of item 3 (the diag
build and the release check pass, and the tests pass; see the end). Not ported: THIN_BAKE=2, SAMPLER_ORDER, and
Batch reuse / FRESH_OPEN (reasons and foxhound locations below). Every switch is off by default, except the BC7 bug
fix.

## Item 1: placed-view normalisation (the shapes leak) — DONE

**Foxhound's change.** F: `victory-gpu/src/descriptor.rs:1780-1850` (`normal_placed`), called from
`create_placed_srv`/`create_placed_uav` at `:1763`/`:1775`, test `:2235`. On by default there
(`VICTORY_PLACED_NORMAL=0` turns it off).
- Clears padding no view reads: resource description words 1 and 13; a shader resource view's word 3; and the
  union's words past the member of the view's dimension (SRV union from word 4, UAV union from word 2).
- A buffer view of a buffer: its first element is folded into its address (`address += first * element`), the first
  element set to 0, and the resource's width (words 4-5) set to the view's own length (`count * element`). So views of
  one ring at many offsets are one shape.
- Foxhound's view resolution (`descriptor/host.rs` `buffer_range`, `buffer_extent`, `buffer_copy`) is the same code as
  ours (checked line by line), so the folded form resolves the same way in both trees.

**What I changed in ours** (O: `victory-gpu/src/descriptor.rs`, the only file; `create_placed_srv` :1478,
`placed_normal` :1526, `normal_placed` :1564, `placed_meter` :1647, test :1993):
- `create_placed_srv` / `create_placed_uav` (~line 1462-1490): the resource padding is cleared when either
  `VICTORY_PLACED_NORMAL` or the old `VICTORY_PLACED_DESC_KEY_CLEAN` is on; then `normal_placed(mode, ..)` runs before
  `record`. `loadmeter::placed_view` still sees the un-normalised view (its semantics unchanged).
- New: `enum Normal { Off, Pad, Fold }`, `placed_normal()` (switch, one "on" line, A/B-able), `normal_placed()`
  (foxhound's code, with a `Pad` mode that skips the folding), `placed_meter()` and its counters.
- `Views::shape` counts new shapes and (meter on) which words differ from the previous new shape; `Views::entry`
  counts entries made; `forget` counts entries let go. `record()` calls `placed_meter()` (one relaxed atomic add per
  view; the clock is read every 4,096 views).
- New test `normal_placed_folds_padding_and_offset_into_one_shape` (foxhound's buffer test, adapted to call the pure
  function: 500 views with other padding and offsets give one shape and read the same bytes through
  `host::buffer_range`; `Pad` keeps the offset; `Off` changes nothing; a UAV folds too).

**Switch.** `VICTORY_PLACED_NORMAL` — unset/`0` off (today's behaviour); `1` = foxhound's whole fix (`Fold`);
`pad` = padding and unused union words only (no folding). Diagnostics builds: `VICTORY_AB=<s>,VICTORY_PLACED_NORMAL`
switches Fold/Off while running (not useful for the leak itself, shapes accumulate; useful for frame time).
`VICTORY_PLACED_DESC_KEY_CLEAN=1` keeps its old meaning (resource padding only) and is implied by PLACED_NORMAL.
Meter: on with `VICTORY_PLACED_METER=1` or whenever PLACED_NORMAL is on (so a baseline run can log it too).

**Log lines.**
- Once: `VICTORY_PLACED_NORMAL: on (Fold): placed views kept without their padding and unused union words, a buffer
  view's first element folded into its address; meter line every 5 s ("placed views meter")`.
- Every 5 s: `placed views meter (VICTORY_PLACED_NORMAL=Fold): shapes N (+n in 5 s), table entries E (F free; +m made,
  -k let go in 5 s), views table X MB; words new shapes differ in (since start) [v4:… r4:… r1:… …]`.
  `r<n>` = resource description word n; `v<n>` = view description word n for n < 10, `v10..v13` = view words 12..15.

**How a run proves it.** On the open-world save, 10+ minutes outdoors: the meter's `shapes` should stop growing after
the first minute (+0 to a few per 5 s), `table entries` flat, `views table` MB flat (round 19 without it: 162 →
1,611,117 shapes in 4 minutes, 502 MB). Also the existing `memory, more:` line's "shapes of placed views kept".
The bracket list on a run with the switch OFF and `VICTORY_PLACED_METER=1` says which words made the shapes.

**Coordinator's data, and the ledger question.** KEY_CLEAN=1 only halves the growth (resource padding words 1/13 are
about half of it); the rest is the view description: SRV word 3 (padding), union words past the member, and for
buffer views the first element (words 4-5) and the resource width (words 4-5 of the resource). With
`VICTORY_LEDGER=1` (pool mode) the growth is 4-5x faster. Nothing in the ledger touches placed views or their
records (grep of `ledger*`: no reference to `View::Placed`, `create_placed_*` or the views table). The most likely
cause: the pool mode changes where the title's constants pool hands out blocks, and the title makes buffer views of
that pool at a first element (or with a resource width) that names the block — so many more distinct first
elements, each a shape. Fold mode removes the first element and makes the width the view's length, so those views
collapse to one shape per (format, stride, count). This is a hypothesis to confirm with one run: ledger on,
`VICTORY_PLACED_NORMAL=0`, `VICTORY_PLACED_METER=1`, and read the meter's bracket list (expect `v4`/`r4` on top). Then
ledger on with `VICTORY_PLACED_NORMAL=1`: the shapes must be flat there too. If they are not, the list names the word
that still varies (for example `v10..v13`, the view's words 12-15, which neither tree clears).

**Picture risk.** Two views that differ only in cleared bits become one shape, which is right only if those bits are
truly unused. Padding and union words past the member are never read by D3D12 (our host view is built from the
member only). The folding is the real risk:
- the host copy a buffer view's slot is made on is now found by the view's own range instead of the whole buffer
  (`buffer_extent` = folded address and view length). For a placed buffer outside buffer objects whose views cross a
  shadow window line, two views of one buffer (a UAV writing one part, an SRV reading another) may now land in
  different shadows, so a write through one may not be seen by the other. foxhound runs with this on by default; if
  a picture fault appears only with `=1`, try `=pad`.
- unknown dimensions keep all their words (no risk there).

## Item 1b (added by the coordinator): `VICTORY_ALLOC=mimalloc` — DONE

**Foxhound's change.** F: `victory-gpu/src/heap.rs:1-92` (mimalloc as global allocator behind `VICTORY_ALLOCATOR`),
`Cargo.toml:42-43`. Written anew here for our `VICTORY_ALLOC` modes (no code copied).

**What I changed.**
- New O: `victory-gpu/src/alloc_pick.rs`: reads `VICTORY_ALLOC` with `GetEnvironmentVariableW` (no allocation) at the
  process's first allocation, decides once (atomic, other threads spin until decided), never changes. Release builds
  (`not(feature = "diagnostics")`): `#[global_allocator] Picked` = `mimalloc::MiMalloc` for `mimalloc`, else
  `std::alloc::System` (unset = today's allocator; the only addition is one relaxed load per call). `announce()` logs
  `allocator (VICTORY_ALLOC): on as mimalloc` (or `system (unset: the process heap, as before)`) once.
- O: `victory-gpu/src/copystat.rs` (diagnostics builds' `Counting` allocator, round 19): `heap::decide` knows
  `mimalloc` (bit 4) and `mimalloc+cache`; `base_alloc`/`base_dealloc`/`base_realloc` go to mimalloc when the bit is
  set (any alignment), so the counting (`OWN`, big blocks) and the round-19 thread cache keep working on top.
  `mode_name` names it; new `alloc_mode_name()`. `cache`, `private`, `private+cache` unchanged.
- O: `victory-gpu/src/lib.rs`: `mod alloc_pick;`.
- O: `victory-gpu/src/shader_cache.rs` `use_shader_cache`: calls `alloc_pick::announce()` (run start, logging is up).
- O: `victory-gpu/Cargo.toml` (windows deps): `mimalloc.workspace = true`; root `Cargo.toml` workspace deps:
  `mimalloc = { version = "0.1.52", default-features = false }`.
- Process-heap assumptions checked: the tree's `LocalFree` calls free strings Windows made (`GetThreadDescription`,
  `FormatMessage`); `rpcrt4` HLE allocates and frees with Rust's allocator on both sides; the only
  `HeapAlloc`/`HeapFree` are copystat's private heap. Nothing hands a Rust block to Windows to free or vice versa.

**Cargo.lock** (updated offline with `cargo metadata --offline`; cc stays 1.11.3, which satisfies libmimalloc-sys's
`cc = "1.2"`; nothing else changed):
```
+name = "libmimalloc-sys"  version = "0.1.49"  checksum 6a45a52f43e1c16f667ccfe4dd8c85b7f7c204fd5e3bf46c5b0db9a5c3c0b8e9
+  dependencies = ["cc"]
+name = "mimalloc"         version = "0.1.52"  checksum 2d4139bb28d14ad1facf21d5eb8825051b326e172d216b39f6d31df53cc97862
+  dependencies = ["libmimalloc-sys"]
 victory-gpu dependencies: + "mimalloc"
```
(The checksums equal the ones in `mimalloc-probe\Cargo.lock`.)

**Cargo home note.** The approved crates were only in `E:\crash\tools\cargo` (the probe's CARGO_HOME); our build
command uses the default `C:\Users\leeri\.cargo`, which has everything else (zlib-rs is only there). I copied the two
`.crate` files (`mimalloc-0.1.52`, `libmimalloc-sys-0.1.49`) and their two index-cache entries from
`E:\crash\tools\cargo\registry` into `C:\Users\leeri\.cargo\registry` (local copy, nothing downloaded; checksums are
verified by cargo against the lock). cc 1.11.3 was already there.

**A/B (two runs, it is a start-time choice).** Run A: `VICTORY_ALLOC` unset. Run B: `VICTORY_ALLOC=mimalloc`.
Look for `allocator (VICTORY_ALLOC): on as mimalloc` at start, and in diagnostics builds round 19's line
`allocator (VICTORY_ALLOC, round 19): on as mimalloc; ...` with every memory line, the `memory, what holds it: ...
our own allocations: X MB in N blocks` line, and the submit thread's heap time in the profiler/meters
(`RtlpFindEntry`/`RtlpInsertFreeBlock` under `realloc` should disappear; mimalloc's own `mi_*` take their place).
Risk: mimalloc keeps freed memory longer (committed size may be higher); a crash on start would mean a block crossing
allocators, which the code above rules out.

## Item 2: shader-translation fixes for 32-lane waves — DONE (all four, each default off)

**Cache keying (how a switch retranslates).** Our translator's cache key already holds every `"VICTORY_*"` string
literal in `victory-shader/src` with its runtime value: `victory-shader/build.rs` collects the names into
`VICTORY_SHADER_SWITCHES`, `emit::switch_fingerprint()` puts `name=value` into the key (`shader_cache.rs build()`).
All four switches are read through such literals in victory-shader, so each value keys its own translations. Also,
editing victory-shader changes `VICTORY_SHADER_SOURCE_HASH`: **the first run of this build retranslates every shader
it meets** (slow first minutes), once per combination of these switches, with the bench's
`VICTORY_CACHE_DIR=...\cache-async-study` as it is. Nothing needs clearing. (Pipelines are keyed by bytecode, so
changed programs get new pipelines too.)

**How many shaders each fix touches.** Counted per run; I cannot tell by reading. `shader_cache.rs fox_translate`
(:129) logs `VICTORY_<NAME>: changed the translation of shader container <hash> (<n> translations so far)` for the
first five of each fix, then every 25th. The last such line's count is the number of programs that fix changed in the
run. This only happens on cache misses, and a first run with the switch on is all misses. A "change" means the fix's
code was emitted in some form the translator tried for that program (a translation tries several forms), so the
count is an upper bound. At start, one line per switch that is on: `VICTORY_<NAME>: on (1): <what it does>; each
translation it changes is logged`.

What foxhound's notes lead me to expect:
- LDS_BOUNDS: every compute program with LDS (many).
- LDS_FIRST_INIT: only programs whose first thread sets up LDS under `v_cmpx_eq_u32 exec, 0, tid` (a few: the water
  tiling).
- LOOPS_WAVE: only wave64 compute programs with cross-lane code behind a loop (a few).
- LOOP_ATOMICS: only programs run as two host waves with LDS atomics in loops (the cloud tile sort).

### 2a `VICTORY_LOOPS_WAVE` (dark rectangles on water by lit objects)
- **Foxhound:** default on there.
  - F: `victory-shader/src/emit/mod.rs:903-983`: `loops_wave`, and the wrapper `emit_program` around
    `emit_program_plain`.
  - F: `structure.rs:440-492`: `host_wide`, `structure_wide_host`.
  - F: `emit/lower.rs`: `:524` (`lane_regions`), `:563-600` (`loop_branches`), `:618-625` (`set_needs`),
    `:4827-4840` (`wave_wide`), `:13551` (SCC join).
- **Ours:**
  - O: `victory-shader/src/structure.rs`: `:445` (`host_wide`); `:487` (`structure_wide_host`); `Lanes.host`;
    `finish`. `structure_wide` calls `structure_wide_host` with an empty set, so it is unchanged when off.
  - O: `emit/lower.rs`:
    - `:697`: lane regions keep host-wide branches.
    - `:737`: `loop_branches`.
    - `:792`: `set_needs`.
    - `:4820`: in `wave_wide`, a host-wide branch is `waveAnyTrue`/`waveAllTrue` of the host wave's own bits. It sits
      after our paired-form `twin` case, which foxhound does not have.
    - `:13773`: SCC join.
  - O: `emit/mod.rs`: `:1305` (`loops_wave`), `:1336` (the wrapper), `:1387` (`emit_program_plain`, our old
    `emit_program`, unchanged).
  - Every caller of `emit_program` (forms, widen, paired, local waves) goes through the wrapper, as in foxhound. In
    the paired form every per-lane branch is wide already, so `loop_branches` is empty there and nothing changes.
- **Switch:** `VICTORY_LOOPS_WAVE=1` = wave64 compute programs on a 32-lane host (foxhound's default); `=2` = every
  compute program; unset or `0` = off. `VICTORY_WAVE_WHY=1` prints `WAVE-LOOPS ...` per program to stderr.
- **Proof:** the start line and the "changed the translation" lines. In the picture, lit boats, people and lamps on
  the open-world water should no longer sit in dark rectangles (water tiles with local lights get their light).
- **Risk:** the retry is taken only if it needs no wider wave than the first translation. A host wave that finishes
  its loop early runs on while the other half of its console wave still loops. That is correct for the console's
  code behind the loop, but the timing changes. TDR risk is low: no new barriers.

### 2b `VICTORY_LDS_FIRST_INIT` (dark slabs on water along the horizon and by rocks and hulls)
- **Foxhound:** F: `emit/lower.rs:5470-5580` (`first_thread_init`), used at `:5865` in `ds_write`. Default on there.
- **Ours:** O: `emit/lower.rs`: `:1236` (the switch); `:5523` (`first_thread_init`, copied; it uses our
  `console_thread`, which also handles the paired form); and the `ds_write` path of `ds()`, just before the stores.
  - It recognises only one pattern: a `ds_write*_b32` of constants (from `v_mov_b32`) to a constant address, under
    `v_cmpx_eq_u32 exec, 0, <tid x [| y | z]>`, with every group dimension above 1 tested.
  - That write then runs under "flattened thread id == 0", whatever the lane's EXEC says.
- **Switch:** `VICTORY_LDS_FIRST_INIT=1`; unset = off.
- **Proof:** "changed the translation" lines (expect a handful). In the picture, no dark slabs on the water near the
  horizon.
- **Risk:** the pattern is very narrow. The write now also happens where the console would have skipped it (its first
  thread had left), and that is the point: the console's LDS then held a neighbour's sane values, ours held garbage.

### 2c `VICTORY_LDS_BOUNDS` (LDS outside the program's own: reads give 0, writes are dropped)
- **Foxhound:** default on there.
  - F: `emit/lower.rs`: `:603-608` (`lds_bounds`); `:5690-5720` (`dword` with `inside`); the `both`/`read` helpers and
    their uses in sub-dword reads and writes, `ds_read`, `ds_write` and atomics (`:5924-5936`).
  - F: `shader.rs:237` (`title_lds_dwords`), set at `lower.rs:1752` and `:1934`.
- **Ours:**
  - O: `emit/shader.rs:268` (`title_lds_dwords`).
  - It is set beside each base `lds_dwords`, before our own exchange and counter dwords are added: `lower.rs:1419`
    (paired), `:1432` (compute), `:1601` (mesh).
  - O: `lower.rs:1230` (the switch).
  - In `ds()`, the `dword` closure returns `(pointer, inside)`:
    - places outside are clamped to the last dword;
    - reads there give 0;
    - writes and atomics there are guarded off;
    - an atomic returns 0 to a lane that runs.
  - Switch off: `limit == 0`, and the code is identical to before.
- **Switch:** `VICTORY_LDS_BOUNDS=1`; unset = off.
- **Proof:** the "changed the translation" count (many programs).
  - Foxhound saw no picture change from this fix alone.
  - It protects our dwords behind the program's.
  - It gives the console's 0s in `CS_SortRayTiles`.
  - In the picture, watch the clouds.
- **Risk:**
  - GPU cost: one compare and select per LDS access in every LDS program (small).
  - A program whose LDS size we read too small would lose real data (none known).

### 2d `VICTORY_LDS_LOOP_ATOMICS` (squares of clear sky in clouds after a cut)
- **Foxhound:** default on there.
  - F: `emit/lower.rs:1030-1160`: `LdsOrder`, `lds_order`. Only its `looped` set is this fix.
  - F: `:1422-1426` (the switch), `:1741` (built), `:6090-6100` (a fence instead of a meeting).
- **Ours:**
  - O: `emit/lower.rs:907` (the switch).
  - `:924` (`lds_looped`): the `looped` part of `lds_order`, copied. The `unordered`/`unstable` parts belong to
    foxhound's pair meetings, which we do not have, so they are left out.
  - The field `lds_looped` on `Lower`, built only with `split_lds` and the switch on.
  - `:6148`: a fence `barrier(8)` instead of the meeting before such an atomic.
- **Switch:** `VICTORY_LDS_LOOP_ATOMICS=1`; unset = off.
- **Proof:** "changed the translation" lines (expect the cloud tile sort). In the picture, no 8×4 squares of clear sky
  in clouds for a second or two after a camera cut.
- **Risk:**
  - The atomic's order against the accesses around the loop then rests on their own meetings and on the title's
    barriers. That is foxhound's reasoning; if it is wrong, cloud tiles could be lost in another way.
  - It applies only to programs run as two host waves with `split_lds`.

## Item 3: small fixes

### 3a BC7 rotation only for modes 4 and 5 — DONE, on by default (a pure bug fix with a test), with a kill switch
- **Foxhound:** F: `victory-formats/src/bcpack.rs`: `:747-755` (`rotation`), `:759`, `:864`, and the test
  `bc7_rotation_applies_only_to_modes_4_and_5` (from fxceless).
- **Ours:** O: `victory-formats/src/bcpack.rs:751` (`rotation`), used in `bc7_precision` and `bc7_pack`. The test is
  copied as is, after `bc7_mode6_block`.
- **Kill switch:** `VICTORY_BC7_ROTATION_ALL=1` reads the rotation for every mode, as before.
- **Cache:** the DirectStorage layer decodes BCPack at load time (`victory-hle/src/modules/dstorage.rs`). I found no
  on-disk cache of decoded textures, so nothing needs clearing.
- **Proof:** no log line (it is on by default). Before the fix, BC7 textures of modes 0-3, 6 and 7 whose ctrl bits 4:3
  are set had swapped channels in the picture (odd colours or wrong alpha). Which textures those are is unknown.
- **Risk:** none known. The old behaviour was wrong by the BC7 specification: only modes 4 and 5 have a rotation
  field.

### 3b Texture sweep: `used = 0` for textures let go — DONE
- **Foxhound:** F: `victory-gpu/src/resource.rs`: `:2413-2420` (the sweep's `let_go`) and `:2523` (their
  `back_to_card`, which we do not have).
- **Ours:** O: `victory-gpu/src/resource.rs`:
  - `:2286`: `sweep_used_zero`.
  - `:2440`: inside the idle sweep's `let_go`, under the `made` lock.
  - `host_copy` stamps `used` again on the next use, under the same lock (`:1844`).
- **Switch:** `VICTORY_SWEEP_USED_ZERO=1` (one "on" line); unset = off.
- **Proof:** in long sessions near the VRAM budget, the sweep's time stops growing (foxhound: 3 ms a sweep after one
  minute, 14 ms after 30). No picture change is expected.
- **Risk:** `used = 0` also reads as "long ago" to the other users of `used`. The dead-texture reuse check at :2586
  tests `used > when`, so 0 means "not used since", which is true.

### 3c `VICTORY_PLANE_SAME` — DONE
- **Foxhound:** F: `victory-gpu/src/texture.rs`: `:123-137` (the switch), `:879-893` (the check), `:1501-1528`
  (`plane_unchanged`), and the `Last.plane*` fields. Their `VICTORY_PLANE_PIN` (the read without the lock) is not
  ported.
- **Ours:** O: `victory-gpu/src/texture.rs`:
  - `:142`: the switch and the `PLANES` counters.
  - the `Last` fields.
  - `:903`: the check before the plane upload.
  - `:1448`: `plane_unchanged`, copied. It digests the plane once a frame. A plane that changed at four askings in a
    row is taken as a video and uploaded without asking for 30 frames.
- **Switch:** `VICTORY_PLANE_SAME=1`.
- **Log:** one "on" line. Then, at the first and every 20,000th skip: `linear planes the CPU writes: uploads left out
  as their memory had not changed (VICTORY_PLANE_SAME=1)` with `left_out`, `mb` and `uploaded`.
- **Proof:** that line, and the submit thread's `fill_plane` time in the profiler during cutscenes and streaming. In
  the picture, videos and UI planes must still update (watch a TV or phone screen, and the map).
- **Risk:** a plane that changed between the digest (record time) and the fill (submit time) of its last upload keeps
  the older bytes until it changes again. Foxhound has the same risk.

### 3d `VICTORY_THIN_BAKE=2` — NOT PORTED
- **Foxhound:** F: `victory-gpu/src/list/thin.rs`: `:55-91` (`in_order`, `bakes`), `:144`, `:162`, `:518`, `:686`;
  and `draw.rs:355` (`bake_pipeline`).
- **Why not:** our `thin.rs` differs from theirs in 468 lines and has no `bake_pipeline`. The change reorders when
  THIN's threads translate lists: bake draws are translated at the title's call, after everything handed over
  before. That is a concurrency change, and I could not port it safely within this round's budget.
- **Next round:** read both `thin.rs` files in full, then port `in_order` and `bakes` together with the hand-over wait.

### 3e Library saved at most every N seconds while busy — DONE
- **Foxhound:** F: `victory-gpu/src/pipeline/library.rs:620-650` (`save_while_busy`), `make.rs:564`.
- **Ours:**
  - O: `victory-gpu/src/pipeline/library.rs:804`: `save_while_busy`.
  - O: `make.rs:687`: the worker's save after a make now calls it.
  - The save when the queue runs dry and the save at exit are unchanged.
- **Switch:** `VICTORY_LIBRARY_SAVE_BUSY_S=180` (foxhound's default); unset or 0 = every 20 s, as before. One "on"
  line.
- **Proof:** fewer `host pipeline library` saves during a burst (entering a new area), and fewer hitches there.
- **Risk:**
  - Pipelines made in a burst are written up to 180 s later.
  - They are lost if the process dies before the next save or the drained save.
  - Our `VICTORY_LIBRARY_SAVE_S` sweep save is not affected.

## Item 4: `VICTORY_SAMPLER_ORDER` — NOT PORTED
- **Foxhound:**
  - F: `victory-gpu/src/pipeline/samplers.rs`, a new file of 287 lines.
  - Its `prime` is called from `host.rs:1083`, which is one of the files I must not edit.
  - Its `know` is called from `pipeline/host.rs:576` and `shader_cache.rs`.
- **Why not:** it needs the `prime` call at device creation in `host.rs` (that call could move to `device.rs`), and it
  must fit carefully with our `VICTORY_SAMPLERS_MADE`. I did not get to it this round, for budget.

## Item 5: Batch reuse and fresh lists left open — NOT PORTED (no hunks written)
- **Foxhound:**
  - F: `victory-gpu/src/host.rs:8477-8483` and `:8705-8723`: the thread-local `SPARE_BATCH`.
  - F: `host.rs:1497-1525`, `:6759-6800`, and `list.rs:485,493,559,568`: `VICTORY_FRESH_OPEN`.
- **Ours:** `host.rs:6214` builds `Batch::default()` for each submission; `list.rs:567` and `:644` close the fresh list
  at once.
- **Why not:** all of it is in `host.rs` and `list.rs`. I did not get to writing exact merge hunks this round. They
  need our `Batch`'s extra fields listed, so that every one is cleared on reuse.

## Live runs to make (open-world save, diag build, the bench env otherwise as usual)
1. **Leak:** `VICTORY_PLACED_NORMAL=1`, 10 minutes or more outdoors.
   - Log: the `placed views meter` line every 5 s. Shapes should be flat after the first minute, and the `views table`
     MB flat.
   - Repeat with `VICTORY_LEDGER=1` (pool mode).
   - Optional diagnosis run: `VICTORY_PLACED_NORMAL=0 VICTORY_PLACED_METER=1` shows which words make the shapes.
   - Picture: unchanged. If a buffer-fed effect breaks only with `=1`, try `=pad`.
2. **Allocator:** two runs, since it is chosen at start. Run A without `VICTORY_ALLOC`, run B with
   `VICTORY_ALLOC=mimalloc`.
   - Log: `allocator (VICTORY_ALLOC): on as mimalloc`; round 19's `allocator (VICTORY_ALLOC, round 19): on as
     mimalloc`; and the `memory, what holds it ... our own allocations` line.
   - Compare the submit thread's heap time and the frame times.
3. **Water and horizon:** `VICTORY_LDS_FIRST_INIT=1 VICTORY_LOOPS_WAVE=1`.
   - The first run retranslates, so let it settle. If the pair helps, try each alone.
   - Picture: the water near the horizon and beside rocks and hulls (dark slabs), and around lit boats and people
     (dark rectangles).
   - Log: the start lines and the `changed the translation` counts.
4. **Clouds:** `VICTORY_LDS_LOOP_ATOMICS=1` with `VICTORY_LDS_BOUNDS=1`, then each alone. Picture: squares of clear
   sky in clouds right after a camera cut.
5. **Small fixes:** `VICTORY_PLANE_SAME=1 VICTORY_SWEEP_USED_ZERO=1 VICTORY_LIBRARY_SAVE_BUSY_S=180` in a long session.
   BC7 is on by default; `VICTORY_BC7_ROTATION_ALL=1` compares against the old behaviour.

## Files changed or added (for the merge)
- `Cargo.toml`: workspace dependency `mimalloc`.
- `Cargo.lock`: two packages added, plus victory-gpu's dependency line.
- `crates/victory-gpu/Cargo.toml`: windows dependency `mimalloc`.
- `crates/victory-gpu/src/alloc_pick.rs`: NEW (item 1b).
- `crates/victory-gpu/src/copystat.rs`: item 1b.
- `crates/victory-gpu/src/lib.rs`: `mod alloc_pick`.
- `crates/victory-gpu/src/descriptor.rs`: item 1.
- `crates/victory-gpu/src/shader_cache.rs`: the item 1b announce, and item 2's on lines and counts.
- `crates/victory-gpu/src/resource.rs`: 3b.
- `crates/victory-gpu/src/texture.rs`: 3c.
- `crates/victory-gpu/src/pipeline/library.rs` and `crates/victory-gpu/src/pipeline/make.rs`: 3e.
- `crates/victory-shader/src/structure.rs`, `crates/victory-shader/src/emit/mod.rs`,
  `crates/victory-shader/src/emit/lower.rs`, `crates/victory-shader/src/emit/shader.rs`: item 2.
- `crates/victory-formats/src/bcpack.rs`: 3a.

I touched none of the files the other engineer edits (`ledger.rs`, `ledger\told.rs`, `ledger\wide.rs`,
`ledger\check.rs`, `shadow.rs`, `watch.rs`, `host.rs`). Outside the tree, I copied two `.crate` files and two
index-cache entries into `C:\Users\leeri\.cargo\registry` (see 1b).

## To apply at merge
None. No port needed a forbidden file; THIN_BAKE, SAMPLER_ORDER and the Batch/FRESH_OPEN items were not ported.

## Build and test results
All commands ran with `--offline --locked` and `--target-dir E:/crash/victory-scarlett-5080/target/fox`:
- **diag build** (`build --profile diag -p victory --features diagnostics`): `Finished diag profile [optimized +
  debuginfo] target(s) in 1m 36s`. The build has no new warnings: every warning is one that was there before
  (host.rs, book.rs, hangwatch.rs, indirect.rs, pipeline/known.rs).
- **release check** (`check --release -p victory`): `Finished release profile [optimized + debuginfo] target(s) in
  52.55s`. It also has no warnings in the changed code.
- `test -p victory-formats`: `test result: ok. 43 passed; 0 failed; 5 ignored`. That includes the new BC7 test.
- `test -p victory-shader`: `test result: ok. 309 passed; 0 failed; 5 ignored` (447 s).
- `test -p victory-gpu --lib` without features does not compile, and this was already the case before my changes.
  `inplace/demand_fixture.rs` uses `demand_layout`/`demand_conflicts`, which are `#[cfg(feature = "diagnostics")]`.
  That file is identical in the graphics-noback tree.
- **victory-gpu tests with diagnostics** (`--features diagnostics`, filtered to the tests I added or touched): `test
  result: ok. 6 passed; 0 failed` (`normal_placed_folds_padding_and_offset_into_one_shape`,
  `only_mimalloc_names_select_it`, and the existing placed and views tests).
