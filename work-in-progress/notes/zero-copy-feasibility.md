# Zero-copy: can the card read the title's buffers in place? Feasibility and design (2026-11-29)

Read-only study. Nothing was edited, built or run. Sources: `ledger-implementation-notes.md` (rounds 1-18c),
`pool-allocator-re.md`, `re-constants-upload.md`, `re-other-uploads.md`, `layer-known-writes-design.md`,
`per-draw-cost.md`, `native-uploads-budget.md`, the source tree `candidate-5080-graphics-noback\source\crates`
(`victory-gpu\src\inplace.rs`, `inplace\shared_buffer.rs`, `shadow.rs`, `host.rs`, `host\demand.rs`, `draw.rs`,
`descriptor.rs`, `victory-hle\src\modules\xmem.rs`, `xmem\wc_arena.rs`), earlier bench logs in this folder, and
capstone disassembly of `game_scarlett_master.exe`.

Tags: **[M]** measured on this PC (a run is named), **[D]** seen in disassembly or source, **[I]** inferred,
**[U]** unverified (a test is given).

---

## 0. Short answer

| class | true zero-copy (the card reads the title's bytes, nothing copied) | verdict |
|---|---|---|
| **wc arena** (1277 MiB, console protection 0x2404 = write-combined, GPU read/write) | Back the arena with a **GPU upload heap** (resizable BAR). The HLE returns the heap's `Map()` pointer as the arena's address. The title's CPU then writes VRAM directly, and the card reads VRAM. | **Feasible with conditions.** Do this class first. The probe (§9) confirmed the mechanism. The one hard condition: almost no CPU reads of the arena, because a BAR read runs at 40-540 MB/s. |
| **pool C** (28 MiB of constants and the per-draw descriptor tables, 0x8404 = write-combined) | (a) In system memory: the title's own committed section, opened as a heap. Works on this PC. (b) In BAR: blocked. The 32-bit reservation needs the address below 4 GiB, and `Map()` addresses cannot be chosen. Also our THIN threads read the descriptor tables in C on the CPU. | **(a) feasible with conditions, and more likely after the probe (§9):** per-draw constant and vertex reads from system memory cost the card about 0.06 µs a draw. **(b) not feasible.** |
| **D/E** (dynamic data, slabs, skinning matrices; D = WC, E = cached, both GPU read/write) | System memory: already measured, 4.8 fps. BAR: blocked by the same 32-bit reservation. E is cached memory on the console, so the title expects fast CPU reads there. Shader writes go there too. | **Not feasible.** Keep the ledger copies, or let the card pull them (section 4.4). |
| **descriptor tables / records** | The card never reads the title's records. The layer translates every record into an opaque D3D12 descriptor. There is nothing to read in place. | **Not feasible, and not needed.** These are CPU-only data for us. Stop uploading them. |

What it buys:
- **wc in place:** the submitting thread loses about 9-13 ms of told-path and discovery work. The relay and land
  threads lose the arena's copy-backs.
- **The frame:** gains only about 5-7 ms. After that THIN (translation) becomes the wall (`per-draw-cost.md` §6).
  Only after THIN's per-draw cost falls does the full saving show.
- Section 5 has the numbers.

The two facts that decide everything:
1. **The layer already has the system-memory mechanism, and it is slow for this buffer [M].**
   `VICTORY_GRAPHICS_SECTION_BIND=1` bound the whole 174 MiB graphics buffer to its own committed section through
   `OpenExistingHeapFromFileMapping` (run `bench-seriesx-5080-direct-graphics-views`, log line "renderer bound graphics
   buffer directly to its title section ... bytes=182452224").
   - It ran at **4.8 fps: 206-214 ms a frame, 165-170 ms of it waiting for the card**, at 4.8-5.3k draws.
   - The control (`...-direct-cbv-control`) ran at 63-64 ms, with 0.2-0.3 ms waiting for the card.
   - So the card took about 7 times longer when it read and wrote that buffer over PCIe.
2. **GPU upload heaps work on this PC [M].** `card memory the CPU maps supported=true`
   (`D3D12_FEATURE_D3D12_OPTIONS16.GPUUploadHeapSupported`) appears in `bench-seriesx-5080-window-bar`, `-scratch-bar` and
   `-thin-room-vram-windows`.
   - Those runs put our own copies there and were at parity: 68.55 / 68.7 ms against 69.4.
   - `victory.exe` exports no `D3D12SDKVersion`, so it uses the inbox runtime: `D3D12Core.dll` 10.0.26100.9818 on build
     26200, driver 32.0.16.2101.
   - The runtime and driver offer the heap type, so resizable BAR is on.

---

## 1. Mechanisms on D3D12 and Windows

### 1.1 What exists and what does not

| want | API | possible? |
|---|---|---|
| The card reads title memory **where it is** (system RAM) | `ID3D12Device3::OpenExistingHeapFromAddress`, `ID3D12Device13::OpenExistingHeapFromAddress1`, `ID3D12Device3::OpenExistingHeapFromFileMapping`, then `CreatePlacedResource` | **Yes** [M]. It is slow for read-heavy GPU data (§0). |
| The title's CPU writes land in VRAM **at the address the title already has** | none | **No.** `Map()` has no address parameter. A VRAM allocation has no section handle that `MapViewOfFile3` could place. `OpenExisting*` only ever import system memory into a heap. |
| The title's CPU writes land in VRAM **at an address we hand the title** | `CreateCommittedResource(D3D12_HEAP_TYPE_GPU_UPLOAD)` + `Map()`. The HLE returns that pointer from `XMemVirtualAlloc` | **Yes**, where the HLE chooses the address (the title passes base 0) and the title's address limits allow it |
| The card's addresses differ from the title's | The layer already translates title GPU addresses to host GPU addresses (`Shadow::gpu` + offset, `inplace::Placed{gpu,bias}`) | **Yes** for GPU addresses. **No** for CPU pointers: the title's native code dereferences them directly. |

### 1.2 (a) Heaps opened on existing memory: exact rules

The layer's own probe (`inplace.rs` header, measured on WARP) and the hardware run above establish these.
- **`OpenExistingHeapFromAddress(p)`**
  - `p` must be the base of a whole `VirtualAlloc` allocation.
  - Every page must be committed with one protection.
  - Opening pins every page at once: 256 MiB never touched took 70 ms and added 256 MB of working set.
- **`OpenExistingHeapFromAddress1(p, size)`** (`ID3D12Device13`)
  - Takes any committed part of an allocation, or a committed view of a section.
  - On hardware it has been exercised only by WARP tests (`gpu-tests-5080.log`). [U] on NVIDIA.
- **`OpenExistingHeapFromFileMapping(h)`**
  - The section must be `SEC_COMMIT`; a `SEC_RESERVE` section is refused (WARP).
  - The heap is the section, not a view of it. Opening pins nothing (0.2 ms for 256 MiB).
  - **On the RTX 5080 it worked** on the graphics buffer's committed section, 185 MB, section 0xf28 in the census lines of
    `...-direct-graphics`.
- **The heap you get:**
  - `D3D12_HEAP_TYPE_CUSTOM`, `WRITE_BACK`, `MEMORY_POOL_L0`, flags shared and cross-adapter, 64 KiB aligned.
  - Placed buffers need `D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER`; unordered access is allowed.
  - A texture must be row-major with one level.
  - **Tile mappings into such a heap remove the device** (inplace.rs). So reserved resources cannot remap it.
- **Can the card read these buffers as vertex, index, constant, SRV or UAV buffers?** Yes. They are ordinary buffers.
  - A CBV needs a 256-byte aligned GPU address; the placed buffer starts 64 KiB aligned.
  - The hardware run bound the graphics buffer for all of those uses.
- **What breaks while the heap stands:**
  - `VirtualFree` and `VirtualProtect` on the opened pages fail (error 87).
  - So write guards are impossible there. In-place memory does not need them.
- **Speed:** a discrete card reading system memory crosses PCIe every time its L2 misses.
  - **[M]** The whole 174 MiB buffer made the card about 7 times slower (§0).
  - **[M, older]** `shadow.rs` notes on `cards()`: one skinning group of 32 threads took 1.8 ms reading a host copy in
    system memory (run 70, about 170 dependent loads, roughly 10 µs each).
  - **[M, older]** The BVH skinning list went from 50.5 ms to 4.5 ms when the copies moved to VRAM (run 75).
- **Coherence:** the heap is write-back and the card snoops it.
  - The probe saw CPU writes made with no call in between (WARP).
  - [U] on NVIDIA for cross-adapter heaps. The picture of the 4.8 fps run was never judged: its captures stop at frame
    1024, a loading screen.

### 1.3 (b) GPU upload heaps (resizable BAR)

- **What it is:** VRAM the CPU maps through the BAR.
  - CPU writes are write-combined and posted over PCIe.
  - CPU reads are uncached PCIe reads, each one a round trip.
  - The card reads it at VRAM speed.
- **Requirements:**
  - ReBAR enabled, plus OS, runtime and driver support. All are present here (§0).
  - Resource states and UAV work as in a default heap (`host.rs mapped_card_buffer` creates it with UAV and the common
    state).
- **The `Map()` address is chosen by the system.** Nothing in D3D12 lets the caller pick it, and nothing lets the caller
  alias it elsewhere.
  - Test 1 below prints where it lands. **Measured (§9.1): always 1.5-2.3 TiB, above 2^40, 64 KiB aligned; a shared
    GPU upload heap is refused, so it cannot be aliased.**
  - Steering it by reserving all other low address space is undocumented. **Do not build on it.**
- **Feasibility by memory:**
  - It is feasible only for title memory whose address the HLE chooses and whose address limits the pointer satisfies.
  - That is the wc arena: base 0, made by the same set-up 0x141e1cf60 as the 0x183-flag heaps (round 18 item 4). Its
    address 0x948a00000 lies above 4 GiB, so it has no `ADDRESS_32BIT` (`xmem.rs address_range`).
  - It is not the graphics reservation: `ADDRESS_32BIT` (flags 7), placeholder below 4 GiB.

### 1.4 (c) Moving the pool so that its CPU address is the `Map()` pointer

- **The 32-bit constraint is about GPU addresses** [D].
  - 0x1400321d3 calls the descriptor-table fill.
  - 0x1400321d8 does `add r13, [0x1475e73b0]`.
  - 0x140032286 does `mov [rcx+4], r13d`: the table address goes into the command stream as 32 bits.
  - The CPU uses 64-bit pointers.
- **The title stores the same value as its CPU and GPU base** [D]:
  - 0x141e86513: `mov [0x1475df140], r15` (the region; `[0x1475df1b8]` the pool base is set from it by `pool_init`);
  - 0x141e8651a: `mov [0x1475df138], r15` (the GPU base).
- **The engine does keep them apart in its pool code** [D]:
  - `upload_cb` 0x144d9f510: `gpu = [0x1475df138] + (dst - [0x1475df1b8])` (0x144d9f569..0x144d9f5a1);
  - descriptor tables add the global `[0x1475e73b0]`. Its writer is not rip-relative, so it is written through the
    struct at 0x1475e7000. [U] that it is a CPU-to-GPU delta, 0 on the console.
- **In principle:** keep the title's GPU base P below 4 GiB, set its CPU bases to the `Map()` pointer X, rewrite the 216
  page records' +0x10, and let the layer map guest GPU range P (and X, for paths that hand out CPU pointers as GPU
  addresses) to the BAR buffer.
- **Why it is not recommended:**
  1. Every pool CPU-to-GPU conversion must use the bases. There are 15 readers of 0x1475df138 and 5 of 0x1475e73b0, and
     upload_cb2's view call through `[[0x148759d00]]+0x230` is not read. One missed path is a wrong address on the card.
  2. **The pool holds the per-draw descriptor tables**, and our THIN threads read them on the CPU at every bind
     (`draw.rs` 2694: `(table + k*32 as *const [u64;4]).read_unaligned()`; 47.7k slots a frame, `per-draw-cost.md`). Read
     through BAR, uncached, that is several ms of THIN time. THIN is the next wall.
  3. The take cores read the fence records back from pool memory (0x144e9b4b2..0x144e9b4bf).
- So (c) is possible only together with moving the descriptor tables out of C, a second patch.

---

## 2. What in the layer assumes a separate copy

The Shadow (`shadow.rs` ~100-190) is built around two sides. For memory that is read in place, each item below goes
away or changes.

| assumption | where | in place |
|---|---|---|
| The CPU side (`data`, `Card::staging`) is the card side's reference | `Shadow`, `Card` | gone (`Shadow::placed`: `update` returns 0; the `place` field exists) |
| Per-page copy stamps, two whole-range stamps, `CleanStamp`, `stale` | `copied`, `ranged`, `clean` | unused |
| Changed ranges and their send (`card.dirty`, `sent`, scatter pairs, `CopyBufferRegion`) | `card_changed_runs`, `send::take`, `card_before` | gone: "copies in the card's memory" |
| Compare-before-send (`take_told` / `lines_changed`) | ledger mode 1 | gone: nothing is sent |
| The ledger's told views, the hold, drains for the class, nets, the retained set, lock windows | `ledger.rs`, `ledger\told.rs` | **the class leaves the ledger entirely**. Nobody needs to know what the title wrote. |
| Write watch, guards, journal for the range | `watch.rs` | off; BAR memory cannot be write-watched anyway |
| GPU-written ranges must not be overwritten by uploads (`pending`, flights, NO_BACK, the "holes") | `stale_under_writes`, `merge_under_writes` | the hazard is gone (no uploads), and so is "title bytes under flights' writes" for the class |
| Readback of shader writes (landing, relay, demand windows, copy-back merges) | `land.rs`, `host\demand.rs`, `Shadow::card_merge` | gone: shader writes are in title memory. CPU reads of them become PCIe reads (BAR) or snooped reads (system memory). |
| The title's buffer copies are done by us (`VICTORY_COPIES_IN_PLACE`: source read at submission into upload memory) | `place.rs`, `title_written_at` | must become plain card copies between placed buffers. A CPU read of a BAR source would be slow. |
| CBVs need 256-byte bases, but the title's constants are 16-aligned, so per-draw fills | `defer_constants`/`Batch::fill` ("copies and fills" 6.5-8.5 ms) | **unchanged by in-place.** Needs direct CBV binding (patch the title's align 16 to 256 in `upload_cb`, or offsets in the translated shaders). A separate project. |
| Texture contents are detiled and hashed **on the CPU** from title memory | `texture.rs` header | a texture inside BAR memory would be read uncached. It must be refused, or detiled on the card. |
| One resource with many views | the 174 MiB copy today | the same: one placed buffer or one BAR buffer. Buffers are simultaneous-access in D3D12, so read views and UAVs coexist with UAV barriers, as today. |
| Resource states | today's copies are COMMON / UAV | GPU upload heap buffers transition like default buffers. Opened heaps start COMMON (probe). |
| `VICTORY_TOLD_CHECK` compares the copy's CPU side with title bytes | `ledger\check.rs` | **nothing to compare**: see §6, step 3, for what replaces it |

---

## 3. Hazards specific to reading in place

1. **The title overwriting what earlier draws have not read yet.**
   - With a copy, a submission's bytes are frozen at its refresh. In place, the card reads them when it runs, as on the
     console. The title is then protected only by its own synchronization.
   - **Pool C: honoured today** [D].
     - The take core walks each page's fence records and calls `0x144e9b530(fence, value)` (0x144e9b4b2..0x144e9b4ba).
     - That function compares the cached value at +0xc and calls `[[fence]]+0x40`, the fence object's completed value.
     - The fence objects are ours (HLE). `host.rs late()` documents that bottom-of-pipe writes and fence values are told
       "when the card has really run the work ... never earlier".
     - So a page is reused only after our card finished with it.
     - **One open point:** 0x144e9b53b tests the byte `[0x1475e7620] & 1` and skips to 0x144e9b608. Read that flag at run
       time; if it is ever set, the wait may be skipped. [U]
   - **wc arena: not fence-protected for every buffer** [D, ledger round 16/18].
     - The palette rotates **3 instances by `frame % 3`**: locked at frame start 0x142bd24f0, unlocked at frame end
       0x142bd2570.
     - 0x14501ea20's two buffers and 0x1416ef290's A/B are frame-long lock windows too.
     - Nothing found waits on the card before an instance is reused. They rely on frame pacing.
     - With in-place memory the layer must enforce: **the title may not start frame F+1 before our card has finished
       frame F+1-(N-1)**. For the palette that is F-1.
     - Today the title waits at present for the submitting thread (25-35 ms a frame, `native-uploads-budget.md`), and the
       card is idle more than half the frame. So the wait should almost never block. **Build it as a counted wait, not
       an assumption.**
   - **D/E:** 2-3 rotating copies a frame (`re-other-uploads.md` §2), the same pacing assumption. One more reason to keep
     them as copies.
2. **Write-combining.**
   - BAR memory is write-combined, and so is the console's C, D and wc memory: Zen 2, the same x86 rules. The title already
     drains its WC buffers before its submit (locked operations on the way into the HLE). Writes on other title threads
     are ordered by the title's own locks.
   - Our submit happens later still, so visibility is not a new risk. [I]
   - The new costs:
     - **CPU reads** of BAR (title readbacks of GPU results such as exposure, `wc_no_back_min`'s note).
     - Any **locked read-modify-write** on WC memory. The console makes those slow too, so the title should not do them.
       [I]
3. **Tearing with asynchronous submission** (`VICTORY_ASYNC_SUBMIT=1`).
   - The title's submit returns before we translate, so the window from the title's write to the card's read grows.
   - The bump allocators hand out fresh addresses, so a block is never rewritten while it is in use. In-place updates exist
     only in the slab/D cases, which stay copies.
   - THIN reads descriptor tables during translation; their pages are freed only after our fence, so they are safe today
     and stay so.
4. **Pipelining two frames** (late wait 3 today; any future deeper pipelining).
   - Per class, the depth allowed is N-1, where N is the title's rotation count. That means 2 for the palette, and 1 for
     D/E entries with 2 copies.
   - A deeper pipeline needs the throttle in item 1 per class.
5. **VRAM pressure.**
   - A 1277 MiB BAR buffer is VRAM. Gameplay used 10.9 GB of a 15.2 GB budget in r18c. The wc card copies inside
     `VICTORY_CARD_BUFFERS_MB=1536` would go away, so this is about even.
   - If VidMm ever demotes the allocation, card reads cross PCIe again: correct but slow. [U]
6. **The title freeing or protecting the memory.**
   - The arena is allocated once at start-up (0x141e1cf60) and kept [D].
   - `XMemVirtualQuery`, `VirtualProtect` and `VirtualFree` on it must be answered by the HLE.

---

## 4. Per class

### 4.1 wc arena: GPU upload heap in place (recommended)

- **Why it fits:**
  - The console contract is 0x2404: the CPU writes and does not read, and the GPU reads and writes. That is exactly BAR's
    contract.
  - The address comes from the HLE: `XMemVirtualAlloc(0, 1277 MiB, ...)` goes to `wc_arena::map` today. There is no 32-bit
    flag.
  - It is one allocation made once.
- **It is the most expensive and most fragile told class:**
  - r18c: **300.7 of 327.8 kernel askings a frame, 390 MiB a frame** ("discovery left").
  - Its told path, the retained set, lock windows and nets, is what broke skinned meshes in rounds 15-16.
- **Mechanism:**
  1. At the arena's `XMemVirtualAlloc`, create one committed `D3D12_HEAP_TYPE_GPU_UPLOAD` buffer of the arena's size (UAV
     allowed), `Map()` it, and return the pointer.
  2. Register the range as an in-place Shadow (`Shadow::placed`, no CPU side) and as a "known no-copy" class. The ledger,
     watch, guards, demand windows and landing all skip it.
  3. Title copies with source or destination there become card copies.
  4. Textures over it are refused at first (counted) until a card-side detile exists.
- **Fail closed:** if the heap is unsupported, the buffer is refused, the budget is short, or the pointer violates the
  checks, map the arena as today. There is no fallback after the title holds the pointer, so all checks happen before
  returning it.
- **Conditions and unknowns:**
  1. **The `Map()` address.**
     - The title's limit for this memory is 2^32..2^40 (`address_range`, no bit-12 field).
     - Memory above 2^40 is already given to the title: the default section at 0x25983760000 runs fine. Only the BVH
       builder refuses addresses above 2^40, and benches run with ray tracing off.
     - So above 2^40 means "ray tracing off". Test 1.
  2. **Who reads the arena on the CPU.**
     - Read through BAR, each such byte costs a PCIe round trip.
     - Both demand windows in the arena's shared section (0x960800000, 46 MB; 0x963410000, 4 MB) were returned
       `reason="runtime read"` within 50-300 ms of arming in r18c. So our own code reads the arena. Candidates: texture
       detile and hash, title-copy sources, rect-list vertices read at submission (`draw.rs` ~5845), the check.
     - The title also reads back some GPU results.
     - **Measure this before building** (step 1 of §6).
  3. **Allocator metadata inside the arena.** The general sub-allocator 0x146188a00 is not read. Its metadata could live in
     the arena. [U]
  4. **The host device must exist** when the arena is allocated.
     - 0x141e1cf60 calls `D3D12ConfigureVirtualMemoryX` and then its six `XMemVirtualAlloc`.
     - `D3D12XboxCreateDevice` is called from 0x142478440, a different function. Check the order in a log.
  5. **The frame throttle** (§3.1).

### 4.2 Pool C

- **(a) In system memory, in place: cheapest to measure.**
  - The binding exists (`place_graphics_section`, `Shadow::placed`). The section is committed (census:
    `section ... of 185 MB, committed: it can be opened as one heap`).
  - A variant that binds **only C's range** (64 KiB aligned at the region's start) while D/E keep their card copy answers
    the open question: is the card slow on constant fetches from PCIe, or was it the shader writes and vertex fetches in
    D/E that cost 140 ms?
  - What favours it:
    - The card reads constants once per draw and keeps them in L2.
    - The per-draw fills read title bytes on the CPU (fast, cached).
    - The descriptor tables stay CPU-cached, and nothing is relocated.
  - Risk: constant loads are latency-bound, and draws wait on them. 5k draws × a few µs of first-touch latency could
    add several ms of card time. The card has ~25-30 ms idle a frame.
  - If the card's cost stays under ~3 ms, C goes zero-copy with no relocation: no ledger for C, no refreshes, no card
    copies.
- **(b) BAR:** not feasible now (§1.4).

### 4.3 D/E

Not feasible in place:
- in system memory, it is the bulk of the measured 4.8 fps;
- in BAR, it is the 32-bit reservation again;
- E is cached on the console, so the title expects fast CPU reads: slab free links, RMW in 0x1450ebad0's index arrays;
- the card writes it (skinning output sites);
- it rotates without fences.

Keep the ledger copies.

### 4.4 Not zero-copy, but no CPU copy: the card pulls (for C and D/E)

- **Mechanism:**
  - Open the graphics section as a heap (as above) and place one buffer over it.
  - At each submission, replace "title to staging on the CPU, then staging to card" with `CopyBufferRegion(card copy,
    off, title heap buffer, off, len)` for the ledger's told runs, minus the shader-written ranges.
- **What it removes and keeps:**
  - It removes the CPU byte moving: `copy_mapped` 5.6 ms in the r14 profile, staging diffs, scatter pairs.
  - It keeps knowing what to copy.
  - The card reads system memory in bulk, which is bandwidth-bound and cheap (44 MB a frame is about 2 ms of copy).
  - It loses compare-before-send, so held repeats become cheap card copies.
- **Race window:** it reads the bytes when the copy runs, not at the refresh, still before the draws in the same list. The
  title's fences protect it as in §3.1.

### 4.5 Descriptor tables and records

- **Formats:**
  - The persistent records in A/B are **our own tagged records** (`descriptor.rs record_at`: tag, index, generation),
    written by our `Create*View`.
  - The per-draw tables in C are 32-byte slots that the title copies them into (fill 0x144d9efd0).
- **Readers:** the card reads neither. THIN reads both and builds opaque D3D12 descriptors.
- **Consequences:**
  - "In place" has no meaning here.
  - The right change is to **stop uploading and telling them**. Mark the descriptor-table allocations (0x142484aa0's,
    which the ledger already sees) as CPU-only.
  - **Precondition:** prove no draw binds them. Use the check's "bound as" by allocation site.
  - Saving: about 1.5 MB a frame of uploads (47.7k slots × 32 B) and their refresh share. Small.
- **The real descriptor cost** is THIN's per-draw table building (`per-draw-cost.md` §5.5), a separate job.

---

## 5. Expected gain

### 5.1 Submitting thread

Baseline: `native-uploads-budget.md` heavy scene ON, 52.6 ms worked. Per-class shares marked [I] are estimates; nothing
splits these meters by class today.

| item (ms a frame) | today | wc in place (BAR) | C in place (system memory) | card pulls C/D/E |
|---|---|---|---|---|
| told-path code: `ledger::outside`/`fed_outside` | 4.25 | **-4** (wc's retained and open-window cuts) [I] | 0 | 0 |
| told-path code: `told::tick/feed` | 2.55 | **-2** (wc 2's journal feed) [I] | 0 | 0 |
| kernel askings (wc 300 a frame × ~7 µs) | ~2.1 of "asking" | **-2** | 0 | 0 |
| copies' told path / drain / nets | 3.26 / 1.89 / 0.47 | -0.5 [I] | -1 to -2 [I] | -1 (the compare goes) |
| refreshes (15.0; 6k a frame, 44 MB at ~2 GB/s) | 15.0 | -1 to -4 (wc bound ranges skip refresh) [I] | -2 to -4 [I] | -3 to -5 (no `copy_mapped`) [I] |
| copies in the card's memory | 6.97 | -0.5 to -1 | -1 to -3 [I] | -4 to -6 (recording only) |
| title bytes under flights' writes | 2.32 | -0.5 [I] | -0.5 [I] | 0 |
| copies and fills (CBV snapshots) | 7.24 | 0 | 0 | 0 |
| **sum, submitting thread** | | **-9 to -13** | **-4 to -9, plus an unknown card cost** | **-8 to -12, plus 1-3 ms of card copy** |

### 5.2 Other threads and MB

- **wc in place:**
  - 390 MiB a frame of write-watch askings and ~300 askings go to 0.
  - The arena's landings and copy-backs go: r18c landed **35 MB a frame** in 1080 pieces, and "copying back" was
    18.6-20.3 ms, 28.6 MB a frame. The arena's share is not split; the 174 MiB buffer is NO_BACK, so the arena is a large
    part of it [I].
  - The title's write faults and guard waits in the arena go (already low with the umbrella).
- **C in system memory:**
  - The graphics copy's refresh copying is ~5.7-5.9 ms a frame across threads (copystat `0x6cf0000+0xae00000`); C's share
    goes.
  - The 5.6 MB a frame of constant fills stay.

### 5.3 The frame

- The frame follows the submitting thread at slope ~1.1 (`native-uploads-budget.md`).
- THIN has about 10 % slack at 4 threads (`per-draw-cost.md` §6).
- So **any of these caps at about 5-7 ms a frame (~10 %)** until THIN's per-draw cost falls. The rest shows up as THIN
  idle time.

### 5.4 Order

1. **wc first.** It has the largest and surest submitting-thread removal, a clean contract, and the class that has
   broken the picture.
2. **C in system memory second**, gated on the measurement in §6, step 2.
3. **The card pulling D/E** only if the THIN work moves the wall.

---

## 6. Staged plan

### Step 0: standalone test program (no game)

One Rust or C++ program, about 300 lines, on its own D3D12 device. The layer's `inplace.rs` `Rig` (its own queue,
list and fence) is the model. Each test answers one claim above.

1. **Where `Map()` lands, and its size limits.** Create committed `GPU_UPLOAD` buffers of 28 MiB, 1277 MiB and 2 GiB, with
   UAV.
   ```text
   CheckFeatureSupport(OPTIONS16) -> GPUUploadHeapSupported
   CreateCommittedResource(heap=GPU_UPLOAD, desc=buffer(1277 MiB, ALLOW_UNORDERED_ACCESS), COMMON) -> hr
   Map(0, &empty_range, &p); print p, p % 65536, p < 1<<32, p < 1<<40
   VirtualQuery(p) -> Type/State/Protect/RegionSize (what XMemVirtualQuery must answer)
   VirtualProtect(p, 4096, PAGE_READONLY) -> ok?  (guards possible or not; restore)
   QueryVideoMemoryInfo(LOCAL) before/after (budget cost)
   ```
   Repeat 20 times to see the spread. Also: `CreateHeap(GPU_UPLOAD, SHARED)` + `CreateSharedHandle`, then
   `MapViewOfFile3(handle, ...)`. That is expected to fail, which closes "alias it at our address".
2. **CPU write and read speed through BAR** against cached RAM, in GB/s:
   - 64 MiB `memcpy` into `p`;
   - 32-byte scattered stores (the size of a constant block);
   - 4-byte scattered stores;
   - reads with `memcpy`, and reads with `_mm_stream_load_si128` (MOVNTDQA), from 1 and 4 threads;
   - one `lock xadd` on `p`, timed.

   This decides the CPU-read tolerance in §4.1 (2). Twenty lines with `QueryPerformanceCounter`.
3. **The card's cost of reading each heap kind.** Three buffers of 28 MiB:
   - a default heap (VRAM);
   - a GPU upload heap;
   - a custom L0 heap opened with `OpenExistingHeapFromFileMapping` on a `SEC_COMMIT` section (and, if `ID3D12Device13`
     casts, `OpenExistingHeapFromAddress1` on `VirtualAlloc` memory).

   Timestamp queries around three patterns:
   - **(i) constants:** 5,000 draws or dispatches of 64 threads, each reading a distinct 256-byte CBV at a 256-aligned
     offset;
   - **(ii) latency:** one 32-thread group doing 170 dependent loads, the old skinning case;
   - **(iii) bandwidth:** a compute pass reading 28 MiB.

   Print µs per pattern per heap. This is the cheapest answer to "can C live in system memory?".
4. **Coherence without calls.**
   - Thread A writes 4 KiB of a counter pattern into each heap with plain stores, then sets an atomic.
   - Thread B waits for the atomic, then records and executes a copy of that range into a readback buffer, and compares.
   - 1000 rounds; count mismatches. Expected 0; this proves WC and snoop visibility.
5. **States.** In one list, on one placed buffer per heap kind:
   - a UAV write to one range, a UAV barrier, a vertex-buffer read of another range, a CBV read;
   - then implicit promotion from COMMON;
   - debug layer on.

   Count debug-layer errors.

**Pass:**
- tests 1, 4 and 5 clean;
- the `Map()` pointer is 64 KiB aligned;
- BAR write speed of at least a few GB/s.

**Decides:**
- BAR read speed sets how much CPU reading of the arena is tolerable;
- test 3 says whether C in system memory is worth step 2.

### Step 1: census in the game (no behaviour change)

Two new counts, diag-only:
1. **Bytes our code reads from the wc arena a frame, by reader.** Instrument `safecopy`/`copy_mapped` sources, texture
   detile and hash, title-copy sources, `draw.rs` vertex reads and the check, each with a range test against the arena.
2. **The title's CPU reads of the arena**, sampled:
   - arm 4 × 64 KiB windows of the arena `PAGE_NOACCESS` for 1 s at a time, rotating through the arena;
   - count read faults against write faults with the existing fault handler (`host\demand.rs` already arms such windows);
   - un-arm on the first fault per window per second, so the cost stays low.

Also log:
- the palette's instance count (from 0x147be0330 over 3 frames);
- `[0x1475e7620]` (the fence-wait skip flag);
- `[0x1475e73b0]`;
- the order of host-device creation against the arena's allocation.

**Go for step 3 if:**
- our reads of the arena are at most a few hundred KB a frame, or can be moved to the card;
- the title's reads at BAR speed (from step 0) cost under ~1 ms a frame.

### Step 2: C in system memory (diag build, ~a day; can run beside step 1)

- `VICTORY_GRAPHICS_SECTION_BIND=2` (a new value): place a buffer over only C's 64 KiB-aligned range of the graphics
  section and route only C's addresses to it. D/E keep the card copy.
- The ledger's pool class turns off (exempt from the told path, `update` returns 0 for C).
- Run an A/B.
- **Gate:**
  - frame and "on the GPU" against off;
  - the picture at full size: player, NPCs, HUD;
  - no "graphics section no longer safe" line. The first whole-buffer trial removed the device after "new overlapping
    shadow": overlapping shadows must be refused, not bound.
- **Keep it** only if the card's added time is under ~3 ms and the frame is no slower.

### Step 3: wc arena in place behind a switch (`VICTORY_WC_INPLACE=1`, diag first)

- **HLE** (`xmem\wc_arena.rs`): when the arena is selected, ask victory_gpu for a mapped GPU-upload buffer of the arena's
  size.
  - Check: the pointer is 64 KiB aligned; ray tracing is off or the pointer is below 2^40; the budget leaves ≥ 20 %
    free; the device exists.
  - Return the pointer. Otherwise use today's path and log why (fail closed).
  - `XMemVirtualQuery`, `VirtualProtect` and `VirtualFree` on the range are answered by the HLE.
- **victory_gpu:** one `Shadow::placed` over the whole arena (bias 0), registered before any copy is made there.
  - These skip it: `ledger::told_region(TOLD_WC_ARENA)` (not called), `watch` (no write watch), guards, `demand::arm`,
    landing, relay merges, `WC_NO_BACK` logic.
  - Title copies touching it become card copies.
  - Textures whose memory lies in it are refused with a count. Plan card-side detile if the count is non-zero.
- **Throttle:** before the title's frame F+1 starts (at the present of F, where the title already waits for us), wait
  until the card's fence for frame F-1 is reached.
  - Count the waits and their ms. Expected ~0.
- **Checks** (replacing `VICTORY_TOLD_CHECK` for the class; §7).
- **Runs:**
  - one gate run with the check;
  - then an A/B. The switch cannot flip live: the arena's backing is chosen once, so A/B means two runs on the same save,
    or alternating launches.
  - Look at absolute frame time against the reference run, not only deltas.

### Step 4 (optional): the card pulls C/D/E

Only if THIN gets faster. Without that, the saving does not reach the frame.

---

## 7. Verifying the picture when there is no copy

`VICTORY_TOLD_CHECK` compares a copy's CPU side with the title's bytes. **With no copy, it has nothing to compare.** It
can no longer find:
- a missing or late tell (there are none to miss);
- a write the card reads too early or too late.

What can go wrong in place instead:
- the title rewrites bytes before the card read them (frame pacing, §3.1);
- a CPU write is not yet visible;
- our own code writes there (it must not).

**Replacement (`VICTORY_INPLACE_CHECK=1`, diag):**
1. **At the title's submit,** for 1 in 8 bound ranges in in-place classes (at most 64 KiB a submission), hash the title's
   bytes on the CPU. For BAR, read with MOVNTDQA. The sampled cost is known from step 0.
2. **In the translated list,** right before the draw that binds the range, record a `CopyBufferRegion` of the same bytes
   from the placed buffer into a readback ring.
3. **After the fence,** hash the readback and compare.
4. A difference means the card read other bytes than the title had at submit. Report class, range, frame lag and the
   writer, if the ledger's allocation sites know it.
5. A sequence number per frame says how far the card was behind when it read.

**Plus:**
- the throttle's wait count;
- a counter of our own writes into in-place ranges (`pagekinds::ours` with a range test): must be 0;
- full-size captures of player, NPCs, skinned meshes and HUD through a scene load;
- the user's eyes on the live window.

---

## 8. Verdict and top unknowns

- **wc arena: feasible with conditions.**
  - The mechanism is standard: a GPU upload heap, plus the HLE choosing the address it already chooses.
  - The conditions are measurable: CPU reads of the arena, `Map()` placement, the throttle.
  - Do it first.
- **Pool C: in system memory, feasible with conditions** (one cheap measurement decides). **In BAR, not feasible now.**
  - The 32-bit reservation stands, and `Map()` addresses cannot be placed.
  - Our THIN threads read the descriptor tables in the same pages.
- **D/E: not feasible.** Measured slow in system memory, blocked for BAR, cached contract, card-written, rotates without
  fences. Keep the ledger copies; a card-side pull removes the CPU bytes later.
- **Descriptor tables: not feasible and not needed.** They are CPU-only data for us; stop uploading them.

**Top unknowns** (after the probe, §9; items 2 and 6 are answered):
1. How many bytes our code and the title read from the wc arena a frame (step 1). This is now **the** gate: BAR reads
   run at 40 MB/s with ordinary loads and about 0.5 GB/s with MOVNTDQA (§9.2).
2. ~~Where `Map()` lands~~. Answer: always above 2^40 (1.5-2.3 TiB) and 64 KiB aligned. So wc in place means ray
   tracing off.
3. The card's cost of reading **C alone** from system memory in the game (step 2). The probe says per-draw reads are
   cheap (§9.3). The 4.8 fps run read and wrote all of C/D/E.
4. Whether every wc buffer reused per frame is safe with the card one frame behind (palette N = 3; the others' N
   unknown). Whether the fence-skip flag `[0x1475e7620]` is ever set.
5. Whether the host device exists when the arena is allocated.
6. ~~NVIDIA behaviour of `OpenExistingHeapFromAddress1` and snooping~~. Answer: both work on the 5080 (§9.3, §9.4).
   The picture of the in-game whole-buffer run is still unjudged.
7. The frame-level gain is capped by THIN (~5-7 ms) until per-draw table building gets cheaper.

---

## 9. Probe results (step 0, 2026-11-29)

**What was run:**
- The program: `E:\crash\victory-scarlett-5080-runs\zero-copy-probe\` (`src\main.rs`).
  - Built offline with `cargo +1.98.1 build --offline --release`, its own `target\` inside that folder.
  - It uses `windows` 0.62.2 / `windows-sys` 0.61.2 from the cache, as the main workspace does. Nothing had to be
    declared by hand.
- Three runs, each with no `victory.exe` running (checked right before) and each under 16 s:
  - `results\run1.txt`: first build. Its section 3 timings are void: unbracketed timestamps gave an impossible 7 TB/s.
    Its section 4b is void too: shared cache line, stale flag.
  - `results\run2.txt`: the numbers below.
  - `results\run3-debug.txt`: the same with the D3D12 debug layer.
- Everything is released on exit; the probe frees its own memory after the heaps over it are gone.
- **Machine:**
  - NVIDIA GeForce RTX 5080 (0x10de:0x2c02), user-mode driver 32.0.16.2101.
  - Dedicated video memory 15977 MiB; local budget 15209 MiB, 0 in use at start.
  - `D3D12_FEATURE_D3D12_OPTIONS16.GPUUploadHeapSupported` = **true**.
  - GPU VA bits: 40 per resource, 44 per process. Resource heap tier 2. Not UMA.
  - `ID3D12Device3` and `ID3D12Device13` both present.
  - Debug layer installed (`d3d12SDKLayers.dll`).

### 9.1 Where `Map()` puts a GPU upload buffer

| case | result |
|---|---|
| 1277 MiB, right after device creation, created and released 5× | Same address all 5 times within a process. Per process: 0x251a9470000, 0x17aa12b0000, 0x20b2e210000 (1.5-2.3 TiB). **Never below 4 GiB, never below 2^40.** **64 KiB aligned, not 2 MiB aligned.** Create + map 470-640 ms. Card memory in use +1277 MiB. |
| 1277 MiB ×5 kept alive, after 4 GiB reserved + 1 GiB private + 2 GiB default buffers + 256 MiB upload + 8 × 64 MiB GPU-upload | Higher addresses, still 1.5-2.3 TiB. **Each lands right after the previous one** (deltas exactly 0x4fd00000 in all 3 runs). 70-560 ms each. |
| 8 × 64 MiB | Mostly back to back (+64 MiB), with one or two jumps per run. Not guaranteed contiguous. |
| 28 MiB | 2 MiB aligned (its VAD starts lower, so the buffer sits inside a larger reservation). |
| One 256 MiB GPU-upload heap, 4 placed 64 MiB buffers | **The mapped pointers are contiguous at the heap offsets.** One CPU range per heap. |
| `VirtualQuery` of the pointer | `MEM_PRIVATE`, `MEM_COMMIT`, protect 0x404 (`PAGE_READWRITE \| PAGE_WRITECOMBINE`), one region of exactly the buffer's size |
| `VirtualProtect(PAGE_READONLY)` on it | **Refused (error 87).** Guards are impossible on BAR memory. |
| Aliasing it at a chosen address | `CreateHeap(GPU_UPLOAD, D3D12_HEAP_FLAG_SHARED)` is **refused** (debug layer: "SHARED may not be set when creating CPU accessible heaps"). So there is no handle to map elsewhere: confirmed impossible. |

### 9.2 CPU speed (MB/s; reads at random aligned offsets; median runs)

| memory | write: 64 MiB memcpy / non-temporal | scattered 32 B / 4 B stores | read 64 B: memcpy / MOVNTDQA | read 4 KiB | read 1 MiB | 1 MiB MOVNTDQA, 4 threads |
|---|---|---|---|---|---|---|
| normal RAM | 23,200 / 24,400 | 6.7 / 2.9 ns | 0.07 / 0.06 µs | 0.21 / 0.14 µs | 25,200 / 44,700 | 161,600 |
| custom WRITE_BACK L0 (today's shared buffer) | 22,600 / 25,000 | 7.1 / 2.7 ns | 0.06 / 0.06 µs | 0.13 / 0.14 µs | 25,000 / 45,200 | 165,200 |
| UPLOAD heap (system RAM, WC) | 23,900 / 25,000 | 9.9 / 8.9 ns | 0.33 / 0.13 µs | 11.9 / 1.7 µs | 272 / 5,175 | 17,550 |
| **GPU_UPLOAD (VRAM via BAR)** | **21,300 / 21,400** | **9.9 / 10.0 ns** | **2.44 / 1.07 µs** | **98 / 15 µs** | **41 / 523** | **465** |

- **Writes through BAR cost about what writes to RAM cost** (91 % for bulk copies, about 1.5× for scattered stores).
- **Reads through BAR are slow:**
  - ordinary loads: 40 MB/s, about 600 times slower than RAM;
  - MOVNTDQA: 0.5 GB/s, 85 times slower;
  - more threads do not help;
  - one 64-byte read is 1-2.4 µs.
- Same figures in all three runs.

### 9.3 The card's cost of reading each heap

Method:
- Each workload is its own submission.
- A draining barrier comes before the closing timestamp; the wall clock from `ExecuteCommandLists` to the fence agrees.
- Median of 5 after a warm-up. Before every round the CPU rewrites the 64 MiB, and the DEFAULT buffer is refilled by a
  card copy.
- The 5080's L2 is 64 MB, so the 64 MiB VRAM reads partly hit L2.

| heap | W1: 5000 draws, each its own 256 B root CBV + 48 B vertex buffer | W2: compute reads 64 MiB | W3: 170 dependent loads (one 32-thread group) |
|---|---|---|---|
| DEFAULT (VRAM) | 0.031 ms (0.006 µs/draw) | 0.022 ms (L2) | 23.6 µs, **139 ns/load** |
| **GPU_UPLOAD (BAR)** | **0.039 ms** | **0.018 ms** | **26.0 µs, 153 ns/load** |
| UPLOAD (system RAM, WC) | 0.088 ms (0.018 µs/draw) | 2.55 ms, **26 GB/s** | 133 µs, **783 ns/load** |
| custom WRITE_BACK L0 | 0.095 ms | 2.55 ms, 26 GB/s | 133 µs, 782 ns/load |
| opened over `VirtualAlloc` (`OpenExistingHeapFromAddress`) | **0.309 ms (0.06 µs/draw)** | 2.55 ms, 26 GB/s | 133 µs, 782 ns/load |
| opened over a `SEC_COMMIT` section (`...FromFileMapping`) | 0.315 ms (0.06 µs/draw) | 2.55 ms, 26 GB/s | 133 µs, 783 ns/load |

- For comparison, a card copy of 64 MiB from staging to VRAM takes 2.36 ms (26 GB/s).
- **The card reads a GPU upload heap at VRAM speed** (within 10-25 % of DEFAULT).
- **System memory:**
  - 26 GB/s of bandwidth;
  - 5.6× the latency of a dependent load;
  - but **cheap for many small per-draw reads**, at 0.02 µs a draw, and 0.06 µs a draw through the opened (cross-adapter)
    heaps, 3× the custom heap.
  - So 5.5k draws reading constants from the title's opened section cost the card ~0.3 ms in this pattern.
- **Reading the 4.8 fps run again** [I]: it came from bandwidth and latency-heavy D/E traffic, not from per-draw
  constants. That traffic is skinning output written and re-read over PCIe, skinned vertex fetch at 26 GB/s, and
  dependent palette loads at ~780 ns each.
- **Openings on NVIDIA:**
  - `OpenExistingHeapFromAddress` (whole allocation), `OpenExistingHeapFromAddress1` (64 MiB in the middle of a 128 MiB
    allocation) and `OpenExistingHeapFromFileMapping` (`SEC_COMMIT`) **all work**, with placed buffers.
  - `SEC_RESERVE` is refused. Debug layer: "must be a committed memory region that is not uncached".

### 9.4 Are CPU writes seen by the card with no extra call?

- **Written after the list was recorded and closed, by another thread, before `ExecuteCommandLists`:**
  - all five CPU-visible heaps, 200 rounds each;
  - **0 wrong**, with no flush, `Unmap` or other call.
- **Written while the card runs:**
  - a shader polled a word through a `globallycoherent` UAV (an SRV on the upload heap) for ~300 ms;
  - the CPU wrote the word 2-3 ms into the run;
  - **on every heap the shader never saw it.** Its polls took 10 ns each, so the word was served from the card's cache.
- **The other direction works during the run:** the shader's own store, on another cache line, reached the CPU
  0.5-1 ms after submission. After the fence, everything the shader wrote was right.
- **Reading:**
  - CPU-to-GPU visibility is established at `ExecuteCommandLists`, not during execution;
  - a line the card has already read stays stale until the next submission;
  - in-place memory therefore behaves like "the bytes as of our submit" for anything the card has touched. That is safe,
    provided the title does not rewrite data in flight: §3 item 1, the throttle.
- **Run 1 also showed:** when the CPU and the card wrote **the same 64-byte line** of BAR memory at once, the CPU's write
  was lost. Keep CPU-written and GPU-written data on separate lines; the title's allocations are separate already.

### 9.5 Debug layer

- Installed, and enabled in run 3. For the states and uses in sections 3 and 4:
  - **0 errors and 0 warnings** for GPU upload buffers created COMMON and used as CBV, vertex buffer, SRV and UAV by
    implicit promotion;
  - the same for placed buffers in opened heaps;
  - the same for the upload heap in GENERIC_READ, and for explicit COPY_DEST / read-state / COMMON transitions on the
    DEFAULT buffer.
- The only messages:
  - the two intentional refusals (SHARED on a CPU-accessible heap; `SEC_RESERVE` section);
  - one warning: the initial state UNORDERED_ACCESS of a buffer is ignored, because buffers are created COMMON.

### 9.6 What this does to the plan

**wc arena in place (BAR): go to step 1, conditional.**
- Confirmed:
  - 1277 MiB GPU-upload buffers can be made (~0.5 s once at start-up, +1.25 GiB of card memory);
  - one contiguous, 64 KiB aligned CPU range;
  - CPU writes at ~21 GB/s;
  - the card reads at VRAM speed;
  - no extra call is needed for visibility at submission;
  - the debug layer is clean.
- Settled:
  - the pointer is always above 2^40, so **ray tracing must stay off** with it;
  - guards are impossible on it, so the arena's CPU-read census (step 1) must be done on today's private arena.
- **The decisive condition is now numeric:**
  - every byte our code or the title reads from the arena costs ~25 ns per byte with ordinary loads;
  - 50 KB a frame is ~1.2 ms, and 1 MB a frame is ~25 ms;
  - with MOVNTDQA it is ~2 ns per byte.
- So step 1 must show the arena's CPU reads at a few tens of KB a frame or less, once the in-place path removes ours:
  refreshes, compares, landings, title-copy sources. **Textures in the arena must be refused** (CPU detile reads).
  Otherwise it is no-go.
- The expected gain is unchanged: 9-13 ms a frame on the submitting thread, about 5-7 ms of frame until THIN is the wall.

**C in system memory: promoted.**
- Per-draw reads from the title's opened section cost about 0.06 µs a draw on the card, about 0.3 ms a frame at 5.5k
  draws, and the card has 25-30 ms idle.
- The in-game step 2 (bind only C's range, A/B) is worth running next to step 1.
- What can still sink it: bandwidth (26 GB/s) and dependent-load latency (780 ns), if C turns out to hold more than
  constants and tables. Vertex data in C (0x14517a290's sub-blocks) is the thing to watch.

**D/E: unchanged (not feasible).**
- The probe's 26 GB/s and 780 ns per dependent load are what skinning and vertex traffic would pay.

**Next step:**
- Step 1 (census) and step 2 (C-only binding) in a diag build. Both need the source owner.
- Both are runnable in one session, no game-code patches.

