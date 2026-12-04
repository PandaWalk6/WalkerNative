# Game-side levers for 30 fps: settings, submissions, constants, pacing, threads (static RE, 2026-11-29)

Target: `E:\crash\game\game_scarlett_master.exe` (SHA-256 `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`,
x86-64 PE, static base 0x140000000; every address below is in static form). Read-only work: nothing was run, patched or built.

## 0. Tooling, and how to read the evidence

- **REA did not work for this target.** `open_binary` accepted the file (format pe, x86_64), but every analysis call failed
  with `provider_unavailable`. The candidate providers were rejected as follows:
  - ghidra: `not_configured` (GHIDRA_INSTALL_DIR not set, no analyzeHeadless or native decompiler; Java 17 present).
  - hopper: `unsupported_host` (win32).
  - ida: `not_configured` (no REA_IDA_MCP_CONFIG).
  - kuna: `not_configured`, and `target_format_unsupported` for PE.
  - The session was closed with `close_binary`. No REA Evidence IDs exist for this work.
- **Fallback:** the project's capstone helpers (`fault-sites/tools/pe.py`, `xref.py`, `calls.py`) plus the earlier
  scratch indexes (`calls.npz`, `q.py`, `xr.py`, `xrr.py`, `ptr.py`). New scratch scripts are in
  `C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\levers\`
  (`par.py` and `layout.py` decode the settings metadata, `consumers2.py` and `fieldreads.py` map field readers,
  `sites.py` dumps call sites, `dl.py` is an annotated disassembler).
- Tags used below:
  - **[D]** seen in the disassembly or raw bytes.
  - **[I]** inferred from [D].
  - **[X]** external public vendor documentation (NVIDIA developer blog, fetched this session), not this binary.
- "Callers" means direct E8/E9 sites only. Indirect calls are not counted.

---

## 1. Short version: the levers, ranked

| # | lever | what it changes | how to apply | confidence | next step |
|---|---|---|---|---|---|
| 1 | **Per-batch kick threshold `cmp eax,0x20` at 0x1402a451d** (imm8 at **0x1402a451f**) | The game kicks (submits) the main graphics context whenever ≥ 32 lists are pending at the end of a recorded batch. Raising it gives fewer, larger ExecuteCommandLists calls with the same lists and order, so the picture does not change | 1-byte data patch (0x20 → 0x60…0xC0; the ring holds 256 entries, see §B) | high for the mechanism [D]; the share of the 17–30 submits it causes is unknown | count kick reasons per frame in the layer, then try 0x80 |
| 2 | **settings.xml `advancedGraphics` values** (lodScale, smallCullThreshold, vehicleHDCount, vehicleLodBias, shadow and water flags; also the 31 enum quality members the console never writes) | LOD distance and small-object culling, so **draw count** | edit the file (no code). Or write the applied globals directly: lodScale → `[0x14a15e200]`, smallCullThreshold → `[0x14684984c]` | high that ApplySettings copies them into engine globals [D]; medium that edits survive boot [I] | set lodScale 0.75 and smallCullThreshold 2.0; read `[0x14a15e200]` and `[0x14684984c]` at run time; count draws |
| 3 | **Game thread priorities**: 13 job workers at THREAD_PRIORITY_HIGHEST and 1 at TIME_CRITICAL, all on every logical CPU; the game's render thread at BELOW_NORMAL | contention with the layer's serial thread and the game's render thread | data patch of the job-pool configs at **0x146188d30 / 0x146188d48 / 0x146188d60** (priority dwords), or hook SetThreadPriority / SetThreadGroupAffinity (wrapper 0x141ad0fd0) | high for the values [D]; the effect on PC scheduling is [I] | first pin the layer's serial thread to one core at TIME_CRITICAL, then keep the game's workers off that core |
| 4 | **Constant-block alignment 16 → 256** in upload_cb / upload_cb2 (imm32 at **0x144d9f532**, **0x144d9f225**, plus arena-B twins 0x144eecb65 / 0x144eeccd2) | every per-draw constant block becomes 256-aligned in the GPU pool, so the layer can bind it as a CBV in place and skip the CPU "fill" copy | 4-byte data patches | high for where the alignment comes from [D]; medium for pool-pressure side effects [I] | measure pool pages taken per frame before and after |
| 5 | **Frames-in-flight throttle = 2** (0x142474740, `cmp ebp,2` at 0x142474794, 2-slot ring 0x1475ddb60) | at frame end the game's render thread blocks until the GPU finishes frame N−2. The layer's latency adds directly to this wait | not a 1-byte patch: the ring has 2 slots | high [D] | check how often the render thread sits in 0x144fb0a50 under 0x142474740 |

Smaller or riskier items are in §E. The coordinator's note "renderer 7 only for Series S" needs a correction: at
0x1407e9406 the game picks renderer 7 on Series S **only if bit 0x40 of byte [0x147b9846c] is set**, otherwise 6.
Series X always gets 6. [D]

---

## A. Settings: what decides the draw count, and what a "graphics options" layer could set

### A.1 The settings file → parser → collection → ApplySettings chain [D]

1. **settings.xml** (`rage__fwSystemSettingsCollection`) is read through the engine's reflection parser. The parser keeps
   member names only as **case-sensitive joaat hashes**: the plain strings are absent from the binary, and the name
   pointers in the metadata point at encrypted blobs. Every XML key's joaat was found in one packed metadata block,
   **0x146c35000–0x146c39400**.
2. Each struct definition has:
   - member records: `{u32 hash; u8 type; u8 sub; u16 flags; ff ff; …; f64 default at +12; ptr at +20}`;
   - after the records, a header `{u32 hash; u32 size; u16 flags; u32 offsets[n]}`. Its offsets are in member order.
   - Type codes: 0 bool, 5 int, 6 uint, 7 float, 0xb string, 0xc struct, 0xe enum.
3. **Collection layout** (header 0x146c39278: hash 0xbbade83d, size 0x2a8). Offsets: graphics +0x10 (size 0x80),
   advancedGraphics +0x90 (0x148), video +0x1d8 (0x40), videoCardDescription +0x218, ai +0x228, audio +0x248,
   population +0x270, physics +0x288.
4. **Getter**: `0x14504c1b0` → 0x14504c1c0 returns `[[0x14aad3ce0]+8]->vfunc+0x48()` + 0x450, which is the live
   collection. It has **89 direct callers**; the per-field readers are listed in A.3.
5. **ApplySettings = 0x1422434a0**(rcx = collection). It is called from 0x141d70c40, the settings manager's apply step,
   which runs when the manager's byte +0x248b is set (pending copy at manager+0xf40). It copies the fields into engine
   globals; the table in A.2 lists them.
6. **Platform defaults do not come from immediates.** A byte search for 512×256 stores (the XML's waterReflection values)
   found nothing [D]. Values the console chose are written back into settings.xml: for example vehicleHDCount 2 against
   a parser default of 0, waterReflectionResX/Y 512/256 against 1024/512, desiredFPS 60 against 30, and
   decorationResolutionShift 0 against 1.
   - Where the console values come from is **unknown**. The candidates are graphicsQualityPreset (graphics+0x4c) plus
     data files filtered by platform tag (A.4).

### A.2 Field table (collection-relative offset; parser default; this save's XML value; where it lands)

| field (XML key) | coll. off | type | parser default | XML (Series X save) | read by / lands in | draw/GPU relevance |
|---|---|---|---|---|---|---|
| **lodScale** | 0xd4 | float | 1.0 | 1.0 | ApplySettings 0x14224360a → **`[0x14a15e200]`**. Read by GetGlobalLodScale 0x14045f460 and the per-frame LOD update 0x143e571f0, which multiplies by `[0x14ab4a20c]` and a dynamic factor; Series S skips that factor at 0x143e574ee | **draws (LOD distance)** |
| **smallCullThreshold** | 0x10c | float | 1.0 | 1.0 | ApplySettings 0x142243651 → **`[0x14684984c]`**. Copied into visibility/scan objects at +0x20 (0x1401da513, also 0x1401da550/8a0/ce0, 0x1401db080, 0x141ab1c10) | **draws (screen-size cull)** [I] |
| grassLod | 0xc8 | float | 1.0 | 1.0 | no reader found through the getter or ApplySettings (bounded search) | grass draws [I] |
| vehicleLodBias | 0x184 | float | 0.0 | 0.0 | ApplySettings → 0x145eef340(xmm0) | vehicle LOD |
| vehicleHDCount | 0x18c | int | 0 | 2 | getter consumer 0x141a66010 (with enum ?9ba9f5bd at 0x188) | HD vehicle models |
| decorationResolutionShift | 0xb4 | int | 1 | 0 | 0x141dbdd70 (via 0x1425d9fa0) | decoration (decal) resolution |
| texLodScale_* (13 floats) | 0xd8–0x108 | float | 1/0.25/0.5/1/1/1/1/1/2/4/8/16/32 | same | ApplySettings → vector block 0x147453e20..0x147453e50 | texture mips (GPU memory, not draws) |
| maxTexUpgradesPerFrame | 0x110 | int | 5 | 5 | ApplySettings → `[0x146849848]` (read in 0x142203440) | streaming CPU |
| motionBlur / Limit / Scale | 0x11c / 0x120 / 0x124 | bool/float | 1 / 16 / 1 | same | 0x140ca4290 | post |
| shadowAlphaTintedShadows / shadowParticleShadows | 0x150 / 0x159 | bool | 0 / 0 | **1 / 1** | 0x140cc38a0 (shadow render-target setup; also tests IsLockhart) | shadow passes (fewer draws when off) [I] |
| shadowLongShadows | 0x158 | bool | 0 | 0 | not found | shadows |
| rtDynamicShadows / rtLODLightShadows | 0x141 / 0x140 | bool | 1 / 0 | 1 / 0 | 0x145b28110 (rtDynamicShadows) | ray tracing (BVH work) |
| directionalScreenSpaceShadowQuality, worldHeightShadowQuality | 0xbc, 0x1c4 | float | 0 | 0 | 0x1415eaf50 | post |
| waterReflectionResX/Y, waterReflectionSSR | 0x1a0/0x1a4/0x1a8 | int/bool | 1024/512/1 | 512/256/1 | 0x145b83070 (with waterLightingQuality, waterTessellationQuality) | water reflection pass |
| lensFlaresScreenResDivExponent | 0x118 | int | 2 | 2 | 0x145bca770 | post |
| asyncComputeEnabled, transferQueuesEnabled | 0xa0, 0x174 | bool | 1, 1 | 1, 1 | not found by direct offset (only copied by 0x143356b80) | **submission count** [I]: four extra queues/contexts exist (B.4) |
| damageModelsEnabled | 0xac | bool | 1 | 1 | ApplySettings → `[0x1499f6fc0]` | |
| treeTessellationEnabled / treeQuality | 0x17c / 0x178 | bool/enum | 0 / – | 0 / absent | ApplySettings → 0x145ebb980 / 0x145eb7870, 0x145ebb990 | trees |
| terrainQuality, decalQuality, textureStreamingQuality, particleLightingQuality, volumetricsLightingQuality | 0x16c, 0xb0, 0x114, 0x128, 0x190 | enum | – | absent | ApplySettings (0x143289530; `[0x14a49ec7c]`; 0x1421f9650; 0x145a82130; 0x145ed7bb0) | |
| graphics enums: reflectionQuality, particleQuality, hairQuality, tessellation, mirrorQuality, lightingQuality, textureQuality, volumetricsQuality, waterQuality, taa (+5 unnamed) | 0x60–0x8c, 0x44, 0x50, 0x58 | enum Low/Medium/High/Ultra/Custom/Special | – | **absent from the XML** | ApplySettings (0x74 → 0x14599c810; 0x70 → 0x145a82130 and `[0x14690bfc8]`; 0x60 → 0x1459d8fc0; 0x80 → 0x142607a00; 0x68 ≥ Ultra → 0x145edeb90). mirrorQuality is read at 0x1401949e0, 0x1407b4cb0, 0x1425ef720, 0x145c754a0 | quality knobs a PC menu would expose [I] |
| desiredFPS, graphicsQualityPreset, fsrQuality | 0x4c, 0x5c, 0x54 | uint/float/uint | 30, 0, 0 | 60, 0.0, 2 | not found by direct offset | mode or preset (unknown) |
| **video.frameRateLimit / vSync / tripleBuffered** | 0x210 / 0x214 / 0x20c | uint/uint/bool | 0/0/0 | **30 / 2** / 0 | GetTargetFrameRate 0x142241fd0. ApplySettings: `[0x1498f84ac]` = 1e6/min(fRL,1000) µs; `[0x14a94390c]` = tripleBuffered\|2 | the 30 fps cap (§D) |

- **Unnamed enum members.** These are hashes not resolved in a bounded dictionary search: graphics 0x1d63b691,
  0x2aced5f9, 0x088b16fa, 0x82fba7f0, 0x76e4a5a4; advanced 0xce1eb1e5, 0x630804f1, 0xc2da44e4, 0x7f0dbee6, 0x04068fa6,
  0x29b7a96c, 0xa8d2e681, 0xb44951e0, 0xaa0a86f2, 0x8705a3e2, 0xdbfcd010, 0x56d25a85, 0x909d3a13, 0x007db903,
  0x6dd58bc1, 0x335f99cf, 0xe807892f, 0x6cba1e7f, 0x9ba9f5bd, 0xa7b422a1, 0x0726d16d, 0x1006514a, 0x830ee97f,
  0xfda664e0, 0x3b0aa836.
  - The members are in rough alphabetical order. Each hash sits between named neighbours, which narrows the name. For
    example 0x76e4a5a4 lies between reflectionQuality and taa: it is not `shadowQuality` (checked).
- **The enum type** is the shared definition 0x146d70d10 (hash 0x4858d8d5). Values: 0 Low, 1 Medium, 2 High, 3 Ultra,
  4 Custom, 5 Special. These were identified by matching joaat hashes of the names.

### A.3 What else is console-specific [D]

- **IsLockhart() = 0x140075140** (byte `[0x1471b63b0]`) has **70 direct call sites**; the dump is in
  `scratchpad\levers\lockhart_sites.txt`. Most select memory budgets or render-target sizes, for example:
  - 0x142479690: GPU memory region sizes;
  - 0x145b286d0: 0x1400 vs 0x2000;
  - 0x145d425c0: 0xc00 vs 0x1800;
  - 0x144ee01b0: 0x2000 vs 0x4000.
- The draw-relevant sites:
  - 0x143e571f0: per-frame LOD scale. Series S skips the dynamic factor.
  - 0x141df5040: LOD-scale init. It stores the Lockhart flag in bit 6 of `[0x14a15e238]`.
  - 0x1428ef680: FidelityFX render scale. Series S uses **0.6667** (`[0x14615d95c]`), otherwise 1.0.
  - 0x1407e93f0: renderer pick, as described in §1.
  - 0x140844af0: a float of 9.0 (Series S) vs 14.0 (Series X).
  - 0x1456fe410 / 0x1457000e0: 10 vs 20 and 25 vs 50, multiplied into pool sizes. These are entity budgets [I].
- **Platform tag filter**: 0x14501ad20 returns 1 on Series S, 2 on Series X. Data entries tagged with the joaat of
  `lockhart` (0xcc2d4526), `anaconda` (0x1d3530d1) or `any` (0xdf3407b5) are kept or dropped by it; there are 20
  callers, e.g. 0x14128c720, 0x142932a50, 0x1440798d0, 0x145c8ff30. So part of the per-console content (LOD sets,
  densities) is chosen in **data**, not in settings [I].
- **Tunable lookup with platform suffix**: 0x141a42f00, 0x141a75cd0, 0x14580f960 and 0x145821ae0 try `name:xbsx` or
  `name:xbss`, then `:scarlett`, `:xbox`, `:gdk`, `:gen9`, then the bare name. The callers seen are audio engine
  settings.

### A.4 Levers from A (applied without code where possible)

1. **Edit settings.xml.** Lower `lodScale` (e.g. 0.7–0.8), raise `smallCullThreshold` (e.g. 1.5–3), set
   `vehicleHDCount` 0–1, set `shadowParticleShadows` and `shadowAlphaTintedShadows` false, `waterReflectionSSR` false,
   `waterReflectionResX/Y` 256/128. Optionally add enum members such as `<reflectionQuality value="Low"/>`.
   - Risk: the game may overwrite them from its console preset at boot, since the saved values differ from parser
     defaults. This is **unknown**.
   - Test: read `[0x14a15e200]` and `[0x14684984c]` after the first ApplySettings.
2. **Hook ApplySettings 0x1422434a0 at entry.** Modify the collection in rcx before the original runs: lodScale at
   +0xd4, smallCullThreshold at +0x10c, and so on. This wins over any preset, because every apply passes through it.
   One call site (0x141d71397).
3. **Direct global writes after apply**: `[0x14a15e200]` (LOD scale; also ×4 broadcast at init), `[0x14684984c]`
   (cull threshold). Simple, but copies made at init (+0x20 of scan objects) only take values present at the time they
   are created.

---

## B. How the game splits a frame into submissions [D]

### B.1 Pieces

- **Contexts.** The main graphics context is at **0x1475e0e98**: a ring of 256 list entries of 0x50 bytes at +0x38; read
  index +0x5038 = 0x1475e5ed0, write index +0x503c = 0x1475e5ed4; credit word +0x5040 = 0x1475e5ed8; deferred-callback
  arrays +0x5050 / +0x5850 with count +0x504c.
  - **Four auxiliary contexts** sit at 0x1468929d8..0x1468929f0, created in grcDevice init 0x142478440
    (0x1424788e7..0x1424789b1), each bound to its own queue `[0x1475e7038..0x1475e7050]`. The token's high byte (>>56)
    selects the context (0x144fb0a50). These are the async-compute / transfer queues [I].
- **Kick = one submit request**: `0x1450bb280(ctx, &token)` sends all pending ring entries (up to 0x100) to the submit
  thread through `0x1401f6330`. Direct callers (23): 0x1402a42d0 (4 sites), 0x140057300, 0x1401f6130, 0x140607530,
  0x1409796d0, 0x141a85220, 0x1424846d0 (frame end), 0x1450bb250, 0x145335cc0, and 0x145eb2a00 (11 sites).
- **The batch submitter `0x1402a42d0`** is called by the render thread, by 0x1443c38a0 through thunk 0x1451706a0 (once
  per recorded batch), by 0x140060780 (close-and-submit a context) and by frame end. It appends each closed list to the
  ring (0x1402a447d–0x1402a44cf) and kicks:
  - (a) when the list flag byte +1 goes from 1 to 0 (0x1402a4365–0x1402a4379);
  - (b) when the list credit at ctx+0x5040 runs out (0x1402a43bf, followed by a spin/wait);
  - (c) **at the end of the batch, if the last list is flagged or ≥ 0x20 lists are pending (0x1402a4502–0x1402a4586)**;
  - (d) when more than 256 deferred callbacks are queued (0x1402a454b).
- **Render-thread order.** 0x1443c38a0 (render frame, thread 0x1423cefb0) waits for each batch in slot order (array
  0x149c3be60, stride 0x30; wait 0x1455acf10) and submits it (0x1443c3d48–0x1443c3d75). The order is fixed by recording
  slot. The batch count comes from the recording jobs (count `r12`); the layer can log it, the static code cannot give
  it.
- **The submit thread `0x142481e90`** drains a 96-entry request ring at 0x1475df2a8. One request becomes one
  **ExecuteCommandListsX (vtable+0x118, call at 0x1424821dd)** with all of the request's consecutive lists, except:
  - an entry with byte +0x28 set first flushes the pending lists, then submits a **fixed list** from table 0x1475e7300
    on its own (0x142482660 → vtable+0x118 at 0x142482689). That list is built in 0x142478440 at
    0x142478b9e / 0x142478bbf with two Xbox-specific calls (vtable +0x420 with 0x700000, +0x418 with 0xc3c0,
    0x80020000): a pipeline/cache flush list [I];
  - non-list items end the run: type 1 = in-order callback, 3 = frame token, 2 = PresentX (+0x100 at 0x1424824c1);
  - after every ECL, each list's completion callback `[[e+0x18]](e+0x18, e+0x10)` runs (0x1424821ee–0x142482209).

### B.2 Is the submission count fixed or configurable?

- Neither one-per-pass nor one-per-worker. **It is a mix of semantic kicks (a, b, explicit kicks) and one tunable
  threshold, (c), "≥ 32 pending lists".**
  - Threshold kicks carry no fence or readback. They exist only to start the GPU early on the console. **The layer may
    merge them freely.** On PC, raising the constant has the same effect inside the game.
  - Bytes at 0x1402a4518: `c1 e1 08 01 c8 83 f8 20 0f 93 c0`. **imm8 0x20 is at 0x1402a451f.**
  - Safe range: the ring wraps at 0x100 (0x1402a44c7) and one kick sends at most 0x100 (0x1450bb327), so stay well
    below 0x100. 0x80 is a reasonable first value [I].
- The credit kick (b) also bounds batching: credits are 0x100000000 units per list at ctx+0x5040. Who returns the
  credits is unknown [I: the submit thread, after the GPU completes].

### B.3 Which kicks cannot be merged across (see also §F.2)

Each of these needs the submission to happen (or a fence to signal) at that point:

| where | what | why it blocks merging |
|---|---|---|
| 0x142474740 (called at frame end 0x1424848c0) | frame throttle: keeps the last 2 frame tokens and **CPU-waits on token N−2** with 0x144fb0a50(token, 1) | the frame's last submit must be issued, and the GPU must finish it, before the game's render thread continues |
| 0x1409796d0 | **kick, then CPU-wait** on the main context's token (`call 0x1450bb280` at 0x140979718, then 0x144fb0a50) | mid-frame CPU wait. Reached from 0x1453f1950 (a per-resource "used this frame" tracker with 20 callers, e.g. 0x14082c770, 0x140a9aad0, 0x14328ef50, 0x143368fa0) when a resource still in GPU use is touched [I] |
| 0x145eb2a00 | kick all 11 aux-table contexts and wait on each | called from the render-thread proc 0x1423cefe0 / 0x1423cf210 and 0x14248b570; likely start/stop or reset only [I] |
| 0x144fb0910 → 0x144fb0a50 | wait on a main-queue token | callers 0x14010e250 ← 0x140094460 / 0x144fb3ad0 (rare) |
| 0x144e9b530 (inside page take 0x144e9b480 / 0x1450b8970) | CPU reads fence records from pool page trailers and waits until the GPU is done with the page | a late layer fence delays page reuse (fence latency, not merging) |
| ring and pool full | 0x140004b40, 0x14092eca0 sleeps | same: fence latency |
| entries with +0x28 | fixed "flush" list between two runs | the layer must keep the flush semantics (a full barrier), but can still put both runs and the flush in one ECL if the flush list is a plain barrier |
| PresentX, frame token (type 2/3) | end of frame | real boundary |
| auxiliary contexts (async compute / transfer) | separate queues, cross-queue waits | the layer cannot merge across queues |

---

## C. Per-draw constants [D]

### C.1 Per-draw sequence (the shadow-CB model, D3D11-like)

1. The game writes constants into a CPU-side shadow and marks the slot dirty: u16 dirty size at
   `[arena-0xb6c0 + slot*2]` for CBs, at `[arena-0xc580 + slot*2]` for the second class, with source pointer
   `[arena-0xd240 + slot*8]` / `[arena-0x12740 + slot*8]`.
2. At draw time the **descriptor-table fill `0x144d9efd0`**(rcx = arena, rdx = shader binding info, r8 = table) walks
   three lists from the binding info:
   - `[rdx+0xb]` entries of class A: if dirty, **upload_cb2 0x144d9f1f0**;
   - `[rdx+0xd]` entries of class B: samplers or static views, copied only;
   - `[rdx+0xf]` entries of class C: if dirty, **upload_cb 0x144d9f500**.
   - Every entry is a u32: slot = bits 0–10, byte offset in the table = `(e>>11)&0x7fe0`. It copies a 32-byte
     descriptor (ymm) into the table.
3. The table itself is allocated from the pool: `count * [0x1475e7000]` bytes, aligned `[0x1475e7000]` (32), in
   0x142484aa0 → 0x140032130 / 0x14248c2a0. The table's **32-bit address is then appended** as `{reg, lo32(addr)}` to
   the user-data list at ctx+0x127c8 (0x140032286 / 0x1400322d8). These are shader user-data registers holding a
   pointer, so the game binds through **descriptor tables, not root CBVs**.

### C.2 What one upload does

- **upload_cb** (0x144d9f510):
  1. `dst = pool_alloc_ref(ctx, size, 16)`; the alignment is the `mov r8d,0x10` at 0x144d9f530.
  2. `memcpy(dst, src, size)`.
  3. Fills the view record `ctx+0x7440+slot*64`: num16 = size>>4, flags 0x10, lo32 offset.
  4. Writes the 16-byte buffer descriptor `{gpu = [0x1475df138] + (dst-[0x1475df1b8]) | 1<<52, (size+15)>>4 | 0x2403c<<32}`
     to `[view+0x38]`.
  5. **Alternative:** if `[[0x148759d00]+0x18] != 0`, it calls **ID3D12Device::CreateConstantBufferView (vtable+0x88)**
     with `{BufferLocation = gpu, SizeInBytes = (size+15)&~15}` instead (0x144d9f615). This is a D3D12-style path
     already present, but it still uses 16-byte sizes and alignment.
- **upload_cb2** (0x144d9f200): the same allocation (`mov r8d,0x10` at 0x144d9f223), an inline 4×ymm copy when
  size == 0x80, a view through `[[0x148759d00]]+0x230`, plus the CPU→GPU address remap (`[0x149e1dac0]` range).
- **Blocks per draw** = the number of *dirty* CB slots that the draw's shader references. A static count is not
  possible; [I] typically 1–3 (per-object and per-material), with the rest reused from the previous view. Sizes: any
  multiple of 16 (0x80 is a fast path).
- **Arena-B twins** use the same 16 alignment: 0x144eecb40 / 0x144eeccb0 (imm32 at 0x144eecb65 / 0x144eeccd2), plus one
  more at 0x145cb70cf (function 0x145cb7030).

### C.3 Lever

- **Where the non-256 alignment comes from:** the literal 16 passed to the pool allocator by these helpers, not the
  allocator itself. The pool aligns relative to the pool base [0x1475df1b8], which is 64 KiB-aligned.
- **Patch the four or five `41 b8 10 00 00 00` immediates to 0x100.** Every CB block then starts 256-aligned, and the
  layer can create its CBV at `pool_gpu_base + (dst-pool_base)` with `SizeInBytes = round_up(size,256)`, with no fill.
  - Reading past the block is safe: the pool cursor moves *down*, so the bytes above a block belong to padding or an
    older live block in the same page.
  - The descriptor V# still carries `(size+15)>>4` records; the layer already translates it.
- **Cost:** about 120 bytes of average padding per block. With ~10k draws × ~2 dirty CBs, that is about 2–3 MB a frame
  more pool use against a 27 MiB pool (216 × 128 KiB pages), so more page takes and more fence waits in 0x144e9b530 [I].
  Measure it.
- **Fully PC-style** (one big buffer + offset per draw, root CBV): hook 0x144d9efd0. For class-C entries, record
  (slot → GPU VA) and emit root CBVs instead of the table. This means rewriting the table semantics, a large change.

---

## D. Frame pacing and worker threads [D]

### D.1 The 30 fps limiter

There are three mechanisms:

1. **CPU QPC limiter `0x140120530`**, called from 0x142257e80 and 0x144fd1b20.
   - Enabled by byte `[0x147453ec9]`, which is set at 0x145ea7cd0, and requires `[0x14a943950]`.
   - Target period from `[0x1498f84ac]` = 1e6/min(frameRateLimit,1000) µs, written by ApplySettings at 0x1422435ce.
     With frameRateLimit 0 the value is 1000 µs, i.e. effectively no cap.
   - Combined with `[0x14a94390c]` = tripleBuffered|2.
   - When far from the target it sleeps 2 ms with `0x14092eca0(2)`; close to it, it spins on QPC.
2. **GetTargetFrameRate `0x142241fd0`**: frameRateLimit (video+0x38) if non-zero; else display refresh
   (`[0x14a9438d4]/[0x14a9438d8]`) / vSync (video+0x3c); else 30.0 (`[0x146159d50]`). Called from 0x142240da0 and
   ApplySettings (→ 1/fps in `[0x146849844]`). This save has frameRateLimit 30 and vSync 2, so 30 either way.
3. **Present interval**: `[0x14a94390c]` is read by the submit thread at PresentX (0x1424823a4).
4. **Backpressure**: 2 frames in flight (0x142474740, §B.3).

**Lever:** the cap is data (`video/frameRateLimit`, `vSync`). It is not today's limiter; the frame runs at 15–25 fps.
Keep it at 30 (or 0 with vSync 2) so the game does not run ahead and queue more work.

### D.2 Worker threads

- All game threads are made by 0x141ad0ef0 → 0x141ad0fd0: CreateThread suspended, then **SetThreadPriority(r9d)**, then
  **SetThreadGroupAffinity**, then ResumeThread.
  - The cpu argument `[rsp+0x20]`: −1 means mask = all logical CPUs (`(1<<nLogical)-1`, from GetLogicalProcessorInformation
    in 0x141f67680, which also counts physical cores into `[0x1471be5c0]`). Otherwise the mask is `1<<cpu`.
- **Job system: four pools from static .rdata configs** (`{u32 levels; u32 workers; i32 priority; …; ptr affinity}`),
  created in 0x14221edc0 (0x14221ee77–0x14221eea7) via 0x14582cab0 / 0x145c8fb10 → 0x141ad0d60.

  | pool | object | config | workers | priority |
  |---|---|---|---|---|
  | 0 | 0x1471bfd00 | **0x146188d28** | **8** | **2 = HIGHEST** |
  | 1 | 0x1471bfd40 | **0x146188d40** | **5** | **2 = HIGHEST** |
  | 3 | 0x1471bfdc0 | **0x146188d58** | **1** | **15 = TIME_CRITICAL** |
  | 2 | 0x1471bfd80 | 0x146188d70 | 1 | −2 = LOWEST |

  - **The worker count is a console constant (15), not CPU-count based.** The affinity pointer is null in all four, so
    every worker may run on every logical CPU (cpu = −1 at 0x141ad0e3c).
- **Named threads seen** (entry, priority, cpu):
  - render thread 0x1423cefb0, **−1 (BELOW_NORMAL)**, any;
  - game submit thread 0x142481e90, +1, any;
  - 0x14442fa80, −1;
  - 0x142215a60, 15;
  - 0x1428c70a0, 1;
  - 0x145b94c00, 15;
  - 0x143a1a500, −2, pinned to cpu esi;
  - 0x1433a45c0, −1, **pinned to cpu 0**;
  - 0x143da3d60, −1, pinned to cpu `[0x1498448c4]`;
  - plus about ten more at priority 0 or −1.

### D.3 Lever

**No setting stops the game's workers from competing with the layer's serial thread.** Options:

- **Data patch:** set the priority dwords at 0x146188d30, 0x146188d48 and 0x146188d60 to 0 (NORMAL). Applied before
  0x14221edc0 runs, i.e. at image load.
- **Hook 0x141ad0fd0** (or the SetThreadGroupAffinity import, slot 0x146793b88): remove one core (both SMT siblings)
  from every game thread's mask, and give that core to `victory-submit` at TIME_CRITICAL.
- **Raise the game's render thread** (0x1423cefb0, BELOW_NORMAL) to at least NORMAL. It feeds the batches in order.
- 13 HIGHEST-priority workers plus one TIME_CRITICAL worker on 8 cores / 16 threads can preempt a NORMAL-priority layer
  thread [I]. The measured 218–268 CPU-ms per frame across ~22 threads is consistent with this.

---

## E. Other cheap differences from a native PC port (ranked by likely effect)

1. **Kick threshold** (B.2): fewer ECL calls. Cheap, low risk.
2. **LOD and cull globals** (A.4): fewer draws. Cheap, visual cost.
3. **Thread priorities and affinity** (D.3): protects the serial thread. Cheap.
4. **CB alignment 256** (C.3): removes the layer's per-draw fill. Medium risk (pool pressure).
5. **Series S-only knobs usable on Series X**:
   - FidelityFX scale 0.6667 (0x1428ef680; `[r14+0x90]` flag and xmm0 scale), which lowers internal resolution and
     GPU time but not draws;
   - skip the dynamic LOD factor (0x143e574ee path);
   - the renderer-7 pick (0x1407e93f0).
   - Forcing IsLockhart globally (`[0x1471b63b0]`) also shrinks memory budgets (0x142479690) and changes the data
     filter (0x14501ad20). Content then follows Series S, which is probably fewer draws but lower memory [I]. The team
     already benches Series S.
6. **asyncComputeEnabled / transferQueuesEnabled = false** in settings.xml. This may remove cross-queue syncs and
   auxiliary-queue submissions. The readers were not found [I]; it needs a runtime check.
7. **The CreateConstantBufferView path** (`[[0x148759d00]+0x18]` flag): the game can already emit D3D12 CBVs through
   the device. With the 256 patch, the layer could serve those CBVs natively [I].

---

## F. The layer's critical thread from the outside

### F.1 D3D12 runtime and NVIDIA UMD (bounded)

- **Modules on this machine:**
  - `C:\Windows\System32\D3D12Core.dll`: 3,521,104 bytes, version 10.0.26100.x.
  - `d3d12.dll`: 157,576 bytes.
  - `C:\Windows\System32\DriverStore\FileRepository\nvmdi.inf_amd64_71355298a494368d\nvwgf2umx.dll`: 92,775,200 bytes,
    version 32.0.16.2101.
- **Symbols:** `_NT_SYMBOL_PATH` is unset; `C:\symcache` exists but holds no PDBs. Nothing was downloaded.
- **REA cannot analyse PE without Ghidra or IDA.** A per-function reversal of ECL, Close, Reset, CopyBufferRegion and
  ResourceBarrier in a 3.5 MB runtime and a 92 MB driver, with no symbols, was **not practical** here. What was
  observed:
  - [D] D3D12Core imports SRWLock (shared and exclusive) and CriticalSection APIs, CreateThread, SetThreadPriority,
    SetThreadDescription and threadpool wait/timer APIs.
  - [D] It contains the strings "D3D Background Thread %d", BackgroundThreadCount, ForegroundThreadCount and
    ThreadedCommandAllocatorReset. The runtime has its own background threads (shader/PSO background processing [I]).
  - Which locks ECL takes, and whether the NVIDIA UMD defers ECL work to a driver thread, are **unknown**.
- **Vendor guidance [X]** (NVIDIA "Advanced API Performance: Command Buffers" and "…: Synchronization", fetched
  2026-11-29):
  - "Try to aim for 5-10 ExecuteCommandList calls per frame";
  - "ExecuteCommandList calls can be expensive";
  - "The OS takes 50-80 microseconds to schedule command lists after the previous ExecuteCommandList call";
  - "there is a cost associated with setup and reset of a command list";
  - "Each command queue can use its own thread to submit ExecuteCommandList";
  - "Wait and signal the absolute minimum of semaphores/fences", since each one can add a pipeline bubble;
  - "Avoid tiny asynchronous tasks and group them if possible";
  - "Each additional queue adds processing overhead".
- **What this implies for the layer [I]:**
  - At 17–30 ECLs a frame, ECL scheduling alone can cost about 1–2.4 ms of serialized time. Joining to 5–10 matches the
    vendor target.
  - Put all of one request's lists in a single ECL call, and Signal once per frame boundary or cross-queue dependency,
    not once per submission.
  - Keep a pool of pre-recorded or reused command allocators, so Reset is not paid per submission.
  - Consider submitting the copy/barrier lists for the next batch from a second thread while the serial thread records,
    as the "own thread per queue" pattern suggests.
  - The cost of Close on an empty list and the value of bundles were **not established**.

### F.2 Game-side: what each submission is and what stops joining

- **What a submission is.** Each game "submission" is one kick request, of these kinds:
  - **batch kicks** from 0x1402a42d0: threshold (c), flag transition (a), credit (b), callback overflow (d);
  - **explicit kicks**: frame end 0x14248481c; 0x140060780 (close-and-submit, from 0x1443c38a0); 0x140057300 and
    0x140979718 (kick-and-wait); 0x1401f6130, 0x140607530, 0x141a85230, 0x145335cee (via 0x140133150; aux contexts
    through table 0x1468929d0); 0x145eb2a00 (all aux contexts).
- **Which are tiny** cannot be told statically. The likely small ones are flag-transition kicks and explicit kicks
  [I]. Log `ring write − read` at 0x1450bb280 entry (`[rcx+0x503c]-[rcx+0x5038]`) together with the return address.
- **Safe to merge** (no fence wait, no readback, no present in between): consecutive **threshold kicks (c)** and
  **callback-overflow kicks (d)** on the same context.
- **Not safe:**
  - kicks followed by a CPU wait: 0x1409796d0 (from the 0x1453f1950 tracker), 0x142474740 (frame end, N−2),
    0x145eb2a00, 0x144fb0910;
  - kicks on auxiliary contexts that another queue waits on;
  - **PresentX** and frame-token items;
  - entries with byte +0x28 (the fixed flush list). These may be merged only if the layer models the flush as an
    in-list barrier.
- **Unknown:** whether the flag-transition kicks (a) mark a cross-queue fence. Find who sets list flag byte +1 and
  byte +0x28; that writer was not located.
- The layer can also cut submissions at the source by raising the 0x20 threshold (lever 1). That is invisible to the
  game's own synchronization, because the threshold path waits on nothing.

---

## Unknowns (to settle with one run each)

- Whether settings.xml values (lodScale, smallCullThreshold, the enum quality members) survive boot, or are overwritten
  by a console preset. Read `[0x14a15e200]`, `[0x14684984c]` and collection+0x74/+0x70 after ApplySettings.
- The share of each kick reason (a–d and explicit) per frame; it bounds what lever 1 can save.
- Who sets the list flag bytes +1 and +0x28, and whether flag-transition kicks pair with aux-queue waits.
- Readers of grassLod, asyncComputeEnabled, transferQueuesEnabled, desiredFPS and graphicsQualityPreset (none found by
  direct offset).
- Pool pressure after the 256-alignment patch.
- The runtime and driver internals listed in F.1.
