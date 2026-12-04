# Round 24: the submit thread's refreshes (from `copy-cost-anatomy.md`, section 6)

Source tree: `candidate-5080-graphics-noback\source\crates\victory-gpu\src` (paths below are relative to it).
Backups of round 23's state: `*.bak-r23` beside `shadow.rs`, `watch.rs`, `host.rs`, `lib.rs`, `ledger.rs`,
`ledger\told.rs` (unchanged), `queue\behind.rs` (test-only fix, below). New file: `round24.rs`. To revert: copy each
`.bak-r23` back and delete `round24.rs`.

**Status: built, both builds pass, NOT run.** Unit tests: `round24::` 7 of 7 pass; the existing `shadow::` (45) and
`watch::` (50) tests pass with the changes. No machine code or title patch changed.

| # | switch | built | default |
|---|---|---|---|
| 1 | `VICTORY_CLEAN_COUNT=1\|verify` (+ `VICTORY_CLEAN_COUNT_WINDOWS=1`) | yes | off |
| 2 | `VICTORY_REFRESH_TAIL=1` (+ `VICTORY_REFRESH_TAIL_MB=<n>`) | parts a (cut, LPT order) and b (work-stealing wait); not the overlap of card sends | off |
| 3 | `VICTORY_GUARD_FREE_VIEWS` | **not built**: analysis below (change 1 already removes the askings it could remove) | — |
| 4 | `VICTORY_CARD_DIRECT` | **not built**: the lifetime guarantee does not exist in the code (below) | — |
| 5 | `VICTORY_TELL_SEND_EXACT` | **not built** (below) | — |

Both A/B-able by name: `VICTORY_AB=<s>,VICTORY_CLEAN_COUNT,VICTORY_REFRESH_TAIL` (diagnostics builds; in an "on" phase a
switch takes its own value, or 1 if unset). With every switch unset nothing changes: each path tests its mode first and
goes the round-23 way (`update_tracked` → `update_tracked_old(.., 0)`, `wide`'s old wait, `refresh_front`'s old order).

## 1. `VICTORY_CLEAN_COUNT=1|verify`: an O(1) "nothing new" (anatomy change 3, B1)

**What the code did.** `Shadow::nothing_new` (shadow.rs:4921) answered clean only through `watch::copy_freshness`: the
range's blocks published (guarded, read-only since noted) or asked ahead by this submission, then the copy's page
notes locked and the journal's notes over the range walked (~1 µs, 4,999 a frame port OFF). With the port ON,
journal-fed memory (wc, own, the told views) is neither published nor asked ahead (`ledger::outside` cuts it out of
the askings), so `copy_freshness` always said "not known" and **every** such refresh went to `update_tracked`:
`buffer_writes` (answered from the journal through `ledger::untracked`) plus a full `copy_stale` page walk that took
nothing: 5,074 walks a frame, ~4,400 of them clean (anatomy section 3).

**What it does now.**
- `round24.rs`: every host copy the refreshes look at gets a `Cell` (made at its first eligible look, put in an index of
  4 MiB buckets of title address space **before** the look's number is read): per 4 MiB chunk of the copy's span, the
  number of the last bump that met it, and two proofs `(from, to, n, epoch)` (the last, and the longest standing; a
  new proof that meets or touches a standing one is joined to it at the older number).
- **Bumps** (one global sequence; `fetch_max` into the chunks met):
  - `watch::bump_block` (watch.rs:368) calls `round24::bump_block` first. That function is already called for every
    journal note (`Journal::note`, under the journal's write lock, before the note is inserted), every guard bit
    cleared (`PUBLISHED.clear`: faults, unmaps, frees, changes) and every write beside a guard (`BESIDE.set`). So with
    the port on, the drains' tells of the fed classes (`note_told`), the wc readers' askings in `ask_once`, the nets'
    repairs, and with the port off every kernel and guard asking's finds, all bump the copies over the pages they note.
    A told run maps to its copies through the index (bucket lookup, no table walk).
  - `round24::bump_range` from `watch::title_memory_remapped`, `_unmapping`, `_freed` (whole allocation if no length),
    `_splitting`, `_written`, `watch::writing` (our writes), `KernelWrite::drop` (kernel writes): "a remap" fails closed.
  - The copy's own events, `Cell::bump_all` (every chunk): `gpu_writes` and `writing` (shader writes declared),
    `copy_back_with`, `copy_back_done`, `note_landing`, `land_back` (landings), `merge_under_writes`, `relay_merge`,
    `card_merge`, `card_merge_relay`, `placed_copy` (merges), `card_unknown_mark` (round 20b's marks).
  - Bumps happen whenever the switch is configured (set, or named in `VICTORY_AB`), in every phase, so a proof made
    before an off phase still sees what was noted in it. A change of the counter's own mode bumps its epoch.
- **The answer** (`Shadow::cc_look`, shadow.rs:5053), asked in `nothing_new` (after the round-23 split of exempt parts
  and the `watched` test, and only with no shader write pending over the range) and again at the top of
  `update_tracked` (shadow.rs:5413) before any ask or walk:
  1. eligible (`cc_ineligible`, shadow.rs:5017): not in place, not a view of another copy, not mapped, not a window
     (unless `VICTORY_CLEAN_COUNT_WINDOWS=1` for plain windows), watched or guarded (not the first look, not a whole
     copy), `VICTORY_LIGHT_REFRESH` on, `VICTORY_KNOWN_WRITES` filter and `VICTORY_REFRESH_STALE` off, and **no exempt
     part** (`ledger::split` is None: the pool's and D/E's views keep answering their own memory);
  2. `watch::journal_answers` (watch.rs:1644): would `writes_since` answer the range from the journal with nothing
     asked? Journal-fed parts (port on, `ledger::fed_rest`, ledger.rs:532) yes; every other part must be published or
     held by this submission's asking ahead. Otherwise the old path asks (fail closed);
  3. a proof holding the range, with the same epoch (`EPOCH` and `ledger::round24_key()`, ledger.rs:549: the ledger's
     mode, D/E exempt or not, its epoch), and no chunk of the range bumped past the proof's number.
  All three: clean (mode `1`: `nothing_new` returns true / `update_tracked` returns 0).
- **Proofs** are made (a) by `nothing_new` when the old look found the range clean, with the number read before that
  look; (b) by `update_tracked_old` after `copy_stale` took everything stale in the range, with the number read before
  `buffer_writes` (if that asking noted anything, its bumps are newer and no proof is made: counted "refused").
- **Why it is the old decision:** `copy_stale` takes a page iff it was never taken or a journal note is newer than its
  take (the copy's stamps only grow). After a proof, a page can only become takeable by a journal note over it, which
  bumps first-under-the-same-lock; the discovery precondition (fed / published / asked) is evaluated at answer time
  exactly as `writes_since` evaluates it. A look racing a note is linearised before it, as the old look is.
- **Fail closed:** GPU-written ranges (any declaration bumps; pending ranges never answered), landings, windows and
  mapped copies, in-place copies and views of other copies, memory without a watch, the first look, a remap/unmap/
  free, a ledger epoch change (an overflow of its rings, views beginning anew), a ledger or counter mode change (A/B),
  exempt memory, GPU-only and known-writes modes: all go the old way.

**Meter** (every 5 s): `round24 clean count (VICTORY_CLEAN_COUNT=<m>), per frame over N frames: looks L (port on at P),
answered clean C (port on Cp; in the refresh before its walk R; by what the old path would answer from: journal-fed F,
published B, asked this submission A), proof moved M, no proof X, not answerable by the journal alone J; not eligible:
windows/mapped, in place or a view of another copy, exempt part, other modes, not watched; proofs made by a clean look,
after a walk, refused; bumps: journal/guard bits (cells met), remaps, shader writes, landings/copy-backs, card unknown,
merges; cells K; verify: agreed V, old path took equal bytes E (KiB), MUST BE 0: took bytes that DIFFERED D (KiB), since
the start S; samples: ...`. "Looks" counts a dirty refresh twice (nothing_new, then update_tracked); "answered clean"
counts each refresh once (in verify a refresh the old path then refreshed may count twice).
**On lines:** `ROUND 24 SWITCH ON: VICTORY_CLEAN_COUNT=verify ...` and `round24 clean count (VICTORY_CLEAN_COUNT,
round 24): on; ...`.

**Verify** (`=verify`): the old path decides everything (picture = round 23). Where the counter would have said clean
the refresh is run the old way under a thread flag; `copy_stale` then compares every run it is about to take with the
CPU side first (`cc_claimed_runs`, shadow.rs:5093): all bytes equal → "took equal bytes" (harmless: edge pages a later
`ranged` no longer covers, re-takes); any byte different → **"took bytes that DIFFERED"**, warned (`round24 clean count
(verify): the counter called a range clean and the old path took bytes that DIFFERED`, first 16 then powers of two)
and sampled (copy, range, bytes, first address). **The gate: DIFFERED 0** over the scene, port off and port on.
A title thread writing between the answer and the compare reads as DIFFERED too (a race, not a miss: the old path has
the same race); a steady count is a miss.

**Expected (submit thread, ms a frame):** port OFF: most of the 4,999 clean looks become O(1) (bits, plus one journal
read lock for asked-ahead memory; `VICTORY_AHEAD_SEARCH=1` makes that halving); the 713 walks that take bytes stay.
**−0.8..−1.5** (anatomy: −1.5). Port ON: ~4,400 clean walks a
frame become O(1) (fed memory: no journal lock at all): **−1.5..−3** (anatomy −3..−4; the hold's re-tells of the pool
and D/E are not touched, see 5).
**Picture risk:** a missed bump is a stale buffer. Bump sources were traced to every journal note and guard-bit change
(the only places the old decision's inputs change), plus remaps and the copy's own events. What I could not prove from
the code: writes the old path itself discovers without a note (none found). Gate with `verify` before any `1` run.
**Cost risk:** a bump per noted 64 KiB page takes the index's read lock and a hash lookup inside the journal's write
lock (an asking that finds 2,700 pages pays ~0.2-0.3 ms there); "cells met" says how many cells it reaches.

## 2. `VICTORY_REFRESH_TAIL=1`: do not wait for the refresh tail (anatomy change 1)

**What the code did.** `Batch::refresh_front` handed the front's refreshes to `wide_each` in the order the steps named
them (textures first); each copy's refresh (ask, walk, take) is one item; the submit thread ran items, then queued
jobs until the queue was empty, then slept on a condition variable until the last item (on a worker) finished: the
174 MiB buffer's 755 µs refresh, started late, was that tail (5.0 ms a frame waiting, workers 88 % idle).
**What it does now** (host.rs:10410, shadow.rs:1887):
- (a) the front's refreshes sorted longest first (LPT: the long ones start at once, the short ones fill around them);
  with `VICTORY_REFRESH_TAIL_MB=<n>` (default 0: not cut; ≥4) a refresh longer than n MiB is cut into pieces on 64 KiB
  lines (`round24::pieces`), each its own item (`update` per piece: asked and walked piece by piece; the same bytes);
- (b) the submit thread, while items of its front run elsewhere, runs whatever is queued (the long refreshes' takes are
  cut into 256 KiB parts by `take_all`, which were waiting for a free worker while it slept), spinning briefly and then
  yielding when nothing is queued, instead of the condition-variable sleep (`steal_until`). Only for `refresh_front`'s
  `wide_each` and the `wide` calls nested in the items it runs (thread flag `round24::stealing`).
- Not built: (c) overlapping `card_before` and the own lists' calls with unfinished refreshes. It needs a per-copy
  "refreshed" flag checked before each copy's send and a split of `Host::submit`'s order (card sends must stay ahead of
  the lists that read them on the queue); not safe to do blind in this round.
**Meter:** `round24 refresh tail (VICTORY_REFRESH_TAIL=<m>), per frame ...: fronts, refreshes cut into pieces
(VICTORY_REFRESH_TAIL_MB=n), queued jobs run by the waiting thread, waits for others' last jobs W in T ms`. No verify:
the same refreshes run (order and cut only); the ordering guarantee is unchanged (`wide_each` still returns only when
every item is done, before `card_before` and the lists).
**Expected:** −1..−2.5 ms submit (a + b) of the 5.0 ms tail. **Pieces:** uncertain. Pieces of one copy serialize on its
`copied` lock for walk + take (copy_stale holds it through `take_all`), so cutting parallelizes only their askings and
may lengthen the copy's total; a pieced copy's `ranged` no longer holds the whole hull (its two partial end pages are
taken again next time). A/B `_MB=16` against unset.
**Risk:** low (a); (b) burns the submit thread's core while it waits (it would otherwise sleep), and may start another
caller's long job just before its own last one ends (the round-23 loop already did that before sleeping).

## 3. `VICTORY_GUARD_FREE_VIEWS` (not built): what remains, and why

- Port ON with `VICTORY_TOLD_VIEWS=1`: the told views are journal-fed. A guarded refresh over them never reaches
  `watch::guard`: `writes_since` → `ledger::untracked` (`told::fed_meeting`) answers from the journal; an unguarded
  question is refused (`views_told_meets`); `guard()` drops told-view blocks from what it would protect
  (`written.retain(.. !views_told_block ..)`, watch.rs ~2825). With change 1 these refreshes are not even asked. The
  anatomy's 3 guard askings a frame left with the port on are of guarded memory outside the fed classes (not told
  views): they are real discovery, not removable without a tell.
- Port OFF: change 1 removes the askings over published ranges (already lock-free; they were not the 163 µs ones). The
  expensive askings are those that find written blocks and re-protect them (VirtualProtect per run): needed on the old
  path. **The guards' lock is not sharded:** `Guards`' sets (protected, clean, absent, held, foreign, aliased,
  changing, kernel) are cross-referenced across views of the same physical page (`cover`, `protect_alias`,
  `unguard`, `views_mapped`), and the fault handler's order ("clear the bit, then the protection") relies on one lock
  for all views; an address shard would split aliases of one page across locks. The asking already drops the lock
  between protect runs so title faults get in.

## 4. `VICTORY_CARD_DIRECT` (not built): the missing guarantee

`card_before` → `copy_all` memcpy's changed runs from the CPU side (`Card::staging`, mapped at `Shadow::data`) into a
send buffer (`host\send.rs` `Own`, fence-held), then `CopyBufferRegion` send → card. Going straight from the staging
resource needs: **no write to those CPU-side bytes until the GPU has executed the copy**. Writers of the CPU side are
every refresh of the copy (`take`, `copy`, `compare_in`, `take_landed`) on the submit thread and the wide workers,
which for the next submission start while this one's copy may still be queued (submissions are prepared ahead of the
GPU). Nothing in the code holds that: there is no per-range "read by send N until fence F" record, and the refreshes
do not wait on the copy queue's fence. Building it means a fence-stamped range list per card copy and a wait (or a
double-buffered CPU side) in every writer: medium-high risk, not blind. Estimated −1.5..−2.5 ms if done.

## 5. `VICTORY_TELL_SEND_EXACT` (not built)

`compare_in` reads every told run (it must: those bytes go into the CPU side) and compares by 64-byte line; ~80 % of
the 42.5 MB a frame are the hold's re-publications (`VICTORY_LEDGER_HOLD`, 6 drains), which must stay compared (they
re-send bytes the GPU may have changed since: round 20b). Skipping the compare for fresh tells (`ledger::fresh_at` of
the current drain) saves only the compare of ~20 % (~0.6 ms submit of `compare_in`'s 3.0) and sends fresh-but-equal
lines; the real lever is not re-reading held runs, which needs the fill-completion knowledge the hold stands in for.

## Runs for the lead (diag build; prison save, shipping set; never with the game of another run open)

Shipping set `S` = `VICTORY_ALLOC=mimalloc;VICTORY_PLACED_NORMAL=1;VICTORY_LDS_FIRST_INIT=1;VICTORY_LOOPS_WAVE=1;
VICTORY_LDS_LOOP_ATOMICS=1;VICTORY_LDS_BOUNDS=1`; port `P` = `VICTORY_NATIVE_UPLOADS=1;VICTORY_TOLD_WC_GAP=3`.
1. **Gate, port OFF:** `S;VICTORY_CLEAN_COUNT=verify`. Read `ROUND 24 SWITCH ON: VICTORY_CLEAN_COUNT=verify`; the
   `round24 clean count` line: `answered clean` ≈ most of the ~5,000 known clean, `MUST BE 0: took bytes that DIFFERED
   0` in every window; picture right.
2. **Gate, port ON:** `S;P;VICTORY_CLEAN_COUNT=verify`. Same line: `answered clean` (port on) should rise toward
   ~4,000-5,000 (journal-fed F large); DIFFERED 0. Open world (Mandy) once too, 2+ min outdoors.
3. **Timing, A/B by name, port OFF:** `S;VICTORY_CLEAN_COUNT=1;VICTORY_REFRESH_TAIL=1;VICTORY_AB=20,VICTORY_CLEAN_COUNT,
   VICTORY_REFRESH_TAIL` (420 s). Then the same with `P`.
4. **Pieces:** `S;VICTORY_REFRESH_TAIL=1;VICTORY_REFRESH_TAIL_MB=16;VICTORY_AB=20,VICTORY_REFRESH_TAIL` against run 3's
   tail phases (or a pair with/without `_MB`).
Optional: `VICTORY_CLEAN_COUNT_WINDOWS=1` with `verify` to see whether windows (4 MiB copies outside buffers) can be
answered too (they are left out by default).

## Build

- `cargo +1.98.1 build --offline --locked --profile diag -p victory --features diagnostics --target-dir
  E:/crash/victory-scarlett-5080/target/noback`: "Finished `diag` profile [optimized + debuginfo] target(s) in 1m 10s"
  (exe `E:/crash/victory-scarlett-5080/target/noback/diag/victory.exe`).
- `cargo +1.98.1 check --offline --locked --release -p victory --target-dir E:/crash/victory-scarlett-5080/target/noback`:
  "Finished `release` profile [optimized + debuginfo] target(s) in 11.89s".
- Warnings: none in new or touched code (all listed warnings are round 23's: hangwatch, book, indirect,
  pipeline\known, host.rs `flush_all_pages`'s import, `defer`, `Touch::Title`; release adds round 23's copystep,
  knownwrites, indirects ones).
- Tests: `cargo +1.98.1 test ... -p victory-gpu --features diagnostics ... round24` 7 passed; `shadow::` 45 passed;
  `watch::` 50 passed. The lib's tests did not compile before this round (`queue\behind.rs` test called
  `Lane::put` with round 23's old 3 arguments): fixed in the test only (`, 0` heap mark), backup `behind.rs.bak-r23`.
- Logs: scratchpad `r24\diag2.txt`, `rel2.txt` (final), `diag1.txt`, `rel1.txt`, `test*.txt`. No build left running; no game started.
