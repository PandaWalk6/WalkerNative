# Constant-upload API around the page pool: reverse-engineered (2026-11-28)

Target: `E:\crash\game\game_scarlett_master.exe` (static VA, image base 0x140000000). Static analysis only (capstone +
`tools/*.py`, plus a direct-call index of all E8/E9 sites). Runtime evidence: fault book `book.0.bin` (graphics buffer
0x1ba80000 + 0xae00000).

How sure each claim is:
- **[D]**: seen in the disassembly.
- **[B]**: seen in the fault book.
- **[I]**: inferred.

"Callers" means direct E8/E9 sites, checked against the instruction stream. Indirect calls cannot be counted statically.
I list the vtables that hold the entries instead.

---

## 0. Short version

- Every bump allocation from the page pool, in both arenas, goes through **two leaf fast paths**: `0x144d9d9a0` and
  `0x144e3cc00`. **[D]**
  - Exactly **three** `add rcx,imm; jmp` thunks lead into them: `0x144d9d990`, `0x14555df00` and `0x144e3cbf0`.
  - Nothing else jumps or calls into them, and no data pointer refers to them. **[D]**
  - The slow paths call the fast path again after taking a page, so one hook on these three thunks sees every allocation.
- The only pool writes that do **not** come from an allocation are the 0x18-byte page **trailers**. The two page-take
  cores write them: `0x144e9b480` (arena A) and `0x1450b8970` (arena B). **[D]**
- Several functions listed as "constant writers" do **not** write the page pool:
  - They write a separate **global double-ended ring allocator**, `0x140031e30`. **[D]**
  - It is reached only through two register-argument wrappers: `0x144e333d0` (176 callers) and `0x144e319c0` (26 callers).
  - The writers using it include 0x144e333f0, 0x1435a3b80, 0x144f13a50, 0x14523c6f0, 0x14534dba0 and 0x140c4b900.
  - The book's address ranges agree. Pool writers land at buffer offsets 0–27 MiB; ring writers land at 75–138 MiB. **[B]**
- 0x145244d50 writes free-list links of a **slab allocator** (`0x144f3f960`) whose slots live in GPU memory. These are not
  GPU data. **[D]**
- Most exact `(dest,len)` writes at the moment of writing come from the game's memcpy/memmove/memset import thunks. **[D][B]**
  - The thunks are `0x145f40560`, `0x145f40570` and `0x145f40580`.
  - The IAT slots are 0x146794358, 0x146794360 and 0x146794368.
  - Each slot is referenced **only** by its thunk.

---

## 1. The functions, argument by argument

### 1.1 Arena layout (relative to the `arena` pointer that the cores receive in rcx) [D]

| offset | meaning | evidence |
|---|---|---|
| arena−0x12780 (A) / arena−0x12300 (B) | the owning context `ctx` | `lea rsi,[rcx-0x12780]` 0x144d9f45b; `lea rsi,[rcx-0x12300]` 0x144e3246f |
| +0x08 | current fence object. When set, take-page writes a trailer and 0x140188430/0x142474a90 skip creating one | 0x144e9b48b, 0x140188439 |
| +0x10 | page descriptor that holds the last fence record | 0x140188493 |
| +0x18 | current "big block" for sub-allocation (ctx+0x12798 / ctx+0x12318) | 0x14555df5a, 0x14555deea |
| +0x88 | current page descriptor | 0x144d9f483/49c |
| +0x90 | cursor (CPU VA, moves **down**) | 0x144d9d9a0, 0x144d9f4b5 |
| +0x98 | bytes left in the page (u32) | 0x144d9d9b0, 0x144d9f4bf |

There are two arenas per context, and both draw from the same page table:
- **arena A** = ctx+0x12780.
- **arena B** = ctx+0x12300.

Arena B has its own copies of the slow path (0x144e32460), the take wrapper (0x140031b90) and the take core (0x1450b8970). **[D]**

### 1.2 Fast paths (leaf functions, no stack, no pdata)

**`0x144d9d9a0` fast_alloc(rcx=arena, edx=size, r8d=align)** **[D]**
- `base = [0x1475df1b8]` (pool base).
- `new = base + ((cursor - base - size) & ~(align-1))`. The alignment is relative to the pool base.
- `used = (u32)cursor - (u32)new`.
- If `used > [arena+0x98]`, it returns **rax=0** and changes nothing.
- Otherwise it stores cursor=new and left-=used, and returns **rax=new**.
- The block is `[rax, rax+size)`. The gap `[rax+size, old cursor)` is padding and is never written.

**`0x144e3cc00` fast_alloc16(rcx=arena, edx=size)** is the same function with the alignment fixed at 16
(`and rax,-16`). **[D]**

Both start with `mov rX,[rcx+0x90]` (7 bytes), then a 7-byte rip-relative load of the pool base. **[D]**

### 1.3 Every entry point and thunk [D]

| entry | code | what it does | goes to |
|---|---|---|---|
| **0x144d9d990** | `add rcx,0x12780; jmp` | A, generic fast path | 0x144d9d9a0 |
| **0x14555df00** | `add rcx,0x12300; jmp` | B, generic fast path | 0x144d9d9a0 |
| **0x144e3cbf0** | `add rcx,0x12780; jmp` | A, align-16 fast path | 0x144e3cc00 |
| 0x1400049a0 | `jmp` | ctx-level fast path A | 0x144d9d990 |
| 0x140031b80 | `jmp` | ctx-level fast path B | 0x14555df00 |
| 0x1402aadc0 | `jmp` | ctx-level fast path A16 | 0x144e3cbf0 |
| 0x142490d90 (jmp at **0x142490d94**) | `mov rcx,[rcx+8]; jmp` | vtable A slot 1: fast path only | 0x1400049a0 |
| 0x142492110 | `mov rcx,[rcx+8]; jmp` | vtable B slot 1 | 0x140031b80 |
| **0x144d9f400** | `jmp` | alloc(ctx,size,align), A | 0x144d9f410 |
| 0x144d9f410 | `add rcx,0x12780; jmp` | | 0x144d9f450 (slow path A) |
| **0x144e32440** | `jmp` | alloc(ctx,size,align), B | 0x144e32450 |
| 0x144e32450 | `add rcx,0x12300; jmp` | | 0x144e32460 (slow path B) |
| 0x14517a460 | `jmp` | alloc16(ctx,size), A | 0x14517a470 |
| 0x14517a470 | `add rcx,0x12780; jmp` | | 0x14517a480 (slow path A16) |
| 0x140494850 | `mov rcx,[rcx+8]; jmp` | vtable A slot 2 | 0x144d9f400 |
| 0x142492120 | `mov rcx,[rcx+8]; jmp` | vtable B slot 2 | 0x144e32440 |
| **0x144d9f3e0** | function | alloc A + addref: calls 0x144d9f400, then 0x144d9f420(rax) | |
| **0x144e32420** | function | alloc B + addref | |
| 0x14517a440 | function | alloc16 A + addref | |
| 0x142490da0 | `mov rcx,[rcx+8]; jmp` | vtable A slot 3 | 0x144d9f3e0 |
| 0x142492130 | `mov rcx,[rcx+8]; jmp` | vtable B slot 3 | 0x144e32420 |
| 0x144d9f420 | leaf | addref(ptr): `desc[(ptr-base)/page_size].refcnt++` (+0x20) | |
| 0x140494840 | `mov rcx,rdx; jmp` | vtable A/B slot 4: addref | 0x144d9f420 |
| **0x144d9f500** | `add rcx,0x12780; jmp` | upload_cb (alloc+memcpy+V#) | 0x144d9f510 |
| **0x144d9f1f0** | `add rcx,0x12780; jmp` | upload_cb2 (alloc+copy+view) | 0x144d9f200 |
| 0x144d9efc0 | `add rcx,0x12780; jmp` | descriptor-table fill, A | 0x144d9efd0 |
| 0x144eec8d0 | `add rcx,0x12300; jmp` | descriptor-table fill, B | 0x144eec8e0 |
| 0x144e9b470 | `add rcx,0x12780; jmp` | take_page core A | 0x144e9b480 |
| 0x1450b8960 | `add rcx,0x12300; jmp` | take_page core B | 0x1450b8970 |
| 0x144d9f4f0 | `jmp` | release page desc | 0x144da9f80 |

Vtables **[D]**:
- `0x1461ed2c0` is arena A: slot 0 = 0x140657c10, slots 1–4 as above, slot 6 = 0x142490db0 → 0x144e88f60.
- `0x1461ecfc0` is arena B: slot 6 = 0x142492140 → 0x144f25d00.

The object's +8 field is the ctx **[I]**. No data pointer refers to any core or ctx-level thunk except these vtable slots.

### 1.4 Slow paths [D]

`0x144d9f450` (A), `0x144e32460` (B) and `0x14517a480` (A16) all take (rcx=arena, edx=size, r8d=align). Each one:

1. Calls the fast path. If rax≠0, it returns rax.
2. Otherwise it remembers the old page (`[arena+0x88]`) and calls take_page (`0x1400049b0` / `0x140031b90`) with `&page`
   and `&usable` on the stack.
3. Sets arena+0x88=desc, arena+0x90=page+usable and arena+0x98=usable.
4. Calls the fast path **again**.
5. Releases the old page with 0x144d9f4f0 and returns rax.

So a fast-path wrapper that reports only rax≠0 sees every allocation exactly once.

### 1.5 take_page [D]

**`0x1400049b0`** (and its arena-B copy `0x140031b90`) take (rcx=ctx, rdx=&page_out, r8=&usable_out):
- It locks or waits on ctx+0x12198.
- It calls the core (0x144e9b470 / 0x1450b8960).
- If no page is free, it sleeps in 0x14092eca0 and retries.
- It sets desc+0x18=-2 and desc+0x20=1, and appends the page to the chain at ctx+0x121f8 (link at desc+0x30).
- It returns rax=desc.

**`0x144e9b480`** (core A; `0x1450b8970` is the identical core B) takes (rcx=arena, rdx=&page_out, r8=&usable_out):
- It pops a free descriptor with 0x14005c280. That function has only these two callers.
- For each record in the **old** list at desc+0x48 it calls 0x144e9b530(rec+8, rec+0x10), the fence wait. These are
  **CPU reads of pool memory**.
- `*page_out = desc+0x10` and `usable = [0x1475df1cc]` (page size).
- If `[arena+8]` (fence) ≠ 0, it writes a **trailer** at `page+page_size-0x18`:
  - `{qword 0, qword fence, dword value}`, stored at 0x144e9b4e2, 0x144e9b4e9 and 0x144e9b4f6.
  - It sets `usable -= 0x18` and `desc+0x48 = trailer`.
  - Without a fence, desc+0x48 = 0.

### 1.6 Upload helpers [D]

**`0x144d9f500` → 0x144d9f510** upload_cb(rcx=ctx, rdx=slot, r8=src, r9=size):
1. `dst = 0x144d9f3e0(ctx, size, 16)`, which allocates and adds a reference.
2. `memcpy(dst, src, size)` through 0x145f40560.
3. Calls `0x140006b10(ctx, slot, dst, 0)`.
4. Fills the view at `ctx+0x7440+slot*64`:
   - The GPU address is `[0x1475df138] + (dst-[0x1475df1b8])`.
   - It writes a 16-byte V# (stride 16, num_records=(size+15)>>4, dword3 0x2403c) to `[view+0x38]`.
   - If the global device flag `[[0x148759d00]+0x18]` is set, it calls the device vtable+0x88 instead.
5. Returns **rax = view pointer, not dst**.

`dst` is in r14 from 0x144d9f549 to 0x144d9f569. The size is in rbx.

**`0x144d9f1f0` → 0x144d9f200** upload_cb2(rcx=ctx, rdx=slot, r8=src, r9=size):
1. `dst = 0x144d9f3e0(ctx,size,16)`, held in rbx from 0x144d9f234. The size is in r14.
2. If size==0x80, it does an **inline** copy with 4 ymm loads and stores (0x144d9f244–0x144d9f26e). Otherwise it calls
   memcpy (0x144d9f386).
3. Calls `0x140004430(ctx,slot,dst,0)`.
4. Builds a view descriptor through `[[0x148759d00]]+0x230`. Before that, it remaps the address if it lies in
   `[[0x149e1dac0], +[0x149e1dac8])` to `+[0x149e1dad0]`.
5. Returns **rax = ctx+0x321a0+slot*32**, the view.

**`0x145f40560`** = `jmp [0x146794358]` = **VCRUNTIME140!memcpy** (confirmed with imports.py). The neighbouring thunks are:
- `0x145f40570` = memmove (slot 0x146794360).
- `0x145f40580` = memset (slot 0x146794368).

### 1.7 The other names in the request [D]

- **0x14555df00** is the arena-B fast-path thunk (`add rcx,0x12300`). It is *not* 0x14555df10.
- **0x14555df10** and **0x14555dea0** are "allocate a big block and keep it" for arenas A and B:
  - Stack arguments: [rsp+0x28]=log2 alignment (or the alignment itself if ≥16) and [rsp+0x38]=ctx. r9=size.
  - Each calls alloc and addref, releases the previous block (0x144da9f50) and stores the new one at arena+0x18.
  - Neither has a direct caller.
- **0x140031b80** is `jmp 0x14555df00` (ctx-level arena-B fast path).
- **0x1400049a0** is `jmp 0x144d9d990` (ctx-level arena-A fast path).
- **0x142490d94** is the `jmp 0x1400049a0` *inside* the vtable thunk that starts at **0x142490d90** (`mov rcx,[rcx+8]`).

---

## 2. Direct callers

| entry | direct callers | sites (containing function) |
|---|---|---|
| 0x144d9d9a0 | 2 | thunks 0x144d9d990, 0x14555df00 |
| 0x144e3cc00 | 1 | thunk 0x144e3cbf0 (← 0x1402aadc0 ← 0x14517a480 ×2) |
| 0x144d9d990 | 1 | 0x1400049a0 |
| 0x1400049a0 | 3 | 0x142490d94 (vtable thunk); 0x144d9f46d, 0x144d9f4c6 (slow path A) |
| 0x14555df00 | 1 | 0x140031b80 |
| 0x140031b80 | 3 | 0x142492114 (vtable thunk); 0x144e32481, 0x144e324e2 (slow path B) |
| 0x144d9f450 / 0x144d9f410 | 1 / 1 | thunk chain from 0x144d9f400 |
| **0x144d9f400** | 5 | 0x14018845e (0x140188430), 0x140494854 (vtable), 0x142484abf (0x142484aa0), 0x144d9f3e5 (0x144d9f3e0), 0x14555df36 (0x14555df10) |
| **0x144d9f3e0** | 9 | 0x1400378e5 (0x1400378c0), 0x1404f4371 + 0x1404f45a5 (0x1404f4210), 0x14248d6f5 (0x14248d6d0), 0x142490da4 (vtable), 0x144d9f22f (0x144d9f200), 0x144d9f53b (0x144d9f510), 0x144e51ace (0x144e51a90), 0x14555e58b (0x14555e570) |
| 0x144e32440 | 5 | 0x142474abe (0x142474a90), 0x14248ca7f (0x14248ca60), 0x142492124 (vtable), 0x144e32425 (0x144e32420), 0x14555dec6 (0x14555dea0) |
| 0x144e32420 | 6 | 0x14004c125, 0x14248d7a5, 0x142492134 (vtable), 0x144e3236e, 0x144eecb6f, 0x144eeccdb |
| 0x14517a440 | 5 | 0x14517a2f3 (0x14517a290, a ≤4 KiB sub-block cached at ctx+0x126b0); 0x145574de5/efa/f69/fe8 (0x145574d60) |
| **0x144d9f500** | 2 | 0x144d9f1da (0x144d9efd0), 0x144fd2b10 (0x144fd29e0) |
| 0x144d9f510 | 1 | thunk 0x144d9f500 |
| 0x144d9f1f0 | 2 | 0x144d9f084 (0x144d9efd0), 0x144fd2ae5 (0x144fd29e0) |
| 0x144d9efc0 / 0x144eec8d0 | 2 / 1 | 0x1400321d3 (0x140032130), 0x14248c413 (0x14248c2a0) / 0x14248c7d3 (0x14248c6b0) |
| 0x14555df10 / 0x14555dea0 | 0 / 0 | not called directly |
| 0x1400049b0 / 0x140031b90 | 2 / 1 | 0x144d9f497, 0x14517a4ce / 0x144e324b5 |
| 0x145f40560 memcpy / 0x145f40570 memmove / 0x145f40580 memset | ≈19.5k / 1.6k / 5.2k raw E8/E9 hits (not checked one by one) | |
| ring 0x144e333d0 / 0x144e319c0 | 176 / 26 | the only callers of the ring core 0x140031e30 |

There are **almost no direct callers**. Most traffic arrives through the vtables, ctx-level jmp thunks and the wrappers
above. **[D]** A displacement scan for ctx+0x12810/+0x12818/+0x12808 found one inlined copy of the cursor logic,
0x1450403a0. It only moves the cursor down to a 128-byte boundary (it writes no memory), then tail-calls 0x140188430. **[D]**

What the callers do with the pointer **[D]**:

| caller | uses the returned pointer how |
|---|---|
| 0x140188430, 0x142474a90 | inline stores: a 0x18-byte fence record `{next, fence, value}` linked into desc+0x48 |
| 0x144d9f200 | inline 4×ymm (size 0x80) or memcpy |
| 0x144d9f510, 0x1400378c0, 0x1404f4210 (second site) | memcpy(dst, src, size) |
| 0x14248d6d0, 0x144e51a90 | **passes it on** to a callback `call rax` (fn at [r15+8], ctx [r15]) with (dst,size) |
| 0x14555e570 | passes the GPU address to 0x144f80240 (0x64 bytes) |
| 0x142484aa0 → 0x140032130 / 0x14248c2a0 | **passes it on**: dst becomes the r8 destination of the descriptor-table fill 0x144d9efc0 / 0x144eec8d0 |
| 0x145574d60 | inline ymm zero stores (0x145574df6…) |
| 0x1404f4210 (first site, 0x100 align) | keeps the GPU offset (dst-base) for later use |

---

## 3. The 13 runtime writers

The address ranges come from book.0.bin. They are offsets from the graphics-buffer start. **[B]**

| writer | records / range | dest comes from | bytes written | best single hook (registers there) |
|---|---|---|---|---|
| **0x140188430** | 3187 / 0–27 MiB | `call 0x144d9f400` at 0x14018845e (arena A, size 0x18, align 8); rax→rbx [D] | 0x18 allocated, 0x14 stored (0x14018849c q, 0x140188504 q, 0x14018850d d) [D][B] | 0x140188463: **rax=dest, len=0x18**. CPU-only fence record [I] |
| **0x144d9f200** | 1824 / 0–27 | `call 0x144d9f3e0` at 0x144d9f22f, size = r9 arg | r14 (=r9) bytes: inline 0x80 or memcpy [D] | 0x144d9f234: **rax=rbx=dest, r14=len**. Entry 0x144d9f1f0 knows only r9=len |
| **0x144e9b480** | 1776 / 0–27 | page CPU VA desc+0x10; trailer at page+page_size−0x18 | 0x18 (8+8+4 stored), only if [arena+8]≠0 [D] | 0x144e9b4ff: **r14=trailer or 0, len 0x18**, rdi=desc. Or wrap thunk 0x144e9b470: on return the trailer is `[*rdx+*r8, *rdx+page_size)` when *r8≠page_size. CPU-only [I] |
| **0x144d9efd0** | 1556 / 0–27 | r8 arg (rsi) = arena-A block from 0x142484aa0 (`count*[0x1475e7000]`, align `[0x1475e7000]`) in 0x140032130 [D] | 32 B per entry at `rsi+((e>>11)&0x7fe0)`; entries = [rdx+0xb]+[rdx+0xd]+[rdx+0xf] [D] | allocation 0x142484ac4: **rax=dest**; len = edx at the call (`count*S`). Entry thunk 0x144d9efc0: r8=dest, no length |
| **0x144e333f0** | 746 / **117–138 MiB (ring)** | job+8 = rax of 0x144e33370 (ring heap 3, `count*0x30`) in 0x144e332b0 [D] | 0x30 × (count + byte[job+0x23]) via xmm/ymm [D] | 0x144e33316 (in 0x144e332b0): **rax=dest, r15d=count, len=r15d*0x30** |
| **0x142474a90** | 546 / 0–27 | `call 0x144e32440` at 0x142474abe (arena B, 0x18, align 8) [D] | 0x14 of 0x18 [D][B] | 0x142474ac3: **rax=dest, len 0x18**. CPU-only [I] |
| **0x145244d50** | 516 / 63–167 MiB | slab slot `pool.base(+0x10) + idx*pool.elem(+0x20)` from the deferred-free lists 0x148f23d30 / pool 0x148f237c8 [D] | 4 B free-list link per freed slot (0x145244e6d [r14], 0x145244f39 [rbx]) [D] | the store sites (dest r14/rbx, len 4). Not GPU data [I]; the slab allocator 0x144f3f960 reads these links back [D] |
| **0x1435a3b80** | 330 / 91–110 MiB (ring) | ring allocations at 0x1435a3c1f, 0x1435a3d12, 0x1435a41de, 0x1435a4717 (0x144e319c0) and 0x1435a472c (0x144e333d0) [D] | sizes vary; dword stores ([r13], [rbx+rdi]) and memcpy [D][B] | ring-wrapper hooks; per site rax=dest right after each call |
| **0x144f13a50** | 224 / 75–94 MiB (ring) | [obj+0x298] = 0x144e333d0(count*64, type 4, align 1, heap 1) at 0x144f140a7/0x144f14390; [obj+0x2a0] at 0x144f143c0/0x144f147d4 [D] | 64 B per element at `[obj+0x298]+idx*64` (0x144f13d74/7a), plus memcpy [D] | ring-wrapper hook. Store site 0x144f13d7a: dest=rcx+rax, len 0x40 |
| **0x144eec8e0** | 120 / 0–27 | arena-B twin of 0x144d9efd0; r8 = block from 0x14248c6b0 [D] | 32 B per entry [D] | arena-B allocation, as for 0x144d9efd0 |
| **0x14523c6f0** | 86 / 75–94 (ring) | 0x144e333d0(6·n, type 4, align 1, heap 1) at 0x14523c755 [D] | m×0x80 at base plus m×0x40 at base+4n, inside 6n [D] | 0x14523c75a: **rax=dest**; len = 4·[rsi+8] (= 6n) |
| **0x14534dba0** | 80 / 117–138 (ring) | rdx arg = 0x144e33370(count) (ring heap 3), seen in callers 0x140446940 and 0x143381650 [D] | r8d × 0x30, vmovntps [D] | **entry 0x14534dba0: rdx=dest, len=r8d*0x30** (an entry hook is enough) |
| **0x140c4b900** | 80 / 92–110 (ring) | 0x144e319c0(0x3cc, type 4, heap 1) at 0x140c4b931 [D] | 0x3cc: dword at +4, memset(+8, 0, 0x10c), then more [D] | 0x140c4b936: **rax=rsi=dest, len 0x3cc** |

What the book's address ranges show **[B]**:
- **0–27 MiB** is the page pool. Its writers are 0x140188430, 0x144d9f200, 0x144e9b480, 0x144d9efd0, 0x142474a90,
  0x144eec8e0, 0x14325b4f0, 0x1404946f0 and 0x145574d60.
- **74–138 MiB** is ring-allocator memory. Within it:
  - heap 1 bottom-up sits at about 75–94 MiB, and heap 1 top-down at about 92–110.
  - heap 3, the skinning matrices, sits at 117–138.
- **63–167 MiB** holds the slab pools.
- memcpy lands everywhere.

### 3.1 The ring allocator (a second API, not the page pool) [D]

`0x140031e30`(rcx=size, dl=from_top, r8d=type, r9=align, [rsp+0x28]=heap):
- `type` indexes 0x1462085c0, the base alignment: types 0–7 → 16, 8 → 32, 9 → 48, 10 → 64. It is combined with `align`
  as an lcm.
- Each heap has one packed 64-bit cursor at `0x1477ae340[heap]`. The low 32 bits are the bottom cursor and the high 32
  bits the top cursor. Updates are lock-free cmpxchg.
- It spins and sleeps while the heap is full.
- It returns **rax = `[0x1477ae310+heap*8]` + offset**, and the block is `[rax, rax+size)`.
- Heaps are set up in 0x140cc8170. Heaps 0–3 are carved from the region at `[0x1477aeb10]` (=[0x1475df150]) and heaps 4+
  from `[0x1477aeb08]` (=[0x1475df148]). These are the second and third regions that 0x141e86440 carves next to the pool
  region (0x1475df140).

The two wrappers take all their arguments in registers:
- **`0x144e333d0`**(rcx=size, edx=type, r8d=align, r9d=heap). It allocates bottom-up.
- **`0x144e319c0`**(rcx=size, edx=type, r8d=heap). It allocates top-down, with align 1.

`0x144e33370`(ecx=count, rdx=&index) is the skinning helper: `0x144e333d0(count*0x30, 9, 1, heap 3)`.

### 3.2 The slab allocator (persistent objects) [D]

- `0x144f3f960`(ecx=pool id, rdx=&index, r8b=may-fail) and `0x144f3fad0` pop slots from pools that keep their free-list
  link **inside the slot**, which is GPU memory. 0x144f3f960 has 25 callers, mostly 0x145c57940.
- Objects in these slots live across frames. CPU writes to them are not tied to a per-frame allocation, so only the
  memcpy/memset hooks or store-site hooks would see them. **[I]**

---

## 4. Smallest hook set and entry-versus-return

### 4.1 All writes into page-pool memory (0–27 MiB)

The only stores into the pool are allocated blocks plus trailers. **[D]** That is all slow paths, all fast paths,
0x1450403a0 (no store) and the two take cores.

| # | patch at | form | registers / meaning | entry enough? |
|---|---|---|---|---|
| P1 | **0x144d9d990** | 16-byte slot (12 code bytes + 4×CC) | in: rcx=ctx (this stub adds 0x12780), edx=size, r8d=align. Out: rax=ptr or 0 | **no**: wrap it. The stub does `add rcx,0x12780`, calls 0x144d9d9a0, records `(rax, edx_saved)` when rax≠0, returns. A leaf with register-only arguments, so this is safe |
| P2 | **0x14555df00** | 16-byte slot | same, arena B (`add rcx,0x12300`) | wrap |
| P3 | **0x144e3cbf0** | 16-byte slot | rcx=ctx (+0x12780), edx=size, align 16 | wrap |
| P4 | 0x144e9b470 | 16-byte slot | rcx=ctx(+0x12780), rdx=&page, r8=&usable. After return, if rax≠0 and *r8≠page_size, the trailer is `[*rdx+*r8, *rdx+[0x1475df1cc])` | wrap. **Optional**: trailers are CPU-only fence bookkeeping [I] |
| P5 | 0x1450b8960 | 16-byte slot | same, arena B | wrap, optional |

- **The fast-path result could also be predicted at entry.** It is exactly
  `new = base + ((cursor-base-size)&~(align-1))`, valid iff `(u32)(cursor-new) <= left`, so a pure entry hook works.
  The wrapper is still simpler and safer.
- **Allocation is not the moment of the write.** These hooks report a block that the caller fills right after the
  return: inline stores, AVX, memcpy, or a callback. **[I]**
  - For uploads the usable contract is "dirty from allocation until the owning context submits".
  - Two exceptions: big blocks cached in arena+0x18 (0x14555df10/0x14555dea0) and the 4 KiB sub-blocks at ctx+0x126b0
    (0x14517a290) are sub-allocated later without passing through P1–P3. They stay inside a range already reported, but
    they may be written after later submits. **[I]**
- **Filtering the CPU-only records.** About 5.5k of the 11.7k game-function records in the pool are CPU-only fence
  bookkeeping (0x140188430, 0x142474a90, 0x144e9b480). Filter them out by the 0x18-byte align-8 allocation pattern, or by
  the return addresses 0x140188463 and 0x142474ac3. **[I]**
- **The pool must stay CPU-readable.** The take cores read those records back from pool memory (0x144e9b4b2,
  0x1450b89a2). **[D]**

### 4.2 The rest of the graphics buffer

| # | patch at | registers | entry enough? |
|---|---|---|---|
| R1 | **0x144e333d0** (pdata function, 16-byte aligned, 0x1f bytes) | rcx=size, edx=type, r8d=align, r9d=heap → rax=ptr | **no**: wrap (register-only arguments) |
| R2 | **0x144e319c0** (16-byte aligned, 0x21 bytes) | rcx=size, edx=type, r8d=heap → rax=ptr | wrap |
| M1 | **IAT 0x146794358** (memcpy) | rcx=dest, rdx=src, r8=len | **yes**: entry is the exact write. Filter dest in range |
| M2 | **IAT 0x146794368** (memset) | rcx=dest, edx=val, r8=len | yes |
| M3 | **IAT 0x146794360** (memmove) | rcx=dest, rdx=src, r8=len | yes |
| S1 | 0x144f3f960 / 0x144f3fad0 (slab pop) | → rax=slot, size=[pool+0x20] | wrap. Persistent objects; in-place updates seen only through M1–M3 or store sites |

**Minimum for "every byte the CPU hands the GPU in the pool and the rings":** P1, P2, P3, R1 and R2. That is five patches,
every one at a function entry, as call-through wrappers. M1–M3 add exact write-time `(dest,len)` for the memcpy and
memset share, which is about 40 % of records. P4 and P5 matter only if the layer needs the CPU-only trailers.

---

## 5. Side findings

- **The game packs 32-bit pointers.** The doc's open question about 32-bit packing is answered: yes. **[D]**
  - 0x140032286 / 0x1400322d8 append `{dword reg, dword lo32(addr)}` to a list at `[ctx+0x127c8]`.
  - The list has its write cursor at +0x18 and its limit at +0x30, and is flushed through vtable+0x120.
  - `addr` is the descriptor-table block address plus `[0x1475e73b0]` (meaning unknown).
  - These look like user-data / SH-register writes holding 32-bit GPU pointers. **[I]**
  - This would explain the ADDRESS_32BIT reservation and blocks moving the pool above 4 GB. **[I]**
- **The pool's GPU VA equals its CPU VA.** 0x141e86513 and 0x141e8651a store the same r15 to 0x1475df140 (region) and
  0x1475df138 (the GPU base used by 0x144d9f510 and 0x14555e570). **[D]**
- 0x144d9f200 also remaps addresses through the range `[0x149e1dac0..+[0x149e1dac8]) → [0x149e1dad0]`. What that range
  is remains **unknown**.

Scratch scripts (not part of the report): `C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\ccu_re\`
(`calls.npz` = index of all E8/E9 sites, `q.py` = query callers, `ccu_book*.py` = book per-site and per-range dumps).
