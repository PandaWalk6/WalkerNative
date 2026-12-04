# GDK reference check: sections 1-6 against our code (read-only study, 2026-12-01)

The document checked is `user-reports/gdkx_scarlett_compat_reference.md`, an **unverified** compilation. Its quotes and header line numbers cannot be checked here. Our code is the `integrate` tree, `candidate-5080-integrate/crates`. Unless a path says otherwise, it is under `victory-gpu/src`. "inferred" means no log or number backs the claim.

Runs used as evidence (diagnostics builds, VICTORY_THIN=1, VICTORY_NATIVE_UPLOADS=1):
- `bench-pl-pace-1/stderr.log`, written "pl-pace": sync shapes, XMem shapes, barrier counts, DirectStorage queues.
- `bench-cc-pass-s-city/stderr.log`, written "pass-s-city": VICTORY_PASS_TIMES per-command counts.

Nothing in the document is addressed to us as an instruction. Its "rules" are treated below as suggestions.

## Table

| # | Claim (short) | Verdict | Where in our code / evidence | What it could cost us |
|---|---|---|---|---|
| 1.1a | Console PRESENT = 0x100000; strip it before PC barriers | NOT HANDLED, probably not met | `host.rs:23-33` `pc_state`/`texture_state` keep bits up to 0x01ff_ffff, so 0x100000 would pass. But the title's state transitions (incl. back buffer -> PRESENT at frame end) are batched and sent as **barrier groups** (+0x490; `ghidra/ghidra-findings-2.md:428,441,458`), whose content we ignore. The legacy `barrier` (0xd0) is used ~9/frame, on buffers. | None seen. A debug-layer run (VICTORY_D3D12_DEBUG) would tell whether a legacy transition ever carries 0x100000. |
| 1.1b | Strip RT_AS 0x400000 on textures | NOT HANDLED, not met | Same lines. Rays are off. | None today. |
| 1.1c | Enforce a single write state | NOT HANDLED, mostly moot | Before-state is our own tracked state (`list.rs:913-923`, `host.rs:7924-7949`). `legal_for` strips only the bits flags forbid (`host.rs:12718-12731`). | CANNOT TELL; the debug layer would tell. |
| 1.2a | Transition: mask flags to 0x3, BEGIN_ONLY is a no-op | HANDLED | `list.rs:907-923` drops BEGIN_ONLY halves and sends flags 0. | - |
| 1.2b | UAV barrier: drop BEGIN_ONLY, flags 0 | NOT HANDLED | `list.rs:938-951`: kind 2 is `..*b`, so the title's flags reach PC unchanged. | If the title sets 0x10000 or split flags on a UAV barrier: invalid barrier (debug error or dropped). Not seen (inferred rare: legacy barriers ~9/frame). |
| 1.2c | Aliasing barrier: flags 0 | NOT HANDLED | `list.rs:925-937`, same `..*b`. | Same as above. |
| 1.2d | Twin of a depth texture needs its own UAV barrier | HANDLED, differently | `list.rs:942-948` names the colour twin instead of the depth texture (the host depth texture has no UAV). | - |
| 1.2e | (beyond the doc) enhanced barrier groups | NOT HANDLED: content ignored, **one global UAV barrier per call** | `list.rs:2459-2488`. The thin path keeps only the count and replays with a null pointer (`list/thin.rs:872-874, 1044`). Counted ~**860 a frame** in gameplay ("waits for every earlier shader write, per frame: 860 for the title's barrier groups, 9 for its barriers on buffers", pl-pace:77011; this counter also includes the ~1 sync a frame). | Card time and pacing: the largest barrier item. See "Barrier groups" below. |
| 1.3a | Do not turn every FlushPipelineX/SyncTop/BottomOfPipeX into a global UAV barrier | NOT HANDLED, **cost ~nil** | Syncs are list slots 129/130 (0x408/0x410; newer titles 0x418/0x420), `list.rs:2639-2641`, thin `list/thin.rs:753,1175-1176`. `sync()` at `list.rs:1800-1833` ignores flags/control/address/size and records one global UAV barrier: no wait, no flush of our queue, no submission split. It also ends an indirect clamp batch that wrote (`draw.rs:6370-6375`). The title calls it **~1 per frame** ("title-sync 0.0 ms in 1", pass-s-city:77240), in 5 shapes in all, every one with address 0 and size FLUSH_RANGE_ALL (pl-pace:70-73, 373): flags 0x100000 / 0x700000 (control 0), 0xc380 / 0xc280 (control 0x20000), 0xc3c0 (control 0x80020000). The comment at `list.rs:1793-1797` says the BVH builder has no other wait between its stages. | ~0. Filtering would save ~1 barrier a frame. |
| 1.3b | ICACHE/KCACHE/PFP_SYNC_ME are cache-only: filter them | NOT HANDLED, **would save nothing** | No observed shape is cache-only by the doc's own list. 0xc380/0xc3c0 contain VCACHE 0x100, which the doc says needs a barrier. 0xc280 = KCACHE 0x80 + 0x200 + 0x4000 + 0x8000, and the doc does not name those bits. 0x100000/0x700000 are bits the doc does not list at all. | - |
| 1.3c | FlushPipelineX at slot 67 (older) / 69 (newer) | NOT APPLICABLE | Neither slot is in our tables (`list.rs:2577-2643`), so the call would log "method not implemented". In pl-pace the only list slot reported is 0x1a8 (ClearUAVUint), never 0x218/0x228. | - |
| 1.4 | Wait32/64BitValueX must apply MaskValue | NOT HANDLED, probably harmless | `wait_value`/`wait_value64` take `(address, comparison, reference)` only (`list.rs:2448-2457`, `list/thin.rs:751-752`). MaskValue (5th argument, on the stack) and Flags are never read. `holds_for` compares the full value (`list.rs:2347-2363`). A wait cuts the host list into parts (`list.rs:413-441`, `queue.rs:97-114`). Observed: 64-bit `>=` on counters, e.g. ref 0x1198 / 0xfd4 (`captures-pl-pace-1/frame-4500-ops.txt:4,15,30`). | If a mask is ever not all-ones: a wait met late or never. Then the present forces it (`queue.rs:122-130`) and we get a hitch. CANNOT TELL; logging the 5th argument once per shape would tell. |
| 1.5a | Queue table has 38 slots (WaitX at 37) | NOT HANDLED, not met | `queue.rs:1302-1314`: 36 entries. In the newer layout, 0x120/0x128 lie past the table. pl-pace reports queue slot 0xb8 missing (suspend/resume), not these. | A call there would jump through whatever follows the static table: a crash. The title never does it (it runs). |
| 1.5b | +2 marker shift in newer titles | HANDLED | `queue.rs:1291-1300` (from 0x70), lists at `list.rs:2645-2654` (from 0x1d8). | - |
| 1.5c | Signal2X carries sync params | HANDLED (ignored, at no cost) | `queue.rs:720-730` signals plainly. `execute_x` ignores token and flags (`queue.rs:717-719`). | - |
| 2.1a | Heap type 4 (sampler unbounded) | NOT HANDLED, not met | `descriptor.rs:848-850`: `increment(4)` is None, so `create_heap` returns E_INVALIDARG (`descriptor.rs:1896-1899`). | A title using it would get no heap. |
| 2.1b | RTV stride is 112 B | HANDLED by our own size | We report 128 for RTV/DSV through `increment_size` (`descriptor.rs:846-855`), and the records fit in 112 (`descriptor.rs:868`). The title asks us rather than hard-coding. | - |
| 2.1c | GPU-visible heaps are write-combined with no cached read alias | NOT APPLICABLE as a cost | We never read descriptor heaps back for the title. The per-frame pass (`descriptor.rs:358-440`) reads what the **title wrote** with plain stores, found by write watch: 1,300-14,400 raw slots a frame per the comment at 362-365. The doc's point does not remove that need. Our writes into title heap memory (`record`, `copy_simple` at `descriptor.rs:1790-1813`) exist because the title copies records as bytes. | Nothing to stop. |
| 2.2 | STRIDED_TYPED (0x2), stride > 2048 or not a multiple of 4 | NOT HANDLED, not met | Structured views become raw windows (`descriptor/host.rs:4300-4314`). A typed view with a stride, or an odd stride, is refused and left null (`descriptor/host.rs:4182-4204`, 4332-4343; counter REFUSED_VIEWS). "buffer view the host would refuse" does not appear in pl-pace. | Null view, so a wrong picture, if ever used. |
| 2.3 | Address modes 6/7/8 | HANDLED (differently) | API samplers: 1-5 pass, anything else becomes CLAMP (`sampler.rs:85-91`). Hardware S# half-border modes map to the nearest mode (`victory-shader/src/emit/sampler.rs:52-54`). The doc's map is 6 -> BORDER, 7/8 -> MIRROR_ONCE. | Possible edge-texel differences (inferred, small). |
| 2.4 | PSO subobjects 25-29 and 100-102 | NOT HANDLED, not met | `pipeline.rs:736-762`: an unknown type stops the walk ("pipeline subobject of unknown size", 786-793). It does not appear in pl-pace. AS/MS = 23/24 agrees with the doc. | The rest of that stream would be ignored. |
| 2.5 | Indirect argument types 100-109 | PARTLY | Only one-argument signatures run. Type **105** is treated as a dispatch (`list.rs:2221-2229`); anything else is dropped with a log (`list.rs:2241-2254`). The doc says DISPATCHX = 104, so one of us has the number wrong. | Dropped indirect work if PADDING or multi-argument signatures appear. pl-pace drops one signature (`[[2,9,0,0]]`, an unrelated case). |
| 3.x | Ray tracing | see the separate section | | |
| 4 rule 1 | XMEM_MAPPABLE -> MEM_RESERVE_PLACEHOLDER + MapViewOfFile3 | HANDLED, keyed on the page kind and not on the flag | `victory-hle/src/modules/xmem.rs:125-141` (64 KiB reserve without commit becomes a placeholder), `xmem.rs:3541-3557` (MapViewOfFile3 with MEM_REPLACE_PLACEHOLDER). Our trigger also covers the GPU view, whose flags are 0x3 with **no** 0x20 bit. | - |
| 4 rule 2 | No write watch on XMEM_CPU / GRAPHICS_NOACCESS / read-only memory | NOT HANDLED, small | `xmem.rs:146-155`: every committed reservation at an address of our choice gets MEM_WRITE_WATCH, including CPU-only memory (flags 0x181, protect 0x4, 20 + 13 MB; pl-pace:27, 744). Placeholders (the views) are never watched. | Small (inferred): watching costs mainly when a range is asked, and only ranges copied to the card are asked. |
| 4 rule 3 | Skip copy-back for GRAPHICS_READONLY (0x1000) | NOT APPLICABLE | The title asks for 10 protection shapes (pl-pace "title memory asked for as protection"): 0x4, 0x801, 0x22004, 0x2404, 0x42404, 0x1, 0x2004 (several kinds and flags). **None has 0x1000.** | Saves nothing for this title. |
| 4 rule 4 | Separate MEM_DECOMMIT from MEM_RELEASE | PARTLY | `xmem.rs:4572-4591`: both call `title_memory_freed` (right for content). But a partial decommit drops the **whole** write-combined record (`shadow.rs:2421-2431`; test at 8283-8287). WC is re-registered on commit only if that commit's protect has 0x400 (`xmem.rs:227-229`), while the doc says WC is fixed at reserve time. | If the title decommits inside a WC range, the WC-specific paths (`wc_bar`, `shadow.rs:7704`) stop applying there: more copy-back (inferred). CANNOT TELL whether it happens; a log of decommits inside WC ranges would tell. |
| 4 rule 5 | PAGE_READONLY + GRAPHICS_READWRITE is disallowed | NOT APPLICABLE | Not among the 10 shapes. | - |
| 4 (a) | What the title tells us and what we keep | see the XMem section | `xmem.rs:99-236, 881-980, 1742-1820` | |
| 4 (c) | XMemMapPhysicalPages and aliasing | HANDLED as real shared views, no copies | One pagefile-backed section per `XMemAllocatePhysicalPages` call (`xmem.rs:881-980`). Each mapping is a MapViewOfFile3 view of consecutive slices into the placeholder (`xmem.rs:1742-1820, 3509-3584`), PAGE_READWRITE whatever the reservation said (`xmem.rs:3553`). The GPU's page-mapping copies map the same section pages at the GPU view (`map_alias`, `xmem.rs:1965-2051`). VICTORY_SOFT_VIEWS (off by default, `xmem.rs:3826-3844`) is the only path that keeps copies instead. | - |
| 5.1 | REALTIME = 2; clamping breaks realtime queues | NOT HANDLED, **no effect here** | `victory-hle/src/modules/dstorage.rs:1015-1017` clamps -1..1, so 2 shares HIGH's class (COST at 609-611). The title makes **17 queues, all file queues at priority 2** (pl-pace "dstorage: queue source=0 capacity=4159 priority=2"), all in one class. | None while every queue has the same priority. |
| 5.2 | Physical-page destinations; capture the page array at enqueue | HANDLED; the doc's capture rule is **wrong for this title** | Written in place through the section window, or buffered (`dstorage.rs:1716-1829`). The title fills its page lists in its own submit, **after** enqueue (`dstorage.rs:1385-1395`), so we read them at run time (`dstorage.rs:1841-1870`). A list captured at enqueue would hold stale pages. | - |
| 5.3 | Query / EmptySlotCount / CancelRequestsWithTag | PARTLY, not called | One free slot is kept (`dstorage.rs:1415-1416`). Query (0x58) and cancel (0x38) are `missing` (`dstorage.rs:1874-1887`). The comment there says the title calls 0x18, 0x20, 0x30 and 0x40 only. | - |
| 6.1 | Formats 189/190/191 | PARTLY | Sizes are known (`resource.rs:132-150`). No PC stand-in: `pc_format` passes them through (`resource.rs:246-255`), so a host texture in one of these formats would fail. | CANNOT TELL whether the title uses them; a failed host texture would log it. |
| 6.2 | Swizzle modes, RT default 64KB_R_X, XGTextureAddressComputer vtable | HANDLED (vtable partly) | `resource.rs:152-175` (layout 0x100 \| mode; render targets default to 64KB_R_X). XG vtable: `victory-hle/src/modules/xg.rs:584-597`, with 0x60 marked "tiled resource?" and unused. | - |

**Item 1.4, measured (2026-12-01, engineer W, run vw-log1-s-city, VICTORY_WAIT_LOG):** every wait the title records in the city is Wait64BitValueX, comparison 7 (>=), and its 5th stack slot is a 32-bit 1 (high half and 6th slot are leftover stack), not a 64-bit MaskValue.
So item 1.4 is CLOSED with no fix: applying that slot as a mask would break every counter wait. Details: value-waits.md.

## Barrier groups (the item that matters for card time)

**What a call carries.** `(group count, groups)`. Groups are 16 bytes `(type, count, pointer to barriers)`, and buffer barriers are 40 bytes (`list.rs:2656-2658`). Both sizes equal the PC's `D3D12_BARRIER_GROUP` and `D3D12_BUFFER_BARRIER` (SyncBefore, SyncAfter, AccessBefore, AccessAfter, pResource, Offset, Size), so the layout is probably the PC's (inferred). Texture-barrier size and the console's access-bit values are not confirmed. On PC, global, texture and buffer barriers all begin with the same four words (sync before/after, access before/after). What goes in: the title's resource-state transitions (`0x144dbce00`, 3,042 call sites, batched, then flushed through +0x490 at list close; frame end moves back buffers to PRESENT the same way) and its buffer barriers ordering compute passes (`ghidra/ghidra-findings-2.md:428,441,458`; `list.rs:2459-2463`).

**What we emit.** For every call with count > 0, one global UAV barrier on the host list (`list.rs:2464-2488`), and the indirect clamp batch is closed if it wrote (`draw.rs:6370-6375`). Group content is never read. On the thin path (on in these runs) the pointer is not even kept (`list/thin.rs:872-874`, replayed with null at 1044).

**Why it was made global.** No commit message: the history starts at the import `297b817`. The comments give two reasons:
- Every host use of a title texture first moves its host copy to the state it needs, "so only their ordering matters: one barrier on every shader write" (`list.rs:2459-2463`).
- Buffers have host copies, not resources a barrier can name, so a barrier on one "waits for every shader write before it" (`list.rs:983-984`). The replay recorder likewise knows only "the full global wait" (`replay/record.rs:2344`).
So the global barrier stands in for every buffer hazard. Removing it blindly risks the picture.

**How big it is.**
- ~860 a frame in gameplay (pl-pace:77011; includes ~1 sync).
- Pass times measure "title-barrier" at **0.3 ms a frame over 715-759 commands** (pass-s-city:77240, which counts the legacy barriers too). That is card time between stamps. It does not capture overlap lost between dispatches, so the real cost is unmeasured.
- The ceiling can be had with the existing `VICTORY_BARRIER_TEST=groups` (diagnostics build; drops every group's barrier; **timing only**, the picture may break; `copystat.rs:267-281`). No run used it: no log has "barrier experiment 1/2/3".
- Skipping groups with no data hazard would also let indirect clamp batches stay open (layer-clamp 175 a frame, 0.9 ms, pass-s-city:77240). That gain is inferred.

**What the title's groups contain.** Unknown: no switch or log records group content. A census needs about 30-40 lines (diagnostics):
- Where: in `list/thin.rs:872` (thin path; the title's pointer is valid only there) and in `list.rs:2464`.
- What: walk the groups, read type and count, and for each barrier its first four words. Tally per frame by (type, AccessBefore contains the PC's UNORDERED_ACCESS bit or COMMON, SyncBefore = NONE).
- Also log the raw words of the first few shapes, to confirm the console's bit values.

**What an exact translation would emit.**
- **Nothing** for a group where no barrier has a UAV write before. That covers layout-only texture transitions, copy and read access before, and SyncBefore NONE. Host textures are already moved at use.
- **One UAV barrier** when any barrier has a UAV write before:
  - texture: per host texture (or its colour twin);
  - buffer: global, as today, or per shadow buffer found through `shadow::find`, which is riskier;
  - global: global.
- A transition where PC needs one is already emitted at use (`ensure_state`, `list.rs:1010-1020`).

**Size and risk.** Census about 40 lines. Translation about 60-100 lines:
- `list.rs` barrier_groups;
- the thin front reduces each call to a one-bit "needs a UAV barrier" at the title's call, stored in the stream instead of the count;
- a switch with an A/B.

Risk: a missed write-then-read on a buffer gives intermittent wrong or stale geometry or lighting that depends on card timing. Screenshots will not show it reliably. Mitigation: census first; gate on the confirmed console bit values; keep the global barrier for any group whose content cannot be read.

## XMem: what the title tells us, what we keep, who could use it

**XMemVirtualAlloc(base, size, kind, flags, protect)** gives us:
- kind: reserve/commit and 64 KiB/2 MiB pages;
- XMem flags: memory type CPU 0x1 / GRAPHICS 0x3 / 32-bit 0x7, MAPPABLE 0x20, bandwidth class 0x80-0x380, address-bits field at bit 12;
- protect: CPU bits 0x1ff, 0x200 nocache, 0x400 WC, GPU bits 0x800 NOACCESS / 0x1000 RO / 0x2000 RW / 0x4000+ execute, and 0x20000 / 0x40000, which the doc does not name.

We keep:
- the address range from flags (`xmem.rs:83-97`);
- the placeholder decision from kind (`xmem.rs:130`);
- the low 9 protection bits (`xmem.rs:121-124`);
- 0x400, passed to `shadow::title_memory_write_combined` (`xmem.rs:226-229`);
- 0x2000 without 0x400, passed to a meter class (`ledger::gpu_cached_region`, `xmem.rs:230-233`, `ledger.rs:555-561`);
- a log of each shape (`xmem.rs:243-258`).

Dropped: the CPU/GRAPHICS type, MAPPABLE, NOACCESS/RO/execute, 0x20000/0x40000. `XMemVirtualQuery` answers GRAPHICS for every committed page (`xmem.rs:270-306`).

**XMemAllocatePhysicalPages(flags, &count, pages):** flags only go to a debug line (`xmem.rs:942-948`). **XMemMapPhysicalPages(address, n, pages):** we read 3 arguments and map PAGE_READWRITE (`xmem.rs:3553`). A 4th, protection, argument CANNOT be ruled out from the code; the call site's r9 would tell.

**What the title actually says** (pl-pace:20-21, 253-256):
- CPU view: `0x1_0000_0000 + 16 GB`, flags 0x21 (XMEM_CPU | MAPPABLE), protect 0x4 (no GPU bit).
- GPU view: `0x5_0000_0000 + 16 GB`, flags 0x3, protect **0x801** (CPU NOACCESS + GRAPHICS_NOACCESS at reserve; GPU access comes from the page-mapping copies).

The "told views" learn these two ranges from the title's globals (+0x9e1dac0.., `ledger/told.rs:14-16`). The reserve call would give them natively.

**Guard operations on GPU-view aliases.** `cover`/`protect_alias` protect every view of an aliased page (`watch.rs:3000-3045`). Today this does not happen on the views: VICTORY_TOLD_VIEWS=1 (on via VICTORY_NATIVE_UPLOADS=1) makes both views "journal-fed, neither guarded nor asked" (pl-pace:245, 346, 355; skip at `watch.rs:3041`, 1432, 2876). The counter `watch::ALIASES` ("blocks guarded with their other views", logged by `copystat.rs:1663-1668`) stood at 0 for 12 lines, jumped once to 4923, and stayed there for 126 lines. That is about **0 a frame** in steady state. Stopping guards on the GPU view would therefore change nothing tonight.

Does anything of ours write through the GPU view? Yes:
- landings (copy-back) write title memory at the card's addresses and **tell** it (`watch.rs:2717-2723`, `landed_beside`, under `ledger::noted_by_caller`);
- DirectStorage writes through our own section window and tells it (`xmem::pages_written`, `dstorage.rs:1780-1783`).

Nothing of ours relies on a guard fault on the GPU view, and the title declares it CPU-no-access. Unguarding it (with TOLD_VIEWS off) should therefore lose nothing, unless the title breaks its own declaration (inferred; not tested).

**Decisions that could use the reserve-time information but do not.**
1. Told-view ranges: take them from XMemVirtualAlloc instead of the title's globals. This is a native source; no speed change.
2. Write watch on committed XMEM_CPU memory (33 MB): skip it, unless a copy ever binds it (small).
3. `XMemVirtualQuery` could answer the real flags (correctness only).
4. Decommit/WC handling (row 4 rule 4).

The doc's rule 2 is **wrong for aliased views**: the XMEM_CPU view's pages are the very pages the GPU reads through the GPU view.

## Ray tracing (for the ray-tracing work later; not for tonight)

- **(a) Inactive lanes: NOT HANDLED.**
  - `emit/intersect.rs:187-191` looks up the node's page "before the branches" for every exec-active lane. A missing page writes a fault note for the host (`emit/lower.rs:3546-3601`). This happens before any NaN/Inf check and before the kind test (`intersect.rs:205-220`), so kinds 6/7 and pointer 0xFFFFFFFF look up and note too.
  - Box and triangle words are then loaded inside the exec guard only (`intersect.rs:203`).
  - The slab test uses DXIL FMax/FMin (ops 35/36, which drop a NaN; `intersect.rs:542-549`). A NaN in origin, direction or inverse therefore does not force a miss and can return hits, so a dead lane may keep walking. Only a NaN extent misses (`intersect.rs:552`). The CPU reference behaves the same way (`bvh.rs:191-206`, f32::min/max).
  - The triangle test misses on NaN (ordered compares, `intersect.rs:697-707`). An Inf origin mostly misses (inferred).
  - It also uses `guard`, not `memory_guard` (`lower.rs:4942-4957`), so partial-group helper threads are included.
  - Live suspect for the 150-660 by-address pages a frame. Fix size: AND the lane guard with (all of origin/direction/inverse/extent are not NaN, origin is finite, kind < 6) before `bvh_memory`, and return NONE/MISS for such lanes. About 20-30 lines in `intersect.rs` plus `bvh.rs` and tests. A counter of fault notes from such lanes would size it first.
- **(b) Box growing amount (bits 62:55): NOT HANDLED.** Only BOX_SORT (word1 bit 31) and RETURN_BARYCENTRICS (word3 bit 24) are read (`intersect.rs:112-118`; `bvh.rs:78-82`). Possible pinholes at node seams if the title sets it (CANNOT TELL; dump word1 bits 30:23 of the tracked descriptors).
- **(c) Triangle return mode:** mode 1 is HANDLED. Mode 0 is refused at translation ("a ray-tracing structure that returns triangle ids", `intersect.rs:119-123`). `BvhNodes::Resource` assumes mode 1 (`intersect.rs:113`).
- **(d) A16 rays: NOT HANDLED**, refused at translation (`intersect.rs:84-86`).
- 3.3 node formats: HANDLED (`bvh.rs:22-49, 134-175`).

## Worth doing (ranked)

1. **Barrier-group census, then exact translation.** It is the only item here with a real per-frame count (~860 global UAV barriers a frame, plus closed indirect batches). Census about 40 lines (diagnostics); translation about 60-100 lines plus a switch. Run the `VICTORY_BARRIER_TEST=groups` A/B first (no code; diagnostics build; timing only) to get the ceiling.
2. **Log the wait mask once per shape.** Read the 5th/6th arguments of wait_value/wait_value64 and log once per shape (about 10 lines). Applying the mask is about 10 more lines in `ValueWait` and the thin record. This closes a possible pacing hazard (waits forced at present) cheaply.
3. **Fill the 38-slot queue table and sanitize UAV/aliasing barrier flags.** About 5 lines each. They remove crash or invalid-barrier exposure the title has not hit yet.
4. **Keep XMem reserve-time facts in `xmem.rs`** (range, type, protect) and export a query. About 40 lines. It gives a native source for the told views and the correct `XMemVirtualQuery`, and fixes the WC record on partial decommit. No measurable speed change expected.
5. (Ray tracing, later) The dead-lane guard in `intersect.rs` (about 30 lines). Then box growing, if the census of descriptors shows it set.

Not worth doing: filtering sync flags (~1 call a frame, no cache-only shape); skipping copy-back on GRAPHICS_READONLY (the title has none); the REALTIME priority (all queues are priority 2).

## Claims that look wrong, or that our code contradicts successfully

- **1.3** "ICACHE/KCACHE/PFP_SYNC_ME syncs cause huge GPU frame-time stalls": the title issues ~1 sync a frame, and no shape is cache-only. The real volume is enhanced barrier groups, which the doc does not mention.
- **1.3** FlushPipelineX at slot 67/69: the title never calls these slots. Its syncs are at 0x418/0x420 with a `(flags, control, address, size)` shape. The doc's flag table also omits most bits the title uses (0x40, 0x200, 0x4000, 0x8000, 0x100000-0x400000).
- **1.1** "forwarding PRESENT triggers E_INVALIDARG / device removal": this title sends its PRESENT transitions as enhanced barrier groups, which we do not forward at all, and it presents fine.
- **2.1** RTV "must" step by 112: we answer 128 and the title runs. The stride is whatever the device reports.
- **2.5** DISPATCHX = 104: our working code treats **105** as the single dispatch (`list.rs:2225`). One of the two numbers is wrong.
- **4 rule 1** "placeholder whenever XMEM_MAPPABLE": the title's GPU view is mapped (by the GPU's page-mapping copies) but carries flags 0x3 with no MAPPABLE bit. Keying on the page kind, as we do, is what works.
- **4 rule 2** "never write-watch XMEM_CPU memory": the XMEM_CPU view is exactly where the CPU writes the pages the GPU reads through its alias. The rule holds only for CPU memory that is never aliased.
- **4 / 2.1** the implicit "write-combined memory is never read by the CPU": `VICTORY_WC_NO_BACK` (leaving card writes to WC memory on the card) turned cutscenes near black, because the title reads small results such as exposure back from WC memory (`shadow.rs:2485-2489`).
- **5.1** "memory queues must be REALTIME; clamping stalls": the title makes **file** queues at REALTIME (17 of 17). Clamping all of them to one class stalls nothing.
- **5.2** "capture DestinationPageArray at EnqueueRequest": this title fills the lists after enqueue, in its submit (`dstorage.rs:1385-1395`). Capturing at enqueue would write data to the wrong pages; reading at run time is correct.
