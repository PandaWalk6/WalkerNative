# Known writes instead of discovered writes: how the layer works today, and a ledger design

This is a read-only code study of `candidate-5080-graphics-noback\source\crates\victory-gpu\src` (paths below are relative to
it unless stated). Nothing was built or run. "Page" means the 64 KiB `watch::PAGE`, "part" means a 4 KiB kernel page,
and "asking" means the journal's sequence number (`watch::ASKED`).

---

## 1. How a buffer refresh decides what to copy

### Call chain (recording, then the submit thread, then the wide workers)

1. **Recording (game threads).** `Shadow::refresh` (shadow.rs:3721) calls `HostList::defer_refresh` (host.rs:7689). That
   pushes `Step::Refresh(shadow, address, len)` once per (copy, address, len) until a title copy intervenes.
2. **Submit thread, `Host::submit` (host.rs:6085).** With `VICTORY_ASK_ONCE` (on by default, watch.rs:854) it gathers one
   span per copy for every copy whose `asked_ahead()` is true (host.rs:6222-6246). Guarded copies are left out when
   `light()` is on (shadow.rs:3661). It then calls `watch::ask_once(&ranges)` (host.rs:6250):
   - `ask_ahead` (watch.rs:645) runs `kernel_written` (GetWriteWatch with reset), merged over gaps of up to 8 MiB.
   - `ask_rest` (watch.rs:880) handles the lone ranges. View memory goes to `guard()` only under `VICTORY_ASK_ONCE_GUARDS`.
   - Everything found is noted in the journal under a single asking number, and `j.kept = true` (watch.rs:936-947).
3. **Title bytes under flights' writes (host.rs:6270-6290).** `stale_under_flights` → `FlightRefreshes::finish`
   (host.rs:3524) → `Shadow::merge_under_writes` (shadow.rs:4358), which calls `watch::writes` per busy range and compares
   title memory with the reference. Failing that, `settle_stale` (host.rs:6042) waits for the flights and calls
   `ask_once` again, up to 3 times.
4. **Steps.** Refreshes collect in the `Batch`. A flush happens on `flush_one` (host.rs:9358, before a `GpuWrite`), on
   `title_written_at` (host.rs:9436, before every title copy) and at the end. `flush_all` (host.rs:9948) does this:
   - drops refreshes that `chunks::known` covers (`VICTORY_CHUNK_FINAL`);
   - drops those `Shadow::nothing_new` says are clean (≤256 refreshes; beyond that it is done on the workers);
   - calls `ask_ahead` again;
   - runs `wide_each(... Batch::update)` (host.rs:10032 → 9400) on the `victory-wide-*` workers.
5. **`Shadow::update` (shadow.rs:4659).** Placed copies return 0. The range is split around `pending` (ranges that
   flights' shaders write), and each gap goes to `update_free` (shadow.rs:4794), which tries these in order:
   - `VICTORY_KNOWN_WRITES=1`: `update_filtered` (shadow.rs:4894). It spares pages, then asks the rest in runs.
   - `VICTORY_REFRESH_STALE=1`: `journal_answer` + `take_stale` (shadow.rs:4816-4826).
   - Otherwise `watch::buffer_writes(span, from, to, covered_since)` (shadow.rs:4844), which leads to `writes_since`
     (watch.rs:1228):
     - pool-table branch (1231-1250);
     - GPU_ONLY rule (1259-1265);
     - `ahead.holds` (1268);
     - `published` bits (1273);
     - `Asking::hold` (1289), then `kernel_written` (1303) or `guard()` (1313);
     - the note under `journal_mut` (1351-1358), then `publish` (1363).
   - It returns `(now, Vec<(page, last asking)>)`. A `None` answer marks the copy `NOT_WATCHED`, and from then on it is
     copied whole every time (4869-4882).
6. **`copy_stale` (shadow.rs:5067).** It walks **every page** of `[from, to)` against `copied[page]` (one u64 per page,
   shadow.rs:117) and `ranged` (shadow.rs:122):
   - A page is stale if `taken == 0 || write > taken` (5095).
   - `copied[page] = now` is set only for pages wholly inside the range (5099-5101).
   - Runs are cut where "taken before" meets "never taken" (5103-5116).
   - `watch::parts_written(&again_at)` (watch.rs:159, read lock) gives each re-taken page a 16-bit mask of parts.
   - `by_parts` (shadow.rs:3180) cuts those runs to 4 KiB parts.
   - `take_all` → `take` (5321).
7. **`take`/`copy`.**
   - For a card copy with `changes_only` (windows from `by_address`, shadow.rs:6823) or `VICTORY_SEND_CHANGED`: each
     page is read into a TLS buffer, `dword_runs` diffs it against the staging bytes (2475), and only changed dwords go to
     `card_changed_runs`.
   - Otherwise, which is the case for the 174 MiB graphics buffer copy: `copy()` (5370) runs `copy_mapped` over the whole
     run and calls `card_changed(run)` whole.
   - `card.dirty` is later taken by `card_before` → `card_dirty` (shadow.rs:732) → `send::take` (send.rs:356). That sends
     runs of 256 B or less as (offset, value) pairs and longer runs as `CopyBufferRegion` or a block shader.

### Granularity

| Stage | Unit | Where |
|---|---|---|
| Kernel answer | 4 KiB part | `kernel_written` folds parts into `(page, u16)`, watch.rs:619-626 |
| Guard answer | whole 64 KiB page (`WHOLE`) | watch.rs:1317 |
| Journal | page + 16 parts (`Journal::parts`); `WHOLE` drops the part map | watch.rs:106-116 |
| Per-copy "taken" state | 64 KiB page (`copied`) plus 2 whole-range stamps (`ranged`) | shadow.rs:117-122 |
| CPU copy | 4 KiB parts for pages taken before; the **whole page** for pages never taken or partly in the range | 5095-5110 |
| Upload to the card | dword runs when diffing; else the 4 KiB-part run | |

### Where exact byte ranges are lost

1. **The journal can't hold bytes.** `Journal::note(page, parts: u16, now)` (watch.rs:75) is the only entry point.
   - `wrote()` (watch.rs:1103), `note_known()` (1373), `ask_once_guarded` and the guards note `WHOLE`.
   - `landed_beside` notes 4 KiB parts (2424-2434).
   - `wrote()` notes nothing at all unless the submission's asking stands (`!j.kept` returns at 1107). It relies on the
     kernel or guards seeing our own write later, which is false for an exempt range.
2. **The pool table rounds exact allocator byte ranges up to 4 KiB parts** (pooltable.rs:360-372) before `j.note`.
3. **A copy's state is one stamp per 64 KiB page** (`copied`). No copy can say "bytes x..y of this page are current".
   So even a byte-exact journal entry could not produce a byte-exact copy.
4. **`by_parts` is a no-op when every mask is `WHOLE`** (shadow.rs:3182). Any guard or `note_known` source therefore
   means whole 64 KiB re-copies.
5. **`copy()` is the default for big carded copies,** so a 256 B constant block costs a 4 KiB read, a 4 KiB staging write
   and a 4 KiB upload: 16× amplification. Under `GRAPHICS_NO_BACK` the shaders' skinning output stays on the card
   (shadow.rs:3836-3848). A 4 KiB part copied for a CPU constant therefore also overwrites card-side bytes in that part
   with title bytes. Exact ranges would close that hazard, which `pool-allocator-re.md` lists as "unknown".

### Why `VICTORY_POOL_TABLE` cost 2.75 ms (read from code)

The over-reporting is structural, and these four causes compound each other.

- **It runs on every asking.** The branch in `writes_since` (watch.rs:1231-1250) comes before the `ahead` check and the
  `published` check. Every refresh range touching the pool, from any copy and any thread, therefore runs
  `pooltable::written_blocks` (pooltable.rs:280). That call:
  - takes the `TRACK` mutex;
  - walks all `count` page records with volatile reads (337-359), plus every allocator;
  - builds a BTreeMap;
  - takes `JOURNAL` for writing while still holding `TRACK` (watch.rs:1241-1246).

  This serializes the wide workers on two locks per refresh.
- **It re-tells ranges under new numbers.** `recent` ranges are re-told until they are 1 ms old *and* have been told
  twice (pooltable.rs:328-332). Each re-tell comes under a fresh `next_asking()`. Every copy that took those pages under
  the older number sees `write > taken` and copies them again. Nested or overlapping copies over the heap leapfrog each
  other's numbers.

  The re-tell exists because the asking can land between the allocator's cursor move and the `memcpy` (pooltable.rs:249).
  That race is inherent in reading allocator state at arbitrary times. It disappears with a post-write hook or a
  list-close event.
- **The pool never gets the bits fast path.** `guard()` drops pool blocks (watch.rs:2550-2554), so they are never
  `PROTECTED` or `PUBLISHED`. `published()` therefore fails for any range touching the pool. `copy_freshness`
  (watch.rs:1426) then returns `(false, false)`, and `nothing_new` (shadow.rs:4705) is false for every refresh of the
  guarded graphics copy that touches the pool. Each of those refreshes takes the full `update` → `writes_since` →
  `copy_stale` walk.
- **Kernel askings may be wasted.** The pool is view memory (XMemMapPhysicalPages), and `ask_ahead`/`ask_rest` do not
  filter it out, so the kernel refuses and `ask_run` halves. This only applies when the pool lies in a copy whose
  `asked_ahead()` is true; the graphics copy is GUARDED, so it is excluded.

---

## 2. What `knownwrites.rs` and `pagekinds.rs` GPU_ONLY already do

### `knownwrites` (`VICTORY_KNOWN_WRITES` = off, `verify`, or `1`)

**What it is.** A lock-free per-page dirty ledger used as a **filter in front of** the old tracking, never instead of it
(header, knownwrites.rs:1-41).

**Table.** A two-level table of 1 GiB `Chunk`s (136-148). Per 64 KiB page it holds:
- `stamp`: the highest asking at a mark, set with `fetch_max`;
- `frame` and `src`;
- `state`: first seen, DEMOTED, MULTI, LOCKBUF, last look;
- demotion counters;
- `inflight`.

**API.**

| Function | What it does | Locking |
|---|---|---|
| `note(src, at, len)` (238) | stamps the page with `watch::asking_now()` | lock-free (a mutex queue for `SRC_MAPPED` only) |
| `landing` / `landed` (263/276) | counts landings in flight | |
| `locked` / `unlocked` (373/410) | engine lock windows, hooked in victory-hle/lockhook.rs | `Windows` mutex |
| `spared(&[(page, taken)], from, to) -> Vec<bool>` (984) | which pages may be spared | |
| `gate` (880), `verify` (611), `safety_due`, `stale` | gating and checks | |
| `filter_on`, `on`, `mode`, `gap` | switches | |

The consumer is `Shadow::update_filtered` (shadow.rs:4894): spared pages are neither asked about nor copied; the rest are
asked in runs.

**Invariants.**
- A page is spared only if **all** of these hold:
  - it was taken whole (`taken != 0`);
  - it is not in the graphics heap or arena C (`P_HEAP`, 1008-1010) and not in the streaming regions;
  - it is not MULTI, LOCKBUF or DEMOTED;
  - it is past probation (120 frames);
  - `stamp < taken`, with no landing in flight, no recent mapping change and no open write window.
- A mark costs an ask, never stale data.
- Misses are found by the old tracking still running (verify, probation, demotion), which is why the filter cannot stand
  on a range with no tracking at all.

**Fit for an exact ledger: poor.**
- It is 64 KiB-granular.
- A mark sends the page *back to* write-watch and guards, which is the very thing we want to remove.
- It explicitly excludes arena C, which is the pool (lockhook.rs `SEG_C` = 0x1475df140 = the pool's segment).
- What is worth reusing is its pattern: a lazily allocated lock-free `AtomicPtr<Chunk>` table with `fetch_max`.

### `pagekinds` GPU_ONLY (`VICTORY_GPU_ONLY` = `1` or `verify`)

**API.**
- `exempt(start, end)` / `verdict` (372/494): every page is GPU-only in the title's table (runtime callback
  `set_gpu_only`), not shown at another real view, and not `KEPT`.
- `exempt_asked` (536): called from `writes_since` (watch.rs:1259-1263). Blocks enter `UNTRACKED` noted `WHOLE` once via
  `watch::note_known`. After that, `writes_since` answers `Ok((next_asking(), journal))` with no kernel, no guard and no
  `Asking`.
- `returned` (563): blocks leaving the rule are noted whole once.
- `known(kind, at, len)` (592): events (ours, mapped, a new level, stale) are turned into `note_known(blocks)` for
  `UNTRACKED` blocks. Callers are `watch::writing`, `KernelWrite::drop` and `title_memory_written`.

**Invariants.**
- The title's CPU never writes these pages (F24). This is checked by `write_fault` (must be 0) and by `verify`.
- Every change is one of our events, noted whole and after the bytes are in.

**Fit.** The *shape* is exactly what we need: an exemption predicate that `writes_since` consults before any lock, plus
an event entry point.

**Do not reuse its mechanism.**
- `note_known` takes `journal_mut` (an RwLock write lock that the refresh readers on the wide workers contend for). It
  also calls `next_asking`, `bump_block` and `stalelog::append` (another write lock).
- It notes `WHOLE` 64 KiB pages, so every event makes every copy re-take the whole page.
- From game threads, thousands of times a frame, that would be slower than the pool table.
- The pool is not GPU-only (it is CPU-written write-combined memory), so `verdict` returns `NotGpuOnly`.

### Other existing "the game tells us" paths

- **`chunks.rs` `VICTORY_CHUNK_FINAL`.** Pool pages are the arena-C "chunks" (same globals 0x1475df1c8/1cc). The
  list-close hand-over at 0x1424749d0, hooked in victory-hle/chunkmeter.rs, marks chunks final. `chunks::known`
  (chunks.rs:204) drops refreshes of chunks already taken since their retirement (host.rs:9383/9719/9975). Its
  granularity is the chunk, and it is per copy behind a mutex.
- **`titlewrite.rs`.** The title's `memcpy`/`memmove`/`memset` imports are already ours under `VICTORY_COPY_BESIDE`
  (`import`, titlewrite.rs:95; `copied`, 138). That is a ready-made exact `(to, n)` producer for the ~40 % of pool
  writes that `pool-allocator-re.md` attributes to VCRUNTIME memcpy/memset.

---

## 3. The cheapest correct exemption and injection

### (a) Exempt a range from guards and write-watch for good

Use a fixed `static EXEMPT: [(AtomicUsize, AtomicUsize); 4]`, set once with a Release store when the pool is found
(`pooltable::pool()`, or a hook on `pool_init`), and test it with Relaxed loads. Gate it at:

1. **`writes_since`, top (watch.rs:1231).** For the exempt part of the range, answer from the ledger with no
   `TRACK`/`JOURNAL` write and no `Asking`. Keep the recursion for the non-exempt ends that the pool branch already has.
2. **`guard()` (watch.rs:2550).** Keep the existing filter, keyed on `EXEMPT`.
3. **`protect_alias` (2707).** Refuse exempt blocks.
4. **`ask_ahead` filter (650), `ask_rest` loop (894), `ask_once_guarded` (965), and the span gathering in
   host.rs:6236-6246.** Clip exempt ranges out, so the kernel is never asked about view memory it refuses.
5. **`Shadow::update_free` and `Shadow::nothing_new`.** Split the range into exempt and non-exempt sub-ranges; see (b).
   This is what restores the fast "clean" answer the pool table lost.
6. **At registration,** call `watch::writing(start, len)` once. It opens any block already guarded through `open` →
   `unguard`, so no stale guard remains. Every copy then takes its exempt sub-range whole once.

`buffer_writes` must keep returning `Some` for exempt ranges, or the copy flips to `NOT_WATCHED` and is copied whole.

### (b) Inject "bytes [a, b) were written"

Do not go through the journal. Pages, parts and the stamp per page cannot express bytes, and every path into it takes
`JOURNAL` for writing.

**Producer: wait-free, any game thread.**
- Each thread gets a TLS ring that is registered once (a mutex only at a thread's first call) and leaked as `'static`.
- A push is two plain stores plus `head.store(h + 1, Release)`. Push only **after** the bytes are written (the same rule
  `landed_beside` documents at watch.rs:2391-2395).
- If the ring is full, fall back to a lock-free 4 KiB bitmap (`watch::Bits`-style `fetch_or`). That is coarser but never
  wrong.

**What the hook must not touch.** `journal()`/`journal_mut()`, `guards()`, `ASKING`, the knownwrites `ALIASES` or
`Windows`, the `pagekinds` mutexes, `tracing`, or allocation after the ring exists. Wrap the call in `catch_unwind`, as
lockhook.rs:94 does. Install with `victory_loader::callhook::{hook_entry, after_stub}`, the same mechanism lockhook.rs and
chunkmeter.rs use.

**Drain: the submit thread, once per submission at host.rs:6249, before any refresh.**
- `Acquire`-load each ring's head, copy the entries out, then store the tail.
- Sort and merge the entries, then publish them as an immutable segment `Arc<[(usize, usize)]>`, sorted by address, under
  `SEQ += 1`.
- Publishing is a Release store into an append-only `AtomicPtr` slot array.
- There is one writer, and readers are lock-free.
- `settle_stale` drains again before its re-ask.
- Writes that land after the drain go to the next submission. These are the same semantics as `ASK_ONCE` (watch.rs:848-853).

**Consumer: every Shadow covering the bytes, on the workers.**
- Add a per-copy `ledger: Mutex<(seen_seq, pending: Vec<(usize, usize)>)>`. It is uncontended, because one refresh entry
  per copy is in flight at a time.
- In `update_free`, for each exempt sub-range:
  - pull the segments since `seen` that intersect the copy's span into `pending`;
  - set `seen`;
  - take `pending ∩ [from, to)` outside `pending`-shader ranges;
  - for each such run: `copy_mapped(data + off, run)`, then `changed()`, then `card_changed_runs()` with the exact run.
- Runs outside the refreshed range stay pending.
- If a copy's `seen` is older than the oldest segment kept, it takes its exempt span whole, as `stalelog` does
  (watch.rs:367-373).
- `nothing_new`: for the exempt part, the answer is clean if `seen == SEQ` and nothing is pending in range.

Our own writers into exempt memory must push too: `watch::wrote` (place.rs:96), `copy_mapped` (host.rs:10151),
`watch::writing`, `title_memory_written`, `landing`/`landed_beside`, and mapping changes (whole range). All of them already
pass through `pagekinds::ours` and `lockmeter::note`, so one push at that chokepoint covers them.

---

## 4. Paths that upload title bytes directly

| Path | What it does | Bypasses the Shadow? |
|---|---|---|
| `defer_constants` / `defer_fill` / `fill_scratch` (host.rs:7645-7672) → `Batch::fill` (9828) | Descriptor-table CBVs: exact `(src, len)` title bytes copied into the list's upload scratch at submission. With `card_steps` stage > 1, fills that `taken` names are done on the card *from the copy* | Yes on the CPU path. No when the card takes the fill |
| `graphics_direct_constants` (`VICTORY_GRAPHICS_DIRECT_CBV`, diagnostics only, place.rs:230) | For read-only pipelines (draw.rs:2576), a CBV inside the 174 MiB buffer binds `shadow.gpu(address)` directly. `prepare_direct_graphics_constant` (place.rs:240) checks alignment and size, then **calls `shadow.refresh()`** | No: it removes the fill copy and relies on the Shadow refresh |
| `make_graphics_constants_visible` (place.rs:280) | A global barrier once per writer generation, so declared GPU writes are ordered before the reads | GPU ordering only |
| `graphics_constant_order` (host.rs:7094) | A watermark (steps, graphics writes) for that ordering | GPU ordering only |
| `ordered_graphics_constant` (place.rs:317) | Snapshots a constant *from the card copy* at its list position; also calls `refresh()` | No |
| `VICTORY_COPIES_IN_PLACE` (place.rs:1-36, `place_copy` 430, `Placed::prepare` 81) | The title's buffer copies are done on the card at their place in the list; the source is fresh upload memory filled at submission. The CPU destination is told only through `watch::wrote` (WHOLE pages, and only if `kept`) | The copy itself yes; the destination goes back to coarse tracking |
| `upload.rs` | Our own `allocate_upload` arenas: write-watched, registered as Shadows | No |
| `send.rs` (`VICTORY_SEND_OWN`) | Moves `card.dirty` runs from staging into the submission's own upload memory: pairs for runs of 256 B or less, block shader or copy for the rest | It is the last stage after the refresh |

**Can a (ptr, len) hook feed these, so constants never touch the shadow or journal?**

Yes, and the right join point is `card.dirty`, not a new binding path.
- For a pushed range in the graphics copy, write `title → staging` for exactly those bytes and call
  `card_changed_runs([(off, off + len)])`. `send::take` and the scatter pass then move exactly those bytes. Constant
  blocks of 256 B or less already go as pairs.
- The Shadow refresh of that range becomes a no-op (`nothing_new` is true from the ledger).
- The staging must stay current, because landing, merging and `take_landed` read it as the reference.
- Fills for descriptor CBVs already copy exact bytes, so nothing changes there.
- `DIRECT_CBV` then gets cheaper for free, because its `refresh()` costs nothing.
- The endgame is `inplace::graphics_section_bind` (shadow.rs:6480-6527), the pool placed where the card reads it, with
  no copy at all.

---

## 5. Discovery work on the submit thread that exact writes would delete

For the exempt range, and for any range whose writers are all hooked:

1. **"Gathering what to ask about" and "asking the write watch"** (host.rs:6222-6250): `ask_once` → `ask_ahead`, `ask_run`
   and `kernel_written` (GetWriteWatch with reset, 30-70 µs a call, watch.rs:631-634); `ask_rest`; notes under
   `journal_mut`; `publish`.
2. **`ask_once_guarded`** (host.rs:6266) → `guard()`. This walks the `Blocks` bitsets, asks `VirtualQuery` and
   `NtQueryVirtualMemory` for holes (`uncommitted_end`, `is_view`, `placeholder`), and re-arms with `VirtualProtect`
   (`protect`, `cover`, `protect_alias`) under the `GUARDS` mutex that the title's faults also take.
3. **"Title bytes under flights' writes"** (host.rs:6270-6290): `FlightRefreshes::finish` → `merge_under_writes` calls
   `watch::writes`, then `stale_pages_in`, then compares title memory with the reference. The fallback is `settle_stale`:
   `relay_wait` and a re-ask, up to 3 times. With exact ranges, the title-changed bytes are known without the compare.
4. **Known-clean looks** in `flush_all` and `refresh_front` (host.rs:9725, 9984, 10034):
   - `Shadow::nothing_new` → `copy_freshness`, which reads the `PUBLISHED`/`BESIDE` bits, takes the `JOURNAL` read lock
     and walks a BTreeMap range per refresh (profile: `copy_freshness` closure, `btree::Range` frames);
   - `CleanStamp`;
   - `chunks::known`, which takes two mutexes.
5. **Refreshes that copy nothing.** `ask_ahead` and `ask_ahead_done` run again per flush (filter and sort, then
   `journal_mut`). Then `update` → `writes_since` → `copy_stale`, which iterates **every page** of the range densely
   (5086-5118), plus `parts_written` and `by_parts`, before returning 0. `copystep::flushed(kind)` counts these.
6. **Over-copy and compare.** `take` reads 4 KiB parts and diffs `dword_runs` against staging (changes_only), or
   `copy()` copies and sends up the whole part. The card side then rehashes every piece sent up for copies with
   `before` hashes (`card_before`, host.rs:4900-4950). The graphics copy has no `before` under `NO_BACK`, so for it the
   cost is the upload volume.
7. **Diagnostics-only compares** that become unnecessary: `refresh_check`, `knownwrites::verify`/safety compares,
   `lockmeter` compares, `stalecheck`.

Outside buffers, the same principle could later remove these, but they are not covered here:
- texture refresh hashing (`texture::digest`, about 4.9 ms on the frame chain in timeline t.200);
- the descriptor-heap `Tracked::take` (descriptor.rs:345, via `watch::writes`); `titlewrite::put` already copies
  descriptors on the title's behalf.

---

## Proposed design: a known-writes ledger (`VICTORY_LEDGER=1|verify`)

**Data.** New module `ledger.rs`:

```text
EXEMPT : [(AtomicUsize start, AtomicUsize end); 4]   set once, Release; read Relaxed
Ring   : { buf: [Cell<(u64 at, u32 len)>; 8192], head: AtomicU32 (producer), tail: AtomicU32 (drain) }
         one per thread, leaked 'static; RINGS: Mutex<Vec<&'static Ring>> (touched only at a thread's first push)
SPILL  : watch::Bits over 4 KiB parts (lock-free fetch_or) when a ring is full
SEGS   : [AtomicPtr<Segment>; 1024] + SEQ: AtomicU64; Segment { seq, runs: Box<[(usize, usize)]> sorted, merged }
Shadow : + ledger: Mutex<View { seen: u64, pending: Vec<(usize, usize)>, whole_once: bool }>
```

**Producer API (game threads, wait-free, no allocation, no locks after the first call).**

```text
ledger::exempt(start, len)  -- once, from pool discovery; then watch::writing(start, len) to drop old guards
ledger::wrote(at, len)      -- if !in_exempt(at, len) return; push after the bytes are in;
                               full ring -> SPILL.set(parts)
ledger::ours(at, len)       -- the layer's own writes, from the pagekinds::ours / lockmeter::note chokepoint
                               and copy_mapped (host.rs:10151)
```

Hooks to install with `callhook` (all checked by prologue, all wrapped in `catch_unwind`): the `alloc + memcpy` helper
0x144d9f500 (after-stub: dst, len); the `titlewrite::copied`/`set` imports when the destination is exempt; `take_page`
0x144e9b480 (the 0x18-byte trailer); the fence/owner record writer 0x140188430. Backstop: the list-close hand-over
0x1424749d0 pushes each known allocator's `[cursor_now, cursor_at_last_close)` (`pooltable::SEEN_ALLOCS`), which catches
unhooked writers that finish before the close.

**Consumer.**
1. `ledger::drain()` on the submit thread at host.rs:6249, and again in `settle_stale`. It takes the rings and `SPILL`,
   sorts and merges, publishes `Segment(SEQ + 1)`, and returns `SEQ`. No `JOURNAL`, `GUARDS` or `ASKING`.
2. `Shadow::update_free(from, to)` splits the range by `EXEMPT`; the non-exempt parts go the usual way. For an exempt
   part, `update_exact(a, b)`:
   - `View.whole_once`: `copy(a, b)` once, and set `seen` to the current `SEQ` *before* reading;
   - otherwise pull the segments with seq greater than `seen` that intersect the span (binary search) into `pending`, then
     set `seen`;
   - for each run in `pending ∩ [a, b)` minus `self.pending` shader ranges: `copy_mapped` the exact bytes into staging,
     then `changed()`, then `card_changed_runs([run])`. Remove those runs from `pending`.
   - Mark the pages in `copied`/`ranged` so the non-exempt bookkeeping stays coherent.
3. `Shadow::nothing_new`: for the exempt part, clean if `seen == SEQ` and `pending ∩ range` is empty (no lock but the
   per-copy mutex). The non-exempt part goes through `copy_freshness`.
4. `stale_under_writes` and `merge_under_writes`: for exempt ranges, `pending ∩ busy` replaces `watch::writes` plus the
   compare.
5. `watch::writes_since`: exempt part answers `Ok((asking_now(), []))` with no notes, for other callers
   (`Tracked::take`, `ask_early`).

**Delete or bypass when on.**
- The `pooltable::written_blocks` branch (watch.rs:1231-1250), with `TRACK`, `recent` and the allocator stubs. Keep
  `slots()` and `pool()` for finding the range, and the meter.
- Exempt ranges from `ask_ahead`, `ask_rest`, `ask_once_guarded` and the host.rs:6236 spans.
- Guards over exempt blocks: keep the `guard()` filter and add one in `protect_alias`.
- `knownwrites` and GPU_ONLY need no change. The heap is already excluded, and the pool is not GPU-only.

**`VICTORY_LEDGER=verify`.** Keep the pool guarded and asked as today. Every 4 KiB part that the guards or kernel find
written with no ledger run since the copy's take counts as a **MISS** (must be 0), named by writer RIP from the fault
handler. Promote to `=1` only with zero misses across scenes. Measure ledger bytes per frame against today's 4 KiB-part
volume over the pool, and submit-thread ms in "asking the write watch", "a copy's refresh" and "title bytes under
flights' writes".
