# The game's constant/skinning pool: reverse-engineered (2026-11-28)

Target: `E:\crash\game\game_scarlett_master.exe` (image base 0x140000000; in the run the loader put it at
0x7fffae9a0000, so runtime address - 0x7fffae9a0000 + 0x140000000 = static address).
Evidence: fault book `fault-sites/book.0.bin` (40 frames, replay at ~200 s, candidate-5080-graphics-noback diag build,
graphics buffer start=0x1ba80000 len=0xae00000) plus static disassembly with capstone (`tools/*.py`).

## Who writes the 174 MiB buffer (40 frames)

- 19,625 fault/store-site records land in the graphics buffer. Only 4,660 land anywhere else, so this buffer is about **81 %** of all trapping.
- About 40 % of the buffer's records come from `memcpy`/`memset` in VCRUNTIME140, called by the game. The rest come from these game functions:

| function | records | what it is |
|---|---|---|
| 0x140188430 | 3187 | writes a 0x18-byte fence/owner record taken from the pool |
| 0x144d9f200 / 0x144d9efd0 | 1824 / 1556 | AVX copies of constants (ymm stores) into pool memory |
| 0x144e9b480 | 1776 | **page take**: writes the 0x18-byte trailer at the end of every new page |
| 0x144e333f0, 0x142474a90, 0x145244d50, ... | ~1.5k | other constant writers |

Each newly taken page faults on its first write: the trailer at its end. So the trap cost scales with pages handed out, not with bytes written.

## The allocator

- `pool_init(base, page_count, page_size)` is at **0x14247ac20**. Its only caller is 0x142478440, which reads its arguments from globals 0x1475df140 / 0x1475df158 / 0x1475df160.
- It sets these globals:
  - `0x1475df1b8` = pool base (CPU VA = GPU VA)
  - `0x1475df1c0` = page table, `page_count` entries of **0x58 bytes** each
  - `0x1475df1c8` / `0x1475df1cc` = page count / page size
- Each page descriptor:
  - +0x00 and +0x08: free-list links
  - +0x10: page CPU address (64-bit)
  - +0x18: state. -1 means free; -2 means taken, set in 0x1400049b0.
  - +0x20: reference count. It starts at 1 when the page is taken. 0x144d9f420 adds a reference; 0x144da9f80 drops one and frees the page at 0.
  - +0x28 and +0x50: -1
  - +0x48: list of fences or records
- Bump allocation is `alloc(ctx, size, align)` at **0x144d9f400** (thunk) → 0x144d9f450:
  - The per-context cursor sits at ctx+0x12780+0x90 and the bytes left at +0x98; the current page is at +0x88.
  - The cursor moves **downward**: `new = align_down(cursor - size)`. The fast path is 0x144d9d9a0.
  - When the page runs out, `take_page` (0x1400049b0 → 0x144e9b480) runs.
  - When no page is free, it spins and sleeps in 0x14092eca0 until the GPU finishes with old pages.
- Pages taken by a context are chained at ctx+0x121f8. Released pages are chained at ctx+0x12200, with a count at +0x12208.
- 0x144d9f500 is `alloc + memcpy`: the common "upload this constant block" helper.

## Where the pool memory comes from

0x141e86440 sets up the GPU memory:

1. It reserves one placeholder range: `XMemVirtualAlloc(0, total, MEM_RESERVE|PLACEHOLDER, flags=7, PAGE_NOACCESS)`. Flags 7 includes ADDRESS_32BIT, so the range must sit **below 4 GB**.
2. It splits the range with `VirtualFree(..., 0x8002)` into 4–5 regions.
3. It commits each region with its own console protection. The pool (the third region, written to 0x1475df140) gets **0x8404, which is write-combined**: the CPU writes it and never reads it.
4. It backs each region with `XMemAllocatePhysicalPages` and `XMemMapPhysicalPages`.

This is exactly the contract of a D3D12 upload heap. The only thing that ties it to the console's layout is the 32-bit address flag.

## What it means for a PC-native path

The game already keeps the dirty set for this buffer: the page table says which pages are taken, and each context's cursor says how far into its page it has written. So the layer does not need guard pages or write-watch on this range at all.

**Plan (switch, e.g. `VICTORY_POOL_TABLE`):**

1. Find the globals at start-up. Pattern-scan the image for `pool_init`'s prologue, then read the rip-relative stores to get the slot addresses. Do not hard-code RVAs: they break on a game update.
2. Treat the pool range like `GRAPHICS_NO_BACK`, and also take it out of the guard and write-watch machinery. That removes about 81 % of game-thread traps, which cost about 5.5 ms per frame per game thread before.
3. At each command-list submit, walk the page table. For pages that are taken (state -2, refcount > 0) and new or advanced since the last walk, copy the bytes from the cursor (or the page start) to the page end into the card's copy. A first version can copy whole taken pages. Then measure MB per frame.
4. Later, the fully native version: put the pool's CPU view in a GPU upload heap (ReBAR) so the CPU writes VRAM directly and nothing is copied. This needs the GPU-address translation to accept a pool that is not at its console address. The game itself holds 64-bit pointers in the descriptors; whether anything packs them into 32 bits is still **unknown**. Check that before attempting it.

Unknowns:
- Pages taken per frame (runtime measurement needed).
- Whether GPU-written ranges (skinning output) share pages with CPU-written constants. If they do, step 3 must not overwrite card-side writes. Copy only CPU-allocated ranges, before the list that uses them runs.
- Why the console needs the 32-bit flag.
