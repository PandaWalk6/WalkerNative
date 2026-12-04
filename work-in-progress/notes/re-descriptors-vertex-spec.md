# Descriptor regions A/B, uploads outside the buffer, and the bookkeeping traps: a hook spec (static RE, 2026-11-28)

Target `E:\crash\game\game_scarlett_master.exe` (static VA, base 0x140000000). Nothing was run. Every byte pattern below
was scanned against the whole of `.text`.
- **O** = observed in the disassembly, in a fault book, or in the layer's source.
- **I** = inferred.

Evidence:
- `book.0.bin` and `book.1.bin`: 40 frames each, no stack tops. Image at 0x7fffae9a0000, buffer at 0x1ba80000, A/B at
  0x1af80000..0x1ba80000.
- `callers.0.bin`: 40 frames, with stack tops. Image at 0x7fff9d9e0000, buffer at 0x9de0000, A/B at
  0x92e0000..0x9de0000.
- The per-frame meter of `bench-seriess-5080-gameplay-wide-on-ab2` (mode 1, last line): "32 MiB below the buffer" has
  55 title write faults and 27 blocks made read-only a frame; "elsewhere" has 213 and 25.
- "Trapped writes" means the book's records of `what` 9 (a fault) and 10 (a store done beside the guard). Both are
  exceptions.

The scripts are in the scratchpad, not in the repo:
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\dv\`
- `bk.py` loads the books.
- `regions.py`, `outside.py` and `allsites*.txt` do the per-range and per-writer tables.
- `devcalls.py` finds the device-method call sites.
- `sites.py` disassembles store sites.
- The pattern and slot checks reuse `..\rh_pat.py`, `..\rh_pat2.py` and `..\rh_slot.py`.

---

## 0. Short answer

| # | change | what it removes | game patch? | told | trapped writes/frame removed |
|---|---|---|---|---|---|
| 1 | **C1: arm the CPU-view alias of streaming "both" pages at 4 KiB, only over the copy's bytes** (section 3) | the refcount, flag and link stores into CPU objects that share 64 KiB pages with GPU data | **none** (layer only) | n/a | books: 66-82 of 87-90 outside. Newer run: about 160-195 of 213 "elsewhere" (I) |
| 2 | **A/B: stop guarding them**. Every byte there is written by the layer's own device methods | `record()` stores (Create*View) and `copy_simple()` memmoves (CopyDescriptorsSimple) | **none** (layer only) | the layer already mirrors these writes synchronously | books: 24.6-26.5 of 24.6-26.5. Newer run: about 54 of 55 (I) |
| 3 | **Bink planes: told-at-write hook at 0x14532f140 entry** (the game's own CLWB of the decoded frame), plus taking the plane blocks out of the guards | the Bink2Scarlett.dll decode writes | 1 entry patch (7 bytes), or an IAT wrap at bind time | **after** (complete) | books: 7.75-20.6 (only while a movie plays) |
| 4 | WC-arena half-float fill 0x145384fe0, entry hook | `vcvtps2ph` stores of a CPU-simulated buffer | 1 entry patch (6 bytes) | at write, held 2 drains | 0.25-0.45 |
| 5 | Unlock 0x144e8abe0, entry hook (the Unlock-style `(ptr,len)` point) | CPU fills of engine buffers between lock and unlock (here a memcpy in 0x1416ef290) | 1 entry patch (7 bytes) | after | 0.07 |

**No vertex or index upload was trapped outside the 174 MiB buffer, in any of the three books (O).** The only trapped
CPU-written GPU data outside it is:
- Bink planes, 8.6-23.5 % of outside traps;
- one simulation buffer in the WC arena, 0.3-0.5 %;
- one lock-and-memcpy, 0.1 %.

Everything else outside, 76-91 %, is reference counts, flag bytes, list links and resource fixups on CPU objects (O).

**Correction to `re-other-uploads.md` (O).** 0x14532f140 is not a "5-stream vertex flush of a type-9 mesh". It is the
**Bink movie's plane CLWB**:
- `rcx` is the movie object, and `byte [rcx+0x1c4] == 9` means "playing".
- The streams are the 5 planes of `BINKFRAMEBUFFERS.Frames[FrameNum]`.
- Its only caller is the movie update 0x1402ef0e0, after BinkDoFrame or BinkDoFrameAsyncWait(-1).

---

## 1. Descriptor regions A and B

### 1a. Layout and allocators (O unless marked)

The whole of A+B+C is **one placed, shader-visible CBV/SRV/UAV heap**:
- It is created in grcDevice init 0x142478440 at 0x142478eb5 by `0x145cabb00(rcx=[0x1475df188], rdx=[0x1475df190]+[0x1475df168])`.
- 0x145cabb00 calls 0x141cf3280 (CreateDescriptorHeap through device +0x70, with a placement) and keeps the heap's
  range allocator at **0x1475e7378**: `{+0 heap object (+0x30 = increment), +8 cursor, +0x10 end}`.
- The other descriptor heaps are not placed (r8 = 0 in 0x145a54700), so they are layer memory, not A/B:
  - samplers, shader-visible: 0x1475e73c0;
  - samplers, CPU-only: 0x1475e7408;
  - RTV: 0x1475e7450;
  - DSV: 0x1475e7498.

| part | what it is | allocator, entry point | state | this run (book) |
|---|---|---|---|---|
| **A** (region 0, prot 0x1004) | **persistent views**, one 32-byte slot per resource view | Init `0x14555e340(ecx = cfg[0x14a94393c] + cfg[0x14a943940])`. It takes that many slots from 0x1475e7378 with the bump allocator `0x14156c220` (thunk; body 0x14156c240, lock cmpxchg on +8) and builds a free list in the slots (`mov [rax], index+1`, last = -1). **Pop** `0x1455ac240` (thunk 0x14006de60): rcx = &out; one 64-bit `lock cmpxchg` on the packed head {hi32 counter, lo32 index}. **Free** `0x144fb0580` (thunks 0x144fb0570, 0x140108670): writes the old head index into the record's first dword at **0x144fb05b8**, then cmpxchg | pool object `[0x1475e74e0]`, slot base `[0x1475e74e8]`, packed head `[0x1475e74f0]` (lo = index, hi = counter) | slots at +0..+0xa00000 of the reservation, so n_A = 327,680 (I: B starts at +0xa00000) |
| **B** (region 1, prot 0x1404) | **per-shader-group binding tables**, two per group for 62 groups (0x141a0ddb0, table 0x147650d90: 16 B per group) | Sub-range `0x145cabe50(rcx = slots)` (thunk 0x141a0e030, called once from 0x141a0ddb0) takes `2·Σ align(n_g, 128 B)` slots from 0x1475e7378 into a second bump allocator **0x1475e7c18** `{heap, [0x1475e7c20] cursor, [0x1475e7c28] end}`. Each table object (0x18 B, vtable 0x1461e0738, built by 0x14156c1c0 ← 0x14156c190 ← 0x141a0df50) takes `u16 [desc+8]` slots, aligned 0x80, into **obj+0x10**. Never freed | `[0x1475e7c20]`, `[0x1475e7c28]` | 7 blocks, +0xa00000..+0xa70000 |
| rest of region 1 | unused (I) | - | - | no writes seen |
| C | the constant pool; holds per-draw descriptor tables (section 1d) | the page pool (`pool-allocator-re.md`) | - | game-told already |

The layer can get A+B without a pattern. `create_heap` sees the placement `(address, size)` = A+B+C, and C is
`[[0x1475df140], +[0x1475df168])`. So A+B = `[placement.address, C base)` (O for the call; I that the layer does
not already keep these numbers).

### 1b. Who writes A and B: every trapped write in the three books

| sub-range | writer | instruction | book0 / book1 / callers0, per frame | what it is |
|---|---|---|---|---|
| A, block 0 (+0x000000) | **host** (victory.exe) `0x…c45e/c464/c467` (book0), `0x…78fe/7904/7907` (callers0) | three stores, 6+3+3 bytes = `mov dword [rcx], TAG; mov [rcx+4], i; mov [rcx+8], gen` | 8.75 / 7.70 / 6.75 | **layer `descriptor::record()`** (descriptor.rs:1317-1326): the 12-byte `[VIEW_TAG, index, generation]` written by `create_cbv/srv/uav/placed_srv/placed_uav/sampler(_x)` (O for the source; I for the byte match: three consecutive stores of 6, 3 and 3 bytes) |
| A, blocks +0x0d..+0x3d | host record() | the same | 0.85 / 2.55 / 4.05 | the same: views (re)created in persistent slots as textures stream (I) |
| A, blocks +0x0d..+0x3d | VCRT memmove | | 0.12 / 0.05 / 0.05 | layer `copy_simple()` into A: the null-descriptor reset 0x14555eb70 (I) |
| A, blocks +0x0d..+0x3d | **game 0x144fb05b8** | `mov dword [rcx], edx` | 0.42 / 0.10 / 0.10 | **free-list link** written into a freed slot. Bookkeeping, class (a): the pop reads it back (`mov eax, [rdi+r9]` at 0x1455ac280) |
| **B** (+0xa00000..+0xa70000, 7 blocks) | VCRT memmove; `[rsp]` = **0x7ff72aa43a9c in victory.exe for all 546** callers0 records | | 16.3 / 15.3 / 13.6 | **layer `copy_simple()` → `titlewrite::put` → `std::ptr::copy`** (descriptor.rs:1501-1522, titlewrite.rs:181-195). `VICTORY_COPY_BESIDE` was unset, so `put` fell to a plain memmove (O) |
| **total A+B** | | | **26.5 / 25.7 / 24.6** | **98-99 % written by the layer itself**; 0.4-1.6 % game free links |

No other game writer appears in A/B in 120 frames (O). No game memcpy into A/B either: every callers0 memmove in A/B
returns into the host.

### 1c. Record size; written whole or in place

- **The slot size is `[0x1475e7000]` = GetDescriptorHandleIncrementSize(CBV_SRV_UAV) = 32 bytes** (O: stored at
  0x142478e4c from device +0x78; the layer answers 32, see descriptor.rs:4-7). Samplers are 16 bytes, in the layer's
  own heaps.
- **At creation the record is written whole** by the device method. In the layer that is the 12-byte tag record; the
  other 20 bytes of the slot are never written (O, `record()`).
- **There are no in-place field updates.** The only rewrites of a live slot are whole-record copies:
  - **0x14555eb70**: resets a texture's persistent slot `[obj+0x18]` to one of the null descriptors at
    `0x1475e7540 + 8·kind`, 32 B, then commits. Called from the texture-level publish 0x1443c4bf0 and from
    0x140121c70 and 0x1443c4d90.
  - Re-creation through Create*View.
- The free link overwrites the first dword of a slot that is already dead (O).

### 1d. When the game copies descriptors (the CopyDescriptors-like helpers), and why it never writes A/B bytes itself

**The gate (O).** Nine places test `byte [[0x148759d00]+0x18]`, a byte of the device object:
- if it is 0, they write descriptor bytes inline;
- if not, they call the device method.

**The layer sets that byte non-zero on purpose** (device.rs:611-613: "The title tests byte 0x18 before inlining a
device call"). So in this port every gated descriptor write goes through the layer.

The gates are 0x14006dc20, 0x142478440, 0x144d9f510, 0x144e31bb0, 0x144eeccb0, 0x144fd2b50, 0x144fd2bf0, 0x144fd2c60
and 0x14555eb70.

| helper | where | inline form (dead in the port) | API form (taken) | destination |
|---|---|---|---|---|
| **0x144fd2b50 / 0x144fd2bf0 / 0x144fd2c60**, called from **0x144fd29e0** (← 0x140102830, 0x140123950, 0x1404d5880; group-table builds) | SRV: src = `[obj+0x18]`, the persistent A record of the bound resource, or a null descriptor from 0x1475e7540. UAV: `[obj+0x38]` or 0x1475e7598. CBV: 0x144d9f500/0x144d9f1f0 make the record on demand. Slot = `bextr(entry, 16, 10) · [0x1475e7000]` + table base `[tbl+0x10]` | 2× `vmovups xmm` (32 B) | **CopyDescriptorsSimple(device, 1, dst, src, CBV_SRV_UAV)** via device +0xc0 at 0x144fd2bd7 / 0x144fd2c56 / 0x144fd2ce7 | **B** |
| 0x14555eb70 | null reset of an A slot (1c) | 2× xmm | +0xc0 at 0x14555ebf1, then jmp 0x144ecc830 | A |
| 0x144e31bb0 (thunk 0x144e31ba0) | placed SRV made in a scratch slot (+0x230), then copied to `[rsi+0x10] + (u16[rdi+2]&0x3ff)·32` | 2× xmm | +0xc0 at 0x144e31d58 | a table (I: B) |
| 0x14006dc20, 0x144d9f510, 0x144eeccb0, 0x142478440 | CBV creation | 16-byte V# written by hand | CreateConstantBufferView (+0x88) | A (0x14006dc20, init). For upload_cb 0x144d9f510 / 0x144eeccb0: the context's own view table at ctx+0x7440+64·slot+0x38, which is CPU memory, not A/B/C |
| **0x144d9efd0** (arena A) / **0x144eec8e0** (arena B): the **per-draw descriptor-table fill** | ymm copies of 32-byte records `[obj+0x18]` / `[obj+0x38]` / null tables, into the block from 0x142484aa0 at `rsi + ((entry>>11) & 0x7fe0)` | **ungated** `vmovups ymm` (0x144d9f059, 0x144d9f117, 0x144eec968, 0x144eeca12, 0x144eeca8d) | - | **pool C only**: game-told; the layer mirrors these slots when a draw reads the table (descriptor.rs:322-324) |

Commit after creation is **0x144ecc830(rcx = record, edx = kind)**:
- kind 0: CLWB over `[0x1475e7000]` bytes. It writes nothing.
- kind ≠ 0 (samplers): CopyDescriptorsSimple(1, `[0x1475e7010]` + rcx, rcx, SAMPLER), from the CPU-only sampler heap to
  the shader-visible one. That is layer memory.
- Its 6 callers all tail-jump into it: 0x140164f0b (SRV +0x90), 0x1412b982b (sampler_x +0x1e8), 0x141647620 (UAV
  +0x98), 0x144ecc82b (placed SRV +0x230), 0x14555ebd5 (null reset) and 0x145bdba90.
- Slot pops are followed by `mov [obj+0x18], slot` and one of these creates. The pop callers are 0x14006dc20,
  0x1406eb900, 0x1415e6c70, 0x141647460, 0x144ec5a70, 0x144ec5bb0, 0x14501f530, 0x1456ac000, 0x145b54c30,
  0x145bdb950 and 0x145c4d730, plus 17 pops in init 0x142478440 (O).

### 1e. The minimal hook set for A/B: no game patch

The layer is already the producer of every A/B byte that matters, and it mirrors each one synchronously:
- `record()` → `mirror(handle)`;
- `copy_simple()` → `mirror(dst + i·step)`.

So the guard on A/B finds only the layer's own writes, which `sync_heaps` then re-reads and finds unchanged. These are
layer changes, listed for the engineer who owns the Rust:

| id | change | where | effect |
|---|---|---|---|
| **L-A1** (recommended) | **Do not track A+B.** Build the placed heap's `written` (`watch::track(start, size, true)`, descriptor.rs:1640-1642) over C only, or over nothing. The layer finds A+B as `[placement.address, [0x1475df140])` | `create_heap` | A/B leave the guards: 0 traps, 0 re-arms (newer run: -55 faults and -27 blocks made read-only a frame, I) |
| L-A2 (if A/B must stay tracked) | `record()` writes its 12 bytes, and `copy_simple()` its `count·32`, **through the unguarded alias** (`watch::put_beside`, as `titlewrite::store` does). Note the blocks as written only if `sync_heaps` needs them; it does not, since `mirror()` already ran | descriptor.rs:1323 (`write_unaligned`) and titlewrite.rs:189-193 (`put` takes the beside path only when `VICTORY_COPY_BESIDE=1`) | the same traps removed; A/B stay armed, and the re-arms stay |
| L-A3 (verify) | A 1 Hz net over A/B: compare each slot's first 12 bytes with the record the layer last wrote (`host.copied`). Count slots that changed without a device call. Exclude a slot whose first dword is not `VIEW_TAG` and whose old record had been freed: that is a free link | `sync_heaps` side | must be 0; otherwise a raw writer exists and A/B go back to tracking |

**Why L-A1 is safe (O, except the last point):**
- Game code never writes descriptor content into A/B while device+0x18 ≠ 0. The nine gates are the only inline paths;
  the ungated ones (0x144d9efd0, 0x144eec8e0) write pool C.
- The free list (0x144fb05b8) and its build at init (0x14555e340, before any view exists) write only dead slots.
- The books show no other game writer in A/B.
- That nothing outside this enumeration writes there is **I**. L-A3 checks it.

**Game hooks, only if the layer wants a told stream from the game anyway.** Neither is needed for L-A1.

| id | patch point | pattern (hex; `??` = rip-relative disp32 or rel32) | registers | told |
|---|---|---|---|---|
| H-A1 | **0x144ecc830 entry** (commit). It is 16-byte aligned, has no pdata, and nothing branches into its first 16 bytes. Replace the first 7 bytes (`sub rsp,0x28; mov r9,rcx`, 2 whole instructions) with `E9 rel32 90 90`, using one 8-byte `lock cmpxchg` on the aligned qword. The trampoline re-executes the 7 bytes and jumps to 0x144ecc837 | `48 83 EC 28 49 89 C9 85 D2 75 22 8B 05 ?? ?? ?? ?? 49 8D 44 01 FF 49 83 E1 C0 66 41 0F AE 31 49 83 C1 40 49 39 C1 76 F2 48 83 C4 28 C3` (45 B, 1 hit, unique at 9) | rcx = record, edx = kind. For kind 0 tell `(rcx, u32[0x1475e7000])`, where the slot address is the disp at +0xd. Clobbers nothing beyond rax, r9 and flags | **after** (the device method already wrote it). Covers A creates and resets, not B |
| H-A2 | none. The B copies are gated to CopyDescriptorsSimple, so the layer's `copy_simple` already sees `(dst, count·32)` exactly | - | - | - |
| class (a) | **free link 0x144fb05b8**, in 0x144fb0580 (leaf, no pdata) | `48 89 C8 48 2B 05 ?? ?? ?? ?? 4C 8B 05 ?? ?? ?? ?? 31 D2 49 B9 00 00 00 00 FF FF FF FF 49 BA 00 00 00 00 01 00 00 00 49 F7 70 30` (43 B, **3 hits**: 0x14047c960 = RTV pool `[0x1475e7518]`, 0x144fb0580 = A, 0x1456c2f20 = DSV `[0x1475e7530]`) | **Disambiguate by disp:** take the hit whose `sub rax,[rip+d]` at +3 resolves to the A base slot. That slot is the target of `mov [rip+d], rax` at **0x14555e340+0x3f** (pattern below, unique). The store site is hit+0x38 | for the verify classifier only |

| helper pattern | address | bytes | hits |
|---|---|---|---|
| A init. Disp offsets give the slots: +0x11 → 0x1475e7378, +0x3b → 0x1475e74e0, **+0x42 → 0x1475e74e8**, +0x49 → 0x1475e74f0. Each target is the instruction's end + disp; the last one is a `mov qword [rip+d], imm32`, which ends at +0x51 | 0x14555e340 | `56 57 48 83 EC 28 48 89 CE 48 8D 7C 24 20 48 8D 0D ?? ?? ?? ?? 41 B9 01 00 00 00 48 89 FA 49 89 F0 E8 ?? ?? ?? ?? 48 8B 07 48 85 C0 74 5A` | 1 (unique at 21) |
| A pop (3 look-alikes: RTV 0x142474350, DSV 0x1424743c0; pick by the disp at +0xd → 0x1475e74e8) | 0x1455ac240 | `56 57 53 48 8B 05 ?? ?? ?? ?? 4C 8B 0D ?? ?? ?? ?? 45 31 C0 41 BB FF FF FF FF 48 BE 00 00 00 00 FF FF FF FF 4C 8B 50 30 48 8B 15 ?? ?? ?? ??` | 3 |
| B sub-range (+0x2b → 0x1475e7c18, +0x3a → 0x1475e7c20, +0x57 → 0x1475e7c28) | 0x145cabe50 | `56 57 48 83 EC 28 48 8B 05 ?? ?? ?? ?? 48 89 CE 48 8D 7C 24 20 48 8D 0D ?? ?? ?? ?? 41 B9 80 00 00 00 48 89 FA 49 89 F0 48 89 05 ?? ?? ?? ??` | 1 (unique at 28) |
| range allocator body | 0x14156c240 | `56 57 53 48 8B 01 4C 8B 59 10 49 8D 71 FF 49 F7 D9 4C 0F AF 40 30 4C 8B 51 08 4A 8D 3C 16 4C 21 CF 4A 8D 1C 07 4C 39 DB 77 18 4C 89 D0` | 1 |
| placed heap creation | 0x145cabb00 | `56 57 48 83 EC 28 48 89 CF 48 8B 0D ?? ?? ?? ?? 48 89 D6 31 D2 48 8B 01 FF 50 78 89 C1 48 89 F0 31 D2 49 89 F8 48 F7 F1 48 8D 0D ?? ?? ?? ??` | 1 |
| B group-table copy | 0x144fd2bf0 | `48 83 EC 28 49 8D 40 38 4D 85 C0 4C 8D 05 ?? ?? ?? ?? 4C 0F 45 C0 B8 10 0A 00 00 4D 8B 08 C4 62 78 F7 C2 44 0F AF 05 ?? ?? ?? ?? 49 01 C8` | 1 |
| B group-table copy (two identical bodies; only their disp differs: null tables 0x1475e7540 / 0x1475e7570) | 0x144fd2b50, 0x144fd2c60 | `48 83 EC 28 4D 85 C0 74 44 8B 02 49 83 C0 18 BA 10 0A 00 00 4D 8B 08 C4 E2 68 F7 C0 0F AF 05 ?? ?? ?? ?? 48 03 41 10 48 8B 0D ?? ?? ?? ??` | 2 |
| null reset | 0x14555eb70 | `56 48 83 EC 30 89 D0 48 89 CA 48 8B 49 28 83 7A 08 00 74 10 44 89 C2 41 89 C0 48 83 C4 30 5E E9 ?? ?? ?? ?? 48 8B 05 ?? ?? ?? ?? 0F B6 52 3E` | 1 |
| per-draw table fill (pool C) | 0x144d9efd0 | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 80 7A 0B 00 4C 89 C6 48 89 D7 48 89 CB 4C 8D B1 80 D8 FE FF 4C 8D 62 18 0F 84 ?? ?? ?? ?? 31 ED` | 1 |
| the same, arena B | 0x144eec8e0 | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 80 7A 0B 00 4C 8D A9 00 DD FE FF 48 8D 5A 18 0F 84 ?? ?? ?? ?? 31 ED 41 BA 0C 02 00 00` | 1 |

---

## 2. Trapped writes outside the 174 MiB buffer and outside A/B

### 2a. Totals by class (O; classes from the store instruction at each site, 76 sites)

| class | book0 /fr | book1 /fr | callers0 /fr | share |
|---|---|---|---|---|
| reference count / atomic counter (`lock inc/dec/xadd/or`) | 73.7 | 69.7 | 55.0 | 63-82 % |
| flag byte (`or`/`and` byte) | 7.35 | 7.2 | 10.6 | 8-12 % |
| field / list link / vtable store (`mov`) | 0.55 | 0.35 | 0.05 | <1 % |
| resource place and fixup (vtable, page map, pointer relocation: 0x144da6330, 0x144da62a0, 0x1455b1d8f) | 0.38 | 0.78 | 1.15 | ~1 % |
| **Bink2Scarlett plane decode** (GPU data) | **7.75** | **8.28** | **20.6** | 9-24 % |
| **WC-arena half-float fill 0x145384ff5** (GPU data) | 0.25 | 0.33 | 0.45 | <0.5 % |
| memcpy (`[rsp]` 0x1416f072d in 0x1416ef290: lock+memcpy into the WC arena; 0x1455dbef7 in 0x1455dbcf0) | 0.07 | 0.07 | 0.07 | 0.1 % |
| **total** | **90.0** | **86.7** | **87.9** | |

Where these writes land (O):
- **3,453-3,588 records, 99.5 %,** are in the **streaming region's CPU view**, 0x1_0c4f_0000..0x3_7500_0000.
- 13-19 records are in the WC arena 0x9_6393_0000 / 0x9_63c7_0000.
- There are 182-201 blocks across 100-110 different 16 MiB ranges. **No range is hot.** The busiest is a Bink plane set
  at 9-13 records a frame. The rest are 1-5 records a frame each, spread over the whole 16 GiB view.

### 2b. Busiest 16 MiB ranges (O)

| book0 range | /fr | top writers | callers0 range | /fr | top writers |
|---|---|---|---|---|---|
| 0x2_fa00_0000 | 9.0 | **Bink 310**, 0x144dd1d70 45 | 0x2_4700_0000 | 12.8 | **Bink 514** |
| 0x1_1100_0000 | 5.4 | 0x144f38b80 140, 0x144e4e0f0 38, 0x144dd1d70 26 | 0x2_ed00_0000 | 8.4 | **Bink 311**, 0x144e9d290 16 |
| 0x1_7100_0000 | 4.9 | 0x144e4e3b0 161, 0x144dd1ca0 30 | 0x1_8800_0000 | 4.7 | 0x144e4e3b0 153, 0x144dd1ca0 33 |
| 0x3_6c00_0000 | 4.3 | 0x144e4e3b0 134, 0x144dd1ca0 34 | 0x2_c200_0000 | 4.2 | 0x144e4e3b0 131, 0x144dd1ca0 35 |
| 0x1_1500_0000 | 3.9 | 0x144e4e3b0 101, 0x144dd1ca0 38 | 0x2_ec00_0000 | 4.1 | 0x144e4e3b0 61, 0x144f38b80 42, 0x144dd1ca0 36 |
| **0x1_1600_0000** | 3.8 | **0x144dd1d70 143** | 0x1_7900_0000 | 2.7 | 0x144e4e3b0 54, 0x144dd1ca0 37 |
| 0x1_3500_0000 | 3.5 | 0x144f38b80 70, 0x144dd1d70 64 | 0x2_4000_0000 | 2.0 | 0x144dd1d70 78 |
| 0x2_bc00_0000 | 2.8 | 0x144f38b80 72, 0x144dd1d70 38 | 0x2_8500_0000 | 2.0 | 0x144dd1d70 45, 0x144f38b80 33 |
| 0x1_2e00_0000 | 2.8 | 0x144f38b80 72, 0x144dd1d70 38 | 0x1_7200_0000 | 2.0 | 0x144e4e3b0 38, 0x144dd1ca0 38 |
| 0x1_5b00_0000 | 2.7 | 0x144fb2290 (leaf 0x144fb22be) 72, 0x144dd1ca0 35 | 0x2_9100_0000 | 1.6 | 0x144f38b80 35, 0x1450289c0 13 |
| **0x2_2800_0000** | 2.5 | 0x144e4e3b0 59, 0x144dd1ca0 40 | 0x2_c000_0000 | 1.4 | 0x1451f37e0 18, 0x14063a460 9, 0x140338190 9, 0x14017dc60 9 |

The newer run's busiest "elsewhere" ranges, 0x2_2600_0000 and 0x1_1600_0000, belong to the same streaming CPU view and
the same writer families (I).

### 2c. The writers, read from their code

| function (site) | records, 3 books | instruction | object and field | class | evidence that the GPU does not read it |
|---|---|---|---|---|---|
| **0x144dd1d70** (0x144dd1d87, 0x144dd1d92) | 3,464 | `lock dec dword [rcx+0x10]`, then the parent `[rsi+0x10]` | **Release** of a binding's resource R = `[binding+0x10]`. R+0x10 is the u32 refcount and R+0x18 the parent. At 0 it calls `[[R]]` (vtable slot 0, the destructor) | refcount | R starts with a vtable: a C++ object. The GPU reaches memory only through GPU-view addresses named in descriptors and views. These bytes are 8-byte-aligned counters in objects (O for the code, I for "no view names them") |
| **0x144e4e3b0** (0x144e4e3d4, 0x144e4e3e1) | 1,618 | `lock inc [rbx+0x10]`, `lock inc [[rbx+0x18]+0x10]` | **AddRef** when a shader-variable binding is made (binding from 0x144da2d90, `[rax+0x10] = R`, `or [rax+0xd],0x10`) | refcount | the same object (O) |
| **0x144f38b80** (0x144f38ba9, 0x144f38bb4) | 1,419 | `lock dec [rcx+0x10]` / `[rsi+0x10]` | Release by kind (`edx-1` through jump table 0x14676cc54) | refcount | the same |
| 0x144dd1ca0 (0x144dd1d0f, 0x144dd1d2c) | 722 | `lock dec [rcx+0x10]`, `lock dec [rcx+8]`, `lock dec [rsi+0x30]` | Release by binding kind byte `[rcx+0xf]-0x11` | refcount | the same |
| 0x144e9d290 (0x144e9d2ae) | 735 | `or byte [r9+0x9e], 1` | a flag byte of the object r9 | flag | a byte flag in a CPU object (I) |
| leaf 0x144e9d800 (sites 0x144e9d821, 0x144e9d84f) | 240 | `or byte [r9+0x31], 0x80` over the arrays `[[rcx+0x50]]` and `[[rcx+0x58]]` | flag on each element | flag | (I) |
| leaf **0x144fb2290** (0x144fb22be/22c7) | 148 | `lock inc [rax+8]` / `[rax+0x10]` | AddRef by binding kind | refcount | (O) |
| leaf **0x144e4e0f0** (0x144e4e0f5) | 100 | `lock inc [rcx+0x10]`, parent +0x18 | AddRef(R), 42 callers | refcount | (O) |
| 0x1450289c0.. (0x1450289d6/e3) | 127 | `lock inc [rcx+0x10]` (+ parent) | AddRef in a binding copy (`[rcx]=rdx`, `[rcx+8]=2`) | refcount | (O) |
| 0x1451f37e0, 0x140338190, 0x14063a460, 0x14017dc60 | 154 | `lock inc word [rsi+0x3a]`, `lock inc word [rbx+0x3a]`, `lock inc word [rax+0xde]`, `lock xadd [rcx+0x3c]` | u16 and u32 counters, mostly in **one block** per book (0x2_a41b_0000 / 0x2_c0ac_0000) | counter | (I) |
| 0x144da6330 (0x144da6341, 0x144da644c, 0x144da63f8, 0x144da6404), 0x144da62a0 (0x144da62bc), 0x1455b1d8f | 92 | `mov [rax], vtable 0x146209118`, `mov [rdx+r9*8+0x10], size<<44 \| addr`, `mov [rsi], [rsi]+delta` | **resource placement**: vtable, the pgBase page map, pointer relocation in a resource's virtual chunk | fixup | written once at Place (I) |
| 0x144ff4b00, 0x145206350, 0x140328660, 0x1452c9fb0, 0x145070b70, 0x144dd6c60, 0x1401acbb0, 0x140878bb0, 0x144a40220, … (≤ 35 each) | ~250 | `lock inc/dec [..+0x10]`, `and byte [rax+0x9c], 0xfb`, `mov qword [rsi+0x40], 0` | the same object families | bookkeeping | (O) |
| **Bink2Scarlett.dll** | 1,466 | (DLL) | **movie planes** | **upload** | section 2d |
| **0x145384fe0** (0x145384ff5) | 41 | `vcvtps2ph [r8+rdx*2], ymm0` | f32 → f16 conversion into a buffer at `[0x1498fb588] + frame·stride` (0x1406e97c0) | **upload** | section 2d |
| memcpy ← 0x1416ef290 (`[rsp]` = 0x1416f072d) | 1, plus 6 in book0/book1 in the same block with no stack top (I: the same caller) | VCRT | lock 0x144db7900 → memcpy(`L.ptr`, `[0x148406460]`, 4·`[0x14840645c]`) → unlock 0x144e8abd0 | **upload** | section 2d |
| memcpy ← 0x1455dbcf0 (`[rsp]` = 0x1455dbef7) | 2 | VCRT | 16-byte blockwise transform (0x145642c50), then a copy into the streaming view | resource load (I) | once |

### 2d. The real uploads, and their hooks

**Vertex and index buffers: nothing to hook per frame (O, books).**
- The engine lock 0x145121690 (24 callers, plus wrapper 0x145121550 ← thunk 0x144db7900, 92 callers) maps a buffer's
  GPU-view address to its CPU-view address:
  - `L+0` = pointer, `L+8` = pitch (textures only), `L+0x18` = bytes;
  - `L+0x10` = the D3D object to Map, if any; `L+0x30` = the buffer; `L+0x3c` = mode.
  - 0x145121980 is only its texture branch (the XG layout).
- Unlock 0x144e8abe0 (23 sites, one of them the thunk 0x144e8abd0, which has 115 callers) unmaps only when `L+0x10`
  is set.
- In 120 frames, the only CPU fill of a locked buffer that trapped is the 0x1416ef290 memcpy, 0.07 a frame.
- Resource-file vertex and index data are physical chunks filled by DirectStorage: a known event, not a CPU write (I,
  from `pc-like-memory.md` F24/F25).

**H-B1: Bink planes, told at write. 7.75-20.6 traps/frame, only while a movie plays.**

| item | value |
|---|---|
| patch point | **0x14532f140 entry**: 16-byte aligned, has pdata, no branch into its first 16 bytes (O). **One caller**, 0x1402ef35d (`mov rcx, rsi; call`) in the movie update 0x1402ef0e0. The call's rel32 straddles a 16-byte boundary, so patch the entry, not the call |
| pattern | `56 57 53 48 83 EC 20 80 B9 98 01 00 00 00 0F 85 ?? ?? ?? ?? 8A 81 C4 01 00 00 48 89 CE 3C 09 0F 85 ?? ?? ?? ?? 48 63 5E 6C 48 8D 04 9B` (45 B, 1 hit, unique at 20) |
| patch | replace the first 7 bytes (`push rsi; push rdi; push rbx; sub rsp,0x20`, 4 whole instructions) with `E9 rel32 90 90`, by one 8-byte `lock cmpxchg` on `[0x14532f140, +8)` (byte 7, 0x80, unchanged). The trampoline re-executes the 7 bytes and jumps to 0x14532f147 |
| registers at entry | **rcx = movie object M** (O) |
| layout (O, from 0x14442f760 and 0x14532f140) | M+0x50 = HBINK. **M+0x58 = BINKFRAMEBUFFERS**: +0 TotalFrames, +4 YAW, +8 YAH, +0xc cRcBW, +0x10 cRcBH, **+0x14 FrameNum (= M+0x6c)**, +0x18 Frames[]. Each set is 0x50 bytes = 5 planes {Y, cR, cB, A, H}, each 0x10 bytes: **{+0 Buffer (u64), +8 Allocate (u32), +0xc Pitch (u32)}**. M+0x160 = plane texture objects, index `5·set + k`, each with u16 width at +0x38 and u16 height at +0x3a. M+0x198 is a "disabled" byte; M+0x1c4 = state, 9 = playing |
| the tell, done in Rust (stub: save rcx, rdx, r8-r11, xmm0-5, align, call, restore) | if `byte[M+0x198]==0 && byte[M+0x1c4]==9`: n = `i32[M+0x6c]`; set = M + 0x70 + 0x50·n; for k in 0..5 with `u32[set+0x10k+8] ≠ 0`: ptr = `u64[set+0x10k]`, tex = `u64[u64[M+0x160] + 8·(5n+k)]`, **len = ((u16[tex+0x38]+0xff) & ~0xff) · u16[tex+0x3a]**, which is 0x1405ec160's formula, the same bytes the game CLWBs |
| told | **after**: the frame was decoded and waited for. Every path to 0x1402ef35d follows BinkDoFrame, or BinkDoFrameAsyncMulti + BinkDoFrameAsyncWait(-1), or a "not yet" BinkWait that re-flushes the same set (O). Publish once, no hold |
| layer side | the plane ranges are CPU-view addresses of the streaming region, 9 blocks per set here. Take them out of the guards while told: the same idea as the ledger's exempt ranges, keyed by the ranges told |
| alternative (no code patch) | the loader binds the game's Bink imports itself. Wrap **BinkRegisterFrameBuffers** (IAT 0x146794220, rdx = M+0x58), **BinkDoFrame** (0x1467941c8) and **BinkDoFrameAsyncWait** (0x1467941d8). After a successful return, tell the planes of `fb->Frames[fb->FrameNum]` as `Pitch × height`, using YAH for Y and A and cRcBH for cR and cB. The H plane's height is unknown (I), so the entry hook is exact where this is not |

**H-W1: the WC-arena half-float writer (optional, 0.25-0.45/frame).**
- Patch point: 0x145384fe0, a leaf with no pdata, 16-byte aligned. Callers: 0x1406e9513, 0x141054e15, 0x143eec03d,
  0x143eec15e.
- Pattern: `83 C2 07 83 E2 F8 74 1D 89 D0 31 D2 0F 1F 40 00 C5 FC 10 04 91 C4 C3 7D 1D 04 50 03 48 83 C2 08 48 39 C2 72 EB C5 F8 77 C3`
  (41 B, 1 hit, unique at 8).
- Patch: the first 6 bytes (`add edx,7; and edx,-8`) become `E9 rel32 90`, by one qword cmpxchg. The loop target
  0x145384ff0 is outside the patched bytes.
- Tell at entry: `(r8, 2·((edx+7) & ~7))` with rcx = source f32. **At write**, so hold it 2 drains, like memcpy.
- Leaving it on the old path costs one block's traps.

**H-L1: Unlock, the Unlock-style `(ptr,len)` point (optional, ≤ 0.1/frame here).**
- Patch point: 0x144e8abe0, a leaf with no pdata, 16-byte aligned.
- Pattern: `49 89 C8 48 8B 49 10 48 85 C9 75 01 C3 49 8B 50 30 0F B7 42 10 41 89 C1 41 81 E1 80 1F 00 00 66 41 81 F9 80 09 75 19 0F B7 52 0E 66 81 FA 00 01`
  (48 B, 1 hit, unique at 10).
- Patch: the first 7 bytes (`mov r8,rcx; mov rcx,[rcx+0x10]`) become `E9 rel32 90 90`. Its own `jne 0x144e8abed` lands
  past them (O).
- Entry rcx = L. Tell `(u64[L+0], u32[L+0x18])` when `u64[L+0] ≠ 0` and `byte[L+0x3c] ≠ 1` (mode 1 = read-back,
  `pc-like-memory.md`). Told **after**.
- Bink's 5 plane locks also pass through here, at the 5 return sites in 0x14442f760, but write nothing. Skip them by
  `[rsp]` or accept them: the content compare sends nothing.

---

## 3. The bookkeeping class: how to stop trapping it without hooks

### 3a. Why these blocks are guarded (O)

The written block's **GPU-view alias** is a CPU-view block + **0x4_0000_0000**. That alias was taken, asked about or
known by the layer within the same 40 frames for **180 of 180** written CPU-view blocks in book0 and **199 of 199** in
callers0. No other offset fits: +0x3_0000_0000 explains 9 and +0x5_0000_0000 explains 6. 177 of 182 blocks also have
`Alias` records (what = 6).

So each trap is a **CPU-object store into a 64 KiB CPU-view block that the layer made read-only because a GPU copy
(texture or buffer) lies over the same physical page's GPU-view address.**

### 3b. The allocator that puts them together (O unless marked)

**The streaming region** is set up by 0x141e6c110:
- **two XMemVirtualAlloc reservations** of the same size:
  - CPU view: `(0, bytes, 0x20402000, flags 0x21, prot 4)` → `[0x149e1dac0]`;
  - GPU view: `(…, flags 3, prot 0x801)` → `[0x149e1dad0]`;
  - size `[0x149e1dac8]`;
- one physical-page allocation, `XMemAllocatePhysicalPages(ecx = 0x380, …)` at 0x141e6c22d;
- a page state table, `[0x1471bfb08]`, one u64 per 64 KiB page:
  - bit 62 = CPU-mapped, bit 63 = GPU-mapped (O, `pc-like-memory.md`);
  - bits 2-17 = the 4 KiB slots in use (I, from `shr ecx,2; cmp ax,cx` in 0x144f8f040);
  - bits 41-61 = the link in a free-class list (O, `shr 0x29; and 0x1fffff`).

So CPU objects and GPU payload are **in the same pair of reservations, on the same physical pages**, and they differ
only by which view maps them.

**Resource-file chunks are allocated by `0x14014c640(rcx = ctx, rdx = map M)`.** M+0 = virtual count, M+1 = physical
count, M+0x18 + 0x18·i = {address, size}.

| chunk | size | allocator | mapping (kind for 0x1400f7c20) | can share a 64 KiB page with GPU data? |
|---|---|---|---|---|
| virtual, large | > 0xf001 | `0x14221b9e0`: whole 64 KiB pages | **kind 1, CPU only** (`cmp i, vcount; setb dl`, 0x14014c7b8) | no: no GPU alias, never trapped |
| physical, large | > 0xf001 | `0x14221b9e0` | kind 0, both | only with itself |
| **virtual, small** | **≤ 0xf001** | **`0x1452384c0(ctx, dx = size, r8b = 0)`** → 0x145238590: `ceil(size/4 KiB)` slots in a partly used 64 KiB page, from the free-class lists `[0x1471bfb08]+0x74+4n`, **any page** | **page mapped kind 0, both** (a fresh page: `xor edx, edx` before `call 0x1400f7c20` at 0x145238579) | **yes** |
| **physical, small** | ≤ 0xf001 | the same, with `r8b = 1` (`cmp i, vcount; setae r8b`, 0x14014c737): it walks the same lists for a page with bit 63 set | kind 0 | **yes** |

**The allocation unit is 4 KiB** (O):
- the slot count is `(size + 0xfff) >> 12` (0x1452384d3-dd);
- the address is `[0x149e1dac0] + (page << 16) + (slot << 12)` (0x1452384ec-500).

**So a 4 KiB page never holds bytes of two chunks.** A 64 KiB page often holds virtual chunks (the objects with the
refcounts: R, bindings, dictionaries) next to physical chunks (vertex/index data and small textures).

The objects written are C++ objects: a vtable at +0, a u32 refcount at +0x10, a refcounted parent at +0x18, flag bytes
at +0x31/+0x9c/+0x9e, u16 counters at +0x3a/+0xde (2c). That they sit in **virtual** chunks follows RAGE's split of
resource memory into a virtual (CPU objects) segment and a physical (GPU payload) segment (**I**). The books' addresses
alone cannot show the 4 KiB offset: they record 64 KiB blocks only.

### 3c. Proposals

**C1 (recommended, no hooks, exact by the allocator's design): arm the CPU-view alias at 4 KiB.**
- When a copy over GPU-view range `[g0, g1)` in the streaming region makes its CPU-view alias read-only, protect only
  the 4 KiB pages `[align_down(g0 − 0x4_0000_0000, 4 KiB), align_up(g1 − 0x4_0000_0000, 4 KiB))`. The offset is
  `[0x149e1dad0] − [0x149e1dac0]`, read at run time. Do not protect the whole 64 KiB block.
- Writes into neighbouring virtual chunks then hit unprotected 4 KiB pages and never trap.
- Keep the journal and the dirty unit at 64 KiB: a fault still notes the whole block. Only the arming is narrowed.
- This is possible because the runtime maps title pages as plain `MapViewOfFile3(..., PAGE_READWRITE)` views of
  pagefile-backed sections, with no large pages (xmem.rs:3518-3535). `VirtualProtect` works at 4 KiB on such views (I).
  watch.rs fixes `PAGE = 64 KiB` (watch.rs:36-39) for tracking and copying, not for protection.
- Apply it only where the table says the page is mapped in both views (bits 62 and 63 set) and the alias lies in the
  region's CPU view. Everything else stays as today.
- Expected: all of section 2a's bookkeeping rows, **66-82 traps/frame in the books, about 160-195 of the newer run's
  213** (I). It also cuts "blocks made read-only" there.
- Risk: more `VirtualProtect` regions in the VAD, bounded by the pages that have copies.

**C2: by size class. This tells you where C1 is needed, not a fix.**
- Pages holding large virtual chunks are CPU-only (kind 1), with no alias.
- Pages holding large physical chunks have no CPU objects. In the table, such a page is all slots used and bits 18-19
  set (I, from 0x145238590's tests on `0xc0000`).
- Only **small-chunk pages** (a partial 4 KiB slot mask) mix the two. So C1 is needed only for pages whose table entry
  shows a partial mask or came from 0x1452384c0. A layer that wants fewer 4 KiB arms can use full 64 KiB arming for
  full pages and 4 KiB arming for small-chunk pages.

**C3: cheaper, riskier. Do not arm the CPU-view aliases of physical-chunk copies at all.**
- Treat them as changed only by known events: DirectStorage writes, mapping changes, and the level alloc and free
  hooks already in pagekinds. Add the 1 Hz digest net, as for `VICTORY_GPU_ONLY`.
- Books: in 120 frames, no title code wrote GPU payload in these pages except through Bink (H-B1 tells those) (O).
- But "physical chunks are never CPU-written after Place" is **not proven** (`pc-like-memory.md`), and engine-buffer
  locks with mode 2 can write them. Pair C3 with H-L1.

**Not a fix: emulating by writer.** `VICTORY_STORE_BESIDE` already does these stores beside the guard, but each one is
still an exception, and that cost is the problem.

---

## 4. Ranking by trapped writes per frame removed

| rank | change | books (per frame) | newer run (per frame, I) | game patches | risk |
|---|---|---|---|---|---|
| 1 | **C1** 4 KiB arming of streaming "both" aliases (section 3) | 66-82 | ~160-195 (also cuts the 25 re-arms) | 0 | medium: a watch.rs protection-granularity change |
| 2 | **L-A1** untrack A+B, with the L-A3 net (section 1e) | 24.6-26.5 | ~54 of 55 (and 27 re-arms) | 0 | low |
| 3 | **H-B1** Bink plane tell plus exempting the planes (section 2d) | 7.75-20.6 (movie playing) | ~20-50 (I) | 1 (or an IAT wrap) | low |
| 4 | H-W1 half-float writer | 0.25-0.45 | <1 | 1 | low |
| 5 | H-L1 Unlock | 0.07 | <1 | 1 | low |
| - | free links in A (0x144fb05b8) | 0.1-0.4 | removed by rank 2 | 0 | - |

Ranks 1-3 together remove **about 97-99 % of the trapped writes that remain outside the 174 MiB buffer** (books: from
113-116 a frame to about 1-2; I for the newer run).

---

## 5. Notes for the implementer

1. **A/B need no game patch.** The game cannot write descriptor bytes there while the layer's device has byte 0x18 set
   (O). Keep that byte set: clearing it would bring back the inline 32-byte copies into B and the hand-written V#s.
2. **Pool C still gets raw descriptor copies** from 0x144d9efd0 and 0x144eec8e0, which are ungated. The layer mirrors
   them when a draw reads the table, not through `sync_heaps` (descriptor.rs:322-324, the capped host heap). So
   exempting C from guards (ledger mode 1) does not hide them (I: from the comment and the cap, not traced further).
   This answers point 5 of `ledger-implementation-notes.md` ("descriptor heaps … I have not checked") for C. A and B
   are inside the mirrored count, which is why their guard still costs.
3. **Bink plane blocks** are also kind-0 streaming pages with texture copies. With H-B1 told, they can leave the guards.
   Without H-B1, C1 does not help them, because the planes are the copy itself.
4. **Patterns that are not unique** (the free link 0x144fb0580, the pop 0x1455ac240, the twin B copies 0x144fd2b50 and
   0x144fd2c60): resolve them by the rip-relative disp against a slot read from a unique pattern (1e), never by
   address.
5. **Unproven (I):**
   - the A/B split +0xa00000, read from the books;
   - that the refcounted objects are in virtual and not physical chunks;
   - that 4 KiB `VirtualProtect` behaves on the runtime's section views exactly as on ordinary views;
   - the per-frame counts for the newer run, scaled from the books' class shares.
