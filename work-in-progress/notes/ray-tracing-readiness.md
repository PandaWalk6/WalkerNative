# Ray tracing: readiness study (study engineer, night of 2026-11-30 / 12-01)

Read-only study: no source changed, nothing compiled. Tags on every statement: **[code]** read in source (ours unless a
repository is named), **[notes]** read in someone's notes, **[measured]** in our logs/captures (run named),
**[inferred]**. Our tree = `candidate-5080-integrate` (a621bde..81f13a5); the ray-tracing files are identical to main
d80c261 except `memory.rs`, `pipeline.rs`, `pipeline\make.rs`, `wcinplace.rs` (noted where it matters). My scripts:
`C:\Users\leeri\AppData\Local\Temp\claude\fb699e07c2c4e92a\ec9691c1-06b8-4fc4-8680-04ab365b1229\scratchpad\rt\`
(`rtwin.py` log windows, `bvhdll.py` DLL exports, `clone.sh`, `search.sh`). Clones: `runs\rt-study\`.

---

## 0. One page

**How the title does it.** It is the console's DXR, not a custom engine trick: the title's HLSL uses inline ray
queries (`RayQuery`), which the console compiler expands into **traversal loops in ordinary compute programs**
(per-thread stack in LDS, loads through raw 40-bit addresses) around the one hardware instruction, the RDNA2 **node
test** `image_bvh(64)_intersect_ray` [code: `bvh.rs:1-70`; trustno1 `emit\rayquery.rs:1-19`]. The structures are
built by **`XboxBvhBuilder.dll`, the platform's software builder, shipped with the title**: 52 compute programs (LBVH
build, refit, compaction, top levels, and *rehydration* of the static world, which ships pre-built and packed). The
title calls it through 6 exports with ordinary `D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC`s [code: import
table, Ghidra 0x142490110]. Structures live in plain title memory, in the console GPU's node format, and are
rebuilt/refitted **every frame** (360-430 builder dispatches a frame in the prison [measured]). Five families use them:
screen probes (diffuse GI), irradiance cache, reflections (a "visibility buffer" of hits shaded by **~1,000
per-material `CS_RaytracingResolve` programs**; misses get the sky via `CS_RayMiss`), RT shadows (sun, distant, local
lights), and a ray budget.

**What we have.** All of the title's way works on the 5080 behind `VICTORY_BVH_BUILDER=1`: the 53 builder pipelines
translate and run all-or-none, the node test is emulated bit-exactly in DXIL, title memory is reached by address
through a 128 GiB page directory with card arenas. Default (RTX5080 profile): builder off, every node test answers
"empty" (`VICTORY_PROBE_RAYS=1`), Resolve left out by name, no stand-in. With the builder on (yesterday's `rt-on`,
`rt-on2`, build heads-4, Series S, 960x540) the picture improves (characters lit and solid in the hall) but is not
yet right: 150-660 by-address pages a frame are read as zeros and the fault cap is spent [measured].

**The gap, in order of weight.** (W1) the directory does not reach the in-place arena (0xff80000000): rays on + full
configuration = the trace programs' tables read as zeros; (W2) every compute pipeline with static samplers is
re-made every run (648 in `rt-on2`, the 3-minute 2-3 fps start), and our `warm` marks left-out pipelines as done; (W3)
two NVIDIA translation fixes for the builder/traversal are off or unmerged; (W4) the compacted-size round trip lands
late, structures overlap; (W5) lost by-address reads; (W6/W7) cost: **+10 to +19 ms a frame** on the 5080 in three
matched scenes, split between the card (+11 to +26 ms busy, up to 92 %) and the submitting thread (+8 to +15 ms)
[measured].

**Others.** No fork has the software path fixed on NVIDIA. **The active NVIDIA line (trustno1-coder/VIctory-NVIDIA)
merged a hardware path on 11-30: `VICTORY_HW_RT=1`** replaces `XboxBvhBuilder.dll` with host DXR 1.1 builds and
lifts the traversal loops to `RayQuery`: RTX 4090 Series S 35-37 ms against 43-94 ms for the software walk; RTX 5080
Series X 1440p 28 fps against 12-16 [their notes]. Still "a trial": device losses, VRAM growth, open fixes. It also
has native fixes for our W4/W5 (`VICTORY_BVH_SIZE_ANSWER`, `VICTORY_RT_FAULT_MB`). The rest are stand-ins or cuts.

**Options, ranked by picture correctness per millisecond** (section 5): (1) **real rays on the card's RT cores**
(port trustno1's hardware path, keep our software path as the reference): exact up to traversal precision, the
cheapest real rays measured anywhere, L and risky; (2) **real rays through the title's own builder and traversal**
(ours, W1-W6): exact, +10-19 ms today, M-L; (3) **rays as a player's option** on top of (1) or (2): +S; (4) exact
but partial (GI families only): cheaper, but a cut the owner must decide; (5) stand-ins: ~0-1 ms, not what the title
drew. The two runs queued to settle W1 on today's best build never started (section 8): W1 stays open.

---

## 1. How the title does ray tracing

### 1.1 Builder, format, place, rate

- **The library** [code: title import table and the DLL's export table, `scratchpad\rt\bvhdll.py`]: the title imports
  from `XboxBvhBuilder.dll` (884,224 bytes, game folder) the constructor/destructor,
  `BuildRaytracingAccelerationStructureBatched2X(ID3D12GraphicsCommandList6*, n, D3D12XBOX_..._BATCHED_DESC2*)`,
  `CopyRaytracingAccelerationStructure(list, dst, src, mode)`, `GetRaytracingAccelerationStructurePrebuildInfo(inputs,
  D3D12XBOX_XDXR_STREAM_DESC*, info*)`, `RehydrateRaytracingAccelerationStructureBatched2X(ID3D12GraphicsCommandList8*,
  n, BUILD_DESC*, u64*)` and `Set64BitMortonCodes(bool)`. The DLL imports only `D3D12SerializeVersionedRootSignature`
  and `XMemVirtualQuery`: it records compute dispatches of its own programs into the title's lists ("XDXR").
- **The programs**: 52 DXBC containers in the DLL; the title creates 53 pipelines of them (`pipelines=53`,
  `bench-rt-on2-prison\stderr.log` 18:58:48 [measured]). Names in the DLL [code, strings]: Morton codes, radix and
  bitonic sorts, `BuildNodeGraphLBVH`, `ConstructBVH4`, `BuildBVHSplits`, `BuildKDOP`, `RefitBVH4`/`Update`
  (`PERFORM_UPDATE`), `GetBVHCompactedSize`, `CopyAndCompactBVH`, `CopyForBVHUpdate`, `LoadInstances`,
  `ComputeInstanceBounds`, partitioned top levels (`PT_*`), and the **rehydration** of shipped structures
  (`DecompressHeader`, `Box16/Box32/LeafRehydration`). All keep their parameters in a spilled user-data table
  (`spill.rs:1-17`), which is how we recognise them (`pipeline.rs:294-308`).
- **Title side** [code, Ghidra `fault-sites\ghidra\out\0x142490110.c`, `0x1424908f0.c`, `0x140075480.c`,
  batch `brt1`]: one function batches up to 16 builds per call (two paths: with and without 64-bit Morton codes),
  puts a UAV barrier after them, and for compactable builds copies the post-build results out with
  `CopyBufferRegion`; compaction copies are `CopyRaytracingAccelerationStructure(..., COMPACT)` one by one. The title
  fills the build inputs itself (geometry: vertex/index addresses, formats including its quantised vertices and
  meshlet-packed indices, per trustno1 `hwrt.rs:454-580`; or instance arrays). **So the title does describe its
  geometry, for builds and for rehydration** (the inherited `fork-ray-tracing.md:67-71` says the opposite; trustno1's
  hardware path shows it is described).
- **Format**: the RDNA2 node format: 64-byte box nodes (4 children, fp16 bounds), 128-byte box nodes (fp32), triangle
  nodes, instance nodes; pointer kind in the low 3 bits (`bvh.rs:13-56`) [code]. Header of 64 B (version 6;
  bottom/compacted/rehydrated/packed marks), instances of 128 B whose bottom level is an address **in 256-byte units
  in one dword: everything must lie below 2^40** [notes: `fork-ray-tracing.md:101-116`, identical in 5 clones].
- **Where**: plain title memory between the title's objects, in no buffer object (`memory.rs:1-12`). ~1,000 packed
  static structures resident in the prison (`... packed structures (969-1021 there)`, `rt-on2` 19:03-19:06), a 40 MiB
  title buffer the builder writes (`start=0xaf1630000 len=41943040`) [measured]. On S all of it lies at 4-48 GiB.
- **Rate**: every frame: 360-432 builder dispatches a frame by the memory line, 42-296 "builder" lines in single
  listed frames, 17 distinct builder programs in frame 5950 (`captures-rt-on2-prison\frame-*-ops.txt`) [measured].
- **The compacted-size round trip** [code `memory.rs:821-845`; notes]: the title asks a structure's compacted size
  (a 1-thread builder program stores it), reads it one or two frames later **without checking it arrived**, allocates
  that much and copies the structure there. Our submissions can be two frames behind: a stale size, and the copy
  overwrites neighbours (8 of 65 good in their light-10, 48 of 275 in light-15).

### 1.2 How the shaders walk them

Compute programs with their own loop: per-lane stack (or a wave-shared top level with per-lane bottom levels:
trustno1's "Template A / B", `rayquery.rs:4-8`), reading nodes, instances, parent tables and leaves by address; the
node test is the only hardware part [code]. Trace programs do not shade hits: they write hit records and **bin rays
by material** ("ShaderBinning"); per-material resolve programs shade afterwards.

### 1.3 Program families and what consumes them

From `captures-int-pic-full-s-prison\frame-4700/5250-ops.txt` (integrate build, rays off; the title dispatches all of
them every frame whatever our switches) [measured]. **Bold** = holds node tests [inferred from names and the 12-16
by-address reading dispatches a frame].

| family | programs | does | feeds |
|---|---|---|---|
| ray budget | `CS_RayBudgeting_Fill`, `_Cull_RayBinning`, `_Accumulate` | rays per tile | every ray family |
| screen probes (diffuse GI) | `CS_ScreenProbes_ActivateProbes`, `_ActivateRays`, `_EvaluateRayRequests_RayBinning`, `_GenerateRayBins`, `_GenerateShaderBins`, **`_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar`**, `CS_ScreenProbe_RayMiss`, `_Inject`, `_RadianceSpatialFilter`, `_PrefilterRadianceMips`, `_ResponsivenessSpatialFilter`, `_TemporalResolve(_ReflectiveCaustics)` | indirect diffuse light | lighting; the volumetric in-scattering (the brown veil: without rays the probes hold sky light indoors, `ambient.rs:33-35`) |
| primary probes | `CS_Primary_GenerateShaderBins`, `_EstimateProbeShadingChange`, `_Propagate/ConsumeProbeShadingSignal`, `_PrefilterAndIntegrateIrradianceSH` | probe SH | lighting |
| irradiance cache (world-space GI) | `CS_IrradianceCache_Schedule`, `_GenerateArgs`, `_RegisterAllocationRequests`, `_UpdateVirtualTable`, **`_GatherVBuffer_WithFar`**, **`_ShadowTrace_WithFar`**, `_Shade`, `_IntegrateIrradianceSH`, `_SpatialFilter_Separable`, `_InsideGeometryCheck`, `CS_LightMixer_*IrradianceCache` | multi-bounce cache | probes' far field, light mixer |
| reflections | `CS_RayPrePass_Opaque_SSR`, `CS_GenerateRayBins`, `CS_GenerateShaderBins_Tiled`, `CS_GenerateShaderBinOffsets`, `CS_Clear*`, **`CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar`**, `<material>:CS_RaytracingResolve_*` (~1,000; ~2,900 indirect dispatches a frame in the prison), `CS_RayMiss_<hash>` (sky for missed rays; layer 0 opaque, 1 transparent, 2+ water), `CS_Alpha_GenerateShaderBins` | floors, glass, eyes, water | screen-space resolve and composite |
| RT shadows | **`CS_RaytraceShadows_Mixed`**, **`CS_TraceShadowRays_Checkerboard`**, **`CS_RTDistantShadowTrace32_Tiled`** (+`LeakPlug`, `TemporalUpsample4X32`), **`CS_LaserLightShadowRaytracing`**, `CS_GenerateShadowMasks_*`, `CS_DenoiseShadowMaskLDSPacked` | sun/distant/local-light masks | deferred lighting |

Card time per family exists only for AMD (7900 XTX, their light-13, before their bound): traces 24 ms
(`RaytraceVBuffer` 7.9, screen probes 6.4, irradiance cache 3.5, primary probes 2.3, shadows 1.6), builder
`CopyForBVHUpdate` 13.3 ms [notes `fork-ray-tracing.md:186-189`]. Rays-off side effect found by trustno1 8e53c2c5
[notes, inferred for us]: `CS_RaytraceShadows_Mixed` marks a pixel occluded only when the walk ends on a triangle, so
with every ray a miss the shade reads "lit" (a grid of white dots there): our `PROBE_RAYS` default has the same class.

---

## 2. What our layer does today

### 2.1 The pieces [code]

- **Builder, all or none** (`pipeline.rs:252-386`): a builder dispatch runs only while every builder pipeline the
  title created has a host pipeline (all made on the spot at the first dispatch). **"A stage that could not be
  bound"** = its `bind` failed (`draw.rs:4760-4767`): no free table slots (`draw.rs:3156-3158`) or `memory::ready`
  could not hold its by-address memory (`draw.rs:3182-3185`); then every stage rests this frame and the next
  (`pipeline.rs:341-351`) and node tests answer "empty" (`draw.rs:2528-2535`). Never happened in `rt-on`/`rt-on2`
  (no "rests" line; one "builder runs ... pipelines=53") [measured]. Builder off: its dispatches are dropped
  (`draw.rs:4730-4739`, `:6439`). The code still calls itself unproven (`pipeline.rs:271-274`).
- **Node test emulated** in DXIL (`emit\intersect.rs`), checked bit for bit against `bvh.rs` on the card
  (`intersect_tests.rs`); unknowns: rounding, ties, edge rays, kinds 6/7 answered as a triangle miss (GPURT answers
  -1: trustno1 a2657986) (`bvh.rs:58-69`). One directory lookup per 64-byte node, two per 128-byte box node unless
  `VICTORY_BVH_PAGE_REUSE=1` (exact, off; `emit\mod.rs:271-284`).
- **Title memory by address** (`memory.rs`): directory of `MEMORY_PAGES` = 2^21 x 64 KiB = **128 GiB**
  (`emit\shader.rs:51-78`); page numbers clamped to the never-filled last entry (`lower.rs:3556-3562`,
  `memory.rs:286-288`); host side takes constants with high dword 1..=0x1F only (`memory.rs:976-991`). Arenas of
  64 MiB with card copies, at most 3 GiB (`MOST`), 4,095 numbered copies, faults read back once a frame, **at most
  128 a frame and 2,048 for the whole run** (`memory.rs:79-110`). Builder stores stay on the card except result
  buffers <= 256 KiB. `ready` takes the module's mutex per dispatch (`:932-1106`); bind-same is off for the builder
  (`draw.rs:2966-2970`). Upload memory reserved in [4 GiB, 2^37) (`upload.rs:57-60`). Integrate maps an in-place
  arena page to the arena's own card buffer (`memory.rs:336-345`) but cannot reach it above 128 GiB.
- **Rays off = probe rays** (`VICTORY_PROBE_RAYS=1`; `emit\mod.rs:248-259`, `intersect.rs:125-143`): a host word says
  "builder not running", the node test reads nothing and answers "empty"; `ActivateRays` still runs (no violet
  vegetation). Set by `play-3070.ps1:232-234` for RTX5080 unless `-RayTracing` (`:239` sets the builder), and by the
  bench base env.
- **Left out by name** (`pipeline\make.rs:77-127`): Resolve unless `BVH_BUILDER=1` or `RT_RESOLVE` set to non-"0";
  `ActivateRays` per 2.2. Counters `make.rs:889-901`: rays off **2,907-2,994 Resolve indirect dispatches a frame
  dropped** in the prison [measured, `rt-off`].
- **Stand-ins** (`ambient.rs`, off unless set, never with the builder): diffuse estimate after
  `CS_ScreenProbes_TemporalResolve`, `_AIR`, `_SHADE`. **No `CS_RayMiss` handling, no `AMBIENT_SPECULAR`.**
- **In place and rays**: with the builder an arena mapping above 2^40 is refused (`wcinplace.rs:265-268`); the arena
  sits at 0xff80000000 (S) / 0xff00000000 (X), below 2^40 but **outside the 128 GiB directory**
  (`integration.md:255-274`). Uncommitted in the integrate worktree tonight (I2, `wcinplace.rs`, in no build):
  `VICTORY_WC_INPLACE_BELOW=<bits>` (default 40; 37 keeps the arena inside the directory).
- **Translation fixes that matter on NVIDIA**: `VICTORY_BVH_COUNT32` **off** (`lower.rs:170-184`: wave64 builder
  programs dispatched by a thread count run their extra lanes in the last group, counted in wave operations and
  storing). The halves-mode lane-bit fix (`VICTORY_HALVES_LANE_BIT`, branch `picture-fixes` 69835e0) **is not in
  integrate**.

### 2.2 Switches (defaults read in the code; `switch-catalogue.md` agrees)

| switch | default | does | where |
|---|---|---|---|
| `VICTORY_BVH_BUILDER` | off ("1") | builder stages run; Resolve and ActivateRays made; stand-in off; arena >2^40 refused | `pipeline.rs:356-360`, `make.rs:95,113`, `wcinplace.rs:265` |
| `VICTORY_PROBE_RAYS` | off; **1 in the RTX5080 profile and bench env** | node tests "empty" while the builder does not run (translation) | `emit\mod.rs:256-259` |
| `VICTORY_RT_RESOLVE` | left out when unset/"0" (catalogue's "default ON" = the leave-out is on) | makes Resolve without the builder | `make.rs:93-110` |
| `VICTORY_ACTIVATE_RAYS` | with builder: made unless "0"; without: made if `PROBE_RAYS=1`, else only if set | `CS_ScreenProbes_ActivateRays` | `make.rs:111-125` |
| `VICTORY_BVH_COUNT32` | off | wave64 builder programs counted on 32-lane hosts (translation) | `lower.rs:170-184` |
| `VICTORY_BVH_PAGE_REUSE` | off | one lookup per 128-byte node, exact (translation) | `emit\mod.rs:271-284` |
| `VICTORY_BVH_FENCES` / `_BOUNDS` | on ("0" off) | fences around builder atomics / bounded builder accesses (translation) | `emit\mod.rs:197-203`, `:292-299` |
| `VICTORY_BVH_QUARANTINE` | off | builder stores never come back (a check) | `pipeline.rs:310-322` |
| `VICTORY_BVH_SIZES_WAIT` | off | wait for size-asking submissions (no help, +20 ms) | `memory.rs:824-845` |
| `VICTORY_BVH_TRACE`, `VICTORY_BVH_WALK`, `VICTORY_MEMORY_DUMP` | off | diagnostics / meters | `memory.rs:1108`, `emit\mod.rs:205`, `memory.rs:1232` |
| `VICTORY_AMBIENT`, `_AIR`, `_SHADE` | off | the diffuse stand-in | `ambient.rs:26-128` |
| `VICTORY_WC_INPLACE` | off (1 in the full configuration) | wc arena at ~1 TiB: outside the directory | `wcinplace.rs` |
| `VICTORY_WC_INPLACE_BELOW` | 40 (uncommitted) | keep that arena below 2^bits | `wcinplace.rs:160-170` (worktree) |
| `VICTORY_SAMPLERS_MADE` (1 in base env), `VICTORY_STATIC_SAMPLER_BLOBS` (graphics in base env) | | decide that compute pipelines with static samplers are never kept (W2) | `library.rs:264-335`, `:629-646` |

---

## 3. What is broken or missing (work items with evidence, size, risk, dependencies)

Sizes: S < 1 day, M 1-3 days, L a week+, XL more.

### W1. The directory does not reach the in-place arena (or anything above 128 GiB) - S to M, low-medium risk
- Evidence: section 2.1; I2.2 measured page 0x1fffff0000 every frame of every in-place run: the ray-binning trace
  programs' u12/u13 tables at 0xff_93ed8500 read zeros [notes+measured `integration.md:255-274`]. Rays off it changes
  nothing; **rays on, those programs' tables are zeros**.
- Fix: (a) the arena below 128 GiB (`VICTORY_WC_INPLACE_BELOW=37`, I2's uncommitted change, plus `memory.rs:336-345`)
  - S; (b) 2^24 entries to reach 2^40: 128 MiB of directory on card and CPU - M; (c) two levels (Marvisak's upstream
  used a two-level page table, its 27c3dc9) - M, one more dependent load per node. trustno1 hit the same wall from the
  other side (Wine put pools above 128 GiB: c71e16e2 keeps title memory below it; be846d2a keeps uploads below the
  last entry). Never above 2^40 (instances, and the builder refuses: HotScarlett f8519a0 "Failed to allocate upload
  buffer"). Blocks every rays-on run with the full configuration; runs queued (section 8).

### W2. Pipelines are re-made every run - S, medium risk (picture), also helps rays off
- Evidence [measured]: `host pipelines all made made=357 loaded=1290` (`rt-off`), `made=728 loaded=1287` (`rt-on`),
  **`made=648 loaded=1368` (`rt-on2`)**, and `pipelines with static samplers ... 0 loaded, 357 / 648 / 649 made, all
  kept out of the library by the switch`. In the second rays-on run **every pipeline made was a compute pipeline with
  static samplers** (Resolve binds immediate samplers); the 80 others (builder, re-translated traces) loaded. The
  2-3 fps phase of `rt-on2` ends at 19:01:44, one second after `host pipelines all made` (19:01:43.6).
- Cause [code]: `VICTORY_SAMPLERS_MADE=1` (base env) bypasses the library for pipelines with static samplers
  (`library.rs:636-646`); the driver-blob escape is on for graphics only (`VICTORY_STATIC_SAMPLER_BLOBS=graphics`,
  `library.rs:311-335`, `play-3070.ps1:196`). **Also our `victory warm` writes every key to `warm-done.txt` whether it
  got a host pipeline or not** (`apps\victory\src\warm.rs:84-96`): a warm without the builder marks the left-out
  Resolve pipelines done for good. trustno1 found and fixed the same (5ed66db7: "~670 pipelines being made in the
  first minutes ... frames of 3-10 s").
- Fix: blobs for compute too (`=1` or `compute`) after a picture check of the case the switch exists for (foxhound's
  banded colour grading, a graphics pipeline loaded from the library); warm marks only what got a pipeline; warm with
  the run's RT switches. trustno1's 5080 note blames the slow start on the builder's rehydration burst instead
  (`docs\findings.md:230-249`); our timing points at pipelines, theirs had the same static-sampler rule
  (02b255d2) - the first run after W2 settles it.

### W3. NVIDIA translation of builder and traversal - S (+M), medium risk
- `VICTORY_BVH_COUNT32=1` with the builder (off in both rays-on runs [measured, settings]).
- Merge the halves lane-bit fix (69835e0): console lanes 32-63 of wave64 programs read the low half's mask bits.
- The `v_readlane`/`v_writelane` spill idiom across the two host halves (`water-shoreline.md:27-53`) may hit the big
  traversal programs: check them with the inspect tool (`emit\probe_tests.rs:78-110`), fix in the translator (M).
- trustno1 needed b4e8a757 (three wave64 builder programs refused on NVIDIA) and a2657986 (32-lane builder lowering,
  GPURT kinds 6/7); in ours all 53 build, but whether they compute right is W10's question.

### W4. Dynamic structures overlap (compacted sizes read early) - M (port) / L (own), high risk
- Evidence: `memory.rs:821-845`; their light-10/11/15 numbers; trustno1's 5080 trace: hundreds of copies landing on
  others after loading and at cutscene changes [notes]. Not re-measured by us (`VICTORY_BVH_TRACE=1`).
- Ready-made fix: trustno1 `VICTORY_BVH_SIZE_ANSWER` (801070ae, `dxr.rs:1-20`, on by default there): the prebuild
  and batched-build calls are wrapped; the builder's **prebuild maximum** for that input shape is written into every
  compacted-size slot before and after the call, and the builder's late store is kept out. Picture-exact (structures
  intact, the title only allocates a little more); not bit-exact title state (the slot holds the bound, not the
  compacted size). Their alternative `VICTORY_BVH_SIZE_COPY` (655611b6) lands the size before the title's copy.
  Depends on W3.

### W5. Lost by-address reads - M, medium risk
- Evidence [measured, `rt-on2`]: "per frame ... 150.5 / 559.6 / 233.2 / 661.5 pages that had no copy", "faults in
  all 2048" (cap reached, `memory.rs:107-108`); fault lines list 0x10000, 0x610000, 0x3ee0000 ... (below 4 GiB: zero
  or garbage pointers) and 0x65bcd0000-0x74c630000 (title memory never made ready). Each such read gives 0.
- Fix: W4 first (garbage pointers), then a byte budget that recycles faulted pages (trustno1 43ae63fd,
  `VICTORY_RT_FAULT_MB=1024`) and no faults for nodes no lane reads (371b6fb6). Their warning: no cap at all filled
  3 GiB in 4 minutes (`vertex-study\repo\docs\fork-ray-tracing.md:100`). Depends on W4, W1.

### W6. Cost on the submitting thread and the machine - M to L
- Measured, scene-matched (frames drift, section 6.1), heads-4, S, 960x540 window, one run each, `rtwin.py win`:

| scene | rays off `rt-off` | rays on (`rt-on`, `rt-on2`) | frame | card busy (frame x %) | submit: asking / lists' steps / waits for card+flights |
|---|---|---|---|---|---|
| dorm (~6,000 draws) | 47.4 ms (medians 44.2-44.8) | `rt-on2` 66.0 (58.8-63.5) | **+18.6** | 34.7 -> 60.8 ms (73 % -> 92 %) | 7.4 / 22.3 / 0.3 -> 8.2 / 28.0 / 4.7 |
| corridor | 45.7 (41.3-45.6) | `rt-on2` 55.6 (46.6-53.0) | **+9.9** | 27.7 -> 38.5 (61 % -> 69 %) | 7.0 / 20.3 / 0.3 -> 8.4 / 25.0 / 8.8 |
| hall (brown veil) | 37.5 (34.1-38.9) | `rt-on` 55.5 (52.2-53.4), `rt-on2` 59.8 (52.1-54.4) | **+18 to +22** | 20.2 -> 38.4 / 48.5 (54 % -> 69-81 %) | 6.1 / 17.7 / 0.2 -> 9.0-9.6 / 25.3 / 0.4-6.3 |

  Windows: `rt-off` 18:18:20-19:40, 18:19:50-20:30, 18:20:35-21:55; `rt-on` 18:40:35-41:20; `rt-on2` 19:01:50-02:55,
  19:03:30-04:12, 19:04:31-06:30 (all after `pipelines pending: 0`). Also per frame: by-address refresh steps 16 ->
  407-419 (320 MB -> 9.0-9.1 GB queued, most "already queued"), Resolve 0 -> 2,836-2,987 indirect dispatches bound,
  process user CPU 340-463 -> 460-580 ms (the 16 threads were already saturated: `serial-stages.md:12-19`).
- Reading [inferred]: on our 5080 the cost is **shared**: the card gains 11-26 ms of busy time and reaches 92 % in
  the dorm (co-critical there), the submitting thread's stages gain 8-15 ms (refreshes +4-5, card copies +2-3, asking
  +1-3.5, waits up to +8), and everything else competes for saturated cores. trustno1 measured the same split on a
  5080 with a 16-core CPU: card unchanged, submitting thread +18 ms, landing +8 ms (`docs\findings.md:204-225`).
  Not crit-traced (section 6.3). Levers: `memory::ready` per builder dispatch (mutex, page walk: trustno1 54d7e642
  `VICTORY_MEMORY_NO_WAIT`), bind-same off for the builder, ~2,900 Resolve binds a frame.

### W7. Card time - M
- +11 to +26 ms busy (above). No per-pass split on NVIDIA (`VICTORY_PASS_TIMES` exists, diagnostics). Exact cheaper
  per node: `VICTORY_BVH_PAGE_REUSE=1`. trustno1's software walk on a 5080 at Series X 1440p keeps the card 99-100 %
  busy (PR 4693) [notes]: at Series X sizes the card, not the CPU, limits the software walk.

### W8. Memory on a 16 GB card - S (check)
- [measured, last "video memory" lines] card 11,014 -> 11,673 MB (+659) of 14.5-14.7 GB; shared 5,360 -> 7,037 MB
  (+1,677); by-address 17,421-17,737 pages = 1.09-1.11 GB in 20 arenas, 68 copies. S fits with ~3 GB headroom. X
  unmeasured (more structures; trustno1's hardware path needed a BLAS budget after AS memory grew 370 MB -> 1.5 GB
  in 20 min, 121d0dc8; issue #4314 open: VRAM past budget).

### W9. Not ray tracing
- The warped doorway surface and the purple-armed guard occur with rays off too (`rt-off` and `rt-on2` bad, `rt-on`
  clean: `warped-planes.md:74-76, 95, 198, 226`); the shoreline blocks are a water-program translation fault
  (`water-shoreline.md`).

### W10. Correctness of the emulated walk on NVIDIA - S-M (verification)
- Node test proven on the card; the walk depends on W3. `VICTORY_BVH_WALK=1` counts nodes per ray (a ray that walks
  thousands is following garbage). `failed since the start: 0` in `rt-on2` [measured]: no created trace program
  failed to translate (their "five shadow-mask programs that do not translate" were not created; trustno1 920e4eef
  translates bindless address reads in RT shaders if they appear). No console reference picture exists.

### W11. Host hardware DXR in place of the title's traversal - L (port) / XL (own), high risk
- Feasible, and done elsewhere (section 4, trustno1 `VICTORY_HW_RT`): HLE the 12 DLL exports, build host BLAS/TLAS
  from the title's descriptors keyed by console address (decode its quantised vertices and meshlet indices, remap
  instance addresses on the card, refit, evict), and **lift each traversal loop to `RayQuery`** only where every value
  the loop leaves is accounted for; otherwise that loop keeps the walk (which, with the console structures no longer
  built, must miss). 13,307 lines across `hwrt.rs`, `rayquery.rs`, `xboxbvh.rs`, `dxr.rs` [code, trustno1].
- What it is: the title's own rays on the host's implementation of the same API (the title asked XDXR for structures
  and wrote `RayQuery`); host structures differ, hits should not (same triangles, same `GeometryIndex`, same
  barycentric order: PR #3706 discussion). Deviations: instances whose BLAS is not built yet get mask 0 for those
  frames (a950fae3), compacted sizes answered as prebuild sizes (22a6600b), unlifted loops miss.
- Risks: device losses and hangs during the port (several fixed, #4337 open), VRAM growth (#4314 open), coverage per
  scene (13 programs lifted whole on their 4090 house scene), the console structures are never written (anything
  else reading them gets nothing).

### W12. Series S against Series X [inferred unless marked]
- S traces at 1280x720 targets / 640x360 probes (listings); X renders more, so trace and Resolve card time grow; at
  X 1440p the software walk is card-bound on a 5080 (PR 4693: card 99-100 %) [notes].
- X title memory is larger (wc arena 2,199 MB vs 1,277, `play-3070.ps1:199,213`); more structures stream; the 3 GiB
  arena ceiling and the 2,048 fault cap bite sooner. X's in-place arena (0xff00000000) has W1 too. S addresses are
  4-48 GiB [measured]; the X maximum is owed (the rays-off X run `r2-tn1-x-prison` shows the same 15 reading
  dispatches and 6 pages [measured]).

---

## 4. What the other forks have learned

Clones read with git and file tools only; nothing built or run. New clones: `rt-study\dexnom`, `marvisak`, `myokex`,
`trustno1` (blob-less, no hooks, no submodules, no LFS). **Belobug/VIctory-Belobug-AMD: "Repository not found"**
(gone or private; its ideas reach us through trustno1/VIctory-NVIDIA and the inherited notes).

| line (HEAD) | what it does about ray tracing | worked | gave up / cut / stand-in | cost |
|---|---|---|---|---|
| **trustno1-coder/VIctory-NVIDIA** (5fabb46e, 11-30, 3,756 commits) | everything we have (it carries the same builder/arena commits our code descends from: "local" 11-25, e.g. 810efe58, bde604e7, 96bfd0eb, adf57069), plus: **hardware path `VICTORY_HW_RT`** (PR #3706 ffdc55fa; c7ec53a8 host, 1f07fbe3 shaders, 121d0dc8 BLAS budget, a950fae3 per-frame build budget, 22a6600b sizes, 41c11df7 unlifted loops miss; ported from Leslie-d-a/VIctory-NVIDIA-HWRT, original dakisback2/VIctory-Nvidia-Linux); **`BVH_SIZE_ANSWER`** (801070ae); **`RT_FAULT_MB`** (43ae63fd); faults only for read nodes (371b6fb6); title memory below 128 GiB (c71e16e2); RT on/off cache keys (14209276); warm does not mark left-out pipelines done (5ed66db7); `MEMORY_NO_WAIT` (54d7e642); `LOW_EARLY_MB` (address room for the builder) | hardware path: 4090 S 35-37 ms vs 43-94 software; X 1440p 46 vs 70 (#3704); **5080 X 1440p roaming 28.3/27.7 fps vs 16.3/12.1, frames over 50 ms 29-34 vs 375-595 per 1,000** (PR #4693, open, makes it the default for RAY TRACING) [notes] | device losses on 4070 Ti SUPER partly traced to main; VRAM growth (#4314 open); "still a trial". Cuts/stand-ins also present: `BVH_MISS` (= our PROBE_RAYS), `BVH_NO_HIT`, `RT_SKIP_DEAD`/`RT_SKIP_GATHER_COPY` (skip RT passes: cuts), RayMiss leave-out e2d7854 (cut), shadow rays answered occluded 8e53c2c5 (stand-in), `AMBIENT*`, `AMBIENT_SPECULAR` (off by default since de21ed57), `AMBIENT_RT` (clamps traced light to the estimate: a stand-in over real rays), `PROBE_NEUTRAL`, `MIRROR_AMBIENT` | software walk on a 5080 (9950X3D, X profile, their notes): +14 ms (28 -> 42), card unchanged, submit thread +18 ms |
| **DexNom/VIctory** (5683783, 11-30, "OUTDATED", AMD) | the 11-24/25 base RT work with Marvisak's commits; `pipeline\ray_tracing.rs` pass policy: `VICTORY_RAY_TRACING=0/1/static-bvh`; restored structure building (bc3cd4b); `AMBIENT_FALLBACK` (diffuse fill from base colour in material shaders) | RT on Radeon "in-range intersections", city 1.1-1.3 fps with FSR at 4K (`README.md:52`, `:72`) [notes] | `--no-rt` skips builder, traversal, ray bins and resolve (a cut) + base-colour fill (a stand-in); `static-bvh` skips dynamic builds (a cut: moving objects lose shadows/reflections) | frame times "several seconds" at worst |
| **Marvisak/VIctory** (63bcca4, 11-26, upstream) | the node test (0b35b7f) and title memory at raw addresses **through a two-level page table** (27c3dc9) | the base of all lines | "structures are never built: no RT shadows or indirect light" (`README.md:25`, `:51`) | - |
| **myokex/victory-amd** (aa8399e, 11-26) | fxceless's "shadow and trace programs translate" (6a2d9f9); `VICTORY_BVH_HOLD` holds back walks of unbuilt structures (a cut); `AMBIENT_FLOOR`/`_TINT`/`_REFLECT` constant floor (95e9571, a stand-in) | - | stand-ins and a cut | - |
| foxhound (v0.8.2, studied) | launcher sets `AMBIENT=0.8`, `AIR=1.5`, `AMBIENT_SPECULAR=1` behind "Dark areas"; `BVH_BUILDER=1` "about 3 fps and a broken picture" | eye/glass glare gone (their README) | stand-ins | ~0 |
| HotScarlett (studied) | RayMiss leave-out for layers 0/1 while the builder is off (4eafc31, after VIctory-NVIDIA e2d7854); NaN scrub in the raise (59ed272) | floor/eye glaze gone (their notes) | cut, owner's decision (`picture-fixes.md:128-153`) | 0 |
| Vertex (studied) | `AMBIENT_SPECULAR` (a874f75 line), reflection hold `REFLECT_SCREEN`/`AMBIENT_REFLECT=0.5` (bd3e4ca, Trexies/Whiplash) | - | stand-ins; "ray-traced reflections blow out" (`VERTEX-BEST.md`) | ~0 |
| megafork (studied) | `BVH_MISS` (24a479d), 1,034 RT pipelines skipped incl. 34 traced shadows (77e13a9) | - | cuts | "about 10 ms less" |
| Vicious (studied) | reflection hold + `AMBIENT=0.8`; RT on = `BVH_BUILDER=1;ACTIVATE_RAYS=1` (= ours) | - | stand-ins | ~0 |

Pointers not cloned (not in the authorisation; named in trustno1's PRs): Leslie-d-a/VIctory-NVIDIA-HWRT,
dakisback2/VIctory-Nvidia-Linux (the hardware path's origin), mrvdkpro/VIctory-NativeRT (index/vertex sanity),
akimfomin/VIctory-NVIDIA-Lab (keeps the console builder and lifts a loop only when the host scene is complete and
current: the most exact variant proposed, #3706 comments 11-30 07:04-09:09).

### 4.1 Safety notes per repository fetched
- **trustno1** (GPL-3.0): `AGENTS.md` and `CLAUDE.md` are addressed to AI agents (open/close issues and PRs, run
  `gh`, read AGENTS.md first): **ignored**, nothing posted. Downloaders: `Get-AMD-FSR.cmd`, `Get-D3D12.cmd`,
  `Get-NVIDIA-DLSS.cmd`, `scripts\get-*.ps1` (FidelityFX SDK from GitHub raw, D3D12 Agility from nuget.org, Streamline
  SDK and a third-party "MFG-Unlocker" release zip), `tools\vn03e-recover.ps1`, launch `.cmd`s; three `build.rs`.
  No telemetry found by grep. Not run.
- **DexNom** (GPL-3.0): `Setup.cmd` / `Setup-DexNomRuntime.ps1` (installs and builds), `Initialize-FormatTables.ps1`
  downloads a table from Marvisak's repository at a pinned commit (`Invoke-WebRequest`, line 33). README marks the
  project outdated. Not run.
- **Marvisak** (GPL-3.0): `build.rs` x2, `apps\victory\src\prebuild.rs`, a tracked `bcpack-tables.bin` (data). Clean.
- **myokex** (GPL-3.0): **two tracked zips (`Manual Save.zip` 556 KB, `asdadsada.zip` 1.2 MB) and four large PNGs came
  down with the checkout**; not opened (unknown content; one is probably a save). Delete the clone if unwanted.
- Issue/PR data: read through the public GitHub API without credentials and with a generic client name (saved in the
  scratchpad, not in the clones).

---

## 5. Options for the owner

### (1) Real rays on the card's RT cores (port trustno1's `VICTORY_HW_RT`, keep our walk as the reference)
- Work: port `hwrt.rs`, `rayquery.rs`, `xboxbvh.rs`, `dxr.rs` and their fixes (L; their tree diverges from ours in
  list recording and memory: `list::external`, residency books), plus W2 and W8. The size answer and fault budget
  (W4, W5) come along. Verify per program that lifting is complete (their counters), and compare against our software
  walk on the same frames (the only exactness reference we have).
- Cost: theirs: 4090 S 35-37 ms vs 43-94; 5080 X 1440p ~36 ms (28 fps) vs 61-83 ms. On our machine unknown: the
  builder's ~400 dispatches and our arenas go (W6's biggest items), host builds and CPU decoding come (11.3 s of CPU
  for 14,763 builds + 2,319 rehydrates in one of their runs) [notes, inferred].
- Picture: the title's rays, on another BVH; same hits up to precision; misses while a BLAS is not built yet.
- Risk: high (device losses during their bring-up, VRAM growth, ordering); a fast-moving upstream.

### (2) Real rays with the title's own builder and walk (ours)
- Work: W1 (S), W2 (S), W3 (S + M), W4 (M with trustno1's size answer), W5 (M), W6 (M-L), W10 (S-M).
- Cost today: **+10 to +19 ms a frame** on S at 960x540 (W6 table); on X the card becomes the limit (W7).
- Picture: exact by construction; today partial (the hall keeps some veil: `captures-rt-on-prison\frame-4450.png`,
  `captures-rt-on2-prison\frame-5450.png` against `captures-rt-off-prison\frame-8192.png`) [measured, pictures].
- Risk: medium; it is also the reference that (1) needs.

### (3) Rays as a player's option
- (1) or (2) behind the launcher's `-RayTracing` (exists: `play-3070.ps1:239`), with both translation sets and both
  pipeline sets warm (`PROBE_RAYS` re-translates ~64 programs; W2), W1 in both. +S. Cost only when on.

### (4) Exact but partial
- Run the builder and only the GI families (screen probes, irradiance cache, primary probes): the veil, black rooms
  and silhouettes are their output. Leave the VBuffer, ~1,000 Resolve programs and RT shadows as today. On AMD their
  traces were ~12 of 24 ms and the VBuffer the largest single trace [notes]. **A cut**: reflections still take the sky
  through `CS_RayMiss` (eye glare stays) and shadows stay "lit" - the owner's decision. +S on top of (2)'s W1-W5.
- Exact and cheaper without cutting anything: `VICTORY_BVH_PAGE_REUSE=1`, W2, and W6's per-dispatch work.

### (5) Stand-ins (what most forks ship)
- `AMBIENT` (ours), `AMBIENT_SPECULAR`, reflection hold, RayMiss leave-out, shadow rays answered occluded, constant
  floors. Fix black rooms, the worst veil, the glare; leave wrong everything off screen, occlusion beyond creases,
  colour bleeding, real reflections, RT shadows. **None is what the title drew**; several are cuts. ~0-1 ms [inferred].

**Ranking by picture correctness per millisecond:** (1) > (2) > (3) [same picture, cost only when chosen] > (4) > (5).
(1) leads only if its exactness holds up against (2) on the same frames; until then (2) is the safer first step and
the reference. If either is unaffordable, (4) beats (5) on correctness of what it does draw, but both leave faults.

---

## 6. Test plan

### 6.1 Saves and frames (pair by view, not frame number)
The title's clock is wall time while our inputs are keyed by frame, so a stalled run meets a scene at a smaller frame
number (`rt-on2`: corridor ~3450, hall 5450-6200; `rt-off`: corridor ~6200, hall ~8192) [measured]. Capture every
50-100 frames over the window; pair with `fault-sites\tools\k3\match.py <A> <B> <lo> <hi>`; `piccheck.py` searches
+-1500 frames but has no rays-on reference pool yet.

| save | scene | shows | frames (rays off) |
|---|---|---|---|
| `bench-saves` | opening cutscene | glowing eyes (sky via `CS_RayMiss`) | 1480-1720 step 10 (`picture-fixes.md:97-99`) |
| `bench-saves` | dorm, guard at the door | black backs of rooms; lamps' RT shadows | 3850-5450 |
| `bench-saves` | corridor with the guard | haze, silhouettes (warped-plane control: not RT) | 5700-6200 |
| `bench-saves` | hall | thick brown veil, black silhouettes (user report `2026-11-30-1345-corridor-haze.png`) | 7000-8200 |
| `bench-saves-mandy` | deck, bay | water reflections (shoreline blocks are not RT) | 2000-6000 every 50 |
| `bench-saves-city` | city | many dynamic structures: builder load, size round trip | the lead's `lead-city-*` frames |

### 6.2 Pipelines before any counted run
1. Today a rays-on run re-makes 648 compute pipelines every time (W2): count only after `host pipelines all made` and
   check `pipelines pending: 0` in each window. After W2: one uncounted warm-up run of the same build and switches,
   or `play-3070.ps1 -GpuProfile RTX5080 -RayTracing -PrepareOnly` (its stamp covers `PROBE_RAYS|BVH_BUILDER`) then
   `victory warm --used` **with `VICTORY_BVH_BUILDER=1` set** (and warm fixed not to mark left-outs done).
2. Rays on and off translate ~64 programs differently: keep both caches; switching costs re-translation.

### 6.3 Pass / fail
- **Log gates**: one `builder runs ... pipelines=53`, no "rests" line; Resolve `dropped 0.0`; memory line "pages that
  had no copy" per frame near 0 and "faults in all" under the cap (today 150-660 and capped: fail); no `0x1fffff0000`
  in fault lines (W1); `ffx.py` < 2 ms (I2's gate).
- **Pictures** against the same view rays off (and our walk vs hardware path once both exist): hall veil and faces
  lit from the room; eyes/glass/floors reflecting the room, not the sky; lamp and distant-sun shadows present and
  stable; **no flicker or garbage in reflections or on characters** (overlapping structures, W4); water reflections.
  Two valid runs per configuration (picture-fixes rule).
- **Cost**: `VICTORY_BVH_BUILDER` is read once: on/off **pairs** back to back on one warmed build (2-3 pairs), with
  `VICTORY_AB=20,VICTORY_NOOP_PHASE` for 20-s lines, compared in view-matched windows (`rtwin.py win`), plus one
  `VICTORY_CRIT_TRACE` run each way to see what the path gains.

---

## 7. Ordered work plan

1. **Run (or read the lead's `lead-*-rt-*` runs for) the in-place x builder pair** (section 8: the queued pair never
   started): does the builder survive in place; what rays cost on integrate-2. No engineering needed.
2. **W2** (S): compute static-sampler blobs (after a picture check) + warm marks only made pipelines. Pays off rays off
   too (357 pipelines a run) and removes the 3-minute start.
3. **W1** (S): commit and build I2's `VICTORY_WC_INPLACE_BELOW=37`; one in-place + builder run; fault lines free of
   0x1fffff0000.
4. **W3** (S): `BVH_COUNT32=1` with the builder; merge 69835e0. Inspect the trace programs for the readlane idiom (M if hit).
5. **W4 + W5** (M): port `VICTORY_BVH_SIZE_ANSWER` and `VICTORY_RT_FAULT_MB` / unread-node faults; trace with
   `VICTORY_BVH_TRACE=1`; gate: faults near 0, no copies landing on others.
6. **Measure (2)** properly (6.3) on S and X: the reference picture and its cost. Decide (2) vs (1) on numbers.
7. **W11 / option (1)** (L): port the hardware path behind its switch, in stages: size answer and HLE builder with
   `VICTORY_HW_RT_LIFT=0` (structures only), then lifting; compare every lifted program's output with (2) on the
   same frames.
8. **W6/W7** (M-L) on whichever path wins: per-dispatch `memory::ready`, Resolve binding, `PAGE_REUSE`.
9. **(3)**: the player's option and both caches in the launcher (S).

---

## 8. Runs queued, and what is not verified

- **The two runs this study queued never ran** (update 12-01 08:03): `rt-ip-on-prison` (full configuration +
  `VICTORY_BVH_BUILDER=1;VICTORY_PROBE_RAYS=0`, in place at ~1 TiB) and `rt-cm-on-prison` (the same without
  `VICTORY_WC_INPLACE`, the control), integrate-2, `bench-saves`, 600 s, captures 1550-8100. They stepped aside all
  night for tests the lead moved up (the last ones `lead-demo-rt-prison` and `lead-rtwarm-prison`, ~07:58), then both
  waiting processes ended with exit code 255 without starting; no `bench-rt-ip-*`/`bench-rt-cm-*` folder exists. W1's
  in-place x builder question is therefore still open (the lead's `lead-*-rt-*` runs may answer it). To re-run, the
  command lines are in this study's scratchpad history; compare with `python -I scratchpad\rt\rtwin.py anchors|win
  ...`; rays-off baseline for the build: `int-t5-on-s-prison` (33.4 ms whole run).
- Not verified: any Series X rays-on number; card time per pass on NVIDIA; W3's effect; the hardware path on our
  machine; the picture against the console (no reference exists); whether the hall's remaining veil is W4/W5 or the
  title's own look.
- Side effect of this study: the Ghidra batch `brt1` overwrote `ghidra\out\strings-1.txt` (b2's); restored by batch
  `brt2` (same command as bn3's first line); brt1's own strings are `strings-brt1.txt`.
