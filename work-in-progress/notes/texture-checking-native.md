# Texture checking made native (engineer NT1, 2026-12-03)

Lane: the CHECKING and the CONVERTING of title textures (not the keep policy: M1's `keep`). Branch `ntex` (from
`chainscan` 10dc357), worktree `E:\crash\victory-scarlett-5080-runs\candidate-5080-ntex`. Builds `ntex-N` through
`fault-sites\tools\nt\ntex-build.sh N` (safe-build only). Runs `nt-*-x-city` (route-run.ps1). Scripts `fault-sites\tools\nt\`.
Tags: [M] measured (run named), [D] read from code, [I] inferred.

## 0. THE MAP (`nt-map2-x-city`, ntex-3, the 31 phases with the cap off: 6,204 frames; means a frame) [M]

Read with `python fault-sites\tools\nt\texmap.py nt-map2-x-city --bits 0`, `longpass.py nt-map2-x-city VICTORY_TEX_PASS_MS`,
`knownsum.py nt-map2-x-city --skip 24`. Sums agree with the existing meters: refreshes 11.65 ms against the "texture refreshes,
all threads" meter's 12.18 (both phases); the heap pass alone is 7.99 thread-ms by its meter, my slots of all three passes
(heap, early, bake) 14.15. Thread totals: **translating threads 14.2** (every in-list pass), refresh helpers 8.8,
**submitting thread 1.5**, upload-ahead workers 1.3: ~26 thread-ms a frame of texture work.

| path | kind | a frame | MB | thread-ms (by thread) | found a change |
|---|---|---|---|---|---|
| refresh | turn hash (every 8th frame), table-read textures | 27.3 | 15.55 | 5.85 (s 0.87, w 4.99) | 0 % |
| refresh | first read of a new upload (read, hash, convert) | 61.4 | 3.92 | 3.42 (a 1.15, w 1.94, s 0.31) | 100 % (first) |
| refresh | the guard said unwritten, passed | 193 | - | 1.64 | - |
| refresh | wc arena in place | 29.3 | 0.07 | 0.45 | - |
| refresh | young hash | 3.7 | 0.41 | 0.22 | 0 % |
| conversion (inside the refreshes) | 4 KB swizzle, BC | 55.8 | 3.12 | 1.05 | - |
| conversion | 64 KB swizzle, BC | 2.6 | 0.78 | 0.15 | - |
| conversion | linear (and the rest) | 6.4 | 0.10 | 0.02 | - |
| in-list pass slot | new host copy, upload recorded | 11.6 | 0.87 | 3.72 (l) | - |
| in-list pass slot | sent ahead to the copy queue (fresh texture) | 28.8 | 0.59 | 2.46 (l) | - |
| in-list pass slot | same-bytes look found the bytes held (no upload) | 39.9 | 0.67 printed | 2.36 (l) | no |
| in-list pass slot | look could not answer, uploaded | 12.8 | 1.56 | 1.49 (l) | unknown |
| in-list pass slot | the digest differed, uploaded | 13.8 | 0.29 | 1.34 (l) | yes |
| in-list pass slot | host copy made again after a let-go, uploaded | 4.2 | 0.39 | 1.11 (l) | - |
| in-list pass slot | recheck print the same | 189.5 | 3.64 | 1.06 (l) | 0.3 % |
| in-list pass slot | unmapped / table-read / host's own / no view | 12.2 / 10.5 / 78.6 / 10.0 | - | 0.22 / 0.16 / 0.12 / 0.10 | - |
| same-bytes looks (inside the above) | same / differs / no held record / fewer levels held | 41.1 / 18.1 / 41.3 / 6.3 | 6.55 / 2.16 | 1.66 / 0.48 / 0.01 / 0.01 | - |
| upload recordings (inside the above) | recorded (114 us each) / clean, left | 44.0 / 417 | 4.39 staged | 5.02 / 0.58 | - |

- **Why due** (slots of the in-list passes): descriptor writes 168 a frame, 11.6 ms (82 %); the runtime's mapping or writes
  under the view 7.9, 1.1 ms; the recheck chain 190, 1.1 ms; looked at before 8.5; other 38.
- **Why 24.5 existing copies a frame are uploaded again** (the cause line's "other picked by index" 24.3): 13.8 had bytes
  that really differ (digest), 12.8 had a look that could not answer: 6.3 a level mismatch (the view asks for more
  levels than the copy holds: real work), ~6.5 no held-bytes record (written only at the previous upload's submission [I]).
  The 41 "no record" looks a frame are mostly fresh copies (28.8 sent ahead).
- **Checks that find nothing**: refresh turn + young hashes 100 % (31 a frame, 15.9 MB, 6.1 ms); guard passes (193, 1.6 ms);
  recheck prints 99.7 % (189.5, 1.1 ms); same-bytes looks 69 % same (41 of 59 answered by the digest).
- **Memory of those checks** (`m_*`): table-read textures' hashes are on streaming-view pages shown twice and CPU-visible
  (41.7 a frame, 15.9 MB, nothing found); the picked textures' checks are on pages GPU-ONLY by the title's own table
  (218 a frame found nothing, 10.2 MB; 76 changed = first reads, 5.8 MB).
- **Who wrote a picked texture's pages before its first read** (`textold`'s census): our execution of the title's copy
  commands 62.1 a frame (3.85 MiB), our DirectStorage 2.8, file reads 0.9, mapping changes 0.15, no tell 0.5.
- **In-list passes over 50 ms** (cap off, 310 s): heap 142 (median 71 ms, max 192; uploads 85 % of their slot time:
  new copies 29 %, ahead 22 %, unanswered 16 %, differs 10 %, made again 9 %; same looks 8 %, rechecks 3 %), early 22
  (median 61, max 115), bakes over 50 ms 46 (median 71, max 477; flush 1.2 s, pass 2.4 s, the card's run 0.7 s in all).

## 1. THE MAP (preliminary, from existing meters; full map with the new counters in 1b)

Run `lead-mv-upfix-x-city` (chainscan + upfix, Series X city, the owner's route replayed, 600 s), 110 five-second
intervals after the first fifth, 12,126 frames, mean 45.4 ms a frame. Means a frame (they add up; medians beside them
are within 10 %). Read with `python fault-sites\tools\nt\texlog.py <label>`; `lead-rec-owner-x-city` and
`lead-mv-texpar-x-city` agree within 15-25 % (more streaming in the owner's own play).

| path (where it runs) | work a frame [M] | thread-ms a frame [M] |
|---|---|---|
| pass over textures picked by index ("heap pass", in a list's translation) | 69.4 slots uploaded (3.71 MB staged), of them 31.3 sent ahead on the copy queue (0.65 MB); 43.5 same-bytes looks that found the bytes held (upload left out); 24.0 passed over unmapped; rechecks NOT metered (0.6 a frame found changed: the WARN counter reached 8,001) | **9.19** "textures" (+4.06 looking at slots beside the recording, +1.29 buffer spans) |
| the uploads recorded by lists, by cause (`texture::cause`) | 44.3 (3.44 MB): first 11.2, made again after let go 4.3, **other picked by index 24.5 (1.85 MB: an existing host copy uploaded again)**, bake 3.6, partial 0.05, draw reads 0.65 | in the heap pass above (recording) and the refreshes below (filling) |
| refreshes (read + hash + convert into staging; submission's helpers and the upload-ahead workers) | 20.5 MB hashed, **4.18 MB of it changed** (= the first reads of the new uploads, 3.71 + 0.65 MB [I]); write-watched textures 0 | **12.88** all threads (1.05 ms wall on the submitting thread's frame line) |
| host copies made again (M1's) | 10.0 a frame (0.51 MB), 33 let go | (in the above) |

So about 26 thread-ms a frame of texture work; [I] **~16 MB a frame (80 %) of the refreshes' hashing finds nothing**,
and the heap pass's 43.5 "held" looks a frame find nothing by definition. What the existing meters cannot say: how many
recheck looks there are, why 24.5 existing host copies a frame are uploaded again (bytes really different, or a look
that could not answer), which kind of refresh hash finds nothing (turn of 8 frames / young / hot / first), on which
thread each part runs, what the conversions cost by layout. Counters for all of that: section 1b.

## 1b. The counters (`VICTORY_TEX_MAP=1`, default off; build ntex-1)

Module `crates\victory-gpu\src\texmap.rs`; one `texmap` line a second, read by `fault-sites\tools\nt\texmap.py`.
- Heap pass, per due slot: WHY due (descriptor write / runtime mapping or writing under its view / page writes /
  short read / bake / levels waiting / looked at before / partly / recheck look 0-4) x WHAT came of it (recheck same,
  unmapped, held bytes, ahead, upload for a new copy / a copy made again / bytes that differ / a look that could not
  answer, tabled, ...), with time and bytes; the WHY is a new byte in the queue's entry (`descriptor\host.rs`).
- Refreshes by what decided them, and every hash by why (first, guard saw a write, turn, young, hot, exact, unguarded,
  told, partial) x changed or not.
- Conversions (`detile`) by swizzle family x block compression; same-bytes looks by answer; upload recordings.
- Checks that read title memory by memory class (`refclass::class_of`) x shown at two addresses x found a change.
- By thread: submitting, translating (`victory-list-*`), refresh helpers (`victory-wide-*`), uploads ahead, other.
- Cost when on: two clock reads and a thread-local add per event (flushed every 64), and one more take of the texture
  queue's lock per due slot. Off: a `OnceLock` load per site.

(results: pending run `nt-map1-x-city`)

Also in ntex-1 (each default off):
- `VICTORY_TEX_KNOWN=check|1` (`texknown.rs`): the known-write rule (section 3) with its checking mode.
- `VICTORY_TEX_PASS_MS=<ms>` (`texknown::pass_ms`, follows `VICTORY_AB`): the lead's addition after
  `stutter-causes.md` (103 of 182 frames over 150 ms waited for a texture pass inside one list): the heap pass and the
  early pass stop after that many ms (no tripled backlog time); the slots not reached stay due for the next frames'
  passes in the queue's order. Meanwhile such a slot shows what it showed: an older level of its texture
  (`VICTORY_KEEP_SHOWN`), or for a texture not uploaded yet the grey stand-in (`VICTORY_SHOW_AFTER`). A bake's pass is
  NOT bounded (its draw samples at once): a backlog left by the bound reaches the next bake's pass, which is a risk
  to watch (the `texmap long bake` lines). Line: `texture passes bounded ...` every 5 s.
- `texmap long pass` / `texmap long bake` lines (with `VICTORY_TEX_MAP=1`): every pass over 50 ms with what its slots
  took, every bake over 50 ms split into flush / pass / the card's run. Read with `tools\nt\longpass.py`.

Run plan (at most four): `nt-map1-x-city` = ntex-1, `VICTORY_TEX_MAP=1;VICTORY_TEX_KNOWN=check;VICTORY_TEX_PASS_MS=25;
VICTORY_AB=10,VICTORY_TEX_PASS_MS` + captures: the map (from its off phases), the rule's checking count over the whole
route (the check runs in both phases), and the bound's same-run A/B with frames over 150 ms per arm
(`tools\nt\ab150.py`). Then the rule on (`VICTORY_TEX_KNOWN=1`) as an A/B only if its count is 0.

## Runs

| label | build | settings beyond the route's | result |
|---|---|---|---|
| `nt-map1-x-city` | ntex-1 (8f98683) | `VICTORY_TEX_MAP=1;VICTORY_TEX_KNOWN=check;VICTORY_TEX_PASS_MS=25;VICTORY_AB=10,VICTORY_TEX_PASS_MS` + captures | **died 14 s in, in the title's Game Init** (frame 0): the title's own int3 at `victory-image-b99f876b74d4a77f.dll+0x31f50`, called from the ledger's hook stubs (0x7ffbfc250619; stubs at 0x7ffbfc250000 = memcpy/memmove/memset and allocator entries), breakpad report `bench-nt-map1-x-city\data\7952987A\temp\*.crash.log` (no message). No other bench run's stderr has this exception. **Which stub [D]:** 0x7ffbfc250619 = stub page + 0x619, inside `RING_AT` (0x600-0x67f, `ledger.rs` 3691/3776, `wide::ring_stub`): the redirected calls of the title's ring allocator CORE from its ring wrappers (VICTORY_LEDGER_WIDE). The return address lies just after the stub's call of the core, so the title was INSIDE the ring core (which ended at the int3 helper +0x31f50 by a tail jump: the core's own frame is not on the stack) - i.e. the ring core's own assert [I: most likely ring space not available during init]. The stub's tell (`told_src` -> `textold::told`) runs only after the core returns, so my recording was NOT on that path; nothing of mine runs inside the ring stub before the core. Cause not known; my config was the only difference (tell recording on). ntex-2 makes the title's threads do exactly what they did before (`textold::told` drops a hooked writer's tell before anything else, `textold::fault` in the guard handler returns at once, unless `VICTORY_TEX_TOLD` itself is set). |
| `nt-map2-x-city` | ntex-3 (0fc6f47, own target folder) | the same | complete (08:30-08:42 UTC), no errors; the map (section 0), the rule's check: **0 misses over the whole route** (section 3), the cap's A/B (section 4: picture fault, stopped) |
| `nt-copy1-x-city` | ntex-5 (08b65d9, target-ntex; ntex-4 + the whole-call timing) | `VICTORY_TEX_MAP=1;VICTORY_TEX_AT_COPY=1;VICTORY_AB=10,VICTORY_TEX_AT_COPY;VICTORY_TEX_AHEAD_SPLIT=1` + captures every 125 frames (250-14000) | complete (14:02-14:14 UTC), no errors; section 6b: the switch started nothing; found the `listed` stall |
| `nt-known1-x-city` | ntex-7 (f803964) | `VICTORY_TEX_MAP=1;VICTORY_TEX_KNOWN=1;VICTORY_AB=10,VICTORY_TEX_KNOWN;VICTORY_TEX_AHEAD_SPLIT=1` + captures | queued 03:48 on ntex-3, requeued 07:50 on ntex-5 after copy1; requeued 09:5x (local) behind listed1; requeued 10:3x on ntex-7 (same settings; the bake shortcut's count comes with it) - never started before |
| `nt-listed1-x-city` | ntex-6 (edf838c, target-ntex) | `VICTORY_TEX_MAP=1;VICTORY_TEX_AHEAD_SPLIT=1;VICTORY_AB=10,VICTORY_TEX_LISTED_CARD,VICTORY_TEX_HEAPS_AHEAD` + captures every 125 frames (250-14000): four combinations of the two switches, 10 s each | queued 09:5x (local) |

Build folders (lead's rule, `tools\BUILD-FOLDERS.txt`): my branch changes only `crates/victory-gpu` against chainscan
(8 files, `git diff --stat chainscan -- crates apps`), a crate rebuilt per worktree. But ntex-1 (00:27-00:38) and ntex-2
were built in the shared `target\all`, so their leaf crates (victory-loader, ...) may be another branch's: nt-map1's
int3 may be that. From ntex-3 on: `tools\nt\ntex-build2.sh` into `E:/crash/victory-scarlett-5080-runs/target-ntex`.
No run tonight relied on a change of mine in an exposed crate (I changed none).

## 2. Which writes reach texture memory, and what was tried before (from the notes; re-measured where marked)

Conclusions of earlier work I rely on [D, from their code reads, checked against today's code where named]:
- **The writers** (textures-told.md 1.1-1.3, S prison / open world; streamed-memory-told-design.md): streamed levels are
  written only by our DirectStorage (decode into the pool page through our section view, told at completion at every
  address that shows the bytes: `lib.rs dstorage_wrote`, `xmem::pages_written`); heap-slot textures read once were last
  written by our own copies into title memory (the title's copy commands we carry out at submission, `watch::wrote`
  -> `pagekinds::ours`) in 99.7 % of the bytes; mapping changes are ours (REMAPPED, under the remap lock); the card's
  writes reach title memory only through our landings. The title's CPU writes textures only through the inner lock's
  texture case (not hooked in this config) and Bink's movie planes. On S, no texture outside the arena changed after
  its first read in 17 minutes (guard askings 142-206 a frame and 13.7-22.6 MiB of hashes found nothing).
  NOT re-measured on Series X moving: my counters (1b) split the X refreshes by why they hash and whether they find a change.
- **What went wrong when checks were dropped** (textures-told.md 5.1-5.4, `tx-pic-s-city`, `tx-aud-s-city`): with
  `VICTORY_TEX_TOLD=1` from the start the player's shirt print was missing in 11 of 11 frames: an upload's same-bytes
  look answered "same" by the tells was wrong for textures on streaming-pool pages shown at three addresses, changed with
  no tell and no guard fault (writer never named: the card or a title store through an exempt view of the told views).
  Fixed by sending such looks to the digest (ed3fc16). Also round 32 (doorway guard without a head, mode 3 /
  `VICTORY_TOLD_WC_LIVE_WINDOWS`): a let-off rule excused 27,688 differences; lesson: every check mode must count its
  let-offs. And the refresh-once shortcut (planes) changed nothing for the doorway shapes.
- **What the told path bought** (textures-told.md section 0 and 4, S city): the textures class of refreshes 8.2 -> 1.5
  thread-ms, -0.9 ms on the submitting thread; the whole frame not resolved (the lead: flattens an 8-frame pattern, no
  whole-run gain). The tells' own cost was 2.5-3.8 thread-ms on the title's threads (both arms).
- **GPU-only pages** (coder K, `VICTORY_GPU_ONLY`; textures-told.md 7b): the title's own page table marks streamed levels
  GPU-only, but nearly every streamed page is shown twice in our records (the CPU view stays mapped), so the rule
  admitted no copy (pc-like-memory runs 140/142).
- **Texture pass cost** (textures-ahead.md 5.2, D1, S city): long heap passes are upload BURSTS: uploads recorded 37-39 %
  (60-90 us each), decisions 22 %, views + host copies 14-20 %, same-bytes looks 9-15 %, new prints 3-4 %, recheck
  prints 2-3 % (3.5 us each). So rechecks alone are small; re-measured on X by 1b.
- **Moving work to threads does not help** (lead, tonight: `VICTORY_TEX_PASS_PAR`, `VICTORY_SPLIT_BIG` both worse).

## 2b. The owner's question: "can we convert all textures ahead of time?" (code facts; numbers in 1b when the run is in)

- **(2) Is the conversion a re-arrangement or a format change? [D]** Only a re-arrangement. `Staging::detile` calls
  `victory_formats::texture::Layout::detile` -> `walk`, which copies contiguous runs of whole ELEMENTS (an element is
  a texel of `element_bytes`, or for block compression one 4x4 block of 8/16 bytes) from the console's swizzled
  address to the linear (pitch) address; no byte of an element is changed, no format is converted (the host texture
  takes the same DXGI format; `grep convert|bgra` in `texture.rs`: nothing). XOR swizzle modes are not uploaded at all
  (`staging()`: "texture contents in an XOR mode not uploaded"). BCPack decoding happens earlier, in our DirectStorage
  (`dstorage.rs`, `victory_formats::bcpack`), writing BC blocks into the title's (tiled) pages.
- **(3) A stable identity before reading the bytes [D]:** every streamed level arrives through a DirectStorage request
  the title builds (`dstorage.rs` `Request`, 0x48 bytes): the file object (its path is known from `open_file`), the
  file `offset`, `source_size`, `destination_size`, `options` (zlib, BCPack format number, page destination) and a
  `name` pointer; we execute it ourselves and know its destination pages exactly (`xmem::pages_written` at completion).
  (file, offset, source size, options) names immutable package bytes, so a store could be keyed on it without reading
  the destination. What the key does NOT carry: the texture's layout (swizzle, size, levels, which level lies where),
  known only when the title writes the view; and textures written by the title's own copies (not DirectStorage) have
  no such key. The first-read census in 1b says how many uploads are which.

## 3. The rule built: `VICTORY_TEX_KNOWN` (`crates\victory-gpu\src\texknown.rs`, default off)

**What is known at the write, by construction [D].** A page the title's OWN page state table marks GPU-only (F24:
bit 62 "CPU-mapped" clear, bit 63 "GPU-mapped" set; read directly at the title's RVAs 0x71bfb08 / 0x9e1dac0..dad0, as
victory-hle's page-kinds meter reads them) cannot be touched by title CPU code (on the console it is not mapped for
the CPU at all). Its only writers are ours, and each tells the textures' generation table (`textold`, a stamp per
4 KiB page, at every address that shows the page) after its bytes are in: our DirectStorage (at completion,
`dstorage_wrote`, before the status the title polls), our copies of the title's copy commands and file reads
(`pagekinds::ours` -> `textold::told`), shader-write landings (`knownwrites::landed`, `host.rs` landings), mapping
changes (S_MAP). So "no tell over the memory since generation g" means "the memory holds what was read at g".

**Rule:** a check of memory wholly on such pages, whose last read's generation g is known, with no tell since g, is
left out (`1`) or run and compared (`check`). Sites: (a) recheck looks of textures picked by index (and the print that
starts the chain is not taken with `1`: an `UNPRINTED` mark, so a look the tells cannot answer finds "changed" and the
same-bytes look decides); (b) the uploads' same-bytes look (generation = `textold::held_generation(serial)`, noted
with the host copy's held hash at the upload's submission); (c) a refresh's turn / young / hot hash after the guard
said unwritten (generation = the staging buffer's last read). Never: first reads, bakes' exact reads, hashes because
the guard saw a write, the wc arena, write-watched memory, memory not all GPU-only.

**Differences from `VICTORY_TEX_TOLD` (tried before) [D]:** (1) only GPU-only pages, where the title's CPU cannot
write: the shirt-print failure (an untold change on pages shown at three addresses, writer never named) can only
recur here if its writer was the card or our own code untold; (2) the title's hooked writers' tells (thousands a
frame on the title's threads, the cost that ate TEX_TOLD's gain) are NOT recorded for this rule (`textold::told`
drops S_HOOK / S_BEFORE / S_CARD unless TEX_TOLD itself is set); (3) it also covers the heap pass's recheck chain and
prints (TEX_TOLD covered only refreshes and same-bytes looks).

**Checking mode `check`:** every rule-eligible check still runs; every change it finds where the rule said "quiet" is a
MISS (`textures known ... MISSES n`, WARN line with address, bytes, class, shown twice, generations). Must be 0 over
a whole route. `1` keeps a safety net on (c) (one texture in 64 frames by address, 1 MiB a frame).

Tests: `texknown::tests` (no title: nothing eligible; unset = prints as before; misses counted only on a change),
`descriptor::host::tests::a_slot_says_why_it_is_due_and_keeps_its_print_generation`, `texmap::tests`.

## 4. The cap `VICTORY_TEX_PASS_MS=25` (same-run A/B in `nt-map2-x-city`): STOPPED at a picture fault [M]

| arm | phases | frames | median | mean | p99 | >100 ms /1000 | >150 ms /1000 | >250 ms /1000 |
|---|---|---|---|---|---|---|---|---|
| off | 31 | 4,476 | 40.2 | 46.5 | 138.8 | 39.3 | 6.48 | 1.12 |
| cap ON | 32 | 4,535 | 41.5 | 47.2 | 130.3 | 29.8 | 6.39 | 1.76 |

(`ab150.py nt-map2-x-city VICTORY_TEX_PASS_MS --no-captures`: frames within 0.5 s of a capture left out; a capture
makes a frame over 150 ms 15 times in 22, `capcost.py`.) In-list passes over 50 ms, off / ON: heap 142 / 5 (over 100 ms
28 / 0), early 22 / 9, bake passes 16 / 33, bakes over 50 ms 46 / 58 (pass time in long bakes 2.4 / 4.1 s): the backlog
moves into the decoration bakes, which upload every due slot at once. **Picture:** `captures-nt-map2-x-city\frame-10200.png`
(an ON phase) shows two whole objects solid black (null textures: a first sight whose upload was put off shows nothing).
The lead confirmed; the cap line stays stopped as built. Stock runs show the same kind now and then (the 40 ms early
budget; `captures-tn-pic1-x-city\pairs\refs-dark.png`).

## 5. Design answers (lead's questions after the map)

- **What a deferred slot could show** (run totals, ~13,500 frames): 449,017 slot rewrites kept what they showed until
  the new upload ran (~33 a frame); 572,226 kept an older view of the same texture; 102,974 host copies were replaced by
  one with more levels (~7.6 a frame). So re-uploads mostly have a right stand-in; true first sights (28.8 sent ahead +
  4.2 made again a frame, part of the 11.6 new copies) have none and show null until their upload lands. Safe rule for any
  deferral: only slots already showing something of the same texture, never a first sight.
- **One upload** [M]: new host copy ~320 us a slot, sent ahead ~87 us, a same-look slot ~59 us, an upload's recording 114
  us; reading and converting are not in the pass (submission helpers, 1.2 ms a frame of conversion in all). The split of
  the 320 us per step: `VICTORY_TEX_AHEAD_SPLIT=1` in `nt-known1-x-city`.
- **Fixes**: (a) a pending held-bytes mark at recording: at most ~6.5 uploads a frame (the other 6.3 "could not answer"
  are a level mismatch, real work); ordering risk: a write between the two submissions; second priority. (b) recycling
  host textures by description: decided from the split.
- **The 6.1 ms of refresh hashes**: needs, per page of a staged (table-read) texture in the streaming views, the
  guarantee that every title store into a PHYSICAL slot is told through either view before the next sampling
  submission (NM1's nm-vv3 verify + WH1's hooks); then the same rule and check mode on those pages.

## 6. First sights uploaded at the title's copy: `VICTORY_TEX_AT_COPY` (ntex-4, default off, follows `VICTORY_AB`)

Lead's item 1. When our execution of a title copy command puts its bytes in title memory (`host.rs copy_mapped`, the
same point that tells `textold`), the range goes to a worker thread (`victory-tex-at-copy`); it looks up the view
heap's placed slots holding those bytes (`HostHeap::placed_slots_holding`), and for a placed texture with no host
copy, all of its memory mapped, not read through tables, with room on the card (`resource::room` and
`residency::admit_texture_pass`), it makes the host texture and asks the upload-ahead workers for its first upload
(`texture::ahead::take` + `send`). The draw's pass later finds it on its way (`Known`: it waits / shows it when landed) or
landed (the same-bytes look finds the bytes held). What a slot shows is still decided by the pass alone. Counter
(`VICTORY_TEX_MAP=1`): for each first sight in a pass, how many frames before it our newest tell over its bytes came, and
whether before / in / after the frame its slot was put in the queue (`f_ahead_*`, `f_inlist_*`), and passes' slots that
found an upload asked for earlier (`p_*_ahead_known`). Line `first sights at the title's copy ...` every 5 s.

## 6b. `nt-copy1-x-city` (ntex-5, `VICTORY_TEX_AT_COPY` A/B, captures every 125 frames) [M]

| arm | phases | frames (captures left out) | median | mean | p99 | >100 /1000 | >150 /1000 | >250 /1000 |
|---|---|---|---|---|---|---|---|---|
| off | 32 | 4,386 | 34.9 | 43.1 | 130.2 | 25.3 | 6.61 | 1.14 |
| at-copy ON | 31 | 4,311 | 34.2 | 43.0 | 135.3 | 26.0 | 5.57 | 0.70 |

- **The switch did nothing**: `copy_mapped` with a title destination fills 1-4 ranges a frame and 0 placed slots lay under
  them, so 0 uploads were started early (line `first sights at the title's copy`). First sights at the draw: 24.1
  ahead + ~4.7 in the list a frame in both arms. The frame figures above are noise between equal arms.
- **First-sight timing** (`f_*`, off arm, a frame): the newest tell over a first sight's bytes came 2-3 frames before
  the pass 1.2, 4-15 frames 11.6, 16+ frames 9.6 (ahead); in-list first sights 1.9 / 2.8 (4-15 / 16+); always BEFORE the
  frame its slot was queued (its descriptor written). So at the write the texture's description is not known yet:
  starting early needs the title copy command's destination texture (layout known at translation), not a slot lookup.
- **Where long passes go** (`splitsum.py nt-copy1-x-city`, D1's per-step split, every pass over 10 ms, whole run):
  uploads 37-39 % of the passes; inside them **`listed` 35.4 s (early 17.1, heap 16.8, bake 1.4): a list about to
  upload into a host copy whose upload-ahead is on its way blocks on the copy queue** (`texture::ahead::listed`, up to
  1 s): ~2.6 ms a frame on the translating threads, the largest single step; host-texture creation 21.1 s (~50 us each;
  95 ms for the first in a new pool block); staging 6.7 s; copy records 6.4 s; delta plans 5.2 s. The longest one-slot
  passes are `listed` waits (early 179 ms; early pass at frame 1518: 79 ms, 65.5 of it `listed`).
- **Reviewer's blind spot** (ntex-5): the upkeep before the walk is 0.92 ms a frame (6.5 % of 14.1 ms of whole calls);
  single upkeeps up to 31 ms; the longest single slot in a long early pass: median 49-56 ms.
- **Black objects by eye**: TN1's detector hit 57 of 105 captures (`fault-sites\tools\nt\nt-copy1-blackblocks.png`); by
  eye (thumbnails, three enlarged) one possible null-object capture, 11500 (off arm: 2-3 solid-black objects under a
  tree); 10375 (on: mailbox) and 9625 (off: awning) look real.
- **Next build proposed**: a list does not wait for an upload-ahead on the CPU; its submission waits for the copy
  queue's fence on the GPU (`ID3D12CommandQueue::Wait`): the same order on the card without the translating-thread stall.

## 6c. ntex-6 (edf838c): the `listed` wait moved to the card; page heaps made ahead apart [D]

**`VICTORY_TEX_LISTED_CARD`** (default off, follows `VICTORY_AB`; `texture\ahead.rs` section "NT1", `texture.rs`
`upload_from`, `host.rs` `submit`). Before: a list about to upload into a host copy whose upload ahead is on its way
waited on its translating thread until the copy had RUN and its completion had marked (`ahead::listed`, up to 1 s).
With it, out of a bake (bakes wait as before):
- the thread waits only until the job is ON the copy queue (`Job::queued`: the worker's detiling done, `Signal` sent;
  at most the same second, then as before); if the job still owns the texture (`PENDING`) the list notes it
  (`HostList::wait_ahead`) and records NO upload: the upload is the job's, as it was when the list waited for it to land
  (it then found the staging buffer uploaded and clean). Its completion marks, notes what the host copy holds, flips the
  slots. A job taken over, marking, never queued (its submission failed) or not registered yet: as before.
- the submission, just before its lists (after `make_waiting`), makes the host's queue `Wait` on the worker's fence for
  the highest value of each worker among its lists' jobs (`ahead::queue_waits`): every command of the lists runs after
  the copy, as before. A copy already run is not waited for (`done_before`).
- one difference [D]: this list does not check the staging buffer at its submission (the copy queue may still read it);
  the next list that samples the texture does (for textures picked by index the check returns at once anyway: `once`).
- **order check**: each wait is kept until its copy has run; at each present, each submission and after a waited one,
  the host fence is read FIRST, then the copy's fence: a submission finished by the first look whose copy had not run by
  the second ran before the upload it waits for (`bad`, must be 0; exact after a submission that is waited for). Also
  bad: a noted job not on the queue at submission (`unqueued`), a failed `Wait` (`wait_failed`).
- line `texture listed (VICTORY_TEX_LISTED_CARD) frames= ab= card=on|off: found= listed_ms= longest_ms=; on_card=
  queued_ms= as_before=; submissions= card_waits= done_before= card_ms= card_longest_ms=; order: bad= checked= ...` every
  second (both arms: `listed_ms` is the translating threads' wait in either). `card_ms`: from a waiting submission until
  its copy had run (the worker's wake): the most the host's queue could have stood. Read with `tools\nt\listedsum.py`.

**`VICTORY_TEX_HEAPS_AHEAD`** (default off, follows `VICTORY_AB`; `pool\pages.rs`). A heap of texture pages made ahead of
need (`Pages::take`, fewer empty than the ripe count) was made by the thread taking pages, under the pages' lock (95 ms
a heap on a translating thread, every other page copy waiting for the lock; 138 heaps made over nt-copy1's route, 90 given
back). With it that thread only asks; the thread `victory-heaps-ahead` makes the heap without the lock, then takes it,
looks again (still fewer empty than the ripe count, under the cap) and adds it, made when the newest submission begun
then began (ripe no sooner than before), or lets it go. Heaps needed at once (no room) are made as before. The texture
blocks' pool (`pool.rs`, 47 blocks made at load, no churn after) is unchanged. The same line ends with
`heaps=apart|inline: ahead_inline=n,ms needed_inline=n,ms apart: asked= added=n,ms unwanted= refused=`.

Unit tests (71 of the build's filter pass): a list's wait on the card with the copy queue held shut on the card by a
fence of the test's for 300 ms (the host's queue waited; the list read the upload's bytes; completion's marks; no bad);
nothing on its way; a job that never reached the queue (waits as before, uploads); the order check counts a list that
ran first; a heap ahead made while the pages' lock is held elsewhere, added or let go only after.

## 6d. The bake's texture-pass shortcut (an outside reviewer's point, `E:\crash\gptlong.md`): real; ntex-7 fix [D]

- **Reachable with stock settings**: `VICTORY_BAKE_EXACT` is on unless set to 0 (`draw.rs` `bake_exact`), and the
  route's base set leaves it unset (nt-copy1 `env.txt`; with `VICTORY_BAKE_TEXTURES_MS=10000`, `VICTORY_THIN=1`,
  `VICTORY_EARLY_TEXTURES_MS=40`). A bake that is not the frame's first draw goes without its texture pass when
  `BAKE_SERVED == writes + 1` and no memory is noted.
- **The race is real**: `BAKE_SERVED` is the heap's write count read AFTER the pass (end of the bake block). A slot
  written while the pass runs (`queue_texture` -> `TextureQueue::written`, from the heaps' records round on the
  submitting thread or a descriptor copy) bumps the count and is counted served; the next bake of the frame with no
  non-bake pass in between (any one resets the marker; the early pass and the first draw do every frame) reads it
  un-uploaded: its host slot still shows the old view or none - a wrong or black texture, baked for good. Not seen
  measured yet.
- **One marker, many heaps**: real (a static against each heap's own count); bites only when two view heaps' counts
  coincide.
- **Deadlines**: due frames are frames, and in stock settings the marker never lives past a frame; covered anyway.
- **Fix (ntex-7, `VICTORY_BAKE_SERVED_EXACT`, default off, follows `VICTORY_AB`)**: `descriptor::host::BakeServed` per heap
  and frame; the count taken under the queue's lock with the due slots (`texture_slots_due_counted`), published only
  when the pass served all it took, with the earliest due frame of the slots it left (a later bake whose horizon
  reaches it runs its pass). Either way the line `bake shortcut (VICTORY_BAKE_SERVED_EXACT) ...: asked= old_skips=
  exact_skips= old_only= (another heap, another frame, written since taken, left slot due) due_slots_then=` counts the
  bakes the old rule let go that the exact one would not, and the slots due then. Unit test
  `descriptor::host::tests::a_bake_pass_covers_only_what_it_took`.

## 7. The outside reviewer's points (`E:\crash\gptbk.md`), checked against the code [D]

1. **Upkeep outside the pass's clock: TRUE for the pass's own clock and my lines, NOT for the existing meter.**
   `heap_textures` does the queue's upkeep (room, `let_go_idle` when the card is full, remaps, page writes, marks,
   views remade, flips, waiting levels) and the choice of due slots (`texture_slots_due`, the bake's look-ahead, the card
   accounting) before `began`. The deadline (`ran > span`) is checked at a slot's start, so one slow slot is never cut.
   The "heap pass: textures" meter (`HEAP_SPLIT[2]`, `heap_buffers`) times the whole call (upkeep included); my
   `texmap long pass` lines in ntex-3/4 and the cap used `began` (walk only), and the early and bake passes have no meter
   but mine. ntex-5 (built after nt-copy1 was queued) times the whole call and the upkeep apart (`q_upkeep`,
   `q_whole_call`, and in each long-pass line "whole call, upkeep before the walk, the longest slot (what, why)").
2. **`VICTORY_TEX_AT_COPY` checks:** the resource is the one the slot's CURRENT view names at the copy
   (`placed_texture(view)`, the pass's own lookup); a later view of other memory or another description gets its own
   object and the pass's own upload (the early one is wasted, not wrong). It never decides what a slot shows: a slot
   flips to the texture only when the pass says so and, for an upload ahead, only once it has landed (`show_ahead`), as
   today for first sights. When the guess fails (upload turned down, staging refused, copy did not run) the host copy's
   state stays NONE / LISTED and the pass's own upload (in the list, or its own ahead claim) runs as today. One new
   wait: a slot the pass would upload IN the list while my upload is on its way waits for it (`ahead::listed`, at most
   1 s, then takes over: U6's rule); counted by `VICTORY_TEX_AHEAD_SPLIT`'s `listed` wait. Capture frames are left out of
   the frame figures in both arms (`ab150.py --no-captures`). Camera turns / revisits / bakes apart: bakes are apart
   (`longpass.py`); turns and revisits are not separable in a 10 s A/B without the pad file's phases (not done).

## Processes I ran while another run was in the game

- 23:03-23:25 while another engineer's run was in the game (the one started 23:01, then `nm-map-x-city` from 23:13):
  `git worktree add`; small reads of three run logs with
  ripgrep and `scratchpad\block.py` (one 360-line block); `tools\nt\texlog.py` on `lead-mv-upfix-x-city` (3.9 s of one
  core), then on `lead-rec-owner-x-city` and `lead-mv-texpar-x-city` (~8 s); a few `Get-CimInstance` / `Get-Content`
  reads of the queue files. Build ntex-1 queued through safe-build (it waits by itself).
- 23:37 while `rt-hwx3-prison` was in the game: `tools\nt\ab150.py lead-mv-texpar-x-city VICTORY_TEX_PASS_PAR` (1.5 s,
  a test of the script; it gives abstab's medians 35.4 / 37.7 and >150 ms 7.45 / 5.66 per 1,000 frames off / on).
- 01:1x while other runs were in the game: reads of nt-map1's log and crash files (Select-String, Get-Content), a
  ripgrep of every bench stderr.log for the exception (one pass, a few seconds).
- 03:42-04:10 while `mk-keep2-warm-x-city` and later tests were in the game: on nt-map2's log `ab150.py`, `abstab.py`,
  `longpass.py`, `texmap.py` (x2), `knownsum.py`, `texlog.py`, `capphase.py`, `capcost.py` (each 1-10 s of one core);
  ten capture PNGs viewed; builds ntex-4 queued through safe-build.
- 09:15-09:55 (local) while `mk-keep2-off-x-city` and later tests were in the game: reads of nt-copy1's `env.txt` and
  `stderr.log` (grep of the pool / page-heap lines, a few seconds); `Get-CimInstance` process lists (mine only); build
  ntex-6 through safe-build (it waited for the timing test, then joined the build window; its unit tests inside it).
- 10:00-10:35 (local) while other engineers' tests were in the game: reads of draw.rs / descriptor host code; a
  synthetic-log test of `listedsum.py` (scratchpad, under a second); one PIL size read of an nt-copy1 capture; builds
  ntex-7 and its test rerun through safe-build (the first test pass ran at 12.4 s under load, one older test flaked).
