# Streamed and other non-buffer memory: told instead of discovered

Read-only study of `candidate-5080-graphics-noback\source` (paths are relative to `crates\victory-gpu\src` unless they
start with `hle\`, which means `crates\victory-hle\src\modules`). Nothing was built, run or edited. Evidence tags:
**[code]** read in the source, **[log]** from `bench-seriess-5080-gameplay-wide-on-ab2\stderr.log` (gameplay phases,
draws >= 3000, mode 0 = wide off, mode 1 = wide on), **[book]** from `fault-sites\book.0.bin` / `book.1.bin` (40 frames
each), **[sx]** from the Series X meter run `bench-seriesx-5080-buffer-reader-meter` (another build and console mode),
**[inf]** inferred. Analysis scripts (scratchpad, not durable):
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\streamed\`
(`modes.py`, `where.py`, `alias2.py`, `alias3.py`, `alias4.py`).

## 0. Short answers

1. **The ~216-224 kernel askings** are almost all the submission's one asking: `host.rs:6254` `watch::ask_once`, once
   per submission (17 a frame), over the span of every write-watched copy the submission refreshes. Inside it,
   `ask_ahead` merges ranges across gaps of up to 8 MiB, and `ask_rest` asks each lone range on its own. The memory
   is only *private* `MEM_WRITE_WATCH` memory; views are never asked of the kernel. By 16 MiB bucket, about 31 % of
   the ~1,010 MiB a frame is **our own memory**: the upload arenas at 0xb33..0xb40, the by-address directory (16 MiB)
   and the 64 MiB by-address arena. About 55-60 % is the **title's 1,277 MB write-combined GPU arena** at 0x948a00000,
   which `wc_arena` maps as private write-watched memory. Streamed textures play no part: they are view memory and
   are guarded. The 2,200-2,500 written 4 KiB pages are private-memory writes, mostly ours (shader copy-back
   landings, by-address arena updates, zeroing of upload blocks) plus the title's CPU writes into upload blocks and
   WC buffers. DirectStorage page-destination fills *cannot* appear in that answer at all. In the [sx] meter,
   DirectStorage and file reads were 0.0 % of written pages, and landings plus their aliases were about 60 %.
2. **DirectStorage completions know the exact destination**, and so do mapping calls. Every one of our writes
   reaches one chokepoint with exact `(at, len)`: `pagekinds::ours` → `ledger::ours` (`pagekinds.rs:79-81`). It is
   dropped there unless the range is pool or D/E (`ledger.rs:455-467`). `watch::writing` only opens 64 KiB guards
   (`watch.rs:3091-3109`) and notes nothing. The kernel or the next guard asking then rediscovers the write.
3. **`VICTORY_GPU_ONLY` and `VICTORY_KNOWN_WRITES` are both off.** Neither appears in the ab2 `env.txt`, nor in any
   5080 bench `env.txt`. They spare **0 %** today, and would spare about 0 % of the kernel GB even if on:
   - GPU_ONLY answers only ranges lying wholly on GPU-only pool pages (view memory, which is guarded, never
     kernel-asked).
   - KNOWN_WRITES filters per-refresh asks, but `ask_once` gathers its spans before any filter runs.
4. **Design.** A third ledger region set, "told", beside pool and wide, with three classes: own, wc, stream. It
   reuses the rings, the drain, the views and `take_told`. Producers are our HLE and layer write points, already
   exact; the consumer is `Shadow::update_exact` plus a told branch in `texture::refresh_timed`. The verify mode keeps
   every old path and counts parts the kernel or the guards find written with no tell since their last asking,
   attributing writers by fault RIP or a probe (section 4.4).
5. **The "elsewhere" faults.** In the books, 100 % of CPU-view faults (2,308 and 2,296 per 40 frames, 177 and 182
   blocks) are on **alias guards**: `cover` → `protect_alias` (`watch.rs:2691-2769`), armed by guard askings over the
   streaming **GPU view** at 0x5_xxxx_xxxx. Those askings all lie inside one 4 MiB cell, and about 60 % end exactly on
   the cell line, so they come from **windows outside buffers** (4 MiB grid, unsized asks reaching the cell end).
   Narrowing them is blocked by 64 KiB bookkeeping everywhere, by unsized window asks, and by `put_beside` marking
   every view of the page as written.
6. **Ranking** (section 6), by submitting-thread ms a frame:
   - WC arena told: 1.0-2.0 ms, medium-high risk;
   - streaming views told, with the alias guards: 0.5-1.5 ms plus title threads, medium risk;
   - own memory told: 0.5-1.2 ms, low risk;
   - GPU_ONLY (exists): 0.2-0.8 ms;
   - Step::Run told: 0.2-0.5 ms, low risk;
   - 4 KiB guards: unknown, high risk;
   - KNOWN_WRITES: about 0.

## 1. The kernel askings

### 1.1 Who asks [code]

| Site | When | What it asks | Share |
|---|---|---|---|
| `host.rs:6222-6254`: `ledger::drain()`, then span gathering, then `watch::ask_once(&ranges)` | every submission (17.1 a frame, [log]) | per copy, the span `min..max` of its `Step::Refresh` ranges, only where `shadow.asked_ahead()` (`host.rs:6240`, `shadow.rs:3694-3697`: not `NOT_WATCHED`, not `GUARDED` under `light()`) | the bulk |
| `watch.rs:652` `ask_ahead` | inside `ask_once` | ranges merged when `pieces[k].0 <= last + AHEAD_GAP` (8 MiB, `:642`) up to 1 GiB (`:644`), one `kernel_written` per run (`ask_run`, `:1154`) | the large MiB |
| `watch.rs:890` `ask_rest` | inside `ask_once` | "a range that lies alone", one GetWriteWatch each (`:907-921`) | many small calls |
| flush `ask_ahead` (`host.rs:9733-9737`, `9934-9937`, `10008-10018`) | ~20 flushes a frame | no-op while the one asking stands (`watch.rs:669` `if journal().kept { return; }`); asks again after it ended | after a `Step::Run` |
| `shadow.rs:5110` `update_tracked` → `buffer_writes` → `writes_since` (`watch.rs:1244`) | every refresh not held by `ahead` (`:1278-1281`) | that refresh's range | 56 a frame, 0.23 ms, 77 pages of 64 KiB, in the listbatch run with `VICTORY_REFRESH_SPLIT=1` |
| `host.rs:8208-8221` `Step::Run` → `watch::ask_once_end()` | after each CPU-run step ("75 runs" a frame, [log]) | ends the standing asking: the rest of the submission asks per flush and per refresh | multiplies the two rows above |
| `texture.rs:1429` `writes(start, start+size, false)` | every texture refresh | kernel only for textures in private memory ("0.1 MB watched", [log]); `watch.rs:1294-1296` returns `Err(None)` at once for guarded views, and the rest are the 2-4 "askings refused" a frame | small |
| `texture.rs:1369/1376` `unwritten_since_filled` (`VICTORY_BAKE_DELTA=1` is on) | bake-delta decisions | as above | small |
| `memory.rs:291` `possible` / `memory.rs:514` `bring` | per page first considered (then cached in `refused`) / once a frame per range a by-address dispatch names | title pages under ray structures and probe rays (kernel if private, guard if view) | unknown, small MiB |
| `shadow.rs:4457` `merge_under_writes` | busy (shader-written) ranges behind flights | journal if `ahead` holds, else kernel or guard | small |
| `shadow.rs:789/814` `stale_pages` | diagnostics upcheck only, off in these runs | | 0 |
| `shadow.rs:5240` `update_filtered` | `VICTORY_KNOWN_WRITES=1` only, off | | 0 |

Meter definitions: `host.rs:8399-8422` prints `watch::asks()` (`watch.rs:1965-1984`).
- Askings and KiB are counted only for successful calls (`tally(0/1)`, `watch.rs:618-624`).
- ms is the time inside GetWriteWatch on all threads (`tally(11)`).
- Pages are the 4 KiB pages found written (`tally(12)`).

Gameplay medians [log, `modes.py`]:

| Meter | mode 0 | mode 1 |
|---|---|---|
| Kernel askings a frame | 225 | 224 |
| MB asked | 1,000 | 998 |
| ms in kernel askings | 2.8 | 2.8 |
| 4 KiB pages found written | 2,371 | 2,371 |
| Submitting thread: "asking the write watch" | 5.6 ms | 5.7 ms |
| ...of it "finding what to ask" (drain + gathering) | 2.2 ms | 2.2 ms |

`ask_once` proper is therefore about **3.4-3.5 ms** of the submitting thread. Most of the 2.8 ms of kernel time is in
it; the rest is journal notes under `journal_mut` (`watch.rs:690-696`, `949-958`), sorting, `ledger::outside` and
`published()`.

### 1.2 Which memory [log, `where.py`; code]

Only private `MEM_WRITE_WATCH` memory can answer:
- `XMemVirtualAlloc` adds `MEM_WRITE_WATCH` to every non-placeholder reservation (`hle\xmem.rs:145-155`);
- `wc_arena` maps the private parts of the 1,277 MB arena with `MEM_WRITE_WATCH` (`hle\xmem\wc_arena.rs:148-153`);
  only the 50 MiB window at +0x17d10000 is a section view;
- `XMemAllocDefault` watch blocks (`hle\xmem.rs:361-388`);
- our `upload::reserve` (`upload.rs:60-90`).

Placeholders and their views never answer: "placeholders cannot be watched" (`hle\xmem.rs:148-151`). Those are the
streaming CPU and GPU views (0x1_/0x5_), the 3,977 MB and 1,790 MB placeholders at 0x9b6000000 and 0xac2420000, and
the graphics reservation.

| 16 MiB bucket (asking counted at its first page, `ledger/wide.rs:1141-1150`) | MiB asked a frame, mode 1 | What lives there |
|---|---|---|
| 0xb36000000 | 188 | Our upload arenas 0xb362c0000 and 0xb366c0000 (`upload.rs:106` registers each as a title buffer). The **by-address directory** 0xb36ac0000+16 MiB (`memory.rs:227`). These merge with the 64 MiB arena and the arenas above it into one run (gaps <= 8 MiB). |
| 0xb37000000 | 125 | The **by-address arena** 0xb37ac0000+64 MiB (`memory.rs:396`, `ARENA` = 64 MiB at `:84`), refreshed **whole** by `bring_up` for every list that uses memory by address (`memory.rs:751-762`). [log]: "copied from 0xb37ac0000+0x4000000 ... 0.6-0.9x/frame". |
| 0x957, 0x95b, 0x95d, 0x95f, 0x973, 0x976, 0x987, 0x988, 0x990, 0x994 | 50-120 each (when listed) | The title's write-combined GPU arena 0x948a00000+0x4fd00000 (protection 0x2404 = WC + GPU r/w). Its buffers' copies appear in the log, e.g. 0x9891fdf00+0x17ebf00, 0x988780000+0xa7df00, 0x9915d2000+0x802000 and 0x973d5d900+0x600000, all "memory 0x20000" (private). |
| 0x904000000 | 1.4 | The cached GPU arena 0x900000000 (0x22004) |

The meter lists only the 8 busiest buckets, so the remaining ~10 % is not placed. By the listed buckets, own memory
is ~31 % of the MiB and the WC arena ~55-60 %.

### 1.3 Kinds of copy

| Kind | How it reaches the kernel |
|---|---|
| Placed textures | ~0: view memory, guarded (`texture.rs:1463-1468`). |
| Texture staging | 0: our D3D12 upload memory, not write-watched. |
| Vertex, index, constant and structured buffer copies in private memory | yes, through `ask_once` spans. |
| Windows outside buffers over private memory | yes, the same way. Windows over views are guarded. |
| Our upload and by-address arenas | yes. |

### 1.4 Why every frame

- Write watch has no notification: the only way to learn a write is to ask with `WRITE_WATCH_FLAG_RESET`
  (`watch.rs:599-607`).
- The title re-binds the same buffers every frame, so every submission's spans are asked again.
- `bring_up` refreshes the directory and every arena whole for every list that uses memory by address
  (`memory.rs:751-762`).
- A CPU-run title copy (`CopyMemoryToMemoryX`, `list.rs:1624-1644`) ends the standing asking. The step's
  `(dst, len)` is kept only in diagnostics builds (`host.rs:8085-8093`), and the code says "where is not known here"
  (`host.rs:8217-8221`). The flushes after it therefore ask again.

### 1.5 What the 2,200-2,500 written pages are

The kernel reports writes to private write-watched memory only. In that memory, today's writers are:

| Writer | Where | Told? |
|---|---|---|
| **Us**: copy-back of shader writes into GPU-written buffers ("25.8 copying back 24.2 MB" a frame, [log]) | direct landings `land.rs:614`, `shadow.rs:2688` | exact range in hand, not told |
| **Us**: by-address arena and directory updates | `memory.rs:631`, `:652` via `watch::wrote` | told only while `kept`, as WHOLE pages |
| **Us**: zeroing of each upload block handed out | `upload.rs:115` `write_bytes(at, 0, len)` | not told |
| **Us**: list copies at submission | `host.rs:8162-8165`, `host/place.rs:94-96` | `wrote`, WHOLE pages |
| **Title CPU**: the upload blocks it was handed | `list.rs:1807-1825` | — |
| **Title CPU**: WC-arena buffers | engine lock windows, VCRT memcpy, unannounced stores | — |
| **Kernel/DirectStorage**: address destinations and `ReadFile`/`fread` landing in private memory | `hle\dstorage.rs:1726-1742`, `hle\files.rs:538/573` | — |

DirectStorage **page** destinations (streamed textures and pool data) are written through our own section view
(`hle\xmem.rs:1156-1238`) into pages the title sees only at views, so no asking can ever report them. Decompression
output is the same bytes (zlib or BCPack decode straight into the destination, `hle\dstorage.rs:1546-1551`).

The only measured split is [sx] `F23 coverage per frame`, over pages found written in buffer copies' refreshes:

| Source | Share |
|---|---|
| Landing of shader writes | 22.5-23.0 % |
| "VIA ANOTHER VIEW" (a write of ours noted at another address) | 36 % |
| Arena C + heap (now told by the ledger) | 27 % |
| Lock windows | 4.7-4.9 % |
| GPU-only page, no writer known | 8 % |
| KERNEL: file/DirectStorage read | **0.0 %** |
| Unannounced title writes | 0.3-0.4 % |

So the remaining discovery is mostly **our own writes rediscovered** [inf: different build and console; the split by
region on this build is unmeasured, which is step 0 of the plan].

## 2. Where the exact range is known and dropped [code]

| Path | Known at completion | What happens to it | Where it is dropped |
|---|---|---|---|
| DS, address destination | `request.destination`, `len`. `hle\dstorage.rs:1730` `kernel_writing` before; after the fill, `:1738-1742`: `VICTORY_STREAM_NOTICE` on by default (`hle\xmem.rs:811-815`) → `kernel_will_write(dest, len)` | `lockmeter.rs:359-362` → `watch::writing` (`watch.rs:3091`): `pagekinds::ours`/`known`, opens guarded 64 KiB blocks, `descriptor::host::remapped` | No journal note (only `wrote` and `note_known` note). Private memory: the kernel finds it. Views: the block is unguarded and not clean, so the next `guard()` says WHOLE (`watch.rs:1327`). |
| DS, page destination | exact title-address byte runs: `shown_at`, "byte for byte, not by whole pages" (`hle\xmem.rs:1240-1281`) | `pages_written` (`hle\xmem.rs:1290-1301`) → `kernel_will_write(at, bytes)` per run, **after** the bytes. [log]: "0 DirectStorage writes into physical pages" because `stream_notice` bypasses `title_memory_written` | as above |
| DS read retry | `hle\dstorage.rs:1710` | `kernel_will_write` | as above |
| `ReadFile` / `fread` | `hle\files.rs:538`, `:573` → `kernel_writing` → `KernelWrite::drop` (`watch.rs:3150-3165`) | `ours`/`known` over the range **rounded to 64 KiB** (`:3152-3156`) | no journal |
| `title_memory_written` | `watch.rs:3213` | plain reads return before the guards unless `VICTORY_PAGE_WRITES` has bit 4 (`:3229-3231`) | no journal |
| `XMemMapPhysicalPages` / `Scatter` / unmap | `(address, 64 KiB, section, offset)`: `hle\xmem.rs:3306`, `3341-3342`, `3351-3352`; `REMAP_SAME` → `kernel_will_write(base, n*PAGE)` (`:1760`) | `title_memory_unmapping` drops the guards (`watch.rs:3772-3798`); `title_memory_remapped` opens (`:3757-3765`); `title_memory_view` → `views_mapped` unguards the other views (`inplace.rs:516-551`, `watch.rs:3252-3279`) | becomes a 64 KiB "not clean" bit |
| Direct landing | `watch::landing(from, to-from)` **before** (`watch.rs:2370-2388`); after: `knownwrites::landed` (`land.rs:668`, `shadow.rs:2683`) | `writing` | no journal note; other copies rediscover it. `landed_beside` does note parts (`watch.rs:2430-2450`). |
| List copy at submission | `watch::wrote` (`watch.rs:1119-1139`) | WHOLE pages, and only `if j.kept` (`:1123`) | 64 KiB |
| `CopyMemoryToMemoryX` on the CPU | `list.rs:1636`, `(dst, len)` | `ask_once_end()` (`host.rs:8219-8221`) | the whole asking stops standing |
| Upload hand-out / zeroing | `list.rs:1815-1824`, `upload.rs:115` | nothing | kernel |
| Every one of ours | `pagekinds::ours` (`pagekinds.rs:79-92`) → `ledger::ours` (`ledger.rs:455-480`) | `each_exempt` keeps pool and D/E runs only | **here**: the single exact chokepoint, filtered away |

## 3. GPU_ONLY and KNOWN_WRITES

**`VICTORY_GPU_ONLY`** (`pagekinds.rs:20-33`): `0` off, `verify`, `1`.
- What it covers: ranges whose every 64 KiB page the title's table `[0x1471bfb08]` calls GPU-only (`:355`), with no
  real second view (`verdict`, `:496`).
- `exempt_asked` (`:538`), called from `writes_since` (`watch.rs:1269-1275`), answers from the journal.
- Texture refreshes answer "unchanged" on known events (`texture.rs:1428-1435`).
- Events go through `known` (`:594`) to `note_known` (WHOLE pages, `journal_mut`, `watch.rs:1383-1405`).

So it covers **streamed textures and GPU-view windows on GPU-only pages**, which is view memory: guard askings, guard
arms and texture hash turns, never kernel askings.

**`VICTORY_KNOWN_WRITES`** (`knownwrites.rs:1-41`): a 64 KiB dirty filter in front of `update_tracked`
(`shadow.rs:5074-5079`, `5160`).
- `spared` (`:984`) excludes the heap and arena C (`P_HEAP`, `:842`) and the streaming regions (`P_STREAMING`, `:853`).
- It never shrinks `ask_once`, whose spans are gathered at `host.rs:6233-6250` before any refresh runs.

**Settings.** Neither switch is in `bench-seriess-5080-gameplay-wide-on-ab2\env.txt`, and no `env.txt` under
`victory-scarlett-5080-runs` sets either.

**Share spared:**
- today: **0** of the 1 GB;
- if both were on: still **about 0** of the kernel GB;
- GPU_ONLY would spare part of the texture side: 0.7 ms of texture asking a frame, and some of the 24.5 MB a frame
  hashed [log].

**Leftovers after the ledger** (mode 1, per frame):
- kernel: ~1,010 MiB (own ~31 %, WC arena ~55-60 %, other ~10 %);
- faults: 213 "elsewhere" (the CPU streaming view), 55 in the 32 MiB below the buffer (descriptor regions A/B,
  hook 0x144ecc830, a separate class), 5 D/E holes;
- 23-25 blocks made read-only elsewhere.

## 4. Design: a told path for streamed and own memory

### 4.1 Shape

Add `ledger/told.rs`, a third region set beside `wide`. Reuse:
- the per-thread rings, `drain`/`drain_again` (`host.rs:6222`, `6054`, `6065`);
- segment publishing, and the per-copy `View` with `clean` and `take`;
- `Shadow::update_exact`/`take_told`/`compare_in` (`shadow.rs:4863-5057`): compare told bytes with the CPU side and
  send only the lines that differ.

Routing goes by address through `ledger::split`/`untracked`/`outside`/`cut_busy`/`exempt_block`
(`ledger.rs:183-258`, `145`). Those already remove exempt memory from:
- `ask_ahead`, `ask_rest` and `ask_once_guarded` (`watch.rs:654`, `892`, `974`);
- `writes_since` (`:1250-1260`);
- `guard` (`:2562-2564`) and `protect_alias` (`:2727`).

The fixed `EXEMPT` (`MOST` = 4, `ledger.rs:98-101`) is too small. Give the told set its own list of up to 64 ranges,
registered at reservation time, and checked with Relaxed loads like `wide`.

### 4.2 Classes and producers

**own**: upload arenas, by-address directory and arenas.
- Allocate all of it from **one** reservation (`upload::reserve` carves from it), so the class is a single range.
- Producers:
  - hand-out `[at, at + size)` in `allocate_upload` (`list.rs:1815-1824`), kind ALLOC, held until the owning list's
    submission has drained;
  - the zeroing in `Upload::new` (`upload.rs:115`), kind ours;
  - `memory.rs:631` and `:652` (already exact, after the write), routed to the ledger.

**wc**: the title's WC arena, registered by `wc_arena::map` (`hle\xmem.rs:156-167`), less its shared window.
- Producers:
  - direct landings, told **after** at `land.rs:668`/`shadow.rs:2683` (kind AFTER), and `landed_beside`
    (`watch.rs:2408`);
  - list copies (`watch::wrote`, after);
  - `CopyMemoryToMemoryX` steps (carry `(dst, len)` in every build, tell after `work()` at `host.rs:8216`);
  - DS address destinations (`hle\dstorage.rs:1738-1742`, after);
  - `KernelWrite::drop`;
  - engine lock windows from `hle\..\lockhook.rs`: told `[R+0, R+0 + R+0x18)` at unlock, AT_WRITE at lock;
  - the title's `memcpy`/`memmove`/`memset` IAT stubs (`ledger.rs:1712-1884`), with their `[lo, hi)` test widened to
    the arena.

**stream**: the streaming CPU and GPU views, from lockhook's `VIEW_CPU`/`VIEW_GPU`/`VIEW_LEN` at 0x149e1dac0..d0, and
the 0x2004 and 0x2404 placeholders.
- Producers:
  - DS page destinations (`hle\xmem.rs:1294-1300`, exact runs, after);
  - mapping changes as whole 64 KiB pages after the change (`title_memory_remapped`, `title_memory_view`), and
    unmapping before;
  - landings beside;
  - Bink planes, through a hook at 0x14442f760 (re-other-uploads.md section 4);
  - engine lock windows whose `R+0` lies in the CPU view.
- The GPU view is 0x801 (CPU no-access plus a GPU bit), so the title's CPU cannot write it on the console [inf]. Its
  only writers are ours, DS, and title stores through the CPU view.

Timing rule: tell only after the bytes are in, or tell before with the AT_WRITE hold of 2 drains. Every DS tell
happens inside `execute()`, before `finish` marks the status complete (`hle\dstorage.rs:1470-1488`), so the title
cannot bind the data before the tell is in a ring.

### 4.3 Consumer

- `Shadow::update_free` already routes exempt pieces to `update_exact` (`shadow.rs:4850-4851`). Add a `told_piece`
  branch, as `wide_piece` has (`:4865`).
- `nothing_new` comes from `View::clean`.
- `merge_under_writes`: replace `cut_busy`'s "settle if anything told is pending" (`shadow.rs:4425-4430`) with
  "merge exactly the pending runs ∩ busy". Otherwise every landing under a busy range in the WC arena causes a settle.
- Textures (`texture.rs:1416-1586`): if `[memory, memory + read)` lies wholly in told memory, the texture is
  "unwritten" iff no told run met it since `fill_began`. No `writes()` call, no guard, no hash turn
  (`HASH_EVERY`, `:1470`). Otherwise detile as today. This is the GPU_ONLY branch at `:1428-1435`, keyed on told
  memory instead of the F24 table.
- In mode 1 the told class is never guarded or asked, and its blocks are never noted. `MEM_WRITE_WATCH` stays on its
  memory, so the verify mode and a fallback can ask again.

### 4.4 What makes it unsafe, and the verify mode (runs first)

**Unsafe means** a CPU write into told memory that no producer tells, landing in bytes a copy hands to the GPU:
- own: a title write to an upload block after its list was submitted;
- wc: title stores outside lock windows and outside the hooked imports. [sx] puts "TITLE, not announced" at 0.3 %;
  the writer is unknown;
- stream: title stores through the CPU view into GPU-read bytes: Bink planes, CPU-locked textures, unknown others.
  The ~90 % refcount and flag writes are harmless to the GPU, but today they are what makes copies re-take blocks;
- a fill more than `hold()` drains after its ALLOC tell.

**`VICTORY_TOLD=verify`** (with `VICTORY_TOLD_CLASSES=own,wc,stream`, default all):

1. **Registration.** Same as mode 1, logged: `told: class C [a, b) ...`. Producers push and drains publish exactly as
   in mode 1, so their cost is measured too.
2. **The old path stays whole**: kernel askings, guards, journal and copies, nothing exempt.
3. **Per-part stamp.** Each 4 KiB part of a told region gets `last_checked` (u32, the drain number). It lives in a
   lazily allocated two-level table: 1.3 MB covers the WC arena, and stream pages are allocated only once a copy
   took them.
4. **MISS_K** (private memory). In `kernel_written` (`watch.rs:626-633`, beside `ledger::asked_kernel`), for each
   found part in a told region: if no published run since `last_checked` meets it, count a miss (bytes, class,
   16 MiB bucket, sample address); then set `last_checked`.
5. **MISS_G** (views). In `guard()`, a block found written (not clean or BESIDE, `watch.rs:2555-2559`) with no tell
   since its last take is a miss. The block's last fault RIP comes from `lockmeter::fault` (`lockmeter.rs:366-375`).
6. **Fault classes.** The fault handler already calls `ledger::faulted(at, rip)` with the exact address
   (`watch.rs:4286-4290`). For each fault in a told class, record the class, the RIP (image and offset,
   `titlewrite::place`) and relevance:
   - **relevant**: the byte lies inside a live texture's `[memory, memory + read)`, or a sized window or buffer ask;
   - **ambiguous**: it lies only inside an unsized window ask (root view to the cell end);
   - **cpu-only**: inside no copy's range.
7. **Writers of MISS_K.** Private memory gives no fault, so use the existing F23 probes (`watch.rs:3911-3940`,
   `lockmeter.rs:987`). At a drain, up to 32 of the last drain's missed 64 KiB blocks go read-only for one frame; the
   first write records its RIP and the block is unprotected. RIPs fall into: victory.exe (a producer of ours missing),
   the title exe (function via `fault-sites\tools\pe.py`), VCRUNTIME (a hook gap), Bink2Scarlett, or another DLL.
   Our own writers must cancel a probe before writing (`readprobe::cancel`, as `unguard` does at `watch.rs:3050`).
8. **LATE**: a part told at drain d and reported again after `d + hold()` with no newer tell (a late fill).
9. **A line every 5 s per class**:
   `told verify C: kernel parts P (told T, MISS_K M), guard blocks B (MISS_G G), faults F (relevant R / ambiguous A /
   cpu-only Q), late L, ring lost X, top writers ...`

**Gate to `1`, per class:** MISS_K = MISS_G = relevant = LATE = 0 over at least 3 scenes of 5 minutes or more:
- gameplay;
- a fast-travel or streaming burst;
- a Bink movie.

For stream, "ambiguous" must also resolve to the refcount and flag RIP set (0x144dd1d70, 0x144e4e3b0, 0x144f38b80,
0x144dd1ca0, 0x144e9d290, the leaves), or be told.

**Mode-1 safety net** (diagnostics): compare 1 told page in 256 per refresh, title against the CPU side, as
`update_filtered` does at `shadow.rs:5190-5216`. A difference with no tell is logged, and the class drops back to the
old path, with one asking of its whole range (as `wide` does on its switch).

## 5. The ~213 "elsewhere" faults

**What the books show** [book, `alias2.py`-`alias4.py`]:
- All CPU-view (0x1_) faults land on blocks that have Alias records (177 of 177 and 182 of 182).
- The guard asking after each alias record lies in the streaming **GPU view**, for all faults in both books. Asks of
  16-63 blocks account for 1,979 and 2,022 of the faults.
- Every such ask lies inside one 4 MiB cell, and 60-64 % end exactly on the cell line. In book 0: 1,924 asks over 237
  distinct ranges, finding 2,347 blocks written against 2,308 faults, so about one re-take per fault.

**Why these pages are guarded [code]:**
- A window outside buffers over the GPU view is guarded at 64 KiB: `guard` (`watch.rs:2494-2607`, blocks at `:2504`).
- `protect` → `cover` → `protect_alias` makes every other view of the page read-only, including the CPU view
  (`:2659-2668`, `2691-2769`; `VICTORY_VIEW_GUARD` defaults on, `:2675-2678`). A write there "is this memory
  written, and only a fault can say so".
- The windows are 4 MiB (`shadow.rs:6907`), and unsized asks keep that grid and read "from its address to its
  window's end" (`:6913-6916`, `7112-7113`). [log] shows 637 of 761 windows asked without a length.
- With `VICTORY_STORE_BESIDE=1` the fault handler does the store beside the guard (`watch.rs:4297-4304`,
  `titlewrite.rs:334-394`), so the block stays guarded and every refcount write faults again.
- `put_beside` sets BESIDE on **every** view (`watch.rs:1782-1787`). The GPU-view window then re-takes the whole
  64 KiB block at its next refresh, although the GPU never reads a refcount.

**Narrowing, and what blocks each option:**
- **4 KiB protection.** VirtualProtect on views works per 4 KiB. Everything else is per 64 KiB:
  - `BLOCK = PAGE` (`watch.rs:1546`);
  - the `Bits` and `Blocks` sets (`:1572`, `2000`);
  - `protect_here`/`protect_alias` (`:2780`, `2750`), `open`/`unguard` (`:2886`, `3045`);
  - the WHOLE answers (`:1327`);
  - `elsewhere`, which works per physical page (`:1143`).

  It helps only if the refcount parts lie outside every copy's asked parts. Unsized asks cover whole cells, so it
  needs trimming as well. Rewrite size: large.
- **Trimming windows.** `VICTORY_WINDOW_KB` and `VICTORY_WINDOW_TAILS` exist (`shadow.rs:6920-6963`). Both are off
  and untested on this base, and memory-audit.md flags a UI risk. Unsized root views cannot be trimmed: the read
  extent is unknown.
- **Exempting the CPU-view aliases.** Skip `protect_alias` for CPU streaming-view blocks once verify (4.4, class
  stream) shows that every CPU-view fault is cpu-only or told. This is the cheapest change: one region test in
  `protect_alias`, plus BESIDE not set on the GPU view. It removes the faults, their re-arms and the 64 KiB re-takes
  together. What blocks it today is only the missing proof, plus the Bink and locked-texture producers.

## 6. Ranking (submitting thread, per frame; ranges are [inf] from the meters above)

| # | Proposal | What it removes | Submit ms | Other threads | Risk |
|---|---|---|---|---|---|
| 1 | told **wc** | ~55-60 % of the kernel MiB, those copies' `copy_stale` walks and journal notes, and part of "title bytes under flights' writes" (2.2-2.3 ms) | 1.0-2.0 | – | medium-high: no fault in private memory (probes needed); GPU-written buffers; `cut_busy` must merge, not settle |
| 2 | told **stream** + no CPU-view alias guards | 213 faults, their re-arms (23-25 blocks), ~213 × 64 KiB BESIDE re-takes, GPU-view guard asks (~51 a frame in the book), texture guard asks (0.7 ms) and hash turns (24.5 MB a frame) | 0.5-1.5 | title threads 1-3, workers 2-4 | medium: Bink, locked textures; verify is exact because the guards stay |
| 3 | told **own** | ~31 % of the kernel MiB (0xb36, 0xb37) and the whole-arena refresh walks | 0.5-1.2 | – | low: only our code and handed-out blocks write it |
| 4 | `VICTORY_GPU_ONLY=verify` then `1` (exists) | texture guard asks and hashes on GPU-only pages | 0.2-0.8 (overlaps #2) | workers | medium: never run on this build |
| 5 | told `Step::Run` | re-asks after about 75 CPU copies a frame | 0.2-0.5 | – | low |
| 6 | 4 KiB guards, trimmed windows | part of #2's faults | ? | ? | high |
| 7 | `VICTORY_KNOWN_WRITES=1` | none of `ask_once` | ~0 | – | medium |

The ceiling for #1, #3 and #5 together is `ask_once`'s 3.4-3.5 ms plus walks. The kernel cost follows the pages
found more than the MiB walked, and their split by region is unmeasured, hence step 0.

## 7. Build plan

**Step 0: census** (`VICTORY_ASK_CENSUS=1`, diagnostics only, no behaviour change).
- Count every `kernel_written` call by caller (a thread-local tag set by: `ask_once`, flush `ask_ahead`,
  `writes_since`, texture, `memory.rs`) and by class (own, wc, cached, other private): calls, MiB, 4 KiB pages
  found, µs; and `ask_once_end` calls by cause.
- Verify-first rule: none needed. Run the ab2 environment once; the result picks the order of steps 3-5.
- Files: `watch.rs` (`kernel_written`, `ask_*`), `ledger/wide.rs` (`class_of` gains own and wc), `host.rs` (the
  line).

**Step 1: told Run steps** (`VICTORY_RUN_TOLD=verify|1`).
- `DeferredWork` carries `(dst, len)` in every build. After `work()`, call `watch::wrote(dst, len)` and push the tell;
  `ask_once_end` stays for `defer()` without a range.
- Verify: keep `ask_once_end`; count kernel parts found outside `[dst, dst + len)` in the refreshes that follow.
- Files: `host.rs` (8076-8100, 8208-8221), `list.rs` (1636).

**Step 2: told infrastructure plus every producer, verify only** (`VICTORY_TOLD=verify`,
`VICTORY_TOLD_CLASSES=own,wc,stream`).
- Infrastructure: `ledger/told.rs` (range list of 64, store, View state, segments); `ledger::ours` routes told
  ranges; `split`, `outside`, `untracked`, `cut_busy` and `exempt_block` learn the told set (all off in verify).
- Producers: `upload.rs` (one reservation, zeroing tell), `list.rs` (`allocate_upload` ALLOC tell), `memory.rs`
  (631, 652), `land.rs` (668), `shadow.rs` (2683), `watch.rs` (`landed_beside`, `wrote`, `KernelWrite::drop`,
  remapped, view), `hle\dstorage.rs` (1738-1742), `hle\xmem.rs` (1294-1300), `hle\..\lockhook.rs` (unlock tell),
  `ledger.rs` (IAT stub range widened), and a new Bink plane hook in `victory-hle`.
- Checks per 4.4: MISS_K in `kernel_written`, MISS_G in `guard()`, fault classes in `ledger::faulted`, F23 probes for
  MISS_K writers, LATE, the 5 s line.
- Files: the above, plus `watch.rs` (`kernel_written` 626, `guard` 2555, fault handler 4290), `lockmeter.rs`
  (probes).
- Verify-first rule: this step *is* the verify. Run 3 scenes (gameplay, streaming burst, Bink) of at least 5 minutes
  each; the gate per class is in 4.4. No mode 1 code ships in this step.

**Step 3: own, mode 1** (`VICTORY_TOLD_CLASSES=own`, with `VICTORY_TOLD=1`).
- Gate: own clean in step 2.
- Turn on the told branch of `update_free` (`shadow.rs:4850`) and `View::clean` in `nothing_new`, and drop the own
  range from `ask_once` (through `ledger::outside`). `bring_up` (`memory.rs:751`) stops refreshing whole.
- A/B with `VICTORY_AB=5,VICTORY_TOLD`; grep `told: on` before scoring, then score.
- Files: `shadow.rs`, `ledger.rs`, `ledger/told.rs`, `memory.rs`.

**Step 4: stream, mode 1** (`VICTORY_TOLD_CLASSES=own,stream`).
- Gate: relevant = 0 and ambiguous explained in step 2.
- Changes:
  - `guard` and `protect_alias` refuse told stream blocks (`watch.rs:2562`, `2727`);
  - `put_beside` leaves told views out (`:1782`);
  - texture told branch (`texture.rs:1428-1487`);
  - safety-net compare on.
- A/B as in step 3. Also read the "elsewhere" faults on the where-meter: expected to go from about 213 to about 0.
- Files: `watch.rs`, `texture.rs`, `shadow.rs`, `ledger/told.rs`.

**Step 5: wc, mode 1** (`VICTORY_TOLD_CLASSES=own,stream,wc`).
- Gate: MISS_K = 0, with probes on, in step 2.
- First replace the settle in `cut_busy` (`shadow.rs:4425-4430`, `ledger.rs:239-258`) with an exact merge of
  pending ∩ busy against the snapshot.
- A/B as above. Watch "title bytes under flights' writes" and the settle count.
- Files: `shadow.rs`, `ledger.rs`, `ledger/told.rs`, `host.rs` (`settle_stale`).

**Step 6, optional, only if step 4 is not built** (`VICTORY_GPU_ONLY=verify` then `=1`, no code): gate "missed 0"
on its 5 s line (`pagekinds.rs:330-336`). **Ship rule per step:** picture right in on-phase captures, no crash,
on-minus-off median of 0.3 ms or more over at least 20 pairs; a class whose safety net fires goes back to verify.
