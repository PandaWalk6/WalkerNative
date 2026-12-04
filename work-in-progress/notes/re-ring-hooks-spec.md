# Regions D and E: a build-ready hook spec (static RE, 2026-11-28)

Target `E:\crash\game\game_scarlett_master.exe` (static VA, base 0x140000000). Nothing was run. Every byte pattern below
was scanned against the whole of `.text`.
- **O** = observed in the disassembly, or the result of a scan.
- **I** = inferred.

The background is in `re-other-uploads.md` (regions, layout 0x140cc8170) and `re-constants-upload.md` (ring core,
wrappers). This file adds patterns, patch-slot facts, registers, timing, cursors and the slab pools.

The scripts are in the scratchpad, not in the repo:
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\`
- `rh_pat.py` / `rh_pat2.py`: patterns and the uniqueness scan.
- `rh_slot.py`: instruction coverage and branches into the first 16 bytes.
- `rh_graph.py`: the task graph, nodes and edges.
- `rh_bfs.py`: direct-call reachability.
- `rh_sites.py`: call sites and rel32 alignment.

---

## 0. Short answer

| # | hook | what it gives | told | needed for |
|---|---|---|---|---|
| H1 | **CLWB helper 0x144e4b670, entry.** Replace the 5-byte `lea rax,[rdx+rcx-1]` with `jmp stub` | `(rcx, rdx)`: exact ranges the game has **finished** writing in E | **at write** (after the fill) | E top allocations (21 of 22 sites), E bottoms of entries 1-3 at frame end, slab-object records, persistent matrix pools |
| H2 | **Ring allocator.** Redirect the `call rel32` in the two wrappers (0x144e333e4 and 0x144e319d6), or patch the core entry 0x140031e30 | `(rax, size, entry, from_top, caller)` | at allocation | **D (no CLWB there)**; E bottoms before the frame-end flush; entry 0 |
| M1-3 | memcpy / memmove / memset IAT stubs (already built). **Widen `[lo,hi)` to `[C base, E end)`**: C, D and E are contiguous | exact `(dst, len)` | at write | bulk copies in D and E, and the E slab-pool values (0x144f3f7b0) |
| H3 | 48-byte D slab: 0x144f3fad0 return (`rax`, 0x30), or 0x144f3f640 return | the index-table slot | at allocation / at write | D 48-byte slab (u16 stores) |
| H4 (optional) | D fixed-region allocator 0x1400f9f00 return | `([rcx_in], align16(rdx_in))` | at allocation | D fixed region. Its per-frame inline writer 0x1450ebad0 is **not** covered: keep this sub-range on the old path |

Filters the stubs and the drain must apply:
- **H1: drop the frame-end slab flush.** `rcx == [0x1477ae390] && rdx == [0x1477ae398]` is a CLWB over the **whole**
  slab region every frame (O). It would re-tell the region whole every frame.
- **H2: drop the allocation sites whose memory the GPU writes.** Section 3 lists them by return address. Told at
  allocation, they would make the layer upload stale title bytes over shader output (I).

**Timing (section 2).**
- **Proven:** the frame-end flush job is node 102 of the frame's task graph. Every game-update writer of E bottoms
  that direct calls can reach runs in one of its 72 ancestor nodes (11 direct predecessors).
- **Not proven:** that the job finishes before the submission of the lists that read that data. The submits come
  from a separate submit thread, fed from outside the graph.
- So a first build should use **H1 + H2 + M**, not H1 alone.

**Cursors (section 4):** cheaper to build, but less safe than hooks. They cannot tell GPU-output allocations from
CPU-filled ones. They also say nothing about the slabs or the fixed regions. Use them as a verify cross-check.

---

## 1. Producer functions

### 1a. Patterns. `??` marks a rip-relative disp32 or a call/jmp/jcc rel32. All functions are 16-byte aligned

| function | pattern (hex) | bytes | hits in .text | shortest unique prefix |
|---|---|---|---|---|
| **0x144e4b670** CLWB helper (leaf, no pdata) | `48 8D 44 0A FF 48 83 E1 C0 0F 1F 80 00 00 00 00 66 0F AE 31 48 83 C1 40 48 39 C1 76 F3 C3 CC CC` | 32 | **1** | 9 |
| **0x144e333d0** ring bottom wrapper | `48 83 EC 28 4C 89 C0 41 89 D0 44 89 4C 24 20 31 D2 49 89 C1 E8 ?? ?? ?? ?? 90 48 83 C4 28 C3 CC` | 32 | **1** | 10 |
| **0x144e319c0** ring top wrapper | `48 83 EC 28 89 D0 44 89 44 24 20 41 B9 01 00 00 00 B2 01 41 89 C0 E8 ?? ?? ?? ?? 90 48 83 C4 28 C3` | 33 | **1** | 17 |
| **0x144e33370** matrix allocator | `56 57 48 83 EC 28 89 C8 48 89 D6 41 B8 01 00 00 00 BA 09 00 00 00 41 B9 03 00 00 00 48 C1 E0 04 48 8D 0C 40 E8 ?? ?? ?? ?? 48 89 C7` | 44 | **1** | 11 |
| **0x140031e30** ring core | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 38 89 D5 44 89 C0 48 8D 15 ?? ?? ?? ?? 4C 89 CF 48 89 4C 24 20 4C 89 4C 24 28 48 8B 1C C2 4C 89 CA` | 48 | **1** | 21 |
| 0x1435a3b80 | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC F8 00 00 00 48 8B 81 80 00 00 00 49 89 CE 44 89 C9 45 89 CC 44 89 C3 49 89 D7 48 89 44 24 60` | 46 | 1 | 26 |
| 0x1400792d0 | `55 41 57 41 56 41 55 41 54 56 57 53 48 83 EC 68 48 8D 6C 24 60 C5 F9 7F 7D F0 C5 F9 7F 75 E0 8A 81 3D 03 00 00 44 89 C3 48 89 CE A8 02 75 3C` | 47 | 1 | 26 |
| 0x144f13a50 | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC F8 00 00 00 C5 78 29 84 24 E0 00 00 00 C5 F8 29 BC 24 D0 00 00 00 C5 F8 29 B4 24 C0 00 00 00 F6 81 3D 03 00 00 02 44 89 C3` | **56** (the 48-byte prefix hits 32 functions) | 1 | 56 |
| 0x14557b0c0 | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 4C 89 C6 48 89 D7 48 89 CB 42 8D 0C 8D 00 00 00 00 41 B8 01 00 00 00 BA 04 00 00 00` | 44 | 1 | 33 |
| 0x144e310f0 | `41 56 56 57 55 53 48 83 EC 70 8B 05 ?? ?? ?? ?? 65 4C 8B 0C 25 58 00 00 00 49 8B 04 C1 80 B8 08 00 00 00 00 0F 84 ?? ?? ?? ??` | 42 | 1 | 25 |
| 0x140c4b900 | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC 28 01 00 00 44 89 C7 49 89 D6 48 89 CB B9 CC 03 00 00 BA 04 00 00 00 41 B8 01 00 00 00` | 44 | 1 | 22 |
| 0x142bd26f0 | `56 48 83 EC 20 48 89 CE 48 C7 41 50 00 00 00 00 8B 89 A0 00 00 00 8A 96 AB 00 00 00 E8 ?? ?? ?? ?? 84 C0 74 3B B9 50 00 00 00 41 B8 01 00 00 00` | 48 | 1 | 22 |
| 0x14523c6f0 | `41 57 41 56 56 57 53 48 83 EC 20 C5 F8 57 C0 C5 F8 11 01 83 7A 0C 00 75 0F 48 83 C4 20 5B 5F 5E 41 5E 41 5F C5 F8 77 C3` | 40 | 1 | 23 |
| 0x144e333f0 | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC F8 00 00 00 C5 78 29 A4 24 E0 00 00 00 C5 78 29 9C 24 D0 00 00 00 C5 78 29 94 24 C0 00 00 00 C5 78 29 8C 24 B0 00 00 00 C5 78 29 84 24 A0 00 00 00 C5 F8 29 BC 24 90 00 00 00 C5 F8 29 B4 24 80 00 00 00 48 8B 31` | **85** (the 48-byte prefix hits 19) | 1 | 85. Easier: its only caller 0x144e332b0 (below) calls it at +0x9b |
| 0x144e332b0 (caller of 0x144e333f0) | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 58 0F B7 AC 24 C0 00 00 00 44 89 C7 44 8B 81 D4 01 00 00 44 0F B6 A4 24 C8 00 00 00` | 43 | 1 | 24 |
| 0x14534dba0 | `41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC D8 00 00 00 C5 78 29 94 24 C0 00 00 00 C5 78 29 8C 24 B0 00 00 00 C5 78 29 84 24 A0 00 00 00 C5 F8 29 BC 24 90 00 00 00 C5 F8 29 B4 24 80 00 00 00 45 85 C0` | **67** (the 48-byte prefix hits 33) | 1 | 67 |
| 0x142678250 frame-end flush job | `48 83 EC 28 8B 15 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 8B 15 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 8B 15 ?? ?? ?? ??` | 46 | 1 | 17 |
| 0x1426784b0 frame flip (leaf, no pdata) | `0F B6 05 ?? ?? ?? ?? 31 D2 48 8D 0D ?? ?? ?? ?? FF C0 F7 35 ?? ?? ?? ?? 88 15 ?? ?? ?? ?? 81 E2 FF 00 00 00 48 8B 04 D1 31 D2` | 42 | 1 | 16 |
| 0x144f3f960 E slab pop | `41 57 41 56 41 54 56 57 53 48 83 EC 28 89 CB 4C 8D 35 ?? ?? ?? ?? 48 89 D6 49 BF 00 00 00 00 FC FF FF FF 49 BC 00 00 FE FF 03 00 00 00` | 45 | 1 | 22 |
| 0x144f3f7b0 slab value update | `56 57 53 48 83 EC 20 48 8B 01 48 89 CE 48 8D 0D ?? ?? ?? ?? 48 8B 40 18 48 39 C8 74 26 48 8D 0D ?? ?? ?? ?? 48 39 C8 74 22 48 8D 0D ?? ?? ?? ??` | 48 | 1 | 24 |
| 0x144f3fad0 D 48-byte slab pop | `41 56 56 57 53 48 83 EC 28 48 89 CE 48 8B 0D ?? ?? ?? ?? 48 BB 00 00 00 00 FC FF FF FF 49 BE 00 00 FE FF 03 00 00 00 48 8B 41 18 0F 1F 44 00 00` | 48 | 1 | 29 |
| 0x144f3f640 index-table build | `41 56 56 57 53 48 83 EC 28 48 8B 41 10 48 85 C0 78 0F 25 FF FF 3F 00 48 83 C4 28 5B 5F 5E 41 5E C3` | 33 | 1 | 18 |
| 0x1400f9f00 D fixed-region allocator | `41 57 41 56 41 54 56 57 55 53 44 8B 0D ?? ?? ?? ?? 48 83 C2 0F 48 C1 EA 04 85 D2 0F 8E ?? ?? ?? ?? 44 8B 1D ?? ?? ?? ?? 4C 8B 15 ?? ?? ?? ??` | 47 | 1 | 21 |
| 0x1450ebad0 D per-cell index writer | `41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 18 4C 8B 59 10 41 BA 6C 00 00 00 45 85 C0 0F 85 ?? ?? ?? ?? 44 89 C0 47 8B 14 13` | 42 | 1 | 20 |

### 1b. Patch slots (O)

A "branch into" a function means a direct call/jmp/jcc (rel32 anywhere, rel8 nearby) whose target is in
`(start, start+16)` and whose source is a real instruction start. Every raw hit was checked against its function's
instruction stream. **All of them were false (they fell inside other instructions), so no function below has a branch
into its first 16 bytes.**

| function | whole instructions over the first 5 / 13 / 14 / 16 bytes | rip-relative in the first 16 | notes / best patch |
|---|---|---|---|
| 0x144e4b670 | **1 (exactly 5: `lea`)** / 3 (16) / 3 (16) / 3 (16, exact) | none | The loop target `0x144e4b680` is exactly +0x10, outside. **Best: replace only the 5-byte `lea` with `E9 rel32`.** It lies inside the aligned qword `[0x144e4b670, +8)`, so one 8-byte `lock cmpxchg` is atomic, and no thread can be mid-instruction there. The stub ends with `lea rax,[rdx+rcx-1]; jmp 0x144e4b675`. A 16-byte slot replacement is also possible (3 whole instructions) |
| 0x144e333d0 | 2 (7) / 4 (15) / 4 (15) / 5 (17) | none | The first 16 bytes split `xor edx,edx`. **Best: redirect the core call.** Its rel32 at 0x144e333e5..e8 is inside the 16-byte slot `[0x144e333e0, +16)` but not inside one aligned qword, so use `replace16` (cmpxchg16b), as the ledger does today |
| 0x144e319c0 | 2 (6) / 4 (17) / 4 (17) / 4 (17) | none | **Redirect the core call.** Its rel32 at 0x144e319d7 is inside the slot `[0x144e319d0, +16)` (cmpxchg16b) |
| 0x144e33370 | 3 (6) / 6 (17) / 6 (17) / 6 (17) | none | Covered by the bottom-wrapper hook: it calls 0x144e333d0 at 0x144e33394 with heap 3 |
| 0x140031e30 | 3 (6) / 9 (16) / 9 (16) / **9 (16, exact)** | none | The 8 pushes and `sub rsp,0x38` fill exactly 16 bytes. A 16-byte slot replacement with `jmp stub` + 11×CC is valid. The trampoline is the 16 original bytes + `jmp 0x140031e40`. **Only 2 callers (the wrappers), no data pointer to it (O).** Risk: a thread in the middle of the prologue at patch time. Prefer the two wrapper rel32 patches, which change one operand only |
| 0x1435a3b80 | 3 (6) / 9 (19) / 9 (19) / 9 (19) | none | not needed: its memcpy goes through the IAT, and its tops are CLWB'd |
| 0x1400792d0 | 3 (5) / 9 (16) / 9 (16) / 9 (16, exact) | none | virtual: vtable slot `0x14646d070` (and `0x14646d6e0`) |
| 0x144f13a50 | 3 (6) / 9 (19) / 9 (19) / 9 (19) | none | virtual: vtable slot `0x14646d078`, no direct caller (O) |
| 0x14557b0c0 | 3 (6) / 9 (16) / 9 (16) / 9 (16, exact) | none | 1 caller, 0x1435d3870 |
| 0x144e310f0 | 4 (5) / 7 (16) / 7 (16) / 7 (16, exact) | **yes**: `mov eax,[rip+X]` at +0xa (TLS index slot 0x146e08b2c) | a trampoline must re-encode it |
| 0x140c4b900 | 3 (6) / 9 (19) / 9 (19) / 9 (19) | none | not needed: CLWB at 0x140c4bfd3 |
| 0x142bd26f0 | 2 (5) / 4 (16) / 4 (16) / 4 (16, exact) | none | 1 caller: rel32 at 0x142bd26c7, in a 16-byte slot |
| 0x14523c6f0 | 3 (5) / 7 (15) / 7 (15) / 8 (19) | none | 5 sites: 0x14523c69f/6b2/6c5 call, 0x14523c6e4 jmp, thunk 0x1416ed4f0 jmp. All rel32 sit in 16-byte slots |
| 0x144e333f0 | 3 (6) / 9 (19) / 9 (19) / 9 (19) | none | 1 caller site: rel32 at 0x144e3334c, inside one aligned qword |
| 0x14534dba0 | 3 (6) / 9 (19) / 9 (19) / 9 (19) | none | 3 sites: 0x140446f31, 0x1433819ef, jmp 0x14534d73a. Each rel32 sits in one aligned qword |
| 0x142678250 | 2 (10) / 3 (17) / 3 (17) / 3 (17) | **yes**: +4 and +0xa | do not patch. Read its slots instead (section 4) |
| 0x1426784b0 | 1 (7) / 3 (16) / 3 (16) / 3 (16) | **yes**: +0, +9 | do not patch. Read its slots (section 4) |
| 0x144f3f640 | 4 (5) / 7 (16) / 7 (16) / 7 (16, exact) | none | 1 caller: rel32 at 0x14008fc49, in one aligned qword |
| 0x144f3fad0 | (2 callers) | none in the first 9 bytes; +0xc is rip-relative | patch its callers: 0x144f3f67d (rel32 straddles a 16-byte boundary, **so not atomic**) and jmp 0x1456fdd0e (straddles too). Use the 0x144f3f640 return instead |
| 0x1400f9f00 | 3 (6) / 8 (17) / 8 (17) / 8 (17) | **yes**: +0xa | 5 call sites, all rel32 inside 16-byte slots (0x14249a8f7, 0x144f66a65, 0x144f96713, 0x144f9676b, 0x144f969d3) |
| 0x1450ebad0 | 3 (6) / 9 (16) / 9 (16) / 9 (16, exact) | none | 8 call sites in 0x1450eb750 (2 of them straddle 16-byte boundaries) |

### 1c. Registers and the told type

The ring core and wrappers (O, from the disassembly):

| function | at entry | at return | range written | told |
|---|---|---|---|---|
| **0x144e4b670** | **rcx = start, rdx = bytes** (64-bit; callers often set edx). The loop runs at least once, so len 0 still flushes one line | rax = rcx_in + rdx_in − 1; rcx = first 64-byte line past the end; rdx, r8–r11 and the xmm registers are untouched. The original clobbers only rax, rcx and flags, **so the stub must preserve everything else** | `[rcx, rcx+rdx)` | **at write.** 33 call sites, 4 of them tail-jmps (0x142032892, 0x144e31e4c, 0x1451fc12d, 0x145cbfd1d): for those, `[rsp]` is the caller's caller |
| **0x144e333d0** bottom | rcx = size, edx = type (alignment class: table 0x1462085c0 = 16×8, then 0x20, 0x30, 0x40), r8 = extra alignment, **r9d = entry** | rax = block | `[rax, rax+size)`. **Size must be saved at entry**: the core clobbers rcx | at allocation |
| **0x144e319c0** top | rcx = size, edx = type, **r8d = entry** (align 1, dl = 1) | rax = block. Top offset = `align_down(((hi − size) & ~0x7f), type alignment)`, measured from the per-entry alignment base | `[rax, rax+size)` | at allocation |
| **0x144e33370** | ecx = matrix count, rdx = &index_out | rax = block; `[rdx]` = (rax − [0x1477ae218]) / 48 | `[rax, rax + count*0x30)` (entry 3, bottom) | at allocation |
| **0x140031e30** core | rcx = size, dl = from_top, r8d = type, r9 = extra alignment, **[rsp+0x28] = entry** | rax = `[0x1477ae310+8e]` + offset, where offset = r15d. The block is `[rax, rax+size)` | | at allocation |

Inside the call-through stub when the wrapper's `call core` is redirected (O, stack layout):
- `[rsp]` = 0x144e333e9 / 0x144e319db.
- `[rsp+0x28]` = entry (dword).
- `[rsp+0x30]` = **the allocation site's return address**, used for the GPU-output filter.
- The stub must `sub rsp,0x38/0x48`, copy `[rsp+0x28 (old)]` to `[rsp+0x20 (new)]`, save rcx/dl, and `call` the core.
- The core reads the entry with `mov ecx,[rsp+0xa0]` after its 0x78-byte prologue.

The writers that call memcpy:

| function | entry registers | D/E allocations it makes (entry, top/bottom, size) | memcpy/memset into them | inline stores into them | own CLWB | told by |
|---|---|---|---|---|---|---|
| 0x1435a3b80 (Subrender, ← 0x140013900) | rcx = r14 batch ctx, rdx = r15, r8d = ebx, r9d = r12d | top e4/e5 at 0x1435a3c1f (e5 if `[r15+0x33c]&4 == 0`); top e1 at 0x1435a3d12, 0x1435a41de, 0x1435a4717; **bottom e0** at 0x1435a472c (when `[r14+0xa4]&4`) | 0x1435a3d67 into `[r14+0x58]` (top e1), 20·n per loop | 12-byte records, dword tables | 0x1435a46d2 `([r14+0x88], [rsp+0x88])`; 0x1435a49db `([rsp+0x58], [r14+0x70])`, **skipped when `[r14+0xa4]&4`, the e0 case**; 0x1435a4a2c | M1 + H1 (tops), H2 (e0, e4/5) |
| 0x1400792d0 (vtable 0x14646d060 slot 2) | rcx = rsi object (`+0x33d` flags, `+0x228` count, `+0x298`/`+0x310`), r8d = ebx | bottom **e2** at 0x1400793be (64·n); bottom e1 at 0x14007976e, 0x140079927, 0x1400799dd, 0x140079af0, 0x140079c57 | 0x1400793ee, 0x140079787, 0x140079940, 0x140079a01, 0x140079c86, 0x140079cc1 (the memsets at 0x140079640/0x14007980b go to the **stack**) | some | none | M1 at write; H2 at allocation; frame-end H1 |
| 0x144f13a50 (vtable slot 3, no direct caller) | rcx = rsi object (same class), r8d = ebx | bottom e1 at 0x144f140a7 `[rsi+0x298]` (64·`[rsi+0x364]`), 0x144f140f8, 0x144f14390, 0x144f143c0 `[rsi+0x2a0]`, 0x144f14425, 0x144f1444b `[rsi+0x310]`, 0x144f147d4; **bottom e0** at 0x144f1471a | memcpy 0x144f1414a, 0x144f147f5; memset(0xff) 0x144f14750 | ymm 64-byte records (0x144f13d74/7a) | none | M1, H2, frame-end H1 |
| 0x14557b0c0 (← 0x1435d3870) | rcx = rbx out table (stride 0x1c, fields `+0x10`, `+0x14`), rdx = rdi source (0x70-byte entries: `+0x2c`, `+0x34` count, `+0x38` ptr), r8 = rsi bitset {ptr, u16 n `+8`, u16 limit `+0xa`}, r9d = dword count | bottom e1: `4·r9d` at 0x14557b0f2 | 0x14557b173 into a cursor inside that block, `4·[rbp+0x34]` each | none | none | M1, H2. **Returns rax = block**, so a return hook could tell `(rax, 4·r9d_in)` at write |
| 0x144e310f0 (5 callers) | rcx = r14, rdx = rsi, r8 = rdi resource (lock path) | top e1 0x7fc at 0x144e311f9 | 0x144e3121d (into the top block), 0x144e31337 into `[rsp+0x30]` = a locked resource from 0x144db7900 (**not D/E**, I) | — | 0x144e3122a `(rdi, 0x7fc)` | M1 + H1 |
| 0x140c4b900 (← 0x140c4b8d0) | rcx = rbx, rdx = r14, r8d = edi | top e1 0x3cc at 0x140c4b931 | memset 0x140c4b951 `(+8, 0, 0x10c)` | many | **0x140c4bfd3 `(rsi, …)`** | H1 at write |
| 0x142bd26f0 (← 0x142bd26b0, rcx = global 0x147be0378) | rcx = rsi object | bottom e1: 0x50 at 0x142bd272b, pointer kept at obj+0x50 | — | 0x50 bytes copied from the object | none | H2 + frame-end H1. A return hook gives `([rcx_in+0x50], 0x50)` at write |
| 0x14523c6f0 | rcx = out {`+0` ptr, `+8` dwords, `+0xc` n}, rdx = src {`+0xc` n, `+0..` ids}, r8d = table index | bottom e1: `4·(n + n/2)` at 0x14523c755 | — | 0x80 + 0x40 per item | none | H2 + frame-end H1. Return hook: `([rcx_in], 4·[rcx_in+8])` at write |
| 0x144e333f0 (← 0x144e332b0 only) | rcx = job: `+0` skeleton, **`+8` dest**, `+0x10` mode, `+0x18` u16 remap, **`+0x20` u16 count**, `+0x23` u8 extra | dest comes from 0x144e33370 in 0x144e332b0 (e3 bottom) | — | vmovaps 0x30 per bone | none | H2 (at 0x144e33370) + frame-end H1. **Return hook: `([rcx_in+8], 0x30·(u16[rcx_in+0x20] + u8[rcx_in+0x23]))`** at write (I for the +0x23 term, from `re-constants-upload.md`) |
| 0x14534dba0 (3 sites) | rcx = skeleton (from a virtual call +0xa8), **rdx = dest, r8d = count**, r9 = u16 bone list | dest from 0x144e33370 in each caller (e3) | — | **vmovntps** (non-temporal) | none | H2 + frame-end H1. **Entry has (rdx, r8d·0x30), so a call-through that reports at return is exact** |

### 1d. Stubs to write

1. **H1 (CLWB):** entered by `jmp`. Steps:
   - Fast filter, as `copy_stub` does: `cmp rcx,[hi]; jae pass; lea rax,[rcx+rdx]; cmp rax,[lo]; jbe pass`.
   - Slab filter: `mov rax,[slab_base_slot]; cmp rcx,rax; jne tell; mov rax,[slab_size_slot]; cmp rdx,rax; je pass`.
     Both slots are qwords, and both addresses come from 0x142678250's 4th pair (section 4).
   - `tell:` save rcx, rdx, r8–r11 and xmm0–5; `sub rsp,0x48`; call `victory_ledger_wrote(rcx, rdx)`; restore.
   - `pass:` `lea rax,[rdx+rcx-1]; jmp 0x144e4b675`.
   - Unwind info goes in as `UWOP_ALLOC_SMALL`, like the copy stub.
2. **H2 (ring):** a call-through with the 5th-argument copy (1c). Steps:
   - After the core returns, if rax ≠ 0 and the caller return address `[entry_rsp+0x30]` is not in the GPU-output set
     (section 3), tell `(rax, size)`.
   - Pass the entry and from_top to the drain if the layer wants per-entry stats (cheap).
   - The core never returns 0: it spins until there is room.
3. **Writer return hooks** (optional, told at write): redirect the call rel32 at the sites in 1b. The stub saves the
   entry arguments, calls the writer, then tells the range given in 1c.

---

## 2. Timing: is the data complete at the flush, and is it flushed before the submit?

### 2a. Every CLWB call site, sorted (O)

| class | sites (function → CLWB site) | range | complete at the call? |
|---|---|---|---|
| E top, flushed by the writer right after the fill | 0x1401d9d90→0x1401d9f29 (0x14 B), 0x1406a8870→0x1406ab3bd, 0x140c4b900→0x140c4bfd3, 0x1416c8260→0x1416ca878 (after memcpy), 0x1416ef290→0x1416f1439 (0x50), 0x1425d8590→0x1425d8962, 0x1433704d0→0x143370a9e, 0x143377fc0→0x14337881e, 0x1433793c0→0x143379a86/0x143379e88, 0x1435a3b80→×3, 0x1439f1830→0x1439f22a2/0x1439f22af, 0x1439f33e0→0x1439f3720, 0x144e310f0→0x144e3122a, 0x144e31d70→jmp 0x144e31e4c, 0x1455758b0→0x14557635d | the allocated block | **yes (O)**: the fill (memcpy or inline) comes first in the same function |
| E top, flushed later by another function | 0x142032840 allocates `[rsi+0x78]`/`[rsi+0x80]` (top e1); 0x142032880 flushes it (tail-jmp 0x142032892). 0x14325ed20 allocates `[0x14840dc78]` (top e1); 0x1416ef290 flushes it at 0x1416f1d39 | the same block | I: the flush follows the fill |
| **E bottoms, at frame end** | 0x142678250 → 0x142678261/273/285 `([0x1477ae318/320/328], lo of [0x1477ae348/350/358])` = entries 1, 2, 3 | `[base_e, base_e+lo_e)` of the current copy | see 2b |
| **E slab region, whole, every frame** | 0x142678250 → 0x142678298 `([0x1477ae390], [0x1477ae398])` | the whole slab region | **not a write report**: filter it |
| one-time init | 0x140cc8170→0x140cc8709 (identity matrices, `[0x1477ae2e8]`); 0x145cbfd10 (← 0x140cbe210 ← 0x140cba630 init) → whole `[0x1477ae370]`, `[0x1477ae378]` | | yes |
| persistent pools in E | 0x140e48d90→0x140e48ec5 (matrix pools of `[0x1477ae2d0]`, allocator 0x141f95ff0, memcpy then CLWB) | | yes |
| other GPU records | 0x14038fd30 / 0x1435b7830 `([rdi+0x68], 4·[rdi+0x14])`; 0x144e4af00 `(rbx, 0x5c)`; 0x1451fc0d0 `([rsi+0x58], 20·[rsi+0x50])` and `([rsi+0x88], 16·[rsi+0x50])` | | yes (after the writes in the same function). The memory may be outside D/E; the range filter handles that |

**Of the 22 top allocations in entry 1, 21 are CLWB'd by their owner (O).** The exception is 0x144e31dd6
(`[rsi+0x68]`, 4·m bytes), which nobody writes or flushes. That makes it a GPU output (I, section 3).

### 2b. When the frame-end job runs (O, except where marked I)

- **What the job does:** 0x142678250 sits in the job struct at 0x1477ae3a8, set up in 0x140cc8170. 0x140624cb0 launches
  it through the generic job submit 0x1450f6bb0.
- **What launches it:** 0x140624cb0 is called only by 0x140624ca0. That function is a callback functor of a
  **task-graph node** created in the frame graph builder 0x141f04cd0 at 0x141f1143e (name hash `0xd5552df5`).
  - Nodes are made by `0x141c86590(functor, hash, dep)`. Dependencies are appended to the node's list at node+0xf00
    (count +0xf08, capacity +0xf0a). The appended values are always earlier nodes (O). Reading them as "runs after"
    is I.
  - The graph has 112 nodes (my parse).
  - **The flush node (#102) has 11 direct predecessors: 71, 95, 56, 8, 92, 98, 82, 68, 97, 32, 67.** 72 nodes are its
    ancestors.
  - 2 nodes depend on it: #110 (0x140acb750) and #111 (0x140a30530). Both are entity-list cleanups.
- **The writers are all ancestors.** A direct-call reachability search from every node callback (depth 6) finds
  these writers only under **ancestors** of #102, and under no other node:

  | writer (data) | reached from node (callback) |
  |---|---|
  | 0x142bd26f0 (e1 bottom) | #8 (0x143d95e60 → 0x142bd26b0) |
  | 0x14022b7a0 (e2 bulk 12 KB) | #70 (0x140229980) |
  | 0x144e333f0 / 0x14534dba0 / 0x144e33370 (e3 skinning) | #86 (0x143d96800), #87 (0x140445770), #90 (0x141339d30) |
  | 0x144f3f7b0 / 0x144f3f640 (E slab values, D index tables) | #54 (0x140500740) |
  | 0x140b87ce0 (D request) | #45 (0x140b87cd0) |

  Not reached by direct calls: the virtual writers 0x144f13a50 and 0x1400792d0 (vtable 0x14646d060), 0x14523c6f0,
  0x144e310f0, Subrender 0x1435a3b80.
- **The flip comes first.** 0x1426786c0 does the flip (0x1426784b0), increments the frame counter `[0x1477ae494]`, and
  sets the "flush owed" byte `[0x1477ae3a4]` = 1.
  - Its only caller is 0x143d97300. Right after the flip, 0x143d97300 kicks the frame-phase jobs of `[0x1493f3628]`
    (0x142097ac0 → three countdown jobs through 0x1450f6bb0).
  - 0x140624cb0 clears `[0x1477ae3a4]` when it launches the flush. Nothing tests the flag in this build.
  - So per frame the order is **flip → graph nodes (the writers) → flush node** (I for the flip-to-graph order).
- **Conclusion:** the data is complete at the frame-end flush for every bottom writer that runs in an ancestor node.
  That is proven for the listed writers (O for the edges and reachability, I for the edge direction). For the
  virtual-call and Subrender writers it is **not proven**.
  - The design argues for it (I): the console GPU cannot see un-flushed E lines, and every bottom write after the job
    would be a console bug.

### 2c. The submit path (O)

- **One submit thread.** `0x142481e90(rcx = 0x1475df298)` is created by 0x145caba60, which is called from grcDevice
  init 0x142478440.
  - It drains a 96-entry ring of 0x48-byte requests at 0x1475df2a8 (read index `+0x1b2c`, count `0x1475e0dc8`,
    lock `0x1475e0da8`, semaphore `0x1475e0dd0`).
  - Item types are byte `[item]`: 0 = command list, 1 = in-order callback `[[item+0x18]](item+0x18, item+0x10)`,
    3 = set the frame token `[0x1475e0e88]`, 2 = present.
- **Queue calls,** by vtable slot of the newer layout (`queue.rs`):
  - **ExecuteCommandListsX +0x118 at 0x1424821dd** `(queue r15, count r13d ≤ 256, lists &[rsp+0x190], token [0x1475e0e88], flags 3)`.
  - +0x118 at **0x142482689** (0x142482660: one fixed list from table 0x1475e7300[dl], flags 0).
  - **PresentX +0x100 at 0x1424824c1.**
  - **Signal +0x80 at 0x142482608.**
  - After each submit, every list's `[[item+0x18]]` callback runs (0x142482201).
  - The vtable+0x118 displacement occurs at 178 indirect-call sites in the exe (other classes too). The queue sites are
    the two above.
- **Who enqueues.** The only enqueue function is `0x1401f6330`. Its callers:
  - **0x1450bb280 (kick pending lists, 23 callers)**: lists are submitted many times per frame, not only at frame end.
  - 0x140cd7320 (present request) ← 0x140cd72b0 ← **0x1424846d0 (render frame end: kick the main context 0x1475e0e98,
    then present)** ← 0x140c9e5e0 ← 0x140c9e330 ← 0x140120790 (reached through .rdata tables 0x146195058/0x1465f43d8),
    or ← 0x1423cefe0 (thread 0x1423cefb0).
  - 0x142472ff0 and 0x1424844d0.
- **The submits are outside the graph.** No graph node reaches 0x1450bb280, 0x1401f6330 or 0x1424846d0 by direct calls
  (depth 6).

### 2d. Proven and not proven

| claim | status |
|---|---|
| Top allocations in E are flushed **after** their fill, by the writer (21/22 entry-1 sites) | **O** |
| The frame-end flush covers `[base_e, base_e + lo_e)` of entries 1-3 at the moment it runs, plus the whole slab region | **O** |
| The flip resets the cursors before the frame's jobs; the flush is a graph node after 72 ancestors, including every directly reachable E-bottom writer | O (edges), I (direction) |
| Every E-bottom writer finishes before the flush | I (proven only for the directly reachable writers) |
| The frame-end flush runs **before the submission of the lists that read the bottom data** | **not proven**. The submits come from a separate thread fed outside the graph, and no static edge from node #102 to a kick was found. Design inference (I): game-update bottoms are read by the next render, which starts after the update's graph; render-time data goes top-down and is flushed at once |

**Runtime check:** run `VICTORY_LEDGER=verify` with E exempt and producers = H1 + M only (no H2). Then E-bottom write
faults in class (c) "not told", or class (b) with "told after", mean the frame-end CLWB came after the next drain.
If that count is 0 across scenes, H2 can be dropped for E.

---

## 3. Which sub-buffers the GPU writes (and what reads what)

The GPU addresses this memory as **32-bit offsets from the C base**:
- `0x144da8e10(p) = p − [0x1475df140]`, then `0x144da2350` (identity).
- The offset goes through the single raw view over C+D+E built at 0x141e868a0 (0x140320090 → 0x1475df0e8).

So the **binding does not show whether something is a UAV.** The evidence below is "CPU never fills it, never
flushes it" against "CPU fills it and flushes it".

| entry | segment, copies | CPU writes? | flushed? | what it holds | GPU-written? |
|---|---|---|---|---|---|
| 0 | E, 1 | **yes (O).** 50 bottom sites, including CPU objects with **vtable pointers** (0x14032b530 stores a function pointer and a link; 0x140dd8530 stores vtable 0x146522310), memsets of 0xff (0x144f14750), and Subrender records when `[r14+0xa4]&4` | **never** (no CLWB path, not in the frame-end job) | per-frame CPU scratch objects (I) | no (I). The book's "0 writes in 40 frames" contradicts the code, so those pages were probably not being trapped. Read the cursor `[0x1477ae340]` at runtime to see the bytes used |
| 1 | E, 2 | yes: ~110 bottom + 22 top sites | tops by the writer; bottoms at frame end | per-draw constants and records | **one exception: top 0x144e31dd6 (`[rsi+0x68]`, 4·m bytes) is never written or flushed → GPU output (I)** |
| 2 | E, 3 | yes: 9 bottom sites (memcpy 0x14022b7a0, 0x1400792d0, 0x145171220, 0x1402eac80, ...) | frame end | bulk per-frame arrays | none found |
| 3 | E, 3 | yes: skinning palettes from 0x144e333f0 and 0x14534dba0 (non-temporal) | frame end | 3×4 matrices, **read** by skinning | none found (the GPU reads entry 3; its skinning output goes elsewhere) |
| 4 | D (WC), 1 | partly | WC (no flush needed) | top: 0x1403de930 `[rsi+0x48]` 16·n; 0x144e31d70 `[rsi+0x50]` 4·n and `[rsi+0x58]` 0x20; Subrender 0x1435a3c1f `[r14+0x28]`. Bottom: 0x140b87ce0 and 0x1435d3870 (4·n buffers queued with a CPU-written E header to `[0x146b52700]`, flags 0x80010000), 0x1435c7530 `[0x1487ba5c0]` | **yes, likely (I)**: `[rsi+0x50]`/`[rsi+0x58]` (a 0x20 block = indirect args or counter) and the 0x140b87ce0/0x1435d3870 buffers are never filled by the CPU in their functions |
| 5 | D (WC), 2 | via Subrender 0x1435a3c1f only (when `[r15+0x33c]&4 == 0`) | WC | | unknown |

**GPU-output allocation sites (the H2 filter).** These are return addresses of the wrapper calls, as seen at
`[stub_entry_rsp+0x30]`. Skip them when told at allocation.
- **Strong (I):**
  - 0x144e31d9d (D e4 top, 4·n)
  - 0x144e31db6 (D e4 top, 0x20)
  - 0x144e31ddb (E e1 top, 4·m)
  - 0x140b87e20 (D e4 bottom, 4·n)
  - 0x1435d398e (D e4 bottom, 4·[r15+0x10])
- **Candidates:** 0x1435c776d (D e4 bottom), 0x1403de965 (D e4 top).
- In verify mode, log the first CPU write fault inside each told allocation by site. A site that never faults
  over many frames is a GPU output.

---

## 4. Cursor alternative

### 4a. Where everything lives (O). `e` = 0..5

| what | address | type | notes |
|---|---|---|---|
| address of copy k of entry e | `0x1477ae1d0 + 0x18·e + 8·k` (k < copies) | u64 | set in 0x140cc8170 |
| size of one copy | `0x1477ae260 + 4·e` | u32 | config KB << 10. Entries 1–5 rounded up to 128 B; entry 3 = ⌊KB·1024/48⌋·48 + 48 |
| copies | `0x1477ae280 + 4·e` | u32 | {1, 2, 3, 3} from 0x146161460, then {1, 2} from the qword 0x200000001 |
| alignment base offset | `0x1477ae2a0 + 4·e` | u32 | used only for alignment |
| **current copy index** | `0x1477ae304 + e` | u8 | flip: `idx = (idx+1) % copies` |
| **current copy base** | `0x1477ae310 + 8·e` | u64 | `= copy[e][idx]` |
| **packed cursor** | `0x1477ae340 + 8·e` | u64 (`lock cmpxchg`) | **lo = bits 0–31**: bytes used from the bottom (int32; the bottom block ends here, no rounding). **hi = bits 32–63**: the top boundary, starts at `size` and moves down; top blocks are 128-aligned |
| frame counter | `0x1477ae494` | u32 | +1 per flip in 0x1426786c0, +3 in 0x142678480 |
| "flush owed" | `0x1477ae3a4` | u8 | set after the flip, cleared when the flush is launched |

These are **not** covered by the cursors:
- identity matrices `[0x1477ae2e8]`
- matrix pools `[0x1477ae2d0]` (count `[0x1477ae2d8]`)
- the block `[0x1477ae370]` / `[0x1477ae378]`
- the slab region `[0x1477ae390]` / `[0x1477ae398]`
- the D fixed region `[0x1477ae380]` / `[0x1477ae388]` (its allocator state: base 0x14760e158, bitmap 0x14760e170)
- the D 48-byte slab `[0x1477ae2f8]` (bytes `[0x1477ae300]`, pool `[0x148f237c8]`)

**Finding the slots at runtime by pattern (O):**
- In the ring core 0x140031e30 (pattern 1a), at fixed offsets after the match:
  - +0x82 `48 8D 0D rel32` → 0x1477ae2a0
  - +0x89 `48 8D 35 rel32` → 0x1477ae310
  - +0x9e `48 8D 0D rel32` → 0x1477ae1d0
  - +0xb0 `48 8D 05 rel32` → 0x1477ae340
- In the flip 0x1426784b0:
  - +0 `0F B6 05` → 0x1477ae304
  - +9 `48 8D 0D` → 0x1477ae1d0
  - +0x12 `F7 35` → 0x1477ae280
  - +0x69 `C4 E2 7D 35 05` → 0x1477ae260
- In the flush job 0x142678250:
  - +4 `8B 15` → lo of entry 1 (0x1477ae348)
  - +0xa `48 8B 0D` → base of entry 1 (0x1477ae318)
  - +0x3a `48 8B 15` → slab size 0x1477ae398
  - +0x41 `48 8B 0D` → slab base 0x1477ae390

### 4b. The formula

At any moment, the used parts of entry e are:
- bottom `[base, base+lo)`
- top `[base+hi, base+size)`
- bytes used = `lo + size − hi`

Within a frame, lo only grows and hi only shrinks. The flip `0x1426784b0` resets `cursor = size << 32`, with one ymm
store for entries 0–3 (0x142678548) and one xmm store for entries 4–5 (0x1426785b0). The stores interleave with the
base stores:
- the bases of entries 0–2 are stored **before** the ymm reset (0x1426784da, 0x142678503, 0x142678535);
- the base of entry 3 is stored **after** it (0x14267856b);
- the base of entry 4 is stored before the xmm reset (0x14267859d), and the base of entry 5 after it (0x1426785d1).

A reader on the submit thread can therefore pair a new base with an old cursor, or the reverse, for a moment. Re-read
base, cursor and index until all three are the same twice in a row. The frame counter `[0x1477ae494]` is incremented
after the flip returns.

### 4c. Hooks or cursors

| | hooks (H1 + H2 + M) | cursors at each submit |
|---|---|---|
| game-thread cost | a few ns per allocation and per CLWB, plus a ring push | none |
| submit-thread cost | the drain the ledger already does | 12 loads per submit plus range bookkeeping |
| exact? | yes, block by block | no: covers the padding between blocks and whole runs |
| told when | CLWB = after the write; memcpy = at the call; allocation = before the write | allocation state, so before the write. Needs the same hold |
| GPU-output allocations | can be skipped by site (section 3) | **cannot be told apart**: mixed into the same runs. Under `GRAPHICS_NO_BACK` this re-uploads stale title bytes over shader output |
| slab / fixed regions / D slab | covered by M, H1, H3 | not covered |
| risk of building it | the patch stubs (same mechanism as today's ledger) | low |

**Hooks are safer and cost little. Cursors are cheaper to build.** Use the cursors as a verify cross-check: per frame
and per entry, compare "bytes used" with "bytes told". Also use them to see whether entry 0 is used at all.

---

## 5. Slab pools at the end of E, and the slabs in D (O unless marked)

The structure:
- 24 pools, each with a pool object at `[0x148f23608 + 8i]`:
  - +0x00 in-use byte map (`or byte [map+idx], 1`)
  - +0x10 base
  - +0x18 packed free head (17-bit index, plus a generation in bits 17+)
  - +0x20 element size
- `0x144f3f960(ecx = pool, rdx = &index, r8b = may_fail)` pops a slot → rax = slot (0 on may-fail), `[rdx]` = index.
- **It has only two callers:**
  - 0x145c57940 (init, from 0x140cc0f80): pops one default slot per pool and fills it inline once (defaults indexed
    at 0x148fc0180).
  - **0x144f3f7b0** (shader-variable value update): if `byte [obj+0x18] & 2`, it frees the old slot by queueing
    `0x1400b44b0(pool, idx)` and pops a fresh slot.

| what | written by | GPU reads it? | hook |
|---|---|---|---|
| **variable values** in the 24 E pools | **memcpy at 0x144f3f877** in 0x144f3f7b0 `(dst = rdi, the fresh slot; src = rbx, from vtable+0x28 or obj+0x20; len = r8d, from vtable+0x30 or 0x1a0 by default)`. **Copy-on-write: every change takes a fresh slot**, so slots in flight are never rewritten | yes (I) | **M1 (IAT memcpy), told at write.** Reached from node #54 |
| the defaults | 0x145c57940, inline, once at init | yes (I) | none: the first whole take at exempt registration covers them |
| **free-list links** (the first dword of a freed slot) | **0x145244d50** (stores at 0x145244e6d and 0x145244f39). It drains the double-buffered deferred lists 0x148f23d30 (E pools) and 0x148f71f50 (D slab) one frame later | **no.** The CPU pop reads it back (`mov r9d,[rdi+rdx]`), so the region must stay CPU-readable | none. Treat 0x145244d50 as **bookkeeping (verify class (a))**, like the page trailers |
| in-use byte maps | the pop functions | no (I) | none |
| **D 48-byte slab: per-material index tables** (24 u16 per slot, one per pool) | popped by **0x144f3fad0** (pool `[0x148f237c8]`) in 0x144f3f640, then **24 inline `mov word [rsi+X], ax`** at 0x144f3f6ea..0x144f3f7a4, chosen by the variable's pool id through jump table 0x146758e10 | yes (I) | **H3**: a call-through at 0x144f3f640's only call site 0x14008fc48 (rel32 inside one aligned qword). At return: `slot = [[0x148f237c8]+0x10] + (eax & 0x3fffff)·0x30`, len 0x30, told at write. Old tables are freed through 0x1400b4480 |
| the frame-end CLWB of the whole slab region (0x142678298) | — | — | **filter it in H1** |

The persistent sub-allocators in D also need a decision:
- **D fixed region:** allocator `0x1400f9f00(rcx = &out{ptr, 0}, rdx = bytes)` → `[rcx] = [0x14760e158] + 16·slot`
  (bitmap 0x14760e170). It is triple-rotated by 0x141f77ec0.
- Inside it, **0x1450ebad0** appends dwords (`mov [r8+rsi*4], edx` at 0x1450ebb82) to per-cell index lists
  `[obj+0x28+8i]`. It is called 8× from 0x1450eb750 ← 0x140031890 ← 0x1400317f0, the culling path.
- **Leave this sub-range on the old path** (about 1 record per frame), or add a store-site hook there.

---

## 6. Notes for the implementer

1. **Exempt ranges:** D = `[[0x1475df148], +[0x1475df170])`, E = `[[0x1475df150], +[0x1475df178])`. C, D and E are
   contiguous, so the copy stubs can use one `[C base, E end)` filter (O, from 0x141e86440). Leave the D fixed region
   out, or keep it guarded (section 5).
2. **The hold:** H1 ranges are told after the write, so they need no hold, though keeping one is harmless. H2 ranges
   are told before the write, so they need the hold.
   - Every inspected bottom allocation is filled in the same function call (O): 0x142bd26f0, 0x14523c6f0,
     0x144e332b0 → 0x144e333f0, 0x14557b0c0, 0x144f13a50, 0x1400792d0.
   - Late fills exist only among the tops, and those are covered by H1.
3. **Verify classification:** add 0x145244d50 (slab free links) to the bookkeeping writers.
   - Pattern, unique at 40 bytes:
     `41 57 41 56 41 54 56 57 55 53 48 83 EC 20 8B 05 ?? ?? ?? ?? 8B 0D ?? ?? ?? ?? 48 8D 15 ?? ?? ?? ?? 4C 8D 15 ?? ?? ?? ??`
   - Its pdata range is `[0x145244d50, 0x145245198)`. It holds the store sites 0x145244e6d and 0x145244f39.
   - Count E-slab and D-slab faults separately.
4. **Volume:** the frame-end H1 reports re-tell the whole bottom of entries 1–3 every frame (up to `lo_e` bytes;
   entry 3 copies are 0xa00000). That is the true CPU-written volume, but it duplicates the M and H2 ranges told
   earlier in the frame. A cheap trim: in the drain, cut the frame-end range by the runs already told in this flip
   period. Only do this if the earlier runs were told at write.
5. **Not needed:** hooks on 0x1435a3b80, 0x140c4b900, 0x144e310f0, 0x1400792d0 or 0x144f13a50 themselves. Their D/E
   writes are covered by H1/H2/M. The optional told-at-write return hooks (1c) are only worth adding if the verify
   run shows late fills from 0x142bd26f0, 0x14523c6f0, 0x144e333f0 or 0x14534dba0.
